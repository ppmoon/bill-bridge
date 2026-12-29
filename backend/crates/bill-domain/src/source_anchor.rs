use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::DomainError;

/// Transaction origin locator for source-document对照.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case", rename = "SourceAnchorDto")]
pub enum SourceAnchor {
    PdfImageBox {
        page_index: u32,
        /// Normalized 0..=10000 box `[x0, y0, x1, y1]`.
        bbox_norm: [u16; 4],
    },
    CsvLineRef {
        line_number: u32,
        /// Sanitized preview only; never store unredacted source text.
        sanitized_preview: String,
    },
    ManualEntry,
}

impl SourceAnchor {
    pub fn validate(&self) -> Result<(), DomainError> {
        match self {
            Self::PdfImageBox { bbox_norm, .. } => {
                if bbox_norm.iter().any(|v| *v > 10_000) {
                    return Err(DomainError::InvalidSourceAnchor);
                }
                if bbox_norm[0] > bbox_norm[2] || bbox_norm[1] > bbox_norm[3] {
                    return Err(DomainError::InvalidSourceAnchor);
                }
                Ok(())
            }
            Self::CsvLineRef { line_number, .. } => {
                if *line_number == 0 {
                    return Err(DomainError::InvalidSourceAnchor);
                }
                Ok(())
            }
            Self::ManualEntry => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_out_of_range_bbox() {
        let anchor = SourceAnchor::PdfImageBox {
            page_index: 0,
            bbox_norm: [0, 0, 10_001, 10],
        };
        assert_eq!(anchor.validate(), Err(DomainError::InvalidSourceAnchor));
    }

    #[test]
    fn accepts_manual_entry() {
        assert!(SourceAnchor::ManualEntry.validate().is_ok());
    }
}
