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
