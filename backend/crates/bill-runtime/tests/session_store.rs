use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bill_runtime::{
    ManualClock, RawDocumentBytes, RuntimeError, SanitizedArtifact, SanitizedPayload, SessionStore,
};

fn store_with_clock(clock: Arc<ManualClock>, ttl: Duration, budget: usize) -> SessionStore {
    SessionStore::with_config(ttl, budget, Duration::from_secs(60), clock)
}

#[tokio::test]
async fn create_get_delete_session() {
    let store = SessionStore::new();
    let (id, revision) = store.create_session().await.expect("create");
    assert_eq!(revision, 0);
    let handle = store.get(id).await.expect("get");
    assert_eq!(handle.lock().await.id, id);
    store.delete_session(id).await.expect("delete");
    assert!(matches!(
        store.get(id).await,
        Err(RuntimeError::SessionMissing(_))
    ));
}

#[tokio::test]
async fn idle_ttl_evicts_and_drops_session() {
    let clock = Arc::new(ManualClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000),
    ));
    let store = store_with_clock(Arc::clone(&clock), Duration::from_secs(30), 1024 * 1024);
    let (id, _) = store.create_session().await.expect("create");
    store
        .insert_raw_document(id, "bill.csv".into(), RawDocumentBytes::new(vec![7; 32]))
        .await
        .expect("insert");
    clock.advance(Duration::from_secs(31));
    let evicted = store.evict_idle().await;
    assert_eq!(evicted, 1);
    assert_eq!(store.session_count().await, 0);
    assert!(matches!(
        store.get(id).await,
        Err(RuntimeError::SessionMissing(_))
    ));
}

#[tokio::test]
async fn memory_budget_returns_payload_too_large() {
    let clock = Arc::new(ManualClock::new(SystemTime::now()));
    let store = store_with_clock(clock, Duration::from_secs(60), 64);
    let (id, _) = store.create_session().await.expect("create");
    let err = store
        .insert_raw_document(id, "big.csv".into(), RawDocumentBytes::new(vec![1; 128]))
        .await
        .expect_err("budget");
    assert_eq!(err, RuntimeError::PayloadTooLarge);
}

#[tokio::test]
async fn confirm_redaction_releases_raw_bytes_from_budget() {
    let store = SessionStore::new();
    let (id, _) = store.create_session().await.expect("create");
    let doc = store
        .insert_raw_document(id, "bill.csv".into(), RawDocumentBytes::new(vec![9; 100]))
        .await
        .expect("insert");
    let used_with_raw = store.memory_used().await;
    assert!(used_with_raw >= 100);
    let artifact = SanitizedArtifact::from_payload(
        uuid::Uuid::new_v4(),
        doc,
        SanitizedPayload::MaskedText("****".into()),
        "2026-12-29T00:00:00Z".into(),
    );
    store.store_artifact(id, artifact).await.expect("artifact");
    // Raw 100 bytes released; sanitized payload is 4 bytes plus filename accounting.
    assert!(store.memory_used().await < used_with_raw);
}
