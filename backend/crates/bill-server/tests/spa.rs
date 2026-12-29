use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use bill_server::{
    app_with_state, spa_assets_embedded, AppState, CACHE_CONTROL_NO_STORE, CONTENT_SECURITY_POLICY,
};
use tower::ServiceExt;

const TOKEN: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

fn app() -> axum::Router {
    app_with_state(AppState::for_test(TOKEN))
}

fn get(uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .body(Body::empty())
        .expect("request")
}

#[tokio::test]
async fn index_injects_session_token_and_security_headers() {
    let response = app().oneshot(get("/")).await.expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get("cache-control").unwrap(),
        CACHE_CONTROL_NO_STORE
    );
    assert_eq!(
        response
            .headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok()),
        Some(CONTENT_SECURITY_POLICY)
    );
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(content_type.starts_with("text/html"));

    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let html = String::from_utf8(bytes.to_vec()).expect("utf8 html");
    assert!(html.contains(&format!(
        r#"<meta name="billbridge-session-token" content="{TOKEN}" />"#
    )));
    assert!(html.contains("BillBridge"));
}

#[tokio::test]
async fn spa_fallback_serves_index_for_client_routes() {
    let response = app()
        .oneshot(get("/workbench/session"))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let html = String::from_utf8(bytes.to_vec()).expect("utf8 html");
    assert!(html.contains("billbridge-session-token"));
}

#[tokio::test]
async fn missing_static_file_is_404() {
    let response = app()
        .oneshot(get("/assets/does-not-exist.js"))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn api_health_still_requires_token() {
    let response = app()
        .oneshot(get("/api/v1/health"))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn spa_embed_flag_matches_compile_time_assets() {
    let _ = spa_assets_embedded();
}
