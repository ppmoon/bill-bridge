use bill_domain::{deterministic_uuid, RedactionEvent, RedactionStatus, SessionId};
use uuid::Uuid;

use crate::encoding::detect_and_decode_text;
use crate::error::RedactionError;
use crate::hash::{sha256_hex, sha256_hex_frames};
use crate::mask::redact_text_preserving_columns;
use crate::png_sanitize::verify_and_strip_png_frames;
use crate::raw::RawDocumentBytes;
use crate::sniff::{detected_format_for, sniff_format};
use crate::types::{
    PageFrame, SanitizedArtifact, SanitizedPayload, SniffedKind, SourceDocument, TextEncoding,
    TextRedactionPolicy,
};

pub struct ConfirmTextInput {
    pub policy: TextRedactionPolicy,
}

pub struct ConfirmImageInput {
    pub frames: Vec<Vec<u8>>,
    pub pages: Vec<PageFrame>,
}

impl SourceDocument {
    /// Import raw bytes, sniff format, and decode text when applicable.
    pub fn import(
        session_id: SessionId,
        original_filename: String,
        bytes: Vec<u8>,
    ) -> Result<Self, RedactionError> {
        let raw = RawDocumentBytes::new(bytes);
        let kind = sniff_format(&raw)?;
        let (encoding, decoded) = match kind {
            SniffedKind::CsvText => {
                let (text, encoding) = detect_and_decode_text(&raw)?;
                (encoding, Some(text))
            }
            SniffedKind::Pdf | SniffedKind::Png | SniffedKind::Jpeg => (TextEncoding::Binary, None),
        };
        let detected_format = detected_format_for(kind, decoded.as_deref());
        let id = Uuid::new_v4();
        Ok(Self {
            id,
            session_id,
            original_filename,
            detected_format,
            encoding,
            status: RedactionStatus::Raw,
            text_policy: None,
            pages: Vec::new(),
            raw_bytes: Some(raw),
            active_artifact_id: None,
            active_artifact: None,
        })
    }

    pub fn apply_auto_rules(&mut self) -> Result<(), RedactionError> {
        self.status = self
            .status
            .transition(RedactionEvent::ApplyAutoRules)
            .map_err(|_| RedactionError::IllegalTransition("ApplyAutoRules"))?;
        if self.detected_format.is_text_like() && self.text_policy.is_none() {
            self.text_policy = Some(TextRedactionPolicy::default());
        }
        Ok(())
    }

    pub fn open_canvas(&mut self, pages: Vec<PageFrame>) -> Result<(), RedactionError> {
        self.status = self
            .status
            .transition(RedactionEvent::OpenCanvas)
            .map_err(|_| RedactionError::IllegalTransition("OpenCanvas"))?;
        self.pages = pages;
        Ok(())
    }

    pub fn update_text_policy(
        &mut self,
        policy: TextRedactionPolicy,
    ) -> Result<(), RedactionError> {
        self.status = self
            .status
            .transition(RedactionEvent::UpdateMaskOrPolicy)
            .map_err(|_| RedactionError::IllegalTransition("UpdateMaskOrPolicy"))?;
        self.text_policy = Some(policy);
        Ok(())
    }

    pub fn preview_text_redaction(
        &self,
        policy: &TextRedactionPolicy,
    ) -> Result<(String, crate::types::RedactionAuditSummary), RedactionError> {
        let raw = self
            .raw_bytes
            .as_ref()
            .ok_or(RedactionError::RawBytesAlreadyReleased)?;
        let (text, _) = detect_and_decode_text(raw)?;
        Ok(redact_text_preserving_columns(&text, policy))
    }

    /// Confirm text/CSV redaction, freeze the artifact, and drop original bytes.
    pub fn confirm_text_redaction(
        &mut self,
        input: ConfirmTextInput,
    ) -> Result<&SanitizedArtifact, RedactionError> {
        if !self.detected_format.is_text_like() {
            return Err(RedactionError::InvalidRedactionInput(
                "text confirmation requires a CSV/text document",
            ));
        }
        self.ensure_redacting()?;
        let raw = self
            .raw_bytes
            .as_ref()
            .ok_or(RedactionError::RawBytesRequired)?;
        let (text, _) = detect_and_decode_text(raw)?;
        let (masked, _) = redact_text_preserving_columns(&text, &input.policy);
        let hash = sha256_hex(masked.as_bytes());
        self.freeze_artifact(
            SanitizedPayload::MaskedText(masked),
            hash,
            Some(input.policy),
        )?;
        self.active_artifact
            .as_ref()
            .ok_or(RedactionError::InvalidRedactionInput("artifact missing"))
    }

    /// Freeze already-masked text (text-PDF path) and drop original bytes.
    pub fn confirm_masked_text(
        &mut self,
        masked: String,
        policy: TextRedactionPolicy,
    ) -> Result<&SanitizedArtifact, RedactionError> {
        self.ensure_redacting()?;
        if self.raw_bytes.is_none() {
            return Err(RedactionError::RawBytesRequired);
        }
        let hash = sha256_hex(masked.as_bytes());
        self.freeze_artifact(SanitizedPayload::MaskedText(masked), hash, Some(policy))?;
        self.active_artifact
            .as_ref()
            .ok_or(RedactionError::InvalidRedactionInput("artifact missing"))
    }

    /// Confirm image / scanned-PDF redaction. Original `raw_bytes` are always taken (BLK-02).
    pub fn confirm_image_redaction(
        &mut self,
        input: ConfirmImageInput,
    ) -> Result<&SanitizedArtifact, RedactionError> {
        if !self.detected_format.is_image_like() {
            return Err(RedactionError::InvalidRedactionInput(
                "image confirmation requires PDF or screenshot bytes",
            ));
        }
        self.ensure_redacting()?;
        if self.raw_bytes.is_none() {
            return Err(RedactionError::RawBytesRequired);
        }
        if input.frames.is_empty() {
            return Err(RedactionError::InvalidRedactionInput(
                "at least one redacted PNG frame is required",
            ));
        }
        let pages = if input.pages.is_empty() {
            self.pages.clone()
        } else {
            input.pages
        };
        let stripped = verify_and_strip_png_frames(input.frames, &pages)?;
        let hash = sha256_hex_frames(&stripped);
        self.pages = pages;
        self.freeze_artifact(SanitizedPayload::RedactedPngFrames(stripped), hash, None)?;
        // BLK-02: image/scanned confirm must not leave original bytes resident.
        if self.raw_bytes.is_some() {
            return Err(RedactionError::RawBytesRequired);
        }
        self.active_artifact
            .as_ref()
            .ok_or(RedactionError::InvalidRedactionInput("artifact missing"))
    }

    pub fn reopen_redaction(&mut self) -> Result<(), RedactionError> {
        self.status = self
            .status
            .transition(RedactionEvent::ReopenRedaction)
            .map_err(|_| RedactionError::IllegalTransition("ReopenRedaction"))?;
        self.active_artifact = None;
        self.active_artifact_id = None;
        Ok(())
    }

    pub fn reimport_raw_bytes(&mut self, bytes: Vec<u8>) -> Result<(), RedactionError> {
        if self.status != RedactionStatus::Redacting && self.status != RedactionStatus::Raw {
            return Err(RedactionError::IllegalTransition(
                "raw bytes can only be restored while Raw or Redacting",
            ));
        }
        self.raw_bytes = Some(RawDocumentBytes::new(bytes));
        Ok(())
    }

    pub fn destroy(&mut self) -> Result<(), RedactionError> {
        self.status = self
            .status
            .transition(RedactionEvent::DestroySession)
            .map_err(|_| RedactionError::IllegalTransition("DestroySession"))?;
        self.raw_bytes.take();
        self.active_artifact = None;
        self.active_artifact_id = None;
        Ok(())
    }

    fn ensure_redacting(&mut self) -> Result<(), RedactionError> {
        if self.status == RedactionStatus::Raw {
            if self.detected_format.is_text_like() {
                self.apply_auto_rules()?;
            } else {
                self.open_canvas(self.pages.clone())?;
            }
        }
        if self.status != RedactionStatus::Redacting {
            return Err(RedactionError::IllegalTransition(
                "ConfirmRedaction requires Redacting",
            ));
        }
        Ok(())
    }

    fn freeze_artifact(
        &mut self,
        payload: SanitizedPayload,
        hash: String,
        policy: Option<TextRedactionPolicy>,
    ) -> Result<(), RedactionError> {
        self.status = self
            .status
            .transition(RedactionEvent::ConfirmRedaction)
            .map_err(|_| RedactionError::IllegalTransition("ConfirmRedaction"))?;
        // BLK-02: mandatory take() so ZeroizeOnDrop runs immediately.
        let released = self.raw_bytes.take();
        drop(released);
        if self.raw_bytes.is_some() {
            return Err(RedactionError::RawBytesRequired);
        }
        if let Some(policy) = policy {
            self.text_policy = Some(policy);
        }
        let artifact_id =
            deterministic_uuid("sanitized-artifact", &[self.id.as_bytes(), hash.as_bytes()]);
        let artifact = SanitizedArtifact {
            id: artifact_id,
            document_id: self.id,
            sanitized_hash: hash,
            payload,
            confirmed_at_utc: utc_now_stamp(),
        };
        self.active_artifact_id = Some(artifact.id);
        self.active_artifact = Some(artifact);
        Ok(())
    }
}

fn utc_now_stamp() -> String {
    // Confirmation timestamps are metadata only; hashing never includes wall clock.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{now}")
}

/// Convenience used by tests and later server wiring.
pub fn import_document(
    session_id: SessionId,
    filename: &str,
    bytes: Vec<u8>,
) -> Result<SourceDocument, RedactionError> {
    SourceDocument::import(session_id, filename.to_string(), bytes)
}
