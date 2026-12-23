//! A public https address for TableMan through a Cloudflare tunnel, so guests outside the
//! restaurant can order, book and pay. The owner turns it on in the control panel.
//!
//! TableMan downloads Cloudflare's `cloudflared` program once into the data folder's `tools`
//! folder, checks it against the checksum Cloudflare publishes with each release, and runs it.
//! Nothing is installed. Without settings it opens a quick link (a random trycloudflare.com
//! address, new on every start); with a token from the owner's Cloudflare account it serves the
//! owner's own domain. `cloudflared` makes the connection from this computer, so no router
//! settings change. Its settings are kept in `tunnel.json` in the data folder.
//!
//! Restaurants that already reach this computer another way (another tunnel service, their
//! router with a free subdomain, a proxy) give that address instead: then no cloudflared runs,
//! and TableMan checks now and then that the address reaches it.
//!
//! TUNNEL=quick turns a quick link on at start without saving it, and TUNNEL=off keeps it off.

// Switching is done from the control panel, which the server-only build leaves out.
#![cfg_attr(not(feature = "desktop"), allow(dead_code))]

use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard, OnceLock,
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::runtime::Handle;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Settings {
    #[serde(default)]
    enabled: bool,
    /// The tunnel token and public address of the owner's own domain; without them, a quick link.
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    address: Option<String>,
    /// An address the owner made reach this computer themselves, without Cloudflare.
    #[serde(default)]
    elsewhere: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Off,
    Working,
    Online,
    Problem,
}

/// What the control panel shows.
#[derive(Clone)]
pub struct View {
    pub phase: Phase,
    pub message: String,
    /// The public address, once guests can use it.
    pub address: Option<String>,
    /// The owner's own address: through Cloudflare with a token, or set up elsewhere.
    pub own_domain: Option<String>,
    /// True when the own address is set up elsewhere, not through Cloudflare.
    pub elsewhere: bool,
}

struct Shared {
    data_dir: PathBuf,
    /// Where cloudflared sends guests' requests: this program.
    origin: String,
    handle: Handle,
    settings: Settings,
    phase: Phase,
    message: String,
    address: Option<String>,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
/// The running cloudflared and the run it belongs to.
static CHILD: Mutex<Option<(u64, Child)>> = Mutex::new(None);
/// Each start or stop begins a new run; a supervisor stops when its run is no longer current.
static RUN: AtomicU64 = AtomicU64::new(0);

fn shared() -> Option<MutexGuard<'static, Shared>> {
    SHARED.get().map(|m| m.lock().unwrap_or_else(|e| e.into_inner()))
}

fn settings_file(data_dir: &Path) -> PathBuf {
    data_dir.join("tunnel.json")
}

fn tools(data_dir: &Path) -> PathBuf {
    data_dir.join("tools")
}

fn pid_file(data_dir: &Path) -> PathBuf {
    tools(data_dir).join("cloudflared.pid")
}

/// Ends a cloudflared left running when TableMan was ended abruptly (for example from the Task
/// Manager), after checking that the recorded process really is cloudflared.
fn end_leftover(data_dir: &Path) {
    let file = pid_file(data_dir);
    let Some(pid) = std::fs::read_to_string(&file).ok().and_then(|t| t.trim().parse::<u32>().ok()) else { return };
    let _ = std::fs::remove_file(&file);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/F", "/FI", &format!("PID eq {pid}"), "/FI", "IMAGENAME eq cloudflared.exe"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(unix)]
    {
        let name = Command::new("ps").args(["-p", &pid.to_string(), "-o", "comm="]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        if name.contains("cloudflared") {
            let _ = Command::new("kill").arg(pid.to_string()).status();
        }
    }
}

fn program_path(data_dir: &Path) -> PathBuf {
    tools(data_dir).join(if cfg!(windows) { "cloudflared.exe" } else { "cloudflared" })
}

/// Called once the server listens on `origin`. Starts the tunnel if it was on when TableMan closed.
pub fn init(data_dir: &Path, origin: String, handle: Handle) {
    let mut settings: Settings = std::fs::read(settings_file(data_dir)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    match std::env::var("TUNNEL").map(|v| v.to_ascii_lowercase()).as_deref() {
        Ok("quick") => settings = Settings { enabled: true, ..Settings::default() },
        Ok("off") => settings.enabled = false,
        _ => {}
    }
    let enabled = settings.enabled;
    end_leftover(data_dir);
    let _ = SHARED.set(Mutex::new(Shared {
        data_dir: data_dir.to_path_buf(),
        origin,
        handle,
        settings,
        phase: Phase::Off,
        message: String::new(),
        address: None,
    }));
    if enabled {
        start();
    }
}

pub fn view() -> View {
    match shared() {
        Some(s) => View {
            phase: s.phase,
            message: s.message.clone(),
            address: s.address.clone().filter(|_| s.phase == Phase::Online),
            own_domain: s.settings.elsewhere.clone().or_else(|| s.settings.token.as_ref().and(s.settings.address.clone())),
            elsewhere: s.settings.elsewhere.is_some(),
        },
        None => View { phase: Phase::Off, message: String::new(), address: None, own_domain: None, elsewhere: false },
    }
}

/// Where an address set up elsewhere must lead: this program on this computer.
pub fn origin() -> Option<String> {
    shared().map(|s| s.origin.clone())
}

/// The public address while the tunnel is up.
pub fn address() -> Option<String> {
    view().address
}

/// Turns the tunnel on with the saved settings: the own domain if one is set, else a quick link.
pub fn go_online() {
    if let Some(mut s) = shared() {
        s.settings.enabled = true;
        save(&s);
    }
    start();
}

/// Sets the owner's own domain (a tunnel token and its public address), or with `None` goes
/// back to quick links. Turns the tunnel on.
pub fn set_own_domain(own: Option<(String, String)>) -> Result<(), String> {
    let own = match own {
        Some((token, address)) => Some(check_own(&token, &address)?),
        None => None,
    };
    if let Some(mut s) = shared() {
        s.settings = Settings { enabled: true, token: own.as_ref().map(|o| o.0.clone()), address: own.map(|o| o.1), elsewhere: None };
        save(&s);
    }
    start();
    Ok(())
}

/// Uses an address the owner made reach this computer without Cloudflare (another tunnel
/// service, port forwarding with a free subdomain, a proxy), or with `None` goes back to quick
/// links. Turns it on.
pub fn set_elsewhere(address: Option<String>) -> Result<(), String> {
    let address = match address {
        Some(address) => Some(check_address(&address)?),
        None => None,
    };
    if let Some(mut s) = shared() {
        s.settings = Settings { enabled: true, elsewhere: address, ..Settings::default() };
        save(&s);
    }
    start();
    Ok(())
}

/// An https address such as order.your-restaurant.com, written out in full.
fn check_address(address: &str) -> Result<String, String> {
    let address = address.trim().trim_end_matches('/');
    let address = if address.contains("://") { address.to_string() } else { format!("https://{address}") };
    let url = url::Url::parse(&address).map_err(|_| "Enter the address, such as order.your-restaurant.com.".to_string())?;
    if url.scheme() != "https" {
        return Err("The address must start with https://: guests' phones and payment services need a secure address.".into());
    }
    if url.host_str().is_none_or(|h| !h.contains('.')) || url.path() != "/" || url.query().is_some() {
        return Err("Enter the address, such as order.your-restaurant.com.".into());
    }
    Ok(address)
}

fn check_own(token: &str, address: &str) -> Result<(String, String), String> {
    let token = token.trim();
    if token.len() < 40 || token.len() > 4000 || !token.chars().all(|c| c.is_ascii_alphanumeric() || "+/=_-".contains(c)) {
        return Err("This is not a tunnel token. Copy the long code after \"--token\" in Cloudflare's install command.".into());
    }
    Ok((token.to_string(), check_address(address)?))
}

/// Turns the tunnel off and remembers that.
pub fn go_offline() {
    RUN.fetch_add(1, Ordering::SeqCst);
    stop();
    if let Some(mut s) = shared() {
        s.settings.enabled = false;
        save(&s);
        s.phase = Phase::Off;
        s.message.clear();
        s.address = None;
    }
}

/// Ends cloudflared, for example when TableMan closes. It would otherwise keep running.
pub fn stop() {
    let running = CHILD.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some((_, mut child)) = running {
        let _ = child.kill();
        let _ = child.wait();
        if let Some(s) = shared() {
            let _ = std::fs::remove_file(pid_file(&s.data_dir));
        }
    }
}

fn save(s: &Shared) {
    let path = settings_file(&s.data_dir);
    let temporary = path.with_extension("json.tmp");
    let Ok(text) = serde_json::to_vec_pretty(&s.settings) else { return };
    let written = std::fs::File::create(&temporary).and_then(|mut file| {
        // The token lets its holder serve the restaurant's address, so only this user may read it.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(&text)
    });
    if let Err(error) = written.and_then(|_| std::fs::rename(&temporary, &path)) {
        tracing::warn!("Could not save the tunnel settings: {error}");
    }
}

fn start() {
    let run = RUN.fetch_add(1, Ordering::SeqCst) + 1;
    stop();
    let Some(mut s) = shared() else { return };
    s.phase = Phase::Working;
    s.message = "Connecting…".into();
    s.address = None;
    s.handle.spawn(supervise(run));
}

/// Updates what the panel shows, unless a newer run has started.
fn report(run: u64, phase: Phase, message: impl Into<String>, address: Option<String>) {
    if RUN.load(Ordering::SeqCst) != run {
        return;
    }
    if let Some(mut s) = shared() {
        s.phase = phase;
        s.message = message.into();
        s.address = address;
    }
}

fn current(run: u64) -> bool {
    RUN.load(Ordering::SeqCst) == run
}

/// Keeps cloudflared running for one run: downloads it if needed, starts it, reads its log for
/// the address, and starts it again if it stops.
async fn supervise(run: u64) {
    loop {
        if !current(run) {
            return;
        }
        let Some((data_dir, origin, settings)) = shared().map(|s| (s.data_dir.clone(), s.origin.clone(), s.settings.clone())) else { return };
        if let Some(address) = settings.elsewhere {
            return check_elsewhere(run, address).await;
        }
        let program = match ensure_program(run, &data_dir).await {
            Ok(program) => program,
            Err(error) => {
                tracing::warn!("Tunnel: {error}");
                report(run, Phase::Problem, format!("{error} Trying again in a minute."), None);
                tokio::time::sleep(Duration::from_secs(60)).await;
                continue;
            }
        };
        if !current(run) {
            return;
        }
        report(run, Phase::Working, "Connecting to Cloudflare…", None);
        let detail = match launch(run, &program, &data_dir, &origin, &settings) {
            Ok(lines) => watch(run, lines, &settings).await,
            Err(error) => format!(" ({error})"),
        };
        // Ends this run's cloudflared, leaving one from a newer run alone.
        let ended = {
            let mut slot = CHILD.lock().unwrap_or_else(|e| e.into_inner());
            if slot.as_ref().is_some_and(|(owner, _)| *owner == run) { slot.take() } else { None }
        };
        if let Some((_, mut child)) = ended {
            let _ = child.kill();
            let _ = child.wait();
        }
        if !current(run) {
            return;
        }
        tracing::warn!("Tunnel stopped{detail}");
        report(run, Phase::Problem, format!("The connection stopped{detail}. Trying again in 30 seconds."), None);
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
}

/// For an address set up elsewhere: nothing to run, only a check every few minutes that it
/// reaches TableMan. The address is used either way, since some routers do not let a computer
/// reach its own public address while phones outside can.
async fn check_elsewhere(run: u64, address: String) {
    report(run, Phase::Working, "Checking your address…", None);
    while current(run) {
        let reached = crate::payments::client()
            .get(format!("{address}/api/health"))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.without_url().to_string());
        let reached = match reached {
            Ok(response) => match response.json::<serde_json::Value>().await {
                Ok(body) if body["status"] == "ok" => Ok(()),
                _ => Err("it answers, but not with TableMan".to_string()),
            },
            Err(error) => Err(error),
        };
        let (message, wait) = match reached {
            Ok(()) => ("Guests can open your address from anywhere.".to_string(), 300),
            Err(error) => {
                tracing::warn!("Own address {address} not reached: {error}");
                (format!("This computer could not reach TableMan at your address ({error}). Check your tunnel, router or proxy, and try the address on a phone using mobile data: some routers only block it from inside. Checking again in a minute."), 60)
            }
        };
        report(run, Phase::Online, message, Some(address.clone()));
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

/// Starts cloudflared; returns its log lines as they come.
fn launch(run: u64, program: &Path, data_dir: &Path, origin: &str, settings: &Settings) -> Result<tokio::sync::mpsc::UnboundedReceiver<String>, String> {
    // cloudflared's home and app-data folders point into the data folder, so it neither reads
    // nor leaves anything elsewhere on the computer.
    let home = tools(data_dir).join("home");
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let mut command = Command::new(program);
    command.arg("tunnel").arg("--no-autoupdate");
    match (&settings.token, &settings.address) {
        // The token goes in the environment, where other users of the computer cannot read it.
        (Some(token), Some(_)) => command.arg("run").env("TUNNEL_TOKEN", token),
        _ => command.arg("--url").arg(origin),
    };
    for name in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME"] {
        command.env(name, &home);
    }
    command.current_dir(&home).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|e| format!("cannot start cloudflared: {e}"))?;
    let stderr = child.stderr.take().ok_or("no output from cloudflared")?;
    {
        let mut slot = CHILD.lock().unwrap_or_else(|e| e.into_inner());
        if !current(run) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("stopped".into());
        }
        let _ = std::fs::write(pid_file(data_dir), child.id().to_string());
        *slot = Some((run, child));
    }
    let (send, receive) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    Ok(receive)
}

/// Follows cloudflared's log until it ends; returns the last error, to say why it stopped.
async fn watch(run: u64, mut lines: tokio::sync::mpsc::UnboundedReceiver<String>, settings: &Settings) -> String {
    let own = settings.token.as_ref().and(settings.address.clone());
    let mut address = own.clone();
    let mut last_error = String::new();
    while let Some(line) = lines.recv().await {
        if own.is_none() {
            if let Some(found) = quick_address(&line) {
                address = Some(found);
            }
        }
        if line.contains("Registered tunnel connection") && address.is_some() {
            let message = if own.is_some() { "Guests can open your address from anywhere." } else { "Trial link: changes on every start, with no guarantee from Cloudflare. For a link to print, use Own address…" };
            report(run, Phase::Online, message, address.clone());
        }
        if let Some(error) = error_text(&line) {
            last_error = error;
        }
    }
    if last_error.is_empty() { String::new() } else { format!(": {last_error}") }
}

/// The address in cloudflared's "Your quick Tunnel has been created" box.
fn quick_address(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let address: String = line[start..].chars().take_while(|c| !c.is_whitespace() && *c != '|').collect();
    let host = address.trim_start_matches("https://");
    (host.ends_with(".trycloudflare.com") && host != "api.trycloudflare.com" && host.len() > ".trycloudflare.com".len()).then_some(address)
}

/// The message of an error line, such as `2026-01-01T10:00:00Z ERR Provided Tunnel token is not valid.`.
fn error_text(line: &str) -> Option<String> {
    let at = line.find(" ERR ")?;
    let text: String = line[at + 5..].trim().chars().take(200).collect();
    (!text.is_empty()).then_some(text)
}

/// The release file for this computer.
fn asset() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        // Windows on ARM runs the x64 program.
        ("windows", _) => Some("cloudflared-windows-amd64.exe"),
        ("macos", "aarch64") => Some("cloudflared-darwin-arm64.tgz"),
        ("macos", "x86_64") => Some("cloudflared-darwin-amd64.tgz"),
        ("linux", "x86_64") => Some("cloudflared-linux-amd64"),
        ("linux", "aarch64") => Some("cloudflared-linux-arm64"),
        _ => None,
    }
}

/// The checksum Cloudflare lists for `asset` in its release notes (`name: sha256` lines).
fn checksum(notes: &str, asset: &str) -> Option<String> {
    notes.lines().find_map(|line| {
        let (name, sum) = line.trim().split_once(':')?;
        let sum = sum.trim().to_ascii_lowercase();
        (name.trim() == asset && sum.len() == 64 && sum.chars().all(|c| c.is_ascii_hexdigit())).then_some(sum)
    })
}

/// cloudflared in the data folder, downloaded and checked the first time.
async fn ensure_program(run: u64, data_dir: &Path) -> Result<PathBuf, String> {
    let program = program_path(data_dir);
    if program.exists() {
        return Ok(program);
    }
    let asset = asset().ok_or(if cfg!(target_os = "android") {
        "Going online is not available on Android: Android does not let apps run Cloudflare's tunnel program. Run TableMan on a computer to go online."
    } else {
        "Cloudflare has no tunnel program for this computer's system."
    })?;
    report(run, Phase::Working, "Getting the tunnel program from Cloudflare (about 40 MB, only the first time)…", None);
    let client = reqwest::Client::builder()
        .user_agent(concat!("TableMan/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    let offline = |e: reqwest::Error| format!("Cannot reach Cloudflare's downloads. Check this computer's internet connection. ({e})");
    let release: serde_json::Value = client
        .get("https://api.github.com/repos/cloudflare/cloudflared/releases/latest")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(offline)?
        .json()
        .await
        .map_err(offline)?;
    let expected = checksum(release["body"].as_str().unwrap_or(""), asset).ok_or("Cloudflare's latest release lists no checksum for this computer's program.")?;
    let url = release["assets"]
        .as_array()
        .and_then(|list| list.iter().find(|a| a["name"] == asset))
        .and_then(|a| a["browser_download_url"].as_str())
        .ok_or("Cloudflare's latest release has no program for this computer.")?
        .to_string();
    if !url.starts_with("https://github.com/cloudflare/cloudflared/releases/download/") {
        return Err("Unexpected download address for the tunnel program.".into());
    }
    let bytes = client.get(&url).send().await.and_then(|r| r.error_for_status()).map_err(offline)?.bytes().await.map_err(offline)?;
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err("The downloaded tunnel program did not match Cloudflare's checksum, so it was not used.".into());
    }
    let folder = tools(data_dir);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let download = folder.join(asset);
    std::fs::write(&download, &bytes).map_err(|e| format!("Cannot save the tunnel program: {e}"))?;
    if asset.ends_with(".tgz") {
        // macOS includes tar; the archive holds a single `cloudflared`.
        let unpacked = Command::new("tar").arg("-xzf").arg(&download).arg("-C").arg(&folder).status().map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&download);
        if !unpacked.success() || !program.exists() {
            return Err("Could not unpack the tunnel program.".into());
        }
    } else {
        std::fs::rename(&download, &program).map_err(|e| format!("Cannot save the tunnel program: {e}"))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    tracing::info!("Tunnel program saved in {}", program.display());
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_quick_link() {
        let line = "2026-12-19T10:00:00Z INF |  https://calm-river-words-here.trycloudflare.com                               |";
        assert_eq!(quick_address(line).as_deref(), Some("https://calm-river-words-here.trycloudflare.com"));
        assert_eq!(quick_address("INF Requesting new quick Tunnel on trycloudflare.com..."), None);
        assert_eq!(quick_address("INF see https://developers.cloudflare.com/ for help"), None);
    }

    #[test]
    fn reads_errors_and_checksums() {
        assert_eq!(error_text("2026-12-19T10:00:00Z ERR Provided Tunnel token is not valid.").as_deref(), Some("Provided Tunnel token is not valid."));
        assert_eq!(error_text("2026-12-19T10:00:00Z INF Starting tunnel"), None);
        let notes = "### SHA256 Checksums:\n```\ncloudflared-linux-amd64: 758796D8fdea3c095a6899865e50a7a80b99d12d63a6e0e881ac14dcb1da51c2\ncloudflared-linux-amd64.deb: a260a36f2ca67f64f71c8cdfda0e1c7a5c8bc32c6da0bb186f4a3e4481a11ac9\n```";
        assert_eq!(checksum(notes, "cloudflared-linux-amd64").as_deref(), Some("758796d8fdea3c095a6899865e50a7a80b99d12d63a6e0e881ac14dcb1da51c2"));
        assert_eq!(checksum(notes, "cloudflared-linux-arm64"), None);
    }

    #[test]
    fn checks_own_domains() {
        let token = "eyJhIjoiMTIzNDU2Nzg5MGFiY2RlZiIsInQiOiJhYmNkZWYiLCJzIjoiTVRJeiJ9";
        assert_eq!(check_own(token, "order.example.com/").unwrap().1, "https://order.example.com");
        assert!(check_own(token, "http://order.example.com").is_err());
        assert!(check_own(token, "localhost").is_err());
        assert!(check_own("short", "order.example.com").is_err());
        assert!(check_own(&format!("cloudflared service install {token}"), "order.example.com").is_err());
        assert_eq!(check_address("https://myplace.duckdns.org/").unwrap(), "https://myplace.duckdns.org");
        assert!(check_address("http://myplace.duckdns.org").is_err());
        assert!(check_address("myplace.example.com/menu").is_err());
    }
}
