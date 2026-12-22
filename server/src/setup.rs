//! The setup checklist of a new restaurant. What TableMan can see in the restaurant's data (dishes,
//! orders, opening hours, team) is counted here; steps it cannot see, such as printing the table
//! codes, are marked done by hand and kept with the restaurant, so every device shows the same list.

use axum::{extract::State, routing::get, Json, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

/// Steps that can be marked by hand; "hidden" hides the list.
const STEPS: [&str; 8] = ["details", "test_order", "qr", "design", "devices", "team", "backup", "hidden"];

pub fn routes() -> Router<St> {
    Router::new().route("/setup", get(progress).put(mark_step))
}

async fn marked(c: &mut Conn, owner: i64) -> Result<Map<String, Value>, ApiError> {
    let text: Option<String> = sqlx::query_scalar("SELECT setup_done FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    Ok(text.and_then(|text| serde_json::from_str::<Value>(&text).ok()).and_then(|value| value.as_object().cloned()).unwrap_or_default())
}

/// Marks a step done (with the time) or not done.
pub(crate) async fn mark(c: &mut Conn, owner: i64, step: &str, done: bool) -> Result<(), ApiError> {
    let mut steps = marked(c, owner).await?;
    if done {
        steps.insert(step.into(), json!(now_ms()));
    } else {
        steps.remove(step);
    }
    sqlx::query("UPDATE owners SET setup_done=$1 WHERE id=$2").bind(Value::Object(steps).to_string()).bind(owner).execute(&mut *c).await?;
    Ok(())
}

async fn count(c: &mut Conn, sql: &str, owner: i64) -> Result<i64, ApiError> {
    Ok(sqlx::query_scalar(sql).bind(owner).fetch_one(&mut *c).await?)
}

async fn progress(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.restaurant_id;
    let mut c = st.db.acquire().await?;
    let marked = marked(&mut *c, owner).await?;
    Ok(Json(json!({
        "marked": marked,
        "dishes": count(&mut *c, "SELECT COUNT(*) FROM menu WHERE owner_id=$1", owner).await?,
        "orders": count(&mut *c, "SELECT COUNT(*) FROM orders WHERE owner_id=$1 AND status<>'awaiting_payment'", owner).await?,
        "hours": count(&mut *c, "SELECT COUNT(*) FROM opening_hours WHERE owner_id=$1", owner).await?,
        "team": count(&mut *c, "SELECT COUNT(*) FROM staff WHERE owner_id=$1", owner).await?,
    })))
}

#[derive(Deserialize)]
struct Mark {
    step: Option<String>,
    #[serde(default, deserialize_with = "de::flag")]
    done: Option<bool>,
}

async fn mark_step(State(st): State<St>, user: AuthUser, Body(body): Body<Mark>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let step = required(&body.step, 20)?;
    if !STEPS.contains(&step.as_str()) {
        return Err(invalid());
    }
    {
        // Two devices marking steps at once must not overwrite each other. The pool may hold one
        // connection only: give it back before reading the list again.
        let _guard = st.lock.lock().await;
        let mut c = st.db.acquire().await?;
        mark(&mut *c, owner, &step, body.done.unwrap_or(true)).await?;
    }
    progress(State(st), user).await
}
