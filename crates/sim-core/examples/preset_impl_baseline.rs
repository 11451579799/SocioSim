use serde_json::Value;
use sim_core::{AblationConfig, PolicyPrimitives, SimulationEngine};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const SEED: u64 = 42;
const TICKS: u64 = 2_000;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

fn flatten(value: &Value, prefix: &str, out: &mut BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                flatten(child, &path, out);
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                flatten(child, &format!("{prefix}[{i}]"), out);
            }
        }
        Value::Null => { out.insert(prefix.to_owned(), "null".to_owned()); }
        Value::Bool(v) => { out.insert(prefix.to_owned(), v.to_string()); }
        Value::Number(v) => { out.insert(prefix.to_owned(), v.to_string()); }
        Value::String(v) => { out.insert(prefix.to_owned(), v.clone()); }
    }
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn fnv_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn main() -> Result<(), Box<dyn Error>> {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "reference".into());
    let filename = match mode.as_str() {
        "reference" => "baseline_reference.csv",
        "actual" => "baseline_actual.csv",
        _ => return Err("usage: cargo run -p sim-core --example preset_impl_baseline -- [reference|actual]".into()),
    };
    let dir = PathBuf::from("analysis/preset_impl");
    fs::create_dir_all(&dir)?;
    let out_path = std::env::args().nth(2).map(PathBuf::from).unwrap_or_else(|| dir.join(filename));
    if let Some(parent) = out_path.parent() { fs::create_dir_all(parent)?; }
    // For post-change runs, keep exactly the pre-edit report schema. New fields
    // are intentionally excluded from the legacy numeric comparison.
    let reference_keys = if mode == "actual" {
        let reference = fs::read_to_string(dir.join("baseline_reference.csv"))?;
        let header = reference.lines().next().ok_or("baseline reference has no CSV header")?;
        Some(header.split(',').skip(2).map(str::to_owned).collect::<Vec<_>>())
    } else { None };
    let mut engine = SimulationEngine::new(SEED, AblationConfig::default());
    // SOCIO_ANCHOR_OFF=1 restores the pre-default credit anchor, so byte
    // identity of the Off path can be re-verified after the default flip.
    if std::env::var("SOCIO_ANCHOR_OFF").is_ok() {
        let mut physics = sim_core::WorldPhysics::legacy();
        physics.credit_demand_anchor = sim_core::CreditDemandAnchor::Off;
        engine.set_world_physics(physics)?;
    }
    // Replays the former On baseline after the opt-in Legacy labor mechanisms
    // become the explicit startup profile. Missing/old saved fields still load
    // neutral; this switch only affects this diagnostic runner.
    if std::env::var("SOCIO_LABOR_MECHANISMS_OFF").is_ok() {
        let mut physics = engine.state.world_physics.clone();
        physics.task_reinstatement_feedback = 0.0;
        physics.real_wage_norm_adjustment = 0.0;
        engine.set_world_physics(physics)?;
    }
    let mut writer = BufWriter::new(File::create(&out_path)?);
    let mut columns: Option<Vec<String>> = None;
    let mut trajectory_hash = FNV_OFFSET;

    for expected_tick in 1..=TICKS {
        let report = match engine.step(PolicyPrimitives::default()) {
            Ok(report) => report,
            Err(error) => {
                let residual = engine.state.ledger.net_financial_assets_raw().unwrap_or(i128::MIN);
                fs::write(dir.join("failure.txt"), format!("preset=default_legacy seed={SEED} tick={expected_tick} residual_raw={residual} error={error}\n"))?;
                return Err(error.into());
            }
        };
        let residual = engine.state.ledger.net_financial_assets_raw()?;
        if residual != 0_i128 {
            fs::write(dir.join("failure.txt"), format!("preset=default_legacy seed={SEED} tick={} residual_raw={residual}\n", report.tick))?;
            return Err(format!("exact SFC failed: preset=default_legacy seed={SEED} tick={} residual_raw={residual}", report.tick).into());
        }
        if report.tick != expected_tick {
            return Err(format!("unexpected tick: expected={expected_tick}, got={}", report.tick).into());
        }

        let value = serde_json::to_value(&report)?;
        let mut flattened = BTreeMap::new();
        flatten(&value, "report", &mut flattened);
        for key in ["report.finance.stock_open", "report.finance.stock_high", "report.finance.stock_low"] {
            flattened.remove(key);
        }
        let keys = if let Some(reference_keys) = &reference_keys {
            for key in reference_keys {
                if !flattened.contains_key(key) {
                    return Err(format!("legacy baseline report field missing from actual report: {key}").into());
                }
            }
            reference_keys.clone()
        } else {
            flattened.keys().cloned().collect::<Vec<_>>()
        };
        let columns_now = keys.clone();
        if let Some(expected) = &columns {
            if *expected != columns_now {
                return Err("TickReport schema changed during baseline generation".into());
            }
        } else {
            write!(writer, "tick,ledger_net_financial_assets_raw")?;
            for key in &keys { write!(writer, ",{}", csv_escape(key))?; }
            writeln!(writer)?;
            columns = Some(columns_now);
        }
        let mut row = format!("{},{}", report.tick, residual);
        for key in &keys {
            row.push(',');
            row.push_str(&csv_escape(flattened.get(key).expect("flattened key exists")));
        }
        trajectory_hash = fnv_update(trajectory_hash, row.as_bytes());
        trajectory_hash = fnv_update(trajectory_hash, b"\n");
        writeln!(writer, "{row}")?;
        if expected_tick % 250 == 0 { writer.flush()?; }
    }
    writer.flush()?;
    let metadata = format!(
        "mode={mode}\nseed={SEED}\nticks={TICKS}\ncolumns={}\ntrajectory_fnv1a64={trajectory_hash:016x}\nexact_sfc_residual_raw=0\n",
        columns.as_ref().map_or(2, |c| c.len() + 2),
    );
    let metadata_path = out_path.with_extension(format!("{}.meta", out_path.extension().and_then(|ext| ext.to_str()).unwrap_or("csv")));
    fs::write(metadata_path, metadata)?;
    println!("mode={mode} ticks={TICKS} columns={} trajectory_fnv1a64={trajectory_hash:016x} exact_sfc_residual_raw=0 output={}", columns.as_ref().map_or(2, |c| c.len() + 2), out_path.display());
    Ok(())
}
