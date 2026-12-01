use serde::Deserialize;
use serde_json::{Map, Value};
use sim_core::{PhysicsPreset, WorldPhysics};
use std::error::Error;

#[derive(Deserialize)]
struct FrozenConfig {
    base_preset: PhysicsPreset,
    existing_overrides: Map<String, Value>,
    institutional_overrides: Map<String, Value>,
}

/// Reconstruct the round-11 base, optionally including the T1 institutions.
/// Historical runners resolve their physics independently of the current named suite.
pub fn physics(include_institutions: bool) -> Result<WorldPhysics, Box<dyn Error>> {
    let config: FrozenConfig = serde_json::from_str(include_str!(
        "../../../../analysis/calibration/institutional_v1/config.json"
    ))?;
    let mut physics = serde_json::to_value(config.base_preset.physics())?;
    let mut apply = |overrides: Map<String, Value>| -> Result<(), Box<dyn Error>> {
        for (key, value) in overrides {
            let field = physics
                .get_mut(&key)
                .ok_or_else(|| format!("unknown frozen physics setting: {key}"))?;
            *field = value;
        }
        Ok(())
    };
    apply(config.existing_overrides)?;
    if include_institutions {
        apply(config.institutional_overrides)?;
    }
    Ok(serde_json::from_value(physics)?)
}
