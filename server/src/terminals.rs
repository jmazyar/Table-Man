//! Card terminals: Stripe Terminal smart readers and SumUp Solo, driven from the server. Staff
//! charge a table's bill or one order on a reader; the guest taps, inserts or swipes the card on
//! the reader; TableMan asks the provider for the result and marks the orders paid by card.
//!
//! The readers belong to the restaurant's own Stripe or SumUp account (connected on the Payments
//! page, payments.rs). Like online payments, results are fetched from the provider, so no webhook
//! or public address is needed. A payment covers the orders on the bill when it started; orders
//! added while the guest pays stay on the bill.

use std::time::Duration;

use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    payments::{stripe, sumup},
    util::*,
    St,
};

/// A payment nobody finished on the reader is given up after this long.
const GIVE_UP_MS: i64 = 15 * 60 * 1000;
/// For Stripe calls that send no fields.
const NO_FORM: &[(&str, String)] = &[];

pub fn routes() -> Router<St> {
    Router::new()
        .route("/terminals", get(readers))
        .route("/terminals/pair", post(pair))
        .route("/terminal-payments", post(charge))
        .route("/terminal-payments/{id}", get(status))
        .route("/terminal-payments/{id}/cancel", post(cancel))
        .route("/terminal-payments/{id}/simulate", post(simulate))
}

struct Account {
    provider: String,
    secret: String,
    merchant: String,
}

impl Account {
    fn test_mode(&self) -> bool {
        self.secret.contains("_test_")
    }
}

async fn accounts(st: &St, owner: i64) -> Result<Vec<Account>, ApiError> {
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query("SELECT provider,secret,merchant_code FROM payment_accounts WHERE owner_id=$1 ORDER BY provider").bind(owner).fetch_all(&mut *c).await?;
    rows.iter()
        .map(|row| -> Result<Account, ApiError> {
            Ok(Account { provider: row.text("provider")?, secret: row.text("secret")?, merchant: row.text_opt("merchant_code")?.unwrap_or_default() })
        })
        .collect()
}

async fn account(st: &St, owner: i64, provider: &str) -> Result<Account, ApiError> {
    accounts(st, owner).await?.into_iter().find(|a| a.provider == provider).ok_or_else(|| bad("This payment provider is not connected. The owner connects it under More → Payments."))
}

/// Provider ids are short letters, digits, `_` and `-`; checked before they go into a URL.
fn safe_id(id: &str) -> Result<&str, ApiError> {
    if !id.is_empty() && id.len() <= 100 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        Ok(id)
    } else {
        Err(invalid())
    }
}

/// The readers of every connected account. A provider that cannot be reached is reported, not fatal.
async fn readers(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut list = Vec::new();
    let mut problems = Vec::new();
    for account in accounts(&st, user.restaurant_id).await? {
        match account_readers(&account).await {
            Ok(mut found) => list.append(&mut found),
            Err(error) => problems.push(error.detail),
        }
    }
    Ok(Json(json!({"readers": list, "problems": problems})))
}

async fn account_readers(account: &Account) -> Result<Vec<Value>, ApiError> {
    let test_mode = account.test_mode();
    let mut list = Vec::new();
    match account.provider.as_str() {
        "stripe" => {
            let body = stripe::call(&account.secret, "/v1/terminal/readers?limit=100", None).await?;
            for reader in body["data"].as_array().into_iter().flatten() {
                let device = reader["device_type"].as_str().unwrap_or("");
                list.push(json!({
                    "id": format!("stripe:{}", reader["id"].as_str().unwrap_or("")),
                    "provider": "stripe",
                    "label": reader["label"].as_str().filter(|l| !l.is_empty()).unwrap_or(device),
                    "online": reader["status"] == "online",
                    "simulated": device.starts_with("simulated"),
                    "test_mode": test_mode,
                }));
            }
        }
        "sumup" => {
            let body = sumup::call(&account.secret, Method::GET, &format!("/v0.1/merchants/{}/readers", account.merchant), None).await?.unwrap_or(Value::Null);
            // A list, or a list under "items".
            let items = body.as_array().or_else(|| body["items"].as_array()).cloned().unwrap_or_default();
            for reader in items.iter().filter(|r| r["status"] == "paired") {
                list.push(json!({
                    "id": format!("sumup:{}", reader["id"].as_str().unwrap_or("")),
                    "provider": "sumup",
                    "label": reader["name"].as_str().unwrap_or("SumUp Solo"),
                    "online": Value::Null,
                    "simulated": reader["device"]["model"] == "virtual-solo",
                    "test_mode": test_mode,
                }));
            }
        }
        _ => {}
    }
    Ok(list)
}

#[derive(Deserialize)]
struct Pairing {
    provider: Option<String>,
    code: Option<String>,
    label: Option<String>,
}

/// Adds a reader with the code it shows: Stripe's registration code or SumUp's pairing code.
async fn pair(State(st): State<St>, user: AuthUser, Body(body): Body<Pairing>) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    let provider = required(&body.provider, 20)?;
    let code = required(&body.code, 60)?;
    let label = optional(&body.label, 60)?.unwrap_or_else(|| "Card reader".into());
    let account = account(&st, owner, &provider).await?;
    match provider.as_str() {
        "stripe" => {
            let locations = stripe::call(&account.secret, "/v1/terminal/locations?limit=1", None).await?;
            let location = locations["data"][0]["id"]
                .as_str()
                .ok_or_else(|| bad("Add a location in your Stripe dashboard first (Terminal → Locations), then pair the reader."))?
                .to_string();
            let form = [("registration_code", code), ("label", label), ("location", location)];
            stripe::call(&account.secret, "/v1/terminal/readers", Some(&form[..])).await.map_err(|e| bad(e.detail))?;
        }
        "sumup" => {
            let path = format!("/v0.1/merchants/{}/readers", account.merchant);
            let paired = sumup::call(&account.secret, Method::POST, &path, Some(json!({"pairing_code": code.to_ascii_uppercase(), "name": label}))).await.map_err(|e| bad(e.detail))?;
            if paired.is_none() {
                return Err(bad("SumUp found no reader waiting with this code. Codes expire after five minutes: show a new one on the reader."));
            }
        }
        _ => return Err(not_found("Unknown payment provider")),
    }
    readers(State(st), user).await
}

#[derive(Deserialize)]
struct Charge {
    reader: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    table_number: Option<i64>,
    #[serde(default, deserialize_with = "de::int")]
    order_id: Option<i64>,
}

/// Starts a payment on a reader for a table's open bill or for one unpaid order.
async fn charge(State(st): State<St>, user: AuthUser, Body(body): Body<Charge>) -> ApiResult {
    let owner = user.restaurant_id;
    let reader = required(&body.reader, 120)?;
    let (provider, reader_id) = reader.split_once(':').ok_or_else(invalid)?;
    let reader_id = safe_id(reader_id)?.to_string();
    let account = account(&st, owner, provider).await?;

    // What is owed now: these orders are the ones the payment covers.
    let (ids, amount, currency, title, payment) = {
        let _guard = st.lock.lock().await;
        let mut c = st.db.acquire().await?;
        let mut sql = Sql::new("SELECT o.id,o.total,o.currency,r.name FROM orders o JOIN owners r ON r.id=o.owner_id WHERE o.owner_id=");
        sql.arg(owner).push(" AND o.payment_status='unpaid' AND o.status NOT IN ('cancelled','awaiting_payment')");
        let title = match (body.table_number, body.order_id) {
            (Some(table), None) => {
                sql.push(" AND o.table_number=").arg(table);
                format!("Table {table}")
            }
            (None, Some(order)) => {
                sql.push(" AND o.id=").arg(order);
                format!("Order #{order}")
            }
            _ => return Err(invalid()),
        };
        let rows = sql.query().fetch_all(&mut *c).await?;
        if rows.is_empty() {
            return Err(bad("Nothing to pay: there are no unpaid orders."));
        }
        let currency = rows[0].text("currency")?;
        let mut amount = 0;
        let mut ids = Vec::new();
        for row in &rows {
            if row.text("currency")? != currency {
                return Err(bad("This bill has orders in more than one currency. Charge each order on its own."));
            }
            amount += row.int("total")?;
            ids.push(row.int("id")?);
        }
        let open: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM payments WHERE owner_id=$1 AND kind='terminal' AND reader=$2 AND status='pending' AND created_at > $3")
            .bind(owner)
            .bind(reader.as_str())
            .bind(now_ms() - 2 * 60 * 1000)
            .fetch_one(&mut *c)
            .await?;
        if open > 0 {
            return Err(conflict("This reader is already taking a payment. Finish or cancel it first."));
        }
        let now = now_ms();
        let mut sql = Sql::new("INSERT INTO payments (owner_id,order_id,table_number,order_ids,kind,provider,reference,reader,amount,currency,created_at,updated_at) VALUES (");
        sql.arg(owner).push(",").arg(body.order_id).push(",").arg(body.table_number).push(",").arg(json!(ids).to_string());
        sql.push(",'terminal',").arg(provider).push(",'',").arg(reader.as_str()).push(",").arg(amount).push(",").arg(currency.as_str());
        sql.push(",").arg(now).push(",").arg(now).push(") RETURNING id");
        let payment = sql.query().fetch_one(&mut *c).await?.int("id")?;
        let title = format!("{title} · {}", rows[0].text("name")?);
        (ids, amount, currency, title, payment)
    };

    // The provider is called without holding the database or the lock.
    let started = match provider {
        "stripe" => start_stripe(&account, &reader_id, amount, &currency, &title, payment).await,
        "sumup" => start_sumup(&account, &reader_id, amount, &currency, &title).await,
        _ => Err(not_found("Unknown payment provider")),
    };
    let mut c = st.db.acquire().await?;
    match started {
        Ok(reference) => {
            sqlx::query("UPDATE payments SET reference=$1, updated_at=$2 WHERE id=$3").bind(reference).bind(now_ms()).bind(payment).execute(&mut *c).await?;
            tracing::info!("Card reader payment {payment} started for {} orders", ids.len());
            Ok(Json(json!({"id": payment, "status": "pending", "amount": amount, "currency": currency})))
        }
        Err(error) => {
            sqlx::query("UPDATE payments SET status='failed', message=$1, updated_at=$2 WHERE id=$3").bind(error.detail.as_str()).bind(now_ms()).bind(payment).execute(&mut *c).await?;
            Err(error)
        }
    }
}

/// A PaymentIntent for a card on the reader, handed to the reader. Returns the PaymentIntent id.
async fn start_stripe(account: &Account, reader: &str, amount: i64, currency: &str, title: &str, payment: i64) -> Result<String, ApiError> {
    let form = [
        ("amount", amount.to_string()),
        ("currency", currency.to_lowercase()),
        ("payment_method_types[0]", "card_present".to_string()),
        ("capture_method", "automatic".to_string()),
        ("description", title.to_string()),
        ("metadata[tableman_payment]", payment.to_string()),
    ];
    let intent = stripe::call(&account.secret, "/v1/payment_intents", Some(&form[..])).await?;
    let id = intent["id"].as_str().ok_or_else(|| internal("Stripe returned no payment id"))?.to_string();
    let form = [("payment_intent", id.clone())];
    if let Err(error) = stripe::call(&account.secret, &format!("/v1/terminal/readers/{reader}/process_payment_intent"), Some(&form[..])).await {
        let _ = stripe::call(&account.secret, &format!("/v1/payment_intents/{id}/cancel"), Some(NO_FORM)).await;
        return Err(error);
    }
    Ok(id)
}

/// A checkout on the SumUp reader. Returns the transaction id to look the result up by.
async fn start_sumup(account: &Account, reader: &str, amount: i64, currency: &str, title: &str) -> Result<String, ApiError> {
    let path = format!("/v0.1/merchants/{}/readers/{reader}/checkout", account.merchant);
    let body = json!({"total_amount": {"currency": currency, "value": amount}, "description": title});
    let answer = sumup::call(&account.secret, Method::POST, &path, Some(body)).await?.ok_or_else(|| bad("SumUp does not know this reader. Pair it again."))?;
    answer["data"]["client_transaction_id"].as_str().map(str::to_string).ok_or_else(|| internal("SumUp returned no transaction id"))
}

enum Outcome {
    Waiting,
    Paid,
    Failed(String),
}

/// Asks the provider about a payment that is still open; a finished one is recorded.
async fn refresh(st: &St, payment: i64) -> Result<(), ApiError> {
    let row = {
        let mut c = st.db.acquire().await?;
        sqlx::query(
            "SELECT p.owner_id,p.provider,p.reference,p.reader,p.status,p.created_at,a.secret,a.merchant_code FROM payments p \
             JOIN payment_accounts a ON a.owner_id=p.owner_id AND a.provider=p.provider WHERE p.id=$1 AND p.kind='terminal'",
        )
        .bind(payment)
        .fetch_optional(&mut *c)
        .await?
    };
    let Some(row) = row else { return Ok(()) };
    let status = row.text("status")?;
    let reference = row.text("reference")?;
    // A cancelled SumUp payment is still checked for a while: cancelling reaches the reader late.
    if !(status == "pending" || (status == "cancelled" && row.text("provider")? == "sumup")) || reference.is_empty() {
        return Ok(());
    }
    let account = Account { provider: row.text("provider")?, secret: row.text("secret")?, merchant: row.text_opt("merchant_code")?.unwrap_or_default() };
    let reader = row.text("reader")?;
    let reader_id = reader.split_once(':').map(|(_, id)| id).unwrap_or("");
    let outcome = match account.provider.as_str() {
        "stripe" => stripe_outcome(&account, &reference, reader_id).await?,
        "sumup" => sumup_outcome(&account, &reference).await?,
        _ => Outcome::Waiting,
    };
    match outcome {
        Outcome::Paid => record_paid(st, payment).await,
        Outcome::Failed(message) if status == "pending" => finish(st, payment, "failed", &message).await,
        _ if status == "pending" && now_ms() - row.int("created_at")? > GIVE_UP_MS => {
            finish(st, payment, "failed", "No answer from the card reader. Check the reader, then charge again.").await
        }
        _ => Ok(()),
    }
}

async fn stripe_outcome(account: &Account, intent: &str, reader: &str) -> Result<Outcome, ApiError> {
    let intent = safe_id(intent)?;
    let body = stripe::call(&account.secret, &format!("/v1/payment_intents/{intent}"), None).await?;
    match body["status"].as_str().unwrap_or("") {
        "succeeded" => return Ok(Outcome::Paid),
        "canceled" => return Ok(Outcome::Failed("Cancelled.".into())),
        _ => {}
    }
    let reader = stripe::call(&account.secret, &format!("/v1/terminal/readers/{}", safe_id(reader)?), None).await?;
    let action = &reader["action"];
    if action["process_payment_intent"]["payment_intent"] == intent && action["status"] == "failed" {
        let message = action["failure_message"].as_str().unwrap_or("The card was not accepted.");
        return Ok(Outcome::Failed(message.to_string()));
    }
    Ok(Outcome::Waiting)
}

async fn sumup_outcome(account: &Account, transaction: &str) -> Result<Outcome, ApiError> {
    let path = format!("/v2.1/merchants/{}/transactions?client_transaction_id={}", account.merchant, safe_id(transaction)?);
    // SumUp knows the transaction once the reader has started it.
    let Some(body) = sumup::call(&account.secret, Method::GET, &path, None).await? else { return Ok(Outcome::Waiting) };
    Ok(match body["status"].as_str().unwrap_or("") {
        "SUCCESSFUL" => Outcome::Paid,
        "FAILED" => Outcome::Failed("The card was not accepted.".into()),
        "CANCELLED" => Outcome::Failed("Cancelled on the reader.".into()),
        _ => Outcome::Waiting,
    })
}

async fn finish(st: &St, payment: i64, status: &str, message: &str) -> Result<(), ApiError> {
    let mut c = st.db.acquire().await?;
    sqlx::query("UPDATE payments SET status=$1, message=$2, updated_at=$3 WHERE id=$4 AND status='pending'")
        .bind(status)
        .bind(message)
        .bind(now_ms())
        .bind(payment)
        .execute(&mut *c)
        .await?;
    Ok(())
}

/// Marks the payment's orders paid by card. For a table whose bill is then fully paid, it also
/// does what settling the table does: completes served orders, closes requests, table to cleaning.
async fn record_paid(st: &St, payment: i64) -> Result<(), ApiError> {
    let now = now_ms();
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let changed = sqlx::query("UPDATE payments SET status='paid', message=NULL, updated_at=$1 WHERE id=$2 AND status IN ('pending','cancelled')")
        .bind(now)
        .bind(payment)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if changed == 0 {
        return Ok(());
    }
    let row = sqlx::query("SELECT owner_id,table_number,order_ids FROM payments WHERE id=$1").bind(payment).fetch_one(&mut *tx).await?;
    let owner = row.int("owner_id")?;
    let ids: Vec<i64> = serde_json::from_str(&row.text_opt("order_ids")?.unwrap_or_default()).unwrap_or_default();
    if !ids.is_empty() {
        let mut sql = Sql::new("UPDATE orders SET payment_status='paid', payment_method='card', paid_at=");
        sql.arg(now).push(", updated_at=").arg(now).push(", status=CASE WHEN status='ready' THEN 'completed' ELSE status END WHERE owner_id=").arg(owner);
        sql.push(" AND payment_status='unpaid' AND id IN (");
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                sql.push(",");
            }
            sql.arg(*id);
        }
        sql.push(")");
        sql.query().execute(&mut *tx).await?;
    }
    if let Some(table) = row.int_opt("table_number")? {
        let open: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM orders WHERE owner_id=$1 AND table_number=$2 AND status NOT IN ('cancelled','awaiting_payment') AND payment_status='unpaid'",
        )
        .bind(owner)
        .bind(table)
        .fetch_one(&mut *tx)
        .await?;
        if open == 0 {
            sqlx::query("UPDATE service_requests SET status='completed', completed_at=$1 WHERE owner_id=$2 AND table_number=$3 AND status='new'")
                .bind(now)
                .bind(owner)
                .bind(table)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO restaurant_tables (owner_id,table_number,status) VALUES ($1,$2,'cleaning') \
                 ON CONFLICT (owner_id,table_number) DO UPDATE SET status='cleaning'",
            )
            .bind(owner)
            .bind(table)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    tracing::info!("Card reader payment {payment} paid");
    Ok(())
}

async fn payment_view(st: &St, owner: i64, payment: i64) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query("SELECT id,status,message,amount,currency,provider,reader,table_number,order_id FROM payments WHERE id=$1 AND owner_id=$2 AND kind='terminal'")
        .bind(payment)
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Payment not found"))?;
    Ok(Json(row.json()?))
}

/// The payment's state, checked with the provider first. The staff screen asks every few seconds.
async fn status(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    payment_view(&st, user.restaurant_id, id).await?;
    if let Err(error) = refresh(&st, id).await {
        tracing::warn!("Could not check card reader payment {id}: {}", error.detail);
    }
    payment_view(&st, user.restaurant_id, id).await
}

/// Stops the payment on the reader. A payment that went through in the meantime stays paid.
async fn cancel(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let Json(view) = payment_view(&st, user.restaurant_id, id).await?;
    if view["status"] != "pending" {
        return Ok(Json(view));
    }
    let provider = view["provider"].as_str().unwrap_or("").to_string();
    let account = account(&st, user.restaurant_id, &provider).await?;
    let reader = view["reader"].as_str().unwrap_or("").split_once(':').map(|(_, id)| id.to_string()).unwrap_or_default();
    let reader = safe_id(&reader)?.to_string();
    let reference: String = {
        let mut c = st.db.acquire().await?;
        sqlx::query_scalar("SELECT reference FROM payments WHERE id=$1").bind(id).fetch_one(&mut *c).await?
    };
    match provider.as_str() {
        "stripe" => {
            let _ = stripe::call(&account.secret, &format!("/v1/terminal/readers/{reader}/cancel_action"), Some(NO_FORM)).await;
            if let Ok(intent) = safe_id(&reference) {
                let _ = stripe::call(&account.secret, &format!("/v1/payment_intents/{intent}/cancel"), Some(NO_FORM)).await;
            }
            // Paid just before the cancel arrived: it stays paid.
            if let Ok(Outcome::Paid) = stripe_outcome(&account, &reference, &reader).await {
                record_paid(&st, id).await?;
            }
        }
        "sumup" => {
            // Cancelling reaches the reader late; a payment made meanwhile is still recorded (refresh).
            let _ = sumup::call(&account.secret, Method::POST, &format!("/v0.1/merchants/{}/readers/{reader}/terminate", account.merchant), None).await;
        }
        _ => {}
    }
    finish(&st, id, "cancelled", "Cancelled.").await?;
    payment_view(&st, user.restaurant_id, id).await
}

/// Test mode only: taps a test card on a simulated Stripe reader.
async fn simulate(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let Json(view) = payment_view(&st, user.restaurant_id, id).await?;
    let account = account(&st, user.restaurant_id, view["provider"].as_str().unwrap_or("")).await?;
    if account.provider != "stripe" || !account.test_mode() {
        return Err(bad("Only simulated Stripe readers in test mode can be tapped from here. For a SumUp Virtual Solo, use its own page."));
    }
    let reader = view["reader"].as_str().unwrap_or("").split_once(':').map(|(_, id)| id.to_string()).unwrap_or_default();
    stripe::call(&account.secret, &format!("/v1/test_helpers/terminal/readers/{}/present_payment_method", safe_id(&reader)?), Some(NO_FORM)).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    status(State(st), user, P(id)).await
}

/// Checks open reader payments, in case the staff screen was closed before the guest paid.
pub async fn sweep(st: &St) -> Result<(), ApiError> {
    let ids: Vec<i64> = {
        let mut c = st.db.acquire().await?;
        sqlx::query_scalar("SELECT id FROM payments WHERE kind='terminal' AND status IN ('pending','cancelled') AND created_at > $1 AND reference<>''")
            .bind(now_ms() - GIVE_UP_MS - 60_000)
            .fetch_all(&mut *c)
            .await?
    };
    for id in ids {
        if let Err(error) = refresh(st, id).await {
            tracing::warn!("Could not check card reader payment {id}: {}", error.detail);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::safe_id;

    #[test]
    fn provider_ids_are_checked_before_use_in_addresses() {
        assert!(safe_id("tmr_FDOt2wlRZEdpd7").is_ok());
        assert!(safe_id("rdr_3MSAFM23CK82VSTT4BN6RWSQ65").is_ok());
        assert!(safe_id("6c1c2f2a-8f3e-4a51-9b55-5b2d6bdbd2b1").is_ok());
        assert!(safe_id("../v1/account").is_err());
        assert!(safe_id("").is_err());
    }
}
