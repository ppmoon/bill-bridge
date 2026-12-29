use bill_parser::{
    build_vision_extract_prompt, extract_with_vision, parse_vision_json, VisionClientError,
    VisionClientPort, VisionExtractRequest, VisionExtractResponse,
};

struct FakeVision {
    body: String,
}

impl VisionClientPort for FakeVision {
    fn complete_json(
        &self,
        _request: &VisionExtractRequest,
    ) -> Result<VisionExtractResponse, VisionClientError> {
        Ok(VisionExtractResponse {
            json_body: self.body.clone(),
        })
    }
}

#[test]
fn acl_discards_ai_math_fields_and_parses_raw_rows() {
    let json = r#"{
      "institution": "Synthetic Vision Bank",
      "currency": "CNY",
      "opening_balance_raw": "10000.00",
      "closing_balance_raw": "9982.00",
      "has_printed_balance_column": true,
      "total_inflow": "999999.00",
      "total_outflow": "1.00",
      "calculated_balance": "0.00",
      "row_count": 99,
      "rows": [{
        "date": "2026-01-02",
        "description": "Coffee Shop",
        "amount_str": "18.00",
        "direction": "outflow",
        "printed_balance_str": "9982.00",
        "bbox": [100, 200, 4000, 800]
      }]
    }"#;
    let draft = parse_vision_json(json).expect("acl");
    assert_eq!(draft.rows.len(), 1);
    assert_eq!(draft.rows[0].raw_amount, "18.00");
    let encoded = serde_json::to_string(&draft).unwrap();
    assert!(!encoded.contains("total_inflow"));
    assert!(!encoded.contains("999999"));
    assert!(!encoded.contains("calculated_balance"));
}

#[test]
fn vision_port_roundtrip_uses_injected_client_only() {
    let prompt = build_vision_extract_prompt();
    assert!(prompt.contains("amount_str"));
    let fake = FakeVision {
        body: r#"{
          "institution": "X",
          "currency": "JPY",
          "opening_balance_raw": "1000",
          "closing_balance_raw": "900",
          "has_printed_balance_column": true,
          "rows": [{
            "date": "2026-01-02",
            "description": "Ticket",
            "amount_str": "100",
            "direction": "outflow",
            "printed_balance_str": "900",
            "bbox": [0, 0, 100, 100]
          }]
        }"#
        .into(),
    };
    let draft = extract_with_vision(
        &fake,
        VisionExtractRequest {
            sanitized_hash: "abc".into(),
            prompt: String::new(),
            sanitized_png_frames: vec![vec![0x89, 0x50]],
        },
    )
    .unwrap();
    assert_eq!(draft.detected_currency, bill_domain::CurrencyCode::JPY);
}

#[test]
fn invalid_currency_is_schema_error() {
    let err = parse_vision_json(r#"{"currency":"RMB","rows":[]}"#).unwrap_err();
    assert_eq!(err.code(), "VISION_SCHEMA_INVALID");
}
