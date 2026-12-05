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
        let mut months: Vec<_> = state
            .engine
            .debug_log()
            .iter()
            .rev()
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
            available_months: state
                .engine
                .debug_log()
                .iter()
                .filter(|row| row.m1.is_some())
                .count(),
            month_limit,
            sector_order: SectorId::ALL,
            months,
        }
    };
    (
        [
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"sociosim-monthly-m1-v1.json\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Json(bundle),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle_route;
    use axum::{body, http::StatusCode};
    use serde_json::Value;

    #[tokio::test]
    async fn m1_audit_exports_a_bounded_exact_window_from_the_live_world() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 1, "web".into())));
        let disabled = handle_route(
            "POST",
            "/api/debug/logging",
            br#"{"enabled":false}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(disabled.status, StatusCode::OK);
        let empty = download(State(shared.clone()), Query(BundleQuery { months: None })).await;
        let empty: Value =
            serde_json::from_slice(&body::to_bytes(empty.into_body(), 16_384).await.unwrap())
                .unwrap();
        assert_eq!(empty["enabled"], false);
        assert_eq!(empty["available_months"], 0);

        let enabled = handle_route(
            "POST",
            "/api/debug/logging",
            br#"{"enabled":true}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(enabled.status, StatusCode::OK);
        let stepped = handle_route("POST", "/api/step", br#"{"ticks":3}"#, shared.clone()).await;
        assert_eq!(stepped.status, StatusCode::OK);
        let response = download(
            State(shared.clone()),
            Query(BundleQuery { months: Some(2) }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert!(
            response.headers()[header::CONTENT_DISPOSITION]
                .to_str()
                .unwrap()
                .starts_with("attachment;")
        );
        let bundle: Value =
            serde_json::from_slice(&body::to_bytes(response.into_body(), 16_384).await.unwrap())
                .unwrap();
        assert_eq!(bundle["schema"], "sociosim.monthly_m1.v1");
        assert_eq!(bundle["available_months"], 3);
        assert_eq!(bundle["current_tick"], 4);
        let months = bundle["months"].as_array().unwrap();
        assert_eq!(months.len(), 2);
        assert_eq!(months[0]["tick"], 3);
        assert_eq!(months[1]["tick"], 4);
        let read_raw = |value: &Value| value.as_str().unwrap().parse::<i128>().unwrap();
        for month in months {
            let reconciliation = &month["reconciliation"];
            let sources = reconciliation["sources_raw"].as_object().unwrap();
            let explained: i128 = sources.values().map(read_raw).sum();
            let change =
                read_raw(&reconciliation["closing_raw"]) - read_raw(&reconciliation["opening_raw"]);
            assert_eq!(change, read_raw(&reconciliation["change_raw"]));
            assert_eq!(change, explained);
            assert_eq!(reconciliation["unexplained_residual_raw"], "0");
            assert_eq!(
                read_raw(&reconciliation["private_m1_closing_raw"])
                    + read_raw(&reconciliation["treasury_tga_closing_raw"]),
                read_raw(&reconciliation["closing_raw"])
            );
            assert!(reconciliation["net_gov_bond_issuance_raw"].as_str().is_some());
            assert_eq!(month["net_financial_assets_raw"], "0");
            assert!(read_raw(&sources["commercial_bank_interest_and_fees"]) < 0);
        }
        assert_eq!(
            months[0]["reconciliation"]["closing_raw"],
            months[1]["reconciliation"]["opening_raw"]
        );
        let live = shared.read().await;
        let report = live.report_history.last().unwrap();
        let latest = &months[1];
        let assert_number = |value: &Value, expected: f64| {
            let observed = value.as_f64().unwrap();
            assert!((observed - expected).abs() <= 1e-12 * expected.abs().max(1.0));
        };
        assert_number(&latest["real_gdp"], report.real_gdp);
        assert_number(&latest["cpi"], report.cpi);
        assert_number(&latest["shortage_ratio"], report.shortage_ratio);
        assert_number(&latest["employment_rate"], 1.0 - report.unemployment_rate);
        for s in 0..NUM_SECTORS {
            assert_number(
                &latest["realized_output_by_sector"][s],
                live.engine.state.outputs[s],
            );
            assert_number(
                &latest["final_demand_by_sector"][s],
                live.engine.state.demand[s],
            );
        }
        assert_eq!(
            read_raw(&latest["reconciliation"]["closing_raw"]),
            live.engine.state.ledger.total_money_supply_m1().raw(),
        );
        assert!(
            serde_json::to_value(&live.engine.debug_log()[0])
                .unwrap()
                .get("m1")
                .is_none()
        );
    }
}
