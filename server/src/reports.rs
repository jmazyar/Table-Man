//! Sales and activity reports over a date range in the restaurant's time zone, CSV export, and
//! the end-of-day report: the day's takings by payment method, the cash count and a printout.

use std::collections::{BTreeMap, HashMap};

use axum::{
    extract::{Query, State},
    http::header,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use chrono::{Days, NaiveDate, Utc};
use chrono_tz::Tz;
use serde_json::{json, Value};

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    reservations::{start_of_day, zone},
    util::*,
    St,
};

pub fn routes() -> Router<St> {
    Router::new()
        .route("/reports", get(summary))
        .route("/reports/orders.csv", get(csv))
        .route("/reports/day", get(day_report))
        .route("/reports/day/close", post(close_day))
        .route("/reports/day/print", post(print_day))
}

struct Range {
    from: NaiveDate,
    to: NaiveDate,
    zone: Tz,
    start: i64,
    end: i64,
}

async fn range(c: &mut Conn, owner: i64, query: &HashMap<String, String>) -> Result<Range, ApiError> {
    let timezone: String = sqlx::query_scalar("SELECT timezone FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    let zone = zone(&timezone);
    let date = |name: &str| -> Result<Option<NaiveDate>, ApiError> {
        match query.get(name).map(|v| v.trim()).filter(|v| !v.is_empty()) {
            None => Ok(None),
            Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d").map(Some).map_err(|_| bad("Enter dates as YYYY-MM-DD")),
        }
    };
    let to = date("to")?.unwrap_or_else(|| Utc::now().with_timezone(&zone).date_naive());
    let from = date("from")?.unwrap_or(to - Days::new(29));
    if from > to {
        return Err(bad("The start date must be before the end date"));
    }
    if from + Days::new(366) < to {
        return Err(bad("Choose a range of at most one year"));
    }
    Ok(Range {
        from,
        to,
        zone,
        start: start_of_day(zone, from).timestamp_millis(),
        end: start_of_day(zone, to + Days::new(1)).timestamp_millis(),
    })
}

#[derive(Default)]
struct Totals {
    count: i64,
    total: i64,
    paid: i64,
}

/// Revenue counts completed orders only; "paid_total" is the part of that revenue recorded as paid.
async fn summary(State(st): State<St>, user: AuthUser, Query(query): Query<HashMap<String, String>>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    let r = range(&mut c, owner, &query).await?;
    let orders = sqlx::query("SELECT status,fulfillment,currency,total,payment_status,items,created_at FROM orders WHERE owner_id=$1 AND created_at >= $2 AND created_at < $3")
        .bind(owner)
        .bind(r.start)
        .bind(r.end)
        .fetch_all(&mut *c)
        .await?;

    let mut totals: BTreeMap<String, Totals> = BTreeMap::new();
    let mut by_status: BTreeMap<String, i64> = BTreeMap::new();
    let mut by_fulfillment: BTreeMap<String, i64> = BTreeMap::new();
    let mut items: HashMap<(String, String), (i64, i64)> = HashMap::new();
    let mut daily: BTreeMap<(String, String), (i64, i64)> = BTreeMap::new();
    for order in &orders {
        let status = order.text("status")?;
        *by_status.entry(status.clone()).or_default() += 1;
        if status != "completed" {
            continue;
        }
        let currency = order.text("currency")?;
        let total = order.int("total")?;
        let entry = totals.entry(currency.clone()).or_default();
        entry.count += 1;
        entry.total += total;
        if order.text("payment_status")? == "paid" {
            entry.paid += total;
        }
        *by_fulfillment.entry(order.text("fulfillment")?).or_default() += 1;
        let day = datetime(order.int("created_at")?).with_timezone(&r.zone).format("%Y-%m-%d").to_string();
        let entry = daily.entry((day, currency.clone())).or_default();
        entry.0 += 1;
        entry.1 += total;
        let lines: Vec<Value> = serde_json::from_str(&order.text("items")?).unwrap_or_default();
        for line in lines {
            let name = line["name"].as_str().unwrap_or_default().to_string();
            let entry = items.entry((name, currency.clone())).or_default();
            entry.0 += 1;
            entry.1 += line["price"].as_i64().unwrap_or(0);
        }
    }

    let mut fulfillment: Vec<(String, i64)> = by_fulfillment.into_iter().collect();
    fulfillment.sort_by(|a, b| b.1.cmp(&a.1));
    let mut top: Vec<((String, String), (i64, i64))> = items.into_iter().collect();
    top.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(b.1 .1.cmp(&a.1 .1)).then(a.0.cmp(&b.0)));
    top.truncate(10);

    let bookings = sqlx::query(
        "SELECT party_size,status FROM reservations WHERE owner_id=$1 AND starts_at >= $2 AND starts_at < $3 \
         AND status IN ('confirmed','seated','no_show')",
    )
    .bind(owner)
    .bind(r.start)
    .bind(r.end)
    .fetch_all(&mut *c)
    .await?;
    let mut guests = 0;
    let mut no_shows = 0;
    for booking in &bookings {
        guests += booking.int("party_size")?;
        if booking.text("status")? == "no_show" {
            no_shows += 1;
        }
    }
    let requests: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM service_requests WHERE owner_id=$1 AND created_at >= $2 AND created_at < $3")
        .bind(owner)
        .bind(r.start)
        .bind(r.end)
        .fetch_one(&mut *c)
        .await?;

    Ok(Json(json!({
        "from": r.from.to_string(),
        "to": r.to.to_string(),
        "timezone": r.zone.name(),
        "totals": totals.iter().map(|(currency, t)| json!({
            "currency": currency,
            "order_count": t.count,
            "total": t.total,
            "paid_total": t.paid,
            "average": (t.total as f64 / t.count as f64).round() as i64,
        })).collect::<Vec<_>>(),
        "by_status": by_status.iter().map(|(status, count)| json!({"status": status, "order_count": count})).collect::<Vec<_>>(),
        "by_fulfillment": fulfillment.iter().map(|(kind, count)| json!({"fulfillment": kind, "order_count": count})).collect::<Vec<_>>(),
        "top_items": top.iter().map(|((name, currency), (quantity, revenue))| json!({
            "name": name, "currency": currency, "quantity": quantity, "revenue": revenue,
        })).collect::<Vec<_>>(),
        "daily": daily.iter().map(|((day, currency), (count, total))| json!({
            "day": day, "currency": currency, "order_count": count, "total": total,
        })).collect::<Vec<_>>(),
        "reservations": {"count": bookings.len(), "guests": guests, "no_shows": no_shows},
        "service_requests": requests,
    })))
}

/// Every order in the range as CSV for spreadsheets or accounting.
async fn csv(State(st): State<St>, user: AuthUser, Query(query): Query<HashMap<String, String>>) -> ApiResult<Response> {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    let r = range(&mut c, owner, &query).await?;
    let rows = sqlx::query(
        "SELECT id,created_at,fulfillment,table_number,status,payment_status,payment_method,currency,total,tax_rate,items,note \
         FROM orders WHERE owner_id=$1 AND created_at >= $2 AND created_at < $3 ORDER BY id",
    )
    .bind(owner)
    .bind(r.start)
    .bind(r.end)
    .fetch_all(&mut *c)
    .await?;
    let mut out = String::from("order_id,created_at,type,table,status,payment_status,payment_method,currency,total,tax_rate,tax,items,note\r\n");
    for row in &rows {
        let created = datetime(row.int("created_at")?).with_timezone(&r.zone).format("%Y-%m-%dT%H:%M:%S").to_string();
        let lines: Vec<Value> = serde_json::from_str(&row.text("items")?).unwrap_or_default();
        let names: Vec<&str> = lines.iter().filter_map(|line| line["name"].as_str()).collect();
        let cells = [
            cell(Some(row.int("id")?.to_string())),
            cell(Some(created)),
            cell(Some(row.text("fulfillment")?)),
            cell(row.int_opt("table_number")?.map(|t| t.to_string())),
            cell(Some(row.text("status")?)),
            cell(Some(row.text("payment_status")?)),
            cell(row.text_opt("payment_method")?),
            cell(Some(row.text("currency")?)),
            cell(Some(format!("{:.2}", row.int("total")? as f64 / 100.0))),
            cell(Some(format!("{:.2}", row.int("tax_rate")? as f64 / 100.0))),
            cell(Some(format!("{:.2}", crate::checkout::order_tax(row.int("total")?, &serde_json::from_str::<Vec<Value>>(&row.text("items")?).unwrap_or_default(), row.int("tax_rate")?) as f64 / 100.0))),
            cell((!names.is_empty()).then(|| names.join("; "))),
            cell(row.text_opt("note")?),
        ];
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv;charset=UTF-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"orders-{}-to-{}.csv\"", r.from, r.to)),
        ],
        format!("\u{feff}{out}"),
    )
        .into_response())
}

// ---------------------------------------------------------------------------------------------
// End of day

/// How money was taken, in the order the report lists them, with their printed names.
const TAKINGS: [(&str, &str); 7] = [
    ("cash", "Cash"), ("card", "Card"), ("transfer", "Bank transfer"), ("online", "Online and app payments"), ("delivery_app", "Paid in delivery apps"), ("other", "Other"), ("unrecorded", "Not recorded"),
];

fn taking(method: Option<&str>) -> &'static str {
    match method {
        Some("cash") => "cash",
        Some("card") => "card",
        Some("transfer") => "transfer",
        Some("online") => "online",
        Some("delivery_app") => "delivery_app",
        Some("other") => "other",
        _ => "unrecorded",
    }
}

/// How a bill payment of the checkout screen or a card reader counts in the takings.
fn payment_taking(method: Option<&str>) -> &'static str {
    match method {
        None | Some("card") => "card",
        Some("cash") => "cash",
        Some(m) if m.starts_with("bank:") => "transfer",
        Some(_) => "online",
    }
}

#[derive(Deserialize)]
struct DayQuery {
    date: Option<String>,
}

/// The tax rate of a bill: its orders' rates weighted by their totals, as on the receipt. None
/// when no order is known.
fn bill_rate(orders: &[(i64, i64)]) -> Option<i64> {
    let total: i64 = orders.iter().map(|(total, _)| total).sum();
    let taxed: i64 = orders.iter().map(|(total, rate)| total * rate).sum();
    (total > 0).then(|| (taxed + total / 2) / total)
}

/// One day in the restaurant's time zone: what was taken and how, the orders, and the cash count
/// if the day was closed. Money paid off on the day counts on that day, whenever it was ordered.
async fn day(c: &mut Conn, owner: i64, date: Option<&str>) -> Result<Value, ApiError> {
    let restaurant = sqlx::query("SELECT timezone,currency,tax_rate,tax_label FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    let zone = zone(&restaurant.text("timezone")?);
    let currency = restaurant.text("currency")?;
    let today = Utc::now().with_timezone(&zone).date_naive();
    let date = match date.map(str::trim).filter(|d| !d.is_empty()) {
        None => today,
        Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| bad("Enter dates as YYYY-MM-DD"))?,
    };
    if date > today {
        return Err(bad("Choose today or an earlier day"));
    }
    let start = start_of_day(zone, date).timestamp_millis();
    let end = start_of_day(zone, date + Days::new(1)).timestamp_millis();

    // (amount, payments) by method.
    let mut takings: HashMap<&str, (i64, i64)> = HashMap::new();
    // Orders paid off on the day, less what part payments of a split bill paid before.
    // The tax included in what was taken, and the tips on top.
    let mut tax = 0;
    let paid = sqlx::query("SELECT total,paid_part,payment_method,tax_rate,items FROM orders WHERE owner_id=$1 AND payment_status='paid' AND status<>'cancelled' AND paid_at >= $2 AND paid_at < $3 AND currency=$4")
        .bind(owner)
        .bind(start)
        .bind(end)
        .bind(currency.as_str())
        .fetch_all(&mut *c)
        .await?;
    for row in &paid {
        let amount = row.int("total")? - row.int("paid_part")?;
        if amount > 0 {
            // A whole order counts its exact tax; what is left after part payments, its share.
            tax += if row.int("paid_part")? == 0 {
                crate::checkout::order_tax(amount, &serde_json::from_str::<Vec<Value>>(&row.text("items")?).unwrap_or_default(), row.int("tax_rate")?)
            } else {
                crate::checkout::included_tax(amount, row.int("tax_rate")?)
            };
            let entry = takings.entry(taking(row.text_opt("payment_method")?.as_deref())).or_default();
            entry.0 += amount;
            entry.1 += 1;
        }
    }
    // Each guest's part of a split bill, on the day they paid it, and the tips of all bill payments.
    let parts = sqlx::query(
        "SELECT amount,tip,method,split,order_ids FROM payments WHERE owner_id=$1 AND kind='terminal' AND status='paid' AND (split IS NOT NULL OR tip > 0) \
         AND updated_at >= $2 AND updated_at < $3 AND currency=$4",
    )
    .bind(owner)
    .bind(start)
    .bind(end)
    .bind(currency.as_str())
    .fetch_all(&mut *c)
    .await?;
    // The bills' orders, (total, tax rate) by id: a part pays tax at its orders' own rates, which
    // may differ from today's rate.
    let bills: Vec<Vec<i64>> = parts
        .iter()
        .map(|row| -> Result<Vec<i64>, ApiError> { Ok(serde_json::from_str(&row.text_opt("order_ids")?.unwrap_or_default()).unwrap_or_default()) })
        .collect::<Result<_, ApiError>>()?;
    let mut rates: HashMap<i64, (i64, i64)> = HashMap::new();
    let wanted: Vec<i64> = bills.iter().flatten().copied().collect();
    if !wanted.is_empty() {
        let mut sql = Sql::new("SELECT id,total,tax_rate FROM orders WHERE owner_id=");
        sql.arg(owner).push(" AND id IN ");
        sql.ids(&wanted);
        for row in sql.query().fetch_all(&mut *c).await? {
            rates.insert(row.int("id")?, (row.int("total")?, row.int("tax_rate")?));
        }
    }
    let mut tips = 0;
    for (row, bill) in parts.iter().zip(&bills) {
        let entry = takings.entry(payment_taking(row.text_opt("method")?.as_deref())).or_default();
        let tip = row.int("tip")?;
        tips += tip;
        if row.text_opt("split")?.is_some() {
            entry.0 += row.int("amount")?;
            entry.1 += 1;
            let orders: Vec<(i64, i64)> = bill.iter().filter_map(|id| rates.get(id).copied()).collect();
            let rate = bill_rate(&orders).unwrap_or(restaurant.int("tax_rate")?);
            tax += crate::checkout::included_tax(row.int("amount")? - tip, rate);
        } else {
            // The bill itself counts with its orders above; the tip is on top.
            entry.0 += tip;
        }
    }

    let orders = sqlx::query("SELECT status,total,paid_part,payment_status,items,currency FROM orders WHERE owner_id=$1 AND created_at >= $2 AND created_at < $3")
        .bind(owner)
        .bind(start)
        .bind(end)
        .fetch_all(&mut *c)
        .await?;
    let (mut count, mut cancelled, mut sales, mut unpaid_count, mut unpaid_total, mut other_currency) = (0, 0, 0, 0, 0, 0);
    let mut items: HashMap<String, (i64, i64)> = HashMap::new();
    for order in &orders {
        let status = order.text("status")?;
        if status == "cancelled" {
            cancelled += 1;
            continue;
        }
        if status == "awaiting_payment" {
            continue;
        }
        if order.text("currency")? != currency {
            other_currency += 1;
            continue;
        }
        count += 1;
        sales += order.int("total")?;
        if order.text("payment_status")? == "unpaid" {
            unpaid_count += 1;
            unpaid_total += order.int("total")? - order.int("paid_part")?;
        }
        let lines: Vec<Value> = serde_json::from_str(&order.text("items")?).unwrap_or_default();
        for line in lines {
            let entry = items.entry(line["name"].as_str().unwrap_or_default().to_string()).or_default();
            entry.0 += 1;
            entry.1 += line["price"].as_i64().unwrap_or(0);
        }
    }
    let mut top: Vec<(String, (i64, i64))> = items.into_iter().collect();
    top.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(b.1 .1.cmp(&a.1 .1)).then(a.0.cmp(&b.0)));
    top.truncate(10);

    let expected_cash = takings.get("cash").map_or(0, |t| t.0);
    let close = sqlx::query("SELECT counted_cash,expected_cash,note,closed_by,closed_at FROM day_closes WHERE owner_id=$1 AND day=$2")
        .bind(owner)
        .bind(date.to_string())
        .fetch_optional(&mut *c)
        .await?;
    let close = match close {
        Some(row) => json!({
            "counted_cash": row.int("counted_cash")?, "expected_cash": row.int("expected_cash")?,
            "difference": row.int("counted_cash")? - row.int("expected_cash")?,
            "note": row.text_opt("note")?, "closed_by": row.text("closed_by")?, "closed_at": iso(row.int("closed_at")?),
        }),
        None => Value::Null,
    };
    Ok(json!({
        "day": date.to_string(),
        "today": date == today,
        "timezone": zone.name(),
        "currency": currency,
        "takings": TAKINGS.iter().filter_map(|(method, label)| takings.get(method).map(|(amount, payments)| json!({
            "method": method, "label": label, "amount": amount, "payments": payments,
        }))).collect::<Vec<_>>(),
        "takings_total": takings.values().map(|t| t.0).sum::<i64>(),
        "expected_cash": expected_cash,
        "tips": tips,
        "tax": {"label": restaurant.text_opt("tax_label")?.unwrap_or_else(|| "Tax".into()), "amount": tax},
        "orders": {"count": count, "cancelled": cancelled, "sales": sales, "unpaid_count": unpaid_count, "unpaid_total": unpaid_total, "other_currency": other_currency},
        "top_items": top.iter().map(|(name, (quantity, revenue))| json!({"name": name, "quantity": quantity, "revenue": revenue})).collect::<Vec<_>>(),
        "close": close,
    }))
}

async fn day_report(State(st): State<St>, user: AuthUser, Query(query): Query<DayQuery>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    Ok(Json(day(&mut c, owner, query.date.as_deref()).await?))
}

#[derive(Deserialize)]
struct Close {
    date: Option<String>,
    /// The cash in the till at the end of the day, in hundredths.
    #[serde(default, deserialize_with = "de::int")]
    counted_cash: Option<i64>,
    note: Option<String>,
}

/// Closes a day: saves the cash counted against the cash the day's payments say should be there.
/// Closing it again replaces the count.
async fn close_day(State(st): State<St>, user: AuthUser, Body(body): Body<Close>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let counted = body.counted_cash.filter(|c| (0..=1_000_000_000).contains(c)).ok_or_else(|| bad("Enter the cash you counted."))?;
    let note = optional(&body.note, 500)?;
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let report = day(&mut c, owner, body.date.as_deref()).await?;
    let closed_by: String = match user.staff_id {
        Some(staff) => sqlx::query_scalar("SELECT name FROM staff WHERE id=$1").bind(staff).fetch_one(&mut *c).await?,
        None => "Owner".to_string(),
    };
    let mut sql = Sql::new("INSERT INTO day_closes (owner_id,day,currency,counted_cash,expected_cash,note,closed_by,closed_at) VALUES (");
    sql.arg(owner).push(",").arg(report["day"].as_str().unwrap_or_default()).push(",").arg(report["currency"].as_str().unwrap_or_default());
    sql.push(",").arg(counted).push(",").arg(report["expected_cash"].as_i64().unwrap_or(0)).push(",").arg(trim_to_none(&note));
    sql.push(",").arg(closed_by).push(",").arg(now_ms());
    sql.push(
        ") ON CONFLICT (owner_id,day) DO UPDATE SET currency=excluded.currency, counted_cash=excluded.counted_cash, \
         expected_cash=excluded.expected_cash, note=excluded.note, closed_by=excluded.closed_by, closed_at=excluded.closed_at",
    );
    sql.query().execute(&mut *c).await?;
    let date = report["day"].as_str().map(str::to_string);
    Ok(Json(day(&mut c, owner, date.as_deref()).await?))
}

/// The day report as lines for the receipt printer.
fn day_lines(report: &Value, width: usize) -> Vec<String> {
    let row = |left: &str, right: String| {
        let space = width.saturating_sub(right.chars().count() + 1);
        let left: String = left.chars().take(space).collect();
        format!("{left:<space$} {right}")
    };
    let amount = |value: &Value| value.as_i64().unwrap_or(0);
    let mut out = vec![format!("TAKINGS ({})", report["currency"].as_str().unwrap_or(""))];
    for entry in report["takings"].as_array().into_iter().flatten() {
        out.push(row(&format!("{} ({})", entry["label"].as_str().unwrap_or(""), entry["payments"]), money(amount(&entry["amount"]))));
    }
    out.push("-".repeat(width));
    out.push(row("Total taken", money(amount(&report["takings_total"]))));
    if amount(&report["tips"]) > 0 {
        out.push(row("Tips included", money(amount(&report["tips"]))));
    }
    if amount(&report["tax"]["amount"]) > 0 {
        out.push(row(&format!("{} included", report["tax"]["label"].as_str().unwrap_or("Tax")), money(amount(&report["tax"]["amount"]))));
    }
    out.push(String::new());
    let orders = &report["orders"];
    out.push(row("Orders", orders["count"].to_string()));
    out.push(row("Sales", money(amount(&orders["sales"]))));
    out.push(row("Cancelled orders", orders["cancelled"].to_string()));
    if amount(&orders["unpaid_count"]) > 0 {
        out.push(row(&format!("Still unpaid ({})", orders["unpaid_count"]), money(amount(&orders["unpaid_total"]))));
    }
    out.push(String::new());
    out.push(row("Cash expected", money(amount(&report["expected_cash"]))));
    if let Some(close) = report["close"].as_object() {
        out.push(row("Cash counted", money(close["counted_cash"].as_i64().unwrap_or(0))));
        out.push(row("Difference", money(close["difference"].as_i64().unwrap_or(0))));
        out.push(row("Closed by", close["closed_by"].as_str().unwrap_or("").to_string()));
        if let Some(note) = close["note"].as_str() {
            out.push(format!("Note: {note}"));
        }
    }
    out
}

/// Prints the day report on the restaurant's receipt printer.
async fn print_day(State(st): State<St>, user: AuthUser, Body(body): Body<DayQuery>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let (report, printer, name) = {
        let mut c = st.db.acquire().await?;
        let printer = crate::checkout::printer(&mut c, owner).await?;
        let name: String = sqlx::query_scalar("SELECT name FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
        (day(&mut c, owner, body.date.as_deref()).await?, printer, name)
    };
    let heading = vec![format!("Day report {}", report["day"].as_str().unwrap_or(""))];
    let data = crate::checkout::escpos_document(&name, &heading, &day_lines(&report, crate::checkout::RECEIPT_WIDTH));
    crate::checkout::send_to_printer(&printer, &data).await?;
    ok()
}

/// Quotes a CSV cell and neutralises values a spreadsheet would run as a formula.
pub fn cell(value: Option<impl AsRef<str>>) -> String {
    let Some(text) = value else { return String::new() };
    let text = text.as_ref();
    let number = {
        let digits = text.strip_prefix('-').unwrap_or(text);
        let (whole, fraction) = digits.split_once('.').map_or((digits, None), |(w, f)| (w, Some(f)));
        let all_digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        all_digits(whole) && fraction.is_none_or(all_digits)
    };
    let risky = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let text = if risky && !number { format!("'{text}") } else { text.to_string() };
    format!("\"{}\"", text.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::{bill_rate, cell, day_lines};
    use serde_json::json;

    #[test]
    fn day_reports_fit_the_receipt_paper() {
        let report = json!({
            "currency": "EUR",
            "takings": [{"method": "cash", "label": "Cash", "amount": 12345, "payments": 4}, {"method": "online", "label": "Online and app payments", "amount": 5000, "payments": 1}],
            "takings_total": 17345, "expected_cash": 12345,
            "orders": {"count": 6, "sales": 18000, "cancelled": 1, "unpaid_count": 1, "unpaid_total": 655},
            "close": {"counted_cash": 12000, "difference": -345, "closed_by": "Mia", "note": null},
        });
        let lines = day_lines(&report, 42);
        assert!(lines.iter().all(|l| l.chars().count() <= 42), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Cash (4)") && l.ends_with("123.45")));
        assert!(lines.iter().any(|l| l.starts_with("Difference") && l.ends_with("-3.45")));
    }

    #[test]
    fn a_bill_is_taxed_at_its_orders_rates() {
        assert_eq!(bill_rate(&[]), None);
        assert_eq!(bill_rate(&[(0, 1900)]), None);
        assert_eq!(bill_rate(&[(1000, 700)]), Some(700));
        // Weighted by the orders' totals: 3/4 at 19 %, 1/4 at 7 %.
        assert_eq!(bill_rate(&[(3000, 1900), (1000, 700)]), Some(1600));
    }

    #[test]
    fn csv_cells_are_quoted_and_formulas_neutralised() {
        assert_eq!(cell(None::<&str>), "");
        assert_eq!(cell(Some("Soup")), "\"Soup\"");
        assert_eq!(cell(Some("say \"hi\"")), "\"say \"\"hi\"\"\"");
        assert_eq!(cell(Some("=HYPERLINK(1)")), "\"'=HYPERLINK(1)\"");
        assert_eq!(cell(Some("+1 call")), "\"'+1 call\"");
        assert_eq!(cell(Some("-12.50")), "\"-12.50\"");
    }
}
