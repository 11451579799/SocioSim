use super::streaming::{
    Shared, event, local_model_origin_allowed, model_origin_forbidden, stream,
};
use super::{WebAppState, err_response};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sim_ai::validate_provider_model;
use sim_core::{EconomicSchool, ExogenousShock, NUM_SECTORS, SectorId, TickReport};
use std::collections::BTreeSet;
use tokio::sync::mpsc;

const NARRATIVE_MAX_TOKENS: u32 = 8192;
const NARRATIVE_RETRY_MAX_TOKENS: u32 = 16384;
const NARRATIVE_TEMPERATURE: f64 = 0.45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NarrativeStyle {
    AcademicPaper,
    EconomicHistoryDoc,
    MacroNews,
    HybridSwitch,
}

impl NarrativeStyle {
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::AcademicPaper => "经济学论文式",
            Self::EconomicHistoryDoc => "经济史纪录片式",
            Self::MacroNews => "宏观财经新闻式",
            Self::HybridSwitch => "混合切换式",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NarrativeTriggerKind {
    Annual,
    MajorEvent,
    Manual,
}

impl NarrativeTriggerKind {
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::Annual => "年度归因",
            Self::MajorEvent => "重大经济事件",
            Self::Manual => "手动触发",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct PriorNarrativeTurn {
    pub from_tick: u64,
    pub to_tick: u64,
    pub sim_year: u64,
    pub effective_style: NarrativeStyle,
    #[serde(default)]
    pub events: Vec<String>,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct NarrateRequest {
    pub style: NarrativeStyle,
    pub trigger: NarrativeTriggerKind,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub from_tick: Option<u64>,
    #[serde(default)]
    pub to_tick: Option<u64>,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default)]
    pub previous_summary: Option<String>,
    #[serde(default)]
    pub prior_narratives: Vec<PriorNarrativeTurn>,
}

#[derive(Debug, Deserialize)]
pub(super) struct FollowUpTurn {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct NarrateFollowUpRequest {
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    pub style: NarrativeStyle,
    #[serde(default)]
    pub from_tick: Option<u64>,
    #[serde(default)]
    pub to_tick: Option<u64>,
    #[serde(default)]
    pub events: Vec<String>,
    pub initial_content: String,
    #[serde(default)]
    pub history: Vec<FollowUpTurn>,
    pub question: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NarrativeMetricsSummary {
    pub real_gdp_start: f64,
    pub real_gdp_end: f64,
    pub real_gdp_pct: f64,
    pub mean_inflation_monthly: f64,
    pub unemployment_end: f64,
    pub unemployment_delta_pp: f64,
    pub shortage_end: f64,
    pub financial_stress_end: f64,
    pub stock_pct: f64,
}

pub(super) struct PreparedNarrative {
    pub from_tick: u64,
    pub to_tick: u64,
    pub sim_year: u64,
    pub requested_style: NarrativeStyle,
    pub effective_style: NarrativeStyle,
    pub trigger: NarrativeTriggerKind,
    pub events: Vec<String>,
    pub metrics: NarrativeMetricsSummary,
    pub user_prompt: String,
    pub messages: Vec<serde_json::Value>,
}

fn pct_change(start: f64, end: f64) -> f64 {
    if start.abs() > 1e-9 && start.is_finite() && end.is_finite() {
        (end - start) / start.abs() * 100.0
    } else {
        0.0
    }
}

fn resolve_effective_style(
    requested: NarrativeStyle,
    trigger: NarrativeTriggerKind,
    events: &[String],
    severe: bool,
) -> NarrativeStyle {
    match requested {
        NarrativeStyle::HybridSwitch => match trigger {
            NarrativeTriggerKind::Annual => NarrativeStyle::MacroNews,
            NarrativeTriggerKind::MajorEvent if severe || events.len() >= 2 => {
                NarrativeStyle::EconomicHistoryDoc
            }
            NarrativeTriggerKind::MajorEvent => NarrativeStyle::MacroNews,
            NarrativeTriggerKind::Manual => NarrativeStyle::AcademicPaper,
        },
        concrete => concrete,
    }
}

const SHARED_NARRATOR_SYSTEM_PROMPT: &str = "\
你是计算经济仿真系统的市场变化归因撰稿人与分析师。请严格基于输入 JSON 中的实证指标、部门供需、金融压力、政策立场与制度闭合条件撰写中文归因；严禁编造输入之外的数字、未发生的趋势、现实国家、现实机构或历史人物。\
\n\n【通用要求】\
\n1. 每篇市场归因第一行必须以 `# 标题` 开头，标题凝练有力。\
\n2. 连续性：若对话历史中已包含此前周期的归因文本，请自然承接前期走势（如延续、升级、钝化或反转），避免重复已交代过的背景。\
\n3. 推理模式：若启用推理模式，请大幅精简内部思考并直接输出流畅的中文正文。\
\n\n【文风规范（按用户消息首行 `[本次文风：...]` 执行）】\
\n- **经济学论文式**：宏观经济学与政治经济学研究员视角。采用严谨的实证因果与机制剖析（供需冲击传导、存量-流量约束、利润率与工资份额动态、政策时滞、金融加速效应等），引用准确数据支撑论点；允许自然展开结构与段落（建议约 500–950 字），不强求死板的小节数量。\
\n- **经济史纪录片式**：资深经济史纪录片旁白撰稿人（类似《大国崛起》《货币》或 BBC/PBS 纪实风格）。彻底摒弃矫情抒情与空洞词藻，用克制、扎实、具象的叙事语言，从具体产业冷暖、信贷周期、就业与家庭体感切入，讲清周期转折与制度张力；不要生硬报读内部字段名或机械小数，在关键转折处自然融入少量取整量级增强可信度；以自然流动的段落展开（建议约 500–900 字）。\
\n- **宏观财经新闻式**：一线财经播报/新闻口播稿语感。开头 1–2 句导语开门见山点明当期最核心的市场变化与主导矛盾；主体按主次轻重以 2–3 个自然段讲透 1–2 条主线，次要指标简略带过，切忌机械罗列 `- ` 要点清单或逐项报数；结尾自然点出下一阶段关键观察点；用专业自然的财经播报语言转译数据（建议约 450–800 字）。\
\n\n【追问回答规范】\
\n当用户消息以 `[追问]` 开头时，请严格基于当期仿真窗口数据与上一轮归因回答用户问题，引用精确数据说明因果链条，简明扼要（建议 150–500 字），无需再加 `# 标题`。";

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    format!("{prefix}…")
}

fn collect_window<'a>(
    history: &'a [TickReport],
    from_tick: Option<u64>,
    to_tick: Option<u64>,
) -> Result<&'a [TickReport], String> {
    if history.is_empty() {
        return Err("No simulation history available for narration".into());
    }
    let end_idx = match to_tick {
        Some(target) => history
            .iter()
            .rposition(|report| report.tick <= target)
            .unwrap_or(history.len() - 1),
        None => history.len() - 1,
    };
    let slice = &history[..=end_idx];
    let start_idx = match from_tick {
        Some(target) => slice
            .iter()
            .position(|report| report.tick >= target)
            .unwrap_or_else(|| slice.len().saturating_sub(12)),
        None => slice.len().saturating_sub(12),
    };
    Ok(&slice[start_idx..])
}

pub(super) fn build_narrative_payload(
    state: &WebAppState,
    req: &NarrateRequest,
) -> Result<PreparedNarrative, String> {
    let window = collect_window(&state.report_history, req.from_tick, req.to_tick)?;
    let first = window.first().expect("window is non-empty");
    let last = window.last().expect("window is non-empty");
    let baseline_idx = state
        .report_history
        .iter()
        .position(|report| report.tick == first.tick)
        .and_then(|idx| idx.checked_sub(1));
    let baseline = baseline_idx.map(|idx| &state.report_history[idx]).unwrap_or(first);

    let len = window.len() as f64;
    let mean_inflation_monthly =
        window.iter().map(|r| r.inflation_monthly).sum::<f64>() / len;
    let real_gdp_pct = pct_change(baseline.real_gdp, last.real_gdp);
    let stock_pct = pct_change(baseline.finance.stock_index, last.finance.stock_index);
    let unemployment_delta_pp = (last.unemployment_rate - baseline.unemployment_rate) * 100.0;

    let mut active_shocks = BTreeSet::new();
    for report in window {
        if report.active_shock != ExogenousShock::None {
            active_shocks.insert(report.active_shock.label_zh());
        }
    }
    if state.engine.state.active_shock != ExogenousShock::None {
        active_shocks.insert(state.engine.state.active_shock.label_zh());
    }

    let severe = !active_shocks.is_empty()
        || real_gdp_pct <= -6.0
        || last.finance.financial_stress_index >= 0.65
        || last.shortage_ratio >= 0.25
        || last.unemployment_rate >= 0.15;

    let effective_style =
        resolve_effective_style(req.style, req.trigger, &req.events, severe);

    let st = &state.engine.state;
    let mut sectors: Vec<_> = (0..NUM_SECTORS)
        .map(|s| {
            let demand = st.demand[s].max(1e-6);
            let supply_gap = (st.demand[s] - st.outputs[s] - st.inventories[s]).max(0.0) / demand;
            json!({
                "sector": SectorId::ALL[s].name_zh(),
                "output": (st.outputs[s] * 100.0).round() / 100.0,
                "demand": (st.demand[s] * 100.0).round() / 100.0,
                "price": (st.prices[s] * 1000.0).round() / 1000.0,
                "inventory": (st.inventories[s] * 100.0).round() / 100.0,
                "supply_gap_ratio": (supply_gap * 1000.0).round() / 1000.0,
                "admin_price_weight": (st.policy.admin_price_weight[s] * 100.0).round() / 100.0,
                "rationing_weight": (st.policy.rationing_weight[s] * 100.0).round() / 100.0,
            })
        })
        .collect();
    sectors.sort_by(|a, b| {
        let ga = a["supply_gap_ratio"].as_f64().unwrap_or(0.0);
        let gb = b["supply_gap_ratio"].as_f64().unwrap_or(0.0);
        gb.total_cmp(&ga)
    });

    let pending_lags: Vec<_> = st
        .world_physics
        .policy_lag
        .map(|lag| {
            st.policy_pipeline
                .summaries(st.tick, &lag)
                .into_iter()
                .map(|item| {
                    json!({
                        "channel": item.label_zh,
                        "remaining_months": item.remaining_months,
                        "progress": (item.progress_ratio * 100.0).round() / 100.0,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let trajectory: Vec<_> = window
        .iter()
        .map(|r| {
            json!({
                "tick": r.tick,
                "real_gdp": (r.real_gdp * 100.0).round() / 100.0,
                "inflation_monthly_pct": (r.inflation_monthly * 10000.0).round() / 100.0,
                "unemployment_pct": (r.unemployment_rate * 10000.0).round() / 100.0,
                "shortage_pct": (r.shortage_ratio * 10000.0).round() / 100.0,
                "financial_stress": (r.finance.financial_stress_index * 1000.0).round() / 1000.0,
                "stock_index": (r.finance.stock_index * 100.0).round() / 100.0,
                "shock": if r.active_shock == ExogenousShock::None { "" } else { r.active_shock.label_zh() },
            })
        })
        .collect();

    let sim_year = ((last.tick.saturating_sub(1)) / 12) + 1;
    let school_label = EconomicSchool::matching(&st.world_physics)
        .map_or("自定义经济闭合", EconomicSchool::label_zh);
    let sanitized_events: Vec<String> = req
        .events
        .iter()
        .take(8)
        .map(|e| truncate_chars(e, 120))
        .filter(|e| !e.is_empty())
        .collect();

    let context_json = json!({
        "meta": {
            "world_seed": st.world_seed,
            "economic_school": school_label,
            "from_tick": first.tick,
            "to_tick": last.tick,
            "baseline_tick": baseline.tick,
            "sim_year": sim_year,
            "trigger": req.trigger.label_zh(),
            "requested_style": req.style.label_zh(),
            "effective_style": effective_style.label_zh(),
            "detected_events": sanitized_events,
            "active_shocks_in_window": active_shocks.into_iter().collect::<Vec<_>>(),
        },
        "summary": {
            "real_gdp_start": (baseline.real_gdp * 100.0).round() / 100.0,
            "real_gdp_end": (last.real_gdp * 100.0).round() / 100.0,
            "real_gdp_change_pct": (real_gdp_pct * 100.0).round() / 100.0,
            "nominal_gdp_end": (last.nominal_gdp * 100.0).round() / 100.0,
            "cpi_start": (baseline.cpi * 1000.0).round() / 1000.0,
            "cpi_end": (last.cpi * 1000.0).round() / 1000.0,
            "mean_monthly_inflation_pct": (mean_inflation_monthly * 10000.0).round() / 100.0,
            "unemployment_end_pct": (last.unemployment_rate * 10000.0).round() / 100.0,
            "unemployment_delta_pp": (unemployment_delta_pp * 100.0).round() / 100.0,
            "shortage_end_pct": (last.shortage_ratio * 10000.0).round() / 100.0,
            "supply_chain_bottleneck": (last.supply_chain_bottleneck * 1000.0).round() / 1000.0,
            "capacity_utilization_pct": (last.capacity_utilization * 10000.0).round() / 100.0,
            "profit_rate_pct": (last.marxian.general_profit_rate * 10000.0).round() / 100.0,
            "wage_share_pct": (last.marxian.wage_share * 10000.0).round() / 100.0,
            "financial_stress_end": (last.finance.financial_stress_index * 1000.0).round() / 1000.0,
            "minsky_ponzi_share_pct": (last.finance.minsky_ponzi_share * 10000.0).round() / 100.0,
            "mean_efp_pct": (last.finance.mean_efp * 10000.0).round() / 100.0,
            "bank_car_pct": (last.bank_car * 10000.0).round() / 100.0,
            "bank_lcr_pct": (last.bank_lcr * 10000.0).round() / 100.0,
            "gov_debt_to_gdp_pct": (last.gov_debt_to_gdp_annual * 10000.0).round() / 100.0,
            "stock_index_start": (baseline.finance.stock_index * 100.0).round() / 100.0,
            "stock_index_end": (last.finance.stock_index * 100.0).round() / 100.0,
            "stock_change_pct": (stock_pct * 100.0).round() / 100.0,
            "social_stability_pct": (last.politics.social_stability_index * 10000.0).round() / 100.0,
            "policy_credibility_pct": (last.politics.policy_credibility * 10000.0).round() / 100.0,
        },
        "policy_stance": {
            "policy_interest_rate_pct": (st.policy.policy_interest_rate * 10000.0).round() / 100.0,
            "reserve_requirement_pct": (st.policy.reserve_requirement * 10000.0).round() / 100.0,
            "vat_rate_pct": (st.policy.vat_rate * 10000.0).round() / 100.0,
            "corp_tax_rate_pct": (st.policy.corp_tax_rate * 10000.0).round() / 100.0,
            "public_investment_share_pct": (st.policy.public_investment_share * 10000.0).round() / 100.0,
            "welfare_transfer_share_pct": (st.policy.welfare_transfer_share * 10000.0).round() / 100.0,
            "mean_admin_price_weight": (st.policy.mean_admin_price() * 1000.0).round() / 1000.0,
            "mean_rationing_weight": (st.policy.mean_rationing() * 1000.0).round() / 1000.0,
            "pending_policy_lags": pending_lags,
        },
        "top_strained_sectors": sectors.into_iter().take(5).collect::<Vec<_>>(),
        "monthly_trajectory": trajectory,
        "previous_narration_summary": req.previous_summary.as_deref().map(|s| truncate_chars(s, 300)),
    });

    let user_prompt = format!(
        "[本次文风：{} | 触发方式：{}]\n请严格基于以下仿真数据撰写中文市场变化归因：\n{context_json}",
        effective_style.label_zh(),
        req.trigger.label_zh()
    );

    let mut messages = vec![json!({
        "role": "system",
        "content": SHARED_NARRATOR_SYSTEM_PROMPT,
    })];
    let prior_turns: Vec<_> = req
        .prior_narratives
        .iter()
        .filter(|turn| !turn.content.trim().is_empty())
        .collect();
    let start_prior = prior_turns.len().saturating_sub(5);
    for turn in &prior_turns[start_prior..] {
        let events_str = if turn.events.is_empty() {
            "定期归因".to_owned()
        } else {
            turn.events
                .iter()
                .take(4)
                .map(|e| truncate_chars(e, 80))
                .collect::<Vec<_>>()
                .join("；")
        };
        messages.push(json!({
            "role": "user",
            "content": format!(
                "[历史归因窗口 T{}–T{} · 第 {} 年 · 文风：{} · 事件：{}]\n请撰写该期市场变化归因。",
                turn.from_tick,
                turn.to_tick,
                turn.sim_year,
                turn.effective_style.label_zh(),
                events_str
            ),
        }));
        messages.push(json!({
            "role": "assistant",
            "content": truncate_chars(&turn.content, 900),
        }));
    }
    messages.push(json!({
        "role": "user",
        "content": user_prompt.clone(),
    }));

    Ok(PreparedNarrative {
        from_tick: first.tick,
        to_tick: last.tick,
        sim_year,
        requested_style: req.style,
        effective_style,
        trigger: req.trigger,
        events: sanitized_events,
        metrics: NarrativeMetricsSummary {
            real_gdp_start: baseline.real_gdp,
            real_gdp_end: last.real_gdp,
            real_gdp_pct,
            mean_inflation_monthly,
            unemployment_end: last.unemployment_rate,
            unemployment_delta_pp,
            shortage_end: last.shortage_ratio,
            financial_stress_end: last.finance.financial_stress_index,
            stock_pct,
        },
        user_prompt,
        messages,
    })
}

pub(super) async fn narrate_stream(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !local_model_origin_allowed(&headers) {
        return model_origin_forbidden();
    }
    let req = match serde_json::from_slice::<NarrateRequest>(&body) {
        Ok(req) => req,
        Err(_) => {
            return super::streaming::into_response(err_response(
                StatusCode::BAD_REQUEST,
                "Invalid narration request JSON",
            ));
        }
    };
    if let Some(model) = req.model.as_deref().map(str::trim).filter(|m| !m.is_empty())
        && let Err(error) = validate_provider_model(model)
    {
        return super::streaming::into_response(err_response(StatusCode::BAD_REQUEST, error));
    }

    let (allocator, prepared) = {
        let state = shared.read().await;
        let allocator = match state
            .provider
            .allocator_for(req.provider_id.as_deref(), req.model.clone())
        {
            Ok(allocator) => allocator,
            Err(error) => {
                return super::streaming::into_response(err_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    error,
                ));
            }
        };
        let prepared = match build_narrative_payload(&state, &req) {
            Ok(prepared) => prepared,
            Err(error) => {
                return super::streaming::into_response(err_response(
                    StatusCode::BAD_REQUEST,
                    error,
                ));
            }
        };
        (allocator, prepared)
    };

    let (tx, rx) = mpsc::channel(48);
    tokio::spawn(async move {
        let send = |name, value| tx.send(event(name, value));
        let _ = send(
            "started",
            json!({
                "model": allocator.model_id,
                "from_tick": prepared.from_tick,
                "to_tick": prepared.to_tick,
                "sim_year": prepared.sim_year,
                "requested_style": prepared.requested_style,
                "effective_style": prepared.effective_style,
                "trigger": prepared.trigger,
                "events": prepared.events,
                "metrics": prepared.metrics,
            }),
        )
        .await;

        let mut outcome = None;
        for (attempt_idx, max_tokens) in [NARRATIVE_MAX_TOKENS, NARRATIVE_RETRY_MAX_TOKENS]
            .into_iter()
            .enumerate()
        {
            let mut attempt_messages = prepared.messages.clone();
            if attempt_idx > 0 {
                if let Some(last_msg) = attempt_messages.last_mut() {
                    let prev = last_msg["content"].as_str().unwrap_or_default();
                    last_msg["content"] = json!(format!(
                        "{prev}\n\n注意：上一轮因内部推理过长触发长度截断且未输出正文。请大幅压缩思考过程，直接输出完整的中文归因正文。"
                    ));
                }
            }
            let delta_tx = tx.clone();
            let think_tx = tx.clone();
            let fut = allocator.stream_chat_messages(
                &attempt_messages,
                max_tokens,
                NARRATIVE_TEMPERATURE,
                move |delta| {
                    let delta_tx = delta_tx.clone();
                    async move {
                        let _ = delta_tx.send(event("delta", json!({ "text": delta }))).await;
                    }
                },
                move |reasoning| {
                    let think_tx = think_tx.clone();
                    async move {
                        let _ = think_tx
                            .send(event("thinking", json!({ "text": reasoning })))
                            .await;
                    }
                },
            );
            let res = tokio::select! {
                result = fut => result,
                _ = tx.closed() => return,
            };
            match res {
                Ok(reply) => {
                    outcome = Some(Ok(reply));
                    break;
                }
                Err(error)
                    if attempt_idx == 0
                        && error.to_string().contains("finish reason: length") =>
                {
                    let _ = send(
                        "thinking",
                        json!({ "text": "\n[触发长度限制，正自动以更高令牌预算重试精简输出…]\n" }),
                    )
                    .await;
                }
                Err(error) => {
                    outcome = Some(Err(error));
                    break;
                }
            }
        }
        match outcome.expect("loop yields at least one outcome") {
            Ok(reply) => {
                let _ = send(
                    "result",
                    json!({
                        "model": allocator.model_id,
                        "from_tick": prepared.from_tick,
                        "to_tick": prepared.to_tick,
                        "sim_year": prepared.sim_year,
                        "requested_style": prepared.requested_style,
                        "effective_style": prepared.effective_style,
                        "trigger": prepared.trigger,
                        "events": prepared.events,
                        "metrics": prepared.metrics,
                        "content": reply.content,
                        "usage": reply.usage,
                        "finish_reason": reply.finish_reason,
                    }),
                )
                .await;
            }
            Err(error) => {
                let _ = send("error", json!({ "error": error.to_string() })).await;
            }
        }
    });
    stream(rx)
}

fn build_followup_messages(
    state: &WebAppState,
    req: &NarrateFollowUpRequest,
) -> Result<Vec<serde_json::Value>, String> {
    let question = req.question.trim();
    if question.is_empty() || question.chars().count() > 1000 {
        return Err("Follow-up question must be 1 to 1000 characters".into());
    }
    let base_req = NarrateRequest {
        style: req.style,
        trigger: NarrativeTriggerKind::Manual,
        provider_id: req.provider_id.clone(),
        model: req.model.clone(),
        from_tick: req.from_tick,
        to_tick: req.to_tick,
        events: req.events.clone(),
        previous_summary: None,
        prior_narratives: Vec::new(),
    };
    let prepared = build_narrative_payload(state, &base_req)?;
    let mut messages = vec![
        json!({
            "role": "system",
            "content": SHARED_NARRATOR_SYSTEM_PROMPT,
        }),
        json!({
            "role": "user",
            "content": prepared.user_prompt
        }),
        json!({
            "role": "assistant",
            "content": truncate_chars(&req.initial_content, 2400)
        }),
    ];
    for turn in req.history.iter().rev().take(8).rev() {
        let role = if turn.role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        let content = truncate_chars(&turn.content, 1200);
        if !content.is_empty() {
            messages.push(json!({ "role": role, "content": content }));
        }
    }
    messages.push(json!({ "role": "user", "content": format!("[追问]\n{question}") }));
    Ok(messages)
}

pub(super) async fn narrate_followup_stream(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !local_model_origin_allowed(&headers) {
        return model_origin_forbidden();
    }
    let req = match serde_json::from_slice::<NarrateFollowUpRequest>(&body) {
        Ok(req) => req,
        Err(_) => {
            return super::streaming::into_response(err_response(
                StatusCode::BAD_REQUEST,
                "Invalid follow-up request JSON",
            ));
        }
    };
    if let Some(model) = req.model.as_deref().map(str::trim).filter(|m| !m.is_empty())
        && let Err(error) = validate_provider_model(model)
    {
        return super::streaming::into_response(err_response(StatusCode::BAD_REQUEST, error));
    }

    let (allocator, messages) = {
        let state = shared.read().await;
        let allocator = match state
            .provider
            .allocator_for(req.provider_id.as_deref(), req.model.clone())
        {
            Ok(allocator) => allocator,
            Err(error) => {
                return super::streaming::into_response(err_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    error,
                ));
            }
        };
        let messages = match build_followup_messages(&state, &req) {
            Ok(messages) => messages,
            Err(error) => {
                return super::streaming::into_response(err_response(
                    StatusCode::BAD_REQUEST,
                    error,
                ));
            }
        };
        (allocator, messages)
    };

    let (tx, rx) = mpsc::channel(48);
    tokio::spawn(async move {
        let send = |name, value| tx.send(event(name, value));
        let _ = send("started", json!({ "model": allocator.model_id })).await;

        let mut outcome = None;
        for (attempt_idx, max_tokens) in [NARRATIVE_MAX_TOKENS, NARRATIVE_RETRY_MAX_TOKENS]
            .into_iter()
            .enumerate()
        {
            let mut attempt_messages = messages.clone();
            if attempt_idx > 0
                && let Some(last) = attempt_messages.last_mut()
                && let Some(prev) = last["content"].as_str()
            {
                last["content"] = json!(format!(
                    "{prev}\n\n（注意：上一轮因内部推理过长触发长度截断，请直接简明回答上述追问。）"
                ));
            }
            let delta_tx = tx.clone();
            let think_tx = tx.clone();
            let fut = allocator.stream_chat_messages(
                &attempt_messages,
                max_tokens,
                NARRATIVE_TEMPERATURE,
                move |delta| {
                    let delta_tx = delta_tx.clone();
                    async move {
                        let _ = delta_tx.send(event("delta", json!({ "text": delta }))).await;
                    }
                },
                move |reasoning| {
                    let think_tx = think_tx.clone();
                    async move {
                        let _ = think_tx
                            .send(event("thinking", json!({ "text": reasoning })))
                            .await;
                    }
                },
            );
            let res = tokio::select! {
                result = fut => result,
                _ = tx.closed() => return,
            };
            match res {
                Ok(reply) => {
                    outcome = Some(Ok(reply));
                    break;
                }
                Err(error)
                    if attempt_idx == 0
                        && error.to_string().contains("finish reason: length") =>
                {
                    let _ = send(
                        "thinking",
                        json!({ "text": "\n[触发长度限制，正自动以更高令牌预算重试…]\n" }),
                    )
                    .await;
                }
                Err(error) => {
                    outcome = Some(Err(error));
                    break;
                }
            }
        }
        match outcome.expect("loop yields at least one outcome") {
            Ok(reply) => {
                let _ = send(
                    "result",
                    json!({
                        "model": allocator.model_id,
                        "content": reply.content,
                        "usage": reply.usage,
                        "finish_reason": reply.finish_reason,
                    }),
                )
                .await;
            }
            Err(error) => {
                let _ = send("error", json!({ "error": error.to_string() })).await;
            }
        }
    });
    stream(rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn hybrid_style_switches_by_trigger_and_severity() {
        assert_eq!(
            resolve_effective_style(
                NarrativeStyle::HybridSwitch,
                NarrativeTriggerKind::Annual,
                &[],
                false,
            ),
            NarrativeStyle::MacroNews
        );
        assert_eq!(
            resolve_effective_style(
                NarrativeStyle::HybridSwitch,
                NarrativeTriggerKind::Manual,
                &[],
                true,
            ),
            NarrativeStyle::AcademicPaper
        );
        assert_eq!(
            resolve_effective_style(
                NarrativeStyle::HybridSwitch,
                NarrativeTriggerKind::MajorEvent,
                &["通胀突变 +1.8 pp".into()],
                false,
            ),
            NarrativeStyle::MacroNews
        );
        assert_eq!(
            resolve_effective_style(
                NarrativeStyle::HybridSwitch,
                NarrativeTriggerKind::MajorEvent,
                &["外生冲击：全球供应链中断".into()],
                true,
            ),
            NarrativeStyle::EconomicHistoryDoc
        );
        assert_eq!(
            resolve_effective_style(
                NarrativeStyle::AcademicPaper,
                NarrativeTriggerKind::MajorEvent,
                &["危机".into()],
                true,
            ),
            NarrativeStyle::AcademicPaper
        );
    }

    #[test]
    fn build_narrative_payload_slices_window_and_computes_metrics() {
        let mut state = WebAppState::new(42, 16, PathBuf::from("web"));
        state.apply_shock(ExogenousShock::GlobalSupplyChainShock, 4);
        state.step_ticks(4);

        let req = NarrateRequest {
            style: NarrativeStyle::HybridSwitch,
            trigger: NarrativeTriggerKind::MajorEvent,
            provider_id: None,
            model: None,
            from_tick: Some(15),
            to_tick: None,
            events: vec!["外生冲击：供应链中断".into()],
            previous_summary: Some("此前经济保持温和扩张。".into()),
            prior_narratives: vec![PriorNarrativeTurn {
                from_tick: 1,
                to_tick: 12,
                sim_year: 1,
                effective_style: NarrativeStyle::MacroNews,
                events: vec!["定期归因".into()],
                content: "# 首年快报\n此前经济保持温和扩张。".into(),
            }],
        };
        let prepared = build_narrative_payload(&state, &req).unwrap();
        assert_eq!(prepared.from_tick, 15);
        assert_eq!(prepared.to_tick, 20);
        assert_eq!(prepared.sim_year, 2);
        assert_eq!(prepared.effective_style, NarrativeStyle::EconomicHistoryDoc);
        assert!(prepared.user_prompt.contains("外生冲击：供应链中断"));
        assert!(prepared.user_prompt.contains("此前经济保持温和扩张"));
        assert_eq!(prepared.messages.len(), 4);
        assert_eq!(prepared.messages[0]["content"], SHARED_NARRATOR_SYSTEM_PROMPT);
        assert_eq!(prepared.messages[1]["role"], "user");
        assert_eq!(prepared.messages[2]["role"], "assistant");
        assert!(prepared.messages[2]["content"].as_str().unwrap().contains("首年快报"));
    }

    #[test]
    fn build_followup_messages_preserves_window_and_history() {
        let mut state = WebAppState::new(42, 16, PathBuf::from("web"));
        state.step_ticks(4);
        let req = NarrateFollowUpRequest {
            provider_id: None,
            model: None,
            style: NarrativeStyle::AcademicPaper,
            from_tick: Some(10),
            to_tick: Some(16),
            events: vec!["年度归因".into()],
            initial_content: "# 首轮归因\n产出温和增长。".into(),
            history: vec![
                FollowUpTurn {
                    role: "user".into(),
                    content: "通胀如何变化？".into(),
                },
                FollowUpTurn {
                    role: "assistant".into(),
                    content: "月度通胀保持低位平稳。".into(),
                },
            ],
            question: "为什么短缺率没有恶化？".into(),
        };
        let messages = build_followup_messages(&state, &req).unwrap();
        assert_eq!(messages.len(), 6);
        assert_eq!(messages[0]["content"], SHARED_NARRATOR_SYSTEM_PROMPT);
        assert!(messages[1]["content"].as_str().unwrap().contains("\"to_tick\":16"));
        assert_eq!(messages[5]["content"], "[追问]\n为什么短缺率没有恶化？");
    }
}
