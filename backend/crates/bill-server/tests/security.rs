use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use bill_server::{app_with_state, AppState, CACHE_CONTROL_NO_STORE};
use serde_json::Value;
use tower::ServiceExt;

const TOKEN: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn app() -> axum::Router {
    app_with_state(AppState::for_test(TOKEN))
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

#[tokio::test]
async fn missing_token_is_401() {
    let response = app()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("host", "127.0.0.1:38421")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get("cache-control").unwrap(),
        CACHE_CONTROL_NO_STORE
    );
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "INVALID_LOCAL_TOKEN");
}

#[tokio::test]
async fn wrong_token_is_401() {
    let response = app()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("host", "localhost:38421")
                .header("x-billbridge-token", "nope")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn bad_host_is_403() {
    let response = app()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("host", "evil.com")
                .header("x-billbridge-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "FORBIDDEN_ORIGIN");
}

#[tokio::test]
async fn bad_origin_on_mutating_request_is_403() {
    let response = app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/sessions")
                .header("host", "127.0.0.1:38421")
                .header("origin", "https://evil.example")
                .header("x-billbridge-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "FORBIDDEN_ORIGIN");
}

#[tokio::test]
async fn missing_origin_on_mutating_request_is_403() {
    let response = app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/sessions")
                .header("host", "127.0.0.1:38421")
                .header("x-billbridge-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn body_limit_returns_413() {
    let mut state = AppState::for_test(TOKEN);
    state.max_body_bytes = 32;
    let response = app_with_state(state)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/dates/parse")
                .header("host", "127.0.0.1:38421")
                .header("origin", "http://127.0.0.1:38421")
                .header("x-billbridge-token", TOKEN)
                .header("content-type", "application/json")
                .header("content-length", "64")
                .body(Body::from(vec![b'x'; 64]))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "PAYLOAD_TOO_LARGE");
}

#[tokio::test]
async fn invalid_date_returns_422() {
    let response = app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/dates/parse")
                .header("host", "127.0.0.1:38421")
                .header("origin", "http://127.0.0.1:5173")
                .header("x-billbridge-token", TOKEN)
                .header("content-type", "application/json")
                .body(Body::from(r#"{"booking_date":"2026-02-29"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "INVALID_DATE");
}

#[tokio::test]
async fn remapped_loopback_port_is_403_when_strict() {
    let mut state = AppState::for_test(TOKEN);
    state.bind_port = 8765;
    state.allow_any_loopback_port = false;
    let response = app_with_state(state)
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("host", "127.0.0.1:18765")
                .header("x-billbridge-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "FORBIDDEN_ORIGIN");
}

#[tokio::test]
async fn remapped_loopback_port_is_allowed_when_opted_in() {
    let mut state = AppState::for_test(TOKEN);
    state.bind_port = 8765;
    state.allow_any_loopback_port = true;
    let response = app_with_state(state)
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("host", "127.0.0.1:18765")
                .header("x-billbridge-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn non_loopback_host_is_403_even_when_any_loopback_port_is_allowed() {
    let mut state = AppState::for_test(TOKEN);
    state.bind_port = 8765;
    state.allow_any_loopback_port = true;
    let response = app_with_state(state)
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("host", "evil.com:18765")
                .header("x-billbridge-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "FORBIDDEN_ORIGIN");
}

#[tokio::test]
async fn remapped_loopback_origin_is_allowed_when_opted_in() {
    let mut state = AppState::for_test(TOKEN);
    state.bind_port = 8765;
    state.allow_any_loopback_port = true;
    let response = app_with_state(state)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/sessions")
                .header("host", "localhost:18765")
                .header("origin", "http://localhost:18765")
                .header("x-billbridge-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
}
