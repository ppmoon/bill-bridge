use bill_domain::{
    ExportGate, ExportGateInput, ForceExportAcknowledgment, MismatchedStatementSummary,
    StatementLedger, VerificationStatus,
};

use crate::error::ExportError;
use crate::money_fmt::format_money_total;
use crate::types::GateDecision;

pub(crate) struct GateOutcome {
    pub decision: GateDecision,
    pub warning_header: Option<String>,
}

pub(crate) fn evaluate_gate(
    ledgers: &[StatementLedger],
    ack: Option<&ForceExportAcknowledgment>,
) -> Result<GateOutcome, ExportError> {
    if ledgers.is_empty() {
        return Err(ExportError::EmptySelection);
    }

    let inputs: Vec<ExportGateInput> = ledgers
        .iter()
        .map(|ledger| ExportGateInput {
            statement_id: ledger.id,
            display_name: ledger.metadata.display_name.clone(),
            ledger_revision: ledger.revision,
            status: ledger.report.status,
            summary_discrepancy: ledger.report.summary_discrepancy,
        })
        .collect();

    let mismatches = collect_mismatches(ledgers);
    match ExportGate::evaluate(&inputs, ack) {
        Ok(ExportGate::Allowed) => Ok(GateOutcome {
            decision: GateDecision::AllowedVerified,
            warning_header: None,
        }),
        Ok(ExportGate::AllowedWithWarning) => {
            if mismatches.is_empty() {
                let unverifiable_statement_ids = ledgers
                    .iter()
                    .filter(|ledger| ledger.report.status == VerificationStatus::Unverifiable)
                    .map(|ledger| ledger.id)
                    .collect::<Vec<_>>();
                let warning_header = Some(unverifiable_warning(ledgers));
                Ok(GateOutcome {
                    decision: GateDecision::AllowedUnverifiableWithNotice {
                        unverifiable_statement_ids,
                    },
                    warning_header,
                })
            } else {
                let ack = ack.cloned().ok_or(ExportError::BlockedByMismatch {
                    mismatched: mismatches.clone(),
                })?;
                let warning_header = Some(mismatch_warning(ledgers, &ack));
                Ok(GateOutcome {
                    decision: GateDecision::ForceAllowedWithMismatchWarning { ack },
                    warning_header,
                })
            }
        }
        Ok(ExportGate::BlockedByMismatch) => Err(ExportError::BlockedByMismatch {
            mismatched: mismatches,
        }),
        Err(err) => Err(ExportError::from(err)),
    }
}

fn collect_mismatches(ledgers: &[StatementLedger]) -> Vec<MismatchedStatementSummary> {
    ledgers
        .iter()
        .filter(|ledger| ledger.report.status == VerificationStatus::Mismatch)
        .map(|ledger| MismatchedStatementSummary {
            statement_id: ledger.id,
            display_name: ledger.metadata.display_name.clone(),
            ledger_revision: ledger.revision,
            summary_discrepancy: ledger
                .report
                .summary_discrepancy
                .unwrap_or(bill_domain::MoneyTotal::new(0, ledger.metadata.currency)),
        })
        .collect()
}

fn unverifiable_warning(ledgers: &[StatementLedger]) -> String {
    let names: Vec<String> = ledgers
        .iter()
        .filter(|ledger| ledger.report.status == VerificationStatus::Unverifiable)
        .map(|ledger| ledger.metadata.display_name.clone())
        .collect();
    format!(
        "NOTICE: UNVERIFIABLE — statements without printed balances cannot be mathematically checked (amber): {}",
        names.join(", ")
    )
}

fn mismatch_warning(ledgers: &[StatementLedger], ack: &ForceExportAcknowledgment) -> String {
    let mut lines = Vec::new();
    for ledger in ledgers {
        if ledger.report.status != VerificationStatus::Mismatch {
            continue;
        }
        let delta = ledger
            .report
            .summary_discrepancy
            .map(format_money_total)
            .unwrap_or_else(|| "0".into());
        let currency = ledger.metadata.currency.as_str();
        lines.push(format!(
            "WARNING: Statement {} has reconciliation discrepancy {} {} (acknowledged at {})",
            ledger.metadata.display_name, delta, currency, ack.acknowledged_at_utc
        ));
    }
    if let Some(note) = ack.user_note.as_ref() {
        if !note.is_empty() {
            lines.push(format!("WARNING: user note: {note}"));
        }
    }
    lines.join("\n")
}
