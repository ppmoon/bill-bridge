use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::DomainError;
use crate::ids::StatementId;
use crate::money::MoneyTotal;

/// BC-1 redaction lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum RedactionStatus {
    Raw,
    Redacting,
    RedactedConfirmed,
    Destroyed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedactionEvent {
    ApplyAutoRules,
    OpenCanvas,
    UpdateMaskOrPolicy,
    ConfirmRedaction,
    ReopenRedaction,
    DestroySession,
}

impl RedactionStatus {
    /// Strict transition. Re-opening confirmed redaction invalidates the previous artifact.
    pub fn transition(self, event: RedactionEvent) -> Result<Self, DomainError> {
        use RedactionEvent::*;
        use RedactionStatus::*;
        match (self, event) {
            (Raw, ApplyAutoRules | OpenCanvas) => Ok(Redacting),
            (Redacting, UpdateMaskOrPolicy | ApplyAutoRules | OpenCanvas) => Ok(Redacting),
            (Redacting, ConfirmRedaction) => Ok(RedactedConfirmed),
            (RedactedConfirmed, ReopenRedaction) => Ok(Redacting),
            (Raw | Redacting | RedactedConfirmed, DestroySession) => Ok(Destroyed),
            (Destroyed, _) => Err(DomainError::IllegalTransition("Destroyed is terminal")),
            _ => Err(DomainError::IllegalTransition(
                "illegal RedactionStatus transition",
            )),
        }
    }

    pub const fn invalidates_artifact(self, event: RedactionEvent) -> bool {
        matches!(
            (self, event),
            (Self::RedactedConfirmed, RedactionEvent::ReopenRedaction)
        )
    }
}

/// BC-2 extraction lifecycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum ExtractionStatus {
    Pending,
    Running,
    DraftReady,
    Failed { code: String, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractionEvent {
    StartLocalParse,
    StartVisionParse,
    ParseSucceeded,
    ParseFailed { code: String, message: String },
    RetryJob,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractionGuards {
    pub deterministic_mode: bool,
    pub sanitized_artifact_present: bool,
    pub redacted_confirmed: bool,
    pub consent_unconsumed: bool,
    pub consent_unexpired: bool,
    pub hash_matched: bool,
    pub schema_valid: bool,
    pub math_stripped: bool,
}

impl ExtractionStatus {
    pub fn transition(
        &self,
        event: ExtractionEvent,
        guards: ExtractionGuards,
    ) -> Result<Self, DomainError> {
        match (self, event) {
            (Self::Pending, ExtractionEvent::StartLocalParse) => {
                if guards.deterministic_mode && guards.sanitized_artifact_present {
                    Ok(Self::Running)
                } else {
                    Err(DomainError::IllegalTransition(
                        "local parse requires deterministic mode and SanitizedArtifact",
                    ))
                }
            }
            (Self::Pending, ExtractionEvent::StartVisionParse) => {
                if guards.redacted_confirmed
                    && guards.consent_unconsumed
                    && guards.consent_unexpired
                    && guards.hash_matched
                {
                    Ok(Self::Running)
                } else {
                    Err(DomainError::IllegalTransition(
                        "vision parse requires confirmed redaction and a valid consent token",
                    ))
                }
            }
            (Self::Running, ExtractionEvent::ParseSucceeded) => {
                if guards.schema_valid && guards.math_stripped {
                    Ok(Self::DraftReady)
                } else {
                    Err(DomainError::IllegalTransition(
                        "draft requires schema validation and ACL math stripping",
                    ))
                }
            }
            (Self::Running, ExtractionEvent::ParseFailed { code, message }) => {
                Ok(Self::Failed { code, message })
            }
            (Self::Failed { .. }, ExtractionEvent::RetryJob) => Ok(Self::Pending),
            (Self::DraftReady, _) => Err(DomainError::IllegalTransition("DraftReady is terminal")),
            _ => Err(DomainError::IllegalTransition(
                "illegal ExtractionStatus transition",
            )),
        }
    }
}

/// Three-state verification lamp. `Unverifiable` has no implicit edge to `Verified`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum VerificationStatus {
    Verified,
    Mismatch,
    Unverifiable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationEvent {
    Materialize,
    RowEdit,
    Undo,
    Redo,
    SetBalanceAnchors,
    ClearBalanceAnchors,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerificationCapability {
    pub has_printed_balance_column: bool,
    pub has_opening: bool,
    pub has_closing: bool,
}

impl VerificationCapability {
    pub const fn can_verify(self) -> bool {
        self.has_printed_balance_column || self.has_opening || self.has_closing
    }

    pub const fn unverifiable_isolated(self) -> bool {
        !self.has_printed_balance_column && !self.has_opening && !self.has_closing
    }
}

impl VerificationStatus {
    /// Derive the next lamp. Row edits never lift `Unverifiable` to `Verified`.
    pub fn evaluate(
        capability: VerificationCapability,
        discrepancy_zero: bool,
        chain_intact: bool,
        event: VerificationEvent,
        previous: Option<Self>,
    ) -> Self {
        if capability.unverifiable_isolated() {
            return Self::Unverifiable;
        }
        let next = if discrepancy_zero && chain_intact {
            Self::Verified
        } else {
            Self::Mismatch
        };
        if matches!(
            event,
            VerificationEvent::RowEdit | VerificationEvent::Undo | VerificationEvent::Redo
        ) && previous == Some(Self::Unverifiable)
            && capability.unverifiable_isolated()
        {
            return Self::Unverifiable;
        }
        next
    }
}

/// Heuristic duplicate human-resolution machine. No auto-delete edge exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum DuplicateResolution {
    Pending,
    ConfirmedDuplicate,
    MarkedDistinct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateEvent {
    HeuristicDetected,
    UserResolve(DuplicateResolution),
    Undo,
}

impl DuplicateResolution {
    pub fn transition(self, event: DuplicateEvent) -> Result<Self, DomainError> {
        match (self, event) {
            (_, DuplicateEvent::HeuristicDetected) => Ok(Self::Pending),
            (
                Self::Pending,
                DuplicateEvent::UserResolve(DuplicateResolution::ConfirmedDuplicate),
            ) => Ok(Self::ConfirmedDuplicate),
            (Self::Pending, DuplicateEvent::UserResolve(DuplicateResolution::MarkedDistinct)) => {
                Ok(Self::MarkedDistinct)
            }
            (
                Self::ConfirmedDuplicate,
                DuplicateEvent::UserResolve(DuplicateResolution::MarkedDistinct),
            ) => Ok(Self::MarkedDistinct),
            (
                Self::MarkedDistinct,
                DuplicateEvent::UserResolve(DuplicateResolution::ConfirmedDuplicate),
            ) => Ok(Self::ConfirmedDuplicate),
            (Self::ConfirmedDuplicate | Self::MarkedDistinct, DuplicateEvent::Undo) => {
                Ok(Self::Pending)
            }
            (_, DuplicateEvent::UserResolve(DuplicateResolution::Pending)) => Err(
                DomainError::IllegalTransition("Pending is not a user resolution target"),
            ),
            (Self::Pending, DuplicateEvent::Undo) => Ok(Self::Pending),
            _ => Err(DomainError::IllegalTransition(
                "illegal DuplicateResolution transition",
            )),
        }
    }

    /// System detection must never auto-confirm or auto-delete.
    pub const fn auto_delete_forbidden(self) -> bool {
        true
    }
}

/// Export gate lamp used by BC-5. Force-ack is bound to `ledger_revision`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum ExportGate {
    Allowed,
    AllowedWithWarning,
    BlockedByMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MismatchedStatementSummary {
    #[ts(type = "string")]
    pub statement_id: StatementId,
    pub display_name: String,
    #[ts(type = "number")]
    pub ledger_revision: u64,
    pub summary_discrepancy: MoneyTotal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ForceExportAcknowledgment {
    pub acknowledged_mismatches: Vec<MismatchedStatementSummary>,
    pub user_note: Option<String>,
    pub acknowledged_at_utc: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportGateInput {
    pub statement_id: StatementId,
    pub display_name: String,
    pub ledger_revision: u64,
    pub status: VerificationStatus,
    pub summary_discrepancy: Option<MoneyTotal>,
}

impl ExportGate {
    pub fn evaluate(
        statements: &[ExportGateInput],
        ack: Option<&ForceExportAcknowledgment>,
    ) -> Result<Self, DomainError> {
        let mismatches: Vec<MismatchedStatementSummary> = statements
            .iter()
            .filter(|s| s.status == VerificationStatus::Mismatch)
            .map(|s| MismatchedStatementSummary {
                statement_id: s.statement_id,
                display_name: s.display_name.clone(),
                ledger_revision: s.ledger_revision,
                summary_discrepancy: s
                    .summary_discrepancy
                    .unwrap_or(MoneyTotal::new(0, crate::currency::CurrencyCode::CNY)),
            })
            .collect();

        if mismatches.is_empty() {
            let has_unverifiable = statements
                .iter()
                .any(|s| s.status == VerificationStatus::Unverifiable);
            return Ok(if has_unverifiable {
                Self::AllowedWithWarning
            } else {
                Self::Allowed
            });
        }

        let Some(ack) = ack else {
            return Ok(Self::BlockedByMismatch);
        };

        if ack.acknowledged_mismatches.len() != mismatches.len() {
            return Err(DomainError::StaleForceExportAck);
        }
        for current in &mismatches {
            let matched = ack.acknowledged_mismatches.iter().any(|acked| {
                acked.statement_id == current.statement_id
                    && acked.ledger_revision == current.ledger_revision
                    && acked.summary_discrepancy == current.summary_discrepancy
            });
            if !matched {
                return Err(DomainError::StaleForceExportAck);
            }
        }
        Ok(Self::AllowedWithWarning)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currency::CurrencyCode;
    use uuid::Uuid;

    fn guards_ok() -> ExtractionGuards {
        ExtractionGuards {
            deterministic_mode: true,
            sanitized_artifact_present: true,
            redacted_confirmed: true,
            consent_unconsumed: true,
            consent_unexpired: true,
            hash_matched: true,
            schema_valid: true,
            math_stripped: true,
        }
    }

    #[test]
    fn redaction_happy_path_and_reopen_invalidates() {
        let status = RedactionStatus::Raw
            .transition(RedactionEvent::OpenCanvas)
            .unwrap();
        assert_eq!(status, RedactionStatus::Redacting);
        let status = status.transition(RedactionEvent::ConfirmRedaction).unwrap();
        assert_eq!(status, RedactionStatus::RedactedConfirmed);
        assert!(status.invalidates_artifact(RedactionEvent::ReopenRedaction));
        let status = status.transition(RedactionEvent::ReopenRedaction).unwrap();
        assert_eq!(status, RedactionStatus::Redacting);
        assert!(RedactionStatus::Raw
            .transition(RedactionEvent::ConfirmRedaction)
            .is_err());
    }

    #[test]
    fn extraction_requires_guards() {
        let mut guards = guards_ok();
        guards.sanitized_artifact_present = false;
        assert!(ExtractionStatus::Pending
            .transition(ExtractionEvent::StartLocalParse, guards)
            .is_err());
        let running = ExtractionStatus::Pending
            .transition(ExtractionEvent::StartLocalParse, guards_ok())
            .unwrap();
        let ready = running
            .transition(ExtractionEvent::ParseSucceeded, guards_ok())
            .unwrap();
        assert_eq!(ready, ExtractionStatus::DraftReady);
        let failed = ExtractionStatus::Running
            .transition(
                ExtractionEvent::ParseFailed {
                    code: "PARSE".into(),
                    message: "bad".into(),
                },
                guards_ok(),
            )
            .unwrap();
        assert!(matches!(failed, ExtractionStatus::Failed { .. }));
        assert_eq!(
            failed
                .transition(ExtractionEvent::RetryJob, guards_ok())
                .unwrap(),
            ExtractionStatus::Pending
        );
    }

    #[test]
    fn unverifiable_has_no_implicit_verified_edge() {
        let isolated = VerificationCapability {
            has_printed_balance_column: false,
            has_opening: false,
            has_closing: false,
        };
        let status = VerificationStatus::evaluate(
            isolated,
            true,
            true,
            VerificationEvent::RowEdit,
            Some(VerificationStatus::Unverifiable),
        );
        assert_eq!(status, VerificationStatus::Unverifiable);

        let capable = VerificationCapability {
            has_printed_balance_column: false,
            has_opening: true,
            has_closing: true,
        };
        assert_eq!(
            VerificationStatus::evaluate(
                capable,
                true,
                true,
                VerificationEvent::SetBalanceAnchors,
                Some(VerificationStatus::Unverifiable),
            ),
            VerificationStatus::Verified
        );
    }

    #[test]
    fn duplicate_resolution_undo_and_no_auto_delete() {
        let pending = DuplicateResolution::Pending;
        assert!(pending.auto_delete_forbidden());
        assert!(pending
            .transition(DuplicateEvent::UserResolve(DuplicateResolution::Pending))
            .is_err());
        let confirmed = pending
            .transition(DuplicateEvent::UserResolve(
                DuplicateResolution::ConfirmedDuplicate,
            ))
            .unwrap();
        assert_eq!(
            confirmed.transition(DuplicateEvent::Undo).unwrap(),
            DuplicateResolution::Pending
        );
        let distinct = pending
            .transition(DuplicateEvent::UserResolve(
                DuplicateResolution::MarkedDistinct,
            ))
            .unwrap();
        assert_eq!(
            distinct
                .transition(DuplicateEvent::UserResolve(
                    DuplicateResolution::ConfirmedDuplicate,
                ))
                .unwrap(),
            DuplicateResolution::ConfirmedDuplicate
        );
    }

    #[test]
    fn export_gate_blocks_mismatch_until_revision_bound_ack() {
        let statement_id = Uuid::nil();
        let mismatch = ExportGateInput {
            statement_id,
            display_name: "stmt".into(),
            ledger_revision: 3,
            status: VerificationStatus::Mismatch,
            summary_discrepancy: Some(MoneyTotal::new(-200, CurrencyCode::CNY)),
        };
        assert_eq!(
            ExportGate::evaluate(std::slice::from_ref(&mismatch), None).unwrap(),
            ExportGate::BlockedByMismatch
        );
        let stale = ForceExportAcknowledgment {
            acknowledged_mismatches: vec![MismatchedStatementSummary {
                statement_id,
                display_name: "stmt".into(),
                ledger_revision: 2,
                summary_discrepancy: MoneyTotal::new(-200, CurrencyCode::CNY),
            }],
            user_note: None,
            acknowledged_at_utc: "2026-12-29T00:00:00Z".into(),
        };
        assert_eq!(
            ExportGate::evaluate(std::slice::from_ref(&mismatch), Some(&stale)),
            Err(DomainError::StaleForceExportAck)
        );
        let fresh = ForceExportAcknowledgment {
            acknowledged_mismatches: vec![MismatchedStatementSummary {
                statement_id,
                display_name: "stmt".into(),
                ledger_revision: 3,
                summary_discrepancy: MoneyTotal::new(-200, CurrencyCode::CNY),
            }],
            user_note: None,
            acknowledged_at_utc: "2026-12-29T00:00:00Z".into(),
        };
        assert_eq!(
            ExportGate::evaluate(&[mismatch], Some(&fresh)).unwrap(),
            ExportGate::AllowedWithWarning
        );
    }
}
