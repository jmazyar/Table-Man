use super::*;

fn explain(body: &Value) -> Option<&str> {
    body["message"].as_str()
}

fn request(token: &str, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
    client().request(method, format!("{}{path}", api_base("MERCADOPAGO_API_BASE", "https://api.mercadopago.com"))).bearer_auth(token)
}

/// Checks the access token and returns the account's nickname.
pub async fn check_key(token: &str) -> Result<Option<String>, ApiError> {
    let me = send_json("Mercado Pago", request(token, reqwest::Method::GET, "/users/me"), explain)
        .await
        .map_err(|e| bad(format!("This access token does not work. {}", e.detail)))?;
    Ok(me["nickname"].as_str().map(str::to_string))
}

/// Returns the payment page's address; the page can be paid for 30 minutes.
pub async fn create(token: &str, amount: i64, currency: &str, title: &str, return_url: &str, reference: &str) -> Result<String, ApiError> {
    let until = chrono::Utc::now() + chrono::Duration::minutes(30);
    let body = json!({
        "items": [{"title": title.chars().take(250).collect::<String>(), "quantity": 1, "unit_price": amount as f64 / 100.0, "currency_id": currency}],
        "back_urls": {"success": return_url, "failure": return_url, "pending": return_url},
        "external_reference": reference,
        "expires": true,
        "expiration_date_to": until.format("%Y-%m-%dT%H:%M:%S%.3f+00:00").to_string(),
    });
    let preference = send_json("Mercado Pago", request(token, reqwest::Method::POST, "/checkout/preferences").json(&body), explain).await?;
    preference["init_point"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| ApiError::new(StatusCode::BAD_GATEWAY, "Mercado Pago did not return a payment page."))
}

/// Paid once one of the page's payments is approved. A declined card can be tried again on
/// the same page, so it does not end the payment.
pub async fn state(token: &str, reference: &str) -> Result<PayState, ApiError> {
    let path = format!("/v1/payments/search?external_reference={}", safe_reference(reference)?);
    let found = send_json("Mercado Pago", request(token, reqwest::Method::GET, &path), explain).await?;
    let approved = found["results"].as_array().into_iter().flatten().any(|p| p["status"] == "approved");
    Ok(if approved { PayState::Paid } else { PayState::Open })
}
