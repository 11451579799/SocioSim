use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use sim_ai::run_market_vs_ogas_arena;
use sim_core::{AblationConfig, PolicyPrimitives, SimulationEngine};

#[pyfunction]
#[pyo3(signature = (world_seed=42, ticks=240, enable_reform_costs=true))]
fn run_exact_i128_baseline_json(
    world_seed: u64,
    ticks: u64,
    enable_reform_costs: bool,
) -> PyResult<String> {
    let ablation = AblationConfig {
        enable_reform_costs,
        ..Default::default()
    };
    let mut engine = SimulationEngine::new(world_seed, ablation);
    let p = PolicyPrimitives::default();
    let mut reports = Vec::with_capacity(ticks as usize);

    for _ in 0..ticks {
        let rep = engine
            .step(p.clone())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        reports.push(rep);
    }
    serde_json::to_string(&reports).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

#[pyfunction]
#[pyo3(signature = (world_seed=42, ticks=120))]
fn compare_market_vs_ogas_json(world_seed: u64, ticks: u64) -> PyResult<String> {
    let (mkt, ogas) = run_market_vs_ogas_arena(world_seed, ticks, AblationConfig::default())
        .map_err(PyRuntimeError::new_err)?;
    serde_json::to_string(&vec![mkt, ogas]).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

#[pymodule]
fn socio_sim_py(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(run_exact_i128_baseline_json, m)?)?;
    m.add_function(wrap_pyfunction!(compare_market_vs_ogas_json, m)?)?;
    Ok(())
}
