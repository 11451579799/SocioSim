use sim_core::engine::PayrollCreditAudit;
use sim_core::{AblationConfig, ExogenousShock, PresetSuite, SimulationEngine, TickReport};
use std::collections::{BTreeMap, VecDeque};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

const SEED: u64 = 42;
const PREWARM_MONTHS: usize = 1_440;
const SHOCK_MONTHS: u64 = 6;
const FOLLOWUP_MONTHS: usize = 28; // September 2008 through December 2010.
const OFFICIAL: &str = include_str!("../../../analysis/calibration/financial_crisis_2008/fred_2007Q1_2010Q4.csv");
const UNRATE: &str = include_str!("../../../analysis/calibration/data/raw/fred_UNRATE.csv");

#[derive(Clone, Copy, Default)]
struct Month {
    real_gdp: f64,
    cpi: f64,
    unemployment: f64,
    private_debt_gdp: f64,
    bank_originations_raw: i128,
    bank_payroll_originations_raw: i128,
    bank_principal_repayments_raw: i128,
    payroll_credit_demand_raw: i128,
    bank_origination_capacity_raw: i128,
    payroll_stock_limit_raw: Option<i128>,
    payroll_stock_headroom_raw: Option<i128>,
    panic_credit_withheld_raw: i128,
    unfunded_payroll_raw: i128,
    working_capital_headroom_raw: i128,
    bank_capital_buffer: f64,
    payroll_rationed_labor: f64,
    credit_channel_active: bool,
    nominal_wage: f64,
    employment_rate: f64,
}

#[derive(Default)]
struct Quarter {
    count: usize,
    real_gdp: f64,
    cpi: f64,
    unemployment: f64,
    private_debt_gdp: f64,
    bank_originations_raw: i128,
    bank_payroll_originations_raw: i128,
    bank_principal_repayments_raw: i128,
    payroll_credit_demand_raw: i128,
    bank_origination_capacity_raw: i128,
    payroll_stock_limit_raw_sum: i128,
    payroll_stock_limit_samples: usize,
    payroll_stock_headroom_raw_sum: i128,
    payroll_stock_headroom_samples: usize,
    panic_credit_withheld_raw: i128,
    unfunded_payroll_raw: i128,
    working_capital_headroom_raw: i128,
    bank_capital_buffer: f64,
    payroll_rationed_labor: f64,
    credit_channel_active: bool,
    nominal_wage: f64,
    employment_rate: f64,
}

impl Quarter {
    fn push(&mut self, month: Month) -> Result<(), Box<dyn Error>> {
        self.count += 1;
        self.real_gdp += month.real_gdp;
        self.cpi += month.cpi;
        self.unemployment += month.unemployment;
        self.private_debt_gdp += month.private_debt_gdp;
        self.nominal_wage += month.nominal_wage;
        self.employment_rate += month.employment_rate;
        self.bank_capital_buffer += month.bank_capital_buffer;
        self.payroll_rationed_labor += month.payroll_rationed_labor;
        self.credit_channel_active |= month.credit_channel_active;
        self.bank_originations_raw = self.bank_originations_raw.checked_add(month.bank_originations_raw).ok_or("bank origination sum overflow")?;
        self.bank_payroll_originations_raw = self.bank_payroll_originations_raw.checked_add(month.bank_payroll_originations_raw).ok_or("payroll origination sum overflow")?;
        self.bank_principal_repayments_raw = self.bank_principal_repayments_raw.checked_add(month.bank_principal_repayments_raw).ok_or("principal repayment sum overflow")?;
        self.payroll_credit_demand_raw = self.payroll_credit_demand_raw.checked_add(month.payroll_credit_demand_raw).ok_or("payroll demand sum overflow")?;
        self.bank_origination_capacity_raw = self.bank_origination_capacity_raw.checked_add(month.bank_origination_capacity_raw).ok_or("origination capacity sum overflow")?;
        if let Some(value) = month.payroll_stock_limit_raw {
            self.payroll_stock_limit_raw_sum = self.payroll_stock_limit_raw_sum.checked_add(value).ok_or("stock limit sum overflow")?;
            self.payroll_stock_limit_samples += 1;
        }
        if let Some(value) = month.payroll_stock_headroom_raw {
            self.payroll_stock_headroom_raw_sum = self.payroll_stock_headroom_raw_sum.checked_add(value).ok_or("stock headroom sum overflow")?;
            self.payroll_stock_headroom_samples += 1;
        }
        self.panic_credit_withheld_raw = self.panic_credit_withheld_raw.checked_add(month.panic_credit_withheld_raw).ok_or("withheld credit sum overflow")?;
        self.unfunded_payroll_raw = self.unfunded_payroll_raw.checked_add(month.unfunded_payroll_raw).ok_or("unfunded payroll sum overflow")?;
        self.working_capital_headroom_raw = self.working_capital_headroom_raw.checked_add(month.working_capital_headroom_raw).ok_or("working-capital headroom sum overflow")?;
        Ok(())
    }

    fn mean(&self, value: f64) -> Option<f64> {
        (self.count > 0).then_some(value / self.count as f64)
    }

    fn mean_raw(sum: i128, samples: usize) -> Option<i128> {
        (samples > 0).then(|| sum / samples as i128)
    }
}

#[derive(Clone, Copy)]
struct History {
    real_gdp: f64,
    cpi: f64,
    unemployment_pct: f64,
}

fn quarter_key(year: i32, month: u32) -> String {
    format!("{year}Q{}", (month - 1) / 3 + 1)
}

fn load_history() -> Result<BTreeMap<String, History>, Box<dyn Error>> {
    let mut values = BTreeMap::<String, (f64, f64)>::new();
    for line in OFFICIAL.lines().skip(1).filter(|line| !line.trim().is_empty()) {
        let fields: Vec<_> = line.split(',').collect();
        if fields.len() != 3 { return Err(format!("invalid official observation: {line}").into()); }
        values.insert(fields[0].to_owned(), (fields[1].parse()?, fields[2].parse()?));
    }
    let mut unemployment = BTreeMap::<String, Vec<f64>>::new();
    let mut monthly = Vec::<(String, f64)>::new();
    for line in UNRATE.lines().skip(1).filter(|line| !line.trim().is_empty()) {
        let fields: Vec<_> = line.split(',').collect();
        if fields.len() != 2 || fields[1] == "." { continue; }
        let date = fields[0];
        let year: i32 = date[0..4].parse()?;
        let month: u32 = date[5..7].parse()?;
        if !(2007..=2010).contains(&year) { continue; }
        let value: f64 = fields[1].parse()?;
        let key = quarter_key(year, month);
        unemployment.entry(key).or_default().push(value);
        monthly.push((date.to_owned(), value));
    }
    let mut result = BTreeMap::new();
    for (quarter, (real_gdp, cpi)) in values {
        let rates = unemployment.get(&quarter).ok_or_else(|| format!("missing UNRATE observations for {quarter}"))?;
        if rates.len() != 3 { return Err(format!("expected 3 monthly UNRATE values in {quarter}, found {}", rates.len()).into()); }
        result.insert(quarter, History {
            real_gdp,
            cpi,
            unemployment_pct: rates.iter().sum::<f64>() / rates.len() as f64,
        });
    }
    let mut peak = (String::new(), f64::NEG_INFINITY);
    for (date, value) in monthly {
        if value > peak.1 { peak = (date, value); }
    }
    println!("history UNRATE monthly peak={:.1}% at {}; quarterly means are in the CSV", peak.1, peak.0);
    Ok(result)
}

fn observe(report: &TickReport, audit: &PayrollCreditAudit) -> Month {
    Month {
        real_gdp: report.real_gdp,
        cpi: report.cpi,
        unemployment: report.unemployment_rate,
        private_debt_gdp: report.private_debt_to_gdp_annual,
        nominal_wage: report.nominal_wage,
        employment_rate: report.marxian.employment_rate,
        bank_originations_raw: audit.bank_originations.raw(),
        bank_payroll_originations_raw: audit.bank_payroll_originations.raw(),
        bank_principal_repayments_raw: audit.bank_principal_repayments.raw(),
        payroll_credit_demand_raw: audit.payroll_credit_demand.raw(),
        bank_origination_capacity_raw: audit.bank_origination_capacity.raw(),
        payroll_stock_limit_raw: audit.payroll_stock_limit.map(|value| value.raw()),
        payroll_stock_headroom_raw: audit.payroll_stock_headroom.map(|value| value.raw()),
        panic_credit_withheld_raw: audit.panic_credit_withheld.raw(),
        unfunded_payroll_raw: audit.unfunded_payroll.raw(),
        working_capital_headroom_raw: audit.working_capital_headroom.raw(),
        bank_capital_buffer: audit.bank_capital_buffer,
        payroll_rationed_labor: audit.payroll_rationed_labor,
        credit_channel_active: audit.bank_payroll_originations.raw() > 0 || audit.panic_credit_withheld.raw() > 0,
    }
}

fn track_sfc(engine: &SimulationEngine, max_abs: &mut u128) -> Result<(), Box<dyn Error>> {
    let raw = engine.state.ledger.net_financial_assets_raw()?;
    *max_abs = (*max_abs).max(raw.unsigned_abs());
    if raw != 0 { return Err(format!("SFC residual {} at tick {}", raw, engine.state.tick).into()); }
    Ok(())
}

fn next_month(year: i32, month: u32) -> (i32, u32) {
    if month == 12 { (year + 1, 1) } else { (year, month + 1) }
}

fn raw_or_blank(value: Option<i128>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

fn optional_or_blank(value: Option<f64>) -> String {
    value.map(|v| format!("{v:.8}")).unwrap_or_default()
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let first_arg = args.next();
    let anchored_v13 = first_arg.as_deref() == Some("--anchored-v13");
    let output = if anchored_v13 { args.next() } else { first_arg };
    if args.next().is_some() { return Err("usage: financial_crisis_2008 [--anchored-v13] [output.csv]".into()); }
    let output = output.unwrap_or_else(|| if anchored_v13 {
        "target/financial_crisis_2008_v13_seed42.csv".to_owned()
    } else {
        "target/financial_crisis_2008_v14_seed42.csv".to_owned()
    });
    let suite_version = if anchored_v13 { "reality_anchored_v13_replay" } else { "reality_anchored_v14" };
    let history = load_history()?;
    let baseline = *history.get("2008Q2").ok_or("missing 2008Q2 base")?;
    let mut suite = PresetSuite::by_id("reality_anchored").ok_or("missing reality_anchored suite")?;
    if anchored_v13 {
        suite.physics.asset_based_payroll_credit = false;
        suite.physics.payroll_inventory_advance_rate = None;
    }
    let mut opening = SimulationEngine::new(SEED, AblationConfig::default());
    suite.apply_physics(&mut opening)?;

    let mut max_abs_sfc = 0_u128;
    let mut tail = VecDeque::<Month>::with_capacity(2);
    for _ in 0..PREWARM_MONTHS {
        let (report, audit) = opening.step_with_payroll_credit_audit(suite.policy.clone())?;
        track_sfc(&opening, &mut max_abs_sfc)?;
        if opening.state.tick as usize > PREWARM_MONTHS - 2 {
            tail.push_back(observe(&report, &audit));
            if tail.len() > 2 { tail.pop_front(); }
        }
    }
    if opening.state.tick != PREWARM_MONTHS as u64 || tail.len() != 2 {
        return Err("unexpected prewarm state".into());
    }

    let mut control = opening.fork();
    let mut treatment = opening.fork();
    treatment.trigger_shock(ExogenousShock::FinancialPanic, SHOCK_MONTHS);
    let mut control_quarters = BTreeMap::<String, Quarter>::new();
    let mut treatment_quarters = BTreeMap::<String, Quarter>::new();
    for month in tail.iter().copied() {
        control_quarters.entry("2008Q3".into()).or_default().push(month)?;
        treatment_quarters.entry("2008Q3".into()).or_default().push(month)?;
    }

    let mut event_months = Vec::<Month>::with_capacity(SHOCK_MONTHS as usize);
    let mut control_event_months = Vec::<Month>::with_capacity(SHOCK_MONTHS as usize);
    let mut year = 2008;
    let mut month = 9_u32;
    for step in 1..=FOLLOWUP_MONTHS {
        let (control_report, control_audit) = control.step_with_payroll_credit_audit(suite.policy.clone())?;
        let (treatment_report, treatment_audit) = treatment.step_with_payroll_credit_audit(suite.policy.clone())?;
        track_sfc(&control, &mut max_abs_sfc)?;
        track_sfc(&treatment, &mut max_abs_sfc)?;
        let qkey = quarter_key(year, month);
        let c = observe(&control_report, &control_audit);
        let t = observe(&treatment_report, &treatment_audit);
        control_quarters.entry(qkey.clone()).or_default().push(c)?;
        treatment_quarters.entry(qkey).or_default().push(t)?;
        if (step as u64) <= SHOCK_MONTHS { event_months.push(t); control_event_months.push(c); }
        (year, month) = next_month(year, month);
    }

    if let Some(parent) = Path::new(&output).parent() {
        if !parent.as_os_str().is_empty() { fs::create_dir_all(parent)?; }
    }
    let mut writer = BufWriter::new(File::create(&output)?);
    writeln!(writer, "quarter,fred_real_gdp_index_2008q2_100,fred_cpi_index_2008q2_100,fred_unemployment_pct,fred_unemployment_delta_pp,control_real_gdp_mean,treatment_real_gdp_mean,treatment_real_gdp_delta_pct,control_cpi_mean,treatment_cpi_mean,treatment_cpi_delta_pct,control_unemployment_mean,treatment_unemployment_mean,treatment_unemployment_delta_pp,control_private_debt_gdp_mean,treatment_private_debt_gdp_mean,control_nominal_wage_mean,treatment_nominal_wage_mean,treatment_wage_delta_pct,control_employment_pct,treatment_employment_pct,treatment_employment_delta_pp,control_bank_originations_raw,treatment_bank_originations_raw,control_bank_payroll_originations_raw,treatment_bank_payroll_originations_raw,control_bank_principal_repayments_raw,treatment_bank_principal_repayments_raw,treatment_panic_credit_withheld_raw,treatment_payroll_credit_demand_raw,treatment_bank_origination_capacity_raw,treatment_payroll_stock_limit_mean_raw,treatment_payroll_stock_headroom_mean_raw,treatment_unfunded_payroll_raw,treatment_working_capital_headroom_raw,treatment_bank_capital_buffer_mean,treatment_payroll_rationed_labor_mean,treatment_credit_channel_active")?;
    for (quarter, actual) in &history {
        let c = control_quarters.get(quarter);
        let t = treatment_quarters.get(quarter);
        let c_gdp = c.and_then(|q| q.mean(q.real_gdp));
        let t_gdp = t.and_then(|q| q.mean(q.real_gdp));
        let c_cpi = c.and_then(|q| q.mean(q.cpi));
        let t_cpi = t.and_then(|q| q.mean(q.cpi));
        let c_u = c.and_then(|q| q.mean(q.unemployment));
        let t_u = t.and_then(|q| q.mean(q.unemployment));
        let c_debt = c.and_then(|q| q.mean(q.private_debt_gdp));
        let t_debt = t.and_then(|q| q.mean(q.private_debt_gdp));
        let c_wage = c.and_then(|q| q.mean(q.nominal_wage));
        let t_wage = t.and_then(|q| q.mean(q.nominal_wage));
        let c_employment = c.and_then(|q| q.mean(q.employment_rate)).map(|v| v * 100.0);
        let t_employment = t.and_then(|q| q.mean(q.employment_rate)).map(|v| v * 100.0);
        let gdp_delta = match (c_gdp, t_gdp) { (Some(c), Some(t)) if c != 0.0 => Some((t / c - 1.0) * 100.0), _ => None };
        let cpi_delta = match (c_cpi, t_cpi) { (Some(c), Some(t)) if c != 0.0 => Some((t / c - 1.0) * 100.0), _ => None };
        let u_delta = match (c_u, t_u) { (Some(c), Some(t)) => Some((t - c) * 100.0), _ => None };
        let wage_delta = match (c_wage, t_wage) { (Some(c), Some(t)) if c != 0.0 => Some((t / c - 1.0) * 100.0), _ => None };
        let employment_delta = match (c_employment, t_employment) { (Some(c), Some(t)) => Some(t - c), _ => None };
        let raw = |quarter: Option<&Quarter>, select: fn(&Quarter) -> i128| quarter.map(select);
        let c_originations = raw(c, |q| q.bank_originations_raw);
        let t_originations = raw(t, |q| q.bank_originations_raw);
        let c_payroll_loans = raw(c, |q| q.bank_payroll_originations_raw);
        let t_payroll_loans = raw(t, |q| q.bank_payroll_originations_raw);
        let c_repayments = raw(c, |q| q.bank_principal_repayments_raw);
        let t_repayments = raw(t, |q| q.bank_principal_repayments_raw);
        let t_withheld = raw(t, |q| q.panic_credit_withheld_raw);
        let t_demand = raw(t, |q| q.payroll_credit_demand_raw);
        let t_capacity = raw(t, |q| q.bank_origination_capacity_raw);
        let t_limit = t.and_then(|q| Quarter::mean_raw(q.payroll_stock_limit_raw_sum, q.payroll_stock_limit_samples));
        let t_headroom = t.and_then(|q| Quarter::mean_raw(q.payroll_stock_headroom_raw_sum, q.payroll_stock_headroom_samples));
        let t_unfunded = raw(t, |q| q.unfunded_payroll_raw);
        let t_working_capital = raw(t, |q| q.working_capital_headroom_raw);
        let t_bank_buffer = t.and_then(|q| q.mean(q.bank_capital_buffer));
        let t_rationed_labor = t.and_then(|q| q.mean(q.payroll_rationed_labor));
        let t_channel_active = t.map(|q| q.credit_channel_active.to_string()).unwrap_or_default();
        writeln!(writer,
            "{quarter},{:.8},{:.8},{:.6},{:.6},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            actual.real_gdp / baseline.real_gdp * 100.0,
            actual.cpi / baseline.cpi * 100.0,
            actual.unemployment_pct,
            actual.unemployment_pct - baseline.unemployment_pct,
            optional_or_blank(c_gdp), optional_or_blank(t_gdp), optional_or_blank(gdp_delta),
            optional_or_blank(c_cpi), optional_or_blank(t_cpi), optional_or_blank(cpi_delta),
            optional_or_blank(c_u), optional_or_blank(t_u), optional_or_blank(u_delta),
            optional_or_blank(c_debt), optional_or_blank(t_debt),
            optional_or_blank(c_wage), optional_or_blank(t_wage), optional_or_blank(wage_delta),
            optional_or_blank(c_employment), optional_or_blank(t_employment), optional_or_blank(employment_delta),
            raw_or_blank(c_originations), raw_or_blank(t_originations),
            raw_or_blank(c_payroll_loans), raw_or_blank(t_payroll_loans),
            raw_or_blank(c_repayments), raw_or_blank(t_repayments), raw_or_blank(t_withheld),
            raw_or_blank(t_demand), raw_or_blank(t_capacity), raw_or_blank(t_limit),
            raw_or_blank(t_headroom), raw_or_blank(t_unfunded), raw_or_blank(t_working_capital),
            optional_or_blank(t_bank_buffer), optional_or_blank(t_rationed_labor), t_channel_active)?;
    }
    writer.flush()?;

    let sum = |rows: &[Month], select: fn(&Month) -> i128| rows.iter().map(select).sum::<i128>();
    let shock_originations = sum(&event_months, |m| m.bank_originations_raw);
    let control_payroll_originations = sum(&control_event_months, |m| m.bank_payroll_originations_raw);
    let shock_payroll_originations = sum(&event_months, |m| m.bank_payroll_originations_raw);
    let shock_repayments = sum(&event_months, |m| m.bank_principal_repayments_raw);
    let shock_withheld = sum(&event_months, |m| m.panic_credit_withheld_raw);
    let shock_demand = sum(&event_months, |m| m.payroll_credit_demand_raw);
    let shock_capacity = sum(&event_months, |m| m.bank_origination_capacity_raw);
    let shock_unfunded = sum(&event_months, |m| m.unfunded_payroll_raw);
    let shock_working_capital = sum(&event_months, |m| m.working_capital_headroom_raw);
    let shock_channel_active = event_months.iter().any(|m| m.credit_channel_active);
    let shock_rationed_labor = event_months.iter().map(|m| m.payroll_rationed_labor).sum::<f64>();
    let first = event_months.first().ok_or("empty shock window")?;
    let first_control = control_event_months.first().ok_or("empty control window")?;
    let stock_limit = first.payroll_stock_limit_raw.map_or_else(|| "n/a".to_owned(), |value| value.to_string());
    let stock_headroom = first.payroll_stock_headroom_raw.map_or_else(|| "n/a".to_owned(), |value| value.to_string());
    println!("case=FinancialPanic path={suite_version} seed={SEED} prewarm_months={PREWARM_MONTHS} event=2008-09..2009-02 assumed_full_intensity=true treatment_minus_same_seed_control=true");
    println!("shock_m1_raw control_payroll_origination={} treatment_payroll_origination={} treatment_principal_repayment={} treatment_origination_capacity={} treatment_stock_limit={stock_limit} treatment_stock_headroom={stock_headroom} payroll_credit_demand={} panic_credit_withheld={} unfunded_payroll={}", first_control.bank_payroll_originations_raw, first.bank_payroll_originations_raw, first.bank_principal_repayments_raw, first.bank_origination_capacity_raw, first.payroll_credit_demand_raw, first.panic_credit_withheld_raw, first.unfunded_payroll_raw);
    println!("credit_channel_active={shock_channel_active} shock_6m_sum_raw control_payroll_origination={control_payroll_originations} treatment_payroll_origination={shock_payroll_originations} treatment_total_bank_origination={shock_originations} treatment_principal_repayment={shock_repayments} origination_capacity={shock_capacity} payroll_credit_demand={shock_demand} panic_credit_withheld={shock_withheld} unfunded_payroll={shock_unfunded} working_capital_headroom={shock_working_capital} payroll_rationed_labor={shock_rationed_labor:.8}");
    println!("paired_output={output} historical_index_base=2008Q2 accounting=exact_tick_SFC_residual control=treatment_same_seed_state_fork effect=treatment_minus_control exact_sfc_max_abs_raw={max_abs_sfc}");
    Ok(())
}
