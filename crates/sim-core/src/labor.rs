//! Monthly search-and-matching flows, before payroll settlement.
//!
//! Cobb-Douglas matching follows the DMP matching-function interpretation;
//! this is not a full free-entry / Nash-bargaining equilibrium. Vacancies are
//! actual production labor requirements, not an unemployment target.
use crate::sectors::NUM_SECTORS;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaborMarketMatching {
    pub separation_rate: f64,
    pub matching_efficiency: f64,
    pub unemployment_elasticity: f64,
}

impl LaborMarketMatching {
    pub fn validate(self) -> Result<(), String> {
        for (key, value) in [("separation_rate", self.separation_rate),
            ("matching_efficiency", self.matching_efficiency),
            ("unemployment_elasticity", self.unemployment_elasticity)] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(format!("labor_market_matching.{key} must be finite and in [0, 1]"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LaborMarketFlows {
    pub opening_jobs: f64,
    pub separations: f64,
    pub demand_layoffs: f64,
    pub searchers: f64,
    pub vacancies: f64,
    pub matches: f64,
    pub financing_job_losses: f64,
    pub closing_paid_jobs: f64,
}

pub(crate) fn match_jobs(
    config: LaborMarketMatching,
    opening: [f64; NUM_SECTORS],
    desired: [f64; NUM_SECTORS],
    available_workers: f64,
) -> ([f64; NUM_SECTORS], LaborMarketFlows) {
    let available = available_workers.max(0.0);
    let mut flows = LaborMarketFlows { opening_jobs: opening.iter().sum(), ..Default::default() };
    let mut retained = [0.0; NUM_SECTORS];
    let mut vacancies = [0.0; NUM_SECTORS];
    for s in 0..NUM_SECTORS {
        let survivors = opening[s] * (1.0 - config.separation_rate);
        flows.separations += opening[s] - survivors;
        retained[s] = survivors.min(desired[s]).max(0.0);
        flows.demand_layoffs += survivors - retained[s];
    }
    let retained_total = retained.iter().sum::<f64>();
    // Participation / public employment can reduce available private workers.
    let participation_scale = (available / retained_total.max(f64::MIN_POSITIVE)).min(1.0);
    for s in 0..NUM_SECTORS {
        flows.demand_layoffs += retained[s] * (1.0 - participation_scale);
        retained[s] *= participation_scale;
        vacancies[s] = (desired[s] - retained[s]).max(0.0);
    }
    flows.searchers = (available - retained.iter().sum::<f64>()).max(0.0);
    flows.vacancies = vacancies.iter().sum();
    if flows.searchers > 0.0 && flows.vacancies > 0.0 {
        flows.matches = (config.matching_efficiency
            * flows.searchers.powf(config.unemployment_elasticity)
            * flows.vacancies.powf(1.0 - config.unemployment_elasticity))
            .min(flows.searchers).min(flows.vacancies);
        for s in 0..NUM_SECTORS {
            retained[s] += flows.matches * vacancies[s] / flows.vacancies;
        }
    }
    flows.closing_paid_jobs = retained.iter().sum();
    (retained, flows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flows_conserve_workers_and_respect_vacancies() {
        let config = LaborMarketMatching { separation_rate: 0.02, matching_efficiency: 0.6, unemployment_elasticity: 0.5 };
        let mut opening = [0.0; NUM_SECTORS]; opening[0] = 90.0;
        let mut desired = [0.0; NUM_SECTORS]; desired[0] = 80.0; desired[1] = 20.0;
        let (jobs, flow) = match_jobs(config, opening, desired, 100.0);
        assert!(jobs.iter().sum::<f64>() <= 100.0);
        assert!(jobs.iter().zip(desired).all(|(n, v)| *n <= v));
        assert!(flow.matches <= flow.vacancies && flow.matches <= flow.searchers);
        assert!((flow.opening_jobs - flow.separations - flow.demand_layoffs
            + flow.matches - flow.closing_paid_jobs).abs() < 1e-10);
        let (none, _) = match_jobs(config, opening, desired, 0.0);
        assert_eq!(none, [0.0; NUM_SECTORS]);
    }
    #[test]
    fn no_recruiting_efficiency_prevents_instant_replacement() {
        let config = LaborMarketMatching { separation_rate: 0.1, matching_efficiency: 0.0, unemployment_elasticity: 0.5 };
        let (jobs, flow) = match_jobs(config, [10.0; NUM_SECTORS], [20.0; NUM_SECTORS], 500.0);
        assert_eq!(jobs, [9.0; NUM_SECTORS]);
        assert_eq!(flow.matches, 0.0);
    }
}
