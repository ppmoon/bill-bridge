use bill_domain::{StatementLedger, VerificationStatus};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Honest trust metadata attached to every Playbook result.
/// `Unverifiable` is never reported as `Verified`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case", rename = "DataTrustSummaryDto")]
pub enum DataTrustSummary {
    Verified,
    ContainsUnverifiable,
    ContainsMismatch,
}

/// Domain-model alias used by Playbook UI banners.
pub type DataTrustBanner = DataTrustSummary;

/// Summarize source-ledger verification lamps.
/// Any `Mismatch` dominates; otherwise any `Unverifiable` stays amber.
pub fn summarize_trust(ledgers: &[&StatementLedger]) -> DataTrustSummary {
    let mut any_unverifiable = false;
    for ledger in ledgers {
        match ledger.report.status {
            VerificationStatus::Mismatch => return DataTrustSummary::ContainsMismatch,
            VerificationStatus::Unverifiable => any_unverifiable = true,
            VerificationStatus::Verified => {}
        }
    }
    if any_unverifiable {
        DataTrustSummary::ContainsUnverifiable
    } else {
        DataTrustSummary::Verified
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bill_domain::{
        empty_report, AnchorSource, BalanceAnchors, CurrencyCode, StatementMetadata,
        VerificationStatus,
    };
    use uuid::Uuid;

    fn ledger_with_status(status: VerificationStatus) -> StatementLedger {
        let id = Uuid::from_u128(1);
        let mut report = empty_report(id, CurrencyCode::CNY);
        report.status = status;
        StatementLedger {
            id,
            session_id: Uuid::from_u128(2),
            revision: 0,
            metadata: StatementMetadata {
                display_name: "t".into(),
                account_label: "a".into(),
                currency: CurrencyCode::CNY,
                period: None,
                has_printed_balance_column: status != VerificationStatus::Unverifiable,
                source_document_id: Uuid::from_u128(3),
            },
            balance_anchors: BalanceAnchors {
                opening_balance: None,
                closing_balance: None,
                anchor_source: AnchorSource::None,
            },
            rows: Vec::new(),
            report,
        }
    }

    #[test]
    fn unverifiable_never_becomes_verified() {
        let unverifiable = ledger_with_status(VerificationStatus::Unverifiable);
        let verified = ledger_with_status(VerificationStatus::Verified);
        assert_eq!(
            summarize_trust(&[&unverifiable]),
            DataTrustSummary::ContainsUnverifiable
        );
        assert_eq!(
            summarize_trust(&[&verified, &unverifiable]),
            DataTrustSummary::ContainsUnverifiable
        );
    }

    #[test]
    fn mismatch_dominates_unverifiable() {
        let mismatch = ledger_with_status(VerificationStatus::Mismatch);
        let unverifiable = ledger_with_status(VerificationStatus::Unverifiable);
        assert_eq!(
            summarize_trust(&[&mismatch, &unverifiable]),
            DataTrustSummary::ContainsMismatch
        );
    }
}
