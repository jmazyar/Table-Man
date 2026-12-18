//! Menu items, their photos and their display order. Staff can read the menu and mark dishes sold
//! out; managers can change it.

use axum::{
    extract::{FromRequest, Request, State},
    routing::{get, post, put},
    Json, Router,
};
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

const ITEM_COLUMNS: &str = "id,name,description,price,category,allergens,available,position,photo_hash";

fn item_json(row: &AnyRow, slug: &str) -> Result<Value, ApiError> {
    let id = row.int("id")?;
    let photo = row.text_opt("photo_hash")?.map(|hash| format!("/api/public/{slug}/menu/{id}/photo?v={hash}"));
    Ok(json!({
        "id": id,
        "name": row.text("name")?,
        "description": row.text("description")?,
        "price": row.int("price")?,
        "category": row.text("category")?,
        "allergens": row.text("allergens")?,
        "available": row.flag("available")?,
        "position": row.int("position")?,
        "photo_url": photo,
    }))
}

/// The restaurant's menu in display order, shared by the dashboard and the guest page.
pub async fn items(c: &mut Conn, owner: i64, slug: &str) -> Result<Vec<Value>, ApiError> {
    let rows = sqlx::query(&format!("SELECT {ITEM_COLUMNS} FROM menu WHERE owner_id=$1 ORDER BY position, id")).bind(owner).fetch_all(&mut *c).await?;
    rows.iter().map(|row| item_json(row, slug)).collect()
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/menu", get(list).post(add))
        .route("/menu/{id}", put(update).delete(remove))
        .route("/menu/{id}/availability", put(availability))
        .route("/menu/{id}/photo", put(upload_photo).delete(delete_photo))
        .route("/menu/{id}/move", post(move_item))
}

#[derive(Deserialize)]
struct Item {
    name: Option<String>,
    description: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    price: Option<i64>,
    category: Option<String>,
    allergens: Option<String>,
    #[serde(default, deserialize_with = "de::flag")]
    available: Option<bool>,
}

struct CleanItem {
    name: String,
    description: String,
    price: i64,
    category: String,
    allergens: String,
    available: Option<bool>,
}

impl Item {
    fn validate(self) -> Result<CleanItem, ApiError> {
        let name = required(&self.name, 120)?;
        let text = |value: &Option<String>, max| optional(value, max).map(|v| v.unwrap_or_default().trim().to_string());
        let price = self.price.unwrap_or(0);
        if !(0..=10_000_000).contains(&price) {
            return Err(invalid());
        }
        Ok(CleanItem {
            name: name.trim().to_string(),
            description: text(&self.description, 500)?,
            price,
            category: text(&self.category, 100)?,
            allergens: text(&self.allergens, 500)?,
            available: self.available,
        })
    }
}

async fn slug(c: &mut Conn, owner: i64) -> Result<String, ApiError> {
    let slug: Option<String> = sqlx::query_scalar("SELECT slug FROM owners WHERE id=$1").bind(owner).fetch_optional(&mut *c).await?;
    slug.ok_or_else(|| not_found("Restaurant not found"))
}

async fn list(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let slug = slug(&mut c, user.restaurant_id).await?;
    Ok(Json(json!(items(&mut c, user.restaurant_id, &slug).await?)))
}

/// Adds an item from a JSON body, or from a multipart form with an "item" JSON part and an
/// optional "photo".
async fn add(State(st): State<St>, user: AuthUser, request: Request) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let (item, photo) = if is_multipart(&request) {
        let mut parts = multipart_parts(request, &st).await?;
        let item: Item = serde_json::from_slice(&parts.remove("item").ok_or_else(invalid)?).map_err(|_| invalid())?;
        let photo = match parts.remove("photo") {
            Some(bytes) if !bytes.is_empty() => Some(read_photo(bytes).await?),
            _ => None,
        };
        (item, photo)
    } else {
        let Body(item) = Body::<Item>::from_request(request, &st).await?;
        (item, None)
    };
    let item = item.validate()?;
    let mut sql = Sql::new("INSERT INTO menu (owner_id,name,description,price,category,allergens,available,position");
    if photo.is_some() {
        sql.push(",photo,photo_type,photo_hash");
    }
    sql.push(") VALUES (")
        .arg(owner)
        .push(",")
        .arg(item.name)
        .push(",")
        .arg(item.description)
        .push(",")
        .arg(item.price)
        .push(",")
        .arg(item.category)
        .push(",")
        .arg(item.allergens)
        .push(",")
        .arg(item.available.unwrap_or(true))
        .push(",(SELECT COALESCE(MAX(position),0)+1 FROM menu WHERE owner_id=")
        .arg(owner)
        .push(")");
    if let Some(photo) = photo {
        sql.push(",").arg(photo.bytes).push(",").arg(photo.content_type).push(",").arg(photo.hash);
    }
    sql.push(") RETURNING id");
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let row = sql.query().fetch_one(&mut *c).await?;
    Ok(Json(json!({"id": row.int("id")?})))
}

async fn update(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(item): Body<Item>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let item = item.validate()?;
    let mut sql = Sql::new("UPDATE menu SET name=");
    sql.arg(item.name)
        .push(", description=")
        .arg(item.description)
        .push(", price=")
        .arg(item.price)
        .push(", category=")
        .arg(item.category)
        .push(", allergens=")
        .arg(item.allergens);
    if let Some(available) = item.available {
        sql.push(", available=").arg(available);
    }
    sql.push(" WHERE id=").arg(id).push(" AND owner_id=").arg(owner);
    let mut c = st.db.acquire().await?;
    if sql.query().execute(&mut *c).await?.rows_affected() == 0 {
        return Err(not_found("Menu item not found"));
    }
    ok()
}

#[derive(Deserialize)]
struct Availability {
    #[serde(default, deserialize_with = "de::flag")]
    available: Option<bool>,
}

/// Lets floor staff mark a dish sold out without granting full menu editing.
async fn availability(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<Availability>) -> ApiResult {
    let available = body.available.ok_or_else(invalid)?;
    let mut c = st.db.acquire().await?;
    let updated = sqlx::query("UPDATE menu SET available=$1 WHERE id=$2 AND owner_id=$3")
        .bind(i64::from(available))
        .bind(id)
        .bind(user.restaurant_id)
        .execute(&mut *c)
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(not_found("Menu item not found"));
    }
    ok()
}

async fn upload_photo(State(st): State<St>, user: AuthUser, P(id): P<i64>, request: Request) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let photo = uploaded_photo(request, &st).await?;
    let mut c = st.db.acquire().await?;
    let updated = sqlx::query("UPDATE menu SET photo=$1, photo_type=$2, photo_hash=$3 WHERE id=$4 AND owner_id=$5")
        .bind(photo.bytes)
        .bind(photo.content_type)
        .bind(photo.hash)
        .bind(id)
        .bind(owner)
        .execute(&mut *c)
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(not_found("Menu item not found"));
    }
    ok()
}

async fn delete_photo(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    let updated = sqlx::query("UPDATE menu SET photo=NULL, photo_type=NULL, photo_hash=NULL WHERE id=$1 AND owner_id=$2")
        .bind(id)
        .bind(owner)
        .execute(&mut *c)
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(not_found("Menu item not found"));
    }
    ok()
}

#[derive(Deserialize)]
struct Move {
    direction: Option<String>,
}

/// Swaps the item with its neighbour in display order.
async fn move_item(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<Move>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let up = match body.direction.as_deref() {
        Some("up") => true,
        Some("down") => false,
        _ => return Err(invalid()),
    };
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let mut ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM menu WHERE owner_id=$1 ORDER BY position, id").bind(owner).fetch_all(&mut *tx).await?;
    let index = ids.iter().position(|item| *item == id).ok_or_else(|| not_found("Menu item not found"))?;
    let target = if up { index.checked_sub(1) } else { Some(index + 1) };
    if let Some(target) = target.filter(|t| *t < ids.len()) {
        ids.swap(index, target);
    }
    for (position, item) in ids.iter().enumerate() {
        sqlx::query("UPDATE menu SET position=$1 WHERE id=$2").bind(position as i64 + 1).bind(*item).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    ok()
}

async fn remove(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut c = st.db.acquire().await?;
    sqlx::query("DELETE FROM menu WHERE id=$1 AND owner_id=$2").bind(id).bind(owner).execute(&mut *c).await?;
    ok()
}
