use std::fs;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use bill_server::{app_with_state, AppState};
use serde_json::{json, Value};
use tower::ServiceExt;

const TOKEN: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const RSS_BUDGET_KB: u64 = 200 * 1024;
const ROW_COUNT: usize = 5_000;

fn app() -> axum::Router {
    app_with_state(AppState::for_test(TOKEN))
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("body");
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

fn authed(method: &str, uri: &str, body: Body) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "127.0.0.1:38421")
        .header("origin", "http://127.0.0.1:38421")
        .header("x-billbridge-token", TOKEN)
        .header("content-type", "application/json")
        .body(body)
        .expect("request")
}

fn five_thousand_row_csv() -> Vec<u8> {
    let mut csv = String::from("日期,摘要,交易对手,金额,收/支,余额\n");
    let mut balance_minor: i64 = 1_000_000;
    for i in 0..ROW_COUNT {
        let outflow = i % 2 == 0;
        let amount_minor = 100 + i64::try_from(i % 50).unwrap_or(0);
        if outflow {
            balance_minor -= amount_minor;
        } else {
            balance_minor += amount_minor;
        }
        let day = 1 + (i % 28);
        csv.push_str(&format!(
            "2026-01-{day:02},合成流水{i},对手{i},{}.{:02},{},{}.{:02}\n",
            amount_minor / 100,
            amount_minor % 100,
            if outflow { "支出" } else { "收入" },
            balance_minor / 100,
            balance_minor % 100
        ));
    }
    csv.into_bytes()
}

fn read_status_kb(key: &str) -> u64 {
    let status = fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            let kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            return kb;
        }
    }
    panic!("{key} missing from /proc/self/status");
}

#[tokio::test]
async fn five_thousand_row_ledger_stays_within_rss_budget() {
    let csv = five_thousand_row_csv();
    let router = app();

    let created = router
        .clone()
        .oneshot(authed("POST", "/api/v1/sessions", Body::from("{}")))
        .await
        .expect("create session");
    assert_eq!(created.status(), StatusCode::CREATED);
    let session = json_body(created).await;
    let sid = session["session_id"].as_str().expect("session_id");

    let uploaded = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/sessions/{sid}/documents?filename=rss-5000.csv&flow=csv"
                ))
                .header("host", "127.0.0.1:38421")
                .header("origin", "http://127.0.0.1:38421")
                .header("x-billbridge-token", TOKEN)
                .header("content-type", "application/octet-stream")
                .header("x-filename", "rss-5000.csv")
                .body(Body::from(csv))
                .expect("upload"),
        )
        .await
        .expect("upload response");
    assert_eq!(uploaded.status(), StatusCode::CREATED);
    let document = json_body(uploaded).await;
    let did = document["document_id"].as_str().expect("document_id");

    let confirmed = router
        .clone()
        .oneshot(authed(
            "POST",
            &format!("/api/v1/sessions/{sid}/documents/{did}/redaction/confirm"),
            Body::from(json!({}).to_string()),
        ))
        .await
        .expect("confirm");
    assert_eq!(confirmed.status(), StatusCode::OK);

    let extracted = router
        .clone()
        .oneshot(authed(
            "POST",
            &format!("/api/v1/sessions/{sid}/documents/{did}/extract"),
            Body::from(json!({ "mode": "deterministic" }).to_string()),
        ))
        .await
        .expect("extract");
    assert_eq!(extracted.status(), StatusCode::OK);
    let extract_body = json_body(extracted).await;
    let lid = extract_body["statement_id"].as_str().expect("statement_id");

    let ledger = router
        .oneshot(authed(
            "GET",
            &format!("/api/v1/sessions/{sid}/ledgers/{lid}"),
            Body::empty(),
        ))
        .await
        .expect("ledger");
    assert_eq!(ledger.status(), StatusCode::OK);
    let snapshot = json_body(ledger).await;
    assert_eq!(
        snapshot["rows"].as_array().map(Vec::len).unwrap_or(0),
        ROW_COUNT
    );

    let rss_kb = read_status_kb("VmRSS:");
    let hwm_kb = read_status_kb("VmHWM:");
    eprintln!("bill-server 5000-row RSS: VmRSS={rss_kb} kB, VmHWM={hwm_kb} kB");
    assert!(
        hwm_kb <= RSS_BUDGET_KB,
        "VmHWM {hwm_kb} kB exceeded 200 MiB budget"
    );
    assert!(
        rss_kb <= RSS_BUDGET_KB,
        "VmRSS {rss_kb} kB exceeded 200 MiB budget"
    );
}
