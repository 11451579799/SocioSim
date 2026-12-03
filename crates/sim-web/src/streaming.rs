use super::provider::ProviderUpdate;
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
use sim_ai::{DecisionContext, LiveArenaBaselines, OpenAiCompatibleAllocator, TokenUsage, validate_provider_model};
use sim_core::PolicyPrimitives;
use sim_core::meso::{MesoContext, MesoRequest, run_meso_experiment_with_context};
use sim_pomdp::{McpToolCall, PilotComparison};
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use tokio_stream::wrappers::ReceiverStream;

type Shared = Arc<RwLock<WebAppState>>;
type StreamSender = mpsc::Sender<Result<Event, Infallible>>;

pub fn router(shared: Shared) -> Router {
    Router::new()
        .route("/api/meso/stream", post(meso_stream))
        .route("/api/debug/bundle", get(super::debug_bundle::download))
        .route(
            "/api/ai/provider",
            get(provider_status).post(update_provider),
        )
        .route("/api/ai/takeover/stream", post(takeover_stream))
        .route("/api/ai/arena/stream", post(takeover_stream))
        .fallback(bridge)
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .with_state(shared)
}

fn into_response(reply: HttpReply) -> Response {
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
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if method == Method::POST
        && uri.path() == "/api/llm/decide"
        && !local_model_origin_allowed(&headers)
    {
        return model_origin_forbidden();
    }
    let path = uri
        .path_and_query()
        .map_or(uri.path(), |value| value.as_str());
    into_response(handle_route(method.as_str(), path, &body, shared).await)
}

fn event(name: &str, value: impl Serialize) -> Result<Event, Infallible> {
    Ok(match Event::default().event(name).json_data(value) {
        Ok(event) => event,
        Err(_) => Event::default()
            .event("error")
            .data(r#"{"error":"Cannot serialize stream event"}"#),
    })
}

fn stream(rx: mpsc::Receiver<Result<Event, Infallible>>) -> Response {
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

#[derive(Deserialize)]
struct TakeoverRequest {
    ticks: Option<usize>,
    model: Option<String>,
}

// A browser can access model operations only from the same local workbench origin.
fn local_model_origin_allowed(headers: &HeaderMap) -> bool {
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

fn model_origin_forbidden() -> Response {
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
    let ticks = request.ticks.unwrap_or(4);
    if !(1..=24).contains(&ticks) {
        return into_response(err_response(
            StatusCode::BAD_REQUEST,
            "ticks must be between 1 and 24",
        ));
    }
    if let Some(model) = &request.model
        && let Err(error) = validate_provider_model(model)
    {
        return into_response(err_response(StatusCode::BAD_REQUEST, error));
    }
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
            result = run_takeover(&shared, &allocator, ticks, &tx, uri.path() == "/api/ai/arena/stream") => result,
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

async fn run_takeover(
    shared: &Shared,
    allocator: &OpenAiCompatibleAllocator,
    ticks: usize,
    tx: &StreamSender,
    arena: bool,
) -> Result<(), String> {
    let (mut observation, mut policy, mut revision, mut branch) = {
        let world = shared.read().await;
        let observation = world
            .latest_obs
            .clone()
            .ok_or("No public observation available")?;
        let branch = arena.then(|| (world.engine.fork(), world.pomdp.fork()));
        (observation, world.draft_policy.clone(), world.revision, branch)
    };
    let baseline_opening = branch.as_ref().map(|(engine, _)| (engine.fork(), policy.clone()));
    let mut ai_reports = Vec::new();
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
    let mut strategic_memo: Option<String> = None;
    let revision_error =
        "World changed while the model was deciding. Restart takeover from the latest state.";
    for tick in 1..=ticks {
        let mut attempt = 1;
        let mut rounds = 0;
        let mut pilot: Option<PilotComparison> = None;
        let mut memo_written = false;
        let next = loop {
            let ctx = DecisionContext {
                opening_tick: tick == 1,
                previous_call_failed: attempt > 1,
                repair_required: attempt >= 3 || rounds >= 3,
                pilot: pilot.as_ref(),
                memo_written,
                strategic_memo: strategic_memo.as_deref(),
            };
            let decision = allocator
                .decide(&observation, &policy, ctx, |text| async move {
                    let _ = send(
                        "thinking",
                        json!({"tick": tick, "attempt": attempt, "text": text}),
                    )
                    .await;
                })
                .await
                .map_err(|error| format!("Takeover tick {tick}: {error}"))?;
            attempts += 1;
            rounds += 1;
            aggregate.accumulate(&decision.usage);
            let _ = send("usage", json!({
                "tick": tick, "attempt": attempt, "prompt_tokens": decision.usage.prompt_tokens,
                "cached_tokens": decision.usage.cached_tokens, "completion_tokens": decision.usage.completion_tokens,
                "cache_hit_rate": decision.usage.cache_hit_rate(), "valid_action": decision.action_error.is_none(),
                "finish_reason": decision.finish_reason,
            })).await;
            let mut update = None;
            let mut ran_pilot = false;
            for action in decision.actions {
                match action {
                    McpToolCall::UpdatePolicy(next) => update = Some(next),
                    McpToolCall::ComparePilot(args) => {
                        let cmp = if let Some((_, pomdp)) = &branch {
                            pomdp.compare_pilot(&policy, &args)
                        } else {
                            let world = shared.read().await;
                            if world.revision != revision {
                                return Err(revision_error.into());
                            }
                            world.pomdp.compare_pilot(&policy, &args)
                        }.map_err(|error| format!("Pilot failed: {error}"))?;
                        let _ = send(
                            "tool_call",
                            json!({"tick": tick, "tool": "launch_pilot_experiment", "args": &args, "result": &cmp}),
                        )
                        .await;
                        let mut pilot_event = json!(&cmp);
                        pilot_event["tick"] = json!(tick);
                        pilot_event["attempt"] = json!(attempt);
                        let _ = send("pilot", pilot_event).await;
                        pilot = Some(cmp);
                        ran_pilot = true;
                    }
                    McpToolCall::StrategicMemo(args) => {
                        memo_written = true;
                        strategic_memo = Some(args.note.clone());
                        let _ = send(
                            "tool_call",
                            json!({"tick": tick, "tool": "StrategicMemo", "args": args}),
                        )
                        .await;
                        let _ = send("memo", json!({"tick": tick, "attempt": attempt, "note": args.note})).await;
                    }
                    _ => return Err("Model provider returned an unsupported tool".into()),
                }
            }
            // An update submitted alongside a pilot was drafted before seeing its result.
            if !ran_pilot && let Some(next) = update {
                break next;
            }
            if let Some(error) = decision.action_error {
                if attempt >= 3 {
                    return Err(format!("Takeover tick {tick}, attempt {attempt}: {error}"));
                }
                let _ = send(
                    "retry",
                    json!({"tick": tick, "attempt": attempt, "error": error.to_string()}),
                )
                .await;
                attempt += 1;
            }
        };
        let changes = policy_changes(&policy, &next)?;
        let snapshot = if let Some((engine, pomdp)) = &mut branch {
            ai_reports.push(engine.step(next.clone()).map_err(|error| error.to_string())?);
            observation = pomdp.step_and_observe(next.clone()).map_err(|error| error.to_string())?;
            None
        } else {
            let mut world = shared.write().await;
            if tx.is_closed() {
                return Ok(());
            }
            if world.revision != revision {
                return Err(revision_error.into());
            }
            world.commit_ai_tick(next.clone())?;
            observation = world.latest_obs.clone().ok_or("Applied tick did not produce an observation")?;
            revision = world.revision;
            Some(world.snapshot())
        };
        policy = next;
        let _ = send(
            "tool_call",
            json!({"tick": tick, "tool": "UpdatePolicy", "args": policy}),
        )
        .await;
        let mut update = json!({"tick": tick, "world_tick": observation.tick, "changes": changes, "policy": policy, "observation": observation});
        if let Some(snapshot) = snapshot {
            update["snapshot"] = json!(snapshot);
        }
        let _ = send("policy", update).await;
    }
    let mut result = json!({
        "model": model, "ticks": ticks, "completed_ticks": ticks, "valid_actions": ticks, "attempts": attempts,
        "prompt_tokens": aggregate.prompt_tokens, "cached_tokens": aggregate.cached_tokens,
        "completion_tokens": aggregate.completion_tokens, "cache_hit_rate": aggregate.cache_hit_rate(),
    });
    if let Some((opening, opening_policy)) = baseline_opening {
        let baselines = tokio::task::spawn_blocking(move || LiveArenaBaselines::run_with_policy(opening, opening_policy, ticks))
            .await.map_err(|error| error.to_string())??;
        result["benchmark"] = json!(baselines.with_ai(model, ai_reports));
    }
    let _ = send("result", result).await;
    Ok(())
}
