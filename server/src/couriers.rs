//! Couriers for the restaurant's own delivery orders: with a courier service connected as an
//! add-on (DoorDash Drive or Stuart), staff send a courier for a delivery order with one tap. TableMan asks
//! the service about each courier every minute, so it needs no public address, and shows how far
//! the courier is and the service's tracking page. A delivered order is completed.
//!
//! DOORDASH_API_BASE and STUART_API_BASE point the calls elsewhere, for the checks' stand-in server
//! (docs/scripts/fake_services.py).

use axum::{
    extract::State,
    routing::post,
    Json, Router,
};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::{
    auth::AuthUser,
    db::*,
    error::*,
    services::{self, call, connection, text, Connection, Does, Field, Service},
    util::*,
    St,
};

pub const DOORDASH_DRIVE: Service = Service {
    does: Does::Couriers,
    fields: &[
        Field { id: "developer_id", label: "Developer ID", hint: "From the access key you create in DoorDash's developer portal.", secret: false },
        Field { id: "key_id", label: "Key ID", hint: "", secret: false },
        Field { id: "signing_secret", label: "Signing secret", hint: "", secret: true },
    ],
    apply: "Sign up on DoorDash's developer portal and create an access key: it works in DoorDash's test mode at once. Ask DoorDash for production access there to send real couriers; DoorDash charges a fee per delivery.",
    apply_url: "https://developer.doordash.com/portal",
    authorize: "",
};

pub const STUART: Service = Service {
    does: Does::Couriers,
    fields: &[
        Field { id: "client_id", label: "Client ID", hint: "From Stuart's dashboard: Settings → API.", secret: false },
        Field { id: "client_secret", label: "Client secret", hint: "", secret: true },
    ],
    apply: "Open a Stuart business account and create API keys in its dashboard (Settings → API). Stuart charges per delivery.",
    apply_url: "https://stuart.com/developers/",
    authorize: "",
};

/// Where a courier is, in TableMan's words, whichever service sent it: requested, assigned,
/// at_pickup, picked_up, delivered or cancelled. The last two end the trip.
const FINAL: [&str; 2] = ["delivered", "cancelled"];

/// A courier's delivery as a service reports it.
struct Delivery {
    id: String,
    status: &'static str,
    tracking: Option<String>,
}

/// What a courier needs: where to collect, and where to bring it.
struct Trip {
    reference: String,
    restaurant: String,
    restaurant_address: String,
    restaurant_phone: String,
    guest: String,
    guest_phone: String,
    guest_address: String,
    note: Option<String>,
    value: i64,
    currency: String,
}

/// HMAC-SHA256, for signing DoorDash's tokens (RFC 2104).
fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner: Vec<u8> = block.iter().map(|b| b ^ 0x36).collect();
    let outer: Vec<u8> = block.iter().map(|b| b ^ 0x5c).collect();
    let inner_hash = Sha256::new().chain_update(&inner).chain_update(message).finalize();
    Sha256::new().chain_update(&outer).chain_update(inner_hash).finalize().into()
}

mod doordash {
    use super::*;

    fn api() -> String {
        services::base("DOORDASH_API_BASE", "https://openapi.doordash.com")
    }

    /// DoorDash's own short-lived token: a JWT signed with the access key's secret, with its
    /// version in the header (which JWT libraries do not offer).
    fn token(settings: &Map<String, Value>, secret: &Map<String, Value>) -> Result<String, String> {
        let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let raw = text(secret, "signing_secret").trim_end_matches('=');
        let key = engine.decode(raw).map_err(|_| "The signing secret does not look right: copy it again from DoorDash's portal.".to_string())?;
        let now = now_ms() / 1000;
        let header = engine.encode(json!({"alg": "HS256", "typ": "JWT", "dd-ver": "DD-JWT-V1"}).to_string());
        let claims = engine.encode(
            json!({"aud": "doordash", "iss": text(settings, "developer_id"), "kid": text(settings, "key_id"), "iat": now, "exp": now + 300}).to_string(),
        );
        let signature = engine.encode(hmac_sha256(&key, format!("{header}.{claims}").as_bytes()));
        Ok(format!("{header}.{claims}.{signature}"))
    }

    fn request(c: &Connection, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder, String> {
        Ok(crate::payments::client().request(method, format!("{}{path}", api())).bearer_auth(token(&c.settings, &c.secret)?))
    }

    /// The keys work if DoorDash answers a question about a delivery that does not exist with
    /// "not found" rather than "who are you".
    pub async fn check(c: &Connection) -> Result<(), String> {
        let response = request(c, reqwest::Method::GET, "/drive/v2/deliveries/tableman-key-check")?
            .send()
            .await
            .map_err(|e| format!("Cannot reach DoorDash. Check this computer's internet connection. ({e})"))?;
        match response.status().as_u16() {
            401 | 403 => Err("DoorDash: the keys were refused.".into()),
            _ => Ok(()),
        }
    }

    pub(super) fn state(status: &str) -> &'static str {
        match status {
            "created" => "requested",
            "confirmed" | "enroute_to_pickup" => "assigned",
            "arrived_at_pickup" => "at_pickup",
            "picked_up" | "enroute_to_dropoff" | "arrived_at_dropoff" => "picked_up",
            "delivered" => "delivered",
            "cancelled" => "cancelled",
            _ => "requested",
        }
    }

    fn delivery(answer: &Value) -> Result<Delivery, String> {
        Ok(Delivery {
            id: answer["external_delivery_id"].as_str().ok_or("DoorDash sent no delivery id.")?.to_string(),
            status: state(answer["delivery_status"].as_str().unwrap_or("")),
            tracking: answer["tracking_url"].as_str().map(str::to_string),
        })
    }

    pub async fn send(c: &Connection, trip: &Trip) -> Result<Delivery, String> {
        let body = json!({
            "external_delivery_id": trip.reference,
            "pickup_business_name": trip.restaurant,
            "pickup_address": trip.restaurant_address,
            "pickup_phone_number": trip.restaurant_phone,
            "dropoff_contact_given_name": trip.guest,
            "dropoff_address": trip.guest_address,
            "dropoff_phone_number": trip.guest_phone,
            "dropoff_instructions": trip.note.clone().unwrap_or_default(),
            "order_value": trip.value,
            "currency": trip.currency,
        });
        delivery(&call("DoorDash", request(c, reqwest::Method::POST, "/drive/v2/deliveries")?.json(&body)).await?)
    }

    pub async fn status(c: &Connection, id: &str) -> Result<Delivery, String> {
        delivery(&call("DoorDash", request(c, reqwest::Method::GET, &format!("/drive/v2/deliveries/{}", services::urlencode(id)))?).await?)
    }

    pub async fn cancel(c: &Connection, id: &str) -> Result<(), String> {
        let path = format!("/drive/v2/deliveries/{}/cancel", services::urlencode(id));
        call("DoorDash", request(c, reqwest::Method::PUT, &path)?.json(&json!({}))).await.map(|_| ())
    }
}

mod stuart {
    use super::*;

    fn api() -> String {
        services::base("STUART_API_BASE", "https://api.stuart.com")
    }

    async fn token(secret: &Map<String, Value>) -> Result<String, String> {
        let id = text(secret, "client_id");
        let key = format!("stuart:{id}");
        if let Some(token) = services::cached(&key) {
            return Ok(token);
        }
        let form = [("grant_type", "client_credentials"), ("client_id", id), ("client_secret", text(secret, "client_secret")), ("scope", "api")];
        let answer = call("Stuart", crate::payments::client().post(format!("{}/oauth/token", api())).form(&form)).await?;
        let token = answer["access_token"].as_str().ok_or("Stuart sent no access token.")?.to_string();
        services::remember(&key, &token, answer["expires_in"].as_i64().unwrap_or(3600));
        Ok(token)
    }

    async fn request(c: &Connection, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder, String> {
        Ok(crate::payments::client().request(method, format!("{}{path}", api())).bearer_auth(token(&c.secret).await?))
    }

    pub async fn check(c: &Connection) -> Result<(), String> {
        token(&c.secret).await.map(|_| ())
    }

    /// The trip's state from its delivery, or from the job while no delivery is planned yet.
    pub(super) fn state(job: &str, delivery: &str) -> &'static str {
        match delivery {
            "pending" => "requested",
            "almost_picking" | "picking" => "assigned",
            "waiting_at_pickup" => "at_pickup",
            "delivering" | "almost_delivering" | "waiting_at_dropoff" => "picked_up",
            "delivered" => "delivered",
            "canceled" | "cancelled" | "expired" | "voided" => "cancelled",
            _ => match job {
                "in_progress" => "assigned",
                "finished" => "delivered",
                "canceled" | "cancelled" | "expired" => "cancelled",
                _ => "requested",
            },
        }
    }

    fn delivery(answer: &Value) -> Result<Delivery, String> {
        let id = answer["id"].as_i64().map(|n| n.to_string()).or(answer["id"].as_str().map(str::to_string)).ok_or("Stuart sent no job id.")?;
        let first = &answer["deliveries"][0];
        Ok(Delivery {
            id,
            status: state(answer["status"].as_str().unwrap_or(""), first["status"].as_str().unwrap_or("")),
            tracking: first["tracking_url"].as_str().map(str::to_string),
        })
    }

    pub async fn send(c: &Connection, trip: &Trip) -> Result<Delivery, String> {
        let body = json!({"job": {
            "pickups": [{"address": trip.restaurant_address, "contact": {"company": trip.restaurant, "phone": trip.restaurant_phone}}],
            "dropoffs": [{
                "address": trip.guest_address,
                "package_type": "small",
                "client_reference": trip.reference,
                "comment": trip.note.clone().unwrap_or_default(),
                "contact": {"firstname": trip.guest, "phone": trip.guest_phone},
            }],
        }});
        delivery(&call("Stuart", request(c, reqwest::Method::POST, "/v2/jobs").await?.json(&body)).await?)
    }

    pub async fn status(c: &Connection, id: &str) -> Result<Delivery, String> {
        delivery(&call("Stuart", request(c, reqwest::Method::GET, &format!("/v2/jobs/{}", services::urlencode(id))).await?).await?)
    }

    pub async fn cancel(c: &Connection, id: &str) -> Result<(), String> {
        let path = format!("/v2/jobs/{}/cancel", services::urlencode(id));
        call("Stuart", request(c, reqwest::Method::POST, &path).await?.json(&json!({}))).await.map(|_| ())
    }
}

/// Whether a courier service's keys work, when the restaurant connects it.
pub async fn check(addon: &str, settings: &Map<String, Value>, secret: &Map<String, Value>) -> Result<(), String> {
    let c = Connection { settings: settings.clone(), secret: secret.clone(), zone: chrono_tz::UTC };
    match addon {
        "doordash_drive" => doordash::check(&c).await,
        "stuart" => stuart::check(&c).await,
        _ => Ok(()),
    }
}

async fn send(addon: &str, c: &Connection, trip: &Trip) -> Result<Delivery, String> {
    match addon {
        "doordash_drive" => doordash::send(c, trip).await,
        "stuart" => stuart::send(c, trip).await,
        _ => Err("This courier service is not available.".into()),
    }
}

async fn status(addon: &str, c: &Connection, id: &str) -> Result<Delivery, String> {
    match addon {
        "doordash_drive" => doordash::status(c, id).await,
        "stuart" => stuart::status(c, id).await,
        _ => Err("This courier service is not available.".into()),
    }
}

async fn cancel(addon: &str, c: &Connection, id: &str) -> Result<(), String> {
    match addon {
        "doordash_drive" => doordash::cancel(c, id).await,
        "stuart" => stuart::cancel(c, id).await,
        _ => Err("This courier service is not available.".into()),
    }
}

/// Saves what a service says about a courier; a delivered order is completed. Returns whether
/// anything changed.
async fn save(st: &St, owner: i64, order: i64, delivery: &Delivery) -> Result<bool, ApiError> {
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let changed = sqlx::query(
        "UPDATE orders SET courier_status=$1,courier_url=COALESCE(CAST($2 AS TEXT),courier_url),updated_at=$3 \
         WHERE id=$4 AND owner_id=$5 AND (courier_status IS NULL OR courier_status<>$1)",
    )
    .bind(delivery.status)
    .bind(delivery.tracking.as_deref())
    .bind(now_ms())
    .bind(order)
    .bind(owner)
    .execute(&mut *c)
    .await?
    .rows_affected()
        > 0;
    if changed && delivery.status == "delivered" {
        sqlx::query("UPDATE orders SET status='completed',updated_at=$1 WHERE id=$2 AND owner_id=$3 AND status NOT IN ('completed','cancelled')")
            .bind(now_ms())
            .bind(order)
            .bind(owner)
            .execute(&mut *c)
            .await?;
    }
    Ok(changed)
}

/// Asks a courier service about each of the restaurant's couriers still on their way. Returns how
/// many changed.
pub async fn refresh(st: &St, owner: i64, addon: &str, c: &Connection) -> Result<usize, ApiError> {
    let active: Vec<(i64, String)> = {
        let mut db = st.db.acquire().await?;
        sqlx::query("SELECT id,courier_id FROM orders WHERE owner_id=$1 AND courier=$2 AND courier_id IS NOT NULL AND courier_status NOT IN ('delivered','cancelled')")
            .bind(owner)
            .bind(addon)
            .fetch_all(&mut *db)
            .await?
            .iter()
            .map(|r| -> Result<(i64, String), ApiError> { Ok((r.int("id")?, r.text("courier_id")?)) })
            .collect::<Result<_, ApiError>>()?
    };
    let mut changed = 0;
    for (order, id) in active {
        match status(addon, c, &id).await {
            Ok(delivery) => changed += usize::from(save(st, owner, order, &delivery).await?),
            Err(problem) => {
                services::note(st, owner, addon, |s| {
                    s.insert("_error".into(), json!(problem));
                })
                .await?;
                return Err(ApiError::new(axum::http::StatusCode::BAD_GATEWAY, problem));
            }
        }
    }
    services::note(st, owner, addon, |s| {
        s.remove("_error");
        s.insert("_checked_at".into(), json!(now_ms()));
        if changed > 0 {
            s.insert("_last_change".into(), json!(now_ms()));
        }
    })
    .await?;
    Ok(changed)
}

pub fn routes() -> Router<St> {
    Router::new().route("/orders/{id}/courier", post(request_courier).delete(cancel_courier))
}

#[derive(Deserialize)]
struct Request {
    service: Option<String>,
}

/// Sends a courier for a delivery order, from a connected courier service.
async fn request_courier(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<Request>) -> ApiResult {
    let owner = user.restaurant_id;
    let addon = body.service.ok_or_else(invalid)?;
    if !services::of(&addon).is_some_and(|s| s.does == Does::Couriers) {
        return Err(invalid());
    }
    let (trip, connection) = {
        let mut c = st.db.acquire().await?;
        let connection = connection(&mut c, owner, &addon).await?.ok_or_else(|| bad("Connect this courier service under More → Add-ons first."))?;
        let order = sqlx::query(
            "SELECT o.fulfillment,o.status,o.total,o.currency,o.delivery_name,o.delivery_phone,o.delivery_address,o.note,o.courier_status,\
             r.name,r.address,r.phone FROM orders o JOIN owners r ON r.id=o.owner_id WHERE o.id=$1 AND o.owner_id=$2",
        )
        .bind(id)
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Order not found"))?;
        if order.text("fulfillment")? != "delivery" || matches!(order.text("status")?.as_str(), "completed" | "cancelled") {
            return Err(bad("Couriers are for open delivery orders."));
        }
        if order.text_opt("courier_status")?.is_some_and(|s| !FINAL.contains(&s.as_str())) {
            return Err(conflict("A courier is already on the way for this order."));
        }
        let (address, phone) = (order.text_opt("address")?.unwrap_or_default(), order.text_opt("phone")?.unwrap_or_default());
        if address.trim().is_empty() || phone.trim().is_empty() {
            return Err(bad("Add your restaurant's address and phone number under Settings first: the courier needs them."));
        }
        let trip = Trip {
            reference: format!("tableman-{id}-{}", random_token(6)),
            restaurant: order.text("name")?,
            restaurant_address: address,
            restaurant_phone: phone,
            guest: order.text_opt("delivery_name")?.unwrap_or_default(),
            guest_phone: order.text_opt("delivery_phone")?.unwrap_or_default(),
            guest_address: order.text_opt("delivery_address")?.unwrap_or_default(),
            note: order.text_opt("note")?,
            value: order.int("total")?,
            currency: order.text("currency")?,
        };
        (trip, connection)
    };
    let delivery = send(&addon, &connection, &trip).await.map_err(|problem| ApiError::new(axum::http::StatusCode::BAD_GATEWAY, problem))?;
    {
        let _guard = st.lock.lock().await;
        let mut c = st.db.acquire().await?;
        sqlx::query("UPDATE orders SET courier=$1,courier_id=$2,courier_status=$3,courier_url=CAST($4 AS TEXT),updated_at=$5 WHERE id=$6 AND owner_id=$7")
            .bind(addon.as_str())
            .bind(delivery.id.as_str())
            .bind(delivery.status)
            .bind(delivery.tracking.as_deref())
            .bind(now_ms())
            .bind(id)
            .bind(owner)
            .execute(&mut *c)
            .await?;
    }
    Ok(Json(json!({"courier": addon, "courier_status": delivery.status, "courier_url": delivery.tracking})))
}

/// Calls off a courier, while the service still allows it.
async fn cancel_courier(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let owner = user.restaurant_id;
    let (addon, courier, connection) = {
        let mut c = st.db.acquire().await?;
        let row = sqlx::query("SELECT courier,courier_id,courier_status FROM orders WHERE id=$1 AND owner_id=$2")
            .bind(id)
            .bind(owner)
            .fetch_optional(&mut *c)
            .await?
            .ok_or_else(|| not_found("Order not found"))?;
        let (Some(addon), Some(courier)) = (row.text_opt("courier")?, row.text_opt("courier_id")?) else {
            return Err(bad("No courier was sent for this order."));
        };
        if row.text_opt("courier_status")?.is_some_and(|s| FINAL.contains(&s.as_str())) {
            return Err(bad("This courier's trip has ended."));
        }
        let connection = connection(&mut c, owner, &addon).await?.ok_or_else(|| bad("The courier service is no longer connected."))?;
        (addon, courier, connection)
    };
    cancel(&addon, &connection, &courier).await.map_err(|problem| bad(format!("The courier could not be called off: {problem}")))?;
    let delivery = Delivery { id: courier, status: "cancelled", tracking: None };
    save(&st, owner, id, &delivery).await?;
    ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_rfc_4231() {
        // Test case 2 of RFC 4231.
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn stuart_states_follow_the_delivery_first() {
        assert_eq!(stuart::state("in_progress", "waiting_at_pickup"), "at_pickup");
        assert_eq!(stuart::state("searching", ""), "requested");
        assert_eq!(stuart::state("finished", ""), "delivered");
        assert_eq!(stuart::state("in_progress", "delivering"), "picked_up");
    }

    #[test]
    fn every_courier_state_is_known() {
        for status in ["created", "confirmed", "enroute_to_pickup", "arrived_at_pickup", "picked_up", "enroute_to_dropoff", "arrived_at_dropoff", "delivered", "cancelled"] {
            assert!(["requested", "assigned", "at_pickup", "picked_up", "delivered", "cancelled"].contains(&doordash::state(status)));
        }
    }
}
