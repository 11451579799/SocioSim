use super::WebAppState;
use axum::Json;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use sim_core::engine::M1DebugMonth;
use sim_core::{NUM_SECTORS, SectorId};
use std::sync::Arc;
use tokio::sync::RwLock;

const DEFAULT_MONTHS: usize = 24;
const MAX_MONTHS: usize = 240;

#[derive(Deserialize)]
pub(super) struct BundleQuery {
    months: Option<usize>,
}

#[derive(Serialize)]
struct Bundle {
    schema: &'static str,
    raw_money_scale: i128,
    world_seed: u64,
    current_tick: u64,
    enabled: bool,
    available_months: usize,
    month_limit: usize,
    sector_order: [SectorId; NUM_SECTORS],
    months: Vec<Month>,
}

#[derive(Serialize)]
struct Month {
    tick: u64,
    real_gdp: f64,
    nominal_gdp: f64,
    cpi: f64,
    employment_rate: f64,
    net_financial_assets_raw: String,
    #[serde(flatten)]
    m1: M1DebugMonth,
}

pub(super) async fn download(
    State(shared): State<Arc<RwLock<WebAppState>>>,
    Query(query): Query<BundleQuery>,
) -> Response {
    let month_limit = query.months.unwrap_or(DEFAULT_MONTHS).clamp(1, MAX_MONTHS);
    let bundle = {
        let state = shared.read().await;
        let mut months: Vec<_> = state.engine.debug_log().iter().rev()
            .filter_map(|row| row.m1.as_ref().map(|m1| (row, m1)))
            .take(month_limit)
            .map(|(row, m1)| Month {
                tick: row.tick,
                real_gdp: row.real_gdp,
                nominal_gdp: row.nominal_gdp,
                cpi: row.cpi,
                employment_rate: 1.0 - m1.unemployment_rate,
                net_financial_assets_raw: row.net_financial_assets_raw.clone(),
                m1: m1.clone(),
            })
            .collect();
        months.reverse();
        Bundle {
            schema: "sociosim.monthly_m1.v1",
            raw_money_scale: sim_core::MONEY_SCALE,
            world_seed: state.engine.state.world_seed,
            current_tick: state.engine.state.tick,
            enabled: state.debug_logging_enabled,
            available_months: state.engine.debug_log().iter().filter(|row| row.m1.is_some()).count(),
            month_limit,
            sector_order: SectorId::ALL,
            months,
        }
    };
    (
        [
            (header::CONTENT_DISPOSITION, "attachment; filename=\"sociosim-monthly-m1-v1.json\""),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Json(bundle),
    )
        .into_response()
}
