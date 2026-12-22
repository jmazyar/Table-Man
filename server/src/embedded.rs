//! TableMan started from inside another app: the Android app (android/) calls these through its
//! small Java bridge. It is the same server as on a computer, with the same status (status.rs);
//! only the screen around it differs.

use std::sync::{mpsc, Arc, Mutex, OnceLock};

use crate::{
    autobackup,
    status::{self, Snapshot},
    LogWriter, Ready,
};

struct Running {
    ready: Ready,
    snapshot: Arc<Mutex<Snapshot>>,
}

static RUNNING: OnceLock<Running> = OnceLock::new();

/// Starts TableMan with its data in `data_dir`, and waits until it is listening. Starting it
/// again while it runs does nothing. The error says why it could not start.
pub fn start(data_dir: &str) -> Result<(), String> {
    if RUNNING.get().is_some() {
        return Ok(());
    }
    std::env::set_var("DATA_DIR", data_dir);
    std::env::set_var("OPEN_BROWSER", "false");
    let _ = tracing_subscriber::fmt().with_target(false).with_ansi(false).with_writer(|| LogWriter).try_init();
    let (ready, started) = mpsc::channel::<Result<Ready, String>>();
    let report = ready.clone();
    std::thread::Builder::new()
        .name("tableman".into())
        .spawn(move || {
            if let Err(error) = crate::runtime().block_on(crate::run(Some(ready))) {
                tracing::error!("{error}");
                let _ = report.send(Err(error.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    let server = started.recv().map_err(|_| "TableMan stopped while starting.".to_string())??;
    let snapshot = Arc::new(Mutex::new(Snapshot::default()));
    server.handle.spawn(status::watch(server.state.clone(), snapshot.clone()));
    let _ = RUNNING.set(Running { ready: server, snapshot });
    Ok(())
}

/// What the status screen shows, as JSON (see `status::view`), or null before TableMan runs.
pub fn status_json() -> String {
    match RUNNING.get() {
        Some(running) => {
            let snapshot = running.snapshot.lock().unwrap_or_else(|e| e.into_inner()).clone();
            status::view(&running.ready.state, &snapshot).to_string()
        }
        None => "null".into(),
    }
}

/// "Back up now": makes a copy of the database in the backups folder, as on a computer. The
/// status shows the result for a minute.
pub fn back_up() {
    let Some(running) = RUNNING.get() else { return };
    let (state, snapshot) = (running.ready.state.clone(), running.snapshot.clone());
    Snapshot::say(&snapshot, "Backing up…".into());
    running.ready.handle.spawn(async move {
        let text = match autobackup::backup_now(&state).await {
            Ok(path) => format!("Backup saved: {}", path.display()),
            Err(error) => error,
        };
        Snapshot::say(&snapshot, text);
    });
}
