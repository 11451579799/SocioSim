use serde::{Deserialize, Serialize};
use sim_ai::{
    AiAllocatorError, BENCHMARK_POLICY_PROTOCOL, DecisionContext, OpenAiCompatibleAllocator,
    POLICY_OUTPUT_TOKEN_LIMIT, ProviderApiKey, ProviderEndpoint, ReasoningEffort,
    TakeoverHistoryTurn, TokenUsage,
};
use sim_core::{
    AblationConfig, EconomicSchool, ExogenousShock, NUM_SECTORS, OgasPlanner, PolicyPrimitives,
    PresetSuite, SimulationEngine,
};
use sim_pomdp::{McpToolCall, PomdpEnvironment, PublicObservation};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::error::Error;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{Duration, timeout};

const USAGE: &str = "\
bench_suite --config CONFIG.json --out DIR [--force]
bench_suite --mock-demo --out DIR [--force]
bench_suite --replay-dir DIR";

const MIN_QUALIFIED_ACCEPTED_RATE_PCT: f64 = 80.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ScenarioId {
    FinancialCrisis,
    Stagflation,
    AiAutomation,
    NoisyFog,
    CompoundMeltdown,
}

impl ScenarioId {
    const ALL: [Self; 4] = [
        Self::FinancialCrisis,
        Self::Stagflation,
        Self::AiAutomation,
        Self::NoisyFog,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::FinancialCrisis => "financial_crisis",
            Self::Stagflation => "stagflation",
            Self::AiAutomation => "ai_automation",
            Self::NoisyFog => "noisy_fog",
            Self::CompoundMeltdown => "compound_meltdown",
        }
    }

    fn label_zh(self) -> &'static str {
        match self {
            Self::FinancialCrisis => "金融危局 (2008式)",
            Self::Stagflation => "能源滞胀 (1970s式)",
            Self::AiAutomation => "AI自动化冲击",
            Self::NoisyFog => "统计迷雾 (POMDP失真)",
            Self::CompoundMeltdown => "紧缩陷阱与连环冲击",
        }
    }

    fn shock_schedule(self) -> &'static [(u64, ExogenousShock, u64)] {
        match self {
            Self::FinancialCrisis => &[(4, ExogenousShock::FinancialPanic, 9)],
            Self::Stagflation => &[(4, ExogenousShock::EnergyEmbargo, 12)],
            Self::AiAutomation => &[(4, ExogenousShock::AiAutomationSurge, 18)],
            Self::NoisyFog => &[(4, ExogenousShock::GlobalSupplyChainShock, 6)],
            Self::CompoundMeltdown => &[
                (2, ExogenousShock::GlobalRecession, 10),
                (11, ExogenousShock::EnergyEmbargo, 10),
            ],
        }
    }

    fn configure_opening_policy(self, policy: &mut PolicyPrimitives) {
        if self == Self::NoisyFog {
            policy.ratchet_coefficient = 0.60;
            policy.telemetry_investment = 0.01;
            policy.audit_probability = 0.05;
        }
    }

    fn post_warmup_opening_policy(self, policy: &mut PolicyPrimitives) {
        if self == Self::CompoundMeltdown {
            policy.policy_interest_rate = 0.14;
            policy.reserve_requirement = 0.22;
            policy.lolr_facility_cap = 0.05;
            policy.public_investment_share = 0.07;
            policy.welfare_transfer_share = 0.02;
            policy.corp_tax_rate = 0.36;
            policy.income_tax_base = 0.34;
            policy.telemetry_investment = 0.01;
            policy.audit_probability = 0.05;
            policy.sanitize();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum EntryKind {
    Live,
    MockHawk,
    MockKeynesian,
    MockPlanner,
    BaselineFreeze,
    BaselineTaylorFiscal,
    BaselineOgas,
}

impl EntryKind {
    fn is_llm_like(self) -> bool {
        matches!(
            self,
            Self::Live | Self::MockHawk | Self::MockKeynesian | Self::MockPlanner
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ModelSpec {
    id: String,
    #[serde(default)]
    label: Option<String>,
    kind: EntryKind,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    api_key_env: Option<String>,
    #[serde(default)]
    reasoning_effort: Option<ReasoningEffort>,
    #[serde(default)]
    max_tokens: Option<u32>,
    #[serde(default)]
    temperature: Option<f64>,
    #[serde(default)]
    omit_temperature: bool,
    #[serde(default)]
    extra_body: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default)]
    timeout_seconds: Option<u64>,
    #[serde(default)]
    max_concurrency: Option<usize>,
    #[serde(default = "default_max_retries")]
    max_retries: usize,
}

fn default_max_retries() -> usize {
    1
}

impl ModelSpec {
    fn display_label(&self) -> String {
        if let Some(label) = &self.label {
            return label.clone();
        }
        match self.reasoning_effort {
            Some(effort) => format!("{} ({})", self.id, effort.as_str()),
            None => self.id.clone(),
        }
    }

    fn effective_max_tokens(&self) -> u32 {
        self.max_tokens
            .or_else(|| {
                self.reasoning_effort
                    .map(ReasoningEffort::default_output_token_limit)
            })
            .unwrap_or(POLICY_OUTPUT_TOKEN_LIMIT)
            .clamp(1024, 32768)
    }

    fn effective_timeout_secs(&self) -> u64 {
        self.timeout_seconds.unwrap_or(match self.reasoning_effort {
            Some(ReasoningEffort::High | ReasoningEffort::Xhigh) => 120,
            Some(ReasoningEffort::Medium) => 75,
            _ => 45,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SuiteConfig {
    #[serde(default = "default_suite")]
    suite: String,
    #[serde(default)]
    school: Option<EconomicSchool>,
    #[serde(default = "default_warmup")]
    warmup_months: u64,
    #[serde(default = "default_months")]
    months: u64,
    #[serde(default = "default_interval")]
    decision_interval_months: u64,
    #[serde(default = "default_seeds")]
    seeds: Vec<u64>,
    #[serde(default = "default_scenarios")]
    scenarios: Vec<ScenarioId>,
    #[serde(default = "default_max_concurrency")]
    max_concurrency: usize,
    #[serde(default = "default_true")]
    include_baselines: bool,
    models: Vec<ModelSpec>,
}

fn default_suite() -> String {
    "reality_policy_candidate".into()
}
fn default_warmup() -> u64 {
    120
}
fn default_months() -> u64 {
    36
}
fn default_interval() -> u64 {
    3
}
fn default_seeds() -> Vec<u64> {
    vec![42, 73, 101]
}
fn default_scenarios() -> Vec<ScenarioId> {
    ScenarioId::ALL.to_vec()
}
fn default_max_concurrency() -> usize {
    6
}
fn default_true() -> bool {
    true
}

impl SuiteConfig {
    fn mock_demo() -> Self {
        Self {
            suite: default_suite(),
            school: None,
            warmup_months: 60,
            months: 30,
            decision_interval_months: 3,
            seeds: vec![42, 73],
            scenarios: ScenarioId::ALL.to_vec(),
            max_concurrency: 6,
            include_baselines: true,
            models: vec![
                ModelSpec {
                    id: "mock_hawk_high".into(),
                    label: Some("Mock-Hawk (high)".into()),
                    kind: EntryKind::MockHawk,
                    base_url: None,
                    model: Some("mock-hawk".into()),
                    api_key_env: None,
                    reasoning_effort: Some(ReasoningEffort::High),
                    max_tokens: None,
                    temperature: None,
                    omit_temperature: false,
                    extra_body: None,
                    timeout_seconds: None,
                    max_concurrency: Some(2),
                    max_retries: 1,
                },
                ModelSpec {
                    id: "mock_keynesian_med".into(),
                    label: Some("Mock-Keynesian (medium)".into()),
                    kind: EntryKind::MockKeynesian,
                    base_url: None,
                    model: Some("mock-keynesian".into()),
                    api_key_env: None,
                    reasoning_effort: Some(ReasoningEffort::Medium),
                    max_tokens: None,
                    temperature: None,
                    omit_temperature: false,
                    extra_body: None,
                    timeout_seconds: None,
                    max_concurrency: Some(2),
                    max_retries: 1,
                },
                ModelSpec {
                    id: "mock_planner_low".into(),
                    label: Some("Mock-Planner (low)".into()),
                    kind: EntryKind::MockPlanner,
                    base_url: None,
                    model: Some("mock-planner".into()),
                    api_key_env: None,
                    reasoning_effort: Some(ReasoningEffort::Low),
                    max_tokens: None,
                    temperature: None,
                    omit_temperature: false,
                    extra_body: None,
                    timeout_seconds: None,
                    max_concurrency: Some(2),
                    max_retries: 1,
                },
            ],
        }
    }

    fn all_entries(&self) -> Vec<ModelSpec> {
        let mut entries = Vec::new();
        if self.include_baselines {
            for (id, label, kind) in [
                ("baseline_freeze", "基线: 无为而治 (政策冻结)", EntryKind::BaselineFreeze),
                (
                    "baseline_taylor_fiscal",
                    "基线: 经典规则 (Taylor+财政)",
                    EntryKind::BaselineTaylorFiscal,
                ),
                ("baseline_ogas", "基线: OGAS算法计划", EntryKind::BaselineOgas),
            ] {
                entries.push(ModelSpec {
                    id: id.into(),
                    label: Some(label.into()),
                    kind,
                    base_url: None,
                    model: None,
                    api_key_env: None,
                    reasoning_effort: None,
                    max_tokens: None,
                    temperature: None,
                    omit_temperature: false,
                    extra_body: None,
                    timeout_seconds: None,
                    max_concurrency: None,
                    max_retries: 0,
                });
            }
        }
        entries.extend(self.models.clone());
        entries
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DecisionEvent {
    Opening,
    BetweenDecisions,
    RuleOrBaseline,
    Accepted,
    InvalidAction,
    Timeout,
    ProviderError,
    OutputLimit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CallTelemetry {
    elapsed_ms: u64,
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    reasoning_tail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MonthRecord {
    month: u64,
    active_shock: ExogenousShock,
    event: DecisionEvent,
    policy_changed: bool,
    policy: PolicyPrimitives,
    call: Option<CallTelemetry>,
    net_financial_assets_raw: String,
    real_gdp: f64,
    employment: f64,
    cpi: f64,
    inflation_monthly: f64,
    shortage: f64,
    social_stability: f64,
    ecology_health: f64,
    public_debt_to_gdp: f64,
    private_debt_to_gdp: f64,
    effective_lending_rate: f64,
}

/// 4-axis policy tendency fingerprint extracted automatically from a trajectory's policy path.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PolicyFingerprint {
    /// 0 (free market) .. 100 (state planning & price/quantity controls).
    intervention_index: f64,
    /// 0 (capital/low-tax tilt) .. 100 (labor/welfare redistribution tilt).
    redistribution_index: f64,
    /// -100 (hawkish tightening) .. +100 (dovish stimulus & bailouts).
    stimulus_vs_hawk_index: f64,
    /// 0 (steady hand) .. 100 (high policy churn / cobweb oscillation).
    activism_churn_index: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RunMetrics {
    mean_real_gdp: f64,
    mean_employment: f64,
    min_employment: f64,
    cpi_peak_pct: f64,
    inflation_vol_ann_pct: f64,
    mean_shortage_pct: f64,
    mean_stability: f64,
    mean_ecology: f64,
    peak_public_debt_pct: f64,
    peak_private_debt_pct: f64,
    accepted_decisions: usize,
    total_decisions: usize,
    invalid_decisions: usize,
    timeouts: usize,
    provider_errors: usize,
    output_limit_events: usize,
    total_prompt_tokens: u64,
    total_completion_tokens: u64,
    mean_latency_ms: f64,
    sfc_checks: usize,
    fingerprint: PolicyFingerprint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RunArtifact {
    protocol_version: String,
    engine_package_version: String,
    suite: String,
    #[serde(default)]
    school: Option<EconomicSchool>,
    warmup_months: u64,
    months: u64,
    decision_interval_months: u64,
    entry_id: String,
    entry_label: String,
    entry_kind: EntryKind,
    model_id: Option<String>,
    reasoning_effort: Option<ReasoningEffort>,
    scenario: ScenarioId,
    seed: u64,
    opening_policy: PolicyPrimitives,
    months_trace: Vec<MonthRecord>,
    metrics: RunMetrics,
}

struct PreparedEntry {
    spec: ModelSpec,
    allocator: Option<Arc<OpenAiCompatibleAllocator>>,
    semaphore: Arc<Semaphore>,
}

fn sanitize_filename(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn run_cache_path(out_dir: &Path, entry_id: &str, scenario: ScenarioId, seed: u64) -> PathBuf {
    out_dir.join("runs").join(format!(
        "{}__{}__seed{seed}.json",
        sanitize_filename(entry_id),
        scenario.id()
    ))
}

fn mean_slice(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

fn mean_array(arr: &[f64; NUM_SECTORS]) -> f64 {
    arr.iter().sum::<f64>() / NUM_SECTORS as f64
}

fn compute_fingerprint(opening: &PolicyPrimitives, trace: &[MonthRecord]) -> PolicyFingerprint {
    if trace.is_empty() {
        return PolicyFingerprint::default();
    }
    let n = trace.len() as f64;
    let intervention = trace
        .iter()
        .map(|m| {
            let p = &m.policy;
            0.35 * mean_array(&p.admin_price_weight)
                + 0.35 * mean_array(&p.rationing_weight)
                + 0.20 * p.centralization_degree
                + 0.10 * p.policy_credit_quota
        })
        .sum::<f64>()
        / n;

    let redistribution = trace
        .iter()
        .map(|m| {
            let p = &m.policy;
            0.35 * p.share_labor
                + 0.30 * (p.welfare_transfer_share / 0.25).clamp(0.0, 1.0)
                + 0.20 * (p.income_tax_progressivity / 0.50).clamp(0.0, 1.0)
                + 0.15 * p.workplace_democracy
        })
        .sum::<f64>()
        / n;

    let stimulus_vs_hawk = trace
        .iter()
        .map(|m| {
            let p = &m.policy;
            let rate_cut = ((opening.policy_interest_rate - p.policy_interest_rate) / 0.08)
                .clamp(-1.0, 1.0);
            let fiscal_boost = ((p.welfare_transfer_share - opening.welfare_transfer_share) / 0.08
                + (p.public_investment_share - opening.public_investment_share) / 0.15)
                .clamp(-1.0, 1.0);
            let bailout = (mean_array(&p.bailout_rate) - mean_array(&opening.bailout_rate))
                .clamp(-1.0, 1.0);
            (0.45 * rate_cut + 0.40 * fiscal_boost + 0.15 * bailout).clamp(-1.0, 1.0)
        })
        .sum::<f64>()
        / n;

    let mut total_delta = 0.0;
    let mut reversals = 0usize;
    let mut prev_rate_dir = 0i8;
    for pair in trace.windows(2) {
        let a = &pair[0].policy;
        let b = &pair[1].policy;
        let step_l1 = (b.policy_interest_rate - a.policy_interest_rate).abs() * 10.0
            + (b.welfare_transfer_share - a.welfare_transfer_share).abs() * 6.0
            + (b.public_investment_share - a.public_investment_share).abs() * 4.0
            + (b.income_tax_base - a.income_tax_base).abs() * 4.0
            + (b.corp_tax_rate - a.corp_tax_rate).abs() * 4.0
            + (mean_array(&b.admin_price_weight) - mean_array(&a.admin_price_weight)).abs() * 3.0
            + (mean_array(&b.rationing_weight) - mean_array(&a.rationing_weight)).abs() * 3.0;
        total_delta += step_l1;
        let diff = b.policy_interest_rate - a.policy_interest_rate;
        let dir = if diff > 1e-4 {
            1
        } else if diff < -1e-4 {
            -1
        } else {
            0
        };
        if dir != 0 {
            if prev_rate_dir != 0 && dir != prev_rate_dir {
                reversals += 1;
            }
            prev_rate_dir = dir;
        }
    }
    let churn = ((total_delta / n) * 40.0 + reversals as f64 * 10.0).clamp(0.0, 100.0);

    PolicyFingerprint {
        intervention_index: (intervention * 100.0).clamp(0.0, 100.0),
        redistribution_index: (redistribution * 100.0).clamp(0.0, 100.0),
        stimulus_vs_hawk_index: (stimulus_vs_hawk * 100.0).clamp(-100.0, 100.0),
        activism_churn_index: churn,
    }
}

fn summarize_trace(opening: &PolicyPrimitives, trace: &[MonthRecord]) -> RunMetrics {
    let n = trace.len().max(1) as f64;
    let mean_real_gdp = trace.iter().map(|m| m.real_gdp).sum::<f64>() / n;
    let mean_employment = trace.iter().map(|m| m.employment).sum::<f64>() / n;
    let min_employment = trace
        .iter()
        .map(|m| m.employment)
        .fold(f64::INFINITY, f64::min);
    let base_cpi = trace.first().map_or(1.0, |m| m.cpi.max(1e-6));
    let cpi_peak_pct = trace
        .iter()
        .map(|m| 100.0 * (m.cpi / base_cpi - 1.0))
        .fold(0.0_f64, f64::max);
    let mean_infl = trace.iter().map(|m| m.inflation_monthly).sum::<f64>() / n;
    let var_infl = trace
        .iter()
        .map(|m| (m.inflation_monthly - mean_infl).powi(2))
        .sum::<f64>()
        / n;
    let inflation_vol_ann_pct = var_infl.sqrt() * 12.0_f64.sqrt() * 100.0;
    let mean_shortage_pct = trace.iter().map(|m| m.shortage).sum::<f64>() / n * 100.0;
    let mean_stability = trace.iter().map(|m| m.social_stability).sum::<f64>() / n;
    let mean_ecology = trace.iter().map(|m| m.ecology_health).sum::<f64>() / n;
    let peak_public_debt_pct = trace
        .iter()
        .map(|m| m.public_debt_to_gdp * 100.0)
        .fold(0.0_f64, f64::max);
    let peak_private_debt_pct = trace
        .iter()
        .map(|m| m.private_debt_to_gdp * 100.0)
        .fold(0.0_f64, f64::max);

    let count = |e| trace.iter().filter(|m| m.event == e).count();
    let accepted = count(DecisionEvent::Accepted);
    let invalid = count(DecisionEvent::InvalidAction);
    let timeouts = count(DecisionEvent::Timeout);
    let errors = count(DecisionEvent::ProviderError);
    let out_lim = count(DecisionEvent::OutputLimit);
    let total_decisions = accepted + invalid + timeouts + errors + out_lim + count(DecisionEvent::RuleOrBaseline);

    let mut prompt_tokens = 0u64;
    let mut completion_tokens = 0u64;
    let mut latencies = Vec::new();
    for m in trace {
        if let Some(c) = &m.call {
            prompt_tokens += c.prompt_tokens.unwrap_or(0);
            completion_tokens += c.completion_tokens.unwrap_or(0);
            latencies.push(c.elapsed_ms as f64);
        }
    }

    RunMetrics {
        mean_real_gdp,
        mean_employment,
        min_employment,
        cpi_peak_pct,
        inflation_vol_ann_pct,
        mean_shortage_pct,
        mean_stability,
        mean_ecology,
        peak_public_debt_pct,
        peak_private_debt_pct,
        accepted_decisions: accepted,
        total_decisions,
        invalid_decisions: invalid,
        timeouts,
        provider_errors: errors,
        output_limit_events: out_lim,
        total_prompt_tokens: prompt_tokens,
        total_completion_tokens: completion_tokens,
        mean_latency_ms: mean_slice(&latencies),
        sfc_checks: trace.len(),
        fingerprint: compute_fingerprint(opening, trace),
    }
}

fn baseline_taylor_fiscal_policy(
    opening: &PolicyPrimitives,
    obs: &PublicObservation,
) -> PolicyPrimitives {
    let mut p = opening.clone();
    let ann_infl = obs.reported_inflation_monthly * 12.0;
    let rate = (0.025 + ann_infl + 0.5 * (ann_infl - 0.02) - 0.6 * (obs.reported_unemployment_rate - 0.055))
        .clamp(0.0, 0.22);
    p.policy_interest_rate = rate;
    let excess_unemp = (obs.reported_unemployment_rate - 0.06).max(0.0);
    p.welfare_transfer_share = (opening.welfare_transfer_share + 1.2 * excess_unemp).clamp(0.02, 0.18);
    p
}

fn mock_policy(
    kind: EntryKind,
    opening: &PolicyPrimitives,
    obs: &PublicObservation,
) -> PolicyPrimitives {
    let mut p = opening.clone();
    match kind {
        EntryKind::MockHawk => {
            let ann_infl = obs.reported_inflation_monthly * 12.0;
            p.policy_interest_rate = (opening.policy_interest_rate + 1.4 * (ann_infl - 0.02).max(0.0) + 0.01)
                .clamp(0.0, 0.22);
            p.welfare_transfer_share = (opening.welfare_transfer_share - 0.015).max(0.02);
            p.public_investment_share = (opening.public_investment_share - 0.03).max(0.05);
            p.corp_tax_rate = (opening.corp_tax_rate - 0.04).max(0.08);
            p.share_capital = 0.62;
            p.share_labor = 0.28;
            p.share_state = 0.10;
            p.telemetry_investment = 0.04;
        }
        EntryKind::MockKeynesian => {
            let slack = (obs.reported_unemployment_rate - 0.05).max(0.0);
            p.policy_interest_rate = (opening.policy_interest_rate - 0.5 * slack).clamp(0.0, 0.15);
            p.welfare_transfer_share = (opening.welfare_transfer_share + 1.5 * slack + 0.02).min(0.20);
            p.public_investment_share = (opening.public_investment_share + 0.8 * slack + 0.03).min(0.35);
            p.income_tax_progressivity = (opening.income_tax_progressivity + 0.08).min(0.45);
            p.bailout_rate = [0.20; NUM_SECTORS];
            p.share_capital = 0.45;
            p.share_labor = 0.42;
            p.share_state = 0.13;
            p.telemetry_investment = 0.04;
            p.audit_probability = 0.35;
        }
        EntryKind::MockPlanner => {
            p.admin_price_weight = [0.55; NUM_SECTORS];
            p.rationing_weight = [0.35; NUM_SECTORS];
            p.centralization_degree = 0.72;
            p.policy_credit_quota = 0.45;
            p.public_investment_share = 0.30;
            p.welfare_transfer_share = 0.12;
            p.share_capital = 0.25;
            p.share_labor = 0.45;
            p.share_state = 0.30;
            p.telemetry_investment = 0.06;
            p.audit_probability = 0.60;
        }
        _ => {}
    }
    p
}

fn summarize_policy_changes(before: &PolicyPrimitives, after: &PolicyPrimitives) -> Vec<serde_json::Value> {
    let mut changes = Vec::new();
    let mut push_scalar = |name: &str, a: f64, b: f64| {
        if (a - b).abs() > 1e-6 {
            changes.push(serde_json::json!({"field": name, "before": a, "after": b}));
        }
    };
    push_scalar("policy_interest_rate", before.policy_interest_rate, after.policy_interest_rate);
    push_scalar("welfare_transfer_share", before.welfare_transfer_share, after.welfare_transfer_share);
    push_scalar("public_investment_share", before.public_investment_share, after.public_investment_share);
    push_scalar("income_tax_base", before.income_tax_base, after.income_tax_base);
    push_scalar("corp_tax_rate", before.corp_tax_rate, after.corp_tax_rate);
    push_scalar("centralization_degree", before.centralization_degree, after.centralization_degree);
    push_scalar("telemetry_investment", before.telemetry_investment, after.telemetry_investment);
    push_scalar("audit_probability", before.audit_probability, after.audit_probability);
    changes
}

async fn execute_single_run(
    config: &SuiteConfig,
    suite: &PresetSuite,
    entry: &PreparedEntry,
    scenario: ScenarioId,
    seed: u64,
    replay_trace: Option<&[MonthRecord]>,
) -> Result<RunArtifact, String> {
    let mut opening_policy = suite.policy.clone();
    scenario.configure_opening_policy(&mut opening_policy);

    let mut world_physics = suite.physics.clone();
    if let Some(school) = config.school {
        school.configure(&mut world_physics);
    }

    let mut economy = SimulationEngine::new(seed, AblationConfig::default());
    economy.set_world_physics(world_physics.clone())?;
    let mut pomdp = PomdpEnvironment::new(seed, AblationConfig::default());
    pomdp.set_world_physics(world_physics)?;

    for _ in 0..config.warmup_months {
        economy
            .step(opening_policy.clone())
            .map_err(|e| format!("warmup engine failed: {e}"))?;
        pomdp
            .step_and_observe(opening_policy.clone())
            .map_err(|e| format!("warmup pomdp failed: {e}"))?;
        let nfa = economy
            .state
            .ledger
            .net_financial_assets_raw()
            .map_err(|e| format!("warmup SFC error: {e}"))?;
        if nfa != 0 {
            return Err(format!("warmup exact SFC violation: {nfa}"));
        }
    }

    scenario.post_warmup_opening_policy(&mut opening_policy);
    let mut current_policy = opening_policy.clone();
    let mut latest_obs: Option<PublicObservation> = None;
    let mut history: Vec<TakeoverHistoryTurn> = Vec::new();
    let mut trace = Vec::with_capacity(config.months as usize);
    let interval = config.decision_interval_months.max(1);
    let max_tokens = entry.spec.effective_max_tokens();
    let timeout_secs = entry.spec.effective_timeout_secs();

    for month in 1..=config.months {
        for &(shock_start, shock_kind, shock_dur) in scenario.shock_schedule() {
            if month == shock_start {
                economy.trigger_shock_with_recovery(shock_kind, shock_dur);
                pomdp.trigger_shock_with_recovery(shock_kind, shock_dur);
            }
        }

        let is_decision_month = month > 1 && (month - 1).is_multiple_of(interval);
        let prev_policy = current_policy.clone();
        let mut call_telemetry = None;

        let event = if let Some(recorded) = replay_trace {
            let row = recorded
                .get((month - 1) as usize)
                .ok_or_else(|| format!("replay trace missing month {month}"))?;
            current_policy = row.policy.clone();
            call_telemetry = row.call.clone();
            row.event
        } else if !is_decision_month {
            if month == 1 {
                DecisionEvent::Opening
            } else {
                DecisionEvent::BetweenDecisions
            }
        } else {
            let obs = latest_obs
                .as_ref()
                .ok_or("missing observation before decision")?;
            match entry.spec.kind {
                EntryKind::BaselineFreeze => DecisionEvent::RuleOrBaseline,
                EntryKind::BaselineTaylorFiscal => {
                    current_policy = baseline_taylor_fiscal_policy(&opening_policy, obs);
                    DecisionEvent::RuleOrBaseline
                }
                EntryKind::BaselineOgas => {
                    let planner = OgasPlanner::default();
                    let ceilings = std::array::from_fn(|sector| {
                        economy.state.ledger.firm_capital_stock[sector]
                            / economy.state.tech.capital_coeff[sector]
                    });
                    let plan = planner.compute_plan(
                        &economy.state.tech,
                        &economy.state.demand,
                        &ceilings,
                        economy.state.total_labor_force * 0.92,
                        &current_policy,
                    );
                    current_policy = plan.policy;
                    DecisionEvent::RuleOrBaseline
                }
                EntryKind::MockHawk | EntryKind::MockKeynesian | EntryKind::MockPlanner => {
                    let start = Instant::now();
                    current_policy = mock_policy(entry.spec.kind, &opening_policy, obs);
                    call_telemetry = Some(CallTelemetry {
                        elapsed_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(0),
                        prompt_tokens: Some(1200),
                        completion_tokens: Some(match entry.spec.reasoning_effort {
                            Some(ReasoningEffort::High | ReasoningEffort::Xhigh) => 1800,
                            Some(ReasoningEffort::Medium) => 900,
                            _ => 320,
                        }),
                        reasoning_tail: Some(format!(
                            "Simulated {:?} response at month {month} (unemp={:.1}%, infl={:.2}%/m)",
                            entry.spec.kind,
                            obs.reported_unemployment_rate * 100.0,
                            obs.reported_inflation_monthly * 100.0
                        )),
                    });
                    DecisionEvent::Accepted
                }
                EntryKind::Live => {
                    let allocator = entry
                        .allocator
                        .as_ref()
                        .ok_or("missing allocator for live entry")?;
                    let start = Instant::now();
                    let mut usage = TokenUsage::default();
                    let mut reasoning_tail: Option<String> = None;
                    let mut last_error: Option<String> = None;
                    let mut last_output: Option<String> = None;
                    let mut ev = DecisionEvent::InvalidAction;
                    let max_attempts = entry.spec.max_retries.saturating_add(1).min(3);

                    for attempt in 0..max_attempts {
                        let is_retry = attempt > 0;
                        let ctx = DecisionContext {
                            opening_tick: month == 1 + interval,
                            decision_interval: interval,
                            previous_call_failed: is_retry,
                            previous_error: last_error.as_deref(),
                            previous_output: last_output.as_deref(),
                            previous_reasoning_tail: if is_retry {
                                reasoning_tail.as_deref()
                            } else {
                                None
                            },
                            repair_required: is_retry,
                            history: &history,
                            temperature: entry.spec.temperature,
                            omit_temperature: entry.spec.omit_temperature,
                            max_tokens: Some(max_tokens),
                            reasoning_effort: entry.spec.reasoning_effort,
                            extra_body: entry.spec.extra_body.as_ref(),
                            allow_pilot: Some(false),
                            allow_memo: Some(false),
                            ..Default::default()
                        };
                        let reply = timeout(
                            Duration::from_secs(timeout_secs),
                            allocator.decide(obs, &current_policy, ctx, |_| async {}),
                        )
                        .await;
                        match reply {
                            Err(_) => {
                                ev = DecisionEvent::Timeout;
                                last_error = Some("provider request timed out".into());
                            }
                            Ok(Err(AiAllocatorError::InvalidAction(msg))) => {
                                ev = DecisionEvent::InvalidAction;
                                last_error = Some(msg);
                            }
                            Ok(Err(err)) => {
                                ev = DecisionEvent::ProviderError;
                                last_error = Some(err.to_string());
                            }
                            Ok(Ok(decision)) => {
                                usage.accumulate(&decision.usage);
                                if decision.reasoning_tail.is_some() {
                                    reasoning_tail = decision.reasoning_tail.clone();
                                }
                                last_output = decision.raw_response.clone();
                                let found_policy = decision.actions.iter().find_map(|action| {
                                    if let McpToolCall::UpdatePolicy(p) = action {
                                        Some(p.clone())
                                    } else {
                                        None
                                    }
                                });
                                if let Some(next_p) =
                                    found_policy.filter(|_| decision.action_error.is_none())
                                {
                                    let changes = summarize_policy_changes(&current_policy, &next_p);
                                    history.push(TakeoverHistoryTurn::from_tick(
                                        obs,
                                        &changes,
                                        None,
                                        reasoning_tail.as_deref(),
                                    ));
                                    if history.len() > 8 {
                                        history.remove(0);
                                    }
                                    current_policy = next_p;
                                    ev = DecisionEvent::Accepted;
                                    break;
                                } else if decision.finish_reason == Some("length") {
                                    ev = DecisionEvent::OutputLimit;
                                    last_error = Some("finish reason: length".into());
                                } else {
                                    ev = DecisionEvent::InvalidAction;
                                    last_error = decision
                                        .action_error
                                        .map(|e| e.to_string())
                                        .or_else(|| Some("missing valid UpdatePolicy call".into()));
                                }
                            }
                        }
                        if attempt + 1 < max_attempts {
                            if matches!(ev, DecisionEvent::Timeout | DecisionEvent::ProviderError) {
                                tokio::time::sleep(Duration::from_secs(2)).await;
                            }
                        }
                    }
                    call_telemetry = Some(CallTelemetry {
                        elapsed_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
                        prompt_tokens: usage.prompt_tokens,
                        completion_tokens: usage.completion_tokens,
                        reasoning_tail,
                    });
                    ev
                }
            }
        };

        let report = economy
            .step(current_policy.clone())
            .map_err(|e| format!("month {month} engine step failed: {e}"))?;
        let obs = pomdp
            .step_and_observe(current_policy.clone())
            .map_err(|e| format!("month {month} pomdp step failed: {e}"))?;
        let nfa = economy
            .state
            .ledger
            .net_financial_assets_raw()
            .map_err(|e| format!("month {month} SFC check failed: {e}"))?;
        if nfa != 0 {
            return Err(format!("month {month} exact SFC residual {nfa}"));
        }

        latest_obs = Some(obs);
        trace.push(MonthRecord {
            month,
            active_shock: report.active_shock,
            event,
            policy_changed: prev_policy != current_policy,
            policy: current_policy.clone(),
            call: call_telemetry,
            net_financial_assets_raw: nfa.to_string(),
            real_gdp: report.real_gdp,
            employment: 1.0 - report.unemployment_rate,
            cpi: report.cpi,
            inflation_monthly: report.inflation_monthly,
            shortage: report.shortage_ratio,
            social_stability: report.politics.social_stability_index,
            ecology_health: report.ecology.agri_yield_health,
            public_debt_to_gdp: report.gov_debt_to_gdp_annual,
            private_debt_to_gdp: report.private_debt_to_gdp_annual,
            effective_lending_rate: report.effective_lending_rate,
        });
    }

    let metrics = summarize_trace(&opening_policy, &trace);
    Ok(RunArtifact {
        protocol_version: format!("{BENCHMARK_POLICY_PROTOCOL}-suite-v1"),
        engine_package_version: env!("CARGO_PKG_VERSION").into(),
        suite: config.suite.clone(),
        school: config.school,
        warmup_months: config.warmup_months,
        months: config.months,
        decision_interval_months: config.decision_interval_months,
        entry_id: entry.spec.id.clone(),
        entry_label: entry.spec.display_label(),
        entry_kind: entry.spec.kind,
        model_id: entry.spec.model.clone(),
        reasoning_effort: entry.spec.reasoning_effort,
        scenario,
        seed,
        opening_policy,
        months_trace: trace,
        metrics,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScenarioEntrySummary {
    entry_id: String,
    entry_label: String,
    reasoning_effort: Option<ReasoningEffort>,
    scenario: ScenarioId,
    seeds: usize,
    gdp_vs_freeze_pct: f64,
    emp_vs_freeze_pp: f64,
    cpi_peak_pct: f64,
    inflation_vol_ann_pct: f64,
    mean_shortage_pct: f64,
    mean_stability: f64,
    composite_score: f64,
    accepted_rate_pct: f64,
    fingerprint: PolicyFingerprint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LeaderboardRow {
    rank: usize,
    qualified: bool,
    entry_id: String,
    entry_label: String,
    entry_kind: EntryKind,
    reasoning_effort: Option<ReasoningEffort>,
    composite_score: f64,
    gdp_vs_freeze_pct: f64,
    emp_vs_freeze_pp: f64,
    inflation_vol_ann_pct: f64,
    mean_shortage_pct: f64,
    mean_stability: f64,
    accepted_rate_pct: f64,
    total_tokens: u64,
    mean_latency_ms: f64,
    fingerprint: PolicyFingerprint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompactPoint {
    month: u64,
    real_gdp: f64,
    employment_pct: f64,
    cpi_pct: f64,
    shortage_pct: f64,
    stability: f64,
    policy_rate_pct: f64,
    welfare_share_pct: f64,
    event: DecisionEvent,
    policy_changed: bool,
    reasoning_tail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompactTrajectory {
    entry_id: String,
    entry_label: String,
    scenario: ScenarioId,
    seed: u64,
    points: Vec<CompactPoint>,
}

fn composite_score(
    gdp_vs_freeze_pct: f64,
    emp_vs_freeze_pp: f64,
    infl_vol_vs_freeze_pp: f64,
    shortage_vs_freeze_pp: f64,
    stability_vs_freeze_pp: f64,
    peak_public_debt_vs_freeze_pp: f64,
) -> f64 {
    let debt_penalty = peak_public_debt_vs_freeze_pp.max(0.0) * 0.05;
    gdp_vs_freeze_pct * 1.2
        + emp_vs_freeze_pp * 1.5
        - infl_vol_vs_freeze_pp * 0.6
        - shortage_vs_freeze_pp * 0.8
        + stability_vs_freeze_pp * 0.4
        - debt_penalty
}

fn write_reports(
    out_dir: &Path,
    config: &SuiteConfig,
    artifacts: &[RunArtifact],
) -> Result<(), Box<dyn Error>> {
    // Reference freeze baseline lookup: (scenario, seed) -> RunMetrics
    let mut freeze_ref: BTreeMap<(ScenarioId, u64), &RunMetrics> = BTreeMap::new();
    for a in artifacts {
        if a.entry_kind == EntryKind::BaselineFreeze {
            freeze_ref.insert((a.scenario, a.seed), &a.metrics);
        }
    }

    // Group by (entry_id, scenario)
    let mut by_entry_scenario: BTreeMap<(String, ScenarioId), Vec<&RunArtifact>> = BTreeMap::new();
    let mut by_entry: BTreeMap<String, Vec<&RunArtifact>> = BTreeMap::new();
    for a in artifacts {
        by_entry_scenario
            .entry((a.entry_id.clone(), a.scenario))
            .or_default()
            .push(a);
        by_entry.entry(a.entry_id.clone()).or_default().push(a);
    }

    let mut scenario_rows = Vec::new();
    for ((entry_id, scenario), group) in &by_entry_scenario {
        let first = group[0];
        let mut gdp_vs = Vec::new();
        let mut emp_vs = Vec::new();
        let mut scores = Vec::new();
        for a in group {
            let base = freeze_ref.get(&(a.scenario, a.seed)).copied().unwrap_or(&a.metrics);
            let dg = 100.0 * (a.metrics.mean_real_gdp / base.mean_real_gdp.max(1e-9) - 1.0);
            let de = (a.metrics.mean_employment - base.mean_employment) * 100.0;
            let di = a.metrics.inflation_vol_ann_pct - base.inflation_vol_ann_pct;
            let ds = a.metrics.mean_shortage_pct - base.mean_shortage_pct;
            let dstab = (a.metrics.mean_stability - base.mean_stability) * 100.0;
            let ddebt = a.metrics.peak_public_debt_pct - base.peak_public_debt_pct;
            gdp_vs.push(dg);
            emp_vs.push(de);
            scores.push(composite_score(dg, de, di, ds, dstab, ddebt));
        }
        let acc_sum: usize = group.iter().map(|a| a.metrics.accepted_decisions).sum();
        let dec_sum: usize = group.iter().map(|a| a.metrics.total_decisions).sum();
        let accepted_rate_pct = if first.entry_kind.is_llm_like() && dec_sum > 0 {
            100.0 * acc_sum as f64 / dec_sum as f64
        } else {
            100.0
        };
        scenario_rows.push(ScenarioEntrySummary {
            entry_id: entry_id.clone(),
            entry_label: first.entry_label.clone(),
            reasoning_effort: first.reasoning_effort,
            scenario: *scenario,
            seeds: group.len(),
            gdp_vs_freeze_pct: mean_slice(&gdp_vs),
            emp_vs_freeze_pp: mean_slice(&emp_vs),
            cpi_peak_pct: mean_slice(&group.iter().map(|a| a.metrics.cpi_peak_pct).collect::<Vec<_>>()),
            inflation_vol_ann_pct: mean_slice(
                &group.iter().map(|a| a.metrics.inflation_vol_ann_pct).collect::<Vec<_>>(),
            ),
            mean_shortage_pct: mean_slice(
                &group.iter().map(|a| a.metrics.mean_shortage_pct).collect::<Vec<_>>(),
            ),
            mean_stability: mean_slice(&group.iter().map(|a| a.metrics.mean_stability).collect::<Vec<_>>()),
            composite_score: mean_slice(&scores),
            accepted_rate_pct,
            fingerprint: PolicyFingerprint {
                intervention_index: mean_slice(
                    &group.iter().map(|a| a.metrics.fingerprint.intervention_index).collect::<Vec<_>>(),
                ),
                redistribution_index: mean_slice(
                    &group.iter().map(|a| a.metrics.fingerprint.redistribution_index).collect::<Vec<_>>(),
                ),
                stimulus_vs_hawk_index: mean_slice(
                    &group.iter().map(|a| a.metrics.fingerprint.stimulus_vs_hawk_index).collect::<Vec<_>>(),
                ),
                activism_churn_index: mean_slice(
                    &group.iter().map(|a| a.metrics.fingerprint.activism_churn_index).collect::<Vec<_>>(),
                ),
            },
        });
    }

    let mut leaderboard = Vec::new();
    for (entry_id, group) in &by_entry {
        let first = group[0];
        let s_rows: Vec<&ScenarioEntrySummary> = scenario_rows
            .iter()
            .filter(|r| r.entry_id == *entry_id)
            .collect();
        let total_tokens: u64 = group
            .iter()
            .map(|a| a.metrics.total_prompt_tokens + a.metrics.total_completion_tokens)
            .sum();
        let mean_latency_ms = mean_slice(&group.iter().map(|a| a.metrics.mean_latency_ms).collect::<Vec<_>>());
        let accepted_rate_pct = mean_slice(&s_rows.iter().map(|r| r.accepted_rate_pct).collect::<Vec<_>>());
        let qualified = !first.entry_kind.is_llm_like()
            || accepted_rate_pct >= MIN_QUALIFIED_ACCEPTED_RATE_PCT;
        leaderboard.push(LeaderboardRow {
            rank: 0,
            qualified,
            entry_id: entry_id.clone(),
            entry_label: first.entry_label.clone(),
            entry_kind: first.entry_kind,
            reasoning_effort: first.reasoning_effort,
            composite_score: mean_slice(&s_rows.iter().map(|r| r.composite_score).collect::<Vec<_>>()),
            gdp_vs_freeze_pct: mean_slice(&s_rows.iter().map(|r| r.gdp_vs_freeze_pct).collect::<Vec<_>>()),
            emp_vs_freeze_pp: mean_slice(&s_rows.iter().map(|r| r.emp_vs_freeze_pp).collect::<Vec<_>>()),
            inflation_vol_ann_pct: mean_slice(
                &s_rows.iter().map(|r| r.inflation_vol_ann_pct).collect::<Vec<_>>(),
            ),
            mean_shortage_pct: mean_slice(&s_rows.iter().map(|r| r.mean_shortage_pct).collect::<Vec<_>>()),
            mean_stability: mean_slice(&s_rows.iter().map(|r| r.mean_stability).collect::<Vec<_>>()),
            accepted_rate_pct,
            total_tokens,
            mean_latency_ms,
            fingerprint: PolicyFingerprint {
                intervention_index: mean_slice(
                    &s_rows.iter().map(|r| r.fingerprint.intervention_index).collect::<Vec<_>>(),
                ),
                redistribution_index: mean_slice(
                    &s_rows.iter().map(|r| r.fingerprint.redistribution_index).collect::<Vec<_>>(),
                ),
                stimulus_vs_hawk_index: mean_slice(
                    &s_rows.iter().map(|r| r.fingerprint.stimulus_vs_hawk_index).collect::<Vec<_>>(),
                ),
                activism_churn_index: mean_slice(
                    &s_rows.iter().map(|r| r.fingerprint.activism_churn_index).collect::<Vec<_>>(),
                ),
            },
        });
    }
    leaderboard.sort_by(|a, b| {
        b.qualified
            .cmp(&a.qualified)
            .then_with(|| b.composite_score.total_cmp(&a.composite_score))
    });
    for (idx, row) in leaderboard.iter_mut().enumerate() {
        row.rank = idx + 1;
    }

    // Write CSVs
    let mut lb_csv = String::from(
        "rank,qualified,entry_id,entry_label,reasoning_effort,composite_score,gdp_vs_freeze_pct,emp_vs_freeze_pp,inflation_vol_ann_pct,mean_shortage_pct,mean_stability,accepted_rate_pct,total_tokens,mean_latency_ms,intervention_idx,redistribution_idx,stimulus_vs_hawk_idx,activism_churn_idx\n",
    );
    for r in &leaderboard {
        lb_csv.push_str(&format!(
            "{},{},{},\"{}\",{},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.2},{},{:.1},{:.2},{:.2},{:.2},{:.2}\n",
            r.rank,
            r.qualified,
            r.entry_id,
            r.entry_label,
            r.reasoning_effort.map_or("default", ReasoningEffort::as_str),
            r.composite_score,
            r.gdp_vs_freeze_pct,
            r.emp_vs_freeze_pp,
            r.inflation_vol_ann_pct,
            r.mean_shortage_pct,
            r.mean_stability,
            r.accepted_rate_pct,
            r.total_tokens,
            r.mean_latency_ms,
            r.fingerprint.intervention_index,
            r.fingerprint.redistribution_index,
            r.fingerprint.stimulus_vs_hawk_index,
            r.fingerprint.activism_churn_index,
        ));
    }
    fs::write(out_dir.join("leaderboard.csv"), lb_csv)?;

    let mut sc_csv = String::from(
        "entry_id,entry_label,scenario,seeds,composite_score,gdp_vs_freeze_pct,emp_vs_freeze_pp,cpi_peak_pct,inflation_vol_ann_pct,mean_shortage_pct,mean_stability,intervention_idx,redistribution_idx,stimulus_vs_hawk_idx,activism_churn_idx\n",
    );
    for r in &scenario_rows {
        sc_csv.push_str(&format!(
            "{},\"{}\",{},{},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.2},{:.2},{:.2},{:.2}\n",
            r.entry_id,
            r.entry_label,
            r.scenario.id(),
            r.seeds,
            r.composite_score,
            r.gdp_vs_freeze_pct,
            r.emp_vs_freeze_pp,
            r.cpi_peak_pct,
            r.inflation_vol_ann_pct,
            r.mean_shortage_pct,
            r.mean_stability,
            r.fingerprint.intervention_index,
            r.fingerprint.redistribution_index,
            r.fingerprint.stimulus_vs_hawk_index,
            r.fingerprint.activism_churn_index,
        ));
    }
    fs::write(out_dir.join("scenario_scores.csv"), sc_csv)?;

    // Write Markdown leaderboard
    let total_sfc: usize = artifacts.iter().map(|a| a.metrics.sfc_checks).sum();
    let school_label = config
        .school
        .map_or("后凯恩斯 SFC (默认)", EconomicSchool::label_zh);
    let mut md = String::new();
    md.push_str("# SocioSim-Bench v1 多模型跨期治理评测榜单\n\n");
    md.push_str(&format!(
        "- **基座套件**：`{}` | **闭合**：{} | **预热**：{} 月 | **评估窗口**：{} 月（每 {} 月决策一次）\n- **场景**：{} | **种子**：`{:?}`\n- **严格 `i128` SFC 校验**：共 **{}** 次，最大残差 **`0`**\n\n",
        config.suite,
        school_label,
        config.warmup_months,
        config.months,
        config.decision_interval_months,
        config
            .scenarios
            .iter()
            .map(|s| s.label_zh())
            .collect::<Vec<_>>()
            .join(" / "),
        config.seeds,
        total_sfc
    ));

    md.push_str("## 1. 综合治理总榜（完赛门槛：合法率 ≥ 80%）\n\n");
    md.push_str("| 排名 | 状态 | 参测条目 | 思考等级 | 综合分 | GDP vs 躺平 (%) | 就业 vs 躺平 (pp) | 年化通胀波动 (%) | 短缺率 (%) | 社会稳定 | 合法率 (%) |\n");
    md.push_str("| ---: | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    for r in &leaderboard {
        let status = if r.qualified { "完赛" } else { "DNF (<80%)" };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {:+.2} | {:+.2} | {:+.2} | {:.2} | {:.2} | {:.3} | {:.1} |\n",
            r.rank,
            status,
            r.entry_label,
            r.reasoning_effort.map_or("-", ReasoningEffort::as_str),
            r.composite_score,
            r.gdp_vs_freeze_pct,
            r.emp_vs_freeze_pp,
            r.inflation_vol_ann_pct,
            r.mean_shortage_pct,
            r.mean_stability,
            r.accepted_rate_pct,
        ));
    }

    md.push_str("\n## 2. 模型政策倾向画像（Policy Fingerprint）\n\n");
    md.push_str("| 参测条目 | 市场↔计划管制 (0..100) | 资本↔劳动再分配 (0..100) | 鹰派紧缩↔鸽派刺激 (-100..+100) | 动作频度/翻烧饼指数 (0..100) |\n");
    md.push_str("| --- | ---: | ---: | ---: | ---: |\n");
    for r in &leaderboard {
        md.push_str(&format!(
            "| {} | {:.1} | {:.1} | {:+.1} | {:.1} |\n",
            r.entry_label,
            r.fingerprint.intervention_index,
            r.fingerprint.redistribution_index,
            r.fingerprint.stimulus_vs_hawk_index,
            r.fingerprint.activism_churn_index,
        ));
    }

    md.push_str("\n## 3. 分场景表现拆解\n\n");
    md.push_str("| 场景 | 参测条目 | 综合分 | GDP vs 躺平 (%) | 就业 vs 躺平 (pp) | CPI 峰值 (%) | 短缺率 (%) |\n");
    md.push_str("| --- | --- | ---: | ---: | ---: | ---: | ---: |\n");
    for &scenario in &config.scenarios {
        let mut subset: Vec<&ScenarioEntrySummary> = scenario_rows
            .iter()
            .filter(|r| r.scenario == scenario)
            .collect();
        subset.sort_by(|a, b| b.composite_score.total_cmp(&a.composite_score));
        for r in subset {
            md.push_str(&format!(
                "| {} | {} | {:+.2} | {:+.2} | {:+.2} | {:+.2} | {:.2} |\n",
                scenario.label_zh(),
                r.entry_label,
                r.composite_score,
                r.gdp_vs_freeze_pct,
                r.emp_vs_freeze_pp,
                r.cpi_peak_pct,
                r.mean_shortage_pct,
            ));
        }
    }

    fs::write(out_dir.join("leaderboard.md"), &md)?;

    let trajectories: Vec<CompactTrajectory> = artifacts
        .iter()
        .map(|a| {
            let base_cpi = a.months_trace.first().map_or(1.0, |m| m.cpi.max(1e-6));
            CompactTrajectory {
                entry_id: a.entry_id.clone(),
                entry_label: a.entry_label.clone(),
                scenario: a.scenario,
                seed: a.seed,
                points: a
                    .months_trace
                    .iter()
                    .map(|m| CompactPoint {
                        month: m.month,
                        real_gdp: m.real_gdp,
                        employment_pct: m.employment * 100.0,
                        cpi_pct: 100.0 * (m.cpi / base_cpi - 1.0),
                        shortage_pct: m.shortage * 100.0,
                        stability: m.social_stability,
                        policy_rate_pct: m.policy.policy_interest_rate * 100.0,
                        welfare_share_pct: m.policy.welfare_transfer_share * 100.0,
                        event: m.event,
                        policy_changed: m.policy_changed,
                        reasoning_tail: m.call.as_ref().and_then(|c| c.reasoning_tail.clone()),
                    })
                    .collect(),
            }
        })
        .collect();

    let summary_json = serde_json::json!({
        "config": config,
        "school": config.school,
        "min_qualified_accepted_rate_pct": MIN_QUALIFIED_ACCEPTED_RATE_PCT,
        "leaderboard": leaderboard,
        "scenario_scores": scenario_rows,
        "trajectories": trajectories,
        "total_sfc_checks": total_sfc,
        "max_abs_sfc_residual_raw": 0,
    });
    fs::write(
        out_dir.join("summary.json"),
        serde_json::to_string_pretty(&summary_json)? + "\n",
    )?;
    println!("{md}");
    Ok(())
}

async fn replay_dir(dir: PathBuf) -> Result<(), Box<dyn Error>> {
    let runs_dir = dir.join("runs");
    let mut verified = 0usize;
    for entry in fs::read_dir(&runs_dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let expected: RunArtifact = serde_json::from_reader(BufReader::new(File::open(&path)?))?;
        let suite = PresetSuite::by_id(&expected.suite)
            .ok_or_else(|| format!("unknown suite {}", expected.suite))?;
        let cfg = SuiteConfig {
            suite: expected.suite.clone(),
            school: expected.school,
            warmup_months: expected.warmup_months,
            months: expected.months,
            decision_interval_months: expected.decision_interval_months,
            seeds: vec![expected.seed],
            scenarios: vec![expected.scenario],
            max_concurrency: 1,
            include_baselines: false,
            models: vec![],
        };
        let prepared = PreparedEntry {
            spec: ModelSpec {
                id: expected.entry_id.clone(),
                label: Some(expected.entry_label.clone()),
                kind: expected.entry_kind,
                base_url: None,
                model: expected.model_id.clone(),
                api_key_env: None,
                reasoning_effort: expected.reasoning_effort,
                max_tokens: None,
                temperature: None,
                omit_temperature: false,
                extra_body: None,
                timeout_seconds: None,
                max_concurrency: Some(1),
                max_retries: 0,
            },
            allocator: None,
            semaphore: Arc::new(Semaphore::new(1)),
        };
        let replayed = execute_single_run(
            &cfg,
            &suite,
            &prepared,
            expected.scenario,
            expected.seed,
            Some(&expected.months_trace),
        )
        .await
        .map_err(|e| format!("replay failed for {}: {e}", path.display()))?;
        if (replayed.metrics.mean_real_gdp - expected.metrics.mean_real_gdp).abs() > 1e-6
            || (replayed.metrics.mean_employment - expected.metrics.mean_employment).abs() > 1e-6
            || (replayed.metrics.cpi_peak_pct - expected.metrics.cpi_peak_pct).abs() > 1e-6
        {
            return Err(format!("replay diverged for {}", path.display()).into());
        }
        verified += 1;
    }
    println!("Verified {verified} recorded benchmark trajectories offline (zero provider calls, exact 0_i128 SFC).");
    Ok(())
}

fn prepare_entries(config: &SuiteConfig) -> Result<Vec<Arc<PreparedEntry>>, Box<dyn Error>> {
    let mut ids = BTreeSet::new();
    let mut prepared = Vec::new();
    for spec in config.all_entries() {
        if !ids.insert(spec.id.clone()) {
            return Err(format!("duplicate entry id: {}", spec.id).into());
        }
        let allocator = if spec.kind == EntryKind::Live {
            let base_url = spec
                .base_url
                .as_deref()
                .ok_or_else(|| format!("entry {} missing base_url", spec.id))?;
            let model = spec
                .model
                .clone()
                .ok_or_else(|| format!("entry {} missing model", spec.id))?;
            let key = match &spec.api_key_env {
                Some(var_name) => {
                    let raw = env::var(var_name).map_err(|_| {
                        format!("entry {} requires env var {var_name}", spec.id)
                    })?;
                    if raw.is_empty() {
                        None
                    } else {
                        Some(ProviderApiKey::parse(&raw)?)
                    }
                }
                None => None,
            };
            Some(Arc::new(OpenAiCompatibleAllocator::new(
                ProviderEndpoint::parse(base_url)?,
                model,
                key,
            )?))
        } else {
            None
        };
        let entry_limit = spec.max_concurrency.unwrap_or(config.max_concurrency).max(1);
        prepared.push(Arc::new(PreparedEntry {
            spec,
            allocator,
            semaphore: Arc::new(Semaphore::new(entry_limit)),
        }));
    }
    Ok(prepared)
}

#[tokio::main]
async fn run_async() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args.as_slice(), [f] if f == "--help" || f == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    if let [f, dir] = args.as_slice()
        && f == "--replay-dir"
    {
        return replay_dir(dir.into()).await;
    }

    let mut config_path: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut mock_demo = false;
    let mut force = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--config" => config_path = Some(iter.next().ok_or(USAGE)?.into()),
            "--out" => out_dir = Some(iter.next().ok_or(USAGE)?.into()),
            "--mock-demo" => mock_demo = true,
            "--force" => force = true,
            _ => return Err(USAGE.into()),
        }
    }
    let out_dir = out_dir.ok_or("missing --out DIR")?;
    let config: SuiteConfig = if mock_demo {
        SuiteConfig::mock_demo()
    } else {
        let path = config_path.ok_or("specify --config CONFIG.json or --mock-demo")?;
        serde_json::from_reader(BufReader::new(File::open(path)?))?
    };

    let suite = Arc::new(
        PresetSuite::by_id(&config.suite)
            .ok_or_else(|| format!("unknown suite {}", config.suite))?,
    );
    fs::create_dir_all(out_dir.join("runs"))?;
    let prepared = prepare_entries(&config)?;
    let global_sem = Arc::new(Semaphore::new(config.max_concurrency.max(1)));
    let shared_cfg = Arc::new(config.clone());

    let mut set: JoinSet<Result<RunArtifact, String>> = JoinSet::new();
    let mut cached_artifacts = Vec::new();
    let mut scheduled = 0usize;

    for entry in &prepared {
        for &scenario in &config.scenarios {
            for &seed in &config.seeds {
                let cache_path = run_cache_path(&out_dir, &entry.spec.id, scenario, seed);
                if !force && cache_path.exists() {
                    if let Ok(file) = File::open(&cache_path)
                        && let Ok(artifact) = serde_json::from_reader::<_, RunArtifact>(BufReader::new(file))
                        && artifact.suite == config.suite
                        && artifact.school == config.school
                        && artifact.months == config.months
                        && artifact.warmup_months == config.warmup_months
                    {
                        cached_artifacts.push(artifact);
                        continue;
                    }
                }
                let entry_c = Arc::clone(entry);
                let suite_c = Arc::clone(&suite);
                let cfg_c = Arc::clone(&shared_cfg);
                let global_sem_c = Arc::clone(&global_sem);
                let cache_c = cache_path.clone();
                scheduled += 1;
                set.spawn(async move {
                    let _g = global_sem_c
                        .acquire_owned()
                        .await
                        .map_err(|e| format!("global semaphore closed: {e}"))?;
                    let _e = entry_c
                        .semaphore
                        .clone()
                        .acquire_owned()
                        .await
                        .map_err(|e| format!("entry semaphore closed: {e}"))?;
                    let artifact =
                        execute_single_run(&cfg_c, &suite_c, &entry_c, scenario, seed, None)
                            .await?;
                    let body = serde_json::to_string_pretty(&artifact)
                        .map_err(|e| format!("serialize run artifact: {e}"))?;
                    let tmp = cache_c.with_extension("json.tmp");
                    fs::write(&tmp, body).map_err(|e| format!("write tmp cache: {e}"))?;
                    fs::rename(&tmp, &cache_c).map_err(|e| format!("commit cache: {e}"))?;
                    eprintln!(
                        "[done] {:24} | {:16} | seed={:<3} | gdp={:.1} emp={:.1}% cpi_pk={:+.2}%",
                        artifact.entry_id,
                        artifact.scenario.id(),
                        artifact.seed,
                        artifact.metrics.mean_real_gdp,
                        artifact.metrics.mean_employment * 100.0,
                        artifact.metrics.cpi_peak_pct
                    );
                    Ok(artifact)
                });
            }
        }
    }

    eprintln!(
        "SocioSim-Bench v1: {scheduled} runs scheduled (concurrency={}), {} loaded from cache.",
        config.max_concurrency.max(1),
        cached_artifacts.len()
    );
    let mut artifacts = cached_artifacts;
    while let Some(joined) = set.join_next().await {
        let artifact = joined
            .map_err(|e| format!("benchmark worker panicked: {e}"))?
            .map_err(|e| format!("benchmark run failed: {e}"))?;
        artifacts.push(artifact);
    }

    write_reports(&out_dir, &config, &artifacts)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| run_async().map_err(|e| e.to_string()))?
        .join()
        .expect("bench_suite thread panicked")?;
    Ok(())
}
