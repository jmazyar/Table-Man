//! Endpoints for guests. No sign-in: guests are identified by the restaurant slug and by private
//! order and reservation tokens.

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    http::header,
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
    menu, orders,
    reservations::{self, BookingRequest},
    restaurant::{profile, PROFILE_COLUMNS},
    service,
    util::*,
    St,
};

pub fn routes() -> Router<St> {
    Router::new()
        .route("/public/{slug}", get(restaurant))
        .route("/public/{slug}/hero", get(hero))
        .route("/public/{slug}/menu/{item}/photo", get(menu_photo))
        .route("/public/{slug}/orders", post(order))
        .route("/public/{slug}/orders/{token}", get(order_status))
        .route("/public/{slug}/requests", post(service_request))
        .route("/public/{slug}/availability", get(availability))
        .route("/public/{slug}/reservations", post(reserve))
        .route("/public/{slug}/reservations/{token}", get(reservation))
        .route("/public/{slug}/reservations/{token}/cancel", post(cancel))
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

async fn order(State(st): State<St>, P(slug): P<String>, Body(body): Body<orders::OrderRequest>) -> ApiResult {
    let id = restaurant_id(&st, &slug).await?;
    orders::create(&st, id, body, "guest").await
}

/// Live status of a guest's own order.
async fn order_status(State(st): State<St>, P((slug, token)): P<(String, String)>) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT o.id,o.status,o.payment_status,o.items,o.total,o.currency,o.fulfillment,o.table_number,o.created_at \
         FROM orders o JOIN owners r ON r.id=o.owner_id WHERE r.slug=$1 AND o.public_token=$2",
    )
    .bind(slug)
    .bind(token)
    .fetch_optional(&mut *c)
    .await?
    .ok_or_else(|| not_found("Order not found"))?;
    Ok(Json(row.json()?))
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
