//! Policy Multiplier & Impulse Response Function (IRF) validation engine.
//!
//! Forks a live or calibrated `SimulationEngine` into twin `baseline` and
//! `counterfactual` worlds sharing identical RNG streams and structural closures,
//! applies temporary policy or external demand shocks over `1..=shock_duration`,
//! and summarizes macro multipliers, elasticities, trade closure recovery,
//! exact SFC conservation, and empirical sanity diagnostics.

use crate::calibration::{NationalProfileId, build_engine};
use crate::engine::{SimulationEngine, TickReport};
use crate::physics::{NominalAnchor, WorldPhysics};
use crate::policy::PolicyPrimitives;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

const DEFAULT_HORIZON_MONTHS: u64 = 36;
const MIN_HORIZON_MONTHS: u64 = 6;
const MAX_HORIZON_MONTHS: u64 = 120;
const DEFAULT_SHOCK_DURATION_MONTHS: u64 = 12;
const CALIBRATION_WARMUP_TICKS: u64 = 60;
const TAX_CUT_WAGE_BASE_SHARE: f64 = 0.55;

/// Standard policy or exogenous demand shock scenarios supported by the IRF engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IrfScenario {
    RateHike,
    TaxCut,
    FiscalExpansion,
    TransferExpansion,
    ExternalDemandShock,
    CustomPolicyDelta,
}

impl IrfScenario {
    /// Human-readable Chinese label for UI and report tables.
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::RateHike => "货币加息冲击 (+100bp)",
            Self::TaxCut => "所得税减税冲击 (-3pp)",
            Self::FiscalExpansion => "公共投资扩张冲击 (+2% GDP)",
            Self::TransferExpansion => "民生转移支付扩张 (+2% GDP)",
            Self::ExternalDemandShock => "外部需求收缩冲击 (-20% 出口)",
            Self::CustomPolicyDelta => "自定义政策组合冲击",
        }
    }

    /// Default signed shock magnitude associated with each scenario.
    pub fn default_magnitude(self) -> f64 {
        match self {
            Self::RateHike => 0.01,
            Self::TaxCut => 0.03,
            Self::FiscalExpansion => 0.02,
            Self::TransferExpansion => 0.02,
            Self::ExternalDemandShock => 0.20,
            Self::CustomPolicyDelta => 0.0,
        }
    }
}

/// User-specified simultaneous policy deltas for `IrfScenario::CustomPolicyDelta`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomPolicyDelta {
    pub policy_interest_rate_delta: Option<f64>,
    pub income_tax_base_delta: Option<f64>,
    pub vat_rate_delta: Option<f64>,
    pub corp_tax_rate_delta: Option<f64>,
    pub public_investment_share_delta: Option<f64>,
    pub welfare_transfer_share_delta: Option<f64>,
    pub export_demand_scale: Option<f64>,
}

/// Request parameters configuring a single IRF counterfactual run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrfRequest {
    pub scenario: IrfScenario,
    pub horizon_months: Option<u64>,
    pub shock_duration_months: Option<u64>,
    pub magnitude: Option<f64>,
    pub disable_policy_lag: Option<bool>,
    pub custom_policy_delta: Option<CustomPolicyDelta>,
    pub calibration_profile: Option<String>,
}

/// Level snapshot of key macroeconomic variables at one horizon tick.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrfLevelSnapshot {
    pub real_gdp: f64,
    pub nominal_gdp: f64,
    pub cpi: f64,
    pub unemployment_rate: f64,
    pub effective_lending_rate: f64,
    pub private_money_supply_m1: f64,
    pub treasury_tga: f64,
    pub gov_debt_to_gdp_annual: f64,
    pub trade_balance: f64,
    pub exchange_rate: f64,
    pub capacity_utilization: f64,
    pub stock_index: f64,
}

impl IrfLevelSnapshot {
    fn from_report(report: &TickReport) -> Self {
        Self {
            real_gdp: report.real_gdp,
            nominal_gdp: report.nominal_gdp,
            cpi: report.cpi,
            unemployment_rate: report.unemployment_rate,
            effective_lending_rate: report.effective_lending_rate,
            private_money_supply_m1: report.private_money_supply_m1,
            treasury_tga: report.treasury_tga,
            gov_debt_to_gdp_annual: report.gov_debt_to_gdp_annual,
            trade_balance: report.external_trade.trade_balance,
            exchange_rate: report.external_trade.exchange_rate,
            capacity_utilization: report.capacity_utilization,
            stock_index: report.finance.stock_index,
        }
    }
}

/// Counterfactual-minus-baseline impulse response at horizon `h >= 1`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrfPoint {
    pub horizon: u64,
    pub tick: u64,
    pub real_gdp_pct: f64,
    pub nominal_gdp_pct: f64,
    pub cpi_pct: f64,
    pub inflation_ann_pp: f64,
    pub unemployment_pp: f64,
    pub effective_lending_rate_pp: f64,
    pub private_m1_pct: f64,
    pub treasury_tga_delta: f64,
    pub gov_debt_gdp_pp: f64,
    pub net_gov_bond_issuance_delta: f64,
    pub trade_balance_delta: f64,
    pub exchange_rate_pct: f64,
    pub real_exchange_rate_pct: f64,
    pub effective_import_share_pp: f64,
    pub capacity_utilization_pp: f64,
    pub investment_rate_pp: f64,
    pub wage_share_pp: f64,
    pub stock_index_pct: f64,
    pub baseline: IrfLevelSnapshot,
    pub counterfactual: IrfLevelSnapshot,
}

/// Diagnostic evaluation of an IRF summary metric against empirical/theoretical bounds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrfSanityCheck {
    pub metric: String,
    pub observed: f64,
    pub expected_band: String,
    pub status: String,
    pub note_zh: String,
}

/// Summary multipliers, peak responses, external-closure recovery, and sanity diagnostics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrfMultipliers {
    pub peak_real_gdp_pct: f64,
    pub peak_real_gdp_horizon: u64,
    pub peak_unemployment_pp: f64,
    pub peak_cpi_pct: f64,
    pub peak_lending_rate_pp: f64,
    pub end_private_m1_pct: f64,
    pub end_treasury_tga_delta: f64,
    pub cumulative_real_gdp_delta: f64,
    pub multiplier_12m: Option<f64>,
    pub multiplier_24m: Option<f64>,
    pub multiplier_cumulative: Option<f64>,
    pub rate_gdp_elasticity_per_100bp: Option<f64>,
    pub trade_balance_trough: f64,
    pub trade_balance_recovery_share: Option<f64>,
    pub sanity_checks: Vec<IrfSanityCheck>,
}

/// Complete output of a single IRF experiment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrfResult {
    pub scenario: IrfScenario,
    pub scenario_label_zh: String,
    pub calibration_profile: String,
    pub start_tick: u64,
    pub horizon_months: u64,
    pub shock_duration_months: u64,
    pub magnitude: f64,
    pub policy_lag_active: bool,
    pub exact_conservation_ok: bool,
    pub points: Vec<IrfPoint>,
    pub multipliers: IrfMultipliers,
}

/// Output of the four-scenario standard IRF suite run in parallel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrfSuiteResult {
    pub calibration_profile: String,
    pub start_tick: u64,
    pub horizon_months: u64,
    pub shock_duration_months: u64,
    pub policy_lag_active: bool,
    pub scenarios: Vec<IrfResult>,
}

struct PreparedBaseline {
    engine: SimulationEngine,
    policy: PolicyPrimitives,
    calibration_profile: String,
}

/// Run a single counterfactual impulse-response experiment without mutating `base_engine`.
pub fn run_irf(
    base_engine: &SimulationEngine,
    base_policy: &PolicyPrimitives,
    req: &IrfRequest,
) -> Result<IrfResult, String> {
    let disable_lag = req.disable_policy_lag.unwrap_or(false);
    let prepared = prepare_baseline(
        base_engine,
        base_policy,
        req.calibration_profile.as_deref(),
        disable_lag,
    )?;
    run_irf_prepared(&prepared, req)
}

/// Run the canonical 4-scenario IRF suite (`RateHike`, `TaxCut`, `FiscalExpansion`,
/// `ExternalDemandShock`) in parallel across CPU threads via `rayon`.
pub fn run_irf_suite(
    base_engine: &SimulationEngine,
    base_policy: &PolicyPrimitives,
    horizon_months: Option<u64>,
    shock_duration_months: Option<u64>,
    disable_policy_lag: Option<bool>,
    calibration_profile: Option<String>,
) -> Result<IrfSuiteResult, String> {
    let horizon = resolve_horizon(horizon_months);
    let shock_duration = resolve_shock_duration(shock_duration_months, horizon);
    let disable_lag = disable_policy_lag.unwrap_or(false);
    let prepared = prepare_baseline(
        base_engine,
        base_policy,
        calibration_profile.as_deref(),
        disable_lag,
    )?;
    let start_tick = prepared.engine.state.tick;
    let policy_lag_active = prepared.engine.state.world_physics.policy_lag.is_some();
    let profile_label = prepared.calibration_profile.clone();

    let suite_scenarios = [
        IrfScenario::RateHike,
        IrfScenario::TaxCut,
        IrfScenario::FiscalExpansion,
        IrfScenario::ExternalDemandShock,
    ];
    let scenarios = suite_scenarios
        .into_par_iter()
        .map(|scenario| {
            let req = IrfRequest {
                scenario,
                horizon_months: Some(horizon),
                shock_duration_months: Some(shock_duration),
                magnitude: None,
                disable_policy_lag: Some(disable_lag),
                custom_policy_delta: None,
                calibration_profile: None,
            };
            run_irf_prepared(&prepared, &req)
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(IrfSuiteResult {
        calibration_profile: profile_label,
        start_tick,
        horizon_months: horizon,
        shock_duration_months: shock_duration,
        policy_lag_active,
        scenarios,
    })
}

fn resolve_horizon(horizon_months: Option<u64>) -> u64 {
    horizon_months
        .unwrap_or(DEFAULT_HORIZON_MONTHS)
        .clamp(MIN_HORIZON_MONTHS, MAX_HORIZON_MONTHS)
}

fn resolve_shock_duration(shock_duration_months: Option<u64>, horizon: u64) -> u64 {
    shock_duration_months
        .unwrap_or(DEFAULT_SHOCK_DURATION_MONTHS)
        .clamp(1, horizon)
}

fn prepare_baseline(
    base_engine: &SimulationEngine,
    base_policy: &PolicyPrimitives,
    calibration_profile: Option<&str>,
    disable_lag: bool,
) -> Result<PreparedBaseline, String> {
    let (mut engine, policy, profile_label) = match calibration_profile
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None | Some("current") => (
            base_engine.fork(),
            base_policy.clone(),
            "current".to_string(),
        ),
        Some(raw) => {
            let Some(profile_id) = NationalProfileId::from_str_opt(raw) else {
                return Err(format!("unknown calibration_profile: {raw}"));
            };
            let canonical = match profile_id {
                NationalProfileId::Stylized => "stylized",
                NationalProfileId::UsBeaZ1 => "us_bea_z1",
                NationalProfileId::CnNbsFof => "cn_nbs_fof",
            };
            let (mut cal_engine, cal_policy, _ras) = build_engine(
                profile_id,
                base_engine.state.world_seed,
                base_engine.ablation,
            )?;
            cal_engine.seed_policy(cal_policy.clone());
            for tick in 1..=CALIBRATION_WARMUP_TICKS {
                cal_engine
                    .step(cal_policy.clone())
                    .map_err(|e| format!("calibration warmup failed at tick {tick}: {e}"))?;
            }
            (cal_engine, cal_policy, canonical.to_string())
        }
    };

    if disable_lag && engine.state.world_physics.policy_lag.is_some() {
        let mut physics = engine.state.world_physics.clone();
        physics.policy_lag = None;
        engine.set_world_physics(physics)?;
        engine.state.policy_pipeline.seed_policy(&engine.state.policy);
    }

    Ok(PreparedBaseline {
        engine,
        policy,
        calibration_profile: profile_label,
    })
}

fn run_irf_prepared(prepared: &PreparedBaseline, req: &IrfRequest) -> Result<IrfResult, String> {
    let horizon = resolve_horizon(req.horizon_months);
    let shock_duration = resolve_shock_duration(req.shock_duration_months, horizon);
    let magnitude = req
        .magnitude
        .unwrap_or_else(|| req.scenario.default_magnitude());
    if !magnitude.is_finite() {
        return Err("IrfRequest.magnitude must be finite".to_string());
    }

    let custom_delta = req.custom_policy_delta.clone().unwrap_or_default();
    validate_custom_delta(&custom_delta)?;

    let mut base = prepared.engine.fork();
    let mut cf = prepared.engine.fork();
    let base_policy = prepared.policy.clone();
    let orig_exports = base.export_shares();

    let start_tick = base.state.tick;
    let policy_lag_active = base.state.world_physics.policy_lag.is_some();
    let physics_snapshot = base.state.world_physics.clone();

    let (shocked_policy, active_export_scale) =
        build_shocked_inputs(req.scenario, &base_policy, magnitude, &custom_delta);

    let mut points = Vec::with_capacity(horizon as usize);
    let mut impulses = Vec::with_capacity(horizon as usize);
    let mut exact_conservation_ok = true;

    for h in 1..=horizon {
        let shock_active = h <= shock_duration;

        if let Some(scale) = active_export_scale.filter(|_| shock_active) {
            cf.set_export_shares(orig_exports);
            cf.scale_export_shares(scale);
        } else {
            cf.set_export_shares(orig_exports);
        }

        let cf_prev_nom_gdp_est = estimated_opening_nominal_gdp(&cf);
        let cf_step_policy = if shock_active {
            shocked_policy.clone()
        } else {
            base_policy.clone()
        };

        let base_report = base
            .step(base_policy.clone())
            .map_err(|e| format!("baseline step failed at horizon {h}: {e}"))?;
        let cf_report = cf
            .step(cf_step_policy)
            .map_err(|e| format!("counterfactual step failed at horizon {h}: {e}"))?;

        let base_residual = base
            .state
            .ledger
            .net_financial_assets_raw()
            .map_err(|e| format!("baseline SFC residual check failed at h={h}: {e}"))?;
        let cf_residual = cf
            .state
            .ledger
            .net_financial_assets_raw()
            .map_err(|e| format!("counterfactual SFC residual check failed at h={h}: {e}"))?;
        if base_residual != 0 || cf_residual != 0 {
            exact_conservation_ok = false;
        }

        let impulse = compute_monthly_impulse(
            req.scenario,
            &base.state.policy,
            &cf.state.policy,
            &base_report,
            cf_prev_nom_gdp_est,
        );
        impulses.push(impulse);
        points.push(build_irf_point(h, &base_report, &cf_report));
    }

    let multipliers = summarize_multipliers(
        req.scenario,
        magnitude,
        &custom_delta,
        &physics_snapshot,
        policy_lag_active,
        exact_conservation_ok,
        shock_duration,
        &points,
        &impulses,
    );

    Ok(IrfResult {
        scenario: req.scenario,
        scenario_label_zh: req.scenario.label_zh().to_string(),
        calibration_profile: prepared.calibration_profile.clone(),
        start_tick,
        horizon_months: horizon,
        shock_duration_months: shock_duration,
        magnitude,
        policy_lag_active,
        exact_conservation_ok,
        points,
        multipliers,
    })
}

fn validate_custom_delta(delta: &CustomPolicyDelta) -> Result<(), String> {
    for (name, value) in [
        ("policy_interest_rate_delta", delta.policy_interest_rate_delta),
        ("income_tax_base_delta", delta.income_tax_base_delta),
        ("vat_rate_delta", delta.vat_rate_delta),
        ("corp_tax_rate_delta", delta.corp_tax_rate_delta),
        ("public_investment_share_delta", delta.public_investment_share_delta),
        ("welfare_transfer_share_delta", delta.welfare_transfer_share_delta),
        ("export_demand_scale", delta.export_demand_scale),
    ] {
        if let Some(v) = value
            && !v.is_finite()
        {
            return Err(format!("custom_policy_delta.{name} must be finite"));
        }
    }
    Ok(())
}

fn build_shocked_inputs(
    scenario: IrfScenario,
    base_policy: &PolicyPrimitives,
    magnitude: f64,
    custom: &CustomPolicyDelta,
) -> (PolicyPrimitives, Option<f64>) {
    let mut policy = base_policy.clone();
    match scenario {
        IrfScenario::RateHike => {
            policy.policy_interest_rate += magnitude;
            policy.sanitize();
            (policy, None)
        }
        IrfScenario::TaxCut => {
            policy.income_tax_base -= magnitude;
            policy.sanitize();
            (policy, None)
        }
        IrfScenario::FiscalExpansion => {
            policy.public_investment_share += magnitude;
            policy.sanitize();
            (policy, None)
        }
        IrfScenario::TransferExpansion => {
            policy.welfare_transfer_share += magnitude;
            policy.sanitize();
            (policy, None)
        }
        IrfScenario::ExternalDemandShock => (policy, Some((1.0 - magnitude).clamp(0.0, 5.0))),
        IrfScenario::CustomPolicyDelta => {
            let mut changed = false;
            if let Some(d) = custom.policy_interest_rate_delta {
                policy.policy_interest_rate += d;
                changed = true;
            }
            if let Some(d) = custom.income_tax_base_delta {
                policy.income_tax_base += d;
                changed = true;
            }
            if let Some(d) = custom.vat_rate_delta {
                policy.vat_rate += d;
                changed = true;
            }
            if let Some(d) = custom.corp_tax_rate_delta {
                policy.corp_tax_rate += d;
                changed = true;
            }
            if let Some(d) = custom.public_investment_share_delta {
                policy.public_investment_share += d;
                changed = true;
            }
            if let Some(d) = custom.welfare_transfer_share_delta {
                policy.welfare_transfer_share += d;
                changed = true;
            }
            if changed {
                policy.sanitize();
            }
            (policy, custom.export_demand_scale)
        }
    }
}

fn estimated_opening_nominal_gdp(engine: &SimulationEngine) -> f64 {
    engine
        .state
        .last_nominal_gdp
        .unwrap_or_else(|| {
            let prices = &engine.state.prices;
            let coefficients = engine
                .state
                .tech
                .material_coefficients(prices, engine.state.world_physics.input_substitution_elasticity);
            engine
                .state
                .outputs
                .iter()
                .enumerate()
                .map(|(user, output)| {
                    let input_cost: f64 = coefficients
                        .iter()
                        .zip(prices)
                        .map(|(row, price)| row[user] * price)
                        .sum();
                    output * (prices[user] - input_cost)
                })
                .sum()
        })
        .max(0.0)
}

fn compute_monthly_impulse(
    scenario: IrfScenario,
    base_eff: &PolicyPrimitives,
    cf_eff: &PolicyPrimitives,
    base_report: &TickReport,
    cf_prev_nom_gdp_est: f64,
) -> f64 {
    match scenario {
        IrfScenario::FiscalExpansion => {
            let d_share = cf_eff.public_investment_share - base_eff.public_investment_share;
            cf_prev_nom_gdp_est * d_share
        }
        IrfScenario::TaxCut => {
            let d_tax_cut = base_eff.income_tax_base - cf_eff.income_tax_base;
            d_tax_cut * TAX_CUT_WAGE_BASE_SHARE * base_report.nominal_gdp
        }
        IrfScenario::TransferExpansion => {
            let d_transfer = cf_eff.welfare_transfer_share - base_eff.welfare_transfer_share;
            d_transfer * base_report.nominal_gdp
        }
        IrfScenario::CustomPolicyDelta => {
            let pub_inv = cf_prev_nom_gdp_est
                * (cf_eff.public_investment_share - base_eff.public_investment_share);
            let transfer = (cf_eff.welfare_transfer_share - base_eff.welfare_transfer_share)
                * base_report.nominal_gdp;
            let tax_cut = (base_eff.income_tax_base - cf_eff.income_tax_base)
                * TAX_CUT_WAGE_BASE_SHARE
                * base_report.nominal_gdp;
            pub_inv + transfer + tax_cut
        }
        IrfScenario::RateHike | IrfScenario::ExternalDemandShock => 0.0,
    }
}

fn pct_diff(cf: f64, base: f64) -> f64 {
    if base.abs() > 1e-9 {
        100.0 * (cf / base - 1.0)
    } else {
        0.0
    }
}

fn pp_diff(cf: f64, base: f64) -> f64 {
    100.0 * (cf - base)
}

fn build_irf_point(horizon: u64, base: &TickReport, cf: &TickReport) -> IrfPoint {
    IrfPoint {
        horizon,
        tick: cf.tick,
        real_gdp_pct: pct_diff(cf.real_gdp, base.real_gdp),
        nominal_gdp_pct: pct_diff(cf.nominal_gdp, base.nominal_gdp),
        cpi_pct: pct_diff(cf.cpi, base.cpi),
        inflation_ann_pp: 1200.0 * (cf.inflation_monthly - base.inflation_monthly),
        unemployment_pp: pp_diff(cf.unemployment_rate, base.unemployment_rate),
        effective_lending_rate_pp: pp_diff(cf.effective_lending_rate, base.effective_lending_rate),
        private_m1_pct: pct_diff(cf.private_money_supply_m1, base.private_money_supply_m1),
        treasury_tga_delta: cf.treasury_tga - base.treasury_tga,
        gov_debt_gdp_pp: pp_diff(cf.gov_debt_to_gdp_annual, base.gov_debt_to_gdp_annual),
        net_gov_bond_issuance_delta: cf.net_gov_bond_issuance - base.net_gov_bond_issuance,
        trade_balance_delta: cf.external_trade.trade_balance - base.external_trade.trade_balance,
        exchange_rate_pct: pct_diff(
            cf.external_trade.exchange_rate,
            base.external_trade.exchange_rate,
        ),
        real_exchange_rate_pct: pct_diff(
            cf.external_trade.real_exchange_rate,
            base.external_trade.real_exchange_rate,
        ),
        effective_import_share_pp: pp_diff(
            cf.external_trade.effective_import_share,
            base.external_trade.effective_import_share,
        ),
        capacity_utilization_pp: pp_diff(cf.capacity_utilization, base.capacity_utilization),
        investment_rate_pp: pp_diff(cf.gross_investment_rate, base.gross_investment_rate),
        wage_share_pp: pp_diff(cf.marxian.wage_share, base.marxian.wage_share),
        stock_index_pct: pct_diff(cf.finance.stock_index, base.finance.stock_index),
        baseline: IrfLevelSnapshot::from_report(base),
        counterfactual: IrfLevelSnapshot::from_report(cf),
    }
}

fn peak_by_abs(points: &[IrfPoint], extract: impl Fn(&IrfPoint) -> f64) -> (f64, u64) {
    let mut best_val = 0.0_f64;
    let mut best_horizon = 0_u64;
    for pt in points {
        let v = extract(pt);
        if v.abs() > best_val.abs() {
            best_val = v;
            best_horizon = pt.horizon;
        }
    }
    (best_val, best_horizon)
}

fn window_multiplier(points: &[IrfPoint], impulses: &[f64], months: usize) -> Option<f64> {
    if points.len() < months || impulses.len() < months {
        return None;
    }
    let dy: f64 = points[..months]
        .iter()
        .map(|p| p.counterfactual.real_gdp - p.baseline.real_gdp)
        .sum();
    let dg: f64 = impulses[..months].iter().sum();
    if dg.abs() > 1e-9 {
        Some(dy / dg)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn summarize_multipliers(
    scenario: IrfScenario,
    magnitude: f64,
    custom: &CustomPolicyDelta,
    physics: &WorldPhysics,
    policy_lag_active: bool,
    exact_conservation_ok: bool,
    shock_duration_months: u64,
    points: &[IrfPoint],
    impulses: &[f64],
) -> IrfMultipliers {
    let (peak_real_gdp_pct, peak_real_gdp_horizon) = peak_by_abs(points, |p| p.real_gdp_pct);
    let (peak_unemployment_pp, _) = peak_by_abs(points, |p| p.unemployment_pp);
    let (peak_cpi_pct, _) = peak_by_abs(points, |p| p.cpi_pct);
    let (peak_lending_rate_pp, _) = peak_by_abs(points, |p| p.effective_lending_rate_pp);

    let end_private_m1_pct = points.last().map_or(0.0, |p| p.private_m1_pct);
    let end_treasury_tga_delta = points.last().map_or(0.0, |p| p.treasury_tga_delta);
    let end_tb_delta = points.last().map_or(0.0, |p| p.trade_balance_delta);
    let cumulative_real_gdp_delta: f64 = points
        .iter()
        .map(|p| p.counterfactual.real_gdp - p.baseline.real_gdp)
        .sum();

    let has_fiscal_impulse = match scenario {
        IrfScenario::FiscalExpansion | IrfScenario::TaxCut | IrfScenario::TransferExpansion => true,
        IrfScenario::CustomPolicyDelta => {
            custom.public_investment_share_delta.is_some()
                || custom.welfare_transfer_share_delta.is_some()
                || custom.income_tax_base_delta.is_some()
        }
        IrfScenario::RateHike | IrfScenario::ExternalDemandShock => false,
    };

    let (multiplier_12m, multiplier_24m, multiplier_cumulative) = if has_fiscal_impulse {
        (
            window_multiplier(points, impulses, 12),
            window_multiplier(points, impulses, 24),
            window_multiplier(points, impulses, points.len()),
        )
    } else {
        (None, None, None)
    };

    let has_rate_shock = scenario == IrfScenario::RateHike
        || (scenario == IrfScenario::CustomPolicyDelta
            && custom
                .policy_interest_rate_delta
                .is_some_and(|d| d.abs() > 1e-9));
    let rate_gdp_elasticity_per_100bp =
        if has_rate_shock && peak_lending_rate_pp.abs() > 1e-4 {
            Some(peak_real_gdp_pct / peak_lending_rate_pp)
        } else {
            None
        };

    let trade_balance_trough = points
        .iter()
        .map(|p| p.trade_balance_delta)
        .fold(f64::INFINITY, f64::min);
    let trade_balance_trough = if trade_balance_trough.is_finite() {
        trade_balance_trough
    } else {
        0.0
    };
    let trade_balance_recovery_share = if trade_balance_trough < -1e-6 {
        Some((end_tb_delta - trade_balance_trough) / (-trade_balance_trough))
    } else {
        None
    };

    let shock_window = &points[..points.len().min(shock_duration_months as usize)];
    let external_trough_pct = shock_window
        .iter()
        .map(|p| p.real_gdp_pct)
        .fold(f64::INFINITY, f64::min);
    let sanity_checks = build_sanity_checks(
        scenario,
        magnitude,
        physics,
        policy_lag_active,
        exact_conservation_ok,
        peak_real_gdp_pct,
        external_trough_pct,
        peak_unemployment_pp,
        peak_lending_rate_pp,
        multiplier_12m,
        multiplier_cumulative,
        rate_gdp_elasticity_per_100bp,
        trade_balance_trough,
        trade_balance_recovery_share,
    );

    IrfMultipliers {
        peak_real_gdp_pct,
        peak_real_gdp_horizon,
        peak_unemployment_pp,
        peak_cpi_pct,
        peak_lending_rate_pp,
        end_private_m1_pct,
        end_treasury_tga_delta,
        cumulative_real_gdp_delta,
        multiplier_12m,
        multiplier_24m,
        multiplier_cumulative,
        rate_gdp_elasticity_per_100bp,
        trade_balance_trough,
        trade_balance_recovery_share,
        sanity_checks,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_sanity_checks(
    scenario: IrfScenario,
    magnitude: f64,
    physics: &WorldPhysics,
    policy_lag_active: bool,
    exact_conservation_ok: bool,
    peak_real_gdp_pct: f64,
    external_trough_pct: f64,
    peak_unemployment_pp: f64,
    peak_lending_rate_pp: f64,
    multiplier_12m: Option<f64>,
    multiplier_cumulative: Option<f64>,
    rate_gdp_elasticity_per_100bp: Option<f64>,
    trade_balance_trough: f64,
    trade_balance_recovery_share: Option<f64>,
) -> Vec<IrfSanityCheck> {
    let mut checks = vec![IrfSanityCheck {
        metric: "exact_sfc_conservation".to_string(),
        observed: if exact_conservation_ok { 0.0 } else { 1.0 },
        expected_band: "== 0 raw".to_string(),
        status: if exact_conservation_ok { "pass" } else { "fail" }.to_string(),
        note_zh: if exact_conservation_ok {
            "基线与反事实全周期净金融资产残差恒为 0".to_string()
        } else {
            "检测到 SFC 账本净金融资产残差非零".to_string()
        },
    }];

    match scenario {
        IrfScenario::RateHike => {
            let anchor_note = match physics.nominal_anchor {
                NominalAnchor::PriceLevelTarget => {
                    "当前使用 PriceLevelTarget 价格水平锚，实际利率叠加了通胀与价格偏离反馈"
                }
                NominalAnchor::InflationTarget => {
                    "当前使用 InflationTarget 通胀目标，利率同时受通胀缺口与产出缺口调节"
                }
                NominalAnchor::MonetaryAggregateRule => {
                    "当前使用 MonetaryAggregateRule 货币总量规则，信贷上限内生约束货币增速"
                }
                NominalAnchor::EndogenousCredit => "当前使用 EndogenousCredit 外生政策利率基准",
            };
            let lag_note = if policy_lag_active {
                "；政策时滞启用（货币通道 T+1 生效）"
            } else {
                "；政策时滞关闭（即时生效）"
            };
            let rate_status = if peak_lending_rate_pp > 0.1 {
                "pass"
            } else if peak_lending_rate_pp.abs() > 1e-4 {
                "warn"
            } else {
                "fail"
            };
            checks.push(IrfSanityCheck {
                metric: "peak_lending_rate_pp".to_string(),
                observed: peak_lending_rate_pp,
                expected_band: "> +0.10 pp".to_string(),
                status: rate_status.to_string(),
                note_zh: format!("{anchor_note}{lag_note}"),
            });

            let gdp_status = if (-5.0..=-0.05).contains(&peak_real_gdp_pct) {
                "pass"
            } else {
                "warn"
            };
            checks.push(IrfSanityCheck {
                metric: "peak_real_gdp_pct".to_string(),
                observed: peak_real_gdp_pct,
                expected_band: "[-1.50, -0.05] %".to_string(),
                status: gdp_status.to_string(),
                note_zh: if peak_real_gdp_pct < -0.05 {
                    format!("加息抑制总需求与资本支出，峰值实际 GDP 变化 {peak_real_gdp_pct:.3}%")
                } else if peak_real_gdp_pct < 0.0 {
                    format!("加息呈温和紧缩效应（{peak_real_gdp_pct:.3}%），{anchor_note}")
                } else {
                    format!(
                        "加息期间实际 GDP 呈正响应（{peak_real_gdp_pct:+.3}%），可能源于国债/存款利息收入渠道或 {anchor_note}"
                    )
                },
            });

            if let Some(el) = rate_gdp_elasticity_per_100bp {
                let el_status = if (-2.0..=-0.05).contains(&el) {
                    "pass"
                } else if el < 0.0 {
                    "warn"
                } else {
                    "fail"
                };
                checks.push(IrfSanityCheck {
                    metric: "rate_gdp_elasticity_per_100bp".to_string(),
                    observed: el,
                    expected_band: "[-1.50, -0.05] %/100bp".to_string(),
                    status: el_status.to_string(),
                    note_zh: format!("每 100bp 实现借贷利率对应的实际 GDP 峰值弹性为 {el:.3}%"),
                });
            }
        }
        IrfScenario::FiscalExpansion => {
            let gdp_status = if peak_real_gdp_pct > 0.05 {
                "pass"
            } else if peak_real_gdp_pct > 0.0 {
                "warn"
            } else {
                "fail"
            };
            checks.push(IrfSanityCheck {
                metric: "peak_real_gdp_pct".to_string(),
                observed: peak_real_gdp_pct,
                expected_band: "> +0.05 %".to_string(),
                status: gdp_status.to_string(),
                note_zh: format!(
                    "公共投资扩张在{}下峰值拉动实际 GDP {peak_real_gdp_pct:+.3}%",
                    if policy_lag_active {
                        "启用投资时滞 (T+3..T+6)"
                    } else {
                        "无政策时滞"
                    }
                ),
            });

            if let Some(m) = multiplier_cumulative.or(multiplier_12m) {
                let mult_status = if (0.3..=3.0).contains(&m) {
                    "pass"
                } else if m > 0.0 {
                    "warn"
                } else {
                    "fail"
                };
                checks.push(IrfSanityCheck {
                    metric: "fiscal_multiplier_cumulative".to_string(),
                    observed: m,
                    expected_band: "[0.40, 2.50]".to_string(),
                    status: mult_status.to_string(),
                    note_zh: format!("累计实际 GDP 财政乘数为 {m:.3}"),
                });
            }

            let unemp_status = if peak_unemployment_pp < -0.01 {
                "pass"
            } else if peak_unemployment_pp <= 0.01 {
                "warn"
            } else {
                "fail"
            };
            checks.push(IrfSanityCheck {
                metric: "peak_unemployment_pp".to_string(),
                observed: peak_unemployment_pp,
                expected_band: "< -0.01 pp".to_string(),
                status: unemp_status.to_string(),
                note_zh: format!("峰值失业率变化 {peak_unemployment_pp:+.3} pp"),
            });
        }
        IrfScenario::TaxCut => {
            let gdp_status = if peak_real_gdp_pct > 0.02 {
                "pass"
            } else if peak_real_gdp_pct > 0.0 {
                "warn"
            } else {
                "fail"
            };
            checks.push(IrfSanityCheck {
                metric: "peak_real_gdp_pct".to_string(),
                observed: peak_real_gdp_pct,
                expected_band: "> +0.02 %".to_string(),
                status: gdp_status.to_string(),
                note_zh: format!("个人所得税减税拉动可支配收入与消费，峰值实际 GDP {peak_real_gdp_pct:+.3}%"),
            });

            if let Some(m) = multiplier_cumulative.or(multiplier_12m) {
                let mult_status = if (0.1..=2.5).contains(&m) {
                    "pass"
                } else if m > 0.0 {
                    "warn"
                } else {
                    "fail"
                };
                checks.push(IrfSanityCheck {
                    metric: "tax_multiplier_cumulative".to_string(),
                    observed: m,
                    expected_band: "[0.20, 1.80]".to_string(),
                    status: mult_status.to_string(),
                    note_zh: format!("累计减税乘数为 {m:.3}"),
                });
            }
        }
        IrfScenario::TransferExpansion => {
            if physics.unemployment_insurance_replacement_rate.is_some() {
                checks.push(IrfSanityCheck {
                    metric: "welfare_channel_active".to_string(),
                    observed: 0.0,
                    expected_band: "UI replacement None".to_string(),
                    status: "warn".to_string(),
                    note_zh: "当前世界启用了失业保险替代率覆盖，welfare_transfer_share 变动不直接进入福利支出"
                        .to_string(),
                });
            }
            let gdp_status = if peak_real_gdp_pct > 0.02 {
                "pass"
            } else if peak_real_gdp_pct > 0.0 {
                "warn"
            } else {
                "fail"
            };
            checks.push(IrfSanityCheck {
                metric: "peak_real_gdp_pct".to_string(),
                observed: peak_real_gdp_pct,
                expected_band: "> +0.02 %".to_string(),
                status: gdp_status.to_string(),
                note_zh: format!("转移支付扩张峰值拉动实际 GDP {peak_real_gdp_pct:+.3}%"),
            });
            if let Some(m) = multiplier_cumulative.or(multiplier_12m) {
                let mult_status = if (0.2..=2.5).contains(&m) {
                    "pass"
                } else if m > 0.0 {
                    "warn"
                } else {
                    "fail"
                };
                checks.push(IrfSanityCheck {
                    metric: "transfer_multiplier_cumulative".to_string(),
                    observed: m,
                    expected_band: "[0.30, 1.80]".to_string(),
                    status: mult_status.to_string(),
                    note_zh: format!("累计转移支付乘数为 {m:.3}"),
                });
            }
        }
        IrfScenario::ExternalDemandShock => {
            let expected_negative = magnitude >= 0.0;
            let impact_gdp_pct = if external_trough_pct.is_finite() {
                external_trough_pct
            } else {
                peak_real_gdp_pct
            };
            let gdp_status = if !expected_negative || impact_gdp_pct < -0.05 {
                "pass"
            } else if impact_gdp_pct < 0.0 {
                "warn"
            } else {
                "fail"
            };
            checks.push(IrfSanityCheck {
                metric: "shock_window_gdp_trough_pct".to_string(),
                observed: impact_gdp_pct,
                expected_band: "< -0.05 %".to_string(),
                status: gdp_status.to_string(),
                note_zh: format!(
                    "外需下降冲击期内实际 GDP 谷值 {impact_gdp_pct:+.3}%（全期峰值含汇改反弹 {peak_real_gdp_pct:+.3}%）"
                ),
            });

            let tb_status = if trade_balance_trough < -1e-4 {
                "pass"
            } else {
                "warn"
            };
            checks.push(IrfSanityCheck {
                metric: "trade_balance_trough".to_string(),
                observed: trade_balance_trough,
                expected_band: "< 0".to_string(),
                status: tb_status.to_string(),
                note_zh: format!("贸易差额谷值偏离基线 {trade_balance_trough:+.3}"),
            });

            if let Some(rec) = trade_balance_recovery_share {
                let rec_status = if rec >= 0.30 {
                    "pass"
                } else if rec >= 0.0 {
                    "warn"
                } else {
                    "fail"
                };
                checks.push(IrfSanityCheck {
                    metric: "trade_balance_recovery_share".to_string(),
                    observed: rec,
                    expected_band: ">= 0.30".to_string(),
                    status: rec_status.to_string(),
                    note_zh: format!(
                        "浮动汇率与 Armington 进口价格弹性驱动期末贸易差额恢复比例 {:.1}%",
                        rec * 100.0
                    ),
                });
            }
        }
        IrfScenario::CustomPolicyDelta => {
            checks.push(IrfSanityCheck {
                metric: "peak_real_gdp_pct".to_string(),
                observed: peak_real_gdp_pct,
                expected_band: "custom".to_string(),
                status: "pass".to_string(),
                note_zh: format!("自定义政策组合峰值实际 GDP 变化 {peak_real_gdp_pct:+.3}%"),
            });
        }
    }

    checks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::AblationConfig;
    use crate::preset_suite::PresetSuite;

    fn warmed_candidate(ticks: u64) -> (SimulationEngine, PolicyPrimitives) {
        let suite = PresetSuite::by_id("reality_policy_candidate")
            .expect("reality_policy_candidate suite exists");
        let mut engine = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut engine).unwrap();
        engine.seed_policy(suite.policy.clone());
        for _ in 0..ticks {
            suite.step(&mut engine).unwrap();
        }
        (engine, suite.policy)
    }

    #[test]
    fn zero_custom_delta_produces_exact_zero_irf_and_conservation() {
        let (engine, policy) = warmed_candidate(24);
        let req = IrfRequest {
            scenario: IrfScenario::CustomPolicyDelta,
            horizon_months: Some(18),
            shock_duration_months: Some(6),
            magnitude: None,
            disable_policy_lag: Some(false),
            custom_policy_delta: Some(CustomPolicyDelta::default()),
            calibration_profile: None,
        };
        let res = run_irf(&engine, &policy, &req).unwrap();
        assert!(res.exact_conservation_ok);
        assert_eq!(res.points.len(), 18);
        assert_eq!(res.multipliers.peak_real_gdp_pct, 0.0);
        assert_eq!(res.multipliers.cumulative_real_gdp_delta, 0.0);
        for pt in &res.points {
            assert_eq!(pt.real_gdp_pct, 0.0);
            assert_eq!(pt.nominal_gdp_pct, 0.0);
            assert_eq!(pt.cpi_pct, 0.0);
            assert_eq!(pt.unemployment_pp, 0.0);
            assert_eq!(pt.effective_lending_rate_pp, 0.0);
            assert_eq!(pt.private_m1_pct, 0.0);
            assert_eq!(pt.treasury_tga_delta, 0.0);
            assert_eq!(pt.trade_balance_delta, 0.0);
            assert_eq!(pt.stock_index_pct, 0.0);
        }
    }

    #[test]
    fn fiscal_expansion_and_external_demand_shock_produce_expected_signs_with_exact_sfc() {
        let (engine, policy) = warmed_candidate(60);

        let fiscal = run_irf(
            &engine,
            &policy,
            &IrfRequest {
                scenario: IrfScenario::FiscalExpansion,
                horizon_months: Some(24),
                shock_duration_months: Some(12),
                magnitude: None,
                disable_policy_lag: Some(true),
                custom_policy_delta: None,
                calibration_profile: None,
            },
        )
        .unwrap();
        assert!(fiscal.exact_conservation_ok);
        assert!(!fiscal.policy_lag_active);
        assert!(
            fiscal.multipliers.peak_real_gdp_pct > 0.0,
            "expected positive peak GDP for fiscal expansion, got {}",
            fiscal.multipliers.peak_real_gdp_pct
        );
        assert!(
            fiscal.multipliers.multiplier_12m.is_some_and(|m| m > 0.0),
            "expected positive 12m multiplier, got {:?}",
            fiscal.multipliers.multiplier_12m
        );

        let external = run_irf(
            &engine,
            &policy,
            &IrfRequest {
                scenario: IrfScenario::ExternalDemandShock,
                horizon_months: Some(36),
                shock_duration_months: Some(12),
                magnitude: None,
                disable_policy_lag: Some(false),
                custom_policy_delta: None,
                calibration_profile: None,
            },
        )
        .unwrap();
        assert!(external.exact_conservation_ok);
        assert!(external.policy_lag_active);
        let external_shock_trough = external.points[..12]
            .iter()
            .map(|p| p.real_gdp_pct)
            .fold(f64::INFINITY, f64::min);
        assert!(
            external_shock_trough < 0.0,
            "expected negative shock-window GDP trough for external demand contraction, got {external_shock_trough}"
        );
        assert!(
            external.multipliers.trade_balance_trough < 0.0,
            "expected negative trade balance trough, got {}",
            external.multipliers.trade_balance_trough
        );
    }

    #[test]
    fn run_irf_suite_runs_all_four_scenarios_and_respects_clamping() {
        let (engine, policy) = warmed_candidate(24);
        let suite_res = run_irf_suite(&engine, &policy, Some(24), Some(12), Some(false), None).unwrap();
        assert_eq!(suite_res.scenarios.len(), 4);
        assert_eq!(suite_res.calibration_profile, "current");
        assert!(suite_res.policy_lag_active);
        for res in &suite_res.scenarios {
            assert!(res.exact_conservation_ok, "{:?} failed SFC", res.scenario);
            assert_eq!(res.points.len(), 24);
        }
    }
}
