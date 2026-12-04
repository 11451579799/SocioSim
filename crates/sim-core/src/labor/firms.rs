use super::{LaborMarketFlows, LaborMarketMatching};
use crate::sectors::NUM_SECTORS;
use serde::{Deserialize, Serialize};

// Each sector has thin, typical and liquid employers. Shares partition the
// sector's existing production plan, cash, and credit offer respectively.
const EMPLOYERS: usize = 3;
const ORDER_SHARE: [f64; EMPLOYERS] = [0.25, 0.50, 0.25];
const CASH_SHARE: [f64; EMPLOYERS] = [0.16, 0.50, 0.34];
const CREDIT_SHARE: [f64; EMPLOYERS] = [0.30, 0.50, 0.20];
const MAX_ORDER_EXPANSION: f64 = 1.25;
const MIN_OPERATING_SHARE: f64 = 0.55;
const EXIT_AFTER_MONTHS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirmJobAdjustment {
    /// Log reduction in new postings per unit of the remembered shortfall.
    pub hiring_sensitivity: f64,
    /// Reduction in hours budgeted per unit of the remembered shortfall.
    pub layoff_sensitivity: f64,
    /// Months used to unwind a shortfall, and the minimum downtime after exit.
    pub recovery_months: u32,
}

impl FirmJobAdjustment {
    pub(super) fn validate(self) -> Result<(), String> {
        for (key, value, max) in [
            ("hiring_sensitivity", self.hiring_sensitivity, 32.0),
            ("layoff_sensitivity", self.layoff_sensitivity, 8.0),
        ] {
            if !(0.0..=max).contains(&value) {
                return Err(format!(
                    "job_adjustment.{key} must be finite and in [0, {max}]"
                ));
            }
        }
        if !(1..=60).contains(&self.recovery_months) {
            return Err("job_adjustment.recovery_months must be in [1, 60]".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct EmployerLaborFlows {
    pub opening_jobs: f64,
    pub jobs: f64,
    pub hours: f64,
    pub hires: f64,
    pub layoffs: f64,
    pub financing_losses: f64,
    pub new_postings: f64,
    pub exits: usize,
    pub entries: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FirmEmploymentFlows {
    pub opening_vacancies: f64,
    pub new_postings: f64,
    /// One normal monthly work schedule is one unit.
    pub paid_hours: f64,
    pub rerouted_order_hours: f64,
    pub exit_job_losses: f64,
    /// Thin, typical and liquid employers, summed across sectors.
    pub employers: [EmployerLaborFlows; EMPLOYERS],
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct Employer {
    jobs: f64,
    paid_hours: f64,
    vacancies: f64,
    credit_shortfall: f64,
    impaired_months: u32,
    inactive_months: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct FirmEmployment {
    employers: [[Employer; EMPLOYERS]; NUM_SECTORS],
    normal_orders: [f64; NUM_SECTORS],
    order_shortfall: [f64; NUM_SECTORS],
}

pub(crate) struct FirmLaborInputs {
    pub desired_hours: [f64; NUM_SECTORS],
    pub orders: [f64; NUM_SECTORS],
    pub cash_hours: [f64; NUM_SECTORS],
    pub credit_hours: [f64; NUM_SECTORS],
    pub credit_approval_shares: [f64; NUM_SECTORS],
    pub overdue_payroll_hours: [f64; NUM_SECTORS],
    pub workers: f64,
}

impl FirmEmployment {
    pub(crate) fn new(
        jobs: [f64; NUM_SECTORS],
        vacancies: [f64; NUM_SECTORS],
        orders: [f64; NUM_SECTORS],
    ) -> Self {
        Self {
            employers: std::array::from_fn(|s| {
                ORDER_SHARE.map(|share| Employer {
                    jobs: jobs[s] * share,
                    vacancies: vacancies[s] * share,
                    ..Employer::default()
                })
            }),
            normal_orders: orders,
            order_shortfall: [0.0; NUM_SECTORS],
        }
    }

    pub(crate) fn plan(
        &mut self,
        config: LaborMarketMatching,
        adjustment: FirmJobAdjustment,
        input: FirmLaborInputs,
    ) -> ([f64; NUM_SECTORS], LaborMarketFlows) {
        let mut flows = LaborMarketFlows::default();
        let mut activity = FirmEmploymentFlows::default();
        let mut schedules = [[0.0; EMPLOYERS]; NUM_SECTORS];
        let unwind = 1.0 - 1.0 / f64::from(adjustment.recovery_months);
        for (s, employers) in self.employers.iter_mut().enumerate() {
            let order_gap = (self.normal_orders[s] - input.orders[s]).max(0.0)
                / self.normal_orders[s].max(1e-9);
            self.normal_orders[s] += (input.orders[s] - self.normal_orders[s]) / 24.0;
            let order_shortfall = order_gap.max(self.order_shortfall[s] * unwind);
            self.order_shortfall[s] = order_shortfall;
            let planned = ORDER_SHARE.map(|share| share * input.desired_hours[s]);
            let cash = CASH_SHARE.map(|share| share * input.cash_hours[s]);
            let budget: [f64; EMPLOYERS] =
                std::array::from_fn(|f| cash[f] + CREDIT_SHARE[f] * input.credit_hours[s]);
            let mut priority = [0.0; EMPLOYERS];
            let mut spare = [0.0; EMPLOYERS];
            for (f, firm) in employers.iter_mut().enumerate() {
                flows.opening_jobs += firm.jobs;
                activity.employers[f].opening_jobs += firm.jobs;
                activity.opening_vacancies += firm.vacancies;
                let cash_coverage = cash[f] / planned[f].max(1e-9);
                // Employers with liquid reserves need less protection against a
                // cut to the credit line used to finance coming payrolls.
                let availability_risk =
                    (1.0 - input.credit_approval_shares[s]) * (1.0 - cash_coverage / 1.5).max(0.0);
                let arrears_share = (input.overdue_payroll_hours[s] * CREDIT_SHARE[f]
                    / planned[f].max(1e-9))
                .min(1.0);
                let rollover_risk = availability_risk.max(arrears_share);
                firm.credit_shortfall = rollover_risk.max(firm.credit_shortfall * unwind);
                let sustainable = budget[f] >= MIN_OPERATING_SHARE * planned[f];
                if let Some(wait) = firm.inactive_months {
                    // An entrant can reopen at a smaller scale than its predecessor.
                    if wait > 1 || budget[f] <= 0.0 || order_gap > 0.25 {
                        firm.inactive_months = Some(wait.saturating_sub(1));
                        continue;
                    }
                    firm.inactive_months = None;
                    firm.impaired_months = 0;
                    activity.employers[f].entries += 1;
                }
                firm.impaired_months = if !sustainable && order_gap.max(rollover_risk) > 0.02 {
                    firm.impaired_months + 1
                } else {
                    0
                };
                if firm.impaired_months >= EXIT_AFTER_MONTHS {
                    firm.inactive_months = Some(adjustment.recovery_months);
                    activity.employers[f].exits += 1;
                    activity.exit_job_losses += firm.jobs * (1.0 - config.separation_rate);
                    continue;
                }
                priority[f] = planned[f].min(budget[f]);
                spare[f] = (MAX_ORDER_EXPANSION * planned[f]).min(budget[f]) - priority[f];
            }
            // Rival firms can take orders when they have room to produce and pay.
            let unrouted = (input.desired_hours[s] - priority.iter().sum::<f64>()).max(0.0);
            let transfer = (unrouted / spare.iter().sum::<f64>().max(1e-9)).min(1.0);
            for (f, firm) in employers.iter_mut().enumerate() {
                let routed = spare[f] * transfer;
                activity.rerouted_order_hours += routed;
                let shortfall = order_shortfall.max(firm.credit_shortfall);
                let hours = (priority[f] + routed)
                    * (1.0 - adjustment.layoff_sensitivity * shortfall).max(0.0);
                schedules[s][f] = hours;
                let survivors = firm.jobs * (1.0 - config.separation_rate);
                flows.separations += firm.jobs - survivors;
                // Run shorter shifts first while firms have a cash buffer.
                let shorter_shifts =
                    0.20 * (cash[f] / (1.5 * planned[f]).max(1e-9)).min(1.0) * (1.0 - shortfall);
                firm.jobs = survivors.min(hours / (1.0 - shorter_shifts));
                let layoff = survivors - firm.jobs;
                // Attribute a job loss to finance when the employer could have
                // retained the worker at its order-based schedule with cash.
                let viable_schedule =
                    planned[f] * (1.0 - adjustment.layoff_sensitivity * order_shortfall).max(0.0);
                let finance_loss = if firm.inactive_months.is_some() {
                    layoff
                } else {
                    (survivors.min(viable_schedule / (1.0 - shorter_shifts)) - firm.jobs).max(0.0)
                };
                flows.financing_job_losses += finance_loss;
                flows.demand_layoffs += layoff - finance_loss;
                activity.employers[f].layoffs += layoff;
                activity.employers[f].financing_losses += finance_loss;
            }
        }

        let retained: f64 = self.employers.iter().flatten().map(|firm| firm.jobs).sum();
        let participation_scale = (input.workers / retained.max(1e-9)).min(1.0);
        for (s, employers) in self.employers.iter_mut().enumerate() {
            for (f, firm) in employers.iter_mut().enumerate() {
                let participation_loss = firm.jobs * (1.0 - participation_scale);
                flows.demand_layoffs += participation_loss;
                activity.employers[f].layoffs += participation_loss;
                firm.jobs *= participation_scale;
                let openings = (schedules[s][f] - firm.jobs).max(0.0);
                let shortfall = self.order_shortfall[s].max(firm.credit_shortfall);
                let willingness = (-adjustment.hiring_sensitivity * shortfall).exp();
                // Outstanding requisitions can be withdrawn before new ones launch.
                let kept = firm.vacancies.min(openings) * willingness;
                let posted = (openings - kept) * config.vacancy_posting_rate * willingness;
                flows.vacancy_cancellations += firm.vacancies - kept;
                firm.vacancies = kept + posted;
                flows.vacancies += firm.vacancies;
                flows.unposted_jobs += openings - firm.vacancies;
                activity.new_postings += posted;
                activity.employers[f].new_postings += posted;
            }
        }
        flows.searchers = (input.workers - retained * participation_scale).max(0.0);
        flows.effective_vacancies = flows.vacancies;
        // Repeated contacts with a vacancy fill it only once. A Poisson contact
        // process gives the monthly probability of at least one contact.
        let contacts = super::contacts(config, flows.searchers, flows.vacancies);
        let fill = if flows.vacancies > 0.0 {
            -(-contacts / flows.vacancies).exp_m1()
        } else {
            0.0
        };
        flows.matches = fill * flows.vacancies;
        let mut hours = [0.0; NUM_SECTORS];
        for (s, employers) in self.employers.iter_mut().enumerate() {
            for (f, firm) in employers.iter_mut().enumerate() {
                let hires = fill * firm.vacancies;
                firm.jobs += hires;
                firm.vacancies -= hires;
                activity.employers[f].hires += hires;
                firm.paid_hours = firm.jobs.min(schedules[s][f]);
                hours[s] += firm.paid_hours;
            }
        }
        flows.firm_employment = Some(activity);
        (hours, flows)
    }

    pub(crate) fn settle_payroll(
        &mut self,
        flows: &mut LaborMarketFlows,
        funded: [f64; NUM_SECTORS],
    ) -> ([f64; NUM_SECTORS], [f64; NUM_SECTORS]) {
        let mut jobs = [0.0; NUM_SECTORS];
        let mut vacancies = [0.0; NUM_SECTORS];
        let activity = flows.firm_employment.as_mut().unwrap();
        for (s, employers) in self.employers.iter_mut().enumerate() {
            for (f, firm) in employers.iter_mut().enumerate() {
                let lost = firm.jobs * (1.0 - funded[s]);
                flows.financing_job_losses += lost;
                activity.employers[f].financing_losses += lost;
                firm.jobs *= funded[s];
                firm.paid_hours *= funded[s];
                if funded[s] < 1.0 {
                    flows.vacancy_cancellations += firm.vacancies;
                    firm.vacancies = 0.0;
                }
                jobs[s] += firm.jobs;
                vacancies[s] += firm.vacancies;
                activity.employers[f].jobs += firm.jobs;
                activity.employers[f].hours += firm.paid_hours;
            }
        }
        flows.closing_paid_jobs = jobs.iter().sum();
        flows.closing_vacancies = vacancies.iter().sum();
        activity.paid_hours = activity.employers.iter().map(|firm| firm.hours).sum();
        (jobs, vacancies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_hours_exit_reallocation_and_rehiring_are_distinct_flows() {
        let sector = |quantity| std::array::from_fn(|s| if s == 0 { quantity } else { 0.0 });
        let mut firms = FirmEmployment::new(sector(100.0), sector(4.0), sector(100.0));
        let adjustment = FirmJobAdjustment {
            hiring_sensitivity: 4.0,
            layoff_sensitivity: 0.25,
            recovery_months: 6,
        };
        let config = LaborMarketMatching {
            separation_rate: 0.02,
            matching_efficiency: 0.56,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: true,
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: Some(adjustment),
        };
        let mut month = |orders, hours, cash, approval| {
            let (_, mut flows) = firms.plan(
                config,
                adjustment,
                FirmLaborInputs {
                    orders: sector(orders),
                    desired_hours: sector(hours),
                    cash_hours: sector(cash),
                    credit_hours: sector(0.0),
                    credit_approval_shares: sector(approval),
                    overdue_payroll_hours: sector(0.0),
                    workers: 105.0,
                },
            );
            firms.settle_payroll(&mut flows, [1.0; NUM_SECTORS]);
            let report = flows.firm_employment.as_ref().unwrap();
            assert!(
                (flows.opening_jobs
                    - flows.separations
                    - flows.demand_layoffs
                    - flows.financing_job_losses
                    + flows.matches
                    - flows.closing_paid_jobs)
                    .abs()
                    < 1e-9
            );
            assert!(
                (report.opening_vacancies + report.new_postings
                    - flows.matches
                    - flows.vacancy_cancellations
                    - flows.closing_vacancies)
                    .abs()
                    < 1e-9
            );
            flows
        };

        let shorter_shifts = month(92.0, 92.0, 160.0, 1.0);
        assert!(
            shorter_shifts.closing_paid_jobs > shorter_shifts.firm_employment.unwrap().paid_hours
        );
        assert!(shorter_shifts.vacancy_cancellations > 0.0);
        month(90.0, 95.0, 76.0, 0.5);
        month(90.0, 95.0, 76.0, 0.5);
        let closing = month(90.0, 95.0, 76.0, 0.5).firm_employment.unwrap();
        assert_eq!(closing.employers.map(|f| f.exits), [1, 0, 0]);
        assert!(closing.exit_job_losses > 0.0 && closing.rerouted_order_hours > 0.0);

        for _ in 1..adjustment.recovery_months {
            let waiting = month(100.0, 100.0, 160.0, 1.0).firm_employment.unwrap();
            assert_eq!(waiting.employers[0].jobs, 0.0);
        }
        let returning = month(100.0, 100.0, 76.0, 1.0);
        let firm = returning.firm_employment.unwrap().employers[0];
        assert_eq!(firm.entries, 1);
        assert!(firm.hires > 0.0 && firm.hires < 25.0);
        assert!(returning.closing_vacancies > 0.0);
    }
}
