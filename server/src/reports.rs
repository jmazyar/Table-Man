//! Sales and activity reports over a date range in the restaurant's time zone, and CSV export.

use std::collections::{BTreeMap, HashMap};

use axum::{
    extract::{Query, State},
    http::header,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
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
    Router::new().route("/reports", get(summary)).route("/reports/orders.csv", get(csv))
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
        "SELECT id,created_at,fulfillment,table_number,status,payment_status,payment_method,currency,total,items,note \
         FROM orders WHERE owner_id=$1 AND created_at >= $2 AND created_at < $3 ORDER BY id",
    )
    .bind(owner)
    .bind(r.start)
    .bind(r.end)
    .fetch_all(&mut *c)
    .await?;
    let mut out = String::from("order_id,created_at,type,table,status,payment_status,payment_method,currency,total,items,note\r\n");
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
    use super::cell;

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
