//! Online payments. The owner connects the restaurant's own provider account (Stripe first) with
//! its secret key. A guest who pays online gets an order "awaiting_payment" that the kitchen does not
//! see yet, pays on the provider's page and returns to the guest page. TableMan then asks the
//! provider whether the payment went through, so no webhook and no public address are needed for
//! the confirmation. Paid orders become "new"; unpaid ones are cancelled after `PAY_WITHIN_MS`.
//!
//! STRIPE_API_BASE points the Stripe calls elsewhere, for the checks' stand-in server.

use std::{sync::OnceLock, time::Duration};

use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

/// Stripe takes online payments and card readers; SumUp takes card readers (terminals.rs).
pub const PROVIDERS: [&str; 2] = ["stripe", "sumup"];
/// Unpaid online orders are cancelled after this long. Stripe's page expires a few minutes earlier.
const PAY_WITHIN_MS: i64 = 35 * 60 * 1000;

pub fn routes() -> Router<St> {
    Router::new().route("/payments", get(settings)).route("/payments/{provider}", put(connect).delete(disconnect))
}

pub(crate) fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(20)).build().unwrap_or_default())
}

/// Shows the start and the last four characters of a key, never the key itself.
pub(crate) fn key_hint(secret: &str) -> String {
    let prefix: String = secret.split('_').take(2).collect::<Vec<_>>().join("_");
    let end: String = secret.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{prefix}_…{end}")
}

async fn settings(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query("SELECT provider,secret,account_name,online_enabled,merchant_code FROM payment_accounts WHERE owner_id=$1").bind(owner).fetch_all(&mut *c).await?;
    let mut list = Vec::new();
    for provider in PROVIDERS {
        let row = rows.iter().find(|row| row.text("provider").is_ok_and(|p| p == provider));
        list.push(match row {
            Some(row) => {
                let secret = row.text("secret")?;
                json!({
                    "provider": provider, "connected": true, "key_hint": key_hint(&secret), "test_mode": secret.contains("_test_"),
                    "account_name": row.text_opt("account_name")?, "online_enabled": row.flag("online_enabled")?,
                    "merchant_code": row.text_opt("merchant_code")?,
                })
            }
            None => json!({"provider": provider, "connected": false, "online_enabled": false}),
        });
    }
    Ok(Json(json!({"providers": list})))
}

#[derive(Deserialize)]
struct Connect {
    secret_key: Option<String>,
    /// SumUp only: the merchant code shown in the SumUp dashboard.
    merchant_code: Option<String>,
    #[serde(default, deserialize_with = "de::flag")]
    online_enabled: Option<bool>,
}

/// Connects a provider account with a new key (checked with the provider first), or switches
/// online payment on or off for the account already connected.
async fn connect(State(st): State<St>, user: AuthUser, P(provider): P<String>, Body(body): Body<Connect>) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    if !PROVIDERS.contains(&provider.as_str()) {
        return Err(not_found("Unknown payment provider"));
    }
    let enabled = body.online_enabled.unwrap_or(true);
    match trim_to_none(&body.secret_key) {
        Some(key) if provider == "sumup" => {
            if key.len() > 300 || !key.starts_with("sup_sk_") {
                return Err(bad("Enter the API key from your SumUp dashboard: it starts with sup_sk_."));
            }
            let merchant = trim_to_none(&body.merchant_code).map(|m| m.to_ascii_uppercase()).unwrap_or_default();
            if merchant.is_empty() || merchant.len() > 20 || !merchant.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(bad("Enter your SumUp merchant code, such as MC0X0ABC. It is shown in your SumUp profile."));
            }
            sumup::check_key(&key, &merchant).await?;
            let _guard = st.lock.lock().await;
            let mut tx = st.db.begin().await?;
            sqlx::query("DELETE FROM payment_accounts WHERE owner_id=$1 AND provider='sumup'").bind(owner).execute(&mut *tx).await?;
            // SumUp is used for card readers only here, never for online payment.
            let mut sql = Sql::new("INSERT INTO payment_accounts (owner_id,provider,secret,merchant_code,online_enabled,created_at) VALUES (");
            sql.arg(owner).push(",'sumup',").arg(key).push(",").arg(merchant).push(",0,").arg(now_ms()).push(")");
            sql.query().execute(&mut *tx).await?;
            tx.commit().await?;
        }
        Some(key) => {
            if key.len() > 300 || !(key.starts_with("sk_") || key.starts_with("rk_")) {
                return Err(bad("Enter the secret key from your Stripe dashboard: it starts with sk_ or rk_."));
            }
            let name = stripe::check_key(&key).await?;
            let _guard = st.lock.lock().await;
            let mut tx = st.db.begin().await?;
            sqlx::query("DELETE FROM payment_accounts WHERE owner_id=$1 AND provider=$2").bind(owner).bind(provider.as_str()).execute(&mut *tx).await?;
            let mut sql = Sql::new("INSERT INTO payment_accounts (owner_id,provider,secret,account_name,online_enabled,created_at) VALUES (");
            sql.arg(owner).push(",").arg(provider.as_str()).push(",").arg(key).push(",").arg(name).push(",").arg(enabled).push(",").arg(now_ms()).push(")");
            sql.query().execute(&mut *tx).await?;
            tx.commit().await?;
        }
        None if provider == "sumup" => return Err(bad("Enter the API key first.")),
        None => {
            let mut c = st.db.acquire().await?;
            let changed = sqlx::query("UPDATE payment_accounts SET online_enabled=$1 WHERE owner_id=$2 AND provider=$3")
                .bind(i64::from(enabled))
                .bind(owner)
                .bind(provider.as_str())
                .execute(&mut *c)
                .await?
                .rows_affected();
            if changed == 0 {
                return Err(bad("Enter the secret key first."));
            }
        }
    }
    settings(State(st), user).await
}

async fn disconnect(State(st): State<St>, user: AuthUser, P(provider): P<String>) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    let mut c = st.db.acquire().await?;
    sqlx::query("DELETE FROM payment_accounts WHERE owner_id=$1 AND provider=$2").bind(owner).bind(provider.as_str()).execute(&mut *c).await?;
    ok()
}

/// Whether guests of this restaurant can pay online.
pub async fn online_available(c: &mut Conn, owner: i64) -> Result<bool, ApiError> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM payment_accounts WHERE owner_id=$1 AND provider='stripe' AND online_enabled<>0").bind(owner).fetch_one(&mut *c).await?;
    Ok(count > 0)
}

/// Starts paying an order that awaits online payment; returns the provider's payment page.
pub async fn start(st: &St, owner: i64, order_id: i64, return_url: &str) -> Result<String, ApiError> {
    // The database connection is given back before calling the provider, which can take seconds.
    let (secret, provider, total, currency, title) = {
        let mut c = st.db.acquire().await?;
        let account = sqlx::query("SELECT provider,secret FROM payment_accounts WHERE owner_id=$1 AND provider='stripe' AND online_enabled<>0")
            .bind(owner)
            .fetch_optional(&mut *c)
            .await?
            .ok_or_else(|| bad("This restaurant does not take online payments."))?;
        let order = sqlx::query("SELECT o.total,o.currency,o.status,r.name FROM orders o JOIN owners r ON r.id=o.owner_id WHERE o.id=$1 AND o.owner_id=$2")
            .bind(order_id)
            .bind(owner)
            .fetch_optional(&mut *c)
            .await?
            .ok_or_else(|| not_found("Order not found"))?;
        if order.text("status")? != "awaiting_payment" {
            return Err(bad("This order does not need paying online."));
        }
        let title = format!("Order #{order_id} · {}", order.text("name")?);
        (account.text("secret")?, account.text("provider")?, order.int("total")?, order.text("currency")?, title)
    };
    let session = stripe::create_session(&secret, total, &currency, &title, return_url, order_id).await?;
    let now = now_ms();
    let mut c = st.db.acquire().await?;
    let mut sql = Sql::new("INSERT INTO payments (owner_id,order_id,provider,reference,amount,currency,created_at,updated_at) VALUES (");
    sql.arg(owner).push(",").arg(order_id).push(",").arg(provider).push(",").arg(session.id).push(",").arg(total).push(",").arg(currency);
    sql.push(",").arg(now).push(",").arg(now).push(")");
    sql.query().execute(&mut *c).await?;
    Ok(session.url)
}

/// Asks the provider about the order's open payments; a completed one marks the order paid and
/// sends it to the kitchen.
pub async fn refresh_order(st: &St, order_id: i64) -> Result<(), ApiError> {
    let pending: Vec<(i64, String, String)> = {
        let mut c = st.db.acquire().await?;
        let rows = sqlx::query(
            "SELECT p.id,p.reference,a.secret FROM payments p JOIN payment_accounts a ON a.owner_id=p.owner_id AND a.provider=p.provider \
             WHERE p.order_id=$1 AND p.kind='online' AND p.status='pending'",
        )
        .bind(order_id)
        .fetch_all(&mut *c)
        .await?;
        rows.iter().map(|row| -> Result<_, ApiError> { Ok((row.int("id")?, row.text("reference")?, row.text("secret")?)) }).collect::<Result<_, _>>()?
    };
    for (payment, reference, secret) in pending {
        match stripe::state(&secret, &reference).await? {
            stripe::State::Paid => mark_paid(st, payment, order_id).await?,
            stripe::State::Expired => set_payment(st, payment, "expired").await?,
            stripe::State::Open => {}
        }
    }
    Ok(())
}

async fn set_payment(st: &St, payment: i64, status: &str) -> Result<(), ApiError> {
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE payments SET status=$1, updated_at=$2 WHERE id=$3").bind(status).bind(now_ms()).bind(payment).execute(&mut *c).await?;
    Ok(())
}

async fn mark_paid(st: &St, payment: i64, order_id: i64) -> Result<(), ApiError> {
    let now = now_ms();
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE payments SET status='paid', updated_at=$1 WHERE id=$2").bind(now).bind(payment).execute(&mut *tx).await?;
    let status: String = sqlx::query_scalar("SELECT status FROM orders WHERE id=$1").bind(order_id).fetch_one(&mut *tx).await?;
    if status == "cancelled" {
        tracing::warn!("Order #{order_id} was paid online after it was cancelled for not being paid in time. Refund it in the provider's dashboard.");
    }
    sqlx::query(
        "UPDATE orders SET status=CASE WHEN status='awaiting_payment' THEN 'new' ELSE status END, \
         payment_status='paid', payment_method='online', paid_at=$1, updated_at=$1 WHERE id=$2",
    )
    .bind(now)
    .bind(order_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Checks open payments every 20 seconds, in case a guest paid but did not come back to the page,
/// and cancels online orders left unpaid.
pub async fn watch(st: St) {
    loop {
        if let Err(error) = sweep(&st).await {
            tracing::warn!("Checking online payments failed: {}", error.detail);
        }
        if let Err(error) = crate::terminals::sweep(&st).await {
            tracing::warn!("Checking card reader payments failed: {}", error.detail);
        }
        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}

async fn sweep(st: &St) -> Result<(), ApiError> {
    let now = now_ms();
    let orders: Vec<i64> = {
        let mut c = st.db.acquire().await?;
        sqlx::query_scalar("SELECT DISTINCT order_id FROM payments WHERE kind='online' AND status='pending' AND order_id IS NOT NULL AND created_at >= $1")
            .bind(now - 2 * PAY_WITHIN_MS)
            .fetch_all(&mut *c)
            .await?
    };
    for order in orders {
        if let Err(error) = refresh_order(st, order).await {
            tracing::warn!("Could not check the payment of order #{order}: {}", error.detail);
        }
    }
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE orders SET status='cancelled', updated_at=$1 WHERE status='awaiting_payment' AND created_at < $2")
        .bind(now)
        .bind(now - PAY_WITHIN_MS)
        .execute(&mut *c)
        .await?;
    sqlx::query("UPDATE payments SET status='expired', updated_at=$1 WHERE kind='online' AND status='pending' AND created_at < $2")
        .bind(now)
        .bind(now - 2 * PAY_WITHIN_MS)
        .execute(&mut *c)
        .await?;
    Ok(())
}

/// Stripe Checkout: https://docs.stripe.com/api/checkout/sessions. The payment page offers the
/// methods the restaurant turned on in its Stripe dashboard: cards, Apple Pay, Google Pay, and
/// local ones such as WeChat Pay, Alipay, iDEAL, Bancontact, BLIK or Klarna.
pub(crate) mod stripe {
    use super::*;

    pub struct Session {
        pub id: String,
        pub url: String,
    }

    pub enum State {
        Open,
        Paid,
        Expired,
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
        let expires = now_ms() / 1000 + 31 * 60; // Stripe needs at least 30 minutes
        let form = [
            ("mode", "payment".to_string()),
            ("line_items[0][quantity]", "1".to_string()),
            ("line_items[0][price_data][currency]", currency.to_lowercase()),
            ("line_items[0][price_data][unit_amount]", amount.to_string()),
            ("line_items[0][price_data][product_data][name]", title.to_string()),
            ("success_url", return_url.to_string()),
            ("cancel_url", return_url.to_string()),
            ("metadata[tableman_order]", order_id.to_string()),
            ("expires_at", expires.to_string()),
        ];
        let body = call(secret, "/v1/checkout/sessions", Some(&form[..])).await?;
        match (body["id"].as_str(), body["url"].as_str()) {
            (Some(id), Some(url)) => Ok(Session { id: id.to_string(), url: url.to_string() }),
            _ => Err(unavailable("Stripe did not return a payment page.".into())),
        }
    }

    pub async fn state(secret: &str, id: &str) -> Result<State, ApiError> {
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(internal("unexpected payment reference"));
        }
        let body = call(secret, &format!("/v1/checkout/sessions/{id}"), None).await?;
        Ok(if body["payment_status"] == "paid" {
            State::Paid
        } else if body["status"] == "expired" {
            State::Expired
        } else {
            State::Open
        })
    }
}

/// SumUp's API: https://developer.sumup.com/api. Used for SumUp Solo card readers (terminals.rs).
/// SUMUP_API_BASE points it elsewhere, for the checks' stand-in server.
pub(crate) mod sumup {
    use super::*;

    fn base() -> String {
        std::env::var("SUMUP_API_BASE").unwrap_or_else(|_| "https://api.sumup.com".into()).trim_end_matches('/').to_string()
    }

    /// Calls SumUp with a JSON body, or without one. `Ok(None)` is a "not found" answer.
    pub(crate) async fn call(key: &str, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Option<Value>, ApiError> {
        let mut request = client().request(method, format!("{}{path}", base())).bearer_auth(key);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request
            .send()
            .await
            .map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, format!("Cannot reach SumUp. Check this computer's internet connection. ({e})")))?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(ApiError::new(StatusCode::BAD_GATEWAY, format!("SumUp: {}", message(&body))));
        }
        Ok(Some(body))
    }

    /// SumUp's explanation in an error answer, which comes in a few shapes.
    fn message(body: &Value) -> String {
        let errors = &body["errors"];
        [&body["message"], &body["detail"], &errors["detail"], &body["error_message"]]
            .iter()
            .find_map(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| errors.as_object().and_then(|e| e.iter().next()).map(|(field, problem)| format!("{field} {}", problem[0].as_str().unwrap_or("is invalid"))))
            .unwrap_or_else(|| "the request was refused".into())
    }

    /// Checks that the key works for this merchant's card readers.
    pub async fn check_key(key: &str, merchant: &str) -> Result<(), ApiError> {
        match call(key, reqwest::Method::GET, &format!("/v0.1/merchants/{merchant}/readers"), None).await {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(bad("SumUp does not know this merchant code. Check it in your SumUp profile.")),
            Err(error) => Err(bad(format!("This key does not work for card readers. {}", error.detail))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::key_hint;

    #[test]
    fn keys_are_never_shown_whole() {
        assert_eq!(key_hint("sk_test_51Abcdefghijklmnop1234"), "sk_test_…1234");
        assert_eq!(key_hint("rk_live_xyz9876"), "rk_live_…9876");
    }
}
