//! Parallel semi-structured calibration for US (BEA 2023 + Fed Z.1) and
//! China (NBS 2020 + PBOC/NBS FoF) national Input-Output + Flow-of-Funds profiles.
//!
//! Run after Wave 3 wires `pub mod calibration;` into `crates/sim-core/src/lib.rs`:
//! ```powershell
//! cargo run --release --locked --offline -p sim-core --example national_io_fof_calibrate
//! ```

use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use sim_core::AblationConfig;
use sim_core::calibration::{
    NationalCalibrationTargets, NationalProfileId, build_engine, profile_for,
};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Instant;

const SIM_SEED: u64 = 42;
const SEARCH_SEED: u64 = 2026_02;
const BURN_IN_MONTHS: usize = 60;
const EVAL_MONTHS: usize = 60;
const RANDOM_DRAWS: usize = 96;
const REFINE_FRACTIONS: [f64; 3] = [0.12, 0.05, 0.02];

const PARAM_SPECS: [(&str, f64, f64); 6] = [
    ("wage_share_target", 0.42, 0.70),
    ("cost_markup", 0.06, 0.36),
    ("investment_adjustment_speed", 0.05, 0.55),
    ("credit_target_gearing", 0.20, 0.45),
    ("external_finance_elasticity", 0.15, 2.20),
    ("government_consumption_share", 0.08, 0.30),
];

type ParamVector = [f64; 6];
type MomentVector = [f64; 9];

const MOMENT_NAMES: [&str; 9] = [
    "wage_share",
    "gross_investment_gdp",
    "private_debt_gdp",
    "capacity_utilization",
    "unemployment_rate",
    "private_m1_gdp",
    "treasury_tga_gdp",
    "trade_balance_gdp",
    "intermediate_share_of_gross_output",
];

#[derive(Debug, Clone, Copy)]
struct EvalOutcome {
    params: ParamVector,
    moments: MomentVector,
    annual_inflation: f64,
    loss: f64,
    max_abs_sfc_raw: i128,
}

fn target_vector(t: &NationalCalibrationTargets) -> MomentVector {
    [
        t.wage_share,
        t.gross_investment_gdp,
        t.private_debt_gdp,
        t.capacity_utilization,
        t.unemployment_rate,
        t.private_m1_gdp,
        t.treasury_tga_gdp,
        t.trade_balance_gdp,
        t.intermediate_share_of_gross_output,
    ]
}

fn baseline_params(id: NationalProfileId) -> ParamVector {
    let p = profile_for(id).physics;
    [
        p.wage_share_target,
        p.cost_markup,
        p.investment_adjustment_speed,
        p.credit_target_gearing,
        p.external_finance_elasticity,
        p.government_consumption_share,
    ]
}

fn moment_loss(sim: &MomentVector, target: &MomentVector) -> f64 {
    sim.iter()
        .zip(target.iter())
        .map(|(s, t)| {
            let scale = t.abs().max(0.03);
            let rel = (s - t) / scale;
            rel * rel
        })
        .sum::<f64>()
        / MOMENT_NAMES.len() as f64
}

fn evaluate_candidate(
    id: NationalProfileId,
    params: ParamVector,
    target: &MomentVector,
) -> Option<EvalOutcome> {
    let run = catch_unwind(AssertUnwindSafe(|| -> Result<EvalOutcome, String> {
        let (mut engine, policy, _ras) = build_engine(id, SIM_SEED, AblationConfig::default())?;
        let mut physics = engine.state.world_physics.clone();
        physics.wage_share_target = params[0];
        physics.cost_markup = params[1];
        physics.investment_adjustment_speed = params[2];
        physics.credit_target_gearing = params[3];
        physics.external_finance_elasticity = params[4];
        physics.government_consumption_share = params[5];
        physics.validate_physics()?;
        engine.set_world_physics(physics)?;

        let mut sums = [0.0; 9];
        let mut infl_sum = 0.0;
        let mut max_abs_sfc_raw = 0_i128;

        for tick in 1..=(BURN_IN_MONTHS + EVAL_MONTHS) {
            let (report, flows) = engine
                .step_with_calibration_flows(policy.clone())
                .map_err(|err| err.to_string())?;
            let residual = engine
                .state
                .ledger
                .net_financial_assets_raw()
                .map_err(|err| err.to_string())?;
            if residual != 0_i128 {
                return Err(format!("nonzero SFC residual {residual} at tick {tick}"));
            }
            max_abs_sfc_raw = max_abs_sfc_raw.max(residual.abs());

            let annual_gdp = report.nominal_gdp * 12.0;
            let obs = [
                report.marxian.wage_share,
                flows.gross_fixed_formation_estimate / report.nominal_gdp,
                report.private_debt_to_gdp_annual,
                report.capacity_utilization,
                report.unemployment_rate,
                report.private_money_supply_m1 / annual_gdp,
                report.treasury_tga / annual_gdp,
                report.external_trade.trade_balance / report.nominal_gdp,
                report.intermediate_consumption / report.gross_output,
            ];
            if !report.nominal_gdp.is_finite()
                || report.nominal_gdp <= 0.0
                || !report.gross_output.is_finite()
                || report.gross_output <= 0.0
                || !report.inflation_monthly.is_finite()
                || obs.iter().any(|v| !v.is_finite())
            {
                return Err(format!("non-finite or collapsed state at tick {tick}"));
            }

            if tick > BURN_IN_MONTHS {
                for (acc, v) in sums.iter_mut().zip(obs) {
                    *acc += v;
                }
                infl_sum += report.inflation_monthly;
            }
        }

        let n = EVAL_MONTHS as f64;
        let moments = sums.map(|s| s / n);
        let annual_inflation = (1.0 + infl_sum / n).powf(12.0) - 1.0;
        let loss = moment_loss(&moments, target);
        if !loss.is_finite() {
            return Err("non-finite objective loss".into());
        }

        Ok(EvalOutcome {
            params,
            moments,
            annual_inflation,
            loss,
            max_abs_sfc_raw,
        })
    }));

    match run {
        Ok(Ok(outcome)) => Some(outcome),
        Ok(Err(_)) | Err(_) => None,
    }
}

fn calibrate_profile(id: NationalProfileId) -> Result<(EvalOutcome, EvalOutcome, usize), String> {
    let profile = profile_for(id);
    let target = target_vector(&profile.targets);
    let base_params = baseline_params(id);
    let unadjusted = evaluate_candidate(id, base_params, &target)
        .ok_or_else(|| format!("baseline evaluation failed for {:?}", id))?;

    let seed_offset = match id {
        NationalProfileId::Stylized => 1_u64,
        NationalProfileId::UsBeaZ1 => 2_u64,
        NationalProfileId::CnNbsFof => 3_u64,
    };
    let mut rng = ChaCha8Rng::seed_from_u64(SEARCH_SEED ^ seed_offset);
    let mut random_grid = Vec::with_capacity(RANDOM_DRAWS);
    for _ in 0..RANDOM_DRAWS {
        let draw: ParamVector =
            std::array::from_fn(|i| rng.random_range(PARAM_SPECS[i].1..PARAM_SPECS[i].2));
        random_grid.push(draw);
    }

    let mut eval_count = 1 + random_grid.len();
    let mut best = random_grid
        .par_iter()
        .filter_map(|&params| evaluate_candidate(id, params, &target))
        .min_by(|a, b| a.loss.total_cmp(&b.loss))
        .map_or(unadjusted, |cand| {
            if cand.loss < unadjusted.loss { cand } else { unadjusted }
        });

    for frac in REFINE_FRACTIONS {
        loop {
            let mut neighbors = Vec::with_capacity(PARAM_SPECS.len() * 2);
            for (axis, (_, lo, hi)) in PARAM_SPECS.iter().enumerate() {
                let step = (hi - lo) * frac;
                for dir in [-1.0, 1.0] {
                    let cand_val = (best.params[axis] + dir * step).clamp(*lo, *hi);
                    if (cand_val - best.params[axis]).abs() > 1e-12 {
                        let mut next = best.params;
                        next[axis] = cand_val;
                        neighbors.push(next);
                    }
                }
            }
            eval_count += neighbors.len();
            let improved = neighbors
                .par_iter()
                .filter_map(|&params| evaluate_candidate(id, params, &target))
                .min_by(|a, b| a.loss.total_cmp(&b.loss));
            match improved {
                Some(cand) if cand.loss + 1e-9 < best.loss => best = cand,
                _ => break,
            }
        }
    }

    Ok((unadjusted, best, eval_count))
}

fn print_summary(
    id: NationalProfileId,
    target: &MomentVector,
    unadjusted: &EvalOutcome,
    calibrated: &EvalOutcome,
    eval_count: usize,
    elapsed_secs: f64,
) {
    println!(
        "\n==================== {} ({}) ====================",
        id.id(),
        id.label_zh()
    );
    println!(
        "Evaluations: {eval_count} | Elapsed: {elapsed_secs:.2}s | SFC max |residual|: {}",
        calibrated.max_abs_sfc_raw
    );
    println!(
        "Loss: unadjusted={:.6} -> calibrated={:.6}",
        unadjusted.loss, calibrated.loss
    );
    println!("Fitted Parameters:");
    for (i, (name, _, _)) in PARAM_SPECS.iter().enumerate() {
        println!(
            "  {name:<30}: unadjusted={:.6}  calibrated={:.6}",
            unadjusted.params[i], calibrated.params[i]
        );
    }
    println!(
        "{:<36} {:>12} {:>12} {:>12}",
        "Moment", "Unadjusted", "Calibrated", "Target"
    );
    for (i, name) in MOMENT_NAMES.iter().enumerate() {
        println!(
            "{name:<36} {:>12.5} {:>12.5} {:>12.5}",
            unadjusted.moments[i], calibrated.moments[i], target[i]
        );
    }
    println!(
        "{:<36} {:>12.5} {:>12.5} {:>12}",
        "annual_inflation_diag", unadjusted.annual_inflation, calibrated.annual_inflation, "-"
    );
}

fn write_outputs(
    results: &[(NationalProfileId, MomentVector, EvalOutcome, EvalOutcome, usize, f64)],
) -> Result<(), Box<dyn Error>> {
    let out_dir = Path::new("analysis/calibration/national_io_fof_v1");
    fs::create_dir_all(out_dir)?;

    let csv_path = out_dir.join("moments.csv");
    let mut csv = BufWriter::new(File::create(&csv_path)?);
    writeln!(
        csv,
        "profile,moment,target,unadjusted,calibrated,abs_error_unadjusted,abs_error_calibrated"
    )?;
    for (id, target, unadj, cal, _, _) in results {
        for (i, name) in MOMENT_NAMES.iter().enumerate() {
            writeln!(
                csv,
                "{},{},{:.8},{:.8},{:.8},{:.8},{:.8}",
                id.id(),
                name,
                target[i],
                unadj.moments[i],
                cal.moments[i],
                (unadj.moments[i] - target[i]).abs(),
                (cal.moments[i] - target[i]).abs(),
            )?;
        }
    }
    csv.flush()?;

    let md_path = out_dir.join("README.md");
    let mut md = BufWriter::new(File::create(&md_path)?);
    writeln!(md, "# National IO + Flow-of-Funds Calibration (v1)\n")?;
    writeln!(
        md,
        "Semi-structured moment calibration over `{BURN_IN_MONTHS}M` burn-in + `{EVAL_MONTHS}M` evaluation window (`seed = {SIM_SEED}`)."
    )?;
    writeln!(
        md,
        "Every accepted trajectory enforces exact `i128` SFC conservation (`net_financial_assets_raw() == 0`).\n"
    )?;

    for (id, target, unadj, cal, evals, secs) in results {
        let profile = profile_for(*id);
        writeln!(md, "## `{}` — {}\n", id.id(), id.label_zh())?;
        writeln!(md, "- Provenance: {}", profile.provenance)?;
        writeln!(
            md,
            "- Evaluations: `{evals}` ({secs:.2}s), Loss: `{:.6}` -> `{:.6}`, Max `|SFC residual|`: `{}`\n",
            unadj.loss, cal.loss, cal.max_abs_sfc_raw
        )?;
        writeln!(md, "### Fitted Parameter Vector\n")?;
        writeln!(md, "| Parameter | Unadjusted | Calibrated |")?;
        writeln!(md, "| --- | ---: | ---: |")?;
        for (i, (name, _, _)) in PARAM_SPECS.iter().enumerate() {
            writeln!(
                md,
                "| `{name}` | {:.6} | {:.6} |",
                unadj.params[i], cal.params[i]
            )?;
        }
        writeln!(md, "\n### Moment Comparison\n")?;
        writeln!(md, "| Moment | Unadjusted | Calibrated | Target |")?;
        writeln!(md, "| --- | ---: | ---: | ---: |")?;
        for (i, name) in MOMENT_NAMES.iter().enumerate() {
            writeln!(
                md,
                "| `{name}` | {:.5} | {:.5} | {:.5} |",
                unadj.moments[i], cal.moments[i], target[i]
            )?;
        }
        writeln!(
            md,
            "| `annual_inflation_diag` | {:.5} | {:.5} | - |\n",
            unadj.annual_inflation, cal.annual_inflation
        )?;
    }
    md.flush()?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut results = Vec::new();
    for id in [NationalProfileId::UsBeaZ1, NationalProfileId::CnNbsFof] {
        let profile = profile_for(id);
        let target = target_vector(&profile.targets);
        let t0 = Instant::now();
        let (unadjusted, calibrated, eval_count) = calibrate_profile(id)?;
        let elapsed = t0.elapsed().as_secs_f64();
        print_summary(id, &target, &unadjusted, &calibrated, eval_count, elapsed);
        results.push((id, target, unadjusted, calibrated, eval_count, elapsed));
    }
    write_outputs(&results)?;
    println!("\nWrote analysis/calibration/national_io_fof_v1/README.md and moments.csv");
    Ok(())
}
