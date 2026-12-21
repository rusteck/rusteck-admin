//! The front end served behind the API: SPA fallback, caching, precompressed files, and the
//! browser security headers (CSP with the inline script's hash, framing, sniffing, referrer).

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rusteck_server::web::{self, Source};
use tower::ServiceExt;

use crate::common::*;

const INLINE: &str = "document.documentElement.classList.add('dark')";

/// The app with a small built front end in a temporary `STATIC_DIR`.
async fn site() -> (Router, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("rusteck-web-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(
        dir.join("index.html"),
        format!(
            "<!doctype html><html><head><script>{INLINE}</script>\
             <script type=\"module\" crossorigin src=\"/assets/index-abc123.js\"></script></head>\
             <body><div id=\"root\"></div></body></html>"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("assets/index-abc123.js"), "console.log('app')").unwrap();
    std::fs::write(dir.join("assets/index-abc123.js.br"), b"BROTLI").unwrap();
    std::fs::write(dir.join("assets/index-abc123.css"), "body{}").unwrap();
    std::fs::write(dir.join("favicon.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    let app = web::with_source(app().await, Source::Dir(std::sync::Arc::new(dir.clone())));
    (app, dir)
}

async fn get(app: &Router, uri: &str, headers: &[(header::HeaderName, &str)]) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut req = Request::builder().method(Method::GET).uri(uri);
    for (name, value) in headers {
        req = req.header(name, *value);
    }
    let res = app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let (parts, body) = res.into_parts();
    (parts.status, parts.headers, body.collect().await.unwrap().to_bytes().to_vec())
}

fn h<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers.get(name).map(|v| v.to_str().unwrap()).unwrap_or_default()
}

fn assert_security_headers(headers: &HeaderMap) {
    let csp = h(headers, "content-security-policy");
    assert!(csp.contains("default-src 'self'"), "{csp}");
    assert!(csp.contains("frame-ancestors 'self'"), "{csp}");
    assert!(csp.contains("object-src 'none'"), "{csp}");
    assert!(!csp.contains("unsafe-eval"), "{csp}");
    let script_src = csp.split(';').find(|d| d.trim().starts_with("script-src")).unwrap();
    assert!(!script_src.contains("unsafe-inline"), "{csp}");
    assert_eq!(h(headers, "x-frame-options"), "SAMEORIGIN");
    assert_eq!(h(headers, "x-content-type-options"), "nosniff");
    assert_eq!(h(headers, "referrer-policy"), "strict-origin-when-cross-origin");
    assert!(h(headers, "permissions-policy").contains("camera=()"));
}

#[tokio::test]
async fn index_is_not_cached_and_allows_its_inline_script_by_hash() {
    let (app, dir) = site().await;
    let (status, headers, body) = get(&app, "/", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(body).unwrap().contains(INLINE));
    assert_eq!(h(&headers, "content-type"), "text/html; charset=utf-8");
    assert_eq!(h(&headers, "cache-control"), "no-cache");
    assert_security_headers(&headers);
    let hash = web::inline_script_hashes(std::fs::read(dir.join("index.html")).unwrap().as_slice());
    assert_eq!(hash.len(), 1, "the module script has a src and needs no hash");
    assert!(h(&headers, "content-security-policy").contains(&format!("script-src 'self' {}", hash[0])));

    // Revalidation: the same ETag gets a 304, still with the headers.
    let etag = h(&headers, "etag").to_owned();
    let (status, headers, body) = get(&app, "/", &[(header::IF_NONE_MATCH, &etag)]).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert_security_headers(&headers);
}

#[tokio::test]
async fn page_routes_fall_back_to_index_but_missing_files_do_not() {
    let (app, _) = site().await;
    for uri in ["/dashboard", "/system/users", "/login?redirect=%2Fdashboard"] {
        let (status, headers, body) = get(&app, uri, &[]).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(String::from_utf8(body).unwrap().contains("id=\"root\""), "{uri}");
        assert_eq!(h(&headers, "cache-control"), "no-cache", "{uri}");
        assert!(h(&headers, "content-security-policy").contains("'sha256-"), "{uri}");
    }
    // A stale chunk must not come back as HTML (the browser would refuse it as a script).
    for uri in ["/assets/index-old999.js", "/missing.png", "/assets/../index.html", "/x/../../../etc/passwd"] {
        let (status, headers, _) = get(&app, uri, &[]).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_security_headers(&headers);
    }
    // The API's unknown paths stay JSON 404s.
    let (status, headers, _) = get(&app, "/api/nope", &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(h(&headers, "content-type").starts_with("application/json"));
    assert_eq!(h(&headers, "x-content-type-options"), "nosniff");

    let res = app.clone().oneshot(Request::post("/dashboard").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn hashed_assets_are_immutable_and_precompressed_when_accepted() {
    let (app, _) = site().await;
    let (status, headers, body) = get(&app, "/assets/index-abc123.js", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"console.log('app')");
    assert_eq!(h(&headers, "content-type"), "text/javascript; charset=utf-8");
    assert_eq!(h(&headers, "cache-control"), "public, max-age=31536000, immutable");
    assert!(h(&headers, "content-encoding").is_empty());
    assert_security_headers(&headers);

    let (_, headers, body) = get(&app, "/assets/index-abc123.js", &[(header::ACCEPT_ENCODING, "gzip, br")]).await;
    assert_eq!(body, b"BROTLI");
    assert_eq!(h(&headers, "content-encoding"), "br");
    assert_eq!(h(&headers, "vary"), "Accept-Encoding");
    assert_eq!(h(&headers, "content-type"), "text/javascript; charset=utf-8");

    // No .gz next to it: plain file.
    let (_, headers, body) = get(&app, "/assets/index-abc123.js", &[(header::ACCEPT_ENCODING, "gzip")]).await;
    assert_eq!(body, b"console.log('app')");
    assert!(h(&headers, "content-encoding").is_empty());

    let (_, headers, _) = get(&app, "/assets/index-abc123.css", &[]).await;
    assert_eq!(h(&headers, "content-type"), "text/css; charset=utf-8");
    let (_, headers, _) = get(&app, "/favicon.svg", &[]).await;
    assert_eq!(h(&headers, "content-type"), "image/svg+xml");
    assert_eq!(h(&headers, "cache-control"), "no-cache");
}

#[tokio::test]
async fn swagger_ui_has_its_own_looser_policy() {
    let app = app().await;
    let (status, headers, _) = get(&app, "/swagger-ui/", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let csp = h(&headers, "content-security-policy");
    assert_eq!(csp, web::SWAGGER_CSP);
    assert!(!csp.contains("unsafe-eval"));
    assert_eq!(h(&headers, "x-frame-options"), "SAMEORIGIN");
    assert_eq!(h(&headers, "x-content-type-options"), "nosniff");

    let (status, headers, _) = get(&app, "/api-docs/openapi.json", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(h(&headers, "x-content-type-options"), "nosniff");
}

#[tokio::test]
async fn api_responses_are_not_sniffed() {
    let app = app().await;
    let (status, headers, _) = get(&app, "/api/healthz", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(h(&headers, "x-content-type-options"), "nosniff");
    // The front end's page policy is not stamped on JSON.
    assert!(h(&headers, "content-security-policy").is_empty());
}
