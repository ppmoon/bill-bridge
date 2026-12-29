use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use subtle::ConstantTimeEq;

use crate::error::ApiError;
use crate::AppState;

pub const TOKEN_HEADER: &str = "x-billbridge-token";
pub const MAX_BODY_BYTES: usize = 50 * 1024 * 1024;
/// Strict local SPA policy. `worker-src` / `wasm-unsafe-eval` keep the bundled PDF.js worker local.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; connect-src 'self'; worker-src 'self' blob:; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";

pub async fn security_middleware(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if let Err(err) = check_host(request.headers(), state.bind_port) {
        return err.into_response();
    }
    if let Err(err) = check_origin(request.method(), request.headers(), state.bind_port) {
        return err.into_response();
    }
    if request.uri().path().starts_with("/api/v1") {
        if let Err(err) = check_token(request.headers(), &state.api_token) {
            return err.into_response();
        }
    }
    if let Some(len) = content_length(request.headers()) {
        if len > state.max_body_bytes {
            return ApiError::payload_too_large().into_response();
        }
    }
    next.run(request).await
}

pub async fn csp_middleware(request: Request<Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        header::HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    response
}

pub async fn cache_control_middleware(request: Request<Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static(crate::CACHE_CONTROL_NO_STORE),
    );
    headers.insert(header::PRAGMA, header::HeaderValue::from_static("no-cache"));
    response
}

pub async fn payload_too_large_middleware(request: Request<Body>, next: Next) -> Response {
    let response = next.run(request).await;
    if response.status() == StatusCode::PAYLOAD_TOO_LARGE {
        let already_json = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/json"));
        if !already_json {
            return ApiError::payload_too_large().into_response();
        }
    }
    response
}

fn check_host(headers: &HeaderMap, bind_port: u16) -> Result<(), ApiError> {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(ApiError::forbidden_origin)?;
    if host_allowed(host, bind_port) {
        Ok(())
    } else {
        Err(ApiError::forbidden_origin())
    }
}

fn check_origin(method: &Method, headers: &HeaderMap, bind_port: u16) -> Result<(), ApiError> {
    let mutating = matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(origin) => {
            if origin_allowed(origin, bind_port) {
                Ok(())
            } else {
                Err(ApiError::forbidden_origin())
            }
        }
        None if mutating => Err(ApiError::forbidden_origin()),
        None => Ok(()),
    }
}

fn check_token(headers: &HeaderMap, expected: &str) -> Result<(), ApiError> {
    let provided = headers
        .get(TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if tokens_equal(provided, expected) {
        Ok(())
    } else {
        Err(ApiError::invalid_token())
    }
}

fn tokens_equal(provided: &str, expected: &str) -> bool {
    if provided.len() != expected.len() {
        return false;
    }
    provided.as_bytes().ct_eq(expected.as_bytes()).into()
}

fn host_allowed(host: &str, bind_port: u16) -> bool {
    let host = host.trim();
    matches_loopback_host(host, bind_port)
}

fn origin_allowed(origin: &str, bind_port: u16) -> bool {
    let origin = origin.trim();
    let Some(rest) = origin.strip_prefix("http://") else {
        return false;
    };
    matches_loopback_host(rest, bind_port)
}

fn matches_loopback_host(value: &str, bind_port: u16) -> bool {
    let (name, port) = split_host_port(value);
    let name_ok = name.eq_ignore_ascii_case("127.0.0.1") || name.eq_ignore_ascii_case("localhost");
    if !name_ok {
        return false;
    }
    match port {
        None => true,
        Some(p) => p == bind_port || p == 5173 || p == 4173,
    }
}

fn split_host_port(value: &str) -> (&str, Option<u16>) {
    if let Some((name, port)) = value.rsplit_once(':') {
        if !name.contains(':') {
            if let Ok(parsed) = port.parse::<u16>() {
                return (name, Some(parsed));
            }
        }
    }
    (value, None)
}

fn content_length(headers: &HeaderMap) -> Option<usize> {
    headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
}

pub fn generate_api_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).expect("os rng for 256-bit local token");
    hex::encode(bytes)
}
