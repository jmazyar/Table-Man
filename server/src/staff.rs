//! Staff accounts managed by the owner. Managers can change the menu, design, settings and see
//! reports; staff run the dining room, kitchen, orders and reservations.

use axum::{
    extract::State,
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    auth::{email_available, hash_password, AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

pub fn routes() -> Router<St> {
    Router::new()
        .route("/staff", get(list).post(create))
        .route("/staff/{id}", put(update).delete(remove))
        .route("/staff/{id}/password", put(set_password))
}

fn role(value: &Option<String>) -> Result<String, ApiError> {
    match value.as_deref() {
        Some(role @ ("manager" | "staff")) => Ok(role.to_string()),
        _ => Err(invalid()),
    }
}

async fn list(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query("SELECT id,name,email,role,created_at FROM staff WHERE owner_id=$1 ORDER BY name").bind(owner).fetch_all(&mut *c).await?;
    Ok(Json(json!(rows.iter().map(|row| row.json()).collect::<Result<Vec<_>, _>>()?)))
}

#[derive(Deserialize)]
struct NewStaff {
    name: Option<String>,
    email: Option<String>,
    password: Option<String>,
    role: Option<String>,
}

async fn create(State(st): State<St>, user: AuthUser, Body(body): Body<NewStaff>) -> ApiResult {
    let name = required(&body.name, 120)?;
    let email = required(&body.email, 200)?;
    let password = required(&body.password, 200)?;
    let role = role(&body.role)?;
    let owner = user.require(Role::Owner)?;
    let email = valid_email(&email)?;
    check_password(&password)?;
    let hash = hash_password(password).await?;
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    if !email_available(&mut c, &email).await? {
        return Err(conflict("This email already has a TableMan account"));
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM staff WHERE owner_id=$1").bind(owner).fetch_one(&mut *c).await?;
    if count >= 100 {
        return Err(bad("A restaurant can have up to 100 staff accounts"));
    }
    let result = sqlx::query("INSERT INTO staff (owner_id,email,password,name,role,created_at) VALUES ($1,$2,$3,$4,$5,$6) RETURNING id")
        .bind(owner)
        .bind(email)
        .bind(hash)
        .bind(name.trim().to_string())
        .bind(role)
        .bind(now_ms())
        .fetch_one(&mut *c)
        .await;
    match result {
        Ok(row) => Ok(Json(json!({"id": row.int("id")?}))),
        Err(e) if is_unique_violation(&e) => Err(conflict("This email already has a TableMan account")),
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize)]
struct Change {
    name: Option<String>,
    role: Option<String>,
}

async fn update(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<Change>) -> ApiResult {
    let name = required(&body.name, 120)?;
    let role = role(&body.role)?;
    let owner = user.require(Role::Owner)?;
    let mut c = st.db.acquire().await?;
    let updated = sqlx::query("UPDATE staff SET name=$1, role=$2 WHERE id=$3 AND owner_id=$4")
        .bind(name.trim().to_string())
        .bind(role)
        .bind(id)
        .bind(owner)
        .execute(&mut *c)
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(not_found("Staff member not found"));
    }
    ok()
}

#[derive(Deserialize)]
struct PasswordBody {
    password: Option<String>,
}

/// Sets a new password and signs the staff member out everywhere.
async fn set_password(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<PasswordBody>) -> ApiResult {
    let password = required(&body.password, 200)?;
    let owner = user.require(Role::Owner)?;
    check_password(&password)?;
    let hash = hash_password(password).await?;
    let mut c = st.db.acquire().await?;
    let updated = sqlx::query("UPDATE staff SET password=$1, token_version=token_version+1 WHERE id=$2 AND owner_id=$3")
        .bind(hash)
        .bind(id)
        .bind(owner)
        .execute(&mut *c)
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(not_found("Staff member not found"));
    }
    ok()
}

async fn remove(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let owner = user.require(Role::Owner)?;
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let deleted = sqlx::query("DELETE FROM staff WHERE id=$1 AND owner_id=$2").bind(id).bind(owner).execute(&mut *tx).await?.rows_affected();
    if deleted == 0 {
        return Err(not_found("Staff member not found"));
    }
    sqlx::query("DELETE FROM password_resets WHERE account_type='staff' AND account_id=$1").bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    ok()
}
