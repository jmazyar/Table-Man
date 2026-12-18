//! Guest requests from a table (assistance, water, the bill) as seen by staff.

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    routing::{get, put},
    Json, Router,
};
use serde_json::json;

use crate::{auth::AuthUser, db::*, error::*, orders::StatusBody, util::*, St};

pub const TYPES: [&str; 3] = ["assistance", "water", "bill"];

pub fn routes() -> Router<St> {
    Router::new().route("/requests", get(list)).route("/requests/{id}", put(set_status))
}

async fn list(State(st): State<St>, user: AuthUser, Query(query): Query<HashMap<String, String>>) -> ApiResult {
    let active = query_flag(query.get("active"))?;
    let sql = if active {
        "SELECT id,owner_id,table_number,request_type,status,created_at,completed_at FROM service_requests WHERE owner_id=$1 AND status='new' ORDER BY id"
    } else {
        "SELECT id,owner_id,table_number,request_type,status,created_at,completed_at FROM service_requests WHERE owner_id=$1 ORDER BY id DESC LIMIT 200"
    };
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query(sql).bind(user.restaurant_id).fetch_all(&mut *c).await?;
    Ok(Json(json!(rows.iter().map(|row| row.json()).collect::<Result<Vec<_>, _>>()?)))
}

async fn set_status(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<StatusBody>) -> ApiResult {
    let status = body.value()?;
    if status != "new" && status != "completed" {
        return Err(bad("Invalid status"));
    }
    let completed_at = (status == "completed").then(now_ms);
    let mut sql = Sql::new("UPDATE service_requests SET status=");
    sql.arg(status).push(", completed_at=").arg(completed_at).push(" WHERE id=").arg(id).push(" AND owner_id=").arg(user.restaurant_id);
    let mut c = st.db.acquire().await?;
    if sql.query().execute(&mut *c).await?.rows_affected() == 0 {
        return Err(not_found("Request not found"));
    }
    ok()
}
