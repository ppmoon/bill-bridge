use axum::body::Body;
use axum::http::{Request, StatusCode};
use bill_server::{
    app_with_state, bind_addr, workspace_crates_linked, AppState, BIND_HOST, CACHE_CONTROL_NO_STORE,
};
use tower::ServiceExt;

const TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn authed(uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .body(Body::empty())
        .expect("request")
}

#[tokio::test]
async fn health_returns_ok_and_no_store() {
    let response = app_with_state(AppState::for_test(TOKEN))
        .oneshot(authed("/api/v1/health"))
        .await
        .expect("response");

    assert_eq!(response.status(), StatusCode::OK);
    let cache = response
        .headers()
        .get("cache-control")
        .and_then(|v| v.to_str().ok());
    assert_eq!(cache, Some(CACHE_CONTROL_NO_STORE));
    let pragma = response
        .headers()
        .get("pragma")
        .and_then(|v| v.to_str().ok());
    assert_eq!(pragma, Some("no-cache"));
}

#[test]
fn bind_address_is_loopback_only() {
    let addr = bind_addr();
    assert_eq!(addr.ip().to_string(), BIND_HOST);
    assert!(addr.ip().is_loopback());
}

#[test]
fn server_links_all_workspace_library_crates() {
    assert!(workspace_crates_linked());
}
