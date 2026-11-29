//! Sweep existing calibrated knobs for the T1 G4 gate set (no new mechanism).
use sim_core::engine::{AblationConfig, SimulationEngine};
use sim_core::preset_suite::PresetSuite;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const DEFAULT_SEED: u64 = 42;
const TICKS: u64 = 20_000;
const WINDOW: u64 = 4_000;
const HEADER: &str = "limit,target,adjustment,seed,ticks,window,sfc_checks,max_abs_sfc_residual_raw,unemployment_rate,wage_share,cpi_annualized,private_debt_gdp_annual,bank_loans_gdp_annual,max_drawdown";

#[derive(Clone, Copy)]
struct Point { limit: f64, target: f64, adjustment: f64 }

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("analysis/calibration/gate_closure/v1/summary.csv"),
        PathBuf::from,
    );
    if let Some(dir) = path.parent() { fs::create_dir_all(dir)?; }
    let seed: u64 = std::env::args_os().nth(2)
        .and_then(|arg| arg.to_str().and_then(|text| text.parse().ok()))
        .unwrap_or(DEFAULT_SEED);
    let mut out = BufWriter::new(File::create(&path)?);
    writeln!(out, "{HEADER}")?;
    let points = [
        Point { limit: 1.00, target: 0.55, adjustment: 0.20 },
        Point { limit: 0.75, target: 0.55, adjustment: 0.20 },
        Point { limit: 0.75, target: 0.58, adjustment: 0.20 },
        Point { limit: 0.75, target: 0.58, adjustment: 0.40 },
        Point { limit: 0.60, target: 0.58, adjustment: 0.40 },
        Point { limit: 0.90, target: 0.60, adjustment: 0.40 },
    ];
    for point in points {
        let mut suite = PresetSuite::by_id("reality_anchored").expect("reality_anchored suite");
        suite.physics.firm_credit_to_gdp_limit = point.limit;
        suite.physics.wage_share_target = point.target;
        suite.physics.wage_share_adjustment = point.adjustment;
        let mut engine = SimulationEngine::new(seed, AblationConfig::default());
        suite.apply_physics(&mut engine)?;
        let mut sums = [0.0_f64; 5];
        let mut max_abs_sfc = 0_u128;
        let mut peak = f64::NEG_INFINITY;
        let mut max_drawdown = 0.0_f64;
        for tick in 1..=TICKS {
            let (report, _flows) = engine
                .step_with_payroll_credit_audit(suite.policy.clone())
                .map_err(|err| format!("limit={} tick={tick}: {err}", point.limit))?;
            assert_eq!(report.tick, tick);
            let residual = engine.state.ledger.net_financial_assets_raw()?;
            max_abs_sfc = max_abs_sfc.max(residual.unsigned_abs());
            assert_eq!(residual, 0, "SFC limit={} tick={tick}", point.limit);
            let gdp = report.nominal_gdp;
            if gdp > peak { peak = gdp; }
            if peak > 0.0 { max_drawdown = max_drawdown.max(1.0 - gdp / peak); }
            if tick > TICKS - WINDOW {
                let annual_gdp = gdp * 12.0;
                let loans = engine.state.ledger.total_loans().to_f64() / annual_gdp;
                let values = [
                    report.unemployment_rate,
                    report.marxian.wage_share,
                    report.inflation_monthly * 12.0,
                    loans,
                    loans,
                ];
                assert!(values.into_iter().all(f64::is_finite));
                for (sum, value) in sums.iter_mut().zip(values) { *sum += value; }
            }
        }
        let [unemployment, wages, cpi, debt, bank] = sums.map(|sum| sum / WINDOW as f64);
        writeln!(out, "{},{},{},{seed},{TICKS},{WINDOW},{TICKS},{max_abs_sfc},{unemployment},{wages},{cpi},{debt},{bank},{max_drawdown}",
            point.limit, point.target, point.adjustment)?;
        println!("seed={seed} limit={} target={} adjustment={} unemployment={unemployment:.6} wages={wages:.6} cpi={cpi:.8} debt={debt:.6} dd={max_drawdown:.6}",
            point.limit, point.target, point.adjustment);
    }
    out.flush()?;
    Ok(())
}
