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
