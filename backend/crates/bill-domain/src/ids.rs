use uuid::Uuid;

/// Session identifier.
pub type SessionId = Uuid;
/// Source document identifier.
pub type DocumentId = Uuid;
/// Sanitized artifact identifier.
pub type ArtifactId = Uuid;
/// Extraction job identifier.
pub type ExtractionJobId = Uuid;
/// Statement ledger identifier.
pub type StatementId = Uuid;
/// Transaction row identifier.
pub type TransactionId = Uuid;
/// Duplicate cluster identifier.
pub type ClusterId = Uuid;
/// Internal transfer pair identifier.
pub type TransferPairId = Uuid;

/// SHA-256 hex digest string.
pub type Sha256Hex = String;

/// Deterministic UUID derived from canonical bytes. Used for duplicate cluster IDs
/// so detection stays reproducible without OS randomness.
pub fn deterministic_uuid(namespace: &str, parts: &[&[u8]]) -> Uuid {
    let mut hash: u128 = 0xcbf29ce484222325;
    for byte in namespace.as_bytes() {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    for part in parts {
        for byte in *part {
            hash ^= u128::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    // Set UUID version 8 (custom) and RFC 4122 variant bits.
    let mut bytes = hash.to_be_bytes();
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}
