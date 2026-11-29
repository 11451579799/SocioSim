use sim_core::{AblationConfig, PhysicsPreset, PolicyPrimitives, SimulationEngine, WorldPhysics};
use std::error::Error;

const SEED: u64 = 42;
const TICKS: u64 = 20_000;
const WINDOW: u64 = 4_000;

struct Row {
    preset: &'static str,
    scale: f64,
    adjustment: f64,
    gdp_mean: f64,
    gdp_last: f64,
    gdp_drawdown_pct: f64,
    unemp_mean_pct: f64,
    unemp_last_pct: f64,
    wage_share_mean_pct: f64,
    wage_share_last_pct: f64,
    debt_gdp_mean: f64,
    debt_gdp_last: f64,
    util_mean_pct: f64,
    car_mean_pct: f64,
    sfc_max_abs: String,
}

fn run(preset_name: &'static str, preset: PhysicsPreset, scale: f64, adjustment: f64) -> Result<Row, String> {
    let mut physics: WorldPhysics = preset.physics();
    physics.labor_dispute_labor_loss_scale = scale;
    physics.wage_share_adjustment = adjustment;
    let mut engine = SimulationEngine::new(SEED, AblationConfig::default());
    engine.set_world_physics(physics).map_err(|e| e.to_string())?;
    let mut gdp_sum = 0.0;
    let mut unemp_sum = 0.0;
    let mut wage_sum = 0.0;
    let mut debt_sum = 0.0;
    let mut util_sum = 0.0;
    let mut car_sum = 0.0;
    let mut n = 0.0;
    let mut gdp_last = 0.0;
    let mut unemp_last = 0.0;
    let mut wage_last = 0.0;
    let mut debt_last = 0.0;
    let mut peak = f64::MIN;
    let mut max_drawdown: f64 = 0.0;
    let mut sfc_max: i128 = 0;
    for tick in 1..=TICKS {
        let report = engine.step(PolicyPrimitives::default()).map_err(|e| format!("tick {tick}: {e}"))?;
        let raw = engine.state.ledger.net_financial_assets_raw().map_err(|e| e.to_string())?;
        if raw.abs() > sfc_max { sfc_max = raw.abs(); }
        peak = peak.max(report.real_gdp);
        if peak > 0.0 {
            max_drawdown = max_drawdown.max((peak - report.real_gdp) / peak * 100.0);
        }
        if tick > TICKS - WINDOW {
            gdp_sum += report.real_gdp;
            unemp_sum += report.unemployment_rate;
            wage_sum += report.marxian.wage_share;
            debt_sum += report.private_debt_to_gdp_annual;
            util_sum += report.capacity_utilization;
            car_sum += report.bank_car;
            n += 1.0;
            gdp_last = report.real_gdp;
            unemp_last = report.unemployment_rate;
            wage_last = report.marxian.wage_share;
            debt_last = report.private_debt_to_gdp_annual;
        }
    }
    Ok(Row {
        preset: preset_name, scale, adjustment,
        gdp_mean: gdp_sum / n, gdp_last,
        gdp_drawdown_pct: max_drawdown,
        unemp_mean_pct: unemp_sum / n * 100.0, unemp_last_pct: unemp_last * 100.0,
        wage_share_mean_pct: wage_sum / n * 100.0, wage_share_last_pct: wage_last * 100.0,
        debt_gdp_mean: debt_sum / n, debt_gdp_last: debt_last,
        util_mean_pct: util_sum / n * 100.0, car_mean_pct: car_sum / n * 100.0,
        sfc_max_abs: sfc_max.to_string(),
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let scales = [1.0_f64, 0.20, 0.10];
    let adjustments = [0.0_f64, 0.05, 0.10, 0.20];
    let presets = [("legacy", PhysicsPreset::Legacy), ("keynesian_sfc", PhysicsPreset::KeynesianSfc)];
    let mut results: Vec<Row> = Vec::new();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (name, preset) in presets {
            for scale in scales {
                for adjustment in adjustments {
                    handles.push(scope.spawn(move || (name, scale, adjustment, run(name, preset, scale, adjustment))));
                }
            }
        }
        for handle in handles {
            let (name, scale, adjustment, outcome) = handle.join().expect("probe thread panicked");
            match outcome {
                Ok(row) => results.push(row),
                Err(e) => eprintln!("FAILED preset={name} scale={scale} adj={adjustment}: {e}"),
            }
        }
    });
    results.sort_by(|a, b| a.preset.cmp(b.preset).then(b.scale.total_cmp(&a.scale)).then(b.adjustment.total_cmp(&a.adjustment)));
    println!("preset,scale,adjustment,gdp_mean,gdp_last,gdp_drawdown_pct,unemp_mean_pct,unemp_last_pct,wage_share_mean_pct,wage_share_last_pct,debt_gdp_mean,debt_gdp_last,util_mean_pct,car_mean_pct,sfc_max_abs");
    for r in &results {
        println!("{},{:.2},{:.2},{:.4},{:.4},{:.5},{:.4},{:.4},{:.4},{:.4},{:.5},{:.5},{:.4},{:.4},{}",
            r.preset, r.scale, r.adjustment, r.gdp_mean, r.gdp_last, r.gdp_drawdown_pct,
            r.unemp_mean_pct, r.unemp_last_pct, r.wage_share_mean_pct, r.wage_share_last_pct,
            r.debt_gdp_mean, r.debt_gdp_last, r.util_mean_pct, r.car_mean_pct, r.sfc_max_abs);
    }
    Ok(())
}
