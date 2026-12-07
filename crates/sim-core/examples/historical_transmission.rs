#[path = "calibration_common/historical_events.rs"]
mod historical_events;

use historical_events::HistoricalEvent;
use sim_core::{AblationConfig, PresetSuite, SimulationEngine};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

const SEEDS: [u64; 3] = [1, 2, 42];
const WARMUP_MONTHS: usize = 1_440;
const CHANGES: [(&str, &str, f64); 3] = [
    ("employment_rate", "pp", 0.05),
    ("real_gdp", "pct", 0.10),
    ("cpi", "pct", 0.10),
];
const HISTORY_2008: &str =
    include_str!("../../../analysis/calibration/financial_crisis_2008/fred_2007Q1_2010Q4.csv");
const RECOVERY_2008: &str =
    include_str!("../../../analysis/calibration/historical_transmission/fred_2011Q1_2015Q4.csv");
const UNRATE_2008: &str = include_str!("../../../analysis/calibration/data/raw/fred_UNRATE.csv");
const HISTORY_2020: &str =
    include_str!("../../../analysis/calibration/historical_transmission/fred_2019Q4_2022Q4.csv");

type Levels = [f64; CHANGES.len()];

struct Month {
    levels: Levels,
    bank_originations: i128,
    withheld: i128,
    payroll_originations: i128,
    unfunded_payroll: i128,
}

fn quarter(year: i32, month: u32) -> i32 {
    year * 4 + (month as i32 - 1) / 3
}

fn quarter_label(ordinal: i32) -> String {
    format!("{}Q{}", ordinal / 4, ordinal % 4 + 1)
}

fn history(event: HistoricalEvent) -> Result<Vec<Levels>, Box<dyn Error>> {
    let mut unemployment = BTreeMap::<i32, Vec<f64>>::new();
    if matches!(event, HistoricalEvent::FinancialCrisis2008) {
        for line in UNRATE_2008.lines().skip(1) {
            let (date, value) = line.split_once(',').ok_or("missing UNRATE observation")?;
            let year = date[..4].parse()?;
            if (2008..=2015).contains(&year) {
                let month = date[5..7].parse()?;
                unemployment
                    .entry(quarter(year, month))
                    .or_default()
                    .push(value.parse()?);
            }
        }
    }
    let (data, extension, first, last) = match event {
        HistoricalEvent::FinancialCrisis2008 => (
            HISTORY_2008,
            RECOVERY_2008,
            quarter(2008, 4),
            quarter(2015, 12),
        ),
        HistoricalEvent::FinancialStress2020 => {
            (HISTORY_2020, "", quarter(2019, 10), quarter(2022, 12))
        }
    };
    let mut rows = Vec::new();
    for line in data.lines().skip(1).chain(extension.lines().skip(1)) {
        let mut cells = line.split(',');
        let label = cells.next().ok_or("missing historical quarter")?;
        let (year, number) = label.split_once('Q').ok_or("invalid historical quarter")?;
        let ordinal = year.parse::<i32>()? * 4 + number.parse::<i32>()? - 1;
        if ordinal < first {
            continue;
        }
        if ordinal != first + rows.len() as i32 || ordinal > last {
            return Err(format!("unexpected historical quarter {label}").into());
        }
        let gdp = cells.next().ok_or("missing historical real GDP")?.parse()?;
        let cpi = cells.next().ok_or("missing historical CPI")?.parse()?;
        let unrate = if let Some(value) = cells.next() {
            value.parse()?
        } else {
            let rates = unemployment
                .get(&ordinal)
                .ok_or("missing historical UNRATE quarter")?;
            if rates.len() != 3 {
                return Err(format!("incomplete UNRATE quarter {label}").into());
            }
            rates.iter().sum::<f64>() / 3.0
        };
        rows.push([100.0 - unrate, gdp, cpi]);
    }
    if rows.len() != (last - first + 1) as usize {
        return Err(format!("incomplete historical window {}", event.id()).into());
    }
    Ok(rows)
}

fn check_sfc(engine: &SimulationEngine) -> Result<(), Box<dyn Error>> {
    let residual = engine.state.ledger.net_financial_assets_raw()?;
    if residual != 0 {
        return Err(format!("tick {}: exact SFC residual {residual}", engine.state.tick).into());
    }
    Ok(())
}

fn observe(engine: &mut SimulationEngine, suite: &PresetSuite) -> Result<Month, Box<dyn Error>> {
    let (report, credit) = engine.step_with_payroll_credit_audit(suite.policy.clone())?;
    check_sfc(engine)?;
    if !(0.0..=1.0).contains(&report.unemployment_rate)
        || !(report.real_gdp.is_finite() && report.real_gdp > 0.0)
        || !(report.cpi.is_finite() && report.cpi > 0.0)
    {
        return Err(format!("tick {}: invalid macro observation", engine.state.tick).into());
    }
    Ok(Month {
        levels: [
            (1.0 - report.unemployment_rate) * 100.0,
            report.real_gdp,
            report.cpi,
        ],
        bank_originations: credit.bank_originations.raw(),
        withheld: credit.panic_credit_withheld.raw(),
        payroll_originations: credit.bank_payroll_originations.raw(),
        unfunded_payroll: credit.unfunded_payroll.raw(),
    })
}

fn quarterly_levels(months: &[Levels]) -> Vec<Levels> {
    months
        .chunks_exact(3)
        .map(|values| std::array::from_fn(|m| (values[0][m] + values[1][m] + values[2][m]) / 3.0))
        .collect()
}

fn change(value: f64, baseline: f64, unit: &str) -> f64 {
    if unit == "pp" {
        value - baseline
    } else {
        100.0 * (value / baseline - 1.0)
    }
}

struct Response {
    minimum: f64,
    trough: Option<usize>,
    recovery: Option<usize>,
}

fn response(changes: &[f64], minimum_move: f64) -> Response {
    let (after_base, &minimum) = changes[1..]
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .expect("event window has at least one evaluation quarter");
    let trough = (minimum <= -minimum_move).then_some(after_base + 1);
    let recovery = trough.and_then(|index| {
        changes[index + 1..]
            .windows(2)
            .position(|quarters| quarters.iter().all(|change| *change >= 0.25 * minimum))
            .map(|offset| index + 1 + offset)
    });
    Response {
        minimum,
        trough,
        recovery,
    }
}

impl Response {
    fn cells(&self, base: i32) -> String {
        let quarter = |index: usize| quarter_label(base + index as i32);
        let onset_lag = |index: usize| (index - 1).to_string();
        let duration = self
            .trough
            .zip(self.recovery)
            .map_or_else(String::new, |(trough, recovery)| {
                (recovery - trough).to_string()
            });
        let status = match (self.trough, self.recovery) {
            (_, Some(_)) => "observed",
            (Some(_), None) => "right_censored",
            (None, None) => "no_adverse_move",
        };
        format!(
            "{:.8},{},{},{},{},{duration},{status}",
            self.minimum,
            self.trough.map_or_else(String::new, quarter),
            self.trough.map_or_else(String::new, onset_lag),
            self.recovery.map_or_else(String::new, quarter),
            self.recovery.map_or_else(String::new, onset_lag),
        )
    }
}

fn within_two_quarters(actual: Option<usize>, model: Option<usize>) -> bool {
    actual.zip(model).is_some_and(|(a, m)| a.abs_diff(m) <= 2)
}

struct Outputs {
    quarters: BufWriter<File>,
    responses: BufWriter<File>,
    credit: BufWriter<File>,
    runs: BufWriter<File>,
}

impl Outputs {
    fn create(directory: &Path) -> std::io::Result<Self> {
        fs::create_dir_all(directory)?;
        let file = |name| File::create(directory.join(name)).map(BufWriter::new);
        let mut outputs = Self {
            quarters: file("quarters.csv")?,
            responses: file("responses.csv")?,
            credit: file("monthly_credit.csv")?,
            runs: file("runs.csv")?,
        };
        writeln!(
            outputs.quarters,
            "suite,event,seed,quarter,quarters_from_onset,metric,change_unit,historical_level,control_level,treated_level,historical_change,control_change,treated_change,paired_effect"
        )?;
        write!(outputs.responses, "suite,event,seed,metric,unit")?;
        for path in ["historical", "treated", "paired"] {
            write!(
                outputs.responses,
                ",{path}_minimum,{path}_trough_quarter,{path}_trough_lag,{path}_recovery_quarter,{path}_recovery_lag,{path}_quarters_from_trough,{path}_recovery_status"
            )?;
        }
        writeln!(
            outputs.responses,
            ",paired_at_historical_trough,direction_pass,magnitude_pass,trough_pass,recovery_pass,historical_screen_pass"
        )?;
        writeln!(
            outputs.credit,
            concat!(
                "suite,event,seed,month,lagged_nfci,intensity,control_bank_originations_raw,",
                "treated_bank_originations_raw,treated_panic_withheld_raw,",
                "control_payroll_originations_raw,treated_payroll_originations_raw,",
                "control_unfunded_payroll_raw,treated_unfunded_payroll_raw"
            )
        )?;
        writeln!(
            outputs.runs,
            "suite,event,seed,positive_intensity_months,control_stress_originations_raw,treated_stress_originations_raw,treated_stress_panic_withheld_raw,credit_channel_pass,historical_metrics_passed,sfc_checks_per_path_with_warmup,max_abs_sfc_residual_raw"
        )?;
        Ok(outputs)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.quarters.flush()?;
        self.responses.flush()?;
        self.credit.flush()?;
        self.runs.flush()
    }
}

fn evaluate(
    event: HistoricalEvent,
    seed: u64,
    suite: &PresetSuite,
    warm: &SimulationEngine,
    output: &mut Outputs,
) -> Result<(), Box<dyn Error>> {
    let label = format!("{},{},{seed}", suite.id, event.id());
    let historical = history(event)?;
    let shock = event.shock_path()?;
    let (year, month) = event.onset();
    let base = quarter(year, month) - 1;
    let common_months = 3 + ((month - 1) % 3) as usize;
    let mut control = warm.fork();
    let mut control_months = Vec::new();
    for _ in 0..common_months {
        control_months.push(observe(&mut control, suite)?.levels);
    }
    let mut treatment = control.fork();
    let mut treated_months = control_months.clone();
    let (mut stress_months, mut control_loans, mut treated_loans, mut withheld) = (0, 0, 0, 0);
    for input in shock {
        treatment.trigger_intense_financial_panic(input.intensity, 1)?;
        let c = observe(&mut control, suite)?;
        let t = observe(&mut treatment, suite)?;
        control_months.push(c.levels);
        treated_months.push(t.levels);
        writeln!(
            output.credit,
            "{label},{}-{:02},{:.5},{:.8},{},{},{},{},{},{},{}",
            input.year,
            input.month,
            input.lagged_nfci,
            input.intensity,
            c.bank_originations,
            t.bank_originations,
            t.withheld,
            c.payroll_originations,
            t.payroll_originations,
            c.unfunded_payroll,
            t.unfunded_payroll,
        )?;
        if input.intensity > 0.0 {
            stress_months += 1;
            control_loans += c.bank_originations;
            treated_loans += t.bank_originations;
            withheld += t.withheld;
        }
    }
    if control_months.len() != 3 * historical.len() {
        return Err(format!("unaligned historical and simulated window {label}").into());
    }

    let control = quarterly_levels(&control_months);
    let treated = quarterly_levels(&treated_months);
    let mut passed = 0;
    for (metric, (name, unit, floor)) in CHANGES.into_iter().enumerate() {
        let mut history_changes = Vec::new();
        let mut treated_changes = Vec::new();
        let mut paired_effects = Vec::new();
        for i in 0..historical.len() {
            let h = historical[i][metric];
            let c = control[i][metric];
            let t = treated[i][metric];
            let difference = change(h, historical[0][metric], unit);
            let control_difference = change(c, control[0][metric], unit);
            let treated_difference = change(t, treated[0][metric], unit);
            let paired = change(t, c, unit);
            history_changes.push(difference);
            treated_changes.push(treated_difference);
            paired_effects.push(paired);
            let q = quarter_label(base + i as i32);
            let lag = i as i32 - 1;
            writeln!(
                output.quarters,
                "{label},{q},{lag},{name},{unit},{h:.8},{c:.8},{t:.8},{difference:.8},{control_difference:.8},{treated_difference:.8},{paired:.8}",
            )?;
        }
        let actual = response(&history_changes, floor);
        let model = response(&treated_changes, floor);
        let paired = response(&paired_effects, floor);
        let paired_at_actual = actual
            .trough
            .map_or_else(String::new, |i| format!("{:.8}", paired_effects[i]));
        let direction_pass = actual.trough.is_some() && model.trough.is_some();
        let magnitude_pass =
            direction_pass && (actual.minimum - model.minimum).abs() <= actual.minimum.abs() * 0.5;
        let trough_pass = within_two_quarters(actual.trough, model.trough);
        let recovery_pass = within_two_quarters(actual.recovery, model.recovery);
        let pass = direction_pass && magnitude_pass && trough_pass && recovery_pass;
        passed += usize::from(pass);
        writeln!(
            output.responses,
            "{label},{name},{unit},{},{},{},{paired_at_actual},{direction_pass},{magnitude_pass},{trough_pass},{recovery_pass},{pass}",
            actual.cells(base),
            model.cells(base),
            paired.cells(base),
        )?;
    }
    let credit_pass = withheld > 0 && treated_loans < control_loans;
    let checks = WARMUP_MONTHS + control_months.len();
    writeln!(
        output.runs,
        "{label},{stress_months},{control_loans},{treated_loans},{withheld},{credit_pass},{passed},{checks},0",
    )?;
    println!(
        "{label} historical screen {passed}/{}; credit contraction={credit_pass}; SFC residual=0",
        CHANGES.len()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let suite_id = args
        .next()
        .unwrap_or_else(|| "reality_policy_candidate".into());
    let output = args
        .next()
        .unwrap_or_else(|| "target/historical-transmission".into());
    let events = match args.next().as_deref() {
        Some("2008") => &[HistoricalEvent::FinancialCrisis2008][..],
        Some("2020") => &[HistoricalEvent::FinancialStress2020][..],
        None | Some("both") => &[
            HistoricalEvent::FinancialCrisis2008,
            HistoricalEvent::FinancialStress2020,
        ][..],
        _ => return Err("event must be 2008, 2020, or both".into()),
    };
    if args.next().is_some() {
        return Err("usage: historical_transmission [suite] [directory] [2008|2020|both]".into());
    }
    let suite = PresetSuite::by_id(&suite_id).ok_or_else(|| format!("unknown suite {suite_id}"))?;
    let output_dir = Path::new(&output);
    let mut output = Outputs::create(output_dir)?;
    let ablation = AblationConfig::default();
    let config = serde_json::json!({
        "suite": suite.id,
        "physics": &suite.physics,
        "policy": &suite.policy,
        "ablation": ablation,
        "seeds": SEEDS,
        "warmup_months": WARMUP_MONTHS,
        "events": events.iter().map(|event| event.id()).collect::<Vec<_>>(),
    });
    fs::write(
        output_dir.join("config.json"),
        serde_json::to_string_pretty(&config)? + "\n",
    )?;
    for seed in SEEDS {
        let mut warm = SimulationEngine::new(seed, ablation);
        suite.apply_physics(&mut warm)?;
        for _ in 0..WARMUP_MONTHS {
            suite.step(&mut warm)?;
            check_sfc(&warm)?;
        }
        for &event in events {
            evaluate(event, seed, &suite, &warm, &mut output)?;
        }
    }
    output.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_requires_two_quarters_and_is_right_censored_at_window_end() {
        let one_quarter_bounce = [0.0, -4.0, -0.5, -2.0, -0.7, -0.5];
        let observed = response(&one_quarter_bounce, 0.1);
        assert_eq!(observed.trough, Some(1));
        assert_eq!(observed.recovery, Some(4));
        let censored = response(&one_quarter_bounce[..5], 0.1);
        assert_eq!(censored.recovery, None);
        assert_eq!(response(&[0.0, 0.1, -0.01], 0.1).trough, None);
    }

    #[test]
    fn shock_path_uses_the_preceding_calendar_month() {
        let path = HistoricalEvent::FinancialCrisis2008.shock_path().unwrap();
        assert_eq!(
            (path[0].year, path[0].month, path[0].lagged_nfci),
            (2008, 9, 0.726)
        );
        assert_eq!(path[1].intensity, 1.0);
        assert!(
            path.iter()
                .filter(|m| m.year > 2010)
                .all(|m| m.intensity == 0.0)
        );
        assert_eq!(
            (path.last().unwrap().year, path.last().unwrap().month),
            (2015, 12)
        );
        let path = HistoricalEvent::FinancialStress2020.shock_path().unwrap();
        assert_eq!(
            (path[0].year, path[0].month, path[0].intensity),
            (2020, 3, 0.0)
        );
        assert!(path[1].intensity > 0.0);
    }
}
