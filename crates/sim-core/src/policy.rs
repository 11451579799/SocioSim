use crate::sectors::NUM_SECTORS;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum CreditRegime {
    #[default]
    EndogenousDepositCreation,
    /// New advances also require reserve headroom funded by the bank's own assets.
    ReserveConstrainedLoanableFunds,
    /// Reserves a share of each wage settlement's credit capacity for necessity sectors.
    StateQuotaPriority,
}

/// Governance rules carried by a world independently of its wage and price model.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InstitutionalRules {
    pub collective_rent_sharing: f64,
}

impl InstitutionalRules {
    pub fn validate(self) -> Result<(), String> {
        if !(0.0..=1.0).contains(&self.collective_rent_sharing) {
            return Err("collective_rent_sharing must be finite and in [0, 1]".into());
        }
        Ok(())
    }
}

/// Continuous policy and institutional instruments available to decision makers.
/// Derives `JsonSchema` so `sim-pomdp` validates every LLM / MCP tool call via `jsonschema 0.63`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PolicyPrimitives {
    pub admin_price_weight: [f64; NUM_SECTORS],
    pub guided_price: [f64; NUM_SECTORS],
    pub rationing_weight: [f64; NUM_SECTORS],
    pub price_band_limit: f64,
    pub bailout_rate: [f64; NUM_SECTORS],
    pub bankruptcy_equity_threshold: f64,
    pub policy_credit_quota: f64,
    pub share_capital: f64,
    pub share_labor: f64,
    pub share_state: f64,
    pub workplace_democracy: f64,
    pub income_tax_base: f64,
    pub income_tax_progressivity: f64,
    pub corp_tax_rate: f64,
    pub vat_rate: f64,
    pub carbon_tax_rate: f64,
    pub welfare_transfer_share: f64,
    pub public_investment_share: f64,
    pub policy_interest_rate: f64,
    pub reserve_requirement: f64,
    pub car_minimum: f64,
    pub lcr_minimum: f64,
    pub stock_market_openness: f64,
    pub lolr_facility_cap: f64,
    pub centralization_degree: f64,
    pub telemetry_investment: f64,
    pub audit_probability: f64,
    pub audit_penalty_mult: f64,
    pub ratchet_coefficient: f64,
    pub whistleblower_bounty: f64,
}

impl Default for PolicyPrimitives {
    fn default() -> Self {
        Self {
            admin_price_weight: [0.05; NUM_SECTORS],
            guided_price: [1.0; NUM_SECTORS],
            rationing_weight: [0.0; NUM_SECTORS],
            price_band_limit: 0.15,
            bailout_rate: [0.05; NUM_SECTORS],
            bankruptcy_equity_threshold: -0.05,
            policy_credit_quota: 0.10,
            share_capital: 0.65,
            share_labor: 0.20,
            share_state: 0.15,
            workplace_democracy: 0.25,
            income_tax_base: 0.15,
            income_tax_progressivity: 0.15,
            corp_tax_rate: 0.22,
            vat_rate: 0.08,
            carbon_tax_rate: 0.02,
            welfare_transfer_share: 0.06,
            public_investment_share: 0.16,
            policy_interest_rate: 0.035,
            reserve_requirement: 0.10,
            car_minimum: 0.08,
            lcr_minimum: 0.15,
            stock_market_openness: 0.85,
            lolr_facility_cap: 0.25,
            centralization_degree: 0.45,
            telemetry_investment: 0.005,
            audit_probability: 0.15,
            audit_penalty_mult: 2.5,
            ratchet_coefficient: 0.15,
            whistleblower_bounty: 0.01,
        }
    }
}

impl PolicyPrimitives {
    pub fn sanitize(&mut self) {
        for s in 0..NUM_SECTORS {
            self.admin_price_weight[s] = self.admin_price_weight[s].clamp(0.0, 1.0);
            self.guided_price[s] = self.guided_price[s].clamp(0.05, 50.0);
            self.rationing_weight[s] = self.rationing_weight[s].clamp(0.0, 1.0);
            self.bailout_rate[s] = self.bailout_rate[s].clamp(0.0, 1.0);
        }
        self.price_band_limit = self.price_band_limit.clamp(0.01, 1.0);
        self.bankruptcy_equity_threshold = self.bankruptcy_equity_threshold.clamp(-0.5, 0.2);
        self.policy_credit_quota = self.policy_credit_quota.clamp(0.0, 1.0);

        self.share_capital = self.share_capital.max(0.0);
        self.share_labor = self.share_labor.max(0.0);
        self.share_state = self.share_state.max(0.0);
        let sum = self.share_capital + self.share_labor + self.share_state;
        if sum > 1e-9 {
            self.share_capital /= sum;
            self.share_labor /= sum;
            self.share_state /= sum;
        } else {
            self.share_capital = 0.5;
            self.share_labor = 0.25;
            self.share_state = 0.25;
        }

        self.workplace_democracy = self.workplace_democracy.clamp(0.0, 1.0);
        self.income_tax_base = self.income_tax_base.clamp(0.0, 0.65);
        self.income_tax_progressivity = self.income_tax_progressivity.clamp(0.0, 0.50);
        self.corp_tax_rate = self.corp_tax_rate.clamp(0.0, 0.60);
        self.vat_rate = self.vat_rate.clamp(0.0, 0.35);
        self.carbon_tax_rate = self.carbon_tax_rate.clamp(0.0, 0.30);
        self.welfare_transfer_share = self.welfare_transfer_share.clamp(0.0, 0.25);
        self.public_investment_share = self.public_investment_share.clamp(0.05, 0.50);
        self.policy_interest_rate = self.policy_interest_rate.clamp(0.0, 0.25);
        self.reserve_requirement = self.reserve_requirement.clamp(0.02, 0.40);
        self.car_minimum = self.car_minimum.clamp(0.04, 0.25);
        self.lcr_minimum = self.lcr_minimum.clamp(0.05, 0.50);
        self.stock_market_openness = self.stock_market_openness.clamp(0.0, 1.0);
        self.lolr_facility_cap = self.lolr_facility_cap.clamp(0.0, 1.0);
        self.centralization_degree = self.centralization_degree.clamp(0.0, 1.0);
        self.telemetry_investment = self.telemetry_investment.clamp(0.0, 0.08);
        self.audit_probability = self.audit_probability.clamp(0.0, 1.0);
        self.audit_penalty_mult = self.audit_penalty_mult.clamp(0.5, 10.0);
        self.ratchet_coefficient = self.ratchet_coefficient.clamp(0.0, 1.0);
        self.whistleblower_bounty = self.whistleblower_bounty.clamp(0.0, 0.10);
    }

    pub fn mean_admin_price(&self) -> f64 {
        self.admin_price_weight.iter().sum::<f64>() / NUM_SECTORS as f64
    }

    pub fn mean_rationing(&self) -> f64 {
        self.rationing_weight.iter().sum::<f64>() / NUM_SECTORS as f64
    }

    pub fn mean_bailout(&self) -> f64 {
        self.bailout_rate.iter().sum::<f64>() / NUM_SECTORS as f64
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct InstitutionalCosts {
    pub reform_fiscal_cost_share: f64,
    pub disorganization_multiplier: f64,
    pub admin_labor_share: f64,
    pub market_transaction_drag: f64,
    pub local_fragmentation_drag: f64,
    pub ogas_energy_overhead: f64,
}

pub fn compute_institutional_costs(
    prev: &PolicyPrimitives,
    curr: &PolicyPrimitives,
    enable_reform_costs: bool,
) -> InstitutionalCosts {
    let mut reform_fiscal_cost_share = 0.0;
    let mut disorganization_multiplier = 1.0;

    if enable_reform_costs {
        let d_alpha = curr.mean_admin_price() - prev.mean_admin_price();
        let d_rho = curr.mean_rationing() - prev.mean_rationing();
        let d_beta = curr.mean_bailout() - prev.mean_bailout();
        let d_state = curr.share_state - prev.share_state;
        let d_dem = curr.workplace_democracy - prev.workplace_democracy;
        let d_cent = curr.centralization_degree - prev.centralization_degree;
        let d_mkt = curr.stock_market_openness - prev.stock_market_openness;

        let quad = 0.14 * d_alpha.powi(2)
            + 0.16 * d_rho.powi(2)
            + 0.10 * d_beta.powi(2)
            + 0.18 * d_state.powi(2)
            + 0.08 * d_dem.powi(2)
            + 0.12 * d_cent.powi(2)
            + 0.08 * d_mkt.powi(2);

        let mut sunk = 0.0;
        for d in [d_alpha, d_rho, d_state, d_cent] {
            if d.abs() > 0.15 {
                sunk += 0.012;
            }
        }
        let l1 = d_alpha.abs() + d_rho.abs() + d_state.abs() + 0.5 * d_cent.abs();
        reform_fiscal_cost_share = (quad + sunk).min(0.18);
        disorganization_multiplier = (-0.42 * l1).exp().clamp(0.55, 1.0);
    }

    let plan_intensity = 0.5 * curr.mean_admin_price() + 0.5 * curr.mean_rationing();
    let market_intensity = (1.0 - plan_intensity).clamp(0.0, 1.0);
    let ogas_eff = 1.0 / (1.0 + 18.0 * curr.telemetry_investment);

    let admin_labor_share = (0.015
        + 0.11 * plan_intensity.powf(1.35) * (0.4 + 0.6 * curr.centralization_degree) * ogas_eff)
        .clamp(0.01, 0.18);
    let ogas_energy_overhead = 0.35 * curr.telemetry_investment;
    let market_transaction_drag = (0.01
        + 0.055 * market_intensity * (0.5 + 0.5 * curr.stock_market_openness))
        .clamp(0.005, 0.08);
    let local_autonomy = 1.0 - curr.centralization_degree;
    let local_fragmentation_drag = (0.03 * local_autonomy.powi(2)).clamp(0.0, 0.04);

    InstitutionalCosts {
        reform_fiscal_cost_share,
        disorganization_multiplier,
        admin_labor_share,
        market_transaction_drag,
        local_fragmentation_drag,
        ogas_energy_overhead,
    }
}
