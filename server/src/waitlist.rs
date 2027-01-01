//! A waitlist for walk-in guests when every table is taken. Guests join from a QR code at the
//! door, or staff add them. Guests watch their place in line on their phone, and when staff call
//! them, that page says their table is ready (and an email does, if they gave an address).

use axum::{
    extract::State,
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;

use crate::{auth::AuthUser, db::*, error::*, util::*, St};

/// Entries older than this are left off the list: the guest has long gone.
const STALE_MS: i64 = 12 * 3600 * 1000;
/// At most this many parties wait at once.
const MAX_WAITING: i64 = 200;
/// waiting → called (their table is ready) → seated, or left at any time.
const STATUSES: [&str; 4] = ["waiting", "called", "seated", "left"];
const COLUMNS: &str = "id,guest_name,party_size,contact,status,table_number,created_at,called_at";

pub fn routes() -> Router<St> {
    Router::new().route("/waitlist", get(list).post(add)).route("/waitlist/{id}", put(update))
}

#[derive(Deserialize)]
pub struct Join {
    guest_name: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    party_size: Option<i64>,
    /// A phone number or email address, optional.
    contact: Option<String>,
}

async fn insert(st: &St, owner: i64, join: &Join) -> Result<(i64, String), ApiError> {
    let name = required(&join.guest_name, 120)?;
    let party = join.party_size.unwrap_or(0);
    if !(1..=100).contains(&party) {
        return Err(bad("Enter how many you are, from 1 to 100."));
    }
    let contact = trim_to_none(&optional(&join.contact, 200)?);
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM waitlist WHERE owner_id=$1 AND status IN ('waiting','called') AND created_at > $2")
        .bind(owner)
        .bind(now_ms() - STALE_MS)
        .fetch_one(&mut *c)
        .await?;
    if waiting >= MAX_WAITING {
        return Err(bad("The waitlist is full. Please ask a member of staff."));
    }
    let token = random_token(18);
    let now = now_ms();
    let mut sql = Sql::new("INSERT INTO waitlist (owner_id,guest_name,party_size,contact,public_token,created_at,updated_at) VALUES (");
    sql.arg(owner).push(",").arg(name.trim()).push(",").arg(party).push(",").arg(contact).push(",").arg(token.as_str());
    sql.push(",").arg(now).push(",").arg(now).push(") RETURNING id");
    let id = sql.query().fetch_one(&mut *c).await?.int("id")?;
    Ok((id, token))
}

/// Today's waitlist for staff: parties waiting or called, in the order they came, then the last
/// ones seated or gone.
async fn list(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let rows = sqlx::query(&format!("SELECT {COLUMNS} FROM waitlist WHERE owner_id=$1 AND created_at > $2 ORDER BY id"))
        .bind(user.restaurant_id)
        .bind(now_ms() - STALE_MS)
        .fetch_all(&mut *c)
        .await?;
    let mut active = Vec::new();
    let mut done = Vec::new();
    for row in &rows {
        let entry = row.json()?;
        if ["waiting", "called"].contains(&entry["status"].as_str().unwrap_or("")) {
            active.push(entry);
        } else {
            done.push(entry);
        }
    }
    done.reverse();
    done.truncate(20);
    Ok(Json(json!({"active": active, "done": done})))
}

/// Staff add a party who asked at the door.
async fn add(State(st): State<St>, user: AuthUser, Body(body): Body<Join>) -> ApiResult {
    let (id, _) = insert(&st, user.restaurant_id, &body).await?;
    Ok(Json(json!({"id": id})))
}

#[derive(Deserialize)]
struct Update {
    status: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    table_number: Option<i64>,
}

/// Calls a party (their table is ready), seats them, or takes them off the list.
async fn update(State(st): State<St>, user: AuthUser, P(id): P<i64>, Body(body): Body<Update>) -> ApiResult {
    let status = required(&body.status, 20)?;
    if !STATUSES.contains(&status.as_str()) {
        return Err(bad("Invalid status"));
    }
    let owner = user.restaurant_id;
    // One change at a time, so two staff calling the same party send the guest one email.
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT w.guest_name,w.contact,w.public_token,w.status,o.name,o.slug,o.tables_count FROM waitlist w JOIN owners o ON o.id=w.owner_id \
         WHERE w.id=$1 AND w.owner_id=$2",
    )
    .bind(id)
    .bind(owner)
    .fetch_optional(&mut *c)
    .await?
    .ok_or_else(|| not_found("Not on the waitlist"))?;
    if body.table_number.is_some_and(|table| table < 1 || table > row.int("tables_count").unwrap_or(0)) {
        return Err(not_found("Table not found"));
    }
    let now = now_ms();
    let mut sql = Sql::new("UPDATE waitlist SET status=");
    sql.arg(status.as_str()).push(", updated_at=").arg(now);
    if let Some(table) = body.table_number {
        sql.push(", table_number=").arg(table);
    }
    if status == "called" {
        sql.push(", called_at=").arg(now);
    }
    sql.push(" WHERE id=").arg(id).push(" AND owner_id=").arg(owner);
    sql.query().execute(&mut *c).await?;
    if status == "called" && row.text("status")? != "called" {
        if let Some(contact) = row.text_opt("contact")?.filter(|contact| looks_like_email(contact)) {
            let name = row.text("name")?;
            let link = format!("{}/r/{}?wait={}#wait", link_base(&st.cfg), row.text("slug")?, row.text("public_token")?);
            st.mailer.send(
                &contact,
                &format!("Your table at {name} is ready"),
                format!("Hello {},\n\nYour table at {name} is ready. Please come to the entrance.\n\nYour place in line: {link}", row.text("guest_name")?),
            );
        }
    }
    ok()
}

// ---------------------------------------------------------------------------------------------
// Guests

async fn restaurant(c: &mut Conn, slug: &str) -> Result<(i64, bool), ApiError> {
    let row = sqlx::query("SELECT id,waitlist_enabled FROM owners WHERE slug=$1")
        .bind(slug)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Restaurant not found"))?;
    Ok((row.int("id")?, row.flag("waitlist_enabled")?))
}

/// How many parties are waiting, shown before a guest joins.
pub async fn waiting(st: &St, slug: &str) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let (owner, enabled) = restaurant(&mut c, slug).await?;
    let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM waitlist WHERE owner_id=$1 AND status='waiting' AND created_at > $2")
        .bind(owner)
        .bind(now_ms() - STALE_MS)
        .fetch_one(&mut *c)
        .await?;
    Ok(Json(json!({"enabled": enabled, "waiting": waiting})))
}

pub async fn join(st: &St, slug: &str, body: Join) -> ApiResult {
    let owner = {
        let mut c = st.db.acquire().await?;
        let (owner, enabled) = restaurant(&mut c, slug).await?;
        if !enabled {
            return Err(bad("This restaurant has no waitlist right now. Please ask a member of staff."));
        }
        owner
    };
    let (id, token) = insert(st, owner, &body).await?;
    Ok(Json(json!({"id": id, "token": token})))
}

/// A guest's place in line, looked up by their private token.
pub async fn for_guest(st: &St, slug: &str, token: &str) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let row = sqlx::query(
        "SELECT w.id,w.owner_id,w.guest_name,w.party_size,w.status,w.table_number,w.created_at,w.called_at FROM waitlist w \
         JOIN owners o ON o.id=w.owner_id WHERE o.slug=$1 AND w.public_token=$2",
    )
    .bind(slug)
    .bind(token)
    .fetch_optional(&mut *c)
    .await?
    .ok_or_else(|| not_found("You are not on the waitlist."))?;
    let mut view = row.json()?;
    let status = row.text("status")?;
    // Left on the list long after the restaurant closed: the guest has gone.
    if ["waiting", "called"].contains(&status.as_str()) && row.int("created_at")? < now_ms() - STALE_MS {
        view["status"] = json!("left");
    } else if status == "waiting" {
        let ahead: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM waitlist WHERE owner_id=$1 AND status='waiting' AND id < $2 AND created_at > $3")
            .bind(row.int("owner_id")?)
            .bind(row.int("id")?)
            .bind(now_ms() - STALE_MS)
            .fetch_one(&mut *c)
            .await?;
        view["ahead"] = json!(ahead);
    }
    if let Some(object) = view.as_object_mut() {
        object.remove("id");
        object.remove("owner_id");
    }
    Ok(Json(view))
}

pub async fn leave(st: &St, slug: &str, token: &str) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let (owner, _) = restaurant(&mut c, slug).await?;
    let changed = sqlx::query("UPDATE waitlist SET status='left', updated_at=$1 WHERE owner_id=$2 AND public_token=$3 AND status IN ('waiting','called')")
        .bind(now_ms())
        .bind(owner)
        .bind(token)
        .execute(&mut *c)
        .await?
        .rows_affected();
    if changed == 0 {
        return Err(bad("You are no longer on the waitlist."));
    }
    ok()
}
