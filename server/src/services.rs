//! Other services a restaurant connects as add-ons: booking sites (TheFork, OpenTable, Collins)
//! and delivery apps (through Mergeport, and iFood). Each service is an entry in addons.rs's catalog with a
//! `Service` saying what it does, which keys it needs and where to apply for them; this file
//! connects them, fetches from them and tells them about changes made in TableMan.
//!
//! Booking sites are fetched every two minutes, so TableMan needs no public address for them. A
//! booking arrives once (by the site's own id) and later changes follow it; a table that staff
//! already seated is not reset by the site. Each site charges and approves on its own terms: none
//! of them lets other software connect without an agreement.
//!
//! THEFORK_API_BASE, THEFORK_AUTH_URL, OPENTABLE_API_BASE, OPENTABLE_OAUTH_BASE, COLLINS_API_BASE,
//! MERGEPORT_API_BASE and IFOOD_API_BASE point the calls elsewhere, for the checks' stand-in server (docs/scripts/fake_services.py).

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use axum::{
    extract::{Path, State},
    routing::{post, put},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use serde_json::{json, Map, Value};

use crate::{
    addons::{self, Kind},
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

/// A key or setting the restaurant enters to connect a service.
#[derive(Clone, Copy)]
pub struct Field {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    /// Kept apart and never shown again or put in backups.
    pub secret: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Does {
    Bookings,
    Orders,
    /// Couriers for the restaurant's own deliveries (couriers.rs).
    Couriers,
}

impl Does {
    fn id(self) -> &'static str {
        match self {
            Does::Bookings => "bookings",
            Does::Orders => "orders",
            Does::Couriers => "couriers",
        }
    }
}

pub struct Service {
    pub does: Does,
    pub fields: &'static [Field],
    /// How to get access: who to ask and what for.
    pub apply: &'static str,
    pub apply_url: &'static str,
    /// Where the restaurant signs in to give TableMan a one-time code, with `{client_id}` for the
    /// client ID typed in the form; empty when the keys alone are enough.
    pub authorize: &'static str,
}

const OAUTH_KEYS: [Field; 2] = [
    Field { id: "client_id", label: "Client ID", hint: "", secret: false },
    Field { id: "client_secret", label: "Client secret", hint: "", secret: true },
];

pub const THEFORK: Service = Service {
    does: Does::Bookings,
    fields: &[
        Field { id: "restaurant_uuid", label: "Restaurant ID", hint: "Your restaurant's ID at TheFork (a long code with dashes), given with the keys.", secret: false },
        OAUTH_KEYS[0],
        OAUTH_KEYS[1],
    ],
    apply: "TheFork connects other software only after an agreement. Email TheFork's integrations team: ask for access to the B2B API for your restaurant, with the reservations permission. They send a client ID and a client secret.",
    apply_url: "mailto:integrations@thefork.com?subject=B2B%20API%20access%20for%20my%20restaurant",
    authorize: "",
};

pub const OPENTABLE: Service = Service {
    does: Does::Bookings,
    fields: &[
        Field { id: "rid", label: "Restaurant ID (RID)", hint: "The number OpenTable uses for your restaurant.", secret: false },
        OAUTH_KEYS[0],
        OAUTH_KEYS[1],
    ],
    apply: "OpenTable connects partners only: the partner applies to OpenTable, and then the restaurant asks OpenTable to connect it to that partner's Sync API access. The partner's client ID and secret go here.",
    apply_url: "https://www.opentable.com/restaurant-solutions/api-partners/become-a-partner/",
    authorize: "",
};

pub const COLLINS: Service = Service {
    does: Does::Bookings,
    fields: &[
        Field { id: "venue_id", label: "Venue ID", hint: "Your venue's ID at Collins.", secret: false },
        Field { id: "user_id", label: "User ID", hint: "", secret: false },
        Field { id: "api_key", label: "API key", hint: "", secret: true },
    ],
    apply: "Ask your Collins account manager for API access for your venue. They send a user ID and an API key. Collins marks its booking list for other software as old, so it may stop working.",
    apply_url: "https://developers.designmynight.com/epos-crm-integrations/epos-integration",
    authorize: "",
};

pub const MERGEPORT: Service = Service {
    does: Does::Orders,
    fields: &[Field { id: "api_key", label: "API key", hint: "Mergeport's key for your site.", secret: true }],
    apply: "Mergeport passes on orders from Wolt, Uber Eats, Lieferando and Just Eat, foodora, Deliveroo and more. Ask Mergeport for a site and its API key, then connect your delivery apps to that site in Mergeport. Mergeport charges a monthly fee.",
    apply_url: "mailto:hello@mergeport.com?subject=Ordering%20API%20site%20for%20my%20restaurant",
    authorize: "",
};

pub const IFOOD: Service = Service {
    does: Does::Orders,
    fields: &[
        Field { id: "merchant_id", label: "Merchant ID", hint: "Your store's ID at iFood.", secret: false },
        OAUTH_KEYS[0],
        OAUTH_KEYS[1],
    ],
    apply: "Create an app on iFood's developer portal (it gives a client ID and secret and a test store), then pass iFood's certification for orders before using it with your real store.",
    apply_url: "https://developer.ifood.com.br/",
    authorize: "",
};

pub const HUBRISE: Service = Service {
    does: Does::Orders,
    fields: &[
        Field { id: "client_id", label: "Client ID", hint: "From the OAuth client you create in HubRise: Settings → Developer.", secret: false },
        Field { id: "client_secret", label: "Client secret", hint: "", secret: true },
        Field { id: "code", label: "Code from HubRise", hint: "Type the client ID, press “Get the code from HubRise”, allow access to your location and copy the code it shows.", secret: true },
    ],
    apply: "HubRise passes on orders from Uber Eats, Deliveroo, Just Eat and Lieferando, Glovo, Wolt and many ordering websites, and tells them when you accept, cook or finish an order. Open a HubRise account, connect your delivery apps to your location there, then create an OAuth client under Settings → Developer. HubRise charges per location and month.",
    apply_url: "https://www.hubrise.com/apps",
    authorize: "https://manager.hubrise.com/oauth2/v1/authorize?redirect_uri=urn:ietf:wg:oauth:2.0:oob&client_id={client_id}&scope=location[orders.write]",
};

/// The service of an add-on, if it is one.
pub fn of(addon: &str) -> Option<&'static Service> {
    match addons::find(addon)?.kind {
        Kind::Service(service) => Some(service),
        _ => None,
    }
}

pub(crate) fn base(variable: &str, default: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| default.into()).trim_end_matches('/').to_string()
}

pub(crate) fn text<'a>(object: &'a Map<String, Value>, key: &str) -> &'a str {
    object.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Sends a request and reads its JSON answer; the error says what the service said.
pub(crate) async fn call(name: &str, request: reqwest::RequestBuilder) -> Result<Value, String> {
    let response = request.send().await.map_err(|e| format!("Cannot reach {name}. Check this computer's internet connection. ({e})"))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let said = ["message", "error_description", "detail", "error"].iter().find_map(|k| body[*k].as_str()).unwrap_or("the request was refused");
        return Err(format!("{name}: {said} ({})", status.as_u16()));
    }
    Ok(body)
}

/// Access tokens, kept until shortly before they expire: service and client id -> token, expiry.
fn tokens() -> &'static Mutex<HashMap<String, (String, i64)>> {
    static TOKENS: OnceLock<Mutex<HashMap<String, (String, i64)>>> = OnceLock::new();
    TOKENS.get_or_init(Default::default)
}

pub(crate) fn cached(key: &str) -> Option<String> {
    let tokens = tokens().lock().unwrap_or_else(|e| e.into_inner());
    tokens.get(key).filter(|(_, until)| *until > now_ms()).map(|(token, _)| token.clone())
}

pub(crate) fn remember(key: &str, token: &str, seconds: i64) {
    let until = now_ms() + (seconds - 120).max(60) * 1000;
    tokens().lock().unwrap_or_else(|e| e.into_inner()).insert(key.to_string(), (token.to_string(), until));
}

/// A booking as a booking site has it, in TableMan's terms.
#[derive(Debug, PartialEq)]
pub struct Booking {
    pub id: String,
    pub name: String,
    pub contact: String,
    pub party: i64,
    pub starts_at: i64,
    pub status: &'static str,
    pub note: Option<String>,
}

fn full_name(first: &str, last: &str, fallback: &str) -> String {
    let name = format!("{} {}", first.trim(), last.trim()).trim().to_string();
    if name.is_empty() { fallback.to_string() } else { name }
}

/// A time as the services write it: with a zone, or in UTC without one.
fn parse_utc(value: &str) -> Option<i64> {
    if let Ok(time) = DateTime::parse_from_rfc3339(value) {
        return Some(time.timestamp_millis());
    }
    let plain = value.trim_end_matches('Z');
    ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S"]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(plain, format).ok())
        .map(|time| Utc.from_utc_datetime(&time).timestamp_millis())
}

/// A local date and time at the restaurant.
fn local(date: &str, time: &str, zone: chrono_tz::Tz) -> Option<i64> {
    let date = NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    let time = NaiveTime::parse_from_str(time.get(..5)?, "%H:%M").ok()?;
    zone.from_local_datetime(&date.and_time(time)).earliest().map(|t| t.timestamp_millis())
}

mod thefork;

mod opentable;

mod collins;

/// An order from a delivery app, in TableMan's terms. Prices in hundredths.
#[derive(Debug, Default)]
pub struct Order {
    pub id: String,
    /// The app's own short number, shown to the kitchen, such as "Wolt #4821".
    pub label: String,
    pub lines: Vec<Line>,
    pub customer: String,
    pub phone: String,
    pub address: Option<String>,
    pub delivery: bool,
    pub note: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Default)]
pub struct Line {
    pub name: String,
    pub quantity: i64,
    pub price: i64,
}

/// A price as minor units: a number, or an object with "value" or "amount".
fn minor(value: &Value) -> i64 {
    match value {
        Value::Object(object) => object.get("value").or(object.get("amount")).map(minor).unwrap_or(0),
        other => other.as_i64().unwrap_or(0),
    }
}

/// A price in whole units with decimals, such as iFood's 29.9, as hundredths.
fn hundredths(value: &Value) -> i64 {
    value.as_f64().map(|v| (v * 100.0).round() as i64).unwrap_or(0)
}

mod mergeport;

mod ifood;

mod hubrise;

/// Adds an order from a delivery app to the kitchen, or cancels one the app cancelled. Returns
/// whether anything changed.
async fn save_order(c: &mut Conn, owner: i64, addon: &str, o: &Order) -> Result<bool, ApiError> {
    let existing = sqlx::query("SELECT id,status FROM orders WHERE owner_id=$1 AND external_service=$2 AND external_id=$3")
        .bind(owner)
        .bind(addon)
        .bind(o.id.as_str())
        .fetch_optional(&mut *c)
        .await?;
    if let Some(row) = existing {
        if o.cancelled && !matches!(row.text("status")?.as_str(), "cancelled" | "completed") {
            sqlx::query("UPDATE orders SET status='cancelled',updated_at=$1 WHERE id=$2").bind(now_ms()).bind(row.int("id")?).execute(&mut *c).await?;
            return Ok(true);
        }
        return Ok(false);
    }
    if o.cancelled || o.lines.is_empty() {
        return Ok(false);
    }
    let restaurant = sqlx::query("SELECT currency,tax_rate FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    // One entry per dish, as TableMan's own orders: bills and reports then treat them the same.
    let mut items = Vec::new();
    for line in o.lines.iter().take(200) {
        let name: String = line.name.chars().take(200).collect();
        for _ in 0..line.quantity.clamp(1, 50) {
            items.push(json!({"name": name, "price": line.price.clamp(0, 100_000_000)}));
        }
    }
    let total: i64 = items.iter().filter_map(|i| i["price"].as_i64()).sum();
    let note: String = [Some(o.label.as_str()), o.note.as_deref()].into_iter().flatten().filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" · ").chars().take(1000).collect();
    let now = now_ms();
    sqlx::query(
        "INSERT INTO orders (owner_id,items,total,currency,tax_rate,fulfillment,delivery_name,delivery_phone,delivery_address,payment_method,payment_status,paid_at,\
         note,public_token,source,status,created_at,updated_at,external_service,external_id) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,CAST($9 AS TEXT),'delivery_app','paid',$10,$11,$12,$13,'new',$14,$15,$16,$17)",
    )
    .bind(owner)
    .bind(Value::Array(items).to_string())
    .bind(total)
    .bind(restaurant.text("currency")?)
    .bind(restaurant.int("tax_rate")?)
    .bind(if o.delivery { "delivery" } else { "takeaway" })
    .bind(o.customer.chars().take(120).collect::<String>())
    .bind(o.phone.chars().take(60).collect::<String>())
    .bind(o.address.as_ref().map(|a| a.chars().take(500).collect::<String>()))
    .bind(now)
    .bind(note)
    .bind(random_token(18))
    .bind(addon)
    .bind(now)
    .bind(now)
    .bind(addon)
    .bind(o.id.as_str())
    .execute(&mut *c)
    .await?;
    Ok(true)
}

/// The kitchen changed an order that came from a delivery app: the app hears it too.
pub async fn order_changed(st: St, owner: i64, order: i64, status: String, previous: String) {
    let found = match st.db.acquire().await {
        Ok(mut c) => sqlx::query("SELECT external_service,external_id FROM orders WHERE id=$1 AND owner_id=$2")
            .bind(order)
            .bind(owner)
            .fetch_optional(&mut *c)
            .await
            .ok()
            .flatten()
            .and_then(|r| Some((r.text_opt("external_service").ok()??, r.text_opt("external_id").ok()??))),
        Err(_) => None,
    };
    let Some((addon, id)) = found else { return };
    let connection = match st.db.acquire().await {
        Ok(mut c) => connection(&mut c, owner, &addon).await.ok().flatten(),
        Err(_) => None,
    };
    let Some(connection) = connection else { return };
    let result = match addon.as_str() {
        "mergeport" => mergeport::status(&connection.secret, &id, &status, &previous).await,
        "ifood" => ifood::status(&connection.secret, &id, &status).await,
        "hubrise" => hubrise::status(&connection.settings, &connection.secret, &id, &status, &previous).await,
        _ => return,
    };
    if let Err(problem) = result {
        tracing::warn!("{addon}: {problem}");
        let _ = note(&st, owner, &addon, |s| {
            s.insert("_error".into(), json!(problem));
        })
        .await;
    }
}

pub(crate) fn urlencode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// A connected service's settings, keys and when it was last fetched.
pub(crate) struct Connection {
    pub settings: Map<String, Value>,
    pub secret: Map<String, Value>,
    pub zone: chrono_tz::Tz,
}

pub(crate) async fn connection(c: &mut Conn, owner: i64, addon: &str) -> Result<Option<Connection>, ApiError> {
    let row = sqlx::query("SELECT a.settings,a.secret,o.timezone FROM addons a JOIN owners o ON o.id=a.owner_id WHERE a.owner_id=$1 AND a.addon_id=$2 AND a.enabled=1")
        .bind(owner)
        .bind(addon)
        .fetch_optional(&mut *c)
        .await?;
    let Some(row) = row else { return Ok(None) };
    let parse = |text: Option<String>| text.and_then(|t| serde_json::from_str::<Map<String, Value>>(&t).ok()).unwrap_or_default();
    let Some(secret) = row.text_opt("secret")?.map(Some).map(parse) else { return Ok(None) };
    let zone = row.text_opt("timezone")?.and_then(|z| z.parse().ok()).unwrap_or(chrono_tz::UTC);
    Ok(Some(Connection { settings: parse(row.text_opt("settings")?), secret, zone }))
}

/// Remembers the result of a fetch with the add-on's settings: when, how many, and any problem.
pub(crate) async fn note(st: &St, owner: i64, addon: &str, update: impl FnOnce(&mut Map<String, Value>)) -> Result<(), ApiError> {
    let mut c = st.db.acquire().await?;
    let stored: Option<Option<String>> = sqlx::query_scalar("SELECT settings FROM addons WHERE owner_id=$1 AND addon_id=$2")
        .bind(owner)
        .bind(addon)
        .fetch_optional(&mut *c)
        .await?;
    let Some(stored) = stored else { return Ok(()) };
    let mut settings: Map<String, Value> = stored.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    update(&mut settings);
    sqlx::query("UPDATE addons SET settings=$1 WHERE owner_id=$2 AND addon_id=$3")
        .bind(Value::Object(settings).to_string())
        .bind(owner)
        .bind(addon)
        .execute(&mut *c)
        .await?;
    Ok(())
}

enum Fetched {
    Bookings(Vec<Booking>),
    Orders(Vec<Order>),
}

/// Fetches a service's new and changed bookings or orders into TableMan. Returns how many changed.
pub async fn sync(st: &St, owner: i64, addon: &str) -> Result<usize, ApiError> {
    let Some(connection) = ({
        let mut c = st.db.acquire().await?;
        connection(&mut c, owner, addon).await?
    }) else {
        return Err(bad("Connect this service first."));
    };
    if of(addon).is_some_and(|s| s.does == Does::Couriers) {
        return crate::couriers::refresh(st, owner, addon, &connection).await;
    }
    // From a little before the last fetch, so nothing between two fetches is missed; the first
    // time, the last 30 days.
    let started = now_ms();
    let since = connection.settings.get("_fetched_from").and_then(Value::as_i64).unwrap_or(started - 30 * 86_400_000);
    let (settings, secret) = (&connection.settings, &connection.secret);
    let fetched = match addon {
        "thefork" => thefork::bookings(settings, secret, since).await.map(Fetched::Bookings),
        "opentable" => opentable::bookings(settings, secret, since).await.map(Fetched::Bookings),
        "collins" => collins::bookings(settings, secret, since, connection.zone).await.map(Fetched::Bookings),
        "mergeport" => mergeport::orders(secret).await.map(Fetched::Orders),
        "ifood" => ifood::orders(settings, secret).await.map(Fetched::Orders),
        "hubrise" => hubrise::orders(settings, secret).await.map(Fetched::Orders),
        _ => return Err(bad("This service has nothing to fetch.")),
    };
    let fetched = match fetched {
        Ok(fetched) => fetched,
        Err(problem) => {
            note(st, owner, addon, |s| {
                s.insert("_error".into(), json!(problem));
                s.insert("_checked_at".into(), json!(started));
            })
            .await?;
            return Err(ApiError::new(axum::http::StatusCode::BAD_GATEWAY, problem));
        }
    };
    let changed = {
        let _guard = st.lock.lock().await;
        let mut c = st.db.acquire().await?;
        let mut changed = 0;
        match &fetched {
            Fetched::Bookings(bookings) => {
                for booking in bookings {
                    changed += usize::from(save_booking(&mut c, owner, addon, booking).await?);
                }
            }
            Fetched::Orders(orders) => {
                for order in orders {
                    changed += usize::from(save_order(&mut c, owner, addon, order).await?);
                }
            }
        }
        changed
    };
    note(st, owner, addon, |s| {
        s.remove("_error");
        s.insert("_checked_at".into(), json!(started));
        s.insert("_fetched_from".into(), json!(started - 10 * 60_000));
        if changed > 0 {
            s.insert("_last_change".into(), json!(started));
        }
    })
    .await?;
    Ok(changed)
}

/// Adds or updates one booking from a site. Returns whether anything changed.
async fn save_booking(c: &mut Conn, owner: i64, addon: &str, b: &Booking) -> Result<bool, ApiError> {
    let name: String = b.name.chars().take(120).collect();
    let contact: String = b.contact.chars().take(200).collect();
    let note: Option<String> = b.note.as_ref().map(|n| n.chars().take(1000).collect());
    let party = b.party.clamp(1, 500);
    let existing = sqlx::query("SELECT id,status,guest_name,contact,party_size,starts_at FROM reservations WHERE owner_id=$1 AND external_service=$2 AND external_id=$3")
        .bind(owner)
        .bind(addon)
        .bind(b.id.as_str())
        .fetch_optional(&mut *c)
        .await?;
    let Some(row) = existing else {
        // A booking cancelled before TableMan saw it is left out.
        if matches!(b.status, "cancelled" | "declined") {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO reservations (owner_id,guest_name,contact,party_size,starts_at,status,note,public_token,created_at,external_service,external_id) \
             VALUES ($1,$2,$3,$4,$5,$6,CAST($7 AS TEXT),$8,$9,$10,$11)",
        )
        .bind(owner)
        .bind(name)
        .bind(contact)
        .bind(party)
        .bind(b.starts_at)
        .bind(b.status)
        .bind(note)
        .bind(random_token(18))
        .bind(now_ms())
        .bind(addon)
        .bind(b.id.as_str())
        .execute(&mut *c)
        .await?;
        return Ok(true);
    };
    // What staff did here wins over a site that has not caught up: a seated table stays seated.
    let current = row.text("status")?;
    let status = if matches!(current.as_str(), "seated" | "no_show" | "cancelled" | "declined") && matches!(b.status, "pending" | "confirmed") {
        current.clone()
    } else {
        b.status.to_string()
    };
    let same = status == current && row.text("guest_name")? == name && row.text("contact")? == contact && row.int("party_size")? == party && row.int("starts_at")? == b.starts_at;
    if same {
        return Ok(false);
    }
    sqlx::query("UPDATE reservations SET status=$1,guest_name=$2,contact=$3,party_size=$4,starts_at=$5 WHERE id=$6")
        .bind(status)
        .bind(name)
        .bind(contact)
        .bind(party)
        .bind(b.starts_at)
        .bind(row.int("id")?)
        .execute(&mut *c)
        .await?;
    Ok(true)
}

/// Staff cancelled or declined a booking that came from a site: the site hears it too, where it
/// allows that. A problem is shown with the add-on.
pub async fn booking_cancelled(st: St, owner: i64, addon: String, id: String) {
    let connection = match st.db.acquire().await {
        Ok(mut c) => connection(&mut c, owner, &addon).await.ok().flatten(),
        Err(_) => None,
    };
    let Some(connection) = connection else { return };
    let result = match addon.as_str() {
        "thefork" => thefork::cancel(&connection.secret, &id).await,
        "collins" => collins::cancel(&connection.settings, &connection.secret, &id).await,
        "opentable" => Err("OpenTable does not let other software cancel bookings: cancel it in OpenTable too.".to_string()),
        _ => return,
    };
    if let Err(problem) = result {
        tracing::warn!("{addon}: {problem}");
        let _ = note(&st, owner, &addon, |s| {
            s.insert("_error".into(), json!(problem));
        })
        .await;
    }
}

/// How often a service is fetched, in rounds of 30 seconds: iFood asks for every 30 seconds (it
/// also keeps the store open there), Mergeport for every one or two minutes.
fn every(addon: &str) -> u64 {
    match addon {
        "ifood" => 1,
        "mergeport" | "hubrise" => 2,
        "doordash_drive" | "stuart" => 2,
        _ => 4,
    }
}

/// Connections being fetched right now, by restaurant and add-on.
type Running = Arc<Mutex<HashSet<(i64, String)>>>;

/// Marks a connection as being fetched, until dropped (also when the fetch panics).
struct Fetching(Running, (i64, String));

impl Drop for Fetching {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.1);
    }
}

/// Fetches every connected service, while TableMan runs. Each connection is fetched on its own,
/// so a slow service does not hold up the others; one still busy from the last round is skipped.
pub async fn watch(st: St) {
    let running: Running = Arc::default();
    for round in 1u64.. {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let connected: Vec<(i64, String)> = match st.db.acquire().await {
            Ok(mut c) => sqlx::query("SELECT owner_id,addon_id FROM addons WHERE enabled=1 AND secret IS NOT NULL")
                .fetch_all(&mut *c)
                .await
                .map(|rows| rows.iter().filter_map(|r| Some((r.int("owner_id").ok()?, r.text("addon_id").ok()?))).collect())
                .unwrap_or_default(),
            Err(_) => continue,
        };
        for (owner, addon) in connected {
            if of(&addon).is_none() || round % every(&addon) != 0 {
                continue;
            }
            let key = (owner, addon.clone());
            if !running.lock().unwrap_or_else(|e| e.into_inner()).insert(key.clone()) {
                continue;
            }
            let fetching = Fetching(running.clone(), key);
            let st = st.clone();
            tokio::spawn(async move {
                let _fetching = fetching;
                if let Err(problem) = sync(&st, owner, &addon).await {
                    tracing::warn!("{addon}: {}", problem.detail);
                }
            });
        }
    }
}

pub fn routes() -> Router<St> {
    Router::new().route("/addons/{id}/connect", put(connect).delete(disconnect)).route("/addons/{id}/sync", post(sync_now))
}

/// The service part of an add-on for the add-on page: its fields (secrets never shown again),
/// where to apply, and how the last fetch went.
pub fn view(service: &Service, settings: Option<&str>, has_secret: bool) -> Value {
    let settings: Map<String, Value> = settings.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    let fields: Vec<Value> = service
        .fields
        .iter()
        .map(|f| json!({"id": f.id, "label": f.label, "hint": f.hint, "secret": f.secret, "value": if f.secret { Value::Null } else { settings.get(f.id).cloned().unwrap_or(Value::Null) }}))
        .collect();
    json!({
        "does": service.does.id(),
        "fields": fields,
        "apply": service.apply,
        "apply_url": service.apply_url,
        "authorize": service.authorize,
        "connected": has_secret,
        "checked_at": settings.get("_checked_at").and_then(Value::as_i64).map(iso),
        "last_change": settings.get("_last_change").and_then(Value::as_i64).map(iso),
        "problem": settings.get("_error"),
    })
}

async fn connect(State(st): State<St>, user: AuthUser, Path(id): Path<String>, Body(body): Body<Map<String, Value>>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let service = of(&id).ok_or_else(|| not_found("No such service"))?;
    let (mut settings, mut secret) = (Map::new(), Map::new());
    for field in service.fields {
        let value = body.get(field.id).and_then(Value::as_str).map(str::trim).unwrap_or("");
        if value.is_empty() || value.len() > 500 {
            return Err(bad(format!("Enter the {}.", field.label.to_lowercase())));
        }
        (if field.secret { &mut secret } else { &mut settings }).insert(field.id.into(), json!(value));
    }
    // The client id goes with the secret too, so tokens can be fetched from the keys alone.
    for key in ["client_id"] {
        if let Some(value) = settings.get(key).cloned() {
            secret.insert(key.into(), value);
        }
    }
    // HubRise gives a one-time code: it becomes a lasting token and the location it is for.
    if id == "hubrise" {
        let (token, location) = hubrise::exchange(&secret).await.map_err(|problem| bad(format!("These details do not work yet. {problem}")))?;
        secret.remove("code");
        secret.insert("access_token".into(), json!(token));
        settings.insert("location_id".into(), json!(location));
    }
    let checked = match id.as_str() {
        "thefork" => thefork::check(&settings, &secret).await,
        "opentable" => opentable::check(&settings, &secret).await,
        "collins" => collins::check(&settings, &secret).await,
        "mergeport" => mergeport::check(&secret).await,
        "ifood" => ifood::check(&settings, &secret).await,
        "hubrise" => hubrise::check(&secret).await,
        courier => crate::couriers::check(courier, &settings, &secret).await,
    };
    checked.map_err(|problem| bad(format!("These details do not work yet. {problem}")))?;
    {
        let _guard = st.lock.lock().await;
        let mut c = st.db.acquire().await?;
        let (settings, secret) = (Value::Object(settings).to_string(), Value::Object(secret).to_string());
        let changed = sqlx::query("UPDATE addons SET enabled=1,settings=$1,secret=$2,updated_at=$3 WHERE owner_id=$4 AND addon_id=$5")
            .bind(settings.as_str())
            .bind(secret.as_str())
            .bind(now_ms())
            .bind(owner)
            .bind(id.as_str())
            .execute(&mut *c)
            .await?
            .rows_affected();
        if changed == 0 {
            sqlx::query("INSERT INTO addons (owner_id,addon_id,enabled,settings,secret,updated_at) VALUES ($1,$2,1,$3,$4,$5)")
                .bind(owner)
                .bind(id.as_str())
                .bind(settings)
                .bind(secret)
                .bind(now_ms())
                .execute(&mut *c)
                .await?;
        }
    }
    // The first fetch: the bookings of the last 30 days, or the orders waiting now.
    if let Err(problem) = sync(&st, owner, &id).await {
        tracing::warn!("{id}: {}", problem.detail);
    }
    addons::page(&st, owner).await
}

async fn disconnect(State(st): State<St>, user: AuthUser, Path(id): Path<String>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    of(&id).ok_or_else(|| not_found("No such service"))?;
    {
        let _guard = st.lock.lock().await;
        let mut c = st.db.acquire().await?;
        // The keys go; the bookings that came from it stay.
        sqlx::query("UPDATE addons SET enabled=0,secret=NULL,updated_at=$1 WHERE owner_id=$2 AND addon_id=$3")
            .bind(now_ms())
            .bind(owner)
            .bind(id.as_str())
            .execute(&mut *c)
            .await?;
    }
    addons::page(&st, owner).await
}

async fn sync_now(State(st): State<St>, user: AuthUser, Path(id): Path<String>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    if of(&id).is_none() {
        return Err(not_found("No such service"));
    }
    let changed = sync(&st, owner, &id).await?;
    Ok(Json(json!({"changed": changed})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_times_are_read_with_or_without_a_zone() {
        assert_eq!(parse_utc("2026-05-01T18:30:00Z"), Some(1777660200000));
        assert_eq!(parse_utc("2026-05-01T20:30:00+02:00"), Some(1777660200000));
        assert_eq!(parse_utc("2026-05-01T18:30:00.000"), Some(1777660200000));
        assert_eq!(local("2026-05-01", "20:30", chrono_tz::Europe::Berlin), Some(1777660200000));
        assert_eq!(local("2026-05-01T00:00:00", "20:30:00", chrono_tz::Europe::Berlin), Some(1777660200000));
    }

    #[test]
    fn site_states_become_tablemans() {
        assert_eq!(thefork::status(&json!({"status": "RECORDED", "mealStatus": "SEATED"})), "seated");
        assert_eq!(thefork::status(&json!({"status": "CANCELED"})), "cancelled");
        assert_eq!(full_name(" Ana ", "", "Guest"), "Ana");
        assert_eq!(full_name("", "", "Guest"), "Guest");
    }
}
