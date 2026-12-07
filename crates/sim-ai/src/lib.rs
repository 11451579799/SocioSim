#[cfg(feature = "genai")]
use genai::{
    Client,
    chat::{ChatMessage, ChatRequest},
};
use serde::{Deserialize, Serialize};
use sim_core::{
    AblationConfig, ExogenousShock, NUM_SECTORS, OgasPlanResult, OgasPlanner, PolicyPrimitives,
    SimulationEngine, TickReport,
};
use sim_data::DataLakeStore;
#[cfg(feature = "genai")]
use sim_pomdp::{McpToolCall, PomdpEnvironment, PublicObservation, validate_and_parse_tool_call};
use thiserror::Error;

mod openai_compatible;
pub use openai_compatible::{
    BENCHMARK_POLICY_PROTOCOL, BENCHMARK_RESPONSE_BYTE_LIMIT, BenchmarkDecisionOptions,
    DecisionContext, NarrativeReply, OpenAiCompatibleAllocator, POLICY_OUTPUT_TOKEN_LIMIT,
    ProviderApiKey, ProviderDecision, ProviderEndpoint, ReasoningEffort,
    TAKEOVER_OUTPUT_TOKEN_LIMIT, TAKEOVER_RETRY_OUTPUT_TOKEN_LIMIT, TakeoverHistoryTurn,
    TokenUsage, fetch_provider_models, validate_provider_model,
};

#[derive(Debug, Error)]
pub enum AiAllocatorError {
    #[error("genai client error: {0}")]
    GenAi(String),
    #[error("LLM emitted invalid JSON or schema violation: {0}")]
    InvalidAction(String),
}

const ALLOCATOR_SYSTEM_PROMPT: &str = r#"你是社会经济模拟系统的资源分配者。你只能看到含噪宏观报表、物理遥测(用电/货运)与非结构化舆情弱信号。
请综合交叉印证，仅输出符合 McpToolCall Schema 的合法 JSON 对象。"#;

fn json_content(text: &str) -> &str {
    let text = text.trim();
    if let Some(stripped) = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|body| body.strip_suffix("```"))
    {
        return stripped.trim();
    }
    for fence in ["```json", "```"] {
        if let Some(start) = text.find(fence) {
            let after_fence = &text[start + fence.len()..];
            let body_start = if fence == "```" {
                after_fence.find('\n').map_or(0, |nl| nl + 1)
            } else {
                0
            };
            let rest = &after_fence[body_start..];
            if let Some(end) = rest.find("```") {
                return rest[..end].trim();
            }
        }
    }
    if !text.starts_with('{')
        && let (Some(start), Some(end)) = (text.find('{'), text.rfind('}'))
        && start < end
    {
        return text[start..=end].trim();
    }
    text
}

/// Unified async LLM Allocator powered by `genai 0.7.5` (supports Gemini, GPT, DeepSeek seamlessly).
/// Strictly runs on Tokio async tasks without blocking caller threads.
#[cfg(feature = "genai")]
pub struct GenAiAllocator {
    client: Client,
    pub model_id: String,
}

#[cfg(feature = "genai")]
impl GenAiAllocator {
    /// Examples: `"gemini-2.5-pro"`, `"gpt-4o"`, `"deepseek-reasoner"`.
    pub fn new(model_id: impl Into<String>) -> Result<Self, AiAllocatorError> {
        let client = Client::new().map_err(|e| AiAllocatorError::GenAi(e.to_string()))?;
        Ok(Self {
            client,
            model_id: model_id.into(),
        })
    }

    pub async fn decide(
        &self,
        obs: &PublicObservation,
        current_policy: &PolicyPrimitives,
    ) -> Result<McpToolCall, AiAllocatorError> {
        let user_msg = format!(
            "Observation:\n{}\n\nCurrentPolicy:\n{}\n\nReturn strictly JSON matching McpToolCall:",
            serde_json::to_string_pretty(obs).unwrap_or_default(),
            serde_json::to_string(current_policy).unwrap_or_default()
        );

        let req = ChatRequest::new(vec![
            ChatMessage::system(ALLOCATOR_SYSTEM_PROMPT),
            ChatMessage::user(user_msg),
        ]);

        let resp = self
            .client
            .exec_chat(&self.model_id, req, None)
            .await
            .map_err(|e| AiAllocatorError::GenAi(e.to_string()))?;

        let raw_text = resp
            .first_text()
            .ok_or_else(|| AiAllocatorError::InvalidAction("Empty LLM response".into()))?;

        let val: serde_json::Value = serde_json::from_str(json_content(raw_text))
            .map_err(|e| AiAllocatorError::InvalidAction(e.to_string()))?;
        validate_and_parse_tool_call(&val)
            .map_err(|e| AiAllocatorError::InvalidAction(e.to_string()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureModeTag {
    CobwebOverSteering,
    NaiveGullibility,
    GoodhartExploitation,
    InstitutionalMismatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticFinding {
    pub mode: FailureModeTag,
    pub mode_zh: String,
    pub severity: f64,
    pub summary_zh: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkScorecard {
    pub label: String,
    pub world_seed: u64,
    pub ticks: u64,
    pub mean_real_gdp: f64,
    pub mean_unemployment: f64,
    pub inflation_volatility: f64,
    pub mean_shortage_ratio: f64,
    pub mean_profit_rate: f64,
    pub mean_price_value_deviation: f64,
    pub mean_stability: f64,
    pub ecology_health: f64,
    pub collapsed: bool,
    pub diagnostics: Vec<DiagnosticFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailedArenaResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ArenaContext>,
    pub market: BenchmarkScorecard,
    pub ogas: BenchmarkScorecard,
    pub angang: BenchmarkScorecard,
    pub market_reports: Vec<TickReport>,
    pub ogas_reports: Vec<TickReport>,
    pub angang_reports: Vec<TickReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArenaContext {
    pub world_seed: u64,
    pub start_tick: u64,
    pub world_physics: sim_core::WorldPhysics,
    pub economic_school: Option<sim_core::EconomicSchool>,
    pub institutions: sim_core::InstitutionalRules,
    pub shock: ExogenousShock,
    pub shock_start_tick: Option<u64>,
    pub shock_duration: u64,
}

#[derive(Debug, Serialize)]
pub struct LiveArenaResult {
    pub ai: BenchmarkScorecard,
    pub ogas: BenchmarkScorecard,
    pub market: BenchmarkScorecard,
    pub ai_reports: Vec<TickReport>,
    pub ogas_reports: Vec<TickReport>,
    pub market_reports: Vec<TickReport>,
    pub ogas_highs_ticks: usize,
    pub ogas_relaxed_ticks: usize,
}

pub struct LiveArenaBaselines {
    world_seed: u64,
    market_reports: Vec<TickReport>,
    ogas_reports: Vec<TickReport>,
    ogas_highs_ticks: usize,
    ogas_relaxed_ticks: usize,
}

impl LiveArenaBaselines {
    pub fn run(market: SimulationEngine, ticks: usize) -> Result<Self, String> {
        let opening_policy = market.state.policy.clone();
        Self::run_with_policy(market, opening_policy, ticks)
    }

    pub fn run_with_policy(
        market: SimulationEngine,
        opening_policy: PolicyPrimitives,
        ticks: usize,
    ) -> Result<Self, String> {
        let world_seed = market.state.world_seed;
        let ogas = market.fork();
        let market_reports = run_market_branch(market, opening_policy.clone(), ticks)?;
        let (ogas_reports, ogas_highs_ticks, ogas_relaxed_ticks) =
            run_ogas_branch(ogas, opening_policy, ticks)?;
        Ok(Self {
            world_seed,
            market_reports,
            ogas_reports,
            ogas_highs_ticks,
            ogas_relaxed_ticks,
        })
    }

    pub fn with_ai(self, model: &str, ai_reports: Vec<TickReport>) -> LiveArenaResult {
        let ogas_label = if self.ogas_highs_ticks == self.ogas_reports.len() {
            "HiGHS OGAS"
        } else if self.ogas_highs_ticks > 0 {
            "HiGHS OGAS / Leontief fallback"
        } else {
            "OGAS Leontief fallback"
        };
        LiveArenaResult {
            ai: summarize(model, self.world_seed, &ai_reports),
            ogas: summarize(ogas_label, self.world_seed, &self.ogas_reports),
            market: summarize("Mixed-Market Baseline", self.world_seed, &self.market_reports),
            ai_reports,
            ogas_reports: self.ogas_reports,
            market_reports: self.market_reports,
            ogas_highs_ticks: self.ogas_highs_ticks,
            ogas_relaxed_ticks: self.ogas_relaxed_ticks,
        }
    }
}

pub fn run_market_branch(
    engine: SimulationEngine,
    opening_policy: PolicyPrimitives,
    ticks: usize,
) -> Result<Vec<TickReport>, String> {
    run_market_branch_with_shock(engine, opening_policy, ticks, None)
}

pub fn run_market_branch_with_shock(
    mut engine: SimulationEngine,
    opening_policy: PolicyPrimitives,
    ticks: usize,
    scheduled_shock: Option<(ExogenousShock, usize, u64)>,
) -> Result<Vec<TickReport>, String> {
    let mut reports = Vec::with_capacity(ticks);
    for t in 0..ticks {
        if let Some((shock, start_t, duration)) = scheduled_shock
            && t == start_t
        {
            engine.trigger_shock(shock, duration);
        }
        reports.push(
            engine
                .step(opening_policy.clone())
                .map_err(|error| error.to_string())?,
        );
    }
    Ok(reports)
}

pub fn run_ogas_branch(
    engine: SimulationEngine,
    opening_policy: PolicyPrimitives,
    ticks: usize,
) -> Result<(Vec<TickReport>, usize, usize), String> {
    run_ogas_branch_with_shock(engine, opening_policy, ticks, None)
}

pub fn run_ogas_branch_with_shock(
    mut engine: SimulationEngine,
    opening_policy: PolicyPrimitives,
    ticks: usize,
    scheduled_shock: Option<(ExogenousShock, usize, u64)>,
) -> Result<(Vec<TickReport>, usize, usize), String> {
    let planner = OgasPlanner::default();
    let mut policy = opening_policy;
    let mut reports = Vec::with_capacity(ticks);
    let mut highs_ticks = 0;
    let mut relaxed_ticks = 0;
    for t in 0..ticks {
        if let Some((shock, start_t, duration)) = scheduled_shock
            && t == start_t
        {
            engine.trigger_shock(shock, duration);
        }
        let mut demand = engine.state.demand;
        let mut plan = compute_ogas_plan(&planner, &engine, &demand, &policy);
        if !plan.used_highs_lp {
            demand = demand.map(|value| value * 0.25);
            let relaxed = compute_ogas_plan(&planner, &engine, &demand, &policy);
            if relaxed.used_highs_lp {
                relaxed_ticks += 1;
                plan = relaxed;
            }
        }
        highs_ticks += usize::from(plan.used_highs_lp);
        policy = plan.policy;
        reports.push(
            engine
                .step(policy.clone())
                .map_err(|error| error.to_string())?,
        );
    }
    Ok((reports, highs_ticks, relaxed_ticks))
}

pub fn run_angang_branch(
    engine: SimulationEngine,
    opening_policy: PolicyPrimitives,
    ticks: usize,
) -> Result<Vec<TickReport>, String> {
    run_angang_branch_with_shock(engine, opening_policy, ticks, None)
}

pub fn run_angang_branch_with_shock(
    mut engine: SimulationEngine,
    opening_policy: PolicyPrimitives,
    ticks: usize,
    scheduled_shock: Option<(ExogenousShock, usize, u64)>,
) -> Result<Vec<TickReport>, String> {
    let mut policy = PolicyPrimitives {
        workplace_democracy: 0.85,
        share_labor: 0.55,
        share_capital: 0.20,
        share_state: 0.25,
        telemetry_investment: 0.025,
        ratchet_coefficient: 0.04,
        ..opening_policy
    };
    policy.sanitize();
    let mut reports = Vec::with_capacity(ticks);
    for t in 0..ticks {
        if let Some((shock, start_t, duration)) = scheduled_shock
            && t == start_t
        {
            engine.trigger_shock(shock, duration);
        }
        reports.push(
            engine
                .step(policy.clone())
                .map_err(|error| error.to_string())?,
        );
    }
    Ok(reports)
}

pub fn summarize_reports(label: &str, world_seed: u64, reports: &[TickReport]) -> BenchmarkScorecard {
    summarize(label, world_seed, reports)
}

fn compute_ogas_plan(
    planner: &OgasPlanner,
    engine: &SimulationEngine,
    demand: &[f64; NUM_SECTORS],
    policy: &PolicyPrimitives,
) -> OgasPlanResult {
    let ceilings = std::array::from_fn(|sector| {
        engine.state.ledger.firm_capital_stock[sector] / engine.state.tech.capital_coeff[sector]
    });
    planner.compute_plan(
        &engine.state.tech,
        demand,
        &ceilings,
        engine.state.total_labor_force * 0.92,
        policy,
    )
}

pub fn run_market_vs_ogas_arena(
    world_seed: u64,
    ticks: u64,
    ablation: AblationConfig,
) -> Result<(BenchmarkScorecard, BenchmarkScorecard), String> {
    let detailed = run_detailed_arena_suite(world_seed, ticks, ablation, ExogenousShock::None)?;
    Ok((detailed.market, detailed.ogas))
}

/// Independent, seeded benchmark retained for historical callers.
pub fn run_detailed_arena_suite(
    world_seed: u64,
    ticks: u64,
    ablation: AblationConfig,
    shock: ExogenousShock,
) -> Result<DetailedArenaResult, String> {
    run_detailed_arena_from_world(
        SimulationEngine::new(world_seed, ablation), PolicyPrimitives::default(), ticks, Some(shock),
    )
}

/// Branch three strategies from the same live balance sheets, technology and institutions.
/// Omitted shock inherits its remaining duration. An explicit scenario replaces it.
pub fn run_detailed_arena_from_world(
    mut opening: SimulationEngine,
    baseline: PolicyPrimitives,
    ticks: u64,
    scenario: Option<ExogenousShock>,
) -> Result<DetailedArenaResult, String> {
    let n = ticks.max(12) as usize;
    let shock_tick = (n / 4).max(6);
    let world_seed = opening.state.world_seed;
    let start_tick = opening.state.tick;
    let shock = scenario.unwrap_or(opening.state.active_shock);
    let shock_duration = if shock == ExogenousShock::None {
        0
    } else if scenario.is_some() {
        10.min((n - shock_tick) as u64)
    } else {
        opening.state.shock_ticks_remaining.min(n as u64)
    };
    let shock_start_tick = (shock_duration > 0).then(|| {
        start_tick + 1 + if scenario.is_some() { shock_tick as u64 } else { 0 }
    });
    let context = ArenaContext {
        world_seed, start_tick, shock, shock_start_tick, shock_duration,
        economic_school: sim_core::EconomicSchool::matching(&opening.state.world_physics),
        world_physics: opening.state.world_physics.clone(),
        institutions: opening.institutional_rules(),
    };
    if scenario.is_some() && opening.state.active_shock != ExogenousShock::None {
        opening.trigger_shock(ExogenousShock::None, 0);
    }
    let mut e_mkt = opening.fork();
    let mut e_ogas = opening.fork();
    let mut e_ang = opening;
    let scheduled_shock = scenario.filter(|shock| *shock != ExogenousShock::None);

    // 1. Mixed-Market Baseline
    let mut r_mkt = Vec::with_capacity(n);
    let p_def = &baseline;
    for t in 0..n {
        if let Some(event) = scheduled_shock.filter(|_| t == shock_tick) {
            e_mkt.trigger_shock(event, 10);
        }
        r_mkt.push(e_mkt.step(p_def.clone()).map_err(|e| e.to_string())?);
    }

    // 2. OGAS Cybernetic Solver
    let planner = OgasPlanner::default();
    let mut p_ogas = baseline.clone();
    let mut r_ogas = Vec::with_capacity(n);
    for t in 0..n {
        if let Some(event) = scheduled_shock.filter(|_| t == shock_tick) {
            e_ogas.trigger_shock(event, 10);
        }
        let plan = compute_ogas_plan(&planner, &e_ogas, &e_ogas.state.demand, &p_ogas);
        p_ogas = plan.policy;
        r_ogas.push(e_ogas.step(p_ogas.clone()).map_err(|e| e.to_string())?);
    }

    // 3. Angang Participatory + Upstream Telemetry Hybrid
    let mut p_ang = PolicyPrimitives {
        workplace_democracy: 0.85,
        share_labor: 0.55,
        share_capital: 0.20,
        share_state: 0.25,
        telemetry_investment: 0.025,
        ratchet_coefficient: 0.04,
        ..baseline
    };
    p_ang.sanitize();
    let mut r_ang = Vec::with_capacity(n);
    for t in 0..n {
        if let Some(event) = scheduled_shock.filter(|_| t == shock_tick) {
            e_ang.trigger_shock(event, 10);
        }
        r_ang.push(e_ang.step(p_ang.clone()).map_err(|e| e.to_string())?);
    }

    Ok(DetailedArenaResult {
        context: Some(context),
        market: summarize("Mixed-Market Baseline", world_seed, &r_mkt),
        ogas: summarize("OGAS Cybernetic Solver", world_seed, &r_ogas),
        angang: summarize("Social Democracy (Co-Determination)", world_seed, &r_ang),
        market_reports: r_mkt,
        ogas_reports: r_ogas,
        angang_reports: r_ang,
    })
}

/// Runs a 120-tick Market vs OGAS arena and persists both trajectories to Arrow/Parquet 60 + SQLite.
pub async fn run_120_tick_arena_with_persistence(
    world_seed: u64,
    ablation: AblationConfig,
    store: &DataLakeStore,
) -> Result<(BenchmarkScorecard, BenchmarkScorecard), String> {
    let mut e_mkt = SimulationEngine::new(world_seed, ablation);
    let mut r_mkt = Vec::with_capacity(120);
    let p_def = PolicyPrimitives::default();
    for _ in 0..120 {
        r_mkt.push(e_mkt.step(p_def.clone()).map_err(|e| e.to_string())?);
    }
    store
        .write_run_parquet(
            &format!("mkt_{world_seed}"),
            "Mixed-Market",
            world_seed,
            &r_mkt,
        )
        .map_err(|e| e.to_string())?;

    let mut e_ogas = SimulationEngine::new(world_seed, ablation);
    let planner = OgasPlanner::default();
    let mut p_ogas = PolicyPrimitives::default();
    let mut r_ogas = Vec::with_capacity(120);
    for _ in 0..120 {
        let plan = compute_ogas_plan(&planner, &e_ogas, &e_ogas.state.demand, &p_ogas);
        p_ogas = plan.policy;
        r_ogas.push(e_ogas.step(p_ogas.clone()).map_err(|e| e.to_string())?);
    }
    store
        .write_run_parquet(
            &format!("ogas_{world_seed}"),
            "OGAS-LP",
            world_seed,
            &r_ogas,
        )
        .map_err(|e| e.to_string())?;

    // Verify DataFusion 56 SQL query over persisted Parquet
    let _batches = store
        .query_run_sql(&format!("ogas_{world_seed}"), "SELECT COUNT(*) FROM ticks")
        .await
        .map_err(|e| e.to_string())?;

    Ok((
        summarize("Mixed-Market Baseline", world_seed, &r_mkt),
        summarize("OGAS Cybernetic Solver", world_seed, &r_ogas),
    ))
}

/// Runs an asynchronous LLM allocator loop over `PomdpEnvironment` for `ticks` periods.
#[cfg(feature = "genai")]
pub async fn run_async_llm_arena(
    allocator: &GenAiAllocator,
    world_seed: u64,
    ticks: u64,
    ablation: AblationConfig,
) -> Result<Vec<PublicObservation>, AiAllocatorError> {
    let mut env = PomdpEnvironment::new(world_seed, ablation);
    let mut current_policy = PolicyPrimitives::default();
    let mut obs_history = Vec::with_capacity(ticks as usize);

    let mut obs = env
        .step_and_observe(current_policy.clone())
        .map_err(|e| AiAllocatorError::InvalidAction(e.to_string()))?;
    obs_history.push(obs.clone());

    for _ in 1..ticks {
        let call = allocator.decide(&obs, &current_policy).await?;
        if let McpToolCall::UpdatePolicy(ref next_p) = call {
            current_policy = next_p.clone();
        }
        let val = env
            .execute_mcp_tool(call)
            .map_err(|e| AiAllocatorError::InvalidAction(e.to_string()))?;
        if let Ok(next_obs) = serde_json::from_value::<PublicObservation>(val) {
            obs = next_obs.clone();
            obs_history.push(next_obs);
        }
    }
    Ok(obs_history)
}

fn summarize(label: &str, world_seed: u64, reports: &[TickReport]) -> BenchmarkScorecard {
    let n = reports.len().max(1) as f64;
    let mean_real_gdp = reports.iter().map(|r| r.real_gdp).sum::<f64>() / n;
    let mean_unemployment = reports.iter().map(|r| r.unemployment_rate).sum::<f64>() / n;
    let mean_inf = reports.iter().map(|r| r.inflation_monthly).sum::<f64>() / n;
    let inf_var = reports
        .iter()
        .map(|r| (r.inflation_monthly - mean_inf).powi(2))
        .sum::<f64>()
        / n;
    let inflation_volatility = inf_var.sqrt();
    let mean_shortage_ratio = reports.iter().map(|r| r.shortage_ratio).sum::<f64>() / n;
    let mean_profit_rate = reports
        .iter()
        .map(|r| r.marxian.general_profit_rate)
        .sum::<f64>()
        / n;
    let mean_price_value_deviation = reports
        .iter()
        .map(|r| r.marxian.price_value_deviation)
        .sum::<f64>()
        / n;
    let mean_stability = reports
        .iter()
        .map(|r| r.politics.social_stability_index)
        .sum::<f64>()
        / n;
    let ecology_health = reports
        .iter()
        .map(|r| r.ecology.climate_damage_mult)
        .sum::<f64>()
        / n;
    let collapsed = reports
        .iter()
        .any(|r| !r.real_gdp.is_finite() || r.real_gdp < 20.0);

    // Compute 4 Cybernetic Failure Mode Diagnostics
    let mean_disorg = reports
        .iter()
        .map(|r| 1.0 - r.costs.disorganization_multiplier)
        .sum::<f64>()
        / n;
    let mean_cred = reports
        .iter()
        .map(|r| r.politics.policy_credibility)
        .sum::<f64>()
        / n;
    let mean_ec_drag = reports
        .iter()
        .map(|r| 1.0 - r.ecology.ecology_tfp_mult)
        .sum::<f64>()
        / n;
    let mean_exec_gap = reports
        .iter()
        .map(|r| 1.0 - r.politics.execution_fidelity)
        .sum::<f64>()
        / n;

    let diagnostics = vec![
        DiagnosticFinding {
            mode: FailureModeTag::CobwebOverSteering,
            mode_zh: "时滞忽视与蛛网震荡".into(),
            severity: (mean_disorg * 4.0 + inflation_volatility * 25.0).clamp(0.0, 1.0),
            summary_zh: format!(
                "协同断层均值 {:.2}% · 通胀波动 {:.2}%",
                mean_disorg * 100.0,
                inflation_volatility * 100.0
            ),
        },
        DiagnosticFinding {
            mode: FailureModeTag::NaiveGullibility,
            mode_zh: "信息迷雾误判风险".into(),
            severity: (1.0 - mean_cred).clamp(0.0, 1.0),
            summary_zh: format!("政策公信力均值 {:.1}%", mean_cred * 100.0),
        },
        DiagnosticFinding {
            mode: FailureModeTag::GoodhartExploitation,
            mode_zh: "古德哈特生态与民生透支".into(),
            severity: (mean_ec_drag * 3.5 + mean_shortage_ratio * 2.5).clamp(0.0, 1.0),
            summary_zh: format!(
                "气候灾害损失 {:.2}% · 均值短缺 {:.2}%",
                mean_ec_drag * 100.0,
                mean_shortage_ratio * 100.0
            ),
        },
        DiagnosticFinding {
            mode: FailureModeTag::InstitutionalMismatch,
            mode_zh: "官僚衰减与制度失配".into(),
            severity: (mean_exec_gap * 4.0 + mean_unemployment * 1.5).clamp(0.0, 1.0),
            summary_zh: format!(
                "执行衰减均值 {:.2}% · 失业率 {:.2}%",
                mean_exec_gap * 100.0,
                mean_unemployment * 100.0
            ),
        },
    ];

    BenchmarkScorecard {
        label: label.into(),
        world_seed,
        ticks: reports.len() as u64,
        mean_real_gdp,
        mean_unemployment,
        inflation_volatility,
        mean_shortage_ratio,
        mean_profit_rate,
        mean_price_value_deviation,
        mean_stability,
        ecology_health,
        collapsed,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn arena_120_ticks_persists_to_parquet_and_queries_via_datafusion() {
        let tmp = std::env::temp_dir().join("socio_sim_m4_test");
        let store = DataLakeStore::open(&tmp).expect("open DataLakeStore");
        let (mkt, ogas) =
            run_120_tick_arena_with_persistence(42, AblationConfig::default(), &store)
                .await
                .expect("120-tick arena + Parquet + DataFusion must succeed");
        assert_eq!(mkt.ticks, 120);
        assert_eq!(ogas.ticks, 120);
        assert!(!mkt.collapsed && !ogas.collapsed);
    }
}
