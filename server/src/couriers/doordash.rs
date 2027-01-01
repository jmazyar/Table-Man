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
