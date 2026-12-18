//! TableMan: one program that serves the web app and its API, with data in SQLite (default) or
//! PostgreSQL. Devices on the same network open it in a browser.

mod auth;
mod backup;
mod config;
mod countries;
mod db;
mod error;
mod mdns;
mod menu;
mod orders;
mod public;
mod reports;
mod reservations;
mod restaurant;
mod service;
mod staff;
mod tables;
mod util;
mod web;

use std::{io::IsTerminal, net::SocketAddr, sync::Arc};

use axum::{extract::DefaultBodyLimit, middleware, Router};
use tower_http::compression::CompressionLayer;

pub struct AppState {
    pub db: sqlx::AnyPool,
    pub cfg: config::Config,
    pub jwt: auth::Jwt,
    pub limiter: util::RateLimiter,
    pub mailer: util::Mailer,
    pub devices: util::Devices,
    /// Serialises changes that read and then write (orders, bookings, settings), as row locks would.
    pub lock: tokio::sync::Mutex<()>,
    /// The <name>.local address, when it is being announced on the network.
    pub local_url: Option<String>,
}

pub type St = Arc<AppState>;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_target(false).init();
    if let Err(error) = run().await {
        tracing::error!("{error}");
        // A double-clicked program's window closes when it exits: keep it open so the message can be read.
        if std::io::stdin().is_terminal() {
            eprintln!("TableMan could not start. Press Enter to close this window.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1);
    }
}

/// Opens the dashboard in the browser when TableMan was started by hand on a desktop computer.
fn open_browser(url: &str) {
    if !std::io::stdin().is_terminal() || std::env::var("OPEN_BROWSER").is_ok_and(|v| v == "false") {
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

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = config::Config::load()?;
    let db = db::connect(&cfg.database_url).await?;
    let announcement = mdns::announce(&cfg);
    let state = Arc::new(AppState {
        jwt: auth::Jwt::new(&cfg.jwt_secret),
        mailer: util::Mailer::new(&cfg),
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
    let listener = tokio::net::TcpListener::bind(address).await.map_err(|e| format!("Cannot listen on {address}: {e}"))?;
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
    tracing::info!("Keep this window open while you use TableMan. Close it, or press Ctrl+C, to stop.");
    open_browser(&format!("http://localhost:{}/?owner=1", state.cfg.port));
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown()).await?;
    if let Some(announcement) = announcement {
        announcement.stop();
    }
    Ok(())
}

fn api() -> Router<St> {
    Router::new()
        .merge(auth::routes())
        .merge(restaurant::routes())
        .merge(menu::routes())
        .merge(orders::routes())
        .merge(tables::routes())
        .merge(service::routes())
        .merge(staff::routes())
        .merge(reservations::routes())
        .merge(reports::routes())
        .merge(backup::routes())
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
