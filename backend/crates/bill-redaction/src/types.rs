use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use bill_domain::{ArtifactId, DocumentId, RedactionStatus, SessionId, Sha256Hex};

/// File format after magic sniffing. CSV dialects stay coarse until `bill-parser`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetectedFormat {
    TextPdf,
    ScannedPdf,
    ImageScreenshot,
    CsvWechat,
    CsvAlipay,
    CsvBankGeneric,
}

impl DetectedFormat {
    pub const fn is_image_like(self) -> bool {
        matches!(
            self,
            Self::TextPdf | Self::ScannedPdf | Self::ImageScreenshot
        )
    }

    pub const fn is_text_like(self) -> bool {
        matches!(
            self,
            Self::CsvWechat | Self::CsvAlipay | Self::CsvBankGeneric
        )
    }
}

/// Coarse sniff result before CSV dialect classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SniffedKind {
    Pdf,
    Png,
    Jpeg,
    CsvText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Gb18030,
    Binary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactionRegionKind {
    HeaderPreset,
    FooterPreset,
    ManualBrush,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionRegion {
    pub region_id: uuid::Uuid,
    pub kind: RedactionRegionKind,
    /// Normalized 0..=10000 box `[x0, y0, x1, y1]`.
    pub bbox_norm: [u16; 4],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFrame {
    pub page_index: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub regions: Vec<RedactionRegion>,
}

/// Axis-aligned pixel rectangle `(x, y, w, h)` used for black-pixel verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl PixelRect {
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRedactionPolicy {
    pub mask_bank_card: bool,
    pub mask_id_number: bool,
    pub mask_phone: bool,
    pub mask_email: bool,
    /// Digits of a Luhn-valid card to keep. Default 4. `0` masks the whole number.
    pub bank_card_keep_last: u8,
    pub custom_keywords: Vec<String>,
}

impl Default for TextRedactionPolicy {
    fn default() -> Self {
        Self {
            mask_bank_card: true,
            mask_id_number: true,
            mask_phone: true,
            mask_email: true,
            bank_card_keep_last: 4,
            custom_keywords: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RedactionAuditSummary {
    pub bank_cards_masked: u32,
    pub id_numbers_masked: u32,
    pub phones_masked: u32,
    pub emails_masked: u32,
    pub keywords_masked: u32,
}

/// Immutable sanitized payload. Zeroized when the artifact is dropped or reopened.
#[derive(Zeroize, ZeroizeOnDrop)]
pub enum SanitizedPayload {
    MaskedText(String),
    RedactedPngFrames(Vec<Vec<u8>>),
}

impl SanitizedPayload {
    pub fn masked_text(&self) -> Option<&str> {
        match self {
            Self::MaskedText(text) => Some(text),
            Self::RedactedPngFrames(_) => None,
        }
    }

    pub fn png_frames(&self) -> Option<&[Vec<u8>]> {
        match self {
            Self::MaskedText(_) => None,
            Self::RedactedPngFrames(frames) => Some(frames),
        }
    }
}

/// Immutable redaction product. The only payload allowed to leave BC-1.
pub struct SanitizedArtifact {
    pub id: ArtifactId,
    pub document_id: DocumentId,
    pub sanitized_hash: Sha256Hex,
    pub payload: SanitizedPayload,
    pub confirmed_at_utc: String,
}

/// In-memory source document. `raw_bytes` is released on confirm (BLK-02).
pub struct SourceDocument {
    pub id: DocumentId,
    pub session_id: SessionId,
    pub original_filename: String,
    pub detected_format: DetectedFormat,
    pub encoding: TextEncoding,
    pub status: RedactionStatus,
    pub text_policy: Option<TextRedactionPolicy>,
    pub pages: Vec<PageFrame>,
    pub(crate) raw_bytes: Option<crate::raw::RawDocumentBytes>,
    pub active_artifact_id: Option<ArtifactId>,
    pub(crate) active_artifact: Option<SanitizedArtifact>,
}

impl SourceDocument {
    pub fn raw_bytes_present(&self) -> bool {
        self.raw_bytes.is_some()
    }

    /// Borrow original bytes while they remain resident. Never serialized.
    pub fn raw_bytes_slice(&self) -> Option<&[u8]> {
        self.raw_bytes
            .as_ref()
            .map(crate::raw::RawDocumentBytes::as_slice)
    }

    pub fn raw_byte_len(&self) -> usize {
        self.raw_bytes
            .as_ref()
            .map(crate::raw::RawDocumentBytes::len)
            .unwrap_or(0)
    }

    pub fn sanitized_payload_len(&self) -> usize {
        match self
            .active_artifact
            .as_ref()
            .map(|artifact| &artifact.payload)
        {
            Some(SanitizedPayload::MaskedText(text)) => text.len(),
            Some(SanitizedPayload::RedactedPngFrames(frames)) => frames.iter().map(Vec::len).sum(),
            None => 0,
        }
    }

    pub fn sanitized_artifact(&self) -> Option<&SanitizedArtifact> {
        self.active_artifact.as_ref()
    }
}
