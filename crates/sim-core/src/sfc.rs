use crate::fixed::Money;
use crate::policy::CreditRegime;
use crate::sectors::NUM_SECTORS;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LedgerError {
    #[error("EXACT i128 SFC accounting overflow")]
    ArithmeticOverflow,
    #[error(
        "EXACT i128 SFC balance-sheet conservation violated: net_financial_assets = {net_raw} micro-units"
    )]
    BalanceSheetViolation { net_raw: i128 },
    #[error("EXACT i128 SFC deposit identity violated: diff = {diff_raw} micro-units")]
    DepositIdentityViolation { diff_raw: i128 },
    #[error("EXACT i128 SFC transaction-flow violated: imbalance = {flow_raw} micro-units")]
    TransactionFlowViolation { flow_raw: i128 },
    #[error("a trade posting must connect a domestic firm to the RestOfWorld account")]
    InvalidTradeCounterparty,
    #[error("meso feedback could not be measured: {0}")]
    MesoFeedback(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{AblationConfig, SimulationEngine};
    use crate::physics::WorldPhysics;
    use crate::sectors::SectorId;

    #[test]
    fn overdue_term_loan_collects_available_cash_before_bank_writes_off_the_rest() {
        let mut ledger = SfcLedger::new_balanced([0.0; NUM_SECTORS]);
        let amount = Money::from_f64(10.0);
        let borrower = 0;
        let mut invoice = [Money::ZERO; NUM_SECTORS];
        invoice[1] = amount;
        ledger.post_capital_purchase(borrower, invoice, amount, 5).unwrap();
        ledger.post_capital_purchase(borrower, invoice, amount, 15).unwrap();
        assert_eq!(ledger.matured_capital_principal(borrower, 5).unwrap(), amount);
        assert_eq!(ledger.write_off_matured_capital_principal(borrower, 6, 2).unwrap(), Money::ZERO);

        let cash = Money::from_f64(4.0);
        ledger.transfer_deposits(Account::HouseholdHighMpc, Account::Firm(borrower), cash);
        let (scheduled, recovered) = ledger.repay_capital_loans(borrower, 7, cash).unwrap();
        assert!(scheduled > amount);
        assert_eq!(recovered, cash);
        let equity = ledger.bank_equity();
        let money_supply = ledger.total_money_supply_m1();
        let mut no_writeoff = ledger.clone();
        let loss = ledger.write_off_matured_capital_principal(borrower, 7, 2).unwrap();
        assert_eq!(loss, amount - cash);
        assert_eq!(ledger.capital_loan_balance(borrower).unwrap(), amount);
        assert_eq!(equity - ledger.bank_equity(), loss);
        assert_eq!(ledger.cumulative_npl_writeoffs, loss);
        assert_eq!(ledger.total_money_supply_m1(), money_supply);
        assert_eq!(ledger.write_off_matured_capital_principal(borrower, 8, 2).unwrap(), Money::ZERO);

        let demand = Money::from_f64(1000.0);
        let approved_without_loss = no_writeoff.issue_endogenous_loan(borrower, demand, 0.50, 0.01);
        let approved_after_loss = ledger.issue_endogenous_loan(borrower, demand, 0.50, 0.01);
        assert_eq!(approved_without_loss - approved_after_loss, loss);
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        assert_eq!(ledger.tick_flow_imbalance, Money::ZERO);
    }

    #[test]
    fn legacy_ledger_without_interfirm_claims_has_identical_net_assets() {
        let ledger = SfcLedger::new_balanced([20.0; NUM_SECTORS]);
        let mut saved = serde_json::to_value(&ledger).unwrap();
        saved.as_object_mut().unwrap().remove("interfirm_loans");
        let restored: SfcLedger = serde_json::from_value(saved).unwrap();
        assert_eq!(restored.interfirm_loans, [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS]);
        assert_eq!(restored.net_financial_assets_raw().unwrap(), ledger.net_financial_assets_raw().unwrap());
        assert_eq!(restored.interfirm_claims().unwrap(), (Money::ZERO, Money::ZERO));
    }

    #[test]
    fn new_credit_postings_reject_overflow_before_mutating_any_leg() {
        let mut ledger = SfcLedger::new_balanced([20.0; NUM_SECTORS]);
        let old_loan = ledger.bank_loans[0];
        let old_firm_deposit = ledger.firm_deposits[0];
        ledger.bank_deposits_liab = Money(i128::MAX);
        assert!(matches!(
            ledger.post_loan(0, Money(1)),
            Err(LedgerError::ArithmeticOverflow)
        ));
        assert_eq!(ledger.bank_loans[0], old_loan);
        assert_eq!(ledger.firm_deposits[0], old_firm_deposit);
        assert_eq!(ledger.bank_deposits_liab, Money(i128::MAX));

        let old_reserves = ledger.bank_reserves;
        ledger.cb_reserves_liab = Money(i128::MAX);
        assert!(matches!(
            ledger.try_extend_lolr_liquidity(Money(1), 1.0),
            Err(LedgerError::ArithmeticOverflow)
        ));
        assert_eq!(ledger.bank_reserves, old_reserves);
        assert_eq!(ledger.cb_reserves_liab, Money(i128::MAX));
        assert_eq!(ledger.cb_lolr_asset, Money::ZERO);
        assert_eq!(ledger.bank_lolr_liab, Money::ZERO);
    }

    #[test]
    fn audit_detects_overflow_and_single_micro_unit_discrepancies() {
        let mut ledger = SfcLedger::new_balanced([20.0; NUM_SECTORS]);
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        ledger.cb_lolr_asset = Money(1);
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 1);
        assert!(matches!(
            ledger.assert_exact_conservation(),
            Err(LedgerError::BalanceSheetViolation { net_raw: 1 })
        ));
        ledger.hh_low_mpc_deposits = Money(i128::MAX);
        assert!(matches!(
            ledger.assert_exact_conservation(),
            Err(LedgerError::ArithmeticOverflow)
        ));
    }

    #[test]
    fn basel_car_uses_unfloored_risk_weighted_assets_with_zero_guard() {
        let mut ledger = SfcLedger::new_balanced([20.0; NUM_SECTORS]);
        let (_, rwa) = ledger.bank_car_components();
        let expected = ledger.total_loans().to_f64() + 0.20 * ledger.bank_gov_bonds.to_f64();
        assert!((rwa - expected.max(1e-6)).abs() < 1e-9);

        ledger.bank_loans = [Money::ZERO; NUM_SECTORS];
        ledger.bank_gov_bonds = Money::ZERO;
        ledger.bank_reserves = Money::from_f64(1_000.0);
        let (_, cash_only_rwa) = ledger.bank_car_components();
        assert_eq!(cash_only_rwa, 1e-6);
        assert!(ledger.bank_car().is_finite());
        assert!(ledger.bank_leverage_ratio().is_finite());
        assert_eq!(
            ledger.bank_leverage_components().1,
            ledger.bank_total_assets().to_f64().max(1e-6)
        );
    }

    #[test]
    fn equity_issuance_trade_and_revaluation_reconcile_without_cash_gains() {
        let mut ledger = SfcLedger::new_balanced([20.0; NUM_SECTORS]);
        let deposited_before = ledger.total_money_supply_m1();
        let seed = ledger.hh_equity_holdings[0][0];
        assert_eq!(
            ledger.issue_equity(0, Account::HouseholdLowMpc, Money::from_f64(10.0)),
            Money::from_f64(10.0)
        );
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        assert_eq!(ledger.total_money_supply_m1(), deposited_before);
        let cash_before_reval = ledger.total_money_supply_m1();
        ledger.revalue_equity(100.0, 150.0);
        assert_eq!(
            ledger.hh_equity_holdings[0][0],
            (seed + Money::from_f64(10.0)).mul_rate(1.5)
        );
        assert_eq!(
            ledger.firm_equity_liab[0],
            (seed + Money::from_f64(10.0)).mul_rate(1.5)
        );
        assert_eq!(ledger.total_money_supply_m1(), cash_before_reval);
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        ledger.trade_equity(
            0,
            Account::HouseholdHighMpc,
            Account::HouseholdLowMpc,
            Money::from_f64(3.0),
        );
        assert_eq!(
            ledger.hh_equity_holdings[0][0],
            (seed + Money::from_f64(10.0)).mul_rate(1.5) - Money::from_f64(3.0)
        );
        assert_eq!(ledger.hh_equity_holdings[1][0], Money::from_f64(3.0));
        assert_eq!(
            ledger.firm_equity_liab[0],
            (seed + Money::from_f64(10.0)).mul_rate(1.5)
        );
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        ledger.assert_exact_conservation().unwrap();
    }

    #[test]
    fn reserve_based_credit_uses_owned_reserves_and_preserves_exact_balance() {
        let mut ledger = SfcLedger::new_balanced([20.0; NUM_SECTORS]);
        let regime = CreditRegime::ReserveConstrainedLoanableFunds;
        let low_reserve_limit = ledger.credit_capacity(0.04, 0.05, 0.10, regime).unwrap();
        let high_reserve_limit = ledger.credit_capacity(0.04, 0.05, 0.40, regime).unwrap();
        let endogenous_limit = ledger
            .credit_capacity(0.04, 0.05, 0.40, CreditRegime::EndogenousDepositCreation)
            .unwrap();
        assert!(endogenous_limit > low_reserve_limit);
        assert!(low_reserve_limit > high_reserve_limit);
        assert_eq!(high_reserve_limit, Money::ZERO);

        let advance = ledger
            .try_extend_lolr_liquidity(Money::from_f64(100.0), 1.0)
            .unwrap();
        assert!(advance > Money::ZERO);
        assert_eq!(
            ledger.credit_capacity(0.04, 0.05, 0.40, regime).unwrap(),
            high_reserve_limit
        );
        assert_eq!(
            ledger.post_loan(0, low_reserve_limit).unwrap(),
            low_reserve_limit
        );
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        ledger.assert_exact_conservation().unwrap();
    }

    #[test]
    fn full_state_credit_quota_keeps_wage_credit_for_necessities() {
        let mut engine = SimulationEngine::new(9, AblationConfig::default());
        engine.state.world_physics = WorldPhysics::legacy();
        engine.state.world_physics.credit_regime = CreditRegime::StateQuotaPriority;
        for s in 0..NUM_SECTORS {
            let deposit = engine.state.ledger.firm_deposits[s];
            engine.state.ledger.transfer_deposits(
                Account::Firm(s),
                Account::HouseholdHighMpc,
                deposit,
            );
        }

        let mut open_credit = engine.fork();
        let mut policy = engine.state.policy.clone();
        policy.lcr_minimum = 0.05;
        policy.policy_credit_quota = 0.0;
        open_credit.step(policy.clone()).unwrap();
        policy.policy_credit_quota = 1.0;
        engine.step(policy).unwrap();

        let ordinary_loan_total = |engine: &SimulationEngine| -> i128 {
            SectorId::ALL
                .into_iter()
                .enumerate()
                .filter(|(_, sector)| !sector.is_necessity())
                .map(|(s, _)| engine.state.ledger.bank_loans[s].raw())
                .sum()
        };
        assert!(ordinary_loan_total(&engine) < ordinary_loan_total(&open_credit));
        assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
        assert_eq!(
            open_credit.state.ledger.net_financial_assets_raw().unwrap(),
            0
        );
    }

    #[test]
    fn gov_bond_redemption_preserves_exact_sfc_and_m1_audit() {
        let mut ledger = SfcLedger::new_balanced([30.0; NUM_SECTORS]);
        ledger.issue_gov_bonds(Money::from_f64(120.0), 0.25);
        ledger.begin_m1_audit(true);

        let before_tga = ledger.treasury_tga();
        let before_private = ledger.private_money_supply_m1();
        let before_bonds = ledger.gov_bonds_liab;
        let redeemed = ledger.redeem_gov_bonds(Money::from_f64(150.0), 0.10).unwrap();

        assert!(redeemed > Money::ZERO);
        assert_eq!(ledger.private_money_supply_m1(), before_private);
        assert_eq!(before_tga - ledger.treasury_tga(), redeemed);
        assert_eq!(before_bonds - ledger.gov_bonds_liab, redeemed);
        assert!(ledger.bank_reserves >= ledger.bank_deposits_liab.mul_rate(0.10));
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        ledger.assert_exact_conservation().unwrap();

        let rec = ledger.finish_m1_audit().unwrap();
        assert_eq!(rec.unexplained_residual_raw.as_deref(), Some("0"));
        assert_eq!(rec.private_m1_change_raw.as_deref(), Some("0"));
        assert_eq!(
            rec.net_gov_bond_issuance_raw.as_deref(),
            Some((-redeemed.raw()).to_string().as_str())
        );
    }

    #[test]
    fn flow_of_funds_ledger_satisfies_exact_conservation() {
        let fof = FlowOfFundsProfile {
            hh_low_deposits_gdp: 0.45,
            hh_high_deposits_gdp: 0.23,
            firm_deposits_gdp: 0.18,
            treasury_tga_gdp: 0.032,
            firm_loans_gdp: 0.78,
            gov_bonds_gdp: 0.95,
            cb_gov_bond_share: 0.22,
            bank_reserve_ratio: 0.16,
            fx_reserves_gdp: 0.04,
            listed_equity_capital_ratio: 0.10,
        };
        let ledger = SfcLedger::new_from_flow_of_funds([40.0; NUM_SECTORS], 2160.0, &fof).unwrap();
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        ledger.assert_exact_conservation().unwrap();
        assert!(ledger.bank_car() >= 0.08);
        assert!(ledger.private_money_supply_m1() > Money::ZERO);
        assert!(ledger.treasury_tga() > Money::ZERO);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Account {
    HouseholdLowMpc,
    HouseholdHighMpc,
    Firm(usize),
    Government,
    CommercialBank,
    CentralBank,
    RestOfWorld,
}

#[derive(Clone, Copy)]
enum M1Source {
    LoanOriginations,
    LoanPrincipalRepayments,
    BankGovernmentBonds,
    CentralBankGovernmentBonds,
    BankGovernmentBondRedemptions,
    CentralBankGovernmentBondRedemptions,
    HelicopterFinancing,
    Exports,
    Imports,
    BankTransfers,
    CentralBankTransfers,
    ForeignDepositTransfers,
    BankInterestAndFees,
}

const M1_SOURCES: [&str; 13] = [
    "bank_loan_originations",
    "bank_loan_principal_repayments",
    "commercial_bank_government_bonds",
    "central_bank_government_bonds",
    "commercial_bank_government_bond_redemptions",
    "central_bank_government_bond_redemptions",
    "helicopter_bond_financing",
    "settled_exports",
    "settled_imports",
    "commercial_bank_transfers",
    "central_bank_transfers",
    "foreign_deposit_transfers",
    "commercial_bank_interest_and_fees",
];

#[derive(Debug, Clone)]
struct M1Audit {
    opening: Option<Money>,
    opening_private: Option<Money>,
    opening_tga: Option<Money>,
    sources: [Option<Money>; M1_SOURCES.len()],
}

/// Exact deposit flows for an observed month, excluded from saved ledgers.
#[derive(Debug, Clone, Serialize)]
pub struct M1Reconciliation {
    pub opening_raw: Option<String>,
    pub closing_raw: Option<String>,
    pub change_raw: Option<String>,
    pub private_m1_opening_raw: Option<String>,
    pub private_m1_closing_raw: Option<String>,
    pub private_m1_change_raw: Option<String>,
    pub treasury_tga_opening_raw: Option<String>,
    pub treasury_tga_closing_raw: Option<String>,
    pub treasury_tga_change_raw: Option<String>,
    pub net_gov_bond_issuance_raw: Option<String>,
    pub sources_raw: std::collections::BTreeMap<&'static str, Option<String>>,
    pub unexplained_residual_raw: Option<String>,
}

/// Flow-of-Funds opening balance-sheet ratios scaled relative to annualized nominal GDP
/// (except `cb_gov_bond_share`, `bank_reserve_ratio`, and `listed_equity_capital_ratio`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FlowOfFundsProfile {
    pub hh_low_deposits_gdp: f64,
    pub hh_high_deposits_gdp: f64,
    pub firm_deposits_gdp: f64,
    pub treasury_tga_gdp: f64,
    pub firm_loans_gdp: f64,
    pub gov_bonds_gdp: f64,
    pub cb_gov_bond_share: f64,
    pub bank_reserve_ratio: f64,
    pub fx_reserves_gdp: f64,
    pub listed_equity_capital_ratio: f64,
}

/// Exact `i128` Fixed-Point Godley-Lavoie Stock-Flow Consistent (SFC) Ledger.
/// Every financial asset equals an exact counterparty liability down to 1 micro-unit (1e-6).
/// Conservation invariant is an EXACT integer identity: `net_financial_assets == 0_i128`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SfcLedger {
    // Deposit Assets (Liability of CommercialBank)
    pub hh_low_mpc_deposits: Money,
    pub hh_high_mpc_deposits: Money,
    pub firm_deposits: [Money; NUM_SECTORS],
    pub gov_deposits: Money,
    #[serde(default)]
    pub rest_of_world_deposits: Money,

    /// Household equity claims on domestic firms, carried at current market value.
    /// The matching firm issuer liability is `firm_equity_liab`; both are zero in
    /// legacy saves and are revalued together without moving deposits.
    #[serde(default)]
    pub hh_equity_holdings: [[Money; NUM_SECTORS]; 2],
    #[serde(default)]
    pub firm_equity_liab: [Money; NUM_SECTORS],

    /// Zero-interest interfirm claims indexed by [lender][borrower].
    #[serde(default)]
    pub interfirm_loans: [[Money; NUM_SECTORS]; NUM_SECTORS],

    // Commercial Bank Balance Sheet
    pub bank_reserves: Money,
    pub bank_loans: [Money; NUM_SECTORS],
    /// Outstanding payroll revolvers, already included in bank_loans.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payroll_revolvers: Option<[Money; NUM_SECTORS]>,
    /// Outstanding fixed-capital term loans, already included in bank_loans.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    capital_loans: Vec<crate::capital::CapitalLoan>,
    pub bank_gov_bonds: Money,
    pub bank_deposits_liab: Money,
    pub bank_lolr_liab: Money,

    // Central Bank Balance Sheet
    pub cb_gov_bonds: Money,
    pub cb_lolr_asset: Money,
    pub cb_reserves_liab: Money,
    /// Foreign reserves at their domestic-currency transaction values.
    #[serde(default)]
    pub cb_fx_reserve_asset: Money,
    #[serde(default)]
    pub rest_of_world_fx_liability: Money,

    /// Memo account, equal to cumulative settled exports less imports.
    #[serde(default)]
    pub cumulative_trade_balance: Money,

    // Government Debt Liability
    pub gov_bonds_liab: Money,

    // Tangible Real Capital Stock (physical units, f64 for production functions)
    pub firm_capital_stock: [f64; NUM_SECTORS],

    // Cumulative insolvencies written off cleanly across bank equity & firm debt (exact i128 preserved)
    pub cumulative_npl_writeoffs: Money,

    // Exact integer tick flow audit accumulator
    pub tick_flow_imbalance: Money,
    #[serde(skip)]
    m1_audit: Option<Box<M1Audit>>,
}

impl SfcLedger {
    pub(crate) const OPENING_FX_RESERVES: Money = Money(25 * crate::fixed::MONEY_SCALE);

    pub fn new_balanced(initial_capital: [f64; NUM_SECTORS]) -> Self {
        let mut firm_deposits = [Money::ZERO; NUM_SECTORS];
        let mut bank_loans = [Money::ZERO; NUM_SECTORS];
        let mut total_firm_dep = Money::ZERO;
        let mut total_loans = Money::ZERO;

        for s in 0..NUM_SECTORS {
            firm_deposits[s] = Money::from_f64(0.25 * initial_capital[s]);
            bank_loans[s] = Money::from_f64(0.35 * initial_capital[s]);
            total_firm_dep += firm_deposits[s];
            total_loans += bank_loans[s];
        }

        let hh_low_mpc_deposits = Money::from_f64(320.0);
        let hh_high_mpc_deposits = Money::from_f64(180.0);
        let gov_deposits = Money::from_f64(80.0);

        let total_deposits =
            hh_low_mpc_deposits + hh_high_mpc_deposits + gov_deposits + total_firm_dep;
        let bank_reserves = total_deposits.mul_rate(0.15);
        let cb_gov_bonds = bank_reserves;

        let target_bank_bonds =
            (total_deposits - bank_reserves - total_loans + Money::from_f64(120.0)).max_zero()
                + Money::from_f64(50.0);
        let gov_bonds_liab = target_bank_bonds + cb_gov_bonds;

        let mut ledger = Self {
            hh_low_mpc_deposits,
            hh_high_mpc_deposits,
            firm_deposits,
            gov_deposits,
            rest_of_world_deposits: Money::ZERO,
            hh_equity_holdings: [[Money::ZERO; NUM_SECTORS]; 2],
            firm_equity_liab: [Money::ZERO; NUM_SECTORS],
            interfirm_loans: [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS],
            bank_reserves,
            bank_loans,
            payroll_revolvers: None,
            capital_loans: Vec::new(),
            bank_gov_bonds: target_bank_bonds,
            bank_deposits_liab: total_deposits,
            bank_lolr_liab: Money::ZERO,
            cb_gov_bonds,
            cb_lolr_asset: Money::ZERO,
            cb_reserves_liab: bank_reserves,
            cb_fx_reserve_asset: Self::OPENING_FX_RESERVES,
            rest_of_world_fx_liability: Self::OPENING_FX_RESERVES,
            cumulative_trade_balance: Money::ZERO,
            gov_bonds_liab,
            firm_capital_stock: initial_capital,
            cumulative_npl_writeoffs: Money::ZERO,
            tick_flow_imbalance: Money::ZERO,
            m1_audit: None,
        };
        // Domestic households own a small, initially issued equity stake. The
        // purchase reallocates existing deposits to firms and creates the
        // matched issuer claims; no financial assets are minted.
        for s in 0..NUM_SECTORS {
            let seed_equity = Money::from_f64(0.10 * initial_capital[s]);
            ledger.issue_equity(s, Account::HouseholdLowMpc, seed_equity);
        }
        ledger
            .assert_exact_conservation()
            .expect("Initial i128 SFC ledger must be identically balanced");
        ledger
    }

    /// Builds an exact zero-residual SFC ledger from national Flow-of-Funds ratios.
    pub fn new_from_flow_of_funds(
        initial_capital: [f64; NUM_SECTORS],
        annual_nominal_gdp: f64,
        fof: &FlowOfFundsProfile,
    ) -> Result<Self, LedgerError> {
        let gdp = annual_nominal_gdp.max(1.0);
        let cap_sum: f64 = initial_capital.iter().sum::<f64>().max(1.0);
        let total_firm_dep_target = (fof.firm_deposits_gdp * gdp).max(0.0);
        let total_loans_target = (fof.firm_loans_gdp * gdp).max(0.0);

        let mut firm_deposits = [Money::ZERO; NUM_SECTORS];
        let mut bank_loans = [Money::ZERO; NUM_SECTORS];
        let mut total_firm_dep = Money::ZERO;
        let mut total_loans = Money::ZERO;
        for s in 0..NUM_SECTORS {
            let weight = initial_capital[s] / cap_sum;
            firm_deposits[s] = Money::from_f64(total_firm_dep_target * weight);
            bank_loans[s] = Money::from_f64(total_loans_target * weight);
            total_firm_dep = total_firm_dep
                .checked_add(firm_deposits[s])
                .ok_or(LedgerError::ArithmeticOverflow)?;
            total_loans = total_loans
                .checked_add(bank_loans[s])
                .ok_or(LedgerError::ArithmeticOverflow)?;
        }

        let hh_low_mpc_deposits = Money::from_f64((fof.hh_low_deposits_gdp * gdp).max(1.0));
        let hh_high_mpc_deposits = Money::from_f64((fof.hh_high_deposits_gdp * gdp).max(1.0));
        let gov_deposits = Money::from_f64((fof.treasury_tga_gdp * gdp).max(1.0));

        let total_deposits = Self::checked_sum([
            hh_low_mpc_deposits,
            hh_high_mpc_deposits,
            gov_deposits,
            total_firm_dep,
        ])?;
        let bank_reserves = total_deposits.mul_rate(fof.bank_reserve_ratio.clamp(0.02, 0.50));
        let total_gov_bonds_target = Money::from_f64((fof.gov_bonds_gdp * gdp).max(0.0));
        let cb_gov_bonds = bank_reserves.max(total_gov_bonds_target.mul_rate(fof.cb_gov_bond_share.clamp(0.0, 0.90)));
        // Ensure bank equity starts strictly positive (at least ~12% of loans) so CAR/LCR are healthy.
        let min_bank_equity = total_loans.mul_rate(0.12).max(Money::from_f64(100.0));
        let min_bank_bonds = (total_deposits
            .checked_add(min_bank_equity)
            .and_then(|v| v.checked_sub(bank_reserves))
            .and_then(|v| v.checked_sub(total_loans))
            .ok_or(LedgerError::ArithmeticOverflow)?)
        .max_zero();
        let target_bank_bonds = (total_gov_bonds_target - cb_gov_bonds).max_zero().max(min_bank_bonds);
        let gov_bonds_liab = target_bank_bonds
            .checked_add(cb_gov_bonds)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let fx_reserves = Money::from_f64((fof.fx_reserves_gdp * gdp).max(5.0));

        let mut ledger = Self {
            hh_low_mpc_deposits,
            hh_high_mpc_deposits,
            firm_deposits,
            gov_deposits,
            rest_of_world_deposits: Money::ZERO,
            hh_equity_holdings: [[Money::ZERO; NUM_SECTORS]; 2],
            firm_equity_liab: [Money::ZERO; NUM_SECTORS],
            interfirm_loans: [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS],
            bank_reserves,
            bank_loans,
            payroll_revolvers: None,
            capital_loans: Vec::new(),
            bank_gov_bonds: target_bank_bonds,
            bank_deposits_liab: total_deposits,
            bank_lolr_liab: Money::ZERO,
            cb_gov_bonds,
            cb_lolr_asset: Money::ZERO,
            cb_reserves_liab: bank_reserves,
            cb_fx_reserve_asset: fx_reserves,
            rest_of_world_fx_liability: fx_reserves,
            cumulative_trade_balance: Money::ZERO,
            gov_bonds_liab,
            firm_capital_stock: initial_capital,
            cumulative_npl_writeoffs: Money::ZERO,
            tick_flow_imbalance: Money::ZERO,
            m1_audit: None,
        };

        let eq_ratio = fof.listed_equity_capital_ratio.clamp(0.0, 0.50);
        if eq_ratio > 0.0 {
            let max_total_eq = hh_low_mpc_deposits.mul_rate(0.50);
            let desired_total_eq = Money::from_f64(eq_ratio * cap_sum);
            let scale = if desired_total_eq > max_total_eq && desired_total_eq > Money::ZERO {
                max_total_eq.to_f64() / desired_total_eq.to_f64()
            } else {
                1.0
            };
            for s in 0..NUM_SECTORS {
                let seed_equity = Money::from_f64(eq_ratio * initial_capital[s] * scale);
                ledger.issue_equity(s, Account::HouseholdLowMpc, seed_equity);
            }
        }
        ledger.assert_exact_conservation()?;
        Ok(ledger)
    }

    pub fn reset_tick_flow_audit(&mut self) {
        self.tick_flow_imbalance = Money::ZERO;
    }

    pub(crate) fn begin_m1_audit(&mut self, enabled: bool) {
        self.m1_audit = enabled.then(|| Box::new(M1Audit {
            opening: self.checked_m1(),
            opening_private: self.checked_private_m1(),
            opening_tga: Some(self.gov_deposits),
            sources: [Some(Money::ZERO); M1_SOURCES.len()],
        }));
    }

    pub(crate) fn finish_m1_audit(&mut self) -> Option<M1Reconciliation> {
        let audit = self.m1_audit.take()?;
        let closing = self.checked_m1();
        let closing_private = self.checked_private_m1();
        let closing_tga = Some(self.gov_deposits);
        let change = closing.zip(audit.opening).and_then(|(after, before)| after.checked_sub(before));
        let private_change = closing_private
            .zip(audit.opening_private)
            .and_then(|(after, before)| after.checked_sub(before));
        let tga_change = closing_tga
            .zip(audit.opening_tga)
            .and_then(|(after, before)| after.checked_sub(before));
        let net_bond_issuance = [
            M1Source::BankGovernmentBonds,
            M1Source::CentralBankGovernmentBonds,
            M1Source::HelicopterFinancing,
            M1Source::BankGovernmentBondRedemptions,
            M1Source::CentralBankGovernmentBondRedemptions,
        ]
        .into_iter()
        .try_fold(Money::ZERO, |acc, src| acc.checked_add(audit.sources[src as usize]?));
        let explained = audit.sources.into_iter().try_fold(Money::ZERO, |sum, flow| {
            sum.checked_add(flow?)
        });
        let residual = change.zip(explained).and_then(|(change, explained)| change.checked_sub(explained));
        let raw = |amount: Money| amount.raw().to_string();
        Some(M1Reconciliation {
            opening_raw: audit.opening.map(raw),
            closing_raw: closing.map(raw),
            change_raw: change.map(raw),
            private_m1_opening_raw: audit.opening_private.map(raw),
            private_m1_closing_raw: closing_private.map(raw),
            private_m1_change_raw: private_change.map(raw),
            treasury_tga_opening_raw: audit.opening_tga.map(raw),
            treasury_tga_closing_raw: closing_tga.map(raw),
            treasury_tga_change_raw: tga_change.map(raw),
            net_gov_bond_issuance_raw: net_bond_issuance.map(raw),
            sources_raw: M1_SOURCES.into_iter().zip(audit.sources.map(|flow| flow.map(raw))).collect(),
            unexplained_residual_raw: residual.map(raw),
        })
    }

    fn checked_private_m1(&self) -> Option<Money> {
        Self::checked_sum(
            [self.hh_low_mpc_deposits, self.hh_high_mpc_deposits]
                .into_iter()
                .chain(self.firm_deposits),
        )
        .ok()
    }

    fn checked_m1(&self) -> Option<Money> {
        self.checked_private_m1()
            .and_then(|priv_m1| priv_m1.checked_add(self.gov_deposits))
    }

    fn record_m1(&mut self, source: M1Source, delta: Option<Money>) {
        if let Some(audit) = &mut self.m1_audit {
            let flow = &mut audit.sources[source as usize];
            *flow = flow.zip(delta).and_then(|(total, delta)| total.checked_add(delta));
        }
    }

    fn m1_deposit(&self, account: Account) -> Option<Money> {
        match account {
            Account::HouseholdLowMpc => Some(self.hh_low_mpc_deposits),
            Account::HouseholdHighMpc => Some(self.hh_high_mpc_deposits),
            Account::Firm(sector) => Some(self.firm_deposits[sector]),
            Account::Government => Some(self.gov_deposits),
            _ => None,
        }
    }

    /// Atomic double-entry deposit transfer (exact integer conservation).
    pub fn transfer_deposits(&mut self, from: Account, to: Account, amount: Money) {
        self.transfer_deposits_with_source(from, to, amount, None);
    }

    pub(crate) fn post_firm_bank_interest(&mut self, sector: usize, paid: Money) {
        self.transfer_deposits_with_source(
            Account::Firm(sector),
            Account::CommercialBank,
            paid,
            Some(M1Source::BankInterestAndFees),
        );
    }

    fn transfer_deposits_with_source(
        &mut self,
        from: Account,
        to: Account,
        amount: Money,
        source: Option<M1Source>,
    ) {
        if amount.raw() == 0 {
            return;
        }
        let boundary = if self.m1_audit.is_some() {
            match (self.m1_deposit(from), self.m1_deposit(to)) {
                (Some(before), None) => Some((from, before, to)),
                (None, Some(before)) => Some((to, before, from)),
                _ => None,
            }
        } else {
            None
        };
        self.adjust_deposit(from, -amount);
        self.adjust_deposit(to, amount);
        self.tick_flow_imbalance += -amount + amount;
        if let Some((domestic, before, outside)) = boundary {
            let source = source.unwrap_or_else(|| match outside {
                Account::CommercialBank => M1Source::BankTransfers,
                Account::CentralBank => M1Source::CentralBankTransfers,
                Account::RestOfWorld => M1Source::ForeignDepositTransfers,
                _ => unreachable!("domestic deposits are inside M1"),
            });
            let delta = self.m1_deposit(domestic).and_then(|after| after.checked_sub(before));
            self.record_m1(source, delta);
        }
    }

    pub(crate) fn post_interfirm_loan(
        &mut self,
        lender: usize,
        borrower: usize,
        amount: Money,
    ) -> Result<Money, LedgerError> {
        let outstanding = self.interfirm_loans[lender][borrower]
            .checked_add(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.transfer_interfirm_deposits(lender, borrower, amount)?;
        self.interfirm_loans[lender][borrower] = outstanding;
        Ok(amount)
    }

    pub(crate) fn repay_interfirm_loan(
        &mut self,
        lender: usize,
        borrower: usize,
        surplus: Money,
    ) -> Result<Money, LedgerError> {
        let outstanding = self.interfirm_loans[lender][borrower];
        let repaid = outstanding.min(surplus).max_zero();
        let remaining = outstanding
            .checked_sub(repaid)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.transfer_interfirm_deposits(borrower, lender, repaid)?;
        self.interfirm_loans[lender][borrower] = remaining;
        Ok(repaid)
    }

    fn transfer_interfirm_deposits(
        &mut self,
        from: usize,
        to: usize,
        amount: Money,
    ) -> Result<(), LedgerError> {
        self.firm_deposits[from]
            .checked_sub(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.firm_deposits[to]
            .checked_add(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.transfer_deposits(Account::Firm(from), Account::Firm(to), amount);
        Ok(())
    }

    fn adjust_deposit(&mut self, acc: Account, delta: Money) {
        match acc {
            Account::HouseholdLowMpc => self.hh_low_mpc_deposits += delta,
            Account::HouseholdHighMpc => self.hh_high_mpc_deposits += delta,
            Account::Firm(s) => self.firm_deposits[s] += delta,
            Account::Government => self.gov_deposits += delta,
            Account::RestOfWorld => self.rest_of_world_deposits += delta,
            Account::CommercialBank => {
                // Retained interest/fee income lowers deposit liability, increasing bank equity 1:1
                self.bank_deposits_liab -= delta;
            }
            Account::CentralBank => {
                self.bank_reserves -= delta;
                self.cb_reserves_liab -= delta;
                self.bank_deposits_liab -= delta;
            }
        }
    }

    /// Settles cross-border goods at transaction FX. The firm deposit and bank reserve
    /// move against CB reserve and bank deposit liabilities. The CB holds the acquired
    /// foreign reserve as a claim on RestOfWorld, or spends it to settle imports.
    pub fn settle_trade(
        &mut self,
        from: Account,
        to: Account,
        requested: Money,
    ) -> Result<Money, LedgerError> {
        let (sector, export) = match (from, to) {
            (Account::RestOfWorld, Account::Firm(sector)) => (sector, true),
            (Account::Firm(sector), Account::RestOfWorld) => (sector, false),
            _ => return Err(LedgerError::InvalidTradeCounterparty),
        };
        let firm = self
            .firm_deposits
            .get(sector)
            .copied()
            .ok_or(LedgerError::InvalidTradeCounterparty)?;
        let mut settled = requested.max_zero();
        if !export {
            settled = settled
                .min(firm.max_zero())
                .min(self.cb_fx_reserve_asset.max_zero())
                .min(self.bank_reserves.max_zero());
        }
        let delta = if export { settled } else { -settled };
        let update = |balance: Money| {
            balance
                .checked_add(delta)
                .ok_or(LedgerError::ArithmeticOverflow)
        };
        let firm = update(firm)?;
        let deposits = update(self.bank_deposits_liab)?;
        let bank_reserves = update(self.bank_reserves)?;
        let cb_reserves = update(self.cb_reserves_liab)?;
        let fx_asset = update(self.cb_fx_reserve_asset)?;
        let fx_liability = update(self.rest_of_world_fx_liability)?;
        let trade_balance = update(self.cumulative_trade_balance)?;

        self.firm_deposits[sector] = firm;
        self.bank_deposits_liab = deposits;
        self.bank_reserves = bank_reserves;
        self.cb_reserves_liab = cb_reserves;
        self.cb_fx_reserve_asset = fx_asset;
        self.rest_of_world_fx_liability = fx_liability;
        self.cumulative_trade_balance = trade_balance;
        self.record_m1(if export { M1Source::Exports } else { M1Source::Imports }, Some(delta));
        Ok(settled)
    }

    /// Endogenous Commercial Bank Money Creation (McLeay, Radia & Thomas 2014).
    pub fn issue_endogenous_loan(
        &mut self,
        sector: usize,
        requested: Money,
        car_min: f64,
        lcr_min: f64,
    ) -> Money {
        self.try_issue_endogenous_loan(sector, requested, car_min, lcr_min)
            .unwrap_or(Money::ZERO)
    }

    pub(crate) fn try_issue_endogenous_loan(
        &mut self,
        sector: usize,
        requested: Money,
        car_min: f64,
        lcr_min: f64,
    ) -> Result<Money, LedgerError> {
        if requested.raw() <= 0 {
            return Ok(Money::ZERO);
        }
        let capacity = self.credit_capacity(
            car_min,
            lcr_min,
            1.0,
            CreditRegime::EndogenousDepositCreation,
        )?;
        self.post_loan(sector, requested.min(capacity).max_zero())
    }

    pub(crate) fn credit_capacity(
        &self,
        car_min: f64,
        lcr_min: f64,
        reserve_requirement: f64,
        regime: CreditRegime,
    ) -> Result<Money, LedgerError> {
        let loans = Self::checked_sum(self.bank_loans)?;
        let bank_equity = Self::checked_sum([self.bank_reserves, self.bank_gov_bonds, loans])?
            .checked_sub(self.bank_deposits_liab)
            .and_then(|equity| equity.checked_sub(self.bank_lolr_liab))
            .ok_or(LedgerError::ArithmeticOverflow)?
            .to_f64();
        let (_, current_rwa) = self.bank_car_components();
        let max_by_car = ((bank_equity / car_min.max(0.01)) - current_rwa).max(0.0);
        let max_by_lcr = ((self.bank_reserves.to_f64() / lcr_min.max(0.01))
            - self.bank_deposits_liab.to_f64())
        .max(0.0);
        let mut capacity = Money::checked_from_f64(max_by_car.min(max_by_lcr))
            .ok_or(LedgerError::ArithmeticOverflow)?;
        if regime == CreditRegime::ReserveConstrainedLoanableFunds {
            // Emergency advances satisfy liquidity needs but do not fund reserve-based origination.
            let owned_reserves = self
                .bank_reserves
                .checked_sub(self.bank_lolr_liab)
                .ok_or(LedgerError::ArithmeticOverflow)?
                .max_zero();
            let reserve_headroom = ((owned_reserves.raw() as f64)
                / reserve_requirement.clamp(0.02, 0.40)
                - self.bank_deposits_liab.raw() as f64)
                .floor();
            if reserve_headroom < capacity.raw() as f64 {
                capacity = Money::checked_from_rounded_raw(reserve_headroom.max(0.0))
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
        }
        Ok(capacity)
    }

    pub(crate) fn post_loan(
        &mut self,
        sector: usize,
        granted: Money,
    ) -> Result<Money, LedgerError> {
        if granted.raw() <= 0 {
            return Ok(Money::ZERO);
        }
        let loans = self.bank_loans[sector]
            .checked_add(granted)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let firm_deposits = self.firm_deposits[sector]
            .checked_add(granted)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let bank_deposits = self
            .bank_deposits_liab
            .checked_add(granted)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.bank_loans[sector] = loans;
        self.firm_deposits[sector] = firm_deposits;
        self.bank_deposits_liab = bank_deposits;
        self.record_m1(M1Source::LoanOriginations, Some(granted));
        Ok(granted)
    }

    pub(crate) fn payroll_revolver_balance(&self, sector: usize) -> Money {
        self.payroll_revolvers.as_ref().map_or(Money::ZERO, |balances| {
            balances[sector].min(self.bank_loans[sector]).max_zero()
        })
    }

    pub(crate) fn capital_loan_balance(&self, sector: usize) -> Result<Money, LedgerError> {
        Self::checked_sum(
            self.capital_loans
                .iter()
                .filter(|loan| loan.buyer == sector)
                .map(|loan| loan.principal),
        )
    }

    pub(crate) fn total_capital_loan_balance(&self) -> Result<Money, LedgerError> {
        Self::checked_sum(self.capital_loans.iter().map(|loan| loan.principal))
    }

    pub(crate) fn matured_capital_principal(&self, sector: usize, tick: u64) -> Result<Money, LedgerError> {
        Self::checked_sum(self.capital_loans.iter()
            .filter(|loan| loan.buyer == sector && loan.matures_at <= tick)
            .map(|loan| loan.principal))
    }

    pub(crate) fn write_off_matured_capital_principal(
        &mut self, sector: usize, tick: u64, grace: u64,
    ) -> Result<Money, LedgerError> {
        let Some(cutoff) = tick.checked_sub(grace) else { return Ok(Money::ZERO); };
        let loss = self.matured_capital_principal(sector, cutoff)?;
        if loss == Money::ZERO { return Ok(Money::ZERO); }
        let remaining = self.bank_loans[sector].checked_sub(loss)
            .filter(|balance| *balance >= Money::ZERO).ok_or(LedgerError::ArithmeticOverflow)?;
        let cumulative = self.cumulative_npl_writeoffs.checked_add(loss)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.capital_loans.retain(|loan| loan.buyer != sector || loan.matures_at > cutoff);
        self.bank_loans[sector] = remaining;
        self.cumulative_npl_writeoffs = cumulative;
        Ok(loss)
    }

    fn capital_loan_balance_saturating(&self, sector: usize) -> Money {
        self.capital_loan_balance(sector)
            .unwrap_or(self.bank_loans[sector])
            .min(self.bank_loans[sector])
            .max_zero()
    }

    pub(crate) fn post_capital_purchase(
        &mut self,
        buyer: usize,
        payments: [Money; NUM_SECTORS],
        advance: Money,
        matures_at: u64,
    ) -> Result<(), LedgerError> {
        if buyer >= NUM_SECTORS || advance.raw() < 0 || payments[buyer].raw() != 0 {
            return Err(LedgerError::ArithmeticOverflow);
        }
        if payments.iter().any(|payment| payment.raw() < 0) {
            return Err(LedgerError::ArithmeticOverflow);
        }
        let paid = Self::checked_sum(payments)?;
        if paid.raw() == 0 && advance.raw() == 0 {
            return Ok(());
        }
        // Validate arithmetic bounds before mutating any account balance.
        self.bank_loans[buyer]
            .checked_add(advance)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.bank_deposits_liab
            .checked_add(advance)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.firm_deposits[buyer]
            .checked_add(advance)
            .and_then(|deposits| deposits.checked_sub(paid))
            .ok_or(LedgerError::ArithmeticOverflow)?;
        for (seller, payment) in payments.into_iter().enumerate() {
            if payment.raw() > 0 {
                self.firm_deposits[seller]
                    .checked_add(payment)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
        }
        if advance.raw() > 0 {
            let granted = self.post_loan(buyer, advance)?;
            self.capital_loans.push(crate::capital::CapitalLoan {
                buyer,
                matures_at,
                principal: granted,
            });
        }
        for (seller, payment) in payments.into_iter().enumerate() {
            if payment.raw() > 0 {
                self.transfer_deposits(Account::Firm(buyer), Account::Firm(seller), payment);
            }
        }
        Ok(())
    }

    pub(crate) fn repay_capital_loans(
        &mut self,
        sector: usize,
        tick: u64,
        cash_budget: Money,
    ) -> Result<(Money, Money), LedgerError> {
        let mut available = cash_budget
            .min(self.firm_deposits[sector].max_zero())
            .max_zero();
        let mut scheduled_total = Money::ZERO;
        let mut total_paid = Money::ZERO;
        for idx in 0..self.capital_loans.len() {
            let (buyer, matures_at, principal) = {
                let loan = &self.capital_loans[idx];
                (loan.buyer, loan.matures_at, loan.principal)
            };
            if buyer != sector || principal.raw() <= 0 {
                continue;
            }
            let remaining_months = matures_at.saturating_sub(tick).saturating_add(1) as i128;
            let scheduled_raw = principal
                .raw()
                .checked_add(remaining_months - 1)
                .ok_or(LedgerError::ArithmeticOverflow)?
                / remaining_months;
            let scheduled = Money(scheduled_raw);
            scheduled_total = scheduled_total.checked_add(scheduled).ok_or(LedgerError::ArithmeticOverflow)?;
            let pay = scheduled
                .min(principal)
                .min(self.bank_loans[sector])
                .min(available)
                .min(self.firm_deposits[sector].max_zero())
                .max_zero();
            if pay.raw() > 0 {
                self.capital_loans[idx].principal -= pay;
                self.bank_loans[sector] -= pay;
                self.firm_deposits[sector] -= pay;
                self.bank_deposits_liab -= pay;
                self.record_m1(M1Source::LoanPrincipalRepayments, Some(-pay));
                available -= pay;
                total_paid = total_paid
                    .checked_add(pay)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
        }
        self.capital_loans.retain(|loan| loan.principal.raw() > 0);
        Ok((scheduled_total, total_paid))
    }

    pub(crate) fn post_payroll_loan(&mut self, sector: usize, amount: Money) -> Result<Money, LedgerError> {
        if amount <= Money::ZERO {
            return Ok(Money::ZERO);
        }
        let balance = self.payroll_revolver_balance(sector).checked_add(amount)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let granted = self.post_loan(sector, amount)?;
        self.payroll_revolvers.get_or_insert([Money::ZERO; NUM_SECTORS])[sector] = balance;
        Ok(granted)
    }

    pub fn repay_loan(&mut self, sector: usize, amount: Money) -> Money {
        self.repay_loan_preserving_payroll(sector, amount, Money::ZERO)
    }

    pub(crate) fn repay_loan_preserving_payroll(
        &mut self,
        sector: usize,
        amount: Money,
        protected_payroll: Money,
    ) -> Money {
        let revolver_balance = self.payroll_revolver_balance(sector);
        let protected_revolver = protected_payroll.max_zero().min(revolver_balance);
        let protected_capital = self.capital_loan_balance_saturating(sector);
        let protected = (protected_revolver + protected_capital).min(self.bank_loans[sector]);
        let pay = amount
            .min(self.bank_loans[sector] - protected)
            .min(self.firm_deposits[sector].max_zero())
            .max_zero();
        if pay.raw() > 0 {
            if let Some(balances) = &mut self.payroll_revolvers {
                let repayable = revolver_balance - protected_revolver;
                balances[sector] = revolver_balance - pay.min(repayable);
            }
            self.bank_loans[sector] -= pay;
            self.firm_deposits[sector] -= pay;
            self.bank_deposits_liab -= pay;
            self.record_m1(M1Source::LoanPrincipalRepayments, Some(-pay));
        }
        pay
    }

    pub fn issue_gov_bonds(&mut self, amount: Money, monetize_share: f64) {
        self.issue_gov_bonds_with_source(amount, monetize_share, M1Source::CentralBankGovernmentBonds);
    }

    pub(crate) fn issue_helicopter_bonds(&mut self, amount: Money) {
        self.issue_gov_bonds_with_source(amount, 1.0, M1Source::HelicopterFinancing);
    }

    fn issue_gov_bonds_with_source(&mut self, amount: Money, monetize_share: f64, cb_source: M1Source) {
        if amount.raw() <= 0 {
            return;
        }
        let to_cb = amount.mul_rate(monetize_share.clamp(0.0, 1.0));
        let to_bank = amount - to_cb;

        if to_bank.raw() > 0 {
            let opening = self.gov_deposits;
            self.bank_gov_bonds += to_bank;
            self.gov_bonds_liab += to_bank;
            self.gov_deposits += to_bank;
            self.bank_deposits_liab += to_bank;
            self.record_m1(M1Source::BankGovernmentBonds, self.gov_deposits.checked_sub(opening));
        }
        if to_cb.raw() > 0 {
            let opening = self.gov_deposits;
            self.cb_gov_bonds += to_cb;
            self.gov_bonds_liab += to_cb;
            self.bank_reserves += to_cb;
            self.cb_reserves_liab += to_cb;
            self.gov_deposits += to_cb;
            self.bank_deposits_liab += to_cb;
            self.record_m1(cb_source, self.gov_deposits.checked_sub(opening));
        }
    }

    /// Retires outstanding sovereign debt using surplus Treasury deposits (TGA).
    /// Commercial bank holdings are retired first; central bank holdings are retired
    /// only above the reserve-requirement floor so bank reserves stay healthy.
    pub fn redeem_gov_bonds(
        &mut self,
        requested: Money,
        min_reserve_ratio: f64,
    ) -> Result<Money, LedgerError> {
        let avail = requested
            .max_zero()
            .min(self.gov_deposits.max_zero())
            .min(self.gov_bonds_liab.max_zero());
        if avail.raw() <= 0 {
            return Ok(Money::ZERO);
        }

        let to_bank = avail.min(self.bank_gov_bonds.max_zero());
        if to_bank.raw() > 0 {
            let new_bank_bonds = self
                .bank_gov_bonds
                .checked_sub(to_bank)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let new_gov_liab = self
                .gov_bonds_liab
                .checked_sub(to_bank)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let new_gov_dep = self
                .gov_deposits
                .checked_sub(to_bank)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let new_bank_dep = self
                .bank_deposits_liab
                .checked_sub(to_bank)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            self.bank_gov_bonds = new_bank_bonds;
            self.gov_bonds_liab = new_gov_liab;
            self.gov_deposits = new_gov_dep;
            self.bank_deposits_liab = new_bank_dep;
            self.record_m1(M1Source::BankGovernmentBondRedemptions, Some(-to_bank));
        }

        let min_reserves = self
            .bank_deposits_liab
            .mul_rate(min_reserve_ratio.clamp(0.0, 0.5));
        let excess_reserves = self
            .bank_reserves
            .checked_sub(min_reserves)
            .ok_or(LedgerError::ArithmeticOverflow)?
            .max_zero();
        let remaining = avail - to_bank;
        let to_cb = remaining
            .min(self.cb_gov_bonds.max_zero())
            .min(excess_reserves)
            .min(self.cb_reserves_liab.max_zero());
        if to_cb.raw() > 0 {
            let new_cb_bonds = self
                .cb_gov_bonds
                .checked_sub(to_cb)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let new_gov_liab = self
                .gov_bonds_liab
                .checked_sub(to_cb)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let new_bank_res = self
                .bank_reserves
                .checked_sub(to_cb)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let new_cb_res = self
                .cb_reserves_liab
                .checked_sub(to_cb)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let new_gov_dep = self
                .gov_deposits
                .checked_sub(to_cb)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let new_bank_dep = self
                .bank_deposits_liab
                .checked_sub(to_cb)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            self.cb_gov_bonds = new_cb_bonds;
            self.gov_bonds_liab = new_gov_liab;
            self.bank_reserves = new_bank_res;
            self.cb_reserves_liab = new_cb_res;
            self.gov_deposits = new_gov_dep;
            self.bank_deposits_liab = new_bank_dep;
            self.record_m1(M1Source::CentralBankGovernmentBondRedemptions, Some(-to_cb));
        }

        to_bank
            .checked_add(to_cb)
            .ok_or(LedgerError::ArithmeticOverflow)
    }

    pub fn extend_lolr_liquidity(&mut self, amount: Money, cap_share: f64) -> Money {
        self.try_extend_lolr_liquidity(amount, cap_share)
            .unwrap_or(Money::ZERO)
    }

    pub(crate) fn try_extend_lolr_liquidity(
        &mut self,
        amount: Money,
        cap_share: f64,
    ) -> Result<Money, LedgerError> {
        let loans = Self::checked_sum(self.bank_loans)?;
        let cap = Self::checked_sum([self.bank_reserves, self.bank_gov_bonds, loans])?
            .checked_mul_rate(cap_share.clamp(0.0, 1.0))
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let headroom = cap
            .checked_sub(self.bank_lolr_liab)
            .ok_or(LedgerError::ArithmeticOverflow)?
            .max_zero();
        let granted = amount.min(headroom).max_zero();
        if granted.raw() == 0 {
            return Ok(granted);
        }
        let cb_advance = self
            .cb_lolr_asset
            .checked_add(granted)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let bank_debt = self
            .bank_lolr_liab
            .checked_add(granted)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let bank_reserves = self
            .bank_reserves
            .checked_add(granted)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let cb_reserves = self
            .cb_reserves_liab
            .checked_add(granted)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.cb_lolr_asset = cb_advance;
        self.bank_lolr_liab = bank_debt;
        self.bank_reserves = bank_reserves;
        self.cb_reserves_liab = cb_reserves;
        Ok(granted)
    }

    /// Writes off non-performing firm debt against commercial bank equity cleanly.
    /// Since `bank_loans` enters `firms_net` negatively and `bank_net` positively,
    /// symmetric cancellation preserves exact `net_financial_assets == 0_i128`.
    pub fn write_off_loan(&mut self, sector: usize, amount: Money) -> Money {
        let equity_cushion = (self.bank_equity() - Money::from_f64(2.0)).max_zero();
        self.write_off_insolvent_loan(sector, amount.min(equity_cushion))
            .unwrap_or(Money::ZERO)
    }

    pub(crate) fn write_off_payroll_principal(
        &mut self,
        sector: usize,
        amount: Money,
    ) -> Result<Money, LedgerError> {
        let writeoff = amount.min(self.payroll_revolver_balance(sector));
        if writeoff == Money::ZERO {
            return Ok(Money::ZERO);
        }
        let cumulative = self.cumulative_npl_writeoffs.checked_add(writeoff)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.payroll_revolvers.as_mut().expect("positive payroll principal")[sector] -= writeoff;
        self.bank_loans[sector] -= writeoff;
        self.cumulative_npl_writeoffs = cumulative;
        Ok(writeoff)
    }

    pub(crate) fn write_off_insolvent_loan(
        &mut self,
        sector: usize,
        amount: Money,
    ) -> Result<Money, LedgerError> {
        let writeoff = amount.min(self.bank_loans[sector]).max_zero();
        let remaining = self.bank_loans[sector]
            .checked_sub(writeoff)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let cumulative = self
            .cumulative_npl_writeoffs
            .checked_add(writeoff)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        self.bank_loans[sector] = remaining;
        let revolver_balance = self
            .payroll_revolvers
            .as_ref()
            .map_or(Money::ZERO, |balances| balances[sector].max_zero());
        let capital_balance = self.capital_loan_balance(sector)?;
        let tracked = revolver_balance
            .checked_add(capital_balance)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let mut excess = tracked
            .checked_sub(remaining)
            .ok_or(LedgerError::ArithmeticOverflow)?
            .max_zero();
        if excess.raw() > 0 {
            if let Some(balances) = &mut self.payroll_revolvers {
                let cut = excess.min(balances[sector].max_zero());
                balances[sector] -= cut;
                excess -= cut;
            }
            if excess.raw() > 0 {
                for loan in &mut self.capital_loans {
                    if loan.buyer != sector || excess.raw() == 0 {
                        continue;
                    }
                    let cut = excess.min(loan.principal);
                    loan.principal -= cut;
                    excess -= cut;
                }
                self.capital_loans.retain(|loan| loan.principal.raw() > 0);
            }
        }
        self.cumulative_npl_writeoffs = cumulative;
        Ok(writeoff)
    }

    pub fn total_loans(&self) -> Money {
        self.bank_loans
            .iter()
            .copied()
            .fold(Money::ZERO, |a, b| a + b)
    }

    /// Private M1 deposits held by households and domestic non-financial firms (excluding Treasury TGA).
    pub fn private_money_supply_m1(&self) -> Money {
        let firms = self
            .firm_deposits
            .iter()
            .copied()
            .fold(Money::ZERO, |a, b| a + b);
        self.hh_low_mpc_deposits + self.hh_high_mpc_deposits + firms
    }

    /// Treasury General Account (government deposits held inside the banking system).
    pub fn treasury_tga(&self) -> Money {
        self.gov_deposits
    }

    /// Broad domestic deposits including Treasury TGA (`private_money_supply_m1() + treasury_tga()`).
    pub fn total_money_supply_m1(&self) -> Money {
        self.private_money_supply_m1() + self.gov_deposits
    }

    pub fn bank_total_assets(&self) -> Money {
        self.bank_reserves + self.bank_gov_bonds + self.total_loans()
    }

    pub fn bank_equity(&self) -> Money {
        self.bank_total_assets() - self.bank_deposits_liab - self.bank_lolr_liab
    }

    /// Fractional capital adequacy ratio; `0.08` means 8 percent.
    pub fn bank_car(&self) -> f64 {
        let (equity, rwa) = self.bank_car_components();
        equity / rwa
    }

    /// Basel-style capital adequacy inputs in currency units. Loans receive a
    /// 100% risk weight, sovereign bonds 20%, and reserves 0%. Only a tiny
    /// denominator epsilon guards the mathematically undefined zero-RWA case.
    pub fn bank_car_components(&self) -> (f64, f64) {
        let loans = self.total_loans().to_f64().max(0.0);
        let bonds = self.bank_gov_bonds.to_f64().max(0.0);
        let rwa = (loans + 0.20 * bonds).max(1e-6);
        (self.bank_equity().to_f64(), rwa)
    }

    /// Tier-1 leverage ratio: bank equity divided by unweighted total assets.
    /// The signed numerator preserves insolvency information.
    pub fn bank_leverage_ratio(&self) -> f64 {
        let (equity, assets) = self.bank_leverage_components();
        equity / assets
    }

    pub fn bank_leverage_components(&self) -> (f64, f64) {
        (
            self.bank_equity().to_f64(),
            self.bank_total_assets().to_f64().max(1e-6),
        )
    }

    pub fn household_deposits(&self, household: Account) -> Money {
        match household {
            Account::HouseholdLowMpc => self.hh_low_mpc_deposits,
            Account::HouseholdHighMpc => self.hh_high_mpc_deposits,
            _ => Money::ZERO,
        }
    }

    pub fn household_equity_wealth(&self, household: Account) -> Money {
        let row = match household {
            Account::HouseholdLowMpc => Some(0),
            Account::HouseholdHighMpc => Some(1),
            _ => None,
        };
        row.map(|h| {
            self.hh_equity_holdings[h]
                .iter()
                .copied()
                .fold(Money::ZERO, |a, b| a + b)
        })
        .unwrap_or(Money::ZERO)
    }

    pub fn household_financial_wealth(&self, household: Account) -> Money {
        self.household_deposits(household) + self.household_equity_wealth(household)
    }

    pub fn total_household_financial_wealth(&self) -> Money {
        self.household_financial_wealth(Account::HouseholdLowMpc)
            + self.household_financial_wealth(Account::HouseholdHighMpc)
    }

    /// Issue equity to a household against a deposit payment to the issuer.
    /// The security claim and issuer liability are an exact matched pair.
    pub fn issue_equity(&mut self, sector: usize, household: Account, requested: Money) -> Money {
        let slot = match household {
            Account::HouseholdLowMpc => 0,
            Account::HouseholdHighMpc => 1,
            _ => return Money::ZERO,
        };
        let paid = requested
            .max_zero()
            .min(self.household_deposits(household).max_zero());
        if paid.raw() == 0 {
            return paid;
        }
        self.adjust_deposit(household, -paid);
        self.firm_deposits[sector] += paid;
        self.hh_equity_holdings[slot][sector] += paid;
        self.firm_equity_liab[sector] += paid;
        self.tick_flow_imbalance += -paid + paid;
        paid
    }

    /// Transfer a household security claim for a settled deposit payment.
    pub fn trade_equity(
        &mut self,
        sector: usize,
        buyer: Account,
        seller: Account,
        amount: Money,
    ) -> Money {
        let slot = |a| match a {
            Account::HouseholdLowMpc => Some(0),
            Account::HouseholdHighMpc => Some(1),
            _ => None,
        };
        let (Some(b), Some(s)) = (slot(buyer), slot(seller)) else {
            return Money::ZERO;
        };
        let settled = amount.max_zero().min(self.hh_equity_holdings[s][sector]);
        let settled = settled.min(self.household_deposits(buyer).max_zero());
        if settled.raw() == 0 || b == s {
            return Money::ZERO;
        }
        self.hh_equity_holdings[s][sector] -= settled;
        self.hh_equity_holdings[b][sector] += settled;
        self.adjust_deposit(buyer, -settled);
        self.adjust_deposit(seller, settled);
        self.tick_flow_imbalance += -settled + settled;
        settled
    }

    /// Mark household shares and issuer liabilities to the new market price.
    /// No cash is created or transferred by a capital gain or loss.
    pub fn revalue_equity(&mut self, old_price: f64, new_price: f64) {
        if !old_price.is_finite() || old_price <= 0.0 || !new_price.is_finite() || new_price < 0.0 {
            return;
        }
        let ratio = new_price / old_price;
        for s in 0..NUM_SECTORS {
            for h in 0..2 {
                self.hh_equity_holdings[h][s] = self.hh_equity_holdings[h][s]
                    .checked_mul_rate(ratio)
                    .unwrap_or(self.hh_equity_holdings[h][s]);
            }
            // Aggregate shares are issuer claims; this assignment also reconciles
            // any rounding from fixed-point per-holder revaluation exactly.
            self.firm_equity_liab[s] =
                self.hh_equity_holdings[0][s] + self.hh_equity_holdings[1][s];
        }
    }

    pub fn bank_lcr(&self) -> f64 {
        self.bank_reserves.to_f64() / self.bank_deposits_liab.to_f64().max(1e-6)
    }

    pub(crate) fn checked_sum(values: impl IntoIterator<Item = Money>) -> Result<Money, LedgerError> {
        values.into_iter().try_fold(Money::ZERO, |total, value| {
            total
                .checked_add(value)
                .ok_or(LedgerError::ArithmeticOverflow)
        })
    }

    fn deposit_difference(&self) -> Result<Money, LedgerError> {
        Self::checked_sum(
            [
                self.hh_low_mpc_deposits,
                self.hh_high_mpc_deposits,
                self.gov_deposits,
                self.rest_of_world_deposits,
            ]
            .into_iter()
            .chain(self.firm_deposits),
        )?
        .checked_sub(self.bank_deposits_liab)
        .ok_or(LedgerError::ArithmeticOverflow)
    }

    /// Aggregate lender receivables and borrower payables from the same bilateral claims.
    pub fn interfirm_claims(&self) -> Result<(Money, Money), LedgerError> {
        let mut receivables = [Money::ZERO; NUM_SECTORS];
        let mut payables = [Money::ZERO; NUM_SECTORS];
        for (lender, row) in self.interfirm_loans.iter().enumerate() {
            receivables[lender] = Self::checked_sum(row.iter().copied())?;
        }
        for (borrower, payable) in payables.iter_mut().enumerate() {
            *payable = Self::checked_sum(self.interfirm_loans.iter().map(|row| row[borrower]))?;
        }
        Ok((Self::checked_sum(receivables)?, Self::checked_sum(payables)?))
    }

    /// Consolidated net financial assets in exact micro-units. Firm debt and bank loans
    /// share one balance and cancel. Remaining items are matched to their counterparties.
    pub fn net_financial_assets_raw(&self) -> Result<i128, LedgerError> {
        let reserves = self
            .bank_reserves
            .checked_sub(self.cb_reserves_liab)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let bonds = self
            .bank_gov_bonds
            .checked_add(self.cb_gov_bonds)
            .and_then(|assets| assets.checked_sub(self.gov_bonds_liab))
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let advances = self
            .cb_lolr_asset
            .checked_sub(self.bank_lolr_liab)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let foreign_reserves = self
            .cb_fx_reserve_asset
            .checked_sub(self.rest_of_world_fx_liability)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let equity_assets = Self::checked_sum(self.hh_equity_holdings.into_iter().flatten())?;
        let equity_liabs = Self::checked_sum(self.firm_equity_liab)?;
        let equity_net = equity_assets
            .checked_sub(equity_liabs)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let net = Self::checked_sum([
            self.deposit_difference()?,
            reserves,
            bonds,
            advances,
            foreign_reserves,
            equity_net,
        ])?;
        if self.interfirm_loans == [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS] {
            return Ok(net.raw());
        }
        let (interfirm_assets, interfirm_liabs) = self.interfirm_claims()?;
        let interfirm_net = interfirm_assets
            .checked_sub(interfirm_liabs)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        Ok(net
            .checked_add(interfirm_net)
            .ok_or(LedgerError::ArithmeticOverflow)?
            .raw())
    }

    /// EXACT integer conservation assertion (`== 0_i128` — zero floating-point epsilon!).
    pub fn assert_exact_conservation(&self) -> Result<(), LedgerError> {
        let net_raw = self.net_financial_assets_raw()?;
        if net_raw != 0 {
            return Err(LedgerError::BalanceSheetViolation { net_raw });
        }

        let dep_diff = self.deposit_difference()?;
        if dep_diff.raw() != 0 {
            return Err(LedgerError::DepositIdentityViolation {
                diff_raw: dep_diff.raw(),
            });
        }

        if self.tick_flow_imbalance.raw() != 0 {
            return Err(LedgerError::TransactionFlowViolation {
                flow_raw: self.tick_flow_imbalance.raw(),
            });
        }
        Ok(())
    }
}
