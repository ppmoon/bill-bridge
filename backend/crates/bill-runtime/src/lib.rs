//! BC-6 in-memory runtime. This is the only workspace crate allowed to depend on `reqwest`.

#![forbid(unsafe_code)]

use bill_parser::{
    VisionClientError, VisionClientPort, VisionExtractRequest, VisionExtractResponse,
};

/// Holds the process-wide HTTP client. Full `EgressGuard` lands in M1b.
pub struct RuntimeVisionClient {
    http: reqwest::Client,
}

impl RuntimeVisionClient {
    pub fn new() -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder().build()?;
        Ok(Self { http })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }
}

impl VisionClientPort for RuntimeVisionClient {
    fn complete_json(
        &self,
        _request: &VisionExtractRequest,
    ) -> Result<VisionExtractResponse, VisionClientError> {
        // M0a wires the port and the reqwest dependency; live egress is M1b/M2b.
        let _ = &self.http;
        Err(VisionClientError::ConsentRequired)
    }
}

#[cfg(test)]
mod tests {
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
    }
}
