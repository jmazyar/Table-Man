use super::*;

fn base(sandbox: bool) -> String {
    match std::env::var("PAYPAL_API_BASE") {
        Ok(base) => base.trim_end_matches('/').to_string(),
        Err(_) if sandbox => "https://api-m.sandbox.paypal.com".into(),
        Err(_) => "https://api-m.paypal.com".into(),
    }
}

fn unavailable(detail: String) -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, detail)
}

fn message(body: &Value) -> String {
    [&body["details"][0]["description"], &body["message"], &body["error_description"]]
        .iter()
        .find_map(|v| v.as_str())
        .unwrap_or("the request was refused")
        .to_string()
}

/// Tokens by app and key: token, expiry time.
fn tokens() -> &'static Mutex<HashMap<String, (String, i64)>> {
    static TOKENS: OnceLock<Mutex<HashMap<String, (String, i64)>>> = OnceLock::new();
    TOKENS.get_or_init(Default::default)
}

fn token_key(account: &Account) -> String {
    format!("{}:{}:{}", account.test_mode, account.client_id, sha256_hex(account.secret.as_bytes()))
}

/// A token for calls, from the ones kept or a new one.
async fn kept_token(account: &Account) -> Result<String, ApiError> {
    let key = token_key(account);
    let kept = tokens().lock().unwrap_or_else(|e| e.into_inner()).get(&key).filter(|(_, until)| *until > now_ms()).map(|(token, _)| token.clone());
    if let Some(token) = kept {
        return Ok(token);
    }
    let (token, seconds) = token_for(&account.client_id, &account.secret, account.test_mode).await?;
    // Kept until two minutes before PayPal's expiry (usually nine hours), at most an hour.
    let until = now_ms() + (seconds - 120).clamp(0, 3600) * 1000;
    let mut tokens = tokens().lock().unwrap_or_else(|e| e.into_inner());
    tokens.retain(|_, (_, until)| *until > now_ms());
    tokens.insert(key, (token.clone(), until));
    Ok(token)
}

async fn token(client_id: &str, secret: &str, sandbox: bool) -> Result<String, ApiError> {
    token_for(client_id, secret, sandbox).await.map(|(token, _)| token)
}

/// A new token and how many seconds it lasts.
async fn token_for(client_id: &str, secret: &str, sandbox: bool) -> Result<(String, i64), ApiError> {
    let response = client()
        .post(format!("{}/v1/oauth2/token", base(sandbox)))
        .basic_auth(client_id, Some(secret))
        .form(&[("grant_type", "client_credentials")])
        .send()
        .await
        .map_err(|e| unavailable(format!("Cannot reach PayPal. Check this computer's internet connection. ({e})")))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    match body["access_token"].as_str() {
        Some(token) if status.is_success() => Ok((token.to_string(), body["expires_in"].as_i64().unwrap_or(0))),
        _ => Err(unavailable(format!("PayPal: {}", message(&body)))),
    }
}

async fn call(account: &Account, method: reqwest::Method, path: &str, body: Option<Value>, request_id: Option<&str>) -> Result<Value, ApiError> {
    let token = kept_token(account).await?;
    let mut request = client().request(method, format!("{}{path}", base(account.test_mode))).bearer_auth(token);
    if let Some(body) = body {
        request = request.json(&body);
    }
    if let Some(id) = request_id {
        request = request.header("PayPal-Request-Id", id);
    }
    let response = request.send().await.map_err(|e| unavailable(format!("Cannot reach PayPal. Check this computer's internet connection. ({e})")))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if status == reqwest::StatusCode::UNAUTHORIZED {
        // The kept token was refused: the next call gets a new one.
        tokens().lock().unwrap_or_else(|e| e.into_inner()).remove(&token_key(account));
    }
    if !status.is_success() {
        return Err(unavailable(format!("PayPal: {}", message(&body))));
    }
    Ok(body)
}

/// Checks the client id and secret, first with live PayPal, then with the sandbox. Returns
/// whether they belong to the sandbox (test money).
pub async fn check_key(client_id: &str, secret: &str) -> Result<bool, ApiError> {
    if token(client_id, secret, false).await.is_ok() {
        return Ok(false);
    }
    token(client_id, secret, true)
        .await
        .map(|_| true)
        .map_err(|e| bad(format!("PayPal does not accept this client ID and secret. {}", e.detail)))
}

/// A PayPal page to approve the payment. Returns the PayPal order id and the page's address.
pub(crate) async fn create(account: &Account, amount: i64, currency: &str, title: &str, return_url: &str, order_id: i64) -> Result<(String, String), ApiError> {
    create_order(account, amount, currency, title, return_url, &format!("order-{order_id}")).await
}

pub(crate) async fn create_order(account: &Account, amount: i64, currency: &str, title: &str, return_url: &str, reference: &str) -> Result<(String, String), ApiError> {
    let body = json!({
        "intent": "CAPTURE",
        "purchase_units": [{
            "custom_id": reference,
            "description": title.chars().take(120).collect::<String>(),
            "amount": {"currency_code": currency, "value": money(amount)},
        }],
        "payment_source": {"paypal": {"experience_context": {
            "return_url": return_url, "cancel_url": return_url, "user_action": "PAY_NOW", "shipping_preference": "NO_SHIPPING",
        }}},
    });
    let order = call(account, reqwest::Method::POST, "/v2/checkout/orders", Some(body), Some(&format!("tableman-{reference}-{}", now_ms()))).await?;
    let link = order["links"].as_array().into_iter().flatten().find(|l| l["rel"] == "payer-action" || l["rel"] == "approve").and_then(|l| l["href"].as_str());
    match (order["id"].as_str(), link) {
        (Some(id), Some(url)) => Ok((id.to_string(), url.to_string())),
        _ => Err(unavailable("PayPal did not return a payment page.".into())),
    }
}

fn captured(order: &Value) -> Option<&str> {
    order["purchase_units"][0]["payments"]["captures"][0]["status"].as_str()
}

/// An approved payment is captured here, once: PayPal answers a repeated capture with the
/// same request id like the first one.
pub(crate) async fn state(account: &Account, id: &str) -> Result<PayState, ApiError> {
    let id = safe_reference(id)?;
    let mut order = call(account, reqwest::Method::GET, &format!("/v2/checkout/orders/{id}"), None, None).await?;
    if order["status"] == "APPROVED" {
        order = call(account, reqwest::Method::POST, &format!("/v2/checkout/orders/{id}/capture"), Some(json!({})), Some(&format!("tableman-capture-{id}"))).await?;
    }
    Ok(match (order["status"].as_str().unwrap_or(""), captured(&order)) {
        ("COMPLETED", Some("COMPLETED")) => PayState::Paid,
        ("COMPLETED", Some("DECLINED" | "FAILED")) | ("VOIDED", _) => PayState::Expired,
        _ => PayState::Open,
    })
}
