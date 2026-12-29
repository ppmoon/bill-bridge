use bill_domain::StatementLedger;

use crate::error::PlaybookError;
use crate::types::{AnalysisScope, CustomPlaybookResult};

/// Extension port for future local sandboxed Playbook scripts.
/// Implementations must stay in-process, read-only, and free of network or disk I/O.
pub trait LocalPlaybookScriptPort {
    fn script_hash(&self) -> &str;

    fn run(
        &self,
        ledgers: &[&StatementLedger],
        scope: &AnalysisScope,
    ) -> Result<CustomPlaybookResult, PlaybookError>;
}
