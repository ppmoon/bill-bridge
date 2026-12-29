use axum::body::Body;
use axum::extract::State;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

use crate::AppState;

const INDEX_HTML: &str = "index.html";
const TOKEN_META_NAME: &str = "billbridge-session-token";

#[derive(RustEmbed)]
#[folder = "spa-assets"]
struct SpaAssets;

/// True when `frontend/dist` was present at compile time and copied into the binary.
pub fn spa_assets_embedded() -> bool {
    cfg!(billbridge_spa_embedded)
}

pub async fn spa_handler(State(state): State<AppState>, uri: Uri) -> Response {
    if uri.path().starts_with("/api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_spa_path(uri.path(), &state.api_token)
}

fn serve_spa_path(path: &str, token: &str) -> Response {
    let relative = normalize_asset_path(path);
    if relative.is_empty() || relative == INDEX_HTML {
        return serve_index(token);
    }
    if let Some(asset) = SpaAssets::get(&relative) {
        return asset_response(&relative, asset.data.into_owned());
    }
    if looks_like_file_path(&relative) {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_index(token)
}

fn serve_index(token: &str) -> Response {
    let Some(asset) = SpaAssets::get(INDEX_HTML) else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "BillBridge SPA assets are missing",
        )
            .into_response();
    };
    let html = String::from_utf8_lossy(asset.data.as_ref());
    let injected = inject_session_token(&html, token);
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, crate::CACHE_CONTROL_NO_STORE),
        ],
        injected,
    )
        .into_response()
}

fn asset_response(path: &str, bytes: Vec<u8>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type_for(path))
        .header(header::CACHE_CONTROL, crate::CACHE_CONTROL_NO_STORE)
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn normalize_asset_path(path: &str) -> String {
    let trimmed = path.trim_start_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return String::new();
    }
    trimmed.to_string()
}

fn looks_like_file_path(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|name| name.contains('.'))
}

fn inject_session_token(html: &str, token: &str) -> String {
    let meta = format!(
        r#"<meta name="{TOKEN_META_NAME}" content="{}" />"#,
        escape_html_attr(token)
    );
    if let Some(existing) = find_token_meta(html) {
        let mut out = String::with_capacity(html.len() + meta.len());
        out.push_str(&html[..existing.0]);
        out.push_str(&meta);
        out.push_str(&html[existing.1..]);
        return out;
    }
    if let Some(idx) = html.find("</head>") {
        let mut out = String::with_capacity(html.len() + meta.len() + 8);
        out.push_str(&html[..idx]);
        out.push_str("    ");
        out.push_str(&meta);
        out.push('\n');
        out.push_str(&html[idx..]);
        return out;
    }
    format!("{meta}\n{html}")
}

fn find_token_meta(html: &str) -> Option<(usize, usize)> {
    let needle = format!(r#"name="{TOKEN_META_NAME}""#);
    let name_at = html.find(&needle)?;
    let start = html[..name_at].rfind("<meta")?;
    let end = html[name_at..].find('>')? + name_at + 1;
    Some((start, end))
}

fn escape_html_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn content_type_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_meta_token_into_head() {
        let html = "<html><head><title>BillBridge</title></head><body></body></html>";
        let injected = inject_session_token(html, "abc123");
        assert!(injected.contains(r#"<meta name="billbridge-session-token" content="abc123" />"#));
        assert!(injected.contains("</head>"));
    }

    #[test]
    fn rejects_parent_directory_segments() {
        assert_eq!(normalize_asset_path("/../secret"), "");
        assert_eq!(normalize_asset_path("/assets/app.js"), "assets/app.js");
    }
}
