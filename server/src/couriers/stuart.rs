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
