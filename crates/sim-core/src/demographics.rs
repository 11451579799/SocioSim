use crate::policy::PolicyPrimitives;
use crate::physics::DemographicRegime;
use crate::sectors::{NUM_SECTORS, SectorId};
use serde::{Deserialize, Serialize};

pub const NUM_AGE_GROUPS: usize = 5;
pub const NUM_SKILL_TIERS: usize = 4;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DemographicsMetrics {
    pub total_population: f64,
    pub effective_labor_force: f64,
    pub dependency_ratio: f64,
    pub skill_mismatch_index: f64,
    pub skill_productivity_mult: f64,
    pub retraining_rate_monthly: f64,
}

/// Leslie age-structured population matrix (5 age cohorts) +
/// 4-tier discrete skill distribution with retraining lag.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemographicsState {
    /// Cohorts: [0..14, 15..29, 30..49, 50..64, 65+]
    pub age_cohorts: [f64; NUM_AGE_GROUPS],
    /// Skill tiers: [Basic, Vocational, Technical, Research], sums to 1.0
    pub skill_shares: [f64; NUM_SKILL_TIERS],
    /// Lagged retraining pipeline buffer (smooths abrupt policy shifts)
    pub retraining_pipeline: f64,
}

impl Default for DemographicsState {
    fn default() -> Self {
        Self {
            // Total ~ 200.0; working-age (cohorts 1..3) * participation ~ 120.0
            age_cohorts: [34.0, 44.0, 56.0, 34.0, 32.0],
            skill_shares: [0.36, 0.34, 0.22, 0.08],
            retraining_pipeline: 0.015,
        }
    }
}

impl DemographicsState {
    pub fn step(
        &mut self,
        policy: &PolicyPrimitives,
        outputs: &[f64; NUM_SECTORS],
        real_wage: f64,
        enabled: bool,
        regime: DemographicRegime,
    ) -> DemographicsMetrics {
        if !enabled {
            let total_pop: f64 = self.age_cohorts.iter().sum();
            return DemographicsMetrics {
                total_population: total_pop,
                effective_labor_force: 120.0,
                dependency_ratio: 0.50,
                skill_mismatch_index: 0.0,
                skill_productivity_mult: 1.0,
                retraining_rate_monthly: 0.0,
            };
        }

        // 1. Leslie Age-Transition Matrix (monthly step)
        // Monthly aging rates: 1/(15*12), 1/(15*12), 1/(20*12), 1/(15*12)
        let aging = [1.0 / 180.0, 1.0 / 180.0, 1.0 / 240.0, 1.0 / 180.0];
        let mortality = [0.00015, 0.00010, 0.00020, 0.00055, 0.00280];

        // Stationary closure replaces current deaths, allowing cohort aging to
        // change the age mix without imposing population growth. The Aging
        // regime uses endogenous fertility and can move total population.
        let births = match regime {
            DemographicRegime::Stationary => self.age_cohorts.iter()
                .zip(mortality)
                .map(|(cohort, rate)| cohort * rate)
                .sum(),
            DemographicRegime::Aging => {
                let fert_rate = (0.0022 + 0.0012 * policy.welfare_transfer_share
                    + 0.0002 * real_wage.clamp(0.5, 2.5)).clamp(0.0004, 0.0030);
                (self.age_cohorts[1] + 0.6 * self.age_cohorts[2]) * fert_rate
            }
        };

        let mut next = [0.0; NUM_AGE_GROUPS];
        next[0] = (self.age_cohorts[0] * (1.0 - aging[0] - mortality[0]) + births).max(1.0);
        next[1] = (self.age_cohorts[1] * (1.0 - aging[1] - mortality[1])
            + self.age_cohorts[0] * aging[0])
            .max(1.0);
        next[2] = (self.age_cohorts[2] * (1.0 - aging[2] - mortality[2])
            + self.age_cohorts[1] * aging[1])
            .max(1.0);
        next[3] = (self.age_cohorts[3] * (1.0 - aging[3] - mortality[3])
            + self.age_cohorts[2] * aging[2])
            .max(1.0);
        next[4] =
            (self.age_cohorts[4] * (1.0 - mortality[4]) + self.age_cohorts[3] * aging[3]).max(1.0);
        self.age_cohorts = next;

        let total_population: f64 = self.age_cohorts.iter().sum();
        let working_age = self.age_cohorts[1] + self.age_cohorts[2] + self.age_cohorts[3];
        let dependents = self.age_cohorts[0] + self.age_cohorts[4];
        let dependency_ratio = (dependents / working_age.max(1.0)).clamp(0.1, 2.0);

        // Participation-weighted effective labor force
        let participation = [0.0, 0.78, 0.94, 0.72, 0.08];
        let effective_labor_force = (0..NUM_AGE_GROUPS)
            .map(|i| self.age_cohorts[i] * participation[i])
            .sum::<f64>()
            .clamp(20.0, 500.0);

        // 2. 4-Tier Skill Distribution with Retraining Lag
        // Target retraining effort driven primarily by funded public investment,
        // with a modest, diminishing on-the-job codetermination spillover.
        let dem = policy.workplace_democracy;
        let target_retrain = (0.004
            + 0.035 * policy.public_investment_share
            + 0.006 * dem * (1.0 - 0.35 * dem))
            .clamp(0.002, 0.045);
        // First-order lag (retraining takes ~10-12 months to ramp up)
        self.retraining_pipeline = 0.90 * self.retraining_pipeline + 0.10 * target_retrain;
        let r = self.retraining_pipeline;

        // Upward mobility across adjacent skill tiers + natural skill depreciation/churn
        let up_0_1 = self.skill_shares[0] * r * 1.10;
        let up_1_2 = self.skill_shares[1] * r * 0.85;
        let up_2_3 = self.skill_shares[2] * r * 0.55;
        let churn = 0.004;

        let mut next_s = [
            self.skill_shares[0] - up_0_1 + churn * (self.skill_shares[1] + self.skill_shares[2]),
            self.skill_shares[1] + up_0_1 - up_1_2 - churn * self.skill_shares[1]
                + churn * self.skill_shares[3],
            self.skill_shares[2] + up_1_2 - up_2_3 - churn * self.skill_shares[2],
            self.skill_shares[3] + up_2_3 - churn * self.skill_shares[3],
        ];
        let sum_s: f64 = next_s.iter().map(|v| v.max(0.01)).sum();
        for v in &mut next_s {
            *v = v.max(0.01) / sum_s;
        }
        self.skill_shares = next_s;

        // 3. Skill Mismatch vs Sectoral Output Structure
        let total_out: f64 = outputs.iter().sum::<f64>().max(1.0);
        let high_tech_share = (outputs[SectorId::InfoCompute as usize]
            + outputs[SectorId::HeavyMachinery as usize]
            + outputs[SectorId::CleanPower as usize])
            / total_out;
        let req_tech_research = (0.22 + 0.45 * high_tech_share).clamp(0.20, 0.55);
        let actual_tech_research = self.skill_shares[2] + self.skill_shares[3];
        let skill_mismatch_index = (req_tech_research - actual_tech_research)
            .abs()
            .clamp(0.0, 0.5);
        let skill_productivity_mult = (1.08 - 0.55 * skill_mismatch_index).clamp(0.78, 1.12);

        DemographicsMetrics {
            total_population,
            effective_labor_force,
            dependency_ratio,
            skill_mismatch_index,
            skill_productivity_mult,
            retraining_rate_monthly: r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leslie_matrix_and_skill_tiers_stay_normalized_and_positive() {
        let mut demo = DemographicsState::default();
        let p = PolicyPrimitives::default();
        let outputs = [25.0; NUM_SECTORS];

        for _ in 0..120 {
            let m = demo.step(&p, &outputs, 1.0, true, DemographicRegime::Stationary);
            assert!(m.total_population > 50.0 && m.total_population.is_finite());
            assert!(m.effective_labor_force > 20.0);
            let sum_skills: f64 = demo.skill_shares.iter().sum();
            assert!((sum_skills - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn stationary_and_aging_regimes_have_distinct_population_paths() {
        let mut stationary = DemographicsState::default();
        let mut aging = DemographicsState::default();
        let p = PolicyPrimitives::default();
        let outputs = [25.0; NUM_SECTORS];
        let mut aging_population = 0.0;
        for _ in 0..600 {
            let stationary_m = stationary.step(&p, &outputs, 1.0, true, DemographicRegime::Stationary);
            let aging_m = aging.step(&p, &outputs, 1.0, true, DemographicRegime::Aging);
            assert!((stationary_m.total_population - 200.0).abs() < 0.2);
            aging_population = aging_m.total_population;
        }
        assert!((aging_population - 200.0).abs() > 0.2);
    }
}
