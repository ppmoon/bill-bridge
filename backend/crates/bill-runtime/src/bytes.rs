use std::fmt;

use zeroize::{Zeroize, ZeroizeOnDrop};

/// Compile-time isolated raw document bytes. Never implements `Serialize`.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct RawDocumentBytes(Vec<u8>);

impl RawDocumentBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for RawDocumentBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RawDocumentBytes([REDACTED])")
    }
}

/// Generic sensitive buffer that zeroizes on drop and never serializes.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct SensitiveBytes(Vec<u8>);

impl SensitiveBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for SensitiveBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SensitiveBytes([REDACTED])")
    }
}

/// In-memory BYOK API key. Zeroized on drop; `Debug` never prints the secret.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct ByokSecret(String);

impl ByokSecret {
    pub fn new(secret: String) -> Self {
        Self(secret)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ByokSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ByokSecret([REDACTED])")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_document_bytes_debug_is_redacted() {
        let raw = RawDocumentBytes::new(b"secret-card-4111111111111111".to_vec());
        let rendered = format!("{raw:?}");
        assert_eq!(rendered, "RawDocumentBytes([REDACTED])");
        assert!(!rendered.contains("4111"));
        assert_eq!(raw.len(), 28);
    }

    #[test]
    fn zeroize_clears_buffer_before_drop() {
        let mut raw = RawDocumentBytes::new(vec![1, 2, 3, 4]);
        raw.0.zeroize();
        assert!(raw.0.iter().all(|b| *b == 0));
    }
}
