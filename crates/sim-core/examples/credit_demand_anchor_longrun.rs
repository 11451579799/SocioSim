use sim_core::{
    AblationConfig, CreditDemandAnchor, PhysicsPreset, PolicyPrimitives, SimulationEngine,
};
use std::{error::Error, fs, io::Write, path::Path};

const TICKS: u64 = 20_000;
const WINDOW: u64 = TICKS / 5;

struct RunCase {
    preset: PhysicsPreset,
    id: &'static str,
    active: bool,
    gearing: f64,
}

fn main() -> Result<(), Box<dyn Error>> {
    let output = std::env::args().nth(1).unwrap_or_else(|| {
        "analysis/credit_demand_anchor/v2/g4_credit_demand_anchor.csv".to_owned()
    });
    if let Some(parent) = Path::new(&output).parent() { fs::create_dir_all(parent)?; }
    let mut writer = fs::File::create(&output)?;
    writeln!(writer, "preset_id,mode,gearing,seed,ticks,sfc_checks,max_abs_sfc_residual_raw,early20_mean_gdp,late20_mean_gdp,gdp_deviation_pct,late20_mean_actual_debt_gdp,late20_mean_target_debt_gdp,late20_mean_target_over_lagged_nominal_capital,late20_mean_wage_share,late20_mean_unemployment,first_tick,last_tick,loan_increase_ticks,loan_decrease_ticks,total_rationed_demand_raw")?;
    let cases = [
        RunCase { preset: PhysicsPreset::Legacy, id: "legacy", active: false, gearing: 0.30 },
        RunCase { preset: PhysicsPreset::KeynesianSfc, id: "keynesian_sfc", active: false, gearing: 0.30 },
        RunCase { preset: PhysicsPreset::Legacy, id: "legacy", active: true, gearing: 0.20 },
        RunCase { preset: PhysicsPreset::Legacy, id: "legacy", active: true, gearing: 0.30 },
        RunCase { preset: PhysicsPreset::Legacy, id: "legacy", active: true, gearing: 0.45 },
        RunCase { preset: PhysicsPreset::KeynesianSfc, id: "keynesian_sfc", active: true, gearing: 0.20 },
        RunCase { preset: PhysicsPreset::KeynesianSfc, id: "keynesian_sfc", active: true, gearing: 0.30 },
        RunCase { preset: PhysicsPreset::KeynesianSfc, id: "keynesian_sfc", active: true, gearing: 0.45 },
    ];

    for case in cases {
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        let mut physics = case.preset.physics();
        if case.active {
            physics.credit_demand_anchor = CreditDemandAnchor::On;
            physics.credit_target_gearing = case.gearing;
        }
        engine.set_world_physics(physics)?;
        let mut max_raw = 0_i128;
        let mut early_gdp = 0.0;
        let mut late_gdp = 0.0;
        let mut late_debt_gdp = 0.0;
        let mut late_target_debt_gdp = 0.0;
        let mut late_target_gearing = 0.0;
        let mut late_wage_share = 0.0;
        let mut late_unemployment = 0.0;
        let mut late_count = 0_u64;
        let mut loan_increases = 0_u64;
        let mut loan_decreases = 0_u64;
        let mut rationed_raw = 0_i128;
        for tick in 1..=TICKS {
            let previous_loans = engine.state.ledger.total_loans().raw();
            let report = match engine.step(PolicyPrimitives::default()) {
                Ok(report) => report,
                Err(error) => {
                    let raw = engine.state.ledger.net_financial_assets_raw().unwrap_or(i128::MIN);
                    fs::write(format!("{output}.failure.txt"), format!("preset={} mode={} gearing={} seed=42 tick={tick} raw_i128={raw} error={error}\n", case.id, if case.active { "on" } else { "off" }, case.gearing))?;
                    return Err(error.into());
                }
            };
            let raw = engine.state.ledger.net_financial_assets_raw()?;
            if raw != 0_i128 {
                fs::write(format!("{output}.failure.txt"), format!("preset={} mode={} gearing={} seed=42 tick={} raw_i128={raw}\n", case.id, if case.active { "on" } else { "off" }, case.gearing, report.tick))?;
                return Err(format!("exact SFC failed: preset={} tick={} raw_i128={raw}", case.id, report.tick).into());
            }
            max_raw = max_raw.max(raw.abs());
            let loans = engine.state.ledger.total_loans().raw();
            if loans > previous_loans { loan_increases += 1; }
            if loans < previous_loans { loan_decreases += 1; }
            if let Some(raw) = report.rationed_demand.as_deref() {
                rationed_raw = rationed_raw.checked_add(raw.parse::<i128>()?)
                    .ok_or("rationed demand raw overflow")?;
            }
            if tick <= WINDOW { early_gdp += report.real_gdp; }
            if tick > TICKS - WINDOW {
                late_gdp += report.real_gdp;
                late_debt_gdp += report.private_debt_to_gdp_annual;
                if let Some(value) = report.credit_target_debt_gdp { late_target_debt_gdp += value; }
                if let Some(value) = report.credit_target_gearing { late_target_gearing += value; }
                late_wage_share += report.marxian.wage_share;
                late_unemployment += report.unemployment_rate;
                late_count += 1;
            }
            if tick % 2_000 == 0 { println!("G4 progress preset={} mode={} gearing={} tick={tick}/{TICKS} exact_sfc=0", case.id, if case.active { "on" } else { "off" }, case.gearing); }
        }
        let early_mean = early_gdp / WINDOW as f64;
        let late_mean = late_gdp / WINDOW as f64;
        let denominator = late_count as f64;
        let row = format!("{},{},{:.2},42,{TICKS},{TICKS},{max_raw},{:.17},{:.17},{:.17},{:.17},{},{},{:.17},{:.17},1,20000,{loan_increases},{loan_decreases},{rationed_raw}\n",
            case.id, if case.active { "on" } else { "off" }, case.gearing,
            early_mean, late_mean, (late_mean / early_mean - 1.0) * 100.0,
            late_debt_gdp / denominator,
            if case.active { format!("{:.17}", late_target_debt_gdp / denominator) } else { "NA".to_owned() },
            if case.active { format!("{:.17}", late_target_gearing / denominator) } else { "NA".to_owned() },
            late_wage_share / denominator, late_unemployment / denominator);
        writer.write_all(row.as_bytes())?;
        writer.flush()?;
        println!("G4 result preset={} mode={} gearing={} checks={TICKS} max_raw={max_raw} gdp_drift_pct={:.4} late_debt_gdp={:.5} target_debt_gdp={} wage_share={:.5} unemployment={:.5} loan_up_ticks={} loan_down_ticks={} rationed_raw={rationed_raw}",
            case.id, if case.active { "on" } else { "off" }, case.gearing, (late_mean / early_mean - 1.0) * 100.0,
            late_debt_gdp / denominator,
            if case.active { format!("{:.5}", late_target_debt_gdp / denominator) } else { "NA".to_owned() },
            late_wage_share / denominator, late_unemployment / denominator,
            loan_increases, loan_decreases);
    }
    Ok(())
}
