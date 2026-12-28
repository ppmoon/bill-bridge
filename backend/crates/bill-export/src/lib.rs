//! BC-5 export gate. Renderers are `pub(crate)` and reachable only through [`export_with_gate`].

#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_possible_truncation
)]
#![forbid(unsafe_code)]

pub(crate) mod renderer;

use bill_domain::CurrencyCode;

/// Gate decision placeholder for M0a. Full `ExportGate` lands in M3b.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateDecision {
    Allowed,
    BlockedByMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportPlaceholder {
    pub decision: GateDecision,
    pub payload: Vec<u8>,
}

/// Sole public export entry. Callers cannot invoke renderer modules directly.
pub fn export_with_gate(blocked_by_mismatch: bool) -> Result<ExportPlaceholder, GateDecision> {
    if blocked_by_mismatch {
        return Err(GateDecision::BlockedByMismatch);
    }
    let _ = CurrencyCode::CNY;
    Ok(ExportPlaceholder {
        decision: GateDecision::Allowed,
        payload: renderer::render_placeholder(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_blocks_mismatch_and_allows_clean_export() {
        assert_eq!(export_with_gate(true), Err(GateDecision::BlockedByMismatch));
        let artifact = export_with_gate(false).expect("allowed");
        assert_eq!(artifact.decision, GateDecision::Allowed);
        assert!(!artifact.payload.is_empty());
    }
}
