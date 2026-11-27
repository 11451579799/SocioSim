use crate::policy::PolicyPrimitives;
use crate::sectors::{KlemsTechnology, NUM_SECTORS, SectorId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OgasPlanResult {
    pub target_outputs: [f64; NUM_SECTORS],
    /// Compatibility price guidance used by the policy update, in both planning modes.
    pub shadow_prices: [f64; NUM_SECTORS],
    /// Marginal objective values for the right-hand sides of the solved LP rows.
    #[serde(default)]
    pub row_duals: Option<OgasRowDuals>,
    pub policy: PolicyPrimitives,
    pub used_highs_lp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OgasRowDuals {
    /// Derivative with respect to the labor upper bound; nonnegative at a maximum.
    pub labor: f64,
    /// Derivatives with respect to the net output minima; nonpositive at a maximum.
    pub sector_minimum_balance: [f64; NUM_SECTORS],
}

/// Cybernetic OGAS planner with a HiGHS LP solver or deterministic Leontief projection.
pub struct OgasPlanner {
    pub telemetry_budget_share: f64,
    pub damping: f64,
}

impl Default for OgasPlanner {
    fn default() -> Self {
        Self {
            telemetry_budget_share: 0.04,
            damping: 0.35,
        }
    }
}

impl OgasPlanner {
    pub fn compute_plan(
        &self,
        tech: &KlemsTechnology,
        observed_final_demand: &[f64; NUM_SECTORS],
        capital_ceilings: &[f64; NUM_SECTORS],
        available_labor: f64,
        prev_policy: &PolicyPrimitives,
    ) -> OgasPlanResult {
        #[cfg(feature = "highs-lp")]
        {
            if let Some(res) = self.solve_with_highs(
                tech,
                observed_final_demand,
                capital_ceilings,
                available_labor,
                prev_policy,
            ) {
                return res;
            }
        }

        let raw_x = tech.solve_leontief_gross_output(observed_final_demand);
        let mut target_outputs = [0.0; NUM_SECTORS];
        let mut total_labor = 0.0;
        for s in 0..NUM_SECTORS {
            target_outputs[s] = raw_x[s].clamp(0.5, capital_ceilings[s].max(1.0));
            total_labor += target_outputs[s] * tech.direct_labor[s];
        }
        if total_labor > available_labor.max(1.0) {
            let scale = available_labor / total_labor;
            for x in &mut target_outputs {
                *x = (*x * scale).max(0.5);
            }
        }

        let labor_vals = tech.vertically_integrated_labor_values();
        let mean_v = labor_vals.iter().sum::<f64>() / NUM_SECTORS as f64;
        let mut shadow_prices = [1.0; NUM_SECTORS];
        for s in 0..NUM_SECTORS {
            let scarcity = (raw_x[s] / target_outputs[s].max(1.0)).clamp(0.75, 1.75);
            shadow_prices[s] = ((labor_vals[s] / mean_v.max(1e-6)) * scarcity).clamp(0.2, 5.0);
        }

        OgasPlanResult {
            target_outputs,
            shadow_prices,
            row_duals: None,
            policy: self.build_ogas_policy(prev_policy, &shadow_prices),
            used_highs_lp: false,
        }
    }

    #[cfg(feature = "highs-lp")]
    fn solve_with_highs(
        &self,
        tech: &KlemsTechnology,
        observed_final_demand: &[f64; NUM_SECTORS],
        capital_ceilings: &[f64; NUM_SECTORS],
        available_labor: f64,
        prev_policy: &PolicyPrimitives,
    ) -> Option<OgasPlanResult> {
        use highs::{HighsModelStatus, RowProblem, Sense};

        let mut pb = RowProblem::default();
        let mut cols = Vec::with_capacity(NUM_SECTORS);
        for s in 0..NUM_SECTORS {
            let priority = if SectorId::ALL[s].is_necessity() {
                1.6
            } else {
                1.0
            };
            cols.push(pb.add_column(priority, 0.5..capital_ceilings[s].max(1.0)));
        }

        let labor_terms: Vec<_> = (0..NUM_SECTORS)
            .map(|s| (cols[s], tech.direct_labor[s]))
            .collect();
        pb.add_row(..available_labor.max(1.0), &labor_terms);

        for m in 0..NUM_SECTORS {
            let mut terms = Vec::with_capacity(NUM_SECTORS);
            for s in 0..NUM_SECTORS {
                let coeff = if m == s {
                    1.0 - (tech.a_matrix[m][s] + tech.dep_matrix[m][s])
                } else {
                    -(tech.a_matrix[m][s] + tech.dep_matrix[m][s])
                };
                terms.push((cols[s], coeff));
            }
            pb.add_row((0.5 * observed_final_demand[m]).., &terms);
        }

        let solved = pb.try_optimise(Sense::Maximise).ok()?.try_solve().ok()?;
        if solved.status() != HighsModelStatus::Optimal {
            return None;
        }
        let solution = solved.get_solution();
        let target_outputs: [f64; NUM_SECTORS] = solution.columns().try_into().ok()?;
        let (&labor, sector_duals) = solution.dual_rows().split_first()?;
        let sector_minimum_balance: [f64; NUM_SECTORS] = sector_duals.try_into().ok()?;
        if !labor.is_finite()
            || !target_outputs.iter().all(|value| value.is_finite())
            || !sector_minimum_balance.iter().all(|value| value.is_finite())
        {
            return None;
        }
        // Tightening a sector minimum with a negative dual is costly. Convert that
        // scarcity signal to positive policy guidance around the neutral price of 1.
        let shadow_prices = sector_minimum_balance.map(|dual| (1.0 - dual).clamp(0.2, 5.0));

        Some(OgasPlanResult {
            target_outputs,
            shadow_prices,
            row_duals: Some(OgasRowDuals {
                labor,
                sector_minimum_balance,
            }),
            policy: self.build_ogas_policy(prev_policy, &shadow_prices),
            used_highs_lp: true,
        })
    }

    fn build_ogas_policy(
        &self,
        prev: &PolicyPrimitives,
        shadow_prices: &[f64; NUM_SECTORS],
    ) -> PolicyPrimitives {
        let mut next = prev.clone();
        let d = self.damping;
        for s in 0..NUM_SECTORS {
            let target_alpha = if SectorId::ALL[s].is_necessity() {
                0.75
            } else {
                0.60
            };
            let target_rho = if SectorId::ALL[s].is_necessity() {
                0.65
            } else {
                0.45
            };
            next.admin_price_weight[s] =
                prev.admin_price_weight[s] + d * (target_alpha - prev.admin_price_weight[s]);
            next.rationing_weight[s] =
                prev.rationing_weight[s] + d * (target_rho - prev.rationing_weight[s]);
            next.guided_price[s] =
                prev.guided_price[s] + 0.5 * (shadow_prices[s] - prev.guided_price[s]);
            next.bailout_rate[s] = prev.bailout_rate[s] + d * (0.15 - prev.bailout_rate[s]);
        }
        next.telemetry_investment = prev.telemetry_investment
            + d * (self.telemetry_budget_share - prev.telemetry_investment);
        next.ratchet_coefficient = prev.ratchet_coefficient + d * (0.05 - prev.ratchet_coefficient);
        next.audit_probability = prev.audit_probability + d * (0.45 - prev.audit_probability);
        next.centralization_degree =
            prev.centralization_degree + d * (0.72 - prev.centralization_degree);
        next.sanitize();
        next
    }
}

#[cfg(all(test, feature = "highs-lp"))]
mod tests {
    use super::*;

    #[test]
    fn highs_reports_signed_row_duals_and_distinguishes_infeasibility() {
        let mut tech = KlemsTechnology::oecd_calibrated_default();
        tech.a_matrix = [[0.0; NUM_SECTORS]; NUM_SECTORS];
        tech.dep_matrix = [[0.0; NUM_SECTORS]; NUM_SECTORS];
        tech.direct_labor = [1.0; NUM_SECTORS];
        let ordinary_sector = SectorId::ALL
            .into_iter()
            .position(|sector| !sector.is_necessity())
            .unwrap();
        let mut demand = [0.0; NUM_SECTORS];
        demand[ordinary_sector] = 2.0;
        let capacity = [100.0; NUM_SECTORS];
        let policy = PolicyPrimitives::default();
        let planner = OgasPlanner::default();
        let plan = planner.compute_plan(&tech, &demand, &capacity, 9.0, &policy);
        assert!(plan.used_highs_lp);
        let duals = plan.row_duals.unwrap();
        assert!((duals.labor - 1.6).abs() < 1e-9);
        assert!((duals.sector_minimum_balance[ordinary_sector] + 0.6).abs() < 1e-9);

        demand[ordinary_sector] = 1_000.0;
        let fallback = planner.compute_plan(&tech, &demand, &capacity, 9.0, &policy);
        assert!(!fallback.used_highs_lp);
        assert!(fallback.row_duals.is_none());
    }
}
