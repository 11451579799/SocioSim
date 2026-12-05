//! Payroll loan cohorts subordinate to the actual bank ledger.
use crate::{Money, NUM_SECTORS};
use crate::sfc::{LedgerError, SfcLedger};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreditRefinancingPolicy {
    pub panic_collateral_haircut: f64,
    /// Grace period after maturity for payroll and fixed-capital principal.
    pub overdue_writeoff_months: u64,
}

impl CreditRefinancingPolicy {
    pub(crate) fn validate(self) -> Result<(), String> {
        if !(0.0..=1.0).contains(&self.panic_collateral_haircut) {
            return Err("credit_refinancing.panic_collateral_haircut must be in [0, 1]".into());
        }
        if !(1..=24).contains(&self.overdue_writeoff_months) {
            return Err("credit_refinancing.overdue_writeoff_months must be in [1, 24]".into());
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct RefinancingFlows {
    pub opening_arrears: Money,
    pub matured: Money,
    pub prepaid_from_cash: Money,
    pub renewed: Money,
    pub renewal_denied: Money,
    pub paid_after_sales: Money,
    pub written_off: Money,
    pub closing_arrears: Money,
    pub residual_distributions: Money,
    pub input_payments: Money,
    pub by_borrower: [BorrowerCreditFlows; NUM_SECTORS],
}

/// A borrower is the firm account of a sector in the stock-flow ledger.
#[derive(Debug, Clone, Copy, Default)]
pub struct BorrowerCreditFlows {
    pub opening_principal: Money,
    pub closing_principal: Money,
    pub payroll_borrowing_base: Money,
    pub payroll_application: Money,
    pub payroll_approved: Money,
    pub payroll_drawn: Money,
    pub opening_arrears: Money,
    pub matured: Money,
    pub prepaid_from_cash: Money,
    pub renewal_application: Money,
    pub renewed: Money,
    pub renewal_denied: Money,
    pub recovered_after_sales: Money,
    pub overdue_payroll_written_off: Money,
    pub closing_arrears: Money,
    pub bank_principal_recovered: Money,
    pub bank_principal_written_off: Money,
    pub wages_paid: Money,
    pub inputs_paid: Money,
    pub distributions_paid: Money,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayrollLoanCohort {
    pub matures_at: u64,
    pub principal: [Money; NUM_SECTORS],
}

pub(crate) fn protected_principal(cohorts: &[PayrollLoanCohort]) -> Result<[Money; NUM_SECTORS], LedgerError> {
    let mut total = [Money::ZERO; NUM_SECTORS];
    for cohort in cohorts {
        for s in 0..NUM_SECTORS {
            total[s] = total[s].checked_add(cohort.principal[s]).ok_or(LedgerError::ArithmeticOverflow)?;
        }
    }
    Ok(total)
}

/// Write-offs and externally initiated repayments reduce actual revolvers.
/// Retire oldest protected cohorts first; never create balances from schedules.
pub(crate) fn reconcile_cohorts(cohorts: &mut Vec<PayrollLoanCohort>, ledger: &SfcLedger) -> Result<(), LedgerError> {
    let total = protected_principal(cohorts)?;
    for s in 0..NUM_SECTORS {
        let mut reduction = total[s].checked_sub(ledger.payroll_revolver_balance(s))
            .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
        for cohort in cohorts.iter_mut() {
            let removed = reduction.min(cohort.principal[s]);
            cohort.principal[s] -= removed;
            reduction -= removed;
        }
    }
    cohorts.retain(|cohort| cohort.principal.iter().any(|p| *p > Money::ZERO));
    Ok(())
}

pub(crate) fn due_principal(cohorts: &[PayrollLoanCohort], sector: usize, tick: u64) -> Money {
    cohorts.iter().filter(|loan| loan.matures_at <= tick).map(|loan| loan.principal[sector])
        .fold(Money::ZERO, |total, amount| total + amount)
}

fn reduce_due(cohorts: &mut [PayrollLoanCohort], sector: usize, tick: u64, mut reduction: Money) {
    for loan in cohorts.iter_mut().filter(|loan| loan.matures_at <= tick) {
        let removed = reduction.min(loan.principal[sector]);
        loan.principal[sector] -= removed;
        reduction -= removed;
    }
}

pub(crate) fn pay_due(
    cohorts: &mut [PayrollLoanCohort], ledger: &mut SfcLedger, sector: usize, tick: u64, cash: Money,
) -> Money {
    let due = due_principal(cohorts, sector, tick);
    let protected = ledger.payroll_revolver_balance(sector) - due;
    let paid = ledger.repay_loan_preserving_payroll(sector, due.min(cash), protected);
    reduce_due(cohorts, sector, tick, paid);
    paid
}

/// Renew today's due balance under the same borrowing base as fresh credit.
/// Renewing outstanding principal changes dates, with no deposit or loan creation.
pub(crate) fn renew_due(
    cohorts: &mut Vec<PayrollLoanCohort>,
    ledger: &mut SfcLedger,
    tick: u64,
    term: u64,
    reserved_cash: [Money; NUM_SECTORS],
    limits: [Money; NUM_SECTORS],
    approval: f64,
) -> Result<RefinancingFlows, LedgerError> {
    let mut flows = RefinancingFlows::default();
    let mut renewed = [Money::ZERO; NUM_SECTORS];
    for sector in 0..NUM_SECTORS {
        let borrower = &mut flows.by_borrower[sector];
        borrower.opening_principal = ledger.bank_loans[sector];
        borrower.payroll_borrowing_base = limits[sector];
        let due = due_principal(cohorts, sector, tick);
        let maturing = |cohorts: &[PayrollLoanCohort]| -> Result<Money, LedgerError> {
            SfcLedger::checked_sum(cohorts.iter().filter(|loan| loan.matures_at == tick)
                .map(|loan| loan.principal[sector]))
        };
        let new_due = maturing(cohorts)?;
        borrower.matured = new_due;
        borrower.opening_arrears = due - new_due;
        flows.matured += new_due;
        flows.opening_arrears += due - new_due;
        let spendable = (ledger.firm_deposits[sector] - reserved_cash[sector]).max_zero();
        borrower.prepaid_from_cash = pay_due(cohorts, ledger, sector, tick, spendable);
        flows.prepaid_from_cash += borrower.prepaid_from_cash;

        let remaining = maturing(cohorts)?;
        let other_principal = ledger.payroll_revolver_balance(sector) - remaining;
        renewed[sector] = remaining.min((limits[sector] - other_principal).max_zero())
            .checked_mul_rate(approval).ok_or(LedgerError::ArithmeticOverflow)?;
        borrower.renewal_application = remaining;
        borrower.renewed = renewed[sector];
        borrower.renewal_denied = remaining - renewed[sector];
        flows.renewed += renewed[sector];
        flows.renewal_denied += remaining - renewed[sector];
        let mut balance = renewed[sector];
        for loan in cohorts.iter_mut().filter(|loan| loan.matures_at == tick) {
            let moved = loan.principal[sector].min(balance);
            loan.principal[sector] -= moved;
            balance -= moved;
        }
    }
    if flows.renewed > Money::ZERO {
        cohorts.push(PayrollLoanCohort { matures_at: tick.saturating_add(term), principal: renewed });
    }
    Ok(flows)
}

pub(crate) fn resolve_overdue(
    cohorts: &mut [PayrollLoanCohort], ledger: &mut SfcLedger, sector: usize, tick: u64, grace: u64,
) -> Result<Money, LedgerError> {
    let Some(cutoff) = tick.checked_sub(grace) else { return Ok(Money::ZERO); };
    let loss = ledger.write_off_payroll_principal(sector, due_principal(cohorts, sector, cutoff))?;
    reduce_due(cohorts, sector, cutoff, loss);
    Ok(loss)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Account, CreditRegime};
    #[test]
    fn cohort_is_reduced_by_actual_writeoff_and_never_creates_credit() {
        let mut ledger = SfcLedger::new_balanced([1.0; NUM_SECTORS]);
        ledger.post_payroll_loan(0, Money::from_f64(10.0)).unwrap();
        let mut principal = [Money::ZERO; NUM_SECTORS]; principal[0] = Money::from_f64(10.0);
        let mut cohorts = vec![PayrollLoanCohort { matures_at: 4, principal }];
        ledger.write_off_insolvent_loan(0, Money::from_f64(6.0)).unwrap();
        reconcile_cohorts(&mut cohorts, &ledger).unwrap();
        assert_eq!(protected_principal(&cohorts).unwrap()[0], ledger.payroll_revolver_balance(0));
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
    }

    #[test]
    fn denied_renewal_becomes_arrears_and_loss_reduces_next_car_constrained_offer() {
        let mut ledger = SfcLedger::new_balanced([0.0; NUM_SECTORS]);
        let principal = Money::from_f64(10.0);
        let renewable = Money::from_f64(4.0);
        ledger.post_payroll_loan(0, principal).unwrap();
        ledger.transfer_deposits(Account::Firm(0), Account::HouseholdHighMpc, principal);
        let mut cohorts = vec![PayrollLoanCohort {
            matures_at: 3,
            principal: std::array::from_fn(|s| if s == 0 { principal } else { Money::ZERO }),
        }];
        let limits = std::array::from_fn(|s| if s == 0 { renewable } else { Money::ZERO });
        let m1 = ledger.total_money_supply_m1();
        let flows = renew_due(&mut cohorts, &mut ledger, 3, 3, [Money::ZERO; NUM_SECTORS], limits, 1.0).unwrap();
        assert_eq!(flows.matured, principal);
        assert_eq!(flows.renewed, renewable);
        assert_eq!(flows.renewal_denied, principal - renewable);
        assert_eq!(ledger.total_loans(), principal);
        assert_eq!(ledger.total_money_supply_m1(), m1);

        let mut no_loss = ledger.clone();
        let offer_before = ledger.credit_capacity(0.50, 0.01, 0.1, CreditRegime::EndogenousDepositCreation).unwrap();
        let equity_before = ledger.bank_equity();
        assert_eq!(resolve_overdue(&mut cohorts, &mut ledger, 0, 3, 1).unwrap(), Money::ZERO);
        let loss = resolve_overdue(&mut cohorts, &mut ledger, 0, 4, 1).unwrap();
        let offer_after = ledger.credit_capacity(0.50, 0.01, 0.1, CreditRegime::EndogenousDepositCreation).unwrap();
        assert_eq!(loss, principal - renewable);
        assert_eq!(equity_before - ledger.bank_equity(), loss);
        assert_eq!(offer_before - offer_after, loss);
        assert_eq!(due_principal(&cohorts, 0, 4), Money::ZERO);
        assert_eq!(ledger.payroll_revolver_balance(0), renewable);
        assert_eq!(ledger.total_money_supply_m1(), m1);
        let request = Money::from_f64(1000.0);
        let granted_without_loss = no_loss.issue_endogenous_loan(1, request, 0.50, 0.01);
        let granted_after_loss = ledger.issue_endogenous_loan(1, request, 0.50, 0.01);
        assert_eq!(granted_without_loss - granted_after_loss, loss);
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
    }
}
