//! BC-6 in-memory runtime. This is the only workspace crate allowed to depend on `reqwest`.

#![forbid(unsafe_code)]

mod artifact;
mod bytes;
mod clock;
mod consent;
mod egress;
mod error;
mod session;
mod ssrf;

pub use artifact::{SanitizedArtifact, SanitizedPayload};
pub use bytes::{ByokSecret, RawDocumentBytes, SensitiveBytes};
pub use clock::{format_utc, parse_utc, Clock, ManualClock, SystemClock};
pub use consent::{ProviderConsentToken, DEFAULT_CONSENT_TTL};
pub use egress::{EgressGuard, RuntimeHandle, RuntimeVisionClient, DEFAULT_VISION_TIMEOUT};
pub use error::RuntimeError;
pub use session::{
    SessionHandle, SessionRuntime, SessionStore, SourceDocument, DEFAULT_IDLE_TTL,
    DEFAULT_MEMORY_BUDGET_BYTES, MAX_DOCUMENT_BYTES,
};
pub use ssrf::{assert_resolved_safe, endpoint_from_provider, validate_egress_url};

#[cfg(test)]
mod tests {
    use bill_parser::{
        VisionClientError, VisionClientPort, VisionExtractRequest, VisionExtractResponse,
    };

    use super::*;

    #[test]
    fn vision_client_refuses_without_consent() {
        let client = RuntimeVisionClient::new().expect("client");
        let request = VisionExtractRequest {
            sanitized_hash: "abc".into(),
            prompt: "extract".into(),
            sanitized_png_frames: Vec::new(),
        };
        assert_eq!(
            client.complete_json(&request),
            Err(VisionClientError::ConsentRequired)
        );
        let _ = VisionExtractResponse {
            json_body: "{}".into(),
        };
    }
}
