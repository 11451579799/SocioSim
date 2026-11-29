use sim_core::{AblationConfig, CreditDemandAnchor, PhysicsPreset, PolicyPrimitives, SimulationEngine};
use std::error::Error;
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::Path;

const SEED: u64 = 42;
const TICKS: u64 = 20_000;
const LATE_START: u64 = 16_001;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

fn create(path: &Path) -> std::io::Result<BufWriter<std::fs::File>> {
    OpenOptions::new().write(true).create_new(true).open(path).map(BufWriter::new)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().collect();
    let [_, preset_name, scenario, output] = args.as_slice() else {
        return Err("usage: strike_wedge_probe <preset> <scenario> <directory>".into());
    };
    let preset = match preset_name.as_str() {
        "legacy" => PhysicsPreset::Legacy,
        "keynesian_sfc" => PhysicsPreset::KeynesianSfc,
        _ => return Err(format!("unknown preset {preset_name}").into()),
    };
    let (remove_cap_wedge, dual_change) = match scenario.as_str() {
        "baseline" => (false, false),
        "strike_off" => (true, false),
        "low_strike_utilization_plan" if preset_name == "legacy" => (false, true),
        _ => return Err(format!("invalid pairing {preset_name} / {scenario}").into()),
    };
    let physics = preset.physics();
    assert_eq!(physics.credit_demand_anchor, CreditDemandAnchor::On);
    assert_eq!(physics.credit_target_gearing, 0.30);
    assert_eq!(physics.normal_capacity_utilization, 0.82);
    let mut engine = SimulationEngine::new(SEED, AblationConfig::default());
    engine.set_world_physics(physics)?;
    let prefix = format!("{preset_name}_{scenario}");
    let directory = Path::new(output);
    let mut macro_tape = create(&directory.join(format!("{prefix}_macro.ndjson")))?;
    let mut sector_tape = create(&directory.join(format!("{prefix}.ndjson")))?;
    let policy = PolicyPrimitives::default();
    let mut hash = FNV_OFFSET;
    let mut max_abs_raw = 0_i128;
    for tick in 1..=TICKS {
        let sector_writer = (tick >= LATE_START).then_some(&mut sector_tape as &mut dyn Write);
        let step = engine.step_with_strike_wedge_probe(
            policy.clone(), remove_cap_wedge, dual_change, Some(&mut macro_tape), sector_writer,
        );
        let residual = engine.state.ledger.net_financial_assets_raw().map_err(|error| {
            format!("{prefix} seed={SEED} tick={tick} ledger read failed: {error}")
        })?;
        assert_eq!(residual, 0_i128, "{prefix} seed={SEED} tick={tick}");
        max_abs_raw = max_abs_raw.max(residual.abs());
        let report = step.map_err(|error| format!("{prefix} seed={SEED} tick={tick}: {error}"))?;
        assert_eq!(report.tick, tick);
        let report_bytes = serde_json::to_vec(&report)?;
        let suffix = b",\"effective_lending_rate\":";
        let cutoff = report_bytes.windows(suffix.len()).position(|window| window == suffix)
            .ok_or("missing V7 trajectory hash cutoff")?;
        let residual_text = residual.to_string();
        for byte in report_bytes[..cutoff].iter().chain(b"}").chain(residual_text.as_bytes()).chain(b"\n") {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    macro_tape.flush()?;
    sector_tape.flush()?;
    let mut proof = create(&directory.join(format!("{prefix}.csv")))?;
    writeln!(proof, "preset,scenario,seed,ticks,sfc_checks,max_abs_sfc_residual_raw,trajectory_fnv1a64")?;
    writeln!(proof, "{preset_name},{scenario},{SEED},{TICKS},{TICKS},{max_abs_raw},{hash:016x}")?;
    proof.flush()?;
    eprintln!("{prefix} seed={SEED} checked={TICKS} max_abs_sfc_residual_raw={max_abs_raw} fnv={hash:016x}");
    if scenario == "baseline" {
        let expected = match preset {
            PhysicsPreset::Legacy => 0x7ae558af6628b605,
            PhysicsPreset::KeynesianSfc => 0x9bee46bca6c4a8a2,
            _ => unreachable!(),
        };
        assert_eq!(hash, expected, "{prefix} V7 control hash");
    }
    Ok(())
}
