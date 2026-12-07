use crate::demographics::{DemographicsMetrics, DemographicsState};
use crate::ecology::{EcologyMetrics, EcologyState};
use crate::finance::{FinanceState, FinanceStepInput, FinanceStepMetrics};
use crate::fixed::Money;
use crate::marxian::{MarxianMetrics, compute_marxian_metrics};
use crate::meso::{MesoFeedbackConfig, MesoStress, replay_macro_stress};
use crate::physics::{
    BankResolutionRegime, BudgetConstraint, InterestRateClosure, MonetaryPolicyRule, NominalAnchor, PhysicsPreset, PriceRegime, TechRegime, WageRegime, WorldPhysics,
};
use crate::policy::{InstitutionalCosts, PolicyPrimitives, compute_institutional_costs};
use crate::politics::{PoliticsMetrics, PoliticsState, PoliticsStepInput};
use crate::sectors::{KlemsTechnology, NUM_SECTORS, SectorId, TechStepMetrics};
use crate::sfc::{Account, LedgerError, SfcLedger};
use crate::spatial::{SpatialEconomyGraph, SpatialStepMetrics};
use serde::{Deserialize, Serialize};

// Unit benchmark prices express the volume measure in base-period currency.
const BASE_OUTPUTS: [f64; NUM_SECTORS] = [
    32.0, 24.0, 22.0, 26.0, 28.0, 22.0, 36.0, 28.0, 24.0, 18.0, 26.0, 24.0,
];
const BASE_PRICES: [f64; NUM_SECTORS] = [1.0; NUM_SECTORS];
const FIXED_CAPITAL_DEPRECIATION: f64 = 0.008;
const CALIBRATION_INDUSTRIES: [SectorId; 6] = [
    SectorId::FossilEnergy,
    SectorId::CleanPower,
    SectorId::MiningMetallurgy,
    SectorId::HeavyMachinery,
    SectorId::Chemicals,
    SectorId::ConsumerMfg,
];
/// Initially issued equity represents 10% of replacement capital; the market
/// capitalization of that listed tranche is grossed up by this float share.
const LISTED_EQUITY_FLOAT_SHARE: f64 = 0.10;
/// Share of an otherwise approved new advance funded during FinancialPanic.
const FINANCIAL_PANIC_APPROVAL_SHARE: f64 = 0.75;
const FIRM_CASH_BUFFER_SHARE: f64 = 0.20;
const FIRM_REPAYMENT_SURPLUS_SHARE: f64 = 0.15;
const MAX_COUNTERCYCLICAL_CAPITAL_BUFFER: f64 = 0.025;
const IMPORT_PRICE_ELASTICITY: f64 = 0.85;

fn countercyclical_capital_buffer(debt_gdp: f64, reference: f64) -> f64 {
    if reference == 0.0 {
        return 0.0;
    }
    let excess = debt_gdp - reference;
    MAX_COUNTERCYCLICAL_CAPITAL_BUFFER * ((excess - 0.02) / (0.10 - 0.02)).clamp(0.0, 1.0)
}

fn benchmark_outputs() -> [f64; NUM_SECTORS] {
    BASE_OUTPUTS
}

fn replacement_investment_rates() -> [f64; NUM_SECTORS] { [FIXED_CAPITAL_DEPRECIATION; NUM_SECTORS] }
fn empty_reference_capital() -> [f64; NUM_SECTORS] { [0.0; NUM_SECTORS] }

fn paid_delivery_share(bill: Money, paid: Money) -> f64 {
    if bill > Money::ZERO { paid.to_f64() / bill.to_f64() } else { 0.0 }
}

fn post_helicopter_transfer(ledger: &mut SfcLedger, amount: Money, policy: &PolicyPrimitives) {
    let household_share = policy.share_labor + policy.share_capital;
    let high_mpc_share = if household_share > 0.0 {
        policy.share_labor / household_share
    } else {
        0.5
    };
    let high_mpc_amount = amount.mul_rate(high_mpc_share);
    ledger.issue_helicopter_bonds(amount);
    ledger.transfer_deposits(Account::Government, Account::HouseholdHighMpc, high_mpc_amount);
    ledger.transfer_deposits(Account::Government, Account::HouseholdLowMpc, amount - high_mpc_amount);
}

fn new_interpretation_melt(nominal_value_added: f64, current_living_labor: f64) -> f64 {
    if nominal_value_added.is_finite() && current_living_labor.is_finite()
        && nominal_value_added > 0.0 && current_living_labor > 0.0 {
        (nominal_value_added / current_living_labor).clamp(0.0, 1_000_000.0)
    } else { 0.0 }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HouseholdBasket {
    pub cpi_weights: [f64; NUM_SECTORS],
    pub high_mpc_weights: [f64; NUM_SECTORS],
    pub low_mpc_weights: [f64; NUM_SECTORS],
}

impl Default for HouseholdBasket {
    fn default() -> Self {
        let basket = |necessities| {
            SectorId::ALL.map(|sector| {
                if sector.is_necessity() { necessities / 3.0 } else { (1.0 - necessities) / 9.0 }
            })
        };
        Self {
            cpi_weights: basket(0.52),
            high_mpc_weights: basket(0.60),
            low_mpc_weights: basket(0.24),
        }
    }
}

impl HouseholdBasket {
    fn validate(&self) -> Result<(), String> {
        for weights in [&self.cpi_weights, &self.high_mpc_weights, &self.low_mpc_weights] {
            if weights.iter().any(|value| !(0.0..=1.0).contains(value))
                || (weights.iter().sum::<f64>() - 1.0).abs() > 1e-8
            {
                return Err("each household basket must contain nonnegative weights summing to one".into());
            }
        }
        for weights in [&self.high_mpc_weights, &self.low_mpc_weights] {
            if [true, false].into_iter().any(|group| {
                !SectorId::ALL.iter().zip(weights).any(|(sector, weight)| {
                    sector.is_necessity() == group && *weight > 0.0
                })
            }) {
                return Err("each MPC basket must include necessities and discretionary goods".into());
            }
        }
        Ok(())
    }

    fn category_share(weights: &[f64; NUM_SECTORS], necessities: bool) -> f64 {
        SectorId::ALL.iter().zip(weights)
            .filter_map(|(sector, weight)| (sector.is_necessity() == necessities).then_some(weight))
            .sum()
    }

    fn spending_shares(weights: &[f64; NUM_SECTORS], necessity_share: f64) -> [f64; NUM_SECTORS] {
        let required = Self::category_share(weights, true);
        let discretionary = Self::category_share(weights, false);
        std::array::from_fn(|s| {
            if SectorId::ALL[s].is_necessity() {
                weights[s] * necessity_share / required
            } else {
                weights[s] * (1.0 - necessity_share) / discretionary
            }
        })
    }

    fn price_index(&self, prices: &[f64; NUM_SECTORS]) -> f64 {
        self.cpi_weights.iter().zip(prices).map(|(weight, price)| weight * price).sum()
    }
}

/// A one-product-per-industry aggregation of a supply-use benchmark, in
/// common reference-period currency. All axes use `SectorId::ALL` order.
/// Intermediate-use rows are supplying products and columns are using industries.
/// Imports enter intermediate use in the simulation closure.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationTable {
    /// Record source release, geography, period, units, and sector concordance.
    pub provenance: String,
    pub gross_output: [f64; NUM_SECTORS],
    pub intermediate_use: [[f64; NUM_SECTORS]; NUM_SECTORS],
    pub imports: [f64; NUM_SECTORS],
    pub exports: [f64; NUM_SECTORS],
    pub domestic_final_use: [f64; NUM_SECTORS],
    pub value_added: [f64; NUM_SECTORS],
    pub household_basket: HouseholdBasket,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RasDiagnostics {
    pub iterations: usize,
    pub max_margin_error: f64,
    pub tolerance: f64,
}

impl CalibrationTable {
    /// SocioSim's stylized 12-sector reference-month benchmark. The OECD and BLS
    /// links identify the external table conventions, while the project supplies
    /// the numerical fixture and its twelve-sector aggregation.
    pub fn benchmark() -> Self {
        let tech = KlemsTechnology::oecd_calibrated_default();
        let trade = TradeProfile::default();
        let intermediate_use = tech.a_matrix.map(|row| {
            std::array::from_fn(|user| row[user] * BASE_OUTPUTS[user])
        });
        let imports = std::array::from_fn(|s| {
            intermediate_use[s].iter().sum::<f64>() * trade.import_share[s]
        });
        let exports = std::array::from_fn(|s| BASE_OUTPUTS[s] * trade.export_share[s]);
        let domestic_final_use = std::array::from_fn(|s| {
            BASE_OUTPUTS[s] + imports[s] - exports[s] - intermediate_use[s].iter().sum::<f64>()
        });
        let value_added = std::array::from_fn(|s| {
            BASE_OUTPUTS[s] - intermediate_use.iter().map(|row| row[s]).sum::<f64>()
        });
        Self {
            provenance: concat!(
                "SocioSim 12-sector stylized benchmark, model reference month at unit prices, ",
                "model currency, no geography. IO/SUT reporting conventions: OECD 2025 harmonized ",
                "IOT (https://www.oecd.org/en/data/datasets/input-output-tables.html) and OECD SUT ",
                "(https://www.oecd.org/en/data/datasets/supply-and-use-tables.html). ",
                "CPI weighting convention: BLS relative importance ",
                "(https://www.bls.gov/cpi/tables/relative-importance/). ",
                "Model coefficients, external shares and household weights are synthetic."
            ).into(),
            gross_output: BASE_OUTPUTS,
            intermediate_use,
            imports,
            exports,
            domestic_final_use,
            value_added,
            household_basket: HouseholdBasket::default(),
        }
    }

    /// Iterative proportional fitting preserves the support of the seed IO
    /// matrix and enforces both the product and industry SUT balances.
    pub fn balance_ras(&mut self) -> Result<RasDiagnostics, String> {
        self.household_basket.validate()?;
        if self.provenance.trim().is_empty()
            || self.gross_output.iter().any(|v| !v.is_finite() || *v <= 0.0)
            || [&self.imports, &self.exports, &self.domestic_final_use, &self.value_added]
                .into_iter().chain(self.intermediate_use.iter())
                .flatten().any(|v| !v.is_finite() || *v < 0.0)
        {
            return Err("the benchmark needs provenance, positive output and finite nonnegative uses".into());
        }
        let product_margin: [f64; NUM_SECTORS] = std::array::from_fn(|s| {
            self.gross_output[s] + self.imports[s] - self.exports[s] - self.domestic_final_use[s]
        });
        let industry_margin: [f64; NUM_SECTORS] = std::array::from_fn(|s| {
            self.gross_output[s] - self.value_added[s]
        });
        let tolerance = 1e-10 * self.gross_output.iter().copied().fold(1.0, f64::max);
        if (product_margin.iter().sum::<f64>() - industry_margin.iter().sum::<f64>()).abs() > tolerance
            || (0..NUM_SECTORS).any(|s| {
                !product_margin[s].is_finite()
                    || product_margin[s] < -tolerance
                    || industry_margin[s] < 0.0
                    || self.value_added[s] <= 0.0
                    || self.exports[s] > self.gross_output[s]
                    || self.imports[s] > product_margin[s] + tolerance
            })
        {
            return Err("SUT margins are inconsistent with domestic output and intermediate imports".into());
        }
        let product_margin = product_margin.map(|value| value.max(0.0));
        let mut matrix = self.intermediate_use;
        let max_error = |matrix: &[[f64; NUM_SECTORS]; NUM_SECTORS]| {
            (0..NUM_SECTORS).map(|s| {
                let row = matrix[s].iter().sum::<f64>();
                let col = matrix.iter().map(|row| row[s]).sum::<f64>();
                (row - product_margin[s]).abs().max((col - industry_margin[s]).abs())
            }).fold(0.0, f64::max)
        };
        let scale = |total: f64, target: f64| {
            if target == 0.0 {
                Ok(0.0)
            } else if total > 0.0 && total.is_finite() && (target / total).is_finite() {
                Ok(target / total)
            } else {
                Err("the seed IO matrix has no support for a positive SUT margin".to_owned())
            }
        };
        for iterations in 0..=1_000 {
            let max_margin_error = max_error(&matrix);
            if max_margin_error <= tolerance {
                self.intermediate_use = matrix;
                return Ok(RasDiagnostics { iterations, max_margin_error, tolerance });
            }
            for (row, target) in matrix.iter_mut().zip(product_margin) {
                let factor = scale(row.iter().sum(), target)?;
                row.iter_mut().for_each(|cell| *cell *= factor);
            }
            for (s, target) in industry_margin.into_iter().enumerate() {
                let factor = scale(matrix.iter().map(|row| row[s]).sum(), target)?;
                matrix.iter_mut().for_each(|row| row[s] *= factor);
            }
        }
        Err("RAS did not reconcile the benchmark margins within 1,000 iterations".into())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TradeProfile {
    pub(crate) import_share: [f64; NUM_SECTORS],
    pub(crate) export_share: [f64; NUM_SECTORS],
}

impl Default for TradeProfile {
    fn default() -> Self {
        Self {
            import_share: [0.04, 0.22, 0.02, 0.19, 0.15, 0.18, 0.06, 0.02, 0.08, 0.15, 0.00, 0.05],
            export_share: [0.08, 0.06, 0.02, 0.09, 0.12, 0.09, 0.14, 0.00, 0.10, 0.13, 0.01, 0.05],
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ExternalTradeMetrics {
    pub exports: f64,
    pub imports: f64,
    pub trade_balance: f64,
    pub fx_reserves: f64,
    /// Domestic-currency units per reference foreign-currency unit.
    pub exchange_rate: f64,
    pub import_price_index: f64,
    #[serde(default)]
    pub real_exchange_rate: f64,
    #[serde(default)]
    pub effective_import_share: f64,
}

impl Default for ExternalTradeMetrics {
    fn default() -> Self {
        Self {
            exports: 0.0,
            imports: 0.0,
            trade_balance: 0.0,
            fx_reserves: 0.0,
            exchange_rate: 1.0,
            import_price_index: 1.0,
            real_exchange_rate: 1.0,
            effective_import_share: 0.0,
        }
    }
}

pub(crate) fn benchmark_value_added(
    tech: &KlemsTechnology,
    reference_outputs: &[f64; NUM_SECTORS],
) -> f64 {
    reference_outputs.iter().enumerate().map(|(user, output)| {
        output * (1.0 - tech.a_matrix.iter().map(|row| row[user]).sum::<f64>())
    }).sum()
}

/// External climate, geopolitical, financial, or technological stress scenarios
/// used to stress-test policies, OGAS linear planning, and LLMs without cheating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ExogenousShock {
    #[default]
    None,
    AgriDrought,
    EnergyEmbargo,
    FinancialPanic,
    AiAutomationSurge,
    GlobalRecession,
    GlobalSupplyChainShock,
}

impl ExogenousShock {
    pub const ALL: [ExogenousShock; 7] = [
        ExogenousShock::None,
        ExogenousShock::AgriDrought,
        ExogenousShock::EnergyEmbargo,
        ExogenousShock::FinancialPanic,
        ExogenousShock::AiAutomationSurge,
        ExogenousShock::GlobalRecession,
        ExogenousShock::GlobalSupplyChainShock,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            ExogenousShock::None => "常态平稳",
            ExogenousShock::AgriDrought => "产粮区大旱",
            ExogenousShock::EnergyEmbargo => "能源禁运断供",
            ExogenousShock::FinancialPanic => "明斯基金融恐慌",
            ExogenousShock::AiAutomationSurge => "AI 自动化浪潮",
            ExogenousShock::GlobalRecession => "全球衰退外需萎缩",
            ExogenousShock::GlobalSupplyChainShock => "国际供应链与输入性通胀",
        }
    }

    pub fn recovery_months(self) -> u64 {
        match self {
            Self::None => 0,
            Self::AgriDrought => 3,
            Self::EnergyEmbargo | Self::GlobalSupplyChainShock => 4,
            Self::FinancialPanic | Self::AiAutomationSurge | Self::GlobalRecession => 6,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AblationConfig {
    pub enable_reform_costs: bool,
    pub enable_downward_wage_rigidity: bool,
    pub enable_endogenous_bank_credit: bool,
    pub enable_workplace_democracy_tfp: bool,
    pub enable_capital_deepening_trpf: bool,
    pub enable_financial_accelerator: bool,
    pub enable_demographics: bool,
    pub enable_ecology: bool,
    pub enable_politics: bool,
}

impl Default for AblationConfig {
    fn default() -> Self {
        Self {
            enable_reform_costs: true,
            enable_downward_wage_rigidity: true,
            enable_endogenous_bank_credit: true,
            enable_workplace_democracy_tfp: true,
            enable_capital_deepening_trpf: true,
            enable_financial_accelerator: true,
            enable_demographics: true,
            enable_ecology: true,
            enable_politics: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldState {
    pub tick: u64,
    pub world_seed: u64,
    #[serde(default)]
    pub world_physics: WorldPhysics,
    /// Absent in historical saves; recover their former physics field on first use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub institutions: Option<crate::policy::InstitutionalRules>,
    pub tech: KlemsTechnology,
    pub ledger: SfcLedger,
    pub policy: PolicyPrimitives,
    pub prices: [f64; NUM_SECTORS],
    pub inventories: [f64; NUM_SECTORS],
    pub outputs: [f64; NUM_SECTORS],
    /// Cumulative sector output used as a learning-by-doing knowledge stock.
    #[serde(default = "benchmark_outputs")]
    pub learning_stock: [f64; NUM_SECTORS],
    pub demand: [f64; NUM_SECTORS],
    /// Opening replacement-cost stock used to infer Q for legacy saves that
    /// predate explicit listed claims.
    #[serde(default = "empty_reference_capital")]
    pub reference_capital: [f64; NUM_SECTORS],
    /// Lagged realized gross investment rates, retained for gradual adjustment.
    #[serde(default = "replacement_investment_rates")]
    pub investment_rate: [f64; NUM_SECTORS],
    pub nominal_wage: f64,
    pub total_labor_force: f64,
    pub employed_labor: f64,
    /// Last month's actually paid private-sector jobs, after financing rationing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_sector_jobs: Option<[f64; NUM_SECTORS]>,
    /// Unfilled posted vacancies carried into next month when finance-constrained matching is active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_sector_vacancies: Option<[f64; NUM_SECTORS]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recruiting_outlook: Option<crate::labor::RecruitingOutlook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    firm_employment: Option<crate::labor::FirmEmployment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payroll_loan_cohorts: Vec<crate::working_credit::PayrollLoanCohort>,
    pub cpi: f64,
    pub prev_cpi: f64,
    #[serde(default)]
    pub expected_inflation: f64,
    pub prev_shortage_ratio: f64,
    #[serde(default)]
    pub last_nominal_gdp: Option<f64>,
    /// Prior month's settled firm and administrative payroll on the same basis as GDP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_labor_compensation: Option<f64>,
    /// Prior settled operating cash, after wages, interest and product/corporate taxes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_firm_operating_cash: Option<[Money; NUM_SECTORS]>,
    /// Prior month's capital term-loan approval ratio by borrower sector (`1.0` when no credit was requested).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_capital_credit_fill: Option<[f64; NUM_SECTORS]>,
    #[serde(default = "default_effective_lending_rate")]
    pub effective_lending_rate: f64,
    #[serde(default)]
    pub price_level_anchor: Option<f64>,
    #[serde(default)]
    pub price_level_anchor_tick: Option<u64>,
    #[serde(default)]
    pub wage_reference: f64,
    /// Lagged realized real GDP used by the optional Phillips real-wage norm.
    #[serde(default)]
    pub real_wage_norm_last_real_gdp: Option<f64>,
    /// First valid opening CPI-deflated nominal wage after activation.
    #[serde(default)]
    pub real_wage_norm_reference: Option<f64>,
    /// First valid lagged real GDP per employed worker after activation.
    #[serde(default)]
    pub real_wage_norm_output_per_worker_reference: Option<f64>,
    #[serde(default)]
    pub last_real_capital_returns: [f64; NUM_SECTORS],
    #[serde(default)]
    pub last_nominal_velocity_log: Option<f64>,
    #[serde(default)]
    pub money_rule_gdp_anchor: Option<f64>,
    #[serde(default)]
    pub money_rule_start_tick: Option<u64>,
    pub active_shock: ExogenousShock,
    pub shock_ticks_remaining: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shock_recovery_months: Option<u64>,
    /// None means the historical unit-strength shock, including old snapshots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub financial_panic_intensity: Option<f64>,
    pub finance: FinanceState,
    pub demographics: DemographicsState,
    pub ecology: EcologyState,
    pub politics: PoliticsState,
    #[serde(default = "benchmark_outputs")]
    reference_outputs: [f64; NUM_SECTORS],
    #[serde(default)]
    household_basket: HouseholdBasket,
    #[serde(default)]
    trade_profile: TradeProfile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opening_fx_reserves: Option<f64>,
    #[serde(default)]
    pub external_trade: ExternalTradeMetrics,
    #[serde(default = "fully_funded_imports")]
    import_financing_fill: [f64; NUM_SECTORS],
    #[serde(default)]
    meso_feedback: Option<MesoFeedbackConfig>,
    #[serde(default)]
    pub meso_stress: MesoStress,
    #[serde(default)]
    pub policy_pipeline: crate::policy_lag::PolicyPipelineState,
}

impl WorldState {
    pub fn shock_recovering(&self) -> bool {
        self.shock_ticks_remaining > 0
            && self.shock_recovery_months.is_some_and(|months| self.shock_ticks_remaining <= months)
    }

    pub(crate) fn external_shock_intensity(&self) -> f64 {
        if self.active_shock == ExogenousShock::None {
            return 0.0;
        }
        if let Some(recovery) = self.shock_recovery_months {
            // Over the recovery phase, take equal steps from full pressure to zero.
            return (self.shock_ticks_remaining as f64 / (recovery as f64 + 1.0)).min(1.0);
        }
        1.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickReport {
    pub tick: u64,
    #[serde(default)]
    pub gross_output: f64,
    #[serde(default)]
    pub intermediate_consumption: f64,
    pub nominal_gdp: f64,
    pub real_gdp: f64,
    #[serde(default = "benchmark_cpi")]
    pub cpi: f64,
    #[serde(default)]
    pub corporate_tax_paid: f64,
    /// Cash shifted from owners' distributions to workers under a profit-sharing agreement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negotiated_worker_distributions: Option<f64>,
    #[serde(default)]
    pub private_debt_to_gdp_annual: f64,
    pub inflation_monthly: f64,
    pub unemployment_rate: f64,
    pub nominal_wage: f64,
    /// Share of domestic goods demand rationed by supply, in frozen base-period value.
    pub shortage_ratio: f64,
    pub supply_chain_bottleneck: f64,
    pub necessity_budget_share: f64,
    pub active_shock: ExogenousShock,
    pub money_supply_m1: f64,
    #[serde(default)]
    pub private_money_supply_m1: f64,
    #[serde(default)]
    pub treasury_tga: f64,
    #[serde(default)]
    pub net_gov_bond_issuance: f64,
    pub gov_debt_to_gdp_annual: f64,
    pub bank_car: f64,
    #[serde(default)]
    pub bank_tier1_leverage_ratio: f64,
    #[serde(default)]
    pub bank_total_assets: f64,
    #[serde(default)]
    pub car_numerator: f64,
    #[serde(default)]
    pub car_rwa: f64,
    #[serde(default)]
    pub melt: f64,
    #[serde(default)]
    pub sector_labor_values: [f64; NUM_SECTORS],
    pub bank_lcr: f64,
    pub corridor_utilization: f64,
    pub costs: InstitutionalCosts,
    pub marxian: MarxianMetrics,
    pub physical_electricity_index: f64,
    pub physical_freight_index: f64,
    pub finance: FinanceStepMetrics,
    pub demographics: DemographicsMetrics,
    pub ecology: EcologyMetrics,
    pub politics: PoliticsMetrics,
    pub spatial: SpatialStepMetrics,
    pub tech: TechStepMetrics,
    #[serde(default)]
    pub external_trade: ExternalTradeMetrics,
    #[serde(default)]
    pub meso_stress: MesoStress,
    #[serde(default = "benchmark_cpi")]
    pub meso_capacity_multiplier: f64,
    #[serde(default)]
    pub meso_efp_spread: f64,
    #[serde(default)]
    pub capacity_utilization: f64,
    #[serde(default)]
    pub gross_investment_rate: f64,
    #[serde(default)]
    pub market_equity_real: f64,
    #[serde(default)]
    pub replacement_capital_real: f64,
    #[serde(default = "listed_float_share_default")]
    pub listed_equity_float_share: f64,
    #[serde(default)]
    pub tobin_q_legacy_fallback: bool,
    #[serde(default)]
    pub effective_lending_rate: f64,
    #[serde(default)]
    pub labor_supply_elasticity_effective: f64,
    #[serde(default)]
    pub nominal_anchor_gap: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_target_stock: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_target_debt_gdp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_target_gearing: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_gap_to_target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationed_demand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payroll_credit: Option<PayrollCreditReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labor_market_flows: Option<crate::labor::LaborMarketFlows>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goods_shortage: Option<GoodsShortage>,
}

/// Domestic market demand and unfilled orders, in SectorId::ALL order.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GoodsShortage {
    pub demand_by_sector: [f64; NUM_SECTORS],
    /// Units demanded beyond the quantity offered to the market.
    pub supply_gap_by_sector: [f64; NUM_SECTORS],
    /// Units offered but left unsettled after cash and credit constraints.
    pub financing_gap_by_sector: [f64; NUM_SECTORS],
    /// Share of demand left unsettled for financing reasons, in base-period value.
    pub financing_gap_ratio: f64,
    /// Previous supply-only measure, which adds physical units across industries.
    pub legacy_quantity_ratio: f64,
}

impl GoodsShortage {
    fn from_market(
        demand: [f64; NUM_SECTORS],
        available: [f64; NUM_SECTORS],
        settled: [f64; NUM_SECTORS],
        base_prices: [f64; NUM_SECTORS],
    ) -> (f64, Self) {
        let supply_gap = std::array::from_fn(|s| (demand[s] - available[s]).max(0.0));
        let financing_gap = std::array::from_fn(|s| (demand[s].min(available[s]) - settled[s]).max(0.0));
        let base_value = |quantities: [f64; NUM_SECTORS]| {
            quantities.into_iter().zip(base_prices).map(|(qty, price)| qty * price).sum::<f64>()
        };
        let ratio = |gap: f64, total: f64| if total > 0.0 { (gap / total).clamp(0.0, 1.0) } else { 0.0 };
        let total_value = base_value(demand);
        let total_quantity = demand.iter().sum::<f64>();
        let legacy_quantity_ratio = if total_quantity > 1e-9 {
            ratio(supply_gap.iter().sum(), total_quantity)
        } else {
            0.0
        };
        (ratio(base_value(supply_gap), total_value), Self {
            demand_by_sector: demand,
            supply_gap_by_sector: supply_gap,
            financing_gap_by_sector: financing_gap,
            financing_gap_ratio: ratio(base_value(financing_gap), total_value),
            legacy_quantity_ratio,
        })
    }
}

/// In-process observations for empirical comparisons, excluded from tick/save serialization.
#[derive(Default)]
pub struct CalibrationFlows {
    pub firm_cash_wages_paid: f64,
    pub firm_employed_labor: f64,
    pub gross_fixed_formation_estimate: f64,
    /// Nominal cash attributable to cleared cross-sector replacement orders.
    pub replacement_orders_paid: Money,
    /// Nominal value of cleared cross-sector replacement orders left unpaid.
    pub replacement_orders_unpaid: Money,
    pub industrial_output_at_base_prices: f64,
    pub industrial_capacity_at_base_prices: f64,
    pub capital_settlement: Option<crate::capital::CapitalSettlement>,
    pub investment_decisions: Option<[crate::capital::InvestmentDecision; NUM_SECTORS]>,
    pub refinancing: Option<crate::working_credit::RefinancingFlows>,
}

impl TickReport {
    /// Preserve historical FNV inputs while the public report carries market candles.
    pub fn legacy_market_bytes(&self) -> Vec<u8> {
        let mut bytes = serde_json::to_vec(self).expect("TickReport serializes");
        let start_key = b",\"stock_open\":";
        let end_key = b",\"fundamental_value\":";
        let start = bytes.windows(start_key.len()).position(|w| w == start_key)
            .expect("market candle suffix follows stock_index");
        let end = bytes[start..].windows(end_key.len()).position(|w| w == end_key)
            .map(|offset| start + offset).expect("fundamental_value follows market candle");
        bytes.drain(start..end);
        if self.goods_shortage.is_some() {
            let key = b",\"goods_shortage\":";
            let start = bytes.windows(key.len()).rposition(|window| window == key)
                .expect("goods shortage details are the final report field");
            bytes.truncate(start);
            bytes.push(b'}');
        }
        bytes
    }
}

/// Bounded opt-in per-tick diagnostic record. Exact SFC residual is a decimal
/// string so JSON consumers never round an i128 micro-unit value.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebugLogRow {
    #[serde(skip)]
    pub m1: Option<M1DebugMonth>,
    pub tick: u64,
    pub real_gdp: f64,
    pub nominal_gdp: f64,
    pub cpi: f64,
    pub capital_stock: f64,
    pub depreciation: f64,
    pub net_investment: f64,
    pub climate_damage_mult: f64,
    pub car_numerator: f64,
    pub car_rwa: f64,
    pub car: f64,
    pub melt: f64,
    pub fundamental_value: f64,
    pub stock_index: f64,
    pub chartist_share: f64,
    pub order_flow: f64,
    pub turnover: f64,
    pub mean_efp: f64,
    pub ponzi_share: f64,
    pub net_financial_assets_raw: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct M1DebugMonth {
    pub reconciliation: crate::sfc::M1Reconciliation,
    pub shortage_ratio: f64,
    pub unemployment_rate: f64,
    pub realized_output_by_sector: [f64; NUM_SECTORS],
    /// Total demand before rationing, including interfirm intermediate demand.
    pub final_demand_by_sector: [f64; NUM_SECTORS],
    pub goods_shortage: GoodsShortage,
    pub active_shock: ExogenousShock,
}

const fn benchmark_cpi() -> f64 {
    1.0
}

const fn default_effective_lending_rate() -> f64 { 0.035 }

fn macro_credit_incremental_budget(base_m1: Money, delta_b: f64) -> Result<Money, LedgerError> {
    if delta_b <= 0.0 || base_m1.raw() <= 0 { return Ok(Money::ZERO); }
    let target = Money::checked_from_f64(base_m1.to_f64() * delta_b.exp())
        .ok_or(LedgerError::ArithmeticOverflow)?;
    Ok(target.checked_sub(base_m1).ok_or(LedgerError::ArithmeticOverflow)?.max_zero())
}

pub(crate) fn pro_rata_credit_allocation<const N: usize>(
    eligible: [Money; N],
    cap: Money,
) -> Result<[Money; N], LedgerError> {
    let total = eligible.iter().try_fold(0_i128, |sum, amount| sum.checked_add(amount.raw()))
        .ok_or(LedgerError::ArithmeticOverflow)?;
    let cap = cap.raw().max(0);
    if total <= cap { return Ok(eligible); }
    if total == 0 { return Ok([Money::ZERO; N]); }
    let mut allocation = [Money::ZERO; N];
    let mut used = 0_i128;
    for s in 0..N {
        let share = eligible[s].raw().checked_mul(cap)
            .ok_or(LedgerError::ArithmeticOverflow)? / total;
        allocation[s] = Money(share);
        used = used.checked_add(share).ok_or(LedgerError::ArithmeticOverflow)?;
    }
    let mut remainder = cap - used;
    for s in 0..N {
        if remainder == 0 { break; }
        if allocation[s].raw() < eligible[s].raw() {
            allocation[s] = Money(allocation[s].raw() + 1);
            remainder -= 1;
        }
    }
    assert!(allocation.iter().map(|amount| amount.raw()).sum::<i128>() <= cap);
    Ok(allocation)
}

pub(crate) fn pro_rata_distribute<const N: usize>(total: Money, weights: [Money; N]) -> Result<[Money; N], LedgerError> {
    let total_raw = total.raw().max(0);
    let weight_sum = weights.iter().try_fold(0_i128, |sum, amount| sum.checked_add(amount.raw().max(0)))
        .ok_or(LedgerError::ArithmeticOverflow)?;
    if total_raw == 0 { return Ok([Money::ZERO; N]); }
    if weight_sum == 0 {
        let mut out = [Money::ZERO; N];
        let each = total_raw / N as i128;
        let mut remainder = total_raw - each * N as i128;
        for value in &mut out {
            *value = Money(each + i128::from(remainder > 0));
            if remainder > 0 { remainder -= 1; }
        }
        return Ok(out);
    }
    let mut out = [Money::ZERO; N];
    let mut used = 0_i128;
    for s in 0..N {
        let numerator = total_raw.checked_mul(weights[s].raw().max(0))
            .ok_or(LedgerError::ArithmeticOverflow)?;
        out[s] = Money(numerator / weight_sum);
        used = used.checked_add(out[s].raw()).ok_or(LedgerError::ArithmeticOverflow)?;
    }
    let mut remainder = total_raw - used;
    for s in 0..N {
        if remainder == 0 { break; }
        if weights[s].raw() > 0 {
            out[s] = Money(out[s].raw() + 1);
            remainder -= 1;
        }
    }
    Ok(out)
}

/// Floor a nonnegative amount times a validated share, without converting the amount to f64.
fn pooled_surplus(surplus: Money, share: f64) -> Money {
    let bits = share.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as u32;
    if exponent == 0 {
        // Even i128::MAX times a subnormal share is below one micro-unit.
        return Money::ZERO;
    }
    let mantissa = u128::from((bits & ((1 << 52) - 1)) | (1 << 52));
    let shift = 1075 - exponent;
    // Multiply in two 64-bit limbs, then shift the exact product back into range.
    let raw = surplus.raw() as u128;
    let low = u128::from(raw as u64) * mantissa;
    let high = (raw >> 64) * mantissa + (low >> 64);
    let scaled = if shift >= 64 {
        high.checked_shr(shift - 64).unwrap_or(0)
    } else {
        (high << (64 - shift)) | (u128::from(low as u64) >> shift)
    };
    Money(scaled as i128)
}

fn settle_interfirm_pool(
    ledger: &mut SfcLedger,
    wage_bills: [Money; NUM_SECTORS],
    share: f64,
) -> Result<PayrollCreditAudit, LedgerError> {
    let mut audit = PayrollCreditAudit::default();
    let mut opening_surpluses = [Money::ZERO; NUM_SECTORS];
    for (s, surplus) in opening_surpluses.iter_mut().enumerate() {
        *surplus = ledger.firm_deposits[s]
            .checked_sub(wage_bills[s])
            .ok_or(LedgerError::ArithmeticOverflow)?
            .max_zero();
    }
    for lender in 0..NUM_SECTORS {
        for (borrower, surplus) in opening_surpluses.iter_mut().enumerate() {
            if *surplus == Money::ZERO || ledger.interfirm_loans[lender][borrower] == Money::ZERO {
                continue;
            }
            let repaid = ledger.repay_interfirm_loan(lender, borrower, *surplus)?;
            *surplus -= repaid;
            audit.interfirm_repaid = audit.interfirm_repaid
                .checked_add(repaid)
                .ok_or(LedgerError::ArithmeticOverflow)?;
        }
    }

    let mut surpluses = [Money::ZERO; NUM_SECTORS];
    let mut gaps = [Money::ZERO; NUM_SECTORS];
    for s in 0..NUM_SECTORS {
        surpluses[s] = ledger.firm_deposits[s]
            .checked_sub(wage_bills[s])
            .ok_or(LedgerError::ArithmeticOverflow)?
            .max_zero();
        gaps[s] = wage_bills[s]
            .checked_sub(ledger.firm_deposits[s])
            .ok_or(LedgerError::ArithmeticOverflow)?
            .max_zero();
    }
    let pooled = pooled_surplus(SfcLedger::checked_sum(surpluses)?, share);
    let gap_total = SfcLedger::checked_sum(gaps)?;
    audit.interfirm_pool_available = pooled;
    audit.interfirm_payroll_gap = gap_total;
    let total = pooled.min(gap_total);
    if total == Money::ZERO {
        return Ok(audit);
    }
    // Each lender pledges its share of surplus. Draw on those pledges in sector order.
    let mut funding = pro_rata_credit_allocation(surpluses, pooled)?;
    let allocations = pro_rata_credit_allocation(gaps, total)?;
    for (borrower, mut gap) in allocations.into_iter().enumerate() {
        if gap == Money::ZERO {
            continue;
        }
        let opening_deposits = ledger.firm_deposits[borrower];
        for (lender, available) in funding.iter_mut().enumerate() {
            let amount = (*available).min(gap);
            if amount > Money::ZERO {
                let issued = ledger.post_interfirm_loan(lender, borrower, amount)?;
                audit.interfirm_issued = audit.interfirm_issued
                    .checked_add(issued)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                *available -= issued;
                gap -= issued;
            }
            if gap == Money::ZERO {
                break;
            }
        }
        let received = ledger.firm_deposits[borrower]
            .checked_sub(opening_deposits)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        audit.interfirm_transferred = audit.interfirm_transferred
            .checked_add(received)
            .ok_or(LedgerError::ArithmeticOverflow)?;
    }
    Ok(audit)
}

const fn fully_funded_imports() -> [f64; NUM_SECTORS] {
    [1.0; NUM_SECTORS]
}

const fn listed_float_share_default() -> f64 { LISTED_EQUITY_FLOAT_SHARE }

/// Payments and capacity for the tick. Raw monetary amounts are exact six-decimal currency units.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayrollCreditReport {
    #[serde(default)]
    pub newly_matured_payroll_principal_raw: String,
    #[serde(default)]
    pub protected_payroll_principal_raw: String,
    pub bank_originations_raw: String,
    pub bank_payroll_originations_raw: String,
    pub bank_principal_repayments_raw: String,
    pub payroll_credit_demand_raw: String,
    pub panic_credit_withheld_raw: String,
    pub unfunded_payroll_raw: String,
    pub bank_origination_capacity_raw: String,
    pub working_capital_headroom_raw: String,
    pub bank_capital_buffer: f64,
    pub payroll_rationed_labor: f64,
}

impl From<&PayrollCreditAudit> for PayrollCreditReport {
    fn from(audit: &PayrollCreditAudit) -> Self {
        Self {
            newly_matured_payroll_principal_raw: audit.newly_matured_payroll_principal.raw().to_string(),
            protected_payroll_principal_raw: audit.protected_payroll_principal.raw().to_string(),
            bank_originations_raw: audit.bank_originations.raw().to_string(),
            bank_payroll_originations_raw: audit.bank_payroll_originations.raw().to_string(),
            bank_principal_repayments_raw: audit.bank_principal_repayments.raw().to_string(),
            payroll_credit_demand_raw: audit.payroll_credit_demand.raw().to_string(),
            panic_credit_withheld_raw: audit.panic_credit_withheld.raw().to_string(),
            unfunded_payroll_raw: audit.unfunded_payroll.raw().to_string(),
            bank_origination_capacity_raw: audit.bank_origination_capacity.raw().to_string(),
            working_capital_headroom_raw: audit.working_capital_headroom.raw().to_string(),
            bank_capital_buffer: audit.bank_capital_buffer,
            payroll_rationed_labor: audit.payroll_rationed_labor,
        }
    }
}

/// Exact monthly loan originations, principal payments and payroll cash gaps.
#[derive(Debug, Default)]
pub struct PayrollCreditAudit {
    pub interfirm_pool_available: Money,
    pub interfirm_payroll_gap: Money,
    pub interfirm_issued: Money,
    pub interfirm_transferred: Money,
    pub interfirm_repaid: Money,
    pub bank_originations: Money,
    pub bank_principal_repayments: Money,
    pub bank_payroll_originations: Money,
    pub payroll_credit_demand: Money,
    /// Aggregate prudential capacity before the first advance and after opening repayments.
    pub bank_origination_capacity: Money,
    pub working_capital_headroom: Money,
    pub bank_capital_buffer: f64,
    pub payroll_rationed_labor: f64,
    /// New advances withheld at the final bank approval during FinancialPanic.
    pub panic_credit_withheld: Money,
    /// Remaining payroll gap after firm deposits, interfirm funds and bank advances.
    pub unfunded_payroll: Money,
    /// Credit cap values actually used for this tick; populated only by the opt-in audit path.
    pub macro_credit_cap: Option<Money>,
    pub payroll_stock_limit: Option<Money>,
    pub payroll_stock_headroom: Option<Money>,
    pub effective_credit_cap: Option<Money>,
    pub newly_matured_payroll_principal: Money,
    pub protected_payroll_principal: Money,
}

pub struct SimulationEngine {
    pub state: WorldState,
    pub spatial: SpatialEconomyGraph,
    pub ablation: AblationConfig,
    debug_log_capacity: usize,
    debug_log_rows: Vec<DebugLogRow>,
    #[cfg(test)]
    payroll_loan_approval_override: Option<f64>,
    #[cfg(test)]
    raw_material_availability_override: Option<(Option<usize>, f64)>,
}

impl SimulationEngine {
    pub fn new(world_seed: u64, ablation: AblationConfig) -> Self {
        Self::with_benchmark(
            world_seed,
            ablation,
            KlemsTechnology::oecd_calibrated_default(),
            BASE_OUTPUTS,
            HouseholdBasket::default(),
            TradeProfile::default(),
        )
    }

    /// Opens a calibrated world after enforcing SUT margins and validating weights.
    pub fn from_calibration(
        world_seed: u64,
        ablation: AblationConfig,
        mut calibration: CalibrationTable,
    ) -> Result<(Self, RasDiagnostics), String> {
        let diagnostics = calibration.balance_ras()?;
        let mut tech = KlemsTechnology::oecd_calibrated_default();
        for (supplier, row) in calibration.intermediate_use.iter().enumerate() {
            for (user, &use_value) in row.iter().enumerate() {
                tech.a_matrix[supplier][user] = use_value / calibration.gross_output[user];
            }
        }
        let trade_profile = TradeProfile {
            import_share: std::array::from_fn(|s| {
                let intermediate = calibration.intermediate_use[s].iter().sum::<f64>();
                if intermediate > 0.0 {
                    (calibration.imports[s] / intermediate).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }),
            export_share: std::array::from_fn(|s| calibration.exports[s] / calibration.gross_output[s]),
        };
        if (0..NUM_SECTORS).any(|s| {
            tech.a_matrix.iter().zip(&tech.dep_matrix)
                .map(|(material, replacement)| material[s] + replacement[s])
                .sum::<f64>() >= 1.0
        }) {
            return Err("industry material and replacement coefficients must sum to less than one".into());
        }
        Ok((Self::with_benchmark(
            world_seed,
            ablation,
            tech,
            calibration.gross_output,
            calibration.household_basket,
            trade_profile,
        ), diagnostics))
    }

    fn with_benchmark(
        world_seed: u64,
        ablation: AblationConfig,
        mut tech: KlemsTechnology,
        initial_outputs: [f64; NUM_SECTORS],
        household_basket: HouseholdBasket,
        trade_profile: TradeProfile,
    ) -> Self {
        // Set the labor unit so that reference production uses 94% of the
        // reference labor force. This fixes an initial labor-demand mismatch
        // while preserving the input-output table's relative labor intensities.
        let reference_labor: f64 = tech
            .direct_labor
            .iter()
            .zip(initial_outputs)
            .map(|(labor, output)| labor * output)
            .sum();
        for labor in &mut tech.direct_labor {
            *labor *= (0.94 * 120.0) / reference_labor;
        }
        let mut initial_capital = [0.0; NUM_SECTORS];
        let mut inventories = [0.0; NUM_SECTORS];
        for s in 0..NUM_SECTORS {
            initial_capital[s] = initial_outputs[s] * tech.capital_coeff[s];
            inventories[s] = initial_outputs[s] * 0.65;
        }
        let ledger = SfcLedger::new_balanced(initial_capital);
        Self::finish_benchmark_engine(
            world_seed,
            ablation,
            tech,
            initial_outputs,
            initial_capital,
            inventories,
            household_basket,
            trade_profile,
            ledger,
        )
    }

    pub(crate) fn with_national_benchmark(
        world_seed: u64,
        ablation: AblationConfig,
        mut tech: KlemsTechnology,
        initial_outputs: [f64; NUM_SECTORS],
        household_basket: HouseholdBasket,
        trade_profile: TradeProfile,
        fof: &crate::sfc::FlowOfFundsProfile,
    ) -> Result<Self, String> {
        let reference_labor: f64 = tech
            .direct_labor
            .iter()
            .zip(initial_outputs)
            .map(|(labor, output)| labor * output)
            .sum();
        if reference_labor > 0.0 {
            for labor in &mut tech.direct_labor {
                *labor *= (0.94 * 120.0) / reference_labor;
            }
        }
        let mut initial_capital = [0.0; NUM_SECTORS];
        let mut inventories = [0.0; NUM_SECTORS];
        for s in 0..NUM_SECTORS {
            initial_capital[s] = initial_outputs[s] * tech.capital_coeff[s];
            inventories[s] = initial_outputs[s] * 0.65;
        }
        let annual_nominal_gdp = benchmark_value_added(&tech, &initial_outputs) * 12.0;
        let ledger = SfcLedger::new_from_flow_of_funds(initial_capital, annual_nominal_gdp, fof)
            .map_err(|err| err.to_string())?;
        Ok(Self::finish_benchmark_engine(
            world_seed,
            ablation,
            tech,
            initial_outputs,
            initial_capital,
            inventories,
            household_basket,
            trade_profile,
            ledger,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_benchmark_engine(
        world_seed: u64,
        ablation: AblationConfig,
        tech: KlemsTechnology,
        initial_outputs: [f64; NUM_SECTORS],
        initial_capital: [f64; NUM_SECTORS],
        inventories: [f64; NUM_SECTORS],
        household_basket: HouseholdBasket,
        trade_profile: TradeProfile,
        ledger: SfcLedger,
    ) -> Self {
        let opening_fx = ledger.cb_fx_reserve_asset.to_f64();
        let mut policy = PolicyPrimitives::default();
        policy.sanitize();

        Self {
            state: WorldState {
                tick: 0,
                world_seed,
                // New engines explicitly opt into the vetted Legacy labor
                // mechanisms. WorldPhysics::default/legacy remains neutral so
                // older saved configurations with omitted fields deserialize Off.
                world_physics: PhysicsPreset::Legacy.physics(),
                institutions: Some(crate::policy::InstitutionalRules::default()),
                tech,
                ledger,
                policy,
                prices: BASE_PRICES,
                inventories,
                outputs: initial_outputs,
                learning_stock: initial_outputs,
                demand: initial_outputs,
                reference_capital: initial_capital,
                investment_rate: replacement_investment_rates(),
                nominal_wage: 1.0,
                total_labor_force: 120.0,
                employed_labor: 112.0,
                paid_sector_jobs: None,
                open_sector_vacancies: None,
                recruiting_outlook: None,
                firm_employment: None,
                payroll_loan_cohorts: Vec::new(),
                cpi: 1.0,
                prev_cpi: 1.0,
                expected_inflation: 0.0,
                prev_shortage_ratio: 0.0,
                last_nominal_gdp: None,
                last_labor_compensation: None,
                last_firm_operating_cash: None,
                last_capital_credit_fill: None,
                effective_lending_rate: default_effective_lending_rate(),
                price_level_anchor: None,
                price_level_anchor_tick: None,
                wage_reference: 0.85,
                real_wage_norm_last_real_gdp: None,
                real_wage_norm_reference: None,
                real_wage_norm_output_per_worker_reference: None,
                last_real_capital_returns: [0.0; NUM_SECTORS],
                last_nominal_velocity_log: None,
                money_rule_gdp_anchor: None,
                money_rule_start_tick: None,
                active_shock: ExogenousShock::None,
                shock_ticks_remaining: 0,
                shock_recovery_months: None,
                financial_panic_intensity: None,
                finance: FinanceState::default(),
                demographics: DemographicsState::default(),
                ecology: EcologyState::new(world_seed),
                politics: PoliticsState::default(),
                reference_outputs: initial_outputs,
                household_basket,
                trade_profile,
                opening_fx_reserves: Some(opening_fx),
                external_trade: ExternalTradeMetrics {
                    fx_reserves: opening_fx,
                    ..Default::default()
                },
                import_financing_fill: fully_funded_imports(),
                meso_feedback: None,
                meso_stress: MesoStress::default(),
                policy_pipeline: crate::policy_lag::PolicyPipelineState::default(),
            },
            spatial: SpatialEconomyGraph::default_five_region_network(),
            ablation,
            debug_log_capacity: 0,
            debug_log_rows: Vec::new(),
            #[cfg(test)]
            payroll_loan_approval_override: None,
            #[cfg(test)]
            raw_material_availability_override: None,
        }
    }

    pub fn export_shares(&self) -> [f64; NUM_SECTORS] {
        self.state.trade_profile.export_share
    }

    pub fn set_export_shares(&mut self, shares: [f64; NUM_SECTORS]) {
        self.state.trade_profile.export_share = shares.map(|v| v.clamp(0.0, 0.95));
    }

    pub fn scale_export_shares(&mut self, factor: f64) {
        let clamped = factor.clamp(0.0, 5.0);
        for share in &mut self.state.trade_profile.export_share {
            *share = (*share * clamped).clamp(0.0, 0.95);
        }
    }

    /// Forks the live engine, preserving its spatial network and state.
    pub fn fork(&self) -> Self {
        Self {
            state: self.state.clone(),
            spatial: self.spatial.clone(),
            ablation: self.ablation,
            debug_log_capacity: self.debug_log_capacity,
            debug_log_rows: self.debug_log_rows.clone(),
            #[cfg(test)]
            payroll_loan_approval_override: self.payroll_loan_approval_override,
            #[cfg(test)]
            raw_material_availability_override: self.raw_material_availability_override,
        }
    }

    /// Reconstructs an engine from economic state with the default spatial network.
    pub fn from_world_state(state: WorldState, ablation: AblationConfig) -> Self {
        Self {
            state,
            spatial: SpatialEconomyGraph::default_five_region_network(),
            ablation,
            debug_log_capacity: 0,
            debug_log_rows: Vec::new(),
            #[cfg(test)]
            payroll_loan_approval_override: None,
            #[cfg(test)]
            raw_material_availability_override: None,
        }
    }

    /// Applies structural closure rules for subsequent ticks.
    pub fn set_world_physics(&mut self, physics: WorldPhysics) -> Result<Vec<String>, String> {
        let warnings = physics.validate_physics()?;
        self.state.world_physics = physics;
        Ok(warnings)
    }

    pub fn institutional_rules(&self) -> crate::policy::InstitutionalRules {
        self.state.institutions.unwrap_or_default()
    }

    pub fn set_institutional_rules(&mut self, rules: crate::policy::InstitutionalRules) -> Result<(), String> {
        rules.validate()?;
        self.state.institutions = Some(rules);
        Ok(())
    }

    /// Synchronizes both active and commanded policies immediately without lag (world setup/reset).
    pub fn seed_policy(&mut self, mut policy: PolicyPrimitives) {
        policy.sanitize();
        self.state.policy_pipeline.seed_policy(&policy);
        self.state.policy = policy;
    }

    /// Enables a bounded debug history. Capacity zero disables logging and
    /// releases retained rows; no per-tick row allocation occurs while off.
    pub fn set_debug_log_capacity(&mut self, capacity: usize) {
        self.debug_log_capacity = capacity.min(65_536);
        if self.debug_log_capacity == 0 {
            self.debug_log_rows.clear();
        } else {
            while self.debug_log_rows.len() > self.debug_log_capacity {
                self.debug_log_rows.remove(0);
            }
        }
    }

    pub fn debug_log(&self) -> &[DebugLogRow] {
        &self.debug_log_rows
    }

    pub fn clear_debug_log(&mut self) {
        self.debug_log_rows.clear();
    }

    /// Enables tracing-based macro feedback, or clears it when passed None.
    pub fn set_meso_feedback(&mut self, config: Option<MesoFeedbackConfig>) -> Result<(), String> {
        if let Some(config) = config {
            config.validate()?;
        }
        self.state.meso_feedback = config;
        self.state.meso_stress = MesoStress::default();
        Ok(())
    }

    /// Injects an exogenous shock scenario for `duration_ticks`.
    pub fn trigger_shock(&mut self, shock: ExogenousShock, duration_ticks: u64) {
        self.state.financial_panic_intensity = None;
        self.state.shock_recovery_months = None;
        self.state.active_shock = shock;
        self.state.shock_ticks_remaining = if shock == ExogenousShock::None {
            0
        } else {
            duration_ticks.max(1)
        };
        self.state.meso_stress.measured_tick = 0;
    }

    pub fn trigger_shock_with_recovery(&mut self, shock: ExogenousShock, duration_ticks: u64) {
        self.trigger_shock(shock, duration_ticks);
        let recovery = shock.recovery_months();
        if recovery > 0 {
            self.state.shock_recovery_months = Some(recovery);
            self.state.shock_ticks_remaining = self.state.shock_ticks_remaining.saturating_add(recovery);
        }
    }

    /// Externally observed financial conditions can condition the existing
    /// composite panic scenario. This does not accept employment/GDP targets.
    pub fn trigger_intense_financial_panic(&mut self, intensity: f64, duration_ticks: u64) -> Result<(), String> {
        if !intensity.is_finite() || !(0.0..=1.0).contains(&intensity) {
            return Err("financial panic intensity must be finite and in [0, 1]".into());
        }
        if intensity == 0.0 {
            self.trigger_shock(ExogenousShock::None, 0);
        } else {
            self.trigger_shock(ExogenousShock::FinancialPanic, duration_ticks);
            self.state.financial_panic_intensity = Some(intensity);
        }
        Ok(())
    }

    /// Sets an inflation forward-guidance promise used to update endogenous policy credibility.
    pub fn issue_forward_guidance(&mut self, monthly_inflation_target: f64) {
        self.state
            .politics
            .issue_forward_guidance(monthly_inflation_target);
    }

    /// Executes 1 deterministic monthly tick and enforces EXACT `i128` SFC conservation (`== 0_i128`).
    pub fn step(&mut self, next_policy: PolicyPrimitives) -> Result<TickReport, LedgerError> {
        self.step_inner(next_policy, None, None)
    }

    pub fn step_with_payroll_credit_audit(
        &mut self,
        next_policy: PolicyPrimitives,
    ) -> Result<(TickReport, PayrollCreditAudit), LedgerError> {
        let mut audit = PayrollCreditAudit::default();
        let report = self.step_inner(next_policy, Some(&mut audit), None)?;
        Ok((report, audit))
    }

    pub fn step_with_calibration_flows(
        &mut self,
        next_policy: PolicyPrimitives,
    ) -> Result<(TickReport, CalibrationFlows), LedgerError> {
        let mut flows = CalibrationFlows::default();
        let report = self.step_inner(next_policy, None, Some(&mut flows))?;
        Ok((report, flows))
    }

    fn step_inner(
        &mut self,
        mut next_policy: PolicyPrimitives,
        credit_audit: Option<&mut PayrollCreditAudit>,
        mut calibration: Option<&mut CalibrationFlows>,
    ) -> Result<TickReport, LedgerError> {
        self.state.ledger.begin_m1_audit(self.debug_log_capacity > 0);
        next_policy.sanitize();
        let next_tick = self.state.tick + 1;
        let meso_feedback = self.state.meso_feedback;
        if let Some(config) = meso_feedback {
            if self.state.meso_stress.measured_tick == 0
                || next_tick.saturating_sub(self.state.meso_stress.measured_tick) >= config.interval_ticks
            {
                let mut stress = replay_macro_stress(&self.state, &self.state.reference_outputs, config)?;
                stress.measured_tick = next_tick;
                self.state.meso_stress = stress;
            }
        }
        let (meso_capacity_multiplier, meso_efp_spread) = meso_feedback.map_or((1.0, 0.0), |config| {
            let stress = self.state.meso_stress.intensity();
            (
                1.0 - stress * config.capacity_weight,
                if self.ablation.enable_financial_accelerator { stress * config.spread_weight } else { 0.0 },
            )
        });
        let institutions = self.institutional_rules();
        let physics = &self.state.world_physics;
        let asset_based_payroll_credit = physics.asset_based_payroll_credit;
        let mut embedded_credit_audit = PayrollCreditAudit::default();
        let mut credit_audit = match credit_audit {
            Some(audit) => Some(audit),
            None if asset_based_payroll_credit => Some(&mut embedded_credit_audit),
            None => None,
        };
        let (firm_credit_to_gdp_limit, wage_share_target) = physics.credit_wage_targets(self.state.tick);
        let credit_anchor_active = physics.credit_demand_anchor == crate::physics::CreditDemandAnchor::On;
        // The stock target is deliberately lagged: capture the opening capital,
        // CPI and bank-loan stock before this tick changes production or finance.
        let credit_anchor_opening_loans = if credit_anchor_active {
            Some(self.state.ledger.total_loans())
        } else { None };
        let credit_anchor_target = if credit_anchor_active {
            let opening_capital = self.state.ledger.firm_capital_stock.iter().sum::<f64>();
            Some(Money::from_f64(opening_capital * self.state.cpi * physics.credit_target_gearing))
        } else { None };
        let helicopter_transfer = if physics.monetary_helicopter_rate > 0.0 {
            self.state.ledger.total_money_supply_m1().mul_rate(physics.monetary_helicopter_rate / 12.0)
        } else {
            Money::ZERO
        };
        let mut gov_bonds_issued = helicopter_transfer;
        let mut gov_bonds_redeemed = Money::ZERO;
        self.state.ledger.reset_tick_flow_audit();
        self.state.tick = next_tick;

        let tick_shock = self.state.active_shock;
        let shock_intensity = self.state.external_shock_intensity();
        if self.state.shock_ticks_remaining > 0 {
            self.state.shock_ticks_remaining -= 1;
            if self.state.shock_ticks_remaining == 0 {
                self.state.active_shock = ExogenousShock::None;
                self.state.shock_recovery_months = None;
            }
        }
        let drought_i = if tick_shock == ExogenousShock::AgriDrought {
            shock_intensity
        } else {
            0.0
        };
        let embargo_i = if tick_shock == ExogenousShock::EnergyEmbargo {
            shock_intensity
        } else {
            0.0
        };
        let panic_i = if tick_shock == ExogenousShock::FinancialPanic {
            shock_intensity * self.state.financial_panic_intensity.unwrap_or(1.0)
        } else {
            0.0
        };
        let panic_approval_share = 1.0 - panic_i * (1.0 - FINANCIAL_PANIC_APPROVAL_SHARE);
        #[cfg(test)]
        let payroll_approval_share = self.payroll_loan_approval_override.unwrap_or(panic_approval_share);
        #[cfg(not(test))]
        let payroll_approval_share = panic_approval_share;
        let ai_surge_i = if tick_shock == ExogenousShock::AiAutomationSurge {
            shock_intensity
        } else {
            0.0
        };
        let global_recession_i = if tick_shock == ExogenousShock::GlobalRecession {
            shock_intensity
        } else {
            0.0
        };
        let global_supply_i = if tick_shock == ExogenousShock::GlobalSupplyChainShock {
            shock_intensity
        } else {
            0.0
        };
        let trade = &self.state.trade_profile;
        let opening_reserves = self
            .state
            .opening_fx_reserves
            .unwrap_or(SfcLedger::OPENING_FX_RESERVES.to_f64());
        let cpi = self.state.cpi.max(0.1);
        let reserve_ratio = (self.state.ledger.cb_fx_reserve_asset.to_f64().max(1.0)
            / (opening_reserves * cpi).max(1.0))
            .max(1e-3);
        let real_fx_target = (reserve_ratio.powf(-0.35)
            * (1.0 + 0.12 * global_supply_i - 0.05 * global_recession_i))
            .clamp(0.35, 2.50);
        let prev_real_fx = (self.state.external_trade.exchange_rate / cpi).clamp(0.35, 2.50);
        let real_fx = 0.88 * prev_real_fx + 0.12 * real_fx_target;
        let exchange_rate = cpi * real_fx;
        let base_import_price = exchange_rate * (1.0 + 0.30 * global_supply_i);
        let uniform_import_price = embargo_i == 0.0 && drought_i == 0.0;
        let sector_import_prices: [f64; NUM_SECTORS] = if uniform_import_price {
            [base_import_price; NUM_SECTORS]
        } else {
            std::array::from_fn(|s| {
                let shock_mult = match (tick_shock, SectorId::ALL[s]) {
                    (ExogenousShock::EnergyEmbargo, SectorId::FossilEnergy) => {
                        1.0 + 1.50 * embargo_i
                    }
                    (ExogenousShock::EnergyEmbargo, SectorId::MiningMetallurgy) => {
                        1.0 + 0.45 * embargo_i
                    }
                    (ExogenousShock::EnergyEmbargo, SectorId::Chemicals) => {
                        1.0 + 0.25 * embargo_i
                    }
                    (ExogenousShock::AgriDrought, SectorId::Agriculture) => 1.0 + 0.40 * drought_i,
                    _ => 1.0,
                };
                base_import_price * shock_mult
            })
        };
        let export_demand: [f64; NUM_SECTORS] = std::array::from_fn(|s| {
            let rer = (exchange_rate / self.state.prices[s].max(0.1)).clamp(0.25, 4.0);
            self.state.reference_outputs[s] * trade.export_share[s]
                * (1.0 - 0.65 * global_recession_i) * rer.powf(1.50)
        });
        let import_supply_ratio = 1.0 - 0.55 * global_supply_i;

        let effective_policy = if let Some(lag_profile) = physics.policy_lag {
            self.state.policy_pipeline.resolve_step(
                next_tick,
                &self.state.policy,
                &next_policy,
                &lag_profile,
            )
        } else {
            self.state.policy_pipeline.seed_policy(&next_policy);
            next_policy
        };
        let costs = compute_institutional_costs(
            &self.state.policy,
            &effective_policy,
            self.ablation.enable_reform_costs,
        );
        self.state.policy = effective_policy;

        let previous_labor_force = self.state.total_labor_force;
        let real_wage = self.state.nominal_wage / self.state.cpi.max(0.1);
        let demographics = self.state.demographics.step(
            &self.state.policy,
            &self.state.outputs,
            real_wage,
            self.ablation.enable_demographics,
            physics.demographic_regime,
        );
        if self.ablation.enable_demographics {
            self.state.total_labor_force = demographics.effective_labor_force;
        }
        let mut labor_supply_elasticity_effective = 0.0;
        if physics.labor_supply_elasticity > 0.0 {
            let population = demographics.total_population.max(1.0);
            let participation_base = (self.state.total_labor_force / population)
                .clamp(0.20, 0.95);
            let after_tax_real_wage = self.state.nominal_wage
                * (1.0 - self.state.policy.income_tax_base)
                / self.state.cpi.max(0.1);
            if self.state.wage_reference <= 0.0 || !self.state.wage_reference.is_finite() {
                self.state.wage_reference = after_tax_real_wage.max(1e-9);
            }
            let relative_wage = (after_tax_real_wage / self.state.wage_reference.max(1e-9)).max(1e-9);
            let raw_participation = participation_base * relative_wage.powf(physics.labor_supply_elasticity);
            let participation = raw_participation.clamp(0.20, 0.95);
            if raw_participation > 0.20 && raw_participation < 0.95 {
                labor_supply_elasticity_effective = physics.labor_supply_elasticity;
            }
            self.state.total_labor_force = population * participation;
            // Slow reference-wage trend: a 0.1% monthly EMA prevents a permanent nominal level drift.
            self.state.wage_reference = 0.999 * self.state.wage_reference
                + 0.001 * after_tax_real_wage.max(1e-9);
        }

        let prev_nom_gdp_est = self
            .state
            .last_nominal_gdp
            .unwrap_or_else(|| {
                let prices = &self.state.prices;
                let coefficients = self
                    .state
                    .tech
                    .material_coefficients(prices, physics.input_substitution_elasticity);
                self.state
                    .outputs
                    .iter()
                    .enumerate()
                    .map(|(user, output)| {
                        let input_cost = coefficients
                            .iter()
                            .zip(prices)
                            .map(|(row, price)| row[user] * price)
                            .sum::<f64>();
                        output * (prices[user] - input_cost)
                    })
                    .sum()
            })
            .max(0.0);
        let benchmark_gdp = benchmark_value_added(&self.state.tech, &self.state.reference_outputs);
        let prev_debt_ratio =
            self.state.ledger.gov_bonds_liab.to_f64() / (prev_nom_gdp_est * 12.0).max(1.0);
        // Pair lagged employment with the labor force before this month's participation update.
        let feedback_labor_force = if physics.lagged_labor_market_denominator {
            previous_labor_force
        } else {
            self.state.total_labor_force
        };
        let prev_unemployment = (1.0
            - self.state.employed_labor / feedback_labor_force.max(1.0))
        .clamp(0.0, 0.5);
        let prev_inflation = (self.state.cpi - self.state.prev_cpi) / self.state.prev_cpi.max(1e-6);
        let politics = self.state.politics.step_with_world(
            PoliticsStepInput {
                policy: &self.state.policy,
                unemployment_rate: prev_unemployment,
                inflation_monthly: prev_inflation,
                shortage_ratio: self.state.prev_shortage_ratio,
                gov_debt_to_gdp_annual: prev_debt_ratio,
                bank_lcr: self.state.ledger.bank_lcr(),
                enabled: self.ablation.enable_politics,
            },
            &self.spatial,
            &self.state.outputs,
            physics.grievance_diffusion,
            physics.labor_dispute_labor_loss_scale,
        );
        let policy_announcement = physics
            .policy_lag
            .map(|profile| {
                self.state.policy_pipeline.announcement_signal(
                    next_tick,
                    &self.state.policy,
                    politics.policy_credibility,
                    &profile,
                )
            })
            .unwrap_or_default();
        let expectation_weight = physics.inflation_expectation_weight;
        let target_inflation_expectations_active = physics.target_inflation_expectations
            && physics.nominal_anchor == NominalAnchor::PriceLevelTarget;
        let mut expected_inflation = if target_inflation_expectations_active {
            let target_monthly = physics.inflation_target / 12.0;
            expectation_weight * prev_inflation
                + (1.0 - expectation_weight) * target_monthly
        } else if expectation_weight == 0.0 {
            prev_inflation
        } else {
            expectation_weight * prev_inflation + (1.0 - expectation_weight) * self.state.expected_inflation
        };
        if policy_announcement.inflation_expectation_delta != 0.0 {
            expected_inflation += policy_announcement.inflation_expectation_delta;
        }
        let ecology = self.state.ecology.step(
            &self.state.policy,
            &self.state.outputs,
            drought_i,
            self.ablation.enable_ecology,
        );

        let prev_emp_rate =
            (self.state.employed_labor / feedback_labor_force).clamp(0.0, 0.99);
        let marxian_shortfall = if physics.wage_regime == WageRegime::MarxianReserveArmy {
            (physics.target_employment - prev_emp_rate).max(0.0)
        } else {
            0.0
        };
        let admin_labor_share = if physics.employment_shortfall_public_jobs == 0.0
            || physics.wage_regime != WageRegime::MarxianReserveArmy
        {
            costs.admin_labor_share
        } else {
            costs.admin_labor_share
                + physics.employment_shortfall_public_jobs * marxian_shortfall
        };
        let realized_dispute_loss = (politics.strike_labor_loss
            * physics.labor_dispute_labor_loss_scale)
            .clamp(0.0, 0.95);
        let productive_labor_cap = self.state.total_labor_force
            * (1.0 - admin_labor_share)
            * (1.0 - realized_dispute_loss);
        let employment_gap = prev_emp_rate - physics.target_employment;
        let wage = self.state.nominal_wage;
        let indexed_inflation = physics.wage_inflation_indexation * expected_inflation;
        let baseline_phillips_growth = indexed_inflation + physics.phillips_slope * employment_gap;
        let mut real_wage_norm_adjustment = 0.0;
        if physics.real_wage_norm_adjustment > 0.0
            && physics.wage_regime == WageRegime::PhillipsCurve
        {
            let observed_real_wage = wage / self.state.cpi.max(0.1);
            if observed_real_wage.is_finite() && observed_real_wage > 0.0
                && self.state.real_wage_norm_reference.is_none()
            {
                self.state.real_wage_norm_reference = Some(observed_real_wage);
            }
            if self.state.real_wage_norm_output_per_worker_reference.is_none() {
                if let Some(previous_real_gdp) = self.state.real_wage_norm_last_real_gdp {
                    let previous_employed = self.state.employed_labor;
                    if previous_real_gdp.is_finite() && previous_real_gdp > 0.0
                        && previous_employed.is_finite() && previous_employed > 0.0
                    {
                        self.state.real_wage_norm_output_per_worker_reference =
                            Some(previous_real_gdp / previous_employed);
                    }
                }
            }
            if let (Some(wage_reference), Some(output_reference), Some(previous_real_gdp)) = (
                self.state.real_wage_norm_reference,
                self.state.real_wage_norm_output_per_worker_reference,
                self.state.real_wage_norm_last_real_gdp,
            ) {
                let previous_employed = self.state.employed_labor;
                let output_per_worker = previous_real_gdp / previous_employed.max(1e-9);
                let target_real_wage = wage_reference * (output_per_worker / output_reference);
                if target_real_wage.is_finite() && target_real_wage > 0.0
                    && observed_real_wage.is_finite() && observed_real_wage > 0.0
                {
                    real_wage_norm_adjustment = physics.real_wage_norm_adjustment
                        * (target_real_wage / observed_real_wage).ln();
                    if !real_wage_norm_adjustment.is_finite() {
                        real_wage_norm_adjustment = 0.0;
                    }
                }
            }
        }
        // Optional wage-share error correction: without it, a tight labor market
        // lets wage growth outrun productivity and the labor share drifts to one.
        let mut wage_share_gap_correction = 0.0;
        if physics.wage_share_adjustment > 0.0 {
            if let Some(previous_nominal_gdp) = self.state.last_nominal_gdp {
                if previous_nominal_gdp > 0.0 {
                    // Historical saves lack settled payroll; keep their old
                    // estimate until the first month has closed.
                    let lagged_wage_bill = self.state.last_labor_compensation
                        .unwrap_or_else(|| self.state.employed_labor * self.state.nominal_wage);
                    let lagged_share = (lagged_wage_bill / previous_nominal_gdp).clamp(0.0, 1.0);
                    if lagged_share > 0.0 {
                        wage_share_gap_correction = (-physics.wage_share_adjustment
                            * (lagged_share / wage_share_target.max(0.01)).ln())
                        .clamp(-0.05, 0.05);
                    }
                }
            }
        }
        real_wage_norm_adjustment *= physics.bargaining_coverage;
        let phillips_growth = if real_wage_norm_adjustment == 0.0 {
            baseline_phillips_growth + wage_share_gap_correction
        } else {
            baseline_phillips_growth + real_wage_norm_adjustment + wage_share_gap_correction
        };
        let phillips_wage = wage * phillips_growth.clamp(-0.10, 0.10).exp();
        self.state.nominal_wage = match physics.wage_regime {
            WageRegime::PhillipsCurve if self.ablation.enable_downward_wage_rigidity => {
                phillips_wage.max(wage * 0.9975)
            }
            WageRegime::PhillipsCurve => phillips_wage.max(0.2),
            WageRegime::RigidSticky => {
                // Rowthorn (1977) / Lavoie (2014) Post-Keynesian conflict inflation:
                // when no explicit wage-share error-correction anchor is active, workers'
                // target wage share rises with collective bargaining power and employment
                // tightness; any positive aspiration gap over the lagged wage share adds
                // cost-push wage pressure.
                let conflict_pressure = if physics.wage_share_adjustment == 0.0 {
                    if let Some(previous_nominal_gdp) = self.state.last_nominal_gdp {
                        if previous_nominal_gdp > 0.0 {
                            let lagged_wage_bill = self.state.last_labor_compensation
                                .unwrap_or_else(|| self.state.employed_labor * wage);
                            let lagged_share =
                                (lagged_wage_bill / previous_nominal_gdp).clamp(0.0, 1.0);
                            let bargaining = self.state.policy.workplace_democracy
                                * self.state.policy.share_labor;
                            let target_share =
                                (0.52 + 0.16 * bargaining + 0.20 * employment_gap)
                                    .clamp(0.45, 0.72);
                            (0.04 * (target_share - lagged_share).max(0.0)).min(0.015)
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                let effective_growth = phillips_growth + conflict_pressure;
                let pressure = effective_growth - indexed_inflation;
                let negotiated_growth = if physics.sticky_wage_raise_adjustment
                    && indexed_inflation > 0.0
                    && pressure < 0.0
                {
                    // When pressure is negative, negotiate a fraction of the indexed
                    // raise. The response joins the additive rule with the same slope.
                    indexed_inflation / (1.0 - pressure / indexed_inflation)
                } else {
                    effective_growth
                };
                (wage * negotiated_growth.clamp(0.0, 0.05).exp()).max(0.2)
            }
            WageRegime::MarketClearing => {
                // Walrasian flexible real-wage clearing: nominal wages adjust with
                // indexed inflation expectations plus real excess-demand clearing.
                let ratio = (prev_emp_rate.max(0.05) / physics.target_employment.max(0.1)).max(0.1);
                let real_clearing = (0.35 * ratio.ln()).clamp(-0.12, 0.12);
                (wage * (indexed_inflation + real_clearing).clamp(-0.15, 0.15).exp()).max(0.2)
            }
            WageRegime::MarxianReserveArmy => {
                // Goodwin (1967) / Bowles-Boyer (1988) / Shaikh (2016) industrial reserve-army
                // wage curve: logit odds-ratio tightness preserves exact local slope at e*_eff,
                // steepens nonlinearly near full employment (profit squeeze), and always restores
                // downward wage discipline when unemployment rises. Stronger collective bargaining
                // shifts the equilibrium employment threshold down (raising steady-state wage share
                // at the cost of a larger reserve army) and steepens responsiveness.
                let bargaining_index =
                    self.state.policy.workplace_democracy * self.state.policy.share_labor;
                let e_eff = (physics.target_employment - 0.04 * bargaining_index).clamp(0.75, 0.98);
                let e_clamped = prev_emp_rate.clamp(0.05, 0.99);
                let odds_ratio = (e_clamped / (1.0 - e_clamped)) / (e_eff / (1.0 - e_eff));
                let reserve_tightness = e_eff * (1.0 - e_eff) * odds_ratio.ln();
                let slope = physics.phillips_slope * (1.0 + 0.60 * bargaining_index);
                let real_growth = slope * reserve_tightness;
                let value_price_growth = if physics.marxian_value_price_wage_adjustment > 0.0
                    && physics.price_regime == PriceRegime::LaborValueAnchored
                {
                    let labor_values = self.state.tech.vertically_integrated_labor_values();
                    let labor_value_prices = std::array::from_fn(|s| wage * labor_values[s]);
                    let labor_value_price_index = self.state.household_basket.price_index(&labor_value_prices);
                    physics.marxian_value_price_wage_adjustment
                        * (self.state.cpi / labor_value_price_index).ln()
                } else {
                    0.0
                };
                (wage
                    * (indexed_inflation
                        + real_growth
                        + wage_share_gap_correction
                        + value_price_growth)
                        .clamp(-0.1, 0.1)
                        .exp())
                .max(0.2)
            }
        };
        if physics.wage_floor_fraction > 0.0 {
            self.state.nominal_wage = self.state.nominal_wage.max(wage * physics.wage_floor_fraction);
        }

        let effort_mult = if self.ablation.enable_workplace_democracy_tfp {
            let dem = self.state.policy.workplace_democracy;
            let lab = self.state.policy.share_labor;
            // Bowles-Gintis (1993) / Doucouliagos (1995) participatory X-efficiency gain
            // net of Hansmann (1996) convex collective decision-making & coordination cost.
            let agency_gain = 0.09 * (dem * (0.35 + 0.65 * lab)).sqrt();
            let governance_cost = 0.09 * dem * dem;
            (1.0 + agency_gain - governance_cost).clamp(0.88, 1.08)
        } else {
            1.0
        };

        let spatial_snapshot = self.spatial.step_spatial(
            &self.state.outputs,
            self.state.nominal_wage,
            self.state.policy.centralization_degree,
        );

        // Weitzman (1980) Ratchet Effect under quota planning: high ratchet
        // coefficients induce enterprises to conceal capacity/withhold effort.
        let weitzman_ratchet_drag =
            (0.12 * self.state.policy.mean_rationing() * self.state.policy.ratchet_coefficient)
                .clamp(0.0, 0.12);
        let sys_eff = costs.disorganization_multiplier
            * (1.0 - costs.local_fragmentation_drag)
            * (1.0 - costs.ogas_energy_overhead)
            * (1.0 - weitzman_ratchet_drag)
            * (1.0 - spatial_snapshot.congestion_drag)
            * demographics.skill_productivity_mult
            * ecology.ecology_tfp_mult
            * politics.execution_fidelity;

        let opening_sale_inventories = (physics.inventory_markup_discount > 0.0
            && physics.price_regime == PriceRegime::CostPlusMarkup)
            .then_some(self.state.inventories);
        // Upstream readiness relative to benchmark material buffers, capped at
        // the market-transaction-drag clearing stock so full-clearing sectors
        // do not deadlock below 1.0 readiness.
        #[cfg_attr(not(test), allow(unused_mut))]
        let mut availability = std::array::from_fn(|supplier| {
            let drag = costs.market_transaction_drag;
            let drag_floor = self.state.outputs[supplier]
                * (drag / (1.0 - drag).max(1e-6));
            let target = (0.12 * self.state.outputs[supplier]).min(drag_floor).max(1e-6);
            0.50 + 0.50 * (self.state.inventories[supplier] / target).clamp(0.0, 1.0)
        });
        #[cfg(test)]
        if let Some((None, scale)) = self.raw_material_availability_override {
            for avail in &mut availability {
                *avail = (*avail * scale).clamp(0.0, 1.0);
            }
        }
        let transaction_prices = self.state.prices;
        let effective_import_share: [f64; NUM_SECTORS] = std::array::from_fn(|s| {
            let base = trade.import_share[s];
            if base <= 0.0 {
                0.0
            } else {
                let rel_import_price =
                    (sector_import_prices[s] / transaction_prices[s].max(0.1)).clamp(0.25, 4.0);
                let odds = (base / (1.0 - base).max(1e-6)) * rel_import_price.powf(-IMPORT_PRICE_ELASTICITY);
                (odds / (1.0 + odds)).clamp(0.0, 0.95)
            }
        });
        let effective_input_prices = std::array::from_fn(|s| {
            transaction_prices[s] * (1.0 - effective_import_share[s])
                + sector_import_prices[s] * effective_import_share[s]
        });
        let material_coeff = self
            .state
            .tech
            .material_coefficients(&effective_input_prices, physics.input_substitution_elasticity);
        let import_exposure: [f64; NUM_SECTORS] = std::array::from_fn(|user| {
            material_coeff.iter().zip(effective_import_share)
                .map(|(row, share)| row[user] * share)
                .sum::<f64>().clamp(0.0, 0.60)
        });
        let mut desired_labor = [0.0; NUM_SECTORS];
        let mut planned_output = [0.0; NUM_SECTORS];
        let mut productive_capacity = [0.0; NUM_SECTORS];
        let mut upstream_readiness = [1.0; NUM_SECTORS];
        let mut shock_sector_mults = [1.0; NUM_SECTORS];
        let mut bottleneck_sum = 0.0;
        for s in 0..NUM_SECTORS {
            let market_target = self.state.demand[s]
                + physics.inventory_lag * (0.60 * self.state.demand[s] - self.state.inventories[s]);
            let quota_target = self.state.outputs[s] * 1.005;
            let rho = self.state.policy.rationing_weight[s];
            let blended = if physics.employment_shortfall_output_feedback == 0.0
                || physics.wage_regime != WageRegime::MarxianReserveArmy
            {
                ((1.0 - rho) * market_target + rho * quota_target).max(2.0)
            } else {
                ((1.0 - rho) * market_target + rho * quota_target).max(2.0)
                    * (1.0 + physics.employment_shortfall_output_feedback * marxian_shortfall)
            };

            let shock_sector_mult = match (tick_shock, SectorId::ALL[s]) {
                (ExogenousShock::AgriDrought, SectorId::Agriculture) => {
                    (1.0 - drought_i) + drought_i * ecology.agri_yield_health.min(0.68)
                }
                (
                    ExogenousShock::EnergyEmbargo,
                    SectorId::FossilEnergy | SectorId::MiningMetallurgy,
                ) => (1.0 - embargo_i) + embargo_i * 0.66,
                _ => 1.0,
            };
            shock_sector_mults[s] = shock_sector_mult;

            let mut sec_bottleneck = self.state.tech.upstream_capacity(
                s,
                &availability,
                physics.input_substitution_elasticity,
            );
            #[cfg(test)]
            if let Some((Some(target_s), scale)) = self.raw_material_availability_override {
                if s == target_s {
                    sec_bottleneck = (sec_bottleneck * scale).clamp(0.0, 1.0);
                }
            }
            if embargo_i > 0.0 && s != SectorId::FossilEnergy as usize {
                sec_bottleneck = (1.0 - embargo_i) * sec_bottleneck + embargo_i * sec_bottleneck.min(0.86);
            }
            let available_imports = import_supply_ratio * self.state.import_financing_fill[s];
            sec_bottleneck *= 1.0 - import_exposure[s] * (1.0 - available_imports);
            sec_bottleneck *= meso_capacity_multiplier;
            upstream_readiness[s] = sec_bottleneck;
            bottleneck_sum += sec_bottleneck;

            let cap_ceiling = (self.state.ledger.firm_capital_stock[s]
                / self.state.tech.capital_coeff[s])
                * self.state.tech.tfp[s]
                * effort_mult
                * sys_eff
                * sec_bottleneck
                * shock_sector_mult;
            // Denominator for utilization excludes temporary demand, import,
            // input bottleneck, and shock limits; otherwise a constrained
            // sector falsely appears fully utilized during a slump.
            productive_capacity[s] = (self.state.ledger.firm_capital_stock[s]
                / self.state.tech.capital_coeff[s])
                * self.state.tech.tfp[s]
                * effort_mult
                * sys_eff;
            productive_capacity[s] = productive_capacity[s].max(1e-9);
            planned_output[s] = blended.min(cap_ceiling).max(1.0);
            let base_labor = planned_output[s] * self.state.tech.direct_labor[s] / effort_mult;
            desired_labor[s] = if physics.employment_shortfall_labor_intensity == 0.0
                || physics.wage_regime != WageRegime::MarxianReserveArmy
            {
                base_labor
            } else {
                base_labor * (1.0 + physics.employment_shortfall_labor_intensity * marxian_shortfall)
            };
            if physics.employment_shortfall_labor_retention > 0.0
                && physics.wage_regime == WageRegime::MarxianReserveArmy
            {
                desired_labor[s] += self.state.outputs[s]
                    * self.state.tech.direct_labor[s]
                    / effort_mult
                    * physics.employment_shortfall_labor_retention
                    * marxian_shortfall;
            }
        }
        let supply_chain_bottleneck = bottleneck_sum / NUM_SECTORS as f64;

        let total_desired: f64 = desired_labor.iter().sum();
        let labor_scale = if total_desired > productive_labor_cap {
            productive_labor_cap / total_desired
        } else {
            1.0
        };

        let mut realized_output = [0.0; NUM_SECTORS];
        let mut actual_labor = [0.0; NUM_SECTORS];
        for s in 0..NUM_SECTORS {
            realized_output[s] = (planned_output[s] * labor_scale).max(0.5);
            actual_labor[s] = desired_labor[s] * labor_scale;
        }

        let mut labor_market_flows = None;
        let mut open_vacancies_by_sector = [0.0; NUM_SECTORS];
        let mut firm_employment = None;
        let refinancing = physics.credit_refinancing;
        let collateral_multiplier = refinancing.map_or(1.0, |terms| 1.0 - terms.panic_collateral_haircut * panic_i);
        let mut payroll_limits = [Money::ZERO; NUM_SECTORS];
        if asset_based_payroll_credit {
            let prior_cash = self.state.last_firm_operating_cash.unwrap_or([Money::ZERO; NUM_SECTORS]);
            let advance = physics.payroll_inventory_advance_rate.unwrap_or(0.65);
            for (s, sector) in SectorId::ALL.iter().enumerate() {
                let inventory = match sector {
                    SectorId::Agriculture | SectorId::FossilEnergy | SectorId::MiningMetallurgy
                    | SectorId::HeavyMachinery | SectorId::Chemicals | SectorId::ConsumerMfg => {
                        self.state.inventories[s].min(self.state.outputs[s]).max(0.0)
                    }
                    _ => 0.0,
                };
                let secured = Money::checked_from_f64(
                    advance * inventory * transaction_prices[s].max(0.0) * collateral_multiplier,
                ).ok_or(LedgerError::ArithmeticOverflow)?;
                payroll_limits[s] = secured.max(prior_cash[s]);
            }
        }
        let opening_employer_cash = self.state.ledger.firm_deposits;
        let mut payroll_arrears = [Money::ZERO; NUM_SECTORS];
        let mut refinancing_flows = if refinancing.is_some() {
            crate::working_credit::reconcile_cohorts(&mut self.state.payroll_loan_cohorts, &self.state.ledger)?;
            let payroll_reserve = std::array::from_fn(|s| Money::from_f64(actual_labor[s] * self.state.nominal_wage
                + FIRM_CASH_BUFFER_SHARE * self.state.ledger.firm_capital_stock[s]));
            let solvent = self.state.ledger.bank_car() >= self.state.policy.car_minimum
                && self.state.ledger.bank_lcr() >= self.state.policy.lcr_minimum;
            let approval = if solvent && self.ablation.enable_endogenous_bank_credit { payroll_approval_share } else { 0.0 };
            let flows = crate::working_credit::renew_due(&mut self.state.payroll_loan_cohorts,
                &mut self.state.ledger, next_tick, physics.payroll_loan_maturity_months,
                payroll_reserve, payroll_limits, approval)?;
            for (s, limit) in payroll_limits.iter_mut().enumerate() {
                payroll_arrears[s] = crate::working_credit::due_principal(&self.state.payroll_loan_cohorts, s, next_tick);
                if payroll_arrears[s] > Money::ZERO {
                    *limit = Money::ZERO;
                }
            }
            Some(flows)
        } else { None };
        let recruiting_sensitivity = physics.labor_market_matching
            .map_or(0.0, |matching| matching.recruiting_intensity_sensitivity);
        if let Some(matching) = physics.labor_market_matching {
            let nominal_approval_share = if self.ablation.enable_endogenous_bank_credit { payroll_approval_share } else { 1.0 };
            let mut credit_approval_shares = [nominal_approval_share; NUM_SECTORS];
            let opening_jobs = self.state.paid_sector_jobs.unwrap_or_else(|| {
                // Historical saves contain only aggregate employment. Allocate
                // it using existing sector technology/output, never target unemployment.
                let weights = std::array::from_fn::<_, NUM_SECTORS, _>(|s|
                    self.state.outputs[s] * self.state.tech.direct_labor[s]);
                let total = weights.iter().sum::<f64>();
                let private_jobs = (self.state.employed_labor
                    - self.state.total_labor_force * admin_labor_share).max(0.0);
                weights.map(|w| if total > 0.0 { private_jobs * w / total } else { 0.0 })
            });
            let credit_offer = if matching.finance_constrained_vacancies {
                let credit_offer = if asset_based_payroll_credit && self.ablation.enable_endogenous_bank_credit {
                    let loan_ratio = self.state.ledger.total_loans().to_f64() / (12.0 * prev_nom_gdp_est).max(1.0);
                    let buffer = countercyclical_capital_buffer(loan_ratio, firm_credit_to_gdp_limit);
                    let car_min = self.state.policy.car_minimum + buffer;
                    let bank_cap = self.state.ledger.credit_capacity(
                        car_min,
                        self.state.policy.lcr_minimum,
                        self.state.policy.reserve_requirement,
                        physics.credit_regime,
                    )?;
                    let mut headrooms = [Money::ZERO; NUM_SECTORS];
                    for s in 0..NUM_SECTORS {
                        headrooms[s] = payroll_limits[s]
                            .checked_sub(self.state.ledger.payroll_revolver_balance(s))
                            .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
                    }
                    let allocated = pro_rata_credit_allocation(headrooms, bank_cap)?;
                    let mut offers = [Money::ZERO; NUM_SECTORS];
                    for s in 0..NUM_SECTORS {
                        if matching.job_adjustment.is_some() {
                            // Group offers reserve capacity. The haircut applies to the
                            // actual payroll advance, after matching determines demand.
                            offers[s] = allocated[s];
                            if headrooms[s] > Money::ZERO {
                                credit_approval_shares[s] = nominal_approval_share
                                    * allocated[s].to_f64() / headrooms[s].to_f64();
                            }
                        } else {
                            offers[s] = allocated[s].checked_mul_rate(payroll_approval_share)
                                .ok_or(LedgerError::ArithmeticOverflow)?;
                        }
                    }
                    offers
                } else {
                    [Money::ZERO; NUM_SECTORS]
                };
                Some(credit_offer)
            } else {
                None
            };
            let opening_vacancies = credit_offer.and(self.state.open_sector_vacancies)
                .unwrap_or([0.0; NUM_SECTORS]);
            let wage = self.state.nominal_wage.max(1e-6);
            let (hours, flows) = if let Some(adjustment) = matching.job_adjustment {
                let mut employers = self.state.firm_employment.clone().unwrap_or_else(|| {
                    crate::labor::FirmEmployment::new(opening_jobs, opening_vacancies, self.state.demand)
                });
                let (hours, flows) = employers.plan(matching, adjustment, crate::labor::FirmLaborInputs {
                    desired_hours: actual_labor,
                    orders: self.state.demand,
                    investment_rate: physics.capital_settlement.map(|_| self.state.investment_rate),
                    capital_credit_fill: self.state.last_capital_credit_fill,
                    cash: opening_employer_cash,
                    cash_after_renewal: self.state.ledger.firm_deposits,
                    credit_offer: credit_offer.unwrap(),
                    wage,
                    upstream_readiness,
                    credit_approval_shares,
                    overdue_payroll_hours: payroll_arrears.map(|arrears| arrears.to_f64() / wage),
                    workers: productive_labor_cap,
                })?;
                firm_employment = Some(employers);
                (hours, flows)
            } else {
                let postable_job_cap = credit_offer.map(|offer| std::array::from_fn(|s| {
                    (self.state.ledger.firm_deposits[s].max_zero() + offer[s]).to_f64() / wage
                }));
                let recruiting_intensity = self.state.recruiting_outlook
                    .filter(|_| recruiting_sensitivity > 0.0)
                    .map(|outlook| outlook.intensity(recruiting_sensitivity))
                    .filter(|weights| weights.iter().any(|weight| *weight != 1.0));
                let (jobs, vacancies, flows) = crate::labor::match_jobs(
                    matching, opening_jobs, opening_vacancies, actual_labor,
                    productive_labor_cap, postable_job_cap, recruiting_intensity,
                );
                open_vacancies_by_sector = vacancies;
                (jobs, flows)
            };
            for s in 0..NUM_SECTORS {
                let fill = if actual_labor[s] > 0.0 { hours[s] / actual_labor[s] } else { 0.0 };
                realized_output[s] *= fill;
            }
            actual_labor = hours;
            labor_market_flows = Some(flows);
        }

        crate::working_credit::reconcile_cohorts(&mut self.state.payroll_loan_cohorts, &self.state.ledger)?;
        let protected_before_maturity = crate::working_credit::protected_principal(&self.state.payroll_loan_cohorts)?;
        if refinancing.is_none() {
            self.state.payroll_loan_cohorts.retain(|cohort| cohort.matures_at > next_tick);
        }
        let mut protected_payroll = crate::working_credit::protected_principal(&self.state.payroll_loan_cohorts)?;
        if let Some(audit) = credit_audit.as_deref_mut() {
            audit.newly_matured_payroll_principal = if let Some(flows) = &refinancing_flows { flows.matured } else {
                SfcLedger::checked_sum(protected_before_maturity)?
                    .checked_sub(SfcLedger::checked_sum(protected_payroll)?)
                    .ok_or(LedgerError::ArithmeticOverflow)?
            };
        }
        let mut new_payroll_principal = [Money::ZERO; NUM_SECTORS];

        // Settle principal from cash already on hand before applying the loan-stock cap.
        // Reserve the current payroll and the ordinary operating buffer. Income
        // from sales later this month does not support an advance now.
        let mut wage_bills = actual_labor.map(|labor| Money::from_f64(labor * self.state.nominal_wage));
        if let Some(sectors) = labor_market_flows.as_ref()
            .and_then(|flows| flows.firm_employment.as_ref())
            .and_then(|firms| firms.sectors.as_ref())
        {
            for (bill, sector) in wage_bills.iter_mut().zip(sectors.iter()) {
                *bill = crate::labor::FirmEmployment::wage_bill(sector, self.state.nominal_wage)?;
            }
        }
        let payroll_credit_limit_active = !asset_based_payroll_credit && firm_credit_to_gdp_limit > 0.0;
        let revolving_payroll_credit = asset_based_payroll_credit
            || (payroll_credit_limit_active && physics.revolving_payroll_credit);
        let mut opening_principal_payments = [Money::ZERO; NUM_SECTORS];
        if revolving_payroll_credit {
            for s in 0..NUM_SECTORS {
                let cash_buffer = Money::from_f64(
                    FIRM_CASH_BUFFER_SHARE * self.state.ledger.firm_capital_stock[s],
                );
                let free_cash = self.state.ledger.firm_deposits[s]
                    .checked_sub(wage_bills[s])
                    .and_then(|cash| cash.checked_sub(cash_buffer))
                    .ok_or(LedgerError::ArithmeticOverflow)?
                    .max_zero();
                let repayment = free_cash.checked_mul_rate(FIRM_REPAYMENT_SURPLUS_SHARE)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                opening_principal_payments[s] = self.state.ledger.repay_loan_preserving_payroll(s, repayment, protected_payroll[s]);
            }
        }
        let mut bank_principal_repayments = SfcLedger::checked_sum(opening_principal_payments)?;
        if let Some(flows) = &refinancing_flows { bank_principal_repayments += flows.prepaid_from_cash; }

        // Wage settlements in exact i128 Money
        let credit_regime = physics.credit_regime;
        let bank_capital_buffer = if asset_based_payroll_credit {
            let loan_ratio = self.state.ledger.total_loans().to_f64() / (12.0 * prev_nom_gdp_est).max(1.0);
            countercyclical_capital_buffer(loan_ratio, firm_credit_to_gdp_limit)
        } else {
            0.0
        };
        let bank_car_minimum = self.state.policy.car_minimum + bank_capital_buffer;
        let state_quota = matches!(
            credit_regime,
            crate::policy::CreditRegime::StateQuotaPriority
        );
        let mut ordinary_credit = Money::ZERO;
        if self.ablation.enable_endogenous_bank_credit && state_quota {
            let total_capacity = self.state.ledger.credit_capacity(
                bank_car_minimum,
                self.state.policy.lcr_minimum,
                self.state.policy.reserve_requirement,
                credit_regime,
            )?;
            let reserved_credit = total_capacity
                .checked_mul_rate(self.state.policy.policy_credit_quota)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            ordinary_credit = total_capacity
                .checked_sub(reserved_credit)
                .ok_or(LedgerError::ArithmeticOverflow)?;
        }
        let interfirm_issued = if physics.interfirm_cash_pool_share > 0.0 {
            let flows = settle_interfirm_pool(
                &mut self.state.ledger,
                wage_bills,
                physics.interfirm_cash_pool_share,
            )?;
            let issued = flows.interfirm_issued;
            if let Some(audit) = credit_audit.as_deref_mut() {
                *audit = flows;
            }
            issued
        } else {
            Money::ZERO
        };
        let macro_rule_output_gap = if physics.nominal_anchor == NominalAnchor::MonetaryAggregateRule {
            let anchor = *self.state.money_rule_gdp_anchor
                .get_or_insert(prev_nom_gdp_est.max(1e-9));
            let start_tick = *self.state.money_rule_start_tick.get_or_insert(next_tick);
            let x = prev_nom_gdp_est.max(1e-9).ln();
            let x_star = anchor.max(1e-9).ln()
                + physics.money_growth_target * next_tick.saturating_sub(start_tick) as f64 / 12.0;
            x_star - x
        } else { 0.0 };
        let macro_velocity_change = if physics.nominal_anchor == NominalAnchor::MonetaryAggregateRule {
            let deposits = self.state.ledger.total_money_supply_m1().to_f64().max(1.0);
            let current_velocity_log = (prev_nom_gdp_est.max(1e-9) / deposits).ln();
            self.state.last_nominal_velocity_log.map_or(0.0, |previous| current_velocity_log - previous)
        } else { 0.0 };
        let macro_delta_b = if physics.nominal_anchor == NominalAnchor::MonetaryAggregateRule {
            // McCallum-style monthly signal: Δb = Δx* - Δv + 0.5(x* - x).
            physics.money_growth_target / 12.0 - macro_velocity_change
                + 0.5 * macro_rule_output_gap
        } else { 0.0 };
        let m1_before_originations = self.state.ledger.total_money_supply_m1();
        let macro_credit_cap = if physics.nominal_anchor == NominalAnchor::MonetaryAggregateRule {
            macro_credit_incremental_budget(m1_before_originations, macro_delta_b)?
        } else { Money(i128::MAX) };
        let credit_cap_active = payroll_credit_limit_active
            || physics.nominal_anchor == NominalAnchor::MonetaryAggregateRule;
        let loans_before_origination = self.state.ledger.total_loans();
        let payroll_stock_limit = if payroll_credit_limit_active {
            Some(Money::checked_from_f64(
                12.0 * prev_nom_gdp_est.max(0.0) * firm_credit_to_gdp_limit,
            ).ok_or(LedgerError::ArithmeticOverflow)?)
        } else {
            None
        };
        let payroll_stock_headroom = if let Some(stock_limit) = payroll_stock_limit {
            Some(stock_limit.checked_sub(loans_before_origination)
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero())
        } else {
            None
        };
        let incremental_credit_cap = payroll_stock_headroom
            .map_or(macro_credit_cap, |headroom| macro_credit_cap.min(headroom));
        if let Some(audit) = credit_audit.as_deref_mut() {
            audit.macro_credit_cap = (physics.nominal_anchor == NominalAnchor::MonetaryAggregateRule)
                .then_some(macro_credit_cap);
            audit.payroll_stock_limit = payroll_stock_limit;
            audit.payroll_stock_headroom = payroll_stock_headroom;
            audit.effective_credit_cap = credit_cap_active.then_some(incremental_credit_cap);
        }
        let uses_loanable_funds = physics.interest_rate_closure == InterestRateClosure::LoanableFundsClearing;
        let bank_origination_capacity = if uses_loanable_funds || credit_audit.is_some() {
            self.state.ledger.credit_capacity(
                bank_car_minimum,
                self.state.policy.lcr_minimum,
                self.state.policy.reserve_requirement,
                credit_regime,
            )?
        } else {
            Money::ZERO
        };
        let mut group_credit_needs = None;
        if let Some(employers) = firm_employment.as_mut() {
            let sectors = labor_market_flows.as_mut().unwrap()
                .firm_employment.as_mut().unwrap().sectors.as_mut().unwrap();
            let mut needs = [Money::ZERO; NUM_SECTORS];
            for (s, sector) in sectors.iter_mut().enumerate() {
                employers.reconcile_sector_cash(s, sector, self.state.ledger.firm_deposits[s])?;
                needs[s] = employers.credit_need(s, sector, self.state.nominal_wage)?;
            }
            group_credit_needs = Some(needs);
        }
        let mut working_capital_headroom = Money::ZERO;
        let mut borrower_credit_allocation = [Money::ZERO; NUM_SECTORS];
        if asset_based_payroll_credit {
            let mut eligible = [Money::ZERO; NUM_SECTORS];
            for s in 0..NUM_SECTORS {
                // Use the larger of two underwriting routes, without adding the
                // stock and cash flow that can arise from selling the same stock.
                let borrower_headroom = payroll_limits[s]
                    .checked_sub(self.state.ledger.payroll_revolver_balance(s))
                    .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
                working_capital_headroom = working_capital_headroom.checked_add(borrower_headroom)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let wage_gap = if let Some(needs) = &group_credit_needs {
                    needs[s]
                } else {
                    wage_bills[s].checked_sub(self.state.ledger.firm_deposits[s])
                        .ok_or(LedgerError::ArithmeticOverflow)?.max_zero()
                };
                eligible[s] = wage_gap.min(borrower_headroom);
            }
            borrower_credit_allocation = pro_rata_credit_allocation(
                eligible, bank_origination_capacity.min(incremental_credit_cap),
            )?;
        }
        if let Some(audit) = credit_audit.as_deref_mut() {
            audit.bank_origination_capacity = bank_origination_capacity;
            audit.bank_capital_buffer = bank_capital_buffer;
            audit.working_capital_headroom = working_capital_headroom;
        }
        let mut macro_credit_allocation = [Money::ZERO; NUM_SECTORS];
        let mut anchor_wage_gaps = [Money::ZERO; NUM_SECTORS];
        let mut anchor_extra_requests = [Money::ZERO; NUM_SECTORS];
        let mut anchor_wage_allocation = [Money::ZERO; NUM_SECTORS];
        let mut anchor_extra_allocation = [Money::ZERO; NUM_SECTORS];
        let mut anchor_rationed_demand = Money::ZERO;
        let uses_legacy_credit_anchor = credit_anchor_active && !asset_based_payroll_credit;
        if uses_legacy_credit_anchor {
            for s in 0..NUM_SECTORS {
                anchor_wage_gaps[s] = wage_bills[s].checked_sub(self.state.ledger.firm_deposits[s])
                    .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            }
            let wage_gap_total = anchor_wage_gaps.iter().try_fold(Money::ZERO, |sum, gap| {
                sum.checked_add(*gap).ok_or(LedgerError::ArithmeticOverflow)
            })?;
            let target_gap = credit_anchor_target.unwrap().checked_sub(loans_before_origination)
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            let delta_demand = target_gap.checked_mul_rate(1.0 - (1.0 - 0.30_f64).powf(1.0 / 12.0))
                .ok_or(LedgerError::ArithmeticOverflow)?;
            // Pool-financed wages fulfill the same demand floor as bank-financed wages.
            let delta_demand = if interfirm_issued > Money::ZERO {
                delta_demand.checked_sub(interfirm_issued)
                    .ok_or(LedgerError::ArithmeticOverflow)?.max_zero()
            } else {
                delta_demand
            };
            let total_requested = wage_gap_total.max(delta_demand);
            let extra_requested = total_requested.checked_sub(wage_gap_total)
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            let capital_weights = std::array::from_fn(|s| Money::from_f64(
                self.state.ledger.firm_capital_stock[s].max(0.0)));
            anchor_extra_requests = pro_rata_distribute(extra_requested, capital_weights)?;
            if credit_cap_active {
                let wage_cap = incremental_credit_cap.min(wage_gap_total);
                anchor_wage_allocation = pro_rata_credit_allocation(anchor_wage_gaps, wage_cap)?;
                let allocated_wages = anchor_wage_allocation.iter().try_fold(Money::ZERO, |sum, v| {
                    sum.checked_add(*v).ok_or(LedgerError::ArithmeticOverflow)
                })?;
                let remaining_cap = incremental_credit_cap.checked_sub(allocated_wages)
                    .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
                anchor_extra_allocation = pro_rata_credit_allocation(anchor_extra_requests, remaining_cap)?;
                let cap_eligible = total_requested.min(incremental_credit_cap);
                anchor_rationed_demand = total_requested.checked_sub(cap_eligible)
                    .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            } else {
                anchor_wage_allocation = anchor_wage_gaps;
                anchor_extra_allocation = anchor_extra_requests;
            }
        } else if credit_cap_active && !asset_based_payroll_credit {
            let mut eligible = [Money::ZERO; NUM_SECTORS];
            for s in 0..NUM_SECTORS {
                if self.ablation.enable_endogenous_bank_credit && self.state.ledger.firm_deposits[s] < wage_bills[s] {
                    let gap = wage_bills[s].checked_sub(self.state.ledger.firm_deposits[s])
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                    eligible[s] = if self.ablation.enable_financial_accelerator {
                        let efp = self.state.finance.sector_efp[s] + meso_efp_spread;
                        gap.checked_mul_rate((1.0 - 8.0 * (efp - 0.015).max(0.0)).clamp(0.5, 1.0))
                            .ok_or(LedgerError::ArithmeticOverflow)?
                    } else { gap };
                }
            }
            macro_credit_allocation = pro_rata_credit_allocation(eligible, incremental_credit_cap)?;
        }
        let mut total_firm_wages = Money::ZERO;
        let mut observed_loan_demand = 0.0;
        let loan_supply_at_opening = uses_loanable_funds.then(|| {
            let supply = if asset_based_payroll_credit {
                bank_origination_capacity.min(working_capital_headroom).min(incremental_credit_cap)
            } else {
                bank_origination_capacity
            };
            supply.to_f64() * payroll_approval_share
        });
        let opening_bank_loans = credit_audit.as_ref().map(|_| self.state.ledger.bank_loans);
        let mut panic_credit_withheld = Money::ZERO;
        // Apply the lending shock at approval after ordinary risk and credit limits.
        // This operates in the current month's settlement, before sector EFPs are updated.
        let mut apply_panic_approval = |offer: Money| -> Result<Money, LedgerError> {
            if payroll_approval_share == 1.0 {
                return Ok(offer);
            }
            let approved = offer.checked_mul_rate(payroll_approval_share)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            panic_credit_withheld = offer.checked_sub(approved)
                .and_then(|withheld| panic_credit_withheld.checked_add(withheld))
                .ok_or(LedgerError::ArithmeticOverflow)?;
            Ok(approved)
        };
        // Both the firm stock ceiling and the monetary rule can deny payroll
        // advances. Unfunded labor must not produce output under either cap.
        let payroll_is_finance_constrained = asset_based_payroll_credit || credit_cap_active || physics.labor_market_matching.is_some()
            || ((panic_i > 0.0 || payroll_approval_share < 1.0) && self.ablation.enable_endogenous_bank_credit);
        let mut total_payroll_originated = Money::ZERO;
        let finance_constrained_vacancies = physics
            .labor_market_matching
            .is_some_and(|matching| matching.finance_constrained_vacancies);
        for s in 0..NUM_SECTORS {
            let wage_bill = wage_bills[s];
            let sector_gap = wage_bill.checked_sub(self.state.ledger.firm_deposits[s])
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            let gap = group_credit_needs.filter(|_| asset_based_payroll_credit)
                .map_or(sector_gap, |needs| needs[s]);
            if let Some(audit) = credit_audit.as_deref_mut() {
                audit.payroll_credit_demand = audit.payroll_credit_demand.checked_add(gap)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
            let mut payroll_advance = Money::ZERO;
            let mut payroll_approved = Money::ZERO;
            if asset_based_payroll_credit && self.ablation.enable_endogenous_bank_credit {
                observed_loan_demand += gap.to_f64();
                let capacity = self.state.ledger.credit_capacity(
                    bank_car_minimum,
                    self.state.policy.lcr_minimum,
                    self.state.policy.reserve_requirement,
                    credit_regime,
                )?;
                let limited_by_quota = state_quota && !SectorId::ALL[s].is_necessity();
                let permitted = if limited_by_quota { capacity.min(ordinary_credit) } else { capacity };
                payroll_approved = apply_panic_approval(borrower_credit_allocation[s].min(permitted))?;
                payroll_advance = self.state.ledger.post_payroll_loan(s, payroll_approved)?;
                if limited_by_quota {
                    ordinary_credit = ordinary_credit.checked_sub(payroll_advance)
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                }
            } else if uses_legacy_credit_anchor && self.ablation.enable_endogenous_bank_credit {
                observed_loan_demand += anchor_wage_gaps[s].to_f64() + anchor_extra_requests[s].to_f64();
                let capacity = self.state.ledger.credit_capacity(
                    self.state.policy.car_minimum,
                    self.state.policy.lcr_minimum,
                    self.state.policy.reserve_requirement,
                    credit_regime,
                )?;
                let limited_by_quota = state_quota && !SectorId::ALL[s].is_necessity();
                let permitted = if limited_by_quota { capacity.min(ordinary_credit) } else { capacity };
                let funding_share = if self.ablation.enable_financial_accelerator {
                    let efp = self.state.finance.sector_efp[s] + meso_efp_spread;
                    (1.0 - 8.0 * (efp - 0.015).max(0.0)).clamp(0.5, 1.0)
                } else { 1.0 };
                let wage_offer = anchor_wage_allocation[s].mul_rate(funding_share).min(permitted);
                payroll_advance = self.state.ledger.post_loan(s, apply_panic_approval(wage_offer)?)?;
                // Cash withheld from payroll does not move into the extra lending tranche.
                let extra_headroom = permitted.checked_sub(wage_offer)
                    .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
                let extra_offer = anchor_extra_allocation[s].mul_rate(funding_share).min(extra_headroom);
                let extra_granted = self.state.ledger.post_loan(s, apply_panic_approval(extra_offer)?)?;
                total_payroll_originated = total_payroll_originated
                    .checked_add(extra_granted)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                if limited_by_quota {
                    ordinary_credit = ordinary_credit.checked_sub(payroll_advance)
                        .and_then(|value| value.checked_sub(extra_granted))
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                }
            } else if !asset_based_payroll_credit && !credit_anchor_active
                && self.ablation.enable_endogenous_bank_credit
                && self.state.ledger.firm_deposits[s] < wage_bill
            {
                let gap = wage_bill
                    .checked_sub(self.state.ledger.firm_deposits[s])
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                observed_loan_demand += gap.to_f64();
                let capacity = self.state.ledger.credit_capacity(
                    self.state.policy.car_minimum,
                    self.state.policy.lcr_minimum,
                    self.state.policy.reserve_requirement,
                    credit_regime,
                )?;
                let limited_by_quota = state_quota && !SectorId::ALL[s].is_necessity();
                let permitted = if limited_by_quota {
                    capacity.min(ordinary_credit)
                } else {
                    capacity
                };
                // Price credit risk on the requested advance as well as on existing
                // debt. Regulatory headroom alone can cover the full wage gap in a panic.
                let eligible_gap = if self.ablation.enable_financial_accelerator {
                    let efp = self.state.finance.sector_efp[s] + meso_efp_spread;
                    let funding_share = (1.0 - 8.0 * (efp - 0.015).max(0.0)).clamp(0.5, 1.0);
                    gap.checked_mul_rate(funding_share)
                        .ok_or(LedgerError::ArithmeticOverflow)?
                } else {
                    gap
                };
                let loan_request = eligible_gap.min(permitted);
                let loan_offer = if credit_cap_active {
                    loan_request.min(macro_credit_allocation[s])
                } else {
                    loan_request
                };
                payroll_advance = self.state.ledger.post_loan(s, apply_panic_approval(loan_offer)?)?;
                if limited_by_quota {
                    ordinary_credit = ordinary_credit
                        .checked_sub(payroll_advance)
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                }
            }
            let group_payroll = if let Some(employers) = firm_employment.as_mut() {
                Some(employers.settle_payroll(
                    labor_market_flows.as_mut().unwrap(), s, self.state.nominal_wage,
                    self.state.ledger.firm_deposits[s], payroll_advance, asset_based_payroll_credit,
                )?)
            } else {
                None
            };
            let paid = group_payroll.map_or_else(
                || wage_bill.min(self.state.ledger.firm_deposits[s].max_zero()),
                |(paid, _)| paid,
            );
            total_payroll_originated = total_payroll_originated
                .checked_add(payroll_advance)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            if asset_based_payroll_credit && physics.payroll_loan_maturity_months > 0 {
                new_payroll_principal[s] = payroll_advance;
                protected_payroll[s] = protected_payroll[s].checked_add(payroll_advance)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
            if let Some(audit) = credit_audit.as_deref_mut() {
                audit.bank_payroll_originations = audit.bank_payroll_originations.checked_add(payroll_advance)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                audit.unfunded_payroll = wage_bill.checked_sub(paid)
                    .and_then(|gap| audit.unfunded_payroll.checked_add(gap))
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
            if let Some((_, hours)) = group_payroll {
                if let Some(audit) = credit_audit.as_deref_mut() {
                    audit.payroll_rationed_labor += actual_labor[s] - hours;
                }
                if actual_labor[s] > 0.0 {
                    realized_output[s] *= hours / actual_labor[s];
                }
                actual_labor[s] = hours;
                wage_bills[s] = paid;
            } else if payroll_is_finance_constrained && paid < wage_bill {
                let funded_share = paid.to_f64() / wage_bill.to_f64();
                if let Some(audit) = credit_audit.as_deref_mut() {
                    audit.payroll_rationed_labor += actual_labor[s] * (1.0 - funded_share);
                }
                actual_labor[s] *= funded_share;
                realized_output[s] *= funded_share;
                wage_bills[s] = paid;
                if finance_constrained_vacancies {
                    if let Some(flows) = labor_market_flows.as_mut() {
                        flows.vacancy_cancellations += open_vacancies_by_sector[s];
                        open_vacancies_by_sector[s] = 0.0;
                    }
                }
            }
            self.state
                .ledger
                .transfer_deposits(Account::Firm(s), Account::HouseholdHighMpc, paid);
            if let Some(flows) = refinancing_flows.as_mut() {
                let borrower = &mut flows.by_borrower[s];
                borrower.payroll_application = gap;
                borrower.payroll_approved = payroll_approved;
                borrower.payroll_drawn = payroll_advance;
                borrower.bank_principal_recovered = borrower.prepaid_from_cash + opening_principal_payments[s];
                borrower.wages_paid = paid;
            }
            total_firm_wages += paid;
        }
        if let (Some(audit), Some(opening)) = (credit_audit.as_deref_mut(), opening_bank_loans) {
            let mut originations = [Money::ZERO; NUM_SECTORS];
            for s in 0..NUM_SECTORS {
                originations[s] = self.state.ledger.bank_loans[s]
                    .checked_sub(opening[s])
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
            audit.bank_originations = SfcLedger::checked_sum(originations)?;
            audit.panic_credit_withheld = panic_credit_withheld;
        }
        for (inventory, output) in self.state.inventories.iter_mut().zip(realized_output) {
            *inventory += output;
        }
        if new_payroll_principal.iter().any(|amount| *amount > Money::ZERO) {
            self.state.payroll_loan_cohorts.push(crate::working_credit::PayrollLoanCohort {
                matures_at: next_tick.saturating_add(physics.payroll_loan_maturity_months),
                principal: new_payroll_principal,
            });
        }
        if let Some(flows) = labor_market_flows.as_mut() {
            if let Some(employers) = firm_employment.as_ref() {
                let (jobs, vacancies) = employers.paid_jobs_and_vacancies();
                self.state.paid_sector_jobs = Some(jobs);
                open_vacancies_by_sector = vacancies;
            } else {
                let paid_jobs = actual_labor.iter().sum::<f64>();
                flows.financing_job_losses = (flows.closing_paid_jobs - paid_jobs).max(0.0);
                flows.closing_paid_jobs = paid_jobs;
                flows.closing_vacancies = open_vacancies_by_sector.iter().sum();
                self.state.paid_sector_jobs = Some(actual_labor);
            }
            self.state.open_sector_vacancies = finance_constrained_vacancies.then_some(open_vacancies_by_sector);
        } else {
            self.state.paid_sector_jobs = None;
            self.state.open_sector_vacancies = None;
        }
        self.state.employed_labor = self.state.paid_sector_jobs.unwrap_or(actual_labor).iter().sum::<f64>()
            + self.state.total_labor_force * admin_labor_share;
        let unemployment_rate =
            (1.0 - self.state.employed_labor / self.state.total_labor_force).clamp(0.0, 1.0);

        let admin_wages = Money::from_f64(
            self.state.total_labor_force * admin_labor_share * self.state.nominal_wage,
        );

        let capital_orders = physics.capital_settlement.map(|terms| {
            crate::capital::CapitalOrders::from_opening_stock(
                self.state.ledger.firm_capital_stock,
                self.state.investment_rate,
                &self.state.tech.dep_matrix,
                transaction_prices,
                self.state.cpi.max(0.1),
                FIXED_CAPITAL_DEPRECIATION,
                terms,
            )
        });

        // Fixed-capital replacement is a final use. Its orders share the same
        // clearing market with material, household and government orders.
        let interfirm_demand: [f64; NUM_SECTORS] = std::array::from_fn(|supplier| {
            if let Some(orders) = capital_orders.as_ref() {
                realized_output
                    .iter()
                    .enumerate()
                    .map(|(user, output)| {
                        material_coeff[supplier][user] * (1.0 - effective_import_share[supplier]) * output
                    })
                    .sum::<f64>()
                    + orders.demand(supplier)
            } else {
                realized_output
                    .iter()
                    .enumerate()
                    .map(|(user, output)| {
                        (material_coeff[supplier][user] * (1.0 - effective_import_share[supplier])
                            + self.state.tech.dep_matrix[supplier][user])
                            * output
                    })
                    .sum()
            }
        });

        // Income taxes
        let tax_high = total_firm_wages
            .mul_rate(self.state.policy.income_tax_base)
            .min(self.state.ledger.hh_high_mpc_deposits.max_zero());
        self.state.ledger.transfer_deposits(
            Account::HouseholdHighMpc,
            Account::Government,
            tax_high,
        );

        let top_rate = (self.state.policy.income_tax_base
            + self.state.policy.income_tax_progressivity)
            .min(0.75);
        let tax_low = self
            .state
            .ledger
            .hh_low_mpc_deposits
            .max_zero()
            .mul_rate(0.04 * top_rate);
        self.state
            .ledger
            .transfer_deposits(Account::HouseholdLowMpc, Account::Government, tax_low);

        if helicopter_transfer > Money::ZERO {
            post_helicopter_transfer(&mut self.state.ledger, helicopter_transfer, &self.state.policy);
        }

        // Government outlays & exact bond financing
        let mut welfare_bill = if let Some(rate) = physics.unemployment_insurance_replacement_rate {
            Money::from_f64(rate * self.state.nominal_wage
                * (self.state.total_labor_force - self.state.employed_labor).max(0.0))
        } else {
            Money::from_f64(prev_nom_gdp_est * self.state.policy.welfare_transfer_share)
        };
        let reform_bill = Money::from_f64(prev_nom_gdp_est * costs.reform_fiscal_cost_share);
        let public_inv_bill =
            Money::from_f64(prev_nom_gdp_est * self.state.policy.public_investment_share);
        // Working-age and retired households both use public services. Price
        // the operating budget at the current price level to preserve its
        // real benchmark scale through inflation or deflation.
        let mut government_consumption = Money::from_f64(
            benchmark_gdp * physics.government_consumption_share * demographics.total_population
                / 200.0
                * self.state.cpi,
        );
        if physics.bohn_fiscal_feedback > 0.0 {
            // Δ primary surplus per month = φ (B/Y_annual - target) Y_annual / 12.
            // Both debt and GDP are opening/lagged, so no same-tick feedback loop.
            let annual_adjustment = physics.bohn_fiscal_feedback
                * (prev_debt_ratio - physics.government_debt_target) * prev_nom_gdp_est;
            if annual_adjustment > 0.0 {
                let mut cut = Money::from_f64(annual_adjustment);
                let purchase_cut = cut.min(government_consumption);
                government_consumption -= purchase_cut;
                cut -= purchase_cut;
                welfare_bill -= cut.min(welfare_bill);
            } else {
                government_consumption += Money::from_f64(-annual_adjustment);
            }
        }
        let telemetry_bill =
            Money::from_f64(prev_nom_gdp_est * self.state.policy.telemetry_investment);
        let gov_needed = admin_wages
            + welfare_bill
            + reform_bill
            + public_inv_bill
            + telemetry_bill
            + government_consumption;

        if self.state.ledger.gov_deposits < gov_needed {
            let deficit = gov_needed - self.state.ledger.gov_deposits + Money::from_f64(5.0);
            self.state.ledger.issue_gov_bonds(deficit, 0.15);
            gov_bonds_issued += deficit;
        }

        self.state.ledger.transfer_deposits(
            Account::Government,
            Account::HouseholdHighMpc,
            admin_wages + welfare_bill,
        );
        let half_ref = reform_bill.mul_rate(0.5);
        self.state.ledger.transfer_deposits(
            Account::Government,
            Account::Firm(SectorId::InfoCompute as usize),
            telemetry_bill + half_ref,
        );
        self.state.ledger.transfer_deposits(
            Account::Government,
            Account::Firm(SectorId::PublicServices as usize),
            reform_bill - half_ref,
        );

        // HANK consumption with Stone-Geary necessity lock-in & Paradox of Thrift / Hoarding SIR modulation
        let nec_price_avg = (self.state.prices[SectorId::Agriculture as usize]
            + self.state.prices[SectorId::FossilEnergy as usize]
            + self.state.prices[SectorId::Construction as usize]
            + self.state.prices[SectorId::PublicServices as usize])
            * 0.25;
        let rel_nec = (nec_price_avg / self.state.cpi.max(0.2)).clamp(0.75, 1.60);
        let basket = &self.state.household_basket;
        let base_necessity_h = HouseholdBasket::category_share(&basket.high_mpc_weights, true);
        let base_necessity_l = HouseholdBasket::category_share(&basket.low_mpc_weights, true);
        let nec_total_h = base_necessity_h * rel_nec.powf(0.55).clamp(0.50 / 0.60, 0.82 / 0.60);
        let nec_total_l = base_necessity_l * rel_nec.powf(0.35).clamp(0.18 / 0.24, 0.45 / 0.24);
        let nec_total_h = nec_total_h.min(1.0);
        let nec_total_l = nec_total_l.min(1.0);
        let share_h = HouseholdBasket::spending_shares(&basket.high_mpc_weights, nec_total_h);
        let share_l = HouseholdBasket::spending_shares(&basket.low_mpc_weights, nec_total_l);

        let thrift_drag = 0.45 * (unemployment_rate - 0.065).max(0.0);
        let panic_hoard_boost = 0.12 * politics.narrative_hoarding;
        // Household liquid-wealth spending responds to the previous market
        // return. The effect changes only deposit-funded propensities; no
        // off-ledger share asset or unbalanced capital gain is created.
        let equity_return = (self.state.finance.stock_index
            / self.state.finance.prev_stock_index.max(1.0)
            - 1.0)
            .clamp(-0.20, 0.20);
        // A 24-month net-financial-wealth target adds a small wealth effect.
        // Holdings count in wealth, while deposit balances alone fund spending;
        // illiquid securities therefore alter desired MPC only in proportion to
        // the liquid share and are never spent as if they were cash.
        let household_wealth = self.state.ledger.total_household_financial_wealth().to_f64();
        let household_liquid = (self.state.ledger.hh_high_mpc_deposits
            + self.state.ledger.hh_low_mpc_deposits).max_zero().to_f64();
        let wealth_to_income = household_wealth / prev_nom_gdp_est.max(1.0);
        let liquid_wealth_share = (household_liquid / household_wealth.max(1.0)).clamp(0.0, 1.0);
        let wealth_gap = ((2.0 - wealth_to_income) / 2.0).clamp(-1.0, 1.0) * liquid_wealth_share;
        // Intertemporal substitution (Euler / IS channel): real lending rate above
        // the neutral benchmark (3.5%) raises household saving and dampens MPC.
        let real_rate_gap =
            (self.state.effective_lending_rate - expected_inflation * 12.0 - 0.035).clamp(-0.10, 0.20);
        let mpc_high = (0.65 + 0.10 * equity_return + 0.025 * wealth_gap - thrift_drag + panic_hoard_boost
            - 0.30 * real_rate_gap
            - 0.06 * panic_i
            - 0.04 * global_recession_i)
            .clamp(0.42, 0.80);
        let mpc_low = (0.14 + 0.04 * equity_return + 0.010 * wealth_gap - 0.25 * thrift_drag
            - 0.20 * real_rate_gap
            - 0.03 * panic_i
            - 0.02 * global_recession_i)
            .clamp(0.08, 0.22);

        let c_high = self
            .state
            .ledger
            .hh_high_mpc_deposits
            .max_zero()
            .mul_rate(mpc_high);
        let c_low = self
            .state
            .ledger
            .hh_low_mpc_deposits
            .max_zero()
            .mul_rate(mpc_low);
        let gov_per_sector = public_inv_bill.mul_rate(1.0 / NUM_SECTORS as f64);

        let deposits_before_sales = (asset_based_payroll_credit || physics.capital_settlement.is_some())
            .then_some(self.state.ledger.firm_deposits);
        let recruiting_opening_cash = (recruiting_sensitivity > 0.0)
            .then_some(self.state.ledger.firm_deposits);
        let mut final_demand_qty = [0.0; NUM_SECTORS];
        let mut goods_available = [0.0; NUM_SECTORS];
        let mut settled_goods = [0.0; NUM_SECTORS];
        let mut operating_receipts = [Money::ZERO; NUM_SECTORS];
        let mut operating_purchases = [Money::ZERO; NUM_SECTORS];
        let mut input_fill = [1.0; NUM_SECTORS];
        let mut capital_fill = [1.0; NUM_SECTORS];
        let mut product_taxes = [Money::ZERO; NUM_SECTORS];
        let mut exports = Money::ZERO;
        let mut imports = Money::ZERO;

        for s in 0..NUM_SECTORS {
            let spend_h = c_high.mul_rate(share_h[s]);
            let spend_l = c_low.mul_rate(share_l[s]);
            let operating_weight = match SectorId::ALL[s] {
                SectorId::PublicServices => 0.25,
                SectorId::CleanPower => 0.12,
                SectorId::Logistics => 0.09,
                _ => 0.06,
            };
            let spend_g = gov_per_sector + government_consumption.mul_rate(operating_weight);
            let desired_qty =
                (spend_h + spend_l + spend_g).to_f64() / self.state.prices[s].max(0.1);
            let total_s_demand = interfirm_demand[s] + desired_qty + export_demand[s];
            final_demand_qty[s] = total_s_demand;

            let available = self.state.inventories[s] * (1.0 - costs.market_transaction_drag);
            goods_available[s] = available;
            let fill = if let Some(orders) = capital_orders.as_ref() {
                let capital_ordered = orders.demand(s);
                let capital_sold = capital_ordered.min(available);
                capital_fill[s] = if capital_ordered > 0.0 {
                    (capital_sold / capital_ordered).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let remaining_available = (available - capital_sold).max(0.0);
                let other_demand = (total_s_demand - capital_ordered).max(0.0);
                let other_sold = other_demand.min(remaining_available);
                if other_demand > 0.0 {
                    (other_sold / other_demand).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            } else {
                let sold = total_s_demand.min(available);
                if total_s_demand > 0.0 {
                    (sold / total_s_demand).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            };
            settled_goods[s] = (desired_qty + export_demand[s]) * fill;
            self.state.inventories[s] = (self.state.inventories[s] - settled_goods[s]).max(0.0);
            input_fill[s] = fill;
            let paid_h = spend_h.mul_rate(fill);
            let paid_l = spend_l.mul_rate(fill);
            let paid_g = spend_g.mul_rate(fill);

            self.state.ledger.transfer_deposits(
                Account::HouseholdHighMpc,
                Account::Firm(s),
                paid_h,
            );
            self.state
                .ledger
                .transfer_deposits(Account::HouseholdLowMpc, Account::Firm(s), paid_l);
            self.state
                .ledger
                .transfer_deposits(Account::Government, Account::Firm(s), paid_g);
            let export_paid = self.state.ledger.settle_trade(
                Account::RestOfWorld,
                Account::Firm(s),
                Money::from_f64(export_demand[s] * fill * transaction_prices[s]),
            )?;
            exports += export_paid;
            operating_receipts[s] = SfcLedger::checked_sum([paid_h, paid_l, paid_g, export_paid])?;

            let vat = (paid_h + paid_l)
                .mul_rate(self.state.policy.vat_rate)
                .min(self.state.ledger.firm_deposits[s].max_zero());
            product_taxes[s] = vat;
            self.state
                .ledger
                .transfer_deposits(Account::Firm(s), Account::Government, vat);
        }

        let mut input_expenses = [0.0; NUM_SECTORS];
        let mut intermediate_at_base_prices = 0.0;
        for (supplier, price) in transaction_prices.iter().copied().enumerate() {
            for (user, output) in realized_output.iter().copied().enumerate() {
                let material = material_coeff[supplier][user] * output
                    * (1.0 - effective_import_share[supplier]) * input_fill[supplier];
                let replacement = if capital_orders.is_some() {
                    0.0
                } else {
                    self.state.tech.dep_matrix[supplier][user] * output * input_fill[supplier]
                };
                // This month's supply-use table recognizes only deliveries settled in
                // this clearing. Self-use draws stock without an interfirm invoice.
                let mut delivery_share = 1.0;
                let mut material_cost = material * price;
                if supplier != user && material + replacement > 0.0 {
                    let bill = Money::from_f64((material + replacement) * price);
                    let paid = bill.min(self.state.ledger.firm_deposits[user].max_zero());
                    delivery_share = paid_delivery_share(bill, paid);
                    let replacement_share = replacement / (material + replacement);
                    let replacement_paid = paid.checked_mul_rate(replacement_share)
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                    let material_paid = paid - replacement_paid;
                    material_cost = material_paid.to_f64();
                    self.state.ledger.transfer_deposits(
                        Account::Firm(user),
                        Account::Firm(supplier),
                        paid,
                    );
                    operating_receipts[supplier] = operating_receipts[supplier].checked_add(paid)
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                    operating_purchases[user] = operating_purchases[user].checked_add(paid)
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                    if let Some(flows) = refinancing_flows.as_mut() {
                        flows.input_payments += material_paid;
                        flows.by_borrower[user].inputs_paid += material_paid;
                    }
                    if let Some(flows) = calibration.as_deref_mut() {
                        let replacement_due = bill.checked_mul_rate(replacement_share)
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        flows.replacement_orders_paid = flows.replacement_orders_paid
                            .checked_add(replacement_paid).ok_or(LedgerError::ArithmeticOverflow)?;
                        flows.replacement_orders_unpaid = replacement_due.checked_sub(replacement_paid)
                            .and_then(|unpaid| flows.replacement_orders_unpaid.checked_add(unpaid))
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                    }
                }
                let delivered = (material + replacement) * delivery_share;
                self.state.inventories[supplier] = (self.state.inventories[supplier] - delivered).max(0.0);
                settled_goods[supplier] += delivered;
                input_expenses[user] += material_cost;
                intermediate_at_base_prices += material * delivery_share * BASE_PRICES[supplier];
            }
        }
        let (import_orders, user_import_prices, import_price) = if uniform_import_price {
            let orders: [Money; NUM_SECTORS] = std::array::from_fn(|user| {
                let quantity: f64 = material_coeff
                    .iter()
                    .zip(effective_import_share)
                    .map(|(row, share)| row[user] * share * realized_output[user])
                    .sum();
                Money::from_f64(quantity * import_supply_ratio * base_import_price)
            });
            (orders, [base_import_price; NUM_SECTORS], base_import_price)
        } else {
            let mut orders = [Money::ZERO; NUM_SECTORS];
            let mut user_prices = [base_import_price; NUM_SECTORS];
            let mut total_nominal = 0.0;
            let mut total_qty = 0.0;
            for user in 0..NUM_SECTORS {
                let mut nominal = 0.0;
                let mut qty = 0.0;
                for supplier in 0..NUM_SECTORS {
                    let q = material_coeff[supplier][user]
                        * effective_import_share[supplier]
                        * realized_output[user]
                        * import_supply_ratio;
                    qty += q;
                    nominal += q * sector_import_prices[supplier];
                }
                orders[user] = Money::from_f64(nominal);
                if qty > 1e-12 {
                    user_prices[user] = nominal / qty;
                }
                total_nominal += nominal;
                total_qty += qty;
            }
            let weighted_index = if total_qty > 1e-12 {
                total_nominal / total_qty
            } else {
                base_import_price
            };
            (orders, user_prices, weighted_index)
        };
        let payable_imports = std::array::from_fn::<_, NUM_SECTORS, _>(|user| {
            import_orders[user].min(self.state.ledger.firm_deposits[user].max_zero())
        });
        let total_payable: f64 = payable_imports.iter().map(|value| value.to_f64()).sum();
        let reserve_supply = self.state.ledger.cb_fx_reserve_asset
            .min(self.state.ledger.bank_reserves).max_zero().to_f64();
        let affordability = (reserve_supply / total_payable.max(1e-6)).min(1.0);
        for user in 0..NUM_SECTORS {
            let paid = self.state.ledger.settle_trade(
                Account::Firm(user),
                Account::RestOfWorld,
                payable_imports[user].mul_rate(affordability),
            )?;
            self.state.import_financing_fill[user] = if import_orders[user] > Money::ZERO {
                paid.to_f64() / import_orders[user].to_f64()
            } else {
                1.0
            };
            imports += paid;
            if let Some(flows) = refinancing_flows.as_mut() {
                flows.by_borrower[user].inputs_paid += paid;
            }
            operating_purchases[user] = operating_purchases[user].checked_add(paid)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            input_expenses[user] += paid.to_f64();
            intermediate_at_base_prices += paid.to_f64() / user_import_prices[user];
        }
        if let Some(flows) = refinancing_flows.as_mut() { flows.input_payments += imports; }
        if let Some(employers) = firm_employment.as_mut() {
            let sectors = labor_market_flows.as_mut().unwrap()
                .firm_employment.as_mut().unwrap().sectors.as_mut().unwrap();
            for (s, sector) in sectors.iter_mut().enumerate() {
                employers.allocate_trade(s, sector, operating_receipts[s], operating_purchases[s])?;
                employers.reconcile_sector_cash(s, sector, self.state.ledger.firm_deposits[s])?;
            }
        }
        let previous_import_price = self.state.external_trade.import_price_index;
        let mean_effective_import_share =
            effective_import_share.iter().sum::<f64>() / NUM_SECTORS as f64;
        self.state.external_trade = ExternalTradeMetrics {
            exports: exports.to_f64(),
            imports: imports.to_f64(),
            trade_balance: (exports - imports).to_f64(),
            fx_reserves: self.state.ledger.cb_fx_reserve_asset.to_f64(),
            exchange_rate,
            import_price_index: import_price,
            real_exchange_rate: real_fx,
            effective_import_share: mean_effective_import_share,
        };

        let recruiting_margins = if let Some(opening) = recruiting_opening_cash {
            let mut margins = [0.0; NUM_SECTORS];
            for (s, margin) in margins.iter_mut().enumerate() {
                // This deposit change captures settled sales, input payments and product
                // taxes. Wages were paid before the opening checkpoint.
                let net_cash = self.state.ledger.firm_deposits[s].checked_sub(opening[s])
                    .and_then(|cash| cash.checked_sub(wage_bills[s]))
                    .ok_or(LedgerError::ArithmeticOverflow)?.to_f64();
                let scale = (realized_output[s] * transaction_prices[s]).max(wage_bills[s].to_f64());
                *margin = net_cash / scale.max(net_cash.abs()).max(f64::MIN_POSITIVE);
            }
            Some(margins)
        } else {
            None
        };

        // SNA production approach. Output includes inventory accumulation; only
        // delivered current inputs count as intermediate consumption. Base-price
        // valuation of output and materials gives a double-deflated volume measure.
        let gross_output: f64 = realized_output
            .iter()
            .zip(transaction_prices)
            .map(|(output, price)| output * price)
            .sum();
        let intermediate_consumption: f64 = input_expenses.iter().sum();
        let nominal_gdp = gross_output - intermediate_consumption;
        let real_gdp = realized_output
            .iter()
            .zip(BASE_PRICES)
            .map(|(output, price)| output * price)
            .sum::<f64>()
            - intermediate_at_base_prices;
        self.state.last_nominal_gdp = Some(nominal_gdp);
        if physics.real_wage_norm_adjustment > 0.0
            && physics.wage_regime == WageRegime::PhillipsCurve
        {
            self.state.real_wage_norm_last_real_gdp =
                (real_gdp.is_finite() && real_gdp > 0.0).then_some(real_gdp);
        }

        // Interest, Kornai SBC bailouts, hard-budget NPL write-offs & residual claims distribution
        let mut effective_lending_rate = self.state.policy.policy_interest_rate;
        let mut nominal_anchor_gap = if physics.nominal_anchor == NominalAnchor::MonetaryAggregateRule {
            macro_rule_output_gap
        } else { 0.0 };
        if physics.interest_rate_closure != InterestRateClosure::PolicyExogenous {
            effective_lending_rate = match physics.interest_rate_closure {
                InterestRateClosure::PolicyExogenous => self.state.policy.policy_interest_rate,
                InterestRateClosure::LoanableFundsClearing => {
                    let loan_demand = observed_loan_demand;
                    let loan_supply = loan_supply_at_opening.unwrap_or(0.0);
                    (self.state.policy.policy_interest_rate
                        + physics.interest_clearing_sensitivity
                            * (loan_demand - loan_supply) / loan_supply.max(1.0))
                        .max(0.0)
                }
                InterestRateClosure::NaturalRateGap => {
                    let natural_rate = self.state.last_real_capital_returns.iter().sum::<f64>()
                        / NUM_SECTORS as f64;
                    (self.state.effective_lending_rate + physics.natural_rate_adjustment
                        * (natural_rate - self.state.effective_lending_rate))
                        .max(0.0)
                }
            };
        }
        if physics.monetary_policy_rule == MonetaryPolicyRule::Taylor1993
            || physics.nominal_anchor == NominalAnchor::InflationTarget {
            let pi_ann = (self.state.cpi - self.state.prev_cpi) / self.state.prev_cpi.max(1e-6) * 12.0;
            let current_capital = self.state.ledger.firm_capital_stock.iter().sum::<f64>();
            let reference_capital = self.state.reference_capital.iter().sum::<f64>().max(1e-9);
            let capital_scale = (current_capital / reference_capital).max(1e-6);
            let labor_scale = (self.state.total_labor_force / 120.0).max(1e-6);
            let potential_gdp = benchmark_gdp * capital_scale.min(labor_scale);
            let output_gap = (real_gdp.max(1e-9) / potential_gdp.max(1e-9)).ln();
            nominal_anchor_gap = output_gap;
            effective_lending_rate = if physics.monetary_policy_rule == MonetaryPolicyRule::Taylor1993 {
                // Taylor (1993) Eq. 1: i = r* + pi + 0.5*(pi - pi*) + phi_y * y
                // (total inflation slope = 1.5: 1.0 Fisher parity + 0.5 policy response).
                (0.035 + pi_ann
                    + 0.5 * (pi_ann - physics.inflation_target)
                    + physics.output_gap_weight * output_gap)
                    .max(0.0)
            } else {
                (self.state.policy.policy_interest_rate + pi_ann
                    + 0.5 * (pi_ann - physics.inflation_target)
                    + physics.output_gap_weight * output_gap).max(0.0)
            };
        } else if physics.nominal_anchor == NominalAnchor::PriceLevelTarget {
            let anchor = *self.state.price_level_anchor.get_or_insert(self.state.cpi.max(1e-9));
            let anchor_tick = *self.state.price_level_anchor_tick.get_or_insert(next_tick);
            let elapsed_ticks = next_tick.saturating_sub(anchor_tick) as f64;
            let price_target = anchor * (1.0 + physics.inflation_target / 12.0).powf(elapsed_ticks);
            let log_gap = (self.state.cpi.max(1e-9) / price_target.max(1e-9)).ln();
            nominal_anchor_gap = if log_gap.abs() <= physics.price_level_band { 0.0 } else { log_gap };
            let pi_ann = (self.state.cpi - self.state.prev_cpi) / self.state.prev_cpi.max(1e-6) * 12.0;
            let target_rate = self.state.policy.policy_interest_rate + pi_ann
                + 0.5 * nominal_anchor_gap;
            effective_lending_rate = target_rate.max(0.0);
        }
        self.state.effective_lending_rate = effective_lending_rate;
        let monthly_rate = if physics.monetary_policy_rule == MonetaryPolicyRule::None
            && physics.interest_rate_closure == InterestRateClosure::PolicyExogenous
            && physics.nominal_anchor == NominalAnchor::EndogenousCredit
        {
            self.state.policy.policy_interest_rate / 12.0
        } else {
            effective_lending_rate / 12.0
        };
        let opening_capital_price = self.state.cpi.max(0.1);
        let capital_unit_cost = capital_orders.as_ref().map_or(
            [opening_capital_price; NUM_SECTORS], |orders| orders.unit_cost,
        );
        let depreciation_prices = if physics.replacement_cost_accounting {
            capital_unit_cost
        } else {
            [1.0; NUM_SECTORS]
        };
        let physical_depreciation = self.state.ledger.firm_capital_stock
            .map(|capital| FIXED_CAPITAL_DEPRECIATION * capital);
        let operating_surpluses: [f64; NUM_SECTORS] = std::array::from_fn(|s| {
            realized_output[s] * transaction_prices[s]
                - input_expenses[s]
                - wage_bills[s].to_f64()
                - physical_depreciation[s] * depreciation_prices[s]
                - product_taxes[s].to_f64()
        });
        // In a capped regime the cash-based principal sweep services outstanding
        // loans independently of the soft aggregate stock demand target.
        let credit_repayment_allocation = if credit_anchor_active && !revolving_payroll_credit {
            let mut scheduled = [Money::ZERO; NUM_SECTORS];
            for s in 0..NUM_SECTORS {
                let efp_monthly = if self.ablation.enable_financial_accelerator {
                    (self.state.finance.sector_efp[s] + meso_efp_spread) / 12.0
                } else { 0.002 };
                let interest_accrued = self.state.ledger.bank_loans[s].mul_rate(monthly_rate + efp_monthly);
                let interest_paid = interest_accrued.min(self.state.ledger.firm_deposits[s].max_zero());
                let deposits_after_interest = self.state.ledger.firm_deposits[s] - interest_paid;
                let taxable_profit = operating_surpluses[s] - interest_accrued.to_f64();
                let corp_tax = Money::from_f64(taxable_profit.max(0.0))
                    .mul_rate(self.state.policy.corp_tax_rate)
                    .min(deposits_after_interest.max_zero());
                let deposits_after_tax = deposits_after_interest - corp_tax;
                let target_cash = Money::from_f64(FIRM_CASH_BUFFER_SHARE * self.state.ledger.firm_capital_stock[s]);
                let surplus = deposits_after_tax - target_cash;
                if surplus.raw() > 0 { scheduled[s] = surplus.mul_rate(FIRM_REPAYMENT_SURPLUS_SHARE); }
            }
            let total_scheduled = scheduled.iter().try_fold(Money::ZERO, |sum, amount| {
                sum.checked_add(*amount).ok_or(LedgerError::ArithmeticOverflow)
            })?;
            let permitted_repayment = credit_anchor_opening_loans.unwrap()
                .checked_sub(credit_anchor_target.unwrap()).ok_or(LedgerError::ArithmeticOverflow)?
                .max_zero();
            Some(pro_rata_credit_allocation(scheduled, total_scheduled.min(permitted_repayment))?)
        } else { None };
        let mut total_net_surplus = 0.0;
        let mut depreciation_total = 0.0;
        let mut net_investment_total = 0.0;
        let mut gross_investment_total = 0.0;
        let mut capital_base_total = 0.0;
        let mut capacity_utilization_total = 0.0;
        let mut corporate_tax_paid = Money::ZERO;
        let mut negotiated_worker_distributions = Money::ZERO;
        let mut settled_operating_cash = [Money::ZERO; NUM_SECTORS];
        let mut total_tick_writeoff = Money::ZERO;
        let mut capital_principal_scheduled = Money::ZERO;
        let mut capital_principal_repaid = Money::ZERO;
        let mut capital_principal_written_off = Money::ZERO;
        let mut term_debt = [crate::capital::CapitalBorrowerFlows::default(); NUM_SECTORS];
        let mut overdue_finance = [Money::ZERO; NUM_SECTORS];
        let mut deferred_distributions = [[Money::ZERO; 3]; NUM_SECTORS];
        let mut deferred_negotiated = [Money::ZERO; NUM_SECTORS];
        for s in 0..NUM_SECTORS {
            let efp_monthly = if self.ablation.enable_financial_accelerator {
                (self.state.finance.sector_efp[s] + meso_efp_spread) / 12.0
            } else {
                0.002
            };
            let interest_accrued =
                self.state.ledger.bank_loans[s].mul_rate(monthly_rate + efp_monthly);
            let interest = interest_accrued.min(self.state.ledger.firm_deposits[s].max_zero());
            self.state.ledger.post_firm_bank_interest(s, interest);

            depreciation_total += physical_depreciation[s];
            let operating_surplus = operating_surpluses[s];
            total_net_surplus += operating_surplus;
            // Pigouvian carbon excise (Nordhaus DICE / DSK): levied on sectoral emissions
            // (calibrated to empirical carbon-tax revenue shares ~0.1-1.5% of GDP across [0, 0.30])
            // and deductible from corporate income tax, transferring deposits Firm -> Gov.
            let carbon_tax = if self.ablation.enable_ecology && self.state.policy.carbon_tax_rate > 0.0 {
                let abatement = if s == SectorId::CleanPower as usize {
                    1.0
                } else {
                    crate::ecology::carbon_tax_abatement(self.state.policy.carbon_tax_rate)
                };
                let levy = 0.25
                    * realized_output[s]
                    * crate::ecology::SECTOR_CARBON_INTENSITY[s]
                    * abatement
                    * self.state.policy.carbon_tax_rate
                    * transaction_prices[s];
                Money::from_f64(levy.max(0.0)).min(self.state.ledger.firm_deposits[s].max_zero())
            } else {
                Money::ZERO
            };
            if carbon_tax > Money::ZERO {
                self.state
                    .ledger
                    .transfer_deposits(Account::Firm(s), Account::Government, carbon_tax);
            }
            let taxable_profit = operating_surplus - interest_accrued.to_f64() - carbon_tax.to_f64();
            let corp_tax = Money::from_f64(taxable_profit.max(0.0))
                .mul_rate(self.state.policy.corp_tax_rate)
                .min(self.state.ledger.firm_deposits[s].max_zero());
            self.state
                .ledger
                .transfer_deposits(Account::Firm(s), Account::Government, corp_tax);
            corporate_tax_paid += corp_tax;

            if let Some(opening_cash) = deposits_before_sales {
                let operating_cash = self.state.ledger.firm_deposits[s].checked_sub(opening_cash[s])
                    .and_then(|cash| cash.checked_sub(wage_bills[s]))
                    .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
                settled_operating_cash[s] = operating_cash;
                // Collections pay down the revolver before term principal or
                // distributions. Capacity is restored only by a real repayment.
                let repayment = operating_cash.min(self.state.ledger.payroll_revolver_balance(s));
                let paid = self.state.ledger.repay_loan_preserving_payroll(s, repayment, protected_payroll[s]);
                bank_principal_repayments = bank_principal_repayments.checked_add(paid)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                if let Some(flows) = refinancing_flows.as_mut() {
                    flows.by_borrower[s].bank_principal_recovered += paid;
                }
            }
            let prior_losses = self.state.ledger.cumulative_npl_writeoffs;
            if let (Some(terms), Some(flows)) = (refinancing, refinancing_flows.as_mut()) {
                let cash = self.state.ledger.firm_deposits[s].max_zero();
                let paid = crate::working_credit::pay_due(&mut self.state.payroll_loan_cohorts,
                    &mut self.state.ledger, s, next_tick, cash);
                flows.paid_after_sales += paid;
                flows.by_borrower[s].recovered_after_sales = paid;
                flows.by_borrower[s].bank_principal_recovered += paid;
                bank_principal_repayments += paid;
                overdue_finance[s] = crate::working_credit::due_principal(&self.state.payroll_loan_cohorts, s, next_tick);
                let loss = crate::working_credit::resolve_overdue(&mut self.state.payroll_loan_cohorts,
                    &mut self.state.ledger, s, next_tick, terms.overdue_writeoff_months)?;
                flows.written_off += loss;
                flows.by_borrower[s].overdue_payroll_written_off = loss;
                total_tick_writeoff += loss;
            }
            // Existing term loans keep their schedule when new capital orders are disabled.
            let term = &mut term_debt[s];
            term.opening_principal = self.state.ledger.capital_loan_balance(s)?;
            term.matured_principal = self.state.ledger.matured_capital_principal(s, next_tick)?;
            let (cap_scheduled, cap_paid) = self.state.ledger.repay_capital_loans(
                s, next_tick, self.state.ledger.firm_deposits[s].max_zero(),
            )?;
            capital_principal_scheduled += cap_scheduled;
            term.installment_due = cap_scheduled;
            term.principal_recovered = cap_paid;
            if let Some(terms) = refinancing {
                overdue_finance[s] += cap_scheduled - cap_paid;
                let loss = self.state.ledger.write_off_matured_capital_principal(
                    s, next_tick, terms.overdue_writeoff_months,
                )?;
                term.written_off = loss;
                capital_principal_written_off += loss;
                total_tick_writeoff += loss;
            }
            if let Some(flows) = refinancing_flows.as_mut() {
                flows.by_borrower[s].bank_principal_recovered += cap_paid;
            }
            capital_principal_repaid = capital_principal_repaid
                .checked_add(cap_paid).ok_or(LedgerError::ArithmeticOverflow)?;
            bank_principal_repayments = bank_principal_repayments
                .checked_add(cap_paid).ok_or(LedgerError::ArithmeticOverflow)?;

            let target_cash = Money::from_f64(FIRM_CASH_BUFFER_SHARE * self.state.ledger.firm_capital_stock[s]);
            let surplus = self.state.ledger.firm_deposits[s] - target_cash;
            if surplus.raw() > 0 {
                let dist = surplus.mul_rate(0.30);
                let to_cap = dist.mul_rate(self.state.policy.share_capital);
                let to_lab = dist.mul_rate(self.state.policy.share_labor);
                let to_state = (dist - to_cap - to_lab).max_zero();
                let mut negotiated = Money::ZERO;
                if institutions.collective_rent_sharing > 0.0 && taxable_profit > 0.0 {
                    let earnings = Money::checked_from_f64(taxable_profit)
                        .ok_or(LedgerError::ArithmeticOverflow)?
                        .checked_sub(corp_tax).ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
                    let bargaining_weight = institutions.collective_rent_sharing
                        * self.state.policy.workplace_democracy * politics.execution_fidelity;
                    negotiated = to_cap.min(earnings).checked_mul_rate(bargaining_weight)
                        .ok_or(LedgerError::ArithmeticOverflow)?.min(to_cap);
                }
                if refinancing.is_none() {
                    self.state.ledger.transfer_deposits(Account::Firm(s), Account::HouseholdLowMpc, to_cap - negotiated);
                    self.state.ledger.transfer_deposits(Account::Firm(s), Account::HouseholdHighMpc, to_lab + negotiated);
                    self.state.ledger.transfer_deposits(Account::Firm(s), Account::Government, to_state);
                    negotiated_worker_distributions = negotiated_worker_distributions
                        .checked_add(negotiated).ok_or(LedgerError::ArithmeticOverflow)?;
                } else if overdue_finance[s] == Money::ZERO {
                    deferred_distributions[s] = [to_cap - negotiated, to_lab + negotiated, to_state];
                    deferred_negotiated[s] = negotiated;
                }

                let already_paid = opening_principal_payments[s];
                // Count the opening payment towards the same month's cash sweep.
                let repayment = if let Some(allocation) = &credit_repayment_allocation {
                    allocation[s]
                } else if revolving_payroll_credit {
                    surplus.checked_add(already_paid)
                        .and_then(|cash| cash.checked_mul_rate(FIRM_REPAYMENT_SURPLUS_SHARE))
                        .and_then(|scheduled| scheduled.checked_sub(already_paid))
                        .ok_or(LedgerError::ArithmeticOverflow)?.max_zero()
                } else {
                    surplus.mul_rate(FIRM_REPAYMENT_SURPLUS_SHARE)
                };
                let paid = self.state.ledger.repay_loan_preserving_payroll(s, repayment, protected_payroll[s]);
                bank_principal_repayments = bank_principal_repayments.checked_add(paid)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                if let Some(flows) = refinancing_flows.as_mut() {
                    flows.by_borrower[s].bank_principal_recovered += paid;
                }
            } else if surplus.raw() < 0 {
                let deficit_abs = -surplus;
                let bailout_rate = match physics.budget_constraint {
                    BudgetConstraint::LegacyPolicyDriven => self.state.policy.bailout_rate[s],
                    BudgetConstraint::HardBudget => 0.0,
                    BudgetConstraint::SoftBudgetWithMonetaryBackstop => {
                        self.state.policy.bailout_rate[s].max(0.75)
                    }
                };
                let bailout = deficit_abs.mul_rate(bailout_rate);
                if bailout.raw() > 0 {
                    if self.state.ledger.gov_deposits < bailout {
                        let (funding, monetized_share) = match physics.budget_constraint {
                            BudgetConstraint::SoftBudgetWithMonetaryBackstop => {
                                (bailout - self.state.ledger.gov_deposits, 1.0)
                            }
                            _ => (bailout, 0.20),
                        };
                        self.state.ledger.issue_gov_bonds(funding, monetized_share);
                        gov_bonds_issued += funding;
                    }
                    self.state.ledger.transfer_deposits(
                        Account::Government,
                        Account::Firm(s),
                        bailout,
                    );
                }

                // Hard-budget NPL restructuring if uncovered net worth falls below bankruptcy threshold
                let equity_proxy = self.state.ledger.firm_capital_stock[s]
                    + self.state.ledger.firm_deposits[s].to_f64()
                    - self.state.ledger.bank_loans[s].to_f64();
                let thresh = self.state.policy.bankruptcy_equity_threshold
                    * self.state.ledger.firm_capital_stock[s];
                let cap_before = self.state.ledger.capital_loan_balance(s)?;
                let revolver_before = self.state.ledger.payroll_revolver_balance(s);
                match physics.bank_resolution_regime {
                    BankResolutionRegime::CapitalBufferCap if equity_proxy < thresh => {
                        let uncovered = (deficit_abs - bailout).max_zero().mul_rate(0.08);
                        total_tick_writeoff += self.state.ledger.write_off_loan(s, uncovered);
                    }
                    BankResolutionRegime::InsolvencyWriteOffWithContagion if equity_proxy < 0.0 => {
                        // NPLs raise the common external finance premium in the finance module.
                        let insolvent_debt = Money::from_f64(-equity_proxy);
                        total_tick_writeoff += self
                            .state
                            .ledger
                            .write_off_insolvent_loan(s, insolvent_debt)?;
                    }
                    _ => {}
                }
                let cap_after = self.state.ledger.capital_loan_balance(s)?;
                if let Some(flows) = refinancing_flows.as_mut().filter(|_| revolver_before > self.state.ledger.payroll_revolver_balance(s)) {
                    let due_before = crate::working_credit::due_principal(&self.state.payroll_loan_cohorts, s, next_tick);
                    crate::working_credit::reconcile_cohorts(&mut self.state.payroll_loan_cohorts, &self.state.ledger)?;
                    let loss = due_before - crate::working_credit::due_principal(&self.state.payroll_loan_cohorts, s, next_tick);
                    flows.written_off += loss;
                    flows.by_borrower[s].overdue_payroll_written_off += loss;
                }
                term.written_off += cap_before - cap_after;
                capital_principal_written_off = cap_before
                    .checked_sub(cap_after)
                    .and_then(|written_off| capital_principal_written_off.checked_add(written_off))
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
            term.closing_matured_principal = self.state.ledger.matured_capital_principal(s, next_tick)?;
            if let Some(flows) = refinancing_flows.as_mut() {
                flows.by_borrower[s].bank_principal_written_off = self.state.ledger.cumulative_npl_writeoffs - prior_losses;
            }
        }

        let mut settled_capital = None;
        if let (Some(terms), Some(orders)) = (physics.capital_settlement, capital_orders.as_ref()) {
            let total_limit = if !self.ablation.enable_endogenous_bank_credit {
                Money::ZERO
            } else {
                let capacity = self.state.ledger.credit_capacity(
                    bank_car_minimum,
                    self.state.policy.lcr_minimum,
                    self.state.policy.reserve_requirement,
                    credit_regime,
                )?;
                if credit_cap_active {
                    let remaining_cap = incremental_credit_cap
                        .checked_sub(total_payroll_originated)
                        .ok_or(LedgerError::ArithmeticOverflow)?
                        .max_zero();
                    capacity.min(remaining_cap)
                } else {
                    capacity
                }
            };
            let mut capital_payroll_reserve = [Money::ZERO; NUM_SECTORS];
            for s in 0..NUM_SECTORS {
                let cash_buffer = Money::from_f64(
                    FIRM_CASH_BUFFER_SHARE * self.state.ledger.firm_capital_stock[s],
                );
                capital_payroll_reserve[s] = wage_bills[s]
                    .checked_add(cash_buffer)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
            let pre_capital_cash = self.state.ledger.firm_deposits;
            let mut purchases = orders.settle(
                &mut self.state.ledger,
                &mut self.state.inventories,
                capital_fill,
                transaction_prices,
                capital_payroll_reserve,
                settled_operating_cash,
                terms,
                crate::capital::CapitalCredit {
                    total_limit,
                    ordinary_limit: state_quota.then_some(ordinary_credit),
                    panic_approval_share,
                    nominal_rate: effective_lending_rate,
                    collateral_multiplier,
                    unpaid_debt_service: overdue_finance,
                },
                next_tick,
            )?;
            if let Some(employers) = firm_employment.as_mut() {
                let sectors = labor_market_flows.as_mut().unwrap()
                    .firm_employment.as_mut().unwrap().sectors.as_mut().unwrap();
                for (s, sector) in sectors.iter_mut().enumerate() {
                    employers.reconcile_sector_cash(s, sector, pre_capital_cash[s])?;
                    // Loan proceeds are spent in this clearing. The remainder is
                    // the sector buyer's cash contribution, alongside observed sales.
                    let own_cash_paid = pre_capital_cash[s].checked_add(purchases.sales[s])
                        .and_then(|cash| cash.checked_sub(self.state.ledger.firm_deposits[s]))
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                    employers.allocate_trade(s, sector, purchases.sales[s], own_cash_paid)?;
                }
            }
            purchases.flows.principal_scheduled = capital_principal_scheduled;
            purchases.flows.principal_repaid = capital_principal_repaid;
            purchases.flows.principal_written_off = capital_principal_written_off;
            purchases.flows.outstanding_principal = self.state.ledger.total_capital_loan_balance()?;
            for s in 0..NUM_SECTORS {
                let borrower = &mut purchases.flows.by_borrower[s];
                borrower.opening_principal = term_debt[s].opening_principal;
                borrower.matured_principal = term_debt[s].matured_principal;
                borrower.installment_due = term_debt[s].installment_due;
                borrower.principal_recovered = term_debt[s].principal_recovered;
                borrower.written_off = term_debt[s].written_off;
                borrower.closing_matured_principal = term_debt[s].closing_matured_principal;
                borrower.closing_principal = self.state.ledger.capital_loan_balance(s)?;
                purchases.flows.opening_replacement_cost += self.state.ledger.firm_capital_stock[s] * capital_unit_cost[s];
                purchases.flows.replacement_cost_depreciation += physical_depreciation[s] * capital_unit_cost[s];
                settled_goods[s] += purchases.sales[s].to_f64() / transaction_prices[s];
                settled_operating_cash[s] = settled_operating_cash[s]
                    .checked_add(purchases.sales[s])
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
            if let Some(audit) = credit_audit.as_deref_mut() {
                audit.bank_originations = audit.bank_originations
                    .checked_add(purchases.flows.loan_originations)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                audit.panic_credit_withheld = audit.panic_credit_withheld
                    .checked_add(purchases.panic_withheld)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
            settled_capital = Some(purchases);
        }
        self.state.last_capital_credit_fill = settled_capital.as_ref().map(|purchases| {
            std::array::from_fn(|s| {
                let borrower = purchases.flows.by_borrower[s];
                if borrower.credit_application > Money::ZERO {
                    (borrower.credit_approved.to_f64() / borrower.credit_application.to_f64())
                        .clamp(0.0, 1.0)
                } else {
                    1.0
                }
            })
        });

        if let Some(flows) = refinancing_flows.as_mut() {
            for (s, requests) in deferred_distributions.into_iter().enumerate() {
                let requested = SfcLedger::checked_sum(requests)?;
                if requested == Money::ZERO { continue; }
                let cash_buffer = Money::from_f64(FIRM_CASH_BUFFER_SHARE * self.state.ledger.firm_capital_stock[s]);
                let budget = requested.min((self.state.ledger.firm_deposits[s] - cash_buffer).max_zero());
                let scale = budget.to_f64() / requested.to_f64();
                let mut paid = requests.map(|amount| amount.mul_rate(scale));
                let largest = paid.iter().enumerate().max_by_key(|(_, amount)| *amount).unwrap().0;
                paid[largest] += budget - SfcLedger::checked_sum(paid)?;
                for (account, amount) in [Account::HouseholdLowMpc, Account::HouseholdHighMpc, Account::Government].into_iter().zip(paid) {
                    self.state.ledger.transfer_deposits(Account::Firm(s), account, amount);
                }
                flows.residual_distributions += budget;
                flows.by_borrower[s].distributions_paid = budget;
                negotiated_worker_distributions += deferred_negotiated[s].mul_rate(scale);
            }
        }

        // Treasury TGA surplus sweep: retire outstanding sovereign bonds once TGA
        // exceeds working-cash target, preventing passive tax/tariff accumulation
        // from distorting domestic liquidity.
        let tga_target = Money::from_f64(80.0 * self.state.cpi.max(0.2))
            .max(gov_needed.mul_rate(1.25));
        if self.state.ledger.gov_deposits > tga_target && self.state.ledger.gov_bonds_liab > Money::ZERO {
            let sweep = (self.state.ledger.gov_deposits - tga_target).mul_rate(0.50);
            gov_bonds_redeemed += self.state.ledger.redeem_gov_bonds(
                sweep,
                (self.state.policy.reserve_requirement * 1.25).max(0.08),
            )?;
        }
        let net_gov_bond_issuance = (gov_bonds_issued - gov_bonds_redeemed).to_f64();

        let mut investment_decisions = calibration.is_some().then(|| {
            [crate::capital::InvestmentDecision::default(); NUM_SECTORS]
        });
        for s in 0..NUM_SECTORS {
            // Kaleckian accelerator, Tobin q, and BGG financing conditions.
            // Signed utilization and profit gaps allow gross investment below
            // depreciation, with gradual adjustment and no replacement floor.
            let bgg_boost = if self.ablation.enable_financial_accelerator {
                self.state.finance.sector_invest_boost[s]
            } else {
                0.0
            };
            let operating_surplus = operating_surpluses[s];
            let old_capital = self.state.ledger.firm_capital_stock[s];
            let utilization = (realized_output[s] / productive_capacity[s]).clamp(0.0, 1.5);
            let monthly_replacement_return =
                operating_surplus / capital_unit_cost[s] / old_capital.max(1.0);
            let profit_rate = if physics.replacement_cost_accounting {
                monthly_replacement_return
            } else {
                operating_surplus / old_capital.max(1.0)
            };
            // Bhaduri-Marglin (1990) / Kalecki (1954) after-tax capital-appropriable return
            // with Furubotn-Pejovich (1970) / Dow (2003) labor-managed investment horizon factor:
            // squeezing share_capital or raising corp_tax lowers the net return driving private
            // accumulation, creating a genuine wage-led demand vs profit-led investment tradeoff.
            let after_tax_profit_rate = if profit_rate > 0.0 {
                profit_rate * (1.0 - self.state.policy.corp_tax_rate)
            } else {
                profit_rate
            };
            let owner_reinvest_propensity = (self.state.policy.share_capital
                + 0.30 * self.state.policy.share_labor
                + 0.45 * self.state.policy.share_state)
                .clamp(0.25, 1.0);
            let horizon_factor = 1.0 - 0.20 * self.state.policy.workplace_democracy.powi(2);
            let appropriable_profit_rate = if after_tax_profit_rate > 0.0 {
                after_tax_profit_rate * owner_reinvest_propensity * horizon_factor
            } else {
                after_tax_profit_rate
            };
            self.state.last_real_capital_returns[s] = monthly_replacement_return * 12.0;
            let financing_cost = (effective_lending_rate
                + if self.ablation.enable_financial_accelerator { self.state.finance.sector_efp[s] } else { 0.0 }
                + meso_efp_spread) / 12.0;
            let utilization_signal = physics.investment_utilization_sensitivity
                * (utilization - physics.normal_capacity_utilization);
            let desired_rate = (FIXED_CAPITAL_DEPRECIATION + utilization_signal
                + physics.investment_profit_sensitivity * (appropriable_profit_rate - financing_cost)
                + physics.investment_q_sensitivity * (self.state.finance.sector_tobin_q[s] - 1.0)
                + bgg_boost)
                .clamp(-0.12, 0.12);
            let invest = self.state.investment_rate[s]
                + physics.investment_adjustment_speed * (desired_rate - self.state.investment_rate[s]);
            if let Some(decisions) = investment_decisions.as_mut() {
                decisions[s] = crate::capital::InvestmentDecision {
                    opening_rate: self.state.investment_rate[s],
                    replacement_rate: FIXED_CAPITAL_DEPRECIATION,
                    utilization_signal,
                    operating_return_signal: physics.investment_profit_sensitivity * appropriable_profit_rate,
                    borrowing_cost_signal: -physics.investment_profit_sensitivity * financing_cost,
                    equity_valuation_signal: physics.investment_q_sensitivity * (self.state.finance.sector_tobin_q[s] - 1.0),
                    external_finance_signal: bgg_boost,
                    desired_rate,
                    next_order_rate: invest,
                };
            }
            self.state.investment_rate[s] = invest;
            capital_base_total += old_capital;
            capacity_utilization_total += utilization;
            if let Some(purchases) = &settled_capital {
                let installed = purchases.installed[s];
                gross_investment_total += installed;
                self.state.ledger.firm_capital_stock[s] =
                    (old_capital - physical_depreciation[s] + installed).max(1e-6);
                net_investment_total += self.state.ledger.firm_capital_stock[s] - old_capital;
            } else {
                let gross_investment = old_capital * invest;
                gross_investment_total += gross_investment;
                self.state.ledger.firm_capital_stock[s] = (old_capital
                    * (1.0 - FIXED_CAPITAL_DEPRECIATION + invest))
                    .max(1e-6);
                net_investment_total += self.state.ledger.firm_capital_stock[s] - old_capital;
                if let Some(flows) = calibration.as_deref_mut() {
                    // Negative implied formation is a modeled contraction, not a purchase.
                    let depreciated_opening = old_capital - physical_depreciation[s];
                    let addition = (self.state.ledger.firm_capital_stock[s] - depreciated_opening).max(0.0);
                    flows.gross_fixed_formation_estimate += addition * opening_capital_price;
                }
            }
        }
        if let (Some(flows), Some(mut purchases), Some(orders)) =
            (calibration.as_deref_mut(), settled_capital, capital_orders.as_ref())
        {
            orders.add_closing_stock(&mut purchases.flows, &self.state.ledger.firm_capital_stock);
            flows.gross_fixed_formation_estimate = purchases.flows.paid.to_f64();
            flows.capital_settlement = Some(purchases.flows);
        }
        if let Some(flows) = calibration.as_deref_mut() {
            flows.investment_decisions = investment_decisions;
        }

        if let Some(employers) = firm_employment.as_mut() {
            let flows = labor_market_flows.as_mut().unwrap();
            let sectors = flows.firm_employment.as_mut().unwrap().sectors.as_mut().unwrap();
            for (sector, delivered) in sectors.iter_mut().zip(settled_goods) {
                sector.delivered_units = delivered;
            }
            employers.close_month(flows, self.state.ledger.firm_deposits)?;
        }
        self.state.firm_employment = firm_employment;
        self.state.last_firm_operating_cash = asset_based_payroll_credit.then_some(settled_operating_cash);
        crate::working_credit::reconcile_cohorts(&mut self.state.payroll_loan_cohorts, &self.state.ledger)?;
        if let Some(mut flows) = refinancing_flows {
            for (s, borrower) in flows.by_borrower.iter_mut().enumerate() {
                borrower.closing_arrears = crate::working_credit::due_principal(&self.state.payroll_loan_cohorts, s, next_tick);
                borrower.closing_principal = self.state.ledger.bank_loans[s];
            }
            flows.closing_arrears = SfcLedger::checked_sum(flows.by_borrower.map(|borrower| borrower.closing_arrears))?;
            if let Some(calibration) = calibration.as_deref_mut() { calibration.refinancing = Some(flows); }
        }
        if let Some(audit) = credit_audit.as_deref_mut() {
            audit.protected_payroll_principal = SfcLedger::checked_sum(
                crate::working_credit::protected_principal(&self.state.payroll_loan_cohorts)?)?;
            audit.bank_principal_repayments = bank_principal_repayments;
        }

        let npl_ratio = (total_tick_writeoff.to_f64()
            / self.state.ledger.total_loans().to_f64().max(1.0))
        .clamp(0.0, 0.5);

        let mean_q = self.state.finance.sector_tobin_q.iter().sum::<f64>() / NUM_SECTORS as f64;
        match physics.tech_regime {
            TechRegime::SchumpeterianEndogenous => {
                // K+S knowledge accumulation: policy R&D and realized production
                // feed a slow labor-augmenting TFP stock, with Q supporting
                // private research. Production learning saturates gradually.
                let research = self.state.policy.public_investment_share;
                for s in 0..NUM_SECTORS {
                    self.state.learning_stock[s] += realized_output[s];
                    let learning = self.state.learning_stock[s]
                        / (self.state.learning_stock[s] + 12_000.0);
                    let investment_signal = (self.state.finance.sector_tobin_q[s] - 0.8).max(0.0);
                    let knowledge_gain = 0.00015 * research
                        + 0.00020 * learning
                        + 0.00010 * investment_signal
                        + 0.00005 * ai_surge_i;
                    self.state.tech.tfp[s] = (self.state.tech.tfp[s] * (1.0 + knowledge_gain))
                        .clamp(0.85, 2.20);
                }
            }
            TechRegime::CapitalDeepeningTrpf => {
                // Track cumulative production learning without double-counting K+S TFP
                // on top of step_technology's Marx-biased technical change.
                for s in 0..NUM_SECTORS {
                    self.state.learning_stock[s] += realized_output[s];
                }
            }
            TechRegime::ExogenousTfp => {
                for tfp in &mut self.state.tech.tfp {
                    *tfp = (*tfp * (1.0005 + 0.0015 * ai_surge_i)).clamp(0.85, 2.20);
                }
            }
        }
        let tech_metrics = self.state.tech.step_technology(
            &self.state.policy,
            mean_q,
            ai_surge_i,
            self.ablation.enable_capital_deepening_trpf
                && physics.tech_regime == TechRegime::CapitalDeepeningTrpf,
            if physics.task_reinstatement_feedback == 0.0 {
                0.0
            } else {
                physics.task_reinstatement_feedback
                    * (physics.target_employment - prev_emp_rate).max(0.0)
            },
        );
        if physics.employment_shortfall_direct_labor_floor > 0.0
            && physics.wage_regime == WageRegime::MarxianReserveArmy
        {
            let labor_floor = 0.05
                + physics.employment_shortfall_direct_labor_floor * marxian_shortfall;
            for direct_labor in &mut self.state.tech.direct_labor {
                *direct_labor = direct_labor.max(labor_floor);
            }
        }

        let lcr_effective_min =
            (self.state.policy.lcr_minimum + 0.12 * politics.narrative_bank_run).clamp(0.05, 0.65);
        if self.state.ledger.bank_lcr() < lcr_effective_min {
            let needed = Money::from_f64(
                (lcr_effective_min * self.state.ledger.bank_deposits_liab.to_f64()
                    - self.state.ledger.bank_reserves.to_f64())
                .max(0.0),
            );
            let _ = self
                .state
                .ledger
                .try_extend_lolr_liquidity(needed, self.state.policy.lolr_facility_cap)?;
        }

        // Continuous price update
        let band = self.state.policy.price_band_limit;
        let old_prices = transaction_prices;
        let labor_anchor = matches!(physics.price_regime, PriceRegime::LaborValueAnchored).then(|| {
            let labor_values = self.state.tech.vertically_integrated_labor_values();
            let mut sum_p = 0.0;
            let mut sum_v = 0.0;
            for i in 0..NUM_SECTORS {
                sum_p += old_prices[i] * realized_output[i];
                sum_v += labor_values[i] * realized_output[i];
            }
            let melt_gross = if sum_v > 1e-9 && sum_p > 1e-9 {
                sum_p / sum_v
            } else {
                self.state.nominal_wage
            };
            labor_values.map(|v| v * melt_gross)
        });
        let price_indexation = (physics.price_inflation_indexation > 0.0
            && matches!(physics.price_regime, PriceRegime::ExcessDemandTatonnement
                | PriceRegime::Administered | PriceRegime::CostPlusMarkup | PriceRegime::BrockHommes))
            .then(|| 1.0 + physics.price_inflation_indexation * expected_inflation);
        let supply_shock_active = embargo_i > 0.0 || drought_i > 0.0 || global_supply_i > 0.0;
        for s in 0..NUM_SECTORS {
            let excess = (final_demand_qty[s] - realized_output[s]) / realized_output[s].max(1.0);
            let price = old_prices[s];
            let speed = physics.price_adjustment_speed;
            let tatonnement = price * (speed * excess).clamp(-1.0, 1.0).exp();
            let target = match physics.price_regime {
                PriceRegime::ExcessDemandTatonnement | PriceRegime::Administered => tatonnement,
                PriceRegime::CostPlusMarkup => {
                    let unit_inputs = effective_input_prices
                        .iter()
                        .enumerate()
                        .map(|(m, input_price)| input_price * material_coeff[m][s])
                        .sum::<f64>();
                    let supply_cost_mult = if shock_sector_mults[s] < 1.0 {
                        1.0 / shock_sector_mults[s].max(0.4)
                    } else {
                        1.0
                    };
                    let unit_labor = (self.state.tech.direct_labor[s] / effort_mult) * supply_cost_mult;
                    let unit_carbon = if self.ablation.enable_ecology && self.state.policy.carbon_tax_rate > 0.0 {
                        let abatement = if s == SectorId::CleanPower as usize {
                            1.0
                        } else {
                            crate::ecology::carbon_tax_abatement(self.state.policy.carbon_tax_rate)
                        };
                        0.25
                            * crate::ecology::SECTOR_CARBON_INTENSITY[s]
                            * abatement
                            * self.state.policy.carbon_tax_rate
                            * price
                    } else {
                        0.0
                    };
                    let unit_cost = unit_inputs + self.state.nominal_wage * unit_labor + unit_carbon;
                    let base_markup = opening_sale_inventories.map_or(physics.cost_markup, |opening| {
                        // Quote a temporary clearance discount after stock has
                        // actually accumulated, using only this month's sales.
                        let unsold = (self.state.inventories[s] - opening[s]).max(0.0);
                        (physics.cost_markup - physics.inventory_markup_discount
                            * unsold / final_demand_qty[s].max(1.0)).max(0.0)
                    });
                    let scarcity_markup = if supply_shock_active && excess > 0.0 {
                        0.30 * excess.clamp(0.0, 0.50)
                    } else {
                        0.0
                    };
                    let markup = base_markup + scarcity_markup;
                    let mark_up_price = (1.0 + markup) * unit_cost;
                    price + speed * (mark_up_price - price)
                }
                PriceRegime::LaborValueAnchored => {
                    let anchor = labor_anchor.as_ref().unwrap()[s];
                    tatonnement + physics.labor_value_weight * speed * (anchor - price)
                }
                PriceRegime::FlexibleWalrasian => {
                    // Fixed intermediate/fixed-capital orders clear first in
                    // the comparison auction. Final demand has unit elasticity
                    // because buyers submit a nominal budget.
                    let residual_supply = (goods_available[s] - interfirm_demand[s]).max(1e-6);
                    let final_quantity = final_demand_qty[s] - interfirm_demand[s];
                    let clearing_price = price * final_quantity / residual_supply;
                    price + speed * (clearing_price - price)
                }
                PriceRegime::BrockHommes => {
                    let fitness_gap = self.state.finance.chartist_profit
                        - self.state.finance.fundamentalist_profit;
                    let chartist_share =
                        1.0 / (1.0 + (-physics.brock_hommes_beta * fitness_gap).exp());
                    let momentum = (self.state.finance.stock_index
                        / self.state.finance.prev_stock_index.max(1.0)
                        - 1.0)
                        .clamp(-0.20, 0.20);
                    tatonnement * (1.0 + speed * chartist_share * momentum)
                }
            };
            let import_push = if physics.price_regime == PriceRegime::CostPlusMarkup {
                1.0
            } else {
                1.0 + import_exposure[s] * (import_price / previous_import_price.max(0.1) - 1.0)
            };
            let lower = price * (1.0 - band);
            let upper = price * (1.0 + band);
            let guided_price = self.state.policy.guided_price[s];
            let (target, guided_price) = match price_indexation {
                // This regime uses the administered quote in full (alpha == 1).
                Some(indexation) if physics.price_regime == PriceRegime::Administered => {
                    (target, (guided_price * indexation).clamp(lower, upper))
                }
                Some(indexation) => (target * indexation, guided_price),
                None => (target, guided_price),
            };
            let market_p = (target * import_push).clamp(lower, upper);
            let alpha = match physics.price_regime {
                PriceRegime::FlexibleWalrasian => 0.0,
                PriceRegime::Administered => 1.0,
                _ => self.state.policy.admin_price_weight[s],
            };
            let quote_ceiling = if target_inflation_expectations_active {
                20.0 * self.state.cpi.max(0.1)
            } else {
                20.0
            };
            self.state.prices[s] = ((1.0 - alpha) * market_p
                + alpha * guided_price)
                .clamp(0.1, quote_ceiling);
        }

        self.state.recruiting_outlook = recruiting_margins.map(|margins| {
            crate::labor::RecruitingOutlook::observe(self.state.recruiting_outlook, margins)
        });
        self.state.outputs = realized_output;
        self.state.demand = final_demand_qty;
        self.state.prev_cpi = self.state.cpi;
        self.state.cpi = self.state.household_basket.price_index(&self.state.prices);
        let inflation_monthly =
            (self.state.cpi - self.state.prev_cpi) / self.state.prev_cpi.max(1e-6);
        self.state.expected_inflation = expected_inflation;

        // EXACT i128 ZERO-ERROR SFC CONSERVATION ASSERTION (== 0_i128)
        self.state.ledger.assert_exact_conservation()?;
        self.state.last_nominal_velocity_log = Some(
            (nominal_gdp.max(1e-9) / self.state.ledger.total_money_supply_m1().to_f64().max(1.0)).ln(),
        );

        let (shortage_ratio, goods_shortage) = GoodsShortage::from_market(
            final_demand_qty, goods_available, settled_goods, BASE_PRICES,
        );
        self.state.prev_shortage_ratio = shortage_ratio;

        let compensation =
            wage_bills.iter().map(|wage| wage.to_f64()).sum::<f64>() + admin_wages.to_f64();
        self.state.last_labor_compensation = Some((total_firm_wages + admin_wages).to_f64());
        let mut marxian = compute_marxian_metrics(
            &self.state.tech,
            &transaction_prices,
            &realized_output,
            &self.state.ledger.firm_capital_stock,
            compensation,
            total_net_surplus,
            1.0 - unemployment_rate,
        );
        marxian.wage_share = (compensation / nominal_gdp.max(1e-6)).clamp(0.0, 1.0);

        let physical_electricity_index = realized_output[SectorId::CleanPower as usize]
            + 0.7 * realized_output[SectorId::FossilEnergy as usize];
        let physical_freight_index = realized_output[SectorId::Logistics as usize];
        let embodied_labor_values = self.state.tech.vertically_integrated_labor_values();
        // Duménil–Foley New Interpretation: current nominal value added divided
        // by current direct living labor on the production boundary. Past labor
        // embodied in inputs belongs in sector values, not this denominator.
        let current_living_labor = actual_labor.iter().sum::<f64>();
        let melt = new_interpretation_melt(nominal_gdp, current_living_labor);
        let sector_labor_values = embodied_labor_values.map(|value| value * melt);
        let (car_numerator, car_rwa) = self.state.ledger.bank_car_components();
        let bank_total_assets = self.state.ledger.bank_total_assets().to_f64();
        let bank_tier1_leverage_ratio = self.state.ledger.bank_leverage_ratio();
        let corridor_utilization = spatial_snapshot.corridor_utilization;
        let mut finance_policy = self.state.policy.clone();
        if physics.monetary_policy_rule == MonetaryPolicyRule::Taylor1993
            || physics.interest_rate_closure != InterestRateClosure::PolicyExogenous
            || physics.nominal_anchor == NominalAnchor::InflationTarget
            || physics.nominal_anchor == NominalAnchor::PriceLevelTarget
        {
            finance_policy.policy_interest_rate = effective_lending_rate;
        }
        let mut finance = self.state.finance.step_with_physics_and_announcement(
            FinanceStepInput {
                policy: &finance_policy,
                ledger: &self.state.ledger,
                nominal_gdp,
                real_gdp,
                cpi: self.state.cpi,
                total_net_surplus,
                panic_shock_intensity: (panic_i
                    + 0.35 * global_recession_i
                    + 0.20 * global_supply_i)
                    .clamp(0.0, 1.0),
                npl_ratio,
                enabled: self.ablation.enable_financial_accelerator,
            },
            physics,
            benchmark_gdp,
            self.state.world_seed,
            self.state.tick,
            policy_announcement,
        );
        // The finance index and q are real-valued; ledger securities are nominal
        // Money claims. Apply both the real share-price move and CPI deflator so
        // nominal claims track the same nominal market capitalization.
        self.state.ledger.revalue_equity(
            self.state.finance.prev_stock_index * self.state.prev_cpi,
            self.state.finance.stock_index * self.state.cpi,
        );
        // Average-q implementation on a common real-price basis. Ledger claims
        // are nominal; divide by CPI, gross the listed market cap up by its
        // disclosed 10% float, then divide by real replacement capital.
        // Recompute the BGG spread from that q-valued net worth as well.
        let openness = self.state.policy.stock_market_openness.clamp(0.0, 1.0);
        let fragility_spread = 0.10 * (self.state.finance.minsky_ponzi_share - 0.30).max(0.0);
        let panic_intensity = (panic_i + 0.35 * global_recession_i + 0.20 * global_supply_i)
            .clamp(0.0, 1.0);
        let nominal_listed_claims = self.state.ledger.firm_equity_liab.iter()
            .map(|claim| claim.to_f64()).sum::<f64>();
        let tobin_q_legacy_fallback = nominal_listed_claims <= 0.0;
        let replacement_capital_real = self.state.ledger.firm_capital_stock.iter().sum::<f64>();
        let fallback_opening_capital = self.state.reference_capital.iter().zip(self.state.reference_outputs)
            .zip(self.state.tech.capital_coeff)
            .map(|((stored, output), coefficient)| if *stored > 0.0 { *stored } else { output * coefficient })
            .sum::<f64>();
        let market_equity_real = if tobin_q_legacy_fallback {
            fallback_opening_capital * self.state.finance.stock_index / 100.0
        } else {
            nominal_listed_claims / LISTED_EQUITY_FLOAT_SHARE / self.state.cpi.max(0.1)
        };
        let mut efp_sum = 0.0;
        let mut capital_weighted_q = 0.0;
        for s in 0..NUM_SECTORS {
            let replacement_cost = self.state.ledger.firm_capital_stock[s] * self.state.cpi.max(0.1);
            let market_cap = self.state.ledger.firm_equity_liab[s].to_f64()
                / LISTED_EQUITY_FLOAT_SHARE;
            let q = if tobin_q_legacy_fallback {
                // Old saves predate listed holdings: infer real market cap from
                // the opening replacement stock at index=100, then divide by
                // current sector replacement capital. No shares are issued.
                let opening = if self.state.reference_capital[s] > 0.0 {
                    self.state.reference_capital[s]
                } else {
                    self.state.reference_outputs[s] * self.state.tech.capital_coeff[s]
                };
                (opening * self.state.finance.stock_index / 100.0
                    / self.state.ledger.firm_capital_stock[s].max(1e-6)).clamp(0.05, 5.0)
            } else {
                (market_cap / replacement_cost.max(1e-6)).clamp(0.05, 5.0)
            };
            self.state.finance.sector_tobin_q[s] = q;
            let net_worth = (self.state.ledger.firm_capital_stock[s] * q
                + self.state.ledger.firm_deposits[s].to_f64()
                - self.state.ledger.bank_loans[s].to_f64()).max(1.0);
            let leverage = (self.state.ledger.bank_loans[s].to_f64() / net_worth).clamp(0.0, 5.0);
            let balance_sheet_spread = (physics.external_finance_elasticity * leverage.ln_1p()).exp_m1();
            let efp = (0.005
                + 0.025 * balance_sheet_spread * (0.4 + 0.6 * openness)
                + 0.35 * npl_ratio
                + fragility_spread
                + 0.045 * panic_intensity)
                .clamp(0.002, 0.28);
            self.state.finance.sector_efp[s] = efp;
            self.state.finance.sector_invest_boost[s] =
                (0.004 * (q - 1.0) - 0.08 * (efp - 0.015)).clamp(-0.006, 0.008);
            capital_weighted_q += self.state.ledger.firm_capital_stock[s] * q;
            efp_sum += efp;
        }
        finance.mean_tobin_q = capital_weighted_q / replacement_capital_real.max(1e-9);
        finance.mean_efp = efp_sum / NUM_SECTORS as f64 + meso_efp_spread;
        finance.financial_stress_index = (((finance.mean_efp - 0.015) * 10.0)
            + (1.0 - finance.mean_tobin_q).max(0.0)
            + npl_ratio * 6.0
            + 10.0 * meso_efp_spread)
            .clamp(0.0, 2.0);

        if self.debug_log_capacity > 0 {
            if self.debug_log_rows.len() == self.debug_log_capacity {
                self.debug_log_rows.remove(0);
            }
            self.debug_log_rows.push(DebugLogRow {
                m1: self.state.ledger.finish_m1_audit().map(|reconciliation| M1DebugMonth {
                    reconciliation, shortage_ratio, unemployment_rate,
                    realized_output_by_sector: realized_output,
                    final_demand_by_sector: final_demand_qty,
                    goods_shortage,
                    active_shock: tick_shock,
                }),
                tick: self.state.tick,
                real_gdp,
                nominal_gdp,
                cpi: self.state.cpi,
                capital_stock: self.state.ledger.firm_capital_stock.iter().sum(),
                depreciation: depreciation_total,
                net_investment: net_investment_total,
                climate_damage_mult: ecology.climate_damage_mult,
                car_numerator,
                car_rwa,
                car: self.state.ledger.bank_car(),
                melt,
                fundamental_value: finance.fundamental_value,
                stock_index: finance.stock_index,
                chartist_share: finance.chartist_share,
                order_flow: finance.order_flow,
                turnover: finance.turnover,
                mean_efp: finance.mean_efp,
                ponzi_share: finance.minsky_ponzi_share,
                net_financial_assets_raw: self.state.ledger.net_financial_assets_raw()?.to_string(),
            });
        }

        let credit_gap_to_target = match (credit_anchor_opening_loans, credit_anchor_target) {
            (Some(loans), Some(target)) => Some(
                loans.raw().checked_sub(target.raw()).ok_or(LedgerError::ArithmeticOverflow)?.to_string()
            ),
            _ => None,
        };
        if let Some(flows) = calibration {
            flows.firm_cash_wages_paid = total_firm_wages.to_f64();
            flows.firm_employed_labor = actual_labor.iter().sum();
            for sector in CALIBRATION_INDUSTRIES {
                let i = sector as usize;
                flows.industrial_output_at_base_prices += realized_output[i] * BASE_PRICES[i];
                flows.industrial_capacity_at_base_prices += productive_capacity[i] * BASE_PRICES[i];
            }
        }
        Ok(TickReport {
            tick: self.state.tick,
            gross_output,
            intermediate_consumption,
            nominal_gdp,
            real_gdp,
            cpi: self.state.cpi,
            corporate_tax_paid: corporate_tax_paid.to_f64(),
            negotiated_worker_distributions: (institutions.collective_rent_sharing > 0.0)
                .then(|| negotiated_worker_distributions.to_f64()),
            private_debt_to_gdp_annual: self.state.ledger.total_loans().to_f64()
                / (nominal_gdp * 12.0).max(1.0),
            inflation_monthly,
            unemployment_rate,
            nominal_wage: self.state.nominal_wage,
            shortage_ratio,
            supply_chain_bottleneck,
            necessity_budget_share: nec_total_h,
            active_shock: tick_shock,
            money_supply_m1: self.state.ledger.total_money_supply_m1().to_f64(),
            private_money_supply_m1: self.state.ledger.private_money_supply_m1().to_f64(),
            treasury_tga: self.state.ledger.treasury_tga().to_f64(),
            net_gov_bond_issuance,
            gov_debt_to_gdp_annual: self.state.ledger.gov_bonds_liab.to_f64()
                / (nominal_gdp * 12.0).max(1.0),
            bank_car: self.state.ledger.bank_car(),
            bank_tier1_leverage_ratio,
            bank_total_assets,
            car_numerator,
            car_rwa,
            melt,
            sector_labor_values,
            bank_lcr: self.state.ledger.bank_lcr(),
            corridor_utilization,
            costs,
            marxian,
            physical_electricity_index,
            physical_freight_index,
            finance,
            demographics,
            ecology,
            politics,
            spatial: spatial_snapshot,
            tech: tech_metrics,
            external_trade: self.state.external_trade,
            meso_stress: self.state.meso_stress,
            meso_capacity_multiplier,
            meso_efp_spread,
            capacity_utilization: capacity_utilization_total / NUM_SECTORS as f64,
            gross_investment_rate: gross_investment_total / capital_base_total.max(1e-9),
            market_equity_real,
            replacement_capital_real,
            listed_equity_float_share: LISTED_EQUITY_FLOAT_SHARE,
            tobin_q_legacy_fallback,
            effective_lending_rate,
            labor_supply_elasticity_effective,
            nominal_anchor_gap,
            credit_target_stock: credit_anchor_target.map(|value| value.raw().to_string()),
            credit_target_debt_gdp: credit_anchor_target.map(|value| {
                value.to_f64() / (nominal_gdp * 12.0).max(1.0)
            }),
            credit_target_gearing: credit_anchor_active.then_some(physics.credit_target_gearing),
            credit_gap_to_target,
            rationed_demand: uses_legacy_credit_anchor.then(|| anchor_rationed_demand.raw().to_string()),
            payroll_credit: credit_audit.as_deref().filter(|_| asset_based_payroll_credit)
                .map(PayrollCreditReport::from),
            labor_market_flows,
            goods_shortage: Some(goods_shortage),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::PhysicsPreset;
    use proptest::prelude::*;

    #[test]
    fn wage_share_feedback_uses_paid_hours_with_jobs_and_gdp_held_fixed() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut full = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut full).unwrap();
        full.state.world_physics.labor_market_matching.as_mut().unwrap()
            .job_adjustment.as_mut().unwrap().layoff_sensitivity = 1.8;
        let jobs = [0.0; NUM_SECTORS];
        full.state.paid_sector_jobs = Some(jobs);
        let mut short = full.fork();
        let retained_jobs = std::array::from_fn(|s| short.state.outputs[s] * short.state.tech.direct_labor[s] * 0.5);
        short.state.firm_employment = Some(crate::labor::FirmEmployment::new(
            retained_jobs, jobs, short.state.demand.map(|orders| orders * 2.0),
        ));

        let (full_report, full_flows) = full.step_with_calibration_flows(suite.policy.clone()).unwrap();
        let (short_report, short_flows) = short.step_with_calibration_flows(suite.policy.clone()).unwrap();
        let full_labor = full_report.labor_market_flows.as_ref().unwrap();
        let short_labor = short_report.labor_market_flows.as_ref().unwrap();
        let full_hours = full_labor.firm_employment.as_ref().unwrap().paid_hours;
        let short_hours = short_labor.firm_employment.as_ref().unwrap().paid_hours;
        println!("settlement full_hours={full_hours} short_hours={short_hours} full_jobs={} short_jobs={}",
            full_labor.closing_paid_jobs, short_labor.closing_paid_jobs);
        assert!((full_labor.closing_paid_jobs - full_hours).abs() < 1e-9);
        assert!(short_labor.closing_paid_jobs > short_hours);
        assert!(short_hours < full_hours);
        assert!(short_flows.firm_cash_wages_paid < full_flows.firm_cash_wages_paid);
        assert_eq!(full_report.nominal_wage, short_report.nominal_wage);

        // Match every opening input to the feedback step except the prior settled
        // payroll. Match GDP explicitly because fewer hours also reduce output.
        let full_compensation = full.state.last_labor_compensation.unwrap();
        let short_compensation = short.state.last_labor_compensation.unwrap();
        for (report, compensation, cash_wages) in [
            (&full_report, full_compensation, full_flows.firm_cash_wages_paid),
            (&short_report, short_compensation, short_flows.firm_cash_wages_paid),
        ] {
            assert!(compensation > cash_wages, "administrative payroll belongs in labor compensation");
            assert!((compensation / report.nominal_gdp - report.marxian.wage_share).abs() < 1e-12);
        }
        let (_, wage_share_target) = suite.physics.credit_wage_targets(full.state.tick);
        let reference_gdp = full_compensation / wage_share_target;
        full.state.last_nominal_gdp = Some(reference_gdp);
        // Keep the pair away from the sticky wage's zero-growth floor.
        full.state.world_physics.phillips_slope = 0.0;
        let mut short_feedback = full.fork();
        short_feedback.state.last_labor_compensation = Some(short_compensation);

        let mut saved = serde_json::to_value(&full.state).unwrap();
        saved.as_object_mut().unwrap().remove("last_labor_compensation").unwrap();
        let mut legacy = SimulationEngine::from_world_state(
            serde_json::from_value(saved).unwrap(), AblationConfig::default(),
        );
        assert!(legacy.state.last_labor_compensation.is_none());

        let previous_wage = full.state.nominal_wage;
        let previous_jobs = full.state.employed_labor;
        let full_next = full.step(suite.policy.clone()).unwrap();
        let short_next = short_feedback.step(suite.policy.clone()).unwrap();
        let legacy_next = legacy.step(suite.policy).unwrap();
        let indexed_growth = suite.physics.inflation_target / 12.0
            * suite.physics.wage_inflation_indexation;
        for (prior_payroll, observed) in [
            (full_compensation, full_next.nominal_wage),
            (short_compensation, short_next.nominal_wage),
            (previous_jobs * previous_wage, legacy_next.nominal_wage),
        ] {
            let correction = (-suite.physics.wage_share_adjustment
                * ((prior_payroll / reference_gdp).min(1.0) / wage_share_target).ln())
                .clamp(-0.05, 0.05);
            let expected = previous_wage * (indexed_growth + correction).clamp(0.0, 0.05).exp();
            assert!((observed - expected).abs() < 1e-12);
        }
        assert!(legacy.state.last_labor_compensation.is_some());
        println!(
            "wage pair seed=42 full_hours={full_hours} short_hours={short_hours} full_pay={full_compensation} short_pay={short_compensation} previous_jobs={previous_jobs} previous_wage={previous_wage} previous_gdp={reference_gdp} full_next_wage={} short_next_wage={} legacy_next_wage={}",
            full_next.nominal_wage, short_next.nominal_wage, legacy_next.nominal_wage,
        );
        assert!(short_next.nominal_wage > full_next.nominal_wage);
        for engine in [full, short, short_feedback, legacy] {
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
        }
    }

    #[test]
    fn domestic_material_cash_and_goods_close_in_each_production_month() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let supplier = SectorId::MiningMetallurgy as usize;
        let constrained = SectorId::HeavyMachinery as usize;
        let funded = SectorId::Chemicals as usize;
        let coefficient = 0.20;
        let mut policy = suite.policy;
        policy.public_investment_share = 0.0;
        policy.bailout_rate = [0.0; NUM_SECTORS];

        for (cash, replacement_coefficient) in [(0.0, 0.0), (0.25, 0.0), (0.0, 0.1), (0.25, 0.1)] {
            let mut engine = SimulationEngine::new(42, AblationConfig {
                enable_endogenous_bank_credit: false,
                enable_capital_deepening_trpf: false,
                ..AblationConfig::default()
            });
            let mut physics = suite.physics.clone();
            physics.government_consumption_share = 0.0;
            physics.bohn_fiscal_feedback = 0.0;
            physics.budget_constraint = BudgetConstraint::HardBudget;
            physics.monetary_policy_rule = MonetaryPolicyRule::None;
            physics.nominal_anchor = NominalAnchor::EndogenousCredit;
            physics.interest_rate_closure = InterestRateClosure::PolicyExogenous;
            physics.input_substitution_elasticity = 0.0;
            physics.labor_market_matching = None;
            if replacement_coefficient > 0.0 {
                physics.capital_settlement = None;
            }
            engine.set_world_physics(physics).unwrap();
            engine.state.tech.a_matrix = [[0.0; NUM_SECTORS]; NUM_SECTORS];
            engine.state.tech.dep_matrix = [[0.0; NUM_SECTORS]; NUM_SECTORS];
            engine.state.tech.direct_labor = [0.001; NUM_SECTORS];
            engine.state.tech.direct_labor[constrained] = 1e-12;
            for user in [supplier, constrained, funded] {
                engine.state.tech.a_matrix[supplier][user] = coefficient;
            }
            for user in [constrained, funded] {
                engine.state.tech.dep_matrix[supplier][user] = replacement_coefficient;
            }
            engine.state.trade_profile.import_share = [0.0; NUM_SECTORS];
            engine.state.trade_profile.export_share = [0.0; NUM_SECTORS];
            let mut basket = [0.0; NUM_SECTORS];
            basket[SectorId::Agriculture as usize] = 0.5;
            basket[SectorId::ConsumerMfg as usize] = 0.5;
            engine.state.household_basket.high_mpc_weights = basket;
            engine.state.household_basket.low_mpc_weights = basket;
            engine.state.prices[supplier] = 2.0;
            engine.state.inventories[supplier] = 100.0;
            // The public investment floor creates a bid in every sector. A zero
            // lagged GDP removes that bid for the opening-month cash fixture.
            engine.state.last_nominal_gdp = Some(0.0);
            engine.set_debug_log_capacity(2);
            let ledger = &mut engine.state.ledger;
            ledger.transfer_deposits(Account::Firm(constrained), Account::Government,
                ledger.firm_deposits[constrained]);
            ledger.transfer_deposits(Account::Government, Account::Firm(constrained), Money::from_f64(cash));
            ledger.transfer_deposits(Account::Government, Account::Firm(funded), Money::from_f64(100.0));

            for month in 1..=2 {
                let opening_stock = engine.state.inventories[supplier];
                let price = engine.state.prices[supplier];
                let (report, flows) = engine.step_with_calibration_flows(policy.clone()).unwrap();
                let outputs = engine.state.outputs;
                let bundle = coefficient + replacement_coefficient;
                let replacement_share = replacement_coefficient / bundle;
                let funded_bill = Money::from_f64(bundle * outputs[funded] * price);
                let ordered = Money::from_f64(bundle * outputs[constrained] * price);
                let material_paid = flows.refinancing.unwrap().input_payments;
                let paid = material_paid + flows.replacement_orders_paid - funded_bill;
                assert!(paid >= Money::ZERO && paid <= ordered);
                let replacement_paid = paid.mul_rate(replacement_share);
                assert_eq!(flows.replacement_orders_paid, funded_bill.mul_rate(replacement_share) + replacement_paid);
                assert_eq!(flows.replacement_orders_unpaid, ordered.mul_rate(replacement_share) - replacement_paid);
                if month == 1 {
                    assert_eq!(paid, Money::from_f64(cash));
                    assert!(paid < ordered);
                    assert_eq!(engine.state.ledger.firm_deposits[constrained], Money::ZERO);
                }
                let delivery_share = paid.to_f64() / ordered.to_f64();
                let consumed = coefficient * (outputs[supplier] + outputs[funded] + outputs[constrained] * delivery_share);
                let replacement_delivered = replacement_coefficient * (outputs[funded] + outputs[constrained] * delivery_share);
                let final_sales = engine.state.demand[supplier]
                    - coefficient * outputs[supplier] - bundle * (outputs[constrained] + outputs[funded]);
                assert!((opening_stock + outputs[supplier] - engine.state.inventories[supplier]
                    - consumed - replacement_delivered - final_sales).abs() < 1e-9,
                    "month {month}, buyer cash {cash}: inventory must match deliveries");
                let nominal = coefficient * outputs[supplier] * price + material_paid.to_f64();
                assert!((report.intermediate_consumption - nominal).abs() < 1e-9);
                assert!((outputs.iter().sum::<f64>() - report.real_gdp - consumed).abs() < 1e-9);
                let shortage = report.goods_shortage.unwrap();
                assert_eq!(shortage.supply_gap_by_sector[supplier], 0.0);
                assert!((shortage.financing_gap_by_sector[supplier] - bundle * outputs[constrained]
                    * (1.0 - delivery_share)).abs() < 1e-9);
                assert_eq!(engine.state.prev_shortage_ratio, report.shortage_ratio);
                assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
                let audit = engine.debug_log_rows.last().unwrap().m1.as_ref().unwrap();
                assert_eq!(audit.reconciliation.unexplained_residual_raw.as_deref(), Some("0"));
                let legacy: TickReport = serde_json::from_slice(&report.legacy_market_bytes()).unwrap();
                assert!(legacy.goods_shortage.is_none());
                assert!((legacy.shortage_ratio - report.shortage_ratio).abs() < f64::EPSILON);
            }
        }
    }

    #[test]
    fn goods_shortage_ratios_use_frozen_value_and_separate_financing() {
        let mut demand = [0.0; NUM_SECTORS];
        let mut available = [0.0; NUM_SECTORS];
        let mut delivered = [0.0; NUM_SECTORS];
        let mut prices = [1.0; NUM_SECTORS];
        demand[..2].copy_from_slice(&[10.0, 20.0]);
        available[..2].copy_from_slice(&[5.0, 20.0]);
        delivered[..2].copy_from_slice(&[5.0, 10.0]);
        let (shortage, details) = GoodsShortage::from_market(demand, available, delivered, prices);
        assert_eq!(shortage, 5.0 / 30.0);
        assert_eq!(details.financing_gap_ratio, 10.0 / 30.0);
        assert_eq!(details.supply_gap_by_sector[..2], [5.0, 0.0]);
        assert_eq!(details.financing_gap_by_sector[..2], [0.0, 10.0]);

        demand[0] *= 10.0;
        available[0] *= 10.0;
        delivered[0] *= 10.0;
        prices[0] /= 10.0;
        let (rescaled, details) = GoodsShortage::from_market(demand, available, delivered, prices);
        assert_eq!(rescaled, shortage);
        assert_eq!(details.financing_gap_ratio, 10.0 / 30.0);
        assert_eq!(details.legacy_quantity_ratio, 50.0 / 120.0);

        let none = [0.0; NUM_SECTORS];
        for (demand, supply, delivered, expected) in [
            (none, none, none, 0.0), (demand, demand, demand, 0.0), (demand, none, none, 1.0),
        ] {
            let (value, details) = GoodsShortage::from_market(demand, supply, delivered, prices);
            assert_eq!(value, expected);
            assert_eq!(details.financing_gap_ratio, 0.0);
        }
    }

    #[test]
    fn capital_reservation_reclearing_posts_once_in_normal_step() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let supplier = SectorId::MiningMetallurgy as usize;
        let denied = SectorId::HeavyMachinery as usize;
        let funded = SectorId::Chemicals as usize;
        let mut engine = SimulationEngine::new(42, AblationConfig {
            enable_endogenous_bank_credit: false,
            ..AblationConfig::default()
        });
        let mut physics = suite.physics;
        physics.government_consumption_share = 0.0;
        physics.bohn_fiscal_feedback = 0.0;
        physics.budget_constraint = BudgetConstraint::HardBudget;
        let goods_per_unit = physics.capital_settlement.unwrap().goods_per_installed_unit.unwrap();
        engine.set_world_physics(physics).unwrap();
        engine.state.tech.a_matrix = [[0.0; NUM_SECTORS]; NUM_SECTORS];
        engine.state.tech.dep_matrix = [[0.0; NUM_SECTORS]; NUM_SECTORS];
        engine.state.trade_profile.import_share = [0.0; NUM_SECTORS];
        engine.state.trade_profile.export_share = [0.0; NUM_SECTORS];
        let mut basket = [0.0; NUM_SECTORS];
        basket[SectorId::Agriculture as usize] = 0.5;
        basket[SectorId::ConsumerMfg as usize] = 0.5;
        engine.state.household_basket.high_mpc_weights = basket;
        engine.state.household_basket.low_mpc_weights = basket;
        engine.state.last_nominal_gdp = Some(0.0);
        engine.state.inventories[supplier] = 9.0;
        let ledger = &mut engine.state.ledger;
        ledger.firm_capital_stock[supplier] = 0.1;
        ledger.transfer_deposits(Account::Firm(denied), Account::Government, ledger.firm_deposits[denied]);
        ledger.transfer_deposits(Account::Government, Account::Firm(funded), Money::from_f64(150.0));
        let capital = ledger.firm_capital_stock;

        let mut no_orders = engine.fork();
        engine.state.investment_rate = [0.0; NUM_SECTORS];
        for buyer in [denied, funded] {
            engine.state.tech.dep_matrix[supplier][buyer] = 0.1;
            engine.state.investment_rate[buyer] = 12.0 / (capital[buyer] * goods_per_unit);
        }
        no_orders.state.tech.dep_matrix = engine.state.tech.dep_matrix;
        no_orders.state.investment_rate = [0.0; NUM_SECTORS];

        let (report, flows) = engine.step_with_calibration_flows(suite.policy.clone()).unwrap();
        let control = no_orders.step(suite.policy).unwrap();
        let settlement = flows.capital_settlement.unwrap();
        assert!(settlement.reallocated > Money::ZERO);
        assert_eq!(settlement.paid, settlement.deliverable);
        assert_eq!(settlement.paid, settlement.self_funded);
        assert_eq!(settlement.loan_originations, Money::ZERO);
        assert_eq!(report.corporate_tax_paid, control.corporate_tax_paid);
        let deposits = engine.state.ledger.firm_deposits;
        let control_deposits = no_orders.state.ledger.firm_deposits;
        assert_eq!(deposits[supplier] - control_deposits[supplier], settlement.paid);
        assert_eq!(control_deposits[funded] - deposits[funded], settlement.paid);
        assert_eq!(deposits[denied], control_deposits[denied]);
        assert!((no_orders.state.inventories[supplier] - engine.state.inventories[supplier]
            - settlement.paid.to_f64()).abs() < 1e-9);
        assert!((engine.state.ledger.firm_capital_stock[funded] - no_orders.state.ledger.firm_capital_stock[funded]
            - settlement.paid.to_f64() / goods_per_unit).abs() < 1e-9);
        assert_eq!(engine.state.ledger.firm_capital_stock[denied], no_orders.state.ledger.firm_capital_stock[denied]);
        assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
    }

    #[test]
    fn calibration_replacement_payments_do_not_change_settlement() {
        let suite = crate::PresetSuite::by_id("reality_flow").unwrap();
        let mut observed = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut observed).unwrap();
        let mut control = observed.fork();

        let (report, flows) = observed.step_with_calibration_flows(suite.policy.clone()).unwrap();
        let control_report = control.step(suite.policy).unwrap();

        assert!(flows.replacement_orders_paid > Money::ZERO);
        assert!(flows.replacement_orders_unpaid >= Money::ZERO);
        assert_eq!(report.nominal_gdp, control_report.nominal_gdp);
        assert_eq!(observed.state.ledger.firm_deposits, control.state.ledger.firm_deposits);
        assert_eq!(observed.state.ledger.net_financial_assets_raw().unwrap(), 0);
        assert!(flows.capital_settlement.is_none());
    }

    #[test]
    fn recruiting_uses_closed_months_and_resumes_from_saved_outlook() {
        let suite = crate::PresetSuite::by_id("reality_settled").unwrap();
        let mut control = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut control).unwrap();
        let mut active = control.fork();
        let mut physics = suite.physics.clone();
        physics.labor_market_matching.as_mut().unwrap().recruiting_intensity_sensitivity = 1.0;
        active.set_world_physics(physics).unwrap();

        for _ in 0..2 {
            let baseline = control.step(suite.policy.clone()).unwrap();
            let observed = active.step(suite.policy.clone()).unwrap();
            let labor = observed.labor_market_flows.unwrap();
            assert_eq!(labor.effective_vacancies, labor.vacancies);
            assert_eq!(observed.nominal_gdp, baseline.nominal_gdp);
        }

        let saved = serde_json::to_value(&active.state).unwrap();
        let restored: WorldState = serde_json::from_value(saved).unwrap();
        assert!(restored.recruiting_outlook.is_some());
        let mut resumed = SimulationEngine::from_world_state(active.state, AblationConfig::default());
        let mut restored = SimulationEngine::from_world_state(restored, AblationConfig::default());
        let report = resumed.step(suite.policy.clone()).unwrap();
        let replay = restored.step(suite.policy.clone()).unwrap();
        let labor = report.labor_market_flows.unwrap();
        assert_eq!(labor.effective_vacancies, replay.labor_market_flows.unwrap().effective_vacancies);
        assert_eq!(report.nominal_gdp, replay.nominal_gdp);
        assert!((labor.opening_jobs - labor.separations - labor.demand_layoffs + labor.matches
            - labor.financing_job_losses - labor.closing_paid_jobs).abs() < 1e-9);
        assert_eq!(resumed.state.ledger.net_financial_assets_raw().unwrap(), 0);
    }

    #[test]
    fn firm_cash_diverges_through_recession_exit_and_input_limited_recovery() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut opening = SimulationEngine::new(42, AblationConfig {
            enable_endogenous_bank_credit: false,
            ..AblationConfig::default()
        });
        suite.apply_physics(&mut opening).unwrap();
        opening.state.world_physics.labor_market_matching.as_mut().unwrap().job_adjustment =
            Some(crate::labor::FirmJobAdjustment {
                hiring_sensitivity: 2.0,
                layoff_sensitivity: 0.05,
                recovery_months: Some(6),
                ..Default::default()
            });
        for _ in 0..60 {
            suite.step(&mut opening).unwrap();
        }
        let s = SectorId::ConsumerMfg as usize;
        let cash = opening.state.ledger.firm_deposits[s];
        let demand = opening.state.demand;
        let employment = opening.state.paid_sector_jobs.unwrap();
        opening.state.firm_employment = Some(crate::labor::FirmEmployment::new(
            employment, [0.0; NUM_SECTORS], demand,
        ));
        let mut buffered = opening;
        buffered.state.firm_employment.as_mut().unwrap()
            .initialize_cash(buffered.state.ledger.firm_deposits, [0.16, 0.50, 0.34]).unwrap();
        let mut strained = buffered.fork();
        let half = Money(cash.raw() / 2);
        buffered.state.firm_employment.as_mut().unwrap()
            .set_group_cash_for_test(s, [half, cash - half, Money::ZERO]);
        strained.state.firm_employment.as_mut().unwrap()
            .set_group_cash_for_test(s, [Money::ZERO, cash - half, half]);

        let run = |engine: &mut SimulationEngine, label, month, orders: f64, inputs_short| {
            engine.state.demand[s] = demand[s] * orders;
            if inputs_short {
                for (i, amount) in engine.state.inventories.iter_mut().enumerate() {
                    if i != s { *amount = 0.0; }
                }
                engine.state.import_financing_fill = [0.0; NUM_SECTORS];
            }
            let (report, payroll) = engine.step_with_calibration_flows(suite.policy.clone()).unwrap();
            let labor = report.labor_market_flows.unwrap();
            let firms = labor.firm_employment.unwrap();
            let sector = firms.sectors.unwrap()[s];
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(engine.state.ledger.tick_flow_imbalance.raw(), 0);
            assert!((firms.paid_hours - payroll.firm_employed_labor).abs() < 1e-9);
            assert_eq!(SfcLedger::checked_sum(sector.employers.map(|f| f.closing_cash)).unwrap(),
                engine.state.ledger.firm_deposits[s]);
            assert_eq!(SfcLedger::checked_sum(sector.employers.map(|f| f.allocated_receipts)).unwrap(),
                sector.settled_receipts);
            assert!(sector.delivered_rerouted_units.is_none() && sector.rerouted_receipts.is_none());
            let firm = sector.employers[0];
            for f in sector.employers {
                let l = f.labor;
                assert!((l.opening_jobs - l.separations - l.layoffs + l.hires - l.jobs).abs() < 1e-9);
                assert!((l.opening_vacancies + l.new_postings - l.vacancy_cancellations
                    - (l.hires - l.recalled) - l.closing_vacancies).abs() < 1e-9);
                assert_eq!(f.closing_cash, f.opening_cash + f.allocated_payroll_draw - f.payroll
                    + f.allocated_receipts - f.allocated_purchases + f.other_allocated_cash_change);
            }
            println!("{label},{month},{orders},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{},{},{},{},{}",
                sector.upstream_readiness, firm.labor.hours, firm.labor.layoffs, firm.labor.new_postings,
                firm.labor.hires, firm.labor.restored_retained_hours, sector.delivered_units,
                firm.opening_cash.raw(), firm.closing_cash.raw(), sector.settled_receipts.raw(),
                firm.labor.exits, firm.labor.entries);
            (sector, firm)
        };
        println!("case,month,order_ratio,upstream_readiness,paid_hours,layoffs,postings,hires,restored_hours,sector_deliveries,opening_cash_raw,closing_cash_raw,sector_receipts_raw,exits,entries");
        let mut short_buffered = buffered.fork();
        let mut short_strained = strained.fork();
        let (_, first) = run(&mut short_buffered, "short-buffered", 1, 0.75, false);
        let (_, recovered) = run(&mut short_buffered, "short-buffered", 2, 1.0, false);
        let (_, first_strained) = run(&mut short_strained, "short-strained", 1, 0.75, false);
        let (_, still_strained) = run(&mut short_strained, "short-strained", 2, 1.0, false);
        assert_eq!(first.labor.opening_jobs, first_strained.labor.opening_jobs);
        assert!(first.labor.hours < first.labor.jobs && first.labor.layoffs == 0.0);
        assert!(first.labor.hours < first.labor.jobs && first.labor.layoffs == 0.0);
        assert_eq!(first.labor.new_postings, 0.0);
        assert!(first_strained.labor.layoffs > 0.0 && still_strained.labor.hours == 0.0);
        assert_eq!(recovered.opening_cash, first.closing_cash);
        assert!(recovered.labor.restored_retained_hours > 0.0);
        assert!(recovered.labor.new_postings > recovered.labor.hires && recovered.labor.hires > 0.0);

        for month in 1..=4 {
            let (_, strong) = run(&mut buffered, "long-buffered", month, 0.55, false);
            let (sector, weak) = run(&mut strained, "long-strained", month, 0.55, false);
            assert_eq!(weak.labor.exits, usize::from(month == 3));
            assert_eq!(strong.labor.exits, 0);
            assert_eq!(strong.labor.layoffs > 0.0, month == 3);
            assert!(sector.employers.iter().any(|f| f.proposed_rerouting_hours > 0.0));
        }
        let mut replenished = buffered.fork();
        let (ready, fully_recovered) = run(&mut replenished, "long-replenished", 5, 1.0, false);
        let (limited, bottleneck) = run(&mut buffered, "long-buffered", 5, 1.0, true);
        run(&mut strained, "long-strained", 5, 1.0, true);
        assert_eq!(limited.orders, ready.orders);
        assert!(limited.upstream_readiness < ready.upstream_readiness);
        assert!(limited.delivered_units < ready.delivered_units);
        assert!(bottleneck.labor.hours < fully_recovered.labor.hours);
        assert_eq!(bottleneck.labor.new_postings, 0.0);
        assert!(fully_recovered.labor.hires > 0.0);

        for month in 6..=10 {
            if month == 8 {
                buffered.ablation.enable_endogenous_bank_credit = true;
                strained.ablation.enable_endogenous_bank_credit = true;
            }
            run(&mut buffered, "long-buffered", month, 1.0, false);
            let (_, firm) = run(&mut strained, "long-strained", month, 1.0, false);
            assert_eq!(firm.labor.entries, usize::from(month == 9));
            if month < 9 {
                assert_eq!(firm.labor.hires, 0.0);
            } else if month == 9 {
                assert!(firm.labor.new_postings > 0.0 && firm.labor.hires > 0.0);
                assert!(firm.allocated_payroll_draw > Money::ZERO);
            }
        }
    }

    #[test]
    fn firm_cash_legacy_save_first_step_uses_old_shares_and_recovery() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut engine = SimulationEngine::new(37, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        engine.state.world_physics.labor_market_matching.as_mut().unwrap().job_adjustment =
            Some(crate::labor::FirmJobAdjustment {
                hiring_sensitivity: 2.0,
                layoff_sensitivity: 0.05,
                recovery_months: Some(6),
                ..Default::default()
            });
        for _ in 0..24 {
            suite.step(&mut engine).unwrap();
        }
        let opening_cash = engine.state.ledger.firm_deposits;
        let mut legacy = serde_json::to_value(&engine.state).unwrap();
        let firms = legacy["firm_employment"].as_object_mut().unwrap();
        firms.remove("cash_initialized");
        firms.remove("weak_order_months");
        for sector in firms["employers"].as_array_mut().unwrap() {
            for firm in sector.as_array_mut().unwrap() {
                firm.as_object_mut().unwrap().remove("cash");
            }
        }
        let params = &legacy["world_physics"]["labor_market_matching"]["job_adjustment"];
        assert!(params.get("rules").is_none());
        assert_eq!(params["recovery_months"], 6);
        assert!(params.get("reopening_months").is_none());
        let state: WorldState = serde_json::from_value(legacy).unwrap();
        let mut implied = SimulationEngine::from_world_state(state, engine.ablation);
        let mut explicit = implied.fork();
        let recovery = explicit.state.world_physics.labor_market_matching.as_mut().unwrap()
            .job_adjustment.as_mut().unwrap();
        recovery.order_recovery_months = Some(6);
        recovery.credit_recovery_months = Some(6);
        recovery.reopening_months = Some(6);

        let first = suite.step(&mut implied).unwrap();
        let same = suite.step(&mut explicit).unwrap();
        assert_eq!(serde_json::to_value(&first).unwrap(), serde_json::to_value(&same).unwrap());
        let sectors = first.labor_market_flows.unwrap().firm_employment.unwrap().sectors.unwrap();
        for (s, sector) in sectors.iter().enumerate() {
            let initial = pro_rata_distribute(opening_cash[s], [Money(16), Money(50), Money(34)]).unwrap();
            assert_eq!(sector.employers.map(|f| f.opening_cash), initial);
            assert_eq!(SfcLedger::checked_sum(sector.employers.map(|f| f.closing_cash)).unwrap(),
                implied.state.ledger.firm_deposits[s]);
        }
        let next = suite.step(&mut implied).unwrap().labor_market_flows.unwrap()
            .firm_employment.unwrap().sectors.unwrap();
        for (first, next) in sectors.iter().zip(next.iter()) {
            assert_eq!(first.employers.map(|f| f.closing_cash), next.employers.map(|f| f.opening_cash));
        }
        for restored in [&implied, &explicit] {
            assert_eq!(restored.state.ledger.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(restored.state.ledger.tick_flow_imbalance.raw(), 0);
        }
    }

    #[test]
    fn firm_employment_and_payroll_continue_across_a_saved_downturn() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        for _ in 0..60 {
            suite.step(&mut engine).unwrap();
        }
        engine.trigger_intense_financial_panic(0.8, 6).unwrap();
        for _ in 0..3 {
            suite.step(&mut engine).unwrap();
        }
        let save = serde_json::to_value(&engine.state).unwrap();
        let loaded: WorldState = serde_json::from_value(save).unwrap();
        assert!(loaded.firm_employment.is_some());
        let mut before = SimulationEngine::from_world_state(engine.state, AblationConfig::default());
        let mut after = SimulationEngine::from_world_state(loaded, AblationConfig::default());
        for _ in 0..12 {
            let (report, cash) = before.step_with_calibration_flows(suite.policy.clone()).unwrap();
            let replay = suite.step(&mut after).unwrap();
            let flows = report.labor_market_flows.unwrap();
            let firm = flows.firm_employment.unwrap();
            assert_eq!(replay.unemployment_rate, report.unemployment_rate);
            assert_eq!(replay.nominal_gdp, report.nominal_gdp);
            assert_eq!(after.state.paid_sector_jobs, before.state.paid_sector_jobs);
            assert_eq!(after.state.open_sector_vacancies, before.state.open_sector_vacancies);
            assert!((cash.firm_employed_labor - firm.paid_hours).abs() < 1e-9);
            assert!((firm.opening_vacancies + firm.new_postings - flows.matches
                - flows.vacancy_cancellations - flows.closing_vacancies).abs() < 1e-9);
            assert_eq!(before.state.ledger.net_financial_assets_raw().unwrap(), 0);
        }
    }

    #[test]
    fn existing_capital_loans_amortize_after_settlement_is_disabled() {
        let suite = crate::PresetSuite::by_id("reality_settled").unwrap();
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        for _ in 0..24 {
            engine.step_with_calibration_flows(suite.policy.clone()).unwrap();
            if engine.state.ledger.total_capital_loan_balance().unwrap() > Money::ZERO { break; }
        }
        let opening = engine.state.ledger.total_capital_loan_balance().unwrap();
        assert!(opening > Money::ZERO);
        let opening_writeoffs = engine.state.ledger.cumulative_npl_writeoffs;
        engine.set_world_physics(WorldPhysics::default()).unwrap();
        let (_, flows) = engine.step_with_calibration_flows(suite.policy.clone()).unwrap();
        assert!(flows.capital_settlement.is_none());
        assert!(engine.state.ledger.total_capital_loan_balance().unwrap() < opening);
        assert_eq!(engine.state.ledger.cumulative_npl_writeoffs, opening_writeoffs);
        assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
    }

    #[test]
    fn the_same_distressed_borrower_can_be_traced_through_renewal_loss_and_next_lending() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut opening = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut opening).unwrap();
        let s = SectorId::Chemicals as usize;
        let principal = Money::from_f64(1.0);
        let mut payments = [Money::ZERO; NUM_SECTORS];
        payments[SectorId::HeavyMachinery as usize] = principal;
        opening.state.ledger.post_capital_purchase(s, payments, principal, 1).unwrap();
        opening.state.ledger.post_payroll_loan(s, principal).unwrap();
        let mut payroll = [Money::ZERO; NUM_SECTORS];
        payroll[s] = principal;
        opening.state.payroll_loan_cohorts.push(crate::working_credit::PayrollLoanCohort { matures_at: 1, principal: payroll });
        let cash = opening.state.ledger.firm_deposits[s];
        opening.state.ledger.transfer_deposits(Account::Firm(s), Account::HouseholdHighMpc, cash);
        opening.state.outputs[s] = 0.0;

        let mut recognized = opening.fork();
        let mut deferred = opening;
        let mut physics = suite.physics.clone();
        physics.bank_resolution_regime = BankResolutionRegime::CapitalBufferCap;
        physics.budget_constraint = BudgetConstraint::LegacyPolicyDriven;
        recognized.set_world_physics(physics.clone()).unwrap();
        physics.credit_refinancing.as_mut().unwrap().overdue_writeoff_months = 12;
        deferred.set_world_physics(physics).unwrap();
        let mut policy = suite.policy.clone();
        policy.bailout_rate[s] = 0.0;
        recognized.seed_policy(policy.clone());
        deferred.seed_policy(policy.clone());
        for month in 1..=4 {
            for (engine, loss_recognized) in [(&mut recognized, true), (&mut deferred, false)] {
                // A closed plant cannot replenish cash during this fixture.
                engine.state.tech.capital_coeff[s] = 1e12;
                engine.state.tech.direct_labor[s] = 0.0;
                engine.state.demand[s] = 0.0;
                engine.state.inventories[s] = 0.0;
                let (report, flows) = engine.step_with_calibration_flows(policy.clone()).unwrap();
                let borrower = flows.refinancing.unwrap().by_borrower[s];
                let term = flows.capital_settlement.unwrap().by_borrower[s];
                assert_eq!(borrower.matured, if month == 1 { principal } else { Money::ZERO });
                assert_eq!(borrower.renewal_denied, borrower.matured);
                assert_eq!(borrower.wages_paid, Money::ZERO);
                assert_eq!(borrower.inputs_paid, Money::ZERO);
                assert_eq!(borrower.distributions_paid, Money::ZERO);
                assert_eq!(term.paid, Money::ZERO);
                assert_eq!(term.principal_recovered + borrower.recovered_after_sales, Money::ZERO,
                    "month {month}, output {}, borrower {borrower:?}, term {term:?}, operating cash {:?}",
                    engine.state.outputs[s], report.labor_market_flows.unwrap().firm_employment.unwrap()
                        .sectors.unwrap()[s].settled_receipts);
                let expected = if month == 4 && loss_recognized { principal } else { Money::ZERO };
                assert_eq!(term.written_off, expected);
                assert_eq!(borrower.overdue_payroll_written_off, expected);
                assert_eq!(borrower.bank_principal_written_off, expected + expected);
                assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
            }
        }
        let loss = principal + principal;
        assert_eq!(deferred.state.ledger.bank_equity() - recognized.state.ledger.bank_equity(), loss);
        // Use an identical application and CAR minimum for the next approval in both branches.
        let requested = Money::from_f64(1000.0);
        let without_loss = deferred.state.ledger.issue_endogenous_loan(s, requested, 0.50, 0.01);
        let after_loss = recognized.state.ledger.issue_endogenous_loan(s, requested, 0.50, 0.01);
        assert_eq!(without_loss - after_loss, loss);
        assert_eq!(recognized.state.ledger.net_financial_assets_raw().unwrap(), 0);
    }

    #[test]
    fn settled_capital_reconciles_principal_and_conserves_sfc_over_panic_and_recovery() {
        let suite = crate::PresetSuite::by_id("reality_settled").unwrap();
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        let mut preceding_principal = 0_i128;
        let mut saw_capital_paid = false;
        let mut saw_capital_loan = false;
        let mut saw_capital_repayment = false;

        for tick in 1..=24 {
            if tick == 10 {
                engine.trigger_intense_financial_panic(1.0, 2).unwrap();
            }
            let (report, flows) = engine.step_with_calibration_flows(suite.policy.clone()).unwrap();
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
            let capital = flows.capital_settlement.expect("capital settlement report");
            let payments = capital.self_funded.checked_add(capital.loan_originations).unwrap();
            let outstanding = preceding_principal
                .checked_add(capital.loan_originations.raw()).unwrap()
                .checked_sub(capital.principal_repaid.raw()).unwrap()
                .checked_sub(capital.principal_written_off.raw()).unwrap();
            assert!(capital.ordered >= capital.deliverable);
            assert!(capital.deliverable >= capital.paid);
            assert_eq!(capital.paid, payments);
            assert_eq!(outstanding, capital.outstanding_principal.raw());
            assert_eq!(capital.paid.raw() > 0, capital.installed_capital > 0.0);
            assert_eq!(flows.gross_fixed_formation_estimate, capital.paid.to_f64());
            let labor = report.labor_market_flows.expect("labor market flows");
            assert!(labor.closing_vacancies.is_finite() && labor.closing_vacancies >= 0.0);
            assert!(labor.vacancy_cancellations.is_finite() && labor.vacancy_cancellations >= 0.0);
            assert!(labor.unposted_jobs.is_finite() && labor.unposted_jobs >= 0.0);
            saw_capital_paid |= capital.paid > Money::ZERO;
            saw_capital_loan |= capital.loan_originations > Money::ZERO;
            saw_capital_repayment |= capital.principal_repaid > Money::ZERO;
            preceding_principal = outstanding;
        }
        assert!(saw_capital_paid);
        assert!(saw_capital_loan);
        assert!(saw_capital_repayment);
    }

    #[test]
    fn interfirm_pool_needs_surpluses_and_gaps_and_allocates_proportionally() {
        let mut ledger = SfcLedger::new_balanced([0.0; NUM_SECTORS]);
        let mut wages = [Money::ZERO; NUM_SECTORS];
        wages[2] = Money(10);
        wages[3] = Money(20);
        let no_surplus = settle_interfirm_pool(&mut ledger, wages, 1.0).unwrap();
        assert_eq!(no_surplus.interfirm_issued, Money::ZERO);

        ledger.transfer_deposits(Account::Government, Account::Firm(0), Money(12));
        ledger.transfer_deposits(Account::Government, Account::Firm(1), Money(6));
        let no_gap = settle_interfirm_pool(&mut ledger, [Money::ZERO; NUM_SECTORS], 1.0).unwrap();
        assert_eq!(no_gap.interfirm_issued, Money::ZERO);

        let flow = settle_interfirm_pool(&mut ledger, wages, 0.5).unwrap();
        assert_eq!(flow.interfirm_issued, Money(9));
        assert_eq!(flow.interfirm_transferred, Money(9));
        assert_eq!(ledger.firm_deposits[..4], [Money(6), Money(3), Money(3), Money(6)]);
        assert_eq!(ledger.interfirm_loans[0][2], Money(3));
        assert_eq!(ledger.interfirm_loans[0][3], Money(3));
        assert_eq!(ledger.interfirm_loans[1][3], Money(3));
        assert_eq!(ledger.interfirm_claims().unwrap(), (Money(9), Money(9)));
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
    }

    #[test]
    fn interfirm_repayments_reserve_payroll_and_stop_at_outstanding_principal() {
        let mut ledger = SfcLedger::new_balanced([0.0; NUM_SECTORS]);
        for (lender, amount) in [(0, Money(5)), (1, Money(7))] {
            ledger.transfer_deposits(Account::Government, Account::Firm(lender), amount);
            ledger.post_interfirm_loan(lender, 2, amount).unwrap();
        }
        ledger.transfer_deposits(Account::Government, Account::Firm(2), Money(2));
        let mut wages = [Money::ZERO; NUM_SECTORS];
        wages[2] = Money(8);

        let first = settle_interfirm_pool(&mut ledger, wages, 1.0).unwrap();
        assert_eq!(first.interfirm_repaid, Money(6));
        assert_eq!(first.interfirm_issued, Money::ZERO);
        assert_eq!(ledger.firm_deposits[2], wages[2]);
        assert_eq!(ledger.interfirm_loans[0][2], Money::ZERO);
        assert_eq!(ledger.interfirm_loans[1][2], Money(6));
        assert_eq!(ledger.interfirm_claims().unwrap(), (Money(6), Money(6)));

        let second = settle_interfirm_pool(&mut ledger, [Money::ZERO; NUM_SECTORS], 1.0).unwrap();
        assert_eq!(second.interfirm_repaid, Money(6));
        assert_eq!(ledger.firm_deposits[2], Money(2));
        assert_eq!(ledger.interfirm_claims().unwrap(), (Money::ZERO, Money::ZERO));
        ledger.assert_exact_conservation().unwrap();
    }

    #[test]
    fn interfirm_share_preserves_micro_units_above_f64_integer_precision() {
        let surplus = Money(i128::MAX);
        assert_eq!(pooled_surplus(surplus, 1.0), surplus);
        assert_eq!(pooled_surplus(surplus, 0.5), Money(i128::MAX / 2));
        assert_eq!(pooled_surplus(surplus, 0.25), Money(i128::MAX / 4));
        assert_eq!(pooled_surplus(surplus, 2.0_f64.powi(-126)), Money(1));
        assert_eq!(pooled_surplus(surplus, f64::MIN_POSITIVE), Money::ZERO);
    }

    #[test]
    fn new_interpretation_melt_uses_current_living_labor_and_zero_is_explicit() {
        assert_eq!(new_interpretation_melt(120.0, 30.0), 4.0);
        assert_eq!(new_interpretation_melt(120.0, 0.0), 0.0);
        assert_eq!(new_interpretation_melt(0.0, 30.0), 0.0);
        assert_eq!(new_interpretation_melt(-1.0, 30.0), 0.0);
    }

    #[test]
    fn legacy_world_state_deserialization_preserves_default_tick() {
        let ablation = AblationConfig::default();
        let mut default_engine = SimulationEngine::new(42, ablation);
        // Recreate the neutral schema-1 configuration used before the explicit
        // Legacy startup profile began enabling the tested wage channels.
        default_engine.set_world_physics(WorldPhysics::legacy()).unwrap();
        let mut saved = serde_json::to_value(&default_engine.state).unwrap();
        saved.as_object_mut().unwrap().remove("world_physics");
        saved.as_object_mut().unwrap().remove("real_wage_norm_last_real_gdp");
        saved.as_object_mut().unwrap().remove("real_wage_norm_reference");
        saved.as_object_mut().unwrap().remove("real_wage_norm_output_per_worker_reference");
        saved.as_object_mut().unwrap().remove("expected_inflation");
        let restored: WorldState = serde_json::from_value(saved).unwrap();
        assert_eq!(restored.world_physics, WorldPhysics::legacy());
        assert_eq!(restored.expected_inflation, 0.0);
        let mut restored_engine = SimulationEngine::from_world_state(restored, ablation);
        for _ in 0..3 {
            let a = default_engine.step(PolicyPrimitives::default()).unwrap();
            let b = restored_engine.step(PolicyPrimitives::default()).unwrap();
            assert_eq!(
                serde_json::to_value(a).unwrap(),
                serde_json::to_value(b).unwrap()
            );
        }
    }

    #[test]
    fn promoted_legacy_startup_matches_shadow_configuration_before_first_tick() {
        let ablation = AblationConfig::default();
        let candidate = PhysicsPreset::Legacy.physics();
        assert_eq!(candidate.task_reinstatement_feedback, 0.005);
        assert_eq!(candidate.real_wage_norm_adjustment, 0.02);
        let startup = SimulationEngine::new(42, ablation);
        assert_eq!(startup.state.world_physics, candidate);

        let mut shadow = SimulationEngine::new(42, ablation);
        // Recreate the pre-promotion constructor state, which was neutral and
        // then received the selected preset before its first tick. These
        // coefficients are not consulted while the constructor seeds state.
        shadow.state.world_physics = WorldPhysics::legacy();
        shadow.set_world_physics(candidate.clone()).unwrap();
        let mut normalized_startup_state = startup.state.clone();
        normalized_startup_state.world_physics = candidate;
        assert_eq!(
            serde_json::to_value(normalized_startup_state).unwrap(),
            serde_json::to_value(shadow.state.clone()).unwrap(),
            "the candidate must match after only applying its selected physics before tick 1"
        );
        assert_eq!(shadow.state.policy, PolicyPrimitives::default());
        let suite = crate::preset_suite::by_id("sfc_baseline").unwrap();
        assert_eq!(suite.physics, startup.state.world_physics);
        assert_eq!(suite.policy, PolicyPrimitives::default());

        let mut active_startup = startup;
        for _ in 0..32 {
            let expected = active_startup.step(PolicyPrimitives::default()).unwrap();
            let actual = shadow.step(PolicyPrimitives::default()).unwrap();
            assert_eq!(serde_json::to_value(expected).unwrap(), serde_json::to_value(actual).unwrap());
            assert_eq!(active_startup.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            assert_eq!(shadow.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
        }
    }

    #[test]
    fn marxian_employment_shortfall_channels_are_opt_in_exact_and_regime_scoped() {
        let policy = PolicyPrimitives::default();
        let configure = |slot: usize, physics: &mut WorldPhysics| {
            match slot {
                0 => physics.employment_shortfall_output_feedback = 0.10,
                1 => physics.employment_shortfall_labor_intensity = 0.25,
                2 => physics.employment_shortfall_labor_retention = 0.25,
                3 => physics.employment_shortfall_direct_labor_floor = 0.15,
                4 => physics.employment_shortfall_public_jobs = 0.05,
                _ => unreachable!(),
            }
        };
        for slot in 0..5 {
            let mut control = SimulationEngine::new(42, AblationConfig::default());
            let mut active = SimulationEngine::new(42, AblationConfig::default());
            let mut base = PhysicsPreset::Marxian.physics();
            let mut candidate = base.clone();
            configure(slot, &mut candidate);
            control.set_world_physics(base.clone()).unwrap();
            active.set_world_physics(candidate).unwrap();
            // A deterministic low-employment state exercises the lagged signal without altering accounts.
            control.state.employed_labor = control.state.total_labor_force * 0.50;
            active.state.employed_labor = active.state.total_labor_force * 0.50;
            if slot == 3 {
                control.state.tech.direct_labor = [0.05; crate::sectors::NUM_SECTORS];
                active.state.tech.direct_labor = [0.05; crate::sectors::NUM_SECTORS];
            }
            let mut changed = false;
            for tick in 0..4 {
                let expected = control.step(policy.clone()).unwrap();
                let actual = active.step(policy.clone()).unwrap();
                changed |= serde_json::to_value(&expected).unwrap()
                    != serde_json::to_value(&actual).unwrap();
                assert_eq!(control.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
                assert_eq!(active.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
                assert!(tick < 3 || changed, "candidate channel {slot} did not activate");
            }

            // The same nonzero configuration is inert outside the Marxian regime.
            let mut legacy_control = SimulationEngine::new(42, AblationConfig::default());
            let mut legacy_candidate = SimulationEngine::new(42, AblationConfig::default());
            base = WorldPhysics::legacy();
            let mut non_marxian = base.clone();
            configure(slot, &mut non_marxian);
            legacy_control.set_world_physics(base).unwrap();
            legacy_candidate.set_world_physics(non_marxian).unwrap();
            for _ in 0..4 {
                let expected = legacy_control.step(policy.clone()).unwrap();
                let actual = legacy_candidate.step(policy.clone()).unwrap();
                assert_eq!(serde_json::to_value(expected).unwrap(), serde_json::to_value(actual).unwrap());
                assert_eq!(legacy_candidate.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            }
        }
    }

    #[test]
    fn real_wage_norm_uses_lagged_output_per_employed_worker_only_for_phillips_wages() {
        let ablation = AblationConfig::default();
        let policy = PolicyPrimitives::default();
        let mut control = SimulationEngine::new(42, ablation);
        let mut active = SimulationEngine::new(42, ablation);
        // Keep task feedback off and differ only in the Phillips norm under test.
        control.set_world_physics(WorldPhysics::legacy()).unwrap();
        let mut physics = WorldPhysics::legacy();
        physics.real_wage_norm_adjustment = 0.02;
        active.set_world_physics(physics).unwrap();

        let control_t1 = control.step(policy.clone()).unwrap();
        let active_t1 = active.step(policy.clone()).unwrap();
        assert_eq!(serde_json::to_value(&control_t1).unwrap(), serde_json::to_value(&active_t1).unwrap());
        assert_eq!(active.state.real_wage_norm_reference, Some(1.0));
        assert_eq!(active.state.real_wage_norm_last_real_gdp, Some(active_t1.real_gdp));
        let expected_output_per_worker = active_t1.real_gdp / active.state.employed_labor;

        let _ = control.step(policy.clone()).unwrap();
        let active_t2 = active.step(policy.clone()).unwrap();
        assert_eq!(active.state.real_wage_norm_output_per_worker_reference, Some(expected_output_per_worker));
        assert!(active_t2.nominal_wage > control.state.nominal_wage);
        assert_eq!(active.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
        assert_eq!(control.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);

        let mut marxian_control = SimulationEngine::new(42, ablation);
        let mut marxian_active = SimulationEngine::new(42, ablation);
        let mut marxian_physics = PhysicsPreset::Marxian.physics();
        marxian_control.set_world_physics(marxian_physics.clone()).unwrap();
        marxian_physics.real_wage_norm_adjustment = 0.02;
        marxian_active.set_world_physics(marxian_physics).unwrap();
        for _ in 0..24 {
            let expected = marxian_control.step(policy.clone()).unwrap();
            let actual = marxian_active.step(policy.clone()).unwrap();
            assert_eq!(serde_json::to_value(expected).unwrap(), serde_json::to_value(actual).unwrap());
            assert_eq!(marxian_active.state.real_wage_norm_last_real_gdp, None);
            assert_eq!(marxian_active.state.real_wage_norm_reference, None);
            assert_eq!(marxian_active.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
        }
    }

    #[test]
    fn closure_branches_with_zero_adjustments_are_bit_neutral_and_exact_sfc() {
        for closure in [
            InterestRateClosure::PolicyExogenous,
            InterestRateClosure::LoanableFundsClearing,
            InterestRateClosure::NaturalRateGap,
        ] {
            let mut reference = SimulationEngine::new(42, AblationConfig::default());
            let mut candidate = SimulationEngine::new(42, AblationConfig::default());
            reference.set_world_physics(WorldPhysics::legacy()).unwrap();
            let mut physics = WorldPhysics::legacy();
            physics.interest_rate_closure = closure;
            candidate.set_world_physics(physics).unwrap();
            for _ in 0..24 {
                let expected = reference.step(PolicyPrimitives::default()).unwrap();
                let actual = candidate.step(PolicyPrimitives::default()).unwrap();
                assert_eq!(serde_json::to_value(expected).unwrap(), serde_json::to_value(actual).unwrap());
                assert_eq!(reference.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
                assert_eq!(candidate.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            }
        }

        let mut natural = SimulationEngine::new(42, AblationConfig::default());
        natural.set_world_physics(WorldPhysics::legacy()).unwrap();
        let mut physics = WorldPhysics::legacy();
        physics.interest_rate_closure = InterestRateClosure::NaturalRateGap;
        physics.natural_rate_adjustment = 1.0;
        natural.set_world_physics(physics).unwrap();
        natural.step(PolicyPrimitives::default()).unwrap();
        let expected_natural = (natural.state.last_real_capital_returns.iter().sum::<f64>()
            / NUM_SECTORS as f64).max(0.0);
        let next = natural.step(PolicyPrimitives::default()).unwrap();
        assert_eq!(next.effective_lending_rate, expected_natural);
        assert_eq!(natural.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
    }

    #[test]
    fn upstream_availability_relieves_drag_deadlock_while_preserving_zero_inventory_shocks() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        engine.set_debug_log_capacity(1);

        let mut t24_engine = None;
        let mut t137_report = None;
        for tick in 1..=137 {
            let r = suite.step(&mut engine).unwrap();
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            assert_eq!(engine.state.ledger.tick_flow_imbalance.raw(), 0_i128);
            assert_eq!(
                engine.debug_log()[0].m1.as_ref().unwrap().reconciliation.unexplained_residual_raw.as_deref(),
                Some("0")
            );
            if tick == 24 {
                t24_engine = Some(engine.fork());
            }
            if tick == 137 {
                t137_report = Some(r);
            }
        }
        let rt = t137_report.unwrap();
        assert!(rt.supply_chain_bottleneck > 0.95, "bottleneck={}", rt.supply_chain_bottleneck);
        assert!(rt.capacity_utilization > 0.78, "util={}", rt.capacity_utilization);
        assert!(rt.unemployment_rate < 0.08, "unemp={}", rt.unemployment_rate);
        assert!(rt.real_gdp > 170.0, "real_gdp={}", rt.real_gdp);

        let mut shocked = t24_engine.unwrap();
        let mut unshocked = shocked.fork();
        shocked.state.inventories = [0.0; NUM_SECTORS];
        let r_ok = suite.step(&mut unshocked).unwrap();
        let r_shock = suite.step(&mut shocked).unwrap();
        assert!(r_shock.supply_chain_bottleneck < 0.6, "bottleneck={}", r_shock.supply_chain_bottleneck);
        assert!(r_shock.real_gdp < r_ok.real_gdp, "real_gdp {} vs {}", r_shock.real_gdp, r_ok.real_gdp);
        assert_eq!(shocked.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
    }

    #[test]
    fn flexible_trade_exchange_rate_converges_trade_balance_and_m1_with_exact_sfc() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        engine.set_debug_log_capacity(1);

        let mut m1_t24 = 0.0;
        let mut cum_tb_window = 0.0;
        let mut t137_report = None;
        for tick in 1..=137 {
            let rt = suite.step(&mut engine).unwrap();
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            assert_eq!(engine.state.ledger.tick_flow_imbalance.raw(), 0_i128);
            assert_eq!(
                engine.debug_log()[0].m1.as_ref().unwrap().reconciliation.unexplained_residual_raw.as_deref(),
                Some("0")
            );
            assert!(rt.real_gdp.is_finite() && rt.money_supply_m1.is_finite());
            if tick == 24 {
                m1_t24 = rt.money_supply_m1;
            } else if tick > 24 {
                cum_tb_window += rt.external_trade.trade_balance;
            }
            if tick == 137 {
                t137_report = Some(rt);
            }
        }
        let rt = t137_report.unwrap();
        let dm1 = rt.money_supply_m1 - m1_t24;
        assert!(rt.external_trade.trade_balance.abs() < 0.5, "tb={}", rt.external_trade.trade_balance);
        assert!(cum_tb_window.abs() < 50.0, "cum_tb={cum_tb_window}");
        assert!(dm1.abs() < 150.0, "dm1={dm1}");
        assert!(engine.state.ledger.cb_fx_reserve_asset.to_f64() < 100.0);
    }

    #[test]
    fn tga_surplus_sweep_retires_bonds_and_splits_private_m1_from_tga() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        engine.set_debug_log_capacity(1);
        engine.state.ledger.issue_gov_bonds(Money::from_f64(250.0), 0.20);
        let bonds_before = engine.state.ledger.gov_bonds_liab;

        let report = suite.step(&mut engine).unwrap();
        assert!(report.net_gov_bond_issuance < 0.0, "expected net bond redemption, got {}", report.net_gov_bond_issuance);
        assert!(engine.state.ledger.gov_bonds_liab < bonds_before);
        let sum_diff = (report.private_money_supply_m1 + report.treasury_tga - report.money_supply_m1).abs();
        assert!(sum_diff < 1e-6, "M1 split mismatch: {sum_diff}");
        assert_eq!(
            engine.debug_log()[0].m1.as_ref().unwrap().reconciliation.unexplained_residual_raw.as_deref(),
            Some("0")
        );
        assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
    }

    #[test]
    fn armington_import_price_elasticity_reduces_import_share_on_depreciation() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut base = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut base).unwrap();
        let mut weak_fx = base.fork();
        weak_fx.state.external_trade.exchange_rate = 1.60;

        let r_base = suite.step(&mut base).unwrap();
        let r_weak = suite.step(&mut weak_fx).unwrap();
        assert!(
            r_weak.external_trade.effective_import_share < r_base.external_trade.effective_import_share,
            "expected weaker FX to lower effective import share: weak={} base={}",
            r_weak.external_trade.effective_import_share,
            r_base.external_trade.effective_import_share
        );
        assert_eq!(weak_fx.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
    }

    #[test]
    fn policy_lag_channels_enforce_delay_ramp_override_and_simplex_normalization() {
        let mut pipeline = crate::policy_lag::PolicyPipelineState::default();
        let profile = crate::policy_lag::PolicyLagProfile::realistic();
        let base = PolicyPrimitives::default();
        pipeline.seed_policy(&base);

        let mut cmd = base.clone();
        cmd.policy_interest_rate = 0.015;
        cmd.vat_rate = 0.16;
        cmd.public_investment_share = 0.24;
        cmd.share_capital = 0.35;
        cmd.share_labor = 0.45;
        cmd.share_state = 0.20;

        let mut effective = base.clone();
        let mut history = Vec::new();
        for tick in 1..=10 {
            effective = pipeline.resolve_step(tick, &effective, &cmd, &profile);
            let share_sum = effective.share_capital + effective.share_labor + effective.share_state;
            assert!((share_sum - 1.0).abs() < 1e-12, "tick {tick} share_sum={share_sum}");
            history.push((tick, effective.clone()));
        }

        // T1: nothing physically enacted yet.
        assert!((history[0].1.policy_interest_rate - base.policy_interest_rate).abs() < 1e-12);
        assert!((history[0].1.vat_rate - base.vat_rate).abs() < 1e-12);
        assert!((history[0].1.public_investment_share - base.public_investment_share).abs() < 1e-12);
        assert!((history[0].1.share_labor - base.share_labor).abs() < 1e-12);
        // T2: MonetaryLiquidity (delay 1, ramp 1) enacted, Fiscal still unmoved.
        assert!((history[1].1.policy_interest_rate - cmd.policy_interest_rate).abs() < 1e-12);
        assert!((history[1].1.vat_rate - base.vat_rate).abs() < 1e-12);
        // T3: FiscalTaxTransfer (delay 2, ramp 1) enacted, PublicInvestment starts at T4.
        assert!((history[2].1.vat_rate - cmd.vat_rate).abs() < 1e-12);
        assert!((history[2].1.public_investment_share - base.public_investment_share).abs() < 1e-12);
        // T4..T7: PublicInvestment ramps 25%, 50%, 75%, 100%; Institutional starts at T5..T10.
        assert!((history[3].1.public_investment_share - 0.18).abs() < 1e-12);
        assert!((history[4].1.public_investment_share - 0.20).abs() < 1e-12);
        assert!((history[5].1.public_investment_share - 0.22).abs() < 1e-12);
        assert!((history[6].1.public_investment_share - 0.24).abs() < 1e-12);
        assert!((history[3].1.share_labor - base.share_labor).abs() < 1e-12);
        assert!((history[9].1.share_labor - cmd.share_labor).abs() < 1e-12);
        assert!(pipeline.pending.is_empty());

        // Override/cancel before enactment: announce VAT hike at T1, revert at T2 -> never reaches 0.16.
        let mut cancel_pipe = crate::policy_lag::PolicyPipelineState::default();
        cancel_pipe.seed_policy(&base);
        let mut vat_up = base.clone();
        vat_up.vat_rate = 0.16;
        let eff1 = cancel_pipe.resolve_step(1, &base, &vat_up, &profile);
        let eff2 = cancel_pipe.resolve_step(2, &eff1, &base, &profile);
        let eff3 = cancel_pipe.resolve_step(3, &eff2, &base, &profile);
        let eff4 = cancel_pipe.resolve_step(4, &eff3, &base, &profile);
        assert!((eff3.vat_rate - base.vat_rate).abs() < 1e-12);
        assert!((eff4.vat_rate - base.vat_rate).abs() < 1e-12);
        assert!(cancel_pipe.pending.is_empty());
    }

    #[test]
    fn policy_announcement_effect_moves_valuation_and_expectations_scaled_by_credibility() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut base = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut base).unwrap();
        base.seed_policy(suite.policy.clone());
        for _ in 1..=24 {
            suite.step(&mut base).unwrap();
        }

        let mut cmd = suite.policy.clone();
        cmd.policy_interest_rate = 0.015;
        cmd.public_investment_share = 0.24;

        let mut high_cred = base.fork();
        high_cred.state.politics.policy_credibility = 0.95;
        let mut low_cred = base.fork();
        low_cred.state.politics.policy_credibility = 0.10;
        let mut control = base.fork();
        control.state.politics.policy_credibility = 0.95;

        let r_ctrl = control.step(suite.policy.clone()).unwrap();
        let r_high = high_cred.step(cmd.clone()).unwrap();
        let r_low = low_cred.step(cmd.clone()).unwrap();

        // At T25 (announcement tick), physical effective policy is still unchanged.
        assert!((high_cred.state.policy.policy_interest_rate - suite.policy.policy_interest_rate).abs() < 1e-12);
        assert!((high_cred.state.policy.public_investment_share - suite.policy.public_investment_share).abs() < 1e-12);
        assert!(!high_cred.state.policy_pipeline.pending.is_empty());

        // Equity valuation jumps immediately on announcement, scaling with policy credibility.
        assert!(r_high.finance.fundamental_value > r_low.finance.fundamental_value);
        assert!(r_low.finance.fundamental_value > r_ctrl.finance.fundamental_value);
        assert!(r_high.finance.stock_index > r_ctrl.finance.stock_index);

        high_cred.set_debug_log_capacity(1);
        for _ in 26..=60 {
            high_cred.step(cmd.clone()).unwrap();
            assert_eq!(high_cred.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            assert_eq!(high_cred.state.ledger.tick_flow_imbalance.raw(), 0_i128);
            assert_eq!(
                high_cred.debug_log()[0].m1.as_ref().unwrap().reconciliation.unexplained_residual_raw.as_deref(),
                Some("0")
            );
        }
    }

    #[test]
    fn policy_lag_is_enabled_by_default_across_all_suites_and_preserves_exact_sfc() {
        for suite in crate::PresetSuite::all() {
            assert_eq!(
                suite.physics.policy_lag,
                Some(crate::policy_lag::PolicyLagProfile::realistic()),
                "{}",
                suite.id
            );
        }

        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        engine.seed_policy(suite.policy.clone());
        engine.set_debug_log_capacity(1);

        let mut cmd = suite.policy.clone();
        cmd.public_investment_share = 0.22;
        cmd.vat_rate = 0.12;
        cmd.welfare_transfer_share = 0.10;
        cmd.share_capital = 0.55;
        cmd.share_labor = 0.30;
        cmd.share_state = 0.15;

        for tick in 1..=60 {
            let step_policy = if tick < 25 { &suite.policy } else { &cmd };
            let report = engine.step(step_policy.clone()).unwrap();
            assert!(report.real_gdp.is_finite() && report.money_supply_m1.is_finite());
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            assert_eq!(engine.state.ledger.tick_flow_imbalance.raw(), 0_i128);
            assert_eq!(
                engine.debug_log()[0].m1.as_ref().unwrap().reconciliation.unexplained_residual_raw.as_deref(),
                Some("0")
            );
        }
        assert!(engine.state.policy_pipeline.pending.is_empty());
        assert!((engine.state.policy.public_investment_share - 0.22).abs() < 1e-12);
    }

    #[test]
    fn nominal_anchors_and_labor_elasticity_remain_sfc_balanced() {
        for anchor in [
            NominalAnchor::InflationTarget,
            NominalAnchor::MonetaryAggregateRule,
            NominalAnchor::PriceLevelTarget,
        ] {
            let mut engine = SimulationEngine::new(42, AblationConfig::default());
            let mut physics = WorldPhysics::legacy();
            physics.nominal_anchor = anchor;
            physics.labor_supply_elasticity = 0.25;
            engine.set_world_physics(physics).unwrap();
            for _ in 0..120 {
                let report = engine.step(PolicyPrimitives::default()).unwrap();
                assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
                assert!(report.effective_lending_rate.is_finite());
                assert!(report.labor_supply_elasticity_effective.is_finite());
                assert!(report.unemployment_rate.is_finite());
                if anchor == NominalAnchor::MonetaryAggregateRule {
                    assert!(engine.state.ledger.total_loans().raw() >= 0);
                }
            }
        }
    }

    #[test]
    fn taylor_anchor_is_single_rate_reaction_and_preserves_policy_input() {
        let mut a = SimulationEngine::new(42, AblationConfig::default());
        let mut b = SimulationEngine::new(42, AblationConfig::default());
        let mut active = WorldPhysics::legacy();
        active.monetary_policy_rule = MonetaryPolicyRule::Taylor1993;
        a.set_world_physics(active.clone()).unwrap();
        active.nominal_anchor = NominalAnchor::InflationTarget;
        b.set_world_physics(active).unwrap();
        let policy = PolicyPrimitives::default();
        for _ in 0..12 {
            let ra = a.step(policy.clone()).unwrap();
            let rb = b.step(policy.clone()).unwrap();
            assert_eq!(ra.effective_lending_rate, rb.effective_lending_rate);
            assert_eq!(a.state.policy, policy);
            assert_eq!(b.state.policy, policy);
            assert_eq!(a.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            assert_eq!(b.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
        }
    }

    #[test]
    fn taylor_inflation_response_includes_fisher_and_policy_terms() {
        let run = |annual_inflation| {
            let ablation = AblationConfig { enable_politics: false, ..AblationConfig::default() };
            let mut engine = SimulationEngine::new(42, ablation);
            let mut physics = WorldPhysics::legacy();
            physics.monetary_policy_rule = MonetaryPolicyRule::Taylor1993;
            physics.wage_inflation_indexation = 0.0;
            engine.set_world_physics(physics).unwrap();
            engine.state.prev_cpi = engine.state.cpi / (1.0 + annual_inflation / 12.0);
            // Keep the zero lower bound from hiding the Taylor response.
            engine.state.reference_capital.iter_mut().for_each(|capital| *capital *= 2.0);
            engine.step(PolicyPrimitives::default()).unwrap()
        };
        let no_inflation = run(0.0);
        let annual_inflation = 0.02;
        let with_inflation = run(annual_inflation);
        assert!(no_inflation.effective_lending_rate > 0.0);
        // Higher expected inflation lowers the ex-ante real rate, nudging real output upward via Euler substitution.
        let output_gap_delta = with_inflation.nominal_anchor_gap - no_inflation.nominal_anchor_gap;
        assert!(output_gap_delta >= 0.0);
        let rate_change = with_inflation.effective_lending_rate - no_inflation.effective_lending_rate;
        let inflation_term = rate_change - WorldPhysics::legacy().output_gap_weight * output_gap_delta;
        assert!((inflation_term - 1.5 * annual_inflation).abs() < 1e-12);
        assert!((inflation_term - annual_inflation - 0.5 * annual_inflation).abs() < 1e-12);
    }

    #[test]
    fn helicopter_transfer_posts_labor_and_capital_income_shares_exactly() {
        let mut ledger = SfcLedger::new_balanced([50.0; NUM_SECTORS]);
        let before = ledger.clone();
        let policy = PolicyPrimitives { share_labor: 0.25, share_capital: 0.50,
            ..PolicyPrimitives::default() };
        let amount = Money(10);
        post_helicopter_transfer(&mut ledger, amount, &policy);
        assert_eq!(ledger.hh_high_mpc_deposits - before.hh_high_mpc_deposits, Money(3));
        assert_eq!(ledger.hh_low_mpc_deposits - before.hh_low_mpc_deposits, Money(7));
        assert_eq!(ledger.gov_deposits, before.gov_deposits);
        assert_eq!(ledger.cb_gov_bonds - before.cb_gov_bonds, amount);
        assert_eq!(ledger.gov_bonds_liab - before.gov_bonds_liab, amount);
        assert_eq!(ledger.bank_reserves - before.bank_reserves, amount);
        assert_eq!(ledger.cb_reserves_liab - before.cb_reserves_liab, amount);
        assert_eq!(ledger.total_money_supply_m1() - before.total_money_supply_m1(), amount);
        ledger.assert_exact_conservation().unwrap();
    }

    #[test]
    fn indexed_administered_price_respects_band_and_uses_lagged_expectations() {
        let run = |expectation_weight, price_indexation| {
            let mut engine = SimulationEngine::new(42, AblationConfig::default());
            let mut physics = WorldPhysics::legacy();
            physics.price_regime = PriceRegime::Administered;
            physics.inflation_expectation_weight = expectation_weight;
            physics.price_inflation_indexation = price_indexation;
            engine.set_world_physics(physics).unwrap();
            engine.state.expected_inflation = 0.08;
            let policy = PolicyPrimitives { price_band_limit: 0.01, ..PolicyPrimitives::default() };
            let report = engine.step(policy).unwrap();
            engine.state.ledger.assert_exact_conservation().unwrap();
            (engine.state.expected_inflation, report.inflation_monthly, engine.state.prices)
        };
        let active = run(0.5, 0.5);
        assert_eq!(active.0, 0.04);
        assert!((active.1 - 0.01).abs() < 1e-12);
        assert_eq!(active.2, [1.01; NUM_SECTORS]);
        let no_expectations = run(0.0, 0.5);
        assert_eq!(no_expectations.0, 0.0);
        assert_eq!(no_expectations.2, [1.0; NUM_SECTORS]);
        assert_eq!(run(0.5, 0.0).2, [1.0; NUM_SECTORS]);
    }

    #[test]
    fn price_level_target_follows_annual_inflation_target_trend_from_activation_tick() {
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        let mut physics = WorldPhysics::legacy();
        physics.nominal_anchor = NominalAnchor::PriceLevelTarget;
        physics.inflation_target = 0.06;
        physics.price_level_band = 0.0;
        engine.set_world_physics(physics.clone()).unwrap();
        let first = engine.step(PolicyPrimitives::default()).unwrap();
        assert_eq!(engine.state.price_level_anchor_tick, Some(1));
        assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
        let anchor = engine.state.price_level_anchor.unwrap();
        let target = anchor * (1.0 + physics.inflation_target / 12.0);
        let log_gap = (engine.state.cpi.max(1e-9) / target.max(1e-9)).ln();
        let gap = if log_gap.abs() <= physics.price_level_band { 0.0 } else { log_gap };
        let pi_ann = (engine.state.cpi - engine.state.prev_cpi)
            / engine.state.prev_cpi.max(1e-6) * 12.0;
        let expected_rate = (PolicyPrimitives::default().policy_interest_rate + pi_ann + 0.5 * gap).max(0.0);
        let second = engine.step(PolicyPrimitives::default()).unwrap();
        assert_eq!(second.effective_lending_rate, expected_rate);
        assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
        assert!(first.effective_lending_rate.is_finite());
    }

    #[test]
    fn money_growth_signal_creates_only_incremental_m1_budget_and_caps_pro_rata() {
        let base = Money::from_f64(100.0);
        assert_eq!(macro_credit_incremental_budget(base, 0.0).unwrap(), Money::ZERO);
        assert_eq!(macro_credit_incremental_budget(base, -0.01).unwrap(), Money::ZERO);
        let positive = macro_credit_incremental_budget(base, 1.10_f64.ln()).unwrap();
        assert!((positive.to_f64() - 10.0).abs() <= 0.000001);

        let mut eligible = [Money::ZERO; NUM_SECTORS];
        eligible[0] = Money::from_f64(10.0);
        eligible[1] = Money::from_f64(30.0);
        let allocation = pro_rata_credit_allocation(eligible, Money::from_f64(20.0)).unwrap();
        assert_eq!(allocation[0], Money::from_f64(5.0));
        assert_eq!(allocation[1], Money::from_f64(15.0));
        assert_eq!(allocation.iter().map(|v| v.raw()).sum::<i128>(), Money::from_f64(20.0).raw());
        assert!(allocation[0] <= eligible[0] && allocation[1] <= eligible[1]);
    }

    #[test]
    fn firm_credit_headroom_rations_unfunded_payroll_before_recording_jobs() {
        for anchor in [crate::physics::CreditDemandAnchor::On, crate::physics::CreditDemandAnchor::Off] {
            let ablation = AblationConfig {
                enable_financial_accelerator: false,
                ..AblationConfig::default()
            };
            let mut control = SimulationEngine::new(42, ablation);
            let mut physics = PhysicsPreset::KeynesianSfc.physics();
            physics.credit_demand_anchor = anchor;
            physics.credit_target_gearing = 0.45;
            control.set_world_physics(physics.clone()).unwrap();
            control.state.last_nominal_gdp = Some(100.0);
            for sector in 0..NUM_SECTORS {
                let deposits = control.state.ledger.firm_deposits[sector].max_zero();
                control.state.ledger.transfer_deposits(
                    Account::Firm(sector), Account::HouseholdHighMpc, deposits,
                );
            }
            let opening = control.state.ledger.total_loans();
            let ceiling = opening + Money::from_f64(1.0);
            physics.firm_credit_to_gdp_limit = ceiling.to_f64() / (12.0 * 100.0);
            let mut limited = control.fork();
            limited.set_world_physics(physics).unwrap();

            let policy = PolicyPrimitives { lcr_minimum: 0.05, ..PolicyPrimitives::default() };
            let uncapped = control.step(policy.clone()).unwrap();
            let capped = limited.step(policy).unwrap();
            assert!(control.state.ledger.total_loans() > ceiling, "{anchor:?}");
            assert!(limited.state.ledger.total_loans() <= ceiling);
            assert!(capped.unemployment_rate > uncapped.unemployment_rate);
            assert!(capped.gross_output < uncapped.gross_output);
            assert_eq!(limited.state.ledger.net_financial_assets_raw().unwrap(), 0);
        }
    }

    #[test]
    fn grouped_payroll_applies_panic_haircut_to_the_requested_advance() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let policy = PolicyPrimitives { lcr_minimum: 0.05, ..suite.policy };
        let mut opening = SimulationEngine::new(42, AblationConfig::default());
        let mut physics = suite.physics.clone();
        // Isolate new payroll advances from loan renewal, capital lending, and
        // anticipatory hiring/schedule cutbacks so both branches submit identical demand.
        physics.credit_refinancing = None;
        physics.capital_settlement = None;
        if let Some(adj) = physics.labor_market_matching.as_mut().and_then(|m| m.job_adjustment.as_mut()) {
            adj.hiring_sensitivity = 0.0;
            adj.layoff_sensitivity = 0.0;
        }
        opening.set_world_physics(physics).unwrap();
        opening.seed_policy(policy.clone());
        // A borrower can have an established cash-flow credit line even when
        // the current pay period starts without liquid funds.
        opening.state.last_firm_operating_cash = Some([Money::from_f64(100.0); NUM_SECTORS]);
        for sector in 0..NUM_SECTORS {
            let cash = opening.state.ledger.firm_deposits[sector].max_zero();
            opening.state.ledger.transfer_deposits(
                Account::Firm(sector), Account::HouseholdHighMpc, cash,
            );
        }

        let mut control = opening.fork();
        let (normal, unrestricted) = control.step_with_payroll_credit_audit(policy.clone()).unwrap();
        let mut stressed = opening.fork();
        stressed.payroll_loan_approval_override = Some(FINANCIAL_PANIC_APPROVAL_SHARE);
        let (panic, restricted) = stressed.step_with_payroll_credit_audit(policy).unwrap();
        assert!(unrestricted.bank_payroll_originations > Money::ZERO, "{unrestricted:?}");
        assert_eq!(restricted.payroll_credit_demand, unrestricted.payroll_credit_demand);
        assert!(restricted.panic_credit_withheld > Money::ZERO);
        assert_eq!(restricted.bank_payroll_originations + restricted.panic_credit_withheld,
            unrestricted.bank_payroll_originations);
        let expected = unrestricted.bank_payroll_originations.mul_rate(FINANCIAL_PANIC_APPROVAL_SHARE);
        assert!((restricted.bank_payroll_originations.raw() - expected.raw()).abs() <= NUM_SECTORS as i128);
        assert!(panic.labor_market_flows.unwrap().closing_paid_jobs
            < normal.labor_market_flows.unwrap().closing_paid_jobs);
        for engine in [&control, &stressed] {
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(engine.state.ledger.tick_flow_imbalance.raw(), 0);
        }
    }

    #[test]
    fn capital_credit_contraction_transmits_to_employment_with_funded_payroll() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut opening = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut opening).unwrap();
        for _ in 0..120 {
            suite.step(&mut opening).unwrap();
        }
        let mut control = opening.fork();
        let mut stressed = opening.fork();
        let mut min_emp_diff_pp = 0.0_f64;
        let mut control_loans = 0_i128;
        let mut stressed_loans = 0_i128;
        for month in 0..18 {
            if month < 12 {
                stressed.trigger_intense_financial_panic(1.0, 1).unwrap();
            }
            let (rc, ac) = control.step_with_payroll_credit_audit(suite.policy.clone()).unwrap();
            let (rs, as_) = stressed.step_with_payroll_credit_audit(suite.policy.clone()).unwrap();
            assert_eq!(control.state.ledger.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(stressed.state.ledger.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(stressed.state.ledger.tick_flow_imbalance.raw(), 0);
            if month < 12 {
                control_loans += ac.bank_originations.raw();
                stressed_loans += as_.bank_originations.raw();
                assert_eq!(as_.unfunded_payroll, Money::ZERO);
            }
            let emp_diff = ((1.0 - rs.unemployment_rate) - (1.0 - rc.unemployment_rate)) * 100.0;
            min_emp_diff_pp = min_emp_diff_pp.min(emp_diff);
        }
        assert!(stressed_loans < control_loans, "expected capital credit contraction: {stressed_loans} vs {control_loans}");
        assert!(
            min_emp_diff_pp < -2.0,
            "expected sustained financial/investment contraction to lower employment by >2 pp even without unfunded payroll, got {min_emp_diff_pp:.3} pp"
        );
        // After 6 months of calm recovery, employment remains below control rather than snapping back immediately.
        let post_diff = ((1.0 - stressed.state.employed_labor / stressed.state.total_labor_force)
            - (1.0 - control.state.employed_labor / control.state.total_labor_force)) * 100.0;
        assert!(post_diff > 0.5, "expected gradual employment recovery, got unemployment gap {post_diff:.3} pp");
    }

    #[test]
    fn monetary_credit_cap_rations_unfunded_jobs_and_output() {
        for anchor in [crate::physics::CreditDemandAnchor::On, crate::physics::CreditDemandAnchor::Off] {
            let mut engine = SimulationEngine::new(42, AblationConfig::default());
            let mut physics = PhysicsPreset::KeynesianSfc.physics();
            physics.credit_demand_anchor = anchor;
            physics.nominal_anchor = NominalAnchor::MonetaryAggregateRule;
            physics.money_growth_target = 0.0;
            // Isolate the monetary cap, with no separate firm ceiling or
            // asset-based payroll constraint and no financial-panic shock.
            physics.firm_credit_to_gdp_limit = 0.0;
            physics.asset_based_payroll_credit = false;
            engine.set_world_physics(physics).unwrap();
            for sector in 0..NUM_SECTORS {
                let deposits = engine.state.ledger.firm_deposits[sector].max_zero();
                engine.state.ledger.transfer_deposits(
                    Account::Firm(sector), Account::HouseholdHighMpc, deposits,
                );
            }
            let (report, audit) = engine
                .step_with_payroll_credit_audit(PolicyPrimitives::default()).unwrap();
            assert_eq!(audit.macro_credit_cap, Some(Money::ZERO), "{anchor:?}");
            assert_eq!(audit.bank_payroll_originations, Money::ZERO);
            assert!(audit.unfunded_payroll > Money::ZERO);
            assert!(audit.payroll_rationed_labor > 0.0);
            assert!((audit.unfunded_payroll.to_f64()
                - audit.payroll_rationed_labor * report.nominal_wage).abs() < 0.0001);
            assert_eq!(report.gross_output, 0.0);
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
        }
    }

    #[test]
    fn credit_demand_anchor_reports_lagged_target_and_preserves_exact_sfc() {
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        let mut physics = PhysicsPreset::KeynesianSfc.physics();
        physics.credit_demand_anchor = crate::physics::CreditDemandAnchor::On;
        engine.set_world_physics(physics).unwrap();
        let opening_capital = engine.state.ledger.firm_capital_stock.iter().sum::<f64>();
        let opening_cpi = engine.state.cpi;
        let opening_loans = engine.state.ledger.total_loans();
        let expected_target = Money::from_f64(opening_capital * opening_cpi * 0.30);
        let report = engine.step(PolicyPrimitives::default()).unwrap();
        assert_eq!(report.credit_target_stock.as_deref(), Some(expected_target.raw().to_string().as_str()));
        assert_eq!(report.credit_target_gearing, Some(0.30));
        assert_eq!(report.credit_gap_to_target.as_deref(), Some(
            opening_loans.raw().checked_sub(expected_target.raw()).unwrap().to_string().as_str()));
        assert_eq!(report.credit_target_debt_gdp, Some(
            expected_target.to_f64() / (report.nominal_gdp * 12.0).max(1.0)));
        assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);

        let mut off_engine = SimulationEngine::new(42, AblationConfig::default());
        let mut off_physics = WorldPhysics::legacy();
        off_physics.credit_demand_anchor = crate::physics::CreditDemandAnchor::Off;
        off_engine.set_world_physics(off_physics).unwrap();
        let off = off_engine.step(PolicyPrimitives::default()).unwrap();
        let json = serde_json::to_value(off).unwrap();
        assert!(json.get("credit_target_stock").is_none());
    }

    #[test]
    fn credit_target_anchor_caps_repayment_and_money_rule_reports_only_capped_demand() {
        let mut ablation = AblationConfig::default();
        ablation.enable_endogenous_bank_credit = false;
        let mut engine = SimulationEngine::new(42, ablation);
        let mut physics = PhysicsPreset::KeynesianSfc.physics();
        physics.credit_demand_anchor = crate::physics::CreditDemandAnchor::On;
        physics.credit_target_gearing = 0.20;
        engine.set_world_physics(physics).unwrap();
        for _ in 0..20 {
            let opening_loans = engine.state.ledger.total_loans();
            let target = Money::from_f64(engine.state.ledger.firm_capital_stock.iter().sum::<f64>()
                * engine.state.cpi * 0.20);
            let report = engine.step(PolicyPrimitives::default()).unwrap();
            let closing_loans = engine.state.ledger.total_loans();
            if opening_loans > target {
                assert!(closing_loans >= target, "repayment crossed the lagged target");
            } else {
                assert_eq!(closing_loans, opening_loans, "no repayment is due at/below target");
            }
            assert_eq!(report.credit_target_stock.as_deref(), Some(target.raw().to_string().as_str()));
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
        }

        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        let mut physics = PhysicsPreset::KeynesianSfc.physics();
        physics.credit_demand_anchor = crate::physics::CreditDemandAnchor::On;
        physics.nominal_anchor = NominalAnchor::MonetaryAggregateRule;
        physics.money_growth_target = 0.0;
        engine.set_world_physics(physics).unwrap();
        for s in 0..NUM_SECTORS {
            let deposits = engine.state.ledger.firm_deposits[s];
            engine.state.ledger.transfer_deposits(Account::Firm(s), Account::HouseholdHighMpc, deposits);
        }
        let report = engine.step(PolicyPrimitives::default()).unwrap();
        let rationed = report.rationed_demand.as_deref().unwrap().parse::<i128>().unwrap();
        assert!(rationed > 0);
        assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
    }

    #[test]
    fn credit_target_gearing_changes_target_without_breaking_exact_ledger() {
        for gearing in [0.20, 0.30, 0.45] {
            let mut engine = SimulationEngine::new(42, AblationConfig::default());
            let mut physics = PhysicsPreset::KeynesianSfc.physics();
            physics.credit_demand_anchor = crate::physics::CreditDemandAnchor::On;
            physics.credit_target_gearing = gearing;
            engine.set_world_physics(physics).unwrap();
            for _ in 0..12 {
                let report = engine.step(PolicyPrimitives::default()).unwrap();
                assert_eq!(report.credit_target_gearing, Some(gearing));
                assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            }
        }
    }

    #[test]
    fn explicit_credit_anchor_off_preserves_legacy_schema_and_settled_trajectory() {
        use serde_json::Value;
        use std::collections::BTreeMap;

        fn flatten(value: &Value, prefix: &str, out: &mut BTreeMap<String, String>) {
            match value {
                Value::Object(map) => for (key, child) in map {
                    let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                    flatten(child, &path, out);
                },
                Value::Array(items) => for (index, child) in items.iter().enumerate() {
                    flatten(child, &format!("{prefix}[{index}]"), out);
                },
                Value::Null => { out.insert(prefix.to_owned(), "null".to_owned()); }
                Value::Bool(value) => { out.insert(prefix.to_owned(), value.to_string()); }
                Value::Number(value) => { out.insert(prefix.to_owned(), value.to_string()); }
                Value::String(value) => { out.insert(prefix.to_owned(), value.clone()); }
            }
        }
        fn escape_csv(value: &str) -> String {
            if value.contains([',', '"', '\r', '\n']) {
                format!("\"{}\"", value.replace('"', "\"\""))
            } else { value.to_owned() }
        }

        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        let mut physics = WorldPhysics::default();
        physics.credit_demand_anchor = crate::physics::CreditDemandAnchor::Off;
        engine.set_world_physics(physics).unwrap();

        let mut hash = 0xcbf29ce484222325_u64;
        for expected_tick in 1..=2_000_u64 {
            let report = engine.step(PolicyPrimitives::default()).unwrap();
            assert_eq!(report.tick, expected_tick);
            let residual = engine.state.ledger.net_financial_assets_raw().unwrap();
            assert_eq!(residual, 0_i128, "tick {expected_tick}");
            let mut fields = BTreeMap::new();
            let mut historical_report = serde_json::to_value(&report).unwrap();
            assert!(historical_report.as_object_mut().unwrap().remove("goods_shortage").is_some());
            flatten(&historical_report, "report", &mut fields);
            // These policy and candle diagnostics were added after the
            // historical 131-column schema was frozen.
            for key in [
                "report.effective_lending_rate",
                "report.labor_supply_elasticity_effective",
                "report.nominal_anchor_gap",
                "report.private_money_supply_m1",
                "report.treasury_tga",
                "report.net_gov_bond_issuance",
                "report.external_trade.real_exchange_rate",
                "report.external_trade.effective_import_share",
                "report.finance.stock_open",
                "report.finance.stock_high",
                "report.finance.stock_low",
            ] {
                fields.remove(key);
            }
            assert_eq!(fields.len(), 129, "old 131-column report schema at tick {expected_tick}");

            let mut row = format!("{},{residual}", report.tick);
            for value in fields.values() {
                row.push(',');
                row.push_str(&escape_csv(value));
            }
            for byte in row.as_bytes().iter().chain(std::iter::once(&b'\n')) {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        // Domestic inputs contribute their settled cost even with the credit
        // anchor disabled, and upstream availability, PPP-anchored flexible FX,
        // TGA surplus bond redemption, Armington import elasticity, Hansmann
        // governance costs, Bhaduri-Marglin after-tax capital-share investment,
        // Euler real-rate consumption substitution, and Pigouvian carbon excise
        // are unconditional defaults, so the old columns describe the updated equilibrium path.
        // Exact FNV-1a hashes of the 2,000-tick serialized f64 trajectory depend
        // on the platform C math library's last-bit rounding for powf/exp/ln
        // (MSVC UCRT on Windows vs glibc libm on Linux). Pin both bit-exact
        // hashes so regressions are caught on both CI targets without weakening
        // Windows regression coverage.
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        assert_eq!(hash, 9_751_347_384_011_025_968_u64);
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        assert_eq!(hash, 4_484_084_002_707_543_298_u64);
        #[cfg(not(any(
            all(target_os = "windows", target_arch = "x86_64"),
            all(target_os = "linux", target_arch = "x86_64"),
        )))]
        assert_ne!(hash, 0xcbf29ce484222325_u64);
    }

    #[test]
    fn pre_equity_save_uses_q_fallback_without_implicit_issuance() {
        let engine = SimulationEngine::new(42, AblationConfig::default());
        let mut saved = serde_json::to_value(&engine.state).unwrap();
        let ledger = saved.get_mut("ledger").unwrap().as_object_mut().unwrap();
        ledger.remove("hh_equity_holdings");
        ledger.remove("firm_equity_liab");
        let restored: WorldState = serde_json::from_value(saved).unwrap();
        let mut resumed = SimulationEngine::from_world_state(restored, AblationConfig::default());
        assert_eq!(resumed.state.ledger.firm_equity_liab.iter().map(|v| v.raw()).sum::<i128>(), 0);
        let report = resumed.step(PolicyPrimitives::default()).unwrap();
        assert!(report.tobin_q_legacy_fallback);
        assert_eq!(resumed.state.ledger.firm_equity_liab.iter().map(|v| v.raw()).sum::<i128>(), 0);
        assert_eq!(resumed.state.ledger.net_financial_assets_raw().unwrap(), 0);
    }

    #[test]
    fn five_hundred_ticks_preserve_ledgers_and_active_macro_metrics_for_all_presets() {
        for preset in PhysicsPreset::ALL {
            let mut engine = SimulationEngine::new(42, AblationConfig::default());
            engine.set_world_physics(preset.physics()).unwrap();
            let mut peak = 0.0_f64;
            let mut real_gdp_series = Vec::with_capacity(500);
            let mut last_report = None;
            for _ in 0..500 {
                let report = engine.step(PolicyPrimitives::default()).unwrap();
                engine.state.ledger.assert_exact_conservation().unwrap();
                assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
                assert!(report.real_gdp.is_finite() && report.nominal_gdp.is_finite());
                assert!(report.melt.is_finite() && report.capacity_utilization.is_finite());
                assert!(report.gross_investment_rate.is_finite());
                assert!(report.finance.mean_tobin_q.is_finite() && report.finance.mean_efp.is_finite());
                assert!(!report.tobin_q_legacy_fallback);
                assert_eq!(report.listed_equity_float_share, LISTED_EQUITY_FLOAT_SHARE);
                assert!((report.finance.mean_tobin_q
                    - report.market_equity_real / report.replacement_capital_real).abs() < 1e-10);
                assert!(report.bank_car.is_finite() && report.bank_tier1_leverage_ratio.is_finite());
                if report.real_gdp > peak {
                    peak = report.real_gdp;
                }
                real_gdp_series.push(report.real_gdp);
                last_report = Some(report);
            }
            let peak_index = real_gdp_series.iter().position(|gdp| *gdp == peak).unwrap();
            let trough_after_peak = real_gdp_series[peak_index + 1..].iter()
                .copied().reduce(f64::min).unwrap_or(peak);
            let last_report = last_report.unwrap();
            eprintln!("500 ticks {preset:?}: real GDP {:.4}, K {:.4}, cap-u {:.4}, i/K {:.5}, q {:.4}, efp {:.4}, CAR {:.4}, leverage {:.4}, postpeak-trough {:.4}",
                last_report.real_gdp,
                engine.state.ledger.firm_capital_stock.iter().sum::<f64>(),
                engine.state.outputs.iter().sum::<f64>() / engine.state.ledger.firm_capital_stock.iter().sum::<f64>(),
                engine.state.investment_rate.iter().sum::<f64>() / NUM_SECTORS as f64,
                engine.state.finance.sector_tobin_q.iter().sum::<f64>() / NUM_SECTORS as f64,
                engine.state.finance.sector_efp.iter().sum::<f64>() / NUM_SECTORS as f64,
                engine.state.ledger.bank_car(), engine.state.ledger.bank_leverage_ratio(), trough_after_peak);
        }
    }

    #[test]
    fn high_gain_investment_generates_an_unforced_endogenous_boom_and_bust() {
        let mut ablation = AblationConfig::default();
        // Isolate the cycle from cohort aging; the production and finance
        // mechanisms remain enabled and no exogenous shock is scheduled.
        ablation.enable_demographics = false;
        let mut engine = SimulationEngine::new(42, ablation);
        let mut physics = WorldPhysics::legacy();
        physics.normal_capacity_utilization = 0.82;
        physics.investment_utilization_sensitivity = 0.20;
        physics.investment_profit_sensitivity = 0.10;
        physics.investment_q_sensitivity = 0.20;
        physics.investment_adjustment_speed = 0.35;
        // This test guards the pure investment-valuation cycle, so it pins the
        // pre-default credit closure; the anchor's effect on the same scenario
        // is covered separately.
        physics.credit_demand_anchor = crate::physics::CreditDemandAnchor::Off;
        engine.set_world_physics(physics).unwrap();
        // A high but fully endogenous market valuation is the cycle's initial
        // condition. No exogenous shock is scheduled; q and profits then evolve
        // through investment, excess capacity, prices, and balance sheets.
        engine.state.finance.stock_index = 180.0;
        engine.state.finance.prev_stock_index = 180.0;
        engine.state.finance.fundamental_value = 100.0;
        engine.state.ledger.revalue_equity(100.0, 180.0);
        let mut series = Vec::with_capacity(2_000);
        for _ in 0..2_000 {
            let report = engine.step(PolicyPrimitives::default()).unwrap();
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(report.active_shock, ExogenousShock::None);
            let total_capital: f64 = engine.state.ledger.firm_capital_stock.iter().sum();
            series.push((report.real_gdp, report.capacity_utilization, report.gross_investment_rate,
                report.finance.mean_tobin_q, report.finance.mean_efp,
                report.bank_tier1_leverage_ratio, total_capital));
        }
        // Inspect the opening 10-year endogenous investment-valuation cycle
        // before long-run TFP accumulation lifts trend output above the cycle peak.
        let cycle = &series[..120];
        let (peak_index, peak_row) = cycle.iter().copied().enumerate()
            .max_by(|a, b| a.1.0.total_cmp(&b.1.0)).unwrap();
        let (trough_offset, trough_row) = cycle[peak_index + 1..].iter().copied().enumerate()
            .min_by(|a, b| a.1.0.total_cmp(&b.1.0)).unwrap();
        let peak_capital = cycle.iter().map(|row| row.6).fold(0.0_f64, f64::max);
        let trough_capital = cycle[peak_index..].iter().map(|row| row.6).fold(f64::INFINITY, f64::min);
        let min_invest = cycle.iter().map(|row| row.2).fold(f64::INFINITY, f64::min);
        let post_peak_max_efp = cycle[peak_index + 1..].iter().map(|row| row.4).fold(0.0_f64, f64::max);
        let initial = cycle[0];
        eprintln!("unforced high-gain regime: initial GDP {:.4} u={:.3} I/K={:.4} q={:.3} EFP={:.3}; peak tick {} GDP {:.4} u={:.3} I/K={:.4} q={:.3} EFP={:.3}; trough tick {} GDP {:.4} u={:.3} I/K={:.4} q={:.3} EFP={:.3} leverage={:.4} K_peak={:.2} K_trough={:.2}",
            initial.0, initial.1, initial.2, initial.3, initial.4,
            peak_index + 1, peak_row.0, peak_row.1, peak_row.2, peak_row.3, peak_row.4,
            peak_index + 2 + trough_offset, trough_row.0, trough_row.1, trough_row.2, trough_row.3, trough_row.4, trough_row.5, peak_capital, trough_capital);
        assert!(peak_row.0 > initial.0 * 1.02);
        assert!(trough_row.0 < peak_row.0 * 0.96);
        assert!(trough_capital < peak_capital * 0.85);
        assert!(min_invest < 0.0);
        assert!(trough_row.2 < peak_row.2 && trough_row.3 < peak_row.3);
        assert!(post_peak_max_efp > peak_row.4 * 1.5);
    }

    #[test]
    fn presets_change_configuration_without_advancing_or_rewriting_the_world() {
        let ablation = AblationConfig::default();
        for preset in PhysicsPreset::ALL {
            let mut engine = SimulationEngine::new(42, ablation);
            let mut expected = serde_json::to_value(&engine.state).unwrap();
            let physics = preset.physics();
            expected["world_physics"] = serde_json::to_value(&physics).unwrap();
            engine.set_world_physics(physics).unwrap();
            assert_eq!(serde_json::to_value(&engine.state).unwrap(), expected);
            for tick in 1..=240 {
                let report = engine.step(PolicyPrimitives::default()).unwrap();
                assert!(engine.state.prices.iter().all(|x| x.is_finite()));
                assert!(
                    report.real_gdp.is_finite() && report.real_gdp > 0.0,
                    "{} at {:?} tick {}",
                    report.real_gdp,
                    preset,
                    report.tick
                );
                engine.state.ledger.assert_exact_conservation().unwrap();
                assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
                if tick == 240 {
                    eprintln!(
                        "{preset:?} tick 240: real GDP={:.6}, CPI={:.6}, exact net raw=0",
                        report.real_gdp, report.cpi
                    );
                }
            }
        }
    }

    #[test]
    fn exact_i128_sfc_conservation_over_240_ticks() {
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        let p = PolicyPrimitives::default();
        for _ in 0..240 {
            let rep = engine
                .step(p.clone())
                .expect("Exact i128 SFC invariant must hold every tick");
            assert!(
                rep.real_gdp.is_finite() && rep.real_gdp > 40.0,
                "tick {}: real GDP {}, nominal GDP {}, output {}, CPI {}, unemployment {}, premium {}",
                rep.tick,
                rep.real_gdp,
                rep.nominal_gdp,
                rep.gross_output,
                rep.cpi,
                rep.unemployment_rate,
                rep.finance.mean_efp
            );
            assert_eq!(
                rep.nominal_gdp,
                rep.gross_output - rep.intermediate_consumption
            );
            assert!(rep.intermediate_consumption > 0.0 && rep.cpi.is_finite() && rep.cpi > 0.0);
            assert_eq!(
                engine.state.ledger.net_financial_assets_raw().unwrap(),
                0_i128
            );
        }
    }

    #[test]
    fn long_baseline_uses_endogenous_investment_and_bounded_macro_diagnostics() {
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        engine.set_debug_log_capacity(16);
        let initial_capital: f64 = engine.state.ledger.firm_capital_stock.iter().sum();
        let mut initial_real_gdp = 0.0;
        let mut final_report = None;
        for tick in 1..=1_226 {
            let report = engine.step(PolicyPrimitives::default()).unwrap();
            engine.state.ledger.assert_exact_conservation().unwrap();
            assert!(report.real_gdp.is_finite() && report.melt.is_finite());
            if tick == 1 {
                initial_real_gdp = report.real_gdp;
            }
            final_report = Some(report);
        }
        let report = final_report.unwrap();
        let final_capital: f64 = engine.state.ledger.firm_capital_stock.iter().sum();
        assert!(report.real_gdp.is_finite() && initial_real_gdp.is_finite());
        assert!((report.demographics.total_population - 200.0).abs() < 0.2);
        assert!(final_capital < 3.0 * initial_capital);
        assert_eq!(engine.debug_log().len(), 16);
        assert_eq!(engine.debug_log()[0].tick, 1_211);
        assert!(engine.debug_log().iter().all(|row| row.net_financial_assets_raw == "0"));
        assert!(report.bank_car.is_finite());
        assert!(report.car_rwa > 0.0 && report.car_numerator.is_finite());
        let labor = engine.state.tech.vertically_integrated_labor_values();
        for s in 0..NUM_SECTORS {
            assert!((report.sector_labor_values[s] - report.melt * labor[s]).abs() < 1e-9);
        }
    }

    #[test]
    fn high_carbon_and_depleted_resources_still_contract_real_output() {
        let policy = PolicyPrimitives::default();
        let control = SimulationEngine::new(42, AblationConfig::default());
        let mut damaged = control.fork();
        damaged.state.ecology.carbon_stock = 1_500.0;
        damaged.state.ecology.temperature_anomaly_c = 5.0;
        damaged.state.ecology.fossil_reserves = 1_200.0;
        let baseline = control.fork().step(policy.clone()).unwrap();
        let damaged_report = damaged.step(policy).unwrap();
        damaged.state.ledger.assert_exact_conservation().unwrap();
        assert!(damaged_report.ecology.climate_damage_mult < 0.80);
        assert!(damaged_report.ecology.fossil_reserve_ratio <= 0.10);
        assert!(damaged_report.real_gdp < baseline.real_gdp);
    }

    #[test]
    fn equity_returns_change_deposit_funded_household_demand() {
        let mut positive = SimulationEngine::new(42, AblationConfig::default());
        let mut negative = positive.fork();
        positive.state.finance.prev_stock_index = 100.0;
        positive.state.finance.stock_index = 110.0;
        negative.state.finance.prev_stock_index = 100.0;
        negative.state.finance.stock_index = 90.0;
        positive.step(PolicyPrimitives::default()).unwrap();
        negative.step(PolicyPrimitives::default()).unwrap();
        let positive_demand: f64 = positive.state.demand.iter().sum();
        let negative_demand: f64 = negative.state.demand.iter().sum();
        assert!(positive_demand > negative_demand);
        assert_eq!(positive.state.ledger.net_financial_assets_raw().unwrap(), 0);
        assert_eq!(negative.state.ledger.net_financial_assets_raw().unwrap(), 0);
    }

    #[test]
    fn exogenous_shocks_and_forward_guidance_affect_credibility_and_conservation() {
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        let p = PolicyPrimitives::default();
        engine.step(p.clone()).unwrap();
        engine.issue_forward_guidance(0.0);
        engine.trigger_shock(ExogenousShock::EnergyEmbargo, 6);
        let mut min_bottleneck = 1.0_f64;
        for _ in 0..8 {
            let rep = engine
                .step(p.clone())
                .expect("Exact i128 SFC must hold during embargo shock");
            min_bottleneck = min_bottleneck.min(rep.supply_chain_bottleneck);
        }
        assert!(min_bottleneck < 1.0);

        for shock in [
            ExogenousShock::GlobalRecession,
            ExogenousShock::GlobalSupplyChainShock,
        ] {
            let mut intl = SimulationEngine::new(42, AblationConfig::default());
            intl.trigger_shock(shock, 4);
            for _ in 0..5 {
                let rep = intl
                    .step(p.clone())
                    .expect("Exact i128 SFC must hold during international shocks");
                assert!(rep.real_gdp.is_finite() && rep.real_gdp > 0.0);
            }
        }
    }

    #[test]
    fn finance_shocks_transmit_from_value_added_and_surplus_to_equity_prices() {
        let policy = PolicyPrimitives::default();
        let open_policy = PolicyPrimitives {
            stock_market_openness: 1.0,
            ..policy.clone()
        };
        let mut opening = SimulationEngine::new(42, AblationConfig::default());
        for _ in 0..60 {
            opening.step(policy.clone()).unwrap();
        }
        let benchmark_gdp =
            benchmark_value_added(&opening.state.tech, &opening.state.reference_outputs);
        let mut scenarios = Vec::new();
        for (label, shock, policy) in [
            ("calm", ExogenousShock::None, &policy),
            ("panic", ExogenousShock::FinancialPanic, &policy),
            ("recession", ExogenousShock::GlobalRecession, &policy),
            ("open calm", ExogenousShock::None, &open_policy),
            ("open panic", ExogenousShock::FinancialPanic, &open_policy),
        ] {
            let mut engine = opening.fork();
            engine.trigger_shock(shock, 12);
            let mut reports = Vec::new();
            let mut returns = Vec::new();
            for month in 1..=12 {
                let old_stock = engine.state.finance.stock_index;
                let old_fundamental = engine.state.finance.fundamental_value;
                let old_capital: f64 = engine.state.ledger.firm_capital_stock.iter().sum();
                let report = engine.step(policy.clone()).unwrap();
                let capital: f64 = engine.state.ledger.firm_capital_stock.iter().sum();
                let surplus = report.marxian.wage_share
                    * report.nominal_gdp
                    * report.marxian.surplus_value_rate;
                let expected_fundamental = 0.94 * old_fundamental
                    + 0.06
                        * (100.0 * (report.real_gdp / benchmark_gdp).clamp(0.2, 8.0)
                            + (surplus / report.cpi.max(0.1) / 100.0).clamp(-15.0, 30.0));
                assert!((report.finance.fundamental_value - expected_fundamental).abs() < 1e-9);
                assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
                returns.push(report.finance.stock_index / old_stock - 1.0);
                if [1, 2, 6, 12].contains(&month) {
                    eprintln!(
                        "{label} m{month}: real={:.6} nom={:.6} surplus={:.6} fundamental={:.6} stock={:.6} chartist={:.6} efp={:.6} ponzi={:.6} stress={:.6} loans={:.6} capital={:.6} delta_k={:.6}",
                        report.real_gdp,
                        report.nominal_gdp,
                        surplus,
                        report.finance.fundamental_value,
                        report.finance.stock_index,
                        report.finance.chartist_share,
                        report.finance.mean_efp,
                        report.finance.minsky_ponzi_share,
                        report.finance.financial_stress_index,
                        engine.state.ledger.total_loans().to_f64(),
                        capital,
                        capital - old_capital
                    );
                }
                reports.push((report, surplus, capital - old_capital));
            }
            let mean_return = returns.iter().sum::<f64>() / returns.len() as f64;
            let volatility = (returns.iter().map(|r| (r - mean_return).powi(2)).sum::<f64>()
                / returns.len() as f64)
                .sqrt();
            eprintln!("{label}: monthly return volatility={volatility:.6}");
            scenarios.push((reports, volatility));
        }
        let [(calm, calm_vol), (panic, panic_vol), (recession, recession_vol), (_, open_calm_vol), (open_panic, open_panic_vol)] =
            scenarios.as_slice()
        else {
            unreachable!("exactly five finance scenarios");
        };
        for shocked in [panic, recession] {
            assert!(shocked[0].0.real_gdp < calm[0].0.real_gdp);
            assert!(shocked[0].0.nominal_gdp < calm[0].0.nominal_gdp);
            assert!(shocked[0].1 < calm[0].1);
            assert!(shocked[0].0.finance.fundamental_value < calm[0].0.finance.fundamental_value);
            assert!(shocked[0].0.finance.stock_index < calm[0].0.finance.stock_index);
            assert_eq!(shocked[0].0.finance.chartist_share, calm[0].0.finance.chartist_share);
            assert!(shocked[1].0.finance.chartist_share < calm[1].0.finance.chartist_share);
            assert!(shocked[11].0.finance.chartist_share < calm[11].0.finance.chartist_share);
            assert!(shocked[1].2 < calm[1].2);
            assert!(shocked[0].0.finance.mean_efp > calm[0].0.finance.mean_efp);
            assert!(shocked[0].0.finance.financial_stress_index > calm[0].0.finance.financial_stress_index);
        }
        assert!((calm[11].0.finance.chartist_share - 0.4968).abs() < 0.005);
        assert!(panic[5].2 < calm[5].2 && panic[11].2 < 0.0);
        assert!(panic_vol > recession_vol && recession_vol > calm_vol);
        assert!(open_panic_vol > panic_vol && open_panic_vol > open_calm_vol);
        let equity_discount = |report: &TickReport| {
            1.0 - report.finance.stock_index / report.finance.fundamental_value
        };
        assert!(equity_discount(&open_panic[5].0) > equity_discount(&panic[5].0));
    }

    #[test]
    fn wage_credit_contracts_under_financial_stress() {
        let policy = PolicyPrimitives::default();
        let mut opening = SimulationEngine::new(42, AblationConfig::default());
        for _ in 0..60 {
            opening.step(policy.clone()).unwrap();
        }
        let mut credit_deltas = Vec::new();
        for (shock, elevated_fragility) in [
            (ExogenousShock::None, false),
            (ExogenousShock::GlobalRecession, false),
            (ExogenousShock::FinancialPanic, false),
            (ExogenousShock::FinancialPanic, true),
        ] {
            let mut engine = opening.fork();
            if elevated_fragility {
                engine.state.finance.minsky_ponzi_share = 0.72;
            }
            engine.trigger_shock(shock, 6);
            let finance = engine.step(policy.clone()).unwrap().finance;
            for s in 0..NUM_SECTORS {
                let deposits = engine.state.ledger.firm_deposits[s].max_zero();
                engine.state.ledger.transfer_deposits(Account::Firm(s), Account::Government, deposits);
            }
            let old_loans = engine.state.ledger.total_loans().to_f64();
            let previous_boost = engine.state.finance.sector_invest_boost;
            engine.step(policy.clone()).unwrap();
            let credit = engine.state.ledger.total_loans().to_f64() - old_loans;
            let min_invest_boost = previous_boost.into_iter().reduce(f64::min).unwrap();
            assert!(previous_boost.iter().all(|boost| (-0.006..=0.008).contains(boost)));
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
            eprintln!("{shock:?} elevated_fragility={elevated_fragility}: net credit={credit:.6} efp={:.6} ponzi={:.6} stress={:.6} min investment boost={min_invest_boost:.6}",
                finance.mean_efp, finance.minsky_ponzi_share, finance.financial_stress_index);
            credit_deltas.push((credit, finance, min_invest_boost));
        }
        let [(calm, calm_finance, _), (recession, _, _), (panic, panic_finance, _), (fragile, fragile_finance, fragile_boost)] =
            credit_deltas.as_slice()
        else {
            unreachable!("exactly four credit scenarios");
        };
        assert!(fragile > &0.0 && fragile < panic && panic < recession && recession < calm);
        assert!(fragile_finance.minsky_ponzi_share > 0.60);
        assert!(fragile_finance.mean_efp > panic_finance.mean_efp);
        assert!(fragile_finance.financial_stress_index > panic_finance.financial_stress_index);
        assert!(panic_finance.financial_stress_index > calm_finance.financial_stress_index);
        assert_eq!(*fragile_boost, -0.006);
    }

    #[test]
    fn meso_replay_feeds_macro_capacity_and_finance_when_enabled() {
        let policy = PolicyPrimitives::default();
        let mut off = SimulationEngine::new(42, AblationConfig::default());
        let mut on = off.fork();
        on.set_meso_feedback(Some(MesoFeedbackConfig::default())).unwrap();
        off.trigger_shock(ExogenousShock::FinancialPanic, 6);
        on.trigger_shock(ExogenousShock::FinancialPanic, 6);
        let off_report = off.step(policy.clone()).unwrap();
        let on_report = on.step(policy.clone()).unwrap();
        assert_eq!(off_report.meso_capacity_multiplier, 1.0);
        assert_eq!(off_report.meso_efp_spread, 0.0);
        assert_eq!(on_report.meso_stress.measured_tick, 1);
        assert!(on_report.meso_capacity_multiplier < 1.0);
        assert!(on_report.meso_efp_spread > 0.0);
        assert!(on_report.supply_chain_bottleneck < off_report.supply_chain_bottleneck);
        assert!(on_report.finance.mean_efp > off_report.finance.mean_efp);
        eprintln!(
            "meso tick 1: capacity {:.6}, spread {:.6}, bottleneck {:.6} vs {:.6}, EFP {:.6} vs {:.6}",
            on_report.meso_capacity_multiplier,
            on_report.meso_efp_spread,
            on_report.supply_chain_bottleneck,
            off_report.supply_chain_bottleneck,
            on_report.finance.mean_efp,
            off_report.finance.mean_efp
        );
        for measured_tick in [1, 1, 4] {
            let report = on.step(policy.clone()).unwrap();
            assert_eq!(report.meso_stress.measured_tick, measured_tick);
            assert_eq!(on.state.ledger.net_financial_assets_raw().unwrap(), 0);
        }
    }

    #[test]
    fn employment_cycle_single_channel_diagnostics() {
        use std::fs::{self, File};
        use std::io::{BufWriter, Write};
        use std::path::Path;

        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let out_dir = root.join("target/employment-cycle-2026-12-05/after");
        fs::create_dir_all(&out_dir).unwrap();

        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        serde_json::to_writer_pretty(
            File::create(out_dir.join("candidate_config.json")).unwrap(),
            &serde_json::json!({
                "suite": suite.id,
                "physics": suite.physics,
                "policy": suite.policy,
            }),
        )
        .unwrap();

        let prewarm_fresh = |seed: u64| -> SimulationEngine {
            let mut engine = SimulationEngine::new(seed, AblationConfig::default());
            suite.apply_physics(&mut engine).unwrap();
            for _ in 0..1440 {
                suite.step(&mut engine).unwrap();
                assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0);
            }
            engine
        };

        let load_frozen_opening = |seed: u64| -> SimulationEngine {
            let path = root.join(format!("target/issue2-research/opening/opening-{seed}.json"));
            let Some(mut state) = File::open(path)
                .ok()
                .and_then(|file| serde_json::from_reader::<_, WorldState>(file).ok())
            else {
                return prewarm_fresh(seed);
            };
            let matching = state
                .world_physics
                .labor_market_matching
                .as_mut()
                .unwrap();
            matching.job_adjustment = suite.physics.labor_market_matching.unwrap().job_adjustment;
            SimulationEngine::from_world_state(state, AblationConfig::default())
        };

        let mut baseline_csv =
            BufWriter::new(File::create(out_dir.join("baseline_sectors.csv")).unwrap());
        writeln!(
            baseline_csv,
            "source,seed,sector,demand,inventories,outputs,market_target,demand_vs_output_ratio,upstream_readiness,firm_deposits_raw,wage_bill_raw,payroll_revolver_raw,credit_offer_raw,thin_cash_raw,typical_cash_raw,liquid_cash_raw,thin_jobs,typical_jobs,liquid_jobs,unemployment_rate"
        )
        .unwrap();

        let write_baseline_rows = |csv: &mut BufWriter<File>,
                                   source: &str,
                                   seed: u64,
                                   opening: &SimulationEngine| {
            let mut eng = opening.fork();
            let pre_demand = eng.state.demand;
            let pre_inv = eng.state.inventories;
            let pre_out = eng.state.outputs;
            let inv_lag = eng.state.world_physics.inventory_lag;
            let report = suite.step(&mut eng).unwrap();
            assert_eq!(eng.state.ledger.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(eng.state.ledger.tick_flow_imbalance.raw(), 0);
            let sectors = report
                .labor_market_flows
                .unwrap()
                .firm_employment
                .unwrap()
                .sectors
                .unwrap();
            for s in 0..NUM_SECTORS {
                let sec = sectors[s];
                let market_target = pre_demand[s] + inv_lag * (0.60 * pre_demand[s] - pre_inv[s]);
                let ratio = market_target / pre_out[s].max(1e-9);
                let wage_bill_raw: i128 = sec.employers.iter().map(|e| e.payroll.raw()).sum();
                let credit_offer_raw: i128 = sec
                    .employers
                    .iter()
                    .map(|e| e.allocated_credit_offer.raw())
                    .sum();
                writeln!(
                    csv,
                    "{source},{seed},{s},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{},{},{},{},{},{},{},{:.6},{:.6},{:.6},{:.9}",
                    eng.state.demand[s],
                    eng.state.inventories[s],
                    eng.state.outputs[s],
                    market_target,
                    ratio,
                    sec.upstream_readiness,
                    eng.state.ledger.firm_deposits[s].raw(),
                    wage_bill_raw,
                    eng.state.ledger.payroll_revolver_balance(s).raw(),
                    credit_offer_raw,
                    sec.employers[0].closing_cash.raw(),
                    sec.employers[1].closing_cash.raw(),
                    sec.employers[2].closing_cash.raw(),
                    sec.employers[0].labor.jobs,
                    sec.employers[1].labor.jobs,
                    sec.employers[2].labor.jobs,
                    report.unemployment_rate,
                )
                .unwrap();
            }
        };

        let seeds = [11_u64, 37, 42];
        let mut openings = Vec::with_capacity(seeds.len());
        for seed in seeds {
            let opening = load_frozen_opening(seed);
            write_baseline_rows(&mut baseline_csv, "frozen_opening", seed, &opening);
            openings.push((seed, opening));
        }
        let fresh_42 = prewarm_fresh(42);
        write_baseline_rows(&mut baseline_csv, "fresh_candidate", 42, &fresh_42);
        baseline_csv.flush().unwrap();

        let assert_conservation = |engine: &SimulationEngine,
                                   report: &TickReport,
                                   cal: &CalibrationFlows| {
            let nfa = engine.state.ledger.net_financial_assets_raw().unwrap();
            let flow = engine.state.ledger.tick_flow_imbalance.raw();
            assert_eq!((nfa, flow), (0, 0));
            let l = report.labor_market_flows.as_ref().unwrap();
            let firms = l.firm_employment.as_ref().unwrap();
            assert!(
                (l.opening_jobs - l.separations - l.demand_layoffs + l.hires()
                    - l.financing_job_losses
                    - l.closing_paid_jobs)
                    .abs()
                    < 1e-8
            );
            assert!(
                (firms.opening_vacancies + firms.new_postings
                    - l.matches
                    - l.vacancy_cancellations
                    - l.closing_vacancies)
                    .abs()
                    < 1e-8
            );
            assert!((firms.paid_hours - cal.firm_employed_labor).abs() < 1e-8);
            let sectors = firms.sectors.as_ref().unwrap();
            for (s, sec) in sectors.iter().enumerate() {
                let mut cash_sum = 0_i128;
                for f in sec.employers {
                    let j = f.labor;
                    cash_sum += f.closing_cash.raw();
                    assert_eq!(
                        f.closing_cash.raw(),
                        f.opening_cash.raw() + f.allocated_payroll_draw.raw()
                            - f.payroll.raw()
                            + f.allocated_receipts.raw()
                            - f.allocated_purchases.raw()
                            + f.other_allocated_cash_change.raw()
                    );
                    assert!(
                        (j.opening_jobs - j.separations - j.layoffs + j.hires - j.jobs).abs()
                            < 1e-8
                    );
                    assert!(
                        (j.opening_vacancies + j.new_postings
                            - j.vacancy_cancellations
                            - (j.hires - j.recalled)
                            - j.closing_vacancies)
                            .abs()
                            < 1e-8
                    );
                }
                assert_eq!(cash_sum, engine.state.ledger.firm_deposits[s].raw());
            }
        };

        #[derive(Default)]
        struct ChannelSummary {
            layoffs_m1_6: f64,
            recalls_m7_18: f64,
            group0_layoffs_m1: f64,
        }

        let run_order_or_rawmat_csv = |csv: &mut BufWriter<File>,
                                       seed: u64,
                                       scenario: &str,
                                       mut engine: SimulationEngine,
                                       track_sector: usize,
                                       mut before_step: Box<dyn FnMut(usize, &mut SimulationEngine)>|
         -> ChannelSummary {
            let mut summary = ChannelSummary::default();
            for month in 1..=18 {
                before_step(month, &mut engine);
                let (report, cal) = engine
                    .step_with_calibration_flows(suite.policy.clone())
                    .unwrap();
                assert_conservation(&engine, &report, &cal);
                let nfa = engine.state.ledger.net_financial_assets_raw().unwrap();
                let tick_flow = engine.state.ledger.tick_flow_imbalance.raw();
                let l = report.labor_market_flows.unwrap();
                let firms = l.firm_employment.unwrap();
                let sec = firms.sectors.unwrap()[track_sector];
                if month == 1 {
                    summary.group0_layoffs_m1 = sec.employers[0].labor.layoffs;
                }
                if month <= 6 {
                    summary.layoffs_m1_6 += sec.employers.iter().map(|e| e.labor.layoffs).sum::<f64>();
                } else {
                    summary.recalls_m7_18 += sec.employers.iter().map(|e| e.labor.recalled).sum::<f64>();
                }
                let thrift_drag_active = usize::from(report.unemployment_rate > 0.065);
                let hh_high = engine.state.ledger.hh_high_mpc_deposits.raw();
                for (class, f) in ["thin", "typical", "liquid"].into_iter().zip(sec.employers) {
                    let j = f.labor;
                    let market_hires = j.hires - j.recalled;
                    writeln!(
                        csv,
                        "{seed},{scenario},{month},{track_sector},{class},{:.6},{:.6},{:.6},{},{},{},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.9},{thrift_drag_active},{hh_high},{nfa},{tick_flow}",
                        sec.orders,
                        sec.delivered_units,
                        sec.upstream_readiness,
                        f.opening_cash.raw(),
                        f.payroll.raw(),
                        f.closing_cash.raw(),
                        f.allocated_credit_offer.raw(),
                        f.allocated_payroll_draw.raw(),
                        j.opening_jobs,
                        j.hours,
                        j.jobs,
                        j.separations,
                        j.layoffs,
                        j.financing_losses,
                        j.exits,
                        j.entries,
                        j.restored_retained_hours,
                        j.recalled,
                        market_hires,
                        j.new_postings,
                        j.vacancy_cancellations,
                        j.closing_vacancies,
                        f.opening_recall_pool,
                        f.closing_recall_pool,
                        firms.vacancy_fill_rate,
                        firms.reemployment_rate,
                        l.closing_paid_jobs,
                        firms.paid_hours,
                        report.real_gdp,
                        report.unemployment_rate,
                    )
                    .unwrap();
                }
            }
            summary
        };

        let header_std = "seed,scenario,month,sector,employer,orders,delivered_units,upstream_readiness,opening_cash_raw,payroll_raw,closing_cash_raw,credit_offer_raw,payroll_draw_raw,opening_jobs,paid_hours,closing_jobs,separations,layoffs,financing_losses,exits,entries,restored_retained_hours,recalled,market_hires,new_postings,vacancy_cancellations,closing_vacancies,opening_recall_pool,closing_recall_pool,vacancy_fill_rate,reemployment_rate,agg_jobs,agg_paid_hours,agg_real_gdp,unemployment_rate,thrift_drag_active,hh_high_deposits_raw,nfa_raw,tick_flow_raw";

        // Step 1 & 2: Single-sector orders channel
        let mut exp1_csv = BufWriter::new(File::create(out_dir.join("exp1_orders.csv")).unwrap());
        writeln!(exp1_csv, "{header_std}").unwrap();
        for (seed, opening) in &openings {
            let d6 = opening.state.demand[6];
            let d4 = opening.state.demand[4];
            run_order_or_rawmat_csv(
                &mut exp1_csv,
                *seed,
                "control",
                opening.fork(),
                6,
                Box::new(|_, _| {}),
            );
            let short_1m = run_order_or_rawmat_csv(
                &mut exp1_csv,
                *seed,
                "s6_short_1m",
                opening.fork(),
                6,
                Box::new(move |m, eng| {
                    if m == 1 {
                        eng.state.demand[6] = 0.70 * d6;
                    }
                }),
            );
            run_order_or_rawmat_csv(
                &mut exp1_csv,
                *seed,
                "s6_short_2m",
                opening.fork(),
                6,
                Box::new(move |m, eng| {
                    if m <= 2 {
                        eng.state.demand[6] = 0.70 * d6;
                    }
                }),
            );
            let persist_6m = run_order_or_rawmat_csv(
                &mut exp1_csv,
                *seed,
                "s6_persist_6m",
                opening.fork(),
                6,
                Box::new(move |m, eng| {
                    if m <= 6 {
                        eng.state.demand[6] = 0.70 * d6;
                    }
                }),
            );
            assert!(
                persist_6m.layoffs_m1_6 > 0.0,
                "seed {seed}: persistent order drop should destroy jobs in sector 6"
            );
            assert!(
                persist_6m.layoffs_m1_6 > short_1m.layoffs_m1_6,
                "seed {seed}: persistent order drop should destroy more jobs than 1-month dip"
            );
            assert!(
                persist_6m.recalls_m7_18 > 0.0,
                "seed {seed}: recovery after persistent order drop should recall workers in sector 6"
            );
            run_order_or_rawmat_csv(
                &mut exp1_csv,
                *seed,
                "s4_persist_6m",
                opening.fork(),
                4,
                Box::new(move |m, eng| {
                    if m <= 6 {
                        eng.state.demand[4] = 0.70 * d4;
                    }
                }),
            );
        }
        exp1_csv.flush().unwrap();

        // Strict cash-only paired counterfactuals on Sector 6
        let mut pair_csv = BufWriter::new(File::create(out_dir.join("exp1_cash_pair.csv")).unwrap());
        writeln!(pair_csv, "{header_std}").unwrap();
        let mut pair_b_openings = Vec::new();
        for (seed, opening) in &openings {
            let (orig_cash, orig_jobs) = opening
                .state
                .firm_employment
                .as_ref()
                .unwrap()
                .group_cash_and_jobs_for_test(6);
            assert!((orig_jobs[0] - orig_jobs[2]).abs() < 1e-9);
            let wage_bill_g0 = orig_jobs[0] * opening.state.nominal_wage;
            let total_02 = orig_cash[0] + orig_cash[2];
            let tight = Money::from_f64(0.35 * wage_bill_g0).min(total_02);
            let high = total_02 - tight;
            assert_eq!(
                high + orig_cash[1] + tight,
                opening.state.ledger.firm_deposits[6]
            );

            let mut pair_a = opening.fork();
            pair_a
                .state
                .firm_employment
                .as_mut()
                .unwrap()
                .set_group_cash_for_test(6, [high, orig_cash[1], tight]);
            let mut pair_b = opening.fork();
            pair_b
                .state
                .firm_employment
                .as_mut()
                .unwrap()
                .set_group_cash_for_test(6, [tight, orig_cash[1], high]);
            pair_b_openings.push((*seed, pair_b.fork()));

            let d6 = opening.state.demand[6];
            let mut pair_a_55 = ChannelSummary::default();
            let mut pair_b_55 = ChannelSummary::default();
            for (tag, base) in [("pairA", &pair_a), ("pairB", &pair_b)] {
                run_order_or_rawmat_csv(
                    &mut pair_csv,
                    *seed,
                    &format!("{tag}_short_1m_70"),
                    base.fork(),
                    6,
                    Box::new(move |m, eng| {
                        if m == 1 {
                            eng.state.demand[6] = 0.70 * d6;
                        }
                    }),
                );
                run_order_or_rawmat_csv(
                    &mut pair_csv,
                    *seed,
                    &format!("{tag}_persist_6m_70"),
                    base.fork(),
                    6,
                    Box::new(move |m, eng| {
                        if m <= 6 {
                            eng.state.demand[6] = 0.70 * d6;
                        }
                    }),
                );
                let s55 = run_order_or_rawmat_csv(
                    &mut pair_csv,
                    *seed,
                    &format!("{tag}_persist_6m_55"),
                    base.fork(),
                    6,
                    Box::new(move |m, eng| {
                        if m <= 6 {
                            eng.state.demand[6] = 0.55 * d6;
                        }
                    }),
                );
                if tag == "pairA" {
                    pair_a_55 = s55;
                } else {
                    pair_b_55 = s55;
                }
            }
            assert!(
                pair_b_55.group0_layoffs_m1 > pair_a_55.group0_layoffs_m1,
                "seed {seed}: cash-tight group0 in pairB should cut jobs immediately while cash-rich group0 in pairA bridges month 1"
            );
        }
        pair_csv.flush().unwrap();

        // Step 3A: Raw material availability only
        let mut rawmat_csv =
            BufWriter::new(File::create(out_dir.join("exp3a_rawmat.csv")).unwrap());
        writeln!(rawmat_csv, "{header_std}").unwrap();
        for (seed, opening) in &openings {
            run_order_or_rawmat_csv(
                &mut rawmat_csv,
                *seed,
                "rawmat_s6_6m",
                opening.fork(),
                6,
                Box::new(|m, eng| {
                    eng.raw_material_availability_override =
                        if m <= 6 { Some((Some(6), 0.70)) } else { None };
                }),
            );
            run_order_or_rawmat_csv(
                &mut rawmat_csv,
                *seed,
                "rawmat_all_6m",
                opening.fork(),
                6,
                Box::new(|m, eng| {
                    eng.raw_material_availability_override =
                        if m <= 6 { Some((None, 0.70)) } else { None };
                }),
            );
        }
        rawmat_csv.flush().unwrap();

        // Step 3B: Payroll loan approval only
        let mut credit_csv =
            BufWriter::new(File::create(out_dir.join("exp3b_credit.csv")).unwrap());
        writeln!(
            credit_csv,
            "{header_std},matured_raw,renewed_raw,renewal_denied_raw,closing_arrears_raw,payroll_application_raw,payroll_approved_raw,payroll_drawn_raw,wages_paid_raw,allocated_receipts_raw,sector_receipts_raw"
        )
        .unwrap();

        let mut run_credit_case = |seed: u64,
                                   scenario: &str,
                                   mut engine: SimulationEngine,
                                   track_sector: usize,
                                   approval_during_shock: Option<f64>| {
            for month in 1..=18 {
                engine.payroll_loan_approval_override = if month <= 6 {
                    approval_during_shock
                } else {
                    None
                };
                let (report, cal) = engine
                    .step_with_calibration_flows(suite.policy.clone())
                    .unwrap();
                assert_conservation(&engine, &report, &cal);
                let nfa = engine.state.ledger.net_financial_assets_raw().unwrap();
                let tick_flow = engine.state.ledger.tick_flow_imbalance.raw();
                let l = report.labor_market_flows.unwrap();
                let firms = l.firm_employment.unwrap();
                let sec = firms.sectors.unwrap()[track_sector];
                let refi = cal.refinancing.as_ref().unwrap().by_borrower[track_sector];
                let thrift_drag_active = usize::from(report.unemployment_rate > 0.065);
                let hh_high = engine.state.ledger.hh_high_mpc_deposits.raw();
                for (class, f) in ["thin", "typical", "liquid"].into_iter().zip(sec.employers) {
                    let j = f.labor;
                    let market_hires = j.hires - j.recalled;
                    writeln!(
                        credit_csv,
                        "{seed},{scenario},{month},{track_sector},{class},{:.6},{:.6},{:.6},{},{},{},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.9},{thrift_drag_active},{hh_high},{nfa},{tick_flow},{},{},{},{},{},{},{},{},{},{}",
                        sec.orders,
                        sec.delivered_units,
                        sec.upstream_readiness,
                        f.opening_cash.raw(),
                        f.payroll.raw(),
                        f.closing_cash.raw(),
                        f.allocated_credit_offer.raw(),
                        f.allocated_payroll_draw.raw(),
                        j.opening_jobs,
                        j.hours,
                        j.jobs,
                        j.separations,
                        j.layoffs,
                        j.financing_losses,
                        j.exits,
                        j.entries,
                        j.restored_retained_hours,
                        j.recalled,
                        market_hires,
                        j.new_postings,
                        j.vacancy_cancellations,
                        j.closing_vacancies,
                        f.opening_recall_pool,
                        f.closing_recall_pool,
                        firms.vacancy_fill_rate,
                        firms.reemployment_rate,
                        l.closing_paid_jobs,
                        firms.paid_hours,
                        report.real_gdp,
                        report.unemployment_rate,
                        refi.matured.raw(),
                        refi.renewed.raw(),
                        refi.renewal_denied.raw(),
                        refi.closing_arrears.raw(),
                        refi.payroll_application.raw(),
                        refi.payroll_approved.raw(),
                        refi.payroll_drawn.raw(),
                        refi.wages_paid.raw(),
                        f.allocated_receipts.raw(),
                        sec.settled_receipts.raw(),
                    )
                    .unwrap();
                }
            }
        };

        for (seed, opening) in &openings {
            run_credit_case(*seed, "credit_25_6m", opening.fork(), 10, Some(0.25));
            run_credit_case(*seed, "credit_00_6m", opening.fork(), 10, Some(0.0));
        }
        for (seed, pair_b) in pair_b_openings {
            run_credit_case(seed, "credit_100_tight_s6_ctrl", pair_b.fork(), 6, None);
            run_credit_case(seed, "credit_00_tight_s6_6m", pair_b, 6, Some(0.0));
        }
        credit_csv.flush().unwrap();
    }

    #[test]
    fn marxian_preset_maintains_bounded_distribution_melt_anchor_and_exact_sfc() {
        let policy = PolicyPrimitives::default();
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        engine
            .set_world_physics(PhysicsPreset::Marxian.physics())
            .unwrap();

        let mut last = None;
        for _ in 0..360 {
            let report = engine.step(policy.clone()).unwrap();
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            assert!(report.real_gdp.is_finite() && report.real_gdp > 0.0);
            last = Some(report);
        }
        let end = last.unwrap();
        assert!(
            (0.20..=0.85).contains(&end.marxian.wage_share),
            "unexpected terminal wage_share {}",
            end.marxian.wage_share
        );
        assert!(
            end.marxian.employment_rate > 0.50,
            "unexpected terminal employment_rate {}",
            end.marxian.employment_rate
        );
        assert!(
            end.marxian.general_profit_rate.is_finite() && end.marxian.general_profit_rate > 0.0,
            "unexpected terminal general_profit_rate {}",
            end.marxian.general_profit_rate
        );

        // Compare MELT direct-price anchoring against pure excess-demand tatonnement
        // while keeping the wage and accumulation parameters identical.
        let mut anchored = SimulationEngine::new(42, AblationConfig::default());
        anchored
            .set_world_physics(PhysicsPreset::Marxian.physics())
            .unwrap();
        let mut tatonnement_only = SimulationEngine::new(42, AblationConfig::default());
        let mut unanchored_physics = PhysicsPreset::Marxian.physics();
        unanchored_physics.price_regime = PriceRegime::ExcessDemandTatonnement;
        tatonnement_only.set_world_physics(unanchored_physics).unwrap();

        let mut anchored_dev_sum = 0.0;
        let mut tatonnement_dev_sum = 0.0;
        for _ in 0..60 {
            anchored_dev_sum += anchored.step(policy.clone()).unwrap().marxian.price_value_deviation;
            tatonnement_dev_sum += tatonnement_only
                .step(policy.clone())
                .unwrap()
                .marxian
                .price_value_deviation;
        }
        assert!(
            anchored_dev_sum < tatonnement_dev_sum,
            "expected MELT anchor to reduce price-value deviation: anchored={anchored_dev_sum} vs tatonnement={tatonnement_dev_sum}"
        );

        // Switching from reality_anchored to MarxianDistribution preserves exact SFC
        // and keeps macro variables finite and positive.
        let suite = crate::preset_suite::PresetSuite::by_id("reality_anchored").unwrap();
        let mut switched_physics = suite.physics.clone();
        crate::physics::EconomicSchool::MarxianDistribution.configure(&mut switched_physics);
        let mut switched = SimulationEngine::new(42, AblationConfig::default());
        switched.set_world_physics(switched_physics).unwrap();
        let mut switched_last = None;
        for _ in 0..60 {
            let report = switched.step(suite.policy.clone()).unwrap();
            assert_eq!(switched.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
            assert!(report.real_gdp.is_finite() && report.real_gdp > 0.0);
            switched_last = Some(report);
        }
        let switched_end = switched_last.unwrap();
        assert!(switched_end.marxian.employment_rate > 0.0);
        assert!(switched_end.marxian.wage_share.is_finite() && switched_end.marxian.wage_share > 0.0);
    }

    #[test]
    fn school_closures_enforce_tradeoffs_and_eliminate_free_lunch_dominance() {
        let mut p_default = PolicyPrimitives::default();
        p_default.sanitize();

        let mut p_extreme_socdem = PolicyPrimitives {
            workplace_democracy: 0.85,
            share_labor: 0.55,
            share_capital: 0.20,
            share_state: 0.25,
            telemetry_investment: 0.025,
            ..PolicyPrimitives::default()
        };
        p_extreme_socdem.sanitize();

        let mut p_balanced_codet = PolicyPrimitives {
            workplace_democracy: 0.42,
            share_labor: 0.35,
            share_capital: 0.55,
            share_state: 0.10,
            telemetry_investment: 0.025,
            ..PolicyPrimitives::default()
        };
        p_balanced_codet.sanitize();

        let mut p_market_cap = PolicyPrimitives {
            workplace_democracy: 0.10,
            share_labor: 0.15,
            share_capital: 0.75,
            share_state: 0.10,
            telemetry_investment: 0.025,
            ..PolicyPrimitives::default()
        };
        p_market_cap.sanitize();

        let mut p_high_cap_low_dem = PolicyPrimitives {
            workplace_democracy: 0.85,
            share_labor: 0.20,
            share_capital: 0.65,
            share_state: 0.15,
            telemetry_investment: 0.025,
            ..PolicyPrimitives::default()
        };
        p_high_cap_low_dem.sanitize();

        let strategies: [(&str, &PolicyPrimitives); 5] = [
            ("default", &p_default),
            ("extreme_socdem(d=0.85,l=0.55,c=0.20)", &p_extreme_socdem),
            ("balanced_codet(d=0.42,l=0.35,c=0.55)", &p_balanced_codet),
            ("market_cap(d=0.10,l=0.15,c=0.75)", &p_market_cap),
            ("high_dem_only(d=0.85,l=0.20,c=0.65)", &p_high_cap_low_dem),
        ];

        for (school_name, physics) in [
            ("KeynesianSfc", PhysicsPreset::KeynesianSfc.physics()),
            ("Marxian", PhysicsPreset::Marxian.physics()),
        ] {
            let mut results = std::collections::BTreeMap::new();
            for (name, policy) in strategies {
                let mut eng = SimulationEngine::new(42, AblationConfig::default());
                eng.set_world_physics(physics.clone()).unwrap();
                let mut sum_gdp = 0.0;
                let mut sum_unemp = 0.0;
                let mut sum_infl = 0.0;
                let mut last = None;
                for _ in 0..240 {
                    let rep = eng.step(policy.clone()).unwrap();
                    assert_eq!(eng.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
                    sum_gdp += rep.real_gdp;
                    sum_unemp += rep.unemployment_rate;
                    sum_infl += rep.inflation_monthly;
                    last = Some(rep);
                }
                let end = last.unwrap();
                let k_sum: f64 = eng.state.ledger.firm_capital_stock.iter().sum();
                let avg_gdp = sum_gdp / 240.0;
                let avg_unemp = sum_unemp / 240.0;
                let ann_infl = (sum_infl / 240.0) * 12.0;
                results.insert(name, (end, avg_gdp, k_sum, avg_unemp, ann_infl));
            }
            let (_, avg_def, _, _, _) = &results["default"];
            let (end_ext, avg_ext, k_ext, _, infl_ext) = &results["extreme_socdem(d=0.85,l=0.55,c=0.20)"];
            let (end_bal, avg_bal, k_bal, _, _) = &results["balanced_codet(d=0.42,l=0.35,c=0.55)"];
            let (end_mkt, _, k_mkt, _, _) = &results["market_cap(d=0.10,l=0.15,c=0.75)"];
            let (_, avg_dem_only, _, _, _) = &results["high_dem_only(d=0.85,l=0.20,c=0.65)"];

            // 1. No free-lunch workplace_democracy: cranking dem to 0.85 without matching
            //    stake incurs Hansmann governance costs and underperforms baseline avgGDP.
            assert!(
                avg_dem_only < avg_def,
                "{school_name}: high_dem_only should not get a free lunch over default ({avg_dem_only} vs {avg_def})"
            );
            // 2. Bhaduri-Marglin capital-share tradeoff: squeezing share_capital to 0.20
            //    accumulates strictly less capital stock and lower Tobin's Q than market_cap.
            assert!(
                k_ext < k_mkt,
                "{school_name}: low share_capital should accumulate less capital than market_cap ({k_ext} vs {k_mkt})"
            );
            assert!(
                end_ext.finance.mean_tobin_q < end_mkt.finance.mean_tobin_q,
                "{school_name}: low share_capital should yield lower Tobin Q"
            );
            // 3. Hansmann collective governance tradeoff: balanced codetermination builds more
            //    capital than extreme dem=0.85/cap=0.20.
            assert!(
                k_bal > k_ext,
                "{school_name}: balanced codetermination should build more capital than extreme dem=0.85/cap=0.20 ({k_bal} vs {k_ext})"
            );
            // 4. Distribution vs accumulation tradeoff between market_cap and balanced_codet.
            assert!(
                end_mkt.politics.social_stability_index <= end_bal.politics.social_stability_index + 0.02
                    || end_mkt.marxian.wage_share <= end_bal.marxian.wage_share + 0.02,
                "{school_name}: expected distribution/stability tradeoff between market_cap and balanced_codet"
            );
            if school_name == "Marxian" {
                // Under MarxianReserveArmy, even extreme dem=0.85/lab=0.55 remains bounded
                // by industrial reserve-army discipline (no runaway wage share -> 1.0).
                assert!(
                    (0.20..=0.85).contains(&end_ext.marxian.wage_share),
                    "Marxian extreme_socdem wage_share escaped bounds: {}",
                    end_ext.marxian.wage_share
                );
                assert!(end_ext.marxian.general_profit_rate > 0.0);
                assert!(end_ext.marxian.reproduction_imbalance < 0.25);
            } else {
                // Under KeynesianSfc, extreme_socdem no longer dominates balanced_codet on GDP or K.
                assert!(
                    end_ext.real_gdp < end_bal.real_gdp && avg_ext < avg_bal,
                    "KeynesianSfc: extreme_socdem should not dominate balanced_codet on GDP ({}/{} vs {}/{})",
                    end_ext.real_gdp, avg_ext, end_bal.real_gdp, avg_bal
                );
                assert!(infl_ext.is_finite() && end_ext.real_gdp.is_finite());
            }
        }
    }

    #[test]
    fn all_six_physics_presets_exhibit_distinct_healthy_school_dynamics() {
        let policy = PolicyPrimitives::default();
        for preset in PhysicsPreset::ALL {
            let physics = preset.physics();
            assert!(
                physics.validate_physics().unwrap().is_empty(),
                "{preset:?} emitted validation warnings"
            );
            let mut eng = SimulationEngine::new(42, AblationConfig::default());
            eng.set_world_physics(physics).unwrap();
            let mut last = None;
            for _ in 0..240 {
                let rep = eng.step(policy.clone()).unwrap();
                assert_eq!(eng.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
                assert!(rep.real_gdp.is_finite() && rep.real_gdp > 0.0, "{preset:?}");
                last = Some(rep);
            }
            let end = last.unwrap();
            assert!(
                end.nominal_wage > 0.25,
                "{preset:?} nominal wage collapsed to floor: {}",
                end.nominal_wage
            );
            assert!(
                end.cpi.is_finite() && end.cpi > 0.1,
                "{preset:?} CPI collapsed: {}",
                end.cpi
            );
            assert!(
                end.effective_lending_rate.is_finite() && end.effective_lending_rate < 0.50,
                "{preset:?} lending rate exploded: {}",
                end.effective_lending_rate
            );
        }
    }

    #[test]
    fn energy_embargo_produces_stagflation_with_exact_sfc() {
        for suite_id in ["reality_policy_candidate", "sfc_baseline"] {
            let suite = crate::PresetSuite::by_id(suite_id).unwrap();
            let mut opening = SimulationEngine::new(42, AblationConfig::default());
            suite.apply_physics(&mut opening).unwrap();
            for _ in 0..120 {
                suite.step(&mut opening).unwrap();
            }
            let mut control = opening.fork();
            let mut embargo = opening.fork();
            embargo.trigger_shock_with_recovery(ExogenousShock::EnergyEmbargo, 12);

            let mut min_gdp_diff_pct = 0.0_f64;
            let mut max_unemp_diff_pp = 0.0_f64;
            let mut max_cpi_diff_pct = 0.0_f64;
            let mut max_import_price_diff_pct = 0.0_f64;

            for _ in 0..18 {
                let rc = suite.step(&mut control).unwrap();
                let re = suite.step(&mut embargo).unwrap();
                assert_eq!(control.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
                assert_eq!(embargo.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);
                assert_eq!(embargo.state.ledger.tick_flow_imbalance.raw(), 0_i128);

                let gdp_diff = 100.0 * (re.real_gdp / rc.real_gdp - 1.0);
                let unemp_diff = (re.unemployment_rate - rc.unemployment_rate) * 100.0;
                let cpi_diff = 100.0 * (re.cpi / rc.cpi - 1.0);
                let imp_diff = 100.0
                    * (re.external_trade.import_price_index / rc.external_trade.import_price_index
                        - 1.0);
                min_gdp_diff_pct = min_gdp_diff_pct.min(gdp_diff);
                max_unemp_diff_pp = max_unemp_diff_pp.max(unemp_diff);
                max_cpi_diff_pct = max_cpi_diff_pct.max(cpi_diff);
                max_import_price_diff_pct = max_import_price_diff_pct.max(imp_diff);
            }
            println!(
                "[{suite_id}] EnergyEmbargo 12m stagflation: min_gdp={min_gdp_diff_pct:+.2}%, max_unemp={max_unemp_diff_pp:+.2}pp, max_cpi={max_cpi_diff_pct:+.2}%, max_import_px={max_import_price_diff_pct:+.2}%"
            );
            assert!(
                min_gdp_diff_pct < -2.0,
                "{suite_id}: expected real GDP contraction >2%, got {min_gdp_diff_pct:.2}%"
            );
            assert!(
                max_unemp_diff_pp > 0.3,
                "{suite_id}: expected unemployment increase >0.3pp, got {max_unemp_diff_pp:.2}pp"
            );
            assert!(
                max_cpi_diff_pct > 2.0,
                "{suite_id}: expected CPI inflation >2% (stagflation), got {max_cpi_diff_pct:.2}%"
            );
            assert!(
                max_import_price_diff_pct > 10.0,
                "{suite_id}: expected import price surge >10%, got {max_import_price_diff_pct:.2}%"
            );
        }
    }

    proptest! {
        #[test]
        fn proptest_exact_i128_conservation_under_arbitrary_policies(
            alpha in 0.0f64..=1.0,
            rho in 0.0f64..=1.0,
            beta in 0.0f64..=1.0,
            dem in 0.0f64..=1.0,
            rate in 0.0f64..=0.25,
            cent in 0.0f64..=1.0,
        ) {
            let mut engine = SimulationEngine::new(7, AblationConfig::default());
            let p = PolicyPrimitives {
                admin_price_weight: [alpha; NUM_SECTORS],
                rationing_weight: [rho; NUM_SECTORS],
                bailout_rate: [beta; NUM_SECTORS],
                workplace_democracy: dem,
                policy_interest_rate: rate,
                centralization_degree: cent,
                ..Default::default()
            };
            for _ in 0..12 {
                prop_assert!(engine.step(p.clone()).is_ok());
            }
        }
    }
}
