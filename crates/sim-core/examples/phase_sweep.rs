use sim_core::{
    AblationConfig, PhysicsPreset, PolicyPrimitives, SimulationEngine,
};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::fmt::Write as FmtWrite;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

const TICKS: usize = 2_000;
const DETREND_WINDOW: usize = 121;
const PERIOD_MIN: usize = 12;
const PERIOD_MAX: usize = 120;
const PILOT_SPEEDS: [f64; 5] = [0.06, 0.18, 0.30, 0.42, 0.54];
const PILOT_UTIL: [f64; 5] = [0.00, 0.03, 0.06, 0.09, 0.12];
const REFINED_SPEEDS: [f64; 9] = [0.06, 0.12, 0.18, 0.24, 0.30, 0.36, 0.42, 0.48, 0.54];
const REFINED_UTIL: [f64; 9] = [0.00, 0.015, 0.03, 0.045, 0.06, 0.075, 0.09, 0.105, 0.12];
const REFINED2_SPEEDS: [f64; 3] = [0.06, 0.18, 0.54];
const REFINED2_UTIL: [f64; 6] = [0.075, 0.078, 0.081, 0.084, 0.087, 0.090];

const HEADER: &str = concat!(
    "i,j,investment_adjustment_speed,investment_utilization_sensitivity,ticks,",
    "sfc_verified_ticks,sfc_residual_raw_last,trajectory_hash,real_gdp_first,real_gdp_last,",
    "real_gdp_cumulative_growth_pct,real_gdp_monthly_compound_growth_pct,real_gdp_mean,",
    "real_gdp_sd,max_running_peak_drawdown_pct,detrend_window_ticks,cycle_period_band_min_ticks,",
    "cycle_period_band_max_ticks,dominant_cycle_period_ticks,dominant_cycle_frequency_per_tick,",
    "detrended_cycle_peak_to_trough,dominant_cycle_amplitude_over_detrended_sd,",
    "gross_investment_rate_mean_pct_monthly,capacity_utilization_mean_pct,",
    "private_debt_to_gdp_annual_mean_pct,bank_car_mean_pct,melt_mean_currency_per_labor_unit,",
    "unemployment_rate_mean_pct,marxian_wage_share_mean_pct,marxian_employment_rate_mean_pct"
);
const REFINED2_HEADER_SUFFIX: &str = concat!(
    ",capacity_utilization_last_pct,unemployment_rate_last_pct,",
    "marxian_employment_rate_last_pct,gross_investment_rate_last_pct_monthly"
);

#[derive(Clone, Debug)]
struct Row {
    i: usize,
    j: usize,
    speed: f64,
    util_sensitivity: f64,
    csv: String,
    trajectory_hash: u64,
}

#[derive(Clone, Copy, Default)]
struct Sums {
    gross_investment_rate: f64,
    capacity_utilization: f64,
    private_debt: f64,
    car: f64,
    melt: f64,
    unemployment: f64,
    wage_share: f64,
    employment_rate: f64,
}

fn main() -> Result<(), Box<dyn Error>> {
    let stage = std::env::args().nth(1).unwrap_or_else(|| "pilot".into());
    if stage == "chronology" { return run_chronology(); }
    if stage == "discriminate_scan" { return run_discriminate_scan(); }
    if stage == "discriminate_directional" { return run_discriminate_directional(); }
    if stage == "longrun_first" { return run_longrun_first(); }
    if stage == "longrun_four" { return run_longrun_four(); }
    if stage == "longrun_repair" { return run_longrun_repair(); }
    if stage == "seeds16" { return run_seeds16(); }
    if stage == "longrun_v3" { return run_longrun_v3(); }
    if stage == "longrun_v3_tail" { return run_longrun_v3_tail(); }
    if stage != "pilot" && stage != "refined" && stage != "refined2" {
        return Err("usage: cargo run -p sim-core --example phase_sweep -- [pilot|refined|refined2]".into());
    }
    let output_dir = PathBuf::from("analysis/phase_sweep");
    fs::create_dir_all(&output_dir)?;
    let (speeds, utils, csv_name) = match stage.as_str() {
        "pilot" => (&PILOT_SPEEDS[..], &PILOT_UTIL[..], "pilot.csv"),
        "refined" => (&REFINED_SPEEDS[..], &REFINED_UTIL[..], "refined.csv"),
        _ => (&REFINED2_SPEEDS[..], &REFINED2_UTIL[..], "refined2.csv"),
    };

    let overlap_rows = match stage.as_str() {
        "refined" => Some(read_rows(&output_dir.join("pilot.csv"))?),
        "refined2" => Some(read_rows(&output_dir.join("refined.csv"))?),
        _ => None,
    };

    let csv_path = output_dir.join(csv_name);
    let audit_path = if stage == "refined2" { output_dir.join("refined2_tick_audit.csv") }
        else { output_dir.join("tick_audit.csv") };
    let csv_file = File::create(&csv_path)?;
    let mut csv_writer = BufWriter::new(csv_file);
    if stage == "refined2" {
        writeln!(csv_writer, "{HEADER}{REFINED2_HEADER_SUFFIX}")?;
    } else {
        writeln!(csv_writer, "{HEADER}")?;
    }
    let audit_header_needed = stage != "refined" || !audit_path.exists();
    let audit_file = OpenOptions::new().create(true).append(stage == "refined").write(true)
        .truncate(stage != "refined").open(&audit_path)?;
    let mut audit_writer = BufWriter::new(audit_file);
    if audit_header_needed {
        writeln!(audit_writer, "stage,i,j,investment_adjustment_speed,investment_utilization_sensitivity,tick,net_financial_assets_raw")?;
    }

    let mut rows = BTreeMap::new();
    let mut cumulative_ticks = 0usize;
    for (i, speed) in speeds.iter().copied().enumerate() {
        for (j, util_sensitivity) in utils.iter().copied().enumerate() {
            let row = run_cell(
                &stage,
                i,
                j,
                speed,
                util_sensitivity,
                &mut audit_writer,
                &output_dir,
                stage == "refined2",
            )?;
            cumulative_ticks += TICKS;
            println!("{stage} cell ({i},{j}) adjust={speed:.3} util_sens={util_sensitivity:.3}: ticks={TICKS} sfc=0 hash={:016x} gdp_growth={}",
                row.trajectory_hash, row.csv.split(',').nth(10).unwrap_or(""));

            if let Some(reference) = &overlap_rows {
                let previous = if stage == "refined" && i % 2 == 0 && j % 2 == 0 {
                    reference.get(&(i / 2, j / 2))
                } else if stage == "refined2" {
                    let params = (format!("{speed:.6}"), format!("{util_sensitivity:.6}"));
                    reference.values().find(|old| (format!("{:.6}", old.speed), format!("{:.6}", old.util_sensitivity)) == params)
                } else { None };
                if let Some(old) = previous {
                    let old_csv = old.csv.split(',').skip(2).collect::<Vec<_>>().join(",");
                    let new_csv = row.csv.split(',').skip(2).take(HEADER.split(',').count() - 2).collect::<Vec<_>>().join(",");
                    if old.trajectory_hash != row.trajectory_hash || old_csv != new_csv {
                        return Err(fail(&output_dir, format!("cross-grid overlap mismatch cell ({i},{j}) params=({speed:.6},{util_sensitivity:.6}); old hash={:016x}; new hash={:016x}; old_metrics={}; new_metrics={}", old.trajectory_hash, row.trajectory_hash, old_csv, new_csv)));
                    }
                    println!("{stage} overlap exact: speed={speed:.3} util={util_sensitivity:.3} hash={:016x}", row.trajectory_hash);
                }
            }
            writeln!(csv_writer, "{}", row.csv)?;
            csv_writer.flush()?;
            rows.insert((i, j), row);
            audit_writer.flush()?;
        }
    }

    if stage == "pilot" {
        let baseline = rows.get(&(1, 1)).expect("pilot grid contains preset baseline");
        let repeat = run_cell(
            "pilot_repeat",
            1,
            1,
            0.18,
            0.03,
            &mut audit_writer,
            &output_dir,
            false,
        )?;
        cumulative_ticks += TICKS;
        if baseline.trajectory_hash != repeat.trajectory_hash || baseline.csv != repeat.csv {
            return Err(fail(&output_dir, "deterministic KeynesianSfc baseline reproduction mismatch".into()));
        }
        let grid_ticks = rows.len() * TICKS;
        let total_audited_ticks = cumulative_ticks;
        println!("pilot baseline reproduced exactly: hash={:016x}; grid_ticks={grid_ticks}; independent_repeat_ticks={TICKS}; total_audited_ticks={total_audited_ticks}", baseline.trajectory_hash);
        write_summary(&output_dir.join("README.md"), &rows, "Pilot 5x5", grid_ticks, total_audited_ticks)?;
    } else if stage == "refined" {
        let overlapping = rows.keys().filter(|(i, j)| i % 2 == 0 && j % 2 == 0).count();
        println!("refined overlap cells reproduced exactly: {overlapping}; refined grid ticks={cumulative_ticks}");
        write_summary(&output_dir.join("README.md"), &rows, "Refined 9x9", cumulative_ticks, cumulative_ticks)?;
    } else {
        println!("refined2 boundary overlaps reproduced exactly: 6; refined2 grid ticks={cumulative_ticks}; existing pilot/refined outputs left untouched");
    }
    Ok(())
}

fn run_chronology() -> Result<(), Box<dyn Error>> {
    let output_dir = PathBuf::from("analysis/phase_sweep");
    fs::create_dir_all(&output_dir)?;
    let mut out = BufWriter::new(File::create(output_dir.join("refined2_chronology.csv"))?);
    writeln!(out, "util_sensitivity,tick,real_gdp,unemployment,employment,capacity_utilization,gross_investment_rate,capital_stock,loans,bank_car,nominal_wage")?;
    for util in [0.075, 0.078] {
            let mut engine = SimulationEngine::new(42, AblationConfig::default());
            let mut physics = PhysicsPreset::KeynesianSfc.physics();
            physics.investment_adjustment_speed = 0.18;
            physics.investment_utilization_sensitivity = util;
            physics.validate_physics()?;
            engine.set_world_physics(physics)?;
            for tick in 1..=TICKS {
                let report = engine.step(PolicyPrimitives::default())?;
                let residual = engine.state.ledger.net_financial_assets_raw()?;
                assert_eq!(residual, 0_i128, "chronology SFC failure util={util} tick={tick} residual={residual}");
                let capital: f64 = engine.state.ledger.firm_capital_stock.iter().sum();
                let loans = engine.state.ledger.total_loans().to_f64();
                writeln!(out, "{util},{tick},{},{},{},{},{},{},{},{},{}", report.real_gdp,report.unemployment_rate,report.marxian.employment_rate,
                    report.capacity_utilization,report.gross_investment_rate,capital,loans,report.bank_car,report.nominal_wage)?;
            }
            out.flush()?;
            println!("chronology done speed=0.18 util={util}");
    }
    Ok(())
}

fn run_longrun_first() -> Result<(), Box<dyn Error>> {
    let dir=PathBuf::from("analysis/phase_sweep/discriminate2"); fs::create_dir_all(&dir)?;
    let summary=dir.join("longrun_summary.csv");
    if !summary.exists(){let mut w=BufWriter::new(File::create(&summary)?);writeln!(w,"util_sensitivity,speed,seed,ticks,initial_gdp_tick,initial_gdp,first_below_half_tick,gdp_final,unemployment_final_pct,utilization_final_pct,max_running_peak_drawdown_pct,trajectory_hash,sfc_verified_ticks,sfc_residual_raw_last,simulation_wall_seconds")?;}
    run_longrun_cell(0.0700,42,20_000,&dir,&summary)
}

fn run_longrun_four() -> Result<(), Box<dyn Error>> {
    let dir=PathBuf::from("analysis/phase_sweep/discriminate2");fs::create_dir_all(&dir)?;
    let summary=dir.join("longrun_summary.csv");
    for util in [0.0750,0.0765,0.0770] { run_longrun_cell(util,42,20_000,&dir,&summary)?; }
    Ok(())
}

fn run_longrun_repair() -> Result<(),Box<dyn Error>>{
    let dir=PathBuf::from("analysis/phase_sweep/discriminate2");fs::create_dir_all(&dir)?;
    let summary=dir.join("longrun_repair_summary.csv");
    {let mut w=BufWriter::new(File::create(&summary)?);writeln!(w,"util_sensitivity,speed,seed,ticks,initial_gdp_tick,initial_gdp,first_below_half_tick,gdp_final,unemployment_final_pct,utilization_final_pct,max_running_peak_drawdown_pct,trajectory_hash,sfc_verified_ticks,sfc_residual_raw_last,simulation_wall_seconds")?;}
    for util in [0.0765,0.0770]{run_longrun_cell(util,42,20_000,&dir,&summary)?;}
    Ok(())
}

fn run_longrun_v3_tail() -> Result<(),Box<dyn Error>>{
    let dir=PathBuf::from("analysis/phase_sweep/v3");fs::create_dir_all(&dir)?;
    let summary=dir.join("longrun_v3_tail_summary.csv");
    {let mut w=BufWriter::new(File::create(&summary)?);writeln!(w,"util_sensitivity,speed,seed,ticks,initial_gdp_tick,initial_gdp,first_below_half_tick,gdp_final,unemployment_final_pct,utilization_final_pct,max_running_peak_drawdown_pct,trajectory_hash,sfc_verified_ticks,sfc_residual_raw_last,simulation_wall_seconds")?;}
    for util in [0.0770]{run_longrun_cell(util,42,60_000,&dir,&summary)?;}
    Ok(())
}

fn run_longrun_v3() -> Result<(),Box<dyn Error>>{
    let dir=PathBuf::from("analysis/phase_sweep/v3");fs::create_dir_all(&dir)?;
    let summary=dir.join("longrun_v3_summary.csv");
    {let mut w=BufWriter::new(File::create(&summary)?);writeln!(w,"util_sensitivity,speed,seed,ticks,initial_gdp_tick,initial_gdp,first_below_half_tick,gdp_final,unemployment_final_pct,utilization_final_pct,max_running_peak_drawdown_pct,trajectory_hash,sfc_verified_ticks,sfc_residual_raw_last,simulation_wall_seconds")?;}
    for util in [0.0700,0.0750,0.0765,0.0770]{run_longrun_cell(util,42,20_000,&dir,&summary)?;}
    Ok(())
}

fn run_seeds16() -> Result<(),Box<dyn Error>>{
    let dir=PathBuf::from("analysis/phase_sweep/discriminate2");fs::create_dir_all(&dir)?;
    let summary=dir.join("seeds16_summary.csv");
    {let mut w=BufWriter::new(File::create(&summary)?);writeln!(w,"util_sensitivity,speed,seed,ticks,initial_gdp_tick,initial_gdp,first_below_half_tick,gdp_final,unemployment_final_pct,utilization_final_pct,max_running_peak_drawdown_pct,trajectory_hash,sfc_verified_ticks,sfc_residual_raw_last,simulation_wall_seconds")?;}
    for util in [0.0765,0.0770]{for seed in [42,1,2,3,5,8,13,21]{run_longrun_cell(util,seed,2000,&dir,&summary)?;}}
    Ok(())
}

fn run_longrun_cell(util:f64,seed:u64,ticks:usize,dir:&Path,summary_path:&Path)->Result<(),Box<dyn Error>>{
    let tag=format!("alpha_{util:.4}_seed_{seed}_ticks_{ticks}");
    let mut engine=SimulationEngine::new(seed,AblationConfig::default());
    let mut physics=PhysicsPreset::KeynesianSfc.physics();physics.investment_adjustment_speed=0.18;physics.investment_utilization_sensitivity=util;
    physics.validate_physics()?;engine.set_world_physics(physics)?;
    let mut gdp_out=BufWriter::new(File::create(dir.join(format!("{tag}_gdp10.csv")))?);
    writeln!(gdp_out,"util_sensitivity,seed,tick,real_gdp")?;
    let mut gdp=Vec::with_capacity(ticks);let mut hash=0xcbf29ce484222325_u64;
    let(mut initial,mut first_half,mut peak,mut drawdown)=(f64::NAN,None,0.0_f64,0.0_f64);
    let(mut unemp,mut util_end,mut residual)=(f64::NAN,f64::NAN,0_i128);
    let start=std::time::Instant::now();
    println!("longrun start alpha={util:.4} seed={seed} horizon={ticks}");
    for tick in 1..=ticks {
        let result=catch_unwind(AssertUnwindSafe(||engine.step(PolicyPrimitives::default())));
        let report=match result {
            Ok(Ok(r))=>r,
            Ok(Err(e))=>{let raw=engine.state.ledger.net_financial_assets_raw().map(|x|x.to_string()).unwrap_or_else(|x|format!("unavailable:{x}"));return Err(fail(dir,format!("longrun engine error alpha={util:.4} seed={seed} tick={tick} residual_raw={raw} error={e}")));}
            Err(p)=>{let raw=engine.state.ledger.net_financial_assets_raw().map(|x|x.to_string()).unwrap_or_else(|x|format!("unavailable:{x}"));return Err(fail(dir,format!("longrun panic alpha={util:.4} seed={seed} tick={tick} residual_raw={raw} panic={}",panic_message(p))));}
        };
        residual=engine.state.ledger.net_financial_assets_raw()?;
        if residual!=0{return Err(fail(dir,format!("longrun exact SFC violation alpha={util:.4} seed={seed} tick={tick} residual_raw={residual}")));}
        engine.state.ledger.assert_exact_conservation().map_err(|e|fail(dir,format!("longrun exact ledger assertion alpha={util:.4} seed={seed} tick={tick} residual_raw={residual} assertion={e}")))?;
        if !report.real_gdp.is_finite()||!report.unemployment_rate.is_finite()||!report.capacity_utilization.is_finite(){return Err(fail(dir,format!("longrun nonfinite state alpha={util:.4} seed={seed} tick={tick} residual_raw={residual}")));}
        if tick==1{initial=report.real_gdp;}
        if first_half.is_none()&&report.real_gdp<0.5*initial{first_half=Some(tick);}
        peak=peak.max(report.real_gdp);if peak>0.0{drawdown=drawdown.max((peak-report.real_gdp)/peak);}
        if tick==1||tick%10==0{writeln!(gdp_out,"{util:.4},{seed},{tick},{:.12}",report.real_gdp)?;}
        gdp.push(report.real_gdp);unemp=report.unemployment_rate;util_end=report.capacity_utilization;
        hash=hash_tick(hash,tick as u64,&[report.real_gdp,report.unemployment_rate,report.capacity_utilization,report.gross_investment_rate,report.finance.mean_tobin_q,report.finance.mean_efp],residual);
        if tick%10_000==0{println!("longrun progress alpha={util:.4} seed={seed} tick={tick}/{ticks} residual=0");}
    }
    gdp_out.flush()?;
    let peak_path=dir.join(format!("{tag}_local_peaks.csv"));let mut pw=BufWriter::new(File::create(peak_path)?);
    writeln!(pw,"util_sensitivity,seed,peak_index,tick,gdp,criterion,plateau_rule")?;
    let mut i=1usize;let mut peak_index=0;
    while i+1<gdp.len(){let mut j=i;while j+1<gdp.len()&&gdp[j+1]==gdp[i]{j+=1;}if gdp[i]>gdp[i-1]&&gdp[j]>gdp[j+1]{peak_index+=1;let mid=(i+j)/2;writeln!(pw,"{util:.4},{seed},{peak_index},{},{:.12},strict_local_max,one_peak_at_plateau_midpoint",mid+1,gdp[i])?;}i=j+1;}
    pw.flush()?;
    let elapsed=start.elapsed().as_secs_f64();
    let mut sw=OpenOptions::new().create(true).append(true).open(summary_path)?;
    writeln!(sw,"{util:.4},.18,{seed},{ticks},1,{initial:.12},{},{:.12},{:.12},{:.12},{:.12},{hash:016x},{ticks},{residual},{elapsed:.6}",first_half.map(|x|x.to_string()).unwrap_or_else(||"NA".into()),gdp[ticks-1],unemp*100.0,util_end*100.0,drawdown*100.0)?;
    println!("longrun done alpha={util:.4} seed={seed} ticks={ticks} tc={} final_gdp={:.6} peaks={} seconds={elapsed:.3} hash={hash:016x}",first_half.map(|x|x.to_string()).unwrap_or_else(||"NA".into()),gdp[ticks-1],peak_index);
    Ok(())
}

fn run_discriminate_scan() -> Result<(), Box<dyn Error>> {
    let out_dir = PathBuf::from("analysis/phase_sweep/discriminate");
    fs::create_dir_all(&out_dir)?;
    let mut out = BufWriter::new(File::create(out_dir.join("discriminate_scan.csv"))?);
    writeln!(out, "util_sensitivity,adjustment_speed,seed,initial_gdp_tick,initial_gdp,real_gdp_t100,real_gdp_t300,real_gdp_t600,real_gdp_t1200,real_gdp_t2000,first_tick_gdp_below_half_initial,first_tick_strict_condition,maximum_running_peak_drawdown_pct,unemployment_rate_t2000,capacity_utilization_t2000,trajectory_hash,sfc_verified_ticks,sfc_residual_raw_last")?;
    for util in [0.0750, 0.0755, 0.0760, 0.0765, 0.0770, 0.0775, 0.0780] {
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        let mut physics = PhysicsPreset::KeynesianSfc.physics();
        physics.investment_adjustment_speed = 0.18;
        physics.investment_utilization_sensitivity = util;
        physics.validate_physics()?;
        engine.set_world_physics(physics)?;
        let mut snapshots = [f64::NAN; 5];
        let mut initial_gdp = f64::NAN;
        let mut first_half = None;
        let mut peak = 0.0_f64;
        let mut max_drawdown = 0.0_f64;
        let mut unemployment = f64::NAN;
        let mut utilization = f64::NAN;
        let mut hash = 0xcbf29ce484222325_u64;
        let mut last_residual = 0_i128;
        for tick in 1..=TICKS {
            let report = match catch_unwind(AssertUnwindSafe(|| engine.step(PolicyPrimitives::default()))) {
                Ok(Ok(report)) => report,
                Ok(Err(err)) => {
                    let raw = engine.state.ledger.net_financial_assets_raw().map(|x| x.to_string()).unwrap_or_else(|e| format!("unavailable:{e}"));
                    return Err(fail(&out_dir, format!("scan engine error util={util} tick={tick} residual_raw={raw} message={err}")));
                }
                Err(payload) => {
                    let raw = engine.state.ledger.net_financial_assets_raw().map(|x| x.to_string()).unwrap_or_else(|e| format!("unavailable:{e}"));
                    return Err(fail(&out_dir, format!("scan panic util={util} tick={tick} residual_raw={raw} panic={}", panic_message(payload))));
                }
            };
            let residual = engine.state.ledger.net_financial_assets_raw()?;
            if residual != 0 { return Err(fail(&out_dir, format!("scan exact SFC violation util={util} tick={tick} residual_raw={residual}"))); }
            engine.state.ledger.assert_exact_conservation().map_err(|e| fail(&out_dir, format!("scan ledger assertion util={util} tick={tick} residual_raw={residual} assertion={e}")))?;
            if !report.real_gdp.is_finite() || !report.unemployment_rate.is_finite() || !report.capacity_utilization.is_finite() {
                return Err(fail(&out_dir, format!("scan non-finite util={util} tick={tick}")));
            }
            if tick == 1 { initial_gdp = report.real_gdp; }
            if first_half.is_none() && report.real_gdp < 0.5 * initial_gdp { first_half = Some(tick); }
            peak = peak.max(report.real_gdp);
            if peak > 0.0 { max_drawdown = max_drawdown.max((peak - report.real_gdp) / peak); }
            for (ix, target) in [100,300,600,1200,2000].iter().enumerate() { if tick == *target { snapshots[ix] = report.real_gdp; } }
            unemployment = report.unemployment_rate;
            utilization = report.capacity_utilization;
            hash = hash_tick(hash,tick as u64,&[report.real_gdp,report.unemployment_rate,report.capacity_utilization,report.gross_investment_rate,report.finance.mean_tobin_q,report.finance.mean_efp],residual);
            last_residual = residual;
        }
        writeln!(out, "{util:.4},0.18,42,1,{:.12},{:.12},{:.12},{:.12},{:.12},{:.12},{},{},{:.12},{:.12},{:.12},{hash:016x},2000,{last_residual}",initial_gdp,snapshots[0],snapshots[1],snapshots[2],snapshots[3],snapshots[4],first_half.map(|x| x.to_string()).unwrap_or_else(|| "NA".into()),"real_gdp < 0.5 * real_gdp_at_tick_1",max_drawdown*100.0,unemployment*100.0,utilization*100.0)?;
        out.flush()?;
        println!("discriminate scan util={util:.4} ticks=2000 exact_sfc=0 hash={hash:016x}");
    }
    Ok(())
}

fn run_discriminate_directional() -> Result<(), Box<dyn Error>> {
    let out_dir = PathBuf::from("analysis/phase_sweep/discriminate");
    fs::create_dir_all(&out_dir)?;
    let mut out = BufWriter::new(File::create(out_dir.join("discriminate_lyapunov.csv"))?);
    writeln!(out,"util_sensitivity,speed,seed,direction,observation_tick,baseline_gdp,perturbed_gdp,gdp_relative_difference,state_f64_rms_initial,state_f64_rms_final,directional_finite_time_growth_per_month,baseline_unemployment,baseline_utilization,sfc_verified_ticks_each,ledger_residual_raw_each")?;
    for util in [0.070,0.0750,0.0765,0.078,0.090] {
        let mut baseline=SimulationEngine::new(42,AblationConfig::default());
        let mut perturbed=SimulationEngine::new(42,AblationConfig::default());
        let mut physics=PhysicsPreset::KeynesianSfc.physics(); physics.investment_adjustment_speed=0.18; physics.investment_utilization_sensitivity=util;
        physics.validate_physics()?; baseline.set_world_physics(physics.clone())?; perturbed.set_world_physics(physics)?;
        perturbed.state.nominal_wage *= 1.0+1e-9;
        let norm0=state_f64_rms_distance(&baseline,&perturbed)?;
        for tick in 1..=1000 {
            let b=baseline.step(PolicyPrimitives::default())?;
            let p=perturbed.step(PolicyPrimitives::default())?;
            let r0=baseline.state.ledger.net_financial_assets_raw()?; let r1=perturbed.state.ledger.net_financial_assets_raw()?;
            if r0!=0 || r1!=0 {return Err(fail(&out_dir,format!("directional exact SFC failure util={util} tick={tick} baseline_raw={r0} perturbed_raw={r1}")));}
            baseline.state.ledger.assert_exact_conservation()?; perturbed.state.ledger.assert_exact_conservation()?;
            if [200,600,1000].contains(&tick) {
                let norm1=state_f64_rms_distance(&baseline,&perturbed)?;
                let growth=(norm1/norm0).ln()/tick as f64;
                if !norm1.is_finite() || !growth.is_finite() {return Err(fail(&out_dir,format!("directional zero/nonfinite separation util={util} tick={tick} norm0={norm0} norm1={norm1}")));}
                writeln!(out,"{util:.4},.18,42,nominal_wage_positive_1e-9,{tick},{},{},{},{norm0:.12e},{norm1:.12e},{growth:.12e},{},{},{tick},0,0",b.real_gdp,p.real_gdp,(p.real_gdp-b.real_gdp)/b.real_gdp.max(1e-12),b.unemployment_rate*100.0,b.capacity_utilization*100.0)?;
            }
        }
    }
    out.flush()?; Ok(())
}

fn state_f64_rms_distance(a:&SimulationEngine,b:&SimulationEngine)->Result<f64,Box<dyn Error>>{
    let va=serde_json::to_value(&a.state)?; let vb=serde_json::to_value(&b.state)?;
    fn walk(a:&serde_json::Value,b:&serde_json::Value,sum:&mut f64,n:&mut usize){match(a,b){(serde_json::Value::Object(x),serde_json::Value::Object(y))=>for(k,v)in x{if let Some(z)=y.get(k){walk(v,z,sum,n)}},(serde_json::Value::Array(x),serde_json::Value::Array(y))=>for(v,z)in x.iter().zip(y){walk(v,z,sum,n)},(serde_json::Value::Number(x),serde_json::Value::Number(y)) if x.is_f64()&&y.is_f64()=>{if let(Some(x),Some(y))=(x.as_f64(),y.as_f64()){let d=(x-y)/x.abs().max(1e-12);*sum+=d*d;*n+=1}},_=>{}}}
    let(mut sum,mut n)=(0.0,0);walk(&va,&vb,&mut sum,&mut n);Ok((sum/(n.max(1) as f64)).sqrt())
}

fn run_cell(
    stage: &str,
    i: usize,
    j: usize,
    speed: f64,
    util_sensitivity: f64,
    audit: &mut BufWriter<File>,
    output_dir: &Path,
    include_endpoint_metrics: bool,
) -> Result<Row, Box<dyn Error>> {
    let mut engine = SimulationEngine::new(42, AblationConfig::default());
    let mut physics = PhysicsPreset::KeynesianSfc.physics();
    physics.investment_adjustment_speed = speed;
    physics.investment_utilization_sensitivity = util_sensitivity;
    if let Err(error) = physics.validate_physics() {
        return Err(fail(output_dir, format!("invalid settings for cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}: {error}")));
    }
    if let Err(error) = engine.set_world_physics(physics) {
        return Err(fail(output_dir, format!("set_world_physics failed for cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}: {error}")));
    }

    let mut gdp = Vec::with_capacity(TICKS);
    let mut sums = Sums::default();
    let mut max_drawdown = 0.0f64;
    let mut running_peak = 0.0f64;
    let mut previous = None;
    let mut stagnation_count = 0usize;
    let mut hash = 0xcbf29ce484222325u64;
    let mut final_metrics = [0.0f64; 4];
    let mut audit_buffer = String::with_capacity(TICKS * 24);
    let policy = PolicyPrimitives::default();

    for tick in 1..=TICKS {
        let step_result = catch_unwind(AssertUnwindSafe(|| engine.step(policy.clone())));
        let report = match step_result {
            Ok(Ok(report)) => report,
            Ok(Err(error)) => {
                let raw = engine.state.ledger.net_financial_assets_raw()
                    .map(|amount| amount.to_string()).unwrap_or_else(|err| format!("unavailable:{err}"));
                return Err(fail(output_dir, format!("engine error at cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}, tick={tick}, residual_raw={raw}, message={error}")));
            }
            Err(payload) => {
                let message = panic_message(payload);
                let raw = engine.state.ledger.net_financial_assets_raw()
                    .map(|amount| amount.to_string()).unwrap_or_else(|err| format!("unavailable:{err}"));
                return Err(fail(output_dir, format!("engine panic at cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}, tick={tick}, residual_raw={raw}, panic={message}")));
            }
        };

        let residual = match engine.state.ledger.net_financial_assets_raw() {
            Ok(value) => value,
            Err(error) => return Err(fail(output_dir, format!("SFC residual read failed at cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}, tick={tick}, message={error}"))),
        };
        if residual != 0 {
            return Err(fail(output_dir, format!("exact SFC invariant failed at cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}, tick={tick}, residual_raw={residual}")));
        }
        if let Err(error) = engine.state.ledger.assert_exact_conservation() {
            return Err(fail(output_dir, format!("exact ledger assertion failed at cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}, tick={tick}, residual_raw={residual}, assertion={error}")));
        }

        let values = [
            report.real_gdp,
            report.gross_investment_rate,
            report.capacity_utilization,
            report.private_debt_to_gdp_annual,
            report.bank_car,
            report.melt,
            report.unemployment_rate,
            report.marxian.wage_share,
            report.marxian.employment_rate,
        ];
        if let Some((index, value)) = values.iter().enumerate().find(|(_, value)| !value.is_finite()) {
            return Err(fail(output_dir, format!("non-finite metric at cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}, tick={tick}, metric_index={index}, value={value}")));
        }

        let stagnation_tuple = (report.real_gdp.to_bits(), report.gross_investment_rate.to_bits(), report.capacity_utilization.to_bits());
        if previous == Some(stagnation_tuple) { stagnation_count += 1; } else { stagnation_count = 0; }
        previous = Some(stagnation_tuple);
        if stagnation_count >= 120 {
            return Err(fail(output_dir, format!("stagnation at cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}, tick={tick}: GDP/I-K/utilization unchanged for 120 consecutive transitions")));
        }

        gdp.push(report.real_gdp);
        running_peak = running_peak.max(report.real_gdp);
        if running_peak > 0.0 {
            max_drawdown = max_drawdown.max((running_peak - report.real_gdp) / running_peak);
        }
        sums.gross_investment_rate += report.gross_investment_rate;
        sums.capacity_utilization += report.capacity_utilization;
        sums.private_debt += report.private_debt_to_gdp_annual;
        sums.car += report.bank_car;
        sums.melt += report.melt;
        sums.unemployment += report.unemployment_rate;
        sums.wage_share += report.marxian.wage_share;
        sums.employment_rate += report.marxian.employment_rate;
        hash = hash_tick(hash, tick as u64, &values, residual);
        final_metrics = [
            report.capacity_utilization * 100.0,
            report.unemployment_rate * 100.0,
            report.marxian.employment_rate * 100.0,
            report.gross_investment_rate * 100.0,
        ];
        writeln!(audit_buffer, "{stage},{i},{j},{speed:.6},{util_sensitivity:.6},{tick},{residual}")?;
    }

    audit.write_all(audit_buffer.as_bytes())?;
    let first = gdp[0];
    let last = *gdp.last().unwrap();
    let mean = gdp.iter().sum::<f64>() / TICKS as f64;
    let sd = (gdp.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / TICKS as f64).sqrt();
    if sd <= f64::EPSILON * mean.abs().max(1.0) {
        return Err(fail(output_dir, format!("stagnant GDP series at cell ({i},{j}), adjust={speed}, util_sens={util_sensitivity}")));
    }
    let (period, amplitude, amplitude_ratio) = cycle_summary(&gdp);
    let cumulative_growth_pct = (last / first - 1.0) * 100.0;
    let monthly_growth_pct = ((last / first).powf(1.0 / (TICKS - 1) as f64) - 1.0) * 100.0;
    let n = TICKS as f64;
    let mut csv = format!(
        "{i},{j},{speed:.6},{util_sensitivity:.6},{TICKS},{TICKS},0,{hash:016x},{first:.12},{last:.12},{cumulative_growth_pct:.12},{monthly_growth_pct:.12},{mean:.12},{sd:.12},{:.12},{DETREND_WINDOW},{PERIOD_MIN},{PERIOD_MAX},{period:.6},{:.12},{amplitude:.12},{amplitude_ratio:.12},{:.12},{:.12},{:.12},{:.12},{:.12},{:.12},{:.12},{:.12}",
        max_drawdown * 100.0,
        1.0 / period,
        sums.gross_investment_rate / n * 100.0,
        sums.capacity_utilization / n * 100.0,
        sums.private_debt / n * 100.0,
        sums.car / n * 100.0,
        sums.melt / n,
        sums.unemployment / n * 100.0,
        sums.wage_share / n * 100.0,
        sums.employment_rate / n * 100.0,
    );
    if include_endpoint_metrics {
        csv.push_str(&format!(",{:.12},{:.12},{:.12},{:.12}", final_metrics[0], final_metrics[1], final_metrics[2], final_metrics[3]));
    }
    Ok(Row { i, j, speed, util_sensitivity, csv, trajectory_hash: hash })
}

fn cycle_summary(series: &[f64]) -> (f64, f64, f64) {
    let half = DETREND_WINDOW / 2;
    let residual: Vec<f64> = (0..series.len()).map(|index| {
        let start = index.saturating_sub(half);
        let end = (index + half + 1).min(series.len());
        let trend = series[start..end].iter().sum::<f64>() / (end - start) as f64;
        series[index] - trend
    }).collect();
    let mean = residual.iter().sum::<f64>() / residual.len() as f64;
    let sd = (residual.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / residual.len() as f64).sqrt();
    let mut best_period = PERIOD_MIN;
    let mut best_amplitude = 0.0f64;
    let n = residual.len() as f64;
    for period in PERIOD_MIN..=PERIOD_MAX {
        let omega = std::f64::consts::TAU / period as f64;
        let mut cosine = 0.0;
        let mut sine = 0.0;
        for (index, value) in residual.iter().copied().enumerate() {
            let angle = omega * index as f64;
            cosine += value * angle.cos();
            sine += value * angle.sin();
        }
        let amplitude = 2.0 / n * cosine.hypot(sine);
        if amplitude > best_amplitude {
            best_amplitude = amplitude;
            best_period = period;
        }
    }
    (best_period as f64, 2.0 * best_amplitude, best_amplitude / sd.max(1e-12))
}

fn hash_tick(mut hash: u64, tick: u64, values: &[f64], residual: i128) -> u64 {
    for byte in tick.to_le_bytes().into_iter()
        .chain(values.iter().flat_map(|value| value.to_bits().to_le_bytes()))
        .chain(residual.to_le_bytes())
    {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn read_rows(path: &Path) -> Result<BTreeMap<(usize, usize), Row>, Box<dyn Error>> {
    let file = File::open(path)?;
    let mut lines = BufReader::new(file).lines();
    let header = lines.next().ok_or("pilot CSV is empty")??;
    if header != HEADER { return Err("pilot CSV header differs from current sweep format".into()); }
    let mut rows = BTreeMap::new();
    for line in lines {
        let line = line?;
        let cols: Vec<_> = line.split(',').collect();
        let i = cols[0].parse()?;
        let j = cols[1].parse()?;
        let speed = cols[2].parse()?;
        let util_sensitivity = cols[3].parse()?;
        let trajectory_hash = u64::from_str_radix(cols[7], 16)?;
        rows.insert((i, j), Row { i, j, speed, util_sensitivity, csv: line, trajectory_hash });
    }
    Ok(rows)
}

fn write_summary(path: &Path, rows: &BTreeMap<(usize, usize), Row>, stage: &str, grid_ticks: usize, total_audited_ticks: usize) -> Result<(), Box<dyn Error>> {
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(out, "# KeynesianSfc investment phase-sweep — {stage}\n")?;
    writeln!(out, "Seed 42; `{grid_ticks}` grid ticks (2,000 per cell); `{total_audited_ticks}` total audited ticks including any independent replay; each run starts from `SimulationEngine::new`, no scheduled shocks, CPU/Rayon defaults. Parameters are `investment_adjustment_speed` and `investment_utilization_sensitivity`; all other `WorldPhysics` values are the exact KeynesianSfc preset. Each tick checks the original i128 net-financial-assets residual and the ledger exact-conservation assertion. `tick_audit.csv` contains each cell/tick residual as a decimal string.\n")?;
    writeln!(out, "GDP growth is first-to-last cumulative percent and monthly compound percent. Maximum drawdown is the largest decline from any running peak. Cycle extraction subtracts a centered 121-tick moving average (truncated at endpoints) and searches integer periods 12–120 ticks using the maximum least-squares sinusoid amplitude; reported cycle amplitude is its fitted peak-to-trough range and strength divides its single-sided amplitude by detrended standard deviation. This deliberately excludes periods above 120 ticks; weak spectral peaks and slower structural drift should not be read as established business-cycle periodicity. Frequency is cycles per tick. GDP and all rate fields use clearly named units in their headers; rates are percent.\n")?;
    if stage.starts_with("Pilot") {
        let base = rows.get(&(1, 1)).expect("baseline overlap");
        writeln!(out, "Preset baseline cell: pilot (1,1), adjustment speed {:.3}, utilization sensitivity {:.3}, hash {:016x}. The 5x5 grid matches the KeynesianSfc baseline exactly.", base.speed, base.util_sensitivity, base.trajectory_hash)?;
    } else {
        writeln!(out, "The 9x9 grid includes all 25 pilot points. The executable verifies each overlap's complete summary row and 2,000-tick trajectory hash before writing it; overlap mismatch aborts the run.")?;
    }
    writeln!(out, "\nCompleted cells: {}. Output CSV: `{}`.\n", rows.len(), if stage.starts_with("Pilot") { "pilot.csv" } else { "refined.csv" })?;
    writeln!(out, "| i | j | adjust | util sens | GDP end | growth % | drawdown % | cycle period | amp p-p | I/K %/mo | u % | debt/GDP % annual | CAR % | MELT | unemployment % | wage share % | employment % |")?;
    writeln!(out, "|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")?;
    for row in rows.values() {
        let c: Vec<_> = row.csv.split(',').collect();
        writeln!(out, "| {} | {} | {:.3} | {:.3} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            row.i, row.j, row.speed, row.util_sensitivity, c[9], c[10], c[14], c[18], c[20], c[22], c[23], c[24], c[25], c[26], c[27], c[28], c[29])?;
    }
    out.flush()?;
    Ok(())
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<String>() { message.clone() }
    else if let Some(message) = payload.downcast_ref::<&'static str>() { (*message).to_owned() }
    else { "non-string panic payload".into() }
}

fn fail(output_dir: &Path, message: String) -> Box<dyn Error> {
    let path = output_dir.join("failure.txt");
    if let Err(write_error) = fs::write(&path, format!("{message}\n")) {
        return format!("{message}; also failed to write {}: {write_error}", path.display()).into();
    }
    message.into()
}

