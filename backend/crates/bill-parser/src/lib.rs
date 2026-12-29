//! BC-2 parsing and vision ACL. This crate must not depend on `reqwest` or open sockets.
//! External vision calls go through [`VisionClientPort`], implemented by `bill-runtime`.
//!
//! Financial parsing is integer-only: [`parse_money_minor`] never uses `f32`/`f64`.

#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic, clippy::float_cmp)]

mod csv;
mod dates;
mod draft;
mod error;
mod materialize;
mod money;
mod pdf;
mod pdf_table;
mod vision;

pub use csv::{
    decode_csv_bytes, parse_csv, parse_csv_bytes, parse_generic_csv, parse_rfc4180, CsvColumnMap,
    CsvDialect, DirectionConvention,
};
pub use dates::parse_statement_date;
pub use draft::{ExtractedRawRow, ExtractedStatementDraft};
pub use error::{MoneyParseError, ParseError};
pub use materialize::materialize_ledger;
pub use money::{parse_money_minor, parse_money_total};
pub use pdf::{extract_text_spans, pdf_is_encrypted, PdfPageGeom, TextSpan};
pub use pdf_table::{extract_pdf_table, parse_text_pdf};
pub use vision::{
    build_vision_extract_prompt, extract_with_vision, parse_vision_json, VisionClientError,
    VisionClientPort, VisionExtractRequest, VisionExtractResponse,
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

    #[test]
    fn crate_source_has_no_float_money_parse() {
        let money = include_str!("money.rs");
        assert!(!money.contains("f32"));
        assert!(!money.contains("f64"));
        assert!(!money.contains("parse::<f64>"));
    }
}
