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
