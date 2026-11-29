use sim_core::{AblationConfig, CreditDemandAnchor, PhysicsPreset, PolicyPrimitives, SimulationEngine};
use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const SEED: u64 = 42;
const TICKS: u64 = 20_000;
const WINDOW: u64 = TICKS / 5;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().collect();
    let [_, preset_name, scenario, output_directory] = args.as_slice() else {
        return Err("usage: steady_state_probe <legacy|keynesian_sfc> <baseline|government_018|labor_150> <output-directory>".into());
    };
    let preset = match preset_name.as_str() {
        "legacy" => PhysicsPreset::Legacy,
        "keynesian_sfc" => PhysicsPreset::KeynesianSfc,
        _ => return Err(format!("unknown preset {preset_name}").into()),
    };
    let mut physics = preset.physics();
    assert_eq!(physics.credit_demand_anchor, CreditDemandAnchor::On);
    assert_eq!(physics.credit_target_gearing, 0.30);
    assert_eq!(physics.government_consumption_share, 0.14);
    let labor_factor = match scenario.as_str() {
        "baseline" => 1.0,
        "government_018" => {
            physics.government_consumption_share = 0.18;
            1.0
        }
        "labor_150" => 1.5,
        _ => return Err(format!("unknown scenario {scenario}").into()),
    };
    let policy = PolicyPrimitives::default();
    let mut engine = SimulationEngine::new(SEED, AblationConfig::default());
    engine.set_world_physics(physics)?;
    let prefix = format!("{preset_name}_{scenario}");
    let directory = PathBuf::from(output_directory);
    let mut tape = BufWriter::new(File::create(directory.join(format!("{prefix}.ndjson")))?);
    let mut hash = FNV_OFFSET;
    for tick in 1..=TICKS {
        let writer = (tick > TICKS - WINDOW).then_some(&mut tape as &mut dyn Write);
        let step = engine.step_with_steady_state_probe(policy.clone(), labor_factor, writer);
        let residual = engine.state.ledger.net_financial_assets_raw().map_err(|error| {
            format!("preset={preset_name} case={scenario} seed={SEED} tick={tick} ledger read failed: {error}")
        })?;
        if residual != 0_i128 {
            return Err(format!("preset={preset_name} case={scenario} seed={SEED} tick={tick} raw_i128={residual}").into());
        }
        let report = step.map_err(|error| format!("preset={preset_name} case={scenario} seed={SEED} tick={tick} raw_i128={residual} step failed: {error}"))?;
        assert_eq!(report.tick, tick);
        let report_bytes = serde_json::to_vec(&report)?;
        let suffix = b",\"effective_lending_rate\":";
        let cutoff = report_bytes.windows(suffix.len()).position(|window| window == suffix)
            .ok_or("missing V7 trajectory hash cutoff")?;
        for byte in report_bytes[..cutoff].iter().chain(b"}0\n") {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        if tick % 5_000 == 0 {
            eprintln!("{prefix} seed={SEED} tick={tick} residual_raw={residual}");
        }
    }
    tape.flush()?;
    let mut proof = File::create(directory.join(format!("{prefix}.csv")))?;
    writeln!(proof, "preset,scenario,seed,ticks,sfc_checks,max_abs_sfc_residual_raw,trajectory_fnv1a64")?;
    writeln!(proof, "{preset_name},{scenario},{SEED},{TICKS},{TICKS},0,{hash:016x}")?;
    Ok(())
}
