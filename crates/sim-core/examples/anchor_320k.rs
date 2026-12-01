//! Long-horizon (default 320k tick) run of the reality_anchored suite tracking the five credit-anchor diagnostics.
#[path = "support/anchored_v1.rs"]
mod anchored_v1;

use sim_core::{AblationConfig, PresetSuite, SimulationEngine};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;
const SAMPLE_HEADER: &str = "seed,tick,real_gdp,unemployment_rate,wage_share,private_debt_gdp,credit_target_stock,credit_target_debt_gdp,credit_target_gearing,credit_gap_to_target,rationed_demand,drawdown";

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("analysis/preset_impl/anchor_320k"),
        PathBuf::from,
    );
    let seed: u64 = std::env::args_os().nth(2)
        .and_then(|arg| arg.to_str().and_then(|text| text.parse().ok()))
        .unwrap_or(42);
    let ticks: u64 = std::env::args_os().nth(3)
        .and_then(|arg| arg.to_str().and_then(|text| text.parse().ok()))
        .unwrap_or(320_000);
    let mut suite = PresetSuite::by_id("reality_anchored").expect("reality_anchored suite");
    match std::env::args().nth(4).as_deref().unwrap_or("v1") {
        "v1" => suite.physics = anchored_v1::physics(false)?,
        "current" => (),
        other => return Err(format!("unknown suite version {other}; use v1 or current").into()),
    }
    fs::create_dir_all(&out_dir)?;
    let mut samples = BufWriter::new(File::create(out_dir.join(format!("samples_seed{seed}.csv")))?);
    writeln!(samples, "{SAMPLE_HEADER}")?;
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    suite.apply_physics(&mut engine)?;
    let policy = suite.policy.clone();
    let mut max_abs_sfc = 0_u128;
    let mut peak = f64::NEG_INFINITY;
    let mut max_drawdown = 0.0_f64;
    let mut hash = FNV_OFFSET;
    let mut max_abs_rationed = 0_i128;
    let mut max_debt_gdp = 0.0_f64;
    let mut min_gearing = f64::INFINITY;
    let mut max_gearing = 0.0_f64;
    let mut terminal = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for tick in 1..=ticks {
        let (report, _flows) = engine
            .step_with_payroll_credit_audit(policy.clone())
            .map_err(|err| format!("seed={seed} tick={tick}: {err}"))?;
        assert_eq!(report.tick, tick);
        let residual = engine.state.ledger.net_financial_assets_raw()?;
        max_abs_sfc = max_abs_sfc.max(residual.unsigned_abs());
        assert_eq!(residual, 0, "SFC seed={seed} tick={tick}");
        for byte in report.legacy_market_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        let gdp = report.real_gdp;
        if gdp > peak { peak = gdp; }
        if peak > 0.0 { max_drawdown = max_drawdown.max(1.0 - gdp / peak); }
        if let Some(raw) = report.rationed_demand.as_deref() {
            let value: i128 = raw.parse()?;
            max_abs_rationed = max_abs_rationed.max(value.abs());
        }
        if let Some(value) = report.credit_target_debt_gdp { max_debt_gdp = max_debt_gdp.max(value); }
        if let Some(value) = report.credit_target_gearing {
            if value.is_finite() {
                min_gearing = min_gearing.min(value);
                max_gearing = max_gearing.max(value);
            }
        }
        terminal = (gdp, report.unemployment_rate, report.marxian.wage_share, report.private_debt_to_gdp_annual);
        if tick % 1_000 == 0 {
            writeln!(samples, "{seed},{tick},{gdp},{},{},{},{},{},{},{},{},{max_drawdown}",
                report.unemployment_rate, report.marxian.wage_share, report.private_debt_to_gdp_annual,
                report.credit_target_stock.as_deref().unwrap_or(""),
                report.credit_target_debt_gdp.map_or(String::new(), |v| v.to_string()),
                report.credit_target_gearing.map_or(String::new(), |v| v.to_string()),
                report.credit_gap_to_target.as_deref().unwrap_or(""),
                report.rationed_demand.as_deref().unwrap_or(""))?;
            samples.flush()?;
        }
    }
    let mut summary = BufWriter::new(File::create(out_dir.join(format!("summary_seed{seed}.csv")))?);
    writeln!(summary, "seed,ticks,max_abs_sfc_residual_raw,terminal_gdp,terminal_unemployment,terminal_wage_share,terminal_private_debt_gdp,max_drawdown,max_abs_rationed_demand_raw,max_credit_target_debt_gdp,min_credit_target_gearing,max_credit_target_gearing,trajectory_hash")?;
    writeln!(summary, "{seed},{ticks},{max_abs_sfc},{},{},{},{},{max_drawdown},{max_abs_rationed},{max_debt_gdp},{min_gearing},{max_gearing},{hash:016x}",
        terminal.0, terminal.1, terminal.2, terminal.3)?;
    summary.flush()?;
    println!("seed={seed} ticks={ticks} exact_checks={ticks} max_sfc={max_abs_sfc} terminal_gdp={:.6} unemp={:.6} wages={:.6} debt={:.6} max_dd={max_drawdown:.6} max_rationed={max_abs_rationed} debt_target_max={max_debt_gdp:.6} gearing=[{min_gearing:.6},{max_gearing:.6}] hash={hash:016x}",
        terminal.0, terminal.1, terminal.2, terminal.3);
    Ok(())
}
