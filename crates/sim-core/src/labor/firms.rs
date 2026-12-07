use super::{LaborMarketFlows, LaborMarketMatching};
use crate::engine::{pro_rata_credit_allocation, pro_rata_distribute};
use crate::sectors::NUM_SECTORS;
use crate::{LedgerError, Money, SfcLedger};
use serde::{Deserialize, Serialize};

// Each sector has thin, typical and liquid employers. Cash shares seed the
// opening balance once. Order and credit shares partition new sector offers.
const EMPLOYERS: usize = 3;
const ORDER_SHARE: [f64; EMPLOYERS] = [0.25, 0.50, 0.25];
const CASH_SHARE: [f64; EMPLOYERS] = [0.16, 0.50, 0.34];
const CREDIT_SHARE: [f64; EMPLOYERS] = [0.30, 0.50, 0.20];
const MAX_ORDER_EXPANSION: f64 = 1.25;
const MIN_OPERATING_SHARE: f64 = 0.55;
const EXIT_AFTER_MONTHS: u32 = 3;
// Davis, Faberman and Haltiwanger (2013), Figure IX and section V.
const RECRUITING_ELASTICITY: f64 = 0.82;

/// Preserve the untagged save/config behavior. New candidate runs select Research.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmJobRules {
    #[default]
    Legacy,
    Research,
}

impl FirmJobRules {
    fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FirmProjectCorrections {
    pub opening_cash_shares: Option<[f64; EMPLOYERS]>,
    pub credit_shares: Option<[f64; EMPLOYERS]>,
    pub minimum_payroll_coverage: Option<f64>,
    pub distress_months: Option<u32>,
    pub max_order_expansion: Option<f64>,
    pub max_shift_reduction: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FirmJobAdjustment {
    #[serde(skip_serializing_if = "FirmJobRules::is_legacy")]
    pub rules: FirmJobRules,
    /// Optional log reduction in postings per unit of the remembered shortfall.
    pub hiring_sensitivity: f64,
    /// Optional reduction in hours per unit of the remembered shortfall.
    pub layoff_sensitivity: f64,
    /// Common horizon for legacy saves or an explicit project adjustment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_months: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_recovery_months: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_recovery_months: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reopening_months: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_corrections: Option<FirmProjectCorrections>,
}

impl FirmJobAdjustment {
    pub(super) fn validate(self) -> Result<(), String> {
        let overrides = self.project_corrections.unwrap_or_default();
        for (key, value, min, max) in [
            (
                "hiring_sensitivity",
                Some(self.hiring_sensitivity),
                0.0,
                32.0,
            ),
            (
                "layoff_sensitivity",
                Some(self.layoff_sensitivity),
                0.0,
                8.0,
            ),
            (
                "minimum_payroll_coverage",
                overrides.minimum_payroll_coverage,
                0.0,
                1.0,
            ),
            (
                "max_order_expansion",
                overrides.max_order_expansion,
                1.0,
                2.0,
            ),
            (
                "max_shift_reduction",
                overrides.max_shift_reduction,
                0.0,
                0.99,
            ),
        ] {
            if value.is_some_and(|value| !(min..=max).contains(&value)) {
                return Err(format!(
                    "job_adjustment.{key} must be finite and in [{min}, {max}]"
                ));
            }
        }
        for (key, months) in [
            ("recovery_months", self.recovery_months),
            ("order_recovery_months", self.order_recovery_months),
            ("credit_recovery_months", self.credit_recovery_months),
            ("reopening_months", self.reopening_months),
            ("distress_months", overrides.distress_months),
        ] {
            if months.is_some_and(|months| !(1..=60).contains(&months)) {
                return Err(format!("job_adjustment.{key} must be in [1, 60]"));
            }
        }
        for (key, shares) in [
            ("opening_cash_shares", overrides.opening_cash_shares),
            ("credit_shares", overrides.credit_shares),
        ] {
            if shares.is_some_and(|shares| {
                shares.iter().any(|share| !(0.0..=1.0).contains(share))
                    || (shares.into_iter().sum::<f64>() - 1.0).abs() > 1e-9
            }) {
                return Err(format!(
                    "job_adjustment.{key} must be three shares summing to one"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EmployerLaborFlows {
    pub opening_jobs: f64,
    pub jobs: f64,
    pub hours: f64,
    pub hires: f64,
    pub recalled: f64,
    pub layoffs: f64,
    pub financing_losses: f64,
    pub new_postings: f64,
    pub opening_vacancies: f64,
    pub vacancy_cancellations: f64,
    pub closing_vacancies: f64,
    pub separations: f64,
    pub restored_retained_hours: f64,
    pub exits: usize,
    pub entries: usize,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EmployerOperatingFlows {
    pub labor: EmployerLaborFlows,
    pub planned_orders: f64,
    pub order_pressure: f64,
    pub credit_pressure: f64,
    pub proposed_rerouting_hours: f64,
    pub planned_ordinary_hours: f64,
    pub recruiting_intensity: f64,
    pub opening_recall_pool: f64,
    pub closing_recall_pool: f64,
    #[serde(skip)]
    temporary_layoffs: f64,
    pub opening_cash: Money,
    pub payroll: Money,
    pub allocated_credit_offer: Money,
    pub allocated_payroll_draw: Money,
    pub undrawn_credit_offer: Money,
    pub allocated_receipts: Money,
    pub allocated_purchases: Money,
    pub other_allocated_cash_change: Money,
    pub closing_cash: Money,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct SectorEmployerFlows {
    pub employers: [EmployerOperatingFlows; EMPLOYERS],
    pub orders: f64,
    pub upstream_readiness: f64,
    pub delivered_units: f64,
    pub settled_receipts: Money,
    pub settled_purchases_from_cash: Money,
    /// Transactions carry sector accounts only. No group transfer can be confirmed.
    pub delivered_rerouted_units: Option<f64>,
    pub rerouted_receipts: Option<Money>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FirmEmploymentFlows {
    pub opening_vacancies: f64,
    pub new_postings: f64,
    /// One normal monthly work schedule is one unit.
    pub paid_hours: f64,
    /// Proposed reallocations, expressed in hours before matching and settlement.
    pub rerouted_order_hours: f64,
    pub vacancy_fill_rate: f64,
    pub opening_unemployed: f64,
    pub reemployed: f64,
    pub reemployment_rate: f64,
    pub exit_job_losses: f64,
    #[serde(skip)]
    pending_recalls: [[f64; EMPLOYERS]; NUM_SECTORS],
    #[serde(skip)]
    recall_enabled: bool,
    /// Thin, typical and liquid employers, summed across sectors.
    pub employers: [EmployerLaborFlows; EMPLOYERS],
    pub sectors: Option<Box<[SectorEmployerFlows; NUM_SECTORS]>>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct Employer {
    jobs: f64,
    paid_hours: f64,
    vacancies: f64,
    credit_shortfall: f64,
    impaired_months: u32,
    inactive_months: Option<u32>,
    #[serde(default)]
    cash: Money,
    /// Workers whose last employer was this group and who remain jobless.
    #[serde(default, skip_serializing_if = "is_zero")]
    recall_pool: f64,
}

pub(super) fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct FirmEmployment {
    employers: [[Employer; EMPLOYERS]; NUM_SECTORS],
    normal_orders: [f64; NUM_SECTORS],
    order_shortfall: [f64; NUM_SECTORS],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    normal_investment_rate: Option<[f64; NUM_SECTORS]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    normal_capital_credit_fill: Option<[f64; NUM_SECTORS]>,
    #[serde(default)]
    weak_order_months: [u32; NUM_SECTORS],
    #[serde(default)]
    cash_initialized: bool,
}

pub(crate) struct FirmLaborInputs {
    pub desired_hours: [f64; NUM_SECTORS],
    pub orders: [f64; NUM_SECTORS],
    pub investment_rate: Option<[f64; NUM_SECTORS]>,
    pub capital_credit_fill: Option<[f64; NUM_SECTORS]>,
    pub cash: [Money; NUM_SECTORS],
    pub cash_after_renewal: [Money; NUM_SECTORS],
    pub credit_offer: [Money; NUM_SECTORS],
    pub wage: f64,
    pub upstream_readiness: [f64; NUM_SECTORS],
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
                    paid_hours: jobs[s] * share,
                    vacancies: vacancies[s] * share,
                    ..Employer::default()
                })
            }),
            normal_orders: orders,
            order_shortfall: [0.0; NUM_SECTORS],
            normal_investment_rate: None,
            normal_capital_credit_fill: None,
            weak_order_months: [0; NUM_SECTORS],
            cash_initialized: false,
        }
    }

    pub(crate) fn initialize_cash(
        &mut self,
        cash: [Money; NUM_SECTORS],
        shares: [f64; EMPLOYERS],
    ) -> Result<(), LedgerError> {
        for (employers, cash) in self.employers.iter_mut().zip(cash) {
            let balances = distribute_signed(cash, shares)?;
            for (firm, balance) in employers.iter_mut().zip(balances) {
                firm.cash = balance;
            }
        }
        self.cash_initialized = true;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn set_group_cash_for_test(&mut self, sector: usize, cash: [Money; EMPLOYERS]) {
        assert!(self.cash_initialized);
        for (firm, cash) in self.employers[sector].iter_mut().zip(cash) {
            firm.cash = cash;
        }
    }

    #[cfg(test)]
    pub(crate) fn group_cash_and_jobs_for_test(
        &self,
        sector: usize,
    ) -> ([Money; EMPLOYERS], [f64; EMPLOYERS]) {
        (
            self.employers[sector].map(|firm| firm.cash),
            self.employers[sector].map(|firm| firm.jobs),
        )
    }

    pub(crate) fn plan(
        &mut self,
        config: LaborMarketMatching,
        adjustment: FirmJobAdjustment,
        input: FirmLaborInputs,
    ) -> Result<([f64; NUM_SECTORS], LaborMarketFlows), LedgerError> {
        let legacy = adjustment.rules.is_legacy();
        let corrections = adjustment.project_corrections.unwrap_or_default();
        let mut flows = LaborMarketFlows::default();
        let mut activity = FirmEmploymentFlows {
            sectors: Some(Box::default()),
            recall_enabled: !legacy,
            ..FirmEmploymentFlows::default()
        };
        let sectors = activity.sectors.as_mut().unwrap();
        let mut schedules = [[0.0; EMPLOYERS]; NUM_SECTORS];
        let horizon = adjustment
            .recovery_months
            .unwrap_or(if legacy { 6 } else { 1 });
        let unwind = |months: Option<u32>| 1.0 - 1.0 / f64::from(months.unwrap_or(horizon));
        let downtime = adjustment
            .reopening_months
            .or(adjustment.recovery_months)
            .unwrap_or(if legacy { 6 } else { 1 });
        let distress_months =
            corrections
                .distress_months
                .unwrap_or(if legacy { EXIT_AFTER_MONTHS } else { 1 });
        let max_expansion = corrections.max_order_expansion.unwrap_or(if legacy {
            MAX_ORDER_EXPANSION
        } else {
            1.0
        });
        let minimum_coverage = corrections.minimum_payroll_coverage.unwrap_or(if legacy {
            MIN_OPERATING_SHARE
        } else {
            0.0
        });
        let shift_reduction =
            corrections
                .max_shift_reduction
                .unwrap_or(if legacy { 0.20 } else { 0.0 });
        let credit_shares =
            corrections
                .credit_shares
                .unwrap_or(if legacy { CREDIT_SHARE } else { ORDER_SHARE });
        if !self.cash_initialized {
            let shares = corrections.opening_cash_shares.unwrap_or(if legacy {
                CASH_SHARE
            } else {
                ORDER_SHARE
            });
            self.initialize_cash(input.cash, shares)?;
        }
        for (s, employers) in self.employers.iter_mut().enumerate() {
            reconcile_cash(employers, input.cash[s])?;
            let opening_balances = employers.map(|firm| firm.cash);
            reconcile_cash(employers, input.cash_after_renewal[s])?;
            let sector = &mut sectors[s];
            sector.orders = input.orders[s];
            sector.upstream_readiness = input.upstream_readiness[s];
            let order_gap = (self.normal_orders[s] - input.orders[s]).max(0.0)
                / self.normal_orders[s].max(1e-9);
            self.normal_orders[s] += (input.orders[s] - self.normal_orders[s]) / 24.0;
            let investment_gap = if !legacy {
                if let Some(rates) = input.investment_rate {
                    let normal = self
                        .normal_investment_rate
                        .get_or_insert_with(|| rates.map(|rate| rate.max(0.0)));
                    let current = rates[s].max(0.0);
                    let gap = ((normal[s] - current).max(0.0) / normal[s].max(1e-6)).min(1.0);
                    normal[s] += (current - normal[s]) / 24.0;
                    gap
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let capital_credit_gap = if !legacy {
                if let Some(fills) = input.capital_credit_fill {
                    let normal = self.normal_capital_credit_fill.get_or_insert(fills);
                    let current = fills[s].clamp(0.0, 1.0);
                    let gap = (normal[s] - current).max(0.0);
                    normal[s] += (current - normal[s]) / 24.0;
                    gap
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let activity_gap = order_gap.max(investment_gap);
            let order_shortfall =
                activity_gap.max(self.order_shortfall[s] * unwind(adjustment.order_recovery_months));
            self.order_shortfall[s] = order_shortfall;
            self.weak_order_months[s] = if order_gap > 0.02 {
                self.weak_order_months[s].saturating_add(1)
            } else {
                0
            };
            let planned = ORDER_SHARE.map(|share| share * input.desired_hours[s]);
            let offer = distribute(input.credit_offer[s], credit_shares)?;
            let cash = employers.map(|firm| firm.cash.max_zero().to_f64() / input.wage);
            let budget: [f64; EMPLOYERS] =
                std::array::from_fn(|f| cash[f] + offer[f].to_f64() / input.wage);
            let mut priority = [0.0; EMPLOYERS];
            let mut spare = [0.0; EMPLOYERS];
            for (f, (firm, report)) in employers.iter_mut().zip(&mut sector.employers).enumerate() {
                flows.opening_jobs += firm.jobs;
                activity.opening_vacancies += firm.vacancies;
                report.labor.opening_jobs = firm.jobs;
                report.labor.opening_vacancies = firm.vacancies;
                report.opening_cash = opening_balances[f];
                report.other_allocated_cash_change = firm.cash - opening_balances[f];
                report.allocated_credit_offer = offer[f];
                report.planned_orders = input.orders[s] * ORDER_SHARE[f];
                report.order_pressure = order_shortfall;
                let cash_coverage = cash[f] / planned[f].max(1e-9);
                let availability_risk =
                    (1.0 - input.credit_approval_shares[s]) * (1.0 - cash_coverage / 1.5).max(0.0);
                let arrears_share = (input.overdue_payroll_hours[s] * credit_shares[f]
                    / planned[f].max(1e-9))
                .min(1.0);
                let rollover_risk = availability_risk.max(arrears_share).max(capital_credit_gap);
                firm.credit_shortfall = rollover_risk
                    .max(firm.credit_shortfall * unwind(adjustment.credit_recovery_months));
                report.credit_pressure = firm.credit_shortfall;
                let sustainable = budget[f] > 0.0 && budget[f] >= minimum_coverage * planned[f];
                if let Some(wait) = firm.inactive_months {
                    if wait > 1 || budget[f] <= 0.0 || (legacy && order_gap > 0.25) {
                        firm.inactive_months = Some(wait.saturating_sub(1));
                        continue;
                    }
                    // Payroll later confirms whether the trial reopening produced paid work.
                    firm.impaired_months = 0;
                }
                firm.impaired_months = if !sustainable && planned[f] > 0.0 {
                    firm.impaired_months.saturating_add(1)
                } else {
                    0
                };
                if firm.impaired_months >= distress_months {
                    firm.inactive_months = Some(downtime);
                    firm.recall_pool = 0.0;
                    report.labor.exits = 1;
                    activity.exit_job_losses += firm.jobs * (1.0 - config.separation_rate);
                    continue;
                }
                priority[f] = planned[f].min(budget[f]);
                spare[f] = (max_expansion * planned[f]).min(budget[f]) - priority[f];
            }

            // Tentative transfers use spare capacity within the same sector.
            let unrouted = (input.desired_hours[s] - priority.iter().sum::<f64>()).max(0.0);
            let transfer = (unrouted / spare.iter().sum::<f64>().max(1e-9)).min(1.0);
            for (f, (firm, report)) in employers.iter_mut().zip(&mut sector.employers).enumerate() {
                let routed = spare[f] * transfer;
                activity.rerouted_order_hours += routed;
                report.proposed_rerouting_hours = routed;
                let shortfall = order_shortfall.max(firm.credit_shortfall);
                let schedule_factor = (1.0 - adjustment.layoff_sensitivity * shortfall).max(0.0);
                let hours = (priority[f] + routed) * schedule_factor;
                report.planned_ordinary_hours = priority[f] * schedule_factor;
                schedules[s][f] = hours;
                let survivors = firm.jobs * (1.0 - config.separation_rate);
                report.labor.separations = firm.jobs - survivors;
                flows.separations += report.labor.separations;
                let shorter_shifts = shift_reduction
                    * (cash[f] / (1.5 * planned[f]).max(1e-9)).min(1.0)
                    * (1.0 - shortfall);
                // A liquid employer can wait through a brief order or supply setback.
                // Persistent weak orders revert to the ordinary short-shift limit.
                let can_wait = hours > 0.0
                    && if legacy {
                        self.weak_order_months[s] < distress_months
                            && cash[f] >= minimum_coverage * survivors.max(planned[f])
                    } else {
                        // Bridge a one-month reduction when the last paid schedule was full
                        // and cash covers the unworked gap. Continued short-time destroys jobs.
                        let bridged_hours = (survivors - hours).max(0.0);
                        cash[f] >= bridged_hours && firm.paid_hours + 1e-9 >= firm.jobs
                    };
                firm.jobs = if can_wait {
                    survivors
                } else {
                    survivors.min(hours / (1.0 - shorter_shifts))
                };
                let layoff = survivors - firm.jobs;
                let viable_schedule =
                    planned[f] * (1.0 - adjustment.layoff_sensitivity * order_shortfall).max(0.0);
                let finance_loss = if firm.inactive_months.is_some() {
                    layoff
                } else {
                    (survivors.min(viable_schedule / (1.0 - shorter_shifts)) - firm.jobs).max(0.0)
                };
                flows.financing_job_losses += finance_loss;
                flows.demand_layoffs += layoff - finance_loss;
                report.labor.layoffs = layoff;
                report.labor.financing_losses = finance_loss;
            }
        }
        let retained: f64 = self.employers.iter().flatten().map(|firm| firm.jobs).sum();
        let participation_scale = (input.workers / retained.max(1e-9)).min(1.0);
        activity.opening_unemployed = (input.workers - flows.opening_jobs).max(0.0);
        let last_employer_pool: f64 = self
            .employers
            .iter()
            .flatten()
            .map(|firm| firm.recall_pool)
            .sum();
        let recall_scale = if !legacy && last_employer_pool > 0.0 {
            (activity.opening_unemployed / last_employer_pool).min(1.0)
        } else {
            0.0
        };
        let mut recall_requests = 0.0;
        let mut total_hiring_pressure = 0.0;
        for (s, employers) in self.employers.iter_mut().enumerate() {
            for (f, (firm, report)) in employers
                .iter_mut()
                .zip(&mut sectors[s].employers)
                .enumerate()
            {
                report.temporary_layoffs = report.labor.layoffs;
                let participation_loss = firm.jobs * (1.0 - participation_scale);
                flows.demand_layoffs += participation_loss;
                report.labor.layoffs += participation_loss;
                firm.jobs *= participation_scale;
                let openings = (schedules[s][f] - firm.jobs).max(0.0);
                let shortfall = self.order_shortfall[s].max(firm.credit_shortfall);
                let willingness = (-adjustment.hiring_sensitivity * shortfall).exp();
                // Only workers already jobless at the opening can return through recall.
                report.opening_recall_pool = firm.recall_pool * recall_scale;
                let recall = (openings * willingness).min(report.opening_recall_pool);
                activity.pending_recalls[s][f] = recall;
                recall_requests += recall;
                let external_openings = openings - recall;
                let kept = firm.vacancies.min(external_openings) * willingness;
                let posted = (external_openings - kept) * config.vacancy_posting_rate * willingness;
                report.labor.vacancy_cancellations = firm.vacancies - kept;
                flows.vacancy_cancellations += report.labor.vacancy_cancellations;
                firm.vacancies = kept + posted;
                flows.vacancies += firm.vacancies;
                flows.unposted_jobs += external_openings - firm.vacancies;
                activity.new_postings += posted;
                report.labor.new_postings = posted;
                let employment_base = report.labor.opening_jobs.max(schedules[s][f]);
                let hire_rate = if employment_base > 0.0 {
                    external_openings / employment_base
                } else {
                    0.0
                };
                // Use prospective need as the monthly counterpart of the hires rate.
                report.recruiting_intensity = if legacy {
                    1.0
                } else {
                    hire_rate.powf(RECRUITING_ELASTICITY)
                };
                total_hiring_pressure += report.recruiting_intensity * firm.vacancies;
            }
        }
        flows.searchers =
            (input.workers - retained * participation_scale - recall_requests).max(0.0);
        // Normalize at the labor-market level to preserve the existing contact scale.
        flows.effective_vacancies = flows.vacancies;
        let intensity_normalizer = if total_hiring_pressure > 0.0 {
            flows.vacancies / total_hiring_pressure
        } else {
            0.0
        };
        let contacts = super::contacts(config, flows.searchers, flows.effective_vacancies);
        let contact_rate = if flows.effective_vacancies > 0.0 {
            contacts / flows.effective_vacancies
        } else {
            0.0
        };
        let mut hours = [0.0; NUM_SECTORS];
        for (s, employers) in self.employers.iter_mut().enumerate() {
            for (f, (firm, report)) in employers
                .iter_mut()
                .zip(&mut sectors[s].employers)
                .enumerate()
            {
                report.recruiting_intensity *= intensity_normalizer;
                let fill = -(-contact_rate * report.recruiting_intensity).exp_m1();
                // Payroll settles recall and external contacts separately.
                let candidates = activity.pending_recalls[s][f] + fill * firm.vacancies;
                report.labor.hires = candidates;
                report.labor.hours = firm.jobs.min(schedules[s][f]) + candidates;
                hours[s] += report.labor.hours;
            }
        }
        flows.firm_employment = Some(activity);
        Ok((hours, flows))
    }

    pub(crate) fn reconcile_sector_cash(
        &mut self,
        sector: usize,
        report: &mut SectorEmployerFlows,
        cash: Money,
    ) -> Result<(), LedgerError> {
        let employers = &mut self.employers[sector];
        let previous = employers.map(|firm| firm.cash);
        reconcile_cash(employers, cash)?;
        for ((firm, report), before) in employers.iter().zip(&mut report.employers).zip(previous) {
            report.other_allocated_cash_change += firm.cash - before;
        }
        Ok(())
    }

    pub(crate) fn wage_bill(report: &SectorEmployerFlows, wage: f64) -> Result<Money, LedgerError> {
        SfcLedger::checked_sum(group_wage_bills(report, wage)?)
    }

    pub(crate) fn credit_need(
        &self,
        sector: usize,
        report: &SectorEmployerFlows,
        wage: f64,
    ) -> Result<Money, LedgerError> {
        SfcLedger::checked_sum(payroll_gaps(&self.employers[sector], report, wage, true)?)
    }

    pub(crate) fn settle_payroll(
        &mut self,
        flows: &mut LaborMarketFlows,
        s: usize,
        wage: f64,
        available_cash: Money,
        advance: Money,
        capped_by_offer: bool,
    ) -> Result<(Money, f64), LedgerError> {
        let activity = flows.firm_employment.as_mut().unwrap();
        let sector = &mut activity.sectors.as_mut().unwrap()[s];
        self.reconcile_sector_cash(s, sector, available_cash - advance)?;
        let gaps = payroll_gaps(&self.employers[s], sector, wage, capped_by_offer)?;
        let allocated = pro_rata_credit_allocation(gaps, advance)?;
        let residual_shares = if activity.recall_enabled {
            ORDER_SHARE
        } else {
            CREDIT_SHARE
        };
        let residual = distribute(
            advance - SfcLedger::checked_sum(allocated)?,
            residual_shares,
        )?;
        for (f, (firm, report)) in self.employers[s]
            .iter_mut()
            .zip(&mut sector.employers)
            .enumerate()
        {
            let draw = allocated[f] + residual[f];
            report.allocated_payroll_draw = draw;
            report.undrawn_credit_offer = (report.allocated_credit_offer - draw).max_zero();
            firm.cash += draw;
        }
        // A signed legacy sector balance may absorb part of a new advance.
        self.reconcile_sector_cash(s, sector, available_cash)?;
        let bills = group_wage_bills(sector, wage)?;
        let mut total_paid = Money::ZERO;
        let mut hours = 0.0;
        for (f, (firm, report)) in self.employers[s]
            .iter_mut()
            .zip(&mut sector.employers)
            .enumerate()
        {
            let paid = bills[f].min(firm.cash.max_zero());
            firm.cash -= paid;
            report.payroll = paid;
            total_paid += paid;
            let labor = &mut report.labor;
            let planned_retained_hours = labor.hours - labor.hires;
            let funded_hours = if paid == bills[f] {
                labor.hours
            } else {
                labor.hours * paid.to_f64() / bills[f].to_f64()
            };
            let retained_hours = funded_hours.min(planned_retained_hours);
            let retained_jobs = if retained_hours < planned_retained_hours {
                firm.jobs * retained_hours / planned_retained_hours
            } else {
                firm.jobs
            };
            let layoffs = firm.jobs - retained_jobs;
            flows.financing_job_losses += layoffs;
            labor.financing_losses += layoffs;
            labor.layoffs += layoffs;
            report.temporary_layoffs += layoffs;
            let hires = if paid == bills[f] {
                labor.hires
            } else {
                (funded_hours - retained_hours).clamp(0.0, labor.hires)
            };
            let recalled = activity.pending_recalls[s][f].min(hires);
            let market_hires = hires - recalled;
            labor.recalled = recalled;
            flows.recalls += recalled;
            flows.matches += market_hires;
            labor.hires = hires;
            let prior_hours_per_job = firm.paid_hours / labor.opening_jobs.max(1e-9);
            labor.restored_retained_hours =
                (retained_hours - retained_jobs * prior_hours_per_job).max(0.0);
            firm.jobs = retained_jobs + hires;
            firm.paid_hours = funded_hours;
            firm.vacancies -= market_hires;
            if paid < bills[f] {
                flows.vacancy_cancellations += firm.vacancies;
                labor.vacancy_cancellations += firm.vacancies;
                firm.vacancies = 0.0;
            }
            if firm.inactive_months.is_some() && funded_hours > 0.0 {
                firm.inactive_months = None;
                labor.entries = 1;
            }
            labor.jobs = firm.jobs;
            labor.hours = funded_hours;
            labor.closing_vacancies = firm.vacancies;
            hours += funded_hours;
        }
        Ok((total_paid, hours))
    }

    pub(crate) fn paid_jobs_and_vacancies(&self) -> ([f64; NUM_SECTORS], [f64; NUM_SECTORS]) {
        (
            self.employers
                .map(|firms| firms.iter().map(|firm| firm.jobs).sum()),
            self.employers
                .map(|firms| firms.iter().map(|firm| firm.vacancies).sum()),
        )
    }

    pub(crate) fn allocate_trade(
        &mut self,
        s: usize,
        sector: &mut SectorEmployerFlows,
        receipts: Money,
        purchases: Money,
    ) -> Result<(), LedgerError> {
        let employers = &mut self.employers[s];
        // The ledger has no ownership of inventory below sector level. The
        // ordinary-hours proxy excludes tentative transfers from revenue weights.
        let weights = sector
            .employers
            .map(|report| report.labor.hours.min(report.planned_ordinary_hours));
        let revenue = distribute(receipts, weights)?;
        for (firm, amount) in employers.iter_mut().zip(revenue) {
            firm.cash += amount;
        }
        let available = employers.map(|firm| firm.cash.max_zero());
        let preferred = distribute(purchases, employers.map(|firm| firm.paid_hours))?;
        let mut costs: [Money; EMPLOYERS] = std::array::from_fn(|f| preferred[f].min(available[f]));
        let residual = purchases - SfcLedger::checked_sum(costs)?;
        let spare: [Money; EMPLOYERS] = std::array::from_fn(|f| available[f] - costs[f]);
        let remaining = pro_rata_credit_allocation(spare, residual)?;
        for f in 0..EMPLOYERS {
            costs[f] += remaining[f];
            employers[f].cash -= costs[f];
            sector.employers[f].allocated_receipts += revenue[f];
            sector.employers[f].allocated_purchases += costs[f];
        }
        sector.settled_receipts += receipts;
        sector.settled_purchases_from_cash += purchases;
        Ok(())
    }

    pub(crate) fn close_month(
        &mut self,
        flows: &mut LaborMarketFlows,
        cash: [Money; NUM_SECTORS],
    ) -> Result<(), LedgerError> {
        let (jobs, vacancies) = self.paid_jobs_and_vacancies();
        flows.closing_paid_jobs = jobs.iter().sum();
        flows.closing_vacancies = vacancies.iter().sum();
        let activity = flows.firm_employment.as_mut().unwrap();
        if flows.vacancies > 0.0 {
            activity.vacancy_fill_rate = flows.matches / flows.vacancies;
        }
        let market_job_finding = if flows.searchers > 0.0 {
            (flows.matches / flows.searchers).min(1.0)
        } else {
            0.0
        };
        let recall_requests: f64 = activity.pending_recalls.iter().flatten().sum();
        if activity.opening_unemployed > 0.0 {
            let market_unemployed = (activity.opening_unemployed - recall_requests).max(0.0);
            activity.reemployed = flows.recalls + market_job_finding * market_unemployed;
            activity.reemployment_rate = activity.reemployed / activity.opening_unemployed;
        }
        for (s, sector) in activity.sectors.as_mut().unwrap().iter_mut().enumerate() {
            self.reconcile_sector_cash(s, sector, cash[s])?;
            for (f, (firm, report)) in self.employers[s]
                .iter_mut()
                .zip(&mut sector.employers)
                .enumerate()
            {
                let attempted = activity.pending_recalls[s][f];
                firm.recall_pool = if activity.recall_enabled && firm.inactive_months.is_none() {
                    // People hired in the general market lose their old recall option.
                    let still_searching = (report.opening_recall_pool - attempted).max(0.0);
                    let unfulfilled_recalls = attempted - report.labor.recalled;
                    (still_searching + report.temporary_layoffs) * (1.0 - market_job_finding)
                        + unfulfilled_recalls
                } else {
                    0.0
                };
                report.closing_recall_pool = firm.recall_pool;
                report.closing_cash = firm.cash;
                let l = report.labor;
                let total = &mut activity.employers[f];
                total.opening_jobs += l.opening_jobs;
                total.jobs += l.jobs;
                total.hours += l.hours;
                total.hires += l.hires;
                total.recalled += l.recalled;
                total.layoffs += l.layoffs;
                total.financing_losses += l.financing_losses;
                total.new_postings += l.new_postings;
                total.opening_vacancies += l.opening_vacancies;
                total.vacancy_cancellations += l.vacancy_cancellations;
                total.closing_vacancies += l.closing_vacancies;
                total.separations += l.separations;
                total.restored_retained_hours += l.restored_retained_hours;
                total.exits += l.exits;
                total.entries += l.entries;
            }
        }
        activity.paid_hours = activity.employers.iter().map(|firm| firm.hours).sum();
        Ok(())
    }
}

fn group_wage_bills(
    report: &SectorEmployerFlows,
    wage: f64,
) -> Result<[Money; EMPLOYERS], LedgerError> {
    let mut bills = [Money::ZERO; EMPLOYERS];
    for (bill, firm) in bills.iter_mut().zip(report.employers) {
        *bill = Money::checked_from_f64(firm.labor.hours * wage)
            .ok_or(LedgerError::ArithmeticOverflow)?;
    }
    Ok(bills)
}

fn payroll_gaps(
    employers: &[Employer; EMPLOYERS],
    report: &SectorEmployerFlows,
    wage: f64,
    capped_by_offer: bool,
) -> Result<[Money; EMPLOYERS], LedgerError> {
    let bills = group_wage_bills(report, wage)?;
    Ok(std::array::from_fn(|f| {
        let gap = (bills[f] - employers[f].cash.max_zero()).max_zero();
        if capped_by_offer {
            gap.min(report.employers[f].allocated_credit_offer)
        } else {
            gap
        }
    }))
}

fn distribute(total: Money, weights: [f64; EMPLOYERS]) -> Result<[Money; EMPLOYERS], LedgerError> {
    let weights = weights.map(Money::from_f64);
    let weights = if weights == [Money::ZERO; EMPLOYERS] {
        ORDER_SHARE.map(Money::from_f64)
    } else {
        weights
    };
    pro_rata_distribute(total, weights)
}

fn distribute_signed(
    total: Money,
    weights: [f64; EMPLOYERS],
) -> Result<[Money; EMPLOYERS], LedgerError> {
    if total >= Money::ZERO {
        return distribute(total, weights);
    }
    let debit = Money::ZERO
        .checked_sub(total)
        .ok_or(LedgerError::ArithmeticOverflow)?;
    Ok(distribute(debit, weights)?.map(|cash| -cash))
}

fn reconcile_cash(employers: &mut [Employer; EMPLOYERS], total: Money) -> Result<(), LedgerError> {
    let available = employers.map(|firm| firm.cash.max_zero());
    let opening = SfcLedger::checked_sum(available)?;
    let balances = if total < Money::ZERO {
        distribute_signed(total, ORDER_SHARE)?
    } else if total >= opening {
        let credit = distribute(total - opening, ORDER_SHARE)?;
        std::array::from_fn(|f| available[f] + credit[f])
    } else {
        pro_rata_credit_allocation(available, total)?
    };
    for (firm, cash) in employers.iter_mut().zip(balances) {
        firm.cash = cash;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sector<T: Copy + Default>(value: T) -> [T; NUM_SECTORS] {
        std::array::from_fn(|s| if s == 0 { value } else { T::default() })
    }

    #[test]
    fn research_recovery_recalls_only_when_previous_employment_and_payroll_allow_it() {
        let adjustment: FirmJobAdjustment =
            serde_json::from_str(r#"{"rules":"research"}"#).unwrap();
        assert_eq!(adjustment.project_corrections, None);
        assert_eq!(adjustment.reopening_months, None);
        let config = LaborMarketMatching {
            separation_rate: 0.0,
            matching_efficiency: 0.56,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: true,
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: Some(adjustment),
        };
        let mut ledger = SfcLedger::new_balanced(sector(400.0));
        let mut firms = FirmEmployment::new(sector(100.0), sector(0.0), sector(100.0));
        firms
            .initialize_cash(ledger.firm_deposits, ORDER_SHARE)
            .unwrap();
        firms.set_group_cash_for_test(
            0,
            [
                Money::from_f64(50.0),
                ledger.firm_deposits[0] - Money::from_f64(52.0),
                Money::from_f64(2.0),
            ],
        );
        for (month, hours) in [(1, 60.0), (2, 100.0)] {
            let (_, mut flows) = firms
                .plan(
                    config,
                    adjustment,
                    FirmLaborInputs {
                        desired_hours: sector(hours),
                        orders: sector(hours),
                        investment_rate: None,
                        capital_credit_fill: None,
                        cash: ledger.firm_deposits,
                        cash_after_renewal: ledger.firm_deposits,
                        credit_offer: [Money::ZERO; NUM_SECTORS],
                        wage: 1.0,
                        upstream_readiness: [1.0; NUM_SECTORS],
                        credit_approval_shares: [1.0; NUM_SECTORS],
                        overdue_payroll_hours: [0.0; NUM_SECTORS],
                        workers: 110.0,
                    },
                )
                .unwrap();
            for s in 0..NUM_SECTORS {
                let (wages, _) = firms
                    .settle_payroll(
                        &mut flows,
                        s,
                        1.0,
                        ledger.firm_deposits[s],
                        Money::ZERO,
                        true,
                    )
                    .unwrap();
                ledger.transfer_deposits(
                    crate::Account::Firm(s),
                    crate::Account::HouseholdHighMpc,
                    wages,
                );
            }
            if month == 1 {
                let receipts = Money::from_f64(70.0);
                ledger.transfer_deposits(
                    crate::Account::HouseholdHighMpc,
                    crate::Account::Firm(0),
                    receipts,
                );
                let f = flows
                    .firm_employment
                    .as_mut()
                    .unwrap()
                    .sectors
                    .as_mut()
                    .unwrap();
                firms
                    .allocate_trade(0, &mut f[0], receipts, Money::ZERO)
                    .unwrap();
            }
            firms.close_month(&mut flows, ledger.firm_deposits).unwrap();
            assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(ledger.tick_flow_imbalance.raw(), 0);
            assert_eq!(flows.matches, 0.0);
            let research = flows.firm_employment.as_ref().unwrap();
            assert_eq!(research.vacancy_fill_rate, 0.0);
            let groups = research.sectors.as_ref().unwrap()[0].employers;
            if month == 1 {
                assert_eq!(groups[0].labor.jobs, 25.0);
                assert_eq!(groups[0].labor.hours, 15.0);
                assert_eq!(groups[2].labor.layoffs, 23.0);
                assert_eq!(groups[2].closing_recall_pool, 23.0);
                assert_eq!(flows.recalls, 0.0);
                firms = serde_json::from_value(serde_json::to_value(&firms).unwrap()).unwrap();
            } else {
                assert!((groups[0].labor.restored_retained_hours - 10.0).abs() < 1e-9);
                assert!(groups[2].labor.recalled > 0.0);
                assert_eq!(groups[2].labor.recalled, flows.recalls);
                assert_eq!(research.reemployed, flows.recalls);
                assert_eq!(groups[2].closing_recall_pool, 23.0 - flows.recalls);
            }
            assert!(
                (flows.opening_jobs
                    - flows.separations
                    - flows.demand_layoffs
                    - flows.financing_job_losses
                    + flows.hires()
                    - flows.closing_paid_jobs)
                    .abs()
                    < 1e-9
            );
        }
    }

    #[test]
    fn research_candidate_gives_fast_expanding_groups_more_contacts_per_vacancy() {
        let config = crate::PresetSuite::by_id("reality_policy_candidate")
            .unwrap()
            .physics
            .labor_market_matching
            .unwrap();
        let adjustment = config.job_adjustment.unwrap();
        assert_eq!(adjustment.rules, FirmJobRules::Research);
        let mut firms = FirmEmployment::new(sector(80.0), sector(0.0), sector(100.0));
        firms.employers[0][0].jobs = 10.0;
        firms.employers[0][2].jobs = 24.0;
        let cash = sector(Money::from_f64(120.0));
        let (_, flows) = firms
            .plan(
                config,
                adjustment,
                FirmLaborInputs {
                    desired_hours: sector(100.0),
                    orders: sector(100.0),
                    investment_rate: None,
                    capital_credit_fill: None,
                    cash,
                    cash_after_renewal: cash,
                    credit_offer: [Money::ZERO; NUM_SECTORS],
                    wage: 1.0,
                    upstream_readiness: [1.0; NUM_SECTORS],
                    credit_approval_shares: [1.0; NUM_SECTORS],
                    overdue_payroll_hours: [0.0; NUM_SECTORS],
                    workers: 125.0,
                },
            )
            .unwrap();
        let report = flows.firm_employment.unwrap().sectors.unwrap()[0];
        let [fast, _, slow] = report.employers;
        assert_eq!(fast.opening_cash, slow.opening_cash);
        assert!(fast.recruiting_intensity > slow.recruiting_intensity);
        assert!(
            fast.labor.hires / fast.labor.new_postings > slow.labor.hires / slow.labor.new_postings
        );
        assert!(report.employers.iter().map(|g| g.labor.hires).sum::<f64>() <= flows.searchers);
    }

    #[test]
    fn research_project_corrections_require_explicit_values() {
        let config = crate::PresetSuite::by_id("reality_policy_candidate")
            .unwrap()
            .physics
            .labor_market_matching
            .unwrap();
        let research = config.job_adjustment.unwrap();
        let corrected: FirmJobAdjustment = serde_json::from_str(
            r#"{
            "rules": "research",
            "reopening_months": 6,
            "project_corrections": {
                "opening_cash_shares": [0.16, 0.50, 0.34],
                "minimum_payroll_coverage": 0.55,
                "distress_months": 3,
                "max_order_expansion": 1.25
            }
        }"#,
        )
        .unwrap();
        corrected.validate().unwrap();
        let mut original = FirmEmployment::new(sector(100.0), sector(0.0), sector(100.0));
        let mut overridden = original.clone();
        let inputs = || FirmLaborInputs {
            desired_hours: sector(100.0),
            orders: sector(100.0),
            investment_rate: None,
            capital_credit_fill: None,
            cash: sector(Money::from_f64(100.0)),
            cash_after_renewal: sector(Money::from_f64(100.0)),
            credit_offer: [Money::ZERO; NUM_SECTORS],
            wage: 1.0,
            upstream_readiness: [1.0; NUM_SECTORS],
            credit_approval_shares: [1.0; NUM_SECTORS],
            overdue_payroll_hours: [0.0; NUM_SECTORS],
            workers: 105.0,
        };
        let (_, base) = original.plan(config, research, inputs()).unwrap();
        let (_, changed) = overridden.plan(config, corrected, inputs()).unwrap();
        let first = base.firm_employment.unwrap().sectors.unwrap()[0];
        let second = changed.firm_employment.unwrap().sectors.unwrap()[0];
        assert_eq!(
            first.employers.map(|f| f.opening_cash),
            [25.0, 50.0, 25.0].map(Money::from_f64)
        );
        assert_eq!(
            second.employers.map(|f| f.opening_cash),
            [16.0, 50.0, 34.0].map(Money::from_f64)
        );
        assert_eq!(second.employers[0].proposed_rerouting_hours, 0.0);
        assert_eq!(first.employers[2].proposed_rerouting_hours, 0.0);
        assert!(second.employers[2].proposed_rerouting_hours > 0.0);
    }

    #[test]
    fn unfunded_matches_do_not_turn_into_hires_or_industry_wide_payroll_cuts() {
        let mut ledger = SfcLedger::new_balanced(sector(400.0));
        let mut firms = FirmEmployment::new(sector(40.0), sector(0.0), sector(100.0));
        firms
            .initialize_cash(ledger.firm_deposits, CASH_SHARE)
            .unwrap();
        firms.set_group_cash_for_test(
            0,
            [
                Money::ZERO,
                ledger.firm_deposits[0] - Money::from_f64(25.0),
                Money::from_f64(25.0),
            ],
        );
        let adjustment = FirmJobAdjustment {
            hiring_sensitivity: 4.0,
            layoff_sensitivity: 0.25,
            recovery_months: Some(6),
            ..FirmJobAdjustment::default()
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
        let (_, mut flows) = firms
            .plan(
                config,
                adjustment,
                FirmLaborInputs {
                    desired_hours: sector(100.0),
                    orders: sector(100.0),
                    investment_rate: None,
                    capital_credit_fill: None,
                    cash: ledger.firm_deposits,
                    cash_after_renewal: ledger.firm_deposits,
                    credit_offer: sector(Money::from_f64(100.0)),
                    wage: 1.0,
                    upstream_readiness: [1.0; NUM_SECTORS],
                    credit_approval_shares: [1.0; NUM_SECTORS],
                    overdue_payroll_hours: [0.0; NUM_SECTORS],
                    workers: 105.0,
                },
            )
            .unwrap();
        let planned = flows
            .firm_employment
            .as_ref()
            .unwrap()
            .sectors
            .as_ref()
            .unwrap()[0];
        assert!(planned.employers[0].labor.hires > 0.0);
        for s in 0..NUM_SECTORS {
            let draw = if s == 0 {
                ledger.post_payroll_loan(s, Money::from_f64(5.0)).unwrap()
            } else {
                Money::ZERO
            };
            let (payroll, _) = firms
                .settle_payroll(&mut flows, s, 1.0, ledger.firm_deposits[s], draw, true)
                .unwrap();
            ledger.transfer_deposits(
                crate::Account::Firm(s),
                crate::Account::HouseholdHighMpc,
                payroll,
            );
        }
        firms.close_month(&mut flows, ledger.firm_deposits).unwrap();
        let sector = flows.firm_employment.unwrap().sectors.unwrap()[0];
        let thin = sector.employers[0];
        assert_eq!(thin.payroll, Money::from_f64(5.0));
        assert_eq!(thin.undrawn_credit_offer, Money::from_f64(25.0));
        assert!((thin.labor.hours - 5.0).abs() < 1e-6);
        assert!(thin.labor.layoffs > 0.0 && thin.labor.hires == 0.0);
        assert_eq!(thin.labor.new_postings, thin.labor.vacancy_cancellations);
        for f in 1..EMPLOYERS {
            let firm = sector.employers[f];
            assert_eq!(firm.labor.hires, planned.employers[f].labor.hires);
            assert_eq!(firm.labor.hours, planned.employers[f].labor.hours);
            assert_eq!(firm.allocated_payroll_draw, Money::ZERO);
            assert_eq!(firm.undrawn_credit_offer, firm.allocated_credit_offer);
        }
        assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        assert_eq!(ledger.tick_flow_imbalance.raw(), 0);
    }

    #[test]
    fn research_persistent_short_time_destroys_jobs_even_with_small_hours_bounce() {
        let adjustment: FirmJobAdjustment =
            serde_json::from_str(r#"{"rules":"research"}"#).unwrap();

        // Case A: 1-month short-time bridge works, then a small hours bounce in month 2 still
        // triggers layoffs because month 1 was not a full schedule; month 3 recalls them cleanly.
        let config_a = LaborMarketMatching {
            separation_rate: 0.0,
            matching_efficiency: 0.56,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: true,
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: Some(adjustment),
        };
        let mut ledger_a = SfcLedger::new_balanced(sector(4000.0));
        let mut firms_a = FirmEmployment::new(sector(100.0), sector(0.0), sector(100.0));
        firms_a
            .initialize_cash(ledger_a.firm_deposits, ORDER_SHARE)
            .unwrap();
        for (month, desired) in [(1, 60.0), (2, 68.0), (3, 100.0)] {
            let (_, mut flows) = firms_a
                .plan(
                    config_a,
                    adjustment,
                    FirmLaborInputs {
                        desired_hours: sector(desired),
                        orders: sector(100.0),
                        investment_rate: None,
                        capital_credit_fill: None,
                        cash: ledger_a.firm_deposits,
                        cash_after_renewal: ledger_a.firm_deposits,
                        credit_offer: [Money::ZERO; NUM_SECTORS],
                        wage: 1.0,
                        upstream_readiness: [1.0; NUM_SECTORS],
                        credit_approval_shares: [1.0; NUM_SECTORS],
                        overdue_payroll_hours: [0.0; NUM_SECTORS],
                        workers: 110.0,
                    },
                )
                .unwrap();
            for s in 0..NUM_SECTORS {
                let (wages, _) = firms_a
                    .settle_payroll(
                        &mut flows,
                        s,
                        1.0,
                        ledger_a.firm_deposits[s],
                        Money::ZERO,
                        true,
                    )
                    .unwrap();
                ledger_a.transfer_deposits(
                    crate::Account::Firm(s),
                    crate::Account::HouseholdHighMpc,
                    wages,
                );
            }
            firms_a
                .close_month(&mut flows, ledger_a.firm_deposits)
                .unwrap();
            assert_eq!(ledger_a.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(ledger_a.tick_flow_imbalance.raw(), 0);
            let group0 = flows.firm_employment.as_ref().unwrap().sectors.as_ref().unwrap()[0]
                .employers[0];
            match month {
                1 => {
                    assert!((group0.labor.jobs - 25.0).abs() < 1e-9);
                    assert!((group0.labor.hours - 15.0).abs() < 1e-9);
                    assert_eq!(group0.labor.layoffs, 0.0);
                    assert_eq!(group0.closing_recall_pool, 0.0);
                }
                2 => {
                    assert!((group0.labor.jobs - 17.0).abs() < 1e-9);
                    assert!((group0.labor.hours - 17.0).abs() < 1e-9);
                    assert!((group0.labor.layoffs - 8.0).abs() < 1e-9);
                    assert!((group0.closing_recall_pool - 8.0).abs() < 1e-9);
                }
                3 => {
                    assert!((group0.labor.recalled - 8.0).abs() < 1e-9);
                    assert_eq!(group0.labor.hires - group0.labor.recalled, 0.0);
                    assert!((group0.labor.jobs - 25.0).abs() < 1e-9);
                    assert!((group0.labor.hours - 25.0).abs() < 1e-9);
                    assert!(group0.closing_recall_pool.abs() < 1e-9);
                }
                _ => unreachable!(),
            }
        }

        // Case B: gradual < 1%/month decline still cannot bridge a second month even when last
        // month's paid hours exceed post-separation survivors.
        let config_b = LaborMarketMatching {
            separation_rate: 0.01,
            matching_efficiency: 0.56,
            unemployment_elasticity: 0.5,
            finance_constrained_vacancies: true,
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: Some(adjustment),
        };
        let mut ledger_b = SfcLedger::new_balanced(sector(4000.0));
        let mut firms_b = FirmEmployment::new(sector(100.0), sector(0.0), sector(100.0));
        firms_b
            .initialize_cash(ledger_b.firm_deposits, ORDER_SHARE)
            .unwrap();
        for (month, desired) in [(1, 4.0 * 24.65), (2, 4.0 * 24.30)] {
            let (_, mut flows) = firms_b
                .plan(
                    config_b,
                    adjustment,
                    FirmLaborInputs {
                        desired_hours: sector(desired),
                        orders: sector(100.0),
                        investment_rate: None,
                        capital_credit_fill: None,
                        cash: ledger_b.firm_deposits,
                        cash_after_renewal: ledger_b.firm_deposits,
                        credit_offer: [Money::ZERO; NUM_SECTORS],
                        wage: 1.0,
                        upstream_readiness: [1.0; NUM_SECTORS],
                        credit_approval_shares: [1.0; NUM_SECTORS],
                        overdue_payroll_hours: [0.0; NUM_SECTORS],
                        workers: 110.0,
                    },
                )
                .unwrap();
            for s in 0..NUM_SECTORS {
                let (wages, _) = firms_b
                    .settle_payroll(
                        &mut flows,
                        s,
                        1.0,
                        ledger_b.firm_deposits[s],
                        Money::ZERO,
                        true,
                    )
                    .unwrap();
                ledger_b.transfer_deposits(
                    crate::Account::Firm(s),
                    crate::Account::HouseholdHighMpc,
                    wages,
                );
            }
            firms_b
                .close_month(&mut flows, ledger_b.firm_deposits)
                .unwrap();
            assert_eq!(ledger_b.net_financial_assets_raw().unwrap(), 0);
            assert_eq!(ledger_b.tick_flow_imbalance.raw(), 0);
            let group0 = flows.firm_employment.as_ref().unwrap().sectors.as_ref().unwrap()[0]
                .employers[0];
            if month == 1 {
                assert!((group0.labor.jobs - 24.75).abs() < 1e-9);
                assert!((group0.labor.hours - 24.65).abs() < 1e-9);
                assert_eq!(group0.labor.layoffs, 0.0);
            } else {
                assert!((group0.labor.jobs - 24.30).abs() < 1e-9);
                assert!((group0.labor.layoffs - 0.2025).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn research_capital_credit_and_investment_contraction_dampen_hiring_without_disturbing_calm_steady_state() {
        let config = crate::PresetSuite::by_id("reality_policy_candidate")
            .unwrap()
            .physics
            .labor_market_matching
            .unwrap();
        let adjustment = config.job_adjustment.unwrap();
        assert_eq!(adjustment.rules, FirmJobRules::Research);
        assert!(adjustment.hiring_sensitivity > 0.0);

        let mut calm = FirmEmployment::new(sector(100.0), sector(0.0), sector(100.0));
        let cash = sector(Money::from_f64(400.0));
        let calm_inputs = |inv_rate: f64, cap_fill: f64| FirmLaborInputs {
            desired_hours: sector(100.0),
            orders: sector(100.0),
            investment_rate: Some([inv_rate; NUM_SECTORS]),
            capital_credit_fill: Some([cap_fill; NUM_SECTORS]),
            cash,
            cash_after_renewal: cash,
            credit_offer: [Money::ZERO; NUM_SECTORS],
            wage: 1.0,
            upstream_readiness: [1.0; NUM_SECTORS],
            credit_approval_shares: [1.0; NUM_SECTORS],
            overdue_payroll_hours: [0.0; NUM_SECTORS],
            workers: 110.0,
        };
        // First month establishes calm normal baselines with zero shortfall.
        let (_, calm_m1) = calm.plan(config, adjustment, calm_inputs(0.008, 1.0)).unwrap();
        let calm_sec1 = calm_m1.firm_employment.as_ref().unwrap().sectors.as_ref().unwrap()[0];
        assert_eq!(calm_sec1.employers[0].order_pressure, 0.0);
        assert_eq!(calm_sec1.employers[0].credit_pressure, 0.0);

        let mut tightened = calm.clone();
        // Month 2: calm stays neutral while capital credit fill and investment rate contract.
        let (_, calm_m2) = calm.plan(config, adjustment, calm_inputs(0.008, 1.0)).unwrap();
        let (_, tight_m2) = tightened
            .plan(config, adjustment, calm_inputs(0.004, 0.50))
            .unwrap();
        let calm_sec2 = calm_m2.firm_employment.as_ref().unwrap().sectors.as_ref().unwrap()[0];
        let tight_sec2 = tight_m2.firm_employment.as_ref().unwrap().sectors.as_ref().unwrap()[0];
        assert_eq!(calm_sec2.employers[0].order_pressure, 0.0);
        assert_eq!(calm_sec2.employers[0].credit_pressure, 0.0);
        assert!(tight_sec2.employers[0].order_pressure > 0.45);
        assert!(tight_sec2.employers[0].credit_pressure > 0.45);
        assert!(
            tight_m2.firm_employment.as_ref().unwrap().new_postings
                < calm_m2.firm_employment.as_ref().unwrap().new_postings,
            "capital credit and investment tightening should curb new vacancy postings"
        );

        // Month 3: once capital credit and investment return to normal, caution unwinds gradually.
        let (_, recovery_m3) = tightened
            .plan(config, adjustment, calm_inputs(0.008, 1.0))
            .unwrap();
        let rec_sec3 = recovery_m3.firm_employment.as_ref().unwrap().sectors.as_ref().unwrap()[0];
        assert!(rec_sec3.employers[0].credit_pressure > 0.0);
        assert!(rec_sec3.employers[0].credit_pressure < tight_sec2.employers[0].credit_pressure);
        assert!(rec_sec3.employers[0].order_pressure > 0.0);
        assert!(rec_sec3.employers[0].order_pressure < tight_sec2.employers[0].order_pressure);
    }
}
