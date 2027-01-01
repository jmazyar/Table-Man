//! TableMan: one program that serves the web app and its API, with data in SQLite (default) or
//! PostgreSQL. Devices on the same network open it in a browser. With the `desktop` feature, the
//! computer running it also gets a control panel window (FLTK) and no console.
//!
//! The server is this library: the desktop and server programs (main.rs) start it with `main`,
//! the Android app (android/) with `embedded::start`. Both show the same status (status.rs).

mod addons;
mod auth;
mod autobackup;
mod backup;
mod bankqr;
mod checkout;
mod config;
mod countries;
mod couriers;
mod db;
pub mod embedded;
mod error;
mod install;
mod kiosk;
mod mdns;
mod menu;
mod orders;
#[cfg(feature = "desktop")]
mod panel;
#[cfg(feature = "desktop")]
mod remote;
mod payments;
mod public;
mod reports;
mod reservations;
mod restaurant;
mod service;
mod services;
mod setup;
pub mod status;
mod staff;
mod tables;
mod terminals;
mod tunnel;
mod util;
mod waitlist;
mod web;

use std::{
    fs,
    io::{self, IsTerminal, Write},
    net::SocketAddr,
    sync::{mpsc, Arc, Mutex, OnceLock},
};

use axum::{extract::DefaultBodyLimit, middleware, Router};
use tower_http::compression::CompressionLayer;

pub struct AppState {
    pub db: sqlx::AnyPool,
    pub cfg: config::Config,
    pub jwt: auth::Jwt,
    pub limiter: util::RateLimiter,
    pub mailer: util::Mailer,
    /// Settings of this installation: the email account and the extra backup folder.
    pub install: install::Store,
    pub devices: util::Devices,
    /// Serialises changes that read and then write (orders, bookings, settings), as row locks would.
    pub lock: tokio::sync::Mutex<()>,
    /// The <name>.local address, when it is being announced on the network.
    pub local_url: Option<String>,
}

pub type St = Arc<AppState>;

/// The running server, handed to the control panel once it is listening.
#[allow(dead_code)]
pub struct Ready {
    pub state: St,
    pub dashboard: String,
    pub handle: tokio::runtime::Handle,
}

/// Log lines go to the console and, once the data folder is known, to tableman.log in it.
static LOG_FILE: OnceLock<Mutex<fs::File>> = OnceLock::new();

struct LogWriter;

impl Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = io::stdout().write_all(buf);
        if let Some(file) = LOG_FILE.get() {
            if let Ok(mut file) = file.lock() {
                let _ = file.write_all(buf);
            }
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        io::stdout().flush()
    }
}

/// Starts writing tableman.log in the data folder, keeping the previous one when it grows large.
fn open_log(data_dir: &std::path::Path) {
    let path = data_dir.join("tableman.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > 5 * 1024 * 1024) {
        let _ = fs::rename(&path, data_dir.join("tableman.old.log"));
    }
    if let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = LOG_FILE.set(Mutex::new(file));
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("cannot start the async runtime")
}

/// Runs TableMan: with the control panel window when built with `desktop`, else as a server.
pub fn main() {
    tracing_subscriber::fmt().with_target(false).with_ansi(false).with_writer(|| LogWriter).init();
    #[cfg(feature = "desktop")]
    if panel::wanted() {
        // Data stays next to the program; when it cannot, the person decides where it goes.
        if let Some(blocked) = config::blocked_data_dir() {
            match panel::choose_data_folder(&blocked) {
                Some(folder) => config::choose_data_dir(folder),
                None => std::process::exit(1),
            }
        }
        // A new computer can use the TableMan already running on another one, such as the till
        // using the one in the office, instead of starting a restaurant of its own.
        if let Some(dir) = config::Config::data_dir_hint() {
            if let remote::Start::Use(server) = remote::startup(&dir) {
                if let Err(error) = remote::run(server, dir) {
                    tracing::error!("The TableMan window could not open: {error}");
                    std::process::exit(1);
                }
                std::process::exit(0);
            }
        }
        // The server runs in the background; the control panel shows its progress.
        let (ready, started) = mpsc::channel::<Result<Ready, String>>();
        let report = ready.clone();
        let server = std::thread::spawn(move || {
            if let Err(error) = runtime().block_on(run(Some(ready))) {
                tracing::error!("{error}");
                let _ = report.send(Err(error.to_string()));
            }
        });
        if let Err(error) = panel::run(started) {
            // No window possible (for example no screen): keep serving, as without the panel.
            tracing::warn!("The control panel could not open ({error}). TableMan keeps running without it; press Ctrl+C to stop.");
            let _ = server.join();
        }
        tunnel::stop();
        std::process::exit(0);
    }
    if let Err(error) = runtime().block_on(run(None)) {
        tracing::error!("{error}");
        // A double-clicked program's window closes when it exits: keep it open so the message can be read.
        if io::stdin().is_terminal() {
            eprintln!("TableMan could not start. Press Enter to close this window.");
            let _ = io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1);
    }
}

/// Opens the dashboard in the browser when the server program was started by hand on a desktop computer.
fn open_browser(url: &str) {
    if !io::stdin().is_terminal() || std::env::var("OPEN_BROWSER").is_ok_and(|v| v == "false") {
        return;
    }
    let result = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        return;
    };
    if result.is_err() {
        tracing::info!("Open {url} in your browser.");
    }
}

/// Runs the server until it is stopped. `ready` receives the dashboard address once it is listening.
async fn run(ready: Option<mpsc::Sender<Result<Ready, String>>>) -> Result<(), Box<dyn std::error::Error>> {
    let cfg = config::Config::load()?;
    open_log(&cfg.data_dir);
    let db = db::connect(&cfg.database_url).await?;
    let announcement = mdns::announce(&cfg);
    let install = install::Store::load(&cfg.data_dir);
    let state = Arc::new(AppState {
        jwt: auth::Jwt::new(&cfg.jwt_secret),
        mailer: util::Mailer::new(&cfg, install.get().mail.as_ref()),
        install,
        limiter: util::RateLimiter::default(),
        devices: util::Devices::default(),
        lock: tokio::sync::Mutex::new(()),
        local_url: announcement.as_ref().map(|a| a.url.clone()),
        db,
        cfg,
    });

    let app = Router::new()
        .nest("/api", api())
        .fallback(web::static_files)
        .layer(middleware::from_fn_with_state(state.clone(), util::rate_limit))
        .layer(middleware::map_response(web::security_headers))
        .layer(CompressionLayer::new())
        .layer(DefaultBodyLimit::max(6 * 1024 * 1024))
        .with_state(state.clone());

    let address = SocketAddr::new(state.cfg.host, state.cfg.port);
    let listener = tokio::net::TcpListener::bind(address).await.map_err(|e| match e.kind() {
        io::ErrorKind::AddrInUse => format!("Port {} is already in use. TableMan may already be running: look for its window, or set PORT to another number.", address.port()),
        _ => format!("Cannot listen on {address}: {e}"),
    })?;
    tracing::info!(
        "TableMan is running. Open http://localhost:{} on this computer. Data: {} ({})",
        state.cfg.port,
        state.cfg.data_dir.display(),
        state.cfg.database_kind()
    );
    match state.cfg.network_url() {
        Some(url) => match &state.local_url {
            Some(local) => tracing::info!("On tablets and phones on the same network, open {url} (or {local} on devices that support it)"),
            None => tracing::info!("On tablets and phones on the same network, open {url}"),
        },
        None => tracing::info!("No network address found: other devices cannot reach TableMan yet."),
    }
    let dashboard = format!("http://localhost:{}/?owner=1", state.cfg.port);
    match ready {
        Some(ready) => {
            tracing::info!("Keep the TableMan window open while you use TableMan. Closing it stops TableMan.");
            let _ = ready.send(Ok(Ready { state: state.clone(), dashboard, handle: tokio::runtime::Handle::current() }));
        }
        None => {
            tracing::info!("Keep this window open while you use TableMan. Close it, or press Ctrl+C, to stop.");
            open_browser(&dashboard);
        }
    }
    tokio::spawn(autobackup::daily(state.clone()));
    tokio::spawn(payments::watch(state.clone()));
    tokio::spawn(services::watch(state.clone()));
    // cloudflared reaches the program on this computer, at the address it listens on.
    let origin = match state.cfg.host {
        std::net::IpAddr::V4(ip) if ip.is_unspecified() || ip.is_loopback() => format!("http://127.0.0.1:{}", state.cfg.port),
        std::net::IpAddr::V6(ip) if ip.is_unspecified() || ip.is_loopback() => format!("http://[::1]:{}", state.cfg.port),
        ip => format!("http://{}", SocketAddr::new(ip, state.cfg.port)),
    };
    tunnel::init(&state.cfg.data_dir, origin, tokio::runtime::Handle::current());
    let served = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown()).await;
    tunnel::stop();
    if let Some(announcement) = announcement {
        announcement.stop();
    }
    Ok(served?)
}

fn api() -> Router<St> {
    Router::new()
        .merge(auth::routes())
        .merge(restaurant::routes())
        .merge(menu::routes())
        .merge(orders::routes())
        .merge(tables::routes())
        .merge(service::routes())
        .merge(setup::routes())
        .merge(addons::routes())
        .merge(services::routes())
        .merge(couriers::routes())
        .merge(staff::routes())
        .merge(reservations::routes())
        .merge(reports::routes())
        .merge(backup::routes())
        .merge(payments::routes())
        .merge(terminals::routes())
        .merge(checkout::routes())
        .merge(kiosk::routes())
        .merge(waitlist::routes())
        .merge(install::routes())
        .merge(public::routes())
        .fallback(|| async { error::not_found("Not found") })
}

async fn shutdown() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = interrupt => {}
        _ = terminate => {}
    }
}
