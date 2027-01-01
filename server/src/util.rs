//! Shared helpers: time, random tokens, input rules, rate limiting, photos, uploads and email.

use std::{
    collections::HashMap,
    io::Cursor,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
};

use axum::{
    extract::{multipart::MultipartError, ConnectInfo, FromRequest, Multipart, Request, State},
    http::{header::CONTENT_TYPE, HeaderMap, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, SecondsFormat, Utc};
use image::{ImageFormat, ImageReader};
use lettre::{
    message::header::ContentType, transport::smtp::authentication::Credentials, AsyncSmtpTransport,
    AsyncTransport, Message, Tokio1Executor,
};
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::{config::Config, error::*, St};

// ---------------------------------------------------------------------------------------------
// Time and tokens

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub fn datetime(ms: i64) -> DateTime<Utc> {
    DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_default()
}

/// A stored time as an ISO-8601 string in UTC, for API responses.
pub fn iso(ms: i64) -> String {
    datetime(ms).to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// A random URL-safe identifier made of `bytes` random bytes.
pub fn random_token(bytes: usize) -> String {
    let mut value = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut value);
    URL_SAFE_NO_PAD.encode(value)
}

pub fn sha256_hex(value: &[u8]) -> String {
    format!("{:x}", Sha256::digest(value))
}

// ---------------------------------------------------------------------------------------------
// Input rules

/// The currencies a restaurant can use. Amounts are stored in hundredths, also for currencies
/// people pay in whole units (rupiah, dong).
pub const CURRENCIES: [&str; 23] = [
    "EUR", "USD", "GBP", "CHF", "CNY", "CAD", "AUD", "INR", "HKD", "SGD", "BRL", "MXN", "ARS", "COP", "PEN", "NGN", "GHS", "ZAR", "KES", "THB",
    "MYR", "IDR", "VND",
];

/// Currencies paid in whole units, which payment providers count differently: TableMan takes
/// them in cash and with bank codes only.
pub const WHOLE_UNITS: [&str; 2] = ["IDR", "VND"];

/// An amount in hundredths written with two decimals, such as 12.50 or -0.50. The sign is
/// written by hand, as -50 / 100 is 0 and would lose it.
pub fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", cents.unsigned_abs() / 100, cents.unsigned_abs() % 100)
}

/// Text length as browsers and the previous server counted it (UTF-16 code units).
pub fn len16(value: &str) -> usize {
    value.encode_utf16().count()
}

/// A field that must contain text, at most `max` characters long.
pub fn required(value: &Option<String>, max: usize) -> Result<String, ApiError> {
    match value {
        Some(text) if !text.trim().is_empty() && len16(text) <= max => Ok(text.clone()),
        _ => Err(invalid()),
    }
}

/// An optional field of at most `max` characters.
pub fn optional(value: &Option<String>, max: usize) -> Result<Option<String>, ApiError> {
    match value {
        Some(text) if len16(text) > max => Err(invalid()),
        other => Ok(other.clone()),
    }
}

/// The trimmed text, or None when it is missing or blank.
pub fn trim_to_none(value: &Option<String>) -> Option<String> {
    value.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(String::from)
}

pub fn looks_like_email(value: &str) -> bool {
    let value = value.trim();
    let Some((local, domain)) = value.split_once('@') else { return false };
    let clean = |part: &str| !part.is_empty() && !part.contains('@') && !part.chars().any(char::is_whitespace);
    clean(local) && clean(domain) && domain.char_indices().any(|(i, c)| c == '.' && i > 0 && i + 1 < domain.len())
}

pub fn valid_email(value: &str) -> Result<String, ApiError> {
    let email = value.trim().to_lowercase();
    if !looks_like_email(&email) || len16(&email) > 200 {
        return Err(bad("Enter a valid email address"));
    }
    Ok(email)
}

pub fn check_password(password: &str) -> Result<(), ApiError> {
    if len16(password) < 8 {
        return Err(bad("Password must be at least 8 characters"));
    }
    if password.len() > 72 {
        return Err(bad("Password must be at most 72 bytes"));
    }
    Ok(())
}

/// Reads a yes/no query parameter such as `?active=true`. Missing means no.
pub fn query_flag(value: Option<&String>) -> Result<bool, ApiError> {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("false") | Some("off") | Some("no") | Some("0") => Ok(false),
        Some("true") | Some("on") | Some("yes") | Some("1") => Ok(true),
        _ => Err(invalid()),
    }
}

/// Lenient readers for JSON fields: numbers may also arrive as text, and empty text means "not set".
pub mod de {
    use serde::{de::Error, Deserialize, Deserializer};
    use serde_json::Value;

    pub fn int<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
        match Option::<Value>::deserialize(deserializer)? {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(n)) => n
                .as_i64()
                .or_else(|| n.as_f64().filter(|f| f.is_finite() && f.abs() < 9e15).map(|f| f as i64))
                .map(Some)
                .ok_or_else(|| D::Error::custom("number out of range")),
            Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
            Some(Value::String(s)) => s.trim().parse::<i64>().map(Some).map_err(D::Error::custom),
            Some(_) => Err(D::Error::custom("expected a number")),
        }
    }

    pub fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<bool>, D::Error> {
        match Option::<Value>::deserialize(deserializer)? {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(b)),
            Some(Value::String(s)) if s.eq_ignore_ascii_case("true") => Ok(Some(true)),
            Some(Value::String(s)) if s.eq_ignore_ascii_case("false") => Ok(Some(false)),
            Some(_) => Err(D::Error::custom("expected true or false")),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Rate limiting

/// In-memory fixed-window rate limiter for one server process.
#[derive(Default)]
pub struct RateLimiter {
    windows: Mutex<HashMap<String, (i64, u32)>>,
}

impl RateLimiter {
    /// Returns false when `key` has already been used `limit` times in the minute of `now_ms`.
    pub fn try_acquire_at(&self, key: &str, limit: u32, now_ms: i64) -> bool {
        let minute = now_ms / 60_000;
        let mut windows = self.windows.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if windows.len() > 50_000 {
            windows.retain(|_, (window, _)| *window >= minute);
        }
        let entry = windows.entry(key.to_string()).or_insert((minute, 0));
        if entry.0 != minute {
            *entry = (minute, 0);
        }
        entry.1 += 1;
        entry.1 <= limit
    }

    pub fn check(&self, key: &str, limit: u32) -> Result<(), ApiError> {
        if self.try_acquire_at(key, limit, now_ms()) { Ok(()) } else { Err(too_many_requests()) }
    }
}

/// The address to put in links sent to people, such as password reset and booking emails:
/// PUBLIC_URL when it is set, else the online address while TableMan is online, else this
/// computer's address on the restaurant's network. Never localhost when anything better exists.
pub fn link_base(cfg: &Config) -> String {
    if cfg.public_url_set {
        return cfg.public_url.clone();
    }
    let base = crate::tunnel::address().or_else(|| cfg.network_url()).unwrap_or_else(|| cfg.public_url.clone());
    base.trim_end_matches('/').to_string()
}

/// The address of the device making a request: its own, or the one a trusted proxy reports.
pub fn client_ip(cfg: &Config, headers: &HeaderMap, peer: IpAddr) -> IpAddr {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<IpAddr>().ok());
    match (header("x-real-ip"), header("cf-connecting-ip")) {
        (Some(real), _) if cfg.trust_proxy => real,
        // Guests coming through the Cloudflare tunnel (tunnel.rs) arrive from this computer;
        // Cloudflare names the guest's own address, so each guest gets their own rate limit.
        // Only while the tunnel is up: behind a local proxy anyone could send this header.
        (_, Some(guest)) if peer.to_canonical().is_loopback() && crate::tunnel::address().is_some() => guest,
        _ => peer,
    }
    .to_canonical()
}

/// Whether an address is on this computer or the restaurant's own network (private ranges),
/// rather than somewhere on the internet.
pub fn on_local_network(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        // Loopback, unique local (fc00::/7) and link-local (fe80::/10) addresses.
        IpAddr::V6(ip) => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80,
    }
}

/// Signed-in devices seen recently, per restaurant, so managers can check that a new tablet
/// reaches TableMan. Kept in memory only; requests from this computer itself are not listed.
#[derive(Default)]
pub struct Devices(Mutex<HashMap<(i64, IpAddr), Seen>>);

#[derive(Clone)]
pub struct Seen {
    pub at: i64,
    pub agent: String,
    pub staff_id: Option<i64>,
}

pub const DEVICE_WINDOW_MS: i64 = 15 * 60 * 1000;

impl Devices {
    pub fn record(&self, restaurant: i64, ip: IpAddr, staff_id: Option<i64>, agent: &str) {
        if ip.is_loopback() {
            return;
        }
        let now = now_ms();
        let mut seen = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if seen.len() > 5_000 {
            seen.retain(|_, s| now - s.at < DEVICE_WINDOW_MS);
        }
        seen.insert((restaurant, ip), Seen { at: now, agent: agent.chars().take(300).collect(), staff_id });
    }

    /// Every restaurant's devices seen in the last 15 minutes, for the control panel.
    #[allow(dead_code)]
    pub fn all(&self) -> Vec<(i64, IpAddr, Seen)> {
        let now = now_ms();
        let seen = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut list: Vec<(i64, IpAddr, Seen)> =
            seen.iter().filter(|(_, s)| now - s.at < DEVICE_WINDOW_MS).map(|((r, ip), s)| (*r, *ip, s.clone())).collect();
        list.sort_by_key(|(_, _, s)| -s.at);
        list
    }

    /// The restaurant's devices seen in the last 15 minutes, most recent first.
    pub fn recent(&self, restaurant: i64) -> Vec<(IpAddr, Seen)> {
        let now = now_ms();
        let seen = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut list: Vec<(IpAddr, Seen)> =
            seen.iter().filter(|((r, _), s)| *r == restaurant && now - s.at < DEVICE_WINDOW_MS).map(|((_, ip), s)| (*ip, s.clone())).collect();
        list.sort_by_key(|(_, s)| -s.at);
        list
    }
}

/// Limits anonymous write requests (sign-in, registration, password reset and guest submissions)
/// per client address. Guests in one restaurant often share an address, so they get more room.
pub async fn rate_limit(State(st): State<St>, ConnectInfo(peer): ConnectInfo<SocketAddr>, request: Request, next: Next) -> Response {
    let method = request.method();
    if method != Method::GET && method != Method::HEAD && method != Method::OPTIONS {
        let path = request.uri().path();
        let public = path.starts_with("/api/public/");
        let limited = public || path == "/api/login" || path == "/api/register" || path == "/api/password" || path.starts_with("/api/password/");
        if limited {
            let group = if public { "public" } else { path.trim_start_matches("/api/") };
            let address = client_ip(&st.cfg, request.headers(), peer.ip());
            let limit = st.cfg.rate_limit.max(1);
            if let Err(error) = st.limiter.check(&format!("{group}:{address}"), if public { limit * 4 } else { limit }) {
                return error.into_response();
            }
        }
    }
    next.run(request).await
}

// ---------------------------------------------------------------------------------------------
// Uploads and photos

pub struct Photo {
    pub bytes: Vec<u8>,
    pub content_type: String,
    /// Changes when the photo changes, so photo URLs can be cached for a long time.
    pub hash: String,
}

/// Accepts only real JPEG or PNG images under 5 MB and 25 megapixels.
pub async fn read_photo(bytes: Vec<u8>) -> Result<Photo, ApiError> {
    tokio::task::spawn_blocking(move || check_photo(bytes)).await.map_err(internal)?
}

fn check_photo(bytes: Vec<u8>) -> Result<Photo, ApiError> {
    if bytes.is_empty() || bytes.len() > 5_000_000 {
        return Err(bad("Choose a JPEG or PNG image under 5 MB"));
    }
    let not_valid = || bad("Choose a valid JPEG or PNG image");
    let format = image::guess_format(&bytes).map_err(|_| not_valid())?;
    let content_type = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        _ => return Err(bad("Choose a JPEG or PNG image")),
    };
    let (width, height) = ImageReader::with_format(Cursor::new(&bytes), format).into_dimensions().map_err(|_| not_valid())?;
    if width < 1 || height < 1 || u64::from(width) * u64::from(height) > 25_000_000 {
        return Err(bad("Image dimensions are too large"));
    }
    image::load_from_memory_with_format(&bytes, format).map_err(|_| not_valid())?;
    let hash = sha256_hex(&bytes)[..16].to_string();
    Ok(Photo { bytes, content_type: content_type.to_string(), hash })
}

pub fn is_multipart(request: &Request) -> bool {
    request
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().starts_with("multipart/form-data"))
}

/// Reads every part of a multipart/form-data request, by field name.
pub async fn multipart_parts(request: Request, st: &St) -> Result<HashMap<String, Vec<u8>>, ApiError> {
    if !is_multipart(&request) {
        return Err(unsupported());
    }
    let mut multipart = Multipart::from_request(request, st).await.map_err(|_| invalid())?;
    let mut parts = HashMap::new();
    while let Some(field) = multipart.next_field().await.map_err(upload_error)? {
        let name = field.name().unwrap_or_default().to_string();
        let bytes = field.bytes().await.map_err(upload_error)?;
        parts.insert(name, bytes.to_vec());
    }
    Ok(parts)
}

fn upload_error(error: MultipartError) -> ApiError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "Image must be under 5 MB")
    } else {
        invalid()
    }
}

/// Reads the required "photo" part of an upload and checks it.
pub async fn uploaded_photo(request: Request, st: &St) -> Result<Photo, ApiError> {
    let mut parts = multipart_parts(request, st).await?;
    read_photo(parts.remove("photo").ok_or_else(invalid)?).await
}

// ---------------------------------------------------------------------------------------------
// Email

/// Sends plain-text email in the background. The account comes from the MAIL_ settings, or
/// else from the one saved in the dashboard (install.rs). Without either, the message is written
/// to the log instead, which keeps a local installation working without a mail server.
pub struct Mailer {
    sender: std::sync::RwLock<Option<Sender>>,
    from_environment: bool,
}

#[derive(Clone)]
struct Sender {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: String,
}

/// An SMTP connection: "starttls" upgrades a plain connection (usually port 587), "tls" is
/// encrypted from the start (port 465), "none" is for a mail server on the local network.
fn transport(host: &str, port: u16, security: &str, username: &str, password: &str) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
    let builder = match security {
        "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(host).map_err(|e| e.to_string())?,
        "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host),
        _ => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host).map_err(|e| e.to_string())?,
    };
    let mut builder = builder.port(port).timeout(Some(std::time::Duration::from_secs(20)));
    if !username.is_empty() {
        builder = builder.credentials(Credentials::new(username.to_string(), password.to_string()));
    }
    Ok(builder.build())
}

fn sender(mail: &crate::install::Mail) -> Option<Sender> {
    match transport(&mail.host, mail.port, &mail.security, &mail.username, &mail.password) {
        Ok(transport) => Some(Sender { transport, from: mail.from() }),
        Err(error) => {
            tracing::warn!("Email is turned off because the mail server {} could not be used: {error}", mail.host);
            None
        }
    }
}

impl Mailer {
    pub fn new(cfg: &Config, saved: Option<&crate::install::Mail>) -> Self {
        if cfg.mail_host.is_empty() {
            let mailer = Self { sender: std::sync::RwLock::new(None), from_environment: false };
            mailer.use_settings(saved);
            return mailer;
        }
        let security = if cfg.mail_starttls { "starttls" } else { "none" };
        let username = if cfg.mail_auth { cfg.mail_username.as_str() } else { "" };
        let sender = match transport(&cfg.mail_host, cfg.mail_port, security, username, &cfg.mail_password) {
            Ok(transport) => Some(Sender { transport, from: cfg.mail_from.clone() }),
            Err(error) => {
                tracing::warn!("Email is turned off because MAIL_HOST could not be used: {error}");
                None
            }
        };
        Self { sender: std::sync::RwLock::new(sender), from_environment: true }
    }

    /// Uses the email account saved in the dashboard, or none. The MAIL_ settings, when given,
    /// stay in use instead.
    pub fn use_settings(&self, mail: Option<&crate::install::Mail>) {
        if self.from_environment {
            return;
        }
        *self.sender.write().unwrap_or_else(|e| e.into_inner()) = mail.filter(|m| !m.host.is_empty()).and_then(sender);
    }

    /// Whether the account comes from the MAIL_ settings.
    pub fn from_environment(&self) -> bool {
        self.from_environment
    }

    fn current(&self) -> Option<Sender> {
        self.sender.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether emails are really sent, rather than written to the log.
    pub fn enabled(&self) -> bool {
        self.current().is_some()
    }

    fn message(from: &str, to: &str, subject: &str, text: String) -> Result<Message, String> {
        Message::builder()
            .from(from.parse().map_err(|e| format!("the sender address is not valid ({e})"))?)
            .to(to.parse().map_err(|e| format!("the address {to} is not valid ({e})"))?)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(text)
            .map_err(|e| e.to_string())
    }

    pub fn send(&self, to: &str, subject: &str, text: String) {
        let to = to.trim();
        if to.is_empty() {
            return;
        }
        let Some(sender) = self.current() else {
            tracing::info!("Email not sent because no email account is set up.\nTo: {to}\nSubject: {subject}\n{text}");
            return;
        };
        let to = to.to_string();
        match Self::message(&sender.from, &to, subject, text) {
            Ok(message) => {
                tokio::spawn(async move {
                    if let Err(error) = sender.transport.send(message).await {
                        tracing::warn!("Could not send email to {to}: {error}");
                    }
                });
            }
            Err(error) => tracing::warn!("Could not send email to {to}: {error}"),
        }
    }

    /// Sends now and reports what went wrong, for the test email.
    pub async fn send_now(&self, to: &str, subject: &str, text: String) -> Result<(), String> {
        let sender = self.current().ok_or("no email account is set up")?;
        let message = Self::message(&sender.from, to, subject, text)?;
        sender.transport.send(message).await.map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_keeps_the_sign() {
        assert_eq!(money(1250), "12.50");
        assert_eq!(money(5), "0.05");
        assert_eq!(money(-50), "-0.50");
        assert_eq!(money(-1205), "-12.05");
    }

    #[test]
    fn limits_per_key_and_resets_each_minute() {
        let limiter = RateLimiter::default();
        let now = 1_893_456_000_000; // 2030-01-01T00:00:00Z
        assert!(limiter.try_acquire_at("a", 2, now));
        assert!(limiter.try_acquire_at("a", 2, now));
        assert!(!limiter.try_acquire_at("a", 2, now));
        assert!(limiter.try_acquire_at("b", 2, now));
        assert!(limiter.try_acquire_at("a", 2, now + 60_000));
    }

    #[test]
    fn email_rules() {
        assert!(looks_like_email("ann@example.com"));
        assert!(!looks_like_email("ann@example"));
        assert!(!looks_like_email("ann example@x.com"));
        assert!(!looks_like_email("a@b@c.com"));
        assert_eq!(valid_email(" Ann@Example.COM ").unwrap(), "ann@example.com");
    }

    #[test]
    fn local_network_addresses() {
        let local = |text: &str| on_local_network(text.parse().unwrap());
        for ip in ["127.0.0.1", "192.168.1.5", "10.0.0.1", "172.16.4.2", "169.254.1.1", "::1", "fd00::1", "fe80::1", "::ffff:192.168.1.5"] {
            assert!(local(ip), "{ip} is local");
        }
        for ip in ["8.8.8.8", "172.32.0.1", "2001:4860::8888", "::ffff:8.8.8.8"] {
            assert!(!local(ip), "{ip} is not local");
        }
    }
}
