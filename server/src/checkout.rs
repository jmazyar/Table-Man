//! The checkout screen: a touch screen at the counter where guests find their table or order,
//! review the bill, choose how to pay and get a receipt, like a supermarket's self-checkout.
//!
//! The methods offered depend on the restaurant's currency and on the accounts it connected
//! (payments.rs): a card reader, WeChat Pay or PayNow codes that the guest's app scans straight
//! from the screen, a code that opens a payment page on the guest's phone (Alipay, GrabPay,
//! iDEAL, TWINT, PayPal, UPI through Razorpay, Mercado Pago, Paystack and more), or cash that a
//! member of staff confirms. The payments
//! themselves are bill payments of terminals.rs. Receipts are printed through the browser or sent
//! to a network receipt printer, and every payment has a receipt page the guest can open by QR.

use std::time::Duration;

use axum::{
    extract::{Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

/// How the guest pays with a method.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// On a card reader.
    Reader,
    /// The guest's app scans a code shown on the screen.
    Scan,
    /// The code opens a payment page on the guest's phone.
    Phone,
    /// At the counter; staff confirm it.
    Cash,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::Reader => "reader",
            Kind::Scan => "scan",
            Kind::Phone => "phone",
            Kind::Cash => "cash",
        }
    }
}

pub struct Method {
    /// "card", "cash", or "<provider>:<the provider's name for the method>".
    pub id: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    /// The currencies it takes; empty for all of TableMan's.
    pub currencies: &'static [&'static str],
    /// What the guest does, shown under the code.
    pub hint: &'static str,
}

const ALL: &[&str] = &[];
const PHONE: &str = "Scan this code with your phone's camera and pay on the page that opens.";

/// Every method the checkout screen knows, in the order shown. A method offered by two connected
/// providers (such as iDEAL through Stripe and Mollie) is shown once.
pub const METHODS: &[Method] = &[
    Method { id: "card", label: "Card", kind: Kind::Reader, currencies: ALL, hint: "Tap, insert or swipe your card, phone or watch on the card reader." },
    Method { id: "stripe:wechat_pay", label: "WeChat Pay", kind: Kind::Scan, currencies: &["AUD", "CAD", "CHF", "CNY", "EUR", "GBP", "HKD", "SGD", "USD"], hint: "Open WeChat, tap + and Scan, and scan this code." },
    Method { id: "stripe:alipay", label: "Alipay", kind: Kind::Phone, currencies: &["AUD", "CAD", "CNY", "EUR", "GBP", "HKD", "SGD", "USD"], hint: "Scan this code with your phone's camera; the page that opens continues in Alipay." },
    Method { id: "stripe:paynow", label: "PayNow · PayLah!", kind: Kind::Scan, currencies: &["SGD"], hint: "Scan this code with PayLah!, your bank's app or any PayNow app." },
    Method { id: "stripe:grabpay", label: "GrabPay", kind: Kind::Phone, currencies: &["SGD"], hint: PHONE },
    Method { id: "stripe:ideal", label: "iDEAL", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "mollie:ideal", label: "iDEAL", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "stripe:bancontact", label: "Bancontact", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "mollie:bancontact", label: "Bancontact", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "stripe:eps", label: "EPS", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "stripe:twint", label: "TWINT", kind: Kind::Phone, currencies: &["CHF"], hint: PHONE },
    Method { id: "mollie:twint", label: "TWINT", kind: Kind::Phone, currencies: &["CHF"], hint: PHONE },
    Method { id: "stripe:klarna", label: "Klarna", kind: Kind::Phone, currencies: &["AUD", "CAD", "CHF", "EUR", "GBP", "USD"], hint: PHONE },
    Method { id: "razorpay:link", label: "UPI · cards · net banking", kind: Kind::Phone, currencies: &["INR"], hint: "Scan this code with your phone's camera and pay with UPI (Google Pay, PhonePe, Paytm), a card or net banking." },
    Method { id: "mercadopago:checkout", label: "Mercado Pago", kind: Kind::Phone, currencies: &["ARS", "BRL", "COP", "MXN", "PEN"], hint: "Scan this code with your phone's camera and pay with Mercado Pago, Pix, a card or another local method." },
    Method { id: "paystack:checkout", label: "Card, bank or mobile money", kind: Kind::Phone, currencies: &["GHS", "KES", "NGN", "ZAR"], hint: "Scan this code with your phone's camera and pay with a card, bank transfer, USSD or mobile money." },
    Method { id: "paypal:paypal", label: "PayPal", kind: Kind::Phone, currencies: &["AUD", "BRL", "CAD", "CHF", "EUR", "GBP", "HKD", "MXN", "SGD", "USD"], hint: PHONE },
    Method { id: "stripe:card", label: "Card on your phone", kind: Kind::Phone, currencies: ALL, hint: "Scan this code with your phone's camera and pay with a card, Apple Pay or Google Pay." },
    Method { id: "mollie:creditcard", label: "Card on your phone", kind: Kind::Phone, currencies: ALL, hint: "Scan this code with your phone's camera and pay with a card, Apple Pay or Google Pay." },
    Method { id: "cash", label: "Cash", kind: Kind::Cash, currencies: ALL, hint: "Please pay at the counter. A member of staff confirms it here." },
];

pub fn method(id: &str) -> Option<&'static Method> {
    METHODS.iter().find(|m| m.id == id)
}

/// The receipt's name for how a bill was paid.
pub fn method_label(id: Option<&str>) -> &'static str {
    id.and_then(method).map_or("Card", |m| m.label)
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/checkout", get(settings).put(save))
        .route("/checkout/bill", get(bill))
        .route("/checkout/unlock", post(unlock))
        .route("/terminal-payments/{id}/print", post(print))
        .route("/receipts/{token}", get(public_receipt))
}

/// The methods this restaurant can offer: (method, hidden by the restaurant).
async fn offered(c: &mut Conn, owner: i64) -> Result<(String, Vec<(&'static Method, bool)>, Option<String>), ApiError> {
    let restaurant = sqlx::query("SELECT currency,checkout_hidden,receipt_printer FROM owners WHERE id=$1")
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    let currency = restaurant.text("currency")?;
    let hidden: Vec<String> = serde_json::from_str(&restaurant.text_opt("checkout_hidden")?.unwrap_or_default()).unwrap_or_default();
    let accounts = sqlx::query("SELECT provider,online_enabled FROM payment_accounts WHERE owner_id=$1").bind(owner).fetch_all(&mut *c).await?;
    let mut connected = Vec::new();
    let mut preferred = None;
    for row in &accounts {
        let provider = row.text("provider")?;
        if row.flag("online_enabled")? {
            preferred = Some(provider.clone());
        }
        connected.push(provider);
    }
    let usable = |m: &Method| -> bool {
        let provider_ok = match m.kind {
            Kind::Cash => true,
            Kind::Reader => connected.iter().any(|p| p == "stripe" || p == "sumup"),
            _ => m.id.split_once(':').is_some_and(|(p, _)| connected.iter().any(|c| c == p)),
        };
        provider_ok && (m.currencies.is_empty() || m.currencies.contains(&currency.as_str()))
    };
    let mut list: Vec<(&'static Method, bool)> = Vec::new();
    for m in METHODS.iter().filter(|m| usable(m)) {
        if let Some(index) = list.iter().position(|(other, _)| other.label == m.label) {
            // Shown once: through the provider that takes online payments, if it offers it.
            let provider = m.id.split_once(':').map(|(p, _)| p);
            if provider.is_some() && provider == preferred.as_deref() {
                list[index] = (m, hidden.iter().any(|h| h == m.id));
            }
            continue;
        }
        list.push((m, hidden.iter().any(|h| h == m.id)));
    }
    Ok((currency, list, restaurant.text_opt("receipt_printer")?))
}

async fn settings(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let (currency, list, printer) = offered(&mut c, user.restaurant_id).await?;
    let methods: Vec<Value> = list
        .iter()
        .map(|(m, hidden)| json!({"id": m.id, "label": m.label, "kind": m.kind.id(), "hint": m.hint, "hidden": hidden}))
        .collect();
    Ok(Json(json!({"currency": currency, "methods": methods, "receipt_printer": printer})))
}

#[derive(Deserialize)]
struct Save {
    hidden: Option<Vec<String>>,
    receipt_printer: Option<String>,
}

/// The receipt printer's address: a name or IP address, with an optional port (9100 if none).
fn printer_address(value: &str) -> Result<String, ApiError> {
    let ok = value.len() <= 100 && value.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c));
    if !ok {
        return Err(bad("Enter the printer's address, such as 192.168.1.50 or 192.168.1.50:9100."));
    }
    let has_port = match value.rsplit_once(':') {
        Some((host, port)) => (!host.contains(':') || host.ends_with(']')) && port.parse::<u16>().is_ok(),
        None => false,
    };
    Ok(if has_port { value.to_string() } else { format!("{value}:9100") })
}

/// The methods to leave off the screen, and the receipt printer. Managers and owners.
async fn save(State(st): State<St>, user: AuthUser, Body(body): Body<Save>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut sql = Sql::new("UPDATE owners SET id=id");
    if let Some(hidden) = &body.hidden {
        let known: Vec<&str> = hidden.iter().filter_map(|h| method(h).map(|m| m.id)).collect();
        sql.push(", checkout_hidden=").arg(json!(known).to_string());
    }
    if let Some(printer) = &body.receipt_printer {
        let printer = printer.trim();
        let value = if printer.is_empty() { None } else { Some(printer_address(printer)?) };
        sql.push(", receipt_printer=").arg(value);
    }
    sql.push(" WHERE id=").arg(owner);
    {
        let mut c = st.db.acquire().await?;
        sql.query().execute(&mut *c).await?;
    }
    settings(State(st), user).await
}

#[derive(Deserialize)]
struct Which {
    table: Option<String>,
    order: Option<String>,
}

/// Adds up item snapshots ({name, price}) into lines with a count, keeping the first-seen order.
fn lines(orders: &[Vec<Value>]) -> Vec<Value> {
    let mut lines: Vec<(String, i64, i64)> = Vec::new();
    for item in orders.iter().flatten() {
        let name = item["name"].as_str().unwrap_or("Item").to_string();
        let price = item["price"].as_i64().unwrap_or(0);
        match lines.iter_mut().find(|(n, p, _)| *n == name && *p == price) {
            Some(line) => line.2 += 1,
            None => lines.push((name, price, 1)),
        }
    }
    lines.into_iter().map(|(name, price, count)| json!({"name": name, "price": price, "count": count})).collect()
}

/// What a table or one order owes now, item by item, for the guest to review.
async fn bill(State(st): State<St>, user: AuthUser, Query(which): Query<Which>) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let mut sql = Sql::new("SELECT id,items,total,currency FROM orders WHERE owner_id=");
    sql.arg(user.restaurant_id).push(" AND payment_status='unpaid' AND status NOT IN ('cancelled','awaiting_payment')");
    let number = |value: &Option<String>| value.as_deref().map(|v| v.trim().parse::<i64>().map_err(|_| invalid())).transpose();
    let (table, order) = (number(&which.table)?, number(&which.order)?);
    let title = match (table, order) {
        (Some(table), None) => {
            sql.push(" AND table_number=").arg(table);
            format!("Table {table}")
        }
        (None, Some(order)) => {
            sql.push(" AND id=").arg(order);
            format!("Order #{order}")
        }
        _ => return Err(invalid()),
    };
    sql.push(" ORDER BY id");
    let rows = sql.query().fetch_all(&mut *c).await?;
    let mut items = Vec::new();
    let mut total = 0;
    let mut currencies: Vec<String> = Vec::new();
    for row in &rows {
        items.push(serde_json::from_str::<Vec<Value>>(&row.text("items")?).unwrap_or_default());
        total += row.int("total")?;
        let currency = row.text("currency")?;
        if !currencies.contains(&currency) {
            currencies.push(currency);
        }
    }
    if currencies.len() > 1 {
        return Err(bad("This bill has orders in more than one currency. Please pay at the counter."));
    }
    Ok(Json(json!({
        "title": title, "table_number": table, "order_id": order, "orders": rows.len(),
        "lines": lines(&items), "total": total, "currency": currencies.first(),
    })))
}

#[derive(Deserialize)]
struct Password {
    password: Option<String>,
}

/// Staff leave the checkout screen with their own password.
async fn unlock(State(st): State<St>, user: AuthUser, Body(body): Body<Password>) -> ApiResult {
    crate::auth::confirm_password(&st, user, &body.password).await?;
    ok()
}

/// A payment's receipt: the restaurant, what was paid for and how.
async fn receipt(c: &mut Conn, payment: &sqlx::any::AnyRow) -> Result<Value, ApiError> {
    let owner = payment.int("owner_id")?;
    let restaurant = sqlx::query("SELECT name,address,phone,timezone,google_review_url FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    let ids: Vec<i64> = serde_json::from_str(&payment.text_opt("order_ids")?.unwrap_or_default()).unwrap_or_default();
    let mut items = Vec::new();
    if !ids.is_empty() {
        let mut sql = Sql::new("SELECT items FROM orders WHERE owner_id=");
        sql.arg(owner).push(" AND id IN (");
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                sql.push(",");
            }
            sql.arg(*id);
        }
        sql.push(") ORDER BY id");
        for row in sql.query().fetch_all(&mut *c).await? {
            items.push(serde_json::from_str::<Vec<Value>>(&row.text("items")?).unwrap_or_default());
        }
    }
    let zone: Tz = restaurant.text("timezone")?.parse().unwrap_or(chrono_tz::UTC);
    let when = payment.int("updated_at")?;
    let local = Utc.timestamp_millis_opt(when).single().map(|t| t.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string());
    Ok(json!({
        "number": payment.int("id")?,
        "status": payment.text("status")?,
        "restaurant": {
            "name": restaurant.text("name")?, "address": restaurant.text_opt("address")?, "phone": restaurant.text_opt("phone")?,
            "review_url": restaurant.text_opt("google_review_url")?,
        },
        "table_number": payment.int_opt("table_number")?,
        "order_id": payment.int_opt("order_id")?,
        "lines": lines(&items),
        "amount": payment.int("amount")?,
        "currency": payment.text("currency")?,
        "method": method_label(payment.text_opt("method")?.as_deref()),
        "paid_at": iso(when),
        "local_time": local,
    }))
}

const RECEIPT_COLUMNS: &str = "id,owner_id,order_ids,status,table_number,order_id,amount,currency,method,updated_at";

async fn find_receipt(c: &mut Conn, token: &str) -> Result<sqlx::any::AnyRow, ApiError> {
    sqlx::query(&format!("SELECT {RECEIPT_COLUMNS} FROM payments WHERE receipt_token=$1 AND kind='terminal'"))
        .bind(token)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Receipt not found"))
}

/// The guest's own receipt page, opened from the code on the screen or after paying on the phone.
/// A payment still open is checked with the provider first.
async fn public_receipt(State(st): State<St>, P(token): P<String>) -> ApiResult {
    if token.len() < 16 || token.len() > 64 {
        return Err(not_found("Receipt not found"));
    }
    let (id, status) = {
        let mut c = st.db.acquire().await?;
        let row = find_receipt(&mut c, &token).await?;
        (row.int("id")?, row.text("status")?)
    };
    if status == "pending" {
        if let Err(error) = crate::terminals::refresh(&st, id).await {
            tracing::warn!("Could not check payment {id}: {}", error.detail);
        }
    }
    let mut c = st.db.acquire().await?;
    let row = find_receipt(&mut c, &token).await?;
    Ok(Json(receipt(&mut c, &row).await?))
}

/// The receipt as plain text lines `width` characters wide, for a receipt printer.
fn receipt_text(receipt: &Value, width: usize) -> Vec<String> {
    let money = |cents: i64| format!("{}.{:02}", cents / 100, (cents % 100).abs());
    let row = |left: &str, right: &str| {
        let space = width.saturating_sub(right.chars().count() + 1);
        let left: String = left.chars().take(space).collect();
        format!("{left:<space$} {right}")
    };
    let mut out = Vec::new();
    for item in receipt["lines"].as_array().into_iter().flatten() {
        let count = item["count"].as_i64().unwrap_or(1);
        let price = item["price"].as_i64().unwrap_or(0);
        out.push(row(&format!("{count} x {}", item["name"].as_str().unwrap_or("")), &money(count * price)));
    }
    out.push("-".repeat(width));
    let currency = receipt["currency"].as_str().unwrap_or("");
    out.push(row(&format!("TOTAL {currency}"), &money(receipt["amount"].as_i64().unwrap_or(0))));
    out.push(row("Paid by", receipt["method"].as_str().unwrap_or("")));
    out
}

/// Receipt printers know few characters beyond ASCII: others are printed as '?'.
fn printable(text: &str) -> Vec<u8> {
    text.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c as u8 } else { b'?' }).collect()
}

/// ESC/POS commands for a receipt, understood by most receipt printers.
fn escpos(receipt: &Value) -> Vec<u8> {
    const WIDTH: usize = 42;
    let mut out: Vec<u8> = vec![0x1b, b'@', 0x1b, b'a', 1, 0x1d, b'!', 0x11];
    out.extend(printable(receipt["restaurant"]["name"].as_str().unwrap_or("")));
    out.extend([b'\n', 0x1d, b'!', 0]);
    for field in ["address", "phone"] {
        if let Some(text) = receipt["restaurant"][field].as_str() {
            out.extend(printable(text));
            out.push(b'\n');
        }
    }
    let mut heading = format!("Receipt {}", receipt["number"]);
    if let Some(table) = receipt["table_number"].as_i64() {
        heading.push_str(&format!(" - Table {table}"));
    }
    out.extend(printable(&heading));
    out.push(b'\n');
    if let Some(time) = receipt["local_time"].as_str() {
        out.extend(printable(time));
        out.push(b'\n');
    }
    out.extend([b'\n', 0x1b, b'a', 0]);
    for line in receipt_text(receipt, WIDTH) {
        out.extend(printable(&line));
        out.push(b'\n');
    }
    out.extend([0x1b, b'a', 1]);
    out.extend(printable("\nThank you!\n"));
    // Feed and cut.
    out.extend([0x1b, b'd', 4, 0x1d, b'V', 66, 0]);
    out
}

/// Prints a paid bill's receipt on the restaurant's network receipt printer.
async fn print(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let (receipt, printer) = {
        let mut c = st.db.acquire().await?;
        let printer: Option<String> = sqlx::query_scalar("SELECT receipt_printer FROM owners WHERE id=$1").bind(user.restaurant_id).fetch_one(&mut *c).await?;
        let printer = printer.ok_or_else(|| bad("No receipt printer is set up. Add one under More → Checkout screen, or print through the browser."))?;
        let row = sqlx::query(&format!("SELECT {RECEIPT_COLUMNS} FROM payments WHERE id=$1 AND owner_id=$2 AND kind='terminal'"))
            .bind(id)
            .bind(user.restaurant_id)
            .fetch_optional(&mut *c)
            .await?
            .ok_or_else(|| not_found("Payment not found"))?;
        (receipt(&mut c, &row).await?, printer)
    };
    if receipt["status"] != "paid" {
        return Err(bad("This bill is not paid yet."));
    }
    let data = escpos(&receipt);
    let sent = tokio::time::timeout(Duration::from_secs(8), async {
        let mut stream = tokio::net::TcpStream::connect(printer.as_str()).await?;
        stream.write_all(&data).await?;
        stream.shutdown().await
    })
    .await;
    match sent {
        Ok(Ok(())) => ok(),
        Ok(Err(error)) => Err(bad(format!("The receipt printer at {printer} did not answer ({error}). Check that it is on and connected."))),
        Err(_) => Err(bad(format!("The receipt printer at {printer} did not answer. Check that it is on and connected."))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printer_addresses_get_the_usual_port() {
        assert_eq!(printer_address("192.168.1.50").unwrap(), "192.168.1.50:9100");
        assert_eq!(printer_address("192.168.1.50:9101").unwrap(), "192.168.1.50:9101");
        assert_eq!(printer_address("printer.local").unwrap(), "printer.local:9100");
        assert_eq!(printer_address("[fe80::1]:9100").unwrap(), "[fe80::1]:9100");
        assert!(printer_address("192.168.1.50/x").is_err());
    }

    #[test]
    fn every_method_is_known_once() {
        for m in METHODS {
            assert_eq!(METHODS.iter().filter(|o| o.id == m.id).count(), 1, "{}", m.id);
            assert!(m.currencies.iter().all(|c| CURRENCIES.contains(c)), "{}", m.id);
        }
    }

    #[test]
    fn receipts_fit_the_paper() {
        let receipt = json!({
            "lines": [{"name": "A very long dish name that does not fit on one receipt line", "price": 1250, "count": 2}],
            "amount": 2500, "currency": "SGD", "method": "PayNow · PayLah!",
        });
        let lines = receipt_text(&receipt, 42);
        assert!(lines.iter().all(|l| l.chars().count() <= 42));
        assert!(lines[0].ends_with("25.00"));
        assert_eq!(printable("Café 面"), b"Caf? ?".to_vec());
    }
}
