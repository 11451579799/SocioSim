//! Policy Multiplier & IRF Validation Benchmark on `reality_policy_candidate`.
//!
//! Warms up seeds `[42, 1, 2]` for 120 ticks, runs the 4-scenario IRF suite
//! with and without `policy_lag`, compares `RateHike` under `PriceLevelTarget`
//! vs `EndogenousCredit`, and writes:
//! - `analysis/irf_benchmark/baseline_irf_summary.csv`
//! - `analysis/irf_benchmark/README.md`

use sim_core::irf::{IrfRequest, IrfResult, IrfScenario, run_irf, run_irf_suite};
use sim_core::{AblationConfig, NominalAnchor, PolicyPrimitives, PresetSuite, SimulationEngine};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

const SEEDS: [u64; 3] = [42, 1, 2];
const WARMUP_TICKS: u64 = 120;
const HORIZON_MONTHS: u64 = 36;
const SHOCK_DURATION_MONTHS: u64 = 12;

struct BenchmarkRow {
    seed: u64,
    mode: &'static str,
    nominal_anchor: &'static str,
    result: IrfResult,
}

fn warm_candidate(seed: u64) -> Result<(SimulationEngine, PolicyPrimitives), String> {
    let suite = PresetSuite::by_id("reality_policy_candidate")
        .ok_or_else(|| "missing preset suite: reality_policy_candidate".to_string())?;
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    suite.apply_physics(&mut engine)?;
    engine.seed_policy(suite.policy.clone());
    for tick in 1..=WARMUP_TICKS {
        suite
            .step(&mut engine)
            .map_err(|e| format!("warmup seed={seed} tick={tick} failed: {e}"))?;
        let residual = engine
            .state
            .ledger
            .net_financial_assets_raw()
            .map_err(|e| format!("warmup SFC check failed: {e}"))?;
        if residual != 0 {
            return Err(format!("warmup seed={seed} tick={tick} SFC residual={residual}"));
        }
    }
    Ok((engine, suite.policy))
}

fn scenario_slug(s: IrfScenario) -> &'static str {
    match s {
        IrfScenario::RateHike => "rate_hike",
        IrfScenario::TaxCut => "tax_cut",
        IrfScenario::FiscalExpansion => "fiscal_expansion",
        IrfScenario::TransferExpansion => "transfer_expansion",
        IrfScenario::ExternalDemandShock => "external_demand_shock",
        IrfScenario::CustomPolicyDelta => "custom_policy_delta",
    }
}

fn fmt_opt(v: Option<f64>) -> String {
    v.map_or_else(String::new, |x| format!("{x:.6}"))
}

fn mean(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        0.0
    } else {
        vals.iter().sum::<f64>() / vals.len() as f64
    }
}

fn mean_opt(vals: &[Option<f64>]) -> Option<f64> {
    let valid: Vec<f64> = vals.iter().copied().flatten().collect();
    (!valid.is_empty()).then(|| mean(&valid))
}

fn fmt_mean_opt(vals: &[Option<f64>], decimals: usize) -> String {
    match mean_opt(vals) {
        Some(v) => format!("{v:.decimals$}"),
        None => "-".to_string(),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut rows = Vec::new();

    for seed in SEEDS {
        let (engine, policy) = warm_candidate(seed)?;

        let suite_lag = run_irf_suite(
            &engine,
            &policy,
            Some(HORIZON_MONTHS),
            Some(SHOCK_DURATION_MONTHS),
            Some(false),
            None,
        )?;
        for result in suite_lag.scenarios {
            rows.push(BenchmarkRow {
                seed,
                mode: "suite_lag_on",
                nominal_anchor: "PriceLevelTarget",
                result,
            });
        }

        let suite_nolag = run_irf_suite(
            &engine,
            &policy,
            Some(HORIZON_MONTHS),
            Some(SHOCK_DURATION_MONTHS),
            Some(true),
            None,
        )?;
        for result in suite_nolag.scenarios {
            rows.push(BenchmarkRow {
                seed,
                mode: "suite_lag_off",
                nominal_anchor: "PriceLevelTarget",
                result,
            });
        }

        let mut endo_engine = engine.fork();
        let mut endo_physics = endo_engine.state.world_physics.clone();
        endo_physics.nominal_anchor = NominalAnchor::EndogenousCredit;
        endo_engine.set_world_physics(endo_physics)?;

        for (mode, disable_lag) in [
            ("anchor_cmp_lag_on", false),
            ("anchor_cmp_lag_off", true),
        ] {
            let res_plt = run_irf(
                &engine,
                &policy,
                &IrfRequest {
                    scenario: IrfScenario::RateHike,
                    horizon_months: Some(HORIZON_MONTHS),
                    shock_duration_months: Some(SHOCK_DURATION_MONTHS),
                    magnitude: None,
                    disable_policy_lag: Some(disable_lag),
                    custom_policy_delta: None,
                    calibration_profile: None,
                },
            )?;
            rows.push(BenchmarkRow {
                seed,
                mode,
                nominal_anchor: "PriceLevelTarget",
                result: res_plt,
            });

            let res_endo = run_irf(
                &endo_engine,
                &policy,
                &IrfRequest {
                    scenario: IrfScenario::RateHike,
                    horizon_months: Some(HORIZON_MONTHS),
                    shock_duration_months: Some(SHOCK_DURATION_MONTHS),
                    magnitude: None,
                    disable_policy_lag: Some(disable_lag),
                    custom_policy_delta: None,
                    calibration_profile: None,
                },
            )?;
            rows.push(BenchmarkRow {
                seed,
                mode,
                nominal_anchor: "EndogenousCredit",
                result: res_endo,
            });
        }
    }

    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../analysis/irf_benchmark");
    fs::create_dir_all(&out_dir)?;

    let mut csv = String::from(
        "seed,mode,nominal_anchor,policy_lag_active,scenario,horizon_months,shock_duration_months,\
         magnitude,peak_real_gdp_pct,peak_real_gdp_horizon,peak_unemployment_pp,peak_cpi_pct,\
         peak_lending_rate_pp,end_private_m1_pct,end_treasury_tga_delta,cumulative_real_gdp_delta,\
         multiplier_12m,multiplier_24m,multiplier_cumulative,rate_gdp_elasticity_per_100bp,\
         trade_balance_trough,trade_balance_recovery_share,end_exchange_rate_pct,end_import_share_pp,\
         exact_conservation_ok,sanity_statuses\n",
    );

    for row in &rows {
        let r = &row.result;
        let m = &r.multipliers;
        let end_fx_pct = r.points.last().map_or(0.0, |p| p.exchange_rate_pct);
        let end_imp_pp = r.points.last().map_or(0.0, |p| p.effective_import_share_pp);
        let statuses = m
            .sanity_checks
            .iter()
            .map(|c| format!("{}:{}", c.metric, c.status))
            .collect::<Vec<_>>()
            .join("|");

        writeln!(
            csv,
            "{},{},{},{},{},{},{},{:.4},{:.6},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{},{},{},{},{:.6},{},{:.6},{:.6},{},{}",
            row.seed,
            row.mode,
            row.nominal_anchor,
            r.policy_lag_active,
            scenario_slug(r.scenario),
            r.horizon_months,
            r.shock_duration_months,
            r.magnitude,
            m.peak_real_gdp_pct,
            m.peak_real_gdp_horizon,
            m.peak_unemployment_pp,
            m.peak_cpi_pct,
            m.peak_lending_rate_pp,
            m.end_private_m1_pct,
            m.end_treasury_tga_delta,
            m.cumulative_real_gdp_delta,
            fmt_opt(m.multiplier_12m),
            fmt_opt(m.multiplier_24m),
            fmt_opt(m.multiplier_cumulative),
            fmt_opt(m.rate_gdp_elasticity_per_100bp),
            m.trade_balance_trough,
            fmt_opt(m.trade_balance_recovery_share),
            end_fx_pct,
            end_imp_pp,
            r.exact_conservation_ok,
            statuses,
        )?;
    }

    fs::write(out_dir.join("baseline_irf_summary.csv"), &csv)?;

    let all_conserved = rows.iter().all(|r| r.result.exact_conservation_ok);
    let mut readme = String::new();
    writeln!(readme, "# Policy Multiplier & IRF Validation Benchmark")?;
    writeln!(readme)?;
    writeln!(
        readme,
        "- Suite: `reality_policy_candidate` (warmup = {WARMUP_TICKS} ticks, seeds = {:?})",
        SEEDS
    )?;
    writeln!(
        readme,
        "- IRF horizon = {HORIZON_MONTHS} months, shock duration = {SHOCK_DURATION_MONTHS} months"
    )?;
    writeln!(
        readme,
        "- Exact SFC conservation across all {} runs (`net_financial_assets_raw == 0` every tick): `{}`",
        rows.len(),
        if all_conserved { "PASS" } else { "FAIL" }
    )?;
    writeln!(readme)?;
    writeln!(readme, "## 1. Standard 4-Scenario Suite (3-Seed Mean: Policy Lag ON vs OFF)")?;
    writeln!(readme)?;
    writeln!(
        readme,
        "| Scenario | Lag | Peak Real GDP (%) | Peak Horizon (m) | Peak Unemp (pp) | Peak CPI (%) | Peak Rate (pp) | Mult 12m | Mult Cum | TB Trough | TB Recovery |"
    )?;
    writeln!(
        readme,
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    )?;

    for scenario in [
        IrfScenario::RateHike,
        IrfScenario::TaxCut,
        IrfScenario::FiscalExpansion,
        IrfScenario::ExternalDemandShock,
    ] {
        for (mode, lag_label) in [("suite_lag_on", "ON"), ("suite_lag_off", "OFF")] {
            let group: Vec<&IrfResult> = rows
                .iter()
                .filter(|r| r.mode == mode && r.result.scenario == scenario)
                .map(|r| &r.result)
                .collect();
            let gdp_vals: Vec<f64> = group.iter().map(|r| r.multipliers.peak_real_gdp_pct).collect();
            let hor_vals: Vec<f64> = group
                .iter()
                .map(|r| r.multipliers.peak_real_gdp_horizon as f64)
                .collect();
            let unemp_vals: Vec<f64> = group
                .iter()
                .map(|r| r.multipliers.peak_unemployment_pp)
                .collect();
            let cpi_vals: Vec<f64> = group.iter().map(|r| r.multipliers.peak_cpi_pct).collect();
            let rate_vals: Vec<f64> = group
                .iter()
                .map(|r| r.multipliers.peak_lending_rate_pp)
                .collect();
            let m12_vals: Vec<Option<f64>> =
                group.iter().map(|r| r.multipliers.multiplier_12m).collect();
            let mcum_vals: Vec<Option<f64>> = group
                .iter()
                .map(|r| r.multipliers.multiplier_cumulative)
                .collect();
            let tb_vals: Vec<f64> = group
                .iter()
                .map(|r| r.multipliers.trade_balance_trough)
                .collect();
            let rec_vals: Vec<Option<f64>> = group
                .iter()
                .map(|r| r.multipliers.trade_balance_recovery_share)
                .collect();

            writeln!(
                readme,
                "| `{}` | {} | {:+.3} | {:.1} | {:+.3} | {:+.3} | {:+.3} | {} | {} | {:+.3} | {} |",
                scenario_slug(scenario),
                lag_label,
                mean(&gdp_vals),
                mean(&hor_vals),
                mean(&unemp_vals),
                mean(&cpi_vals),
                mean(&rate_vals),
                fmt_mean_opt(&m12_vals, 3),
                fmt_mean_opt(&mcum_vals, 3),
                mean(&tb_vals),
                fmt_mean_opt(&rec_vals, 3),
            )?;
        }
    }

    writeln!(readme)?;
    writeln!(
        readme,
        "## 2. RateHike Nominal Anchor Comparison (`PriceLevelTarget` vs `EndogenousCredit`)"
    )?;
    writeln!(readme)?;
    writeln!(
        readme,
        "| Nominal Anchor | Lag | Peak Real GDP (%) | Peak Horizon (m) | Peak Rate (pp) | Elasticity (%/100bp) | Peak CPI (%) | End Private M1 (%) |"
    )?;
    writeln!(
        readme,
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |"
    )?;

    for (mode, lag_label) in [("anchor_cmp_lag_on", "ON"), ("anchor_cmp_lag_off", "OFF")] {
        for anchor in ["PriceLevelTarget", "EndogenousCredit"] {
            let group: Vec<&IrfResult> = rows
                .iter()
                .filter(|r| r.mode == mode && r.nominal_anchor == anchor)
                .map(|r| &r.result)
                .collect();
            let gdp_vals: Vec<f64> = group.iter().map(|r| r.multipliers.peak_real_gdp_pct).collect();
            let hor_vals: Vec<f64> = group
                .iter()
                .map(|r| r.multipliers.peak_real_gdp_horizon as f64)
                .collect();
            let rate_vals: Vec<f64> = group
                .iter()
                .map(|r| r.multipliers.peak_lending_rate_pp)
                .collect();
            let el_vals: Vec<Option<f64>> = group
                .iter()
                .map(|r| r.multipliers.rate_gdp_elasticity_per_100bp)
                .collect();
            let cpi_vals: Vec<f64> = group.iter().map(|r| r.multipliers.peak_cpi_pct).collect();
            let m1_vals: Vec<f64> = group.iter().map(|r| r.multipliers.end_private_m1_pct).collect();

            writeln!(
                readme,
                "| `{}` | {} | {:+.3} | {:.1} | {:+.3} | {} | {:+.3} | {:+.3} |",
                anchor,
                lag_label,
                mean(&gdp_vals),
                mean(&hor_vals),
                mean(&rate_vals),
                fmt_mean_opt(&el_vals, 3),
                mean(&cpi_vals),
                mean(&m1_vals),
            )?;
        }
    }

    let summarize = |mode: &str, scenario: IrfScenario, anchor: Option<&str>| -> Vec<&IrfResult> {
        rows.iter()
            .filter(|r| {
                r.mode == mode
                    && r.result.scenario == scenario
                    && anchor.is_none_or(|a| r.nominal_anchor == a)
            })
            .map(|r| &r.result)
            .collect()
    };

    let fisc_on = summarize("suite_lag_on", IrfScenario::FiscalExpansion, None);
    let fisc_off = summarize("suite_lag_off", IrfScenario::FiscalExpansion, None);
    let tax_on = summarize("suite_lag_on", IrfScenario::TaxCut, None);
    let tax_off = summarize("suite_lag_off", IrfScenario::TaxCut, None);
    let ext_on = summarize("suite_lag_on", IrfScenario::ExternalDemandShock, None);
    let plt_off = summarize("anchor_cmp_lag_off", IrfScenario::RateHike, Some("PriceLevelTarget"));
    let endo_off = summarize("anchor_cmp_lag_off", IrfScenario::RateHike, Some("EndogenousCredit"));

    let fisc_on_h = mean(&fisc_on.iter().map(|r| r.multipliers.peak_real_gdp_horizon as f64).collect::<Vec<_>>());
    let fisc_off_h = mean(&fisc_off.iter().map(|r| r.multipliers.peak_real_gdp_horizon as f64).collect::<Vec<_>>());
    let fisc_cum_m = fmt_mean_opt(&fisc_on.iter().map(|r| r.multipliers.multiplier_cumulative).collect::<Vec<_>>(), 3);
    let tax_cum_m = fmt_mean_opt(&tax_on.iter().map(|r| r.multipliers.multiplier_cumulative).collect::<Vec<_>>(), 3);
    let tax_off_gdp = mean(&tax_off.iter().map(|r| r.multipliers.peak_real_gdp_pct).collect::<Vec<_>>());
    let plt_gdp = mean(&plt_off.iter().map(|r| r.multipliers.peak_real_gdp_pct).collect::<Vec<_>>());
    let plt_rate = mean(&plt_off.iter().map(|r| r.multipliers.peak_lending_rate_pp).collect::<Vec<_>>());
    let endo_gdp = mean(&endo_off.iter().map(|r| r.multipliers.peak_real_gdp_pct).collect::<Vec<_>>());
    let endo_rate = mean(&endo_off.iter().map(|r| r.multipliers.peak_lending_rate_pp).collect::<Vec<_>>());
    let ext_tb_trough = mean(&ext_on.iter().map(|r| r.multipliers.trade_balance_trough).collect::<Vec<_>>());
    let ext_tb_rec = fmt_mean_opt(&ext_on.iter().map(|r| r.multipliers.trade_balance_recovery_share).collect::<Vec<_>>(), 3);
    let ext_fx_pct = mean(&ext_on.iter().map(|r| r.points.last().map_or(0.0, |p| p.exchange_rate_pct)).collect::<Vec<_>>());
    let ext_imp_pp = mean(&ext_on.iter().map(|r| r.points.last().map_or(0.0, |p| p.effective_import_share_pp)).collect::<Vec<_>>());

    writeln!(readme)?;
    writeln!(readme, "## 3. Structural Findings & Bottleneck Diagnostics")?;
    writeln!(readme)?;
    writeln!(
        readme,
        "- **Fiscal Expansion (`public_investment_share` +2pp)**: Lagged peak horizon = {fisc_on_h:.1}m vs unlagged = {fisc_off_h:.1}m (3-month pipeline + 4-month linear ramp); 3-seed mean cumulative multiplier (lagged) = {fisc_cum_m}."
    )?;
    writeln!(
        readme,
        "- **Tax Cut (`income_tax_base` -3pp)**: 3-seed mean cumulative multiplier (lagged) = {tax_cum_m}; unlagged peak real GDP = {tax_off_gdp:+.3}%."
    )?;
    writeln!(
        readme,
        "- **Monetary Rate Hike (+100bp, lag OFF)**: Under `PriceLevelTarget`, realized peak rate = {plt_rate:+.3} pp and peak real GDP = {plt_gdp:+.3}%; under `EndogenousCredit`, realized peak rate = {endo_rate:+.3} pp and peak real GDP = {endo_gdp:+.3}%. Divergence highlights `PriceLevelTarget`'s `pi_ann + 0.5 * nominal_anchor_gap` feedback and interest-income transfer channels."
    )?;
    writeln!(
        readme,
        "- **Open-Economy External Demand Shock (-20% exports)**: 3-seed mean trade balance trough = {ext_tb_trough:+.3}, recovery share = {ext_tb_rec}, terminal FX depreciation = {ext_fx_pct:+.3}%, terminal import share shift = {ext_imp_pp:+.3} pp."
    )?;

    fs::write(out_dir.join("README.md"), &readme)?;
    println!("Wrote {} IRF rows to {}", rows.len(), out_dir.display());
    Ok(())
}
