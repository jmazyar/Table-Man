use super::*;

pub struct Session {
    pub id: String,
    pub url: String,
}

fn base() -> String {
    std::env::var("STRIPE_API_BASE").unwrap_or_else(|_| "https://api.stripe.com".into()).trim_end_matches('/').to_string()
}

fn unavailable(detail: String) -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, detail)
}

pub(crate) async fn call(secret: &str, path: &str, form: Option<&[(&str, String)]>) -> Result<Value, ApiError> {
    let url = format!("{}{path}", base());
    let request = match form {
        Some(form) => client().post(url).form(form),
        None => client().get(url),
    };
    let response = request
        .bearer_auth(secret)
        .send()
        .await
        .map_err(|e| unavailable(format!("Cannot reach Stripe. Check this computer's internet connection. ({e})")))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let message = body["error"]["message"].as_str().unwrap_or("the request was refused");
        return Err(unavailable(format!("Stripe: {message}")));
    }
    Ok(body)
}

/// Checks that the key works for Checkout, and returns the account's name when the key may read it.
pub async fn check_key(secret: &str) -> Result<Option<String>, ApiError> {
    call(secret, "/v1/checkout/sessions?limit=1", None)
        .await
        .map_err(|e| bad(format!("This key does not work for online payments. {}", e.detail)))?;
    let account = call(secret, "/v1/account", None).await.ok();
    Ok(account.and_then(|a| {
        a["settings"]["dashboard"]["display_name"].as_str().or(a["business_profile"]["name"].as_str()).map(str::to_string)
    }))
}

/// A payment page for `amount` hundredths of `currency` (all of TableMan's currencies have two
/// decimals at Stripe). The guest comes back to `return_url` whether they pay or not.
pub async fn create_session(secret: &str, amount: i64, currency: &str, title: &str, return_url: &str, order_id: i64) -> Result<Session, ApiError> {
    page(secret, amount, currency, title, return_url, None, ("metadata[tableman_order]", order_id.to_string())).await
}

/// A payment page; `method` limits it to one payment method, such as alipay or twint.
pub async fn page(secret: &str, amount: i64, currency: &str, title: &str, return_url: &str, method: Option<&str>, tag: (&str, String)) -> Result<Session, ApiError> {
    let expires = now_ms() / 1000 + 31 * 60; // Stripe needs at least 30 minutes
    let mut form = vec![
        ("mode", "payment".to_string()),
        ("line_items[0][quantity]", "1".to_string()),
        ("line_items[0][price_data][currency]", currency.to_lowercase()),
        ("line_items[0][price_data][unit_amount]", amount.to_string()),
        ("line_items[0][price_data][product_data][name]", title.to_string()),
        ("success_url", return_url.to_string()),
        ("cancel_url", return_url.to_string()),
        tag,
        ("expires_at", expires.to_string()),
    ];
    if let Some(method) = method {
        form.push(("payment_method_types[0]", method.to_string()));
    }
    let body = call(secret, "/v1/checkout/sessions", Some(&form[..])).await?;
    match (body["id"].as_str(), body["url"].as_str()) {
        (Some(id), Some(url)) => Ok(Session { id: id.to_string(), url: url.to_string() }),
        _ => Err(unavailable("Stripe did not return a payment page.".into())),
    }
}

pub async fn state(secret: &str, id: &str) -> Result<PayState, ApiError> {
    let body = call(secret, &format!("/v1/checkout/sessions/{}", safe_reference(id)?), None).await?;
    Ok(if body["payment_status"] == "paid" {
        PayState::Paid
    } else if body["status"] == "expired" {
        PayState::Expired
    } else {
        PayState::Open
    })
}
