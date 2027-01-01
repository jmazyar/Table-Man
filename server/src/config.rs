//! Settings from environment variables. Everything has a working default, so the program starts
//! without any configuration and keeps its data in a tableman-data folder next to the program.

use std::{
    env, fs,
    io::{self, BufRead, IsTerminal, Write},
    net::IpAddr,
    path::{Path, PathBuf},
    str::FromStr,
    sync::OnceLock,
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
    /// Anyone may create a restaurant from anywhere (a server hosting many restaurants). Off: once
    /// the first restaurant exists, new ones can be created only from the restaurant's own network.
    pub open_registration: bool,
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
            open_registration: flag("OPEN_REGISTRATION", false),
            local_name: local_name()?,
            data_dir,
        })
    }

    /// The database kind, for the startup message.
    pub fn database_kind(&self) -> &'static str {
        if self.database_url.starts_with("sqlite:") { "SQLite" } else { "PostgreSQL" }
    }
}

/// A data folder the person chose because the one next to the program cannot be written.
static CHOSEN: OnceLock<PathBuf> = OnceLock::new();

/// Uses this folder for the data in place of the one next to the program (control panel's choice).
#[cfg(feature = "desktop")]
pub fn choose_data_dir(dir: PathBuf) {
    let _ = CHOSEN.set(dir);
}

/// The folder next to the program, when no DATA_DIR is set and TableMan cannot write there.
#[cfg(feature = "desktop")]
pub fn blocked_data_dir() -> Option<PathBuf> {
    if var("DATA_DIR").is_some() || CHOSEN.get().is_some() {
        return None;
    }
    let dir = beside_program()?;
    (!usable(&dir)).then_some(dir)
}

/// Can hold TableMan's data: the folder exists or can be made, and files can be written in it.
pub fn usable(dir: &Path) -> bool {
    fs::create_dir_all(dir).is_ok() && writable(dir)
}

/// Why the folder next to the program cannot be used, and what to do.
pub fn blocked_message(dir: &Path) -> String {
    // macOS runs a downloaded app that was not moved yet from a hidden read-only copy (App
    // Translocation), so the folder beside it can never be written. Moving it with Finder ends that.
    if dir.to_string_lossy().contains("/AppTranslocation/") {
        return "macOS opened TableMan from a protected, read-only copy, because it was opened before being moved out of Downloads.\n\n\
                Quit now, then in Finder drag TableMan into a folder of its own, such as a new TableMan folder in Documents, and open it from there. \
                Its data then stays next to it.\n\nOr choose a folder for the data now; TableMan then asks again at every start."
            .into();
    }
    format!(
        "TableMan cannot save its data next to the program, in {}. The folder is protected (such as Program Files) or read-only.\n\n\
         Move TableMan to a folder you can write to, such as your Desktop, Documents or a USB stick, so the program and its data stay together. \
         Or choose another folder for the data now; TableMan then asks again at every start.",
        dir.display()
    )
}

/// Without DATA_DIR, data lives in a "tableman-data" folder next to the program, so the program and
/// its data move and back up together. TableMan never puts it elsewhere on its own: when that folder
/// cannot be written, the person chooses one (in the control panel, or typed in the terminal).
fn default_data_dir() -> Result<PathBuf, String> {
    if let Some(dir) = CHOSEN.get() {
        return if usable(dir) { Ok(dir.clone()) } else { Err(format!("Cannot write to the data folder {}.", dir.display())) };
    }
    let dir = beside_program().ok_or("Cannot find the folder of the program. Set DATA_DIR to a folder for TableMan's data.")?;
    if usable(&dir) {
        return Ok(dir);
    }
    let message = blocked_message(&dir);
    if !io::stdin().is_terminal() {
        return Err(format!("{message} Without a terminal, set DATA_DIR to the folder."));
    }
    eprintln!("{message}");
    loop {
        eprint!("Type a folder for TableMan's data, or press Enter to stop: ");
        let _ = io::stderr().flush();
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
        let typed = line.trim();
        if typed.is_empty() {
            return Err("No data folder chosen.".into());
        }
        let chosen = PathBuf::from(typed);
        if usable(&chosen) {
            return Ok(chosen);
        }
        eprintln!("TableMan cannot write to {}.", chosen.display());
    }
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
        var("DATA_DIR").map(PathBuf::from).or_else(|| CHOSEN.get().cloned()).or_else(beside_program)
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
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Whoever reads this key can sign in as anyone, so only this user may read it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(&path)
        .and_then(|mut file| file.write_all(secret.as_bytes()))
        .map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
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
    use super::{blocked_message, is_local_url};

    #[test]
    fn a_mac_app_run_from_its_download_is_told_to_move() {
        let translocated = std::path::Path::new("/private/var/folders/x/T/AppTranslocation/ABC/d/tableman-data");
        assert!(blocked_message(translocated).contains("drag TableMan into a folder"));
        assert!(blocked_message(std::path::Path::new("C:/Program Files/tableman-data")).contains("Program Files"));
    }

    #[test]
    fn localhost_public_urls_are_not_network_addresses() {
        assert!(is_local_url("http://localhost:8080"));
        assert!(is_local_url("http://127.0.0.1"));
        assert!(!is_local_url("http://192.168.1.20:8080"));
        assert!(!is_local_url("https://bookings.example.com"));
    }
}
