//! Endpoints for guests. No sign-in: guests are identified by the restaurant slug and by private
//! order and reservation tokens.

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    db::*,
    error::*,
    menu, orders, payments,
    reservations::{self, BookingRequest},
    restaurant::{profile, PROFILE_COLUMNS},
    service,
    util::*,
    waitlist::{self, Join},
    St,
};

pub fn routes() -> Router<St> {
    Router::new()
        .route("/public/{slug}", get(restaurant))
        .route("/public/{slug}/hero", get(hero))
        .route("/public/{slug}/logo", get(logo))
        .route("/public/{slug}/icon/{size}", get(logo_icon))
        .route("/public/{slug}/menu/{item}/photo", get(menu_photo))
        .route("/public/{slug}/orders", post(order))
        .route("/public/{slug}/orders/{token}", get(order_status))
        .route("/public/{slug}/orders/{token}/pay", post(pay))
        .route("/public/{slug}/requests", post(service_request))
        .route("/public/{slug}/availability", get(availability))
        .route("/public/{slug}/reservations", post(reserve))
        .route("/public/{slug}/reservations/{token}", get(reservation))
        .route("/public/{slug}/reservations/{token}/cancel", post(cancel))
        .route("/public/{slug}/waitlist", get(waiting).post(join_waitlist))
        .route("/public/{slug}/waitlist/{token}", get(waitlist_place))
        .route("/public/{slug}/waitlist/{token}/leave", post(leave_waitlist))
        .route("/public/{slug}/calendar/{file}", get(calendar))
}

async fn restaurant(State(st): State<St>, P(slug): P<String>) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(&format!("SELECT {PROFILE_COLUMNS} FROM owners WHERE slug=$1"))
        .bind(slug.as_str())
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Restaurant not found"))?;
    let id = row.int("id")?;
    let mut object = profile(&row)?;
    object.insert("menu".into(), json!(menu::items(&mut c, id, &slug).await?));
    object.insert("opening_hours".into(), reservations::opening_hours(&mut c, id).await?);
    // Whether guests can be promised confirmation emails.
    object.insert("email_enabled".into(), json!(st.mailer.enabled()));
    object.insert("online_payment".into(), json!(payments::online_available(&mut c, id).await?));
    // Add-ons that are off leave no trace on the guest page.
    let addons = crate::addons::enabled(&mut c, id).await?;
    if !addons.contains(&"languages") {
        if let Some(languages) = object.get_mut("menu_languages").and_then(Value::as_object_mut) {
            languages.insert("extra".into(), json!([]));
        }
    }
    if !addons.contains(&"google") {
        object.insert("google_review_url".into(), Value::Null);
    }
    Ok(Json(Value::Object(object)))
}

/// Image URLs carry a content hash, so images can be cached for a long time.
fn image(bytes: Vec<u8>, content_type: String) -> Response {
    (
        [(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "public, max-age=31536000, immutable".to_string())],
        bytes,
    )
        .into_response()
}

async fn hero(State(st): State<St>, P(slug): P<String>) -> ApiResult<Response> {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query("SELECT hero_image,hero_image_type FROM owners WHERE slug=$1 AND hero_image IS NOT NULL")
        .bind(slug)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    Ok(image(row.bytes("hero_image")?, row.text("hero_image_type")?))
}

async fn logo(State(st): State<St>, P(slug): P<String>) -> ApiResult<Response> {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query("SELECT logo,logo_type FROM owners WHERE slug=$1 AND logo IS NOT NULL")
        .bind(slug)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    Ok(image(row.bytes("logo")?, row.text("logo_type")?))
}

/// A home screen icon made from the logo, in the sizes web.rs lists.
async fn logo_icon(State(st): State<St>, P((slug, size)): P<(String, u32)>) -> ApiResult<Response> {
    if !crate::web::ICON_SIZES.contains(&size) {
        return Err(not_found("Not found"));
    }
    let mut c = st.db.acquire().await?;
    // Made once per logo and size: decoding and resizing a large logo takes a while.
    let hash: Option<String> = sqlx::query_scalar::<_, Option<String>>("SELECT logo_hash FROM owners WHERE slug=$1 AND logo IS NOT NULL")
        .bind(slug.as_str())
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    if let Some(png) = hash.as_deref().and_then(|hash| crate::web::kept_logo_icon(hash, size)) {
        return Ok(image(png, "image/png".into()));
    }
    let row = sqlx::query("SELECT logo FROM owners WHERE slug=$1 AND logo IS NOT NULL")
        .bind(slug)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    let bytes = row.bytes("logo")?;
    let png = tokio::task::spawn_blocking(move || crate::web::logo_icon(&bytes, size)).await.map_err(internal)?.ok_or_else(|| not_found("Not found"))?;
    if let Some(hash) = hash {
        crate::web::keep_logo_icon(hash, size, png.clone());
    }
    Ok(image(png, "image/png".into()))
}

async fn menu_photo(State(st): State<St>, P((slug, item)): P<(String, i64)>) -> ApiResult<Response> {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT menu.photo,menu.photo_type FROM menu JOIN owners ON menu.owner_id=owners.id \
         WHERE owners.slug=$1 AND menu.id=$2 AND menu.photo IS NOT NULL",
    )
    .bind(slug)
    .bind(item)
    .fetch_optional(&mut *c)
    .await?
    .ok_or_else(|| not_found("Not found"))?;
    Ok(image(row.bytes("photo")?, row.text("photo_type")?))
}

async fn restaurant_id(st: &St, slug: &str) -> Result<i64, ApiError> {
    let mut c = st.db.acquire().await?;
    let id: Option<i64> = sqlx::query_scalar("SELECT id FROM owners WHERE slug=$1").bind(slug).fetch_optional(&mut *c).await?;
    id.ok_or_else(|| not_found("Restaurant not found"))
}

/// The guest page to return to after paying online. It must be on this server, under the address
/// the guest used, so a payment page cannot send guests elsewhere.
fn return_url(headers: &HeaderMap, value: &Option<String>) -> Result<String, ApiError> {
    let text = trim_to_none(value).ok_or_else(invalid)?;
    let url = url::Url::parse(&text).map_err(|_| invalid())?;
    let host = match (url.host_str(), url.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.to_string(),
        _ => return Err(invalid()),
    };
    let used = [header::HOST.as_str(), "x-forwarded-host"]
        .iter()
        .filter_map(|name| headers.get(*name).and_then(|v| v.to_str().ok()))
        .any(|value| value.eq_ignore_ascii_case(&host));
    if !["http", "https"].contains(&url.scheme()) || !used || text.len() > 1000 {
        return Err(bad("Invalid return address"));
    }
    Ok(text)
}

async fn order(State(st): State<St>, headers: HeaderMap, P(slug): P<String>, Body(body): Body<orders::OrderRequest>) -> ApiResult {
    let id = restaurant_id(&st, &slug).await?;
    let online = body.payment_method.as_deref().map(str::trim) == Some("online");
    let back = if online { Some(return_url(&headers, &body.return_url)?) } else { None };
    let Json(mut created) = orders::create(&st, id, body, "guest").await?;
    if let Some(back) = back {
        let order_id = created["id"].as_i64().ok_or_else(|| internal("order without id"))?;
        match payments::start(&st, id, order_id, &back).await {
            Ok(url) => created["payment_url"] = json!(url),
            Err(error) => {
                // The guest is told and can order again, for example paying at the counter.
                let _guard = st.lock.lock().await;
                let mut c = st.db.acquire().await?;
                // The table stays occupied: the guest is still sitting at it.
                sqlx::query("UPDATE orders SET status='cancelled', updated_at=$1 WHERE id=$2 AND owner_id=$3")
                    .bind(now_ms())
                    .bind(order_id)
                    .bind(id)
                    .execute(&mut *c)
                    .await?;
                return Err(error);
            }
        }
    }
    Ok(Json(created))
}

async fn guest_order(st: &St, slug: &str, token: &str) -> Result<sqlx::any::AnyRow, ApiError> {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT o.id,o.owner_id,o.status,o.payment_status,o.payment_method,o.items,o.total,o.currency,o.fulfillment,o.table_number,o.created_at \
         FROM orders o JOIN owners r ON r.id=o.owner_id WHERE r.slug=$1 AND o.public_token=$2",
    )
    .bind(slug)
    .bind(token)
    .fetch_optional(&mut *c)
    .await?
    .ok_or_else(|| not_found("Order not found"))?;
    Ok(row)
}

/// Live status of a guest's own order. An order waiting for its online payment is checked with
/// the payment provider first, so it moves on as soon as the guest comes back from paying.
async fn order_status(State(st): State<St>, P((slug, token)): P<(String, String)>) -> ApiResult {
    let mut row = guest_order(&st, &slug, &token).await?;
    if row.text("status")? == "awaiting_payment" {
        if let Err(error) = payments::refresh_order(&st, row.int("id")?).await {
            tracing::warn!("Could not check an online payment: {}", error.detail);
        }
        row = guest_order(&st, &slug, &token).await?;
    }
    let mut value = row.json()?;
    if let Some(object) = value.as_object_mut() {
        object.remove("owner_id");
    }
    Ok(Json(value))
}

#[derive(Deserialize)]
struct PayRequest {
    return_url: Option<String>,
}

/// A new payment page for an order that is still waiting for its online payment.
async fn pay(State(st): State<St>, headers: HeaderMap, P((slug, token)): P<(String, String)>, Body(body): Body<PayRequest>) -> ApiResult {
    let back = return_url(&headers, &body.return_url)?;
    let row = guest_order(&st, &slug, &token).await?;
    let url = payments::start(&st, row.int("owner_id")?, row.int("id")?, &back).await?;
    Ok(Json(json!({"payment_url": url})))
}

#[derive(Deserialize)]
struct ServiceRequest {
    #[serde(default, deserialize_with = "de::int")]
    table_number: Option<i64>,
    request_type: Option<String>,
}

/// A request for assistance, water or the bill. Repeating a request that is still open returns it.
async fn service_request(State(st): State<St>, P(slug): P<String>, Body(body): Body<ServiceRequest>) -> ApiResult {
    let table = body.table_number.unwrap_or(0);
    let kind = required(&body.request_type, usize::MAX)?;
    if table < 1 {
        return Err(invalid());
    }
    if !service::TYPES.contains(&kind.as_str()) {
        return Err(bad("Invalid request type"));
    }
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let restaurant = sqlx::query("SELECT id,tables_count FROM owners WHERE slug=$1")
        .bind(slug)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Restaurant not found"))?;
    if table > restaurant.int("tables_count")? {
        return Err(not_found("Table not found"));
    }
    let owner = restaurant.int("id")?;
    let open = sqlx::query("SELECT id,status FROM service_requests WHERE owner_id=$1 AND table_number=$2 AND request_type=$3 AND status='new'")
        .bind(owner)
        .bind(table)
        .bind(kind.as_str())
        .fetch_optional(&mut *c)
        .await?;
    let row = match open {
        Some(row) => row,
        None => {
            sqlx::query("INSERT INTO service_requests (owner_id,table_number,request_type,created_at) VALUES ($1,$2,$3,$4) RETURNING id,status")
                .bind(owner)
                .bind(table)
                .bind(kind.as_str())
                .bind(now_ms())
                .fetch_one(&mut *c)
                .await?
        }
    };
    Ok(Json(row.json()?))
}

async fn availability(State(st): State<St>, P(slug): P<String>, Query(query): Query<HashMap<String, String>>) -> ApiResult {
    let date = query.get("date").ok_or_else(invalid)?;
    let party = match query.get("party") {
        None => 2,
        Some(text) => text.trim().parse::<i64>().map_err(|_| invalid())?,
    };
    let date = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").map_err(|_| bad("Enter a date as YYYY-MM-DD"))?;
    reservations::availability(&st, &slug, date, party).await
}

async fn reserve(State(st): State<St>, P(slug): P<String>, Body(body): Body<BookingRequest>) -> ApiResult {
    reservations::request(&st, &slug, body).await
}

async fn reservation(State(st): State<St>, P((slug, token)): P<(String, String)>) -> ApiResult {
    reservations::for_guest(&st, &slug, &token).await
}

async fn cancel(State(st): State<St>, P((slug, token)): P<(String, String)>) -> ApiResult {
    reservations::cancel_by_guest(&st, &slug, &token).await
}

async fn waiting(State(st): State<St>, P(slug): P<String>) -> ApiResult {
    waitlist::waiting(&st, &slug).await
}

async fn join_waitlist(State(st): State<St>, P(slug): P<String>, Body(body): Body<Join>) -> ApiResult {
    waitlist::join(&st, &slug, body).await
}

async fn waitlist_place(State(st): State<St>, P((slug, token)): P<(String, String)>) -> ApiResult {
    waitlist::for_guest(&st, &slug, &token).await
}

async fn leave_waitlist(State(st): State<St>, P((slug, token)): P<(String, String)>) -> ApiResult {
    waitlist::leave(&st, &slug, &token).await
}

/// The bookings calendar that the restaurant's calendar app subscribes to, at its private address.
async fn calendar(State(st): State<St>, P((slug, file)): P<(String, String)>) -> ApiResult<Response> {
    let text = reservations::calendar(&st, &slug, &file).await?;
    Ok((
        [(header::CONTENT_TYPE, "text/calendar; charset=utf-8".to_string()), (header::CACHE_CONTROL, "no-store".to_string())],
        text,
    )
        .into_response())
}
