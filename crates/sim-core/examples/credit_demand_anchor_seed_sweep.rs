use sim_core::{AblationConfig, CreditDemandAnchor, PhysicsPreset, PolicyPrimitives, SimulationEngine};
use std::{error::Error, fs, io::Write, path::Path};

const TICKS: u64 = 20_000;
const WINDOW: u64 = TICKS / 5;

struct RunCase { preset: PhysicsPreset, id: &'static str, active: bool, gearing: f64 }

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let output = args.next().ok_or("usage: credit_demand_anchor_seed_sweep <output.csv> <seed>")?;
    let seed = args.next().ok_or("usage: credit_demand_anchor_seed_sweep <output.csv> <seed>")?.parse::<u64>()?;
    if args.next().is_some() { return Err("unexpected extra argument".into()); }
    if let Some(parent) = Path::new(&output).parent() { fs::create_dir_all(parent)?; }
    let mut writer = fs::File::create(&output)?;
    writeln!(writer, "preset_id,mode,gearing,seed,ticks,sfc_checks,max_abs_sfc_residual_raw,early20_mean_gdp,late20_mean_gdp,gdp_deviation_pct,late20_mean_actual_debt_gdp,late20_mean_target_debt_gdp,late20_mean_target_over_lagged_nominal_capital,late20_mean_actual_gearing,late20_mean_wage_share,late20_mean_unemployment,loan_increase_ticks,loan_decrease_ticks,total_rationed_demand_raw")?;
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
        let mut engine = SimulationEngine::new(seed, AblationConfig::default());
        let mut physics = case.preset.physics();
        if case.active { physics.credit_demand_anchor = CreditDemandAnchor::On; physics.credit_target_gearing = case.gearing; }
        engine.set_world_physics(physics)?;
        let mut max_raw = 0_i128;
        let mut early_gdp = 0.0;
        let mut late_gdp = 0.0;
        let mut late_actual_debt_gdp = 0.0;
        let mut late_target_debt_gdp = 0.0;
        let mut late_target_gearing = 0.0;
        let mut late_actual_gearing = 0.0;
        let mut late_wage_share = 0.0;
        let mut late_unemployment = 0.0;
        let mut late_count = 0_u64;
        let mut loan_increases = 0_u64;
        let mut loan_decreases = 0_u64;
        let mut rationed_raw = 0_i128;
        for tick in 1..=TICKS {
            let lagged_nominal_capital = engine.state.ledger.firm_capital_stock.iter().sum::<f64>() * engine.state.cpi;
            if !lagged_nominal_capital.is_finite() || lagged_nominal_capital <= 0.0 {
                fs::write(format!("{output}.failure.txt"), format!("preset={} mode={} gearing={} seed={seed} tick={tick} invalid_lagged_nominal_capital={lagged_nominal_capital}\n", case.id, if case.active {"on"} else {"off"}, case.gearing))?;
                return Err("invalid lagged nominal capital denominator".into());
            }
            let previous_loans = engine.state.ledger.total_loans().raw();
            let report = match engine.step(PolicyPrimitives::default()) {
                Ok(report) => report,
                Err(error) => {
                    let raw = engine.state.ledger.net_financial_assets_raw().unwrap_or(i128::MIN);
                    fs::write(format!("{output}.failure.txt"), format!("preset={} mode={} gearing={} seed={seed} tick={tick} raw_i128={raw} error={error}\n", case.id, if case.active {"on"} else {"off"}, case.gearing))?;
                    return Err(error.into());
                }
            };
            let raw = engine.state.ledger.net_financial_assets_raw()?;
            if raw != 0_i128 {
                fs::write(format!("{output}.failure.txt"), format!("preset={} mode={} gearing={} seed={seed} tick={} raw_i128={raw}\n", case.id, if case.active {"on"} else {"off"}, case.gearing, report.tick))?;
                return Err(format!("exact SFC failed: preset={} seed={seed} tick={} raw_i128={raw}", case.id, report.tick).into());
            }
            max_raw = max_raw.max(raw.abs());
            let loans = engine.state.ledger.total_loans().raw();
            if loans > previous_loans { loan_increases += 1; }
            if loans < previous_loans { loan_decreases += 1; }
            if let Some(value) = report.rationed_demand.as_deref() {
                rationed_raw = rationed_raw.checked_add(value.parse::<i128>()?).ok_or("rationed raw overflow")?;
            }
            if tick <= WINDOW { early_gdp += report.real_gdp; }
            if tick > TICKS - WINDOW {
                late_gdp += report.real_gdp;
                late_actual_debt_gdp += report.private_debt_to_gdp_annual;
                if let Some(value) = report.credit_target_debt_gdp { late_target_debt_gdp += value; }
                if let Some(value) = report.credit_target_gearing { late_target_gearing += value; }
                late_actual_gearing += engine.state.ledger.total_loans().to_f64() / lagged_nominal_capital;
                late_wage_share += report.marxian.wage_share;
                late_unemployment += report.unemployment_rate;
                late_count += 1;
            }
            if tick % 2_000 == 0 { println!("G4 seed={} preset={} mode={} gearing={} tick={tick}/{TICKS} exact_sfc=0", seed, case.id, if case.active {"on"} else {"off"}, case.gearing); }
        }
        let late_n = late_count as f64;
        let early_mean = early_gdp / WINDOW as f64;
        let late_mean = late_gdp / WINDOW as f64;
        writeln!(writer, "{},{},{:.2},{seed},{TICKS},{TICKS},{max_raw},{:.17},{:.17},{:.17},{:.17},{},{},{:.17},{:.17},{:.17},{loan_increases},{loan_decreases},{rationed_raw}",
            case.id, if case.active {"on"} else {"off"}, case.gearing,
            early_mean, late_mean, (late_mean / early_mean - 1.0) * 100.0,
            late_actual_debt_gdp / late_n,
            if case.active { format!("{:.17}", late_target_debt_gdp / late_n) } else {"NA".to_owned()},
            if case.active { format!("{:.17}", late_target_gearing / late_n) } else {"NA".to_owned()},
            late_actual_gearing / late_n, late_wage_share / late_n, late_unemployment / late_n)?;
        writer.flush()?;
    }
    Ok(())
}
