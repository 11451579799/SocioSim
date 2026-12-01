use crate::calibration_common::{MOMENTS, MomentVector, Quarter, estimates};
use sim_core::{AblationConfig, PhysicsPreset, PolicyPrimitives, SimulationEngine, WorldPhysics};
use std::collections::VecDeque;
use std::ops::Range;

pub const SEED: u64 = 42;
pub const BURN_IN: usize = 240;
pub const SAMPLE: usize = 360;
pub const MODEL_WINDOWS: [Range<usize>; 2] = [4..84, 84..124];

pub const PARAMETERS: [(&str, f64, f64); 8] = [
    ("phillips_slope", 0.0, 0.20),
    ("target_employment", 0.85, 0.99),
    ("normal_capacity_utilization", 0.70, 0.95),
    ("investment_utilization_sensitivity", 0.0, 0.12),
    ("investment_profit_sensitivity", 0.0, 0.08),
    ("investment_q_sensitivity", 0.0, 0.05),
    ("investment_adjustment_speed", 0.06, 0.54),
    ("credit_target_gearing", 0.20, 0.45),
];

pub type ParameterVector = [f64; PARAMETERS.len()];

pub fn baseline() -> ParameterVector {
    let physics = PhysicsPreset::Legacy.physics();
    [
        physics.phillips_slope,
        physics.target_employment,
        physics.normal_capacity_utilization,
        physics.investment_utilization_sensitivity,
        physics.investment_profit_sensitivity,
        physics.investment_q_sensitivity,
        physics.investment_adjustment_speed,
        physics.credit_target_gearing,
    ]
}

fn with_parameters(values: ParameterVector) -> WorldPhysics {
    let [
        phillips_slope,
        target_employment,
        normal_capacity_utilization,
        investment_utilization_sensitivity,
        investment_profit_sensitivity,
        investment_q_sensitivity,
        investment_adjustment_speed,
        credit_target_gearing,
    ] = values;
    WorldPhysics {
        phillips_slope,
        target_employment,
        normal_capacity_utilization,
        investment_utilization_sensitivity,
        investment_profit_sensitivity,
        investment_q_sensitivity,
        investment_adjustment_speed,
        credit_target_gearing,
        ..PhysicsPreset::Legacy.physics()
    }
}

#[derive(Clone)]
pub struct Simulation {
    pub quarters: Vec<Quarter>,
    pub moments: [MomentVector; 2],
    pub trajectory_hash: u64,
}

pub struct Failure {
    pub tick: usize,
    pub reason: String,
    pub raw_residual: Option<i128>,
}

impl Failure {
    fn at(tick: usize, reason: impl Into<String>) -> Self {
        Self {
            tick,
            reason: reason.into(),
            raw_residual: None,
        }
    }
}

#[derive(Default)]
struct QuarterSums {
    gdp: f64,
    wages: f64,
    investment: f64,
    profits: f64,
    utilization: f64,
    unemployment: f64,
    wage_index: f64,
}

pub fn run(values: ParameterVector, wage_coverage: Option<&[bool]>) -> Result<Simulation, Failure> {
    run_configuration(
        with_parameters(values),
        PolicyPrimitives::default(),
        BURN_IN,
        wage_coverage,
    )
}

pub fn run_configuration(
    physics: WorldPhysics,
    policy: PolicyPrimitives,
    burn_in: usize,
    wage_coverage: Option<&[bool]>,
) -> Result<Simulation, Failure> {
    let mut engine = SimulationEngine::new(SEED, AblationConfig::default());
    engine
        .set_world_physics(physics)
        .map_err(|err| Failure::at(0, err))?;
    let last_tick = burn_in + SAMPLE;
    let mut quarters = Vec::with_capacity(MODEL_WINDOWS[1].end);
    let mut recent_gdp = VecDeque::with_capacity(4);
    let mut quarter = QuarterSums::default();
    let mut trajectory_hash = 0xcbf29ce484222325_u64;
    for tick in 1..=last_tick {
        let opening_capital = engine.state.ledger.firm_capital_stock.iter().sum::<f64>();
        let opening_cpi = engine.state.cpi;
        let report = engine.step(policy.clone()).map_err(|err| Failure {
            tick,
            reason: err.to_string(),
            raw_residual: engine.state.ledger.net_financial_assets_raw().ok(),
        })?;
        let residual = engine
            .state
            .ledger
            .net_financial_assets_raw()
            .map_err(|err| Failure::at(tick, err.to_string()))?;
        if residual != 0 {
            return Err(Failure {
                tick,
                reason: "nonzero exact SFC residual".to_owned(),
                raw_residual: Some(residual),
            });
        }

        // The capital-formation flow is in replacement-capital units. Value it at the
        // opening CPI used by the existing nominal credit/capital comparison.
        let investment = report.gross_investment_rate * opening_capital * opening_cpi;
        // The surplus diagnostic is an operating-surplus/wage-bill ratio. Reconstruct
        // the wage bill before individual Money rounding, avoiding the capped wage share.
        let wages = engine.state.employed_labor * report.nominal_wage;
        let profits = report.marxian.surplus_value_rate * wages;
        let debt = engine.state.ledger.total_loans().to_f64();
        let observed = [
            report.nominal_gdp,
            report.real_gdp,
            report.replacement_capital_real,
            report.cpi,
            report.marxian.wage_share,
            investment,
            profits,
            debt,
            report.capacity_utilization,
            report.unemployment_rate,
            report.nominal_wage,
        ];
        if observed.iter().any(|value| !value.is_finite()) {
            return Err(Failure::at(tick, "non-finite model observable"));
        }
        if report.nominal_gdp <= 0.0
            || report.real_gdp <= 0.0
            || report.replacement_capital_real <= 0.0
            || report.cpi <= 0.0
            || report.nominal_wage <= 0.0
        {
            return Err(Failure::at(
                tick,
                "nonpositive GDP, capital, CPI or wage index",
            ));
        }
        let bytes = (tick as u64)
            .to_le_bytes()
            .into_iter()
            .chain(observed.into_iter().flat_map(f64::to_le_bytes))
            .chain(residual.to_le_bytes());
        for byte in bytes {
            trajectory_hash ^= u64::from(byte);
            trajectory_hash = trajectory_hash.wrapping_mul(0x100000001b3);
        }

        quarter.gdp += report.nominal_gdp;
        quarter.wages += report.marxian.wage_share * report.nominal_gdp;
        quarter.investment += investment;
        quarter.profits += profits;
        quarter.utilization += report.capacity_utilization;
        quarter.unemployment += report.unemployment_rate;
        quarter.wage_index += report.nominal_wage;
        if tick % 3 == 0 {
            if recent_gdp.len() == 4 {
                recent_gdp.pop_front();
            }
            recent_gdp.push_back(quarter.gdp);
            if tick > burn_in - 12 {
                let annual_gdp = recent_gdp.iter().sum::<f64>();
                let labor_share = quarter.wages / quarter.gdp;
                quarters.push(Quarter {
                    labor_share,
                    gross_capital_share: 1.0 - labor_share,
                    investment_share: quarter.investment / quarter.gdp,
                    credit_share: debt / annual_gdp,
                    utilization: quarter.utilization / 3.0,
                    unemployment: quarter.unemployment / 3.0,
                    wage_index: Some(quarter.wage_index / 3.0),
                    profit_share: quarter.profits / quarter.gdp,
                    nominal_gdp: quarter.gdp,
                });
            }
            quarter = QuarterSums::default();
        }
    }
    if let Some(wage_coverage) = wage_coverage {
        if wage_coverage.len() != quarters.len() {
            return Err(Failure::at(last_tick, "wage coverage and model quarters must align"));
        }
        for (quarter, &observed) in quarters.iter_mut().zip(wage_coverage) {
            if !observed {
                quarter.wage_index = None;
            }
        }
    }
    let mut moments = [[0.0; MOMENTS.len()]; 2];
    for (window_index, window) in MODEL_WINDOWS.iter().enumerate() {
        for (i, estimate) in estimates(&quarters, window.clone()).into_iter().enumerate() {
            moments[window_index][i] = estimate
                .map(|x| x.value)
                .filter(|x| x.is_finite())
                .ok_or_else(|| Failure::at(last_tick, format!("undefined {}", MOMENTS[i])))?;
        }
    }
    Ok(Simulation {
        quarters,
        moments,
        trajectory_hash,
    })
}
