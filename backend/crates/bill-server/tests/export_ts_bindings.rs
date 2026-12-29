//! Regenerates `frontend/src/shared/types/generated.ts` from the Rust Shared Kernel.
//! CI runs `cargo test -p bill-server export_ts_bindings --locked` then `git diff --exit-code`.

use std::fs;
use std::path::PathBuf;

use bill_domain::{
    AnchorSource, BalanceAnchors, BasisPoints, CashflowDirection, CategoryTag, CurrencyCode,
    DateRange, DiagnosisReport, DivergencePoint, DuplicateFlag, DuplicateResolution, ExportGate,
    ExtractionStatus, ForceExportAcknowledgment, LedgerCommand, LedgerInversePatch, LocalDate,
    MismatchedStatementSummary, MoneyMinor, MoneyTotal, ReconciliationReport, RedactionStatus,
    RootCauseHint, RowAuditStatus, RowOrigin, SignFlipDiagnosis, SourceAnchor, StatementLedger,
    StatementMetadata, TransactionRow, VerificationStatus, CURRENCY_SCALE_MAP,
};
use bill_export::{
    BeancountAccountMapping, ExportArtifact, ExportBlockedDetails, ExportTargetFormat, GateDecision,
};
use bill_playbook::{
    AnalysisScope, AnomalyFinding, AnomalyKind, CategoryMetric, CurrencyRollup,
    CustomPlaybookResult, DataTrustSummary, InternalTransferPair, MergedLedgerView, MergedViewRow,
    PendingDuplicateCluster, Playbook1CurrencyResult, Playbook1Result, Playbook2CurrencyResult,
    Playbook2Result, Playbook3CurrencyResult, Playbook3Result, PlaybookKind, RecurringCadence,
    RecurringSubscriptionItem, RefundKind, RefundPair, RowRef, TransferPairStatus,
};
use bill_runtime::ProviderConsentToken;
use bill_server::{
    ApiErrorBody, ApiErrorEnvelope, ConsentTokenRequestDto, CsvColumnMapDto, CsvDialectDto,
    DetectedFormatDto, DirectionConventionDto, DocumentUploadRequestDto, ExportRequestDto,
    ExtractModeDto, ExtractRequestDto, ExtractResponseDto, LedgerCommandRequestDto,
    LedgerCommandResponseDto, LedgerListDto, LedgerSummaryDto, PageFrameDto, PlaybookRunRequestDto,
    PlaybookRunResponseDto, RedactionAuditSummaryDto, RedactionConfirmRequestDto,
    RedactionConfirmResponseDto, RedactionPreviewDto, RedactionPreviewRequestDto,
    RedactionRegionDto, RedactionRegionKindDto, SessionCreatedDto, SessionOverviewDto,
    SourceDocumentDto, TextEncodingDto, TextRedactionPolicyDto, UndoRedoRequestDto,
    WorkspaceGateStatusDto,
};
use ts_rs::TS;

fn generated_ts_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../frontend/src/shared/types/generated.ts")
}

fn strip_block_comments(input: &str) -> String {
    let mut out = String::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn split_top_level_commas(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0_i32;
    let mut start = 0;
    for (idx, ch) in input.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(&input[start..]);
    parts
}

fn pretty_decl(decl: &str) -> String {
    let cleaned = strip_block_comments(decl);
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((name_part, body)) = collapsed.split_once(" = {") {
        // Only pretty-print flat interfaces. Nested objects / unions stay as ts-rs emitted them.
        if !body.contains('{') && !body.contains('|') {
            let type_name = name_part.trim().trim_start_matches("type ").trim();
            let fields = body
                .trim()
                .trim_end_matches(';')
                .trim()
                .trim_end_matches('}')
                .trim()
                .trim_end_matches(',');
            let mut out = format!("export interface {type_name} {{\n");
            for field in split_top_level_commas(fields) {
                let field = field.trim();
                if field.is_empty() {
                    continue;
                }
                out.push_str("  ");
                out.push_str(field);
                out.push_str(";\n");
            }
            out.push('}');
            return out;
        }
    }
    format!("export {collapsed}")
}

fn render_bindings() -> String {
    let decls = [
        CurrencyCode::decl(),
        LocalDate::decl(),
        MoneyMinor::decl(),
        MoneyTotal::decl(),
        CashflowDirection::decl(),
        BasisPoints::decl(),
        SourceAnchor::decl(),
        DateRange::decl(),
        RedactionStatus::decl(),
        ExtractionStatus::decl(),
        VerificationStatus::decl(),
        DuplicateResolution::decl(),
        DuplicateFlag::decl(),
        RowOrigin::decl(),
        RowAuditStatus::decl(),
        CategoryTag::decl(),
        TransactionRow::decl(),
        StatementMetadata::decl(),
        AnchorSource::decl(),
        BalanceAnchors::decl(),
        DivergencePoint::decl(),
        SignFlipDiagnosis::decl(),
        ReconciliationReport::decl(),
        RootCauseHint::decl(),
        DiagnosisReport::decl(),
        StatementLedger::decl(),
        ExportGate::decl(),
        MismatchedStatementSummary::decl(),
        ForceExportAcknowledgment::decl(),
        LedgerCommand::decl(),
        LedgerInversePatch::decl(),
        SessionCreatedDto::decl(),
        SessionOverviewDto::decl(),
        ProviderConsentToken::decl(),
        ApiErrorBody::decl(),
        ApiErrorEnvelope::decl(),
        DataTrustSummary::decl(),
        PlaybookKind::decl(),
        AnalysisScope::decl(),
        RowRef::decl(),
        TransferPairStatus::decl(),
        InternalTransferPair::decl(),
        RecurringCadence::decl(),
        RecurringSubscriptionItem::decl(),
        CategoryMetric::decl(),
        AnomalyKind::decl(),
        AnomalyFinding::decl(),
        RefundKind::decl(),
        RefundPair::decl(),
        PendingDuplicateCluster::decl(),
        Playbook1CurrencyResult::decl(),
        Playbook2CurrencyResult::decl(),
        Playbook3CurrencyResult::decl(),
        Playbook1Result::decl(),
        Playbook2Result::decl(),
        Playbook3Result::decl(),
        MergedViewRow::decl(),
        CurrencyRollup::decl(),
        MergedLedgerView::decl(),
        CustomPlaybookResult::decl(),
        LedgerSummaryDto::decl(),
        LedgerListDto::decl(),
        WorkspaceGateStatusDto::decl(),
        LedgerCommandRequestDto::decl(),
        UndoRedoRequestDto::decl(),
        LedgerCommandResponseDto::decl(),
        PlaybookRunRequestDto::decl(),
        PlaybookRunResponseDto::decl(),
        ExportTargetFormat::decl(),
        GateDecision::decl(),
        BeancountAccountMapping::decl(),
        ExportArtifact::decl(),
        ExportBlockedDetails::decl(),
        ExportRequestDto::decl(),
        DetectedFormatDto::decl(),
        TextEncodingDto::decl(),
        RedactionRegionKindDto::decl(),
        RedactionRegionDto::decl(),
        PageFrameDto::decl(),
        TextRedactionPolicyDto::decl(),
        RedactionAuditSummaryDto::decl(),
        RedactionPreviewDto::decl(),
        DocumentUploadRequestDto::decl(),
        SourceDocumentDto::decl(),
        RedactionPreviewRequestDto::decl(),
        RedactionConfirmRequestDto::decl(),
        RedactionConfirmResponseDto::decl(),
        ConsentTokenRequestDto::decl(),
        CsvDialectDto::decl(),
        DirectionConventionDto::decl(),
        CsvColumnMapDto::decl(),
        ExtractModeDto::decl(),
        ExtractRequestDto::decl(),
        ExtractResponseDto::decl(),
    ];

    // Contract-sync is driven by ts-rs output, not a handwritten second schema.
    assert!(decls[0].contains("CNY") && decls[0].contains("JPY"));
    assert!(decls[2].contains("amount_minor") && decls[2].contains("currency"));
    assert!(decls[3].contains("amount_minor") && decls[3].contains("currency"));

    let mut out = String::from(
        "// This file is generated by `cargo test -p bill-server export_ts_bindings --locked`.\n\
         // Do not edit by hand. Rust `bill-domain` and `bill-playbook` are the source of truth.\n\n\
         /** Integer minor-unit amount encoded as a decimal string. Never use JS number for math. */\n\
         export type DecimalIntString = string;\n\n\
         /** Timezone-free calendar date `YYYY-MM-DD`. Must pass backend `LocalDate::parse`. */\n\
         export type LocalDateString = string;\n\n",
    );

    for decl in decls {
        out.push_str(&pretty_decl(&decl));
        out.push_str("\n\n");
    }

    out.push_str(
        "/** Derived from `CurrencyCode::minor_unit_scale()`. Frontend formatting reads only this map. */\n",
    );
    out.push_str("export const CURRENCY_SCALE_MAP: Record<CurrencyCode, 0 | 2 | 3> = {\n");
    for (code, scale) in CURRENCY_SCALE_MAP {
        out.push_str(&format!("  {}: {},\n", code.as_str(), scale));
    }
    out.push_str("};\n");
    out
}

#[test]
fn export_ts_bindings() {
    let path = generated_ts_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create generated types directory");
    }
    let rendered = render_bindings();
    fs::write(&path, rendered).expect("write generated.ts");
    let on_disk = fs::read_to_string(&path).expect("read generated.ts");
    assert!(on_disk.contains("export type CurrencyCode"));
    assert!(on_disk.contains("CURRENCY_SCALE_MAP"));
    assert!(on_disk.contains("amount_minor: string"));
    assert!(!on_disk.contains("scale:"));
    assert!(on_disk.contains("UpdatePrintedBalance") || on_disk.contains("update_printed_balance"));
    assert!(on_disk.contains("SessionCreatedDto"));
    assert!(on_disk.contains("ProviderConsentTokenDto"));
    assert!(on_disk.contains("ApiErrorEnvelope"));
    assert!(on_disk.contains("DataTrustSummaryDto"));
    assert!(on_disk.contains("Playbook1ResultDto"));
    assert!(on_disk.contains("InternalTransferPairDto"));
    assert!(on_disk.contains("ExportArtifactDto"));
    assert!(on_disk.contains("PlaybookRunResponseDto"));
    assert!(on_disk.contains("LedgerCommandRequestDto"));
    assert!(on_disk.contains("WorkspaceGateStatusDto"));
    assert!(on_disk.contains("SourceDocumentDto"));
    assert!(on_disk.contains("RedactionConfirmResponseDto"));
    assert!(on_disk.contains("ExtractResponseDto"));
    assert!(on_disk.contains("ConsentTokenRequestDto"));
}
