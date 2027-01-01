//! Menu items, their photos and their display order. Staff can read the menu and mark dishes sold
//! out; managers can change it.
//!
//! A menu can be translated: the restaurant picks the language it is written in and the languages
//! guests can switch to, translates its category names once, and each dish's name, description
//! and allergens. Orders keep the names in the menu's own language, for the kitchen.

use axum::{
    extract::{FromRequest, Request, State},
    routing::{get, post, put},
    Json, Router,
};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sqlx::any::AnyRow;

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

const ITEM_COLUMNS: &str = "id,name,description,price,category,allergens,available,position,photo_hash,translations,barcode";

/// Languages a menu can be written in or translated into: (code, name in the language itself).
pub const LANGUAGES: &[(&str, &str)] = &[
    ("ar", "العربية"), ("bn", "বাংলা"), ("cs", "Čeština"), ("da", "Dansk"), ("de", "Deutsch"), ("el", "Ελληνικά"), ("en", "English"),
    ("es", "Español"), ("fa", "فارسی"), ("fi", "Suomi"), ("fr", "Français"), ("he", "עברית"), ("hi", "हिन्दी"), ("hu", "Magyar"),
    ("id", "Bahasa Indonesia"), ("it", "Italiano"), ("ja", "日本語"), ("ko", "한국어"), ("ms", "Bahasa Melayu"), ("nl", "Nederlands"),
    ("no", "Norsk"), ("pl", "Polski"), ("pt", "Português"), ("ro", "Română"), ("ru", "Русский"), ("sv", "Svenska"), ("ta", "தமிழ்"),
    ("th", "ไทย"), ("tl", "Filipino"), ("tr", "Türkçe"), ("uk", "Українська"), ("ur", "اردو"), ("vi", "Tiếng Việt"),
    ("zh-Hans", "简体中文"), ("zh-Hant", "繁體中文"),
];

/// Guests switch between this many languages at most, besides the menu's own.
const MAX_LANGUAGES: usize = 8;

fn known(code: &str) -> bool {
    LANGUAGES.iter().any(|(c, _)| *c == code)
}

/// The restaurant's menu languages (owners.menu_languages).
#[derive(Serialize, Deserialize)]
pub struct Languages {
    /// The language the menu is written in.
    base: String,
    /// The languages guests can switch to.
    #[serde(default)]
    extra: Vec<String>,
    /// Category names by language: {"de": {"Drinks": "Getränke"}}.
    #[serde(default)]
    categories: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for Languages {
    fn default() -> Self {
        Languages { base: "en".into(), extra: Vec::new(), categories: BTreeMap::new() }
    }
}

/// The restaurant's menu languages for the guest page and the menu editor, with their names.
pub fn languages_json(stored: Option<String>) -> Value {
    let languages: Languages = stored.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let names: Map<String, Value> = std::iter::once(&languages.base)
        .chain(&languages.extra)
        .filter_map(|code| LANGUAGES.iter().find(|(c, _)| *c == code.as_str()).map(|(c, name)| (c.to_string(), json!(name))))
        .collect();
    json!({"base": languages.base, "extra": languages.extra, "categories": languages.categories, "names": names})
}

/// A dish's translations, checked: {"de": {"name": …, "description": …, "allergens": …}}. Empty
/// fields are left out, so the guest page falls back to the menu's own language.
fn clean_translations(value: &Value) -> Result<String, ApiError> {
    let object = value.as_object().ok_or_else(invalid)?;
    let mut out = Map::new();
    for (code, fields) in object {
        if !known(code) {
            return Err(bad("Unknown language"));
        }
        let fields = fields.as_object().ok_or_else(invalid)?;
        let mut clean = Map::new();
        for (field, max) in [("name", 120), ("description", 500), ("allergens", 500)] {
            match fields.get(field) {
                None | Some(Value::Null) => {}
                Some(Value::String(text)) => {
                    let text = text.trim();
                    if len16(text) > max {
                        return Err(invalid());
                    }
                    if !text.is_empty() {
                        clean.insert(field.to_string(), json!(text));
                    }
                }
                _ => return Err(invalid()),
            }
        }
        if !clean.is_empty() {
            out.insert(code.clone(), Value::Object(clean));
        }
    }
    Ok(Value::Object(out).to_string())
}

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
        // The product's barcode, scanned at the self-checkout (kiosk.rs).
        "barcode": row.text_opt("barcode")?,
        "translations": row.text_opt("translations")?.and_then(|text| serde_json::from_str::<Value>(&text).ok()).unwrap_or_else(|| json!({})),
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
        .route("/menu/many", post(add_many))
        .route("/menu/{id}", put(update).delete(remove))
        .route("/menu/{id}/availability", put(availability))
        .route("/menu/{id}/photo", put(upload_photo).delete(delete_photo))
        .route("/menu/{id}/move", post(move_item))
        .route("/menu/order", put(set_order))
        .route("/menu/languages", get(get_languages).put(save_languages))
}

async fn get_languages(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let stored: Option<String> = sqlx::query_scalar("SELECT menu_languages FROM owners WHERE id=$1").bind(user.restaurant_id).fetch_one(&mut *c).await?;
    let mut view = languages_json(stored);
    view["known"] = json!(LANGUAGES.iter().map(|(code, name)| json!({"code": code, "name": name})).collect::<Vec<_>>());
    Ok(Json(view))
}

/// The menu's own language, the languages guests can switch to, and the category names in them.
async fn save_languages(State(st): State<St>, user: AuthUser, Body(body): Body<Languages>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    if !known(&body.base) {
        return Err(bad("Choose the language your menu is written in."));
    }
    let mut extra: Vec<String> = Vec::new();
    for code in body.extra {
        if !known(&code) {
            return Err(bad("Unknown language"));
        }
        if code != body.base && !extra.contains(&code) {
            extra.push(code);
        }
    }
    if extra.len() > MAX_LANGUAGES {
        return Err(bad(format!("Choose at most {MAX_LANGUAGES} languages.")));
    }
    let mut categories: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (code, names) in body.categories {
        if !extra.contains(&code) || names.len() > 300 {
            continue;
        }
        let mut clean = BTreeMap::new();
        for (category, name) in names {
            let (category, name) = (category.trim().to_string(), name.trim().to_string());
            if len16(&category) > 100 || len16(&name) > 100 {
                return Err(invalid());
            }
            if !category.is_empty() && !name.is_empty() {
                clean.insert(category, name);
            }
        }
        if !clean.is_empty() {
            categories.insert(code, clean);
        }
    }
    let stored = serde_json::to_string(&Languages { base: body.base, extra, categories }).map_err(internal)?;
    {
        let mut c = st.db.acquire().await?;
        sqlx::query("UPDATE owners SET menu_languages=$1 WHERE id=$2").bind(stored).bind(owner).execute(&mut *c).await?;
    }
    get_languages(State(st), user).await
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
    translations: Option<Value>,
    barcode: Option<String>,
}

struct CleanItem {
    name: String,
    description: String,
    price: i64,
    category: String,
    allergens: String,
    available: Option<bool>,
    translations: Option<String>,
    /// Left out: unchanged. Empty: removed.
    barcode: Option<Option<String>>,
}

/// A barcode as scanners type it: letters, digits and the few signs barcodes carry, no spaces.
fn clean_barcode(value: &Option<String>) -> Result<Option<Option<String>>, ApiError> {
    let Some(text) = value else { return Ok(None) };
    let text = text.trim();
    if text.is_empty() {
        return Ok(Some(None));
    }
    if text.len() > 64 || !text.chars().all(|c| c.is_ascii_graphic()) {
        return Err(bad("A barcode has up to 64 letters and digits, without spaces."));
    }
    Ok(Some(Some(text.to_string())))
}

impl Item {
    fn validate(self) -> Result<CleanItem, ApiError> {
        let name = required(&self.name, 120)?;
        let text = |value: &Option<String>, max| optional(value, max).map(|v| v.unwrap_or_default().trim().to_string());
        let price = self.price.unwrap_or(0);
        // Order totals must fit in 32 bits (orders.rs), so a single price does too.
        if !(0..=i64::from(i32::MAX)).contains(&price) {
            return Err(invalid());
        }
        Ok(CleanItem {
            name: name.trim().to_string(),
            description: text(&self.description, 500)?,
            price,
            category: text(&self.category, 100)?,
            allergens: text(&self.allergens, 500)?,
            available: self.available,
            translations: self.translations.as_ref().map(clean_translations).transpose()?,
            barcode: clean_barcode(&self.barcode)?,
        })
    }
}

/// Refuses a barcode another dish of the menu already has, so a scan always finds one dish.
async fn check_barcode(c: &mut Conn, owner: i64, barcode: &Option<Option<String>>, id: i64) -> Result<(), ApiError> {
    let Some(Some(code)) = barcode else { return Ok(()) };
    let other: Option<String> = sqlx::query_scalar("SELECT name FROM menu WHERE owner_id=$1 AND barcode=$2 AND id<>$3")
        .bind(owner)
        .bind(code.as_str())
        .bind(id)
        .fetch_optional(&mut *c)
        .await?;
    match other {
        Some(name) => Err(bad(format!("{name} already has this barcode."))),
        None => Ok(()),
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
    let mut sql = Sql::new("INSERT INTO menu (owner_id,name,description,price,category,allergens,available,translations,barcode,position");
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
        .push(",")
        .arg(item.translations)
        .push(",")
        .arg(item.barcode.clone().flatten())
        .push(",(SELECT COALESCE(MAX(position),0)+1 FROM menu WHERE owner_id=")
        .arg(owner)
        .push(")");
    if let Some(photo) = photo {
        sql.push(",").arg(photo.bytes).push(",").arg(photo.content_type).push(",").arg(photo.hash);
    }
    sql.push(") RETURNING id");
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    check_barcode(&mut c, owner, &item.barcode, 0).await?;
    let row = sql.query().fetch_one(&mut *c).await?;
    Ok(Json(json!({"id": row.int("id")?})))
}

#[derive(Deserialize)]
struct Many {
    items: Option<Vec<Item>>,
}

/// Adds a whole list of dishes at once, such as a menu typed or pasted in the quick start, in the
/// order given and after the dishes already there. Nothing is added if one of them is not valid.
async fn add_many(State(st): State<St>, user: AuthUser, Body(body): Body<Many>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let dishes = body.items.unwrap_or_default();
    if dishes.is_empty() || dishes.len() > 500 {
        return Err(bad("Add between 1 and 500 dishes at a time."));
    }
    let dishes = dishes.into_iter().map(Item::validate).collect::<Result<Vec<_>, _>>()?;
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let last: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(position),0) FROM menu WHERE owner_id=$1").bind(owner).fetch_one(&mut *tx).await?;
    for (n, item) in dishes.into_iter().enumerate() {
        let mut sql = Sql::new("INSERT INTO menu (owner_id,name,description,price,category,allergens,available,position) VALUES (");
        sql.arg(owner).push(",").arg(item.name).push(",").arg(item.description).push(",").arg(item.price);
        sql.push(",").arg(item.category).push(",").arg(item.allergens).push(",").arg(item.available.unwrap_or(true));
        sql.push(",").arg(last + 1 + n as i64).push(")");
        sql.query().execute(&mut *tx).await?;
    }
    tx.commit().await?;
    let mut c = st.db.acquire().await?;
    let slug = slug(&mut c, owner).await?;
    Ok(Json(json!(items(&mut c, owner, &slug).await?)))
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
    if let Some(translations) = item.translations {
        sql.push(", translations=").arg(translations);
    }
    if let Some(barcode) = &item.barcode {
        sql.push(", barcode=").arg(barcode.clone());
    }
    sql.push(" WHERE id=").arg(id).push(" AND owner_id=").arg(owner);
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    check_barcode(&mut c, owner, &item.barcode, id).await?;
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

#[derive(Deserialize)]
struct MenuOrder {
    ids: Option<Vec<i64>>,
}

/// Puts the whole menu in a new order, as dragged on a screen: every dish of the menu, once.
async fn set_order(State(st): State<St>, user: AuthUser, Body(body): Body<MenuOrder>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let wanted = body.ids.ok_or_else(invalid)?;
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let mut current: Vec<i64> = sqlx::query_scalar("SELECT id FROM menu WHERE owner_id=$1").bind(owner).fetch_all(&mut *tx).await?;
    let mut sorted = wanted.clone();
    sorted.sort_unstable();
    current.sort_unstable();
    if sorted != current {
        return Err(bad("The menu has changed. Refresh the page and try again."));
    }
    for (position, item) in wanted.iter().enumerate() {
        sqlx::query("UPDATE menu SET position=$1 WHERE id=$2 AND owner_id=$3").bind(position as i64 + 1).bind(*item).bind(owner).execute(&mut *tx).await?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_keep_known_languages_and_filled_fields() {
        let clean = clean_translations(&json!({"de": {"name": " Suppe ", "description": ""}, "fr": {"name": ""}})).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&clean).unwrap(), json!({"de": {"name": "Suppe"}}));
        assert!(clean_translations(&json!({"xx": {"name": "?"}})).is_err());
        assert!(clean_translations(&json!({"de": {"name": 3}})).is_err());
        assert!(clean_translations(&json!(["de"])).is_err());
    }

    #[test]
    fn barcodes_are_checked() {
        assert_eq!(clean_barcode(&None).unwrap(), None);
        assert_eq!(clean_barcode(&Some(" ".into())).unwrap(), Some(None));
        assert_eq!(clean_barcode(&Some(" 4006381333931 ".into())).unwrap(), Some(Some("4006381333931".into())));
        assert!(clean_barcode(&Some("40063 81333931".into())).is_err());
        assert!(clean_barcode(&Some("x".repeat(65))).is_err());
    }

    #[test]
    fn languages_have_names_and_unique_codes() {
        for (code, name) in LANGUAGES {
            assert!(!name.is_empty());
            assert_eq!(LANGUAGES.iter().filter(|(c, _)| c == code).count(), 1, "{code}");
        }
        let view = languages_json(Some(r#"{"base":"en","extra":["de","zh-Hans"]}"#.into()));
        assert_eq!(view["names"]["zh-Hans"], "简体中文");
        assert_eq!(languages_json(None)["base"], "en");
    }
}
