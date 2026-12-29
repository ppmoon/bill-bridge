mod common;

use std::fs;
use std::path::PathBuf;

use bill_domain::{
    diagnose_root_causes, evaluate_reconciliation, CashflowDirection, DuplicateFlag, LedgerCommand,
    LedgerSession, RowAuditStatus, SourceAnchor, VerificationStatus,
};
use bill_parser::{
    decode_csv_bytes, materialize_ledger, parse_csv, parse_csv_bytes, parse_text_pdf,
    parse_vision_json, CsvDialect, ParseError,
};
use common::{ids, materialize};

fn fixture(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(rel)
}

fn read_bytes(rel: &str) -> Vec<u8> {
    fs::read(fixture(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

fn read_text(rel: &str) -> String {
    fs::read_to_string(fixture(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

#[test]
fn gf_01_balanced_bank_pdf_verifies() {
    let draft = parse_text_pdf(&read_bytes("gf-01/balanced_bank.pdf")).expect("parse gf-01");
    assert!(draft.has_printed_balance_column);
    assert!(
        draft
            .rows
            .iter()
            .any(|r| r.raw_description.contains("wrapped memo")),
        "wrapped description should merge into parent row"
    );
    assert!(
        draft.rows.iter().all(|r| !r
            .raw_description
            .to_ascii_lowercase()
            .contains("page total")),
        "summary rows must be dropped"
    );
    for row in &draft.rows {
        match &row.source_anchor {
            SourceAnchor::PdfImageBox { bbox_norm, .. } => {
                assert!(bbox_norm.iter().all(|v| *v <= 10_000));
            }
            other => panic!("expected pdf anchor, got {other:?}"),
        }
    }
    let ledger = materialize(&draft);
    assert_eq!(ledger.report.status, VerificationStatus::Verified);
    assert_eq!(
        ledger.report.summary_discrepancy.map(|d| d.amount_minor),
        Some(0)
    );
}

#[test]
fn gf_02_sign_flip_mismatches_then_flip_verifies() {
    let draft = parse_text_pdf(&read_bytes("gf-02/sign_flipped_bank.pdf")).expect("parse gf-02");
    let ledger = materialize(&draft);
    assert_eq!(ledger.report.status, VerificationStatus::Mismatch);
    let discrepancy = ledger
        .report
        .summary_discrepancy
        .expect("summary")
        .amount_minor;
    assert!(
        discrepancy == 24_690 || discrepancy == -24_690,
        "unexpected discrepancy {discrepancy}"
    );
    let first = ledger.report.first_divergence.as_ref().expect("divergence");
    let grocery = ledger
        .rows
        .iter()
        .find(|r| r.description.contains("Grocery"))
        .expect("grocery row");
    let grocery_id = grocery.id;
    assert_eq!(first.row_id, grocery_id);
    assert_eq!(grocery.amount.amount_minor, 12_345);
    assert!(
        ledger
            .report
            .sign_flip_candidates
            .iter()
            .any(|c| c.row_id == grocery_id),
        "sign-flip candidate should hit the flipped row"
    );
    let diagnosis = diagnose_root_causes(&ledger, &ledger.report);
    assert!(diagnosis.hints.iter().any(|h| matches!(
        h,
        bill_domain::RootCauseHint::SignFlip { row_id } if *row_id == grocery_id
    )));

    let mut session = LedgerSession::new(ledger).expect("session");
    let revision = session.ledger.revision;
    session
        .apply(
            revision,
            LedgerCommand::FlipDirection { row_id: grocery_id },
        )
        .expect("flip");
    assert_eq!(session.ledger.report.status, VerificationStatus::Verified);
}

#[test]
fn gf_03_wechat_alipay_are_unverifiable() {
    let wechat = parse_csv(&read_text("gf-03/wechat.csv"), Some(CsvDialect::Wechat)).unwrap();
    assert!(!wechat.has_printed_balance_column);
    let wechat_ledger = materialize(&wechat);
    assert_eq!(
        wechat_ledger.report.status,
        VerificationStatus::Unverifiable
    );
    assert!(wechat_ledger
        .rows
        .iter()
        .any(|r| r.audit_status == RowAuditStatus::Excluded));
    assert_eq!(
        wechat_ledger
            .rows
            .iter()
            .filter(|r| r.audit_status == RowAuditStatus::Active)
            .count()
            + wechat_ledger
                .rows
                .iter()
                .filter(|r| r.audit_status == RowAuditStatus::Excluded)
                .count(),
        wechat_ledger.rows.len()
    );
    let coffee: Vec<_> = wechat_ledger
        .rows
        .iter()
        .filter(|r| r.amount.amount_minor == 1800 && r.booking_date.as_str() == "2026-01-02")
        .collect();
    assert_eq!(coffee.len(), 2);
    assert!(coffee
        .iter()
        .all(|r| r.audit_status == RowAuditStatus::Active));
    assert_ne!(coffee[0].external_ref_id, coffee[1].external_ref_id);

    let gb = parse_csv_bytes(
        &read_bytes("gf-03/wechat_gb18030.csv"),
        Some(CsvDialect::Wechat),
    )
    .expect("gb18030");
    assert_eq!(gb.rows.len(), wechat.rows.len());
    let decoded = decode_csv_bytes(&read_bytes("gf-03/wechat_gb18030.csv")).unwrap();
    assert!(decoded.contains("微信支付"));

    let alipay = parse_csv(&read_text("gf-03/alipay.csv"), Some(CsvDialect::Alipay)).unwrap();
    let alipay_ledger = materialize(&alipay);
    assert_eq!(
        alipay_ledger.report.status,
        VerificationStatus::Unverifiable
    );
    assert!(alipay_ledger
        .rows
        .iter()
        .any(|r| r.notes.contains("退款失败") || r.audit_status == RowAuditStatus::Excluded));
}

#[test]
fn gf_04_wrapped_lines_and_vision_acl() {
    let draft = parse_text_pdf(&read_bytes("gf-04/wrapped_description.pdf")).expect("gf-04 pdf");
    let grocery = draft
        .rows
        .iter()
        .find(|r| r.raw_description.contains("Grocery"))
        .expect("grocery");
    assert!(grocery.raw_description.contains("wrapped memo"));
    match grocery.source_anchor {
        SourceAnchor::PdfImageBox { bbox_norm, .. } => {
            assert!(
                bbox_norm[3] > bbox_norm[1],
                "union bbox should grow vertically"
            );
        }
        _ => panic!("pdf anchor"),
    }

    let vision = parse_vision_json(&read_text("gf-04/vision_acl.json")).unwrap();
    assert_eq!(vision.rows.len(), 1);
    let ledger = materialize(&vision);
    let report = evaluate_reconciliation(&ledger).unwrap();
    assert_eq!(report.status, VerificationStatus::Verified);
    assert_eq!(report.inflow_total.amount_minor, 0);
    assert_eq!(report.outflow_total.amount_minor, 1800);
}

#[test]
fn gf_05_same_day_duplicates_are_marked_never_deleted() {
    let draft = parse_csv(
        &read_text("gf-05/same_day_duplicates.csv"),
        Some(CsvDialect::BankGeneric),
    )
    .unwrap();
    let ledger = materialize(&draft);
    assert_eq!(ledger.rows.len(), 3);
    let pending = ledger
        .rows
        .iter()
        .filter(|r| matches!(r.duplicate_flag, DuplicateFlag::SuspectedDuplicate { .. }))
        .count();
    assert_eq!(pending, 2);
    assert!(ledger
        .rows
        .iter()
        .all(|r| r.audit_status == RowAuditStatus::Active));
}

#[test]
fn gf_06_encrypted_and_malformed_inputs_fail_closed() {
    assert_eq!(
        parse_text_pdf(&read_bytes("gf-06/encrypted.pdf")).unwrap_err(),
        ParseError::PdfEncryptedUnsupported
    );
    assert!(parse_text_pdf(&read_bytes("gf-06/malformed.pdf")).is_err());
    assert!(parse_csv(&read_text("gf-06/malformed.csv"), None).is_err());

    let draft = parse_csv(
        &read_text("gf-06/formula_descriptions.csv"),
        Some(CsvDialect::BankGeneric),
    )
    .unwrap();
    assert!(draft.rows[0].raw_description.contains("=cmd"));
    let ledger = materialize(&draft);
    assert_eq!(ledger.rows.len(), 2);
    assert_eq!(ledger.rows[0].direction, CashflowDirection::Outflow);
}

#[test]
fn materialize_uses_domain_ids() {
    let draft = parse_csv(&read_text("gf-03/wechat.csv"), Some(CsvDialect::Wechat)).unwrap();
    let (session, statement, document) = ids();
    let ledger = materialize_ledger(&draft, session, statement, document).unwrap();
    assert_eq!(ledger.id, statement);
}
