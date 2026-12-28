//! Axum access layer. Handlers stay free of financial calculations.

#![forbid(unsafe_code)]

use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

/// Loopback-only bind host. Non-loopback addresses are rejected.
pub const BIND_HOST: &str = "127.0.0.1";
/// Local development port from the architecture baseline.
pub const BIND_PORT: u16 = 38421;

pub const CACHE_CONTROL_NO_STORE: &str = "no-store, no-cache, must-revalidate";

#[derive(Clone, Default)]
pub struct AppState;

#[derive(Debug, Serialize)]
struct HealthBody {
    status: &'static str,
}

pub fn app() -> Router {
    Router::new()
        .route("/api/v1/health", get(health))
        .with_state(AppState)
}

async fn health(State(_state): State<AppState>) -> Response {
    let mut response = (StatusCode::OK, Json(HealthBody { status: "ok" })).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(CACHE_CONTROL_NO_STORE),
    );
    headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    response
}

pub fn bind_addr() -> std::net::SocketAddr {
    std::net::SocketAddr::from(([127, 0, 0, 1], BIND_PORT))
}

/// Force the access-layer crate to link every library crate in the workspace DAG.
pub fn workspace_crates_linked() -> bool {
    bill_redaction::crate_ready()
        && bill_parser::crate_ready()
        && bill_playbook::crate_ready()
        && bill_export::export_with_gate(false).is_ok()
        && bill_runtime::RuntimeVisionClient::new().is_ok()
        && bill_domain::CurrencyCode::CNY.minor_unit_scale() == 2
}
