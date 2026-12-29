use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use bill_server::{app_with_state, AppState};
use serde_json::Value;
use tower::ServiceExt;

const TOKEN: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

fn app() -> axum::Router {
    app_with_state(AppState::for_test(TOKEN))
}

fn mutating(method: &str, uri: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("origin", "http://127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .body(Body::empty())
        .unwrap()
}

fn get(uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .body(Body::empty())
        .unwrap()
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("json")
    }
}

#[tokio::test]
async fn create_get_delete_session_lifecycle() {
    let app = app();
    let created = app
        .clone()
        .oneshot(mutating("POST", "/api/v1/sessions"))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let body = json_body(created).await;
    let session_id = body["session_id"].as_str().expect("id").to_string();
    assert_eq!(body["session_revision"], 0);

    let overview = app
        .clone()
        .oneshot(get(&format!("/api/v1/sessions/{session_id}")))
        .await
        .unwrap();
    assert_eq!(overview.status(), StatusCode::OK);

    let deleted = app
        .clone()
        .oneshot(mutating(
            "DELETE",
            &format!("/api/v1/sessions/{session_id}"),
        ))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);

    let missing = app
        .oneshot(get(&format!("/api/v1/sessions/{session_id}")))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    let err = json_body(missing).await;
    assert_eq!(err["error"]["code"], "NOT_FOUND");
}

#[tokio::test]
async fn unknown_session_is_404() {
    let response = app()
        .oneshot(get("/api/v1/sessions/550e8400-e29b-41d4-a716-446655440000"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn invalid_session_id_is_400() {
    let response = app()
        .oneshot(get("/api/v1/sessions/not-a-uuid"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let err = json_body(response).await;
    assert_eq!(err["error"]["code"], "BAD_REQUEST");
}
