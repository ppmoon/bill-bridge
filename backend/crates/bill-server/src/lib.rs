//! Axum access layer. Handlers stay free of financial calculations.

#![forbid(unsafe_code)]

mod dto;
mod error;
mod security;

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use bill_domain::SessionId;
use bill_runtime::RuntimeHandle;
use serde::Serialize;
use uuid::Uuid;

pub use dto::{DateProbeDto, SessionCreatedDto, SessionOverviewDto};
pub use error::{ApiError, ApiErrorBody, ApiErrorEnvelope};
pub use security::{generate_api_token, MAX_BODY_BYTES, TOKEN_HEADER};

/// Loopback-only bind host. Non-loopback addresses are rejected.
pub const BIND_HOST: &str = "127.0.0.1";
/// Local development port from the architecture baseline.
pub const BIND_PORT: u16 = 38421;

pub const CACHE_CONTROL_NO_STORE: &str = "no-store, no-cache, must-revalidate";

#[derive(Clone)]
pub struct AppState {
    pub api_token: String,
    pub bind_port: u16,
    pub max_body_bytes: usize,
    pub runtime: RuntimeHandle,
}

impl AppState {
    pub fn new(api_token: String) -> Self {
        Self {
            api_token,
            bind_port: BIND_PORT,
            max_body_bytes: MAX_BODY_BYTES,
            runtime: RuntimeHandle::new().expect("egress guard"),
        }
    }

    pub fn for_test(api_token: impl Into<String>) -> Self {
        Self {
            api_token: api_token.into(),
            bind_port: BIND_PORT,
            max_body_bytes: MAX_BODY_BYTES,
            runtime: RuntimeHandle::new().expect("egress guard"),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(generate_api_token())
    }
}

#[derive(Debug, Serialize)]
struct HealthBody {
    status: &'static str,
}

pub fn app() -> Router {
    app_with_state(AppState::default())
}

pub fn app_with_state(state: AppState) -> Router {
    let max_body = state.max_body_bytes;
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/sessions", post(create_session))
        .route(
            "/api/v1/sessions/:id",
            get(get_session).delete(delete_session),
        )
        .route("/api/v1/dates/parse", post(parse_date))
        .layer(DefaultBodyLimit::max(max_body))
        .layer(middleware::from_fn(security::payload_too_large_middleware))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security::security_middleware,
        ))
        .layer(middleware::from_fn(security::cache_control_middleware))
        .with_state(state)
}

async fn health(State(_state): State<AppState>) -> Response {
    (StatusCode::OK, Json(HealthBody { status: "ok" })).into_response()
}

async fn create_session(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let (session_id, session_revision) = state
        .runtime
        .store
        .create_session()
        .await
        .map_err(ApiError::from)?;
    Ok((
        StatusCode::CREATED,
        Json(SessionCreatedDto {
            session_id,
            session_revision,
        }),
    ))
}

async fn get_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<SessionOverviewDto>, ApiError> {
    let session_id = parse_session_id(&id)?;
    let handle = state
        .runtime
        .store
        .get(session_id)
        .await
        .map_err(ApiError::from)?;
    let runtime = handle.lock().await;
    Ok(Json(SessionOverviewDto {
        session_id: runtime.id,
        session_revision: runtime.session_revision,
        created_at_utc: runtime.created_at_utc.clone(),
    }))
}

async fn delete_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let session_id = parse_session_id(&id)?;
    state
        .runtime
        .store
        .delete_session(session_id)
        .await
        .map_err(ApiError::from)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn parse_date(
    payload: Result<Json<DateProbeDto>, JsonRejection>,
) -> Result<Json<DateProbeDto>, ApiError> {
    match payload {
        Ok(Json(dto)) => Ok(Json(dto)),
        Err(err) => {
            if let Some(mapped) = error::map_date_rejection(&err.body_text()) {
                Err(mapped)
            } else {
                Err(ApiError::bad_request(err.body_text()))
            }
        }
    }
}

fn parse_session_id(raw: &str) -> Result<SessionId, ApiError> {
    Uuid::parse_str(raw).map_err(|_| ApiError::bad_request("session id must be a UUID"))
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
