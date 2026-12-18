//! Settings from environment variables. Everything has a working default, so the program starts
//! without any configuration and keeps its data in a tableman-data folder next to the program.

use std::{
    env, fs,
    net::IpAddr,
    path::{Path, PathBuf},
    str::FromStr,
};

pub struct Config {
    pub host: IpAddr,
    pub port: u16,
    pub data_dir: PathBuf,
    pub database_url: String,
    pub jwt_secret: Vec<u8>,
    pub public_url: String,
    /// Whether PUBLIC_URL was set, rather than defaulting to localhost.
    pub public_url_set: bool,
    pub mail_host: String,
    pub mail_port: u16,
    pub mail_username: String,
    pub mail_password: String,
    pub mail_from: String,
    pub mail_auth: bool,
    pub mail_starttls: bool,
    pub rate_limit: u32,
    /// Trust the X-Real-IP header, when TableMan runs behind a reverse proxy.
    pub trust_proxy: bool,
    /// The name announced on the local network, as <name>.local. None turns it off.
    pub local_name: Option<String>,
}

const DEV_SECRET: &str = "development-only-change-this-secret";

fn var(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn flag(name: &str, default: bool) -> bool {
    var(name).map_or(default, |v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

fn number<T: FromStr>(name: &str, default: T) -> Result<T, String> {
    match var(name) {
        None => Ok(default),
        Some(value) => value.parse().map_err(|_| format!("{name} must be a number")),
    }
}

impl Config {
    /// The address other devices use to open TableMan: PUBLIC_URL when set, otherwise this
    /// computer's address on the local network. None when it only listens on this computer or
    /// no network is connected.
    pub fn network_url(&self) -> Option<String> {
        if self.public_url_set {
            return Some(self.public_url.clone());
        }
        // Inside a Docker container the address found would be the container's own, which other
        // devices cannot use. PUBLIC_URL tells TableMan the host's address instead.
        if Path::new("/.dockerenv").exists() {
            return None;
        }
        let ip = if self.host.is_unspecified() { lan_ip()? } else { self.host };
        if ip.is_loopback() {
            return None;
        }
        Some(match ip {
            IpAddr::V4(ip) => format!("http://{ip}:{}", self.port),
            IpAddr::V6(ip) => format!("http://[{ip}]:{}", self.port),
        })
    }

    pub fn load() -> Result<Self, String> {
        let port = number("PORT", 8080u16)?;
        let host = number("HOST", IpAddr::from([0, 0, 0, 0]))?;
        let data_dir = match var("DATA_DIR") {
            Some(dir) => {
                let dir = PathBuf::from(dir);
                fs::create_dir_all(&dir).map_err(|e| format!("Cannot create the data folder {}: {e}", dir.display()))?;
                dir
            }
            None => default_data_dir()?,
        };
        let data_dir = std::path::absolute(&data_dir).unwrap_or(data_dir);
        let database_url = match var("DATABASE_URL") {
            Some(url) => url,
            None => {
                // A full path does not survive the database URL on Windows ("C:" is read as a host
                // name, and spaces in user names get encoded), so TableMan works inside the data
                // folder and opens the file by its name alone.
                env::set_current_dir(&data_dir).map_err(|e| format!("Cannot open the data folder {}: {e}", data_dir.display()))?;
                "sqlite:tableman.db?mode=rwc".to_string()
            }
        };
        let jwt_secret = match var("JWT_SECRET") {
            Some(secret) if secret.len() < 32 => return Err("JWT_SECRET must be at least 32 bytes".into()),
            Some(secret) => {
                if secret == DEV_SECRET {
                    tracing::warn!("JWT_SECRET is the development default. Set a unique secret before exposing TableMan to a network.");
                }
                secret.into_bytes()
            }
            None => stored_secret(&data_dir)?,
        };
        Ok(Self {
            host,
            port,
            database_url,
            jwt_secret,
            // A localhost PUBLIC_URL (as in older .env files) says nothing about the network address.
            public_url_set: var("PUBLIC_URL").is_some_and(|url| !is_local_url(&url)),
            public_url: var("PUBLIC_URL").unwrap_or_else(|| format!("http://localhost:{port}")).trim_end_matches('/').to_string(),
            mail_host: var("MAIL_HOST").unwrap_or_default(),
            mail_port: number("MAIL_PORT", 587)?,
            mail_username: var("MAIL_USERNAME").unwrap_or_default(),
            mail_password: var("MAIL_PASSWORD").unwrap_or_default(),
            mail_from: var("MAIL_FROM").unwrap_or_else(|| "TableMan <no-reply@localhost>".into()),
            mail_auth: flag("MAIL_SMTP_AUTH", true),
            mail_starttls: flag("MAIL_STARTTLS", true),
            rate_limit: number("RATE_LIMIT_PER_MINUTE", 30)?,
            trust_proxy: flag("TRUST_PROXY", false),
            local_name: local_name()?,
            data_dir,
        })
    }

    /// The database kind, for the startup message.
    pub fn database_kind(&self) -> &'static str {
        if self.database_url.starts_with("sqlite:") { "SQLite" } else { "PostgreSQL" }
    }
}

/// Without DATA_DIR, data lives in a "tableman-data" folder next to the program, so the program and
/// its data move and back up together. When that folder cannot be created or written, because the
/// program is in a protected place such as Program Files, the user's application data folder is used.
fn default_data_dir() -> Result<PathBuf, String> {
    if let Some(dir) = beside_program() {
        if fs::create_dir_all(&dir).is_ok() && writable(&dir) {
            return Ok(dir);
        }
        tracing::warn!("Cannot write to {}, so data is kept in the application data folder instead.", dir.display());
    }
    let dir = dirs::data_dir().map(|base| base.join("TableMan")).unwrap_or_else(|| PathBuf::from("tableman-data"));
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create the data folder {}: {e}", dir.display()))?;
    Ok(dir)
}

/// The "tableman-data" folder next to the program. For the Mac app that is next to TableMan.app,
/// not inside it, so replacing the app with a new version keeps the data.
fn beside_program() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let mut folder = exe.parent()?;
    if folder.ends_with("Contents/MacOS") {
        folder = folder.parent()?.parent()?.parent()?;
    }
    Some(folder.join("tableman-data"))
}

impl Config {
    /// Where the data folder is, or would be, for showing it when TableMan could not start.
    #[allow(dead_code)]
    pub fn data_dir_hint() -> Option<PathBuf> {
        var("DATA_DIR").map(PathBuf::from).or_else(beside_program)
    }
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(".write-test");
    fs::write(&probe, b"").and_then(|()| fs::remove_file(&probe)).is_ok()
}

/// Without JWT_SECRET, a random secret is created once and kept in the data folder, so sign-ins
/// survive restarts without any setup.
fn stored_secret(dir: &Path) -> Result<Vec<u8>, String> {
    let path = dir.join("secret.key");
    if let Ok(existing) = fs::read_to_string(&path) {
        let existing = existing.trim();
        if existing.len() >= 32 {
            return Ok(existing.as_bytes().to_vec());
        }
    }
    let secret = crate::util::random_token(48);
    fs::write(&path, &secret).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    Ok(secret.into_bytes())
}

/// This computer's address on the local network. Connecting a UDP socket sends nothing: it only
/// asks the system which of its addresses it would use to reach other machines.
fn lan_ip() -> Option<IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

fn is_local_url(url: &str) -> bool {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(|h| ["localhost", "127.0.0.1", "[::1]"].contains(&h))).unwrap_or(false)
}

/// LOCAL_NAME, default "tableman": the name for <name>.local. "off" turns the announcement off.
fn local_name() -> Result<Option<String>, String> {
    let name = var("LOCAL_NAME").unwrap_or_else(|| "tableman".into()).to_lowercase();
    if ["off", "false", "no", "none"].contains(&name.as_str()) {
        return Ok(None);
    }
    let name = name.trim_end_matches('.').trim_end_matches(".local").to_string();
    let valid = !name.is_empty()
        && name.len() <= 63
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-');
    if !valid {
        return Err("LOCAL_NAME may contain only letters, digits and hyphens, such as tableman or cafe-rosa".into());
    }
    Ok(Some(name))
}

#[cfg(test)]
mod tests {
    use super::is_local_url;

    #[test]
    fn localhost_public_urls_are_not_network_addresses() {
        assert!(is_local_url("http://localhost:8080"));
        assert!(is_local_url("http://127.0.0.1"));
        assert!(!is_local_url("http://192.168.1.20:8080"));
        assert!(!is_local_url("https://bookings.example.com"));
    }
}
