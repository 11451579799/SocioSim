use crate::policy::PolicyPrimitives;
use crate::sectors::NUM_SECTORS;
use crate::spatial::SpatialEconomyGraph;
use petgraph::visit::EdgeRef;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PoliticsMetrics {
    pub grievance: f64,
    pub strike_labor_loss: f64,
    pub execution_fidelity: f64,
    pub social_stability_index: f64,
    pub policy_credibility: f64,
    pub narrative_hoarding: f64,
    pub narrative_bank_run: f64,
    pub elite_overproduction: f64,
}

/// Epstein (2002) grievance-driven strike/unrest dynamics + Turchin SDT elite stress +
/// Peters bureaucratic execution decay + Shiller SIR narrative contagion & policy credibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoliticsState {
    pub grievance: f64,
    pub policy_credibility: f64,
    pub narrative_hoarding: f64,
    pub narrative_bank_run: f64,
    pub guidance_inflation_target: Option<f64>,
    #[serde(default)]
    pub regional_grievance: Option<[f64; 5]>,
    #[serde(default)]
    pub regional_activity: Option<[f64; 5]>,
}

impl Default for PoliticsState {
    fn default() -> Self {
        Self {
            grievance: 0.12,
            policy_credibility: 0.78,
            narrative_hoarding: 0.04,
            narrative_bank_run: 0.02,
            guidance_inflation_target: None,
            regional_grievance: None,
            regional_activity: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PoliticsStepInput<'a> {
    pub policy: &'a PolicyPrimitives,
    pub unemployment_rate: f64,
    pub inflation_monthly: f64,
    pub shortage_ratio: f64,
    pub gov_debt_to_gdp_annual: f64,
    pub bank_lcr: f64,
    pub enabled: bool,
}

impl PoliticsState {
    pub fn issue_forward_guidance(&mut self, monthly_inflation_target: f64) {
        self.guidance_inflation_target = Some(monthly_inflation_target.clamp(-0.05, 0.25));
    }

    pub fn step(&mut self, input: PoliticsStepInput<'_>) -> PoliticsMetrics {
        self.step_internal(input, None, 1.0)
    }

    pub(crate) fn step_with_world(
        &mut self,
        input: PoliticsStepInput<'_>,
        spatial: &SpatialEconomyGraph,
        output: &[f64; NUM_SECTORS],
        diffusion: f64,
        labor_dispute_scale: f64,
    ) -> PoliticsMetrics {
        self.step_internal(
            input,
            Some((
                spatial,
                SpatialEconomyGraph::regional_activity(output),
                diffusion,
            )),
            labor_dispute_scale,
        )
    }

    fn step_internal(
        &mut self,
        input: PoliticsStepInput<'_>,
        world: Option<(&SpatialEconomyGraph, [f64; 5], f64)>,
        labor_dispute_scale: f64,
    ) -> PoliticsMetrics {
        let PoliticsStepInput {
            policy,
            unemployment_rate,
            inflation_monthly,
            shortage_ratio,
            gov_debt_to_gdp_annual,
            bank_lcr,
            enabled,
        } = input;
        if !enabled {
            return PoliticsMetrics {
                grievance: 0.0,
                strike_labor_loss: 0.0,
                execution_fidelity: 1.0,
                social_stability_index: 1.0,
                policy_credibility: self.policy_credibility,
                narrative_hoarding: 0.0,
                narrative_bank_run: 0.0,
                elite_overproduction: 0.0,
            };
        }

        // 0. Asymmetric Policy Credibility update (slow to build, fast to shatter)
        if let Some(promised) = self.guidance_inflation_target {
            let err = (inflation_monthly - promised).abs();
            if err < 0.008 {
                self.policy_credibility = (self.policy_credibility + 0.025).clamp(0.05, 1.0);
            } else {
                self.policy_credibility =
                    (self.policy_credibility - 0.12 * (err * 15.0).min(1.0)).clamp(0.05, 1.0);
            }
        } else {
            // Mild passive credibility drift based on price & job stability
            let calm =
                (1.0 - (inflation_monthly.abs() * 12.0 + unemployment_rate * 2.0)).clamp(-0.5, 0.5);
            self.policy_credibility = (self.policy_credibility + 0.004 * calm).clamp(0.10, 0.98);
        }

        // 1. Shiller SIR Narrative Contagion: hoarding panic & bank-run panic
        let hoarding_trigger = (inflation_monthly.max(0.0) * 14.0 + shortage_ratio * 2.5
            - 0.15 * self.policy_credibility)
            .max(0.0);
        let run_trigger = ((policy.lcr_minimum - bank_lcr).max(0.0) * 6.0
            + (gov_debt_to_gdp_annual - 1.2).max(0.0) * 0.25)
            * (1.15 - 0.5 * self.policy_credibility);
        self.narrative_hoarding =
            (0.78 * self.narrative_hoarding + 0.22 * hoarding_trigger).clamp(0.0, 0.85);
        self.narrative_bank_run =
            (0.80 * self.narrative_bank_run + 0.20 * run_trigger).clamp(0.0, 0.85);

        // 2. Turchin SDT Elite Overproduction & Fiscal Fragility
        let elite_overproduction = (0.10
            + 0.45 * (unemployment_rate - 0.06).max(0.0)
            + 0.15 * (gov_debt_to_gdp_annual - 0.8).max(0.0))
        .clamp(0.05, 0.90);

        // 3. Aggregate projection of Epstein (2002): hardship times perceived
        // illegitimacy, with activation net of deterrence and across neighbors.
        let hardship =
            1.6 * unemployment_rate + 2.2 * inflation_monthly.abs() + 2.5 * shortage_ratio;
        let distributive_tension = 0.35 * (1.0 - policy.share_labor) + 0.15 * elite_overproduction;
        // Hirschman (1970) voice legitimacy saturates with diminishing returns, while
        // Tilly (1978) / Freeman-Medoff (1984) organizational capacity raises collective
        // strike mobilization when grievance exceeds the activation threshold.
        let voice_legitimacy = 0.12 * (1.0 - (-3.0 * policy.workplace_democracy).exp());
        let legitimacy_buffer = 0.45 * policy.welfare_transfer_share
            + voice_legitimacy
            + 0.12 * self.policy_credibility;
        let deterrence = 0.25 * policy.audit_probability + 0.20 * policy.centralization_degree;
        let illegitimacy = (0.9 - legitimacy_buffer).clamp(0.0, 1.0);
        let mobilization_capacity = 0.90 + 0.25 * policy.workplace_democracy;
        let strike = |grievance: f64| {
            let net_rebellion =
                (grievance - 0.32 - deterrence + 0.10 * elite_overproduction).max(0.0);
            (0.28 * mobilization_capacity * (1.0 - (-2.4 * net_rebellion).exp())).min(0.35)
        };
        let target = ((hardship + distributive_tension) * illegitimacy).clamp(0.02, 1.5);
        let pooled_grievance = 0.85 * self.grievance + 0.15 * target;
        let strike_labor_loss = if let Some((space, activity, diffusion)) = world {
            let previous_grievance = self.regional_grievance.unwrap_or([self.grievance; 5]);
            let previous_activity = self.regional_activity.unwrap_or(activity);
            let mut current = [pooled_grievance; 5];
            let mut population_weight = 0.0;
            let mut weighted_grievance = 0.0;
            let mut weighted_strike = 0.0;
            for (index, &node) in space.indices.iter().take(5).enumerate() {
                let Some(region) = space.graph.node_weight(node) else {
                    continue;
                };
                let mut neighbor_sum = 0.0;
                let mut capacity_sum = 0.0;
                for link in space.graph.edges(node) {
                    let Some(neighbor) = space
                        .indices
                        .iter()
                        .take(5)
                        .position(|&n| n == link.target())
                    else {
                        continue;
                    };
                    let capacity = link.weight().capacity;
                    neighbor_sum += capacity * previous_grievance[neighbor];
                    capacity_sum += capacity;
                }
                let contraction = ((previous_activity[index] - activity[index])
                    / previous_activity[index].max(1e-6))
                .clamp(-0.25, 0.5);
                let local_target = (target + 1.1 * contraction * illegitimacy).clamp(0.02, 1.5);
                let local = previous_grievance[index];
                let neighbors = if capacity_sum > 0.0 {
                    neighbor_sum / capacity_sum
                } else {
                    local
                };
                current[index] = (0.85 * (local + diffusion * (neighbors - local))
                    + 0.15 * local_target)
                    .clamp(0.0, 1.5);
                population_weight += region.population_share;
                weighted_grievance += region.population_share * current[index];
                weighted_strike += region.population_share * strike(current[index]);
            }
            self.regional_grievance = Some(current);
            self.regional_activity = Some(activity);
            self.grievance = if population_weight > 0.0 {
                weighted_grievance / population_weight
            } else {
                pooled_grievance
            };
            if population_weight > 0.0 {
                weighted_strike / population_weight
            } else {
                strike(self.grievance)
            }
        } else {
            self.grievance = pooled_grievance;
            strike(self.grievance)
        };

        // 4. Peters Bureaucratic Execution Decay & Hansmann (1996) Collective Governance Friction:
        // Moderate workplace participation improves bottom-up transparency, while extreme
        // participatory scope incurs convex consensus/veto-player deliberation drag.
        let chain_decay = 0.14 * policy.centralization_degree.powf(1.3);
        let governance_net = 0.05 * policy.workplace_democracy
            - 0.06 * policy.workplace_democracy.powi(2);
        let transparency_gain = 0.10 * (1.0 - (-18.0 * policy.telemetry_investment).exp())
            + governance_net;
        let execution_fidelity = (0.96 - chain_decay + transparency_gain).clamp(0.70, 1.0);

        let effective_strike_loss =
            (strike_labor_loss * labor_dispute_scale.clamp(0.0, 1.0)).clamp(0.0, 0.95);
        // Baseline structural grievance (~0.25 under normal market distribution) does not
        // represent acute social instability; measure stability from effective work-hour
        // disruption, excess grievance above normal baseline, and bank-run contagion.
        let excess_grievance = (self.grievance - 0.25).max(0.0);
        let social_stability_index = (1.0
            - effective_strike_loss
            - 0.30 * excess_grievance
            - 0.15 * self.narrative_bank_run)
            .clamp(0.1, 1.0);

        PoliticsMetrics {
            grievance: self.grievance,
            strike_labor_loss,
            execution_fidelity,
            social_stability_index,
            policy_credibility: self.policy_credibility,
            narrative_hoarding: self.narrative_hoarding,
            narrative_bank_run: self.narrative_bank_run,
            elite_overproduction,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardship_raises_grievance_and_telemetry_improves_execution_fidelity() {
        let mut pol = PoliticsState::default();
        let p_base = PolicyPrimitives::default();
        let m_calm = pol.step(PoliticsStepInput {
            policy: &p_base,
            unemployment_rate: 0.04,
            inflation_monthly: 0.002,
            shortage_ratio: 0.01,
            gov_debt_to_gdp_annual: 0.5,
            bank_lcr: 0.2,
            enabled: true,
        });
        let m_crisis = pol.step(PoliticsStepInput {
            policy: &p_base,
            unemployment_rate: 0.25,
            inflation_monthly: 0.05,
            shortage_ratio: 0.20,
            gov_debt_to_gdp_annual: 0.9,
            bank_lcr: 0.1,
            enabled: true,
        });
        assert!(m_crisis.grievance > m_calm.grievance);
        assert!(m_crisis.strike_labor_loss >= m_calm.strike_labor_loss);

        let p_tel = PolicyPrimitives {
            telemetry_investment: 0.06,
            ..p_base
        };
        let m_tel = pol.step(PoliticsStepInput {
            policy: &p_tel,
            unemployment_rate: 0.04,
            inflation_monthly: 0.002,
            shortage_ratio: 0.01,
            gov_debt_to_gdp_annual: 0.5,
            bank_lcr: 0.2,
            enabled: true,
        });
        assert!(m_tel.execution_fidelity > m_calm.execution_fidelity);
    }
}
