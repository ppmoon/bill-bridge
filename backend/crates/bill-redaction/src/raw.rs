use std::fmt;

use zeroize::{Zeroize, ZeroizeOnDrop};

/// Compile-time isolated original file bytes. Never implements `Serialize`.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct RawDocumentBytes(Vec<u8>);

impl RawDocumentBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Explicit wipe used by tests and session destroy. Drop also zeroizes.
    pub fn wipe(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for RawDocumentBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RawDocumentBytes([REDACTED])")
    }
}

impl AsRef<[u8]> for RawDocumentBytes {
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}
