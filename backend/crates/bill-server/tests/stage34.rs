use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use bill_domain::{
    empty_report, evaluate_reconciliation, AnchorSource, BalanceAnchors, CashflowDirection,
    CategoryTag, CurrencyCode, DocumentId, DuplicateFlag, ForceExportAcknowledgment, LocalDate,
    MismatchedStatementSummary, MoneyMinor, MoneyTotal, RowAuditStatus, RowOrigin, SourceAnchor,
    StatementLedger, StatementMetadata, TransactionRow, VerificationStatus,
};
use bill_server::{app_with_state, AppState, CACHE_CONTROL_NO_STORE};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

const TOKEN: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

fn date(iso: &str) -> LocalDate {
    LocalDate::parse(iso).expect("date")
}

fn money(amount: i64) -> MoneyMinor {
    MoneyMinor::new(amount, CurrencyCode::CNY).expect("money")
}

fn total(amount: i128) -> MoneyTotal {
    MoneyTotal::new(amount, CurrencyCode::CNY)
}

fn fixture_row(statement_id: Uuid, seq: u32, amount: i64, printed: Option<i128>) -> TransactionRow {
    TransactionRow {
        id: Uuid::from_u128(u128::from(seq) + 50),
        statement_id,
        sequence_no: seq,
        booking_date: date("2026-01-15"),
        value_date: None,
        counterparty: "shop".into(),
        description: "shop".into(),
        amount: money(amount),
        direction: CashflowDirection::Outflow,
        printed_balance: printed.map(total),
        external_ref_id: None,
        category: CategoryTag::uncategorized(),
        notes: String::new(),
        origin: RowOrigin::Extracted,
        audit_status: RowAuditStatus::Active,
        duplicate_flag: DuplicateFlag::None,
        source_anchor: SourceAnchor::ManualEntry,
    }
}

fn make_ledger(
    session_id: Uuid,
    statement_id: Uuid,
    opening: Option<i128>,
    closing: Option<i128>,
    printed: Option<i128>,
    has_printed: bool,
    name: &str,
) -> StatementLedger {
    let mut ledger = StatementLedger {
        id: statement_id,
        session_id,
        revision: 0,
        metadata: StatementMetadata {
            display_name: name.into(),
            account_label: "checking".into(),
            currency: CurrencyCode::CNY,
            period: None,
            has_printed_balance_column: has_printed,
            source_document_id: DocumentId::from_u128(9),
        },
        balance_anchors: BalanceAnchors {
            opening_balance: opening.map(total),
            closing_balance: closing.map(total),
            anchor_source: if has_printed {
                AnchorSource::Printed
            } else {
                AnchorSource::None
            },
        },
        rows: vec![fixture_row(statement_id, 0, 1000, printed)],
        report: empty_report(statement_id, CurrencyCode::CNY),
    };
    ledger.report = evaluate_reconciliation(&ledger).expect("recon");
    ledger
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

fn authed_get(uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .body(Body::empty())
        .unwrap()
}

fn authed_post(uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("origin", "http://127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn create_session(app: &axum::Router) -> String {
    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/sessions")
                .header("host", "127.0.0.1:38421")
                .header("origin", "http://127.0.0.1:38421")
                .header("x-billbridge-token", TOKEN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    json_body(created).await["session_id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn stage3_command_undo_redo_and_revision_conflict() {
    let state = AppState::for_test(TOKEN);
    let app = app_with_state(state.clone());
    let session_id = create_session(&app).await;
    let sid = Uuid::parse_str(&session_id).unwrap();
    let statement_id = Uuid::from_u128(100);
    let ledger = make_ledger(
        sid,
        statement_id,
        Some(10_000),
        Some(9_000),
        Some(9_000),
        true,
        "bank",
    );
    let seeded = state.seed_ledger(sid, ledger).await.expect("seed");
    assert_eq!(seeded.report.status, VerificationStatus::Verified);

    let listed = app
        .clone()
        .oneshot(authed_get(&format!(
            "/api/v1/sessions/{session_id}/ledgers"
        )))
        .await
        .unwrap();
    assert_eq!(listed.status(), StatusCode::OK);
    assert_eq!(
        listed.headers().get("cache-control").unwrap(),
        CACHE_CONTROL_NO_STORE
    );
    let list_body = json_body(listed).await;
    assert_eq!(list_body["ledgers"][0]["status"], "verified");

    let row_id = seeded.rows[0].id;
    let flipped = app
        .clone()
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/ledgers/{statement_id}/commands"),
            json!({
                "expected_revision": seeded.revision,
                "command": { "kind": "flip_direction", "row_id": row_id }
            }),
        ))
        .await
        .unwrap();
    assert_eq!(flipped.status(), StatusCode::OK);
    let flip_body = json_body(flipped).await;
    let revision_after_flip = flip_body["revision"].as_u64().unwrap();
    assert_eq!(flip_body["report"]["status"], "mismatch");

    let conflict = app
        .clone()
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/ledgers/{statement_id}/commands"),
            json!({
                "expected_revision": seeded.revision,
                "command": { "kind": "flip_direction", "row_id": row_id }
            }),
        ))
        .await
        .unwrap();
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
    let conflict_body = json_body(conflict).await;
    assert_eq!(conflict_body["error"]["code"], "REVISION_CONFLICT");
    assert_eq!(
        conflict_body["error"]["details"]["ledger"]["revision"],
        revision_after_flip
    );

    let undone = app
        .clone()
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/ledgers/{statement_id}/undo"),
            json!({ "expected_revision": revision_after_flip }),
        ))
        .await
        .unwrap();
    assert_eq!(undone.status(), StatusCode::OK);
    let undo_body = json_body(undone).await;
    assert_eq!(undo_body["report"]["status"], "verified");
    let revision_after_undo = undo_body["revision"].as_u64().unwrap();

    let redone = app
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/ledgers/{statement_id}/redo"),
            json!({ "expected_revision": revision_after_undo }),
        ))
        .await
        .unwrap();
    assert_eq!(redone.status(), StatusCode::OK);
    let redo_body = json_body(redone).await;
    assert_eq!(redo_body["report"]["status"], "mismatch");
}

#[tokio::test]
async fn stage4_playbook_run_and_gated_export() {
    let state = AppState::for_test(TOKEN);
    let app = app_with_state(state.clone());
    let session_id = create_session(&app).await;
    let sid = Uuid::parse_str(&session_id).unwrap();

    let verified_id = Uuid::from_u128(201);
    let mismatch_id = Uuid::from_u128(202);
    let unverifiable_id = Uuid::from_u128(203);
    state
        .seed_ledger(
            sid,
            make_ledger(
                sid,
                verified_id,
                Some(10_000),
                Some(9_000),
                Some(9_000),
                true,
                "verified",
            ),
        )
        .await
        .unwrap();
    let mismatch = state
        .seed_ledger(
            sid,
            make_ledger(
                sid,
                mismatch_id,
                Some(10_000),
                Some(8_000),
                Some(8_000),
                true,
                "mismatch",
            ),
        )
        .await
        .unwrap();
    assert_eq!(mismatch.report.status, VerificationStatus::Mismatch);
    state
        .seed_ledger(
            sid,
            make_ledger(sid, unverifiable_id, None, None, None, false, "wallet"),
        )
        .await
        .unwrap();

    let playbooks = app
        .clone()
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/playbooks/run"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(playbooks.status(), StatusCode::OK);
    assert_eq!(
        playbooks.headers().get("cache-control").unwrap(),
        CACHE_CONTROL_NO_STORE
    );
    let pb = json_body(playbooks).await;
    assert_eq!(pb["trust"], "contains_mismatch");
    assert!(pb["playbook1"].is_object());
    assert!(pb["playbook2"].is_object());
    assert!(pb["playbook3"].is_object());
    assert!(pb["internal_transfers"].is_array());

    let blocked = app
        .clone()
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/exports"),
            json!({
                "statement_ids": [mismatch_id],
                "target_format": "standard_csv"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let blocked_body = json_body(blocked).await;
    assert_eq!(blocked_body["error"]["code"], "EXPORT_BLOCKED_BY_MISMATCH");
    assert_eq!(
        blocked_body["error"]["details"]["mismatched"][0]["ledger_revision"],
        mismatch.revision
    );

    let allowed = app
        .clone()
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/exports"),
            json!({
                "statement_ids": [verified_id],
                "target_format": "standard_csv"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(allowed.status(), StatusCode::OK);
    assert_eq!(
        allowed.headers().get("cache-control").unwrap(),
        CACHE_CONTROL_NO_STORE
    );
    let allowed_body = json_body(allowed).await;
    assert_eq!(allowed_body["gate_decision"]["kind"], "allowed_verified");
    assert!(allowed_body["payload_text"]
        .as_str()
        .unwrap()
        .contains("shop"));

    let amber = app
        .clone()
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/exports"),
            json!({
                "statement_ids": [unverifiable_id],
                "target_format": "beancount"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(amber.status(), StatusCode::OK);
    let amber_body = json_body(amber).await;
    assert_eq!(
        amber_body["gate_decision"]["kind"],
        "allowed_unverifiable_with_notice"
    );
    let warning = amber_body["warning_header"].as_str().unwrap();
    assert!(warning.contains("UNVERIFIABLE"));
    assert!(!warning.to_lowercase().contains("verified"));

    let ack = ForceExportAcknowledgment {
        acknowledged_mismatches: vec![MismatchedStatementSummary {
            statement_id: mismatch.id,
            display_name: mismatch.metadata.display_name.clone(),
            ledger_revision: mismatch.revision,
            summary_discrepancy: mismatch.report.summary_discrepancy.unwrap(),
        }],
        user_note: None,
        acknowledged_at_utc: "2026-12-29T00:00:00Z".into(),
    };
    let forced = app
        .clone()
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/exports"),
            json!({
                "statement_ids": [mismatch_id],
                "target_format": "beancount",
                "force_export_acknowledgment": ack
            }),
        ))
        .await
        .unwrap();
    assert_eq!(forced.status(), StatusCode::OK);
    let forced_body = json_body(forced).await;
    assert_eq!(
        forced_body["gate_decision"]["kind"],
        "force_allowed_with_mismatch_warning"
    );
    assert!(forced_body["warning_header"]
        .as_str()
        .unwrap()
        .contains("reconciliation discrepancy"));

    let stale = app
        .oneshot(authed_post(
            &format!("/api/v1/sessions/{session_id}/exports"),
            json!({
                "statement_ids": [mismatch_id],
                "target_format": "standard_csv",
                "force_export_acknowledgment": {
                    "acknowledged_mismatches": [{
                        "statement_id": mismatch_id,
                        "display_name": "mismatch",
                        "ledger_revision": mismatch.revision + 9,
                        "summary_discrepancy": mismatch.report.summary_discrepancy.unwrap()
                    }],
                    "user_note": null,
                    "acknowledged_at_utc": "2026-12-29T00:00:00Z"
                }
            }),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let stale_body = json_body(stale).await;
    assert_eq!(stale_body["error"]["code"], "STALE_FORCE_EXPORT_ACK");
}

#[tokio::test]
async fn stage_endpoints_require_token() {
    let app = app_with_state(AppState::for_test(TOKEN));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/sessions/550e8400-e29b-41d4-a716-446655440000/ledgers")
                .header("host", "127.0.0.1:38421")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}
