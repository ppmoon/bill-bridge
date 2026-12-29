use sha2::{Digest, Sha256};

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

/// First 32 hex characters of SHA-256, used as a deterministic OFX FITID.
pub(crate) fn sha256_fitid(material: &str) -> String {
    let digest = Sha256::digest(material.as_bytes());
    hex::encode(digest)[..32].to_string()
}

pub(crate) fn normalize_counterparty(value: &str) -> String {
    value.trim().to_lowercase()
}
