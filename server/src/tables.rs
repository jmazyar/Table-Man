//! Dining room: table status, open bills and settling a table.

use std::collections::{BTreeMap, HashMap};

use axum::{
    extract::State,
    routing::{get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{auth::AuthUser, db::*, error::*, orders::StatusBody, util::*, St};

const STATUSES: [&str; 4] = ["available", "occupied", "reserved", "cleaning"];

pub fn routes() -> Router<St> {
    Router::new()
        .route("/tables", get(list))
        .route("/tables/{number}", put(set_status))
        .route("/tables/{number}/bill", get(bill))
        .route("/tables/{number}/settle", post(settle))
}

async fn check_table(c: &mut Conn, owner: i64, number: i64) -> Result<(), ApiError> {
    let count: Option<i64> = sqlx::query_scalar("SELECT tables_count FROM owners WHERE id=$1").bind(owner).fetch_optional(&mut *c).await?;
    let count = count.ok_or_else(|| not_found("Not found"))?;
    if number < 1 || number > count {
        return Err(not_found("Table not found"));
    }
    Ok(())
}

/// Runs a "table_number, n" query and returns n by table.
async fn per_table(c: &mut Conn, sql: &str, owner: i64, currency: Option<&str>) -> Result<HashMap<i64, i64>, ApiError> {
    let mut query = sqlx::query(sql).bind(owner);
    if let Some(currency) = currency {
        query = query.bind(currency);
    }
    let mut result = HashMap::new();
    for row in query.fetch_all(&mut *c).await? {
        result.insert(row.int("table_number")?, row.int("n")?);
    }
    Ok(result)
}

async fn list(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.restaurant_id;
    let mut c = st.db.acquire().await?;
    let restaurant = sqlx::query("SELECT tables_count,currency FROM owners WHERE id=$1")
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    let currency = restaurant.text("currency")?;
    let mut status = HashMap::new();
    for row in sqlx::query("SELECT table_number,status FROM restaurant_tables WHERE owner_id=$1").bind(owner).fetch_all(&mut *c).await? {
        status.insert(row.int("table_number")?, row.text("status")?);
    }
    let active = per_table(
        &mut c,
        "SELECT table_number, COUNT(*) AS n FROM orders WHERE owner_id=$1 AND table_number IS NOT NULL \
         AND status IN ('new','accepted','preparing','ready') GROUP BY table_number",
        owner,
        None,
    )
    .await?;
    let requests = per_table(
        &mut c,
        "SELECT table_number, COUNT(*) AS n FROM service_requests WHERE owner_id=$1 AND status='new' GROUP BY table_number",
        owner,
        None,
    )
    .await?;
    let unpaid = per_table(
        &mut c,
        "SELECT table_number, CAST(SUM(total - paid_part) AS BIGINT) AS n FROM orders WHERE owner_id=$1 AND table_number IS NOT NULL \
         AND status NOT IN ('cancelled','awaiting_payment') AND payment_status='unpaid' AND currency=$2 GROUP BY table_number",
        owner,
        Some(currency.as_str()),
    )
    .await?;
    let now = now_ms();
    let mut upcoming: HashMap<i64, String> = HashMap::new();
    let bookings = sqlx::query(
        "SELECT table_number,guest_name,party_size FROM reservations WHERE owner_id=$1 AND table_number IS NOT NULL \
         AND status='confirmed' AND starts_at >= $2 AND starts_at <= $3 ORDER BY starts_at",
    )
    .bind(owner)
    .bind(now - 30 * 60_000)
    .bind(now + 3 * 3_600_000)
    .fetch_all(&mut *c)
    .await?;
    for row in bookings {
        let label = format!("{} · {}", row.text("guest_name")?, row.int("party_size")?);
        upcoming.entry(row.int("table_number")?).or_insert(label);
    }
    let tables: Vec<Value> = (1..=restaurant.int("tables_count")?)
        .map(|n| {
            json!({
                "table_number": n,
                "status": status.get(&n).map_or("available", String::as_str),
                "active_orders": active.get(&n).copied().unwrap_or(0),
                "open_requests": requests.get(&n).copied().unwrap_or(0),
                "unpaid_total": unpaid.get(&n).copied().unwrap_or(0),
                "upcoming_reservation": upcoming.get(&n),
            })
        })
        .collect();
    Ok(Json(json!(tables)))
}

async fn set_status(State(st): State<St>, user: AuthUser, P(number): P<i64>, Body(body): Body<StatusBody>) -> ApiResult {
    let status = body.value()?;
    if !STATUSES.contains(&status.as_str()) {
        return Err(bad("Invalid table status"));
    }
    let mut c = st.db.acquire().await?;
    check_table(&mut c, user.restaurant_id, number).await?;
    sqlx::query(
        "INSERT INTO restaurant_tables (owner_id,table_number,status) VALUES ($1,$2,$3) \
         ON CONFLICT (owner_id,table_number) DO UPDATE SET status=excluded.status",
    )
    .bind(user.restaurant_id)
    .bind(number)
    .bind(status)
    .execute(&mut *c)
    .await?;
    ok()
}

/// Unpaid, non-cancelled orders for the table.
async fn bill(State(st): State<St>, user: AuthUser, P(number): P<i64>) -> ApiResult {
    let mut c = st.db.acquire().await?;
    check_table(&mut c, user.restaurant_id, number).await?;
    let rows = sqlx::query(
        "SELECT id,items,total,paid_part,currency,status,created_at FROM orders WHERE owner_id=$1 AND table_number=$2 \
         AND status NOT IN ('cancelled','awaiting_payment') AND payment_status='unpaid' ORDER BY id",
    )
    .bind(user.restaurant_id)
    .bind(number)
    .fetch_all(&mut *c)
    .await?;
    let mut totals: BTreeMap<String, i64> = BTreeMap::new();
    let mut orders = Vec::new();
    for row in &rows {
        // What is left: part payments of a split bill are already paid.
        *totals.entry(row.text("currency")?).or_default() += row.int("total")? - row.int("paid_part")?;
        orders.push(row.json()?);
    }
    let totals: Vec<Value> = totals.into_iter().map(|(currency, total)| json!({"currency": currency, "total": total})).collect();
    Ok(Json(json!({"table_number": number, "orders": orders, "totals": totals})))
}

#[derive(Deserialize)]
struct Settle {
    payment_method: Option<String>,
}

/// Records payment for every open order at the table, completes orders that were served, closes
/// the table's open requests and marks the table for cleaning.
async fn settle(State(st): State<St>, user: AuthUser, P(number): P<i64>, Body(body): Body<Settle>) -> ApiResult {
    let method = required(&body.payment_method, usize::MAX)?;
    if !["cash", "card", "transfer", "other"].contains(&method.as_str()) {
        return Err(bad("Invalid payment method"));
    }
    let owner = user.restaurant_id;
    let now = now_ms();
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    check_table(&mut tx, owner, number).await?;
    let paid = sqlx::query(
        "UPDATE orders SET payment_status='paid', payment_method=$1, paid_at=$2, updated_at=$3, \
         status=CASE WHEN status='ready' THEN 'completed' ELSE status END \
         WHERE owner_id=$4 AND table_number=$5 AND status NOT IN ('cancelled','awaiting_payment') AND payment_status='unpaid'",
    )
    .bind(method)
    .bind(now)
    .bind(now)
    .bind(owner)
    .bind(number)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query("UPDATE service_requests SET status='completed', completed_at=$1 WHERE owner_id=$2 AND table_number=$3 AND status='new'")
        .bind(now)
        .bind(owner)
        .bind(number)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO restaurant_tables (owner_id,table_number,status) VALUES ($1,$2,'cleaning') \
         ON CONFLICT (owner_id,table_number) DO UPDATE SET status='cleaning'",
    )
    .bind(owner)
    .bind(number)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok": true, "orders_paid": paid})))
}
