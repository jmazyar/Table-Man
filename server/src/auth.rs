//! Sign-in tokens, the signed-in person, registration, sign-in and password recovery.

use axum::{
    extract::{ConnectInfo, FromRequestParts, State},
    http::{
        header::{AUTHORIZATION, USER_AGENT},
        request::Parts,
    },
    routing::{get, post, put},
    Json, Router,
};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::net::SocketAddr;

use crate::{db::*, error::*, util::*, St};

/// Access levels, from most to least privileged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Owner,
    Manager,
    Staff,
}

impl Role {
    fn rank(self) -> u8 {
        match self {
            Role::Owner => 0,
            Role::Manager => 1,
            Role::Staff => 2,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Manager => "manager",
            Role::Staff => "staff",
        }
    }
}

/// The signed-in person. `restaurant_id` is the owner record that identifies the restaurant;
/// `staff_id` is set for staff and manager accounts.
#[derive(Clone, Copy, Debug)]
pub struct AuthUser {
    pub restaurant_id: i64,
    pub staff_id: Option<i64>,
    pub role: Role,
}

impl AuthUser {
    /// The restaurant id, when the person has at least the given role.
    pub fn require(&self, required: Role) -> Result<i64, ApiError> {
        if self.role.rank() <= required.rank() { Ok(self.restaurant_id) } else { Err(forbidden()) }
    }
}

fn sign_in() -> ApiError {
    unauthorized("Please sign in")
}

/// The token is verified and checked against the database on every request, so deleted accounts,
/// removed staff, role changes and changed passwords take effect immediately.
impl FromRequestParts<St> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, st: &St) -> Result<Self, ApiError> {
        let header = parts.headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or_default();
        let token = header.strip_prefix("Bearer ").ok_or_else(sign_in)?;
        let claims = st.jwt.parse(token.trim()).ok_or_else(sign_in)?;
        let mut c = st.db.acquire().await?;
        let user = match claims.staff_id {
            None => {
                let row = sqlx::query("SELECT token_version FROM owners WHERE id=$1")
                    .bind(claims.restaurant_id)
                    .fetch_optional(&mut *c)
                    .await?
                    .ok_or_else(sign_in)?;
                if row.int("token_version")? != claims.version {
                    return Err(sign_in());
                }
                AuthUser { restaurant_id: claims.restaurant_id, staff_id: None, role: Role::Owner }
            }
            Some(staff_id) => {
                let row = sqlx::query("SELECT role, token_version FROM staff WHERE id=$1 AND owner_id=$2")
                    .bind(staff_id)
                    .bind(claims.restaurant_id)
                    .fetch_optional(&mut *c)
                    .await?
                    .ok_or_else(sign_in)?;
                if row.int("token_version")? != claims.version {
                    return Err(sign_in());
                }
                let role = if row.text("role")? == "manager" { Role::Manager } else { Role::Staff };
                AuthUser { restaurant_id: claims.restaurant_id, staff_id: Some(staff_id), role }
            }
        };
        if let Some(ConnectInfo(peer)) = parts.extensions.get::<ConnectInfo<SocketAddr>>() {
            let agent = parts.headers.get(USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default();
            st.devices.record(user.restaurant_id, client_ip(&st.cfg, &parts.headers, peer.ip()), user.staff_id, agent);
        }
        Ok(user)
    }
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: String,
    ver: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sid: Option<i64>,
    iat: i64,
    exp: i64,
}

pub struct Parsed {
    pub restaurant_id: i64,
    pub staff_id: Option<i64>,
    pub version: i64,
}

/// Issues and verifies sign-in tokens. The subject is the restaurant (owner) id and staff tokens
/// add `sid`. `ver` must match the account's token version, so changing a password signs out every
/// existing session.
pub struct Jwt {
    encoding: EncodingKey,
    decoding: DecodingKey,
}

impl Jwt {
    pub fn new(secret: &[u8]) -> Self {
        Self { encoding: EncodingKey::from_secret(secret), decoding: DecodingKey::from_secret(secret) }
    }

    pub fn issue(&self, restaurant_id: i64, staff_id: Option<i64>, version: i64) -> Result<String, ApiError> {
        let now = chrono::Utc::now().timestamp();
        // Kitchen displays, checkout screens and kiosks stay signed in for months without anyone
        // at them. Changing the password (or removing the account) still signs a device out at
        // once, through the token version.
        let claims = Claims { sub: restaurant_id.to_string(), ver: version, sid: staff_id, iat: now, exp: now + 365 * 24 * 3600 };
        encode(&Header::new(Algorithm::HS256), &claims, &self.encoding).map_err(internal)
    }

    /// Parses a token, or returns None when the signature or expiry is not valid.
    pub fn parse(&self, token: &str) -> Option<Parsed> {
        let data = decode::<Claims>(token, &self.decoding, &Validation::new(Algorithm::HS256)).ok()?;
        Some(Parsed { restaurant_id: data.claims.sub.parse().ok()?, staff_id: data.claims.sid, version: data.claims.ver })
    }
}

pub async fn hash_password(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || bcrypt::hash(password, 10)).await.map_err(internal)?.map_err(internal)
}

pub async fn verify_password(password: String, hash: Option<String>) -> bool {
    let Some(hash) = hash else { return false };
    tokio::task::spawn_blocking(move || bcrypt::verify(password, &hash).unwrap_or(false)).await.unwrap_or(false)
}

/// Checks the signed-in person's own password, for actions a guest at a shared screen must not
/// take, such as leaving the checkout screen.
pub async fn confirm_password(st: &St, user: AuthUser, password: &Option<String>) -> Result<(), ApiError> {
    let password = password.clone().unwrap_or_default();
    let stored = stored_password(st, user).await?;
    // Not 401, which would sign the screen out.
    if password.is_empty() || !verify_password(password, stored).await {
        return Err(bad("Wrong password."));
    }
    Ok(())
}

/// The account's table and row: owners for the owner, staff for staff and managers.
fn account(user: AuthUser) -> (&'static str, i64) {
    match user.staff_id {
        None => ("owners", user.restaurant_id),
        Some(staff_id) => ("staff", staff_id),
    }
}

/// The signed-in person's password hash, or None when the account is gone.
async fn stored_password(st: &St, user: AuthUser) -> Result<Option<String>, ApiError> {
    let (table, id) = account(user);
    let mut c = st.db.acquire().await?;
    let sql = format!("SELECT password FROM {table} WHERE id=$1");
    let stored: Option<String> = sqlx::query_scalar(&sql).bind(id).fetch_optional(&mut *c).await?;
    Ok(stored)
}

/// True when no owner or staff account uses this email.
pub async fn email_available(c: &mut Conn, email: &str) -> Result<bool, ApiError> {
    let owners: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM owners WHERE email=$1").bind(email).fetch_one(&mut *c).await?;
    let staff: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM staff WHERE email=$1").bind(email).fetch_one(&mut *c).await?;
    Ok(owners + staff == 0)
}

fn token(st: &St, restaurant_id: i64, staff_id: Option<i64>, version: i64) -> ApiResult {
    Ok(Json(json!({"token": st.jwt.issue(restaurant_id, staff_id, version)?})))
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/health", get(|| async { Json(json!({"status": "ok"})) }))
        .route("/register", post(register))
        .route("/login", post(login))
        .route("/password", put(change_password))
        .route("/password/forgot", post(forgot_password))
        .route("/password/reset", post(reset_password))
}

#[derive(Deserialize)]
struct Account {
    email: Option<String>,
    password: Option<String>,
    name: Option<String>,
}

async fn register(State(st): State<St>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: axum::http::HeaderMap, Body(account): Body<Account>) -> ApiResult {
    let email = required(&account.email, 200)?;
    let password = required(&account.password, 200)?;
    let name = optional(&account.name, 120)?;
    let email = valid_email(&email)?;
    check_password(&password)?;
    let name = trim_to_none(&name).ok_or_else(|| bad("Enter a restaurant name"))?;
    let hash = hash_password(password).await?;
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    // Once TableMan has its restaurant, strangers reaching it through the online link must not be
    // able to add restaurants of their own to it: new ones come only from the restaurant's network.
    let restaurants: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM owners").fetch_one(&mut *c).await?;
    if restaurants > 0 && !st.cfg.open_registration && !on_local_network(client_ip(&st.cfg, &headers, peer.ip())) {
        return Err(ApiError::new(axum::http::StatusCode::FORBIDDEN, "A new restaurant can be created only on the restaurant's own network."));
    }
    if !email_available(&mut c, &email).await? {
        return Err(conflict("Email already registered"));
    }
    let result = sqlx::query("INSERT INTO owners (email,password,name,slug,created_at) VALUES ($1,$2,$3,$4,$5) RETURNING id")
        .bind(email.as_str())
        .bind(hash)
        .bind(name)
        .bind(random_token(12))
        .bind(now_ms())
        .fetch_one(&mut *c)
        .await;
    match result {
        Ok(row) => {
            let id = row.int("id")?;
            // The first restaurant's owner set TableMan up: they manage its email account and
            // backup folder (install.rs), even if restaurants are added or removed later. The
            // restaurant exists now: a settings file that cannot be written (already logged) must
            // not fail the sign-up, and is_installer finds the first restaurant without it.
            if restaurants == 0 {
                let _ = st.install.change(|settings| settings.installer = Some(id));
            }
            token(&st, id, None, 0)
        }
        Err(e) if is_unique_violation(&e) => Err(conflict("Email already registered")),
        Err(e) => Err(e.into()),
    }
}

async fn login(State(st): State<St>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: axum::http::HeaderMap, Body(account): Body<Account>) -> ApiResult {
    let email = required(&account.email, 200)?.trim().to_lowercase();
    let password = required(&account.password, 200)?;
    // Guessing is limited per device and address; the looser limit per address alone stops
    // guessing from many devices, without letting one stranger lock the owner out.
    let ip = client_ip(&st.cfg, &headers, peer.ip());
    st.limiter.check(&format!("login:{ip}:{email}"), 10)?;
    st.limiter.check(&format!("login-email:{email}"), 30)?;
    let wrong = || unauthorized("Incorrect email or password");
    if password.len() > 72 {
        return Err(wrong());
    }
    let (owner, staff) = {
        let mut c = st.db.acquire().await?;
        let owner = sqlx::query("SELECT id,password,token_version FROM owners WHERE email=$1").bind(email.as_str()).fetch_optional(&mut *c).await?;
        let staff = sqlx::query("SELECT id,owner_id,password,token_version FROM staff WHERE email=$1").bind(email.as_str()).fetch_optional(&mut *c).await?;
        (owner, staff)
    };
    if let Some(row) = owner {
        if verify_password(password.clone(), Some(row.text("password")?)).await {
            return token(&st, row.int("id")?, None, row.int("token_version")?);
        }
    }
    if let Some(row) = staff {
        if verify_password(password, Some(row.text("password")?)).await {
            return token(&st, row.int("owner_id")?, Some(row.int("id")?), row.int("token_version")?);
        }
    }
    Err(wrong())
}

#[derive(Deserialize)]
struct Change {
    current_password: Option<String>,
    new_password: Option<String>,
}

/// Changes the signed-in person's password, signs out other sessions and returns a fresh token.
async fn change_password(State(st): State<St>, user: AuthUser, Body(change): Body<Change>) -> ApiResult {
    let current = required(&change.current_password, 200)?;
    let next = required(&change.new_password, 200)?;
    check_password(&next)?;
    let (table, id) = account(user);
    let _guard = st.lock.lock().await;
    let stored = stored_password(&st, user).await?;
    if stored.is_none() {
        return Err(not_found("Not found"));
    }
    if !verify_password(current, stored).await {
        return Err(unauthorized("Current password is incorrect"));
    }
    let hash = hash_password(next).await?;
    let mut c = st.db.acquire().await?;
    let version: i64 = sqlx::query_scalar(&format!("UPDATE {table} SET password=$1, token_version=token_version+1 WHERE id=$2 RETURNING token_version"))
        .bind(hash)
        .bind(id)
        .fetch_one(&mut *c)
        .await?;
    token(&st, user.restaurant_id, user.staff_id, version)
}

#[derive(Deserialize)]
struct EmailBody {
    email: Option<String>,
}

/// Emails a reset link when the address belongs to an account. Always succeeds, so nobody can
/// find out which addresses have accounts.
async fn forgot_password(State(st): State<St>, Body(body): Body<EmailBody>) -> ApiResult {
    let email = required(&body.email, 200)?.trim().to_lowercase();
    st.limiter.check(&format!("reset-email:{email}"), 3)?;
    let mut c = st.db.acquire().await?;
    let owner: Option<i64> = sqlx::query_scalar("SELECT id FROM owners WHERE email=$1").bind(email.as_str()).fetch_optional(&mut *c).await?;
    let staff: Option<i64> = sqlx::query_scalar("SELECT id FROM staff WHERE email=$1").bind(email.as_str()).fetch_optional(&mut *c).await?;
    let (account_type, account_id) = match (owner, staff) {
        (Some(id), _) => ("owner", id),
        (None, Some(id)) => ("staff", id),
        (None, None) => return ok(),
    };
    let now = now_ms();
    sqlx::query("DELETE FROM password_resets WHERE expires_at < $1 OR used <> 0").bind(now).execute(&mut *c).await?;
    let reset = random_token(32);
    sqlx::query("INSERT INTO password_resets (token_hash,account_type,account_id,expires_at) VALUES ($1,$2,$3,$4)")
        .bind(sha256_hex(reset.as_bytes()))
        .bind(account_type)
        .bind(account_id)
        .bind(now + 3_600_000)
        .execute(&mut *c)
        .await?;
    st.mailer.send(
        &email,
        "Reset your TableMan password",
        format!(
            "Someone asked to reset the password for your TableMan account.\n\n\
             Open this link within one hour to choose a new password:\n{}/?reset={reset}\n\n\
             If you did not ask for this, you can ignore this email.",
            link_base(&st.cfg)
        ),
    );
    ok()
}

#[derive(Deserialize)]
struct Reset {
    token: Option<String>,
    password: Option<String>,
}

async fn reset_password(State(st): State<St>, Body(body): Body<Reset>) -> ApiResult {
    let reset = required(&body.token, 200)?;
    let password = required(&body.password, 200)?;
    check_password(&password)?;
    let expired = || bad("This reset link is invalid or has expired");
    let token_hash = sha256_hex(reset.trim().as_bytes());
    let hash = hash_password(password).await?;
    let _guard = st.lock.lock().await;
    let mut tx = st.db.begin().await?;
    let row = sqlx::query("SELECT account_type, account_id FROM password_resets WHERE token_hash=$1 AND used=0 AND expires_at > $2")
        .bind(token_hash.as_str())
        .bind(now_ms())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(expired)?;
    let table = if row.text("account_type")? == "owner" { "owners" } else { "staff" };
    let updated = sqlx::query(&format!("UPDATE {table} SET password=$1, token_version=token_version+1 WHERE id=$2"))
        .bind(hash)
        .bind(row.int("account_id")?)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(expired());
    }
    sqlx::query("UPDATE password_resets SET used=1 WHERE token_hash=$1").bind(token_hash.as_str()).execute(&mut *tx).await?;
    tx.commit().await?;
    ok()
}
