use super::*;

fn explain(body: &Value) -> Option<&str> {
    body["error"]["description"].as_str()
}

fn request(account_id: &str, secret: &str, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
    client().request(method, format!("{}{path}", api_base("RAZORPAY_API_BASE", "https://api.razorpay.com"))).basic_auth(account_id, Some(secret))
}

pub async fn check_key(key_id: &str, secret: &str) -> Result<(), ApiError> {
    send_json("Razorpay", request(key_id, secret, reqwest::Method::GET, "/v1/payments?count=1"), explain)
        .await
        .map(|_| ())
        .map_err(|e| bad(format!("Razorpay does not accept this key ID and secret. {}", e.detail)))
}

/// Returns the payment link's id and address.
pub(crate) async fn create(account: &Account, amount: i64, currency: &str, title: &str, return_url: &str, reference: &str) -> Result<(String, String), ApiError> {
    let body = json!({
        "amount": amount, "currency": currency, "accept_partial": false,
        "description": title.chars().take(250).collect::<String>(),
        "reference_id": reference, "callback_url": return_url, "callback_method": "get",
        "expire_by": now_ms() / 1000 + 31 * 60,
        "notify": {"sms": false, "email": false}, "reminder_enable": false,
    });
    let link = send_json("Razorpay", request(&account.client_id, &account.secret, reqwest::Method::POST, "/v1/payment_links").json(&body), explain).await?;
    match (link["id"].as_str(), link["short_url"].as_str()) {
        (Some(id), Some(url)) => Ok((id.to_string(), url.to_string())),
        _ => Err(ApiError::new(StatusCode::BAD_GATEWAY, "Razorpay did not return a payment page.")),
    }
}

pub(crate) async fn state(account: &Account, id: &str) -> Result<PayState, ApiError> {
    let path = format!("/v1/payment_links/{}", safe_reference(id)?);
    let link = send_json("Razorpay", request(&account.client_id, &account.secret, reqwest::Method::GET, &path), explain).await?;
    Ok(match link["status"].as_str().unwrap_or("") {
        "paid" => PayState::Paid,
        "cancelled" | "expired" => PayState::Expired,
        _ => PayState::Open,
    })
}

pub(crate) async fn cancel(account: &Account, id: &str) {
    if let Ok(id) = safe_reference(id) {
        let path = format!("/v1/payment_links/{id}/cancel");
        let _ = send_json("Razorpay", request(&account.client_id, &account.secret, reqwest::Method::POST, &path), explain).await;
    }
}
