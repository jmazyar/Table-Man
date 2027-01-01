//! Orders: placement by guests and staff, the staff order queue, status changes and payments, and
//! kitchen tickets, printed on the kitchen's network printer when the kitchen accepts an order.

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{TimeZone, Utc};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{auth::AuthUser, db::*, error::*, util::*, St};

pub const STATUSES: [&str; 6] = ["new", "accepted", "preparing", "ready", "completed", "cancelled"];
const COLUMNS: &str = "id,table_number,items,total,currency,status,fulfillment,payment_method,payment_status,paid_at,\
    delivery_name,delivery_phone,delivery_address,note,source,external_service,external_id,courier,courier_status,courier_url,daily_number,created_at,updated_at";

#[derive(Deserialize)]
pub struct OrderRequest {
    #[serde(default, deserialize_with = "de::int")]
    table_number: Option<i64>,
    items: Option<Vec<Value>>,
    fulfillment: Option<String>,
    delivery_name: Option<String>,
    delivery_phone: Option<String>,
    delivery_address: Option<String>,
    pub payment_method: Option<String>,
    note: Option<String>,
    /// Staff typing in an order from a delivery app: the app (such as "glovo"), and its order
    /// number if they have it. The app has been paid; a courier collects it.
    app: Option<String>,
    app_order: Option<String>,
    /// For orders paid online: the guest page to come back to after paying.
    pub return_url: Option<String>,
    /// A code the device made for this order. Sent again (the answer was lost on the way), the
    /// order already placed is returned instead of a second one.
    request_id: Option<String>,
}

/// A request body that changes a status, such as `{"status": "completed"}`.
#[derive(Deserialize)]
pub struct StatusBody {
    pub status: Option<String>,
}

impl StatusBody {
    pub fn value(&self) -> Result<String, ApiError> {
        required(&self.status, usize::MAX)
    }
}

/// Places an order. Prices come from the menu, never from the request. `source` is "guest" or
/// "staff" ("kiosk" or "self_checkout" through `create_as`).
pub async fn create(st: &St, restaurant_id: i64, order: OrderRequest, source: &str) -> ApiResult {
    create_as(st, restaurant_id, order, source, None).await
}

/// Places an order with the status it starts in, for the kiosk (kiosk.rs): "awaiting_payment" while
/// the guest pays at the kiosk, "completed" for goods a guest scanned and already has. Every order
/// gets the day's next short number.
pub async fn create_as(st: &St, restaurant_id: i64, order: OrderRequest, source: &str, status: Option<&str>) -> ApiResult {
    if order.table_number.is_some_and(|table| table < 1) {
        return Err(invalid());
    }
    let ids: Vec<i64> = match &order.items {
        Some(items) if !items.is_empty() && items.len() <= 100 => items.iter().map(|v| v.as_i64().ok_or_else(invalid)).collect::<Result<_, _>>()?,
        _ => return Err(invalid()),
    };
    optional(&order.delivery_name, 120)?;
    optional(&order.delivery_phone, 60)?;
    optional(&order.delivery_address, 500)?;
    optional(&order.note, 300)?;
    optional(&order.app_order, 60)?;
    let app = trim_to_none(&order.app);
    let app_order = trim_to_none(&order.app_order);
    let request_id = trim_to_none(&order.request_id);
    if request_id.as_deref().is_some_and(|id| id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
        return Err(invalid());
    }
    if let Some(app) = app.as_deref() {
        let known = app.len() <= 30 && app.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if source != "staff" || !known || order.table_number.is_some() || order.payment_method.is_some() {
            return Err(invalid());
        }
    }

    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    if let Some(request) = request_id.as_deref() {
        let placed = sqlx::query("SELECT id,status,public_token,total,currency,daily_number FROM orders WHERE owner_id=$1 AND request_id=$2")
            .bind(restaurant_id)
            .bind(request)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(row) = placed {
            return Ok(Json(json!({"id": row.int("id")?, "status": row.text("status")?, "token": row.text("public_token")?,
                "total": row.int("total")?, "currency": row.text("currency")?, "number": row.int_opt("daily_number")?, "repeated": true})));
        }
    }
    let restaurant = sqlx::query("SELECT tables_count,currency,delivery_enabled,accept_cash,accept_card,ordering_enabled,tax_rate,tax_added,timezone FROM owners WHERE id=$1")
        .bind(restaurant_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| not_found("Restaurant not found"))?;
    if source == "guest" && !restaurant.flag("ordering_enabled")? {
        return Err(bad("This restaurant does not take orders online. Please order with a member of staff."));
    }
    if let Some(table) = order.table_number {
        if table > restaurant.int("tables_count")? {
            return Err(not_found("Table not found"));
        }
    }
    if let (Some(app), Some(number)) = (app.as_deref(), app_order.as_deref()) {
        let exists = sqlx::query("SELECT id FROM orders WHERE owner_id=$1 AND external_service=$2 AND external_id=$3")
            .bind(restaurant_id)
            .bind(app)
            .bind(number)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(row) = exists {
            return Err(conflict(format!("This app order is already in TableMan as order #{}.", row.int("id")?)));
        }
    }
    let requested = order.fulfillment.as_deref();
    let fulfillment = if order.table_number.is_some() { "table" } else { requested.unwrap_or("takeaway") };
    if !["table", "eat_in", "takeaway", "delivery"].contains(&fulfillment)
        || (fulfillment == "table" && order.table_number.is_none())
        || (order.table_number.is_some() && requested.is_some_and(|f| f != "table"))
    {
        return Err(bad("Invalid order type"));
    }
    let delivery = fulfillment == "delivery";
    if delivery && !restaurant.flag("delivery_enabled")? {
        return Err(bad("Delivery is not available"));
    }
    let (name, phone, address) = (trim_to_none(&order.delivery_name), trim_to_none(&order.delivery_phone), trim_to_none(&order.delivery_address));
    if delivery && (name.is_none() || phone.is_none() || address.is_none()) {
        return Err(bad("Enter a name, phone number and delivery address"));
    }
    let payment = trim_to_none(&order.payment_method);
    let online = payment.as_deref() == Some("online");
    if online {
        if source != "guest" || !crate::payments::online_available(&mut tx, restaurant_id).await? {
            return Err(bad("This restaurant does not take online payments"));
        }
    } else if let Some(method) = payment.as_deref() {
        if method != "cash" && method != "card" {
            return Err(bad("Invalid payment method"));
        }
        if !restaurant.flag(if method == "cash" { "accept_cash" } else { "accept_card" })? {
            return Err(bad("This payment method is not available"));
        }
    }

    let mut available = HashMap::new();
    for row in sqlx::query("SELECT id,name,price FROM menu WHERE owner_id=$1 AND available<>0").bind(restaurant_id).fetch_all(&mut *tx).await? {
        available.insert(row.int("id")?, (row.text("name")?, row.int("price")?));
    }
    let mut items = Vec::new();
    let mut total: i64 = 0;
    // With tax added on top, each dish's price on the order includes its tax, and "net" keeps the
    // menu price: bills, splitting by dish and payments then work the same in both ways.
    let added = restaurant.flag("tax_added")?.then_some(restaurant.int("tax_rate")?).filter(|rate| *rate > 0);
    for id in ids {
        let (name, price) = available.get(&id).ok_or_else(|| bad("Menu has changed, please refresh"))?;
        match added {
            Some(rate) => {
                let gross = price + crate::checkout::added_tax(*price, rate);
                items.push(json!({"id": id, "name": name, "price": gross, "net": price}));
                total += gross;
            }
            None => {
                items.push(json!({"id": id, "name": name, "price": price}));
                total += price;
            }
        }
    }
    if total > i64::from(i32::MAX) {
        return Err(bad("Order total is too large"));
    }
    if let Some(table) = order.table_number {
        sqlx::query(
            "INSERT INTO restaurant_tables (owner_id,table_number,status) VALUES ($1,$2,'occupied') \
             ON CONFLICT (owner_id,table_number) DO UPDATE SET status='occupied' WHERE restaurant_tables.status='available'",
        )
        .bind(restaurant_id)
        .bind(table)
        .execute(&mut *tx)
        .await?;
    }
    let now = now_ms();
    let currency = restaurant.text("currency")?;
    let paid_in_app = app.is_some();
    // The day's next number, counted from midnight where the restaurant is. Orders are placed one
    // at a time (st.lock), so two never get the same number.
    let zone = crate::reservations::zone(&restaurant.text("timezone")?);
    let midnight = crate::reservations::start_of_day(zone, datetime(now).with_timezone(&zone).date_naive()).timestamp_millis();
    let number: i64 = sqlx::query("SELECT CAST(COALESCE(MAX(daily_number),0)+1 AS BIGINT) AS next_number FROM orders WHERE owner_id=$1 AND created_at >= $2")
        .bind(restaurant_id)
        .bind(midnight)
        .fetch_one(&mut *tx)
        .await?
        .int("next_number")?;
    let mut sql = Sql::new(
        "INSERT INTO orders (owner_id,table_number,items,total,currency,tax_rate,fulfillment,delivery_name,delivery_phone,delivery_address,payment_method,\
         payment_status,paid_at,external_service,external_id,note,public_token,source,status,created_at,updated_at,request_id,daily_number) VALUES (",
    );
    sql.arg(restaurant_id)
        .push(",")
        .arg(order.table_number)
        .push(",")
        .arg(serde_json::to_string(&items).map_err(internal)?)
        .push(",")
        .arg(total)
        .push(",")
        .arg(currency.as_str())
        .push(",")
        // The tax rate in force when the order was placed, for receipts and reports.
        .arg(restaurant.int("tax_rate")?)
        .push(",")
        .arg(fulfillment)
        .push(",")
        .arg(if delivery { name } else { None })
        .push(",")
        .arg(if delivery { phone } else { None })
        .push(",")
        .arg(if delivery { address } else { None })
        .push(",")
        .arg(if paid_in_app { Some("delivery_app".to_string()) } else { payment })
        .push(",")
        .arg(if paid_in_app { "paid" } else { "unpaid" })
        .push(",")
        .arg(paid_in_app.then_some(now))
        .push(",")
        .arg(app)
        .push(",")
        .arg(app_order)
        .push(",")
        .arg(trim_to_none(&order.note))
        .push(",")
        .arg(random_token(18))
        .push(",")
        .arg(source)
        .push(",")
        // An order paid online reaches the kitchen once the payment has gone through.
        .arg(status.unwrap_or(if online { "awaiting_payment" } else { "new" }))
        .push(",")
        .arg(now)
        .push(",")
        .arg(now)
        .push(",")
        .arg(request_id)
        .push(",")
        .arg(number)
        .push(") RETURNING id,status,public_token");
    let row = sql.query().fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(json!({"id": row.int("id")?, "status": row.text("status")?, "token": row.text("public_token")?, "total": total, "currency": currency, "number": number})))
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/orders", get(list).post(add))
        .route("/orders/{id}", put(set_status))
        .route("/orders/{id}/payment", put(set_payment))
        .route("/orders/{id}/ticket", post(reprint))
}

async fn list(State(st): State<St>, user: AuthUser, Query(query): Query<HashMap<String, String>>) -> ApiResult {
    let active = query_flag(query.get("active"))?;
    let status = query.get("status").filter(|s| !s.trim().is_empty());
    let mut sql = Sql::new(&format!("SELECT {COLUMNS} FROM orders WHERE owner_id="));
    sql.arg(user.restaurant_id);
    if active {
        sql.push(" AND status IN ('new','accepted','preparing','ready') ORDER BY id");
    } else if let Some(status) = status {
        if !STATUSES.contains(&status.as_str()) && status != "awaiting_payment" {
            return Err(bad("Invalid status"));
        }
        sql.push(" AND status=").arg(status).push(" ORDER BY id DESC LIMIT 200");
    } else {
        sql.push(" ORDER BY id DESC LIMIT 200");
    }
    let mut c = st.db.acquire().await?;
    let rows = sql.query().fetch_all(&mut *c).await?;
    Ok(Json(json!(rows.iter().map(|row| row.json()).collect::<Result<Vec<_>, _>>()?)))
}

/// Staff place an order on behalf of a table or a walk-in guest.
async fn add(State(st): State<St>, user: AuthUser, Body(order): Body<OrderRequest>) -> ApiResult {
    create(&st, user.restaurant_id, order, "staff").await
}

async fn set_status(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<StatusBody>) -> ApiResult {
    let status = body.value()?;
    if !STATUSES.contains(&status.as_str()) {
        return Err(bad("Invalid status"));
    }
    let mut c = st.db.acquire().await?;
    let previous: String = sqlx::query_scalar("SELECT status FROM orders WHERE id=$1 AND owner_id=$2")
        .bind(id)
        .bind(user.restaurant_id)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Order not found"))?;
    // Only if nobody changed it since it was read: two devices accepting the same order at once
    // would otherwise print two kitchen tickets and tell a delivery app twice.
    let updated = sqlx::query("UPDATE orders SET status=$1, updated_at=$2 WHERE id=$3 AND owner_id=$4 AND status=$5")
        .bind(status.as_str())
        .bind(now_ms())
        .bind(id)
        .bind(user.restaurant_id)
        .bind(previous.as_str())
        .execute(&mut *c)
        .await?
        .rows_affected();
    if updated == 0 {
        let current: Option<String> = sqlx::query_scalar("SELECT status FROM orders WHERE id=$1 AND owner_id=$2")
            .bind(id)
            .bind(user.restaurant_id)
            .fetch_optional(&mut *c)
            .await?;
        return match current {
            None => Err(not_found("Order not found")),
            // Another device made the same change first, and did the printing and telling.
            Some(current) if current == status => ok(),
            Some(_) => Err(conflict("This order was just changed on another device. Refresh and try again.")),
        };
    }
    drop(c);
    // An order from a delivery app: the app hears of the change.
    if previous != status {
        tokio::spawn(crate::services::order_changed(st.clone(), user.restaurant_id, id, status.clone(), previous.clone()));
    }
    // The kitchen accepted it: its ticket prints in the background.
    if status == "accepted" && previous == "new" {
        let st = st.clone();
        let owner = user.restaurant_id;
        tokio::spawn(async move {
            if let Err(error) = print_ticket(&st, owner, id, false).await {
                tracing::warn!("Kitchen ticket for order {id} not printed: {}", error.detail);
            }
        });
    }
    ok()
}

/// Prints an order's kitchen ticket again.
async fn reprint(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    print_ticket(&st, user.restaurant_id, id, true).await?;
    ok()
}

/// Prints an order's kitchen ticket on the kitchen printer. Without one, nothing happens unless
/// the ticket was asked for.
async fn print_ticket(st: &St, owner: i64, id: i64, asked: bool) -> Result<(), ApiError> {
    let (printer, data) = {
        let mut c = st.db.acquire().await?;
        let row = sqlx::query(
            "SELECT o.id,o.table_number,o.items,o.fulfillment,o.note,o.source,o.daily_number,o.created_at,r.kitchen_printer,r.timezone FROM orders o \
             JOIN owners r ON r.id=o.owner_id WHERE o.id=$1 AND o.owner_id=$2",
        )
        .bind(id)
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Order not found"))?;
        let Some(printer) = row.text_opt("kitchen_printer")? else {
            return if asked { Err(bad("No kitchen printer is set up. Add one under More → Checkout screen.")) } else { Ok(()) };
        };
        (printer, ticket(&row)?)
    };
    crate::checkout::send_to_printer(&printer, &data).await
}

/// Words of `text` in lines at most `width` characters long.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The kitchen ticket: where it goes, the order number and time, the dishes and the note.
fn ticket(row: &sqlx::any::AnyRow) -> Result<Vec<u8>, ApiError> {
    let title = match row.int_opt("table_number")? {
        Some(table) => format!("Table {table}"),
        None => match row.text("fulfillment")?.as_str() {
            "takeaway" => "Takeaway".to_string(),
            "delivery" => "Delivery".to_string(),
            "eat_in" => "Eat in".to_string(),
            _ => "Order".to_string(),
        },
    };
    let zone: chrono_tz::Tz = row.text("timezone")?.parse().unwrap_or(chrono_tz::UTC);
    let time = Utc.timestamp_millis_opt(row.int("created_at")?).single().map(|t| t.with_timezone(&zone).format("%H:%M").to_string()).unwrap_or_default();
    let mut heading = vec![format!("Order #{} - {time}", row.int("id")?)];
    // The number the guest was given, so the kitchen can call it out.
    if let Some(number) = row.int_opt("daily_number")? {
        let from = if row.text("source")? == "kiosk" { " (kiosk)" } else { "" };
        heading.push(format!("No. {number}{from}"));
    }
    let items: Vec<Value> = serde_json::from_str(&row.text("items")?).unwrap_or_default();
    let mut counts: Vec<(String, i64)> = Vec::new();
    for item in &items {
        let name = item["name"].as_str().unwrap_or("Item").to_string();
        match counts.iter_mut().find(|(n, _)| *n == name) {
            Some(entry) => entry.1 += 1,
            None => counts.push((name, 1)),
        }
    }
    let width = crate::checkout::RECEIPT_WIDTH;
    let mut body: Vec<String> = counts.iter().flat_map(|(name, count)| wrap(&format!("{count} x {name}"), width)).collect();
    if let Some(note) = row.text_opt("note")? {
        body.push(String::new());
        body.extend(wrap(&format!("NOTE: {note}"), width));
    }
    Ok(crate::checkout::escpos_document(&title, &heading, &body))
}

#[derive(Deserialize)]
struct Payment {
    payment_status: Option<String>,
    payment_method: Option<String>,
}

async fn set_payment(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<Payment>) -> ApiResult {
    let status = required(&body.payment_status, usize::MAX)?;
    if status != "paid" && status != "unpaid" {
        return Err(bad("Invalid payment status"));
    }
    if body.payment_method.as_deref().is_some_and(|m| !["cash", "card", "other"].contains(&m)) {
        return Err(bad("Invalid payment method"));
    }
    let now = now_ms();
    let mut sql = Sql::new("UPDATE orders SET payment_status=");
    sql.arg(status.as_str())
        .push(", paid_at=")
        .arg(if status == "paid" { Some(now) } else { None })
        .push(", updated_at=")
        .arg(now);
    if let Some(method) = &body.payment_method {
        sql.push(", payment_method=").arg(method);
    }
    if status == "paid" {
        // An order waiting for its payment (online or at the kiosk) that staff settle by hand goes
        // on as if paid there, instead of staying hidden and being cancelled as unpaid.
        // Self-checkout goods waiting at the counter are done once paid.
        sql.push(
            ", status=CASE WHEN status='ready' AND source='self_checkout' THEN 'completed' \
             WHEN status<>'awaiting_payment' THEN status WHEN source='self_checkout' THEN 'completed' ELSE 'new' END",
        );
    }
    sql.push(" WHERE id=").arg(id).push(" AND owner_id=").arg(user.restaurant_id);
    let mut c = st.db.acquire().await?;
    if sql.query().execute(&mut *c).await?.rows_affected() == 0 {
        return Err(not_found("Order not found"));
    }
    ok()
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn notes_are_wrapped_to_the_paper() {
        let lines = wrap("NOTE: one risotto without cheese and the soup very hot please", 20);
        assert!(lines.iter().all(|l| l.chars().count() <= 20), "{lines:?}");
        assert_eq!(lines.join(" "), "NOTE: one risotto without cheese and the soup very hot please");
    }
}
