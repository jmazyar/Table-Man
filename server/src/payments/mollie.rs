use super::*;

fn base() -> String {
    std::env::var("MOLLIE_API_BASE").unwrap_or_else(|_| "https://api.mollie.com".into()).trim_end_matches('/').to_string()
}

pub(crate) async fn call(key: &str, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, ApiError> {
    let mut request = client().request(method, format!("{}{path}", base())).bearer_auth(key);
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request
        .send()
        .await
        .map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, format!("Cannot reach Mollie. Check this computer's internet connection. ({e})")))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let message = body["detail"].as_str().or(body["title"].as_str()).unwrap_or("the request was refused");
        return Err(ApiError::new(StatusCode::BAD_GATEWAY, format!("Mollie: {message}")));
    }
    Ok(body)
}

/// Checks the key and returns the name of the website profile it belongs to.
pub async fn check_key(key: &str) -> Result<Option<String>, ApiError> {
    let profile = call(key, reqwest::Method::GET, "/v2/profiles/me", None)
        .await
        .map_err(|e| bad(format!("This key does not work for online payments. {}", e.detail)))?;
    Ok(profile["name"].as_str().map(str::to_string))
}

/// A payment page; `method` limits it to one payment method, such as ideal or twint.
/// Returns the payment id and the page's address.
pub async fn create_payment(key: &str, amount: i64, currency: &str, title: &str, return_url: &str, method: Option<&str>, reference: &str) -> Result<(String, String), ApiError> {
    let mut body = json!({
        "amount": {"currency": currency, "value": money(amount)},
        "description": title.chars().take(250).collect::<String>(),
        "redirectUrl": return_url,
        "cancelUrl": return_url,
        "metadata": {"tableman": reference},
    });
    if let Some(method) = method {
        body["method"] = json!(method);
    }
    let payment = call(key, reqwest::Method::POST, "/v2/payments", Some(body)).await?;
    match (payment["id"].as_str(), payment["_links"]["checkout"]["href"].as_str()) {
        (Some(id), Some(url)) => Ok((id.to_string(), url.to_string())),
        _ => Err(ApiError::new(StatusCode::BAD_GATEWAY, "Mollie did not return a payment page.")),
    }
}

pub async fn create(key: &str, amount: i64, currency: &str, title: &str, return_url: &str, order_id: i64) -> Result<(String, String), ApiError> {
    create_payment(key, amount, currency, title, return_url, None, &format!("order {order_id}")).await
}

pub async fn state(key: &str, id: &str) -> Result<PayState, ApiError> {
    let payment = call(key, reqwest::Method::GET, &format!("/v2/payments/{}", safe_reference(id)?), None).await?;
    Ok(match payment["status"].as_str().unwrap_or("") {
        "paid" => PayState::Paid,
        "canceled" | "expired" | "failed" => PayState::Expired,
        _ => PayState::Open,
    })
}

/// Cancels a payment nobody has paid yet. Mollie refuses for methods that cannot be cancelled.
pub async fn cancel(key: &str, id: &str) {
    if let Ok(id) = safe_reference(id) {
        let _ = call(key, reqwest::Method::DELETE, &format!("/v2/payments/{id}"), None).await;
    }
}
