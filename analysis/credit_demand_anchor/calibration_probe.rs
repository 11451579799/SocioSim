use sim_core::{AblationConfig, PhysicsPreset, PolicyPrimitives, SimulationEngine};
use std::{env, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(env::args().nth(1).ok_or("output directory arg required")?);
    fs::create_dir_all(&out)?;
    let mut engine = SimulationEngine::new(42, AblationConfig::default());
    engine.set_world_physics(PhysicsPreset::KeynesianSfc.physics()).map_err(|e| format!("physics validation: {e}"))?;
    let mut rows = String::from("tick,real_capital_t,cpi_t,nominal_capital_t,monthly_nominal_gdp_t,annual_nominal_gdp_t,capital_to_annual_gdp_ratio,exact_sfc_residual_raw\n");
    let mut ratios = Vec::with_capacity(200);
    for expected_tick in 1..=200 {
        let report = engine.step(PolicyPrimitives::default())?;
        if report.tick != expected_tick { return Err(format!("tick mismatch expected={expected_tick}, got={}", report.tick).into()); }
        let raw = engine.state.ledger.net_financial_assets_raw()?;
        if raw != 0_i128 { return Err(format!("exact SFC failure preset=keynesian_sfc seed=42 tick={} residual_raw={raw}", report.tick).into()); }
        let real_capital: f64 = engine.state.ledger.firm_capital_stock.iter().sum();
        let cpi = engine.state.cpi;
        let nominal_capital = real_capital * cpi;
        let monthly_nominal_gdp = report.nominal_gdp;
        let annual_nominal_gdp = monthly_nominal_gdp * 12.0;
        if ![real_capital,cpi,nominal_capital,monthly_nominal_gdp,annual_nominal_gdp].iter().all(|x| x.is_finite()) || annual_nominal_gdp <= 0.0 {
            return Err(format!("invalid calibration observation tick={} K={real_capital} CPI={cpi} GDPnom={monthly_nominal_gdp}", report.tick).into());
        }
        let ratio = nominal_capital / annual_nominal_gdp;
        ratios.push(ratio);
        rows.push_str(&format!("{},{:.17},{:.17},{:.17},{:.17},{:.17},{:.17},{}\n", report.tick,real_capital,cpi,nominal_capital,monthly_nominal_gdp,annual_nominal_gdp,ratio,raw));
    }
    let mean_ratio = ratios.iter().sum::<f64>() / ratios.len() as f64;
    let nu_y = 0.75 - 0.05 * mean_ratio;
    let delta_from_040 = (nu_y - 0.40).abs();
    let pass = nu_y > 0.0 && nu_y < 1.0 && delta_from_040 <= 0.15;
    fs::write(out.join("calibration.csv"), rows)?;
    let summary = format!("preset=keynesian_sfc\nseed=42\npolicy=PolicyPrimitives::default()\nablation=AblationConfig::default()\nanchor_axes=Off (default neutral)\ncompleted_ticks=200\nexact_sfc_checks=200\nmax_abs_sfc_residual_raw=0\nmeasurement_timing=after each completed tick t, pair K_real_t=sum(firm_capital_stock) with state.cpi_t and report.nominal_gdp_t; annual nominal GDP is 12*monthly nominal GDP\nnominal_capital_units=K_real_t*CPI_t; ratio=nominal_capital_t/(12*nominal_gdp_t)\nmean_paired_Knom_over_annual_GDP={mean_ratio:.17}\nnu_K=0.05\nnu_Y=0.75-0.05*mean={nu_y:.17}\nabs_delta_from_comparison_0.40={delta_from_040:.17}\nguard=0<nu_Y<1 and abs(nu_Y-0.40)<=0.15\ncalibration_guard={}\n", if pass {"PASS"} else {"FAIL"});
    fs::write(out.join("calibration_summary.txt"), summary)?;
    println!("ticks=200 checks=200 max_abs_raw=0 mean_ratio={mean_ratio:.17} nu_y={nu_y:.17} abs_delta_from_0.40={delta_from_040:.17} guard={}", if pass {"PASS"} else {"FAIL"});
    Ok(())
}
