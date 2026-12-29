use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use bill_redaction::{inject_png_chunk, PixelRect};
use bill_server::{app_with_state, AppState, CACHE_CONTROL_NO_STORE};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";

fn fixture(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../bill-parser/tests/fixtures")
        .join(rel)
}

fn read_fixture(rel: &str) -> Vec<u8> {
    fs::read(fixture(rel)).unwrap_or_else(|err| panic!("read {rel}: {err}"))
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .expect("body");
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("json")
    }
}

fn authed_get(uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .body(Body::empty())
        .unwrap()
}

fn authed_post_json(uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("origin", "http://127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn authed_post_bytes(uri: &str, filename: &str, bytes: Vec<u8>) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("origin", "http://127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .header("content-type", "application/octet-stream")
        .header("x-filename", filename)
        .body(Body::from(bytes))
        .unwrap()
}

async fn create_session(app: &axum::Router) -> String {
    let created = app
        .clone()
        .oneshot(authed_post_json("/api/v1/sessions", json!({})))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    json_body(created).await["session_id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(rgba).expect("png pixels");
    }
    out
}

fn solid_rgba(width: u32, height: u32, pixel: [u8; 4]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..(width * height) {
        rgba.extend_from_slice(&pixel);
    }
    rgba
}

fn paint_rect(rgba: &mut [u8], width: u32, rect: PixelRect, pixel: [u8; 4]) {
    for y in rect.y..rect.y + rect.h {
        for x in rect.x..rect.x + rect.w {
            let i = ((y * width + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&pixel);
        }
    }
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < bytes.len() {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn header_page(width: u32, height: u32) -> Value {
    json!({
        "page_index": 0,
        "width_px": width,
        "height_px": height,
        "regions": [{
            "region_id": Uuid::nil(),
            "kind": "header_preset",
            "bbox_norm": [0, 0, 10_000, 3_333]
        }]
    })
}

#[tokio::test]
async fn gf01_pdf_stage1_to_stage4_verified_export() {
    let app = app_with_state(AppState::for_test(TOKEN));
    let session_id = create_session(&app).await;
    let uploaded = app
        .clone()
        .oneshot(authed_post_bytes(
            &format!("/api/v1/sessions/{session_id}/documents"),
            "balanced_bank.pdf",
            read_fixture("gf-01/balanced_bank.pdf"),
        ))
        .await
        .unwrap();
    assert_eq!(uploaded.status(), StatusCode::CREATED);
    assert_eq!(
        uploaded.headers().get("cache-control").unwrap(),
        CACHE_CONTROL_NO_STORE
    );
    let upload_body = json_body(uploaded).await;
    assert_eq!(upload_body["detected_format"], "text_pdf");
    assert_eq!(upload_body["raw_bytes_present"], true);
    assert!(upload_body["preview"]["masked_text"]
        .as_str()
        .unwrap()
        .contains("Coffee Shop"));
    let document_id = upload_body["document_id"].as_str().unwrap().to_string();

    let preview = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/redaction/preview"),
            json!({ "policy": {
                "mask_bank_card": true,
                "mask_id_number": true,
                "mask_phone": true,
                "mask_email": true,
                "bank_card_keep_last": 4,
                "custom_keywords": ["Coffee"]
            }}),
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview_body = json_body(preview).await;
    assert!(!preview_body["masked_text"]
        .as_str()
        .unwrap()
        .contains("Coffee"));
    assert!(preview_body["masked_text"]
        .as_str()
        .unwrap()
        .contains("[REDACTED]"));

    let confirmed = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/redaction/confirm"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(confirmed.status(), StatusCode::OK);
    let confirm_body = json_body(confirmed).await;
    assert_eq!(confirm_body["status"], "redacted_confirmed");
    assert_eq!(confirm_body["raw_bytes_present"], false);
    assert_eq!(confirm_body["sanitized_hash"].as_str().unwrap().len(), 64);

    let extracted = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/extract"),
            json!({ "mode": "deterministic" }),
        ))
        .await
        .unwrap();
    assert_eq!(extracted.status(), StatusCode::OK);
    let extract_body = json_body(extracted).await;
    assert_eq!(extract_body["verification_status"], "verified");
    assert_eq!(extract_body["extraction_status"]["kind"], "draft_ready");
    let statement_id = extract_body["statement_id"].as_str().unwrap().to_string();

    let listed = app
        .clone()
        .oneshot(authed_get(&format!(
            "/api/v1/sessions/{session_id}/ledgers"
        )))
        .await
        .unwrap();
    assert_eq!(listed.status(), StatusCode::OK);
    let list_body = json_body(listed).await;
    assert_eq!(list_body["ledgers"][0]["id"], statement_id);
    assert_eq!(list_body["ledgers"][0]["status"], "verified");

    let csv = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/exports"),
            json!({
                "statement_ids": [statement_id],
                "target_format": "standard_csv"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(csv.status(), StatusCode::OK);
    let csv_body = json_body(csv).await;
    assert_eq!(csv_body["gate_decision"]["kind"], "allowed_verified");
    assert!(csv_body["payload_text"]
        .as_str()
        .unwrap()
        .contains("Coffee Shop"));

    let beancount = app
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/exports"),
            json!({
                "statement_ids": [statement_id],
                "target_format": "beancount"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(beancount.status(), StatusCode::OK);
    let bean_body = json_body(beancount).await;
    assert_eq!(bean_body["gate_decision"]["kind"], "allowed_verified");
}

#[tokio::test]
async fn gf03_wechat_csv_is_unverifiable_and_exports_with_warning() {
    let app = app_with_state(AppState::for_test(TOKEN));
    let session_id = create_session(&app).await;
    let uploaded = app
        .clone()
        .oneshot(authed_post_bytes(
            &format!("/api/v1/sessions/{session_id}/documents"),
            "wechat.csv",
            read_fixture("gf-03/wechat.csv"),
        ))
        .await
        .unwrap();
    assert_eq!(uploaded.status(), StatusCode::CREATED);
    let upload_body = json_body(uploaded).await;
    assert_eq!(upload_body["detected_format"], "csv_wechat");
    assert!(upload_body["preview"]["masked_text"]
        .as_str()
        .unwrap()
        .contains("微信支付"));
    let document_id = upload_body["document_id"].as_str().unwrap().to_string();

    let confirmed = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/redaction/confirm"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(confirmed.status(), StatusCode::OK);
    assert_eq!(json_body(confirmed).await["raw_bytes_present"], false);

    let extracted = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/extract"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(extracted.status(), StatusCode::OK);
    let extract_body = json_body(extracted).await;
    assert_eq!(extract_body["verification_status"], "unverifiable");
    assert_ne!(extract_body["verification_status"], "verified");
    let statement_id = extract_body["statement_id"].as_str().unwrap().to_string();

    let exported = app
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/exports"),
            json!({
                "statement_ids": [statement_id],
                "target_format": "standard_csv"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(exported.status(), StatusCode::OK);
    let export_body = json_body(exported).await;
    assert_eq!(
        export_body["gate_decision"]["kind"],
        "allowed_unverifiable_with_notice"
    );
    let warning = export_body["warning_header"].as_str().unwrap();
    assert!(warning.contains("UNVERIFIABLE"));
}

#[tokio::test]
async fn gf03_alipay_csv_extracts_as_unverifiable() {
    let app = app_with_state(AppState::for_test(TOKEN));
    let session_id = create_session(&app).await;
    let uploaded = app
        .clone()
        .oneshot(authed_post_bytes(
            &format!("/api/v1/sessions/{session_id}/documents"),
            "alipay.csv",
            read_fixture("gf-03/alipay.csv"),
        ))
        .await
        .unwrap();
    let document_id = json_body(uploaded).await["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let confirmed = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/redaction/confirm"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(confirmed.status(), StatusCode::OK);
    let extracted = app
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/extract"),
            json!({ "csv_dialect": "alipay" }),
        ))
        .await
        .unwrap();
    assert_eq!(extracted.status(), StatusCode::OK);
    assert_eq!(
        json_body(extracted).await["verification_status"],
        "unverifiable"
    );
}

#[tokio::test]
async fn gf06_encrypted_pdf_is_rejected() {
    let app = app_with_state(AppState::for_test(TOKEN));
    let session_id = create_session(&app).await;
    let uploaded = app
        .oneshot(authed_post_bytes(
            &format!("/api/v1/sessions/{session_id}/documents"),
            "encrypted.pdf",
            read_fixture("gf-06/encrypted.pdf"),
        ))
        .await
        .unwrap();
    assert_eq!(uploaded.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = json_body(uploaded).await;
    assert_eq!(body["error"]["code"], "PDF_ENCRYPTED_UNSUPPORTED");
}

#[tokio::test]
async fn redacted_png_black_pixel_and_vision_extract_with_consent() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(read_fixture("gf-04/vision_acl.json"), "application/json"),
        )
        .mount(&server)
        .await;

    let app = app_with_state(AppState::for_test(TOKEN));
    let session_id = create_session(&app).await;

    let width = 6;
    let height = 6;
    let rect = PixelRect::new(0, 0, 6, 2);
    let mut rgba = solid_rgba(width, height, [9, 9, 9, 255]);
    paint_rect(&mut rgba, width, rect, [0, 0, 0, 255]);
    let clean = encode_rgba_png(width, height, &rgba);
    let with_meta = inject_png_chunk(&clean, b"tEXt", b"Comment\0secret-card").unwrap();

    let uploaded = app
        .clone()
        .oneshot(authed_post_bytes(
            &format!("/api/v1/sessions/{session_id}/documents"),
            "shot.png",
            with_meta,
        ))
        .await
        .unwrap();
    assert_eq!(uploaded.status(), StatusCode::CREATED);
    let upload_body = json_body(uploaded).await;
    assert_eq!(upload_body["detected_format"], "image_screenshot");
    let document_id = upload_body["document_id"].as_str().unwrap().to_string();

    let mut leaky = rgba.clone();
    leaky[4] = 7;
    let failed = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/redaction/confirm"),
            json!({
                "frames_base64": [base64_encode(&encode_rgba_png(width, height, &leaky))],
                "pages": [header_page(width, height)]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(failed.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(failed).await["error"]["code"],
        "REDACTION_VERIFICATION_FAILED"
    );

    let confirmed = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/redaction/confirm"),
            json!({
                "frames_base64": [base64_encode(&clean)],
                "pages": [header_page(width, height)]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(confirmed.status(), StatusCode::OK);
    let confirm_body = json_body(confirmed).await;
    assert_eq!(confirm_body["raw_bytes_present"], false);
    let sanitized_hash = confirm_body["sanitized_hash"].as_str().unwrap().to_string();

    let blocked = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/consent-tokens"),
            json!({
                "sanitized_hash": sanitized_hash,
                "target_provider": "http://169.254.169.254/latest/meta-data/",
                "target_model": "llava"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(blocked).await["error"]["code"],
        "EGRESS_TARGET_FORBIDDEN"
    );

    let issued = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/consent-tokens"),
            json!({
                "sanitized_hash": sanitized_hash,
                "target_provider": format!("ollama:{}", server.uri()),
                "target_model": "llava"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(issued.status(), StatusCode::CREATED);
    let token_id = json_body(issued).await["token_id"]
        .as_str()
        .unwrap()
        .to_string();

    let extracted = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/extract"),
            json!({
                "mode": "vision",
                "consent_token_id": token_id
            }),
        ))
        .await
        .unwrap();
    assert_eq!(extracted.status(), StatusCode::OK);
    let extract_body = json_body(extracted).await;
    assert_eq!(extract_body["verification_status"], "verified");
    assert_eq!(
        extract_body["ledger"]["rows"][0]["description"],
        "Coffee Shop"
    );

    let reused = app
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/extract"),
            json!({
                "mode": "vision",
                "consent_token_id": token_id
            }),
        ))
        .await
        .unwrap();
    assert_eq!(reused.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(reused).await["error"]["code"],
        "EGRESS_CONSENT_REQUIRED"
    );
}

async fn vision_error_case(
    status: u16,
    delay: Option<Duration>,
    timeout: Duration,
    expected_http: StatusCode,
    expected_code: &str,
) {
    let server = MockServer::start().await;
    let mut template = ResponseTemplate::new(status);
    if status == 200 {
        template = template.set_body_string("not-json");
    }
    if let Some(delay) = delay {
        template = template.set_delay(delay);
    }
    Mock::given(method("POST"))
        .respond_with(template)
        .mount(&server)
        .await;

    let app = app_with_state(AppState::for_test_with_vision_timeout(TOKEN, timeout));
    let session_id = create_session(&app).await;
    let width = 4;
    let height = 4;
    let mut rgba = solid_rgba(width, height, [3, 3, 3, 255]);
    paint_rect(&mut rgba, width, PixelRect::new(0, 0, 4, 1), [0, 0, 0, 255]);
    let png = encode_rgba_png(width, height, &rgba);
    let uploaded = app
        .clone()
        .oneshot(authed_post_bytes(
            &format!("/api/v1/sessions/{session_id}/documents"),
            "shot.png",
            png.clone(),
        ))
        .await
        .unwrap();
    let document_id = json_body(uploaded).await["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let confirmed = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/redaction/confirm"),
            json!({
                "frames_base64": [base64_encode(&png)],
                "pages": [{
                    "page_index": 0,
                    "width_px": width,
                    "height_px": height,
                    "regions": [{
                        "region_id": Uuid::nil(),
                        "kind": "header_preset",
                        "bbox_norm": [0, 0, 10_000, 2_500]
                    }]
                }]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(confirmed.status(), StatusCode::OK);
    let hash = json_body(confirmed).await["sanitized_hash"]
        .as_str()
        .unwrap()
        .to_string();
    let issued = app
        .clone()
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/consent-tokens"),
            json!({
                "sanitized_hash": hash,
                "target_provider": format!("ollama:{}", server.uri()),
                "target_model": "llava"
            }),
        ))
        .await
        .unwrap();
    let token_id = json_body(issued).await["token_id"]
        .as_str()
        .unwrap()
        .to_string();
    let extracted = app
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/extract"),
            json!({
                "mode": "vision",
                "consent_token_id": token_id
            }),
        ))
        .await
        .unwrap();
    assert_eq!(extracted.status(), expected_http);
    assert_eq!(json_body(extracted).await["error"]["code"], expected_code);
}

#[tokio::test]
async fn vision_upstream_timeout_schema_and_rate_limit_map_to_http_codes() {
    vision_error_case(
        200,
        Some(Duration::from_millis(250)),
        Duration::from_millis(40),
        StatusCode::GATEWAY_TIMEOUT,
        "VISION_PROVIDER_TIMEOUT",
    )
    .await;
    vision_error_case(
        200,
        None,
        Duration::from_secs(2),
        StatusCode::BAD_GATEWAY,
        "VISION_SCHEMA_INVALID",
    )
    .await;
    vision_error_case(
        429,
        None,
        Duration::from_secs(2),
        StatusCode::TOO_MANY_REQUESTS,
        "VISION_RATE_LIMITED",
    )
    .await;
}

#[tokio::test]
async fn csv_preview_masks_card_and_custom_keyword_without_freezing() {
    let app = app_with_state(AppState::for_test(TOKEN));
    let session_id = create_session(&app).await;
    let csv = "日期,摘要,金额,卡号\n2026-01-15,李四咖啡,19.90,4111111111111111\n";
    let uploaded = app
        .clone()
        .oneshot(authed_post_bytes(
            &format!("/api/v1/sessions/{session_id}/documents"),
            "bank.csv",
            csv.as_bytes().to_vec(),
        ))
        .await
        .unwrap();
    let upload_body = json_body(uploaded).await;
    let document_id = upload_body["document_id"].as_str().unwrap().to_string();
    assert!(upload_body["preview"]["masked_text"]
        .as_str()
        .unwrap()
        .contains("****1111"));
    assert_eq!(upload_body["raw_bytes_present"], true);

    let preview = app
        .oneshot(authed_post_json(
            &format!("/api/v1/sessions/{session_id}/documents/{document_id}/redaction/preview"),
            json!({
                "policy": {
                    "mask_bank_card": true,
                    "mask_id_number": true,
                    "mask_phone": true,
                    "mask_email": true,
                    "bank_card_keep_last": 4,
                    "custom_keywords": ["李四"]
                }
            }),
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview_body = json_body(preview).await;
    let masked = preview_body["masked_text"].as_str().unwrap();
    assert!(masked.contains("****1111"));
    assert!(!masked.contains("李四"));
    assert!(masked.contains("19.90"));
}

#[tokio::test]
async fn stage12_endpoints_require_token_and_no_store() {
    let app = app_with_state(AppState::for_test(TOKEN));
    let session_id = create_session(&app).await;
    let denied = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/sessions/{session_id}/documents"))
                .header("host", "127.0.0.1:38421")
                .header("origin", "http://127.0.0.1:38421")
                .header("content-type", "application/octet-stream")
                .body(Body::from("日期,金额\n"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);

    let uploaded = app
        .oneshot(authed_post_bytes(
            &format!("/api/v1/sessions/{session_id}/documents"),
            "tiny.csv",
            b"date,amount\n2026-01-01,1.00\n".to_vec(),
        ))
        .await
        .unwrap();
    assert_eq!(
        uploaded.headers().get("cache-control").unwrap(),
        CACHE_CONTROL_NO_STORE
    );
}
