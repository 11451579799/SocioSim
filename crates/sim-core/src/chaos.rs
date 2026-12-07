use std::collections::BTreeMap;

use crate::engine::{AblationConfig, SimulationEngine};
use crate::physics::{BudgetConstraint, CreditRegime, PriceRegime, WageRegime, WorldPhysics};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "chaos-gpu")]
mod gpu;

const DEFAULT_STEPS: usize = 2_048;
const MAX_STEPS: usize = 20_000;
const MAX_SWEEP_POINTS: usize = 128;
const MAX_GRID_AXIS: usize = 256;
const MAX_GRID_ITERATIONS: usize = 160_000_000;
const SWEEP_TAIL: usize = 512;
const SWEEP_SAMPLES: usize = 32;
const BASIN_AXIS: usize = 32;
const BASIN_MAX_STEPS: usize = 1_024;

type State = [f64; 3];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChaosModel {
    #[default]
    #[serde(alias = "KeenGoodwinMinsky")]
    KeenGoodwinMinsky,
    #[serde(alias = "BrockHommesAsset")]
    BrockHommesAsset,
    #[serde(alias = "CobwebLaggedInventory")]
    CobwebLaggedInventory,
    LiveWorld,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChaosRequest {
    pub model: ChaosModel,
    pub steps: Option<usize>,
    pub sweep_param: Option<String>,
    pub sweep_min: Option<f64>,
    pub sweep_max: Option<f64>,
    pub sweep_steps: Option<usize>,
    pub sweep_y_param: Option<String>,
    pub sweep_y_min: Option<f64>,
    pub sweep_y_max: Option<f64>,
    pub sweep_y_steps: Option<usize>,
    pub basin: Option<bool>,
    pub physics: Option<WorldPhysics>,
    #[serde(default)]
    pub params: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChaosRegime {
    ConvergentFixedPoint,
    LimitCycle,
    ChaoticAttractor,
    DivergentBreakdown,
    ObservedTrajectory,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChaosResult {
    /// One state per successful integration step or map iteration.
    pub trajectory: Vec<[f64; 3]>,
    pub lyapunov_lambda: Option<f64>,
    pub regime: ChaosRegime,
    pub bifurcation: Vec<BifurcationPoint>,
    pub steps_completed: usize,
    pub state_labels: [String; 3],
    pub lyapunov_time_unit: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resolved_params: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweep_backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basin: Option<LyapunovBasin>,
}

/// Finite-time Lyapunov exponents on an initial-state section at fixed Y.
/// Samples are row-major, with X varying fastest and Z increasing by row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyapunovBasin {
    pub width: usize,
    pub height: usize,
    pub x_min: f64,
    pub x_max: f64,
    pub z_min: f64,
    pub z_max: f64,
    pub lambda: Vec<Option<f64>>,
    pub backend: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BifurcationPoint {
    pub parameter: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter_y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lyapunov_lambda: Option<f64>,
    /// Extrema of the first state coordinate over the retained tail.
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub samples: Vec<f64>,
}

struct ParameterValues(BTreeMap<String, f64>);

impl ParameterValues {
    fn take(&mut self, name: &str, default: f64, min: f64, max: f64) -> Result<f64, String> {
        let value = self.0.remove(name).unwrap_or(default);
        if !value.is_finite() || !(min..=max).contains(&value) {
            return Err(format!(
                "parameter {name} must be finite and in [{min}, {max}]"
            ));
        }
        Ok(value)
    }
}

#[derive(Clone, Copy)]
struct Keen {
    productivity_growth: f64,
    population_growth: f64,
    depreciation: f64,
    capital_output_ratio: f64,
    interest_rate: f64,
    phillips_slope: f64,
    employment_target: f64,
    investment_floor: f64,
    investment_scale: f64,
    investment_sensitivity: f64,
    investment_center: f64,
    dt: f64,
}

impl Keen {
    // Debt-financed investment and a profit-share investment function follow
    // the Keen model. Phillips wage growth is linear around the target.
    fn derivative(self, [wage, employment, debt]: State) -> State {
        let profit = 1.0 - wage - self.interest_rate * debt;
        let investment = self.investment_floor
            + self.investment_scale
                * (self.investment_sensitivity * (profit - self.investment_center)).exp();
        let output_growth = investment / self.capital_output_ratio - self.depreciation;
        let wage_growth_minus_productivity =
            self.phillips_slope * (employment - self.employment_target);
        [
            wage * wage_growth_minus_productivity,
            employment * (output_growth - self.productivity_growth - self.population_growth),
            investment - profit - debt * output_growth,
        ]
    }

    fn step(self, state: State) -> State {
        let k1 = self.derivative(state);
        let k2 = self.derivative(add_scaled(state, k1, self.dt / 2.0));
        let k3 = self.derivative(add_scaled(state, k2, self.dt / 2.0));
        let k4 = self.derivative(add_scaled(state, k3, self.dt));
        std::array::from_fn(|i| {
            state[i] + self.dt / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i])
        })
    }
}

fn add_scaled(state: State, delta: State, scale: f64) -> State {
    std::array::from_fn(|i| state[i] + scale * delta[i])
}

#[derive(Clone, Copy)]
struct BrockHommes {
    trend: f64,
    bias: f64,
    intensity: f64,
    gross_return: f64,
}

impl BrockHommes {
    fn step(self, [current, previous, older]: State) -> State {
        // Fundamentalists forecast zero deviation. Relative realized profits
        // factor into the excess return and the difference between forecasts.
        let relative_profit =
            (current - self.gross_return * previous) * (self.trend * older + self.bias);
        let chartist_weight = logistic(self.intensity * relative_profit);
        let next = chartist_weight * (self.trend * current + self.bias) / self.gross_return;
        [next, current, previous]
    }
}

fn logistic(log_odds: f64) -> f64 {
    if log_odds >= 0.0 {
        1.0 / (1.0 + (-log_odds).exp())
    } else {
        let odds = log_odds.exp();
        odds / (1.0 + odds)
    }
}

#[derive(Clone, Copy)]
struct Cobweb {
    supply_elasticity: f64,
    demand_elasticity: f64,
    inventory_retention: f64,
    price_adjustment: f64,
}

impl Cobweb {
    fn step(self, [log_price, lagged_log_price, inventory]: State) -> State {
        // Both flows equal one at the reference price. Production enters
        // inventory with a one-period lag. Negative inventory denotes backlog.
        let supply = 2.0 * logistic(self.supply_elasticity * lagged_log_price);
        let demand = 2.0 * logistic(-self.demand_elasticity * log_price);
        let next_inventory = self.inventory_retention * inventory + supply - demand;
        let next_price = log_price - self.price_adjustment * next_inventory;
        [next_price, log_price, next_inventory]
    }
}

#[derive(Clone, Copy)]
enum Dynamics {
    Keen(Keen),
    BrockHommes(BrockHommes),
    Cobweb(Cobweb),
}

impl Dynamics {
    fn configured(
        model: ChaosModel,
        values: BTreeMap<String, f64>,
    ) -> Result<(Self, State), String> {
        let mut params = ParameterValues(values);
        let configured = match model {
            ChaosModel::KeenGoodwinMinsky => (
                Self::Keen(Keen {
                    productivity_growth: params.take("productivity_growth", 0.02, 0.0, 0.25)?,
                    population_growth: params.take("population_growth", 0.01, 0.0, 0.25)?,
                    depreciation: params.take("depreciation", 0.04, 0.0, 0.5)?,
                    capital_output_ratio: params.take("capital_output_ratio", 3.0, 0.5, 20.0)?,
                    interest_rate: params.take("interest_rate", 0.05, 0.0, 0.5)?,
                    phillips_slope: params.take("phillips_slope", 0.5, 0.0, 5.0)?,
                    employment_target: params.take("employment_target", 0.9, 0.0, 1.0)?,
                    investment_floor: params.take("investment_floor", 0.01, 0.0, 0.5)?,
                    investment_scale: params.take("investment_scale", 0.22, 0.001, 1.0)?,
                    investment_sensitivity: params.take(
                        "investment_sensitivity",
                        8.0,
                        0.0,
                        30.0,
                    )?,
                    investment_center: params.take("investment_center", 0.2, -1.0, 1.0)?,
                    dt: params.take("dt", 0.05, 0.001, 0.25)?,
                }),
                [
                    params.take("initial_wage_share", 0.75, 0.001, 0.999)?,
                    params.take("initial_employment", 0.88, 0.001, 0.999)?,
                    params.take("initial_debt_ratio", 0.3, -5.0, 10.0)?,
                ],
            ),
            ChaosModel::BrockHommesAsset => (
                Self::BrockHommes(BrockHommes {
                    trend: params.take("chartist_trend", 1.2, -6.0, 6.0)?,
                    bias: params.take("chartist_bias", 0.2, -2.0, 2.0)?,
                    intensity: params.take("choice_intensity", 10.0, 0.0, 5_000.0)?,
                    gross_return: params.take("gross_return", 1.01, 1.0, 2.0)?,
                }),
                [
                    params.take("initial_deviation", 0.1, -10.0, 10.0)?,
                    0.0,
                    0.0,
                ],
            ),
            ChaosModel::CobwebLaggedInventory => (
                Self::Cobweb(Cobweb {
                    supply_elasticity: params.take("supply_elasticity", 0.75, 0.01, 20.0)?,
                    demand_elasticity: params.take("demand_elasticity", 1.0, 0.01, 20.0)?,
                    inventory_retention: params.take("inventory_retention", 0.35, 0.0, 0.99)?,
                    price_adjustment: params.take("price_adjustment", 0.8, 0.0, 20.0)?,
                }),
                [
                    params.take("initial_log_price", 0.2, -20.0, 20.0)?,
                    0.0,
                    params.take("initial_inventory", 0.0, -10.0, 10.0)?,
                ],
            ),
            ChaosModel::LiveWorld => return Err("live_world is a macro simulation".into()),
        };
        if let Some(name) = params.0.keys().next() {
            return Err(format!("unrecognized parameter {name} for {model:?}"));
        }
        Ok(configured)
    }

    fn step(self, state: State) -> Option<State> {
        let next = match self {
            Self::Keen(model) => model.step(state),
            Self::BrockHommes(model) => model.step(state),
            Self::Cobweb(model) => model.step(state),
        };
        let within_bounds = next
            .iter()
            .all(|value| value.is_finite() && value.abs() <= 1.0e6);
        let within_domain = match self {
            Self::Keen(_) => next[0] > 0.0 && next[0] <= 1.0 && next[1] > 0.0 && next[1] <= 1.0,
            _ => true,
        };
        (within_bounds && within_domain).then_some(next)
    }

    fn state_labels(self) -> [String; 3] {
        match self {
            Self::Keen(_) => ["wage_share", "employment_rate", "debt_ratio"],
            Self::BrockHommes(_) => [
                "price_deviation",
                "lagged_price_deviation",
                "twice_lagged_price_deviation",
            ],
            Self::Cobweb(_) => ["log_price", "lagged_log_price", "inventory_deviation"],
        }
        .map(str::to_owned)
    }

    fn step_duration(self) -> f64 {
        match self {
            Self::Keen(model) => model.dt,
            _ => 1.0,
        }
    }

    fn time_unit(self) -> &'static str {
        match self {
            Self::Keen(_) => "model_time",
            _ => "tick",
        }
    }
}

pub fn run_chaos_experiment(req: ChaosRequest) -> Result<ChaosResult, String> {
    run_chaos_experiment_with_engine(req, None)
}

pub fn run_chaos_experiment_with_engine(
    mut req: ChaosRequest,
    engine: Option<&SimulationEngine>,
) -> Result<ChaosResult, String> {
    if let Some(physics) = &req.physics {
        physics.validate_physics()?;
    }
    if req.model == ChaosModel::LiveWorld {
        return live_world_trajectory(req, engine);
    }
    let steps = req.steps.unwrap_or(DEFAULT_STEPS);
    if !(32..=MAX_STEPS).contains(&steps) {
        return Err(format!("steps must be in [32, {MAX_STEPS}]"));
    }
    if let Some(physics) = req
        .physics
        .as_ref()
        .or(engine.map(|world| &world.state.world_physics))
    {
        let mut defaults = physics_defaults(req.model, physics);
        defaults.append(&mut req.params);
        req.params = defaults;
    }
    let (dynamics, initial) = Dynamics::configured(req.model, req.params.clone())?;
    let sweep = configure_sweep(&req, steps)?;
    let mut trajectory = Vec::with_capacity(steps);
    let completed = iterate(dynamics, initial, steps, |_, state| trajectory.push(state));
    let (regime, lyapunov_lambda) = if completed {
        classify(dynamics, &trajectory[trajectory.len() / 2..])
    } else {
        (ChaosRegime::DivergentBreakdown, None)
    };
    let (bifurcation, sweep_backend) = summarize_sweep(sweep, steps);
    let basin = req
        .basin
        .unwrap_or_default()
        .then(|| phase_basin(dynamics, initial, &trajectory, steps));
    Ok(ChaosResult {
        steps_completed: trajectory.len(),
        trajectory,
        lyapunov_lambda,
        regime,
        bifurcation,
        state_labels: dynamics.state_labels(),
        lyapunov_time_unit: dynamics.time_unit().to_owned(),
        resolved_params: req.params,
        sweep_backend,
        basin,
    })
}

fn physics_defaults(model: ChaosModel, physics: &WorldPhysics) -> BTreeMap<String, f64> {
    let values: &[(&str, f64)] = match model {
        ChaosModel::KeenGoodwinMinsky => {
            // Translate the monthly wage slope to the attractor's model-time
            // scale. Each wage closure contributes its local response around
            // the employment target, rather than changing the ODE's structure.
            // Convert monthly phillips_slope to the annual Keen-Goodwin-Minsky ODE
            // time scale (~12 months/year), preserving regime ordering:
            // RigidSticky < PhillipsCurve <= MarxianReserveArmy < MarketClearing.
            let wage_response = match physics.wage_regime {
                WageRegime::RigidSticky => 10.0,
                WageRegime::PhillipsCurve => 12.0,
                WageRegime::MarxianReserveArmy => 16.0,
                WageRegime::MarketClearing => 18.0,
            };
            let budget_scale = match physics.budget_constraint {
                BudgetConstraint::LegacyPolicyDriven => 0.22,
                BudgetConstraint::HardBudget => 0.20,
                BudgetConstraint::SoftBudgetWithMonetaryBackstop => 0.24,
            };
            let credit_transmission = match physics.credit_regime {
                CreditRegime::EndogenousDepositCreation => 1.0,
                CreditRegime::ReserveConstrainedLoanableFunds => 0.88,
                CreditRegime::StateQuotaPriority => 0.95,
            };
            &[
                (
                    "phillips_slope",
                    (physics.phillips_slope * wage_response).min(5.0),
                ),
                ("employment_target", physics.target_employment),
                // Keep the initial state at the same -0.02 displacement below employment_target
                // as Keen's canonical (0.88 vs 0.90) baseline when target_employment shifts.
                (
                    "initial_employment",
                    (physics.target_employment - 0.02).clamp(0.50, 0.97),
                ),
                ("investment_scale", budget_scale * credit_transmission),
                (
                    "investment_sensitivity",
                    5.0 + 3.0 * physics.external_finance_elasticity,
                ),
            ]
        }
        ChaosModel::BrockHommesAsset => &[
            ("choice_intensity", 10.0 * physics.brock_hommes_beta),
            (
                "chartist_trend",
                0.95 + 1.8 * physics.price_adjustment_speed,
            ),
            (
                "chartist_bias",
                match physics.price_regime {
                    PriceRegime::Administered => 0.03,
                    PriceRegime::BrockHommes => 0.25,
                    PriceRegime::CostPlusMarkup => 0.12 + 0.3 * physics.cost_markup,
                    PriceRegime::LaborValueAnchored => 0.2 * (1.0 - physics.labor_value_weight),
                    _ => 0.2,
                },
            ),
        ],
        ChaosModel::CobwebLaggedInventory => &[
            (
                "inventory_retention",
                (1.0 - physics.inventory_lag).min(0.99),
            ),
            (
                "supply_elasticity",
                0.75 + physics.input_substitution_elasticity * 0.7,
            ),
            (
                "price_adjustment",
                (physics.price_adjustment_speed
                    * match physics.price_regime {
                        PriceRegime::Administered => 0.5,
                        PriceRegime::CostPlusMarkup => 3.5,
                        PriceRegime::LaborValueAnchored => 4.0 - 2.0 * physics.labor_value_weight,
                        _ => 6.0,
                    }),
            ),
        ],
        ChaosModel::LiveWorld => &[],
    };
    values
        .iter()
        .map(|(key, value)| ((*key).into(), *value))
        .collect()
}

fn live_world_trajectory(
    req: ChaosRequest,
    engine: Option<&SimulationEngine>,
) -> Result<ChaosResult, String> {
    let steps = req.steps.unwrap_or(240);
    if !(1..=2400).contains(&steps) {
        return Err("live_world steps must be in [1, 2400]".into());
    }
    if !req.params.is_empty() || sweep_axes(&req)?.is_some() || req.basin.unwrap_or_default() {
        return Err("live_world does not take theoretical parameters, sweeps, or basins".into());
    }
    let mut fork = engine
        .map(SimulationEngine::fork)
        .unwrap_or_else(|| SimulationEngine::new(42, AblationConfig::default()));
    if let Some(physics) = req.physics {
        fork.set_world_physics(physics)?;
    }
    let policy = fork.state.policy.clone();
    let mut trajectory = Vec::with_capacity(steps);
    for _ in 0..steps {
        let report = fork
            .step(policy.clone())
            .map_err(|error| error.to_string())?;
        trajectory.push([
            report.marxian.wage_share,
            report.marxian.employment_rate,
            report.private_debt_to_gdp_annual,
        ]);
    }
    Ok(ChaosResult {
        trajectory,
        lyapunov_lambda: None,
        regime: ChaosRegime::ObservedTrajectory,
        bifurcation: Vec::new(),
        steps_completed: steps,
        state_labels: ["wage_share", "employment_rate", "debt_ratio"].map(str::to_owned),
        lyapunov_time_unit: "month".into(),
        resolved_params: BTreeMap::new(),
        sweep_backend: None,
        basin: None,
    })
}

struct SweepAxis<'a> {
    name: &'a str,
    min: f64,
    max: f64,
    count: usize,
}

impl<'a> SweepAxis<'a> {
    fn parse(
        name: Option<&'a str>,
        min: Option<f64>,
        max: Option<f64>,
        count: Option<usize>,
    ) -> Result<Option<Self>, String> {
        match (name, min, max, count) {
            (None, None, None, None) => Ok(None),
            (Some(name), Some(min), Some(max), Some(count))
                if min.is_finite() && max.is_finite() && min < max =>
            {
                Ok(Some(Self {
                    name,
                    min,
                    max,
                    count,
                }))
            }
            (Some(_), Some(_), Some(_), Some(_)) => {
                Err("sweep bounds must be finite with min < max".into())
            }
            _ => Err("a sweep axis's param, min, max and steps must be supplied together".into()),
        }
    }

    fn at(&self, index: usize) -> f64 {
        if index == self.count - 1 {
            self.max
        } else {
            self.min + (self.max - self.min) * index as f64 / (self.count - 1) as f64
        }
    }

    fn validate(&self, req: &ChaosRequest, maximum: usize) -> Result<(), String> {
        if !(2..=maximum).contains(&self.count) {
            return Err(format!("sweep steps per axis must be in [2, {maximum}]"));
        }
        let mut params = req.params.clone();
        for value in [self.min, self.max] {
            params.insert(self.name.into(), value);
            Dynamics::configured(req.model, params.clone())?;
        }
        Ok(())
    }
}

fn sweep_axes(
    req: &ChaosRequest,
) -> Result<Option<(SweepAxis<'_>, Option<SweepAxis<'_>>)>, String> {
    let x = SweepAxis::parse(
        req.sweep_param.as_deref(),
        req.sweep_min,
        req.sweep_max,
        req.sweep_steps,
    )?;
    let y = SweepAxis::parse(
        req.sweep_y_param.as_deref(),
        req.sweep_y_min,
        req.sweep_y_max,
        req.sweep_y_steps,
    )?;
    match (x, y) {
        (None, None) => Ok(None),
        (None, Some(_)) => Err("the second sweep axis requires a first sweep axis".into()),
        (Some(x), Some(y)) if x.name == y.name => {
            Err("sweep axis parameters must be distinct".into())
        }
        (Some(x), y) => Ok(Some((x, y))),
    }
}

struct SweepJob {
    x: f64,
    y: Option<f64>,
    model: Dynamics,
    initial: State,
}

fn configure_sweep(req: &ChaosRequest, steps: usize) -> Result<Vec<SweepJob>, String> {
    let Some((x, y)) = sweep_axes(req)? else {
        return Ok(Vec::new());
    };
    x.validate(
        req,
        if y.is_some() {
            MAX_GRID_AXIS
        } else {
            MAX_SWEEP_POINTS
        },
    )?;
    if let Some(y) = &y {
        y.validate(req, MAX_GRID_AXIS)?;
    }
    let rows = y.as_ref().map_or(1, |axis| axis.count);
    if x.count * rows * steps > MAX_GRID_ITERATIONS {
        return Err(format!(
            "sweep exceeds {MAX_GRID_ITERATIONS} trajectory steps; reduce resolution or steps"
        ));
    }
    (0..x.count * rows)
        .into_par_iter()
        .map(|index| {
            let x_value = x.at(index % x.count);
            let mut params = req.params.clone();
            params.insert(x.name.into(), x_value);
            let y_value = y.as_ref().map(|axis| {
                let value = axis.at(index / x.count);
                params.insert(axis.name.into(), value);
                value
            });
            let (model, initial) = Dynamics::configured(req.model, params)?;
            Ok(SweepJob {
                x: x_value,
                y: y_value,
                model,
                initial,
            })
        })
        .collect()
}

fn summarize_sweep(jobs: Vec<SweepJob>, steps: usize) -> (Vec<BifurcationPoint>, Option<String>) {
    let Some(first) = jobs.first() else {
        return (Vec::new(), None);
    };
    let dense = first.y.is_some();
    #[cfg(feature = "chaos-gpu")]
    if dense && jobs.len() >= 4096 {
        if let Some(points) = gpu::run(&jobs, steps) {
            return (points, Some("wgpu".into()));
        }
    }
    let points = jobs
        .into_par_iter()
        .map(|job| {
            if dense {
                grid_point(job, steps)
            } else {
                sweep_point(job.x, job.model, job.initial, steps)
            }
        })
        .collect();
    (points, Some("rayon".into()))
}

fn phase_basin(model: Dynamics, initial: State, orbit: &[State], steps: usize) -> LyapunovBasin {
    let bounds = |coordinate: usize, min_radius: f64| {
        let (low, high) = coordinate_extent(orbit, coordinate);
        let start = initial[coordinate];
        let padding = ((high - low) * 0.10).max(min_radius);
        [low.min(start) - padding, high.max(start) + padding]
    };
    let (mut x, z) = match model {
        Dynamics::Keen(_) => (bounds(0, 0.06), bounds(2, 0.15)),
        Dynamics::BrockHommes(_) => (bounds(0, 0.12), bounds(2, 0.12)),
        Dynamics::Cobweb(_) => (bounds(0, 0.25), bounds(2, 0.25)),
    };
    if matches!(model, Dynamics::Keen(_)) {
        x = [x[0].max(0.001), x[1].min(0.999)];
    }
    let sample = |[min, max]: [f64; 2], index: usize| {
        min + (max - min) * index as f64 / (BASIN_AXIS - 1) as f64
    };
    let jobs: Vec<_> = (0..BASIN_AXIS)
        .flat_map(|row| {
            (0..BASIN_AXIS).map(move |column| {
                let x = sample(x, column);
                let z = sample(z, row);
                SweepJob {
                    x,
                    y: Some(z),
                    model,
                    initial: [x, initial[1], z],
                }
            })
        })
        .collect();
    let steps = steps.min(BASIN_MAX_STEPS);
    #[cfg(feature = "chaos-gpu")]
    let gpu_points = gpu::run(&jobs, steps);
    #[cfg(not(feature = "chaos-gpu"))]
    let gpu_points: Option<Vec<BifurcationPoint>> = None;
    let (points, backend) = match gpu_points {
        Some(points) => (points, "wgpu"),
        None => (
            jobs.into_par_iter().map(|job| grid_point(job, steps)).collect(),
            "rayon",
        ),
    };
    LyapunovBasin {
        width: BASIN_AXIS,
        height: BASIN_AXIS,
        x_min: x[0],
        x_max: x[1],
        z_min: z[0],
        z_max: z[1],
        lambda: points.into_iter().map(|point| point.lyapunov_lambda).collect(),
        backend: backend.into(),
    }
}

// Renormalized separation of neighboring trajectories estimates the largest
// Lyapunov exponent over the retained orbit after discarding the transient.
fn grid_point(job: SweepJob, steps: usize) -> BifurcationPoint {
    let mut result = BifurcationPoint {
        parameter: job.x,
        parameter_y: job.y,
        lyapunov_lambda: None,
        min: None,
        max: None,
        samples: Vec::new(),
    };
    let mut direction = [1.0, 0.0, 0.0];
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut log_stretch = 0.0;
    let mut stretches = 0;
    let mut state = job.initial;
    let burn_in = steps - (steps / 2).min(SWEEP_TAIL);
    for index in 0..steps {
        let Some(next) = job.model.step(state) else {
            return result;
        };
        if index >= burn_in {
            min = min.min(next[0]);
            max = max.max(next[0]);
            let epsilon = 1e-4
                * state
                    .iter()
                    .fold(1.0_f64, |magnitude, x| magnitude.max(x.abs()));
            if let Some(twin) = job.model.step(add_scaled(state, direction, epsilon)) {
                let separation: State = std::array::from_fn(|i| twin[i] - next[i]);
                let distance = separation
                    .iter()
                    .map(|value| value * value)
                    .sum::<f64>()
                    .sqrt();
                log_stretch += (distance.max(1e-12) / epsilon).ln();
                stretches += 1;
                direction = if distance > 1e-12 {
                    separation.map(|value| value / distance)
                } else {
                    [1.0, 0.0, 0.0]
                };
            }
        }
        state = next;
    }
    result.min = Some(min);
    result.max = Some(max);
    result.lyapunov_lambda =
        (stretches > 0).then(|| log_stretch / (stretches as f64 * job.model.step_duration()));
    result
}

fn iterate(
    model: Dynamics,
    mut state: State,
    steps: usize,
    mut record: impl FnMut(usize, State),
) -> bool {
    for index in 0..steps {
        let Some(next) = model.step(state) else {
            return false;
        };
        record(index, next);
        state = next;
    }
    true
}

fn sweep_point(parameter: f64, model: Dynamics, initial: State, steps: usize) -> BifurcationPoint {
    let tail_len = (steps / 2).min(SWEEP_TAIL);
    let sample_count = tail_len.min(SWEEP_SAMPLES);
    let mut samples = Vec::with_capacity(sample_count);
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let completed = iterate(model, initial, steps, |index, state| {
        if index >= steps - tail_len {
            let tail_index = index - (steps - tail_len);
            min = min.min(state[0]);
            max = max.max(state[0]);
            if samples.len() < sample_count
                && tail_index == samples.len() * (tail_len - 1) / (sample_count - 1)
            {
                samples.push(state[0]);
            }
        }
    });
    BifurcationPoint {
        parameter,
        parameter_y: None,
        lyapunov_lambda: None,
        min: completed.then_some(min),
        max: completed.then_some(max),
        samples: if completed { samples } else { Vec::new() },
    }
}

fn classify(model: Dynamics, orbit: &[State]) -> (ChaosRegime, Option<f64>) {
    let tail = &orbit[orbit.len().saturating_sub(128)..];
    if is_fixed_point(tail) {
        return (ChaosRegime::ConvergentFixedPoint, None);
    }

    let orbit = &orbit[orbit.len().saturating_sub(1_024)..];
    let normalized = normalize(orbit);
    let duration = model.step_duration();
    let exponent = estimate_lyapunov(&normalized, duration);
    if exponent.is_some_and(|value| value < -0.005) && has_shrinking_excursions(&normalized) {
        return (ChaosRegime::ConvergentFixedPoint, exponent);
    }
    let threshold = if duration < 1.0 { 0.05 } else { 0.02 };
    if exponent.is_some_and(|value| value > threshold) && !has_period(&normalized, duration) {
        return (ChaosRegime::ChaoticAttractor, exponent);
    }
    (ChaosRegime::LimitCycle, exponent)
}

fn coordinate_extent(orbit: &[State], coordinate: usize) -> (f64, f64) {
    orbit
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), state| {
            (min.min(state[coordinate]), max.max(state[coordinate]))
        })
}

fn is_fixed_point(orbit: &[State]) -> bool {
    (0..3).all(|coordinate| {
        let (min, max) = coordinate_extent(orbit, coordinate);
        max - min <= 1.0e-7 * max.abs().max(min.abs()).max(1.0)
    })
}

fn normalize(orbit: &[State]) -> Vec<State> {
    let extent: [(f64, f64); 3] =
        std::array::from_fn(|coordinate| coordinate_extent(orbit, coordinate));
    orbit
        .iter()
        .map(|state| {
            std::array::from_fn(|i| {
                (state[i] - extent[i].0) / (extent[i].1 - extent[i].0).max(1.0e-6)
            })
        })
        .collect()
}

fn has_shrinking_excursions(orbit: &[State]) -> bool {
    let (earlier, later) = orbit.split_at(orbit.len() / 2);
    earlier.len() >= 64
        && (0..3).all(|coordinate| {
            let (early_min, early_max) = coordinate_extent(earlier, coordinate);
            let (late_min, late_max) = coordinate_extent(later, coordinate);
            let early_range = early_max - early_min;
            let late_range = late_max - late_min;
            late_range <= (0.95 * early_range).max(1.0e-6)
        })
}

fn square_distance(a: State, b: State) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum()
}

fn has_period(orbit: &[State], duration: f64) -> bool {
    let continuous = duration < 1.0;
    let min_lag = if continuous {
        (1.0 / duration).ceil() as usize
    } else {
        1
    };
    let max_lag = (orbit.len() / 3).min(if continuous { 400 } else { 96 });
    let window = (orbit.len() / 3).min(96);
    let tolerance: f64 = if continuous { 0.03 } else { 0.002 };
    let tail_start = orbit.len() - window;
    (min_lag..=max_lag).any(|lag| {
        let mean_square = (tail_start..orbit.len())
            .map(|index| square_distance(orbit[index], orbit[index - lag]))
            .sum::<f64>()
            / window as f64;
        mean_square <= tolerance.powi(2)
    })
}

// Rosenstein, Collins and De Luca (1993), doi:10.1016/0167-2789(93)90009-P.
// Observable states already contain three coordinates. A bounded set of
// anchors finds nearest neighbors outside the temporal exclusion window;
// the initial growth rate of the mean log distance is fitted by least squares.
fn estimate_lyapunov(orbit: &[State], duration: f64) -> Option<f64> {
    let continuous = duration < 1.0;
    let horizon = if continuous { 20 } else { 6 };
    let separation = if continuous {
        (2.0 / duration).ceil() as usize
    } else {
        12
    };
    let usable = orbit.len().checked_sub(horizon)?;
    if usable <= separation + 8 {
        return None;
    }

    let mut log_distances = [0.0; 20];
    let mut pairs = 0;
    for index in (0..usable).step_by(usable.div_ceil(384)) {
        let mut nearest = None;
        let mut best_distance = 0.15_f64.powi(2);
        for other in 0..usable {
            if index.abs_diff(other) <= separation {
                continue;
            }
            let distance = square_distance(orbit[index], orbit[other]);
            if distance > 1.0e-24 && distance < best_distance {
                nearest = Some(other);
                best_distance = distance;
            }
        }
        let Some(other) = nearest else {
            continue;
        };
        for (lag, value) in log_distances[..horizon].iter_mut().enumerate() {
            let distance = square_distance(orbit[index + lag], orbit[other + lag]);
            *value += 0.5 * distance.max(1.0e-24).ln();
        }
        pairs += 1;
    }
    if pairs < 8 {
        return None;
    }
    let mean_lag = (horizon - 1) as f64 / 2.0;
    let mut covariance = 0.0;
    let mut variance = 0.0;
    for (lag, sum) in log_distances[..horizon].iter().enumerate() {
        let centered = lag as f64 - mean_lag;
        covariance += centered * (sum / f64::from(pairs));
        variance += centered.powi(2);
    }
    let slope = covariance / (variance * duration);
    slope.is_finite().then_some(slope)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(model: ChaosModel, params: &[(&str, f64)]) -> ChaosRequest {
        ChaosRequest {
            model,
            params: params
                .iter()
                .map(|&(name, value)| (name.to_owned(), value))
                .collect(),
            ..ChaosRequest::default()
        }
    }

    #[test]
    fn default_orbits_are_deterministic_and_finite() {
        for model in [
            ChaosModel::KeenGoodwinMinsky,
            ChaosModel::BrockHommesAsset,
            ChaosModel::CobwebLaggedInventory,
        ] {
            let req = request(model, &[]);
            let result = run_chaos_experiment(req.clone()).unwrap();
            assert_eq!(result, run_chaos_experiment(req).unwrap());
            assert_eq!(result.steps_completed, DEFAULT_STEPS);
            assert!(
                result
                    .trajectory
                    .iter()
                    .flatten()
                    .all(|value| value.is_finite())
            );
            assert!(result.bifurcation.is_empty());
        }
    }

    #[test]
    fn brock_hommes_can_exhibit_a_bounded_positive_lyapunov_exponent() {
        let result = run_chaos_experiment(request(
            ChaosModel::BrockHommesAsset,
            &[("chartist_trend", -1.6), ("choice_intensity", 1_000.0)],
        ))
        .unwrap();
        assert_eq!(result.regime, ChaosRegime::ChaoticAttractor);
        assert!(
            result.lyapunov_lambda.unwrap() > 0.1,
            "{:?}",
            result.lyapunov_lambda
        );
        assert!(
            result
                .trajectory
                .iter()
                .flatten()
                .all(|value| value.abs() < 0.3)
        );
    }

    #[test]
    fn detects_a_fixed_point_and_a_periodic_cobweb() {
        let fixed = run_chaos_experiment(request(ChaosModel::CobwebLaggedInventory, &[])).unwrap();
        assert_eq!(fixed.regime, ChaosRegime::ConvergentFixedPoint);
        let damped = run_chaos_experiment(request(ChaosModel::KeenGoodwinMinsky, &[])).unwrap();
        assert_eq!(damped.regime, ChaosRegime::ConvergentFixedPoint);
        assert!(damped.lyapunov_lambda.unwrap() < 0.0);
        let periodic = run_chaos_experiment(request(
            ChaosModel::CobwebLaggedInventory,
            &[("price_adjustment", 8.0), ("supply_elasticity", 0.1)],
        ))
        .unwrap();
        assert_eq!(periodic.regime, ChaosRegime::LimitCycle);
        assert_ne!(
            periodic.trajectory[DEFAULT_STEPS - 1][0],
            periodic.trajectory[DEFAULT_STEPS - 2][0]
        );
    }

    #[test]
    fn sweep_restarts_the_orbit_and_reports_breakdown_without_nonfinite_extrema() {
        let req = ChaosRequest {
            model: ChaosModel::BrockHommesAsset,
            sweep_param: Some("chartist_trend".into()),
            sweep_min: Some(1.2),
            sweep_max: Some(4.0),
            sweep_steps: Some(3),
            ..ChaosRequest::default()
        };
        let result = run_chaos_experiment(req).unwrap();
        assert_eq!(result.bifurcation.len(), 3);
        let stable = &result.bifurcation[0];
        assert_eq!(stable.parameter, 1.2);
        assert_eq!(stable.samples.len(), SWEEP_SAMPLES);
        assert!((stable.max.unwrap() - stable.min.unwrap()).abs() < 1.0e-7);
        let breakdown = &result.bifurcation[2];
        assert_eq!(breakdown.parameter, 4.0);
        assert_eq!((breakdown.min, breakdown.max), (None, None));
        assert!(breakdown.samples.is_empty());
        let broken = run_chaos_experiment(request(
            ChaosModel::BrockHommesAsset,
            &[("chartist_trend", 4.0)],
        ))
        .unwrap();
        assert_eq!(broken.regime, ChaosRegime::DivergentBreakdown);
        assert!(broken.steps_completed < DEFAULT_STEPS);
        assert_eq!(broken.lyapunov_lambda, None);
        assert!(serde_json::to_string(&result).is_ok());
    }

    #[test]
    fn rejects_incomplete_sweeps_and_unrecognized_or_invalid_parameters() {
        let req = ChaosRequest {
            sweep_param: Some("dt".into()),
            ..ChaosRequest::default()
        };
        assert!(
            run_chaos_experiment(req)
                .unwrap_err()
                .contains("supplied together")
        );
        for (name, value) in [("unknown", 1.0), ("dt", f64::NAN), ("dt", 1.0)] {
            assert!(
                run_chaos_experiment(request(ChaosModel::KeenGoodwinMinsky, &[(name, value)]))
                    .is_err()
            );
        }
        let req = ChaosRequest {
            sweep_param: Some("dt".into()),
            sweep_min: Some(0.05),
            sweep_max: Some(1.0),
            sweep_steps: Some(3),
            ..ChaosRequest::default()
        };
        assert!(
            run_chaos_experiment(req)
                .unwrap_err()
                .contains("parameter dt")
        );
    }

    #[test]
    fn active_physics_changes_each_attractor_and_live_world_forks_the_engine() {
        use crate::engine::ExogenousShock;
        use crate::physics::PhysicsPreset;

        let mut live = SimulationEngine::new(42, AblationConfig::default());
        let policy = live.state.policy.clone();
        live.step(policy.clone()).unwrap();
        live.trigger_shock(ExogenousShock::EnergyEmbargo, 3);
        for model in [
            ChaosModel::KeenGoodwinMinsky,
            ChaosModel::BrockHommesAsset,
            ChaosModel::CobwebLaggedInventory,
        ] {
            let mut req = request(model, &[]);
            req.steps = Some(64);
            let active = run_chaos_experiment_with_engine(req.clone(), Some(&live)).unwrap();
            let mut trajectories = vec![active.trajectory];
            for preset in PhysicsPreset::ALL.into_iter().skip(1) {
                req.physics = Some(preset.physics());
                let changed = run_chaos_experiment_with_engine(req.clone(), Some(&live)).unwrap();
                assert!(
                    !trajectories.contains(&changed.trajectory),
                    "{model:?}: {preset:?}"
                );
                trajectories.push(changed.trajectory);
            }
        }

        let mut req = request(ChaosModel::LiveWorld, &[]);
        req.steps = Some(4);
        let projection = run_chaos_experiment_with_engine(req, Some(&live)).unwrap();
        assert_eq!(live.state.tick, 1);
        assert_eq!(live.state.shock_ticks_remaining, 3);
        assert_eq!(projection.regime, ChaosRegime::ObservedTrajectory);
        for coordinates in projection.trajectory {
            let report = live.step(policy.clone()).unwrap();
            assert_eq!(
                coordinates,
                [
                    report.marxian.wage_share,
                    report.marxian.employment_rate,
                    report.private_debt_to_gdp_annual
                ]
            );
        }
    }

    #[test]
    fn dense_grid_summarizes_50176_trajectories_in_parameter_order() {
        let req = ChaosRequest {
            model: ChaosModel::CobwebLaggedInventory,
            steps: Some(32),
            sweep_param: Some("price_adjustment".into()),
            sweep_min: Some(0.3),
            sweep_max: Some(0.5),
            sweep_steps: Some(224),
            sweep_y_param: Some("supply_elasticity".into()),
            sweep_y_min: Some(0.7),
            sweep_y_max: Some(0.9),
            sweep_y_steps: Some(224),
            ..ChaosRequest::default()
        };
        let result = run_chaos_experiment(req).unwrap();
        assert_eq!(result.bifurcation.len(), 50_176);
        assert!(result.bifurcation.iter().all(|point| {
            point.samples.is_empty()
                && point.lyapunov_lambda.is_some_and(f64::is_finite)
                && point
                    .min
                    .zip(point.max)
                    .is_some_and(|(low, high)| low <= high)
        }));
        let first = result.bifurcation.first().unwrap();
        let last = result.bifurcation.last().unwrap();
        assert_eq!((first.parameter, first.parameter_y), (0.3, Some(0.7)));
        assert_eq!((last.parameter, last.parameter_y), (0.5, Some(0.9)));
        eprintln!(
            "50,176 dense trajectories used {}",
            result.sweep_backend.unwrap()
        );
    }

    #[test]
    fn all_four_economic_schools_remain_bounded_in_keen_goodwin_minsky() {
        let base = crate::preset_suite::PresetSuite::by_id("reality_policy_candidate")
            .unwrap()
            .physics;
        for school in crate::physics::EconomicSchool::ALL {
            let mut physics = base.clone();
            school.configure(&mut physics);
            let mut engine = crate::engine::SimulationEngine::new(42, crate::engine::AblationConfig::default());
            engine.set_world_physics(physics).unwrap();
            let req = ChaosRequest {
                model: ChaosModel::KeenGoodwinMinsky,
                steps: Some(2048),
                ..ChaosRequest::default()
            };
            let result = run_chaos_experiment_with_engine(req, Some(&engine)).unwrap();
            assert!(
                result.steps_completed == 2048
                    && result.trajectory.len() == 2048
                    && result.lyapunov_lambda.is_some_and(f64::is_finite),
                "{school:?} diverged in Keen-Goodwin-Minsky ({}/2048, regime={:?})",
                result.steps_completed,
                result.regime
            );
        }
    }
}
