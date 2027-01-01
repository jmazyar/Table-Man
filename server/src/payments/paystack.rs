use super::*;

fn explain(body: &Value) -> Option<&str> {
    body["message"].as_str()
}

fn request(secret: &str, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
    client().request(method, format!("{}{path}", api_base("PAYSTACK_API_BASE", "https://api.paystack.co"))).bearer_auth(secret)
}

pub async fn check_key(secret: &str) -> Result<(), ApiError> {
    send_json("Paystack", request(secret, reqwest::Method::GET, "/transaction?perPage=1"), explain)
        .await
        .map(|_| ())
        .map_err(|e| bad(format!("This key does not work. {}", e.detail)))
}

/// Returns the payment page's address.
pub async fn create(secret: &str, amount: i64, currency: &str, return_url: &str, reference: &str, email: &str) -> Result<String, ApiError> {
    let body = json!({
        "amount": amount, "currency": currency, "email": email, "reference": reference,
        "callback_url": return_url, "metadata": {"cancel_action": return_url},
    });
    let answer = send_json("Paystack", request(secret, reqwest::Method::POST, "/transaction/initialize").json(&body), explain).await?;
    answer["data"]["authorization_url"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| ApiError::new(StatusCode::BAD_GATEWAY, "Paystack did not return a payment page."))
}

pub async fn state(secret: &str, reference: &str) -> Result<PayState, ApiError> {
    let path = format!("/transaction/verify/{}", safe_reference(reference)?);
    let answer = send_json("Paystack", request(secret, reqwest::Method::GET, &path), explain).await?;
    Ok(match answer["data"]["status"].as_str().unwrap_or("") {
        "success" => PayState::Paid,
        "reversed" => PayState::Expired,
        _ => PayState::Open,
    })
}
