//! Reservations: availability rules, guest requests, the staff reservation book and settings.

use std::collections::{HashMap, HashSet};

use axum::{
    extract::{Query, State},
    routing::{get, put},
    Json, Router,
};
use chrono::{DateTime, Datelike, Days, Duration, FixedOffset, NaiveDate, NaiveTime, SecondsFormat, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::any::AnyRow;

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

pub const STATUSES: [&str; 6] = ["pending", "confirmed", "declined", "cancelled", "seated", "no_show"];
pub const SLOT_MINUTES: i64 = 30;

// ---------------------------------------------------------------------------------------------
// Rules, free of I/O so they can be unit tested.

#[derive(Clone, Debug)]
pub struct Interval {
    /// ISO weekday, 1 = Monday.
    pub weekday: u32,
    pub opens: NaiveTime,
    pub closes: NaiveTime,
}

#[derive(Clone, Debug)]
pub struct Booking {
    pub start: DateTime<Utc>,
    pub party: i64,
}

/// A booking occupies `duration` minutes from its start. A new booking fits when it starts inside
/// the opening hours, ends by closing time, and the guests overlapping it at any moment stay within
/// `capacity`. With no opening hours configured, any time is accepted.
pub struct Rules {
    pub zone: Tz,
    pub duration: i64,
    pub capacity: i64,
    pub hours: Vec<Interval>,
}

impl Rules {
    fn length(&self) -> Duration {
        Duration::minutes(self.duration)
    }

    pub fn within_hours(&self, start: DateTime<Utc>) -> bool {
        if self.hours.is_empty() {
            return true;
        }
        let local = start.with_timezone(&self.zone).naive_local();
        let end = local + self.length();
        self.hours.iter().any(|interval| {
            interval.weekday == local.weekday().number_from_monday()
                && local >= local.date().and_time(interval.opens)
                && end <= local.date().and_time(interval.closes)
        })
    }

    /// The highest number of guests seated at once during [start, start + duration), counting
    /// existing bookings only. Occupancy only rises when a booking starts, so it is enough to check
    /// the new start and every existing start inside the window.
    pub fn peak_guests(&self, bookings: &[Booking], start: DateTime<Utc>) -> i64 {
        let end = start + self.length();
        let mut points = vec![start];
        points.extend(bookings.iter().map(|b| b.start).filter(|s| *s > start && *s < end));
        points
            .iter()
            .map(|point| bookings.iter().filter(|b| b.start <= *point && b.start + self.length() > *point).map(|b| b.party).sum::<i64>())
            .max()
            .unwrap_or(0)
    }

    pub fn fits(&self, bookings: &[Booking], start: DateTime<Utc>, party: i64) -> bool {
        party <= self.capacity && self.within_hours(start) && self.peak_guests(bookings, start) + party <= self.capacity
    }

    /// Bookable start times on a local date, every SLOT_MINUTES from opening time.
    pub fn slots(&self, date: NaiveDate, party: i64, bookings: &[Booking], now: DateTime<Utc>) -> Vec<DateTime<Utc>> {
        let mut result = Vec::new();
        for interval in self.hours.iter().filter(|i| i.weekday == date.weekday().number_from_monday()) {
            let last = date.and_time(interval.closes) - self.length();
            let mut time = date.and_time(interval.opens);
            while time <= last {
                // Times skipped by a daylight-saving change have no instant and are not offered.
                if let Some(zoned) = self.zone.from_local_datetime(&time).earliest() {
                    let start = zoned.with_timezone(&Utc);
                    if start > now && self.fits(bookings, start, party) && !result.contains(&start) {
                        result.push(start);
                    }
                }
                time += Duration::minutes(SLOT_MINUTES);
            }
        }
        result.sort();
        result
    }
}

pub fn zone(name: &str) -> Tz {
    name.parse::<Tz>().unwrap_or(chrono_tz::UTC)
}

/// The first instant of a local date (midnight, or later when midnight is skipped).
pub fn start_of_day(zone: Tz, date: NaiveDate) -> DateTime<Utc> {
    let midnight = date.and_time(NaiveTime::from_hms_opt(0, 0, 0).unwrap_or_default());
    (0..4)
        .find_map(|hour| zone.from_local_datetime(&(midnight + Duration::hours(hour))).earliest())
        .map(|time| time.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&midnight))
}

fn when(start: DateTime<Utc>, zone: Tz) -> String {
    start.with_timezone(&zone).format("%A %-d %B %Y at %H:%M").to_string()
}

// ---------------------------------------------------------------------------------------------
// Database helpers

const RESTAURANT: &str = "SELECT id,name,email,slug,tables_count,timezone,reservation_duration_minutes,reservation_capacity,\
    reservation_auto_confirm,reservations_enabled FROM owners";

async fn restaurant_by_slug(c: &mut Conn, slug: &str) -> Result<AnyRow, ApiError> {
    let row = sqlx::query(&format!("{RESTAURANT} WHERE slug=$1")).bind(slug).fetch_optional(&mut *c).await?;
    row.ok_or_else(|| not_found("Restaurant not found"))
}

async fn intervals(c: &mut Conn, owner: i64) -> Result<Vec<Interval>, ApiError> {
    let rows = sqlx::query("SELECT weekday,opens,closes FROM opening_hours WHERE owner_id=$1 ORDER BY weekday,opens").bind(owner).fetch_all(&mut *c).await?;
    let time = |text: String| NaiveTime::parse_from_str(&text, "%H:%M").map_err(internal);
    rows.iter()
        .map(|row| Ok(Interval { weekday: row.int("weekday")? as u32, opens: time(row.text("opens")?)?, closes: time(row.text("closes")?)? }))
        .collect()
}

/// Weekly opening hours as `{weekday, opens: "HH:MM", closes: "HH:MM"}`, for API responses.
pub async fn opening_hours(c: &mut Conn, owner: i64) -> Result<Value, ApiError> {
    let rows = sqlx::query("SELECT weekday,opens,closes FROM opening_hours WHERE owner_id=$1 ORDER BY weekday,opens").bind(owner).fetch_all(&mut *c).await?;
    let hours = rows
        .iter()
        .map(|row| Ok(json!({"weekday": row.int("weekday")?, "opens": row.text("opens")?, "closes": row.text("closes")?})))
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(json!(hours))
}

async fn rules(c: &mut Conn, restaurant: &AnyRow) -> Result<Rules, ApiError> {
    let capacity = match restaurant.int_opt("reservation_capacity")? {
        Some(capacity) => capacity,
        None => restaurant.int("tables_count")? * 4,
    };
    Ok(Rules {
        zone: zone(&restaurant.text("timezone")?),
        duration: restaurant.int("reservation_duration_minutes")?,
        capacity,
        hours: intervals(c, restaurant.int("id")?).await?,
    })
}

/// Active bookings that overlap [from, to).
async fn bookings(c: &mut Conn, owner: i64, from: DateTime<Utc>, to: DateTime<Utc>, duration: i64) -> Result<Vec<Booking>, ApiError> {
    let rows = sqlx::query(
        "SELECT starts_at,party_size FROM reservations WHERE owner_id=$1 AND status IN ('pending','confirmed','seated') \
         AND starts_at < $2 AND starts_at + $3 > $4",
    )
    .bind(owner)
    .bind(to.timestamp_millis())
    .bind(duration * 60_000)
    .bind(from.timestamp_millis())
    .fetch_all(&mut *c)
    .await?;
    rows.iter().map(|row| Ok(Booking { start: datetime(row.int("starts_at")?), party: row.int("party_size")? })).collect()
}

fn manage_link(public_url: &str, slug: &str, token: &str) -> String {
    format!("{public_url}/r/{slug}?reservation={token}#book")
}

// ---------------------------------------------------------------------------------------------
// Bookings from guests and staff

#[derive(Deserialize)]
pub struct BookingRequest {
    guest_name: Option<String>,
    contact: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    party_size: Option<i64>,
    starts_at: Option<DateTime<FixedOffset>>,
    note: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    table_number: Option<i64>,
}

struct ValidBooking {
    name: String,
    contact: String,
    party: i64,
    start: DateTime<Utc>,
    note: Option<String>,
}

impl BookingRequest {
    fn validate(&self) -> Result<ValidBooking, ApiError> {
        let name = required(&self.guest_name, 120)?;
        let contact = required(&self.contact, 200)?;
        let party = self.party_size.unwrap_or(0);
        let note = optional(&self.note, 500)?;
        if len16(&contact) < 3 || !(1..=500).contains(&party) || self.table_number.is_some_and(|t| t < 1) {
            return Err(invalid());
        }
        let start = self.starts_at.ok_or_else(invalid)?.with_timezone(&Utc);
        Ok(ValidBooking { name: name.trim().to_string(), contact: contact.trim().to_string(), party, start, note: trim_to_none(&note) })
    }
}

async fn insert(c: &mut Conn, owner: i64, booking: &ValidBooking, status: &str, table: Option<i64>) -> Result<(i64, String), ApiError> {
    let token = random_token(18);
    let mut sql = Sql::new("INSERT INTO reservations (owner_id,guest_name,contact,party_size,starts_at,status,note,table_number,public_token,created_at) VALUES (");
    sql.arg(owner)
        .push(",")
        .arg(booking.name.as_str())
        .push(",")
        .arg(booking.contact.as_str())
        .push(",")
        .arg(booking.party)
        .push(",")
        .arg(booking.start.timestamp_millis())
        .push(",")
        .arg(status)
        .push(",")
        .arg(booking.note.clone())
        .push(",")
        .arg(table)
        .push(",")
        .arg(token.as_str())
        .push(",")
        .arg(now_ms())
        .push(") RETURNING id");
    let row = sql.query().fetch_one(&mut *c).await?;
    Ok((row.int("id")?, token))
}

/// Bookable start times for one local date, for the guest page.
pub async fn availability(st: &St, slug: &str, date: NaiveDate, party: i64) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let restaurant = restaurant_by_slug(&mut c, slug).await?;
    let rules = rules(&mut c, &restaurant).await?;
    let mut result = json!({
        "hours_configured": !rules.hours.is_empty(),
        "timezone": rules.zone.name(),
        "max_party_size": rules.capacity,
        "slots": [],
    });
    let today = Utc::now().with_timezone(&rules.zone).date_naive();
    if rules.hours.is_empty() || party < 1 || date > today + Days::new(180) {
        return Ok(Json(result));
    }
    let from = start_of_day(rules.zone, date) - rules.length();
    let to = start_of_day(rules.zone, date + Days::new(1)) + rules.length();
    let existing = bookings(&mut c, restaurant.int("id")?, from, to, rules.duration).await?;
    let slots: Vec<Value> = rules
        .slots(date, party, &existing, Utc::now())
        .into_iter()
        .map(|slot| {
            json!({
                "starts_at": slot.to_rfc3339_opts(SecondsFormat::Secs, true),
                "label": slot.with_timezone(&rules.zone).format("%H:%M").to_string(),
            })
        })
        .collect();
    result["slots"] = json!(slots);
    Ok(Json(result))
}

/// A reservation request from a guest, checked against opening hours and capacity.
pub async fn request(st: &St, slug: &str, body: BookingRequest) -> ApiResult {
    let booking = body.validate()?;
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let restaurant = restaurant_by_slug(&mut c, slug).await?;
    if !restaurant.flag("reservations_enabled")? {
        return Err(bad("This restaurant does not take reservations online. Please call the restaurant."));
    }
    let rules = rules(&mut c, &restaurant).await?;
    let owner = restaurant.int("id")?;
    let now = Utc::now();
    if booking.start <= now {
        return Err(bad("Choose a future date and time"));
    }
    if booking.start > now + Duration::days(180) {
        return Err(bad("Reservations open up to 180 days ahead"));
    }
    if booking.party > rules.capacity {
        return Err(bad(format!("For groups larger than {}, please contact the restaurant directly", rules.capacity)));
    }
    if !rules.within_hours(booking.start) {
        return Err(bad("The restaurant does not take reservations at that time. Choose another time."));
    }
    let existing = bookings(&mut c, owner, booking.start - rules.length(), booking.start + rules.length(), rules.duration).await?;
    if !rules.fits(&existing, booking.start, booking.party) {
        return Err(conflict("That time is fully booked. Choose another time."));
    }
    let status = if restaurant.flag("reservation_auto_confirm")? { "confirmed" } else { "pending" };
    let (id, token) = insert(&mut c, owner, &booking, status, None).await?;

    let date = when(booking.start, rules.zone);
    let name = restaurant.text("name")?;
    let note = booking.note.as_ref().map(|note| format!("Note: {note}\n")).unwrap_or_default();
    st.mailer.send(
        &restaurant.text("email")?,
        &format!("New reservation request: {} guests, {date}", booking.party),
        format!(
            "{} asked for a table for {} on {date}.\nContact: {}\n{note}Status: {status}\n\nReview it in your dashboard: {}/?owner=1#reservations",
            booking.name, booking.party, booking.contact, crate::util::link_base(&st.cfg)
        ),
    );
    if looks_like_email(&booking.contact) {
        let confirmed = status == "confirmed";
        let subject = if confirmed { format!("Reservation confirmed at {name}") } else { format!("Reservation request received by {name}") };
        let message = if confirmed {
            format!("Your table for {} at {name} is confirmed for {date}.", booking.party)
        } else {
            format!("{name} received your request for {} guests on {date}. You will hear back when it is confirmed.", booking.party)
        };
        st.mailer.send(
            &booking.contact,
            &subject,
            format!("Hello {},\n\n{message}\n\nView or cancel your reservation: {}", booking.name, manage_link(&crate::util::link_base(&st.cfg), slug, &token)),
        );
    }
    Ok(Json(json!({"id": id, "status": status, "token": token})))
}

/// What a guest sees about their own reservation, looked up by its private token.
pub async fn for_guest(st: &St, slug: &str, token: &str) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT r.guest_name,r.party_size,r.starts_at,r.status,r.note FROM reservations r JOIN owners o ON o.id=r.owner_id \
         WHERE o.slug=$1 AND r.public_token=$2",
    )
    .bind(slug)
    .bind(token)
    .fetch_optional(&mut *c)
    .await?
    .ok_or_else(|| not_found("Reservation not found"))?;
    Ok(Json(row.json()?))
}

pub async fn cancel_by_guest(st: &St, slug: &str, token: &str) -> ApiResult {
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT r.id,r.status,r.starts_at,r.guest_name,r.party_size,o.email,o.timezone FROM reservations r \
         JOIN owners o ON o.id=r.owner_id WHERE o.slug=$1 AND r.public_token=$2",
    )
    .bind(slug)
    .bind(token)
    .fetch_optional(&mut *c)
    .await?
    .ok_or_else(|| not_found("Reservation not found"))?;
    let start = datetime(row.int("starts_at")?);
    if !["pending", "confirmed"].contains(&row.text("status")?.as_str()) || start <= Utc::now() {
        return Err(bad("This reservation can no longer be cancelled online. Please contact the restaurant."));
    }
    sqlx::query("UPDATE reservations SET status='cancelled' WHERE id=$1").bind(row.int("id")?).execute(&mut *c).await?;
    let guest = row.text("guest_name")?;
    st.mailer.send(
        &row.text("email")?,
        &format!("Reservation cancelled by guest: {guest}"),
        format!("{guest} cancelled their reservation for {} guests on {}.", row.int("party_size")?, when(start, zone(&row.text("timezone")?))),
    );
    ok()
}

// ---------------------------------------------------------------------------------------------
// Staff endpoints

pub fn routes() -> Router<St> {
    Router::new()
        .route("/reservations", get(list).post(staff_booking))
        .route("/reservations/{id}", put(update))
        .route("/reservations/calendar", get(calendar_link).post(new_calendar_link))
        .route("/reservation-settings", get(settings).put(save_settings))
        .route("/timezones", get(timezones))
}

async fn list(State(st): State<St>, user: AuthUser, Query(query): Query<HashMap<String, String>>) -> ApiResult {
    let since = now_ms() - 3 * 3_600_000;
    let columns = "id,guest_name,contact,party_size,starts_at,status,note,table_number,created_at,external_service";
    let sql = match query.get("scope").map(String::as_str).unwrap_or("upcoming") {
        "upcoming" => format!("SELECT {columns} FROM reservations WHERE owner_id=$1 AND starts_at >= $2 ORDER BY starts_at LIMIT 300"),
        "past" => format!("SELECT {columns} FROM reservations WHERE owner_id=$1 AND starts_at < $2 ORDER BY starts_at DESC LIMIT 200"),
        _ => return Err(bad("Invalid scope")),
    };
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query(&sql).bind(user.restaurant_id).bind(since).fetch_all(&mut *c).await?;
    Ok(Json(json!(rows.iter().map(|row| row.json()).collect::<Result<Vec<_>, _>>()?)))
}

/// A booking entered by staff, for example from a phone call. Staff decide availability themselves.
async fn staff_booking(State(st): State<St>, user: AuthUser, Body(body): Body<BookingRequest>) -> ApiResult {
    let booking = body.validate()?;
    let mut c = st.db.acquire().await?;
    if let Some(table) = body.table_number {
        let tables: i64 = sqlx::query_scalar("SELECT tables_count FROM owners WHERE id=$1").bind(user.restaurant_id).fetch_one(&mut *c).await?;
        if table > tables {
            return Err(not_found("Table not found"));
        }
    }
    if booking.start <= Utc::now() - Duration::hours(12) {
        return Err(bad("Choose a current or future date and time"));
    }
    let (id, token) = insert(&mut c, user.restaurant_id, &booking, "confirmed", body.table_number).await?;
    Ok(Json(json!({"id": id, "status": "confirmed", "token": token})))
}

#[derive(Deserialize)]
struct Update {
    status: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    table_number: Option<i64>,
    #[serde(default, deserialize_with = "de::flag")]
    clear_table: Option<bool>,
}

/// Status and table changes by staff. Emails the guest when the outcome changes and the contact is
/// an email address.
async fn update(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<Update>) -> ApiResult {
    if body.table_number.is_some_and(|t| t < 1) {
        return Err(invalid());
    }
    if body.status.as_deref().is_some_and(|s| !STATUSES.contains(&s)) {
        return Err(bad("Invalid status"));
    }
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT r.status,r.guest_name,r.contact,r.party_size,r.starts_at,r.public_token,r.external_service,r.external_id,o.name,o.slug,o.timezone,o.tables_count \
         FROM reservations r JOIN owners o ON o.id=r.owner_id WHERE r.id=$1 AND r.owner_id=$2",
    )
    .bind(id)
    .bind(user.restaurant_id)
    .fetch_optional(&mut *c)
    .await?
    .ok_or_else(|| not_found("Reservation not found"))?;
    if body.table_number.is_some_and(|t| t > row.int("tables_count").unwrap_or(0)) {
        return Err(not_found("Table not found"));
    }
    let mut sql = Sql::new("UPDATE reservations SET status=");
    match &body.status {
        Some(status) => sql.arg(status),
        None => sql.push("status"),
    };
    if body.clear_table == Some(true) {
        sql.push(", table_number=NULL");
    } else if let Some(table) = body.table_number {
        sql.push(", table_number=").arg(table);
    }
    sql.push(" WHERE id=").arg(id);
    sql.query().execute(&mut *c).await?;

    let Some(status) = body.status else { return ok() };
    // A booking from a booking site: the site hears of a cancellation, and emails its guest itself.
    if let (Some(service), Some(external)) = (row.text_opt("external_service")?, row.text_opt("external_id")?) {
        if matches!(status.as_str(), "cancelled" | "declined") && status != row.text("status")? {
            tokio::spawn(crate::services::booking_cancelled(st.clone(), user.restaurant_id, service, external));
        }
        return ok();
    }
    let contact = row.text("contact")?;
    if status == row.text("status")? || !looks_like_email(&contact) {
        return ok();
    }
    let date = when(datetime(row.int("starts_at")?), zone(&row.text("timezone")?));
    let name = row.text("name")?;
    let message = match status.as_str() {
        "confirmed" => format!("Your table for {} at {name} is confirmed for {date}.", row.int("party_size")?),
        "declined" => format!("{name} cannot accommodate your request for {date}. We are sorry and hope to welcome you another time."),
        "cancelled" => format!("Your reservation at {name} for {date} has been cancelled."),
        _ => return ok(),
    };
    let link = manage_link(&crate::util::link_base(&st.cfg), &row.text("slug")?, &row.text("public_token")?);
    st.mailer.send(&contact, &format!("Reservation {status}: {name}"), format!("Hello {},\n\n{message}\n\nDetails: {link}", row.text("guest_name")?));
    ok()
}

async fn settings(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query("SELECT timezone,reservation_duration_minutes,reservation_capacity,reservation_auto_confirm,tables_count FROM owners WHERE id=$1")
        .bind(user.restaurant_id)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    let tables = row.int("tables_count")?;
    Ok(Json(json!({
        "timezone": row.text("timezone")?,
        "duration_minutes": row.int("reservation_duration_minutes")?,
        "capacity": row.int_opt("reservation_capacity")?,
        "auto_confirm": row.flag("reservation_auto_confirm")?,
        "tables_count": tables,
        "default_capacity": tables * 4,
        "hours": opening_hours(&mut c, user.restaurant_id).await?,
    })))
}

#[derive(Deserialize)]
struct Hours {
    #[serde(default, deserialize_with = "de::int")]
    weekday: Option<i64>,
    opens: Option<String>,
    closes: Option<String>,
}

#[derive(Deserialize)]
struct Settings {
    timezone: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    duration_minutes: Option<i64>,
    #[serde(default, deserialize_with = "de::int")]
    capacity: Option<i64>,
    #[serde(default, deserialize_with = "de::flag")]
    auto_confirm: Option<bool>,
    hours: Option<Vec<Hours>>,
}

fn is_hh_mm(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 5 && bytes[2] == b':' && [0, 1, 3, 4].iter().all(|&i| bytes[i].is_ascii_digit())
}

async fn save_settings(State(st): State<St>, user: AuthUser, Body(s): Body<Settings>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let timezone = required(&s.timezone, 64)?;
    let duration = s.duration_minutes.unwrap_or(0);
    let hours = s.hours.as_ref().ok_or_else(invalid)?;
    let capacity_ok = s.capacity.is_none_or(|c| (1..=5000).contains(&c));
    let hours_ok = hours.iter().all(|h| {
        h.weekday.is_some_and(|d| (1..=7).contains(&d))
            && h.opens.as_deref().is_some_and(is_hh_mm)
            && h.closes.as_deref().is_some_and(is_hh_mm)
    });
    if !(15..=480).contains(&duration) || !capacity_ok || hours.len() > 50 || !hours_ok {
        return Err(invalid());
    }
    if timezone.parse::<Tz>().is_err() {
        return Err(bad("Select a valid time zone"));
    }
    let mut parsed = Vec::new();
    let mut seen = HashSet::new();
    for h in hours {
        let parse = |value: &Option<String>| NaiveTime::parse_from_str(value.as_deref().unwrap_or_default(), "%H:%M");
        let (Ok(opens), Ok(closes)) = (parse(&h.opens), parse(&h.closes)) else {
            return Err(bad("Enter opening hours as HH:MM"));
        };
        if closes <= opens {
            return Err(bad("Closing time must be after opening time on the same day"));
        }
        let weekday = h.weekday.unwrap_or_default();
        if !seen.insert((weekday, opens)) {
            return Err(bad("Opening hours overlap"));
        }
        parsed.push((weekday, opens.format("%H:%M").to_string(), closes.format("%H:%M").to_string()));
    }
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let mut sql = Sql::new("UPDATE owners SET timezone=");
    sql.arg(timezone)
        .push(", reservation_duration_minutes=")
        .arg(duration)
        .push(", reservation_capacity=")
        .arg(s.capacity)
        .push(", reservation_auto_confirm=")
        .arg(s.auto_confirm.unwrap_or(false))
        .push(" WHERE id=")
        .arg(owner);
    sql.query().execute(&mut *tx).await?;
    sqlx::query("DELETE FROM opening_hours WHERE owner_id=$1").bind(owner).execute(&mut *tx).await?;
    for (weekday, opens, closes) in parsed {
        sqlx::query("INSERT INTO opening_hours (owner_id,weekday,opens,closes) VALUES ($1,$2,$3,$4)")
            .bind(owner)
            .bind(weekday)
            .bind(opens)
            .bind(closes)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    ok()
}

async fn timezones() -> Json<Value> {
    let mut names: Vec<&str> = chrono_tz::TZ_VARIANTS
        .iter()
        .map(|tz| tz.name())
        .filter(|name| name.contains('/') && !name.starts_with("Etc/") && !name.starts_with("SystemV/"))
        .collect();
    names.sort_unstable();
    Json(json!(names))
}

// ---------------------------------------------------------------------------------------------
// The bookings calendar: a private address that Google Calendar, Apple Calendar or Outlook
// subscribe to, showing the restaurant's bookings. Anyone with the address can read it, so it
// holds a random token that managers can replace.

/// The calendar's address, made the first time it is asked for.
async fn calendar_link(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    let row = sqlx::query("SELECT slug,calendar_token FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    let token = match row.text_opt("calendar_token")? {
        Some(token) => token,
        None => {
            let token = random_token(24);
            sqlx::query("UPDATE owners SET calendar_token=$1 WHERE id=$2").bind(token.as_str()).bind(owner).execute(&mut *c).await?;
            token
        }
    };
    Ok(Json(calendar_view(&st, &row.text("slug")?, &token)))
}

/// A new address: calendars subscribed to the old one stop updating.
async fn new_calendar_link(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    let token = random_token(24);
    sqlx::query("UPDATE owners SET calendar_token=$1 WHERE id=$2").bind(token.as_str()).bind(owner).execute(&mut *c).await?;
    let slug: String = sqlx::query_scalar("SELECT slug FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    Ok(Json(calendar_view(&st, &slug, &token)))
}

fn calendar_view(st: &St, slug: &str, token: &str) -> Value {
    let online = crate::tunnel::address();
    let base = online.clone().or_else(|| st.cfg.network_url()).unwrap_or_else(|| st.cfg.public_url.clone());
    json!({"url": format!("{}/api/public/{slug}/calendar/{token}.ics", base.trim_end_matches('/')), "online": online.is_some()})
}

/// Text in a calendar field: backslashes, commas, semicolons and line breaks escaped.
fn ics_text(text: &str) -> String {
    text.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace("\r\n", "\\n").replace(['\n', '\r'], "\\n")
}

/// Calendar lines are at most 75 bytes; longer ones continue on lines starting with a space.
fn ics_fold(line: &str) -> String {
    let mut out = String::new();
    let mut length = 0;
    for c in line.chars() {
        if length + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            length = 1;
        }
        out.push(c);
        length += c.len_utf8();
    }
    out.push_str("\r\n");
    out
}

fn ics_time(ms: i64) -> String {
    datetime(ms).format("%Y%m%dT%H%M%SZ").to_string()
}

/// The restaurant's bookings from the last 30 days on, as an iCalendar file.
pub async fn calendar(st: &St, slug: &str, file: &str) -> Result<String, ApiError> {
    let token = file.strip_suffix(".ics").unwrap_or(file);
    if token.len() < 16 || token.len() > 64 {
        return Err(not_found("Calendar not found"));
    }
    let mut c = st.db.acquire().await?;
    let restaurant = sqlx::query("SELECT id,name,reservation_duration_minutes FROM owners WHERE slug=$1 AND calendar_token=$2")
        .bind(slug)
        .bind(token)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Calendar not found"))?;
    let now = now_ms();
    let rows = sqlx::query(
        "SELECT id,guest_name,contact,party_size,starts_at,status,note,table_number FROM reservations \
         WHERE owner_id=$1 AND status IN ('pending','confirmed','seated') AND starts_at >= $2 AND starts_at < $3 ORDER BY starts_at LIMIT 2000",
    )
    .bind(restaurant.int("id")?)
    .bind(now - 30 * 86_400_000)
    .bind(now + 366 * 86_400_000)
    .fetch_all(&mut *c)
    .await?;
    let name = restaurant.text("name")?;
    let minutes = restaurant.int("reservation_duration_minutes")?;
    let mut out = String::new();
    for line in ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//TableMan//Bookings//EN", "CALSCALE:GREGORIAN", "METHOD:PUBLISH"] {
        out.push_str(&ics_fold(line));
    }
    out.push_str(&ics_fold(&format!("X-WR-CALNAME:{}", ics_text(&format!("{name} bookings")))));
    out.push_str(&ics_fold("REFRESH-INTERVAL;VALUE=DURATION:PT15M"));
    for row in &rows {
        let starts = row.int("starts_at")?;
        let pending = row.text("status")? == "pending";
        let mut summary = format!("{} · {}", row.int("party_size")?, row.text("guest_name")?);
        if pending {
            summary.push_str(" (to confirm)");
        }
        let mut details = vec![format!("Contact: {}", row.text("contact")?)];
        if let Some(table) = row.int_opt("table_number")? {
            details.push(format!("Table {table}"));
        }
        if let Some(note) = row.text_opt("note")? {
            details.push(format!("Note: {note}"));
        }
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&ics_fold(&format!("UID:booking-{}@tableman", row.int("id")?)));
        out.push_str(&ics_fold(&format!("DTSTAMP:{}", ics_time(now))));
        out.push_str(&ics_fold(&format!("DTSTART:{}", ics_time(starts))));
        out.push_str(&ics_fold(&format!("DTEND:{}", ics_time(starts + minutes * 60_000))));
        out.push_str(&ics_fold(&format!("SUMMARY:{}", ics_text(&summary))));
        out.push_str(&ics_fold(&format!("DESCRIPTION:{}", ics_text(&details.join("\n")))));
        out.push_str(&ics_fold(if pending { "STATUS:TENTATIVE" } else { "STATUS:CONFIRMED" }));
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BERLIN: Tz = chrono_tz::Europe::Berlin;

    #[test]
    fn calendar_text_is_escaped_and_folded() {
        assert_eq!(ics_text("Ann, table 3; window\nseat"), "Ann\\, table 3\\; window\\nseat");
        assert_eq!(ics_text("a\nb"), "a\\nb");
        let long = format!("SUMMARY:{}", "é".repeat(60));
        let folded = ics_fold(&long);
        assert!(folded.split("\r\n").all(|line| line.len() <= 75), "{folded}");
        assert_eq!(folded.replace("\r\n ", ""), format!("{long}\r\n"));
    }

    fn monday() -> NaiveDate {
        NaiveDate::from_ymd_opt(2030, 6, 3).unwrap() // a Monday
    }

    fn hm(hour: u32, minute: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(hour, minute, 0).unwrap()
    }

    fn at(hour: u32, minute: u32) -> DateTime<Utc> {
        BERLIN.from_local_datetime(&monday().and_time(hm(hour, minute))).unwrap().with_timezone(&Utc)
    }

    fn rules() -> Rules {
        Rules {
            zone: BERLIN,
            duration: 90,
            capacity: 10,
            hours: vec![
                Interval { weekday: 1, opens: hm(12, 0), closes: hm(15, 0) },
                Interval { weekday: 1, opens: hm(18, 0), closes: hm(22, 0) },
            ],
        }
    }

    fn long_ago() -> DateTime<Utc> {
        "2030-01-01T00:00:00Z".parse().unwrap()
    }

    fn booking(hour: u32, minute: u32, party: i64) -> Booking {
        Booking { start: at(hour, minute), party }
    }

    #[test]
    fn slots_cover_opening_hours_and_end_by_closing_time() {
        let slots = rules().slots(monday(), 2, &[], long_ago());
        assert_eq!(slots[0], at(12, 0));
        assert!(slots.contains(&at(13, 30)));
        assert!(!slots.contains(&at(14, 0)), "a 90 minute booking at 14:00 would end after 15:00");
        assert!(slots.contains(&at(20, 30)));
        assert!(!slots.contains(&at(21, 0)));
        assert_eq!(slots.len(), 4 + 6);
    }

    #[test]
    fn closed_days_have_no_slots() {
        let tuesday = monday() + Days::new(1);
        assert!(rules().slots(tuesday, 2, &[], long_ago()).is_empty());
        let evening = BERLIN.from_local_datetime(&tuesday.and_time(hm(19, 0))).unwrap().with_timezone(&Utc);
        assert!(!rules().within_hours(evening));
    }

    #[test]
    fn capacity_counts_overlapping_bookings_only() {
        let bookings = [booking(18, 0, 6), booking(19, 0, 3)];
        let r = rules();
        assert_eq!(r.peak_guests(&bookings, at(19, 0)), 9);
        assert!(!r.fits(&bookings, at(19, 0), 2));
        assert!(r.fits(&bookings, at(19, 0), 1));
        // The 18:00 booking has left by 19:30; only the 19:00 party of 3 remains.
        assert!(r.fits(&bookings, at(19, 30), 7));
        // 17:30 is outside opening hours even though capacity allows it.
        assert!(!r.fits(&bookings, at(17, 30), 1));
    }

    #[test]
    fn later_bookings_inside_the_window_are_checked() {
        let bookings = [booking(19, 0, 8)];
        assert!(!rules().fits(&bookings, at(18, 0), 4), "would overlap the 19:00 party");
        assert!(rules().fits(&bookings, at(18, 0), 2));
    }

    #[test]
    fn parties_larger_than_capacity_never_fit() {
        assert!(!rules().fits(&[], at(12, 0), 11));
        assert!(rules().slots(monday(), 11, &[], long_ago()).is_empty());
    }

    #[test]
    fn past_slots_are_hidden() {
        let slots = rules().slots(monday(), 2, &[], at(19, 10));
        assert_eq!(slots[0], at(19, 30));
    }

    #[test]
    fn times_skipped_by_daylight_saving_are_not_offered() {
        // Clocks in Berlin jump from 02:00 to 03:00 on Sunday 2030-03-31.
        let change = NaiveDate::from_ymd_opt(2030, 3, 31).unwrap();
        let r = Rules { zone: BERLIN, duration: 30, capacity: 10, hours: vec![Interval { weekday: 7, opens: hm(1, 0), closes: hm(4, 0) }] };
        let labels: Vec<String> = r.slots(change, 2, &[], long_ago()).iter().map(|s| s.with_timezone(&BERLIN).format("%H:%M").to_string()).collect();
        assert_eq!(labels, ["01:00", "01:30", "03:00", "03:30"]);
    }

    #[test]
    fn any_time_is_accepted_without_opening_hours() {
        let open = Rules { zone: BERLIN, duration: 90, capacity: 10, hours: vec![] };
        assert!(open.within_hours(at(3, 0)));
        assert!(open.slots(monday(), 2, &[], long_ago()).is_empty());
    }

    #[test]
    fn hh_mm_format() {
        assert!(is_hh_mm("09:30"));
        assert!(!is_hh_mm("9:30"));
        assert!(!is_hh_mm("09-30"));
    }
}
