//! Non-mature payroll principal, subordinate to the actual bank ledger.
//! A maturity limits automatic cash sweeping, not revenue recognition or losses.
use crate::{Money, NUM_SECTORS};
use crate::sfc::{LedgerError, SfcLedger};
use serde::{Deserialize, Serialize};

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

#[cfg(test)]
mod tests {
    use super::*;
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
}
