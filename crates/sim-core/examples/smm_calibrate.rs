#[allow(dead_code)]
mod calibration_common;
#[path = "calibration_common/simulation.rs"]
mod simulation;
#[path = "calibration_common/smm_report.rs"]
mod smm_report;

use calibration_common::data::{Targets, load, read_targets};
use calibration_common::{DATA_WINDOWS, MOMENTS, MomentVector, OUTPUT};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use simulation::{BURN_IN, PARAMETERS, SAMPLE, ParameterVector, Simulation};
use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Instant;

const SEARCH_SEED: u64 = 42;
const RANDOM_DRAWS: usize = 200;
const COORDINATE_FRACTIONS: [f64; 3] = [0.10, 0.05, 0.025];
const PROFILE_FRACTION: f64 = 0.01;

#[derive(Clone)]
struct Candidate {
    id: usize,
    phase: &'static str,
    values: ParameterVector,
    simulation: Simulation,
    loss: f64,
}

struct Draw {
    phase: &'static str,
    values: ParameterVector,
    ticks_completed: usize,
    fit_loss: Option<f64>,
    seconds: f64,
}

struct Search<'a> {
    draws: Vec<Draw>,
    csv: BufWriter<File>,
    target: &'a Targets,
}

impl Search<'_> {
    fn evaluate(
        &mut self,
        phase: &'static str,
        values: ParameterVector,
    ) -> Result<Option<Candidate>, Box<dyn Error>> {
        let id = self.draws.len() + 1;
        let start = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| simulation::run(values)))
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
            values,
            ticks_completed,
            fit_loss,
            seconds,
        });
        Ok(candidate)
    }
}

struct Profile {
    lower: Option<(f64, f64)>,
    upper: Option<(f64, f64)>,
    deviations_per_range: Option<MomentVector>,
}

fn profile(
    search: &mut Search<'_>,
    center_values: ParameterVector,
    center_moments: MomentVector,
    best_candidate: &mut Option<Candidate>,
    baseline: &Candidate,
) -> Result<Vec<Profile>, Box<dyn Error>> {
    let mut output = Vec::with_capacity(PARAMETERS.len());
    for (axis, (_, lower, upper)) in PARAMETERS.into_iter().enumerate() {
        let delta = (upper - lower) * PROFILE_FRACTION;
        let center = center_values[axis];
        let mut endpoint = center_values;
        endpoint[axis] = (center - delta).max(lower);
        let low = if endpoint[axis] < center {
            search.evaluate("profile_minus", endpoint)?
        } else {
            None
        };
        endpoint[axis] = (center + delta).min(upper);
        let high = if endpoint[axis] > center {
            search.evaluate("profile_plus", endpoint)?
        } else {
            None
        };
        let left_values = low.as_ref().map_or(center_values, |x| x.values);
        let right_values = high.as_ref().map_or(center_values, |x| x.values);
        let left_moments = low.as_ref().map_or(center_moments, |x| x.simulation.moments[0]);
        let right_moments = high.as_ref().map_or(center_moments, |x| x.simulation.moments[0]);
        let dx = (right_values[axis] - left_values[axis]) / (upper - lower);
        let deviations_per_range = (dx > 0.0).then(|| {
            std::array::from_fn(|i| {
                (right_moments[i] - left_moments[i])
                    / (dx * search.target.errors[i])
            })
        });
        consider(best_candidate, low.clone(), baseline);
        consider(best_candidate, high.clone(), baseline);
        output.push(Profile {
            lower: low.map(|x| (x.values[axis], x.loss)),
            upper: high.map(|x| (x.values[axis], x.loss)),
            deviations_per_range,
        });
    }
    Ok(output)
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

fn main() -> Result<(), Box<dyn Error>> {
    let wall_start = Instant::now();
    let dir = Path::new(OUTPUT);
    let targets = read_targets(&dir.join("targets.csv"))?;
    let empirical = load()?;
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
    let center_moments = center.simulation.moments[0];
    let profiles = profile(&mut search, center_values, center_moments, &mut best_candidate, &baseline)?;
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
        &profiles,
        &smm_report::summarize(&baseline, best),
        elapsed,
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
