//! Serves the web app built into the program, with security headers on every response.

use axum::{
    http::{header, HeaderValue, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

/// The built web app (web/dist). Release builds contain the files; debug builds read the folder.
#[derive(RustEmbed)]
#[folder = "../web/dist/"]
struct Assets;

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; \
    font-src 'self' https://fonts.gstatic.com; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; \
    frame-ancestors 'none'; base-uri 'self'; form-action 'self'";

/// A file of the web app, or the app itself for any other address (such as /r/<slug>), so the
/// browser can handle the route.
pub async fn static_files(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let (name, file) = match Assets::get(path).filter(|_| !path.is_empty()) {
        Some(file) => (path, file),
        None => match Assets::get("index.html") {
            Some(file) => ("index.html", file),
            None => return (StatusCode::NOT_FOUND, "The web app is not part of this build.").into_response(),
        },
    };
    let content_type = mime_guess::from_path(name).first_or_octet_stream().to_string();
    // Built assets have a content hash in their name and never change.
    let cache = if name.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, cache.to_string())], file.data).into_response()
}

pub async fn security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "strict-origin-when-cross-origin"),
        ("x-frame-options", "DENY"),
        ("permissions-policy", "camera=(self), microphone=(), geolocation=()"),
        ("content-security-policy", CSP),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}
