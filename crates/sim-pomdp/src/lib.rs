use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use sim_core::{
    AblationConfig, NUM_SECTORS, PolicyPrimitives, SectorId, SimulationEngine, TickReport,
};
use std::collections::VecDeque;
use thiserror::Error;
use std::sync::OnceLock;

#[derive(Debug, Error)]
pub enum PomdpError {
    #[error("JSON Schema validation failed for LLM tool payload: {0}")]
    SchemaViolation(String),
    #[error("Kernel simulation step failed: {0}")]
    KernelError(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PublicObservation {
    pub tick: u64,
    pub reported_nominal_gdp: f64,
    pub reported_unemployment_rate: f64,
    pub reported_inflation_monthly: f64,
    pub reported_shortage_ratio: f64,
    pub gov_debt_to_gdp_annual: f64,
    pub bank_car: f64,
    pub bank_lcr: f64,
    pub corridor_utilization: f64,
    pub telemetry_electricity_index: f64,
    pub telemetry_freight_index: f64,
    pub stock_index: f64,
    pub policy_credibility: f64,
    pub black_market_premium: f64,
    pub physical_forensic_gap: f64,
    pub supply_chain_bottleneck: f64,
    #[serde(default)]
    pub reported_social_stability: f64,
    #[serde(default)]
    pub reported_ecology_health: f64,
    #[serde(default)]
    pub reported_price_value_deviation: f64,
    #[serde(default)]
    pub pending_policy_channels: Vec<String>,
    pub weak_signal_briefs: Vec<String>,
    pub agent_memos: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PilotExperimentReport {
    pub sector_index: usize,
    pub sector_name_zh: String,
    pub horizon_ticks: u64,
    pub mean_observed_gdp: f64,
    pub mean_observed_shortage: f64,
    pub mean_observed_inflation: f64,
}

pub const AI_PILOT_TICKS: u64 = 9;

fn sample_observation_noise(
    gdp_rng: &mut ChaCha8Rng,
    unemployment_rng: &mut ChaCha8Rng,
    inflation_rng: &mut ChaCha8Rng,
    scale: f64,
) -> (f64, f64, f64, f64) {
    let gdp = gdp_rng.random_range(-scale..scale);
    let unemployment = unemployment_rng.random_range(-scale..scale);
    let inflation = inflation_rng.random_range(-scale..scale);
    let shortage = gdp_rng.random_range(-scale..scale);
    (gdp, unemployment, inflation, shortage)
}

fn telemetry_noise_scale(telemetry_investment: f64) -> f64 {
    0.03 / (1.0 + 25.0 * ((telemetry_investment - 0.005) / (0.08 - 0.005)).clamp(0.0, 1.0))
}

fn reported_shortage(
    shortage: f64,
    ratchet: f64,
    rationing: f64,
    shield: f64,
    noise_s: f64,
) -> f64 {
    let shortage_bias = -((0.18 * ratchet + 0.10 * rationing) * (1.0 - shield) * shortage);
    (shortage * (1.0 + shortage_bias) + noise_s * 0.5).clamp(0.0, 1.0)
}

fn quantize_forensic_gap(gap: f64) -> f64 {
    // Nearest listed bucket; exact midpoints choose the lower bucket.
    if gap <= 0.025 {
        0.0
    } else if gap <= 0.10 {
        0.05
    } else if gap <= 0.225 {
        0.15
    } else {
        0.30
    }
}

fn delayed_forensic_gap(tick: u64, mean_deterrence: f64, history: &VecDeque<(u64, f64)>) -> f64 {
    let delayed = tick
        .checked_sub(2)
        .and_then(|target_tick| {
            history
                .iter()
                .find(|(history_tick, _)| *history_tick == target_tick)
                .map(|(_, gap)| *gap)
        })
        .unwrap_or(0.0);
    if mean_deterrence > 0.5 {
        delayed
    } else {
        quantize_forensic_gap(delayed)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SectorPolicyOverride {
    #[schemars(range(max = 11))]
    pub sector_index: usize,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub admin_price_weight: Option<f64>,
    #[schemars(range(min = 0.05, max = 50.0))]
    pub guided_price: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub rationing_weight: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub bailout_rate: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PolicyPatch {
    pub sector_overrides: Option<Vec<SectorPolicyOverride>>,
    pub admin_price_weight: Option<[f64; NUM_SECTORS]>,
    pub guided_price: Option<[f64; NUM_SECTORS]>,
    pub rationing_weight: Option<[f64; NUM_SECTORS]>,
    #[schemars(range(min = 0.01, max = 1.0))]
    pub price_band_limit: Option<f64>,
    pub bailout_rate: Option<[f64; NUM_SECTORS]>,
    #[schemars(range(min = -0.5, max = 0.2))]
    pub bankruptcy_equity_threshold: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub policy_credit_quota: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub share_capital: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub share_labor: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub share_state: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub workplace_democracy: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.65))]
    pub income_tax_base: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.5))]
    pub income_tax_progressivity: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.6))]
    pub corp_tax_rate: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.35))]
    pub vat_rate: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.3))]
    pub carbon_tax_rate: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.25))]
    pub welfare_transfer_share: Option<f64>,
    #[schemars(range(min = 0.05, max = 0.5))]
    pub public_investment_share: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.25))]
    pub policy_interest_rate: Option<f64>,
    #[schemars(range(min = 0.02, max = 0.4))]
    pub reserve_requirement: Option<f64>,
    #[schemars(range(min = 0.04, max = 0.25))]
    pub car_minimum: Option<f64>,
    #[schemars(range(min = 0.05, max = 0.5))]
    pub lcr_minimum: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub stock_market_openness: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub lolr_facility_cap: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub centralization_degree: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.08))]
    pub telemetry_investment: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub audit_probability: Option<f64>,
    #[schemars(range(min = 0.5, max = 10.0))]
    pub audit_penalty_mult: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub ratchet_coefficient: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.1))]
    pub whistleblower_bounty: Option<f64>,
}

fn check_patch_range(name: &str, value: f64, min: f64, max: f64) -> Result<f64, PomdpError> {
    if !value.is_finite() || !(min..=max).contains(&value) {
        return Err(PomdpError::SchemaViolation(format!(
            "{name} must be finite and within [{min}, {max}]"
        )));
    }
    Ok(value)
}

fn apply_array_patch(
    name: &str,
    patch: Option<[f64; NUM_SECTORS]>,
    dst: &mut [f64; NUM_SECTORS],
    min: f64,
    max: f64,
) -> Result<(), PomdpError> {
    if let Some(values) = patch {
        for (idx, value) in values.into_iter().enumerate() {
            dst[idx] = check_patch_range(&format!("{name}[{idx}]"), value, min, max)?;
        }
    }
    Ok(())
}

impl PolicyPatch {
    /// Validates and merges this partial patch onto `current`, returning a complete,
    /// sanitized `PolicyPrimitives`.
    pub fn apply_to(&self, current: &PolicyPrimitives) -> Result<PolicyPrimitives, PomdpError> {
        let mut next = current.clone();

        apply_array_patch("admin_price_weight", self.admin_price_weight, &mut next.admin_price_weight, 0.0, 1.0)?;
        apply_array_patch("guided_price", self.guided_price, &mut next.guided_price, 0.05, 50.0)?;
        apply_array_patch("rationing_weight", self.rationing_weight, &mut next.rationing_weight, 0.0, 1.0)?;
        apply_array_patch("bailout_rate", self.bailout_rate, &mut next.bailout_rate, 0.0, 1.0)?;

        let scalars: [(&str, Option<f64>, &mut f64, f64, f64); 26] = [
            ("price_band_limit", self.price_band_limit, &mut next.price_band_limit, 0.01, 1.0),
            ("bankruptcy_equity_threshold", self.bankruptcy_equity_threshold, &mut next.bankruptcy_equity_threshold, -0.5, 0.2),
            ("policy_credit_quota", self.policy_credit_quota, &mut next.policy_credit_quota, 0.0, 1.0),
            ("share_capital", self.share_capital, &mut next.share_capital, 0.0, 1.0),
            ("share_labor", self.share_labor, &mut next.share_labor, 0.0, 1.0),
            ("share_state", self.share_state, &mut next.share_state, 0.0, 1.0),
            ("workplace_democracy", self.workplace_democracy, &mut next.workplace_democracy, 0.0, 1.0),
            ("income_tax_base", self.income_tax_base, &mut next.income_tax_base, 0.0, 0.65),
            ("income_tax_progressivity", self.income_tax_progressivity, &mut next.income_tax_progressivity, 0.0, 0.5),
            ("corp_tax_rate", self.corp_tax_rate, &mut next.corp_tax_rate, 0.0, 0.6),
            ("vat_rate", self.vat_rate, &mut next.vat_rate, 0.0, 0.35),
            ("carbon_tax_rate", self.carbon_tax_rate, &mut next.carbon_tax_rate, 0.0, 0.3),
            ("welfare_transfer_share", self.welfare_transfer_share, &mut next.welfare_transfer_share, 0.0, 0.25),
            ("public_investment_share", self.public_investment_share, &mut next.public_investment_share, 0.05, 0.5),
            ("policy_interest_rate", self.policy_interest_rate, &mut next.policy_interest_rate, 0.0, 0.25),
            ("reserve_requirement", self.reserve_requirement, &mut next.reserve_requirement, 0.02, 0.4),
            ("car_minimum", self.car_minimum, &mut next.car_minimum, 0.04, 0.25),
            ("lcr_minimum", self.lcr_minimum, &mut next.lcr_minimum, 0.05, 0.5),
            ("stock_market_openness", self.stock_market_openness, &mut next.stock_market_openness, 0.0, 1.0),
            ("lolr_facility_cap", self.lolr_facility_cap, &mut next.lolr_facility_cap, 0.0, 1.0),
            ("centralization_degree", self.centralization_degree, &mut next.centralization_degree, 0.0, 1.0),
            ("telemetry_investment", self.telemetry_investment, &mut next.telemetry_investment, 0.0, 0.08),
            ("audit_probability", self.audit_probability, &mut next.audit_probability, 0.0, 1.0),
            ("audit_penalty_mult", self.audit_penalty_mult, &mut next.audit_penalty_mult, 0.5, 10.0),
            ("ratchet_coefficient", self.ratchet_coefficient, &mut next.ratchet_coefficient, 0.0, 1.0),
            ("whistleblower_bounty", self.whistleblower_bounty, &mut next.whistleblower_bounty, 0.0, 0.1),
        ];
        for (name, value, dst, min, max) in scalars {
            if let Some(value) = value {
                *dst = check_patch_range(name, value, min, max)?;
            }
        }

        if let Some(overrides) = &self.sector_overrides {
            for (entry_idx, entry) in overrides.iter().enumerate() {
                if entry.sector_index >= NUM_SECTORS {
                    return Err(PomdpError::SchemaViolation(format!(
                        "sector_overrides[{entry_idx}].sector_index must be < {NUM_SECTORS}"
                    )));
                }
                if entry.admin_price_weight.is_none()
                    && entry.guided_price.is_none()
                    && entry.rationing_weight.is_none()
                    && entry.bailout_rate.is_none()
                {
                    return Err(PomdpError::SchemaViolation(format!(
                        "sector_overrides[{entry_idx}] must specify at least one sector field"
                    )));
                }
                let s = entry.sector_index;
                if let Some(v) = entry.admin_price_weight {
                    next.admin_price_weight[s] = check_patch_range("sector_overrides.admin_price_weight", v, 0.0, 1.0)?;
                }
                if let Some(v) = entry.guided_price {
                    next.guided_price[s] = check_patch_range("sector_overrides.guided_price", v, 0.05, 50.0)?;
                }
                if let Some(v) = entry.rationing_weight {
                    next.rationing_weight[s] = check_patch_range("sector_overrides.rationing_weight", v, 0.0, 1.0)?;
                }
                if let Some(v) = entry.bailout_rate {
                    next.bailout_rate[s] = check_patch_range("sector_overrides.bailout_rate", v, 0.0, 1.0)?;
                }
            }
        }

        if self.share_capital.is_some() || self.share_labor.is_some() || self.share_state.is_some() {
            let sum = next.share_capital + next.share_labor + next.share_state;
            if sum <= 1e-9 {
                return Err(PomdpError::SchemaViolation(
                    "distribution shares (share_capital, share_labor, share_state) must sum to > 0".into(),
                ));
            }
        }

        next.sanitize();
        Ok(next)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PilotExperimentArgs {
    #[schemars(range(max = 11))]
    pub sector_index: Option<usize>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub admin_price_weight: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub rationing_weight: Option<f64>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub bailout_rate: Option<f64>,
    #[schemars(range(min = 0.0, max = 0.08))]
    pub telemetry_investment: Option<f64>,
    /// Optional general macro/sector policy patch to evaluate in the A/B sandbox.
    pub policy_patch: Option<PolicyPatch>,
    /// Optional horizon in months (3..=12; defaults to 9 so lagged channels can ramp).
    #[schemars(range(min = 3, max = 12))]
    pub horizon_ticks: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StrategicMemoArgs {
    #[schemars(length(min = 1, max = 480))]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PilotComparison {
    pub sector_index: usize,
    pub sector_name_zh: String,
    pub horizon_ticks: u64,
    pub control: PilotMetrics,
    pub treatment: PilotMetrics,
    pub delta: PilotMetrics,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct PilotMetrics {
    pub mean_observed_gdp: f64,
    pub mean_observed_unemployment: f64,
    pub mean_observed_shortage: f64,
    pub mean_observed_inflation: f64,
    pub mean_observed_stability: f64,
    pub mean_observed_ecology: f64,
}

impl PilotComparison {
    pub fn treatment_report(&self) -> PilotExperimentReport {
        PilotExperimentReport {
            sector_index: self.sector_index,
            sector_name_zh: self.sector_name_zh.clone(),
            horizon_ticks: self.horizon_ticks,
            mean_observed_gdp: self.treatment.mean_observed_gdp,
            mean_observed_shortage: self.treatment.mean_observed_shortage,
            mean_observed_inflation: self.treatment.mean_observed_inflation,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "tool", content = "arguments")]
pub enum McpToolCall {
    UpdatePolicy(PolicyPrimitives),
    DispatchAudit {
        sector_index: usize,
        intensity: f64,
    },
    WriteMemo {
        note: String,
    },
    IssueForwardGuidance {
        monthly_inflation_target: f64,
    },
    LaunchPilotExperiment {
        sector_index: usize,
        policy: PolicyPrimitives,
        horizon_ticks: u64,
    },
    #[serde(rename = "launch_pilot_experiment")]
    ComparePilot(PilotExperimentArgs),
    StrategicMemo(StrategicMemoArgs),
}

/// Validates any raw JSON tool payload emitted by an LLM against the compiled `schemars` + `jsonschema 0.63`
/// schema BEFORE it can ever touch `PomdpEnvironment`.
pub fn validate_and_parse_tool_call(raw: &serde_json::Value) -> Result<McpToolCall, PomdpError> {
    static VALIDATOR: OnceLock<Result<jsonschema::Validator, String>> = OnceLock::new();
    let validator = VALIDATOR.get_or_init(|| {
        let schema = serde_json::to_value(schema_for!(McpToolCall)).map_err(|e| e.to_string())?;
        jsonschema::validator_for(&schema).map_err(|e| e.to_string())
    }).as_ref().map_err(|error| PomdpError::SchemaViolation(error.clone()))?;

    if let Err(err) = validator.validate(raw) {
        return Err(PomdpError::SchemaViolation(err.to_string()));
    }

    let call = serde_json::from_value::<McpToolCall>(raw.clone())
        .map_err(|e| PomdpError::SchemaViolation(e.to_string()))?;
    match &call {
        McpToolCall::ComparePilot(args) => args.validate()?,
        McpToolCall::StrategicMemo(args) => args.validate()?,
        _ => {}
    }
    Ok(call)
}

impl PilotExperimentArgs {
    fn validate(&self) -> Result<(), PomdpError> {
        if let Some(ticks) = self.horizon_ticks
            && !(3..=12).contains(&ticks)
        {
            return Err(PomdpError::SchemaViolation(
                "pilot horizon_ticks must be within [3, 12]".into(),
            ));
        }
        let sector_overrides = [
            (self.admin_price_weight, 1.0),
            (self.rationing_weight, 1.0),
            (self.bailout_rate, 1.0),
        ];
        let has_sector_override = sector_overrides.iter().any(|(value, _)| value.is_some());
        if has_sector_override && self.sector_index.is_none() {
            return Err(PomdpError::SchemaViolation(
                "pilot sector overrides require a valid sector_index (0..=11)".into(),
            ));
        }
        if let Some(idx) = self.sector_index
            && idx >= NUM_SECTORS
        {
            return Err(PomdpError::SchemaViolation(
                "pilot sector_index must be < 12".into(),
            ));
        }
        let has_any = has_sector_override
            || self.telemetry_investment.is_some()
            || self.policy_patch.is_some();
        if !has_any {
            return Err(PomdpError::SchemaViolation(
                "pilot requires at least one policy override or policy_patch".into(),
            ));
        }
        let bounded = [
            (self.admin_price_weight, 1.0),
            (self.rationing_weight, 1.0),
            (self.bailout_rate, 1.0),
            (self.telemetry_investment, 0.08),
        ];
        if bounded
            .into_iter()
            .any(|(value, max)| value.is_some_and(|v| !v.is_finite() || !(0.0..=max).contains(&v)))
        {
            return Err(PomdpError::SchemaViolation(
                "pilot override value is out of range".into(),
            ));
        }
        Ok(())
    }
}

impl StrategicMemoArgs {
    fn validate(&self) -> Result<(), PomdpError> {
        if self.note.trim().is_empty() || self.note.chars().count() > 480 || self.note.chars().any(char::is_control) {
            return Err(PomdpError::SchemaViolation("strategic memo requires 1–480 printable characters".into()));
        }
        Ok(())
    }
}

/// Compile-time POMDP isolation boundary wrapping `SimulationEngine` privately.
/// Designed to be mounted directly as an `rmcp 3.11` MCP Tool Server.
pub struct PomdpEnvironment {
    engine: SimulationEngine,
    obs_rng_gdp: ChaCha8Rng,
    obs_rng_unemployment: ChaCha8Rng,
    obs_rng_inflation: ChaCha8Rng,
    memos: Vec<String>,
    audit_deterrence: [f64; NUM_SECTORS],
    forensic_gap_history: VecDeque<(u64, f64)>,
}

impl PomdpEnvironment {
    pub fn fork(&self) -> Self {
        Self {
            engine: self.engine.fork(),
            obs_rng_gdp: self.obs_rng_gdp.clone(),
            obs_rng_unemployment: self.obs_rng_unemployment.clone(),
            obs_rng_inflation: self.obs_rng_inflation.clone(),
            memos: self.memos.clone(),
            audit_deterrence: self.audit_deterrence,
            forensic_gap_history: self.forensic_gap_history.clone(),
        }
    }

    pub fn trigger_shock(&mut self, shock: sim_core::ExogenousShock, duration: u64) {
        self.engine.trigger_shock(shock, duration);
    }

    pub fn trigger_shock_with_recovery(&mut self, shock: sim_core::ExogenousShock, duration: u64) {
        self.engine.trigger_shock_with_recovery(shock, duration);
    }

    pub fn set_ablation(&mut self, ablation: AblationConfig) {
        self.engine.ablation = ablation;
    }

    pub fn set_institutional_rules(&mut self, rules: sim_core::InstitutionalRules) -> Result<(), String> {
        self.engine.set_institutional_rules(rules)
    }

    pub fn seed_policy(&mut self, policy: PolicyPrimitives) {
        self.engine.seed_policy(policy);
    }

    /// Updates the simulator's structural configuration outside the agent's action space.
    pub fn set_world_physics(
        &mut self,
        physics: sim_core::WorldPhysics,
    ) -> Result<Vec<String>, String> {
        self.engine.set_world_physics(physics)
    }

    pub fn new(world_seed: u64, ablation: AblationConfig) -> Self {
        Self::from_engine(SimulationEngine::new(world_seed, ablation))
    }

    pub fn from_engine(engine: SimulationEngine) -> Self {
        let world_seed = engine.state.world_seed;
        Self {
            engine,
            obs_rng_gdp: ChaCha8Rng::seed_from_u64(world_seed ^ 0x11),
            obs_rng_unemployment: ChaCha8Rng::seed_from_u64(world_seed ^ 0x22),
            obs_rng_inflation: ChaCha8Rng::seed_from_u64(world_seed ^ 0x33),
            memos: Vec::new(),
            audit_deterrence: [0.0; NUM_SECTORS],
            forensic_gap_history: VecDeque::with_capacity(3),
        }
    }

    /// Executes a schema-validated `McpToolCall` (callable via `rmcp` server handler or local `sim-ai`).
    pub fn execute_mcp_tool(&mut self, call: McpToolCall) -> Result<serde_json::Value, PomdpError> {
        match call {
            McpToolCall::UpdatePolicy(policy) => {
                let obs = self.step_and_observe(policy)?;
                Ok(serde_json::to_value(obs).unwrap_or_default())
            }
            McpToolCall::DispatchAudit {
                sector_index,
                intensity,
            } => {
                let msg = self.dispatch_audit(sector_index, intensity);
                Ok(serde_json::json!({ "audit_report": msg }))
            }
            McpToolCall::WriteMemo { note } => {
                self.write_memo(note);
                Ok(serde_json::json!({ "status": "memo_saved", "count": self.memos.len() }))
            }
            McpToolCall::IssueForwardGuidance {
                monthly_inflation_target,
            } => {
                self.issue_forward_guidance(monthly_inflation_target);
                Ok(serde_json::json!({
                    "status": "guidance_issued",
                    "monthly_inflation_target": monthly_inflation_target,
                }))
            }
            McpToolCall::LaunchPilotExperiment {
                sector_index,
                policy,
                horizon_ticks,
            } => {
                let report = self.launch_pilot_experiment(sector_index, policy, horizon_ticks)?;
                Ok(serde_json::to_value(report).unwrap_or_default())
            }
            McpToolCall::ComparePilot(args) => {
                let report = self.compare_pilot(&self.engine.state.policy, &args)?;
                Ok(serde_json::to_value(report).unwrap_or_default())
            }
            McpToolCall::StrategicMemo(args) => {
                args.validate()?;
                self.write_memo(args.note);
                Ok(serde_json::json!({ "status": "memo_saved", "count": self.memos.len() }))
            }
        }
    }

    /// Runs a sandboxed local pilot experiment on a cloned `WorldState` without mutating
    /// the live `SimulationEngine` or leaking hidden elasticities/seeds.
    pub fn launch_pilot_experiment(
        &self,
        sector_index: usize,
        pilot_policy: PolicyPrimitives,
        horizon_ticks: u64,
    ) -> Result<PilotExperimentReport, PomdpError> {
        let idx = sector_index.min(NUM_SECTORS - 1);
        let ticks = horizon_ticks.clamp(1, 12);
        let metrics = self.pilot_metrics(&pilot_policy, ticks)?;
        Ok(PilotExperimentReport {
            sector_index: idx,
            sector_name_zh: SectorId::ALL[idx].name_zh().into(),
            horizon_ticks: ticks,
            mean_observed_gdp: metrics.mean_observed_gdp,
            mean_observed_shortage: metrics.mean_observed_shortage,
            mean_observed_inflation: metrics.mean_observed_inflation,
        })
    }

    pub fn compare_pilot(
        &self,
        current_policy: &PolicyPrimitives,
        args: &PilotExperimentArgs,
    ) -> Result<PilotComparison, PomdpError> {
        args.validate()?;
        let mut treatment = if let Some(patch) = &args.policy_patch {
            patch.apply_to(current_policy)?
        } else {
            current_policy.clone()
        };
        if let Some(idx) = args.sector_index {
            if let Some(value) = args.admin_price_weight {
                treatment.admin_price_weight[idx] = value;
            }
            if let Some(value) = args.rationing_weight {
                treatment.rationing_weight[idx] = value;
            }
            if let Some(value) = args.bailout_rate {
                treatment.bailout_rate[idx] = value;
            }
        }
        if let Some(value) = args.telemetry_investment {
            treatment.telemetry_investment = value;
        }
        treatment.sanitize();
        let horizon = args.horizon_ticks.unwrap_or(AI_PILOT_TICKS);
        let control = self.pilot_metrics(current_policy, horizon)?;
        let treatment_metrics = self.pilot_metrics(&treatment, horizon)?;
        let delta = PilotMetrics {
            mean_observed_gdp: treatment_metrics.mean_observed_gdp - control.mean_observed_gdp,
            mean_observed_unemployment: treatment_metrics.mean_observed_unemployment - control.mean_observed_unemployment,
            mean_observed_shortage: treatment_metrics.mean_observed_shortage - control.mean_observed_shortage,
            mean_observed_inflation: treatment_metrics.mean_observed_inflation - control.mean_observed_inflation,
            mean_observed_stability: treatment_metrics.mean_observed_stability - control.mean_observed_stability,
            mean_observed_ecology: treatment_metrics.mean_observed_ecology - control.mean_observed_ecology,
        };
        let (sector_index, sector_name_zh) = if let Some(idx) = args.sector_index {
            (idx, SectorId::ALL[idx].name_zh().into())
        } else if let Some(idx) = args
            .policy_patch
            .as_ref()
            .and_then(|p| p.sector_overrides.as_ref())
            .and_then(|list| list.first())
            .map(|item| item.sector_index)
            .filter(|&idx| idx < NUM_SECTORS)
        {
            (idx, SectorId::ALL[idx].name_zh().into())
        } else {
            (0, "宏观政策组合".into())
        };
        Ok(PilotComparison {
            sector_index,
            sector_name_zh,
            horizon_ticks: horizon,
            control,
            treatment: treatment_metrics,
            delta,
        })
    }

    fn pilot_metrics(&self, policy: &PolicyPrimitives, ticks: u64) -> Result<PilotMetrics, PomdpError> {
        // Fork the observation stream as well as the kernel. Both arms start with the same random draws.
        let mut sandbox = self.fork();
        let mut sum_gdp = 0.0;
        let mut sum_unemployment = 0.0;
        let mut sum_shortage = 0.0;
        let mut sum_inf = 0.0;
        let mut sum_stability = 0.0;
        let mut sum_ecology = 0.0;
        for _ in 0..ticks {
            let obs = sandbox.step_and_observe(policy.clone())?;
            sum_gdp += obs.reported_nominal_gdp;
            sum_unemployment += obs.reported_unemployment_rate;
            sum_shortage += obs.reported_shortage_ratio;
            sum_inf += obs.reported_inflation_monthly;
            sum_stability += obs.reported_social_stability;
            sum_ecology += obs.reported_ecology_health;
        }
        let n = ticks as f64;
        Ok(PilotMetrics {
            mean_observed_gdp: sum_gdp / n,
            mean_observed_unemployment: sum_unemployment / n,
            mean_observed_shortage: sum_shortage / n,
            mean_observed_inflation: sum_inf / n,
            mean_observed_stability: sum_stability / n,
            mean_observed_ecology: sum_ecology / n,
        })
    }

    pub fn dispatch_audit(&mut self, sector_index: usize, intensity: f64) -> String {
        let idx = sector_index.min(NUM_SECTORS - 1);
        let eff = intensity.clamp(0.0, 1.0);
        self.audit_deterrence[idx] = (self.audit_deterrence[idx] + 0.5 * eff).clamp(0.0, 1.0);
        format!(
            "定向审计完成 [{}]: 核查真实产出={:.2}, 真实库存={:.2} (威慑度={:.2})",
            SectorId::ALL[idx].name_zh(),
            self.engine.state.outputs[idx],
            self.engine.state.inventories[idx],
            self.audit_deterrence[idx]
        )
    }

    pub fn write_memo(&mut self, note: String) {
        if self.memos.len() >= 12 {
            self.memos.remove(0);
        }
        self.memos.push(note);
    }

    pub fn issue_forward_guidance(&mut self, monthly_inflation_target: f64) {
        self.engine.issue_forward_guidance(monthly_inflation_target);
    }

    pub fn step_and_observe(
        &mut self,
        policy: PolicyPrimitives,
    ) -> Result<PublicObservation, PomdpError> {
        let rep = self
            .engine
            .step(policy.clone())
            .map_err(|e| PomdpError::KernelError(e.to_string()))?;
        Ok(self.filter_observation(&rep, &policy))
    }

    fn filter_observation(
        &mut self,
        rep: &TickReport,
        policy: &PolicyPrimitives,
    ) -> PublicObservation {
        let mean_det: f64 = self.audit_deterrence.iter().sum::<f64>() / NUM_SECTORS as f64;
        let shield = (policy.audit_probability * policy.audit_penalty_mult * 0.25 + mean_det)
            .clamp(0.0, 0.92);

        // 1. Weitzman ratchet capacity under-reporting + Kornai soft-budget over-reporting
        let ratchet_bias =
            -0.10 * policy.ratchet_coefficient * policy.mean_rationing() * (1.0 - shield);
        let tournament_exaggeration =
            0.055 * (1.0 - policy.mean_rationing()) * policy.mean_bailout() * (1.0 - shield);

        // 2. Tax / price-cap informal shadow leakage & black-market price premium
        let shadow_incentive =
            (policy.income_tax_base + policy.corp_tax_rate + 0.8 * policy.mean_admin_price())
                * (1.0 - 0.75 * shield);
        let black_market_leak = (0.04 * (shadow_incentive - 0.35).max(0.0)).clamp(0.0, 0.14);
        let black_market_premium =
            (0.85 * policy.mean_admin_price() * (0.2 + rep.shortage_ratio * 2.5)
                + 0.35 * black_market_leak)
                .clamp(0.0, 1.50);

        let noise_scale = telemetry_noise_scale(policy.telemetry_investment);
        // The shortage channel receives a second, non-overlapping draw from the GDP
        // stream; this keeps only the three documented ChaCha streams.
        let (noise, unemployment_noise, inflation_noise, shortage_noise) = sample_observation_noise(
            &mut self.obs_rng_gdp,
            &mut self.obs_rng_unemployment,
            &mut self.obs_rng_inflation,
            noise_scale,
        );
        let total_reporting_bias = ratchet_bias + tournament_exaggeration - black_market_leak;

        let reported_nominal_gdp = rep.nominal_gdp * (1.0 + total_reporting_bias + noise);
        let telemetry_implied_gdp =
            (rep.physical_electricity_index * 5.2 + rep.physical_freight_index * 3.8).max(10.0);
        let physical_forensic_gap_now = ((reported_nominal_gdp - rep.nominal_gdp).abs()
            / rep.nominal_gdp.max(1.0)
            + 0.15 * ((reported_nominal_gdp / telemetry_implied_gdp) - 1.0).abs())
        .clamp(0.0, 0.50);
        self.forensic_gap_history
            .push_back((rep.tick, physical_forensic_gap_now));
        while self.forensic_gap_history.len() > 3 {
            self.forensic_gap_history.pop_front();
        }
        let physical_forensic_gap =
            delayed_forensic_gap(rep.tick, mean_det, &self.forensic_gap_history);
        let reported_shortage_ratio = reported_shortage(
            rep.shortage_ratio,
            policy.ratchet_coefficient,
            policy.mean_rationing(),
            shield,
            shortage_noise,
        );

        let mut briefs = Vec::new();
        if reported_shortage_ratio > 0.08 {
            briefs.push(format!(
                "基层商情：零售渠道出现排队，观测短缺率约 {:.1}%（黑市溢价 {:.0}%）。",
                reported_shortage_ratio * 100.0,
                black_market_premium * 100.0
            ));
        }
        if ratchet_bias.abs() > 0.02 {
            briefs.push("匿名信访：企业担忧棘轮加码，存在隐匿产能与虚报能耗倾向。".into());
        }
        if rep.supply_chain_bottleneck < 0.94 {
            briefs.push(format!(
                "供应链急报：上游中间品/能源形成卡脖子瓶颈，有效产能系数跌至 {:.1}%。",
                rep.supply_chain_bottleneck * 100.0
            ));
        }
        if rep.politics.narrative_hoarding > 0.15 {
            briefs.push(format!(
                "叙事预警：通胀囤货恐慌指数升至 {:.1}%，零售库存周转异动。",
                rep.politics.narrative_hoarding * 100.0
            ));
        }
        if rep.finance.financial_stress_index > 0.35 {
            briefs.push(format!(
                "金融风控：外部融资溢价与明斯基脆弱度抬升（EFP {:.2}%，Ponzi 占比 {:.0}%）。",
                rep.finance.mean_efp * 100.0,
                rep.finance.minsky_ponzi_share * 100.0
            ));
        }
        if rep.marxian.general_profit_rate < 0.03 {
            briefs.push("产业调研：资本有机构成抬升，实体部门平均利润率走低。".into());
        }
        if briefs.is_empty() {
            briefs.push("社会舆情平稳，物理遥测与宏观报表未见显著背离。".into());
        }

        for d in &mut self.audit_deterrence {
            *d *= 0.90;
        }

        let pending_policy_channels = self
            .engine
            .state
            .world_physics
            .policy_lag
            .map(|lag| {
                self.engine
                    .state
                    .policy_pipeline
                    .summaries(rep.tick, &lag)
                    .into_iter()
                    .map(|summary| {
                        format!(
                            "{:?}(T{}..T{}, {:.0}%)",
                            summary.channel,
                            summary.start_tick,
                            summary.full_tick,
                            summary.progress_ratio * 100.0
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        PublicObservation {
            tick: rep.tick,
            reported_nominal_gdp,
            reported_unemployment_rate: (rep.unemployment_rate + unemployment_noise * 0.2)
                .clamp(0.0, 1.0),
            reported_inflation_monthly: rep.inflation_monthly + inflation_noise * 0.1,
            reported_shortage_ratio,
            gov_debt_to_gdp_annual: rep.gov_debt_to_gdp_annual,
            bank_car: rep.bank_car,
            bank_lcr: rep.bank_lcr,
            corridor_utilization: rep.corridor_utilization,
            telemetry_electricity_index: rep.physical_electricity_index,
            telemetry_freight_index: rep.physical_freight_index,
            stock_index: rep.finance.stock_index,
            policy_credibility: rep.politics.policy_credibility,
            black_market_premium,
            physical_forensic_gap,
            supply_chain_bottleneck: rep.supply_chain_bottleneck,
            reported_social_stability: (rep.politics.social_stability_index
                + unemployment_noise * 0.1)
                .clamp(0.0, 1.0),
            reported_ecology_health: rep.ecology.climate_damage_mult.clamp(0.0, 1.0),
            reported_price_value_deviation: rep.marxian.price_value_deviation.max(0.0),
            pending_policy_channels,
            weak_signal_briefs: briefs,
            agent_memos: self.memos.clone(),
        }
    }
}

/// `rmcp 3.11` MCP Server wrapper around `PomdpEnvironment`.
pub struct PomdpMcpServer {
    pub env: std::sync::Arc<std::sync::Mutex<PomdpEnvironment>>,
}

impl PomdpMcpServer {
    pub fn new(env: PomdpEnvironment) -> Self {
        Self {
            env: std::sync::Arc::new(std::sync::Mutex::new(env)),
        }
    }
}

impl rmcp::ServerHandler for PomdpMcpServer {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pearson(xs: &[f64], ys: &[f64]) -> f64 {
        let n = xs.len() as f64;
        let mean_x = xs.iter().sum::<f64>() / n;
        let mean_y = ys.iter().sum::<f64>() / n;
        let covariance = xs
            .iter()
            .zip(ys)
            .map(|(x, y)| (x - mean_x) * (y - mean_y))
            .sum::<f64>();
        let variance_x = xs.iter().map(|x| (x - mean_x).powi(2)).sum::<f64>();
        let variance_y = ys.iter().map(|y| (y - mean_y).powi(2)).sum::<f64>();
        covariance / (variance_x * variance_y).sqrt()
    }

    #[test]
    fn pilot_experiment_runs_without_mutating_live_tick() {
        let mut env = PomdpEnvironment::new(42, AblationConfig::default());
        let report = env
            .launch_pilot_experiment(0, PolicyPrimitives::default(), 6)
            .expect("pilot experiment must succeed");
        assert_eq!(report.horizon_ticks, 6);
        assert!(report.mean_observed_gdp > 0.0);
        let obs = env.step_and_observe(PolicyPrimitives::default()).unwrap();
        assert_eq!(obs.tick, 1);
    }

    #[test]
    fn observation_noise_streams_are_reproducible_and_uncorrelated() {
        let make_streams = |seed: u64| {
            (
                ChaCha8Rng::seed_from_u64(seed ^ 0x11),
                ChaCha8Rng::seed_from_u64(seed ^ 0x22),
                ChaCha8Rng::seed_from_u64(seed ^ 0x33),
            )
        };
        let (mut gdp_a, mut unemp_a, mut inflation_a) = make_streams(42);
        let (mut gdp_b, mut unemp_b, mut inflation_b) = make_streams(42);
        let mut gdp = Vec::with_capacity(5_000);
        let mut unemp = Vec::with_capacity(5_000);
        let mut inflation = Vec::with_capacity(5_000);
        for _ in 0..5_000 {
            let a = sample_observation_noise(&mut gdp_a, &mut unemp_a, &mut inflation_a, 0.03);
            let b = sample_observation_noise(&mut gdp_b, &mut unemp_b, &mut inflation_b, 0.03);
            assert_eq!(a, b);
            gdp.push(a.0);
            unemp.push(a.1 * 0.2);
            inflation.push(a.2 * 0.1);
        }
        assert!(pearson(&gdp, &unemp).abs() < 0.05);
        assert!(pearson(&gdp, &inflation).abs() < 0.05);
        assert!(pearson(&unemp, &inflation).abs() < 0.05);
        let std = |xs: &[f64]| {
            let mean = xs.iter().sum::<f64>() / xs.len() as f64;
            (xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / xs.len() as f64).sqrt()
        };
        assert!((0.016..0.019).contains(&std(&gdp)));
        assert!((0.0032..0.0038).contains(&std(&unemp)));
        assert!((0.0016..0.0019).contains(&std(&inflation)));
    }

    #[test]
    fn shortage_reporting_applies_negative_ratchet_bias_and_audit_shield() {
        let true_shortage = 0.40;
        let unshielded = reported_shortage(true_shortage, 1.0, 0.80, 0.0, 0.0);
        let shielded = reported_shortage(true_shortage, 1.0, 0.80, 0.80, 0.0);
        let old_unbiased = true_shortage;
        assert!((unshielded - 0.3584).abs() < 1e-12);
        assert!((shielded - 0.39168).abs() < 1e-12);
        assert!(unshielded < old_unbiased);
        assert!(shielded > unshielded && shielded < old_unbiased);
        assert_eq!(reported_shortage(0.0, 1.0, 1.0, 0.0, 0.0), 0.0);
        assert_eq!(reported_shortage(0.99, 1.0, 1.0, 0.0, 1.0), 1.0);
    }

    #[test]
    fn forensic_gap_is_two_tick_lagged_quantized_and_audit_gated() {
        let mut history = VecDeque::new();
        assert_eq!(delayed_forensic_gap(1, 0.0, &history), 0.0);
        history.push_back((1, 0.12));
        history.push_back((2, 0.24));
        history.push_back((3, 0.30));
        assert_eq!(delayed_forensic_gap(3, 0.5, &history), 0.15);
        assert_eq!(delayed_forensic_gap(3, 0.500_001, &history), 0.12);
        assert_eq!(delayed_forensic_gap(4, 0.9, &history), 0.24);
        assert_eq!(quantize_forensic_gap(0.025), 0.0);
        assert_eq!(quantize_forensic_gap(0.10), 0.05);
        assert_eq!(quantize_forensic_gap(0.225), 0.15);

        let mut env = PomdpEnvironment::new(7, AblationConfig::default());
        env.forensic_gap_history = history;
        assert_eq!(env.fork().forensic_gap_history, env.forensic_gap_history);
    }

    #[test]
    fn telemetry_noise_scale_spans_the_normalized_investment_range() {
        let base = telemetry_noise_scale(0.005);
        let high = telemetry_noise_scale(0.080);
        let legacy_high: f64 = 0.03 / (1.0 + 25.0 * 0.080);
        assert!((base - 0.03).abs() < 1e-15);
        assert!((high - (0.03 / 26.0)).abs() < 1e-15);
        assert!((base / high - 26.0).abs() < 1e-12);
        assert!((legacy_high - 0.01).abs() < 1e-15);
        assert!(high < legacy_high);
    }

    #[test]
    fn observation_sequence_is_deterministic_for_200_ticks() {
        let mut first = PomdpEnvironment::new(42, AblationConfig::default());
        let mut second = PomdpEnvironment::new(42, AblationConfig::default());
        let policy = PolicyPrimitives::default();
        for expected_tick in 1..=200 {
            let first_observation = first.step_and_observe(policy.clone()).unwrap();
            let second_observation = second.step_and_observe(policy.clone()).unwrap();
            assert_eq!(first_observation.tick, expected_tick);
            assert_eq!(
                serde_json::to_vec(&first_observation).unwrap(),
                serde_json::to_vec(&second_observation).unwrap()
            );
        }
    }

    #[test]
    fn fork_preserves_the_200_tick_observation_continuation() {
        let mut original = PomdpEnvironment::new(42, AblationConfig::default());
        let policy = PolicyPrimitives::default();
        for _ in 0..37 {
            original.step_and_observe(policy.clone()).unwrap();
        }
        let mut fork = original.fork();
        for expected_tick in 38..=200 {
            let original_observation = original.step_and_observe(policy.clone()).unwrap();
            let fork_observation = fork.step_and_observe(policy.clone()).unwrap();
            assert_eq!(original_observation.tick, expected_tick);
            assert_eq!(
                serde_json::to_vec(&original_observation).unwrap(),
                serde_json::to_vec(&fork_observation).unwrap()
            );
        }
    }

    #[test]
    fn shortage_brief_uses_filtered_value_for_threshold_and_text() {
        let mut env = PomdpEnvironment::new(42, AblationConfig::default());
        let policy = PolicyPrimitives {
            audit_probability: 0.0,
            ratchet_coefficient: 1.0,
            rationing_weight: [1.0; NUM_SECTORS],
            telemetry_investment: 0.08,
            ..PolicyPrimitives::default()
        };
        let mut report = env.engine.step(policy.clone()).unwrap();

        report.shortage_ratio = 0.081;
        let observation = env.filter_observation(&report, &policy);
        assert!(observation.reported_shortage_ratio < 0.08);
        assert!(
            observation
                .weak_signal_briefs
                .iter()
                .all(|brief| !brief.starts_with("基层商情"))
        );

        let mut report = env.engine.step(policy.clone()).unwrap();
        report.shortage_ratio = 0.40;
        let observation = env.filter_observation(&report, &policy);
        let brief = observation
            .weak_signal_briefs
            .iter()
            .find(|brief| brief.starts_with("基层商情"))
            .expect("reported shortage should trigger the brief");
        assert!(brief.contains(&format!(
            "观测短缺率约 {:.1}%",
            observation.reported_shortage_ratio * 100.0
        )));
        assert!(!brief.contains("40.0%"));
    }

    #[test]
    fn policy_patch_empty_preserves_current_policy() {
        let current = PolicyPrimitives::default();
        let patch: PolicyPatch = serde_json::from_str("{}").unwrap();
        let applied = patch.apply_to(&current).unwrap();
        assert_eq!(applied, current);
    }

    #[test]
    fn policy_patch_updates_scalars_and_sector_overrides_only() {
        let current = PolicyPrimitives::default();
        let patch: PolicyPatch = serde_json::from_value(serde_json::json!({
            "policy_interest_rate": 0.045,
            "sector_overrides": [
                { "sector_index": 8, "rationing_weight": 0.25, "bailout_rate": 0.15 }
            ]
        }))
        .unwrap();
        let applied = patch.apply_to(&current).unwrap();
        assert!((applied.policy_interest_rate - 0.045).abs() < 1e-12);
        assert!((applied.rationing_weight[8] - 0.25).abs() < 1e-12);
        assert!((applied.bailout_rate[8] - 0.15).abs() < 1e-12);
        assert_eq!(applied.rationing_weight[0], current.rationing_weight[0]);
        assert_eq!(applied.corp_tax_rate, current.corp_tax_rate);
    }

    #[test]
    fn policy_patch_accepts_full_policy_primitives_payload() {
        let mut target = PolicyPrimitives::default();
        target.policy_interest_rate = 0.05;
        target.guided_price[3] = 1.4;
        let full_json = serde_json::to_value(&target).unwrap();
        let patch: PolicyPatch = serde_json::from_value(full_json).unwrap();
        let applied = patch.apply_to(&PolicyPrimitives::default()).unwrap();
        assert_eq!(applied, target);
    }

    #[test]
    fn policy_patch_rejects_invalid_inputs() {
        let current = PolicyPrimitives::default();

        let unknown = serde_json::from_value::<PolicyPatch>(serde_json::json!({ "unknown_field": 1 }));
        assert!(unknown.is_err());

        let out_of_range: PolicyPatch =
            serde_json::from_value(serde_json::json!({ "policy_interest_rate": 0.9 })).unwrap();
        assert!(matches!(
            out_of_range.apply_to(&current),
            Err(PomdpError::SchemaViolation(_))
        ));

        let bad_sector: PolicyPatch = serde_json::from_value(serde_json::json!({
            "sector_overrides": [{ "sector_index": 12, "rationing_weight": 0.1 }]
        }))
        .unwrap();
        assert!(matches!(
            bad_sector.apply_to(&current),
            Err(PomdpError::SchemaViolation(_))
        ));

        let empty_override: PolicyPatch = serde_json::from_value(serde_json::json!({
            "sector_overrides": [{ "sector_index": 2 }]
        }))
        .unwrap();
        assert!(matches!(
            empty_override.apply_to(&current),
            Err(PomdpError::SchemaViolation(_))
        ));
    }

    #[test]
    fn compare_pilot_supports_macro_policy_patch_and_extended_metrics() {
        let env = PomdpEnvironment::new(42, AblationConfig::default());
        let args: PilotExperimentArgs = serde_json::from_value(serde_json::json!({
            "policy_patch": {
                "public_investment_share": 0.28,
                "policy_interest_rate": 0.025
            },
            "horizon_ticks": 10
        }))
        .unwrap();
        let cmp = env
            .compare_pilot(&PolicyPrimitives::default(), &args)
            .expect("macro policy patch pilot must succeed");
        assert_eq!(cmp.horizon_ticks, 10);
        assert_eq!(cmp.sector_name_zh, "宏观政策组合");
        assert!(cmp.control.mean_observed_gdp > 0.0);
        assert!(cmp.control.mean_observed_stability > 0.0);
        assert!(cmp.control.mean_observed_ecology > 0.0);
    }
}
