//! Automatic daily copies of the SQLite database in the data folder's "backups" folder, and the
//! control panel's "Back up now". Each copy is a complete database file made with VACUUM INTO,
//! which is consistent even while TableMan is in use. PostgreSQL is backed up with pg_dump instead.

use std::{fs, path::PathBuf, time::Duration};

use chrono::Local;

use crate::St;

/// How many copies are kept; older ones are deleted.
const KEEP: usize = 14;

fn folder(st: &St) -> PathBuf {
    st.cfg.data_dir.join("backups")
}

fn sqlite(st: &St) -> bool {
    st.cfg.database_url.starts_with("sqlite:")
}

/// Makes today's copy if there is none yet, then checks again every hour.
pub async fn daily(st: St) {
    if !sqlite(&st) {
        return;
    }
    loop {
        let path = folder(&st).join(format!("tableman-{}.db", Local::now().format("%Y-%m-%d")));
        if !path.exists() {
            match copy(&st, path).await {
                Ok(path) => tracing::info!("Daily backup saved: {}", path.display()),
                Err(error) => tracing::warn!("{error}"),
            }
        }
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

/// A copy made now, named with the date and time.
#[allow(dead_code)]
pub async fn backup_now(st: &St) -> Result<PathBuf, String> {
    if !sqlite(st) {
        return Err("TableMan uses PostgreSQL here: back it up with pg_dump.".into());
    }
    copy(st, folder(st).join(format!("tableman-{}.db", Local::now().format("%Y-%m-%d-%H%M%S")))).await
}

async fn copy(st: &St, path: PathBuf) -> Result<PathBuf, String> {
    let failed = |e: &dyn std::fmt::Display| format!("Backup failed: {e}");
    fs::create_dir_all(folder(st)).map_err(|e| failed(&e))?;
    let target = path.to_string_lossy().replace('\'', "''");
    sqlx::query(&format!("VACUUM INTO '{target}'")).execute(&st.db).await.map_err(|e| failed(&e))?;
    prune(st);
    Ok(path)
}

/// The backup files, oldest first (their names sort by date).
fn files(st: &St) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = fs::read_dir(folder(st))
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    list.retain(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("tableman-")) && p.extension().is_some_and(|e| e == "db"));
    list.sort();
    list
}

fn prune(st: &St) {
    let list = files(st);
    for old in list.iter().take(list.len().saturating_sub(KEEP)) {
        let _ = fs::remove_file(old);
    }
}

/// A sentence about the latest backup, for the control panel.
#[allow(dead_code)]
pub fn note(st: &St) -> String {
    if !sqlite(st) {
        return "PostgreSQL: back it up with pg_dump.".into();
    }
    match files(st).last() {
        Some(latest) => format!(
            "Backups are made every day in the \"backups\" folder; the last {KEEP} are kept. Latest: {}.",
            latest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        ),
        None => "Backups are made every day in the \"backups\" folder of the data folder.".into(),
    }
}
