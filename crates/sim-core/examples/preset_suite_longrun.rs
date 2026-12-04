#[path = "support/anchored_v1.rs"]
mod anchored_v1;

use sim_core::{AblationConfig, PhysicsPreset, PolicyPrimitives, PresetSuite, SimulationEngine, TickReport};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

const SEEDS: [u64; 3] = [42, 1, 2];
const TICKS: usize = 20_000;
const TERMINAL_WINDOW: usize = 1_000;
const EARLY_WINDOW: usize = TICKS / 5;
const LATE_START: usize = TICKS - EARLY_WINDOW + 1;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

struct Config {
    id: String,
    kind: &'static str,
    physics: sim_core::WorldPhysics,
    policy: PolicyPrimitives,
}

struct Metrics {
    gdps: Vec<f64>,
    first_gdp: f64,
    last_gdp: f64,
    first_unemployment: f64,
    last_unemployment: f64,
    first_wage_share: f64,
    last_wage_share: f64,
    first_employment: f64,
    last_employment: f64,
    first_debt_gdp: f64,
    last_debt_gdp: f64,
    gdp_invalid_ticks: usize,
    capital_invalid_ticks: usize,
    capital_min: f64,
    terminal_wage_share_min: f64,
    terminal_employment_min: f64,
    terminal_nonfinite_ticks: usize,
    terminal_debt_positive_ticks: usize,
    early_gdp_sum: f64,
    late_gdp_sum: f64,
    early_unemployment_sum: f64,
    late_unemployment_sum: f64,
    late_wage_share_sum: f64,
    late_debt_sum: f64,
    late_inflation_annual_sum: f64,
    peak_value: f64,
    peak_tick: usize,
    max_drawdown: f64,
    max_drawdown_peak_tick: usize,
    max_drawdown_trough_tick: usize,
    max_drawdown_peak_value: f64,
    last_terminal_capital: f64,
    sfc_checks: usize,
    max_abs_raw: i128,
    trajectory_hash: u64,
}

impl Metrics {
    fn new() -> Self {
        Self {
            gdps: Vec::with_capacity(TICKS),
            first_gdp: f64::NAN, last_gdp: f64::NAN,
            first_unemployment: f64::NAN, last_unemployment: f64::NAN,
            first_wage_share: f64::NAN, last_wage_share: f64::NAN,
            first_employment: f64::NAN, last_employment: f64::NAN,
            first_debt_gdp: f64::NAN, last_debt_gdp: f64::NAN,
            gdp_invalid_ticks: 0, capital_invalid_ticks: 0,
            capital_min: f64::INFINITY, terminal_wage_share_min: f64::INFINITY,
            terminal_employment_min: f64::INFINITY, terminal_nonfinite_ticks: 0, terminal_debt_positive_ticks: 0,
            early_gdp_sum: 0.0, late_gdp_sum: 0.0,
            early_unemployment_sum: 0.0, late_unemployment_sum: 0.0,
            late_wage_share_sum: 0.0, late_debt_sum: 0.0, late_inflation_annual_sum: 0.0,
            peak_value: f64::NEG_INFINITY, peak_tick: 0, max_drawdown: 0.0,
            max_drawdown_peak_tick: 0, max_drawdown_trough_tick: 0,
            max_drawdown_peak_value: 0.0, last_terminal_capital: f64::NAN,
            sfc_checks: 0, max_abs_raw: 0, trajectory_hash: FNV_OFFSET,
        }
    }

    fn observe(&mut self, report: &TickReport, capital: f64, loans_raw: i128, raw: i128) {
        let tick = report.tick as usize;
        if !report.real_gdp.is_finite() || report.real_gdp <= 0.0 { self.gdp_invalid_ticks += 1; }
        if !capital.is_finite() || capital <= 0.0 { self.capital_invalid_ticks += 1; }
        self.capital_min = self.capital_min.min(capital);
        self.last_gdp = report.real_gdp;
        self.last_unemployment = report.unemployment_rate;
        self.last_wage_share = report.marxian.wage_share;
        self.last_employment = report.marxian.employment_rate;
        self.last_debt_gdp = report.private_debt_to_gdp_annual;
        if tick == 1 {
            self.first_gdp = report.real_gdp;
            self.first_unemployment = report.unemployment_rate;
            self.first_wage_share = report.marxian.wage_share;
            self.first_employment = report.marxian.employment_rate;
            self.first_debt_gdp = report.private_debt_to_gdp_annual;
        }
        self.gdps.push(report.real_gdp);
        if tick <= EARLY_WINDOW {
            self.early_gdp_sum += report.real_gdp;
            self.early_unemployment_sum += report.unemployment_rate;
        }
        if tick >= LATE_START {
            self.late_gdp_sum += report.real_gdp;
            self.late_unemployment_sum += report.unemployment_rate;
            self.late_wage_share_sum += report.marxian.wage_share;
            self.late_debt_sum += report.private_debt_to_gdp_annual;
            self.late_inflation_annual_sum += 12.0 * report.inflation_monthly;
        }
        if tick > TICKS - TERMINAL_WINDOW {
            if !report.marxian.wage_share.is_finite() || !report.marxian.employment_rate.is_finite()
                || !report.private_debt_to_gdp_annual.is_finite()
            { self.terminal_nonfinite_ticks += 1; }
            self.terminal_wage_share_min = self.terminal_wage_share_min.min(report.marxian.wage_share);
            self.terminal_employment_min = self.terminal_employment_min.min(report.marxian.employment_rate);
            if loans_raw > 0 { self.terminal_debt_positive_ticks += 1; }
            self.last_terminal_capital = capital;
        }
        if report.real_gdp > self.peak_value {
            self.peak_value = report.real_gdp;
            self.peak_tick = tick;
        }
        let dd = if self.peak_value > 0.0 { (self.peak_value - report.real_gdp) / self.peak_value } else { 0.0 };
        if dd > self.max_drawdown {
            self.max_drawdown = dd;
            self.max_drawdown_peak_tick = self.peak_tick;
            self.max_drawdown_trough_tick = tick;
            self.max_drawdown_peak_value = self.peak_value;
        }
        self.sfc_checks += 1;
        self.max_abs_raw = self.max_abs_raw.max(raw.checked_abs().unwrap_or(i128::MAX));
        let serialized = pre_axis_tick_report_bytes(report);
        let raw_text = raw.to_string();
        for b in serialized.iter().chain(raw_text.as_bytes()) {
            self.trajectory_hash ^= u64::from(*b);
            self.trajectory_hash = self.trajectory_hash.wrapping_mul(FNV_PRIME);
        }
        self.trajectory_hash ^= b'\n' as u64;
        self.trajectory_hash = self.trajectory_hash.wrapping_mul(FNV_PRIME);
    }

    fn recovery_tick(&self) -> Option<usize> {
        if self.max_drawdown_peak_value <= 0.0 { return None; }
        self.gdps.iter().enumerate().skip(self.max_drawdown_trough_tick)
            .find_map(|(i, gdp)| (*gdp >= self.max_drawdown_peak_value).then_some(i + 1))
    }
}

fn names(p: PhysicsPreset) -> &'static str {
    match p {
        PhysicsPreset::Legacy => "legacy",
        PhysicsPreset::KeynesianSfc => "keynesian_sfc",
        PhysicsPreset::Marxian => "marxian",
        PhysicsPreset::Dsge => "dsge",
        PhysicsPreset::Austrian => "austrian",
        PhysicsPreset::Ogas => "ogas",
    }
}
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload.downcast_ref::<String>().cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "non-string panic payload".to_owned())
}
fn csv(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_owned() }
}

fn pre_axis_tick_report_bytes(report: &TickReport) -> Vec<u8> {
    let mut bytes = report.legacy_market_bytes();
    if report.labor_market_flows.is_some() {
        // Include persisted employment dynamics in the new suites' fingerprints.
        return bytes;
    }
    let marker = b",\"effective_lending_rate\":";
    let start = bytes.windows(marker.len()).position(|window| window == marker)
        .expect("new diagnostic suffix must start with effective_lending_rate");
    let suffix = std::str::from_utf8(&bytes[start..]).expect("TickReport JSON is UTF-8");
    let keys = [
        "effective_lending_rate",
        "labor_supply_elasticity_effective",
        "nominal_anchor_gap",
        "credit_target_stock",
        "credit_target_debt_gdp",
        "credit_target_gearing",
        "credit_gap_to_target",
        "rationed_demand",
    ];
    let mut suffix_object = Vec::with_capacity(suffix.len());
    suffix_object.push(b'{');
    suffix_object.extend_from_slice(&bytes[start + 1..]);
    let parsed: serde_json::Value = serde_json::from_slice(&suffix_object)
        .expect("diagnostic suffix must remain valid JSON");
    let mut actual_keys: Vec<_> = parsed.as_object().expect("diagnostic suffix object").keys().map(String::as_str).collect();
    actual_keys.sort_unstable();
    let mut expected_keys = keys.to_vec();
    expected_keys.sort_unstable();
    assert_eq!(actual_keys, expected_keys, "unknown fields appended to TickReport hash suffix");
    let mut prior = 0;
    for key in keys {
        let found = suffix[prior..].find(&format!("\"{key}\":"))
            .expect("appended diagnostic keys must remain in their original order");
        prior += found + key.len() + 3;
    }
    assert!(suffix.ends_with('}'), "TickReport diagnostic suffix must end with the object brace");
    bytes.truncate(start);
    bytes.push(b'}');
    bytes
}

fn run(config: &Config, seed: u64, failure_path: &str) -> Result<Metrics, Box<dyn Error>> {
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    engine.set_world_physics(config.physics.clone())?;
    let mut metrics = Metrics::new();
    for tick in 1..=TICKS {
        let stepped = catch_unwind(AssertUnwindSafe(|| engine.step(config.policy.clone())));
        let report = match stepped {
            Ok(Ok(report)) => report,
            Ok(Err(error)) => {
                let raw = engine.state.ledger.net_financial_assets_raw().unwrap_or(i128::MIN);
                fs::write(failure_path, format!("preset={} seed={seed} tick={tick} raw_i128={raw} error={error}\n", config.id))?;
                return Err(error.into());
            }
            Err(payload) => {
                let raw = engine.state.ledger.net_financial_assets_raw().unwrap_or(i128::MIN);
                fs::write(failure_path, format!("preset={} seed={seed} tick={tick} raw_i128={raw} panic={}\n", config.id, panic_text(payload.as_ref())))?;
                return Err(format!("panic preset={} seed={seed} tick={tick}", config.id).into());
            }
        };
        let raw = engine.state.ledger.net_financial_assets_raw()?;
        if raw != 0_i128 {
            fs::write(failure_path, format!("preset={} seed={seed} tick={} raw_i128={raw}\n", config.id, report.tick))?;
            return Err(format!("SFC residual preset={} seed={seed} tick={} raw_i128={raw}", config.id, report.tick).into());
        }
        let capital: f64 = engine.state.ledger.firm_capital_stock.iter().sum();
        let loans_raw = engine.state.ledger.total_loans().0;
        metrics.observe(&report, capital, loans_raw, raw);
        if tick % 1_000 == 0 { println!("G3 progress config={} seed={seed} tick={tick}/{TICKS}", config.id); }
    }
    Ok(metrics)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut late_moments = false;
    let mut use_anchored_v1 = false;
    let mut use_anchored_v9 = false;
    let mut use_anchored_v13 = false;
    let mut args = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--late-moments" => late_moments = true,
            "--anchored-v1" => use_anchored_v1 = true,
            "--anchored-v9" => use_anchored_v9 = true,
            "--anchored-v13" => use_anchored_v13 = true,
            _ => args.push(arg),
        }
    }
    let (default_path, default_provenance) = match (use_anchored_v1, use_anchored_v9, use_anchored_v13) {
        (true, false, false) => ("target/preset_suite_longrun/suite_20k_anchored_v1.csv", "credit_anchor_default_on_v3"),
        (false, true, false) => ("target/preset_suite_longrun/suite_20k_anchored_v9.csv", "reality_anchored_round15_promoted"),
        (false, false, true) => ("target/preset_suite_longrun/suite_20k_anchored_v13.csv", "reality_anchored_v13"),
        (false, false, false) => ("target/preset_suite_longrun/suite_20k.csv", "reality_anchored_v14"),
        _ => return Err("choose one of --anchored-v1, --anchored-v9, and --anchored-v13".into()),
    };
    let provenance = std::env::var("SOCIO_RUN_PROVENANCE")
        .unwrap_or_else(|_| default_provenance.to_owned());
    let output_path = args.first().cloned()
        .unwrap_or_else(|| default_path.to_owned());
    let failure_path = format!("{output_path}.failure.txt");
    let mut configs = Vec::new();
    for preset in PhysicsPreset::ALL {
        configs.push(Config { id: names(preset).to_owned(), kind: "builtin_physics_default_policy", physics: preset.physics(), policy: PolicyPrimitives::default() });
    }
    for mut suite in PresetSuite::all() {
        if (use_anchored_v1 || use_anchored_v9) && suite.id == "reality_anchored" {
            suite.physics = anchored_v1::physics(false)?;
            if use_anchored_v9 {
                suite.physics.firm_credit_to_gdp_limit = 0.75;
                suite.physics.wage_share_target = 0.58;
                suite.physics.wage_share_adjustment = 0.20;
            }
        }
        if use_anchored_v13 && suite.id == "reality_anchored" {
            suite.physics.asset_based_payroll_credit = false;
            suite.physics.payroll_inventory_advance_rate = None;
        }
        configs.push(Config { id: suite.id.to_owned(), kind: "named_suite_paired_policy", physics: suite.physics, policy: suite.policy });
    }
    if let Some(filter) = args.get(1) { configs.retain(|config| config.id == *filter); }
    if args.get(1).is_some() && configs.is_empty() { return Err(format!("unknown config filter: {}", args[1]).into()); }
    let seeds = if let Some(seed) = args.get(2) {
        vec![seed.parse::<u64>()?]
    } else { SEEDS.to_vec() };
    if let Some(parent) = Path::new(&output_path).parent().filter(|path| !path.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut output = BufWriter::new(File::create(&output_path)?);
    let late_headers = if late_moments {
        ",late20_mean_wage_share,late20_mean_private_debt_gdp_annual,late20_mean_cpi_annualized"
    } else {
        ""
    };
    writeln!(output, "provenance,preset_id,config_kind,seed,ticks,sfc_checks,max_abs_sfc_residual_raw,trajectory_fnv1a64,gdp_invalid_or_nonpositive_ticks,capital_invalid_or_nonpositive_ticks,capital_min,capital_terminal,first_gdp_tick1,last_gdp,early20_mean_gdp,late20_mean_gdp,gdp_mean_deviation_pct,first_unemployment_tick1,last_unemployment,early20_mean_unemployment,late20_mean_unemployment,unemployment_mean_delta_pp,first_wage_share,last_wage_share,first_employment,last_employment,first_private_debt_gdp_annual,last_private_debt_gdp_annual,terminal1000_min_wage_share,terminal1000_min_employment_rate,terminal1000_nonfinite_ticks,terminal1000_debt_positive_ticks,max_running_peak_drawdown_pct,drawdown_peak_tick,drawdown_trough_tick,recovery_to_drawdown_peak_tick,recovery_duration_ticks,gate_gdp_finite_positive,gate_terminal_nonabsorbing,gate_regression_band,gate_overall{late_headers}")?;
    let mut overall_ok = true;
    for config in &configs {
        let validation = config.physics.validate_physics()?;
        if !validation.is_empty() { return Err(format!("suite {} physics validation warnings: {validation:?}", config.id).into()); }
        for seed in &seeds {
            let m = run(config, *seed, &failure_path)?;
            let early_gdp = m.early_gdp_sum / EARLY_WINDOW as f64;
            let late_gdp = m.late_gdp_sum / EARLY_WINDOW as f64;
            let early_unemployment = m.early_unemployment_sum / EARLY_WINDOW as f64;
            let late_unemployment = m.late_unemployment_sum / EARLY_WINDOW as f64;
            let gdp_deviation = (late_gdp / early_gdp - 1.0) * 100.0;
            let unemployment_delta_pp = (late_unemployment - early_unemployment) * 100.0;
            let gdp_ok = m.gdp_invalid_ticks == 0;
            let terminal_ok = m.capital_invalid_ticks == 0 && m.terminal_nonfinite_ticks == 0 && m.terminal_wage_share_min > 0.01
                && m.terminal_employment_min > 0.05 && m.terminal_debt_positive_ticks == TERMINAL_WINDOW;
            let regression_ok = gdp_deviation.abs() <= 10.0 && unemployment_delta_pp.abs() <= 5.0;
            let gate_ok = gdp_ok && terminal_ok && regression_ok;
            overall_ok &= gate_ok;
            let recovery = m.recovery_tick();
            let recovery_duration = recovery.map_or("NA".to_owned(), |t| (t - m.max_drawdown_trough_tick).to_string());
            let recovery_tick = recovery.map_or("NA".to_owned(), |t| t.to_string());
            let mut values = vec![
                provenance.clone(), config.id.clone(), config.kind.to_owned(), seed.to_string(), TICKS.to_string(),
                m.sfc_checks.to_string(), m.max_abs_raw.to_string(), format!("{:016x}", m.trajectory_hash),
                m.gdp_invalid_ticks.to_string(), m.capital_invalid_ticks.to_string(), m.capital_min.to_string(), m.last_terminal_capital.to_string(),
                m.first_gdp.to_string(), m.last_gdp.to_string(), early_gdp.to_string(), late_gdp.to_string(), gdp_deviation.to_string(),
                m.first_unemployment.to_string(), m.last_unemployment.to_string(), early_unemployment.to_string(), late_unemployment.to_string(), unemployment_delta_pp.to_string(),
                m.first_wage_share.to_string(), m.last_wage_share.to_string(), m.first_employment.to_string(), m.last_employment.to_string(),
                m.first_debt_gdp.to_string(), m.last_debt_gdp.to_string(), m.terminal_wage_share_min.to_string(), m.terminal_employment_min.to_string(),
                m.terminal_nonfinite_ticks.to_string(), m.terminal_debt_positive_ticks.to_string(), (m.max_drawdown * 100.0).to_string(), m.max_drawdown_peak_tick.to_string(),
                m.max_drawdown_trough_tick.to_string(), recovery_tick, recovery_duration,
                if gdp_ok { "pass" } else { "fail" }.to_owned(), if terminal_ok { "pass" } else { "fail" }.to_owned(),
                if regression_ok { "pass" } else { "fail" }.to_owned(), if gate_ok { "pass" } else { "fail" }.to_owned(),
            ];
            if late_moments {
                values.extend(
                    [m.late_wage_share_sum, m.late_debt_sum, m.late_inflation_annual_sum]
                        .map(|sum| (sum / EARLY_WINDOW as f64).to_string()),
                );
            }
            writeln!(output, "{}", values.iter().map(|x| csv(x)).collect::<Vec<_>>().join(","))?;
            output.flush()?;
            println!("G3 result config={} seed={seed} exact_ticks={} residual_max={} gdp={} terminal={} regression={} overall={}",
                config.id, m.sfc_checks, m.max_abs_raw, if gdp_ok {"pass"} else {"fail"}, if terminal_ok {"pass"} else {"fail"},
                if regression_ok {"pass"} else {"fail"}, if gate_ok {"pass"} else {"fail"});
        }
    }
    output.flush()?;
    println!("G3 finished configs={} runs={} exact_checks={} overall={}", configs.len(), configs.len()*seeds.len(), configs.len()*seeds.len()*TICKS, if overall_ok { "pass" } else { "fail" });
    Ok(())
}
