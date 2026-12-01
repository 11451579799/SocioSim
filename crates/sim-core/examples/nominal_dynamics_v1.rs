#[path = "support/anchored_v1.rs"]
mod anchored_v1;

use sim_core::{AblationConfig, PolicyPrimitives, SimulationEngine, WorldPhysics};
use sim_core::physics::NominalAnchor;
use sim_core::preset_suite::PresetSuite;
use std::env;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

const WINDOW: usize = 4_000;
const CAP_DIAGNOSTIC_TICKS: usize = 20_000;
const CSV_HEADER: &str = "stage,mu,lambda,kappa_p,seed,ticks,window,exact_checks,max_abs_sfc_raw,cpi_annualized,unemployment_rate,wage_share,private_debt_gdp_annual,real_gdp,cpi_final,status";

#[derive(Clone, Copy, Debug)]
struct Parameters {
    mu: f64,
    lambda: f64,
    kappa_p: f64,
}

struct Outcome {
    exact_checks: usize,
    max_abs_sfc_raw: u128,
    means: [f64; 5],
    cpi_final: f64,
    error: Option<String>,
}

fn run(
    base: &WorldPhysics,
    params: Parameters,
    seed: u64,
    ticks: usize,
) -> Result<Outcome, Box<dyn Error>> {
    let mut physics = base.clone();
    physics.monetary_helicopter_rate = params.mu;
    physics.inflation_expectation_weight = params.lambda;
    physics.price_inflation_indexation = params.kappa_p;
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    engine.set_world_physics(physics)?;
    let policy = PolicyPrimitives::default();
    let window = WINDOW.min(ticks);
    let mut result = Outcome {
        exact_checks: 0,
        max_abs_sfc_raw: 0,
        means: [0.0; 5],
        cpi_final: 0.0,
        error: None,
    };
    let mut tick = 0;
    let execution = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || -> Result<(), sim_core::sfc::LedgerError> {
            for next in 1..=ticks {
                tick = next;
                let report = engine.step(policy.clone())?;
                let raw = engine.state.ledger.net_financial_assets_raw()?;
                result.exact_checks += 1;
                result.max_abs_sfc_raw = result.max_abs_sfc_raw.max(raw.unsigned_abs());
                assert_eq!(raw, 0_i128, "{params:?} seed={seed} tick={tick}");
                if tick > ticks - window {
                    let values = [
                        12.0 * report.inflation_monthly,
                        report.unemployment_rate,
                        report.marxian.wage_share,
                        report.private_debt_to_gdp_annual,
                        report.real_gdp,
                    ];
                    for (sum, value) in result.means.iter_mut().zip(values) {
                        *sum += value;
                    }
                }
                result.cpi_final = report.cpi;
            }
            Ok(())
        },
    ));
    result.error = match execution {
        Ok(Ok(())) => {
            result.means = result.means.map(|sum| sum / window as f64);
            None
        }
        Ok(Err(e)) => {
            if let sim_core::sfc::LedgerError::BalanceSheetViolation { net_raw } = e {
                result.max_abs_sfc_raw = result.max_abs_sfc_raw.max(net_raw.unsigned_abs());
            }
            Some(format!("tick {tick}: {e}"))
        }
        Err(panic) => {
            let detail = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("panic");
            Some(format!("tick {tick}: {detail}"))
        }
    };
    Ok(result)
}

fn record(
    out: &mut impl Write,
    stage: &str,
    p: Parameters,
    seed: u64,
    ticks: usize,
    result: &Outcome,
) -> std::io::Result<()> {
    write!(
        out,
        "{stage},{},{},{},{seed},{ticks},{},{},{},",
        p.mu,
        p.lambda,
        p.kappa_p,
        WINDOW.min(ticks),
        result.exact_checks,
        result.max_abs_sfc_raw
    )?;
    if let Some(error) = &result.error {
        writeln!(out, ",,,,,,\"{}\"", error.replace('"', "\"\""))?;
    } else {
        let [inflation, unemployment, wages, debt, gdp] = result.means;
        writeln!(
            out,
            "{inflation},{unemployment},{wages},{debt},{gdp},{},completed",
            result.cpi_final
        )?;
    }
    out.flush()
}

fn score(p: Parameters, inflation: f64) -> [f64; 3] {
    let distance_to_band = (0.01 - inflation).max(inflation - 0.03).max(0.0);
    let distance_to_prior = ((p.mu - 0.06) / 0.12).abs()
        + ((p.lambda - 0.5) / 0.9).abs()
        + ((p.kappa_p - 0.3) / 0.6).abs();
    [
        distance_to_band,
        (inflation - 0.02).abs(),
        distance_to_prior,
    ]
}

fn sort_candidates(candidates: &mut [(Parameters, f64)]) {
    candidates.sort_by(|&(a, a_pi), &(b, b_pi)| {
        let a = score(a, a_pi);
        let b = score(b, b_pi);
        a[0].total_cmp(&b[0])
            .then(a[1].total_cmp(&b[1]))
            .then(a[2].total_cmp(&b[2]))
    });
}

#[derive(Default)]
struct CapDiagnosticSummary {
    macro_cap_below_headroom_months: usize,
    macro_cap_rationed_months: usize,
    rationed_months: usize,
    bank_originations: f64,
    nominal_wage: f64,
    cpi: f64,
    observations: usize,
}

fn diagnose_credit_cap(path: &Path, seed: u64) -> Result<(), Box<dyn Error>> {
    let suite = PresetSuite::by_id("reality_anchored").ok_or("missing reality_anchored suite")?;
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(out, "case,tick,macro_credit_cap_raw,payroll_stock_headroom_raw,effective_credit_cap_raw,rationed_demand_raw,bank_originations_raw,nominal_wage,cpi,cpi_annualized")?;
    let mut control = CapDiagnosticSummary::default();
    let mut macro_rule = CapDiagnosticSummary::default();

    for (case, anchor, summary) in [
        ("stock_cap_only", NominalAnchor::EndogenousCredit, &mut control),
        ("stock_plus_macro_cap", NominalAnchor::MonetaryAggregateRule, &mut macro_rule),
    ] {
        let mut physics = suite.physics.clone();
        physics.nominal_anchor = anchor;
        let mut engine = SimulationEngine::new(seed, AblationConfig::default());
        engine.set_world_physics(physics)?;
        for tick in 1..=CAP_DIAGNOSTIC_TICKS {
            let (report, audit) = engine.step_with_payroll_credit_audit(suite.policy.clone())?;
            if tick <= CAP_DIAGNOSTIC_TICKS - WINDOW { continue; }

            let rationed = report.rationed_demand.as_deref()
                .and_then(|raw| raw.parse::<i128>().ok()).unwrap_or(0) > 0;
            if rationed {
                summary.rationed_months += 1;
            }
            if let (Some(macro_cap), Some(headroom)) =
                (audit.macro_credit_cap, audit.payroll_stock_headroom)
            {
                if macro_cap < headroom {
                    summary.macro_cap_below_headroom_months += 1;
                    if rationed { summary.macro_cap_rationed_months += 1; }
                }
            }
            summary.bank_originations += audit.bank_originations.to_f64();
            summary.nominal_wage += report.nominal_wage;
            summary.cpi += report.cpi;
            summary.observations += 1;
            let raw = |value: Option<sim_core::fixed::Money>| {
                value.map(|money| money.raw().to_string()).unwrap_or_default()
            };
            writeln!(out, "{case},{tick},{},{},{},{},{},{:.9},{:.9},{:.9}",
                raw(audit.macro_credit_cap), raw(audit.payroll_stock_headroom),
                raw(audit.effective_credit_cap), report.rationed_demand.as_deref().unwrap_or(""),
                audit.bank_originations.raw(), report.nominal_wage, report.cpi,
                12.0 * report.inflation_monthly)?;
        }
    }
    out.flush()?;
    let mean = |sum: f64, n: usize| sum / n.max(1) as f64;
    println!("macro_cap_below_headroom_months={} macro_cap_rationed_months={} macro_rationed_months={} mean_bank_originations_control={:.6} mean_bank_originations_macro={:.6} mean_nominal_wage_control={:.6} mean_nominal_wage_macro={:.6} mean_cpi_control={:.6} mean_cpi_macro={:.6} output={}",
        macro_rule.macro_cap_below_headroom_months, macro_rule.macro_cap_rationed_months, macro_rule.rationed_months,
        mean(control.bank_originations, control.observations), mean(macro_rule.bank_originations, macro_rule.observations),
        mean(control.nominal_wage, control.observations), mean(macro_rule.nominal_wage, macro_rule.observations),
        mean(control.cpi, control.observations), mean(macro_rule.cpi, macro_rule.observations), path.display());
    Ok(())
}

fn grid(dir: &Path, base: &WorldPhysics) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(dir)?;
    let mut scan = BufWriter::new(File::create(dir.join("scan.csv"))?);
    writeln!(scan, "{CSV_HEADER}")?;
    let mut candidates = Vec::new();
    for mu in [0.0, 0.03, 0.06, 0.12] {
        for lambda in [0.0, 0.5, 0.9] {
            for kappa_p in [0.0, 0.3, 0.6] {
                let p = Parameters {
                    mu,
                    lambda,
                    kappa_p,
                };
                let result = run(base, p, 42, 8_000)?;
                record(&mut scan, "scan", p, 42, 8_000, &result)?;
                if result.error.is_none() && result.means[0].is_finite() {
                    candidates.push((p, result.means[0]));
                }
                eprintln!(
                    "scan {p:?} exact_checks={} status={}",
                    result.exact_checks,
                    result.error.as_deref().unwrap_or("completed")
                );
            }
        }
    }
    sort_candidates(&mut candidates);
    let mut summary = BufWriter::new(File::create(dir.join("summary.csv"))?);
    writeln!(summary, "{CSV_HEADER}")?;
    let mut refined = Vec::new();
    for &(p, _) in candidates.iter().take(3) {
        let result = run(base, p, 42, 20_000)?;
        record(&mut summary, "refine", p, 42, 20_000, &result)?;
        if result.error.is_none() && result.means[0].is_finite() {
            refined.push((p, result.means[0]));
        }
    }
    sort_candidates(&mut refined);
    let &(selected, _) = refined
        .first()
        .ok_or("no 20k seed-42 candidate completed with finite inflation")?;
    eprintln!("selected {selected:?}");
    for seed in [1, 2] {
        let result = run(base, selected, seed, 20_000)?;
        record(&mut summary, "confirm", selected, seed, 20_000, &result)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let argv: Vec<String> = env::args().skip(1).collect();
    match argv.as_slice() {
        [mode] if mode == "diagnose" => {
            let seed = 42;
            diagnose_credit_cap(
                Path::new(&format!("target/nominal_credit_cap_diagnostic_seed{seed}.csv")),
                seed,
            )
        }
        [mode, output] if mode == "diagnose" => diagnose_credit_cap(Path::new(output), 42),
        [mode, output, seed] if mode == "diagnose" => {
            diagnose_credit_cap(Path::new(output), seed.parse()?)
        }
        [mode, out] if mode == "grid" => grid(Path::new(out), &anchored_v1::physics(true)?),
        [mode, mu, lambda, kappa_p, seed, ticks] if mode == "case" => {
            let params = Parameters { mu: mu.parse()?, lambda: lambda.parse()?, kappa_p: kappa_p.parse()? };
            let (seed, ticks) = (seed.parse()?, ticks.parse()?);
            if ticks == 0 { return Err("ticks must be positive".into()); }
            let result = run(&anchored_v1::physics(true)?, params, seed, ticks)?;
            let mut stdout = std::io::stdout().lock();
            writeln!(stdout, "{CSV_HEADER}")?;
            record(&mut stdout, "case", params, seed, ticks, &result)?;
            match result.error { Some(error) => Err(error.into()), None => Ok(()) }
        }
        _ => Err("usage: nominal_dynamics_v1 diagnose [output.csv] [seed] | grid <output-dir> | case <mu> <lambda> <kappa_p> <seed> <ticks>".into()),
    }
}
