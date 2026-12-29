use std::fmt;

use bill_domain::{ArtifactId, DocumentId, Sha256Hex};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Sanitized payload. Zeroized on drop; never serialized as raw document bytes.
#[derive(Zeroize, ZeroizeOnDrop)]
pub enum SanitizedPayload {
    MaskedText(String),
    RedactedPngFrames(Vec<Vec<u8>>),
}

impl SanitizedPayload {
    pub fn byte_len(&self) -> usize {
        match self {
            Self::MaskedText(text) => text.len(),
            Self::RedactedPngFrames(frames) => frames.iter().map(Vec::len).sum(),
        }
    }

    pub fn sha256_hex(&self) -> Sha256Hex {
        let mut hasher = Sha256::new();
        match self {
            Self::MaskedText(text) => hasher.update(text.as_bytes()),
            Self::RedactedPngFrames(frames) => {
                for frame in frames {
                    hasher.update((frame.len() as u64).to_le_bytes());
                    hasher.update(frame);
                }
            }
        }
        hex_encode(&hasher.finalize())
    }
}

impl fmt::Debug for SanitizedPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MaskedText(_) => f.write_str("SanitizedPayload::MaskedText([REDACTED])"),
            Self::RedactedPngFrames(frames) => write!(
                f,
                "SanitizedPayload::RedactedPngFrames(count={})",
                frames.len()
            ),
        }
    }
}

/// Immutable redacted artifact. The only payload `EgressGuard` will accept.
pub struct SanitizedArtifact {
    pub id: ArtifactId,
    pub document_id: DocumentId,
    pub sanitized_hash: Sha256Hex,
    pub payload: SanitizedPayload,
    pub confirmed_at_utc: String,
}

impl SanitizedArtifact {
    pub fn from_payload(
        id: ArtifactId,
        document_id: DocumentId,
        payload: SanitizedPayload,
        confirmed_at_utc: String,
    ) -> Self {
        let sanitized_hash = payload.sha256_hex();
        Self {
            id,
            document_id,
            sanitized_hash,
            payload,
            confirmed_at_utc,
        }
    }

    pub fn byte_len(&self) -> usize {
        self.payload.byte_len()
    }
}

impl fmt::Debug for SanitizedArtifact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SanitizedArtifact")
            .field("id", &self.id)
            .field("document_id", &self.document_id)
            .field("sanitized_hash", &self.sanitized_hash)
            .field("payload", &self.payload)
            .field("confirmed_at_utc", &self.confirmed_at_utc)
            .finish()
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn hash_is_stable_and_payload_debug_is_redacted() {
        let payload = SanitizedPayload::MaskedText("masked".into());
        let hash = payload.sha256_hex();
        assert_eq!(hash.len(), 64);
        assert_eq!(hash, payload.sha256_hex());
        let artifact = SanitizedArtifact::from_payload(
            Uuid::nil(),
            Uuid::nil(),
            payload,
            "2026-12-29T00:00:00Z".into(),
        );
        let rendered = format!("{artifact:?}");
        assert!(rendered.contains("[REDACTED]"));
        assert!(!rendered.contains("masked"));
    }
}
