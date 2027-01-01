//! Bill payments: a table's bill or one order, paid on a card reader, with a code the guest scans
//! (WeChat Pay, PayNow, or a payment page on the phone; checkout.rs lists the methods), in cash, or
//! by bank transfer to the restaurant's own account with a code from bankqr.rs. Cash and bank
//! transfers are paid once staff confirm them. A payment may include a tip, which is added to
//! what the guest pays but does not count toward the bill.
//!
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
    http::HeaderMap,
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
    checkout::{self, Kind},
    payments::{self, mollie, paypal, razorpay, stripe, sumup, Account, PayState},
    util::*,
    St,
};

/// An order's status once paid: a served one is done; one from the kiosk goes to the kitchen, and
/// goods scanned at the self-checkout are handed over already.
const PAID_STATUS: &str = "CASE WHEN status='ready' THEN 'completed' \
    WHEN status='awaiting_payment' AND source='self_checkout' THEN 'completed' WHEN status='awaiting_payment' THEN 'new' ELSE status END";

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
        .route("/terminal-payments/{id}/cash", post(confirm_cash))
}

async fn accounts(st: &St, owner: i64) -> Result<Vec<Account>, ApiError> {
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query("SELECT provider,secret,merchant_code,test_mode FROM payment_accounts WHERE owner_id=$1 ORDER BY provider").bind(owner).fetch_all(&mut *c).await?;
    rows.iter().map(Account::from_row).collect()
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
    let test_mode = account.test_mode;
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
            let body = sumup::call(&account.secret, Method::GET, &format!("/v0.1/merchants/{}/readers", account.client_id), None).await?.unwrap_or(Value::Null);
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
            let path = format!("/v0.1/merchants/{}/readers", account.client_id);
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
    /// A card reader, "<provider>:<reader id>".
    reader: Option<String>,
    /// Or a method of checkout.rs other than "card": "cash" or one with a code to scan.
    method: Option<String>,
    /// For a payment page on the guest's phone: this server's address as other devices reach it,
    /// such as http://192.168.1.20:8080, for the receipt page the guest comes back to.
    receipt_base: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    table_number: Option<i64>,
    #[serde(default, deserialize_with = "de::int")]
    order_id: Option<i64>,
    /// A split bill: one equal share of what is left among this many guests,
    #[serde(default, deserialize_with = "de::int")]
    people: Option<i64>,
    /// or the guest's own items,
    items: Option<Vec<checkout::Pick>>,
    /// or, when the table said who had what, the guest's items and their part of shared ones.
    shares: Option<Vec<checkout::SharePick>>,
    /// A tip on top, in hundredths.
    #[serde(default, deserialize_with = "de::int")]
    tip: Option<i64>,
}

/// How a bill payment is made.
enum Way {
    Reader { reader: String, reader_id: String },
    Code(&'static checkout::Method),
    Cash,
    /// A code for the restaurant's own bank account; staff confirm the money arrived.
    Transfer(&'static checkout::Method),
}

/// Paid once staff confirm it: cash, or a bank transfer to the restaurant's own account.
fn staff_confirmed(method: &str) -> bool {
    method == "cash" || method.starts_with("bank:")
}

/// Where a guest who paid on the phone comes back to: the payment's receipt page, at the public
/// address when the restaurant is online, so it also works on mobile data.
fn receipt_url(headers: &HeaderMap, base: &Option<String>, token: &str) -> Result<String, ApiError> {
    let given = trim_to_none(base).filter(|b| (b.starts_with("http://") || b.starts_with("https://")) && b.len() < 300 && url::Url::parse(b).is_ok());
    let origin = crate::tunnel::address().or(given).or_else(|| crate::web::origin(headers)).ok_or_else(invalid)?;
    Ok(format!("{}/?receipt={token}", origin.trim_end_matches('/')))
}

/// Starts paying a table's open bill or one unpaid order: on a card reader, with a code the
/// guest scans, or in cash.
async fn charge(State(st): State<St>, user: AuthUser, headers: HeaderMap, Body(body): Body<Charge>) -> ApiResult {
    let owner = user.restaurant_id;
    let way = match (trim_to_none(&body.reader), trim_to_none(&body.method)) {
        (Some(reader), _) => {
            let (_, reader_id) = reader.split_once(':').ok_or_else(invalid)?;
            let reader_id = safe_id(reader_id)?.to_string();
            Way::Reader { reader, reader_id }
        }
        (None, Some(method)) if method == "cash" => Way::Cash,
        (None, Some(method)) => match checkout::method(&method) {
            Some(m) if matches!(m.kind, Kind::Scan | Kind::Phone) => Way::Code(m),
            Some(m) if m.kind == Kind::Transfer => Way::Transfer(m),
            Some(_) => return Err(bad("Choose a card reader.")),
            None => return Err(bad("Unknown payment method")),
        },
        _ => return Err(invalid()),
    };
    let provider = match &way {
        Way::Reader { reader, .. } => reader.split_once(':').map(|(p, _)| p.to_string()).unwrap_or_default(),
        Way::Code(m) => m.id.split_once(':').map(|(p, _)| p.to_string()).unwrap_or_default(),
        Way::Cash => "cash".to_string(),
        Way::Transfer(_) => "bank".to_string(),
    };
    let tip = body.tip.unwrap_or(0);
    if !(0..=10_000_000_000).contains(&tip) {
        return Err(invalid());
    }
    let account = match &way {
        Way::Cash | Way::Transfer(_) => None,
        _ => Some(account(&st, owner, &provider).await?),
    };
    let (method_id, reader_column) = match &way {
        Way::Reader { reader, .. } => ("card", Some(reader.clone())),
        Way::Code(m) => (m.id, None),
        Way::Cash => ("cash", None),
        Way::Transfer(m) => (m.id, None),
    };
    let token = random_token(18);
    let back = match &way {
        Way::Code(_) => receipt_url(&headers, &body.receipt_base, &token)?,
        _ => String::new(),
    };

    // What is owed now: these orders are the ones the payment covers.
    let (ids, amount, currency, title, email, payment) = {
        let _guard = st.lock.lock().await;
        // One transaction, so a bank code that cannot be made leaves no payment behind to block the bill.
        let mut c = st.db.begin().await?;
        let mut sql = Sql::new("SELECT o.id,o.total,o.paid_part,o.items,o.currency,r.name,r.email,r.bank_details FROM orders o JOIN owners r ON r.id=o.owner_id WHERE o.owner_id=");
        // An order from the kiosk waits for this payment before the kitchen sees it (kiosk.rs).
        sql.arg(owner).push(" AND o.payment_status='unpaid' AND o.status<>'cancelled' AND (o.status<>'awaiting_payment' OR o.source IN ('kiosk','self_checkout'))");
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
        sql.push(" ORDER BY o.id");
        let rows = sql.query().fetch_all(&mut *c).await?;
        if rows.is_empty() {
            return Err(bad("Nothing to pay: there are no unpaid orders."));
        }
        let currency = rows[0].text("currency")?;
        let mut orders = Vec::new();
        for row in &rows {
            if row.text("currency")? != currency {
                return Err(bad("This bill has orders in more than one currency. Charge each order on its own."));
            }
            orders.push(checkout::OpenOrder::from_row(row)?);
        }
        if WHOLE_UNITS.contains(&currency.as_str()) && !matches!(way, Way::Cash | Way::Transfer(_)) {
            return Err(bad(format!("Payments in {currency} are taken in cash or with a bank code.")));
        }
        let ids: Vec<i64> = orders.iter().map(|o| o.id).collect();
        let (part, split) = checkout::part(&orders, body.people, body.items.as_deref(), body.shares.as_deref())?;
        if tip > part {
            return Err(bad("The tip cannot be more than the bill."));
        }
        let amount = part + tip;
        // One payment at a time for the same orders: guests splitting a bill pay one after the
        // other, and a bill on a reader cannot also be paid at the checkout screen.
        let open = sqlx::query("SELECT order_ids FROM payments WHERE owner_id=$1 AND kind='terminal' AND status='pending' AND created_at > $2")
            .bind(owner)
            .bind(now_ms() - GIVE_UP_MS)
            .fetch_all(&mut *c)
            .await?;
        for other in &open {
            let covers: Vec<i64> = serde_json::from_str(&other.text_opt("order_ids")?.unwrap_or_default()).unwrap_or_default();
            if covers.iter().any(|id| ids.contains(id)) {
                return Err(conflict("Another payment for this bill is in progress. Finish or cancel it first."));
            }
        }
        if let Some(reader) = &reader_column {
            let open: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM payments WHERE owner_id=$1 AND kind='terminal' AND reader=$2 AND status='pending' AND created_at > $3")
                .bind(owner)
                .bind(reader.as_str())
                .bind(now_ms() - 2 * 60 * 1000)
                .fetch_one(&mut *c)
                .await?;
            if open > 0 {
                return Err(conflict("This reader is already taking a payment. Finish or cancel it first."));
            }
        }
        let now = now_ms();
        let reference = match way {
            Way::Cash => "cash",
            Way::Transfer(_) => "bank",
            _ => "",
        };
        let split = split.map(|split| serde_json::to_string(&split)).transpose().map_err(internal)?;
        let mut sql = Sql::new("INSERT INTO payments (owner_id,order_id,table_number,order_ids,split,kind,provider,reference,reader,method,receipt_token,amount,tip,currency,created_at,updated_at) VALUES (");
        sql.arg(owner).push(",").arg(body.order_id).push(",").arg(body.table_number).push(",").arg(json!(ids).to_string()).push(",").arg(split);
        sql.push(",'terminal',").arg(provider.as_str()).push(",").arg(reference).push(",").arg(reader_column.clone()).push(",").arg(method_id);
        sql.push(",").arg(token.as_str()).push(",").arg(amount).push(",").arg(tip).push(",").arg(currency.as_str());
        sql.push(",").arg(now).push(",").arg(now).push(") RETURNING id");
        let payment = sql.query().fetch_one(&mut *c).await?.int("id")?;
        if matches!(way, Way::Transfer(_)) {
            // The code carries the amount and a reference staff look for in their bank app.
            let details: Value = serde_json::from_str(&rows[0].text_opt("bank_details")?.unwrap_or_default()).unwrap_or(Value::Null);
            let code = crate::bankqr::payload(&details, amount, &format!("TM{payment}"), &title)?;
            sqlx::query("UPDATE payments SET qr=$1 WHERE id=$2").bind(code).bind(payment).execute(&mut *c).await?;
        }
        c.commit().await?;
        let title = format!("{title} · {}", rows[0].text("name")?);
        (ids, amount, currency, title, rows[0].text("email")?, payment)
    };

    // The provider is called without holding the database or the lock.
    let started: Result<(String, Option<String>), ApiError> = match (&way, &account) {
        (Way::Cash, _) => {
            tracing::info!("Cash payment {payment} waits for staff to confirm it");
            return payment_view(&st, owner, payment).await;
        }
        (Way::Transfer(_), _) => {
            tracing::info!("Bank transfer {payment} waits for staff to confirm it");
            return payment_view(&st, owner, payment).await;
        }
        (Way::Reader { reader_id, .. }, Some(account)) => match provider.as_str() {
            "stripe" => start_stripe(account, reader_id, amount, &currency, &title, payment).await.map(|r| (r, None)),
            "sumup" => start_sumup(account, reader_id, amount, &currency, &title).await.map(|r| (r, None)),
            _ => Err(not_found("Unknown payment provider")),
        },
        (Way::Code(m), Some(account)) => start_code(account, m, amount, &currency, &title, &back, &email, payment).await.map(|(r, qr)| (r, Some(qr))),
        _ => Err(internal("payment without account")),
    };
    let mut c = st.db.acquire().await?;
    match started {
        Ok((reference, qr)) => {
            let mut sql = Sql::new("UPDATE payments SET reference=");
            sql.arg(reference).push(", qr=").arg(qr).push(", updated_at=").arg(now_ms()).push(" WHERE id=").arg(payment);
            sql.query().execute(&mut *c).await?;
            tracing::info!("Payment {payment} ({method_id}) started for {} orders", ids.len());
            drop(c);
            payment_view(&st, owner, payment).await
        }
        Err(error) => {
            sqlx::query("UPDATE payments SET status='failed', message=$1, updated_at=$2 WHERE id=$3").bind(error.detail.as_str()).bind(now_ms()).bind(payment).execute(&mut *c).await?;
            Err(error)
        }
    }
}

/// Starts a payment with a code: WeChat Pay and PayNow codes come from Stripe for the guest's app
/// to scan; the others are payment pages for the guest's phone. Returns (reference, code content).
#[allow(clippy::too_many_arguments)]
async fn start_code(account: &Account, method: &checkout::Method, amount: i64, currency: &str, title: &str, back: &str, email: &str, payment: i64) -> Result<(String, String), ApiError> {
    let (provider, name) = method.id.split_once(':').ok_or_else(invalid)?;
    match (provider, method.kind) {
        ("stripe", Kind::Scan) => {
            let mut form = vec![
                ("amount", amount.to_string()),
                ("currency", currency.to_lowercase()),
                ("payment_method_types[0]", name.to_string()),
                ("payment_method_data[type]", name.to_string()),
                ("confirm", "true".to_string()),
                ("description", title.to_string()),
                ("metadata[tableman_payment]", payment.to_string()),
            ];
            if name == "wechat_pay" {
                form.push(("payment_method_options[wechat_pay][client]", "web".to_string()));
            }
            let intent = stripe::call(&account.secret, "/v1/payment_intents", Some(&form[..])).await?;
            let id = intent["id"].as_str().ok_or_else(|| internal("Stripe returned no payment id"))?.to_string();
            let code = intent["next_action"][format!("{name}_display_qr_code")]["data"].as_str().map(str::to_string);
            match code {
                Some(code) => Ok((id, code)),
                None => {
                    let _ = stripe::call(&account.secret, &format!("/v1/payment_intents/{id}/cancel"), Some(NO_FORM)).await;
                    Err(bad(format!("Stripe did not return a {} code. Check that {} is turned on in your Stripe dashboard.", method.label, method.label)))
                }
            }
        }
        ("stripe", _) => {
            let page = stripe::page(&account.secret, amount, currency, title, back, Some(name), ("metadata[tableman_payment]", payment.to_string()))
                .await
                .map_err(|e| bad(format!("{} Check that {} is turned on in your Stripe dashboard.", e.detail, method.label)))?;
            Ok((page.id, page.url))
        }
        ("mollie", _) => mollie::create_payment(&account.secret, amount, currency, title, back, Some(name), &format!("bill {payment}")).await,
        ("paypal", _) => paypal::create_order(account, amount, currency, title, back, &format!("bill-{payment}")).await,
        ("razorpay" | "mercadopago" | "paystack", _) => payments::page(account, amount, currency, title, back, email).await,
        _ => Err(bad("Unknown payment method")),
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
    let path = format!("/v0.1/merchants/{}/readers/{reader}/checkout", account.client_id);
    let body = json!({"total_amount": {"currency": currency, "value": amount}, "description": title});
    let answer = sumup::call(&account.secret, Method::POST, &path, Some(body)).await?.ok_or_else(|| bad("SumUp does not know this reader. Pair it again."))?;
    answer["data"]["client_transaction_id"].as_str().map(str::to_string).ok_or_else(|| internal("SumUp returned no transaction id"))
}

enum Outcome {
    Waiting,
    Paid,
    Failed(String),
}

/// Asks the provider about a payment that is still open; a finished one is recorded. Pages ask
/// every few seconds, so one payment is checked at most every few seconds (payments::due).
pub(crate) async fn refresh(st: &St, payment: i64) -> Result<(), ApiError> {
    if !payments::due(payment) {
        return Ok(());
    }
    check(st, payment).await
}

async fn check(st: &St, payment: i64) -> Result<(), ApiError> {
    let row = {
        let mut c = st.db.acquire().await?;
        sqlx::query(
            "SELECT p.owner_id,p.provider,p.reference,p.reader,p.method,p.order_ids,p.split,p.status,p.created_at,a.secret,a.merchant_code,a.test_mode FROM payments p \
             LEFT JOIN payment_accounts a ON a.owner_id=p.owner_id AND a.provider=p.provider WHERE p.id=$1 AND p.kind='terminal'",
        )
        .bind(payment)
        .fetch_optional(&mut *c)
        .await?
    };
    let Some(row) = row else { return Ok(()) };
    let status = row.text("status")?;
    let reference = row.text("reference")?;
    // Some cancelled payments are still checked for a while: cancelling reaches a SumUp reader late,
    // and Mercado Pago and Paystack pages cannot be closed, so a guest could still pay there.
    let late = ["sumup", "mercadopago", "paystack"].contains(&row.text("provider")?.as_str());
    if !(status == "pending" || (status == "cancelled" && late)) || reference.is_empty() {
        return Ok(());
    }
    let method = row.text_opt("method")?.unwrap_or_else(|| "card".into());
    let outcome = if staff_confirmed(&method) && (row.text_opt("split")?.is_some() || method != "cash") {
        // A guest's share in cash, and any bank transfer, is paid once staff confirm it here.
        Outcome::Waiting
    } else if method == "cash" {
        // Paid once staff confirm it, here or by settling the table.
        let ids: Vec<i64> = serde_json::from_str(&row.text_opt("order_ids")?.unwrap_or_default()).unwrap_or_default();
        let mut c = st.db.acquire().await?;
        let mut sql = Sql::new("SELECT COUNT(*) AS unpaid FROM orders WHERE payment_status='unpaid' AND status<>'cancelled' AND id IN ");
        sql.ids(&ids);
        let open = sql.query().fetch_one(&mut *c).await?.int("unpaid")?;
        // Settled with the table, not by another payment: if another payment of the last day
        // paid these orders, this one stays open, and confirming it shows the money came twice.
        let others: Vec<Option<String>> = sqlx::query_scalar(
            "SELECT order_ids FROM payments WHERE owner_id=(SELECT owner_id FROM payments WHERE id=$1) AND id<>$1 AND status='paid' AND updated_at > $2",
        )
        .bind(payment)
        .bind(now_ms() - 86_400_000)
        .fetch_all(&mut *c)
        .await?;
        let paid_by_another = others
            .iter()
            .flatten()
            .any(|text| serde_json::from_str::<Vec<i64>>(text).unwrap_or_default().iter().any(|id| ids.contains(id)));
        if open == 0 && !paid_by_another { Outcome::Paid } else { Outcome::Waiting }
    } else {
        if row.text_opt("secret")?.is_none() {
            return Ok(()); // the account was disconnected
        }
        let account = Account::from_row(&row)?;
        if method == "card" {
            let reader = row.text_opt("reader")?.unwrap_or_default();
            let reader_id = reader.split_once(':').map(|(_, id)| id).unwrap_or("");
            match account.provider.as_str() {
                "stripe" => stripe_outcome(&account, &reference, reader_id).await?,
                "sumup" => sumup_outcome(&account, &reference).await?,
                _ => Outcome::Waiting,
            }
        } else {
            code_outcome(&account, &method, &reference).await?
        }
    };
    match outcome {
        // A cash payment the sweep finds paid was settled with the table: no money came twice.
        Outcome::Paid => record_paid(st, payment, method == "cash").await,
        Outcome::Failed(message) if status == "pending" => finish(st, payment, "failed", &message).await,
        _ if status == "pending" && now_ms() - row.int("created_at")? > GIVE_UP_MS => {
            if method != "card" && !staff_confirmed(&method) {
                // A payment page may stay open longer than this: it is closed where the provider
                // allows it and checked once more, so a guest who paid meanwhile is recorded.
                if let Err(error) = cancel_code(st, row.int("owner_id")?, payment, &row.text("provider")?, &method).await {
                    tracing::warn!("Could not close payment {payment} with the provider: {}", error.detail);
                }
            }
            let message = match method.as_str() {
                "card" => "No answer from the card reader. Check the reader, then charge again.",
                "cash" => "Nobody confirmed the cash payment.",
                m if m.starts_with("bank:") => "Nobody confirmed that the bank transfer arrived.",
                _ => "The code was not paid in time.",
            };
            finish(st, payment, "failed", message).await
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

/// The state of a payment made with a code.
async fn code_outcome(account: &Account, method: &str, reference: &str) -> Result<Outcome, ApiError> {
    let kind = checkout::method(method).map(|m| m.kind);
    Ok(match account.provider.as_str() {
        "stripe" if kind == Some(Kind::Scan) => {
            let body = stripe::call(&account.secret, &format!("/v1/payment_intents/{}", safe_id(reference)?), None).await?;
            match body["status"].as_str().unwrap_or("") {
                "succeeded" => Outcome::Paid,
                "canceled" => Outcome::Failed("Cancelled.".into()),
                "requires_payment_method" => {
                    let message = body["last_payment_error"]["message"].as_str().unwrap_or("The payment did not go through.");
                    Outcome::Failed(message.to_string())
                }
                _ => Outcome::Waiting,
            }
        }
        provider => {
            let state = match provider {
                "stripe" => stripe::state(&account.secret, reference).await?,
                "mollie" => mollie::state(&account.secret, reference).await?,
                "paypal" => paypal::state(account, reference).await?,
                _ => payments::page_state(account, reference).await?,
            };
            match state {
                PayState::Paid => Outcome::Paid,
                PayState::Expired => Outcome::Failed("The payment page was closed or expired.".into()),
                PayState::Open => Outcome::Waiting,
            }
        }
    })
}

async fn sumup_outcome(account: &Account, transaction: &str) -> Result<Outcome, ApiError> {
    let path = format!("/v2.1/merchants/{}/transactions?client_transaction_id={}", account.client_id, safe_id(transaction)?);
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
async fn record_paid(st: &St, payment: i64, settled_elsewhere: bool) -> Result<(), ApiError> {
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
    let row = sqlx::query("SELECT owner_id,table_number,order_ids,method,split,amount,tip FROM payments WHERE id=$1").bind(payment).fetch_one(&mut *tx).await?;
    let owner = row.int("owner_id")?;
    let ids: Vec<i64> = serde_json::from_str(&row.text_opt("order_ids")?.unwrap_or_default()).unwrap_or_default();
    let paid_with = match row.text_opt("method")?.as_deref() {
        None | Some("card") => "card",
        Some("cash") => "cash",
        Some(m) if m.starts_with("bank:") => "transfer",
        Some(_) => "online",
    };
    let split: Option<checkout::Split> = row.text_opt("split")?.and_then(|text| serde_json::from_str(&text).ok());
    if let (Some(split), false) = (&split, ids.is_empty()) {
        // A part of a split bill: the orders it pays off are marked paid, the others keep what
        // they received so far.
        let mut sql = Sql::new("SELECT id,total,paid_part,items FROM orders WHERE payment_status='unpaid' AND status<>'cancelled' AND owner_id=");
        sql.arg(owner).push(" AND id IN ");
        sql.ids(&ids).push(" ORDER BY id");
        let rows = sql.query().fetch_all(&mut *tx).await?;
        let mut orders = rows.iter().map(checkout::OpenOrder::from_row).collect::<Result<Vec<_>, _>>()?;
        let extra = checkout::apply(&mut orders, split, row.int("amount")? - row.int("tip")?);
        if extra > 0 {
            tracing::warn!("Bill payment {payment} paid {extra} more than was left on the bill: refund it to the guest.");
            sqlx::query("UPDATE payments SET attention='overpaid', refund=$1 WHERE id=$2").bind(extra).bind(payment).execute(&mut *tx).await?;
        }
        for order in &orders {
            let items = serde_json::to_string(&order.items).map_err(internal)?;
            let mut sql = Sql::new("UPDATE orders SET items=");
            sql.arg(items).push(", paid_part=").arg(order.paid_part).push(", updated_at=").arg(now);
            if order.paid_part >= order.total {
                sql.push(", payment_status='paid', payment_method=").arg(paid_with).push(", paid_at=").arg(now);
                sql.push(", status=").push(PAID_STATUS);
            }
            sql.push(" WHERE id=").arg(order.id);
            sql.query().execute(&mut *tx).await?;
        }
    } else if !ids.is_empty() {
        // Orders paid some other way while the guest paid by card: what they cost is paid twice.
        let mut sql = Sql::new("SELECT CAST(COALESCE(SUM(total-paid_part),0) AS BIGINT) AS owed FROM orders WHERE payment_status='unpaid' AND status<>'cancelled' AND owner_id=");
        sql.arg(owner).push(" AND id IN ");
        sql.ids(&ids);
        let open = sql.query().fetch_one(&mut *tx).await?.int("owed")?;
        let extra = row.int("amount")? - row.int("tip")? - open;
        if extra > 0 && !settled_elsewhere {
            tracing::warn!("Bill payment {payment} paid {extra} for orders that were already paid: refund it to the guest.");
            // Nothing left to pay: the orders were paid another way, or cancelled meanwhile (a kiosk
            // order the guest walked away from, paid late on a page that could not be closed).
            let reason = if open > 0 {
                "overpaid"
            } else {
                let mut sql = Sql::new("SELECT COUNT(*) AS cancelled_count FROM orders WHERE status='cancelled' AND owner_id=");
                sql.arg(owner).push(" AND id IN ");
                sql.ids(&ids);
                if sql.query().fetch_one(&mut *tx).await?.int("cancelled_count")? > 0 { "paid_after_cancel" } else { "paid_twice" }
            };
            sqlx::query("UPDATE payments SET attention=$1, refund=$2 WHERE id=$3").bind(reason).bind(extra).bind(payment).execute(&mut *tx).await?;
        }
        let mut sql = Sql::new("UPDATE orders SET payment_status='paid', payment_method=");
        sql.arg(paid_with).push(", paid_at=").arg(now).push(", updated_at=").arg(now).push(", status=").push(PAID_STATUS).push(" WHERE owner_id=").arg(owner);
        sql.push(" AND payment_status='unpaid' AND status<>'cancelled' AND id IN ");
        sql.ids(&ids);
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
    tracing::info!("Bill payment {payment} paid");
    Ok(())
}

async fn payment_view(st: &St, owner: i64, payment: i64) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT id,status,message,amount,tip,currency,provider,reader,method,qr,receipt_token,table_number,order_id,split FROM payments WHERE id=$1 AND owner_id=$2 AND kind='terminal'",
    )
        .bind(payment)
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Payment not found"))?;
    Ok(Json(row.json()?))
}

/// The payment's state, checked with the provider first. The staff screen asks every few seconds.
async fn status(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    // First only to stop here when the payment is not this restaurant's.
    let _ = payment_view(&st, user.restaurant_id, id).await?;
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
    let method = view["method"].as_str().unwrap_or("card").to_string();
    if method != "card" {
        if !staff_confirmed(&method) {
            cancel_code(&st, user.restaurant_id, id, &provider, &method).await?;
        }
        finish(&st, id, "cancelled", "Cancelled.").await?;
        return payment_view(&st, user.restaurant_id, id).await;
    }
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
                record_paid(&st, id, false).await?;
            }
        }
        "sumup" => {
            // Cancelling reaches the reader late; a payment made meanwhile is still recorded (refresh).
            let _ = sumup::call(&account.secret, Method::POST, &format!("/v0.1/merchants/{}/readers/{reader}/terminate", account.client_id), None).await;
        }
        _ => {}
    }
    finish(&st, id, "cancelled", "Cancelled.").await?;
    payment_view(&st, user.restaurant_id, id).await
}

/// Stops a payment with a code so it can no longer be paid; one paid in the meantime is recorded.
async fn cancel_code(st: &St, owner: i64, id: i64, provider: &str, method: &str) -> Result<(), ApiError> {
    let account = account(st, owner, provider).await?;
    let reference: String = {
        let mut c = st.db.acquire().await?;
        sqlx::query_scalar("SELECT reference FROM payments WHERE id=$1").bind(id).fetch_one(&mut *c).await?
    };
    let Ok(reference) = safe_id(&reference) else { return Ok(()) };
    match provider {
        "stripe" if reference.starts_with("pi_") => {
            let _ = stripe::call(&account.secret, &format!("/v1/payment_intents/{reference}/cancel"), Some(NO_FORM)).await;
        }
        "stripe" => {
            let _ = stripe::call(&account.secret, &format!("/v1/checkout/sessions/{reference}/expire"), Some(NO_FORM)).await;
        }
        "mollie" => mollie::cancel(&account.secret, reference).await,
        "razorpay" => razorpay::cancel(&account, reference).await,
        // A PayPal payment that is not captured takes no money.
        _ => {}
    }
    if let Ok(Outcome::Paid) = code_outcome(&account, method, reference).await {
        record_paid(st, id, false).await?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct CashBody {
    password: Option<String>,
}

/// A member of staff confirms with their password that the guest paid in cash, or that their
/// bank transfer arrived.
async fn confirm_cash(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<CashBody>) -> ApiResult {
    let Json(view) = payment_view(&st, user.restaurant_id, id).await?;
    if !staff_confirmed(view["method"].as_str().unwrap_or("")) {
        return Err(bad("This is not a cash payment or bank transfer."));
    }
    crate::auth::confirm_password(&st, user, &body.password).await?;
    if view["status"] == "pending" {
        record_paid(&st, id, false).await?;
    }
    payment_view(&st, user.restaurant_id, id).await
}

/// Test mode only: taps a test card on a simulated Stripe reader.
async fn simulate(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let Json(view) = payment_view(&st, user.restaurant_id, id).await?;
    let account = account(&st, user.restaurant_id, view["provider"].as_str().unwrap_or("")).await?;
    if account.provider != "stripe" || !account.test_mode {
        return Err(bad("Only simulated Stripe readers in test mode can be tapped from here. For a SumUp Virtual Solo, use its own page."));
    }
    let reader = view["reader"].as_str().unwrap_or("").split_once(':').map(|(_, id)| id.to_string()).unwrap_or_default();
    stripe::call(&account.secret, &format!("/v1/test_helpers/terminal/readers/{}/present_payment_method", safe_id(&reader)?), Some(NO_FORM)).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    // Checked now, even if the staff screen asked a moment ago.
    if let Err(error) = check(&st, id).await {
        tracing::warn!("Could not check card reader payment {id}: {}", error.detail);
    }
    payment_view(&st, user.restaurant_id, id).await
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
