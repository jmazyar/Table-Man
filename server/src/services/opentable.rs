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
