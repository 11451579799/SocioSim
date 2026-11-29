use sim_core::{AblationConfig, PolicyPrimitives, PresetSuite, SimulationEngine, WorldPhysics};
use std::env;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

const WINDOW: usize = 4_000;
const FROZEN_T1: &str = include_str!("../../../analysis/calibration/institutional_v1/config.json");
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

fn frozen_physics() -> Result<WorldPhysics, Box<dyn Error>> {
    let frozen: serde_json::Value = serde_json::from_str(FROZEN_T1)?;
    let suite = PresetSuite::by_id(
        frozen["base_suite"]
            .as_str()
            .ok_or("missing T1 base suite")?,
    )
    .ok_or("unknown T1 base suite")?;
    let mut physics = serde_json::to_value(suite.physics)?;
    let fields = physics.as_object_mut().ok_or("invalid world physics")?;
    for group in ["existing_overrides", "institutional_overrides"] {
        for (key, value) in frozen[group]
            .as_object()
            .ok_or("missing frozen T1 overrides")?
        {
            if !fields.contains_key(key) {
                return Err(format!("unknown frozen T1 setting: {key}").into());
            }
            fields.insert(key.clone(), value.clone());
        }
    }
    Ok(serde_json::from_value(physics)?)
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
    let base = frozen_physics()?;
    let argv: Vec<String> = env::args().skip(1).collect();
    match argv.as_slice() {
        [mode, out] if mode == "grid" => grid(Path::new(out), &base),
        [mode, mu, lambda, kappa_p, seed, ticks] if mode == "case" => {
            let params = Parameters { mu: mu.parse()?, lambda: lambda.parse()?, kappa_p: kappa_p.parse()? };
            let (seed, ticks) = (seed.parse()?, ticks.parse()?);
            if ticks == 0 { return Err("ticks must be positive".into()); }
            let result = run(&base, params, seed, ticks)?;
            let mut stdout = std::io::stdout().lock();
            writeln!(stdout, "{CSV_HEADER}")?;
            record(&mut stdout, "case", params, seed, ticks, &result)?;
            match result.error { Some(error) => Err(error.into()), None => Ok(()) }
        }
        _ => Err("usage: nominal_dynamics_v1 grid <output-dir> | case <mu> <lambda> <kappa_p> <seed> <ticks>".into()),
    }
}
