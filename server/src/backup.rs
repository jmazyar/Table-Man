//! Backup and restore of one restaurant as a single JSON file: settings, photos, menu, team,
//! orders, bookings, opening hours, the waitlist and closed days. The same file works with SQLite
//! and PostgreSQL, so it also moves a restaurant to another computer or database.

use axum::{
    extract::{DefaultBodyLimit, State},
    routing::get,
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sqlx::{any::AnyRow, Row};
use std::collections::HashMap;

use crate::{
    auth::{verify_password, AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

/// Raised when the file format changes in a way older versions cannot read.
const FORMAT: i64 = 1;

#[derive(Clone, Copy)]
enum T {
    Int,
    OptInt,
    Text,
    OptText,
    Blob,
}
use T::*;

/// Restaurant settings that a restore brings back. The owner's email, password and sign-in
/// sessions stay as they are, so the person restoring stays signed in.
const RESTAURANT: &[(&str, T)] = &[
    ("name", Text), ("slug", Text), ("tables_count", Int), ("currency", Text), ("delivery_enabled", Int),
    ("google_review_url", OptText), ("country_code", OptText), ("accept_cash", Int), ("accept_card", Int),
    ("hero_color", Text), ("hero_message", Text), ("hero_style", Text), ("hero_image", Blob), ("hero_image_type", OptText),
    ("hero_image_hash", OptText), ("timezone", Text), ("reservation_duration_minutes", Int), ("reservation_capacity", OptInt),
    ("reservation_auto_confirm", Int), ("ordering_enabled", Int), ("reservations_enabled", Int),
    ("address", OptText), ("phone", OptText), ("cuisine", OptText), ("google_verification", OptText), ("checkout_hidden", OptText), ("receipt_printer", OptText),
    ("waitlist_enabled", Int), ("menu_languages", OptText), ("bank_details", OptText), ("tax_rate", Int), ("tax_label", OptText),
    ("tips_enabled", Int), ("kitchen_printer", OptText), ("calendar_token", OptText), ("guest_layout", Text), ("tax_added", Int),
    ("brand_color", OptText), ("brand_mode", OptText), ("logo", Blob), ("logo_type", OptText), ("logo_hash", OptText),
    ("shop_kind", OptText), ("kiosk_settings", OptText),
];

/// The restaurant's own tables, in the order they are restored. Row ids are not kept, except the
/// menu's, which orders refer to and which are renumbered on restore.
const TABLES: &[(&str, &[(&str, T)])] = &[
    ("staff", &[("email", Text), ("password", Text), ("name", Text), ("role", Text), ("token_version", Int), ("created_at", Int)]),
    ("menu", &[
        ("id", Int), ("name", Text), ("description", Text), ("price", Int), ("category", Text), ("allergens", Text), ("available", Int),
        ("position", Int), ("photo", Blob), ("photo_type", OptText), ("photo_hash", OptText), ("translations", OptText), ("barcode", OptText),
    ]),
    ("orders", &[
        ("table_number", OptInt), ("items", Text), ("total", Int), ("currency", Text), ("status", Text), ("fulfillment", Text),
        ("payment_method", OptText), ("payment_status", Text), ("paid_at", OptInt), ("delivery_name", OptText),
        ("delivery_phone", OptText), ("delivery_address", OptText), ("note", OptText), ("public_token", Text), ("source", Text),
        ("created_at", Int), ("updated_at", Int), ("paid_part", Int), ("tax_rate", Int), ("external_service", OptText), ("external_id", OptText),
        ("courier", OptText), ("courier_id", OptText), ("courier_status", OptText), ("courier_url", OptText), ("daily_number", OptInt),
    ]),
    ("service_requests", &[("table_number", Int), ("request_type", Text), ("status", Text), ("created_at", Int), ("completed_at", OptInt)]),
    ("restaurant_tables", &[("table_number", Int), ("status", Text)]),
    ("restaurant_provider_preferences", &[("country_code", Text), ("provider_id", Text)]),
    ("reservations", &[
        ("guest_name", Text), ("contact", Text), ("party_size", Int), ("starts_at", Int), ("status", Text), ("note", OptText),
        ("table_number", OptInt), ("public_token", Text), ("created_at", Int), ("external_service", OptText), ("external_id", OptText),
    ]),
    ("opening_hours", &[("weekday", Int), ("opens", Text), ("closes", Text)]),
    ("waitlist", &[
        ("guest_name", Text), ("party_size", Int), ("contact", OptText), ("status", Text), ("table_number", OptInt), ("public_token", Text),
        ("created_at", Int), ("called_at", OptInt), ("updated_at", Int),
    ]),
    // Without the services' keys, as payment keys are left out too.
    ("addons", &[("addon_id", Text), ("enabled", Int), ("settings", OptText), ("updated_at", Int)]),
    ("day_closes", &[
        ("day", Text), ("currency", Text), ("counted_cash", Int), ("expected_cash", Int), ("note", OptText), ("closed_by", Text), ("closed_at", Int),
    ]),
];

pub fn routes() -> Router<St> {
    // A backup holds every photo, so it may be larger than other requests.
    Router::new().route("/backup", get(export).post(restore)).layer(DefaultBodyLimit::max(512 * 1024 * 1024))
}

fn columns(list: &[(&str, T)]) -> String {
    list.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(",")
}

fn read(row: &AnyRow, list: &[(&str, T)]) -> Result<Value, ApiError> {
    let mut object = Map::new();
    for (name, kind) in list {
        let value = match kind {
            Int => json!(row.int(name)?),
            OptInt => json!(row.int_opt(name)?),
            Text => json!(row.text(name)?),
            OptText => json!(row.text_opt(name)?),
            Blob => json!(row.try_get::<Option<Vec<u8>>, _>(*name)?.map(|bytes| STANDARD.encode(bytes))),
        };
        object.insert(name.to_string(), value);
    }
    Ok(Value::Object(object))
}

async fn export(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(&format!("SELECT {} FROM owners WHERE id=$1", columns(RESTAURANT))).bind(owner).fetch_one(&mut *c).await?;
    let mut backup = Map::new();
    backup.insert("tableman_backup".into(), json!(FORMAT));
    backup.insert("created_at".into(), json!(iso(now_ms())));
    backup.insert("restaurant".into(), read(&row, RESTAURANT)?);
    for (table, list) in TABLES {
        let rows = sqlx::query(&format!("SELECT {} FROM {table} WHERE owner_id=$1", columns(list))).bind(owner).fetch_all(&mut *c).await?;
        backup.insert(table.to_string(), Value::Array(rows.iter().map(|row| read(row, list)).collect::<Result<_, _>>()?));
    }
    // The checklist step "Save your first backup", and the time shown on the backup page.
    crate::setup::mark(&mut *c, owner, "backup", true).await?;
    Ok(Json(Value::Object(backup)))
}

fn damaged() -> ApiError {
    bad("This is not a TableMan backup file, or the file is damaged.")
}

/// Adds one value from the file to the statement, checking it has the column's type.
fn push_value(sql: &mut Sql, value: &Value, kind: T) -> Result<(), ApiError> {
    match (kind, value) {
        (OptInt | OptText | Blob, Value::Null) => sql.push("NULL"),
        (Int | OptInt, Value::Number(n)) => sql.arg(n.as_i64().ok_or_else(damaged)?),
        (Text | OptText, Value::String(s)) => sql.arg(s),
        (Blob, Value::String(s)) => sql.arg(STANDARD.decode(s).map_err(|_| damaged())?),
        _ => return Err(damaged()),
    };
    Ok(())
}

/// Unique values (staff emails, guest links) that another restaurant on this server already uses.
fn taken_message() -> ApiError {
    conflict("Some team emails or guest links in this backup belong to another restaurant on this server. Restore it on a different TableMan.")
}

fn taken(error: sqlx::Error) -> ApiError {
    if is_unique_violation(&error) {
        taken_message()
    } else {
        error.into()
    }
}

#[derive(Deserialize)]
struct Restore {
    password: Option<String>,
    backup: Value,
}

/// Replaces everything of the signed-in restaurant with the backup, in one transaction.
async fn restore(State(st): State<St>, user: AuthUser, Body(body): Body<Restore>) -> ApiResult {
    let password = required(&body.password, 200)?;
    let owner = user.require(Role::Owner)?;
    let backup = body.backup.as_object().ok_or_else(damaged)?;
    match backup.get("tableman_backup").and_then(Value::as_i64) {
        Some(FORMAT) => {}
        Some(_) => return Err(bad("This backup was made by a newer TableMan. Update TableMan, then restore it.")),
        None => return Err(damaged()),
    }
    let restaurant = backup.get("restaurant").and_then(Value::as_object).ok_or_else(damaged)?;

    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let stored: Option<String> = sqlx::query_scalar("SELECT password FROM owners WHERE id=$1").bind(owner).fetch_optional(&mut *tx).await?;
    if !verify_password(password, stored).await {
        return Err(unauthorized("Incorrect password"));
    }

    // Settings. The guest link (slug) comes back too, so printed QR codes keep working, unless
    // another restaurant here already uses it.
    let mut sql = Sql::new("UPDATE owners SET created_at=created_at");
    for (name, kind) in RESTAURANT {
        let Some(value) = restaurant.get(*name) else { continue };
        if *name == "slug" {
            let slug = value.as_str().ok_or_else(damaged)?;
            let used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM owners WHERE slug=$1 AND id<>$2").bind(slug).bind(owner).fetch_one(&mut *tx).await?;
            if used > 0 {
                continue;
            }
        }
        sql.push(&format!(", {name}="));
        push_value(&mut sql, value, *kind)?;
    }
    sql.push(" WHERE id=").arg(owner);
    sql.query().execute(&mut *tx).await?;

    sqlx::query("DELETE FROM password_resets WHERE account_type='staff' AND account_id IN (SELECT id FROM staff WHERE owner_id=$1)")
        .bind(owner)
        .execute(&mut *tx)
        .await?;
    // The services' keys are not in backups: keep the ones on this computer.
    let secrets: Vec<(String, String)> = sqlx::query("SELECT addon_id,secret FROM addons WHERE owner_id=$1 AND secret IS NOT NULL")
        .bind(owner)
        .fetch_all(&mut *tx)
        .await?
        .iter()
        .map(|row| -> Result<(String, String), ApiError> { Ok((row.text("addon_id")?, row.text("secret")?)) })
        .collect::<Result<_, _>>()?;
    for (table, _) in TABLES.iter().rev() {
        sqlx::query(&format!("DELETE FROM {table} WHERE owner_id=$1")).bind(owner).execute(&mut *tx).await?;
    }
    // Payments belong to the orders just removed; they are not in backups.
    sqlx::query("DELETE FROM payments WHERE owner_id=$1").bind(owner).execute(&mut *tx).await?;

    let mut menu_ids: HashMap<i64, i64> = HashMap::new();
    let mut counts = Map::new();
    for (table, list) in TABLES {
        let rows = match backup.get(*table) {
            None => continue,
            Some(rows) => rows.as_array().ok_or_else(damaged)?,
        };
        for row in rows {
            let row = row.as_object().ok_or_else(damaged)?;
            if *table == "staff" {
                let email = row.get("email").and_then(Value::as_str).ok_or_else(damaged)?;
                let owners: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM owners WHERE email=$1").bind(email).fetch_one(&mut *tx).await?;
                if owners > 0 {
                    return Err(taken_message());
                }
            }
            let present: Vec<&(&str, T)> = list.iter().filter(|(name, _)| *name != "id" && row.contains_key(*name)).collect();
            let mut sql = Sql::new(&format!("INSERT INTO {table} (owner_id"));
            for (name, _) in &present {
                sql.push(",").push(name);
            }
            sql.push(") VALUES (").arg(owner);
            for (name, kind) in &present {
                sql.push(",");
                if *table == "orders" && *name == "items" {
                    // Orders list the menu items they contain by id: point them to the new ids.
                    let text = row[*name].as_str().ok_or_else(damaged)?;
                    let mut items: Vec<Value> = serde_json::from_str(text).map_err(|_| damaged())?;
                    for item in &mut items {
                        if let Some(new) = item.get("id").and_then(Value::as_i64).and_then(|old| menu_ids.get(&old)) {
                            item["id"] = json!(new);
                        }
                    }
                    sql.arg(serde_json::to_string(&items).map_err(internal)?);
                } else {
                    push_value(&mut sql, &row[*name], *kind)?;
                }
            }
            sql.push(")");
            if *table == "menu" {
                let old = row.get("id").and_then(Value::as_i64);
                let new: i64 = sql.push(" RETURNING id").query().fetch_one(&mut *tx).await.map_err(taken)?.int("id")?;
                if let Some(old) = old {
                    menu_ids.insert(old, new);
                }
            } else {
                sql.query().execute(&mut *tx).await.map_err(taken)?;
            }
        }
        counts.insert(table.to_string(), json!(rows.len()));
    }
    for (addon, secret) in secrets {
        sqlx::query("UPDATE addons SET secret=$1 WHERE owner_id=$2 AND addon_id=$3").bind(secret).bind(owner).bind(addon).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"restored": counts})))
}
