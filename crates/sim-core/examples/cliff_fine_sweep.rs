//! Fine sweep of investment_utilization_sensitivity across the 0.075-0.078 cliff.
use sim_core::{AblationConfig, PhysicsPreset, PolicyPrimitives, SimulationEngine};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const POINTS: [f64; 9] = [0.0750, 0.0756, 0.0762, 0.0768, 0.0769, 0.0771, 0.0772, 0.0774, 0.0780];
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;
const HEADER: &str = "sensitivity,seed,ticks,max_abs_sfc_residual_raw,first_gdp,min_gdp,terminal_gdp,first_breach_half_tick,max_drawdown,terminal_unemployment,terminal_wage_share,terminal_private_debt_gdp,trajectory_hash";

fn main() -> Result<(), Box<dyn Error>> {
    let out = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("analysis/phase_sweep/cliff_fine_v1/summary.csv"),
        PathBuf::from,
    );
    let seed: u64 = std::env::args_os().nth(2)
        .and_then(|arg| arg.to_str().and_then(|text| text.parse().ok()))
        .unwrap_or(42);
    let ticks: u64 = std::env::args_os().nth(3)
        .and_then(|arg| arg.to_str().and_then(|text| text.parse().ok()))
        .unwrap_or(20_000);
    if let Some(dir) = out.parent() { fs::create_dir_all(dir)?; }
    let mut writer = BufWriter::new(File::create(&out)?);
    writeln!(writer, "{HEADER}")?;
    let policy = PolicyPrimitives::default();
    for sensitivity in POINTS {
        let mut physics = PhysicsPreset::KeynesianSfc.physics();
        physics.investment_utilization_sensitivity = sensitivity;
        let mut engine = SimulationEngine::new(seed, AblationConfig::default());
        engine.set_world_physics(physics)?;
        let mut first_gdp = f64::NAN;
        let mut min_gdp = f64::INFINITY;
        let mut peak = f64::NEG_INFINITY;
        let mut max_drawdown = 0.0_f64;
        let mut breach_tick = 0_u64;
        let mut max_abs_sfc = 0_u128;
        let mut hash = FNV_OFFSET;
        let mut terminal = (0.0, 0.0, 0.0, 0.0);
        for tick in 1..=ticks {
            let (report, _flows) = engine
                .step_with_payroll_credit_audit(policy.clone())
                .map_err(|err| format!("sensitivity={sensitivity} tick={tick}: {err}"))?;
            assert_eq!(report.tick, tick);
            let residual = engine.state.ledger.net_financial_assets_raw()?;
            max_abs_sfc = max_abs_sfc.max(residual.unsigned_abs());
            assert_eq!(residual, 0, "SFC sensitivity={sensitivity} tick={tick}");
            let gdp = report.real_gdp;
            if tick == 1 { first_gdp = gdp; }
            min_gdp = min_gdp.min(gdp);
            if gdp > peak { peak = gdp; }
            if peak > 0.0 { max_drawdown = max_drawdown.max(1.0 - gdp / peak); }
            if breach_tick == 0 && gdp < 0.5 * first_gdp { breach_tick = tick; }
            terminal = (report.real_gdp, report.unemployment_rate, report.marxian.wage_share, report.private_debt_to_gdp_annual);
            for byte in report.legacy_market_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(FNV_PRIME);
            }
        }
        writeln!(writer, "{sensitivity},{seed},{ticks},{max_abs_sfc},{first_gdp},{min_gdp},{},{breach_tick},{max_drawdown},{},{},{},{hash:016x}",
            terminal.0, terminal.1, terminal.2, terminal.3)?;
        println!("sensitivity={sensitivity} seed={seed} ticks={ticks} terminal_gdp={:.6} min_gdp={:.6} breach={breach_tick} dd={max_drawdown:.6} sfc={max_abs_sfc}",
            terminal.0, min_gdp);
    }
    writer.flush()?;
    Ok(())
}
