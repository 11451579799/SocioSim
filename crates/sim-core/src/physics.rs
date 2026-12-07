pub use crate::policy::CreditRegime;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WageRegime {
    PhillipsCurve,
    RigidSticky,
    MarketClearing,
    MarxianReserveArmy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceRegime {
    ExcessDemandTatonnement,
    CostPlusMarkup,
    LaborValueAnchored,
    FlexibleWalrasian,
    Administered,
    BrockHommes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BankResolutionRegime {
    CapitalBufferCap,
    InsolvencyWriteOffWithContagion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TechRegime {
    CapitalDeepeningTrpf,
    SchumpeterianEndogenous,
    ExogenousTfp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetConstraint {
    LegacyPolicyDriven,
    HardBudget,
    SoftBudgetWithMonetaryBackstop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DemographicRegime { Stationary, Aging }

const fn demographic_regime_default() -> DemographicRegime { DemographicRegime::Stationary }

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InterestRateClosure {
    #[default]
    PolicyExogenous,
    LoanableFundsClearing,
    NaturalRateGap,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NominalAnchor {
    #[default]
    EndogenousCredit,
    InflationTarget,
    MonetaryAggregateRule,
    PriceLevelTarget,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MonetaryPolicyRule {
    #[default]
    None,
    Taylor1993,
}

/// Firm-credit stock target. On is the default closure since the anchor became
/// the baseline; Off restores the historical loan path exactly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreditDemandAnchor {
    Off,
    #[default]
    On,
}

const fn zero() -> f64 { 0.0 }
fn is_zero(value: &f64) -> bool { *value == 0.0 }
const fn inflation_target_default() -> f64 { 0.02 }
const fn output_gap_weight_default() -> f64 { 0.5 }
const fn money_growth_target_default() -> f64 { 0.05 }
const fn price_level_band_default() -> f64 { 0.02 }
const fn credit_target_gearing_default() -> f64 { 0.30 }

/// Monthly transition from opening credit and wage-share settings to their long-run targets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartupCreditWageTransition {
    pub months: u64,
    pub initial_firm_credit_to_gdp_limit: f64,
    pub initial_wage_share_target: f64,
}

fn is_false(value: &bool) -> bool { !*value }

/// Structural closure rules. These are configuration, independent of the policy vector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldPhysics {
    pub schema_version: u32,
    pub wage_regime: WageRegime,
    pub price_regime: PriceRegime,
    pub credit_regime: CreditRegime,
    pub bank_resolution_regime: BankResolutionRegime,
    pub tech_regime: TechRegime,
    pub budget_constraint: BudgetConstraint,
    pub phillips_slope: f64,
    pub target_employment: f64,
    /// Use the prior month's labor force for feedback based on prior employment.
    #[serde(default)]
    pub lagged_labor_market_denominator: bool,
    /// Let effective wage pressure reduce a positive indexed raise without cutting nominal wages.
    #[serde(default)]
    pub sticky_wage_raise_adjustment: bool,
    pub price_adjustment_speed: f64,
    pub labor_value_weight: f64,
    pub brock_hommes_beta: f64,
    /// Monthly stochastic log-return scale; zero preserves the historical path.
    #[serde(default = "zero")]
    pub market_volatility_scale: f64,
    /// Poisson jump arrival intensity at unit volatility scale.
    #[serde(default = "zero")]
    pub market_news_jump_intensity: f64,
    /// Persistence of the conditional market variance.
    #[serde(default = "zero")]
    pub market_volatility_clustering: f64,
    pub inventory_lag: f64,
    /// CES elasticity among intermediate inputs. Zero is fixed-proportions Leontief.
    #[serde(default)]
    pub input_substitution_elasticity: f64,
    /// Average normal markup over prime costs in the Kaleckian price closure.
    #[serde(default = "normal_markup")]
    pub cost_markup: f64,
    /// Cost-plus markup reduction per unit of new unsold inventory relative to orders.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub inventory_markup_discount: f64,
    /// Persistence of last month's inflation in the expectations-augmented wage equation.
    #[serde(default = "wage_indexation")]
    pub wage_inflation_indexation: f64,
    /// Elasticity of the external finance spread to assets relative to net worth.
    #[serde(default = "finance_elasticity")]
    pub external_finance_elasticity: f64,
    /// Exposure to neighborhood grievance across transport links per month.
    #[serde(default = "grievance_diffusion")]
    pub grievance_diffusion: f64,
    /// Real government operating purchases relative to benchmark value added.
    #[serde(default = "government_consumption_share")]
    pub government_consumption_share: f64,
    /// Normal utilization for the Kaleckian investment function.
    #[serde(default = "normal_capacity_utilization")]
    pub normal_capacity_utilization: f64,
    /// Monthly gross investment response to signed capacity utilization gap.
    #[serde(default = "investment_utilization_sensitivity")]
    pub investment_utilization_sensitivity: f64,
    /// Monthly investment response to annualized profit less annual user cost.
    #[serde(default = "investment_profit_sensitivity")]
    pub investment_profit_sensitivity: f64,
    /// Monthly investment response to Tobin q less one.
    #[serde(default = "investment_q_sensitivity")]
    pub investment_q_sensitivity: f64,
    /// Gradual adjustment of realized investment to the desired rate.
    #[serde(default = "investment_adjustment_speed")]
    pub investment_adjustment_speed: f64,
    #[serde(default = "demographic_regime_default")]
    pub demographic_regime: DemographicRegime,
    #[serde(default)]
    pub interest_rate_closure: InterestRateClosure,
    #[serde(default)]
    pub nominal_anchor: NominalAnchor,
    #[serde(default)]
    pub monetary_policy_rule: MonetaryPolicyRule,
    /// Annual primary-surplus response per unit of lagged government debt/GDP gap.
    #[serde(default = "zero")]
    pub bohn_fiscal_feedback: f64,
    /// Annual government debt/GDP reference for the optional fiscal response.
    #[serde(default = "government_debt_target_default")]
    pub government_debt_target: f64,
    /// None preserves GDP-based welfare; Some(0) explicitly turns UI payments off.
    #[serde(default)]
    pub unemployment_insurance_replacement_rate: Option<f64>,
    /// Fraction of the previous nominal wage below which the new wage cannot fall.
    #[serde(default = "zero")]
    pub wage_floor_fraction: f64,
    /// Multiplies only the existing real-wage norm adjustment.
    #[serde(default = "bargaining_coverage_default")]
    pub bargaining_coverage: f64,
    #[serde(default = "zero")]
    pub interest_clearing_sensitivity: f64,
    #[serde(default = "zero")]
    pub natural_rate_adjustment: f64,
    #[serde(default = "inflation_target_default")]
    pub inflation_target: f64,
    /// Opt in to centering adaptive inflation expectations on the annual target.
    /// The historical lagged-CPI expectation remains the default.
    #[serde(default)]
    pub target_inflation_expectations: bool,
    /// Value physical depreciation and capital at opening replacement prices
    /// when computing nominal operating surplus and investment returns.
    #[serde(default)]
    pub replacement_cost_accounting: bool,
    #[serde(default = "output_gap_weight_default")]
    pub output_gap_weight: f64,
    #[serde(default = "money_growth_target_default")]
    pub money_growth_target: f64,
    #[serde(default = "price_level_band_default")]
    pub price_level_band: f64,
    #[serde(default = "zero")]
    pub labor_supply_elasticity: f64,
    /// Optional monthly job stocks and bounded search matching; None is historical instant hiring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labor_market_matching: Option<crate::labor::LaborMarketMatching>,
    /// Months before newly advanced payroll principal enters automatic cash sweeps.
    /// Zero preserves the historical same-month revolver. Not a restriction on write-offs.
    #[serde(default)]
    pub payroll_loan_maturity_months: u64,
    /// Contractual renewal underwriting and resolution of unpaid payroll principal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_refinancing: Option<crate::working_credit::CreditRefinancingPolicy>,
    /// Opt-in market settlement for cross-sector fixed-capital purchases and term loans.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capital_settlement: Option<crate::capital::CapitalSettlementPolicy>,
    #[serde(default)]
    pub credit_demand_anchor: CreditDemandAnchor,
    #[serde(default = "credit_target_gearing_default")]
    pub credit_target_gearing: f64,
    /// Aggregate firm loan ceiling for new credit, in multiples of lagged
    /// annual nominal GDP. Zero disables both the ceiling and payroll rationing.
    #[serde(default = "zero")]
    pub firm_credit_to_gdp_limit: f64,
    /// Fund payroll against eligible inventory or observed operating cash. The
    /// firm credit-to-GDP setting becomes a capital buffer reference.
    #[serde(default, skip_serializing_if = "is_false")]
    pub asset_based_payroll_credit: bool,
    /// Fraction of marketable inventory value eligible for a wage advance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payroll_inventory_advance_rate: Option<f64>,
    /// Settle cash-backed principal before determining room for new capped payroll loans.
    #[serde(default, skip_serializing_if = "is_false")]
    pub revolving_payroll_credit: bool,
    /// Share of deposits above payroll available for interfirm lending each month.
    #[serde(default)]
    pub interfirm_cash_pool_share: f64,
    /// Adds task creation only to the labor-saving term when lagged employment is below target.
    #[serde(default = "zero")]
    pub task_reinstatement_feedback: f64,
    /// Phillips-regime real-wage norm response per month; zero disables the channel.
    #[serde(default = "zero")]
    pub real_wage_norm_adjustment: f64,
    /// Marxian reserve-army wage response to the CPI gap over its labor-value price reference.
    #[serde(default = "zero")]
    pub marxian_value_price_wage_adjustment: f64,
    /// Opt-in Marxian labor-demand response in planned output orders.
    #[serde(default = "zero")]
    pub employment_shortfall_output_feedback: f64,
    /// Opt-in Marxian labor-demand response per planned unit of output.
    #[serde(default = "zero")]
    pub employment_shortfall_labor_intensity: f64,
    /// Opt-in Marxian labor hoarding request based on lagged production.
    #[serde(default = "zero")]
    pub employment_shortfall_labor_retention: f64,
    /// Opt-in Marxian technology floor response to lagged employment shortfall.
    #[serde(default = "zero")]
    pub employment_shortfall_direct_labor_floor: f64,
    /// Opt-in Marxian public-job response in the existing administrative payroll.
    #[serde(default = "zero")]
    pub employment_shortfall_public_jobs: f64,
    /// Share of the grievance-driven strike propensity that is actually withheld
    /// from monthly labor supply. 1.0 is the historical convention in which the
    /// political strike indicator is applied to the labor force at face value;
    /// values near 0.02 map the same grievance dynamics onto the share of
    /// monthly workhours lost to labor disputes observed in modern economies.
    /// The political grievance state itself is unaffected either way.
    #[serde(default = "labor_dispute_labor_loss_scale_default")]
    pub labor_dispute_labor_loss_scale: f64,
    /// Long-run target for the labor share of nominal GDP used by the wage-share
    /// error-correction term. Neutral unless `wage_share_adjustment` is positive.
    #[serde(default = "wage_share_target_default")]
    pub wage_share_target: f64,
    /// Monthly error-correction strength pulling wage growth toward the labor
    /// share target. Default 0 reproduces the historical wage path exactly.
    #[serde(default = "wage_share_adjustment_default")]
    pub wage_share_adjustment: f64,
    /// Optional transition using completed months of the world, with no restart on preset changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub startup_credit_wage_transition: Option<StartupCreditWageTransition>,
    /// Annual rate of central-bank-financed transfers, applied monthly to opening M1.
    #[serde(default = "zero")]
    pub monetary_helicopter_rate: f64,
    /// Weight on last month's CPI inflation in adaptive expectations. Zero uses lagged CPI directly.
    #[serde(default = "zero")]
    pub inflation_expectation_weight: f64,
    /// Expected monthly inflation passed through to eligible price targets. Zero disables it.
    #[serde(default = "zero")]
    pub price_inflation_indexation: f64,
    /// Optional multi-channel policy implementation lags and credibility-weighted announcement effects.
    #[serde(default = "policy_lag_default", skip_serializing_if = "Option::is_none")]
    pub policy_lag: Option<crate::policy_lag::PolicyLagProfile>,
}

const fn normal_markup() -> f64 {
    0.18
}
const fn wage_indexation() -> f64 {
    0.25
}
const fn finance_elasticity() -> f64 {
    0.9
}
const fn grievance_diffusion() -> f64 {
    0.12
}
const fn government_consumption_share() -> f64 {
    0.14
}
const fn normal_capacity_utilization() -> f64 { 0.82 }
const fn investment_utilization_sensitivity() -> f64 { 0.030 }
const fn investment_profit_sensitivity() -> f64 { 0.020 }
const fn investment_q_sensitivity() -> f64 { 0.010 }
const fn investment_adjustment_speed() -> f64 { 0.18 }
const fn labor_dispute_labor_loss_scale_default() -> f64 { 1.0 }
const fn wage_share_target_default() -> f64 { 0.55 }
const fn wage_share_adjustment_default() -> f64 { 0.0 }
const fn government_debt_target_default() -> f64 { 0.60 }
const fn bargaining_coverage_default() -> f64 { 1.0 }
const fn policy_lag_default() -> Option<crate::policy_lag::PolicyLagProfile> {
    Some(crate::policy_lag::PolicyLagProfile::realistic())
}

impl Default for WorldPhysics {
    fn default() -> Self {
        Self::legacy()
    }
}

impl WorldPhysics {
    pub const fn legacy() -> Self {
        Self {
            schema_version: 1,
            wage_regime: WageRegime::PhillipsCurve,
            price_regime: PriceRegime::ExcessDemandTatonnement,
            credit_regime: CreditRegime::EndogenousDepositCreation,
            bank_resolution_regime: BankResolutionRegime::CapitalBufferCap,
            tech_regime: TechRegime::CapitalDeepeningTrpf,
            budget_constraint: BudgetConstraint::LegacyPolicyDriven,
            phillips_slope: 0.08,
            target_employment: 0.94,
            lagged_labor_market_denominator: false,
            sticky_wage_raise_adjustment: false,
            price_adjustment_speed: 0.12,
            labor_value_weight: 0.0,
            brock_hommes_beta: 1.0,
            market_volatility_scale: 0.0,
            market_news_jump_intensity: 0.0,
            market_volatility_clustering: 0.0,
            inventory_lag: 0.25,
            input_substitution_elasticity: 0.0,
            cost_markup: normal_markup(),
            inventory_markup_discount: 0.0,
            wage_inflation_indexation: wage_indexation(),
            external_finance_elasticity: finance_elasticity(),
            grievance_diffusion: grievance_diffusion(),
            government_consumption_share: government_consumption_share(),
            normal_capacity_utilization: normal_capacity_utilization(),
            investment_utilization_sensitivity: investment_utilization_sensitivity(),
            investment_profit_sensitivity: investment_profit_sensitivity(),
            investment_q_sensitivity: investment_q_sensitivity(),
            investment_adjustment_speed: investment_adjustment_speed(),
            demographic_regime: demographic_regime_default(),
            interest_rate_closure: InterestRateClosure::PolicyExogenous,
            nominal_anchor: NominalAnchor::EndogenousCredit,
            monetary_policy_rule: MonetaryPolicyRule::None,
            bohn_fiscal_feedback: 0.0,
            government_debt_target: government_debt_target_default(),
            unemployment_insurance_replacement_rate: None,
            wage_floor_fraction: 0.0,
            bargaining_coverage: bargaining_coverage_default(),
            interest_clearing_sensitivity: 0.0,
            natural_rate_adjustment: 0.0,
            inflation_target: inflation_target_default(),
            target_inflation_expectations: false,
            replacement_cost_accounting: false,
            output_gap_weight: output_gap_weight_default(),
            money_growth_target: money_growth_target_default(),
            price_level_band: price_level_band_default(),
            labor_supply_elasticity: 0.0,
            labor_market_matching: None,
            payroll_loan_maturity_months: 0,
            credit_refinancing: None,
            capital_settlement: None,
            credit_demand_anchor: CreditDemandAnchor::On,
            credit_target_gearing: credit_target_gearing_default(),
            firm_credit_to_gdp_limit: 0.0,
            asset_based_payroll_credit: false,
            payroll_inventory_advance_rate: None,
            revolving_payroll_credit: false,
            interfirm_cash_pool_share: 0.0,
            task_reinstatement_feedback: 0.0,
            real_wage_norm_adjustment: 0.0,
            marxian_value_price_wage_adjustment: 0.0,
            employment_shortfall_output_feedback: 0.0,
            employment_shortfall_labor_intensity: 0.0,
            employment_shortfall_labor_retention: 0.0,
            employment_shortfall_direct_labor_floor: 0.0,
            employment_shortfall_public_jobs: 0.0,
            labor_dispute_labor_loss_scale: labor_dispute_labor_loss_scale_default(),
            wage_share_target: wage_share_target_default(),
            wage_share_adjustment: wage_share_adjustment_default(),
            startup_credit_wage_transition: None,
            monetary_helicopter_rate: 0.0,
            inflation_expectation_weight: 0.0,
            price_inflation_indexation: 0.0,
            policy_lag: policy_lag_default(),
        }
    }

    pub(crate) fn credit_wage_targets(&self, elapsed_months: u64) -> (f64, f64) {
        let Some(transition) = self.startup_credit_wage_transition
            .filter(|transition| elapsed_months < transition.months)
        else {
            return (self.firm_credit_to_gdp_limit, self.wage_share_target);
        };
        let progress = elapsed_months as f64 / transition.months as f64;
        let weight = progress * progress * (3.0 - 2.0 * progress);
        (
            transition.initial_firm_credit_to_gdp_limit
                + weight * (self.firm_credit_to_gdp_limit - transition.initial_firm_credit_to_gdp_limit),
            transition.initial_wage_share_target
                + weight * (self.wage_share_target - transition.initial_wage_share_target),
        )
    }

    pub fn validate_physics(&self) -> Result<Vec<String>, String> {
        if self.schema_version != 1 {
            return Err(format!(
                "Unsupported physics schema_version: {}",
                self.schema_version
            ));
        }
        for (field, value, max) in [
            ("phillips_slope", self.phillips_slope, 1.0),
            ("target_employment", self.target_employment, 1.0),
            ("price_adjustment_speed", self.price_adjustment_speed, 1.0),
            ("labor_value_weight", self.labor_value_weight, 1.0),
            ("brock_hommes_beta", self.brock_hommes_beta, 40.0),
            ("market_volatility_scale", self.market_volatility_scale, 10.0),
            ("market_news_jump_intensity", self.market_news_jump_intensity, 1.0),
            ("market_volatility_clustering", self.market_volatility_clustering, 1.0),
            ("inventory_lag", self.inventory_lag, 1.0),
            (
                "input_substitution_elasticity",
                self.input_substitution_elasticity,
                2.0,
            ),
            ("cost_markup", self.cost_markup, 1.0),
            ("inventory_markup_discount", self.inventory_markup_discount, 1.0),
            (
                "wage_inflation_indexation",
                self.wage_inflation_indexation,
                1.0,
            ),
            (
                "external_finance_elasticity",
                self.external_finance_elasticity,
                4.0,
            ),
            ("grievance_diffusion", self.grievance_diffusion, 1.0),
            (
                "government_consumption_share",
                self.government_consumption_share,
                0.4,
            ),
            ("normal_capacity_utilization", self.normal_capacity_utilization, 1.0),
            ("investment_utilization_sensitivity", self.investment_utilization_sensitivity, 0.2),
            ("investment_profit_sensitivity", self.investment_profit_sensitivity, 0.2),
            ("investment_q_sensitivity", self.investment_q_sensitivity, 0.2),
            ("investment_adjustment_speed", self.investment_adjustment_speed, 1.0),
            ("interest_clearing_sensitivity", self.interest_clearing_sensitivity, 5.0),
            ("natural_rate_adjustment", self.natural_rate_adjustment, 1.0),
            ("inflation_target", self.inflation_target, 0.20),
            ("output_gap_weight", self.output_gap_weight, 2.0),
            ("money_growth_target", self.money_growth_target, 0.30),
            ("price_level_band", self.price_level_band, 0.20),
            ("labor_supply_elasticity", self.labor_supply_elasticity, 2.0),
            ("task_reinstatement_feedback", self.task_reinstatement_feedback, 1.0),
            ("real_wage_norm_adjustment", self.real_wage_norm_adjustment, 1.0),
            ("marxian_value_price_wage_adjustment", self.marxian_value_price_wage_adjustment, 1.0),
            ("employment_shortfall_output_feedback", self.employment_shortfall_output_feedback, 1.0),
            ("employment_shortfall_labor_intensity", self.employment_shortfall_labor_intensity, 1.0),
            ("employment_shortfall_labor_retention", self.employment_shortfall_labor_retention, 1.0),
            ("employment_shortfall_direct_labor_floor", self.employment_shortfall_direct_labor_floor, 0.60),
            ("employment_shortfall_public_jobs", self.employment_shortfall_public_jobs, 0.25),
            ("labor_dispute_labor_loss_scale", self.labor_dispute_labor_loss_scale, 1.0),
            ("wage_share_target", self.wage_share_target, 1.0),
            ("wage_share_adjustment", self.wage_share_adjustment, 0.5),
            ("monetary_helicopter_rate", self.monetary_helicopter_rate, 0.5),
            ("inflation_expectation_weight", self.inflation_expectation_weight, 1.0),
            ("price_inflation_indexation", self.price_inflation_indexation, 1.0),
            ("firm_credit_to_gdp_limit", self.firm_credit_to_gdp_limit, 10.0),
            ("interfirm_cash_pool_share", self.interfirm_cash_pool_share, 1.0),
            ("bohn_fiscal_feedback", self.bohn_fiscal_feedback, 1.0),
            ("government_debt_target", self.government_debt_target, 2.0),
            ("wage_floor_fraction", self.wage_floor_fraction, 1.0),
            ("bargaining_coverage", self.bargaining_coverage, 1.0),
        ] {
            if !(0.0..=max).contains(&value) {
                return Err(format!("{field} must be finite and in [0, {max}]"));
            }
        }
        if self.payroll_inventory_advance_rate.is_some_and(|rate| !(0.0..=0.65).contains(&rate)) {
            return Err("payroll_inventory_advance_rate must be finite and in [0, 0.65]".into());
        }
        if let Some(matching) = self.labor_market_matching { matching.validate()?; }
        if let Some(capital) = self.capital_settlement { capital.validate()?; }
        if self.payroll_loan_maturity_months > 120 {
            return Err("payroll_loan_maturity_months must be in [0, 120]".into());
        }
        if self.payroll_loan_maturity_months > 0 && !self.asset_based_payroll_credit {
            return Err("payroll_loan_maturity_months requires asset_based_payroll_credit".into());
        }
        if let Some(refinancing) = self.credit_refinancing {
            refinancing.validate()?;
            if self.payroll_loan_maturity_months == 0 {
                return Err("credit_refinancing requires a positive payroll loan maturity".into());
            }
        }
        if let Some(transition) = self.startup_credit_wage_transition {
            if transition.months == 0 {
                return Err("startup_credit_wage_transition.months must be positive".into());
            }
            if !(0.0..=10.0).contains(&transition.initial_firm_credit_to_gdp_limit)
                || transition.initial_firm_credit_to_gdp_limit == 0.0
                || self.firm_credit_to_gdp_limit == 0.0
            {
                return Err("startup_credit_wage_transition requires initial and long-run credit caps in (0, 10]".into());
            }
            if !(0.0..=1.0).contains(&transition.initial_wage_share_target) {
                return Err("startup_credit_wage_transition.initial_wage_share_target must be in [0, 1]".into());
            }
        }
        if let Some(rate) = self.unemployment_insurance_replacement_rate {
            if !(0.0..=1.0).contains(&rate) {
                return Err("unemployment_insurance_replacement_rate must be finite and in [0, 1]".into());
            }
        }
        if !(0.20..=0.45).contains(&self.credit_target_gearing) {
            return Err("credit_target_gearing must be finite and in [0.20, 0.45]".into());
        }
        if let Some(lag) = self.policy_lag {
            lag.validate()?;
        }

        let mut warnings = Vec::new();
        if self.price_regime == PriceRegime::LaborValueAnchored && self.labor_value_weight == 0.0 {
            warnings.push("labor_value_weight is zero, disabling the labor-value anchor".into());
        }
        if self.monetary_policy_rule == MonetaryPolicyRule::Taylor1993
            && self.nominal_anchor == NominalAnchor::PriceLevelTarget
        {
            warnings.push(
                "monetary_policy_rule = taylor1993 overrides nominal_anchor = price_level_target"
                    .into(),
            );
        }
        if (self.monetary_policy_rule == MonetaryPolicyRule::Taylor1993
            || matches!(
                self.nominal_anchor,
                NominalAnchor::InflationTarget | NominalAnchor::PriceLevelTarget
            ))
            && self.interest_rate_closure != InterestRateClosure::PolicyExogenous
        {
            warnings.push("monetary rule / nominal anchor overrides interest_rate_closure".into());
        }
        Ok(warnings)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhysicsPreset {
    Legacy,
    KeynesianSfc,
    Marxian,
    Dsge,
    Austrian,
    Ogas,
}

impl PhysicsPreset {
    pub const ALL: [Self; 6] = [
        Self::Legacy,
        Self::KeynesianSfc,
        Self::Marxian,
        Self::Dsge,
        Self::Austrian,
        Self::Ogas,
    ];

    pub const fn physics(self) -> WorldPhysics {
        let legacy = WorldPhysics::legacy();
        match self {
            Self::Legacy => {
                let mut enabled_legacy = legacy;
                enabled_legacy.task_reinstatement_feedback = 0.005;
                enabled_legacy.real_wage_norm_adjustment = 0.02;
                enabled_legacy
            }
            Self::KeynesianSfc => WorldPhysics {
                wage_regime: WageRegime::RigidSticky,
                price_regime: PriceRegime::CostPlusMarkup,
                tech_regime: TechRegime::SchumpeterianEndogenous,
                budget_constraint: BudgetConstraint::LegacyPolicyDriven,
                input_substitution_elasticity: 0.35,
                wage_inflation_indexation: 0.45,
                investment_utilization_sensitivity: 0.030,
                investment_profit_sensitivity: 0.035,
                investment_q_sensitivity: 0.012,
                replacement_cost_accounting: true,
                ..legacy
            },
            Self::Marxian => WorldPhysics {
                wage_regime: WageRegime::MarxianReserveArmy,
                price_regime: PriceRegime::LaborValueAnchored,
                bank_resolution_regime: BankResolutionRegime::InsolvencyWriteOffWithContagion,
                budget_constraint: BudgetConstraint::HardBudget,
                phillips_slope: 0.060,
                labor_value_weight: 0.65,
                input_substitution_elasticity: 0.15,
                wage_inflation_indexation: 0.85,
                grievance_diffusion: 0.25,
                investment_utilization_sensitivity: 0.020,
                investment_profit_sensitivity: 0.065,
                investment_q_sensitivity: 0.005,
                replacement_cost_accounting: true,
                task_reinstatement_feedback: 0.020,
                ..legacy
            },
            Self::Dsge => WorldPhysics {
                wage_regime: WageRegime::MarketClearing,
                price_regime: PriceRegime::FlexibleWalrasian,
                credit_regime: CreditRegime::ReserveConstrainedLoanableFunds,
                tech_regime: TechRegime::ExogenousTfp,
                budget_constraint: BudgetConstraint::HardBudget,
                monetary_policy_rule: MonetaryPolicyRule::Taylor1993,
                bohn_fiscal_feedback: 0.04,
                labor_supply_elasticity: 0.35,
                price_adjustment_speed: 0.25,
                input_substitution_elasticity: 1.2,
                external_finance_elasticity: 0.25,
                government_consumption_share: 0.10,
                investment_utilization_sensitivity: 0.015,
                investment_profit_sensitivity: 0.040,
                investment_q_sensitivity: 0.025,
                replacement_cost_accounting: true,
                ..legacy
            },
            Self::Austrian => WorldPhysics {
                wage_regime: WageRegime::MarketClearing,
                price_regime: PriceRegime::BrockHommes,
                credit_regime: CreditRegime::ReserveConstrainedLoanableFunds,
                bank_resolution_regime: BankResolutionRegime::InsolvencyWriteOffWithContagion,
                tech_regime: TechRegime::SchumpeterianEndogenous,
                budget_constraint: BudgetConstraint::HardBudget,
                interest_rate_closure: InterestRateClosure::LoanableFundsClearing,
                interest_clearing_sensitivity: 0.025,
                nominal_anchor: NominalAnchor::MonetaryAggregateRule,
                money_growth_target: 0.04,
                price_adjustment_speed: 0.25,
                brock_hommes_beta: 4.0,
                input_substitution_elasticity: 0.8,
                external_finance_elasticity: 1.3,
                investment_utilization_sensitivity: 0.015,
                investment_profit_sensitivity: 0.045,
                investment_q_sensitivity: 0.020,
                replacement_cost_accounting: true,
                ..legacy
            },
            Self::Ogas => WorldPhysics {
                wage_regime: WageRegime::RigidSticky,
                price_regime: PriceRegime::Administered,
                credit_regime: CreditRegime::StateQuotaPriority,
                budget_constraint: BudgetConstraint::SoftBudgetWithMonetaryBackstop,
                government_consumption_share: 0.18,
                replacement_cost_accounting: true,
                ..legacy
            },
        }
    }
}

/// Partial economic closures that can be changed within an existing world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EconomicSchool {
    PostKeynesianSfc,
    MarxianDistribution,
    FlexiblePriceNeoclassical,
    HeterogeneousExpectations,
}

impl EconomicSchool {
    pub const ALL: [Self; 4] = [
        Self::PostKeynesianSfc, Self::MarxianDistribution,
        Self::FlexiblePriceNeoclassical, Self::HeterogeneousExpectations,
    ];

    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::PostKeynesianSfc => "后凯恩斯主义 · 存量流量一致",
            Self::MarxianDistribution => "政治经济学 · 就业与分配",
            Self::FlexiblePriceNeoclassical => "新古典 · 灵活价格对照",
            Self::HeterogeneousExpectations => "行为金融 · 异质预期",
        }
    }

    pub const fn mechanism_zh(self) -> &'static str {
        match self {
            Self::PostKeynesianSfc => "黏性工资与成本加成定价，内生银行信贷，需求/盈利权衡投资与金融脆弱性。",
            Self::MarxianDistribution => "产业后备军与议价决定工资，MELT 劳动价值锚参与定价，利润率驱动积累与技术更替，硬预算清算。",
            Self::FlexiblePriceNeoclassical => "灵活价格与工资出清，弹性劳动供给，Taylor 规则与 Bohn 财政约束，银行放贷受准备金约束。",
            Self::HeterogeneousExpectations => "基本面与趋势预测按历史收益切换，市场动量传入部门报价，强金融加速器与硬预算破产传染。",
        }
    }

    /// Configure the core theoretical closure equations (wage, price, credit,
    /// investment, budget/insolvency and macro-rule parameters) while preserving
    /// institutional settlement layers (labor matching, capital settlement, policy lags).
    pub fn configure(self, world: &mut WorldPhysics) {
        let template = match self {
            Self::PostKeynesianSfc => PhysicsPreset::KeynesianSfc,
            Self::MarxianDistribution => PhysicsPreset::Marxian,
            Self::FlexiblePriceNeoclassical => PhysicsPreset::Dsge,
            Self::HeterogeneousExpectations => PhysicsPreset::Austrian,
        }.physics();
        world.wage_regime = template.wage_regime;
        world.price_regime = template.price_regime;
        world.credit_regime = template.credit_regime;
        world.bank_resolution_regime = template.bank_resolution_regime;
        world.tech_regime = template.tech_regime;
        world.budget_constraint = template.budget_constraint;
        world.phillips_slope = template.phillips_slope;
        world.input_substitution_elasticity = template.input_substitution_elasticity;
        world.price_adjustment_speed = template.price_adjustment_speed;
        world.labor_value_weight = template.labor_value_weight;
        world.brock_hommes_beta = template.brock_hommes_beta;
        world.external_finance_elasticity = template.external_finance_elasticity;
        world.investment_utilization_sensitivity = template.investment_utilization_sensitivity;
        world.investment_profit_sensitivity = template.investment_profit_sensitivity;
        world.investment_q_sensitivity = template.investment_q_sensitivity;
        world.task_reinstatement_feedback = template.task_reinstatement_feedback;
        world.replacement_cost_accounting = template.replacement_cost_accounting;
        world.labor_supply_elasticity = template.labor_supply_elasticity;
        world.bohn_fiscal_feedback = template.bohn_fiscal_feedback;
        match self {
            Self::PostKeynesianSfc => {
                // Keep optional reality-anchored nominal/wage-share layers intact
                // while clearing incompatible neoclassical/loanable-funds rate rules.
                world.monetary_policy_rule = MonetaryPolicyRule::None;
                world.interest_rate_closure = InterestRateClosure::PolicyExogenous;
                world.interest_clearing_sensitivity = 0.0;
            }
            Self::MarxianDistribution => {
                world.monetary_policy_rule = MonetaryPolicyRule::None;
                world.interest_rate_closure = InterestRateClosure::PolicyExogenous;
                world.interest_clearing_sensitivity = 0.0;
                // Endogenous reserve-army distribution should not be pinned by an external wage-share anchor.
                world.wage_share_adjustment = 0.0;
            }
            Self::FlexiblePriceNeoclassical => {
                world.monetary_policy_rule = template.monetary_policy_rule;
                world.interest_rate_closure = InterestRateClosure::PolicyExogenous;
                world.interest_clearing_sensitivity = 0.0;
                world.wage_share_adjustment = 0.0;
                if world.nominal_anchor == NominalAnchor::PriceLevelTarget {
                    world.nominal_anchor = NominalAnchor::InflationTarget;
                }
            }
            Self::HeterogeneousExpectations => {
                // Behavioral-finance closure focuses on Brock-Hommes expectations,
                // BGG financial accelerator and hard-budget insolvency contagion without
                // bundling an unrelated monetary-aggregate or Taylor rule.
                world.monetary_policy_rule = MonetaryPolicyRule::None;
                world.interest_rate_closure = InterestRateClosure::PolicyExogenous;
                world.interest_clearing_sensitivity = 0.0;
                world.wage_share_adjustment = 0.0;
            }
        }
    }

    /// Derive the label from the active equations, including after loading a save.
    pub fn matching(world: &WorldPhysics) -> Option<Self> {
        Self::ALL.into_iter().find(|school| {
            let mut candidate = world.clone();
            school.configure(&mut candidate);
            candidate == *world
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_validates_and_conflicts_are_rejected() {
        for preset in PhysicsPreset::ALL {
            assert!(preset.physics().validate_physics().unwrap().is_empty());
        }
        let mut physics = PhysicsPreset::Dsge.physics();
        physics.payroll_loan_maturity_months = 3;
        assert!(
            physics
                .validate_physics()
                .unwrap_err()
                .contains("payroll_loan_maturity_months")
        );
        physics.payroll_loan_maturity_months = 0;
        physics.phillips_slope = f64::NAN;
        assert!(
            physics
                .validate_physics()
                .unwrap_err()
                .contains("phillips_slope")
        );
    }

    #[test]
    fn switching_economic_school_from_ogas_validates() {
        for school in EconomicSchool::ALL {
            let mut physics = PhysicsPreset::Ogas.physics();
            school.configure(&mut physics);
            assert!(
                physics.validate_physics().is_ok(),
                "{school:?} failed to validate when applied on top of Ogas"
            );
        }
    }

    #[test]
    fn overridden_rate_rules_emit_non_blocking_warnings() {
        let mut taylor_vs_plt = WorldPhysics::legacy();
        taylor_vs_plt.monetary_policy_rule = MonetaryPolicyRule::Taylor1993;
        taylor_vs_plt.nominal_anchor = NominalAnchor::PriceLevelTarget;
        let warnings = taylor_vs_plt.validate_physics().unwrap();
        assert!(warnings.iter().any(|w| w.contains("price_level_target")));

        let mut anchor_vs_closure = WorldPhysics::legacy();
        anchor_vs_closure.nominal_anchor = NominalAnchor::InflationTarget;
        anchor_vs_closure.interest_rate_closure = InterestRateClosure::LoanableFundsClearing;
        let warnings = anchor_vs_closure.validate_physics().unwrap();
        assert!(warnings.iter().any(|w| w.contains("interest_rate_closure")));
    }

    #[test]
    fn schema_one_saves_without_new_macro_knobs_keep_compatible_defaults() {
        let mut saved = serde_json::to_value(WorldPhysics::legacy()).unwrap();
        let object = saved.as_object_mut().unwrap();
        for key in ["normal_capacity_utilization", "investment_utilization_sensitivity",
            "investment_profit_sensitivity", "investment_q_sensitivity", "investment_adjustment_speed",
            "demographic_regime", "interest_rate_closure", "nominal_anchor",
            "monetary_policy_rule", "bohn_fiscal_feedback", "government_debt_target",
            "unemployment_insurance_replacement_rate", "wage_floor_fraction", "bargaining_coverage",
            "interest_clearing_sensitivity", "natural_rate_adjustment", "inflation_target",
            "target_inflation_expectations",
            "output_gap_weight", "money_growth_target", "price_level_band", "labor_supply_elasticity",
            "credit_demand_anchor", "credit_target_gearing", "firm_credit_to_gdp_limit",
            "interfirm_cash_pool_share",
            "market_volatility_scale", "market_news_jump_intensity", "market_volatility_clustering",
            "monetary_helicopter_rate", "inflation_expectation_weight", "price_inflation_indexation"] { object.remove(key); }
        object.remove("task_reinstatement_feedback");
        object.remove("real_wage_norm_adjustment");
        for key in ["employment_shortfall_output_feedback", "employment_shortfall_labor_intensity",
            "employment_shortfall_labor_retention", "employment_shortfall_direct_labor_floor",
            "employment_shortfall_public_jobs", "labor_dispute_labor_loss_scale",
            "wage_share_target", "wage_share_adjustment"] { object.remove(key); }
        let restored: WorldPhysics = serde_json::from_value(saved).unwrap();
        assert_eq!(restored, WorldPhysics::legacy());
    }

    #[test]
    fn nominal_dynamics_are_opt_in_and_validate_their_ranges() {
        for physics in std::iter::once(WorldPhysics::legacy())
            .chain(PhysicsPreset::ALL.map(PhysicsPreset::physics))
        {
            assert_eq!(physics.monetary_helicopter_rate, 0.0);
            assert_eq!(physics.inflation_expectation_weight, 0.0);
            assert_eq!(physics.price_inflation_indexation, 0.0);
        }

        for (field, max) in [
            ("monetary_helicopter_rate", 0.5),
            ("inflation_expectation_weight", 1.0),
            ("price_inflation_indexation", 1.0),
        ] {
            let defaults = serde_json::to_value(WorldPhysics::default()).unwrap();
            for invalid in [-0.01, max + 0.01] {
                let mut value = defaults.clone();
                value[field] = serde_json::json!(invalid);
                let physics: WorldPhysics = serde_json::from_value(value).unwrap();
                assert!(physics.validate_physics().unwrap_err().contains(field));
            }
        }
    }

    #[test]
    fn macro_closure_defaults_serde_and_bounds_are_explicit() {
        let defaults = WorldPhysics::legacy();
        assert_eq!(defaults.interest_rate_closure, InterestRateClosure::PolicyExogenous);
        assert_eq!(defaults.nominal_anchor, NominalAnchor::EndogenousCredit);
        assert_eq!(defaults.monetary_policy_rule, MonetaryPolicyRule::None);
        assert_eq!(defaults.bohn_fiscal_feedback, 0.0);
        assert_eq!(defaults.government_debt_target, 0.60);
        assert_eq!(defaults.unemployment_insurance_replacement_rate, None);
        assert_eq!(defaults.wage_floor_fraction, 0.0);
        assert_eq!(defaults.bargaining_coverage, 1.0);
        assert_eq!(defaults.inflation_target, 0.02);
        assert_eq!(defaults.output_gap_weight, 0.5);
        assert_eq!(defaults.money_growth_target, 0.05);
        assert_eq!(defaults.price_level_band, 0.02);
        assert_eq!(defaults.credit_demand_anchor, CreditDemandAnchor::On);
        assert_eq!(defaults.credit_target_gearing, 0.30);
        assert_eq!(defaults.firm_credit_to_gdp_limit, 0.0);
        for preset in PhysicsPreset::ALL {
            assert_eq!(preset.physics().interfirm_cash_pool_share, 0.0);
        }
        assert_eq!(defaults.interfirm_cash_pool_share, 0.0);
        let mut full_pool = defaults.clone();
        full_pool.interfirm_cash_pool_share = 1.0;
        assert!(full_pool.validate_physics().is_ok());
        assert_eq!(defaults.task_reinstatement_feedback, 0.0);
        assert_eq!(defaults.real_wage_norm_adjustment, 0.0);
        assert_eq!(defaults.employment_shortfall_output_feedback, 0.0);
        assert_eq!(defaults.employment_shortfall_labor_intensity, 0.0);
        assert_eq!(defaults.employment_shortfall_labor_retention, 0.0);
        assert_eq!(defaults.employment_shortfall_direct_labor_floor, 0.0);
        assert_eq!(defaults.employment_shortfall_public_jobs, 0.0);
        let active_legacy = PhysicsPreset::Legacy.physics();
        assert_eq!(active_legacy.task_reinstatement_feedback, 0.005);
        assert_eq!(active_legacy.real_wage_norm_adjustment, 0.02);
        assert_eq!(PhysicsPreset::Marxian.physics().task_reinstatement_feedback, 0.020);
        assert_eq!(PhysicsPreset::Marxian.physics().real_wage_norm_adjustment, 0.0);
        for preset in [PhysicsPreset::KeynesianSfc, PhysicsPreset::Dsge, PhysicsPreset::Austrian, PhysicsPreset::Ogas] {
            assert_eq!(preset.physics().task_reinstatement_feedback, 0.0, "{preset:?} stays neutral");
            assert_eq!(preset.physics().real_wage_norm_adjustment, 0.0, "{preset:?} stays neutral");
        }
        let value = serde_json::to_value(&defaults).unwrap();
        let restored: WorldPhysics = serde_json::from_value(value).unwrap();
        assert_eq!(restored, defaults);
        for (field, value) in [
            ("interest_clearing_sensitivity", 5.01),
            ("natural_rate_adjustment", f64::NAN),
            ("inflation_target", -0.01),
            ("output_gap_weight", 2.01),
            ("money_growth_target", 0.31),
            ("price_level_band", 0.21),
            ("labor_supply_elasticity", -0.01),
            ("credit_target_gearing", 0.19),
            ("firm_credit_to_gdp_limit", 10.01),
            ("firm_credit_to_gdp_limit", f64::NAN),
            ("interfirm_cash_pool_share", -0.01),
            ("interfirm_cash_pool_share", 1.01),
            ("interfirm_cash_pool_share", f64::NAN),
            ("bohn_fiscal_feedback", f64::NAN),
            ("government_debt_target", 2.01),
            ("wage_floor_fraction", 1.01),
            ("bargaining_coverage", -0.01),
            ("task_reinstatement_feedback", 1.01),
            ("real_wage_norm_adjustment", f64::NAN),
            ("employment_shortfall_output_feedback", 1.01),
            ("employment_shortfall_labor_intensity", -0.01),
            ("employment_shortfall_labor_retention", f64::NAN),
            ("employment_shortfall_direct_labor_floor", 0.61),
            ("employment_shortfall_public_jobs", 0.26),
        ] {
            let mut physics = defaults.clone();
            match field {
                "interest_clearing_sensitivity" => physics.interest_clearing_sensitivity = value,
                "natural_rate_adjustment" => physics.natural_rate_adjustment = value,
                "inflation_target" => physics.inflation_target = value,
                "output_gap_weight" => physics.output_gap_weight = value,
                "money_growth_target" => physics.money_growth_target = value,
                "price_level_band" => physics.price_level_band = value,
                "labor_supply_elasticity" => physics.labor_supply_elasticity = value,
                "credit_target_gearing" => physics.credit_target_gearing = value,
                "firm_credit_to_gdp_limit" => physics.firm_credit_to_gdp_limit = value,
                "interfirm_cash_pool_share" => physics.interfirm_cash_pool_share = value,
                "bohn_fiscal_feedback" => physics.bohn_fiscal_feedback = value,
                "government_debt_target" => physics.government_debt_target = value,
                "wage_floor_fraction" => physics.wage_floor_fraction = value,
                "bargaining_coverage" => physics.bargaining_coverage = value,
                "task_reinstatement_feedback" => physics.task_reinstatement_feedback = value,
                "real_wage_norm_adjustment" => physics.real_wage_norm_adjustment = value,
                "employment_shortfall_output_feedback" => physics.employment_shortfall_output_feedback = value,
                "employment_shortfall_labor_intensity" => physics.employment_shortfall_labor_intensity = value,
                "employment_shortfall_labor_retention" => physics.employment_shortfall_labor_retention = value,
                "employment_shortfall_direct_labor_floor" => physics.employment_shortfall_direct_labor_floor = value,
                "employment_shortfall_public_jobs" => physics.employment_shortfall_public_jobs = value,
                _ => unreachable!(),
            }
            assert!(physics.validate_physics().unwrap_err().contains(field));
        }
        for invalid in [-0.01, 1.01, f64::NAN] {
            let mut physics = defaults.clone();
            physics.unemployment_insurance_replacement_rate = Some(invalid);
            assert!(physics.validate_physics().unwrap_err().contains("unemployment_insurance_replacement_rate"));
        }
        let mut legacy_json = serde_json::to_value(&defaults).unwrap();
        for key in ["interest_rate_closure", "nominal_anchor", "monetary_policy_rule",
            "bohn_fiscal_feedback", "government_debt_target", "unemployment_insurance_replacement_rate",
            "wage_floor_fraction", "bargaining_coverage", "interest_clearing_sensitivity",
            "natural_rate_adjustment", "inflation_target", "output_gap_weight", "money_growth_target",
            "price_level_band", "labor_supply_elasticity", "credit_demand_anchor", "credit_target_gearing",
            "firm_credit_to_gdp_limit", "interfirm_cash_pool_share"] {
            legacy_json.as_object_mut().unwrap().remove(key);
        }
        legacy_json.as_object_mut().unwrap().remove("task_reinstatement_feedback");
        legacy_json.as_object_mut().unwrap().remove("real_wage_norm_adjustment");
        for key in ["employment_shortfall_output_feedback", "employment_shortfall_labor_intensity",
            "employment_shortfall_labor_retention", "employment_shortfall_direct_labor_floor",
            "employment_shortfall_public_jobs", "labor_dispute_labor_loss_scale",
            "wage_share_target", "wage_share_adjustment"] { legacy_json.as_object_mut().unwrap().remove(key); }
        let loaded: WorldPhysics = serde_json::from_value(legacy_json).unwrap();
        assert_eq!(loaded, defaults);
        assert_eq!(defaults.policy_lag, Some(crate::policy_lag::PolicyLagProfile::realistic()));
        let mut invalid_lag = defaults.clone();
        let mut profile = crate::policy_lag::PolicyLagProfile::realistic();
        profile.public_investment.delay_months = 25;
        invalid_lag.policy_lag = Some(profile);
        assert!(invalid_lag.validate_physics().unwrap_err().contains("delay_months"));
    }

    #[test]
    fn political_economy_school_labels_and_matching_preserve_compatibility() {
        assert_eq!(
            EconomicSchool::MarxianDistribution.label_zh(),
            "政治经济学 · 就业与分配"
        );
        for school in EconomicSchool::ALL {
            assert!(!school.label_zh().contains("\u{9a6c}\u{514b}\u{601d}"));
            assert!(!school.mechanism_zh().contains("\u{9a6c}\u{514b}\u{601d}"));
        }
        assert_eq!(
            EconomicSchool::matching(&PhysicsPreset::Marxian.physics()),
            Some(EconomicSchool::MarxianDistribution)
        );
        assert_eq!(
            EconomicSchool::matching(
                &crate::preset_suite::PresetSuite::by_id("reality_anchored")
                    .unwrap()
                    .physics
            ),
            Some(EconomicSchool::PostKeynesianSfc)
        );
        assert_eq!(
            EconomicSchool::matching(
                &crate::preset_suite::PresetSuite::by_id("reality_policy_candidate")
                    .unwrap()
                    .physics
            ),
            Some(EconomicSchool::PostKeynesianSfc)
        );
        assert_eq!(
            EconomicSchool::matching(&PhysicsPreset::Dsge.physics()),
            Some(EconomicSchool::FlexiblePriceNeoclassical)
        );
        // Switching any of the 4 schools on top of reality_policy_candidate must validate
        // with zero warnings and round-trip cleanly through EconomicSchool::matching.
        let candidate_base = crate::preset_suite::PresetSuite::by_id("reality_policy_candidate")
            .unwrap()
            .physics;
        for school in EconomicSchool::ALL {
            let mut switched = candidate_base.clone();
            school.configure(&mut switched);
            assert!(
                switched.validate_physics().unwrap().is_empty(),
                "{school:?} emitted warnings when applied to reality_policy_candidate"
            );
            assert_eq!(
                EconomicSchool::matching(&switched),
                Some(school),
                "{school:?} failed to round-trip matching after configure"
            );
        }
    }
}
