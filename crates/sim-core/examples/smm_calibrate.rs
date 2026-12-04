#[allow(dead_code)]
mod calibration_common;
#[path = "calibration_common/simulation.rs"]
mod simulation;
#[path = "calibration_common/smm_report.rs"]
mod smm_report;

use calibration_common::{data::{Targets, load, read_targets}, reality};
use calibration_common::{COMPARABILITY_STATUS, DATA_WINDOWS, FROZEN_TARGETS, HISTORICAL_OUTPUT, MOMENTS, OUTPUT};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sim_core::PresetSuite;
use simulation::{BURN_IN, PARAMETERS, SAMPLE, SEED, ParameterVector, Simulation};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Instant;

const SEARCH_SEED: u64 = 42;
const RANDOM_DRAWS: usize = 200;
const COORDINATE_FRACTIONS: [f64; 3] = [0.10, 0.05, 0.025];
const PROFILE_FRACTION: f64 = 0.01;

struct Candidate {
    id: usize,
    phase: &'static str,
    values: ParameterVector,
    simulation: Simulation,
    loss: f64,
}

struct Draw {
    phase: &'static str,
    ticks_completed: usize,
    fit_loss: Option<f64>,
    seconds: f64,
}

struct Search<'a> {
    draws: Vec<Draw>,
    csv: BufWriter<File>,
    target: &'a Targets,
    wage_coverage: Option<&'a [bool]>,
}

impl Search<'_> {
    fn evaluate(
        &mut self,
        phase: &'static str,
        values: ParameterVector,
    ) -> Result<Option<Candidate>, Box<dyn Error>> {
        let id = self.draws.len() + 1;
        let start = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| simulation::run(values, self.wage_coverage)))
            .unwrap_or_else(|error| {
                let reason = error
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| error.downcast_ref::<&str>().copied())
                    .unwrap_or("unknown panic");
                Err(simulation::Failure {
                    tick: 0,
                    reason: format!("engine panic: {reason}"),
                    raw_residual: None,
                })
            });
        let seconds = start.elapsed().as_secs_f64();
        let fit_loss = result
            .as_ref()
            .ok()
            .map(|sim| self.target.objective(&sim.moments[0]));
        let ticks_completed = result
            .as_ref()
            .map_or_else(|failure| failure.tick.saturating_sub(1), |_| BURN_IN + SAMPLE);
        write!(self.csv, "{id},{phase},{seconds:.9},{ticks_completed}")?;
        for value in values {
            write!(self.csv, ",{value:.17}")?;
        }
        let candidate = match result {
            Ok(simulation) => {
                let loss = fit_loss.expect("successful simulations have fit loss");
                write!(
                    self.csv,
                    ",ok,{loss:.12},{:016x},0,,,",
                    simulation.trajectory_hash
                )?;
                // The empty cell before the first value is the first moment's delimiter.
                for (i, value) in simulation.moments[0].iter().enumerate() {
                    if i != 0 {
                        write!(self.csv, ",")?;
                    }
                    write!(self.csv, "{value:.15}")?;
                }
                for value in simulation.moments[1] {
                    write!(self.csv, ",{value:.15}")?;
                }
                Some(Candidate {
                    id,
                    phase,
                    values,
                    simulation,
                    loss,
                })
            }
            Err(failure) => {
                let residual = failure
                    .raw_residual
                    .map_or(String::new(), |value| value.to_string());
                let reason = failure
                    .reason
                    .replace('"', "\"\"")
                    .replace(['\r', '\n'], " ");
                write!(
                    self.csv,
                    ",failed,,,{residual},{},\"{reason}\"",
                    failure.tick
                )?;
                for _ in 0..(2 * MOMENTS.len()) {
                    write!(self.csv, ",")?;
                }
                if phase == "baseline" {
                    eprintln!(
                        "Baseline failed at tick {} after {seconds:.3} s: {}",
                        failure.tick, failure.reason
                    );
                }
                None
            }
        };
        writeln!(self.csv)?;
        self.csv.flush()?;
        self.draws.push(Draw {
            phase,
            ticks_completed,
            fit_loss,
            seconds,
        });
        Ok(candidate)
    }
}

fn profile(
    search: &mut Search<'_>,
    center_values: ParameterVector,
    best_candidate: &mut Option<Candidate>,
    baseline: &Candidate,
) -> Result<(), Box<dyn Error>> {
    for (axis, (_, lower, upper)) in PARAMETERS.into_iter().enumerate() {
        let delta = (upper - lower) * PROFILE_FRACTION;
        let center = center_values[axis];
        for (phase, value) in [
            ("profile_minus", (center - delta).max(lower)),
            ("profile_plus", (center + delta).min(upper)),
        ] {
            if value != center {
                let mut endpoint = center_values;
                endpoint[axis] = value;
                consider(best_candidate, search.evaluate(phase, endpoint)?, baseline);
            }
        }
    }
    Ok(())
}

fn write_best_csv(
    path: &Path,
    data: &[Targets; 2],
    baseline: &Candidate,
    best: &Candidate,
) -> Result<(), Box<dyn Error>> {
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(
        out,
        "moment,window,target,se,n_obs,baseline,baseline_z,best,best_z"
    )?;
    for (window_index, ((window, _), data)) in DATA_WINDOWS.into_iter().zip(data).enumerate() {
        let baseline_moments = &baseline.simulation.moments[window_index];
        let best_moments = &best.simulation.moments[window_index];
        let base_z = data.deviations(baseline_moments);
        let best_z = data.deviations(best_moments);
        for (i, name) in MOMENTS.into_iter().enumerate() {
            writeln!(
                out,
                "{name},{window},{:.15},{:.15},{},{:.15},{:.12},{:.15},{:.12}",
                data.values[i],
                data.errors[i],
                data.observations[i],
                baseline_moments[i],
                base_z[i],
                best_moments[i],
                best_z[i]
            )?;
        }
    }
    out.flush()?;
    Ok(())
}

fn evaluate_legacy_suite_proxies(
    targets: &[Targets; 2],
    wage_coverage: &[bool],
    sticky_wage_experiment: bool,
    missing_reality_data: bool,
) -> Result<(), Box<dyn Error>> {
    let mut suite = PresetSuite::by_id("reality_anchored").ok_or("missing reality_anchored suite")?;
    if sticky_wage_experiment {
        suite.physics.sticky_wage_raise_adjustment = true;
    }
    let transition_months = usize::try_from(
        suite.physics.startup_credit_wage_transition.map_or(0, |transition| transition.months),
    )?;
    // Keep the existing 240-month burn-in after the suite's startup transition.
    // Align the sample to quarters so the seven moment definitions stay unchanged.
    let burn_in = (transition_months + BURN_IN).next_multiple_of(3);
    let first_tick = burn_in + 1;
    let last_tick = burn_in + SAMPLE;
    let result = simulation::run_configuration(suite.physics, suite.policy, burn_in, Some(wage_coverage))
        .map_err(|failure| format!(
            "reality_anchored failed at tick {}: {} (raw SFC residual {:?})",
            failure.tick, failure.reason, failure.raw_residual
        ))?;

    let dir = Path::new(if missing_reality_data {
        "target/calibration/smm-reality-anchors-v1-missing-data-legacy-proxy"
    } else if sticky_wage_experiment {
        "target/calibration/smm-reality-anchored-v14-sticky-wage"
    } else {
        "target/calibration/smm-reality-anchored-v14"
    });
    fs::create_dir_all(dir)?;
    let path = dir.join("moments.csv");
    let mut out = BufWriter::new(File::create(&path)?);
    writeln!(out, "suite,seed,transition_months,burn_in_months,first_sample_tick,last_sample_tick,sfc_checks,max_abs_sfc_raw,trajectory_fnv1a64,window,moment,target,hac_se,n_obs,model,z,legacy_reference_within_4se,comparison_status")?;
    for (window_index, ((window, _), target)) in DATA_WINDOWS.into_iter().zip(targets).enumerate() {
        let model = &result.moments[window_index];
        let z = target.deviations(model);
        for (index, moment) in MOMENTS.into_iter().enumerate() {
            writeln!(
                out,
                "reality_anchored_v14,{SEED},{transition_months},{burn_in},{first_tick},{last_tick},{last_tick},0,{:016x},{window},{moment},{:.15},{:.15},{},{:.15},{:.12},{},{}",
                result.trajectory_hash,
                target.values[index],
                target.errors[index],
                target.observations[index],
                model[index],
                z[index],
                z[index].abs() <= 4.0,
                COMPARABILITY_STATUS[index],
            )?;
        }
        let within = z.iter().filter(|z| z.abs() <= 4.0).count();
        let comparable_count = COMPARABILITY_STATUS.iter().filter(|status| **status == "comparable").count();
        let comparable_within = COMPARABILITY_STATUS.iter().enumerate()
            .filter(|(_, status)| **status == "comparable")
            .filter(|(index, _)| z[*index].abs() <= 4.0)
            .count();
        let proxy_only = COMPARABILITY_STATUS.len() - comparable_count;
        println!("{window}: legacy_reference_within_4se={within}/{}; comparable_within_4se={comparable_within}/{comparable_count}; proxy_only={proxy_only}; legacy z-scores remain visible and do not determine an overall fit claim", MOMENTS.len());
    }
    out.flush()?;
    println!("reality_anchored_v14 seed={SEED}: transition={transition_months}, burn-in={burn_in}, sample ticks={first_tick}..={last_tick}, exact SFC checks={last_tick}; {}", path.display());
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let wall_start = Instant::now();
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mut missing_reality_data = false;
    let (historical, suite_experiment) = match args.as_slice() {
        [] => (false, None),
        [flag] if flag == "--historical-unmatched-wage" => (true, None),
        [flag, suite] if flag == "--suite" && suite == "reality_anchored" => {
            if Path::new(reality::DATASET).try_exists()? {
                return reality::evaluate(SEED, BURN_IN);
            }
            eprintln!("Reality anchors v1 data is missing ({}); running legacy proxies in a separate output directory. This is not a v1 comparison.", reality::DATASET);
            missing_reality_data = true;
            (false, Some(false))
        }
        [flag, suite, strict]
            if flag == "--suite" && suite == "reality_anchored"
                && strict == "--reality-data-v1" => return reality::evaluate(SEED, BURN_IN),
        [flag, suite, experiment]
            if flag == "--suite" && suite == "reality_anchored"
                && experiment == "--condition-2008-panic" => return reality::evaluate_2008_panic(SEED, BURN_IN),
        [flag, suite, experiment]
            if flag == "--suite" && suite == "reality_flow"
                && experiment == "--condition-nfci" => return reality::evaluate_financial_conditions(SEED, BURN_IN),
        [flag, suite, experiment]
            if flag == "--suite" && suite == "reality_settled"
                && experiment == "--condition-nfci-v2" => return reality::evaluate_financial_conditions_v2(SEED, BURN_IN),
        [flag, suite, experiment]
            if flag == "--suite" && suite == "reality_settled"
                && experiment == "--condition-nfci-v1" => return reality::evaluate_settled_original_conditions(SEED, BURN_IN),
        [flag, suite, experiment]
            if flag == "--suite" && suite == "reality_settled"
                && experiment == "--condition-nfci-v1-labor-paper" => return reality::evaluate_labor_paper_conditions(SEED, BURN_IN),
        [flag, suite, legacy]
            if flag == "--suite" && suite == "reality_anchored"
                && legacy == "--legacy-proxy" => (false, Some(false)),
        [flag, suite, experiment]
            if flag == "--suite" && suite == "reality_anchored"
                && experiment == "--sticky-wage-raise-adjustment" => (false, Some(true)),
        _ => return Err("usage: smm_calibrate [--historical-unmatched-wage | --suite reality_settled [--condition-nfci-v1 | --condition-nfci-v1-labor-paper | --condition-nfci-v2] | --suite reality_flow --condition-nfci | --suite reality_anchored [--reality-data-v1 | --condition-2008-panic | --legacy-proxy | --sticky-wage-raise-adjustment]]".into()),
    };
    let dir = Path::new(if historical { HISTORICAL_OUTPUT } else { OUTPUT });
    let targets = read_targets(Path::new(FROZEN_TARGETS))?;
    let empirical = load()?;
    // The leading model quarters sit before the first empirical sample quarter.
    let mut wage_coverage = vec![false; simulation::MODEL_WINDOWS[0].start];
    wage_coverage.extend(empirical.quarters.iter().map(|quarter| quarter.wage_index.is_some()));
    if let Some(sticky_wage_experiment) = suite_experiment {
        return evaluate_legacy_suite_proxies(&targets, &wage_coverage, sticky_wage_experiment, missing_reality_data);
    }
    fs::create_dir_all(dir)?;
    fs::copy(FROZEN_TARGETS, dir.join("targets.csv"))?;
    let mut csv = BufWriter::new(File::create(dir.join("draws.csv"))?);
    write!(csv, "id,phase,seconds,ticks_completed")?;
    for (name, _, _) in PARAMETERS {
        write!(csv, ",{name}")?;
    }
    write!(
        csv,
        ",status,fit_objective,trajectory_hash,exact_sfc_residual,failure_tick,error"
    )?;
    for name in MOMENTS {
        write!(csv, ",{name}_fit")?;
    }
    for name in MOMENTS {
        write!(csv, ",{name}_holdout")?;
    }
    writeln!(csv)?;
    let mut search = Search {
        draws: Vec::new(),
        csv,
        target: &targets[0],
        wage_coverage: (!historical).then_some(wage_coverage.as_slice()),
    };
    let baseline = search
        .evaluate("baseline", simulation::baseline())?
        .ok_or("baseline simulation failed, see draws.csv")?;
    println!(
        "Baseline: fit loss {:.4}, {:.4} s, hash {:016x}",
        baseline.loss, search.draws[0].seconds, baseline.simulation.trajectory_hash
    );

    let mut best_candidate = None;
    let mut rng = ChaCha8Rng::seed_from_u64(SEARCH_SEED);
    for i in 1..=RANDOM_DRAWS {
        let values = PARAMETERS.map(|(_, low, high)| rng.random_range(low..high));
        consider(
            &mut best_candidate,
            search.evaluate("random", values)?,
            &baseline,
        );
        if i % 25 == 0 {
            let best = best_candidate.as_ref().unwrap_or(&baseline);
            println!(
                "Random search {i}/{RANDOM_DRAWS}: best fit loss {:.4}, elapsed {:.2} s",
                best.loss,
                wall_start.elapsed().as_secs_f64()
            );
        }
    }

    for (round, fraction) in COORDINATE_FRACTIONS.into_iter().enumerate() {
        let phase = ["coordinate_1", "coordinate_2", "coordinate_3"][round];
        for (axis, (_, low, high)) in PARAMETERS.into_iter().enumerate() {
            let center = best_candidate.as_ref().unwrap_or(&baseline).values;
            let delta = fraction * (high - low);
            for value in [
                (center[axis] - delta).max(low),
                (center[axis] + delta).min(high),
            ] {
                if value != center[axis] {
                    let mut candidate = center;
                    candidate[axis] = value;
                    consider(
                        &mut best_candidate,
                        search.evaluate(phase, candidate)?,
                        &baseline,
                    );
                }
            }
        }
    }
    let center = best_candidate.as_ref().unwrap_or(&baseline);
    let center_values = center.values;
    profile(&mut search, center_values, &mut best_candidate, &baseline)?;
    let best = best_candidate.as_ref().unwrap_or(&baseline);
    write_best_csv(&dir.join("best_moments.csv"), &targets, &baseline, best)?;
    let elapsed = wall_start.elapsed().as_secs_f64();
    smm_report::write(
        &dir.join("report.md"),
        &targets,
        &empirical,
        &baseline,
        best,
        &search.draws,
        elapsed,
        historical,
    )?;
    println!(
        "Finished {} evaluations in {:.3} s. Draw #{} fit {:.6} → {:.6} and holdout {:.6} → {:.6}.",
        search.draws.len(),
        elapsed,
        best.id,
        baseline.loss,
        best.loss,
        targets[1].objective(&baseline.simulation.moments[1]),
        targets[1].objective(&best.simulation.moments[1])
    );
    Ok(())
}

fn consider(best: &mut Option<Candidate>, candidate: Option<Candidate>, baseline: &Candidate) {
    let loss = best.as_ref().unwrap_or(baseline).loss;
    if let Some(candidate) = candidate.filter(|x| x.loss < loss) {
        *best = Some(candidate);
    }
}
