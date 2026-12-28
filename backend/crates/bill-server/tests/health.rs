use axum::body::Body;
use axum::http::{Request, StatusCode};
use bill_server::{app, bind_addr, workspace_crates_linked, BIND_HOST, CACHE_CONTROL_NO_STORE};
use tower::ServiceExt;

#[tokio::test]
async fn health_returns_ok_and_no_store() {
    let response = app()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");

    assert_eq!(response.status(), StatusCode::OK);
    let cache = response
        .headers()
        .get("cache-control")
        .and_then(|v| v.to_str().ok());
    assert_eq!(cache, Some(CACHE_CONTROL_NO_STORE));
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
