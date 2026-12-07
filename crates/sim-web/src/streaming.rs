use super::provider::{ProviderIdRequest, ProviderModelsRequest, ProviderUpdate};
use super::{HttpReply, WebAppState, err_response, handle_route, json_response};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::{
    Router,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sim_ai::{
    DecisionContext, OpenAiCompatibleAllocator, TAKEOVER_OUTPUT_TOKEN_LIMIT, TakeoverHistoryTurn,
    TokenUsage, fetch_provider_models, run_angang_branch_with_shock, run_market_branch_with_shock,
    run_ogas_branch_with_shock, summarize_reports, validate_provider_model,
};
use sim_core::{ExogenousShock, PolicyPrimitives};
use sim_core::meso::{MesoContext, MesoRequest, run_meso_experiment_with_context};
use sim_pomdp::{McpToolCall, PilotComparison, PomdpEnvironment, PublicObservation};
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use tokio_stream::wrappers::ReceiverStream;

pub(super) type Shared = Arc<RwLock<WebAppState>>;
type StreamSender = mpsc::Sender<Result<Event, Infallible>>;

pub fn router(shared: Shared) -> Router {
    Router::new()
        .route("/api/meso/stream", post(meso_stream))
        .route("/api/debug/bundle", get(super::debug_bundle::download))
        .route(
            "/api/ai/provider",
            get(provider_status).post(update_provider),
        )
        .route("/api/ai/provider/select", post(select_provider))
        .route("/api/ai/provider/delete", post(delete_provider))
        .route("/api/ai/provider/models", post(fetch_provider_models_route))
        .route("/api/ai/takeover/stream", post(takeover_stream))
        .route("/api/ai/arena/stream", post(takeover_stream))
        .route("/api/ai/narrate/stream", post(super::narrator::narrate_stream))
        .route("/api/ai/narrate/followup/stream", post(super::narrator::narrate_followup_stream))
        .fallback(bridge)
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .with_state(shared)
}

pub(super) fn into_response(reply: HttpReply) -> Response {
    (
        reply.status,
        [
            (header::CONTENT_TYPE, reply.content_type),
            (header::CACHE_CONTROL, "no-store"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, OPTIONS"),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type"),
        ],
        reply.body,
    )
        .into_response()
}

async fn bridge(
    State(shared): State<Shared>,
    method: Method,
    uri: Uri,
    _headers: HeaderMap,
    body: Bytes,
) -> Response {
    let path = uri
        .path_and_query()
        .map_or(uri.path(), |value| value.as_str());
    let reply = handle_route(method.as_str(), path, &body, shared).await;
    let cacheable = method == Method::GET
        && reply.status == StatusCode::OK
        && is_fingerprinted_asset(uri.path());
    let mut response = into_response(reply);
    if cacheable {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            "public, max-age=31536000, immutable".parse().unwrap(),
        );
    }
    response
}

fn is_fingerprinted_asset(path: &str) -> bool {
    let Some(file) = path.strip_prefix("/assets/").filter(|file| !file.contains('/')) else {
        return false;
    };
    file.rsplit_once('.')
        .and_then(|(stem, _)| stem.as_bytes().last_chunk::<9>())
        .is_some_and(|suffix| {
            suffix[0] == b'-'
                && suffix[1..]
                    .iter()
                    .all(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
}

pub(super) fn event(name: &str, value: impl Serialize) -> Result<Event, Infallible> {
    Ok(match Event::default().event(name).json_data(value) {
        Ok(event) => event,
        Err(_) => Event::default()
            .event("error")
            .data(r#"{"error":"Cannot serialize stream event"}"#),
    })
}

pub(super) fn stream(rx: mpsc::Receiver<Result<Event, Infallible>>) -> Response {
    let mut reply = Sse::new(ReceiverStream::new(rx))
        .keep_alive(KeepAlive::default())
        .into_response();
    reply.headers_mut().insert(
        header::CACHE_CONTROL,
        "no-store, no-transform".parse().unwrap(),
    );
    reply
        .headers_mut()
        .insert("x-accel-buffering", "no".parse().unwrap());
    reply
}

pub(super) async fn meso_context(
    shared: &RwLock<WebAppState>,
    request: &MesoRequest,
) -> Option<MesoContext> {
    if request.use_world_context {
        return Some(MesoContext::from(&shared.read().await.engine.state));
    }
    None
}

async fn meso_stream(State(shared): State<Shared>, body: Bytes) -> Response {
    let request = match serde_json::from_slice::<MesoRequest>(&body) {
        Ok(request) => request,
        Err(error) => {
            return into_response(err_response(
                StatusCode::BAD_REQUEST,
                format!("Invalid meso JSON: {error}"),
            ));
        }
    };
    let context = meso_context(&shared, &request).await;
    let (tx, rx) = mpsc::channel(16);
    tokio::spawn(async move {
        let progress_tx = tx.clone();
        let run = tokio::task::spawn_blocking(move || {
            run_meso_experiment_with_context(&request, context.as_ref(), |progress| {
                progress_tx
                    .blocking_send(event("progress", progress))
                    .is_ok()
            })
        })
        .await;
        let result = match run {
            Ok(Ok(result)) if !tx.is_closed() => event("result", result),
            Ok(Err(error)) => event("error", json!({"error": error})),
            Err(_) => event("error", json!({"error": "Meso clearing worker stopped"})),
            Ok(Ok(_)) => return,
        };
        let _ = tx.send(result).await;
    });
    stream(rx)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ArenaCompetitorSpec {
    Llm {
        #[serde(default)]
        provider_id: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
    Ogas {
        #[serde(default)]
        label: Option<String>,
    },
    Market {
        #[serde(default)]
        label: Option<String>,
    },
    Angang {
        #[serde(default)]
        label: Option<String>,
    },
}

#[derive(Deserialize)]
struct TakeoverRequest {
    ticks: Option<usize>,
    model: Option<String>,
    call_interval: Option<usize>,
    temperature: Option<f64>,
    max_tokens: Option<u32>,
    max_retries: Option<usize>,
    allow_pilot: Option<bool>,
    allow_memo: Option<bool>,
    #[serde(default)]
    shock: Option<ExogenousShock>,
    #[serde(default)]
    competitors: Option<Vec<ArenaCompetitorSpec>>,
}

#[derive(Debug, Clone, Copy)]
struct TakeoverOptions {
    ticks: usize,
    call_interval: usize,
    temperature: f64,
    max_tokens: u32,
    max_retries: usize,
    allow_pilot: bool,
    allow_memo: bool,
    shock: Option<ExogenousShock>,
}

impl TakeoverOptions {
    fn from_request(req: &TakeoverRequest) -> Result<Self, &'static str> {
        let ticks = req.ticks.unwrap_or(4);
        if !(1..=60).contains(&ticks) {
            return Err("ticks must be between 1 and 60");
        }
        let call_interval = req.call_interval.unwrap_or(1);
        if !(1..=12).contains(&call_interval) {
            return Err("call_interval must be between 1 and 12");
        }
        let temperature = req.temperature.unwrap_or(0.2);
        if !temperature.is_finite() || !(0.0..=2.0).contains(&temperature) {
            return Err("temperature must be finite and between 0.0 and 2.0");
        }
        let max_tokens = req.max_tokens.unwrap_or(TAKEOVER_OUTPUT_TOKEN_LIMIT);
        if !(1024..=32768).contains(&max_tokens) {
            return Err("max_tokens must be between 1024 and 32768");
        }
        let max_retries = req.max_retries.unwrap_or(3);
        if !(1..=5).contains(&max_retries) {
            return Err("max_retries must be between 1 and 5");
        }
        Ok(Self {
            ticks,
            call_interval,
            temperature,
            max_tokens,
            max_retries,
            allow_pilot: req.allow_pilot.unwrap_or(true),
            allow_memo: req.allow_memo.unwrap_or(true),
            shock: req.shock,
        })
    }
}

// A browser can access model operations only from the same local workbench origin.
pub(super) fn local_model_origin_allowed(headers: &HeaderMap) -> bool {
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Ok(authority) = host.parse::<axum::http::uri::Authority>() else {
        return false;
    };
    if !matches!(authority.host(), "localhost" | "127.0.0.1" | "[::1]") {
        return false;
    }
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    origin
        .to_str()
        .ok()
        .and_then(|value| value.parse::<Uri>().ok())
        .is_some_and(|uri| {
            matches!(uri.scheme_str(), Some("http" | "https"))
                && uri.authority().is_some_and(|value| value == &authority)
        })
}

pub(super) fn model_origin_forbidden() -> Response {
    into_response(err_response(
        StatusCode::FORBIDDEN,
        "Model operations are available to the local workbench origin",
    ))
}

async fn provider_status(State(shared): State<Shared>, headers: HeaderMap) -> Response {
    if !local_model_origin_allowed(&headers) {
        return model_origin_forbidden();
    }
    let state = shared.read().await;
    into_response(json_response(StatusCode::OK, &state.provider.status()))
}

async fn update_provider(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !local_model_origin_allowed(&headers) {
        return model_origin_forbidden();
    }
    let Ok(change) = serde_json::from_slice::<ProviderUpdate>(&body) else {
        return into_response(err_response(
            StatusCode::BAD_REQUEST,
            "Invalid provider configuration",
        ));
    };
    let mut state = shared.write().await;
    match state.provider.update(change) {
        Ok(()) => into_response(json_response(StatusCode::OK, &state.provider.status())),
        Err(error) => into_response(err_response(StatusCode::BAD_REQUEST, error)),
    }
}

async fn select_provider(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !local_model_origin_allowed(&headers) {
        return model_origin_forbidden();
    }
    let Ok(req) = serde_json::from_slice::<ProviderIdRequest>(&body) else {
        return into_response(err_response(
            StatusCode::BAD_REQUEST,
            "Invalid provider selection",
        ));
    };
    let mut state = shared.write().await;
    match state.provider.select(req.id.trim()) {
        Ok(()) => into_response(json_response(StatusCode::OK, &state.provider.status())),
        Err(error) => into_response(err_response(StatusCode::BAD_REQUEST, error)),
    }
}

async fn delete_provider(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !local_model_origin_allowed(&headers) {
        return model_origin_forbidden();
    }
    let Ok(req) = serde_json::from_slice::<ProviderIdRequest>(&body) else {
        return into_response(err_response(
            StatusCode::BAD_REQUEST,
            "Invalid provider delete request",
        ));
    };
    let mut state = shared.write().await;
    match state.provider.delete(req.id.trim()) {
        Ok(()) => into_response(json_response(StatusCode::OK, &state.provider.status())),
        Err(error) => into_response(err_response(StatusCode::BAD_REQUEST, error)),
    }
}

async fn fetch_provider_models_route(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !local_model_origin_allowed(&headers) {
        return model_origin_forbidden();
    }
    let req = if body.is_empty() {
        ProviderModelsRequest {
            id: None,
            base_url: None,
            api_key: None,
        }
    } else {
        let Ok(parsed) = serde_json::from_slice::<ProviderModelsRequest>(&body) else {
            return into_response(err_response(
                StatusCode::BAD_REQUEST,
                "Invalid model discovery request",
            ));
        };
        parsed
    };
    let resolved = {
        let state = shared.read().await;
        state.provider.resolve_models_target(&req)
    };
    let (endpoint, key, matched_id) = match resolved {
        Ok(target) => target,
        Err(error) => return into_response(err_response(StatusCode::BAD_REQUEST, error)),
    };
    let models = match fetch_provider_models(&endpoint, key.as_ref()).await {
        Ok(models) => models,
        Err(error) => {
            return into_response(err_response(StatusCode::BAD_GATEWAY, error.to_string()));
        }
    };
    let mut state = shared.write().await;
    if let Some(id) = matched_id {
        state
            .provider
            .cache_models(&id, endpoint.base_url(), models.clone());
    }
    into_response(json_response(
        StatusCode::OK,
        &json!({
            "models": models,
            "provider": state.provider.status(),
        }),
    ))
}

async fn takeover_stream(
    State(shared): State<Shared>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !local_model_origin_allowed(&headers) {
        return model_origin_forbidden();
    }
    let request = match serde_json::from_slice::<TakeoverRequest>(&body) {
        Ok(request) => request,
        Err(_) => {
            return into_response(err_response(
                StatusCode::BAD_REQUEST,
                "Invalid takeover JSON",
            ));
        }
    };
    let options = match TakeoverOptions::from_request(&request) {
        Ok(options) => options,
        Err(error) => return into_response(err_response(StatusCode::BAD_REQUEST, error)),
    };
    if let Some(model) = &request.model
        && let Err(error) = validate_provider_model(model)
    {
        return into_response(err_response(StatusCode::BAD_REQUEST, error));
    }
    let is_arena = uri.path() == "/api/ai/arena/stream";
    let (lock, provider) = {
        let state = shared.read().await;
        (state.takeover_lock.clone(), state.provider.clone())
    };
    let Ok(lease) = lock.try_lock_owned() else {
        return into_response(err_response(
            StatusCode::CONFLICT,
            "AI takeover is already active",
        ));
    };

    if is_arena {
        let specs = match request.competitors {
            Some(list) => {
                if list.len() != 3 {
                    return into_response(err_response(
                        StatusCode::BAD_REQUEST,
                        "Arena requires exactly 3 competitors",
                    ));
                }
                list
            }
            None => vec![
                ArenaCompetitorSpec::Llm {
                    provider_id: None,
                    model: request.model.clone(),
                    label: None,
                },
                ArenaCompetitorSpec::Ogas { label: None },
                ArenaCompetitorSpec::Market { label: None },
            ],
        };
        let mut resolved = Vec::with_capacity(3);
        for spec in specs {
            match spec {
                ArenaCompetitorSpec::Llm {
                    provider_id,
                    model,
                    label,
                } => {
                    if let Some(m) = model.as_deref().map(str::trim).filter(|m| !m.is_empty())
                        && let Err(error) = validate_provider_model(m)
                    {
                        return into_response(err_response(StatusCode::BAD_REQUEST, error));
                    }
                    let allocator = match provider.allocator_for(provider_id.as_deref(), model) {
                        Ok(allocator) => allocator,
                        Err(error) => {
                            return into_response(err_response(
                                StatusCode::SERVICE_UNAVAILABLE,
                                error,
                            ));
                        }
                    };
                    let display = label
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| allocator.model_id.clone());
                    resolved.push(ResolvedCompetitor::Llm {
                        allocator,
                        label: display,
                    });
                }
                ArenaCompetitorSpec::Ogas { label } => resolved.push(ResolvedCompetitor::Ogas {
                    label: label
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "HiGHS OGAS".to_owned()),
                }),
                ArenaCompetitorSpec::Market { label } => resolved.push(ResolvedCompetitor::Market {
                    label: label
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Market".to_owned()),
                }),
                ArenaCompetitorSpec::Angang { label } => resolved.push(ResolvedCompetitor::Angang {
                    label: label
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "社会民主".to_owned()),
                }),
            }
        }
        let (tx, rx) = mpsc::channel(64);
        tokio::spawn(async move {
            let _lease = lease;
            let result = tokio::select! {
                result = run_custom_arena(&shared, resolved, options, &tx) => result,
                _ = tx.closed() => return,
            };
            if let Err(error) = result {
                let _ = tx.send(event("error", json!({"error": error}))).await;
            }
        });
        return stream(rx);
    }

    let allocator = match provider.allocator(request.model) {
        Ok(allocator) => allocator,
        Err(error) => {
            return into_response(err_response(
                StatusCode::SERVICE_UNAVAILABLE,
                error.to_string(),
            ));
        }
    };
    let (tx, rx) = mpsc::channel(48);
    tokio::spawn(async move {
        let _lease = lease;
        let result = tokio::select! {
            result = run_takeover(&shared, &allocator, options, &tx) => result,
            _ = tx.closed() => return,
        };
        if let Err(error) = result {
            let _ = tx.send(event("error", json!({"error": error}))).await;
        }
    });
    stream(rx)
}

fn policy_changes(
    before: &PolicyPrimitives,
    after: &PolicyPrimitives,
) -> Result<Vec<Value>, String> {
    let before = serde_json::to_value(before).map_err(|error| error.to_string())?;
    let after = serde_json::to_value(after).map_err(|error| error.to_string())?;
    Ok(after
        .as_object()
        .expect("policy is an object")
        .iter()
        .filter_map(|(field, value)| {
            let previous = &before[field];
            let changed = match (previous.as_f64(), value.as_f64()) {
                (Some(left), Some(right)) => (left - right).abs() > 1e-12,
                _ => previous != value,
            };
            changed.then(|| json!({"field": field, "before": previous, "after": value}))
        })
        .collect())
}

enum ResolvedCompetitor {
    Llm {
        allocator: OpenAiCompatibleAllocator,
        label: String,
    },
    Ogas {
        label: String,
    },
    Market {
        label: String,
    },
    Angang {
        label: String,
    },
}

impl ResolvedCompetitor {
    fn kind_str(&self) -> &'static str {
        match self {
            Self::Llm { .. } => "llm",
            Self::Ogas { .. } => "ogas",
            Self::Market { .. } => "market",
            Self::Angang { .. } => "angang",
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::Llm { label, .. }
            | Self::Ogas { label }
            | Self::Market { label }
            | Self::Angang { label } => label,
        }
    }
}

enum PilotSource<'a> {
    Live(&'a Shared, u64),
    Branch(&'a PomdpEnvironment),
}

const HISTORY_MAX_TURNS: usize = 12;
const HISTORY_COMPACT_DROP: usize = 6;

fn push_history_turn(history: &mut Vec<TakeoverHistoryTurn>, turn: TakeoverHistoryTurn) {
    history.push(turn);
    // Drop oldest turns in a chunk rather than 1-by-1 so the conversation prefix
    // stays byte-for-byte identical for 6 consecutive decision ticks (high KV cache hit rate).
    if history.len() > HISTORY_MAX_TURNS {
        history.drain(..HISTORY_COMPACT_DROP);
    }
}

async fn decide_llm_tick(
    allocator: &OpenAiCompatibleAllocator,
    observation: &PublicObservation,
    policy: &PolicyPrimitives,
    tick: usize,
    options: TakeoverOptions,
    strategic_memo: &mut Option<String>,
    history: &[TakeoverHistoryTurn],
    pilot_source: PilotSource<'_>,
    tx: &StreamSender,
    competitor_tag: Option<(usize, &str)>,
) -> Result<(PolicyPrimitives, usize, TokenUsage, Option<String>), String> {
    let tag_event = |mut payload: Value| -> Value {
        if let Some((index, label)) = competitor_tag {
            payload["competitor_index"] = json!(index);
            payload["competitor_label"] = json!(label);
        }
        payload
    };
    let send_tagged = |name: &'static str, payload: Value| tx.send(event(name, tag_event(payload)));
    let revision_error =
        "World changed while the model was deciding. Restart takeover from the latest state.";

    let mut attempt = 1;
    let mut rounds = 0;
    let mut attempts = 0;
    let mut usage = TokenUsage {
        prompt_tokens: Some(0),
        cached_tokens: Some(0),
        completion_tokens: Some(0),
    };
    let mut pilot: Option<PilotComparison> = None;
    let mut memo_written = false;
    let mut last_error: Option<String> = None;
    let mut last_output: Option<String> = None;
    let mut last_reasoning_tail: Option<String> = None;

    let (chosen, final_rationale) = loop {
        let ctx = DecisionContext {
            opening_tick: tick == 1,
            decision_interval: options.call_interval as u64,
            previous_call_failed: attempt > 1,
            previous_error: last_error.as_deref(),
            previous_output: last_output.as_deref(),
            previous_reasoning_tail: last_reasoning_tail.as_deref(),
            repair_required: attempt >= options.max_retries || rounds >= 3,
            pilot: pilot.as_ref(),
            memo_written,
            strategic_memo: strategic_memo.as_deref(),
            history,
            temperature: Some(options.temperature),
            max_tokens: Some(options.max_tokens),
            allow_pilot: Some(options.allow_pilot),
            allow_memo: Some(options.allow_memo),
            ..Default::default()
        };
        let decision = allocator
            .decide(observation, policy, ctx, |text| {
                let think_tx = tx.clone();
                let payload = tag_event(json!({"tick": tick, "attempt": attempt, "text": text}));
                async move {
                    let _ = think_tx.send(event("thinking", payload)).await;
                }
            })
            .await
            .map_err(|error| format!("Takeover tick {tick}: {error}"))?;
        attempts += 1;
        rounds += 1;
        usage.accumulate(&decision.usage);
        let _ = send_tagged(
            "usage",
            json!({
                "tick": tick, "attempt": attempt, "prompt_tokens": decision.usage.prompt_tokens,
                "cached_tokens": decision.usage.cached_tokens, "completion_tokens": decision.usage.completion_tokens,
                "cache_hit_rate": decision.usage.cache_hit_rate(), "valid_action": decision.action_error.is_none(),
                "finish_reason": decision.finish_reason,
            }),
        )
        .await;
        let mut update = None;
        let mut ran_pilot = false;
        for action in decision.actions {
            match action {
                McpToolCall::UpdatePolicy(next) => update = Some(next),
                McpToolCall::ComparePilot(args) => {
                    let cmp = match pilot_source {
                        PilotSource::Branch(pomdp) => pomdp.compare_pilot(policy, &args),
                        PilotSource::Live(shared, revision) => {
                            let world = shared.read().await;
                            if world.revision != revision {
                                return Err(revision_error.into());
                            }
                            world.pomdp.compare_pilot(policy, &args)
                        }
                    }
                    .map_err(|error| format!("Pilot failed: {error}"))?;
                    let _ = send_tagged(
                        "tool_call",
                        json!({"tick": tick, "tool": "launch_pilot_experiment", "args": &args, "result": &cmp}),
                    )
                    .await;
                    let mut pilot_event = json!(&cmp);
                    pilot_event["tick"] = json!(tick);
                    pilot_event["attempt"] = json!(attempt);
                    let _ = send_tagged("pilot", pilot_event).await;
                    pilot = Some(cmp);
                    ran_pilot = true;
                }
                McpToolCall::StrategicMemo(args) => {
                    memo_written = true;
                    *strategic_memo = Some(args.note.clone());
                    let _ = send_tagged(
                        "tool_call",
                        json!({"tick": tick, "tool": "StrategicMemo", "args": args}),
                    )
                    .await;
                    let _ = send_tagged(
                        "memo",
                        json!({"tick": tick, "attempt": attempt, "note": args.note}),
                    )
                    .await;
                }
                _ => return Err("Model provider returned an unsupported tool".into()),
            }
        }
        if !ran_pilot && let Some(next) = update {
            break (next, decision.reasoning_tail);
        }
        if let Some(error) = decision.action_error {
            if attempt >= options.max_retries {
                return Err(format!("Takeover tick {tick}, attempt {attempt}: {error}"));
            }
            let error_text = error.to_string();
            let _ = send_tagged(
                "retry",
                json!({"tick": tick, "attempt": attempt, "error": &error_text}),
            )
            .await;
            last_error = Some(error_text);
            last_output = decision.raw_response;
            last_reasoning_tail = if last_output.is_none() || decision.finish_reason == Some("length") {
                decision.reasoning_tail
            } else {
                None
            };
            attempt += 1;
        } else {
            last_error = None;
            last_output = None;
            last_reasoning_tail = None;
        }
    };
    Ok((chosen, attempts, usage, final_rationale))
}

async fn run_takeover(
    shared: &Shared,
    allocator: &OpenAiCompatibleAllocator,
    options: TakeoverOptions,
    tx: &StreamSender,
) -> Result<(), String> {
    let ticks = options.ticks;
    let (mut observation, mut policy, mut revision) = {
        let world = shared.read().await;
        let observation = world
            .latest_obs
            .clone()
            .ok_or("No public observation available")?;
        (observation, world.draft_policy.clone(), world.revision)
    };
    let model = &allocator.model_id;
    let send = |name, value| tx.send(event(name, value));
    let _ = send(
        "started",
        json!({"model": model, "ticks": ticks, "world_tick": observation.tick}),
    )
    .await;
    let mut aggregate = TokenUsage {
        prompt_tokens: Some(0),
        cached_tokens: Some(0),
        completion_tokens: Some(0),
    };
    let mut attempts = 0;
    let mut valid_actions = 0;
    let mut strategic_memo: Option<String> = None;
    let mut decision_history: Vec<TakeoverHistoryTurn> = Vec::new();
    let revision_error =
        "World changed while the model was deciding. Restart takeover from the latest state.";
    for tick in 1..=ticks {
        let should_call_model = (tick - 1) % options.call_interval == 0;
        let (next, tick_rationale) = if should_call_model {
            let (chosen, tick_attempts, tick_usage, rationale) = decide_llm_tick(
                allocator,
                &observation,
                &policy,
                tick,
                options,
                &mut strategic_memo,
                &decision_history,
                PilotSource::Live(shared, revision),
                tx,
                None,
            )
            .await?;
            attempts += tick_attempts;
            aggregate.accumulate(&tick_usage);
            valid_actions += 1;
            (chosen, rationale)
        } else {
            (policy.clone(), None)
        };
        let changes = policy_changes(&policy, &next)?;
        if should_call_model {
            push_history_turn(
                &mut decision_history,
                TakeoverHistoryTurn::from_tick(
                    &observation,
                    &changes,
                    strategic_memo.as_deref(),
                    tick_rationale.as_deref(),
                ),
            );
        }
        let snapshot = {
            let mut world = shared.write().await;
            if tx.is_closed() {
                return Ok(());
            }
            if world.revision != revision {
                return Err(revision_error.into());
            }
            world.commit_ai_tick(next.clone())?;
            observation = world
                .latest_obs
                .clone()
                .ok_or("Applied tick did not produce an observation")?;
            revision = world.revision;
            world.snapshot()
        };
        policy = next;
        if should_call_model {
            let _ = send(
                "tool_call",
                json!({"tick": tick, "tool": "UpdatePolicy", "args": policy}),
            )
            .await;
        }
        let _ = send(
            "policy",
            json!({
                "tick": tick,
                "world_tick": observation.tick,
                "called_model": should_call_model,
                "changes": changes,
                "policy": policy,
                "observation": observation,
                "snapshot": snapshot,
            }),
        )
        .await;
    }
    let _ = send(
        "result",
        json!({
            "model": model, "ticks": ticks, "completed_ticks": ticks, "valid_actions": valid_actions,
            "call_interval": options.call_interval, "attempts": attempts,
            "prompt_tokens": aggregate.prompt_tokens, "cached_tokens": aggregate.cached_tokens,
            "completion_tokens": aggregate.completion_tokens, "cache_hit_rate": aggregate.cache_hit_rate(),
        }),
    )
    .await;
    Ok(())
}

async fn run_custom_arena(
    shared: &Shared,
    competitors: Vec<ResolvedCompetitor>,
    options: TakeoverOptions,
    tx: &StreamSender,
) -> Result<(), String> {
    let ticks = options.ticks;
    let (mut opening_engine, mut opening_pomdp, opening_policy, opening_obs) = {
        let world = shared.read().await;
        let observation = world
            .latest_obs
            .clone()
            .ok_or("No public observation available")?;
        (
            world.engine.fork(),
            world.pomdp.fork(),
            world.draft_policy.clone(),
            observation,
        )
    };
    if options.shock.is_some() && opening_engine.state.active_shock != ExogenousShock::None {
        opening_engine.trigger_shock(ExogenousShock::None, 0);
        opening_pomdp.trigger_shock(ExogenousShock::None, 0);
    }
    let scheduled_shock = options
        .shock
        .filter(|shock| *shock != ExogenousShock::None)
        .map(|shock| {
            let shock_tick = if ticks <= 2 {
                0
            } else {
                (ticks / 4).max(2).min(ticks - 1)
            };
            let duration = 10u64.min((ticks - shock_tick) as u64).max(1);
            (shock, shock_tick, duration)
        });
    let world_seed = opening_engine.state.world_seed;
    let summary_label = competitors
        .iter()
        .map(ResolvedCompetitor::label)
        .collect::<Vec<_>>()
        .join(" vs ");
    let _ = tx
        .send(event(
            "started",
            json!({
                "model": summary_label,
                "ticks": ticks,
                "world_tick": opening_obs.tick,
            }),
        ))
        .await;

    let mut aggregate = TokenUsage {
        prompt_tokens: Some(0),
        cached_tokens: Some(0),
        completion_tokens: Some(0),
    };
    let mut attempts = 0usize;
    let mut valid_actions = 0usize;
    let mut ogas_highs_ticks = 0usize;
    let mut ogas_relaxed_ticks = 0usize;
    let mut results = Vec::with_capacity(competitors.len());

    for (index, competitor) in competitors.into_iter().enumerate() {
        let label = competitor.label().to_owned();
        let kind = competitor.kind_str();
        let reports = match competitor {
            ResolvedCompetitor::Llm { allocator, .. } => {
                let mut engine = opening_engine.fork();
                let mut pomdp = opening_pomdp.fork();
                let mut policy = opening_policy.clone();
                let mut observation = opening_obs.clone();
                let mut strategic_memo: Option<String> = None;
                let mut decision_history: Vec<TakeoverHistoryTurn> = Vec::new();
                let mut branch_reports = Vec::with_capacity(ticks);
                for tick in 1..=ticks {
                    if let Some((shock, start_t, duration)) = scheduled_shock
                        && tick - 1 == start_t
                    {
                        engine.trigger_shock(shock, duration);
                        pomdp.trigger_shock(shock, duration);
                    }
                    let should_call_model = (tick - 1) % options.call_interval == 0;
                    let (next, tick_rationale) = if should_call_model {
                        let (chosen, tick_attempts, tick_usage, rationale) = decide_llm_tick(
                            &allocator,
                            &observation,
                            &policy,
                            tick,
                            options,
                            &mut strategic_memo,
                            &decision_history,
                            PilotSource::Branch(&pomdp),
                            tx,
                            Some((index, &label)),
                        )
                        .await?;
                        attempts += tick_attempts;
                        aggregate.accumulate(&tick_usage);
                        valid_actions += 1;
                        (chosen, rationale)
                    } else {
                        (policy.clone(), None)
                    };
                    let changes = policy_changes(&policy, &next)?;
                    if should_call_model {
                        push_history_turn(
                            &mut decision_history,
                            TakeoverHistoryTurn::from_tick(
                                &observation,
                                &changes,
                                strategic_memo.as_deref(),
                                tick_rationale.as_deref(),
                            ),
                        );
                    }
                    branch_reports.push(
                        engine
                            .step(next.clone())
                            .map_err(|error| error.to_string())?,
                    );
                    observation = pomdp
                        .step_and_observe(next.clone())
                        .map_err(|error| error.to_string())?;
                    policy = next;
                    if should_call_model {
                        let _ = tx
                            .send(event(
                                "tool_call",
                                json!({
                                    "tick": tick,
                                    "competitor_index": index,
                                    "competitor_label": &label,
                                    "tool": "UpdatePolicy",
                                    "args": policy,
                                }),
                            ))
                            .await;
                    }
                    let _ = tx
                        .send(event(
                            "policy",
                            json!({
                                "tick": tick,
                                "world_tick": observation.tick,
                                "competitor_index": index,
                                "competitor_label": &label,
                                "called_model": should_call_model,
                                "changes": changes,
                                "policy": policy,
                                "observation": observation,
                            }),
                        ))
                        .await;
                }
                branch_reports
            }
            ResolvedCompetitor::Ogas { .. } => {
                let engine = opening_engine.fork();
                let pol = opening_policy.clone();
                let (reps, highs, relaxed) = tokio::task::spawn_blocking(move || {
                    run_ogas_branch_with_shock(engine, pol, ticks, scheduled_shock)
                })
                .await
                .map_err(|error| error.to_string())??;
                ogas_highs_ticks = highs;
                ogas_relaxed_ticks = relaxed;
                reps
            }
            ResolvedCompetitor::Market { .. } => {
                let engine = opening_engine.fork();
                let pol = opening_policy.clone();
                tokio::task::spawn_blocking(move || {
                    run_market_branch_with_shock(engine, pol, ticks, scheduled_shock)
                })
                    .await
                    .map_err(|error| error.to_string())??
            }
            ResolvedCompetitor::Angang { .. } => {
                let engine = opening_engine.fork();
                let pol = opening_policy.clone();
                tokio::task::spawn_blocking(move || {
                    run_angang_branch_with_shock(engine, pol, ticks, scheduled_shock)
                })
                    .await
                    .map_err(|error| error.to_string())??
            }
        };
        let scorecard = summarize_reports(&label, world_seed, &reports);
        results.push(json!({
            "id": format!("slot-{index}"),
            "kind": kind,
            "name": label,
            "scorecard": scorecard,
            "reports": reports,
        }));
    }

    let _ = tx
        .send(event(
            "result",
            json!({
                "model": summary_label,
                "ticks": ticks,
                "completed_ticks": ticks,
                "valid_actions": valid_actions,
                "call_interval": options.call_interval,
                "attempts": attempts,
                "prompt_tokens": aggregate.prompt_tokens,
                "cached_tokens": aggregate.cached_tokens,
                "completion_tokens": aggregate.completion_tokens,
                "cache_hit_rate": aggregate.cache_hit_rate(),
                "benchmark": {
                    "competitors": results,
                    "ogas_highs_ticks": ogas_highs_ticks,
                    "ogas_relaxed_ticks": ogas_relaxed_ticks,
                },
            }),
        ))
        .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takeover_options_validate_bounds_and_defaults() {
        let defaults = TakeoverOptions::from_request(&TakeoverRequest {
            ticks: None,
            model: None,
            call_interval: None,
            temperature: None,
            max_tokens: None,
            max_retries: None,
            allow_pilot: None,
            allow_memo: None,
            shock: None,
            competitors: None,
        })
        .unwrap();
        assert_eq!(defaults.ticks, 4);
        assert_eq!(defaults.call_interval, 1);
        assert!((defaults.temperature - 0.2).abs() < 1e-12);
        assert_eq!(defaults.max_tokens, TAKEOVER_OUTPUT_TOKEN_LIMIT);
        assert_eq!(defaults.max_retries, 3);
        assert!(defaults.allow_pilot);
        assert!(defaults.allow_memo);

        let custom = TakeoverOptions::from_request(&TakeoverRequest {
            ticks: Some(36),
            model: None,
            call_interval: Some(3),
            temperature: Some(0.65),
            max_tokens: Some(16384),
            max_retries: Some(2),
            allow_pilot: Some(false),
            allow_memo: Some(true),
            shock: Some(ExogenousShock::EnergyEmbargo),
            competitors: None,
        })
        .unwrap();
        assert_eq!(custom.ticks, 36);
        assert_eq!(custom.call_interval, 3);
        assert_eq!(custom.shock, Some(ExogenousShock::EnergyEmbargo));

        assert!(
            TakeoverOptions::from_request(&TakeoverRequest {
                ticks: Some(61),
                model: None,
                call_interval: None,
                temperature: None,
                max_tokens: None,
                max_retries: None,
                allow_pilot: None,
                allow_memo: None,
                shock: None,
                competitors: None,
            })
            .is_err()
        );
        assert!(
            TakeoverOptions::from_request(&TakeoverRequest {
                ticks: Some(6),
                model: None,
                call_interval: Some(13),
                temperature: Some(2.5),
                max_tokens: None,
                max_retries: None,
                allow_pilot: None,
                allow_memo: None,
                shock: None,
                competitors: None,
            })
            .is_err()
        );
    }

    #[test]
    fn arena_competitor_specs_deserialize_multi_llm_and_baselines() {
        let json = serde_json::json!([
            { "kind": "llm", "provider_id": "provider-0001", "model": "deepseek-chat", "label": "DeepSeek" },
            { "kind": "llm", "provider_id": "provider-0002", "model": "gpt-4o" },
            { "kind": "angang" }
        ]);
        let specs: Vec<ArenaCompetitorSpec> = serde_json::from_value(json).unwrap();
        assert_eq!(specs.len(), 3);
        assert!(matches!(
            &specs[0],
            ArenaCompetitorSpec::Llm { provider_id: Some(p), model: Some(m), label: Some(l) }
                if p == "provider-0001" && m == "deepseek-chat" && l == "DeepSeek"
        ));
        assert!(matches!(&specs[2], ArenaCompetitorSpec::Angang { label: None }));
    }

    #[tokio::test]
    async fn bridge_only_caches_successful_fingerprinted_assets() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("assets")).unwrap();
        std::fs::write(root.path().join("index.html"), "<title>SocioSim</title>").unwrap();
        std::fs::write(root.path().join("assets/main-AB-cD_0e.js"), "").unwrap();
        std::fs::write(root.path().join("assets/main.js"), "").unwrap();
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 0, root.path().to_owned())));
        for (path, status, cache) in [
            ("/assets/main-AB-cD_0e.js?v=1", StatusCode::OK, "public, max-age=31536000, immutable"),
            ("/assets/main.js", StatusCode::OK, "no-store"),
            ("/assets/other-AB-cD_0e.js", StatusCode::NOT_FOUND, "no-store"),
            ("/", StatusCode::OK, "no-store"),
            ("/api/state", StatusCode::OK, "no-store"),
        ] {
            let response = bridge(
                State(shared.clone()),
                Method::GET,
                path.parse().unwrap(),
                HeaderMap::new(),
                Bytes::new(),
            )
            .await;
            assert_eq!(response.status(), status, "{path}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], cache, "{path}");
        }
    }
}
