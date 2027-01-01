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
