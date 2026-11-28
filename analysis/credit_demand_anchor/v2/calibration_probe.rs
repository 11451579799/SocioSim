use sim_core::{AblationConfig, Money, PhysicsPreset, PolicyPrimitives, SimulationEngine};
use std::{env, fs, path::PathBuf};

fn capital(engine: &SimulationEngine) -> f64 {
    engine.state.ledger.firm_capital_stock.iter().sum()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(env::args().nth(1).ok_or("output directory arg required")?);
    fs::create_dir_all(&out)?;

    let mut engine = SimulationEngine::new(42, AblationConfig::default());
    engine
        .set_world_physics(PhysicsPreset::KeynesianSfc.physics())
        .map_err(|e| format!("physics validation: {e}"))?;

    // Snapshot after configuring the fresh engine but before its first tick.
    let mut lag_k = capital(&engine);
    let mut lag_p = engine.state.cpi;
    let mut lag_loans = engine.state.ledger.total_loans();
    let k0_real = lag_k;
    let p0_cpi = lag_p;
    let l0_raw = lag_loans.raw();
    let k0_nominal = lag_k * lag_p;
    let target_tick1 = 0.30 * k0_nominal;

    let mut rows = String::from("tick,lagged_real_capital,lagged_cpi,lagged_nominal_capital,lagged_loan_stock_raw,target_debt_nominal,actual_loan_stock_raw_after_step,actual_loan_stock_nominal_after_step,signed_gap_lagged_loan_minus_target,relative_target_deviation,current_real_capital,current_cpi,monthly_nominal_gdp,exact_sfc_residual_raw\n");
    let mut tick1_actual = Money::ZERO;
    let mut max_abs_raw = 0_i128;
    for expected_tick in 1..=200 {
        let lagged_nominal_capital = lag_k * lag_p;
        let target_stock = 0.30 * lagged_nominal_capital;
        let target_money = Money::from_f64(target_stock);
        let report = engine.step(PolicyPrimitives::default())?;
        if report.tick != expected_tick {
            return Err(format!("tick mismatch expected={expected_tick}, got={}", report.tick).into());
        }
        let residual = engine.state.ledger.net_financial_assets_raw()?;
        if residual != 0_i128 {
            return Err(format!("exact SFC failure preset=keynesian_sfc seed=42 tick={} residual_raw={residual}", report.tick).into());
        }
        max_abs_raw = max_abs_raw.max(residual.abs());
        let actual_loans = engine.state.ledger.total_loans();
        if expected_tick == 1 {
            tick1_actual = actual_loans;
        }
        let signed_gap = lag_loans - target_money;
        let actual_nominal = actual_loans.to_f64();
        let relative_deviation = if actual_nominal.abs() > 0.0 {
            (target_stock - actual_nominal).abs() / actual_nominal.abs()
        } else {
            f64::INFINITY
        };
        let current_k = capital(&engine);
        let current_p = engine.state.cpi;
        rows.push_str(&format!(
            "{},{:.17},{:.17},{:.17},{},{:.17},{},{:.17},{},{:.17},{:.17},{:.17},{:.17},{}\n",
            report.tick,
            lag_k,
            lag_p,
            lagged_nominal_capital,
            lag_loans.raw(),
            target_stock,
            actual_loans.raw(),
            actual_nominal,
            signed_gap.raw(),
            relative_deviation,
            current_k,
            current_p,
            report.nominal_gdp,
            residual,
        ));
        lag_k = current_k;
        lag_p = current_p;
        lag_loans = actual_loans;
    }

    let tick1_relative_deviation =
        (target_tick1 - tick1_actual.to_f64()).abs() / tick1_actual.to_f64().abs();
    let stop_gt5 = tick1_relative_deviation > 0.05;
    let target_under2 = tick1_relative_deviation < 0.02;
    let summary = format!(
        "preset=keynesian_sfc\nseed=42\npolicy=PolicyPrimitives::default()\nablation=AblationConfig::default()\ncredit_demand_anchor=Off (not yet implemented; old/default path)\nother_physics_axes=keynesian_sfc preset with inherited default-neutral axes\ntick0_snapshot=after fresh engine creation and set_world_physics, before first step\nK0_real={:.17}\nP0_cpi={:.17}\nK0_nominal=K0_real*P0={:.17}\nL0_money_raw={}\ng=0.30\nLstar1=g*K0_nominal={:.17}\ntick1_actual_loans_money_raw={}\ntick1_actual_loans_nominal={:.17}\ntick1_relative_deviation=abs(Lstar1-L1)/abs(L1)={:.17}\ntick1_under_2_percent_target={}\nstop_guard_relative_deviation_gt_5_percent={}\ncompleted_ticks=200\nexact_sfc_checks=200\nmax_abs_sfc_residual_raw={}\nmeasurement=each tick target uses previous completed tick K_real*CPI and loan stock; output rows pair lag state, target, post-step loans, current K/CPI/GDP\n",
        k0_real,
        p0_cpi,
        k0_nominal,
        l0_raw,
        target_tick1,
        tick1_actual.raw(),
        tick1_actual.to_f64(),
        tick1_relative_deviation,
        target_under2,
        stop_gt5,
        max_abs_raw,
    );
    fs::write(out.join("calibration.csv"), rows)?;
    fs::write(out.join("calibration_summary.txt"), summary)?;
    println!(
        "K0_real={:.17} P0={:.17} K0_nominal={:.17} L0_raw={} Lstar1={:.17} L1_raw={} L1_nominal={:.17} deviation={:.17} under2={} guard5={} ticks=200 checks=200 max_abs_raw={}",
        k0_real,
        p0_cpi,
        k0_nominal,
        l0_raw,
        target_tick1,
        tick1_actual.raw(),
        tick1_actual.to_f64(),
        tick1_relative_deviation,
        target_under2,
        !stop_gt5,
        max_abs_raw,
    );
    Ok(())
}
