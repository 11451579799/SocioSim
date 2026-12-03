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
    #[serde(default)]
    pub finance_constrained_vacancies: bool,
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
    #[serde(default)]
    pub vacancy_cancellations: f64,
    #[serde(default)]
    pub closing_vacancies: f64,
    #[serde(default)]
    pub unposted_jobs: f64,
    pub closing_paid_jobs: f64,
}

pub(crate) fn match_jobs(
    config: LaborMarketMatching,
    opening: [f64; NUM_SECTORS],
    opening_vacancies: [f64; NUM_SECTORS],
    desired: [f64; NUM_SECTORS],
    available_workers: f64,
    postable_job_cap: Option<[f64; NUM_SECTORS]>,
) -> ([f64; NUM_SECTORS], [f64; NUM_SECTORS], LaborMarketFlows) {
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
        let desired_openings = (desired[s] - retained[s]).max(0.0);
        if let Some(cap) = postable_job_cap {
            let postable = (cap[s] - retained[s]).max(0.0).min(desired_openings);
            let kept = opening_vacancies[s].min(postable);
            flows.vacancy_cancellations += (opening_vacancies[s] - kept).max(0.0);
            vacancies[s] = postable;
            flows.unposted_jobs += (desired_openings - postable).max(0.0);
        } else {
            vacancies[s] = desired_openings;
        }
    }
    flows.searchers = (available - retained.iter().sum::<f64>()).max(0.0);
    flows.vacancies = vacancies.iter().sum();
    let mut closing_vacancies = vacancies;
    if flows.searchers > 0.0 && flows.vacancies > 0.0 {
        flows.matches = (config.matching_efficiency
            * flows.searchers.powf(config.unemployment_elasticity)
            * flows.vacancies.powf(1.0 - config.unemployment_elasticity))
            .min(flows.searchers).min(flows.vacancies);
        for s in 0..NUM_SECTORS {
            let matched_s = flows.matches * vacancies[s] / flows.vacancies;
            retained[s] += matched_s;
            closing_vacancies[s] = (vacancies[s] - matched_s).max(0.0);
        }
    }
    flows.closing_vacancies = closing_vacancies.iter().sum();
    flows.closing_paid_jobs = retained.iter().sum();
    (retained, closing_vacancies, flows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flows_conserve_workers_and_respect_vacancies() {
        let config = LaborMarketMatching {
            separation_rate: 0.02,
            matching_efficiency: 0.6,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: false,
        };
        let mut opening = [0.0; NUM_SECTORS]; opening[0] = 90.0;
        let mut desired = [0.0; NUM_SECTORS]; desired[0] = 80.0; desired[1] = 20.0;
        let (jobs, closing_vacancies, flow) = match_jobs(config, opening, [0.0; NUM_SECTORS], desired, 100.0, None);
        assert!(jobs.iter().sum::<f64>() <= 100.0);
        assert!(jobs.iter().zip(desired).all(|(n, v)| *n <= v));
        assert!(flow.matches <= flow.vacancies && flow.matches <= flow.searchers);
        assert!((flow.opening_jobs - flow.separations - flow.demand_layoffs
            + flow.matches - flow.closing_paid_jobs).abs() < 1e-10);
        assert!((closing_vacancies.iter().sum::<f64>() - flow.closing_vacancies).abs() < 1e-10);
        assert!((flow.vacancies - flow.matches - flow.closing_vacancies).abs() < 1e-10);
        let (none, _, _) = match_jobs(config, opening, [0.0; NUM_SECTORS], desired, 0.0, None);
        assert_eq!(none, [0.0; NUM_SECTORS]);
    }
    #[test]
    fn no_recruiting_efficiency_prevents_instant_replacement() {
        let config = LaborMarketMatching {
            separation_rate: 0.1,
            matching_efficiency: 0.0,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: false,
        };
        let (jobs, closing_vacancies, flow) = match_jobs(
            config,
            [10.0; NUM_SECTORS],
            [0.0; NUM_SECTORS],
            [20.0; NUM_SECTORS],
            500.0,
            None,
        );
        assert_eq!(jobs, [9.0; NUM_SECTORS]);
        assert_eq!(flow.matches, 0.0);
        assert!((closing_vacancies.iter().sum::<f64>() - flow.closing_vacancies).abs() < 1e-10);
    }
    #[test]
    fn finance_constrained_vacancies_track_cancellations_unposted_and_closing() {
        let config = LaborMarketMatching {
            separation_rate: 0.1,
            matching_efficiency: 0.5,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: true,
        };
        let mut opening = [0.0; NUM_SECTORS];
        opening[0] = 20.0;
        let mut opening_vacancies = [0.0; NUM_SECTORS];
        opening_vacancies[0] = 8.0;
        let mut desired = [0.0; NUM_SECTORS];
        desired[0] = 30.0;
        let mut cap = [0.0; NUM_SECTORS];
        cap[0] = 22.0; // retained = 18 -> postable = 4, desired_openings = 12 -> 4 cancelled, 8 unposted
        let (jobs, closing_vacancies, flow) =
            match_jobs(config, opening, opening_vacancies, desired, 50.0, Some(cap));
        assert!((flow.vacancy_cancellations - 4.0).abs() < 1e-10);
        assert!((flow.unposted_jobs - 8.0).abs() < 1e-10);
        assert!((flow.vacancies - 4.0).abs() < 1e-10);
        assert!(jobs[0] <= 22.0 + 1e-10);
        assert!((flow.vacancies - flow.matches - flow.closing_vacancies).abs() < 1e-10);
        assert!((closing_vacancies[0] - flow.closing_vacancies).abs() < 1e-10);
    }
}
