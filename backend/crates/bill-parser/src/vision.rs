/// Request handed to a vision provider after local redaction. Contains no raw document bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionExtractRequest {
    pub sanitized_hash: String,
    pub prompt: String,
    pub sanitized_png_frames: Vec<Vec<u8>>,
}

/// Opaque JSON payload returned by a vision provider. ACL validation happens in this crate later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionExtractResponse {
    pub json_body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisionClientError {
    ConsentRequired,
    Timeout,
    RateLimited,
    SchemaInvalid,
    Transport,
}

/// Dependency-inverted vision client. `bill-parser` never opens a socket; `bill-runtime` injects
/// an `EgressGuard`-protected implementation.
pub trait VisionClientPort: Send + Sync {
    fn complete_json(
        &self,
        request: &VisionExtractRequest,
    ) -> Result<VisionExtractResponse, VisionClientError>;
}
