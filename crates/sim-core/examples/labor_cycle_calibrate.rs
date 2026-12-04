#[allow(dead_code)]
mod calibration_common;

use calibration_common::reality::{FinancialConditions, location, unemployment_anchors};
use calibration_common::{DATA_WINDOWS, avg};
use rayon::prelude::*;
use sim_core::labor::{FirmJobAdjustment, LaborMarketFlows};
use sim_core::{AblationConfig, ExogenousShock, PresetSuite, SimulationEngine};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

const FIT_SEEDS: [u64; 3] = [1, 2, 42];
const EVALUATION_SEEDS: [u64; 3] = [11, 37, 42];
const WARMUP: usize = 1440;
const JOLTS_FIRST_MONTH: usize = (2000 - 1990) * 12 + 11;
const JOLTS: &str = include_str!(
    "../../../analysis/calibration/reality_anchors/v1/bls_jolts_private_2000-12_2019-12.csv"
);
type RunError = Box<dyn Error + Send + Sync>;

struct Month {
    unemployment: f64,
    gdp: f64,
    investment: f64,
    loans: f64,
    labor: LaborMarketFlows,
}

fn prewarm(suite: &PresetSuite, seed: u64) -> Result<SimulationEngine, RunError> {
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    suite.apply_physics(&mut engine)?;
    for _ in 0..WARMUP {
        suite.step(&mut engine)?;
        assert_eq!(engine.state.ledger.net_financial_assets_raw()?, 0);
    }
    Ok(engine)
}

fn run(
    suite: &PresetSuite,
    seed: u64,
    n: usize,
    financial: Option<&FinancialConditions>,
) -> Result<Vec<Month>, RunError> {
    let mut engine = prewarm(suite, seed)?;
    let mut observations = Vec::with_capacity(n);
    for month in 0..n {
        if let Some(input) = financial {
            engine.trigger_intense_financial_panic(input.intensity(month), 1)?;
        }
        let (report, flow) = engine.step_with_calibration_flows(suite.policy.clone())?;
        assert_eq!(engine.state.ledger.net_financial_assets_raw()?, 0);
        assert!(report.nominal_gdp > 0.0 && report.nominal_gdp.is_finite());
        let labor = report.labor_market_flows.unwrap();
        if let Some(firms) = &labor.firm_employment {
            let jobs_delta = labor.opening_jobs - labor.separations - labor.demand_layoffs
                + labor.matches
                - labor.financing_job_losses
                - labor.closing_paid_jobs;
            let vacancies_delta = firms.opening_vacancies + firms.new_postings
                - labor.matches
                - labor.vacancy_cancellations
                - labor.closing_vacancies;
            assert!(jobs_delta.abs() < 1e-8 && vacancies_delta.abs() < 1e-8);
            assert!(firms.paid_hours <= labor.closing_paid_jobs + 1e-8);
        }
        observations.push(Month {
            unemployment: report.unemployment_rate,
            gdp: report.nominal_gdp,
            investment: flow.gross_fixed_formation_estimate,
            loans: engine.state.ledger.total_loans().to_f64(),
            labor,
        });
    }
    Ok(observations)
}

fn moments(data: &[f64]) -> [(f64, f64); 2] {
    [false, true].map(|dispersion| {
        let estimate = location(data.iter().copied().enumerate().collect(), dispersion).unwrap();
        (estimate.value, estimate.se.unwrap_or(0.0))
    })
}

fn simulated_moments(data: &[Month]) -> [(f64, f64); 2] {
    let quarters: Vec<_> = data
        .chunks_exact(3)
        .map(|q| avg(q.iter().map(|m| m.unemployment)))
        .collect();
    moments(&quarters)
}

fn fit(
    suite: PresetSuite,
    data: &[f64],
    financial: &FinancialConditions,
    output: &Path,
) -> Result<(), RunError> {
    let sample = &data[DATA_WINDOWS[0].1.clone()];
    let target = moments(sample);
    let mut profiles = Vec::new();
    for efficiency in [0.56, 0.72, 0.90, 1.0] {
        for hiring in [2.0, 5.0] {
            for layoff in [0.05, 0.15, 0.25] {
                for recovery in [6, 12, 24] {
                    for separation in [0.010, 0.015, 0.020] {
                        profiles.push((efficiency, hiring, layoff, recovery, separation));
                    }
                }
            }
        }
    }
    let mut fits = profiles
        .into_par_iter()
        .map(|(efficiency, hiring, layoff, recovery, separation)| {
            let mut model = suite.clone();
            let matching = model.physics.labor_market_matching.as_mut().unwrap();
            matching.matching_efficiency = efficiency;
            matching.separation_rate = separation;
            matching.job_adjustment = Some(FirmJobAdjustment {
                hiring_sensitivity: hiring,
                layoff_sensitivity: layoff,
                recovery_months: recovery,
            });
            let fits = FIT_SEEDS
                .map(|seed| {
                    let simulated =
                        simulated_moments(&run(&model, seed, sample.len() * 3, Some(financial))?);
                    let score = simulated
                        .into_iter()
                        .zip(target)
                        .map(|((model, _), (target, se))| ((model - target) / se).powi(2))
                        .sum::<f64>();
                    Ok::<_, RunError>((simulated[0].0, simulated[1].0, score))
                })
                .into_iter()
                .collect::<Result<Vec<_>, RunError>>()?;
            let loss = avg(fits.iter().map(|(_, _, score)| *score));
            Ok((
                loss,
                (efficiency, hiring, layoff, recovery, separation),
                fits,
            ))
        })
        .collect::<Result<Vec<_>, RunError>>()?;
    fits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut csv = BufWriter::new(File::create(output.join("fit.csv"))?);
    writeln!(
        csv,
        "mean_seed_loss,matching_efficiency,hiring_sensitivity,layoff_sensitivity,recovery_months,separation_rate,seed,unemployment_mean,unemployment_sd,seed_loss"
    )?;
    for (loss, (efficiency, hiring, layoff, recovery, separation), fits) in &fits {
        for (seed, (mean, sd, score)) in FIT_SEEDS.into_iter().zip(fits) {
            writeln!(
                csv,
                "{loss:.9},{efficiency},{hiring},{layoff},{recovery},{separation},{seed},{mean:.9},{sd:.9},{score:.9}"
            )?;
        }
    }
    println!(
        "1990–2009 targets {:.6?}; best (loss, settings, seeds) {:?}",
        target, fits[0]
    );
    Ok(())
}

fn evaluate(
    candidate: PresetSuite,
    data: &[f64],
    input: &FinancialConditions,
    output: &Path,
) -> Result<(), RunError> {
    let baseline = PresetSuite::by_id("reality_settled").unwrap();
    let mut sector_jobs = candidate.clone();
    sector_jobs.physics.labor_market_matching = baseline.physics.labor_market_matching;
    serde_json::to_writer_pretty(
        File::create(output.join("candidate_config.json"))?,
        &serde_json::json!({"suite": candidate.id, "physics": candidate.physics, "policy": candidate.policy}),
    )?;
    let mut moments_csv = BufWriter::new(File::create(output.join("moments.csv"))?);
    let mut flows_csv = BufWriter::new(File::create(output.join("employment_monthly.csv"))?);
    let mut firms_csv = BufWriter::new(File::create(output.join("employers_monthly.csv"))?);
    let jolts: Vec<_> = JOLTS.lines().skip(1).collect();
    writeln!(
        moments_csv,
        "profile,seed,window,measure,model,target,hac_se,model_minus_target_in_se"
    )?;
    writeln!(
        flows_csv,
        "profile,seed,month,unemployment,opening_jobs,closing_jobs,paid_hours,searchers,matches,separations,layoffs,financing_losses,vacancies,closing_vacancies,cancellations,new_postings,unposted_jobs,rerouted_order_hours,jolts_private_openings_pct,jolts_private_hires_pct,jolts_private_layoffs_pct"
    )?;
    writeln!(
        firms_csv,
        "profile,seed,month,employer,opening_jobs,closing_jobs,paid_hours,hires,layoffs_before_payroll,financing_losses,new_postings,exits,entries"
    )?;
    for (name, suite, financial) in [
        ("settled", &baseline, Some(input)),
        ("candidate_sector_jobs", &sector_jobs, Some(input)),
        ("candidate", &candidate, Some(input)),
        ("candidate_autonomous", &candidate, None),
    ] {
        for seed in EVALUATION_SEEDS {
            let months = run(suite, seed, data.len() * 3, financial)?;
            for (window, range) in DATA_WINDOWS {
                let sample = &months[range.start * 3..range.end * 3];
                let model = simulated_moments(sample);
                let target = moments(&data[range]);
                for (i, measure) in ["unemployment_mean", "unemployment_sd"]
                    .into_iter()
                    .enumerate()
                {
                    let (actual, se) = target[i];
                    let (model, _) = model[i];
                    let z = (model - actual) / se;
                    writeln!(
                        moments_csv,
                        "{name},{seed},{window},{measure},{model:.9},{actual:.9},{se:.9},{z:.6}"
                    )?;
                }
                let investment = avg(sample.chunks_exact(3).map(|q| {
                    q.iter().map(|m| m.investment).sum::<f64>()
                        / q.iter().map(|m| m.gdp).sum::<f64>()
                }));
                let loans = avg(sample
                    .chunks_exact(3)
                    .map(|q| q[2].loans / (4.0 * q.iter().map(|m| m.gdp).sum::<f64>())));
                let fills = sample.iter().map(|m| m.labor.matches).sum::<f64>()
                    / sample.iter().map(|m| m.labor.vacancies).sum::<f64>();
                for (measure, value) in [
                    ("investment_gdp", investment),
                    ("bank_loans_gdp", loans),
                    ("vacancy_fill_share", fills),
                ] {
                    writeln!(
                        moments_csv,
                        "{name},{seed},{window},{measure},{value:.9},,,"
                    )?;
                }
            }
            for (i, month) in months.iter().enumerate() {
                let date = format!("{}-{:02}", 1990 + i / 12, i % 12 + 1);
                let j = i
                    .checked_sub(JOLTS_FIRST_MONTH)
                    .map_or(",,", |k| jolts[k].split_once(',').unwrap().1);
                let l = &month.labor;
                let num = |value: f64| format!("{value:.8}");
                let (hours, postings, rerouted) = l.firm_employment.as_ref().map_or(
                    (num(l.closing_paid_jobs), String::new(), String::new()),
                    |f| {
                        (
                            num(f.paid_hours),
                            num(f.new_postings),
                            num(f.rerouted_order_hours),
                        )
                    },
                );
                writeln!(
                    flows_csv,
                    "{name},{seed},{date},{:.9},{:.8},{:.8},{hours},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{postings},{:.8},{rerouted},{j}",
                    month.unemployment,
                    l.opening_jobs,
                    l.closing_paid_jobs,
                    l.searchers,
                    l.matches,
                    l.separations,
                    l.demand_layoffs,
                    l.financing_job_losses,
                    l.vacancies,
                    l.closing_vacancies,
                    l.vacancy_cancellations,
                    l.unposted_jobs
                )?;
                if let Some(firms) = &l.firm_employment {
                    for (class, f) in ["thin", "typical", "liquid"]
                        .into_iter()
                        .zip(firms.employers)
                    {
                        writeln!(
                            firms_csv,
                            "{name},{seed},{date},{class},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{},{}",
                            f.opening_jobs,
                            f.jobs,
                            f.hours,
                            f.hires,
                            f.layoffs,
                            f.financing_losses,
                            f.new_postings,
                            f.exits,
                            f.entries
                        )?;
                    }
                }
            }
        }
    }
    println!(
        "Wrote four profiles across three fixed seeds to {}",
        output.display()
    );
    Ok(())
}

fn demand_recovery(suite: &PresetSuite, output: &Path) -> Result<(), RunError> {
    let mut csv = BufWriter::new(File::create(output.join("demand_recovery.csv"))?);
    writeln!(
        csv,
        "seed,branch,month,unemployment,real_gdp,orders_units,inventory_units,upstream_readiness,posted_vacancies,unposted_jobs,cancellations,searchers,hires,laid_off,financing_losses,rerouted_order_hours,employer,opening_jobs,closing_jobs,paid_hours,employer_hires,employer_layoffs,employer_exits,employer_entries"
    )?;
    for seed in EVALUATION_SEEDS {
        let opening = prewarm(suite, seed)?;
        for branch in ["control", "demand_recession"] {
            let mut engine = opening.fork();
            if branch == "demand_recession" {
                // A finite demand shock lowers export orders and household purchases.
                engine.trigger_shock(ExogenousShock::GlobalRecession, 6);
            }
            for month in 1..=48 {
                let report = suite.step(&mut engine)?;
                assert_eq!(engine.state.ledger.net_financial_assets_raw()?, 0);
                let l = report.labor_market_flows.unwrap();
                let firms = l.firm_employment.unwrap();
                let orders = engine.state.demand.iter().sum::<f64>();
                let inventory = engine.state.inventories.iter().sum::<f64>();
                for (class, f) in ["thin", "typical", "liquid"]
                    .into_iter()
                    .zip(firms.employers)
                {
                    writeln!(
                        csv,
                        "{seed},{branch},{month},{:.9},{:.8},{orders:.8},{inventory:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{class},{:.8},{:.8},{:.8},{:.8},{:.8},{},{}",
                        report.unemployment_rate,
                        report.real_gdp,
                        report.supply_chain_bottleneck,
                        l.vacancies,
                        l.unposted_jobs,
                        l.vacancy_cancellations,
                        l.searchers,
                        l.matches,
                        l.demand_layoffs,
                        l.financing_job_losses,
                        firms.rerouted_order_hours,
                        f.opening_jobs,
                        f.jobs,
                        f.hours,
                        f.hires,
                        f.layoffs,
                        f.exits,
                        f.entries
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), RunError> {
    let mut args = std::env::args().skip(1);
    let mode = args
        .next()
        .ok_or("usage: labor_cycle_calibrate [fit|evaluate|demand-recovery] [output-directory]")?;
    let output = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "target/calibration/labor-cycle".to_owned()),
    );
    fs::create_dir_all(&output)?;
    let suite = PresetSuite::by_id("reality_policy_candidate").unwrap();
    if mode == "demand-recovery" {
        return demand_recovery(&suite, &output);
    }
    let data = unemployment_anchors().map_err(|e| e.to_string())?;
    let financial = FinancialConditions::load(80).map_err(|e| e.to_string())?;
    match mode.as_str() {
        "fit" => fit(suite, &data, &financial, &output),
        "evaluate" => evaluate(suite, &data, &financial, &output),
        _ => Err("expected fit, evaluate or demand-recovery".into()),
    }
}
