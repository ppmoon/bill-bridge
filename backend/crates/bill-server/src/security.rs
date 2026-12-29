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
    if let Err(err) = check_host(
        request.headers(),
        state.bind_port,
        state.allow_any_loopback_port,
        &state.allowed_hosts,
    ) {
        return err.into_response();
    }
    if let Err(err) = check_origin(
        request.method(),
        request.headers(),
        state.bind_port,
        state.allow_any_loopback_port,
        &state.allowed_hosts,
    ) {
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

fn check_host(
    headers: &HeaderMap,
    bind_port: u16,
    allow_any_loopback_port: bool,
    allowed_hosts: &[String],
) -> Result<(), ApiError> {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(ApiError::forbidden_origin)?;
    if host_allowed(host, bind_port, allow_any_loopback_port, allowed_hosts) {
        Ok(())
    } else {
        Err(ApiError::forbidden_origin())
    }
}

fn check_origin(
    method: &Method,
    headers: &HeaderMap,
    bind_port: u16,
    allow_any_loopback_port: bool,
    allowed_hosts: &[String],
) -> Result<(), ApiError> {
    let mutating = matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(origin) => {
            if origin_allowed(origin, bind_port, allow_any_loopback_port, allowed_hosts) {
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

fn host_allowed(
    host: &str,
    bind_port: u16,
    allow_any_loopback_port: bool,
    allowed_hosts: &[String],
) -> bool {
    let host = host.trim();
    matches_allowed_host(host, bind_port, allow_any_loopback_port, allowed_hosts)
}

fn origin_allowed(
    origin: &str,
    bind_port: u16,
    allow_any_loopback_port: bool,
    allowed_hosts: &[String],
) -> bool {
    let origin = origin.trim();
    let Some(rest) = origin.strip_prefix("http://") else {
        return false;
    };
    matches_allowed_host(rest, bind_port, allow_any_loopback_port, allowed_hosts)
}

fn matches_allowed_host(
    value: &str,
    bind_port: u16,
    allow_any_loopback_port: bool,
    allowed_hosts: &[String],
) -> bool {
    let (name, port) = split_host_port(value);
    let name_ok = is_loopback_name(name)
        || allowed_hosts
            .iter()
            .any(|allowed| name.eq_ignore_ascii_case(allowed));
    if !name_ok {
        return false;
    }
    match port {
        None => true,
        Some(_) if allow_any_loopback_port => true,
        Some(p) => p == bind_port || p == 5173 || p == 4173,
    }
}

fn is_loopback_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("127.0.0.1") || name.eq_ignore_ascii_case("localhost")
}

/// Parse an extra Host/Origin name. Accepts a hostname or IPv4 address without scheme, path, port, or whitespace.
pub fn parse_allowed_host(value: &str) -> Result<String, String> {
    if value.is_empty() {
        return Err("allowed host must not be empty".to_string());
    }
    if value.chars().any(char::is_whitespace) {
        return Err("allowed host must not contain whitespace".to_string());
    }
    if value.contains("://") {
        return Err("allowed host must not include a scheme".to_string());
    }
    if value.contains('/') {
        return Err("allowed host must not include a path".to_string());
    }
    if value.contains(':') {
        return Err("allowed host must be a hostname or IPv4 address without a port".to_string());
    }
    if value.parse::<std::net::Ipv4Addr>().is_ok() || is_hostname(value) {
        Ok(value.to_string())
    } else {
        Err("allowed host must be a hostname or IPv4 address".to_string())
    }
}

fn is_hostname(value: &str) -> bool {
    if value.len() > 253 {
        return false;
    }
    value.split('.').all(|label| {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return false;
        }
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if !first.is_ascii_alphanumeric() || !last.is_ascii_alphanumeric() {
            return false;
        }
        bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-')
    })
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

#[cfg(test)]
mod tests {
    use super::{host_allowed, origin_allowed, parse_allowed_host};

    const BIND_PORT: u16 = 8765;

    fn no_extra() -> &'static [String] {
        &[]
    }

    fn extra_hosts() -> Vec<String> {
        vec!["192.168.50.221".to_string(), "n100".to_string()]
    }

    #[test]
    fn default_mode_accepts_bind_and_dev_ports_only() {
        assert!(host_allowed("127.0.0.1:8765", BIND_PORT, false, no_extra()));
        assert!(host_allowed("localhost:8765", BIND_PORT, false, no_extra()));
        assert!(host_allowed("127.0.0.1:5173", BIND_PORT, false, no_extra()));
        assert!(host_allowed("localhost:4173", BIND_PORT, false, no_extra()));
        assert!(host_allowed("127.0.0.1", BIND_PORT, false, no_extra()));
        assert!(!host_allowed(
            "127.0.0.1:18765",
            BIND_PORT,
            false,
            no_extra()
        ));
        assert!(!host_allowed(
            "localhost:18765",
            BIND_PORT,
            false,
            no_extra()
        ));
        assert!(origin_allowed(
            "http://127.0.0.1:8765",
            BIND_PORT,
            false,
            no_extra()
        ));
        assert!(origin_allowed(
            "http://localhost:5173",
            BIND_PORT,
            false,
            no_extra()
        ));
        assert!(!origin_allowed(
            "http://127.0.0.1:18765",
            BIND_PORT,
            false,
            no_extra()
        ));
    }

    #[test]
    fn default_mode_rejects_non_loopback_hosts() {
        assert!(!host_allowed("evil.com", BIND_PORT, false, no_extra()));
        assert!(!host_allowed("evil.com:8765", BIND_PORT, false, no_extra()));
        assert!(!host_allowed(
            "192.168.1.10:8765",
            BIND_PORT,
            false,
            no_extra()
        ));
        assert!(!host_allowed(
            "192.168.50.221:8765",
            BIND_PORT,
            false,
            no_extra()
        ));
        assert!(!host_allowed("n100:8765", BIND_PORT, false, no_extra()));
        assert!(!host_allowed("0.0.0.0:8765", BIND_PORT, false, no_extra()));
        assert!(!origin_allowed(
            "http://evil.com:8765",
            BIND_PORT,
            false,
            no_extra()
        ));
        assert!(!origin_allowed(
            "http://192.168.50.221:8765",
            BIND_PORT,
            false,
            no_extra()
        ));
        assert!(!origin_allowed(
            "https://127.0.0.1:8765",
            BIND_PORT,
            false,
            no_extra()
        ));
    }

    #[test]
    fn any_loopback_port_mode_accepts_ssh_tunnel_ports() {
        assert!(host_allowed("127.0.0.1:18765", BIND_PORT, true, no_extra()));
        assert!(host_allowed("localhost:18765", BIND_PORT, true, no_extra()));
        assert!(host_allowed("127.0.0.1:8765", BIND_PORT, true, no_extra()));
        assert!(host_allowed("localhost", BIND_PORT, true, no_extra()));
        assert!(origin_allowed(
            "http://127.0.0.1:18765",
            BIND_PORT,
            true,
            no_extra()
        ));
        assert!(origin_allowed(
            "http://localhost:9999",
            BIND_PORT,
            true,
            no_extra()
        ));
    }

    #[test]
    fn any_loopback_port_mode_still_rejects_non_loopback_hosts() {
        assert!(!host_allowed("evil.com", BIND_PORT, true, no_extra()));
        assert!(!host_allowed("evil.com:18765", BIND_PORT, true, no_extra()));
        assert!(!host_allowed(
            "192.168.1.10:18765",
            BIND_PORT,
            true,
            no_extra()
        ));
        assert!(!host_allowed(
            "192.168.50.221:8765",
            BIND_PORT,
            true,
            no_extra()
        ));
        assert!(!host_allowed("0.0.0.0:8765", BIND_PORT, true, no_extra()));
        assert!(!host_allowed(
            "bill-bridge.bill-bridge.svc:8765",
            BIND_PORT,
            true,
            no_extra()
        ));
        assert!(!origin_allowed(
            "http://evil.com:18765",
            BIND_PORT,
            true,
            no_extra()
        ));
        assert!(!origin_allowed(
            "http://10.0.0.8:18765",
            BIND_PORT,
            true,
            no_extra()
        ));
        assert!(!origin_allowed(
            "https://127.0.0.1:18765",
            BIND_PORT,
            true,
            no_extra()
        ));
        assert!(!origin_allowed(
            "https://localhost:18765",
            BIND_PORT,
            true,
            no_extra()
        ));
    }

    #[test]
    fn extra_allowed_hosts_accept_lan_names_and_reject_unrelated_hosts() {
        let extra = extra_hosts();
        assert!(host_allowed(
            "192.168.50.221:8765",
            BIND_PORT,
            false,
            &extra
        ));
        assert!(host_allowed("n100:8765", BIND_PORT, false, &extra));
        assert!(host_allowed("N100:8765", BIND_PORT, false, &extra));
        assert!(host_allowed("192.168.50.221", BIND_PORT, false, &extra));
        assert!(host_allowed("n100:5173", BIND_PORT, false, &extra));
        assert!(!host_allowed(
            "192.168.50.221:18765",
            BIND_PORT,
            false,
            &extra
        ));
        assert!(!host_allowed("evil.example.com", BIND_PORT, false, &extra));
        assert!(!host_allowed(
            "evil.example.com:8765",
            BIND_PORT,
            false,
            &extra
        ));
        assert!(origin_allowed(
            "http://192.168.50.221:8765",
            BIND_PORT,
            false,
            &extra
        ));
        assert!(origin_allowed("http://n100:8765", BIND_PORT, false, &extra));
        assert!(!origin_allowed(
            "http://evil.example.com:8765",
            BIND_PORT,
            false,
            &extra
        ));
        assert!(!origin_allowed(
            "https://192.168.50.221:8765",
            BIND_PORT,
            false,
            &extra
        ));
    }

    #[test]
    fn extra_allowed_hosts_follow_any_port_flag() {
        let extra = extra_hosts();
        assert!(host_allowed(
            "192.168.50.221:18765",
            BIND_PORT,
            true,
            &extra
        ));
        assert!(host_allowed("n100:9999", BIND_PORT, true, &extra));
        assert!(origin_allowed(
            "http://192.168.50.221:18765",
            BIND_PORT,
            true,
            &extra
        ));
        assert!(!host_allowed(
            "evil.example.com:18765",
            BIND_PORT,
            true,
            &extra
        ));
    }

    #[test]
    fn parse_allowed_host_accepts_hostname_and_ipv4() {
        assert_eq!(
            parse_allowed_host("192.168.50.221").unwrap(),
            "192.168.50.221"
        );
        assert_eq!(parse_allowed_host("n100").unwrap(), "n100");
        assert_eq!(parse_allowed_host("n100.local").unwrap(), "n100.local");
    }

    #[test]
    fn parse_allowed_host_rejects_scheme_path_whitespace_and_port() {
        assert!(parse_allowed_host("http://192.168.50.221").is_err());
        assert!(parse_allowed_host("192.168.50.221/ui").is_err());
        assert!(parse_allowed_host("192.168.50.221 ").is_err());
        assert!(parse_allowed_host(" n100").is_err());
        assert!(parse_allowed_host("n100:8765").is_err());
        assert!(parse_allowed_host("").is_err());
    }
}
