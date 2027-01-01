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
