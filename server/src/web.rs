//! Serves the web app built into the program, with security headers on every response.

use axum::{
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;
use serde_json::{json, Map, Value};

use crate::{db::RowExt, error::ApiError, menu, reservations, St};

/// The built web app (web/dist). Release builds contain the files; debug builds read the folder.
#[derive(RustEmbed)]
#[folder = "../web/dist/"]
struct Assets;

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    font-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; \
    frame-ancestors 'none'; base-uri 'self'; form-action 'self'";

/// A file of the web app, or the app itself for any other address (such as /r/<slug>), so the
/// browser can handle the route. A restaurant's guest page also gets its name, description and
/// structured data in the page itself, for Google, other search engines and link previews.
pub async fn static_files(State(st): State<St>, headers: HeaderMap, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path == "robots.txt" || path == "sitemap.xml" {
        return crawler_file(&st, &headers, path).await;
    }
    if path == "manifest.webmanifest" {
        return manifest(&st, uri.query()).await;
    }
    if let Some(size) = icon_size(path) {
        return icon(size);
    }
    let (name, file) = match Assets::get(path).filter(|_| !path.is_empty()) {
        Some(file) => (path, file),
        None => match Assets::get("index.html") {
            Some(file) => ("index.html", file),
            None => return (StatusCode::NOT_FOUND, "The web app is not part of this build.").into_response(),
        },
    };
    let content_type = content_type(name).to_string();
    if name == "index.html" {
        // Added to a home screen, the app opens the page it was added from.
        let start: String = url::form_urlencoded::byte_serialize(app_start(path, uri.query(), None).as_bytes()).collect();
        let mut page = String::from_utf8_lossy(&file.data).replacen(r#"href="/manifest.webmanifest""#, &format!(r#"href="/manifest.webmanifest?start={start}""#), 1);
        // The restaurant's logo as the tab and home screen icon.
        if let Some((slug, hash)) = logo_for(&st, guest_slug(path)).await {
            page = page
                .replacen(r#"<link rel="icon" type="image/svg+xml" href="/icon.svg">"#, &format!(r#"<link rel="icon" type="image/png" href="{}">"#, logo_icon_url(&slug, &hash, 192)), 1)
                .replacen(r#"href="/apple-touch-icon.png""#, &format!(r#"href="{}""#, logo_icon_url(&slug, &hash, 180)), 1);
        }
        if let Some(slug) = guest_slug(path) {
            match guest_head(&st, &headers, slug).await {
                Ok(Some(head)) => {
                    // The guest page's own description replaces TableMan's.
                    page = page
                        .replacen(r#"<meta name="description" content="TableMan: menus, table orders, reservations and team tools for restaurants.">"#, "", 1)
                        .replacen("<title>TableMan</title>", &head, 1);
                }
                Ok(None) => {}
                Err(error) => tracing::warn!("Guest page details for {slug}: {}", error.detail),
            }
        }
        return ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "no-cache".to_string())], page).into_response();
    }
    // Built assets have a content hash in their name and never change.
    let cache = if name.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, cache.to_string())], file.data).into_response()
}

/// The areas of the dashboard that install as their own app, each opening straight on its tab:
/// the hash after `#`, and the app's name.
const AREAS: [(&str, &str); 5] = [("floor", "Tables"), ("kitchen", "Kitchen"), ("orders", "Orders"), ("reservations", "Bookings"), ("waitlist", "Waitlist")];

/// The page an app added to a home screen opens: a restaurant's guest page, the kitchen display,
/// the checkout screen, the self-order kiosk or self-checkout, one area of the dashboard (`hash`, such as "kitchen"), or else the
/// dashboard.
fn app_start(path: &str, query: Option<&str>, hash: Option<&str>) -> String {
    if let Some(slug) = guest_slug(path.trim_start_matches('/')) {
        return format!("/r/{slug}");
    }
    let asked = |page: &str| url::form_urlencoded::parse(query.unwrap_or("").as_bytes()).any(|(key, value)| key == page && value == "1");
    if let Some(page) = ["kitchen", "checkout"].into_iter().find(|page| asked(*page)) {
        return format!("/?{page}=1");
    }
    let kiosk = url::form_urlencoded::parse(query.unwrap_or("").as_bytes()).find(|(key, _)| key == "kiosk").map(|(_, value)| value.into_owned());
    match kiosk.as_deref() {
        Some("1") => return "/?kiosk=1".into(),
        Some("scan") => return "/?kiosk=scan".into(),
        _ => {}
    }
    match AREAS.iter().find(|(area, _)| hash == Some(*area)) {
        Some((area, _)) => format!("/?owner=1#{area}"),
        None => "/?owner=1".into(),
    }
}

/// Home screen icons in the sizes phones and computers ask for, made from the program's own icon.
const ICONS: [(&str, u32); 3] = [("icon-192.png", 192), ("icon-512.png", 512), ("apple-touch-icon.png", 180)];

/// The sizes of icons made from a restaurant's logo (public.rs).
pub(crate) const ICON_SIZES: [u32; 3] = [180, 192, 512];

fn icon_size(path: &str) -> Option<u32> {
    ICONS.iter().find(|(name, _)| *name == path).map(|(_, size)| *size)
}

fn icon(size: u32) -> Response {
    use std::{collections::HashMap, io::Cursor, sync::{Mutex, OnceLock}};
    static MADE: OnceLock<Mutex<HashMap<u32, Vec<u8>>>> = OnceLock::new();
    let made = MADE.get_or_init(Default::default);
    let cached = made.lock().unwrap_or_else(|e| e.into_inner()).get(&size).cloned();
    let png = match cached {
        Some(png) => png,
        None => {
            let resized = image::load_from_memory(include_bytes!("../assets/icon-1024.png"))
                .map(|full| full.resize_exact(size, size, image::imageops::FilterType::Lanczos3));
            let mut png = Vec::new();
            if resized.and_then(|image| image.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)).is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            made.lock().unwrap_or_else(|e| e.into_inner()).insert(size, png.clone());
            png
        }
    };
    ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "public, max-age=86400")], png).into_response()
}

/// A square icon from a logo: the whole logo, centred on white with a margin, as phones round or
/// cut the corners. None if the stored image cannot be read.
pub(crate) fn logo_icon(bytes: &[u8], size: u32) -> Option<Vec<u8>> {
    let logo = image::load_from_memory(bytes).ok()?;
    let inner = size * 4 / 5;
    let fitted = logo.resize(inner, inner, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut canvas = image::RgbaImage::from_pixel(size, size, image::Rgba([255, 255, 255, 255]));
    let x = i64::from((size - fitted.width()) / 2);
    let y = i64::from((size - fitted.height()) / 2);
    image::imageops::overlay(&mut canvas, &fitted, x, y);
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(canvas).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

/// Icons made from logos, by logo hash and size, so a logo is not decoded and resized on every
/// request. A changed logo has a new hash. Emptied when it holds 100, which is rarely reached.
type LogoIcons = std::sync::Mutex<std::collections::HashMap<(String, u32), Vec<u8>>>;

fn logo_icons() -> &'static LogoIcons {
    static MADE: std::sync::OnceLock<LogoIcons> = std::sync::OnceLock::new();
    MADE.get_or_init(Default::default)
}

pub(crate) fn kept_logo_icon(hash: &str, size: u32) -> Option<Vec<u8>> {
    logo_icons().lock().unwrap_or_else(|e| e.into_inner()).get(&(hash.to_string(), size)).cloned()
}

pub(crate) fn keep_logo_icon(hash: String, size: u32, png: Vec<u8>) {
    let mut made = logo_icons().lock().unwrap_or_else(|e| e.into_inner());
    if made.len() >= 100 {
        made.clear();
    }
    made.insert((hash, size), png);
}

fn logo_icon_url(slug: &str, hash: &str, size: u32) -> String {
    format!("/api/public/{slug}/icon/{size}?v={hash}")
}

/// The restaurant whose logo makes the icons: a guest page's own, or on staff pages the only
/// restaurant on this server (with several, TableMan's icon). Its guest link and logo hash.
async fn logo_for(st: &St, slug: Option<&str>) -> Option<(String, String)> {
    let mut c = st.db.acquire().await.ok()?;
    let rows = match slug {
        Some(slug) => sqlx::query("SELECT slug,logo_hash FROM owners WHERE slug=$1").bind(slug).fetch_all(&mut *c).await.ok()?,
        None => sqlx::query("SELECT slug,logo_hash FROM owners ORDER BY id LIMIT 2").fetch_all(&mut *c).await.ok()?,
    };
    let [row] = rows.as_slice() else { return None };
    Some((row.text("slug").ok()?, row.text_opt("logo_hash").ok()??))
}

/// The web app manifest for adding TableMan to a home screen, for the page given as `start`:
/// a guest page installs as the restaurant's own app, opening its menu.
async fn manifest(st: &St, query: Option<&str>) -> Response {
    let wanted = url::form_urlencoded::parse(query.unwrap_or("").as_bytes()).find(|(key, _)| key == "start").map(|(_, value)| value.into_owned());
    let start = match wanted {
        Some(wanted) => {
            let (page, hash) = wanted.split_once('#').map_or((wanted.as_str(), None), |(page, hash)| (page, Some(hash)));
            let (path, query) = page.split_once('?').map_or((page, None), |(path, query)| (path, Some(query)));
            app_start(path, query, hash)
        }
        None => app_start("", None, None),
    };
    let mut name: String = match start.as_str() {
        "/?kitchen=1" => "TableMan kitchen display".into(),
        "/?checkout=1" => "TableMan checkout".into(),
        "/?kiosk=1" => "TableMan kiosk".into(),
        "/?kiosk=scan" => "TableMan self-checkout".into(),
        other => match other.strip_prefix("/?owner=1#").and_then(|hash| AREAS.iter().find(|(area, _)| *area == hash)) {
            Some((_, title)) => format!("TableMan {}", title.to_lowercase()),
            None => "TableMan".into(),
        },
    };
    // A guest page: the restaurant's name.
    if let Some(slug) = start.strip_prefix("/r/") {
        if let Ok(mut c) = st.db.acquire().await {
            let found: Option<String> = sqlx::query_scalar("SELECT name FROM owners WHERE slug=$1").bind(slug).fetch_optional(&mut *c).await.ok().flatten();
            if let Some(found) = found {
                name = found;
            }
        }
    }
    let icons = match logo_for(st, start.strip_prefix("/r/")).await {
        Some((slug, hash)) => json!([
            {"src": logo_icon_url(&slug, &hash, 192), "sizes": "192x192", "type": "image/png", "purpose": "any"},
            {"src": logo_icon_url(&slug, &hash, 512), "sizes": "512x512", "type": "image/png", "purpose": "any"},
        ]),
        None => json!([
            {"src": "/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any"},
            {"src": "/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any"},
            {"src": "/icon.svg", "sizes": "any", "type": "image/svg+xml", "purpose": "any"},
        ]),
    };
    let body = json!({
        "name": name, "short_name": name, "id": start, "start_url": start, "scope": "/",
        "description": "Menus, table orders, reservations and team tools for restaurants.",
        "display": display(&start), "background_color": "#f7f8f3", "theme_color": "#245b45",
        "icons": icons,
    });
    ([(header::CONTENT_TYPE, "application/manifest+json"), (header::CACHE_CONTROL, "no-cache")], body.to_string()).into_response()
}

/// How an installed app opens: the screens guests or the kitchen look at fill the whole screen,
/// with no bars of the phone or tablet; the others open as an app window.
fn display(start: &str) -> &'static str {
    if ["/?kitchen=1", "/?checkout=1", "/?kiosk=1", "/?kiosk=scan"].contains(&start) {
        "fullscreen"
    } else {
        "standalone"
    }
}

/// robots.txt and sitemap.xml, so search engines find every restaurant's guest page and leave the
/// rest of the app alone.
async fn crawler_file(st: &St, headers: &HeaderMap, path: &str) -> Response {
    let base = origin(headers).unwrap_or_default();
    if path == "robots.txt" {
        let text = format!("User-agent: *\nAllow: /r/\nDisallow: /api/\nDisallow: /?\nSitemap: {base}/sitemap.xml\n");
        return ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text).into_response();
    }
    let slugs: Vec<String> = match st.db.acquire().await {
        Ok(mut c) => sqlx::query_scalar("SELECT slug FROM owners ORDER BY id").fetch_all(&mut *c).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for slug in slugs.iter().filter(|s| guest_slug(&format!("r/{s}")).is_some()) {
        xml.push_str(&format!("  <url><loc>{}</loc></url>\n", escape(&format!("{base}/r/{slug}"))));
    }
    xml.push_str("</urlset>\n");
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8")], xml).into_response()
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

/// The restaurant link name in a guest page address, `r/<slug>`.
/// Slugs are URL-safe base64 (letters, digits, - and _) or a name the owner chose.
fn guest_slug(path: &str) -> Option<&str> {
    let slug = path.strip_prefix("r/")?.trim_end_matches('/');
    (!slug.is_empty() && slug.len() <= 80 && slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(slug)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// The address the visitor used, such as https://order.your-restaurant.com, so links in the
/// page work for search engines and link previews.
pub(crate) fn origin(headers: &HeaderMap) -> Option<String> {
    let host = headers.get(header::HOST)?.to_str().ok()?;
    if host.is_empty() || !host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c)) {
        return None;
    }
    let scheme = match headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) {
        Some("https") => "https",
        _ => "http",
    };
    Some(format!("{scheme}://{host}"))
}

fn price(cents: i64) -> String {
    crate::util::money(cents)
}

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// Drops empty values, which structured data checkers report as errors.
fn compact(object: Value) -> Value {
    match object {
        Value::Object(map) => Value::Object(
            map.into_iter().filter(|(_, v)| !(v.is_null() || v.as_str() == Some("") || v.as_array().is_some_and(Vec::is_empty))).map(|(k, v)| (k, compact(v))).collect(),
        ),
        Value::Array(list) => Value::Array(list.into_iter().map(compact).collect()),
        other => other,
    }
}

/// Title, description, link preview tags and schema.org Restaurant data for a guest page.
async fn guest_head(st: &St, headers: &HeaderMap, slug: &str) -> Result<Option<String>, ApiError> {
    let Some(base) = origin(headers) else { return Ok(None) };
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT id,name,hero_message,address,phone,cuisine,country_code,currency,ordering_enabled,reservations_enabled,hero_image_hash,google_verification \
         FROM owners WHERE slug=$1",
    )
    .bind(slug)
    .fetch_optional(&mut *c)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let id = row.int("id")?;
    let name = row.text("name")?;
    let description = row.text("hero_message")?;
    let currency = row.text("currency")?;
    let page = format!("{base}/r/{slug}");
    let image = row.text_opt("hero_image_hash")?.map(|hash| format!("{base}/api/public/{slug}/hero?v={hash}"));

    let mut sections: Vec<(String, Vec<Value>)> = Vec::new();
    for item in menu::items(&mut c, id, slug).await?.into_iter().filter(|i| i["available"] == true) {
        let category = item["category"].as_str().filter(|c| !c.is_empty()).unwrap_or("Menu").to_string();
        let entry = json!({
            "@type": "MenuItem",
            "name": item["name"],
            "description": item["description"],
            "image": item["photo_url"].as_str().map(|url| format!("{base}{url}")),
            "offers": {"@type": "Offer", "price": price(item["price"].as_i64().unwrap_or(0)), "priceCurrency": currency},
        });
        match sections.iter_mut().find(|(name, _)| *name == category) {
            Some((_, items)) => items.push(entry),
            None => sections.push((category, vec![entry])),
        }
    }
    let hours: Vec<Value> = reservations::opening_hours(&mut c, id)
        .await?
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| {
            let day = DAYS.get(usize::try_from(h["weekday"].as_i64()? - 1).ok()?)?;
            Some(json!({"@type": "OpeningHoursSpecification", "dayOfWeek": format!("https://schema.org/{day}"), "opens": h["opens"], "closes": h["closes"]}))
        })
        .collect();
    drop(c);

    let booking = row.flag("reservations_enabled")?;
    let ordering = row.flag("ordering_enabled")?;
    let mut actions = Vec::new();
    if booking {
        actions.push(json!({"@type": "ReserveAction", "target": {"@type": "EntryPoint", "urlTemplate": format!("{page}#book")}}));
    }
    if ordering {
        actions.push(json!({"@type": "OrderAction", "target": {"@type": "EntryPoint", "urlTemplate": page}}));
    }
    let mut data = Map::new();
    data.insert("@context".into(), json!("https://schema.org"));
    data.insert("@type".into(), json!("Restaurant"));
    data.insert("name".into(), json!(name));
    data.insert("url".into(), json!(page));
    data.insert("description".into(), json!(description));
    data.insert("image".into(), json!(image));
    data.insert("telephone".into(), json!(row.text_opt("phone")?));
    data.insert("servesCuisine".into(), json!(row.text_opt("cuisine")?));
    if let Some(address) = row.text_opt("address")? {
        data.insert("address".into(), json!({"@type": "PostalAddress", "streetAddress": address, "addressCountry": row.text_opt("country_code")?}));
    }
    data.insert("acceptsReservations".into(), if booking { json!(format!("{page}#book")) } else { json!(false) });
    data.insert("currenciesAccepted".into(), json!(currency));
    data.insert(
        "hasMenu".into(),
        json!({
            "@type": "Menu",
            "url": page,
            "hasMenuSection": sections.into_iter().map(|(name, items)| json!({"@type": "MenuSection", "name": name, "hasMenuItem": items})).collect::<Vec<_>>(),
        }),
    );
    data.insert("openingHoursSpecification".into(), json!(hours));
    data.insert("potentialAction".into(), json!(actions));
    // "<" is escaped so the data cannot end the script element early.
    let structured = serde_json::to_string(&compact(Value::Object(data))).unwrap_or_default().replace('<', "\\u003c");

    let title = escape(&format!("{name} · Menu{}{}", if ordering { ", order" } else { "" }, if booking { ", book a table" } else { "" }));
    let summary = escape(&description);
    let mut head = format!(
        "<title>{title}</title>\n    <meta name=\"description\" content=\"{summary}\">\n    <link rel=\"canonical\" href=\"{url}\">\n    \
         <meta property=\"og:type\" content=\"restaurant\">\n    <meta property=\"og:title\" content=\"{title}\">\n    \
         <meta property=\"og:description\" content=\"{summary}\">\n    <meta property=\"og:url\" content=\"{url}\">\n",
        url = escape(&page),
    );
    if let Some(image) = image {
        head.push_str(&format!("    <meta property=\"og:image\" content=\"{}\">\n", escape(&image)));
    }
    // Google Search Console checks that this page belongs to the owner.
    if let Some(code) = row.text_opt("google_verification")? {
        head.push_str(&format!("    <meta name=\"google-site-verification\" content=\"{}\">\n", escape(&code)));
    }
    head.push_str(&format!("    <script type=\"application/ld+json\">{structured}</script>"));
    Ok(Some(head))
}

/// The type of a file of the web app, from its extension: the few kinds a Vite build contains.
fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_get_their_type() {
        assert_eq!(content_type("assets/index-abc.js"), "text/javascript; charset=utf-8");
        assert_eq!(content_type("fonts/dm-sans-latin.WOFF2"), "font/woff2");
        assert_eq!(content_type("manifest.webmanifest"), "application/manifest+json");
        assert_eq!(content_type("README"), "application/octet-stream");
    }

    #[test]
    fn apps_open_the_page_they_were_added_from() {
        assert_eq!(app_start("r/garden-table", Some("table=3"), None), "/r/garden-table");
        assert_eq!(app_start("/r/garden-table", None, None), "/r/garden-table");
        assert_eq!(app_start("", Some("kitchen=1"), None), "/?kitchen=1");
        assert_eq!(app_start("", Some("checkout=1&x=2"), None), "/?checkout=1");
        assert_eq!(app_start("", Some("owner=1"), None), "/?owner=1");
        assert_eq!(app_start("r/<script>", None, None), "/?owner=1");
        assert_eq!(app_start("//elsewhere.example", None, None), "/?owner=1");
        // Each area of the dashboard installs on its own; anything else is the dashboard.
        assert_eq!(app_start("", Some("owner=1"), Some("kitchen")), "/?owner=1#kitchen");
        assert_eq!(app_start("", Some("owner=1"), Some("reservations")), "/?owner=1#reservations");
        assert_eq!(app_start("", Some("owner=1"), Some("staff")), "/?owner=1");
        assert_eq!(app_start("", Some("kitchen=1"), Some("orders")), "/?kitchen=1");
        assert_eq!(app_start("", Some("kiosk=1"), None), "/?kiosk=1");
        assert_eq!(app_start("", Some("kiosk=scan"), None), "/?kiosk=scan");
        assert_eq!(app_start("", Some("kiosk=other"), None), "/?owner=1");
        // Screens facing guests or the kitchen fill the screen; the dashboard opens as an app window.
        assert_eq!(display("/?kiosk=scan"), "fullscreen");
        assert_eq!(display("/?kitchen=1"), "fullscreen");
        assert_eq!(display("/?owner=1#floor"), "standalone");
        assert_eq!(display("/r/garden-table"), "standalone");
        assert_eq!(icon_size("icon-512.png"), Some(512));
        assert_eq!(icon_size("icon-9.png"), None);
        assert_eq!(icon(192).status(), StatusCode::OK);
    }

    #[test]
    fn guest_pages_and_values() {
        assert_eq!(guest_slug("r/la-piazza"), Some("la-piazza"));
        assert_eq!(guest_slug("r/la-piazza/"), Some("la-piazza"));
        assert_eq!(guest_slug("r/wIqWS-Jhqjq1Q_B6"), Some("wIqWS-Jhqjq1Q_B6"));
        assert_eq!(guest_slug("r/../secret"), None);
        assert_eq!(guest_slug("assets/app.js"), None);
        assert_eq!(price(1250), "12.50");
        assert_eq!(price(5), "0.05");
        assert_eq!(escape("Tom & Jerry's <b>\""), "Tom &amp; Jerry&#39;s &lt;b&gt;&quot;");
        let compacted = compact(json!({"a": null, "b": "", "c": [], "d": {"e": null, "f": 1}}));
        assert_eq!(compacted, json!({"d": {"f": 1}}));
    }
}
