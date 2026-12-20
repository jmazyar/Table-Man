//! Orders: placement by guests and staff, the staff order queue, status changes and payments.

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{auth::AuthUser, db::*, error::*, util::*, St};

pub const STATUSES: [&str; 6] = ["new", "accepted", "preparing", "ready", "completed", "cancelled"];
const COLUMNS: &str = "id,table_number,items,total,currency,status,fulfillment,payment_method,payment_status,paid_at,\
    delivery_name,delivery_phone,delivery_address,note,source,created_at,updated_at";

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
    /// For orders paid online: the guest page to come back to after paying.
    pub return_url: Option<String>,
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

/// Places an order. Prices come from the menu, never from the request. `source` is "guest" or "staff".
pub async fn create(st: &St, restaurant_id: i64, order: OrderRequest, source: &str) -> ApiResult {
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

    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let restaurant = sqlx::query("SELECT tables_count,currency,delivery_enabled,accept_cash,accept_card,ordering_enabled FROM owners WHERE id=$1")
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
    for id in ids {
        let (name, price) = available.get(&id).ok_or_else(|| bad("Menu has changed, please refresh"))?;
        items.push(json!({"id": id, "name": name, "price": price}));
        total += price;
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
    let mut sql = Sql::new("INSERT INTO orders (owner_id,table_number,items,total,currency,fulfillment,delivery_name,delivery_phone,delivery_address,payment_method,note,public_token,source,status,created_at,updated_at) VALUES (");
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
        .arg(fulfillment)
        .push(",")
        .arg(if delivery { name } else { None })
        .push(",")
        .arg(if delivery { phone } else { None })
        .push(",")
        .arg(if delivery { address } else { None })
        .push(",")
        .arg(payment)
        .push(",")
        .arg(trim_to_none(&order.note))
        .push(",")
        .arg(random_token(18))
        .push(",")
        .arg(source)
        .push(",")
        // An order paid online reaches the kitchen once the payment has gone through.
        .arg(if online { "awaiting_payment" } else { "new" })
        .push(",")
        .arg(now)
        .push(",")
        .arg(now)
        .push(") RETURNING id,status,public_token");
    let row = sql.query().fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(json!({"id": row.int("id")?, "status": row.text("status")?, "token": row.text("public_token")?, "total": total, "currency": currency})))
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/orders", get(list).post(add))
        .route("/orders/{id}", put(set_status))
        .route("/orders/{id}/payment", put(set_payment))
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
    let updated = sqlx::query("UPDATE orders SET status=$1, updated_at=$2 WHERE id=$3 AND owner_id=$4")
        .bind(status)
        .bind(now_ms())
        .bind(id)
        .bind(user.restaurant_id)
        .execute(&mut *c)
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(not_found("Order not found"));
    }
    ok()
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
    sql.push(" WHERE id=").arg(id).push(" AND owner_id=").arg(user.restaurant_id);
    let mut c = st.db.acquire().await?;
    if sql.query().execute(&mut *c).await?.rows_affected() == 0 {
        return Err(not_found("Order not found"));
    }
    ok()
}
