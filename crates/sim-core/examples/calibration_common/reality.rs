use super::{DATA_WINDOWS, Estimate, MOMENTS, avg, hac_se, slope};
use sim_core::{AblationConfig, ExogenousShock, PresetSuite, SimulationEngine};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::ops::Range;
use std::path::Path;

pub const DATASET: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../analysis/calibration/reality_anchors/v1/reality_anchors_1990Q1_2019Q4.csv",
);
const OUTPUT: &str = "target/calibration/smm-reality-anchors-v1";
const SAMPLE_QUARTERS: usize = 120;
const PANIC_START_SAMPLE_MONTH: usize = (2008 - 1990) * 12 + 9;
const PANIC_DURATION_MONTHS: u64 = 6;
const FROZEN_V14: &str = include_str!(
    "../../../../analysis/calibration/reality_anchored_v14/reality_anchors_v1_moments_seed42.csv"
);
const FROZEN_NFCI_V1: &str = include_str!(
    "../../../../analysis/calibration/reality_flow_nfci_v1/moments_seed42.csv"
);
const MONTHLY_NFCI: &str = include_str!(
    "../../../../analysis/calibration/reality_anchors/v1/chicago_nfci_monthly_1989-12_2019-12.csv"
);
const FIT_MONTHS: usize = 20 * 12;

#[derive(Clone, Copy)]
enum Experiment {
    Panic2008,
    FinancialConditions,
    FinancialConditionsWide,
    SettledOriginalConditions,
    LaborPaperConditions,
}

impl Experiment {
    fn id(self) -> &'static str {
        match self {
            Self::Panic2008 => "2008-09-financial-panic",
            Self::FinancialConditions => "reality-flow-nfci-v1",
            Self::FinancialConditionsWide => "reality-flow-nfci-v2",
            Self::SettledOriginalConditions => "reality-settled-nfci-v1",
            Self::LaborPaperConditions => "reality-settled-nfci-v1-labor-paper",
        }
    }

    fn settled(self) -> bool {
        matches!(self, Self::FinancialConditionsWide | Self::SettledOriginalConditions | Self::LaborPaperConditions)
    }
}

pub(crate) struct FinancialConditions {
    lagged_months: Vec<f64>,
    threshold: f64,
    full_stress: f64,
    lower_percentile: usize,
}

impl FinancialConditions {
    pub(crate) fn load(lower_percentile: usize) -> Result<Self, Box<dyn Error>> {
        let mut values = Vec::with_capacity(3 * SAMPLE_QUARTERS + 1);
        for (i, line) in MONTHLY_NFCI.lines().skip(1).enumerate() {
            let ordinal = 1989 * 12 + 11 + i;
            let expected = format!("{}-{:02}", ordinal / 12, ordinal % 12 + 1);
            let cells: Vec<_> = line.split(',').collect();
            if cells.len() != 3 || cells[0] != expected || !matches!(cells[2], "4" | "5") {
                return Err(format!("invalid frozen NFCI month {expected}").into());
            }
            let value: f64 = cells[1].parse()?;
            if !value.is_finite() {
                return Err(format!("nonfinite NFCI value for {expected}").into());
            }
            values.push(value);
        }
        if values.len() != 3 * SAMPLE_QUARTERS + 1 {
            return Err("wrong number of monthly NFCI values".into());
        }
        // Dec 1989 is the lag for Jan 1990 and Dec 2019 has no in-sample successor.
        values.pop();
        let mut fit = values[..FIT_MONTHS].to_vec();
        fit.sort_unstable_by(f64::total_cmp);
        let threshold = fit[(fit.len() * lower_percentile).div_ceil(100) - 1];
        let full_stress = fit[(fit.len() * 95).div_ceil(100) - 1];
        if full_stress <= threshold {
            return Err("NFCI stress cutoffs are degenerate".into());
        }
        Ok(Self { lagged_months: values, threshold, full_stress, lower_percentile })
    }

    pub(crate) fn intensity(&self, month: usize) -> f64 {
        ((self.lagged_months[month] - self.threshold) / (self.full_stress - self.threshold)).clamp(0.0, 1.0)
    }
}

const DEFINITIONS: [(&str, &str); MOMENTS.len()] = [
    ("nominal_gdp_less_private_wages_share_mean", "proxy_only"),
    ("gross_business_fixed_formation_gdp_mean", "proxy_only"),
    ("firm_bank_principal_gdp_saar_mean", "proxy_only"),
    ("industrial_capacity_utilization_mean", "proxy_only"),
    ("unemployment_mean", "comparable"),
    ("unemployment_sd", "comparable"),
    ("private_cash_wage_growth_unemployment_slope", "proxy_only"),
];

#[derive(Default)]
struct Quarter {
    cash_wage_residual: Option<f64>,
    investment_share: Option<f64>,
    loan_share: Option<f64>,
    industrial_utilization: Option<f64>,
    unemployment: Option<f64>,
    wage_index: Option<f64>,
}

fn load() -> Result<Vec<Quarter>, Box<dyn Error>> {
    let csv = fs::read_to_string(DATASET).map_err(|error| format!("{DATASET}: {error}"))?;
    let mut lines = csv.lines();
    let header = lines.next().ok_or("missing reality anchors header")?;
    let columns = header.trim_start_matches('\u{feff}').split(',').collect::<Vec<_>>();
    let column = |names: &[&str]| -> Result<usize, Box<dyn Error>> {
        columns.iter().position(|column| names.iter().any(|name| column.eq_ignore_ascii_case(name)))
            .ok_or_else(|| format!("missing reality anchors column {}", names[0]).into())
    };
    let quarter = column(&["quarter"])?;
    let investment = column(&["pnfi_bn_usd_saar"])?;
    let nominal_gdp = column(&["gdp_bn_usd_saar"])?;
    let loans = column(&["z1_nf_business_depository_loans_bn_usd_eop"])?;
    let wage_index = column(&["eciwag_private_wages_index_sa"])?;
    let industrial_utilization = column(&["tcu_pct_qmean"])?;
    let unemployment = column(&["unrate_pct_qmean"])?;
    let private_cash_wages = column(&[
        "private_wage_disbursements_bn_usd_saar",
        "a132rc1q027sbea_bn_usd_saar",
        "A132RC1Q027SBEA",
    ])?;
    let mut quarters = Vec::with_capacity(SAMPLE_QUARTERS);
    for (index, line) in lines.enumerate() {
        let cells = line.split(',').collect::<Vec<_>>();
        let expected = format!("{}Q{}", 1990 + index / 4, 1 + index % 4);
        if cells.len() != columns.len() || cells[quarter] != expected {
            return Err(format!("invalid or missing reality anchors quarter {expected}").into());
        }
        let number = |col: usize| -> Result<Option<f64>, Box<dyn Error>> {
            match cells[col].trim() {
                "" | "." => Ok(None),
                cell => {
                    let value: f64 = cell.parse()?;
                    if !value.is_finite() || value < 0.0 {
                        return Err(format!("invalid {} for {expected}", columns[col]).into());
                    }
                    Ok(Some(value))
                }
            }
        };
        let gdp = number(nominal_gdp)?.filter(|value| *value > 0.0);
        let ratio = |numerator: Option<f64>| numerator.zip(gdp).map(|(n, d)| n / d);
        quarters.push(Quarter {
            cash_wage_residual: ratio(number(private_cash_wages)?).map(|share| 1.0 - share),
            investment_share: ratio(number(investment)?),
            loan_share: ratio(number(loans)?),
            wage_index: number(wage_index)?.filter(|index| *index > 0.0),
            industrial_utilization: number(industrial_utilization)?.map(|pct| pct / 100.0),
            unemployment: number(unemployment)?.map(|pct| pct / 100.0),
        });
    }
    if quarters.len() != SAMPLE_QUARTERS {
        return Err(format!("expected {SAMPLE_QUARTERS} reality anchors quarters, got {}", quarters.len()).into());
    }
    Ok(quarters)
}

#[derive(Default)]
struct QuarterTotals {
    gdp: f64,
    firm_cash_wages: f64,
    gross_formation: f64,
    industrial_output: f64,
    industrial_capacity: f64,
    unemployment: f64,
}

#[derive(Default)]
struct CreditFlows {
    originations: i128,
    payroll_originations: i128,
    repayments: i128,
    withheld: i128,
    stress_months: usize,
    cumulative_intensity: f64,
    replacement_orders_paid: i128,
    replacement_orders_unpaid: i128,
    inferred_gross_fixed_formation: f64,
    settled_capital: SettledCapital,
    employment: EmploymentActivity,
}

#[derive(Default)]
struct SettledCapital {
    ordered: i128,
    deliverable: i128,
    paid: i128,
    self_funded: i128,
    originations: i128,
    repayments: i128,
    writeoffs: i128,
    closing_principal: i128,
    installed: f64,
}

#[derive(Default)]
struct EmploymentActivity {
    vacancies: f64,
    effective_vacancies: f64,
    matches: f64,
    separations: f64,
    demand_layoffs: f64,
    financing_losses: f64,
    vacancy_cancellations: f64,
    closing_vacancies: f64,
    unposted_jobs: f64,
    closing_paid_jobs: f64,
}

fn run(
    suite: PresetSuite,
    seed: u64,
    burn_in: usize,
    experiment: Option<Experiment>,
    financial: Option<&FinancialConditions>,
) -> Result<(Vec<Quarter>, u64, [CreditFlows; 2]), Box<dyn Error>> {
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    engine.set_world_physics(suite.physics)?;
    let mut quarters = Vec::with_capacity(SAMPLE_QUARTERS);
    let mut sums = QuarterTotals::default();
    let mut credit_flows = [CreditFlows::default(), CreditFlows::default()];
    let mut preceding_capital_principal = 0_i128;
    let mut hash = 0xcbf29ce484222325_u64;
    for tick in 1..=burn_in + 3 * SAMPLE_QUARTERS {
        if matches!(experiment, Some(Experiment::Panic2008)) && tick == burn_in + PANIC_START_SAMPLE_MONTH {
            engine.trigger_shock(ExogenousShock::FinancialPanic, PANIC_DURATION_MONTHS);
        }
        let credit = financial.filter(|_| tick > burn_in).map(|input| {
            let month = tick - burn_in - 1;
            (usize::from(month >= FIT_MONTHS), input.intensity(month))
        });
        if let Some((_, intensity)) = credit {
            engine.trigger_intense_financial_panic(intensity, 1)?;
        }
        let (report, flows) = engine.step_with_calibration_flows(suite.policy.clone())
            .map_err(|error| format!("tick {tick}: {error}"))?;
        let residual = engine.state.ledger.net_financial_assets_raw()?;
        if residual != 0 {
            return Err(format!("tick {tick}: exact SFC residual {residual}").into());
        }
        if experiment.is_some_and(Experiment::settled) {
            let capital = flows.capital_settlement.as_ref().ok_or("missing capital settlement report")?;
            let payments = capital.self_funded.checked_add(capital.loan_originations)
                .ok_or("capital payment sum overflow")?;
            let outstanding = preceding_capital_principal.checked_add(capital.loan_originations.raw())
                .and_then(|n| n.checked_sub(capital.principal_repaid.raw()))
                .and_then(|n| n.checked_sub(capital.principal_written_off.raw()))
                .ok_or("capital principal reconciliation overflow")?;
            if capital.ordered < capital.deliverable || capital.deliverable < capital.paid
                || capital.paid != payments || outstanding != capital.outstanding_principal.raw()
                || !capital.installed_capital.is_finite() || capital.installed_capital < 0.0
                || (capital.paid.raw() > 0) != (capital.installed_capital > 0.0)
                || flows.gross_fixed_formation_estimate != capital.paid.to_f64()
            {
                return Err(format!("tick {tick}: inconsistent capital settlement").into());
            }
            preceding_capital_principal = outstanding;
            if let Some((window, _)) = credit {
                let sums = &mut credit_flows[window].settled_capital;
                for (total, amount) in [
                    (&mut sums.ordered, capital.ordered), (&mut sums.deliverable, capital.deliverable),
                    (&mut sums.paid, capital.paid), (&mut sums.self_funded, capital.self_funded),
                    (&mut sums.originations, capital.loan_originations),
                    (&mut sums.repayments, capital.principal_repaid), (&mut sums.writeoffs, capital.principal_written_off),
                ] {
                    *total = total.checked_add(amount.raw()).ok_or("capital flow sum overflow")?;
                }
                sums.closing_principal = outstanding;
                sums.installed += capital.installed_capital;
                let labor = report.labor_market_flows.as_ref().ok_or("missing labor market flows")?;
                let jobs = &mut credit_flows[window].employment;
                jobs.vacancies += labor.vacancies;
                jobs.effective_vacancies += labor.effective_vacancies;
                jobs.matches += labor.matches;
                jobs.separations += labor.separations;
                jobs.demand_layoffs += labor.demand_layoffs;
                jobs.financing_losses += labor.financing_job_losses;
                jobs.vacancy_cancellations += labor.vacancy_cancellations;
                jobs.closing_vacancies += labor.closing_vacancies;
                jobs.unposted_jobs += labor.unposted_jobs;
                jobs.closing_paid_jobs += labor.closing_paid_jobs;
            }
        }
        if tick <= burn_in {
            continue;
        }
        if let Some((window, intensity)) = credit {
            let report = report.payroll_credit.as_ref().ok_or("missing bank flow report")?;
            let sums = &mut credit_flows[window];
            for (total, amount) in [
                (&mut sums.originations, &report.bank_originations_raw),
                (&mut sums.payroll_originations, &report.bank_payroll_originations_raw),
                (&mut sums.repayments, &report.bank_principal_repayments_raw),
                (&mut sums.withheld, &report.panic_credit_withheld_raw),
            ] {
                *total = total.checked_add(amount.parse()?).ok_or("bank flow sum overflow")?;
            }
            sums.stress_months += usize::from(intensity > 0.0);
            sums.cumulative_intensity += intensity;
            sums.replacement_orders_paid = sums.replacement_orders_paid
                .checked_add(flows.replacement_orders_paid.raw()).ok_or("replacement payment sum overflow")?;
            sums.replacement_orders_unpaid = sums.replacement_orders_unpaid
                .checked_add(flows.replacement_orders_unpaid.raw()).ok_or("unpaid replacement sum overflow")?;
            sums.inferred_gross_fixed_formation += flows.gross_fixed_formation_estimate;
        }
        let principal = engine.state.ledger.total_loans().to_f64();
        let inputs = [
            report.nominal_gdp, report.unemployment_rate, principal,
            flows.firm_cash_wages_paid, flows.firm_employed_labor,
            flows.gross_fixed_formation_estimate, flows.industrial_output_at_base_prices,
            flows.industrial_capacity_at_base_prices,
        ];
        if inputs.iter().any(|value| !value.is_finite())
            || report.nominal_gdp <= 0.0 || flows.industrial_capacity_at_base_prices <= 0.0
        {
            return Err(format!("tick {tick}: unusable empirical comparison inputs").into());
        }
        for byte in (tick as u64).to_le_bytes().into_iter().chain(inputs.into_iter().flat_map(f64::to_le_bytes)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        sums.gdp += report.nominal_gdp;
        sums.firm_cash_wages += flows.firm_cash_wages_paid;
        sums.gross_formation += flows.gross_fixed_formation_estimate;
        sums.industrial_output += flows.industrial_output_at_base_prices;
        sums.industrial_capacity += flows.industrial_capacity_at_base_prices;
        sums.unemployment += report.unemployment_rate;
        if tick % 3 == 0 {
            let wage = flows.firm_cash_wages_paid / flows.firm_employed_labor;
            quarters.push(Quarter {
                cash_wage_residual: Some(1.0 - sums.firm_cash_wages / sums.gdp),
                investment_share: Some(sums.gross_formation / sums.gdp),
                loan_share: Some(principal / (4.0 * sums.gdp)),
                industrial_utilization: Some(sums.industrial_output / sums.industrial_capacity),
                unemployment: Some(sums.unemployment / 3.0),
                wage_index: (wage.is_finite() && wage > 0.0).then_some(wage),
            });
            sums = QuarterTotals::default();
        }
    }
    Ok((quarters, hash, credit_flows))
}

pub(crate) fn location(points: Vec<(usize, f64)>, dispersion: bool) -> Option<Estimate> {
    if points.is_empty() {
        return None;
    }
    let mean = avg(points.iter().map(|(_, x)| *x));
    let variance = avg(points.iter().map(|(_, x)| (x - mean).powi(2)));
    let value = if dispersion { variance.sqrt() } else { mean };
    let scores = points.into_iter().map(|(i, x)| {
        let centered = x - mean;
        let score = if !dispersion {
            centered
        } else if value > 0.0 {
            (centered.powi(2) - variance) / (2.0 * value)
        } else {
            0.0
        };
        (i, score)
    }).collect::<Vec<_>>();
    Some(Estimate { value, se: hac_se(&scores), scores })
}

pub(crate) fn unemployment_anchors() -> Result<Vec<f64>, Box<dyn Error>> {
    load()?.into_iter().map(|q| q.unemployment.ok_or_else(|| "missing unemployment anchor".into())).collect()
}

fn wage_point(data: &[Quarter], i: usize) -> Option<(usize, f64, f64)> {
    let growth = data[i].wage_index? / data[i - 4].wage_index? - 1.0;
    Some((i, data[i - 1].unemployment?, growth))
}

fn compare(
    empirical: &[Quarter],
    model: &[Quarter],
    window: Range<usize>,
    moment: usize,
) -> Result<(Option<Estimate>, Option<Estimate>, usize), Box<dyn Error>> {
    if moment == DEFINITIONS.len() - 1 {
        let target = (window.start.max(4)..window.end).filter_map(|i| wage_point(empirical, i))
            .collect::<Vec<_>>();
        let simulated = target.iter().map(|&(i, _, _)| wage_point(model, i)
            .ok_or_else(|| format!("model wage or lagged unemployment missing in matched quarter {}", i + 1)))
            .collect::<Result<Vec<_>, _>>()?;
        let n = target.len();
        return Ok((slope(target), slope(simulated), n));
    }
    let field = |q: &Quarter| match moment {
        0 => q.cash_wage_residual,
        1 => q.investment_share,
        2 => q.loan_share,
        3 => q.industrial_utilization,
        _ => q.unemployment,
    };
    let target = window.filter_map(|i| field(&empirical[i]).map(|x| (i, x))).collect::<Vec<_>>();
    let simulated = target.iter().map(|&(i, _)| field(&model[i]).map(|x| (i, x))
        .ok_or_else(|| format!("model {} missing in matched quarter {}", DEFINITIONS[moment].0, i + 1)))
        .collect::<Result<Vec<_>, _>>()?;
    let n = target.len();
    let dispersion = moment == 5;
    Ok((location(target, dispersion), location(simulated, dispersion), n))
}

fn cell(value: Option<f64>) -> String {
    value.map_or_else(String::new, |x| format!("{x:.15}"))
}

pub fn evaluate(seed: u64, extra_burn_in: usize) -> Result<(), Box<dyn Error>> {
    let suite = PresetSuite::by_id("reality_anchored").ok_or("missing reality_anchored suite")?;
    evaluate_configuration(seed, extra_burn_in, suite, None)
}

pub fn evaluate_2008_panic(seed: u64, extra_burn_in: usize) -> Result<(), Box<dyn Error>> {
    let suite = PresetSuite::by_id("reality_anchored").ok_or("missing reality_anchored suite")?;
    evaluate_configuration(seed, extra_burn_in, suite, Some(Experiment::Panic2008))
}

pub fn evaluate_financial_conditions(seed: u64, extra_burn_in: usize) -> Result<(), Box<dyn Error>> {
    let suite = PresetSuite::by_id("reality_flow").ok_or("missing reality_flow suite")?;
    evaluate_configuration(seed, extra_burn_in, suite, Some(Experiment::FinancialConditions))
}

pub fn evaluate_financial_conditions_v2(seed: u64, extra_burn_in: usize) -> Result<(), Box<dyn Error>> {
    let suite = PresetSuite::by_id("reality_settled").ok_or("missing reality_settled suite")?;
    evaluate_configuration(seed, extra_burn_in, suite, Some(Experiment::FinancialConditionsWide))
}

pub fn evaluate_settled_original_conditions(seed: u64, extra_burn_in: usize) -> Result<(), Box<dyn Error>> {
    let suite = PresetSuite::by_id("reality_settled").ok_or("missing reality_settled suite")?;
    evaluate_configuration(seed, extra_burn_in, suite, Some(Experiment::SettledOriginalConditions))
}

pub fn evaluate_labor_paper_conditions(seed: u64, extra_burn_in: usize) -> Result<(), Box<dyn Error>> {
    let mut suite = PresetSuite::by_id("reality_settled").ok_or("missing reality_settled suite")?;
    suite.physics.labor_market_matching.as_mut()
        .ok_or("missing labor matching policy")?
        .recruiting_intensity_sensitivity = 1.0;
    evaluate_configuration(seed, extra_burn_in, suite, Some(Experiment::LaborPaperConditions))
}

fn frozen_comparison(
    frozen_csv: &str,
    window: &str,
    moment: &str,
    target: Option<f64>,
    se: Option<f64>,
    n: usize,
    model: Option<f64>,
) -> Result<String, Box<dyn Error>> {
    for row in frozen_csv.lines().skip(1) {
        let cells: Vec<_> = row.split(',').collect();
        if cells[10] != window || cells[11] != moment {
            continue;
        }
        let agrees = |frozen: &str, value: Option<f64>| {
            match (frozen.parse::<f64>().ok(), value) {
                (Some(frozen), Some(value)) => (frozen - value).abs() <= 1e-12,
                (None, None) => frozen.is_empty(),
                _ => false,
            }
        };
        if !agrees(cells[12], target) || !agrees(cells[13], se) || cells[14].parse::<usize>()? != n {
            return Err(format!("incompatible frozen comparison support for {window} {moment}").into());
        }
        let v14 = cells[15].parse::<f64>()?;
        return Ok(format!(",{},{},{},{}", cells[15], cells[16], cells[17], cell(model.map(|x| x - v14))));
    }
    Err(format!("missing frozen result for {window} {moment}").into())
}

fn evaluate_configuration(
    seed: u64,
    extra_burn_in: usize,
    suite: PresetSuite,
    experiment: Option<Experiment>,
) -> Result<(), Box<dyn Error>> {
    let data = load()?;
    let model_id = suite.id;
    let transition = usize::try_from(suite.physics.startup_credit_wage_transition.map_or(0, |t| t.months))?;
    let burn_in = (transition + extra_burn_in).next_multiple_of(3);
    let first_tick = burn_in + 1;
    let last_tick = burn_in + 3 * SAMPLE_QUARTERS;
    if experiment.is_some() && (seed != 42 || first_tick != 1441 || last_tick != 1800) {
        return Err("frozen v14 comparison requires seed 42 and sample ticks 1441 through 1800".into());
    }
    let financial = match experiment {
        Some(Experiment::FinancialConditions) => Some(FinancialConditions::load(80)?),
        Some(Experiment::FinancialConditionsWide) => Some(FinancialConditions::load(5)?),
        Some(Experiment::SettledOriginalConditions) => Some(FinancialConditions::load(80)?),
        Some(Experiment::LaborPaperConditions) => Some(FinancialConditions::load(80)?),
        _ => None,
    };
    let (model, hash, bank_flows) = run(suite, seed, burn_in, experiment, financial.as_ref())?;
    let mut rows = Vec::with_capacity(DEFINITIONS.len() * DATA_WINDOWS.len());
    for (window, range) in DATA_WINDOWS {
        let mut close_comparable = 0;
        let mut scored_comparable = 0;
        for (i, (moment, comparability)) in DEFINITIONS.into_iter().enumerate() {
            let (target, simulated, n) = compare(&data, &model, range.clone(), i)?;
            let actual = target.as_ref().map(|estimate| estimate.value);
            let se = target.and_then(|estimate| estimate.se);
            let simulated = simulated.map(|estimate| estimate.value);
            let z = match (actual, simulated, se) {
                (Some(actual), Some(simulated), Some(se)) => Some((simulated - actual) / se),
                _ => None,
            };
            let within = z.map(|z| z.abs() <= 4.0);
            if comparability == "comparable" && let Some(close) = within {
                scored_comparable += 1;
                close_comparable += usize::from(close);
            }
            let mut row = format!(
                "reality_anchors_v1,{model_id},{seed},{transition},{burn_in},{first_tick},{last_tick},{last_tick},0,{hash:016x},{window},{moment},{},{},{n},{},{},{},{comparability}",
                cell(actual), cell(se), cell(simulated), cell(z), within.map_or(String::new(), |x| x.to_string()),
            );
            if let Some(experiment) = experiment {
                row.push_str(&frozen_comparison(FROZEN_V14, window, moment, actual, se, n, simulated)?);
                row.push(',');
                row.push_str(experiment.id());
                if experiment.settled() {
                    row.push_str(&frozen_comparison(FROZEN_NFCI_V1, window, moment, actual, se, n, simulated)?);
                }
            }
            rows.push(row);
        }
        println!("{window}: comparable within 4 HAC SE {close_comparable}/{scored_comparable} scored; 5 proxy-only measures");
    }
    let dir = experiment.map_or_else(|| Path::new(OUTPUT).to_owned(), |experiment| Path::new(OUTPUT).join(experiment.id()));
    fs::create_dir_all(&dir)?;
    let path = dir.join("moments.csv");
    let mut csv = BufWriter::new(File::create(&path)?);
    let comparison_columns = if experiment.is_some() {
        ",frozen_v14_model,frozen_v14_z,frozen_v14_within_4se,model_minus_frozen_v14,experiment"
    } else {
        ""
    };
    let prior_conditions_columns = if experiment.is_some_and(Experiment::settled) {
        ",frozen_nfci_v1_model,frozen_nfci_v1_z,frozen_nfci_v1_within_4se,model_minus_frozen_nfci_v1"
    } else {
        ""
    };
    writeln!(csv, "data_version,suite,seed,transition_months,burn_in_months,first_sample_tick,last_sample_tick,sfc_checks,max_abs_sfc_raw,comparison_inputs_fnv1a64,window,moment,target,hac_se,n_obs,model,z,within_4se,comparison_status{comparison_columns}{prior_conditions_columns}")?;
    for row in rows {
        writeln!(csv, "{row}")?;
    }
    csv.flush()?;
    if experiment.is_some_and(Experiment::settled) {
        let mut capital = BufWriter::new(File::create(dir.join("capital_settlement.csv"))?);
        writeln!(capital, "window,ordered_raw,deliverable_raw,paid_raw,not_deliverable_raw,deliverable_unpaid_raw,self_funded_raw,capital_loan_originations_raw,capital_principal_repayments_raw,capital_principal_writeoffs_raw,closing_capital_principal_raw,installed_capital")?;
        let mut labor = BufWriter::new(File::create(dir.join("employment_flows.csv"))?);
        let effective_column = if matches!(experiment, Some(Experiment::LaborPaperConditions)) {
            ",effective_vacancies_sum"
        } else { "" };
        writeln!(labor, "window,vacancies_sum,matches_sum,separations_sum,demand_layoffs_sum,financing_job_losses_sum,vacancy_cancellations_sum,mean_closing_vacancies,mean_unposted_jobs,mean_closing_paid_jobs{effective_column}")?;
        for ((window, range), totals) in DATA_WINDOWS.into_iter().zip(&bank_flows) {
            let c = &totals.settled_capital;
            writeln!(capital, "{window},{},{},{},{},{},{},{},{},{},{},{:.9}", c.ordered, c.deliverable, c.paid,
                c.ordered - c.deliverable, c.deliverable - c.paid, c.self_funded, c.originations, c.repayments,
                c.writeoffs, c.closing_principal, c.installed)?;
            let j = &totals.employment;
            let months = (range.len() * 3) as f64;
            write!(labor, "{window},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9}", j.vacancies,
                j.matches, j.separations, j.demand_layoffs, j.financing_losses, j.vacancy_cancellations,
                j.closing_vacancies / months, j.unposted_jobs / months, j.closing_paid_jobs / months)?;
            if matches!(experiment, Some(Experiment::LaborPaperConditions)) {
                write!(labor, ",{:.9}", j.effective_vacancies)?;
            }
            writeln!(labor)?;
        }
        capital.flush()?;
        labor.flush()?;
    }
    if let Some(input) = financial {
        let mut flows = BufWriter::new(File::create(dir.join("credit_flows.csv"))?);
        writeln!(flows, "window,nfci_p{},nfci_p95,stress_months,cumulative_stress_intensity,bank_originations_raw,payroll_originations_raw,principal_repayments_raw,panic_credit_withheld_raw", input.lower_percentile)?;
        let mut capital = BufWriter::new(File::create(dir.join("capital_orders.csv"))?);
        writeln!(capital, "window,cleared_replacement_orders_paid_raw,cleared_replacement_orders_unpaid_raw,inferred_gross_fixed_formation_nominal")?;
        for ((window, _), totals) in DATA_WINDOWS.into_iter().zip(bank_flows) {
            writeln!(flows, "{window},{},{},{},{:.9},{},{},{},{}", input.threshold, input.full_stress,
                totals.stress_months, totals.cumulative_intensity, totals.originations,
                totals.payroll_originations, totals.repayments, totals.withheld)?;
            writeln!(capital, "{window},{},{},{:.9}", totals.replacement_orders_paid,
                totals.replacement_orders_unpaid, totals.inferred_gross_fixed_formation)?;
        }
        flows.flush()?;
        capital.flush()?;
    }
    println!("{model_id} seed={seed}: sample ticks={first_tick}..={last_tick}; {last_tick} exact SFC checks, max residual 0; {}", path.display());
    Ok(())
}
