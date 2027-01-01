//! The signed-in restaurant: profile, settings, guest page design and account deletion.

use std::{
    collections::HashMap,
    net::SocketAddr,
};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::HeaderMap,
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sqlx::any::AnyRow;

use crate::{
    auth::{verify_password, AuthUser, Role},
    countries::{is_country, sorted},
    db::*,
    error::*,
    util::*,
    St,
};

pub const PROFILE_COLUMNS: &str = "id,email,name,slug,tables_count,currency,delivery_enabled,google_review_url,country_code,\
    accept_cash,accept_card,hero_color,hero_message,hero_style,timezone,hero_image_hash,reservation_duration_minutes,ordering_enabled,reservations_enabled,address,phone,cuisine,google_verification,waitlist_enabled,menu_languages,tax_rate,tax_label,tips_enabled,guest_layout,tax_added,brand_color,brand_mode,logo_hash,shop_kind";

const STYLES: [&str; 20] = [
    "garden", "terracotta", "midnight", "bistro", "citrus", "berry", "coastal", "olive", "saffron", "plum", "slate", "rose", "mint", "sky", "peach", "lavender",
    "charcoal", "espresso", "night", "forest",
];
/// Pages from the restaurant's own colour: light, dark, or following the guest's phone.
const MODES: [&str; 3] = ["light", "dark", "auto"];
/// Guest page layouts, each with any colour style: cards, a printed menu card, a photo grid, bold street food and minimal.
const LAYOUTS: [&str; 5] = ["classic", "menu", "gallery", "bold", "minimal"];
/// What kind of place the restaurant is: a café ordering at the counter, a restaurant with tables,
/// takeaway and delivery, or a bar. The dashboard suggests add-ons and orders its start page by it.
const SHOP_KINDS: [&str; 4] = ["cafe", "restaurant", "takeaway", "bar"];

/// Restaurant details shared by the dashboard and the guest page. The title photo URL carries a
/// hash, so it changes when the photo changes.
pub fn profile(row: &AnyRow) -> Result<Map<String, Value>, ApiError> {
    let slug = row.text("slug")?;
    let hero = row.text_opt("hero_image_hash")?.map(|hash| format!("/api/public/{slug}/hero?v={hash}"));
    let logo = row.text_opt("logo_hash")?.map(|hash| format!("/api/public/{slug}/logo?v={hash}"));
    let mut object = Map::new();
    for column in ["name", "currency", "google_review_url", "country_code", "hero_color", "hero_message", "hero_style", "guest_layout", "timezone", "address", "phone", "cuisine", "google_verification", "brand_color", "brand_mode"] {
        object.insert(column.into(), json!(row.text_opt(column)?));
    }
    object.insert("tables_count".into(), json!(row.int("tables_count")?));
    for column in ["delivery_enabled", "accept_cash", "accept_card", "ordering_enabled", "reservations_enabled", "waitlist_enabled", "tips_enabled", "tax_added"] {
        object.insert(column.into(), json!(row.flag(column)?));
    }
    object.insert("hero_image_url".into(), json!(hero));
    object.insert("logo_url".into(), json!(logo));
    object.insert("reservation_duration".into(), json!(row.int("reservation_duration_minutes")?));
    object.insert("menu_languages".into(), crate::menu::languages_json(row.text_opt("menu_languages")?));
    // Tax included in menu prices, in hundredths of a percent.
    object.insert("tax_rate".into(), json!(row.int("tax_rate")?));
    object.insert("tax_label".into(), json!(row.text_opt("tax_label")?));
    Ok(object)
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/me", get(me).put(save_settings).delete(delete_account))
        .route("/design", put(design))
        .route("/design/image", put(upload_hero).delete(delete_hero))
        .route("/design/logo", put(upload_logo).delete(delete_logo))
        .route("/countries", get(countries))
        .route("/network", get(network))
}

async fn me(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(&format!("SELECT {PROFILE_COLUMNS} FROM owners WHERE id=$1"))
        .bind(user.restaurant_id)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    let mut object = profile(&row)?;
    object.insert("id".into(), json!(row.int("id")?));
    object.insert("slug".into(), json!(row.text("slug")?));
    object.insert("role".into(), json!(user.role.id()));
    object.insert("email_enabled".into(), json!(st.mailer.enabled()));
    // The person who set TableMan up: they set its email account and backup folder.
    object.insert("installation_owner".into(), json!(crate::install::is_installer(&st, &mut c, user).await?));
    object.insert("addons".into(), json!(crate::addons::enabled(&mut c, user.restaurant_id).await?));
    // Only for the dashboard: guests have no use for it. Empty for restaurants set up before it was asked.
    object.insert("shop_kind".into(), json!(row.text_opt("shop_kind")?));
    match user.staff_id {
        Some(staff_id) => {
            let staff = sqlx::query("SELECT name,email FROM staff WHERE id=$1").bind(staff_id).fetch_optional(&mut *c).await?.ok_or_else(|| not_found("Not found"))?;
            object.insert("user_name".into(), json!(staff.text("name")?));
            object.insert("user_email".into(), json!(staff.text("email")?));
        }
        None => {
            let email = row.text("email")?;
            object.insert("user_name".into(), json!(row.text("name")?));
            object.insert("user_email".into(), json!(email));
            object.insert("email".into(), json!(email));
        }
    }
    Ok(Json(Value::Object(object)))
}

#[derive(Deserialize)]
struct Settings {
    name: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    tables_count: Option<i64>,
    currency: Option<String>,
    #[serde(default, deserialize_with = "de::flag")]
    delivery_enabled: Option<bool>,
    google_review_url: Option<String>,
    country_code: Option<String>,
    #[serde(default, deserialize_with = "de::flag")]
    accept_cash: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    accept_card: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    ordering_enabled: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    reservations_enabled: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    waitlist_enabled: Option<bool>,
    /// Tax included in prices, in hundredths of a percent (1900 is 19 %).
    #[serde(default, deserialize_with = "de::int")]
    tax_rate: Option<i64>,
    tax_label: Option<String>,
    #[serde(default, deserialize_with = "de::flag")]
    tips_enabled: Option<bool>,
    /// Tax added on top of menu prices rather than included in them.
    #[serde(default, deserialize_with = "de::flag")]
    tax_added: Option<bool>,
    address: Option<String>,
    phone: Option<String>,
    cuisine: Option<String>,
    google_verification: Option<String>,
    /// One of SHOP_KINDS, or empty for not said. Left out: unchanged.
    shop_kind: Option<String>,
}

/// The code of Google Search Console's HTML tag. The whole tag may be pasted; its content is kept.
fn verification_code(value: &Option<String>) -> Result<Option<Option<String>>, ApiError> {
    let Some(text) = value else { return Ok(None) };
    let text = text.trim();
    let code = match text.find("content=") {
        Some(start) => {
            let quote = |c: char| c == '"' || c == '\'';
            text[start + 8..].trim_start_matches(quote).split(quote).next().unwrap_or("")
        }
        None => text,
    };
    if code.len() > 100 || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(bad("Paste the HTML tag from Google Search Console, or the code in its content=\"…\"."));
    }
    Ok(Some((!code.is_empty()).then(|| code.to_string())))
}

async fn save_settings(State(st): State<St>, user: AuthUser, Body(s): Body<Settings>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let name = required(&s.name, 120)?;
    let tables = s.tables_count.unwrap_or(0);
    if !(1..=500).contains(&tables) {
        return Err(invalid());
    }
    optional(&s.google_review_url, 2048)?;
    optional(&s.address, 300)?;
    optional(&s.phone, 40)?;
    optional(&s.cuisine, 80)?;
    optional(&s.tax_label, 20)?;
    if s.tax_rate.is_some_and(|rate| !(0..=5000).contains(&rate)) {
        return Err(bad("Enter a tax rate from 0 to 50 %."));
    }
    let verification = verification_code(&s.google_verification)?;
    if s.shop_kind.as_deref().is_some_and(|kind| !kind.is_empty() && !SHOP_KINDS.contains(&kind)) {
        return Err(bad("Choose what kind of place it is."));
    }
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    if let Some(code) = s.country_code.as_deref() {
        if !code.is_empty() && !is_country(code) {
            return Err(bad("Select a valid country"));
        }
    }
    if let Some(currency) = s.currency.as_deref() {
        if !CURRENCIES.contains(&currency) {
            return Err(bad("Unsupported currency"));
        }
    }
    let review = review_url(s.google_review_url.as_deref())?;

    let mut sql = Sql::new("UPDATE owners SET name=");
    sql.arg(name.trim()).push(", tables_count=").arg(tables);
    if let Some(currency) = &s.currency {
        sql.push(", currency=").arg(currency);
    }
    if let Some(value) = s.delivery_enabled {
        sql.push(", delivery_enabled=").arg(value);
    }
    match review {
        Some(url) if url.is_empty() => {
            sql.push(", google_review_url=NULL");
        }
        Some(url) => {
            sql.push(", google_review_url=").arg(url);
        }
        None => {}
    }
    match s.country_code.as_deref() {
        Some("") => {
            sql.push(", country_code=NULL");
        }
        Some(code) => {
            sql.push(", country_code=").arg(code);
        }
        None => {}
    }
    if let Some(value) = s.accept_cash {
        sql.push(", accept_cash=").arg(value);
    }
    if let Some(value) = s.accept_card {
        sql.push(", accept_card=").arg(value);
    }
    if let Some(value) = s.ordering_enabled {
        sql.push(", ordering_enabled=").arg(value);
    }
    if let Some(value) = s.reservations_enabled {
        sql.push(", reservations_enabled=").arg(value);
    }
    if let Some(value) = s.waitlist_enabled {
        sql.push(", waitlist_enabled=").arg(value);
    }
    if let Some(value) = s.tips_enabled {
        sql.push(", tips_enabled=").arg(value);
    }
    if let Some(value) = s.tax_added {
        sql.push(", tax_added=").arg(value);
    }
    if let Some(rate) = s.tax_rate {
        sql.push(", tax_rate=").arg(rate);
    }
    if s.tax_label.is_some() {
        sql.push(", tax_label=").arg(trim_to_none(&s.tax_label));
    }
    // Details for Google: an empty field clears it.
    for (column, value) in [("address", &s.address), ("phone", &s.phone), ("cuisine", &s.cuisine)] {
        if value.is_some() {
            sql.push(&format!(", {column}=")).arg(trim_to_none(value));
        }
    }
    if let Some(code) = verification {
        sql.push(", google_verification=").arg(code);
    }
    if let Some(kind) = s.shop_kind.as_deref() {
        sql.push(", shop_kind=").arg((!kind.is_empty()).then(|| kind.to_string()));
    }
    sql.push(" WHERE id=").arg(owner);
    sql.query().execute(&mut *tx).await?;

    tx.commit().await?;
    ok()
}

/// Accepts only HTTPS links on Google review hosts. Returns Some("") to clear the link, or None to
/// keep the current one.
pub fn review_url(value: Option<&str>) -> Result<Option<String>, ApiError> {
    let Some(value) = value else { return Ok(None) };
    if value.trim().is_empty() {
        return Ok(Some(String::new()));
    }
    let error = || bad("Enter a valid HTTPS Google review link");
    let url = url::Url::parse(value.trim()).map_err(|_| error())?;
    let host = url.host_str().unwrap_or_default().to_lowercase();
    let google = host == "google.com" || host.ends_with(".google.com") || host == "g.page" || host == "maps.app.goo.gl";
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port().is_some() || !google {
        return Err(error());
    }
    Ok(Some(url.to_string()))
}

#[derive(Deserialize)]
struct PasswordBody {
    password: Option<String>,
}

async fn delete_account(State(st): State<St>, user: AuthUser, Body(body): Body<PasswordBody>) -> ApiResult {
    let password = required(&body.password, 200)?;
    let owner = user.require(Role::Owner)?;
    let _guard = st.lock.lock().await;
    let stored: Option<String> = {
        let mut c = st.db.acquire().await?;
        let stored = sqlx::query_scalar("SELECT password FROM owners WHERE id=$1").bind(owner).fetch_optional(&mut *c).await?;
        stored
    };
    if !verify_password(password, stored).await {
        return Err(unauthorized("Incorrect password"));
    }
    let mut tx = st.db.begin().await?;
    sqlx::query(
        "DELETE FROM password_resets WHERE (account_type='owner' AND account_id=$1) \
         OR (account_type='staff' AND account_id IN (SELECT id FROM staff WHERE owner_id=$2))",
    )
    .bind(owner)
    .bind(owner)
    .execute(&mut *tx)
    .await?;
    // Every table with the restaurant's rows, named here rather than left to ON DELETE CASCADE:
    // SQLite only cascades on connections where foreign keys were switched on. Add new tables here.
    for table in [
        "payments", "payment_accounts", "staff", "menu", "orders", "service_requests", "restaurant_tables", "restaurant_provider_preferences",
        "reservations", "opening_hours", "waitlist", "day_closes", "addons",
    ] {
        sqlx::query(&format!("DELETE FROM {table} WHERE owner_id=$1")).bind(owner).execute(&mut *tx).await?;
    }
    sqlx::query("DELETE FROM owners WHERE id=$1").bind(owner).execute(&mut *tx).await?;
    tx.commit().await?;
    ok()
}

#[derive(Deserialize)]
struct Design {
    hero_color: Option<String>,
    hero_message: Option<String>,
    hero_style: Option<String>,
    guest_layout: Option<String>,
    /// The restaurant's own main colour; empty for the colour style's. Left out: unchanged.
    brand_color: Option<String>,
    brand_mode: Option<String>,
}

fn is_hex_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit())
}

async fn design(State(st): State<St>, user: AuthUser, Body(d): Body<Design>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let color = required(&d.hero_color, 7)?;
    let message = required(&d.hero_message, 200)?;
    if !is_hex_color(&color)
        || d.brand_color.as_deref().is_some_and(|brand| !brand.is_empty() && !is_hex_color(brand))
        || d.brand_mode.as_deref().is_some_and(|mode| !MODES.contains(&mode))
        || d.hero_style.as_deref().is_some_and(|style| !STYLES.contains(&style))
        || d.guest_layout.as_deref().is_some_and(|layout| !LAYOUTS.contains(&layout))
    {
        return Err(invalid());
    }
    let mut sql = Sql::new("UPDATE owners SET hero_color=");
    sql.arg(color).push(", hero_message=").arg(message.trim());
    if let Some(style) = &d.hero_style {
        sql.push(", hero_style=").arg(style);
    }
    if let Some(layout) = &d.guest_layout {
        sql.push(", guest_layout=").arg(layout.as_str());
    }
    if let Some(brand) = &d.brand_color {
        sql.push(", brand_color=").arg((!brand.is_empty()).then(|| brand.to_ascii_lowercase()));
    }
    if let Some(mode) = &d.brand_mode {
        sql.push(", brand_mode=").arg(mode.as_str());
    }
    sql.push(" WHERE id=").arg(owner);
    let mut c = st.db.acquire().await?;
    sql.query().execute(&mut *c).await?;
    ok()
}

async fn upload_hero(State(st): State<St>, user: AuthUser, request: Request) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let photo = uploaded_photo(request, &st).await?;
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE owners SET hero_image=$1, hero_image_type=$2, hero_image_hash=$3 WHERE id=$4")
        .bind(photo.bytes)
        .bind(photo.content_type)
        .bind(photo.hash)
        .bind(owner)
        .execute(&mut *c)
        .await?;
    ok()
}

async fn delete_hero(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE owners SET hero_image=NULL, hero_image_type=NULL, hero_image_hash=NULL WHERE id=$1").bind(owner).execute(&mut *c).await?;
    ok()
}

/// The logo: on the guest pages, receipts, checkout screen and printed codes, and the home
/// screen icons (web.rs, logo_icon).
async fn upload_logo(State(st): State<St>, user: AuthUser, request: Request) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let photo = uploaded_photo(request, &st).await?;
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE owners SET logo=$1, logo_type=$2, logo_hash=$3 WHERE id=$4")
        .bind(photo.bytes)
        .bind(photo.content_type)
        .bind(photo.hash)
        .bind(owner)
        .execute(&mut *c)
        .await?;
    ok()
}

async fn delete_logo(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE owners SET logo=NULL, logo_type=NULL, logo_hash=NULL WHERE id=$1").bind(owner).execute(&mut *c).await?;
    ok()
}

/// The address that staff devices and guests' phones use to reach this server.
/// Addresses for other devices, and which signed-in devices reached TableMan recently.
async fn network(State(st): State<St>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, user: AuthUser) -> ApiResult {
    let mut devices = Vec::new();
    if user.require(Role::Manager).is_ok() {
        let mut c = st.db.acquire().await?;
        let names: HashMap<i64, String> = sqlx::query("SELECT id,name FROM staff WHERE owner_id=$1")
            .bind(user.restaurant_id)
            .fetch_all(&mut *c)
            .await?
            .iter()
            .map(|row| -> Result<(i64, String), ApiError> { Ok((row.int("id")?, row.text("name")?)) })
            .collect::<Result<_, ApiError>>()?;
        let me = client_ip(&st.cfg, &headers, peer.ip());
        for (ip, seen) in st.devices.recent(user.restaurant_id) {
            let person = match seen.staff_id {
                Some(id) => names.get(&id).cloned().unwrap_or_default(),
                None => "Owner".to_string(),
            };
            devices.push(json!({"address": ip.to_string(), "agent": seen.agent, "user": person, "seen_at": iso(seen.at), "this_device": ip == me}));
        }
    }
    Ok(Json(json!({
        "address": st.cfg.network_url(),
        "local_address": st.local_url,
        // The public address while the Cloudflare tunnel is on (switched in the TableMan window).
        "online_address": crate::tunnel::address(),
        "loopback_only": st.cfg.host.is_loopback(),
        "devices": devices,
    })))
}

async fn countries() -> Json<Value> {
    Json(json!(sorted().into_iter().map(|(code, name)| json!({"code": code, "name": name})).collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::review_url;

    #[test]
    fn accepts_only_https_google_review_links() {
        assert_eq!(review_url(None).unwrap(), None);
        assert_eq!(review_url(Some("  ")).unwrap(), Some(String::new()));
        assert_eq!(review_url(Some("https://g.page/r/abc/review")).unwrap(), Some("https://g.page/r/abc/review".into()));
        assert_eq!(review_url(Some("https://www.google.com/maps")).unwrap(), Some("https://www.google.com/maps".into()));
        for bad in ["http://g.page/x", "https://evil.example/google.com", "https://google.com.evil.example/", "https://user@google.com/"] {
            assert!(review_url(Some(bad)).is_err(), "{bad}");
        }
    }
}
