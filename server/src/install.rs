//! Settings of this installation rather than of one restaurant: the email account TableMan sends
//! from, and a folder that receives a copy of each daily backup (such as a Google Drive, OneDrive
//! or Dropbox folder, which their free desktop apps keep in the cloud).
//!
//! They are kept in `settings.json` in the data folder, readable only by the user running
//! TableMan, as the online link keeps `tunnel.json`. Only the owner of the first restaurant, the
//! person who set TableMan up, can change them, also when more restaurants are added later.
//! MAIL_HOST and the other MAIL_ settings, when given, take the place of the saved email account.

use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    auth::{AuthUser, Role},
    db::Conn,
    error::*,
    util::*,
    St,
};

/// An SMTP account.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Mail {
    pub host: String,
    pub port: u16,
    /// "starttls" (usually port 587), "tls" (port 465) or "none" (a server on the local network).
    pub security: String,
    pub username: String,
    pub password: String,
    pub from_name: String,
    pub from_address: String,
}

impl Mail {
    /// The sender, such as `Garden Table <bookings@example.com>`.
    pub fn from(&self) -> String {
        let address = if self.from_address.is_empty() { &self.username } else { &self.from_address };
        match address.parse() {
            Ok(address) => lettre::message::Mailbox::new((!self.from_name.is_empty()).then(|| self.from_name.clone()), address).to_string(),
            Err(_) => address.clone(),
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub mail: Option<Mail>,
    /// Daily backups are also copied here.
    #[serde(default)]
    pub backup_folder: Option<String>,
    /// The restaurant whose owner set TableMan up, and so manages these settings.
    #[serde(default)]
    pub installer: Option<i64>,
}

pub struct Store {
    path: PathBuf,
    settings: Mutex<Settings>,
}

impl Store {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("settings.json");
        let settings = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                tracing::warn!("Could not read {}: {error}", path.display());
                Settings::default()
            }),
            Err(_) => Settings::default(),
        };
        Self { path, settings: Mutex::new(settings) }
    }

    pub fn get(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Changes the settings and saves them.
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings, ApiError> {
        let mut settings = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = settings.clone();
        change(&mut next);
        let text = serde_json::to_vec_pretty(&next).map_err(internal)?;
        let temporary = self.path.with_extension("json.tmp");
        let written = std::fs::File::create(&temporary).and_then(|mut file| {
            // The email password is in it, so only this user may read it.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            }
            file.write_all(&text)
        });
        written.and_then(|_| std::fs::rename(&temporary, &self.path)).map_err(|e| internal(format!("Could not save {}: {e}", self.path.display())))?;
        *settings = next.clone();
        Ok(next)
    }
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/installation/email", get(email).put(save_email).delete(remove_email))
        .route("/installation/email/test", post(test_email))
        .route("/installation/backup-folder", get(backup_folder).put(save_backup_folder))
}

/// Whether this person may change the installation's settings: the owner of the first restaurant,
/// recorded when it was created. Another restaurant never takes over, even if that one is removed.
/// Takes the caller's connection: SQLite has only one.
pub async fn is_installer(st: &St, c: &mut Conn, user: AuthUser) -> Result<bool, ApiError> {
    if user.require(Role::Owner).is_err() {
        return Ok(false);
    }
    if let Some(installer) = st.install.get().installer {
        return Ok(installer == user.restaurant_id);
    }
    // Not recorded (settings.json was removed): the first restaurant, the one with the lowest id.
    let first: Option<i64> = sqlx::query_scalar("SELECT MIN(id) FROM owners").fetch_one(&mut *c).await?;
    // Remembered for next time; if settings.json cannot be written (already logged), asked again.
    if let Some(first) = first {
        let _ = st.install.change(|settings| settings.installer = Some(first));
    }
    Ok(first == Some(user.restaurant_id))
}

async fn installer(st: &St, user: AuthUser) -> Result<(), ApiError> {
    let mut c = st.db.acquire().await?;
    if is_installer(st, &mut c, user).await? {
        Ok(())
    } else {
        Err(forbidden())
    }
}

fn email_view(st: &St) -> serde_json::Value {
    let saved = st.install.get().mail.unwrap_or_default();
    json!({
        "from_environment": st.mailer.from_environment(),
        "enabled": st.mailer.enabled(),
        "host": saved.host, "port": if saved.port == 0 { None } else { Some(saved.port) }, "security": saved.security,
        "username": saved.username, "password_set": !saved.password.is_empty(),
        "from_name": saved.from_name, "from_address": saved.from_address,
    })
}

async fn email(State(st): State<St>, user: AuthUser) -> ApiResult {
    installer(&st, user).await?;
    Ok(Json(email_view(&st)))
}

#[derive(Deserialize)]
struct MailBody {
    host: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    port: Option<i64>,
    security: Option<String>,
    username: Option<String>,
    /// Empty keeps the saved password.
    password: Option<String>,
    from_name: Option<String>,
    from_address: Option<String>,
}

async fn save_email(State(st): State<St>, user: AuthUser, Body(body): Body<MailBody>) -> ApiResult {
    installer(&st, user).await?;
    if st.mailer.from_environment() {
        return Err(bad("Email is set with MAIL_HOST when TableMan starts, so it cannot be changed here."));
    }
    let host = required(&body.host, 255)?.trim().to_ascii_lowercase();
    if !host.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)) {
        return Err(bad("Enter the mail server's name, such as smtp.gmail.com."));
    }
    let port = body.port.filter(|p| (1..=65535).contains(p)).ok_or_else(|| bad("Enter the mail server's port, such as 587."))? as u16;
    let security = body.security.as_deref().unwrap_or("starttls");
    if !["starttls", "tls", "none"].contains(&security) {
        return Err(invalid());
    }
    let username = optional(&body.username, 255)?.unwrap_or_default().trim().to_string();
    let password = optional(&body.password, 500)?.unwrap_or_default();
    let from_name = optional(&body.from_name, 100)?.unwrap_or_default().trim().replace(['\r', '\n'], " ");
    let from_address = optional(&body.from_address, 255)?.unwrap_or_default().trim().to_string();
    let sender = if from_address.is_empty() { &username } else { &from_address };
    if !looks_like_email(sender) {
        return Err(bad("Enter the email address that guests see the emails come from."));
    }
    let saved = st.install.change(|settings| {
        let kept = settings.mail.as_ref().map(|m| m.password.clone()).unwrap_or_default();
        settings.mail = Some(Mail {
            host,
            port,
            security: security.to_string(),
            username,
            password: if password.is_empty() { kept } else { password },
            from_name,
            from_address,
        });
    })?;
    st.mailer.use_settings(saved.mail.as_ref());
    Ok(Json(email_view(&st)))
}

async fn remove_email(State(st): State<St>, user: AuthUser) -> ApiResult {
    installer(&st, user).await?;
    let saved = st.install.change(|settings| settings.mail = None)?;
    st.mailer.use_settings(saved.mail.as_ref());
    Ok(Json(email_view(&st)))
}

#[derive(Deserialize)]
struct TestBody {
    to: Option<String>,
}

/// Sends a test email now, and says what went wrong if it could not.
async fn test_email(State(st): State<St>, user: AuthUser, Body(body): Body<TestBody>) -> ApiResult {
    installer(&st, user).await?;
    let to = required(&body.to, 255)?;
    if !looks_like_email(to.trim()) {
        return Err(bad("Enter the email address to send the test to."));
    }
    st.mailer
        .send_now(to.trim(), "TableMan test email", "This is a test email from TableMan. Email works: guests receive booking emails and you can reset passwords.".into())
        .await
        .map_err(|error| bad(format!("The test email was not sent: {error}")))?;
    ok()
}

fn folder_view(st: &St) -> serde_json::Value {
    json!({
        "folder": st.install.get().backup_folder,
        "sqlite": st.cfg.database_url.starts_with("sqlite:"),
        "note": crate::autobackup::note(st),
    })
}

async fn backup_folder(State(st): State<St>, user: AuthUser) -> ApiResult {
    installer(&st, user).await?;
    Ok(Json(folder_view(&st)))
}

#[derive(Deserialize)]
struct FolderBody {
    folder: Option<String>,
}

/// Sets the folder that receives a copy of each daily backup, and copies the latest one there now.
/// An empty folder stops the copies.
async fn save_backup_folder(State(st): State<St>, user: AuthUser, Body(body): Body<FolderBody>) -> ApiResult {
    installer(&st, user).await?;
    let folder = trim_to_none(&body.folder);
    if let Some(folder) = &folder {
        if !st.cfg.database_url.starts_with("sqlite:") {
            return Err(bad("TableMan uses PostgreSQL here: back it up with pg_dump."));
        }
        if folder.len() > 1000 || !Path::new(folder).is_absolute() {
            return Err(bad("Enter the folder's full path, such as C:\\Users\\Maria\\Google Drive\\TableMan backups."));
        }
        if !Path::new(folder).is_dir() {
            return Err(bad("This folder does not exist on this computer. Make it first, then enter its path."));
        }
    }
    st.install.change(|settings| settings.backup_folder = folder.clone())?;
    if folder.is_some() {
        crate::autobackup::copy_latest(&st).await.map_err(bad)?;
    }
    Ok(Json(folder_view(&st)))
}
