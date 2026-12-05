//! Monthly search-and-matching flows, before payroll settlement.
//!
//! Cobb-Douglas matching follows the DMP matching-function interpretation;
//! this is not a full free-entry / Nash-bargaining equilibrium. Vacancies are
//! actual production labor requirements, not an unemployment target.
use crate::sectors::NUM_SECTORS;
use serde::{Deserialize, Serialize};

mod firms;
pub use firms::{
    EmployerLaborFlows, EmployerOperatingFlows, FirmEmploymentFlows, FirmJobAdjustment,
    FirmJobRules, FirmProjectCorrections, SectorEmployerFlows,
};
pub(crate) use firms::{FirmEmployment, FirmLaborInputs};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaborMarketMatching {
    pub separation_rate: f64,
    pub matching_efficiency: f64,
    pub unemployment_elasticity: f64,
    #[serde(default)]
    pub finance_constrained_vacancies: bool,
    #[serde(default = "default_vacancy_posting_rate")]
    pub vacancy_posting_rate: f64,
    /// Log response of recruiting effort per vacancy to the sector's cash-margin gap.
    #[serde(default)]
    pub recruiting_intensity_sensitivity: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_adjustment: Option<FirmJobAdjustment>,
}

const fn default_vacancy_posting_rate() -> f64 { 1.0 }

impl LaborMarketMatching {
    pub fn validate(self) -> Result<(), String> {
        for (key, value) in [("separation_rate", self.separation_rate),
            ("matching_efficiency", self.matching_efficiency),
            ("unemployment_elasticity", self.unemployment_elasticity),
            ("vacancy_posting_rate", self.vacancy_posting_rate),
            ("recruiting_intensity_sensitivity", self.recruiting_intensity_sensitivity)] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(format!("labor_market_matching.{key} must be finite and in [0, 1]"));
            }
        }
        if let Some(adjustment) = self.job_adjustment {
            adjustment.validate()?;
            if !self.finance_constrained_vacancies {
                return Err("job_adjustment requires finance_constrained_vacancies".into());
            }
            if self.recruiting_intensity_sensitivity > 0.0 {
                return Err("job_adjustment and recruiting_intensity_sensitivity are alternative recruiting rules".into());
            }
        }
        Ok(())
    }
}

/// Short- and long-run expectations updated from closed months only.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct RecruitingOutlook {
    recent_margin: [f64; NUM_SECTORS],
    normal_margin: [f64; NUM_SECTORS],
}

impl RecruitingOutlook {
    pub(crate) fn observe(previous: Option<Self>, margin: [f64; NUM_SECTORS]) -> Self {
        let mut outlook = previous.unwrap_or(Self { recent_margin: margin, normal_margin: margin });
        // Quarter and year adjustment horizons, fixed before evaluation.
        for (s, cash_margin) in margin.into_iter().enumerate() {
            outlook.recent_margin[s] += (cash_margin - outlook.recent_margin[s]) / 3.0;
            outlook.normal_margin[s] += (cash_margin - outlook.normal_margin[s]) / 12.0;
        }
        outlook
    }

    pub(crate) fn intensity(self, sensitivity: f64) -> [f64; NUM_SECTORS] {
        std::array::from_fn(|s| {
            let margin_gap = (self.recent_margin[s] - self.normal_margin[s]).clamp(-1.0, 1.0);
            (sensitivity * margin_gap).exp()
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LaborMarketFlows {
    pub opening_jobs: f64,
    pub separations: f64,
    pub demand_layoffs: f64,
    pub searchers: f64,
    pub vacancies: f64,
    /// Posted vacancies weighted by recruiting effort per vacancy.
    #[serde(default)]
    pub effective_vacancies: f64,
    /// Hires through externally posted vacancies.
    pub matches: f64,
    #[serde(default, skip_serializing_if = "firms::is_zero")]
    pub recalls: f64,
    pub financing_job_losses: f64,
    #[serde(default)]
    pub vacancy_cancellations: f64,
    #[serde(default)]
    pub closing_vacancies: f64,
    #[serde(default)]
    pub unposted_jobs: f64,
    pub closing_paid_jobs: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firm_employment: Option<FirmEmploymentFlows>,
}

impl LaborMarketFlows {
    pub fn hires(&self) -> f64 {
        self.matches + self.recalls
    }
}

fn contacts(config: LaborMarketMatching, searchers: f64, vacancies: f64) -> f64 {
    if searchers > 0.0 && vacancies > 0.0 {
        (config.matching_efficiency * searchers.powf(config.unemployment_elasticity)
            * vacancies.powf(1.0 - config.unemployment_elasticity)).min(searchers)
    } else {
        0.0
    }
}

pub(crate) fn match_jobs(
    config: LaborMarketMatching,
    opening: [f64; NUM_SECTORS],
    opening_vacancies: [f64; NUM_SECTORS],
    desired: [f64; NUM_SECTORS],
    available_workers: f64,
    postable_job_cap: Option<[f64; NUM_SECTORS]>,
    recruiting_intensity: Option<[f64; NUM_SECTORS]>,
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
        let postable = postable_job_cap.map_or(desired_openings, |cap|
            (cap[s] - retained[s]).max(0.0).min(desired_openings));
        let kept = opening_vacancies[s].min(postable);
        flows.vacancy_cancellations += (opening_vacancies[s] - kept).max(0.0);
        vacancies[s] = kept + (postable - kept) * config.vacancy_posting_rate;
        flows.unposted_jobs += (desired_openings - vacancies[s]).max(0.0);
    }
    flows.searchers = (available - retained.iter().sum::<f64>()).max(0.0);
    flows.vacancies = vacancies.iter().sum();
    // Davis, Faberman & Haltiwanger (QJE 2013, doi:10.1093/qje/qjt002):
    // recruiting effort per opening changes effective search contacts.
    let effective_openings = recruiting_intensity.map_or(vacancies, |intensity| {
        std::array::from_fn(|s| vacancies[s] * intensity[s])
    });
    flows.effective_vacancies = effective_openings.iter().sum();
    let mut closing_vacancies = vacancies;
    if flows.searchers > 0.0 && flows.effective_vacancies > 0.0 {
        let contacts = contacts(config, flows.searchers, flows.effective_vacancies);
        let dynamic_recruiting = recruiting_intensity.is_some();
        let contacts = if dynamic_recruiting { contacts } else { contacts.min(flows.vacancies) };
        if !dynamic_recruiting {
            flows.matches = contacts;
        }
        for s in 0..NUM_SECTORS {
            let allocated = contacts * effective_openings[s] / flows.effective_vacancies;
            // Contacts above the sector's posted vacancies do not fill a job.
            let matched_s = if dynamic_recruiting { allocated.min(vacancies[s]) } else { allocated };
            if dynamic_recruiting {
                flows.matches += matched_s;
            }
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
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: None,
        };
        let mut opening = [0.0; NUM_SECTORS]; opening[0] = 90.0;
        let mut desired = [0.0; NUM_SECTORS]; desired[0] = 80.0; desired[1] = 20.0;
        let (jobs, closing_vacancies, flow) = match_jobs(config, opening, [0.0; NUM_SECTORS], desired, 100.0, None, None);
        assert!(jobs.iter().sum::<f64>() <= 100.0);
        assert!(jobs.iter().zip(desired).all(|(n, v)| *n <= v));
        assert!(flow.matches <= flow.vacancies && flow.matches <= flow.searchers);
        assert!((flow.opening_jobs - flow.separations - flow.demand_layoffs
            + flow.matches - flow.closing_paid_jobs).abs() < 1e-10);
        assert!((closing_vacancies.iter().sum::<f64>() - flow.closing_vacancies).abs() < 1e-10);
        assert!((flow.vacancies - flow.matches - flow.closing_vacancies).abs() < 1e-10);
        let (none, _, _) = match_jobs(config, opening, [0.0; NUM_SECTORS], desired, 0.0, None, None);
        assert_eq!(none, [0.0; NUM_SECTORS]);
    }
    #[test]
    fn no_recruiting_efficiency_prevents_instant_replacement() {
        let config = LaborMarketMatching {
            separation_rate: 0.1,
            matching_efficiency: 0.0,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: false,
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: None,
        };
        let (jobs, closing_vacancies, flow) = match_jobs(
            config,
            [10.0; NUM_SECTORS],
            [0.0; NUM_SECTORS],
            [20.0; NUM_SECTORS],
            500.0,
            None,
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
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: None,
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
            match_jobs(config, opening, opening_vacancies, desired, 50.0, Some(cap), None);
        assert!((flow.vacancy_cancellations - 4.0).abs() < 1e-10);
        assert!((flow.unposted_jobs - 8.0).abs() < 1e-10);
        assert!((flow.vacancies - 4.0).abs() < 1e-10);
        assert!(jobs[0] <= 22.0 + 1e-10);
        assert!((flow.vacancies - flow.matches - flow.closing_vacancies).abs() < 1e-10);
        assert!((closing_vacancies[0] - flow.closing_vacancies).abs() < 1e-10);
    }
    #[test]
    fn outstanding_vacancies_survive_while_new_postings_are_gradual() {
        let config = LaborMarketMatching {
            separation_rate: 0.0,
            matching_efficiency: 0.0,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: true,
            vacancy_posting_rate: 0.5,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: None,
        };
        let mut opening = [0.0; NUM_SECTORS]; opening[0] = 10.0;
        let mut old_vacancies = [0.0; NUM_SECTORS]; old_vacancies[0] = 4.0;
        let mut desired = [0.0; NUM_SECTORS]; desired[0] = 20.0;
        let mut cap = [0.0; NUM_SECTORS]; cap[0] = 18.0;
        let (_, closing, flows) = match_jobs(config, opening, old_vacancies, desired, 30.0, Some(cap), None);
        assert!((closing[0] - 6.0).abs() < 1e-10);
        assert!((flows.unposted_jobs - 4.0).abs() < 1e-10);
        cap[0] = 12.0;
        let (_, closing, flows) = match_jobs(config, opening, closing, desired, 30.0, Some(cap), None);
        assert!((closing[0] - 2.0).abs() < 1e-10);
        assert!((flows.vacancy_cancellations - 4.0).abs() < 1e-10);
    }

    #[test]
    fn recruiting_outlook_starts_neutral_and_remembers_signed_cash_shocks() {
        let normal = [0.10; NUM_SECTORS];
        let opening = RecruitingOutlook::observe(None, normal);
        assert_eq!(opening.intensity(1.0), [1.0; NUM_SECTORS]);
        let mut shocked = normal;
        shocked[0] = -0.30;
        shocked[1] = 0.50;
        let closing = RecruitingOutlook::observe(Some(opening), shocked);
        let intensity = closing.intensity(1.0);
        assert!(intensity[0] < 1.0 && intensity[1] > 1.0);
        assert_eq!(intensity[2], 1.0);
        let recovery = RecruitingOutlook::observe(Some(closing), normal).intensity(1.0);
        assert!(recovery[0] < 1.0 && recovery[0] > intensity[0]);
        assert!(recovery[1] > 1.0 && recovery[1] < intensity[1]);
    }

    #[test]
    fn recruiting_effort_changes_fills_without_creating_available_jobs() {
        let config = LaborMarketMatching {
            separation_rate: 0.0,
            matching_efficiency: 0.4,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: true,
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 1.0,
            job_adjustment: None,
        };
        let empty = [0.0; NUM_SECTORS];
        let mut desired = empty;
        desired[0] = 20.0;
        desired[1] = 20.0;
        let mut cap = desired;
        cap[0] = 10.0;
        cap[1] = 10.0;
        let (baseline, _, baseline_flows) = match_jobs(config, empty, empty, desired, 30.0, Some(cap), None);
        let mut effort = [1.0; NUM_SECTORS];
        effort[0] = 0.75;
        effort[1] = 2.0;
        let (jobs, closing, flows) = match_jobs(config, empty, empty, desired, 30.0, Some(cap), Some(effort));
        assert_eq!(flows.vacancies, baseline_flows.vacancies);
        assert_eq!(flows.unposted_jobs, baseline_flows.unposted_jobs);
        assert_eq!(flows.effective_vacancies, 27.5);
        assert!(jobs[0] < baseline[0] && jobs[1] > baseline[1]);
        assert!(flows.matches > baseline_flows.matches && flows.matches <= flows.searchers);
        assert!((flows.vacancies - flows.matches - flows.closing_vacancies).abs() < 1e-10);
        assert_eq!(flows.closing_vacancies, closing.iter().sum::<f64>());

        let (jobs, _, flows) = match_jobs(config, empty, empty, desired, 1000.0, Some(cap), Some(effort));
        assert_eq!(jobs[1], cap[1]);
        assert!(jobs[0] <= cap[0]);
        assert!(flows.matches <= flows.vacancies);
    }
}
