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
    collections::HashMap,
    sync::{Mutex, OnceLock},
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

mod thefork {
    use super::*;

    fn api() -> String {
        base("THEFORK_API_BASE", "https://api.thefork.io/manager")
    }

    async fn token(secret: &Map<String, Value>) -> Result<String, String> {
        let id = text(secret, "client_id");
        let key = format!("thefork:{id}");
        if let Some(token) = cached(&key) {
            return Ok(token);
        }
        let url = std::env::var("THEFORK_AUTH_URL").unwrap_or_else(|_| "https://auth.thefork.io/oauth/token".into());
        let body = json!({"grant_type": "client_credentials", "client_id": id, "client_secret": text(secret, "client_secret"), "audience": "https://api.thefork.io"});
        let answer = call("TheFork", crate::payments::client().post(url).json(&body)).await?;
        let token = answer["access_token"].as_str().ok_or("TheFork sent no access token.")?.to_string();
        remember(&key, &token, answer["expires_in"].as_i64().unwrap_or(3600));
        Ok(token)
    }

    async fn get(secret: &Map<String, Value>, path: &str, query: &[(&str, String)]) -> Result<Value, String> {
        let token = token(secret).await?;
        call("TheFork", crate::payments::client().get(format!("{}{path}", api())).bearer_auth(token).query(query)).await
    }

    pub(super) fn status(reservation: &Value) -> &'static str {
        match reservation["status"].as_str().unwrap_or("") {
            "CANCELED" => "cancelled",
            "NO_SHOW" => "no_show",
            "REFUSED" => "declined",
            "REQUESTED" => "pending",
            _ if matches!(reservation["mealStatus"].as_str(), Some("ARRIVED" | "PARTIALLY_ARRIVED" | "SEATED" | "BILL" | "LEFT")) => "seated",
            _ => "confirmed",
        }
    }

    pub async fn check(settings: &Map<String, Value>, secret: &Map<String, Value>) -> Result<(), String> {
        get(secret, "/v1/reservations", &[("restaurantUuid", text(settings, "restaurant_uuid").into()), ("limit", "1".into())]).await.map(|_| ())
    }

    pub async fn bookings(settings: &Map<String, Value>, secret: &Map<String, Value>, since: i64) -> Result<Vec<Booking>, String> {
        let restaurant = text(settings, "restaurant_uuid").to_string();
        let start = Utc.timestamp_millis_opt(since).single().unwrap_or_else(Utc::now).format("%Y-%m-%d").to_string();
        let list = get(secret, "/v1/reservations", &[("restaurantUuid", restaurant), ("filterBy", "updatedDate".into()), ("startDate", start), ("limit", "10000".into())]).await?;
        let mut found = Vec::new();
        for id in list["data"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let reservation = get(secret, &format!("/v1/reservations/{}", urlencode(id)), &[]).await?;
            let customer = match reservation["customerUuid"].as_str() {
                Some(customer) => get(secret, &format!("/v1/customers/{}", urlencode(customer)), &[]).await.unwrap_or(Value::Null),
                None => Value::Null,
            };
            let Some(starts_at) = reservation["mealDate"].as_str().and_then(parse_utc) else { continue };
            let contact = customer["phone"].as_str().filter(|p| !p.is_empty()).or(customer["email"].as_str()).unwrap_or("");
            found.push(Booking {
                id: id.to_string(),
                name: full_name(customer["firstName"].as_str().unwrap_or(""), customer["lastName"].as_str().unwrap_or(""), "TheFork guest"),
                contact: contact.to_string(),
                party: reservation["partySize"].as_i64().unwrap_or(1),
                starts_at,
                status: status(&reservation),
                note: reservation["customerNote"].as_str().map(str::to_string),
            });
        }
        Ok(found)
    }

    pub async fn cancel(secret: &Map<String, Value>, id: &str) -> Result<(), String> {
        let token = token(secret).await?;
        let url = format!("{}/v1/reservations/{}/cancel", api(), urlencode(id));
        call("TheFork", crate::payments::client().patch(url).bearer_auth(token).json(&json!({}))).await.map(|_| ())
    }
}

mod opentable {
    use super::*;

    fn api() -> String {
        base("OPENTABLE_API_BASE", "https://platform.opentable.com")
    }

    async fn token(secret: &Map<String, Value>) -> Result<String, String> {
        let id = text(secret, "client_id");
        let key = format!("opentable:{id}");
        if let Some(token) = cached(&key) {
            return Ok(token);
        }
        let url = format!("{}/api/v2/oauth/token?grant_type=client_credentials", base("OPENTABLE_OAUTH_BASE", "https://oauth.opentable.com"));
        // OpenTable asks for a Content-Length even with no body.
        let request = crate::payments::client().post(url).basic_auth(id, Some(text(secret, "client_secret"))).header("Content-Length", "0").body("");
        let answer = call("OpenTable", request).await?;
        let token = answer["access_token"].as_str().ok_or("OpenTable sent no access token.")?.to_string();
        remember(&key, &token, answer["expires_in"].as_i64().unwrap_or(3600));
        Ok(token)
    }

    fn status(state: &str) -> &'static str {
        match state {
            "Cancelled" => "cancelled",
            "NoShow" => "no_show",
            "PartiallyArrived" | "AllArrived" | "PartiallySeated" | "Seated" | "Appetizer" | "Entree" | "Dessert" | "Cleared" | "CheckDropped" | "Paid"
            | "BusTable" | "Done" | "AssumedSeated" | "AssumedDone" => "seated",
            _ => "confirmed",
        }
    }

    pub async fn check(settings: &Map<String, Value>, secret: &Map<String, Value>) -> Result<(), String> {
        let token = token(secret).await?;
        let query = [("rid", text(settings, "rid").to_string()), ("limit", "1".into())];
        call("OpenTable", crate::payments::client().get(format!("{}/sync/v2/reservations", api())).bearer_auth(token).query(&query)).await.map(|_| ())
    }

    pub async fn bookings(settings: &Map<String, Value>, secret: &Map<String, Value>, since: i64) -> Result<Vec<Booking>, String> {
        let token = token(secret).await?;
        let after = Utc.timestamp_millis_opt(since).single().unwrap_or_else(Utc::now).format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
        let mut request = crate::payments::client()
            .get(format!("{}/sync/v2/reservations", api()))
            .query(&[("rid", text(settings, "rid").to_string()), ("updated_after", after), ("limit", "1000".into())]);
        let mut found = Vec::new();
        for _ in 0..20 {
            let page = call("OpenTable", request.bearer_auth(&token)).await?;
            for item in page["items"].as_array().into_iter().flatten() {
                let id = match &item["id"] {
                    Value::String(id) => id.clone(),
                    Value::Number(id) => id.to_string(),
                    _ => continue,
                };
                let Some(starts_at) = item["scheduled_time_utc"].as_str().and_then(parse_utc) else { continue };
                // Names and phone numbers come from the guest record, when the access includes it.
                let guest = match item["guest"].as_str().filter(|url| url.starts_with(&api())) {
                    Some(url) => call("OpenTable", crate::payments::client().get(url).bearer_auth(&token)).await.unwrap_or(Value::Null),
                    None => Value::Null,
                };
                let contact = guest["phone"].as_str().filter(|p| !p.is_empty()).or(guest["email"].as_str()).unwrap_or("");
                found.push(Booking {
                    id,
                    name: full_name(guest["first_name"].as_str().unwrap_or(""), guest["last_name"].as_str().unwrap_or(""), "OpenTable guest"),
                    contact: contact.to_string(),
                    party: item["party_size"].as_i64().unwrap_or(1),
                    starts_at,
                    status: status(item["state"].as_str().unwrap_or("")),
                    note: item["guest_request"].as_str().filter(|n| !n.is_empty()).map(str::to_string),
                });
            }
            match page["nextPageUrl"].as_str().filter(|url| page["hasNextPage"].as_bool() == Some(true) && url.starts_with(&api())) {
                Some(next) => request = crate::payments::client().get(next),
                None => break,
            }
        }
        Ok(found)
    }
}

mod collins {
    use super::*;

    fn api() -> String {
        base("COLLINS_API_BASE", "https://api.designmynight.com/v4")
    }

    fn authorization(secret: &Map<String, Value>, settings: &Map<String, Value>) -> String {
        format!("{}:{}", text(settings, "user_id"), text(secret, "api_key"))
    }

    fn status(value: &str) -> &'static str {
        match value {
            "new" | "in_progress" => "pending",
            "rejected" => "declined",
            "deleted" | "lost" => "cancelled",
            _ => "confirmed",
        }
    }

    async fn list(settings: &Map<String, Value>, secret: &Map<String, Value>, query: &[(&str, String)]) -> Result<Value, String> {
        let request = crate::payments::client().get(format!("{}/bookings", api())).header("Authorization", authorization(secret, settings)).query(query);
        call("Collins", request).await
    }

    pub async fn check(settings: &Map<String, Value>, secret: &Map<String, Value>) -> Result<(), String> {
        list(settings, secret, &[("venue_id", text(settings, "venue_id").to_string())]).await.map(|_| ())
    }

    pub async fn bookings(settings: &Map<String, Value>, secret: &Map<String, Value>, since: i64, zone: chrono_tz::Tz) -> Result<Vec<Booking>, String> {
        let after = Utc.timestamp_millis_opt(since).single().unwrap_or_else(Utc::now).format("%Y-%m-%dT%H:%M:%S").to_string();
        let answer = list(settings, secret, &[("venue_id", text(settings, "venue_id").to_string()), ("last_updated", format!("{after} TO *"))]).await?;
        let items = answer["payload"]["bookings"].as_array().or(answer["bookings"].as_array()).or(answer.as_array()).cloned().unwrap_or_default();
        Ok(items
            .iter()
            .filter_map(|item| {
                let id = item["_id"].as_str().or(item["booking_id"].as_str())?.to_string();
                let starts_at = local(item["date"].as_str()?, item["time"].as_str()?, zone)?;
                let contact = item["phone"].as_str().filter(|p| !p.is_empty()).or(item["email"].as_str()).unwrap_or("");
                Some(Booking {
                    id,
                    name: full_name(item["first_name"].as_str().unwrap_or(""), item["last_name"].as_str().unwrap_or(""), "Collins guest"),
                    contact: contact.to_string(),
                    party: item["num_people"].as_i64().unwrap_or(1),
                    starts_at,
                    status: status(item["status"].as_str().unwrap_or("")),
                    note: item["comments"].as_str().filter(|n| !n.is_empty()).map(str::to_string),
                })
            })
            .collect())
    }

    pub async fn cancel(settings: &Map<String, Value>, secret: &Map<String, Value>, id: &str) -> Result<(), String> {
        let request = crate::payments::client()
            .post(format!("{}/bookings/{}", api(), urlencode(id)))
            .header("Authorization", authorization(secret, settings))
            .json(&json!({"status": "rejected"}));
        call("Collins", request).await.map(|_| ())
    }
}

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

mod mergeport {
    use super::*;

    fn api() -> String {
        base("MERGEPORT_API_BASE", "https://ordering.mergeport.com/v4")
    }

    fn request(secret: &Map<String, Value>, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        crate::payments::client().request(method, format!("{}{path}", api())).header("Authorization", text(secret, "api_key"))
    }

    pub async fn check(secret: &Map<String, Value>) -> Result<(), String> {
        call("Mergeport", request(secret, reqwest::Method::GET, "/pos/orders?filter=active")).await.map(|_| ())
    }

    fn order(o: &Value) -> Option<Order> {
        let id = o["id"].as_str()?.to_string();
        let items = o["items"].as_array().cloned().unwrap_or_default();
        // Items are a flat list: options point to the item they belong to.
        let mut lines = Vec::new();
        for item in items.iter().filter(|i| i["parentId"].is_null()) {
            let options: Vec<&str> = items
                .iter()
                .filter(|o| o["parentId"].is_string() && o["parentId"] == item["orderItemId"])
                .filter_map(|o| o["orderItemName"].as_str())
                .collect();
            let quantity = item["quantity"].as_i64().unwrap_or(1).max(1);
            let row_total = minor(&item["rowTotal"]);
            let price = if row_total > 0 { row_total / quantity } else { minor(&item["singlePrice"]) };
            let name = item["orderItemName"].as_str().unwrap_or("Item");
            lines.push(Line { name: if options.is_empty() { name.to_string() } else { format!("{name} ({})", options.join(", ")) }, quantity, price });
        }
        let info = if o["deliveryInfo"].is_object() { &o["deliveryInfo"] } else { &o["pickupInfo"] };
        let address = o["deliveryInfo"].is_object().then(|| {
            let d = &o["deliveryInfo"];
            let parts: Vec<&str> = ["street", "number", "apt", "floor", "zip", "city"].iter().filter_map(|k| d[*k].as_str()).filter(|s| !s.is_empty()).collect();
            parts.join(" ")
        });
        let note: Vec<&str> = [o["notes"].as_str(), info["comment"].as_str()].into_iter().flatten().filter(|n| !n.is_empty()).collect();
        Some(Order {
            id,
            label: format!("{} #{}", o["providerName"].as_str().unwrap_or("Delivery app"), o["orderReference"].as_str().or(o["orderId"].as_str()).unwrap_or("")),
            lines,
            customer: full_name(info["firstName"].as_str().unwrap_or(""), info["lastName"].as_str().unwrap_or(""), "Guest"),
            phone: info["phone"].as_str().unwrap_or("").to_string(),
            delivery: address.is_some(),
            address,
            note: (!note.is_empty()).then(|| note.join(" · ")),
            cancelled: o["status"].as_str() == Some("canceledByProvider"),
        })
    }

    pub async fn orders(secret: &Map<String, Value>) -> Result<Vec<Order>, String> {
        let answer = call("Mergeport", request(secret, reqwest::Method::GET, "/pos/orders?filter=active")).await?;
        let list = answer.as_array().or(answer["orders"].as_array()).or(answer["data"].as_array()).cloned().unwrap_or_default();
        Ok(list.iter().filter_map(order).collect())
    }

    /// TableMan's order status as Mergeport's state.
    pub async fn status(secret: &Map<String, Value>, id: &str, status: &str, previous: &str) -> Result<(), String> {
        let state = match status {
            "accepted" => "acceptedByPOS",
            "preparing" => "preparing",
            "ready" => "ready",
            "cancelled" if previous == "new" => "rejectedByPOS",
            "cancelled" => "canceledByPOS",
            _ => return Ok(()),
        };
        let path = format!("/pos/orders/{}", urlencode(id));
        call("Mergeport", request(secret, reqwest::Method::PATCH, &path).json(&json!({"state": state}))).await.map(|_| ())
    }
}

mod ifood {
    use super::*;

    fn api() -> String {
        base("IFOOD_API_BASE", "https://merchant-api.ifood.com.br")
    }

    async fn token(secret: &Map<String, Value>) -> Result<String, String> {
        let id = text(secret, "client_id");
        let key = format!("ifood:{id}");
        if let Some(token) = cached(&key) {
            return Ok(token);
        }
        let form = [("grantType", "client_credentials"), ("clientId", id), ("clientSecret", text(secret, "client_secret"))];
        let answer = call("iFood", crate::payments::client().post(format!("{}/authentication/v1.0/oauth/token", api())).form(&form)).await?;
        let token = answer["accessToken"].as_str().ok_or("iFood sent no access token.")?.to_string();
        remember(&key, &token, answer["expiresIn"].as_i64().unwrap_or(3600));
        Ok(token)
    }

    async fn request(secret: &Map<String, Value>, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder, String> {
        Ok(crate::payments::client().request(method, format!("{}{path}", api())).bearer_auth(token(secret).await?))
    }

    pub async fn check(settings: &Map<String, Value>, secret: &Map<String, Value>) -> Result<(), String> {
        let path = format!("/merchant/v1.0/merchants/{}/status", urlencode(text(settings, "merchant_id")));
        call("iFood", request(secret, reqwest::Method::GET, &path).await?).await.map(|_| ())
    }

    fn order(o: &Value) -> Option<Order> {
        let lines = o["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| {
                let options: Vec<&str> = item["options"].as_array().into_iter().flatten().filter_map(|o| o["name"].as_str()).collect();
                let quantity = item["quantity"].as_i64().or(item["quantity"].as_f64().map(|q| q.round() as i64)).unwrap_or(1).max(1);
                let total = hundredths(&item["totalPrice"]);
                let name = item["name"].as_str().unwrap_or("Item");
                let observation = item["observations"].as_str().filter(|n| !n.is_empty());
                let mut label = if options.is_empty() { name.to_string() } else { format!("{name} ({})", options.join(", ")) };
                if let Some(observation) = observation {
                    label.push_str(&format!(" – {observation}"));
                }
                Line { name: label, quantity, price: if total > 0 { total / quantity } else { hundredths(&item["unitPrice"]) } }
            })
            .collect();
        let delivery = o["orderType"].as_str() == Some("DELIVERY");
        Some(Order {
            id: o["id"].as_str()?.to_string(),
            label: format!("iFood #{}", o["displayId"].as_str().unwrap_or("")),
            lines,
            customer: o["customer"]["name"].as_str().unwrap_or("Guest").to_string(),
            phone: o["customer"]["phone"]["number"].as_str().unwrap_or("").to_string(),
            address: delivery.then(|| o["delivery"]["deliveryAddress"]["formattedAddress"].as_str().unwrap_or("").to_string()),
            delivery,
            note: o["extraInfo"].as_str().filter(|n| !n.is_empty()).map(str::to_string),
            cancelled: false,
        })
    }

    /// New and cancelled orders since the last poll; every event is acknowledged.
    pub async fn orders(settings: &Map<String, Value>, secret: &Map<String, Value>) -> Result<Vec<Order>, String> {
        let polling = request(secret, reqwest::Method::GET, "/events/v1.0/events:polling").await?.header("x-polling-merchants", text(settings, "merchant_id"));
        let events = call("iFood", polling).await?;
        let events = events.as_array().cloned().unwrap_or_default();
        let mut found = Vec::new();
        for event in &events {
            let Some(id) = event["orderId"].as_str() else { continue };
            match event["code"].as_str() {
                Some("PLC") => {
                    let path = format!("/order/v1.0/orders/{}", urlencode(id));
                    if let Some(order) = order(&call("iFood", request(secret, reqwest::Method::GET, &path).await?).await?) {
                        found.push(order);
                    }
                }
                Some("CAN") => found.push(Order { id: id.to_string(), cancelled: true, ..Order::default() }),
                _ => {}
            }
        }
        if !events.is_empty() {
            let seen: Vec<Value> = events.iter().filter_map(|e| e["id"].as_str()).map(|id| json!({"id": id})).collect();
            call("iFood", request(secret, reqwest::Method::POST, "/events/v1.0/events/acknowledgment").await?.json(&seen)).await?;
        }
        Ok(found)
    }

    pub async fn status(secret: &Map<String, Value>, id: &str, status: &str) -> Result<(), String> {
        let action = match status {
            "accepted" => "confirm",
            "preparing" => "startPreparation",
            "ready" => "readyToPickup",
            "cancelled" => {
                // iFood asks for one of its own reasons: the first it offers for this order.
                let reasons = call("iFood", request(secret, reqwest::Method::GET, &format!("/order/v1.0/orders/{}/cancellationReasons", urlencode(id))).await?).await?;
                let reason = reasons.as_array().and_then(|r| r.first()).cloned().unwrap_or(Value::Null);
                let body = json!({"reason": reason["description"].as_str().unwrap_or("Cancelled by the restaurant"), "cancellationCode": reason["cancelCodeId"]});
                let path = format!("/order/v1.0/orders/{}/requestCancellation", urlencode(id));
                return call("iFood", request(secret, reqwest::Method::POST, &path).await?.json(&body)).await.map(|_| ());
            }
            _ => return Ok(()),
        };
        let path = format!("/order/v1.0/orders/{}/{action}", urlencode(id));
        call("iFood", request(secret, reqwest::Method::POST, &path).await?.json(&json!({}))).await.map(|_| ())
    }
}

mod hubrise {
    use super::*;

    fn api() -> String {
        base("HUBRISE_API_BASE", "https://api.hubrise.com/v1")
    }

    /// The one-time code from HubRise for a token that does not expire, and the location it is for.
    pub async fn exchange(secret: &Map<String, Value>) -> Result<(String, String), String> {
        let url = format!("{}/token", base("HUBRISE_OAUTH_BASE", "https://manager.hubrise.com/oauth2/v1"));
        let request = crate::payments::client()
            .post(url)
            .basic_auth(text(secret, "client_id"), Some(text(secret, "client_secret")))
            .form(&[("code", text(secret, "code"))]);
        let answer = call("HubRise", request).await?;
        let token = answer["access_token"].as_str().ok_or("HubRise sent no access token: get a new code and try again.")?;
        let location = answer["location_id"].as_str().ok_or("This code is not for a location: allow access to your location in HubRise.")?;
        Ok((token.to_string(), location.to_string()))
    }

    fn request(secret: &Map<String, Value>, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        crate::payments::client().request(method, format!("{}{path}", api())).header("X-Access-Token", text(secret, "access_token"))
    }

    /// The keys work if HubRise takes TableMan's "passive callback": the list of changed orders
    /// TableMan then asks for, as it needs no public address.
    pub async fn check(secret: &Map<String, Value>) -> Result<(), String> {
        let body = json!({"url": null, "events": {"order": ["create", "update"]}});
        call("HubRise", request(secret, reqwest::Method::POST, "/callback").json(&body)).await.map(|_| ())
    }

    /// "9.00 EUR" as 900.
    fn amount(value: &Value) -> i64 {
        value.as_str().and_then(|t| t.split_whitespace().next()).and_then(|n| n.parse::<f64>().ok()).map(|v| (v * 100.0).round() as i64).unwrap_or(0)
    }

    fn number(value: &Value) -> i64 {
        value.as_i64().or_else(|| value.as_str().and_then(|t| t.parse::<f64>().ok()).map(|q| q.round() as i64)).unwrap_or(1).max(1)
    }

    fn order(o: &Value) -> Option<Order> {
        let lines = o["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| {
                let mut name = item["product_name"].as_str().unwrap_or("Item").to_string();
                if let Some(size) = item["sku_name"].as_str().filter(|s| !s.is_empty()) {
                    name.push_str(&format!(" {size}"));
                }
                let options: Vec<String> = item["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|o| Some(if o["removed"].as_bool() == Some(true) { format!("no {}", o["name"].as_str()?) } else { o["name"].as_str()?.to_string() }))
                    .collect();
                if !options.is_empty() {
                    name.push_str(&format!(" ({})", options.join(", ")));
                }
                if let Some(note) = item["customer_notes"].as_str().filter(|n| !n.is_empty()) {
                    name.push_str(&format!(" – {note}"));
                }
                let quantity = number(&item["quantity"]);
                let subtotal = amount(&item["subtotal"]);
                Line { name, quantity, price: if subtotal > 0 { subtotal / quantity } else { amount(&item["price"]) } }
            })
            .collect();
        let customer = &o["customer"];
        let delivery = o["service_type"].as_str() == Some("delivery");
        let address: Vec<&str> = ["address_1", "address_2", "postal_code", "city"].iter().filter_map(|k| customer[*k].as_str()).filter(|s| !s.is_empty()).collect();
        let reference = o["collection_code"].as_str().or(o["ref"].as_str()).or(o["id"].as_str()).unwrap_or("");
        Some(Order {
            id: o["id"].as_str()?.to_string(),
            label: format!("{} #{reference}", o["channel"].as_str().filter(|c| !c.is_empty()).unwrap_or("HubRise")),
            lines,
            customer: full_name(customer["first_name"].as_str().unwrap_or(""), customer["last_name"].as_str().unwrap_or(""), "Guest"),
            phone: customer["phone"].as_str().unwrap_or("").to_string(),
            address: delivery.then(|| address.join(" ")),
            delivery,
            note: o["customer_notes"].as_str().filter(|n| !n.is_empty()).map(str::to_string),
            cancelled: matches!(o["status"].as_str(), Some("cancelled" | "rejected" | "delivery_failed")),
        })
    }

    /// New and changed orders since the last time; each event is acknowledged once read.
    pub async fn orders(settings: &Map<String, Value>, secret: &Map<String, Value>) -> Result<Vec<Order>, String> {
        let events = call("HubRise", request(secret, reqwest::Method::GET, "/callback/events")).await?;
        let mut found = Vec::new();
        for event in events.as_array().into_iter().flatten() {
            let (Some(event_id), Some(order_id)) = (event["id"].as_str(), event["order_id"].as_str()) else { continue };
            if event["resource_type"].as_str() == Some("order") {
                let location = event["location_id"].as_str().unwrap_or(text(settings, "location_id"));
                let path = format!("/locations/{}/orders/{}", urlencode(location), urlencode(order_id));
                if let Some(order) = order(&call("HubRise", request(secret, reqwest::Method::GET, &path)).await?) {
                    found.push(order);
                }
            }
            call("HubRise", request(secret, reqwest::Method::DELETE, &format!("/callback/events/{}", urlencode(event_id)))).await?;
        }
        Ok(found)
    }

    /// TableMan's order status as HubRise's, which passes it on to the delivery app.
    pub async fn status(settings: &Map<String, Value>, secret: &Map<String, Value>, id: &str, status: &str, previous: &str) -> Result<(), String> {
        let mut body = json!({"status": match status {
            "accepted" => "accepted",
            "preparing" => "in_preparation",
            "ready" => "awaiting_collection",
            "completed" => "completed",
            "cancelled" if previous == "new" => "rejected",
            "cancelled" => "cancelled",
            _ => return Ok(()),
        }});
        if status == "accepted" {
            // When it will be ready, as HubRise asks with an accepted order: in 20 minutes.
            body["confirmed_time"] = json!((Utc::now() + chrono::Duration::minutes(20)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        }
        let path = format!("/locations/{}/orders/{}", urlencode(text(settings, "location_id")), urlencode(id));
        call("HubRise", request(secret, reqwest::Method::PATCH, &path).json(&body)).await.map(|_| ())
    }
}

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

/// Fetches every connected service, while TableMan runs.
pub async fn watch(st: St) {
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
            if of(&addon).is_some() && round % every(&addon) == 0 {
                if let Err(problem) = sync(&st, owner, &addon).await {
                    tracing::warn!("{addon}: {}", problem.detail);
                }
            }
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
