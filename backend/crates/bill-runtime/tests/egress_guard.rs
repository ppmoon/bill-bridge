use std::sync::Arc;
use std::time::Duration;

use bill_runtime::{
    EgressGuard, RawDocumentBytes, RuntimeError, SanitizedArtifact, SanitizedPayload, SessionStore,
};
use serde_json::json;
use tokio::sync::Barrier;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn setup_session(
    store: &SessionStore,
    endpoint: &str,
) -> (bill_domain::SessionId, SanitizedArtifact, Uuid) {
    let (session_id, _) = store.create_session().await.expect("session");
    let doc = store
        .insert_raw_document(
            session_id,
            "scan.png".into(),
            RawDocumentBytes::new(vec![1, 2, 3, 4]),
        )
        .await
        .expect("doc");
    let artifact = SanitizedArtifact::from_payload(
        Uuid::new_v4(),
        doc,
        SanitizedPayload::MaskedText("masked-rows".into()),
        "2026-12-29T00:00:00Z".into(),
    );
    let hash = artifact.sanitized_hash.clone();
    store
        .store_artifact(session_id, artifact_clone_for_store(&artifact))
        .await
        .expect("artifact");
    let token = store
        .issue_consent_token(
            session_id,
            hash,
            format!("ollama:{endpoint}"),
            "llava".into(),
        )
        .await
        .expect("token");
    (session_id, artifact, token.token_id)
}

fn artifact_clone_for_store(artifact: &SanitizedArtifact) -> SanitizedArtifact {
    let payload = match &artifact.payload {
        SanitizedPayload::MaskedText(text) => SanitizedPayload::MaskedText(text.clone()),
        SanitizedPayload::RedactedPngFrames(frames) => {
            SanitizedPayload::RedactedPngFrames(frames.clone())
        }
    };
    SanitizedArtifact {
        id: artifact.id,
        document_id: artifact.document_id,
        sanitized_hash: artifact.sanitized_hash.clone(),
        payload,
        confirmed_at_utc: artifact.confirmed_at_utc.clone(),
    }
}

#[tokio::test]
async fn it_egr_02_concurrent_consent_consumption_allows_exactly_one() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"rows": []})))
        .mount(&server)
        .await;

    let store = Arc::new(SessionStore::new());
    let guard = Arc::new(EgressGuard::with_timeout(Duration::from_secs(2)).expect("guard"));
    let (session_id, artifact, token_id) = setup_session(&store, &server.uri()).await;
    let artifact = Arc::new(artifact);

    let n = 8;
    let barrier = Arc::new(Barrier::new(n));
    let mut joins = Vec::new();
    for _ in 0..n {
        let store = Arc::clone(&store);
        let guard = Arc::clone(&guard);
        let artifact = Arc::clone(&artifact);
        let barrier = Arc::clone(&barrier);
        joins.push(tokio::spawn(async move {
            barrier.wait().await;
            guard
                .extract_for_session(&store, session_id, &artifact, token_id)
                .await
        }));
    }

    let mut successes = 0usize;
    let mut failures = 0usize;
    for join in joins {
        match join.await.expect("task") {
            Ok(_) => successes += 1,
            Err(RuntimeError::EgressConsentRequired) => failures += 1,
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    assert_eq!(successes, 1, "exactly one consumer must succeed");
    assert_eq!(failures, n - 1);
    let requests = server.received_requests().await.expect("requests");
    assert_eq!(requests.len(), 1, "losers must not perform network I/O");
}

#[tokio::test]
async fn expired_token_never_hits_network() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
        .mount(&server)
        .await;

    let clock = Arc::new(bill_runtime::ManualClock::new(std::time::SystemTime::now()));
    let store = SessionStore::with_config(
        Duration::from_secs(3600),
        1024 * 1024,
        Duration::from_secs(30),
        clock.clone(),
    );
    let guard = EgressGuard::with_timeout(Duration::from_secs(2)).expect("guard");
    let (session_id, artifact, token_id) = setup_session(&store, &server.uri()).await;
    clock.advance(Duration::from_secs(31));
    let err = guard
        .extract_for_session(&store, session_id, &artifact, token_id)
        .await
        .expect_err("expired");
    assert_eq!(err, RuntimeError::EgressConsentRequired);
    assert!(server.received_requests().await.expect("req").is_empty());
}

#[tokio::test]
async fn hash_mismatch_never_hits_network() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
        .mount(&server)
        .await;
    let store = SessionStore::new();
    let guard = EgressGuard::new().expect("guard");
    let (session_id, mut artifact, token_id) = setup_session(&store, &server.uri()).await;
    artifact.sanitized_hash = "deadbeef".into();
    let err = guard
        .extract_for_session(&store, session_id, &artifact, token_id)
        .await
        .expect_err("mismatch");
    assert_eq!(err, RuntimeError::ConsentHashMismatch);
    assert!(server.received_requests().await.expect("req").is_empty());
}

#[tokio::test]
async fn ssrf_blocks_metadata_ip_without_connecting() {
    let store = SessionStore::new();
    let guard = EgressGuard::new().expect("guard");
    let (session_id, artifact, token_id) =
        setup_session(&store, "http://169.254.169.254/latest/meta-data/").await;
    let err = guard
        .extract_for_session(&store, session_id, &artifact, token_id)
        .await
        .expect_err("ssrf");
    assert_eq!(err, RuntimeError::EgressTargetForbidden);
}

#[tokio::test]
async fn maps_timeout_schema_and_rate_limit() {
    let timeout_server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_millis(300)))
        .mount(&timeout_server)
        .await;
    let store = SessionStore::new();
    let guard = EgressGuard::with_timeout(Duration::from_millis(50)).expect("guard");
    let (session_id, artifact, token_id) = setup_session(&store, &timeout_server.uri()).await;
    let err = guard
        .extract_for_session(&store, session_id, &artifact, token_id)
        .await
        .expect_err("timeout");
    assert_eq!(err, RuntimeError::VisionProviderTimeout);

    let schema_server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not-json"))
        .mount(&schema_server)
        .await;
    let (session_id, artifact, token_id) = setup_session(&store, &schema_server.uri()).await;
    let err = EgressGuard::new()
        .expect("guard")
        .extract_for_session(&store, session_id, &artifact, token_id)
        .await
        .expect_err("schema");
    assert_eq!(err, RuntimeError::VisionSchemaInvalid);

    let rate_server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&rate_server)
        .await;
    let (session_id, artifact, token_id) = setup_session(&store, &rate_server.uri()).await;
    let err = EgressGuard::new()
        .expect("guard")
        .extract_for_session(&store, session_id, &artifact, token_id)
        .await
        .expect_err("rate");
    assert_eq!(err, RuntimeError::VisionRateLimited);
}

#[tokio::test]
async fn successful_local_mock_round_trip() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"rows":[{"raw_date":"2026-01-01"}]})),
        )
        .mount(&server)
        .await;
    let store = SessionStore::new();
    let guard = EgressGuard::new().expect("guard");
    let (session_id, artifact, token_id) = setup_session(&store, &server.uri()).await;
    let response = guard
        .extract_for_session(&store, session_id, &artifact, token_id)
        .await
        .expect("ok");
    assert!(response.json_body.contains("rows"));
}
