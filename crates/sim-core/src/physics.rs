pub use crate::policy::CreditRegime;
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
    pub price_adjustment_speed: f64,
    pub labor_value_weight: f64,
    pub brock_hommes_beta: f64,
    pub inventory_lag: f64,
    pub hard_rationing: bool,
    /// CES elasticity among intermediate inputs. Zero is fixed-proportions Leontief.
    #[serde(default)]
    pub input_substitution_elasticity: f64,
    /// Average normal markup over prime costs in the Kaleckian price closure.
    #[serde(default = "normal_markup")]
    pub cost_markup: f64,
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
            price_adjustment_speed: 0.12,
            labor_value_weight: 0.0,
            brock_hommes_beta: 1.0,
            inventory_lag: 0.25,
            hard_rationing: false,
            input_substitution_elasticity: 0.0,
            cost_markup: normal_markup(),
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
        }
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
            ("inventory_lag", self.inventory_lag, 1.0),
            (
                "input_substitution_elasticity",
                self.input_substitution_elasticity,
                2.0,
            ),
            ("cost_markup", self.cost_markup, 1.0),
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
        ] {
            if !(0.0..=max).contains(&value) {
                return Err(format!("{field} must be finite and in [0, {max}]"));
            }
        }
        if self.hard_rationing
            && (self.price_regime == PriceRegime::FlexibleWalrasian
                || self.wage_regime == WageRegime::MarketClearing)
        {
            return Err("hard_rationing is incompatible with market clearing".into());
        }

        let mut warnings = Vec::new();
        if self.price_regime == PriceRegime::LaborValueAnchored && self.labor_value_weight == 0.0 {
            warnings.push("labor_value_weight is zero, disabling the labor-value anchor".into());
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
            Self::Legacy => legacy,
            Self::KeynesianSfc => WorldPhysics {
                wage_regime: WageRegime::RigidSticky,
                price_regime: PriceRegime::CostPlusMarkup,
                tech_regime: TechRegime::SchumpeterianEndogenous,
                budget_constraint: BudgetConstraint::SoftBudgetWithMonetaryBackstop,
                input_substitution_elasticity: 0.35,
                wage_inflation_indexation: 0.45,
                ..legacy
            },
            Self::Marxian => WorldPhysics {
                wage_regime: WageRegime::MarxianReserveArmy,
                price_regime: PriceRegime::LaborValueAnchored,
                bank_resolution_regime: BankResolutionRegime::InsolvencyWriteOffWithContagion,
                budget_constraint: BudgetConstraint::HardBudget,
                labor_value_weight: 0.65,
                wage_inflation_indexation: 0.5,
                grievance_diffusion: 0.25,
                ..legacy
            },
            Self::Dsge => WorldPhysics {
                wage_regime: WageRegime::MarketClearing,
                price_regime: PriceRegime::FlexibleWalrasian,
                credit_regime: CreditRegime::ReserveConstrainedLoanableFunds,
                tech_regime: TechRegime::ExogenousTfp,
                budget_constraint: BudgetConstraint::HardBudget,
                price_adjustment_speed: 0.45,
                input_substitution_elasticity: 1.2,
                external_finance_elasticity: 0.25,
                government_consumption_share: 0.10,
                ..legacy
            },
            Self::Austrian => WorldPhysics {
                wage_regime: WageRegime::MarketClearing,
                price_regime: PriceRegime::BrockHommes,
                credit_regime: CreditRegime::ReserveConstrainedLoanableFunds,
                bank_resolution_regime: BankResolutionRegime::InsolvencyWriteOffWithContagion,
                tech_regime: TechRegime::SchumpeterianEndogenous,
                budget_constraint: BudgetConstraint::HardBudget,
                price_adjustment_speed: 0.30,
                brock_hommes_beta: 4.0,
                input_substitution_elasticity: 0.8,
                external_finance_elasticity: 1.3,
                ..legacy
            },
            Self::Ogas => WorldPhysics {
                wage_regime: WageRegime::RigidSticky,
                price_regime: PriceRegime::Administered,
                credit_regime: CreditRegime::StateQuotaPriority,
                budget_constraint: BudgetConstraint::SoftBudgetWithMonetaryBackstop,
                hard_rationing: true,
                government_consumption_share: 0.18,
                ..legacy
            },
        }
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
        physics.hard_rationing = true;
        assert!(
            physics
                .validate_physics()
                .unwrap_err()
                .contains("hard_rationing")
        );
        physics.hard_rationing = false;
        physics.phillips_slope = f64::NAN;
        assert!(
            physics
                .validate_physics()
                .unwrap_err()
                .contains("phillips_slope")
        );
    }

    #[test]
    fn schema_one_saves_without_new_macro_knobs_keep_compatible_defaults() {
        let mut saved = serde_json::to_value(WorldPhysics::legacy()).unwrap();
        let object = saved.as_object_mut().unwrap();
        for key in ["normal_capacity_utilization", "investment_utilization_sensitivity",
            "investment_profit_sensitivity", "investment_q_sensitivity", "investment_adjustment_speed",
            "demographic_regime"] { object.remove(key); }
        let restored: WorldPhysics = serde_json::from_value(saved).unwrap();
        assert_eq!(restored, WorldPhysics::legacy());
    }
}
