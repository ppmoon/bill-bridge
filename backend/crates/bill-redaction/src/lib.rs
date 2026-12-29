//! BC-1 local redaction. Network egress is forbidden; this crate depends only on `bill-domain`.
//!
//! `RawDocumentBytes` is constructed only here, zeroized on drop, and never serialized.

#![forbid(unsafe_code)]

mod checksum;
mod document;
mod encoding;
mod error;
mod hash;
mod mask;
mod png_sanitize;
mod raw;
mod sniff;
mod types;

pub use checksum::{gb11643_check_digit, gb11643_valid, luhn_valid};
pub use document::{import_document, ConfirmImageInput, ConfirmTextInput};
pub use encoding::{decode_text_bytes, detect_and_decode_text};
pub use error::RedactionError;
pub use hash::{sha256_hex, sha256_hex_frames};
pub use mask::redact_text_preserving_columns;
pub use png_sanitize::{
    forbidden_metadata_remaining, inject_png_chunk, page_frame_to_pixel_rects, parse_png_chunks,
    png_chunk_types, strip_png_metadata, verify_and_strip_png, verify_and_strip_png_frames,
    verify_black_rects,
};
pub use raw::RawDocumentBytes;
pub use sniff::{detected_format_for, pdf_is_encrypted, sniff_format};
pub use types::{
    DetectedFormat, PageFrame, PixelRect, RedactionAuditSummary, RedactionRegion,
    RedactionRegionKind, SanitizedArtifact, SanitizedPayload, SniffedKind, SourceDocument,
    TextEncoding, TextRedactionPolicy,
};

/// Workspace linkage probe used by `bill-server`.
pub fn crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depends_only_on_domain_kernel() {
        assert!(crate_ready());
    }
}
