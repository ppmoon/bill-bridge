use std::sync::Arc;
use std::time::Duration;

use bill_parser::{
    VisionClientError, VisionClientPort, VisionExtractRequest, VisionExtractResponse,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::artifact::{SanitizedArtifact, SanitizedPayload};
use crate::consent::ProviderConsentToken;
use crate::error::RuntimeError;
use crate::session::{SessionHandle, SessionStore};
use crate::ssrf::{assert_resolved_safe, endpoint_from_provider, validate_egress_url};

/// Default upstream timeout. Tests override this with a short duration.
pub const DEFAULT_VISION_TIMEOUT: Duration = Duration::from_secs(60);

/// Outbound vision client. Compile-time signature accepts only sanitized artifacts.
pub struct EgressGuard {
    http: reqwest::Client,
    timeout: Duration,
}

impl EgressGuard {
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_timeout(DEFAULT_VISION_TIMEOUT)
    }

    pub fn with_timeout(timeout: Duration) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { http, timeout })
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Session-backed extract: consume the consent token under the `SessionRuntime` mutex,
    /// release the lock, then perform network I/O.
    pub async fn extract_for_session(
        &self,
        store: &SessionStore,
        session_id: bill_domain::SessionId,
        artifact: &SanitizedArtifact,
        token_id: Uuid,
    ) -> Result<VisionExtractResponse, RuntimeError> {
        let handle = store.get(session_id).await?;
        self.extract_with_handle(&handle, artifact, token_id, store.clock().now())
            .await
    }

    pub async fn extract_with_handle(
        &self,
        handle: &SessionHandle,
        artifact: &SanitizedArtifact,
        token_id: Uuid,
        now: std::time::SystemTime,
    ) -> Result<VisionExtractResponse, RuntimeError> {
        let consumed = {
            let mut runtime = handle.lock().await;
            runtime.consume_consent_token(token_id, &artifact.sanitized_hash, now)?
            // MutexGuard dropped here, before network I/O.
        };
        self.dispatch(artifact, &consumed).await
    }

    /// Compile-time egress gate. `RawDocumentBytes` cannot be passed to this method.
    /// Prefer [`Self::extract_for_session`] so consumption is atomic across cloned tokens.
    pub async fn complete_sanitized(
        &self,
        artifact: &SanitizedArtifact,
        token: &mut ProviderConsentToken,
    ) -> Result<VisionExtractResponse, RuntimeError> {
        token.assert_consumable(&artifact.sanitized_hash, std::time::SystemTime::now())?;
        token.consumed = true;
        self.dispatch(artifact, token).await
    }

    async fn dispatch(
        &self,
        artifact: &SanitizedArtifact,
        token: &ProviderConsentToken,
    ) -> Result<VisionExtractResponse, RuntimeError> {
        let endpoint = endpoint_from_provider(&token.target_provider)?;
        let url = validate_egress_url(&endpoint)?;
        assert_resolved_safe(&url).await?;

        let body = build_request_body(artifact, token);
        let response = self
            .http
            .post(url)
            .json(&body)
            .send()
            .await
            .map_err(map_reqwest_error)?;

        let status = response.status();
        if status.as_u16() == 429 {
            return Err(RuntimeError::VisionRateLimited);
        }
        if status.as_u16() == 504 || status.as_u16() == 408 {
            return Err(RuntimeError::VisionProviderTimeout);
        }
        if !status.is_success() {
            return Err(RuntimeError::VisionSchemaInvalid);
        }

        let text = response.text().await.map_err(map_reqwest_error)?;
        validate_json_schema(&text)?;
        Ok(VisionExtractResponse { json_body: text })
    }
}

impl VisionClientPort for EgressGuard {
    fn complete_json(
        &self,
        _request: &VisionExtractRequest,
    ) -> Result<VisionExtractResponse, VisionClientError> {
        // Untyped port calls cannot carry a consent token; refuse rather than egress.
        Err(VisionClientError::ConsentRequired)
    }
}

/// Backward-compatible alias used by the M0a server link check.
pub struct RuntimeVisionClient {
    inner: EgressGuard,
}

impl RuntimeVisionClient {
    pub fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            inner: EgressGuard::new()?,
        })
    }

    pub fn guard(&self) -> &EgressGuard {
        &self.inner
    }
}

impl VisionClientPort for RuntimeVisionClient {
    fn complete_json(
        &self,
        request: &VisionExtractRequest,
    ) -> Result<VisionExtractResponse, VisionClientError> {
        self.inner.complete_json(request)
    }
}

fn build_request_body(artifact: &SanitizedArtifact, token: &ProviderConsentToken) -> Value {
    match &artifact.payload {
        SanitizedPayload::MaskedText(text) => json!({
            "model": token.target_model,
            "sanitized_hash": artifact.sanitized_hash,
            "sanitized_text": text,
        }),
        SanitizedPayload::RedactedPngFrames(frames) => json!({
            "model": token.target_model,
            "sanitized_hash": artifact.sanitized_hash,
            "frame_count": frames.len(),
            "sanitized_png_frames_base64": frames.iter().map(|frame| base64_encode(frame)).collect::<Vec<_>>(),
        }),
    }
}

fn validate_json_schema(body: &str) -> Result<(), RuntimeError> {
    let value: Value = serde_json::from_str(body).map_err(|_| RuntimeError::VisionSchemaInvalid)?;
    if value.is_object() || value.is_array() {
        Ok(())
    } else {
        Err(RuntimeError::VisionSchemaInvalid)
    }
}

fn map_reqwest_error(err: reqwest::Error) -> RuntimeError {
    if err.is_timeout() {
        RuntimeError::VisionProviderTimeout
    } else {
        RuntimeError::VisionTransport
    }
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < bytes.len() {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

/// Shared store + guard used by the HTTP layer.
#[derive(Clone)]
pub struct RuntimeHandle {
    pub store: Arc<SessionStore>,
    pub egress: Arc<EgressGuard>,
}

impl RuntimeHandle {
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_timeout(DEFAULT_VISION_TIMEOUT)
    }

    pub fn with_timeout(timeout: Duration) -> Result<Self, reqwest::Error> {
        Ok(Self {
            store: Arc::new(SessionStore::new()),
            egress: Arc::new(EgressGuard::with_timeout(timeout)?),
        })
    }
}
