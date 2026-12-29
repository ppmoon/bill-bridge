//! BC-5 export gate. Renderers are `pub(crate)` and reachable only through [`export_with_gate`].

#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_possible_truncation
)]
#![forbid(unsafe_code)]

mod csv;
mod date_util;
mod error;
mod gate;
mod hash;
mod money_fmt;
mod types;

pub(crate) mod renderer;

pub use error::ExportError;
pub use types::{
    BeancountAccountMapping, ExportArtifact, ExportBlockedDetails, ExportId, ExportRequest,
    ExportTargetFormat, GateDecision,
};

use uuid::Uuid;

use crate::gate::evaluate_gate;
use crate::hash::sha256_hex;
use crate::types::GateDecision as Decision;

/// Sole public export entry. Callers cannot invoke renderer modules directly.
pub fn export_with_gate(request: ExportRequest) -> Result<ExportArtifact, ExportError> {
    let outcome = evaluate_gate(&request.ledgers, request.force_ack.as_ref())?;
    let verified_balance_assertions = matches!(outcome.decision, Decision::AllowedVerified);
    let payload = renderer::render(
        request.target_format,
        &request.ledgers,
        outcome.warning_header.as_deref(),
        request.beancount_mapping.as_ref(),
        verified_balance_assertions,
    )?;
    let payload_sha256 = sha256_hex(payload.as_bytes());
    let filename = format!(
        "billbridge-{}.{}",
        request.target_format.as_str(),
        request.target_format.file_extension()
    );
    Ok(ExportArtifact {
        id: Uuid::new_v4(),
        session_id: request.session_id,
        target_format: request.target_format,
        source_statement_ids: request.ledgers.iter().map(|ledger| ledger.id).collect(),
        gate_decision: outcome.decision,
        filename,
        warning_header: outcome.warning_header,
        payload_sha256,
        payload_text: payload,
        created_at_utc: request.created_at_utc,
    })
}

/// Workspace wiring probe used by `bill-server`.
pub fn crate_ready() -> bool {
    true
}
