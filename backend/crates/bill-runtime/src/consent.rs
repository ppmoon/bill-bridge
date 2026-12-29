use std::time::{Duration, SystemTime};

use bill_domain::{SessionId, Sha256Hex};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::clock::{format_utc, parse_utc};
use crate::error::RuntimeError;

/// Default one-time consent TTL. Tokens expire quickly so a leaked id cannot be reused later.
pub const DEFAULT_CONSENT_TTL: Duration = Duration::from_secs(5 * 60);

/// One-time provider authorization bound to a single `sanitized_hash`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ProviderConsentTokenDto")]
pub struct ProviderConsentToken {
    #[ts(type = "string")]
    pub token_id: Uuid,
    #[ts(type = "string")]
    pub session_id: SessionId,
    pub sanitized_hash: Sha256Hex,
    pub target_provider: String,
    pub target_model: String,
    pub issued_at_utc: String,
    pub expires_at_utc: String,
    pub consumed: bool,
}

impl ProviderConsentToken {
    pub fn issue(
        session_id: SessionId,
        sanitized_hash: Sha256Hex,
        target_provider: String,
        target_model: String,
        now: SystemTime,
        ttl: Duration,
    ) -> Self {
        Self {
            token_id: Uuid::new_v4(),
            session_id,
            sanitized_hash,
            target_provider,
            target_model,
            issued_at_utc: format_utc(now),
            expires_at_utc: format_utc(now + ttl),
            consumed: false,
        }
    }

    pub fn expires_at(&self) -> Option<SystemTime> {
        parse_utc(&self.expires_at_utc)
    }

    /// Local check used only after the session mutex has copied the canonical token.
    pub fn assert_consumable(
        &self,
        sanitized_hash: &str,
        now: SystemTime,
    ) -> Result<(), RuntimeError> {
        if self.consumed {
            return Err(RuntimeError::EgressConsentRequired);
        }
        let expires_at = self
            .expires_at()
            .ok_or(RuntimeError::EgressConsentRequired)?;
        if now >= expires_at {
            return Err(RuntimeError::EgressConsentRequired);
        }
        if self.sanitized_hash != sanitized_hash {
            return Err(RuntimeError::ConsentHashMismatch);
        }
        Ok(())
    }
}
