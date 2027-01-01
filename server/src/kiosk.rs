//! The self-order kiosk and the self-checkout: a touch screen in the restaurant, signed in with a
//! staff account, where guests order by themselves like at a fast-food ordering machine, or scan
//! the barcodes of products like at a supermarket's self-checkout, pay and get a number.
//!
//! The order is placed like any other (orders.rs), marked as coming from the kiosk, and gets the
//! day's short number. A guest paying at the kiosk, on its card reader or with a code on their
//! phone, pays it with a bill payment of terminals.rs: until then the order waits as
//! "awaiting_payment", so the kitchen only sees paid orders, and one left unpaid is cancelled with
//! the online orders (payments.rs). A guest paying at the counter sends it in unpaid; staff settle
//! it as usual. The number prints on the receipt printer when one is set up.

use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use chrono::{TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

pub fn routes() -> Router<St> {
    Router::new()
        .route("/kiosk", get(settings).put(save))
        .route("/kiosk/orders", post(place))
        .route("/kiosk/orders/{id}/counter", post(at_counter))
        .route("/kiosk/orders/{id}/cancel", post(cancel))
        .route("/kiosk/orders/{id}/print", post(print))
}

/// What the kiosk offers, kept as JSON in owners.kiosk_settings. Everything is on until a manager
/// turns it off.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Settings {
    /// Paying on the card reader at the kiosk.
    #[serde(default = "yes")]
    card: bool,
    /// Paying with a code on the guest's phone: a payment page or a bank transfer code.
    #[serde(default = "yes")]
    qr: bool,
    /// Paying at the counter: the order goes in unpaid.
    #[serde(default = "yes")]
    counter: bool,
    /// Printing the guest's number on the receipt printer.
    #[serde(default = "yes")]
    print: bool,
    #[serde(default = "yes")]
    eat_in: bool,
    #[serde(default = "yes")]
    takeaway: bool,
}

fn yes() -> bool {
    true
}

async fn stored(c: &mut Conn, owner: i64) -> Result<Settings, ApiError> {
    let text: Option<String> = sqlx::query_scalar("SELECT kiosk_settings FROM owners WHERE id=$1")
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    // Unreadable settings count as none: everything on.
    let text = text.filter(|t| serde_json::from_str::<Settings>(t).is_ok()).unwrap_or_else(|| "{}".into());
    serde_json::from_str(&text).map_err(internal)
}

/// The kiosk's settings, for the kiosk itself and its settings page.
async fn settings(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut c = st.db.acquire().await?;
    Ok(Json(json!(stored(&mut c, user.restaurant_id).await?)))
}

#[derive(Deserialize)]
struct Change {
    #[serde(default, deserialize_with = "de::flag")]
    card: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    qr: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    counter: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    print: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    eat_in: Option<bool>,
    #[serde(default, deserialize_with = "de::flag")]
    takeaway: Option<bool>,
}

/// Changes what the kiosk offers; what is left out stays as it is. Managers and owners.
async fn save(State(st): State<St>, user: AuthUser, Body(body): Body<Change>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let mut s = stored(&mut c, owner).await?;
    for (field, value) in [
        (&mut s.card, body.card),
        (&mut s.qr, body.qr),
        (&mut s.counter, body.counter),
        (&mut s.print, body.print),
        (&mut s.eat_in, body.eat_in),
        (&mut s.takeaway, body.takeaway),
    ] {
        if let Some(value) = value {
            *field = value;
        }
    }
    if !(s.card || s.qr || s.counter) {
        return Err(bad("Keep at least one way to pay."));
    }
    if !(s.eat_in || s.takeaway) {
        return Err(bad("Offer eating here, taking away, or both."));
    }
    sqlx::query("UPDATE owners SET kiosk_settings=$1 WHERE id=$2").bind(json!(s).to_string()).bind(owner).execute(&mut *c).await?;
    Ok(Json(json!(s)))
}

#[derive(Deserialize)]
struct Place {
    items: Option<Vec<Value>>,
    /// "eat_in" or "takeaway"; the self-checkout's goods are always taken away.
    fulfillment: Option<String>,
    /// "now": paid at the kiosk next, or "counter".
    pay: Option<String>,
    /// From the self-checkout, where guests scanned what they already have.
    #[serde(default, deserialize_with = "de::flag")]
    scan: Option<bool>,
    request_id: Option<String>,
}

/// Places the guest's order. Sent again with the same request id, the order already placed is
/// returned, with its number.
async fn place(State(st): State<St>, user: AuthUser, Body(body): Body<Place>) -> ApiResult {
    let owner = user.restaurant_id;
    let s = {
        let mut c = st.db.acquire().await?;
        crate::addons::require(&mut c, owner, "kiosk").await?;
        stored(&mut c, owner).await?
    };
    let scan = body.scan.unwrap_or(false);
    let fulfillment = if scan { "takeaway" } else { body.fulfillment.as_deref().unwrap_or("") };
    let offered = match fulfillment {
        "eat_in" => s.eat_in,
        "takeaway" => s.takeaway || scan,
        _ => false,
    };
    if !offered {
        return Err(bad("Choose eat here or take away."));
    }
    let status = match body.pay.as_deref() {
        Some("now") if s.card || s.qr => "awaiting_payment",
        // Scanned goods are in the guest's hands already: nothing for the kitchen. They wait as
        // ready in the Orders list until the counter takes the payment.
        Some("counter") if s.counter => {
            if scan {
                "ready"
            } else {
                "new"
            }
        }
        _ => return Err(bad("This way to pay is not offered here.")),
    };
    let order = serde_json::from_value(json!({"items": body.items, "fulfillment": fulfillment, "request_id": body.request_id})).map_err(|_| invalid())?;
    crate::orders::create_as(&st, owner, order, if scan { "self_checkout" } else { "kiosk" }, Some(status)).await
}

/// An order of the kiosk, with its number.
async fn view(c: &mut Conn, owner: i64, id: i64) -> ApiResult {
    let row = sqlx::query("SELECT id,status,payment_status,total,currency,daily_number FROM orders WHERE id=$1 AND owner_id=$2 AND source IN ('kiosk','self_checkout')")
        .bind(id)
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Order not found"))?;
    Ok(Json(json!({
        "id": row.int("id")?, "status": row.text("status")?, "payment_status": row.text("payment_status")?,
        "total": row.int("total")?, "currency": row.text("currency")?, "number": row.int_opt("daily_number")?,
    })))
}

/// The guest chose to pay at the counter after all: the order goes in unpaid.
async fn at_counter(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let owner = user.restaurant_id;
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    if !stored(&mut c, owner).await?.counter {
        return Err(bad("This way to pay is not offered here."));
    }
    sqlx::query(
        "UPDATE orders SET status=CASE WHEN source='self_checkout' THEN 'ready' ELSE 'new' END, updated_at=$1 \
         WHERE id=$2 AND owner_id=$3 AND status='awaiting_payment' AND source IN ('kiosk','self_checkout')",
    )
    .bind(now_ms())
    .bind(id)
    .bind(owner)
    .execute(&mut *c)
    .await?;
    let Json(order) = view(&mut c, owner, id).await?;
    if order["status"] == "cancelled" {
        return Err(bad("This order was cancelled. Please order again."));
    }
    Ok(Json(order))
}

/// The guest gave up before paying, or walked away: the order is dropped.
async fn cancel(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let owner = user.restaurant_id;
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    sqlx::query(
        "UPDATE orders SET status='cancelled', updated_at=$1 \
         WHERE id=$2 AND owner_id=$3 AND status='awaiting_payment' AND payment_status='unpaid' AND source IN ('kiosk','self_checkout')",
    )
    .bind(now_ms())
    .bind(id)
    .bind(owner)
    .execute(&mut *c)
    .await?;
    view(&mut c, owner, id).await
}

/// Prints the guest's number, with what they ordered and whether it is paid, on the receipt printer.
async fn print(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let owner = user.restaurant_id;
    let (printer, data) = {
        let mut c = st.db.acquire().await?;
        if !stored(&mut c, owner).await?.print {
            return Err(bad("Printing numbers is turned off for the kiosk."));
        }
        let printer = crate::checkout::printer(&mut c, owner).await?;
        let row = sqlx::query(
            "SELECT o.id,o.items,o.total,o.currency,o.fulfillment,o.payment_status,o.status,o.daily_number,o.created_at,r.name,r.timezone \
             FROM orders o JOIN owners r ON r.id=o.owner_id WHERE o.id=$1 AND o.owner_id=$2 AND o.source IN ('kiosk','self_checkout')",
        )
        .bind(id)
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Order not found"))?;
        if ["awaiting_payment", "cancelled"].contains(&row.text("status")?.as_str()) {
            return Err(bad("This order is not placed yet."));
        }
        (printer, ticket(&row)?)
    };
    crate::checkout::send_to_printer(&printer, &data).await?;
    ok()
}

/// The guest's ticket: the restaurant, the number in large figures, what they ordered, the total,
/// and whether it is paid or still to pay at the counter.
fn ticket(row: &sqlx::any::AnyRow) -> Result<Vec<u8>, ApiError> {
    let width = crate::checkout::RECEIPT_WIDTH;
    let line = |left: &str, right: &str| {
        let space = width.saturating_sub(right.chars().count() + 1);
        let left: String = left.chars().take(space).collect();
        format!("{left:<space$} {right}")
    };
    let zone = crate::reservations::zone(&row.text("timezone")?);
    let time = Utc.timestamp_millis_opt(row.int("created_at")?).single().map(|t| t.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
    let number = row.int_opt("daily_number")?.unwrap_or(row.int("id")?);
    let place = match row.text("fulfillment")?.as_str() {
        "eat_in" => "Eat here",
        _ => "Take away",
    };
    let put = |out: &mut Vec<u8>, text: &str| {
        out.extend(crate::checkout::printable(text));
        out.push(b'\n');
    };
    // ESC/POS: reset, centred, the name in double size, then the number in four times the size.
    let mut out: Vec<u8> = vec![0x1b, b'@', 0x1b, b'a', 1, 0x1d, b'!', 0x11];
    put(&mut out, &row.text("name")?);
    out.extend([0x1d, b'!', 0]);
    put(&mut out, "");
    put(&mut out, "Your number");
    out.extend([0x1d, b'!', 0x33]);
    put(&mut out, &number.to_string());
    out.extend([0x1d, b'!', 0]);
    put(&mut out, &format!("{place} - Order #{}", row.int("id")?));
    put(&mut out, &time);
    put(&mut out, "");
    out.extend([0x1b, b'a', 0]);
    let items: Vec<Value> = serde_json::from_str(&row.text("items")?).unwrap_or_default();
    let mut counts: Vec<(String, i64, i64)> = Vec::new();
    for item in &items {
        let name = item["name"].as_str().unwrap_or("Item").to_string();
        let price = item["price"].as_i64().unwrap_or(0);
        match counts.iter_mut().find(|(n, p, _)| *n == name && *p == price) {
            Some(entry) => entry.2 += 1,
            None => counts.push((name, price, 1)),
        }
    }
    for (name, price, count) in &counts {
        put(&mut out, &line(&format!("{count} x {name}"), &money(price * count)));
    }
    put(&mut out, &"-".repeat(width));
    put(&mut out, &line(&format!("TOTAL {}", row.text("currency")?), &money(row.int("total")?)));
    put(&mut out, "");
    out.extend([0x1b, b'a', 1]);
    if row.text("payment_status")? == "paid" {
        put(&mut out, "PAID - Thank you!");
    } else {
        put(&mut out, "Please pay at the counter.");
    }
    put(&mut out, "We will call your number.");
    out.extend([0x1b, b'd', 4, 0x1d, b'V', 66, 0]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_start_with_everything_on() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.card && s.qr && s.counter && s.print && s.eat_in && s.takeaway);
        let s: Settings = serde_json::from_str(r#"{"qr": false, "takeaway": false}"#).unwrap();
        assert!(!s.qr && !s.takeaway && s.card && s.eat_in);
    }
}
