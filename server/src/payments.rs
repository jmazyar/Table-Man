//! Online payments. The owner connects the restaurant's own provider account (Stripe, Mollie,
//! PayPal, Razorpay, Mercado Pago or Paystack) with its secret key; one of them takes online
//! payments at a time. A guest who pays online gets an order "awaiting_payment" that the kitchen does not
//! see yet, pays on the provider's page and returns to the guest page. TableMan then asks the
//! provider whether the payment went through, so no webhook and no public address are needed for
//! the confirmation. Paid orders become "new"; unpaid ones are cancelled after `PAY_WITHIN_MS`.
//!
//! STRIPE_API_BASE, MOLLIE_API_BASE, PAYPAL_API_BASE, RAZORPAY_API_BASE, MERCADOPAGO_API_BASE and
//! PAYSTACK_API_BASE point the calls elsewhere, for the checks' stand-in server.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};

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
/// One payment is checked with its provider at most this often, however often pages ask.
const CHECK_EVERY_MS: i64 = 5_000;
/// Payments given up by the sweep whose page may still be paid are checked this long after,
const LATE_FOR_MS: i64 = 24 * 60 * 60 * 1000;
/// this often.
const LATE_EVERY_MS: i64 = 10 * 60 * 1000;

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

/// Whether a payment is due for a check with its provider; if so, it counts as checked now. The
/// guest's receipt and order pages and the staff screens ask every few seconds, without signing in.
/// The checks' stand-in providers run on the same computer and answer at once: they are asked
/// every time, so a payment made a moment ago is seen at the next look, as a test expects.
pub(crate) fn due(payment: i64) -> bool {
    static STAND_IN: OnceLock<bool> = OnceLock::new();
    if *STAND_IN.get_or_init(|| std::env::var_os("STRIPE_STAND_IN").is_some()) {
        return true;
    }
    static CHECKED: OnceLock<Mutex<HashMap<i64, i64>>> = OnceLock::new();
    let now = now_ms();
    let mut checked = CHECKED.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if checked.get(&payment).is_some_and(|at| now - at < CHECK_EVERY_MS) {
        return false;
    }
    // Old entries are dropped, so the list stays short.
    checked.retain(|_, at| now - *at < 60_000);
    checked.insert(payment, now);
    true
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
        if !due(payment) {
            continue;
        }
        match state(&account, &reference).await? {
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

/// The state of an online payment at its provider.
async fn state(account: &Account, reference: &str) -> Result<PayState, ApiError> {
    match account.provider.as_str() {
        "mollie" => mollie::state(&account.secret, reference).await,
        "paypal" => paypal::state(account, reference).await,
        "stripe" => stripe::state(&account.secret, reference).await,
        _ => page_state(account, reference).await,
    }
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
    // An expired one is paid late (sweep_late): the order was cancelled, so it is shown for a refund.
    let changed = sqlx::query("UPDATE payments SET status='paid', updated_at=$1 WHERE id=$2 AND status IN ('pending','expired')").bind(now).bind(payment).execute(&mut *tx).await?.rows_affected();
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
    sqlx::query("UPDATE orders SET status='cancelled', updated_at=$1 WHERE status='awaiting_payment' AND payment_status='unpaid' AND created_at < $2")
        .bind(now)
        .bind(now - PAY_WITHIN_MS)
        .execute(&mut *c)
        .await?;
    drop(c);
    close_stale(st, now).await?;
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE payments SET status='expired', updated_at=$1 WHERE kind='online' AND status='pending' AND created_at < $2")
        .bind(now)
        .bind(now - 2 * PAY_WITHIN_MS)
        .execute(&mut *c)
        .await?;
    drop(c);
    sweep_late(st, now).await
}

/// Payments and their accounts, from a query with two numbers that selects p.id, p.order_id,
/// p.reference and the account's columns.
async fn with_accounts(st: &St, query: &str, first: i64, second: i64) -> Result<Vec<(i64, i64, String, Account)>, ApiError> {
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query(query).bind(first).bind(second).fetch_all(&mut *c).await?;
    rows.iter()
        .map(|row| -> Result<_, ApiError> { Ok((row.int("id")?, row.int("order_id")?, row.text("reference")?, Account::from_row(row)?)) })
        .collect()
}

/// Before the sweep gives up a payment, its page is closed where the provider allows it (some
/// methods, such as a Mollie bank transfer, stay payable for days) and checked once more, so a
/// guest who paid meanwhile is recorded. Stripe, Razorpay and Mercado Pago pages have expired by now.
async fn close_stale(st: &St, now: i64) -> Result<(), ApiError> {
    let stale = with_accounts(
        st,
        "SELECT p.id,p.order_id,p.reference,a.provider,a.secret,a.merchant_code,a.test_mode FROM payments p \
         JOIN payment_accounts a ON a.owner_id=p.owner_id AND a.provider=p.provider \
         WHERE p.kind='online' AND p.status='pending' AND p.order_id IS NOT NULL AND p.created_at >= $1 AND p.created_at < $2",
        now - 2 * PAY_WITHIN_MS - LATE_FOR_MS,
        now - 2 * PAY_WITHIN_MS,
    )
    .await?;
    for (payment, order, reference, account) in stale {
        match account.provider.as_str() {
            "mollie" => mollie::cancel(&account.secret, &reference).await,
            "razorpay" => razorpay::cancel(&account, &reference).await,
            _ => {}
        }
        match state(&account, &reference).await {
            Ok(PayState::Paid) => mark_paid(st, payment, order).await?,
            // Closed for good: not asked again later (sweep_late).
            Ok(PayState::Expired) => {
                let mut c = st.db.acquire().await?;
                sqlx::query("UPDATE payments SET status='expired', message='closed', updated_at=$1 WHERE id=$2 AND status='pending'")
                    .bind(now)
                    .bind(payment)
                    .execute(&mut *c)
                    .await?;
            }
            Ok(PayState::Open) => {}
            Err(error) => tracing::warn!("Could not check the payment of order #{order}: {}", error.detail),
        }
    }
    Ok(())
}

/// Mollie, Mercado Pago and Paystack payments can still go through after the sweep gave them up
/// (a bank transfer, a page that cannot be closed). They are checked every ten minutes for a day;
/// one paid is recorded and shown for a refund, as its order was cancelled. PayPal takes no money
/// until TableMan captures it, so it is not asked again.
async fn sweep_late(st: &St, now: i64) -> Result<(), ApiError> {
    static LAST: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    let last = LAST.load(std::sync::atomic::Ordering::Relaxed);
    if now - last < LATE_EVERY_MS {
        return Ok(());
    }
    LAST.store(now, std::sync::atomic::Ordering::Relaxed);
    // Given up by the sweep: expired long after it was made, not told "expired" by the provider.
    let late = with_accounts(
        st,
        "SELECT p.id,p.order_id,p.reference,a.provider,a.secret,a.merchant_code,a.test_mode FROM payments p \
         JOIN payment_accounts a ON a.owner_id=p.owner_id AND a.provider=p.provider \
         WHERE p.kind='online' AND p.status='expired' AND p.order_id IS NOT NULL AND p.provider IN ('mollie','mercadopago','paystack') \
         AND p.message IS NULL AND p.created_at >= $1 AND p.updated_at >= p.created_at + $2",
        now - LATE_FOR_MS,
        2 * PAY_WITHIN_MS,
    )
    .await?;
    for (payment, order, reference, account) in late {
        match state(&account, &reference).await {
            Ok(PayState::Paid) => mark_paid(st, payment, order).await?,
            Ok(_) => {}
            Err(error) => tracing::warn!("Could not check the late payment of order #{order}: {}", error.detail),
        }
    }
    Ok(())
}

/// Stripe Checkout: https://docs.stripe.com/api/checkout/sessions. The payment page offers the
/// methods the restaurant turned on in its Stripe dashboard: cards, Apple Pay, Google Pay, and
/// local ones such as WeChat Pay, Alipay, iDEAL, Bancontact, BLIK or Klarna.
pub(crate) mod stripe;

/// Mollie: https://docs.mollie.com/reference/create-payment. The payment page offers the methods
/// turned on in the Mollie dashboard: cards, iDEAL, Bancontact, TWINT, Klarna, PayPal and more.
/// MOLLIE_API_BASE points it elsewhere, for the checks' stand-in server.
pub(crate) mod mollie;

/// PayPal Orders: https://developer.paypal.com/docs/api/orders/v2. The guest approves the payment
/// on PayPal's page (with a PayPal account or a card); TableMan then captures it. The app's client
/// id and secret get a short-lived token, kept until shortly before it expires. PAYPAL_API_BASE
/// points it elsewhere, for the checks' stand-in server.
pub(crate) mod paypal;

/// Razorpay Payment Links: https://razorpay.com/docs/api/payments/payment-links. The page takes
/// UPI (Google Pay, PhonePe, Paytm), cards, net banking and wallets. The key id and secret are
/// sent as HTTP basic authentication.
pub(crate) mod razorpay;

/// Mercado Pago Checkout Pro: https://www.mercadopago.com/developers/en/reference. The page takes
/// cards, Pix, account money and local methods; payments are found by their external reference.
pub(crate) mod mercadopago;

/// Paystack: https://paystack.com/docs/api/transaction. The page takes cards, bank transfers,
/// USSD and mobile money, by country.
pub(crate) mod paystack;

/// SumUp's API: https://developer.sumup.com/api. Used for SumUp Solo card readers (terminals.rs).
/// SUMUP_API_BASE points it elsewhere, for the checks' stand-in server.
pub(crate) mod sumup;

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
