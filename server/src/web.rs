//! The built front end (`web/dist`), served from `/` behind the API.
//!
//! Where the files come from:
//! - **Embedded** (default): a release build compiles `web/dist` into the binary, so the binary
//!   is the whole app. Debug builds read `web/dist` from disk at run time instead, so `cargo run`
//!   never needs a rebuild after `pnpm build`. Without a `web/dist` the server still compiles; it
//!   then serves the API only (`build.rs` warns about this on release builds).
//! - **`STATIC_DIR`**: a directory read on every request, for a front end swapped without
//!   rebuilding the server. Takes precedence over the embedded copy.
//!
//! Responses: hashed Vite chunks under `assets/` are cached for a year; everything else
//! (`index.html` above all) is `no-cache` with an `ETag`. A `<file>.br` / `<file>.gz` next to a
//! file (written by `web/scripts/compress-dist.mjs`) is sent instead when the browser accepts it.
//! Paths that look like a page get `index.html` (the SPA's router takes over); paths that look
//! like a file and don't exist get a 404, so a stale chunk name never comes back as HTML.
//!
//! Every response carries the browser security headers from [`security_headers`]. The CSP allows
//! the inline scripts of `index.html` by hash, computed from the file actually served.

use std::{borrow::Cow, path::PathBuf, sync::Arc};

use axum::{
    Router,
    body::Body,
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::Engine;
use sha2::{Digest, Sha256};

#[derive(rust_embed::RustEmbed)]
#[folder = "../web/dist"]
#[allow_missing = true]
struct Embedded;

/// Where the front end's files are read from.
#[derive(Clone, Debug)]
pub enum Source {
    /// Compiled into the binary (release) or read from `web/dist` (debug).
    Embedded,
    /// A directory on disk (`STATIC_DIR`).
    Dir(Arc<PathBuf>),
}

struct File {
    bytes: Cow<'static, [u8]>,
    etag: String,
}

impl Source {
    /// `STATIC_DIR` if set, else the embedded build if there is one. A `STATIC_DIR` without an
    /// `index.html` (such as `/app/web`, which images before 0.1.5 had) falls back to the
    /// embedded build with a warning rather than serving nothing.
    pub fn pick(static_dir: Option<&str>) -> Option<Self> {
        let embedded = Embedded::get("index.html").is_some().then_some(Self::Embedded);
        match static_dir {
            Some(dir) if std::path::Path::new(dir).join("index.html").is_file() => {
                Some(Self::Dir(Arc::new(dir.into())))
            }
            Some(dir) => {
                tracing::warn!(dir, "STATIC_DIR has no index.html; ignoring it");
                embedded
            }
            None => embedded,
        }
    }

    async fn get(&self, path: &str) -> Option<File> {
        match self {
            Self::Embedded => {
                let file = Embedded::get(path)?;
                let etag = etag(&file.metadata.sha256_hash());
                Some(File { bytes: file.data, etag })
            }
            Self::Dir(dir) => {
                let full = dir.join(path);
                if !tokio::fs::metadata(&full).await.ok()?.is_file() {
                    return None;
                }
                let bytes = tokio::fs::read(&full).await.ok()?;
                let etag = etag(&Sha256::digest(&bytes));
                Some(File { bytes: bytes.into(), etag })
            }
        }
    }
}

fn etag(hash: &[u8]) -> String {
    format!("\"{}\"", hex::encode(&hash[..16]))
}

/// Serves the front end behind `app` (as its fallback), from `STATIC_DIR` or the embedded build.
/// Without either, `app` is returned as is (API only).
pub fn with_frontend(app: Router, static_dir: Option<&str>) -> Router {
    match Source::pick(static_dir) {
        Some(source) => {
            match &source {
                Source::Embedded => tracing::info!("serving the embedded front end"),
                Source::Dir(dir) => tracing::info!(dir = %dir.display(), "serving the front end from STATIC_DIR"),
            }
            with_source(app, source)
        }
        None => {
            tracing::warn!("no front end: this binary was built without web/dist and STATIC_DIR is unset (API only)");
            app
        }
    }
}

/// [`with_frontend`] with an explicit source.
pub fn with_source(app: Router, source: Source) -> Router {
    app.fallback(move |req: Request| {
        let source = source.clone();
        async move { serve(&source, req.method(), req.uri().path(), req.headers()).await }
    })
}

async fn serve(source: &Source, method: &Method, path: &str, req_headers: &HeaderMap) -> Response {
    if method != Method::GET && method != Method::HEAD {
        let mut res = StatusCode::METHOD_NOT_ALLOWED.into_response();
        res.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return finish(res, None);
    }
    let rel = path.trim_start_matches('/');
    // No percent-decoding: Vite's file names are plain ASCII. Anything that could leave the
    // directory is simply not found.
    let safe = !rel.split('/').any(|s| s == ".." || s == ".") && !rel.contains(['\\', '\0']);
    let file_like = rel.starts_with("assets/") || rel.rsplit('/').next().is_some_and(|last| last.contains('.'));
    let (rel, file) = match (rel, safe) {
        ("", _) => ("index.html", source.get("index.html").await),
        (rel, true) => match source.get(rel).await {
            Some(file) => (rel, Some(file)),
            None if file_like => (rel, None),
            None => ("index.html", source.get("index.html").await),
        },
        (rel, false) => (rel, None),
    };
    let Some(file) = file else {
        return finish((StatusCode::NOT_FOUND, "not found").into_response(), None);
    };
    let is_index = rel == "index.html";
    let cache = if rel.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    let mime = mime_guess::from_path(rel).first_or_octet_stream();
    let csp_hashes = is_index.then(|| inline_script_hashes(&file.bytes));

    // A precompressed sibling, if the browser takes it (not for index.html: its CSP hashes the raw file).
    let mut body = file.bytes;
    let mut etag = file.etag;
    let mut encoding = None;
    if !is_index {
        for (name, ext) in [("br", "br"), ("gzip", "gz")] {
            if accepts(req_headers, name)
                && let Some(packed) = source.get(&format!("{rel}.{ext}")).await
            {
                body = packed.bytes;
                etag = format!("{}-{ext}\"", etag.trim_end_matches('"'));
                encoding = Some(name);
                break;
            }
        }
    }

    let not_modified = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"));
    let mut res = if not_modified {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let len = body.len();
        let mut res =
            if method == Method::HEAD { Response::new(Body::empty()) } else { Response::new(Body::from(body)) };
        res.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(len));
        let text = mime.type_() == mime_guess::mime::TEXT || mime.subtype() == mime_guess::mime::JAVASCRIPT;
        let mime = if text { format!("{mime}; charset=utf-8") } else { mime.to_string() };
        res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_str(&mime).expect("mime"));
        if let Some(encoding) = encoding {
            res.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static(encoding));
        }
        res
    };
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(header::ETAG, HeaderValue::from_str(&etag).expect("etag"));
    h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    finish(res, csp_hashes.as_deref())
}

fn finish(mut res: Response, script_hashes: Option<&[String]>) -> Response {
    for (name, value) in security_headers(script_hashes.unwrap_or_default()) {
        res.headers_mut().insert(name, value);
    }
    res
}

/// Whether `Accept-Encoding` lists `coding` without `q=0`.
fn accepts(headers: &HeaderMap, coding: &str) -> bool {
    headers.get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).any(
        |item| {
            let mut parts = item.split(';').map(str::trim);
            parts.next().is_some_and(|name| name.eq_ignore_ascii_case(coding))
                && !parts.any(|p| p.strip_prefix("q=").is_some_and(|q| q.parse::<f32>().is_ok_and(|q| q == 0.0)))
        },
    )
}

/// `'sha256-…'` sources for every inline `<script>` (one without `src`) in an HTML page.
pub fn inline_script_hashes(html: &[u8]) -> Vec<String> {
    let html = String::from_utf8_lossy(html);
    let mut hashes = Vec::new();
    let mut rest = &*html;
    while let Some(start) = rest.find("<script") {
        rest = &rest[start + "<script".len()..];
        let Some(open_end) = rest.find('>') else { break };
        let attrs = &rest[..open_end];
        rest = &rest[open_end + 1..];
        let Some(close) = rest.find("</script") else { break };
        let content = &rest[..close];
        rest = &rest[close..];
        if !attrs.contains("src=") && !content.is_empty() {
            let digest = Sha256::digest(content.as_bytes());
            hashes.push(format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(digest)));
        }
    }
    hashes
}

/// The front end's Content-Security-Policy.
///
/// - Scripts: same origin, plus the inline theme script of `index.html` by hash. No
///   `'unsafe-inline'`, no `'unsafe-eval'`: this is what stops an injected `<script>` or `on…=`
///   handler from reading the token in `localStorage`.
/// - Styles: `'unsafe-inline'`, for the boot `<style>` of `index.html` and the `<style>` tags
///   components inject at run time (toasts, charts).
/// - Images: `data:` (watermark, captcha), `blob:`, and any `https:` URL (avatars are links).
/// - Frames: menus may embed any `http(s)` page; this site itself can be framed only by itself.
pub fn csp(script_hashes: &[String]) -> String {
    let mut script_src = String::from("'self'");
    for hash in script_hashes {
        script_src.push(' ');
        script_src.push_str(hash);
    }
    format!(
        "default-src 'self'; script-src {script_src}; style-src 'self' 'unsafe-inline'; \
         img-src 'self' data: blob: https:; font-src 'self' data:; connect-src 'self'; \
         frame-src 'self' https: http:; worker-src 'self' blob:; object-src 'none'; base-uri 'self'; \
         form-action 'self'; frame-ancestors 'self'"
    )
}

/// The Swagger UI page's policy: its bundle sets inline styles and uses `data:` images.
pub const SWAGGER_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data: https:; connect-src 'self'; object-src 'none'; base-uri 'self'; \
     form-action 'self'; frame-ancestors 'self'";

/// Browser features the admin never uses.
pub const PERMISSIONS_POLICY: &str =
    "camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), bluetooth=(), hid=()";

/// Headers on every front-end response.
pub fn security_headers(script_hashes: &[String]) -> [(HeaderName, HeaderValue); 5] {
    [
        (header::CONTENT_SECURITY_POLICY, HeaderValue::from_str(&csp(script_hashes)).expect("csp")),
        (header::X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN")),
        (header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        (header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin")),
        (HeaderName::from_static("permissions-policy"), HeaderValue::from_static(PERMISSIONS_POLICY)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_only_inline_scripts() {
        let html = br#"<script>a()</script><script type="module" src="/x.js"></script><script>
b()</script>"#;
        let hashes = inline_script_hashes(html);
        assert_eq!(hashes.len(), 2);
        let expected = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(b"a()"));
        assert_eq!(hashes[0], format!("'sha256-{expected}'"));
    }

    #[test]
    fn accept_encoding() {
        let mut h = HeaderMap::new();
        h.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("gzip, deflate, br;q=0"));
        assert!(accepts(&h, "gzip"));
        assert!(!accepts(&h, "br"));
    }
}
