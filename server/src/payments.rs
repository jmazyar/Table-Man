//! Online payments. The owner connects the restaurant's own provider account (Stripe, Mollie,
//! PayPal, Razorpay, Mercado Pago or Paystack) with its secret key; one of them takes online
//! payments at a time. A guest who pays online gets an order "awaiting_payment" that the kitchen does not
//! see yet, pays on the provider's page and returns to the guest page. TableMan then asks the
//! provider whether the payment went through, so no webhook and no public address are needed for
//! the confirmation. Paid orders become "new"; unpaid ones are cancelled after `PAY_WITHIN_MS`.
//!
//! STRIPE_API_BASE, MOLLIE_API_BASE, PAYPAL_API_BASE, RAZORPAY_API_BASE, MERCADOPAGO_API_BASE and
//! PAYSTACK_API_BASE point the calls elsewhere, for the checks' stand-in server.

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

/// Stripe takes online payments and card readers; Mollie and PayPal online payments; SumUp card
/// readers (terminals.rs).
pub const PROVIDERS: [&str; 7] = ["stripe", "mollie", "paypal", "razorpay", "mercadopago", "paystack", "sumup"];
/// The providers that take online payments when guests order.
const ONLINE: [&str; 6] = ["stripe", "mollie", "paypal", "razorpay", "mercadopago", "paystack"];
/// SQL list of `ONLINE`.
const ONLINE_SQL: &str = "('stripe','mollie','paypal','razorpay','mercadopago','paystack')";
/// Unpaid online orders are cancelled after this long. Stripe's page expires a few minutes earlier.
const PAY_WITHIN_MS: i64 = 35 * 60 * 1000;

pub fn routes() -> Router<St> {
    Router::new()
        .route("/payments", get(settings))
        .route("/payments/attention", get(attention))
        .route("/payments/attention/{id}/resolve", axum::routing::post(resolve))
        .route("/payments/{provider}", put(connect).delete(disconnect))
}

/// Payments to give back: paid after the order was cancelled, paid twice, or more than the bill.
/// Every signed-in person sees them, so nobody misses one; a manager marks one handled.
async fn attention(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.restaurant_id;
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query(
        "SELECT id,order_id,table_number,provider,reference,kind,attention,refund,currency,updated_at FROM payments \
         WHERE owner_id=$1 AND attention IS NOT NULL AND resolved_at IS NULL ORDER BY updated_at",
    )
    .bind(owner)
    .fetch_all(&mut *c)
    .await?;
    let list = rows
        .iter()
        .map(|row| -> Result<Value, ApiError> {
            Ok(json!({
                "id": row.int("id")?, "order_id": row.int_opt("order_id")?, "table_number": row.int_opt("table_number")?,
                "provider": row.text("provider")?, "reference": row.text("reference")?, "kind": row.text("kind")?,
                "reason": row.text("attention")?, "refund": row.int("refund")?, "currency": row.text("currency")?, "at": row.int("updated_at")?,
            }))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(json!(list)))
}

async fn resolve(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    let changed = sqlx::query("UPDATE payments SET resolved_at=$1 WHERE id=$2 AND owner_id=$3 AND attention IS NOT NULL AND resolved_at IS NULL")
        .bind(now_ms())
        .bind(id)
        .bind(owner)
        .execute(&mut *c)
        .await?
        .rows_affected();
    if changed == 0 {
        return Err(not_found("Payment not found"));
    }
    ok()
}

pub(crate) fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(20)).build().unwrap_or_default())
}

/// Shows the kind of key (such as sk_test) and its last four characters, never the key itself.
pub(crate) fn key_hint(secret: &str) -> String {
    let prefix: Vec<&str> = secret.split('_').take(2).take_while(|part| (1..=4).contains(&part.len()) && part.chars().all(|c| c.is_ascii_lowercase())).collect();
    let end: String = secret.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    if prefix.is_empty() {
        format!("…{end}")
    } else {
        format!("{}_…{end}", prefix.join("_"))
    }
}

/// An amount in hundredths as the providers write it, such as 12.50. All of TableMan's currencies
/// have two decimals.
fn decimal(amount: i64) -> String {
    format!("{}.{:02}", amount / 100, amount % 100)
}

/// A new reference for a payment at the provider: letters and digits, which every provider takes.
pub(crate) fn new_reference() -> String {
    format!("tm{:x}{:08x}", now_ms(), rand::random::<u32>())
}

/// Base address of a provider's API, or the one in `variable` for the checks' stand-in.
fn api_base(variable: &str, default: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| default.into()).trim_end_matches('/').to_string()
}

/// Sends a request to a provider and returns its JSON answer, or the provider's own explanation.
async fn send_json(name: &str, request: reqwest::RequestBuilder, explain: fn(&Value) -> Option<&str>) -> Result<Value, ApiError> {
    let response = request
        .send()
        .await
        .map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, format!("Cannot reach {name}. Check this computer's internet connection. ({e})")))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let message = explain(&body).unwrap_or("the request was refused");
        return Err(ApiError::new(StatusCode::BAD_GATEWAY, format!("{name}: {message}")));
    }
    Ok(body)
}

/// Provider references are letters, digits, `_` and `-`; checked before they go into an address.
pub(crate) fn safe_reference(id: &str) -> Result<&str, ApiError> {
    if !id.is_empty() && id.len() <= 100 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        Ok(id)
    } else {
        Err(internal("unexpected payment reference"))
    }
}

/// Whether an open online payment has gone through.
pub enum PayState {
    Open,
    Paid,
    Expired,
}

fn secret_is_test(secret: &str) -> bool {
    secret.contains("_test_") || secret.starts_with("test_")
}

/// What is needed to call a provider about payments.
pub(crate) struct Account {
    pub provider: String,
    pub secret: String,
    /// PayPal: the client id. SumUp: the merchant code.
    pub client_id: String,
    pub test_mode: bool,
}

impl Account {
    pub(crate) fn from_row(row: &sqlx::any::AnyRow) -> Result<Self, ApiError> {
        Ok(Account {
            provider: row.text("provider")?,
            secret: row.text("secret")?,
            client_id: row.text_opt("merchant_code")?.unwrap_or_default(),
            // Stripe, SumUp and Mollie test keys say so; PayPal's sandbox is recorded on connecting.
            test_mode: row.flag("test_mode")? || secret_is_test(&row.text("secret")?),
        })
    }
}

async fn settings(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query("SELECT provider,secret,account_name,online_enabled,merchant_code,test_mode FROM payment_accounts WHERE owner_id=$1").bind(owner).fetch_all(&mut *c).await?;
    let mut list = Vec::new();
    for provider in PROVIDERS {
        let row = rows.iter().find(|row| row.text("provider").is_ok_and(|p| p == provider));
        list.push(match row {
            Some(row) => {
                let secret = row.text("secret")?;
                let test_mode = row.flag("test_mode")? || secret_is_test(&secret);
                let code = row.text_opt("merchant_code")?;
                json!({
                    "provider": provider, "connected": true, "key_hint": key_hint(&secret), "test_mode": test_mode,
                    "account_name": row.text_opt("account_name")?, "online_enabled": row.flag("online_enabled")?,
                    // PayPal keeps its client id here, which is shown shortened like a key.
                    "merchant_code": if provider == "paypal" || provider == "razorpay" { code.as_deref().map(key_hint) } else { code },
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
    /// PayPal and Razorpay: the app's client id or key id, which goes with its secret.
    client_id: Option<String>,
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
    let enabled = body.online_enabled.unwrap_or(true) && ONLINE.contains(&provider.as_str());
    let Some(key) = trim_to_none(&body.secret_key) else {
        if provider == "sumup" {
            return Err(bad("Enter the API key first."));
        }
        let _guard = st.lock.lock().await;
        let mut tx = st.db.begin().await?;
        let changed = sqlx::query("UPDATE payment_accounts SET online_enabled=$1 WHERE owner_id=$2 AND provider=$3")
            .bind(i64::from(enabled))
            .bind(owner)
            .bind(provider.as_str())
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if changed == 0 {
            return Err(bad("Enter the secret key first."));
        }
        only_online(&mut tx, owner, &provider, enabled).await?;
        tx.commit().await?;
        drop(_guard);
        return settings(State(st), user).await;
    };
    if key.len() > 300 {
        return Err(invalid());
    }
    // The key is checked with the provider first: (merchant code or client id, account name, test mode).
    let (code, name, test_mode) = match provider.as_str() {
        "sumup" => {
            if !key.starts_with("sup_sk_") {
                return Err(bad("Enter the API key from your SumUp dashboard: it starts with sup_sk_."));
            }
            let merchant = trim_to_none(&body.merchant_code).map(|m| m.to_ascii_uppercase()).unwrap_or_default();
            if merchant.is_empty() || merchant.len() > 20 || !merchant.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(bad("Enter your SumUp merchant code, such as MC0X0ABC. It is shown in your SumUp profile."));
            }
            sumup::check_key(&key, &merchant).await?;
            (Some(merchant), None, false)
        }
        "mollie" => {
            if !(key.starts_with("live_") || key.starts_with("test_")) {
                return Err(bad("Enter the API key from your Mollie dashboard: it starts with live_ or test_."));
            }
            (None, mollie::check_key(&key).await?, key.starts_with("test_"))
        }
        "paypal" => {
            let client_id = trim_to_none(&body.client_id).unwrap_or_default();
            if client_id.is_empty() || client_id.len() > 200 || !client_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(bad("Enter the client ID of your PayPal app. It is shown next to its secret."));
            }
            let sandbox = paypal::check_key(&client_id, &key).await?;
            (Some(client_id), None, sandbox)
        }
        "razorpay" => {
            let key_id = trim_to_none(&body.client_id).unwrap_or_default();
            if !key_id.starts_with("rzp_") || key_id.len() > 60 || !key_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(bad("Enter the key ID from your Razorpay dashboard: it starts with rzp_live_ or rzp_test_."));
            }
            razorpay::check_key(&key_id, &key).await?;
            let test = key_id.starts_with("rzp_test_");
            (Some(key_id), None, test)
        }
        "mercadopago" => {
            if !(key.starts_with("APP_USR-") || key.starts_with("TEST-")) {
                return Err(bad("Enter the access token from your Mercado Pago credentials: it starts with APP_USR- or TEST-."));
            }
            (None, mercadopago::check_key(&key).await?, key.starts_with("TEST-"))
        }
        "paystack" => {
            if !(key.starts_with("sk_live_") || key.starts_with("sk_test_")) {
                return Err(bad("Enter the secret key from your Paystack dashboard (Settings → API Keys): it starts with sk_live_ or sk_test_."));
            }
            paystack::check_key(&key).await?;
            (None, None, false)
        }
        _ => {
            if !(key.starts_with("sk_") || key.starts_with("rk_")) {
                return Err(bad("Enter the secret key from your Stripe dashboard: it starts with sk_ or rk_."));
            }
            (None, stripe::check_key(&key).await?, false)
        }
    };
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    sqlx::query("DELETE FROM payment_accounts WHERE owner_id=$1 AND provider=$2").bind(owner).bind(provider.as_str()).execute(&mut *tx).await?;
    let mut sql = Sql::new("INSERT INTO payment_accounts (owner_id,provider,secret,merchant_code,account_name,online_enabled,test_mode,created_at) VALUES (");
    sql.arg(owner).push(",").arg(provider.as_str()).push(",").arg(key).push(",").arg(code).push(",").arg(name);
    sql.push(",").arg(enabled).push(",").arg(test_mode).push(",").arg(now_ms()).push(")");
    sql.query().execute(&mut *tx).await?;
    only_online(&mut tx, owner, &provider, enabled).await?;
    tx.commit().await?;
    drop(_guard);
    settings(State(st), user).await
}

/// Guests pay online with one provider: turning one on turns the others off.
async fn only_online(tx: &mut Conn, owner: i64, provider: &str, enabled: bool) -> Result<(), ApiError> {
    if enabled {
        sqlx::query("UPDATE payment_accounts SET online_enabled=0 WHERE owner_id=$1 AND provider<>$2").bind(owner).bind(provider).execute(&mut *tx).await?;
    }
    Ok(())
}

async fn disconnect(State(st): State<St>, user: AuthUser, P(provider): P<String>) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    let mut c = st.db.acquire().await?;
    sqlx::query("DELETE FROM payment_accounts WHERE owner_id=$1 AND provider=$2").bind(owner).bind(provider.as_str()).execute(&mut *c).await?;
    ok()
}

/// Whether guests of this restaurant can pay online.
pub async fn online_available(c: &mut Conn, owner: i64) -> Result<bool, ApiError> {
    let currency: String = sqlx::query_scalar("SELECT currency FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    if WHOLE_UNITS.contains(&currency.as_str()) {
        return Ok(false);
    }
    let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM payment_accounts WHERE owner_id=$1 AND provider IN {ONLINE_SQL} AND online_enabled<>0"))
        .bind(owner)
        .fetch_one(&mut *c)
        .await?;
    Ok(count > 0)
}

/// Starts paying an order that awaits online payment; returns the provider's payment page.
pub async fn start(st: &St, owner: i64, order_id: i64, return_url: &str) -> Result<String, ApiError> {
    // The database connection is given back before calling the provider, which can take seconds.
    let (account, total, currency, title) = {
        let mut c = st.db.acquire().await?;
        let account = sqlx::query(&format!(
            "SELECT provider,secret,merchant_code,test_mode FROM payment_accounts WHERE owner_id=$1 AND provider IN {ONLINE_SQL} AND online_enabled<>0 ORDER BY provider"
        ))
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| bad("This restaurant does not take online payments."))?;
        let order = sqlx::query("SELECT o.total,o.currency,o.status,r.name,r.email FROM orders o JOIN owners r ON r.id=o.owner_id WHERE o.id=$1 AND o.owner_id=$2")
            .bind(order_id)
            .bind(owner)
            .fetch_optional(&mut *c)
            .await?
            .ok_or_else(|| not_found("Order not found"))?;
        if order.text("status")? != "awaiting_payment" {
            return Err(bad("This order does not need paying online."));
        }
        if WHOLE_UNITS.contains(&order.text("currency")?.as_str()) {
            return Err(bad("This restaurant does not take online payments."));
        }
        let title = format!("Order #{order_id} · {}", order.text("name")?);
        (Account::from_row(&account)?, order.int("total")?, order.text("currency")?, (title, order.text("email")?))
    };
    let (title, email) = title;
    let (reference, url) = match account.provider.as_str() {
        "mollie" => mollie::create(&account.secret, total, &currency, &title, return_url, order_id).await?,
        "paypal" => paypal::create(&account, total, &currency, &title, return_url, order_id).await?,
        "razorpay" | "mercadopago" | "paystack" => page(&account, total, &currency, &title, return_url, &email).await?,
        _ => {
            let session = stripe::create_session(&account.secret, total, &currency, &title, return_url, order_id).await?;
            (session.id, session.url)
        }
    };
    let now = now_ms();
    let mut c = st.db.acquire().await?;
    let mut sql = Sql::new("INSERT INTO payments (owner_id,order_id,provider,reference,amount,currency,created_at,updated_at) VALUES (");
    sql.arg(owner).push(",").arg(order_id).push(",").arg(account.provider).push(",").arg(reference).push(",").arg(total).push(",").arg(currency);
    sql.push(",").arg(now).push(",").arg(now).push(")");
    sql.query().execute(&mut *c).await?;
    Ok(url)
}

/// Asks the provider about the order's open payments; a completed one marks the order paid and
/// sends it to the kitchen.
pub async fn refresh_order(st: &St, order_id: i64) -> Result<(), ApiError> {
    let pending: Vec<(i64, String, Account)> = {
        let mut c = st.db.acquire().await?;
        let rows = sqlx::query(
            "SELECT p.id,p.reference,a.provider,a.secret,a.merchant_code,a.test_mode FROM payments p \
             JOIN payment_accounts a ON a.owner_id=p.owner_id AND a.provider=p.provider \
             WHERE p.order_id=$1 AND p.kind='online' AND p.status='pending'",
        )
        .bind(order_id)
        .fetch_all(&mut *c)
        .await?;
        rows.iter().map(|row| -> Result<_, ApiError> { Ok((row.int("id")?, row.text("reference")?, Account::from_row(row)?)) }).collect::<Result<_, _>>()?
    };
    for (payment, reference, account) in pending {
        let state = match account.provider.as_str() {
            "mollie" => mollie::state(&account.secret, &reference).await?,
            "paypal" => paypal::state(&account, &reference).await?,
            "stripe" => stripe::state(&account.secret, &reference).await?,
            _ => page_state(&account, &reference).await?,
        };
        match state {
            PayState::Paid => mark_paid(st, payment, order_id).await?,
            PayState::Expired => set_payment(st, payment, "expired").await?,
            PayState::Open => {}
        }
    }
    Ok(())
}

/// A payment page of Razorpay, Mercado Pago or Paystack, which all work alike: (reference, address).
/// Paystack needs an email address for its receipt: the restaurant's own.
pub(crate) async fn page(account: &Account, amount: i64, currency: &str, title: &str, return_url: &str, email: &str) -> Result<(String, String), ApiError> {
    let reference = new_reference();
    let url = match account.provider.as_str() {
        "razorpay" => return razorpay::create(account, amount, currency, title, return_url, &reference).await,
        "mercadopago" => mercadopago::create(&account.secret, amount, currency, title, return_url, &reference).await?,
        "paystack" => paystack::create(&account.secret, amount, currency, return_url, &reference, email).await?,
        _ => return Err(bad("Unknown payment provider")),
    };
    Ok((reference, url))
}

pub(crate) async fn page_state(account: &Account, reference: &str) -> Result<PayState, ApiError> {
    match account.provider.as_str() {
        "razorpay" => razorpay::state(account, reference).await,
        "mercadopago" => mercadopago::state(&account.secret, reference).await,
        "paystack" => paystack::state(&account.secret, reference).await,
        _ => Ok(PayState::Open),
    }
}

async fn set_payment(st: &St, payment: i64, status: &str) -> Result<(), ApiError> {
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE payments SET status=$1, updated_at=$2 WHERE id=$3 AND status='pending'").bind(status).bind(now_ms()).bind(payment).execute(&mut *c).await?;
    Ok(())
}

async fn mark_paid(st: &St, payment: i64, order_id: i64) -> Result<(), ApiError> {
    let now = now_ms();
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    // The guest's page and the sweep may both hear "paid" for the same payment: only the first counts.
    let changed = sqlx::query("UPDATE payments SET status='paid', updated_at=$1 WHERE id=$2 AND status='pending'").bind(now).bind(payment).execute(&mut *tx).await?.rows_affected();
    if changed == 0 {
        return Ok(());
    }
    let order = sqlx::query("SELECT status,payment_status FROM orders WHERE id=$1").bind(order_id).fetch_one(&mut *tx).await?;
    // A payment that arrives after the order was cancelled, or for an order that was already
    // paid, is shown on the dashboard until someone refunds it.
    let attention = if order.text("status")? == "cancelled" {
        Some("paid_after_cancel")
    } else if order.text("payment_status")? == "paid" {
        Some("paid_twice")
    } else {
        None
    };
    if let Some(reason) = attention {
        tracing::warn!("Order #{order_id}: payment {payment} needs a refund ({reason}).");
        sqlx::query("UPDATE payments SET attention=$1, refund=amount WHERE id=$2").bind(reason).bind(payment).execute(&mut *tx).await?;
        if reason == "paid_twice" {
            tx.commit().await?;
            return Ok(());
        }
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
}

/// Mollie: https://docs.mollie.com/reference/create-payment. The payment page offers the methods
/// turned on in the Mollie dashboard: cards, iDEAL, Bancontact, TWINT, Klarna, PayPal and more.
/// MOLLIE_API_BASE points it elsewhere, for the checks' stand-in server.
pub(crate) mod mollie {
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
            "amount": {"currency": currency, "value": decimal(amount)},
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
}

/// PayPal Orders: https://developer.paypal.com/docs/api/orders/v2. The guest approves the payment
/// on PayPal's page (with a PayPal account or a card); TableMan then captures it. The app's client
/// id and secret get a short-lived token for each call. PAYPAL_API_BASE points it elsewhere, for
/// the checks' stand-in server.
pub(crate) mod paypal {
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

    async fn token(client_id: &str, secret: &str, sandbox: bool) -> Result<String, ApiError> {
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
            Some(token) if status.is_success() => Ok(token.to_string()),
            _ => Err(unavailable(format!("PayPal: {}", message(&body)))),
        }
    }

    async fn call(account: &Account, method: reqwest::Method, path: &str, body: Option<Value>, request_id: Option<&str>) -> Result<Value, ApiError> {
        let token = token(&account.client_id, &account.secret, account.test_mode).await?;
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
                "amount": {"currency_code": currency, "value": decimal(amount)},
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
}

/// Razorpay Payment Links: https://razorpay.com/docs/api/payments/payment-links. The page takes
/// UPI (Google Pay, PhonePe, Paytm), cards, net banking and wallets. The key id and secret are
/// sent as HTTP basic authentication.
pub(crate) mod razorpay {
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
}

/// Mercado Pago Checkout Pro: https://www.mercadopago.com/developers/en/reference. The page takes
/// cards, Pix, account money and local methods; payments are found by their external reference.
pub(crate) mod mercadopago {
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
}

/// Paystack: https://paystack.com/docs/api/transaction. The page takes cards, bank transfers,
/// USSD and mobile money, by country.
pub(crate) mod paystack {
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
        assert_eq!(key_hint("test_dHar4XY7LxsDOtmnkVtjNVWXLSlXsM"), "test_…lXsM");
        assert_eq!(key_hint("EGnHDxD_qRPdaLdZz8iCr8N7_MzF-YHPTkjs6NKYQvQSBngp4PTTVWkPZRbL"), "…ZRbL");
        assert_eq!(key_hint("sup_sk_MvxmLOl0BFPv4vzJtqMSrjX8GgYQ8xuoN"), "sup_sk_…xuoN");
    }
}
