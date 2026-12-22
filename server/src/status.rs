//! What the TableMan window on a computer and the TableMan app on Android show: the restaurant,
//! the address and QR code for tablets and phones, connected devices and backups. Both read this
//! one snapshot, refreshed every few seconds, so they always say the same things.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::{json, Value};

use crate::{autobackup, db::RowExt, tunnel, util::now_ms, St};

/// Shown while no tablet or phone has signed in.
pub const NO_DEVICES: &str = "None yet. A tablet or phone appears here a few seconds after someone signs in on it.";
/// Shown when the device running TableMan has no address on the network.
pub const NO_ADDRESS: &str = "This device has no network address yet, so tablets cannot connect. Connect it to your Wi-Fi network, then restart TableMan.";

/// What the status screen shows, refreshed by `watch`.
#[derive(Default, Clone)]
pub struct Snapshot {
    pub restaurant: String,
    /// The guest page of the only restaurant, such as "/r/bistro", for the online link.
    pub guest_path: String,
    /// Each connected device: its name, and who, where and when.
    pub devices: Vec<(String, String)>,
    pub backup_note: String,
    /// The result of "Back up now", shown for a minute instead of the note.
    pub message: String,
    pub message_at: i64,
}

impl Snapshot {
    /// The connected devices as one text, or `NO_DEVICES`.
    pub fn devices_text(&self) -> String {
        if self.devices.is_empty() {
            NO_DEVICES.to_string()
        } else {
            self.devices.iter().map(|(name, detail)| format!("{name}\n{detail}")).collect::<Vec<_>>().join("\n\n")
        }
    }

    /// The backup line: the result of "Back up now" for a minute, otherwise the latest backup.
    pub fn backup_text(&self) -> &str {
        if now_ms() - self.message_at < 60_000 {
            &self.message
        } else {
            &self.backup_note
        }
    }

    /// Sets the line shown for a minute after "Back up now".
    pub fn say(shared: &Mutex<Snapshot>, text: String) {
        let mut snapshot = shared.lock().unwrap_or_else(|e| e.into_inner());
        snapshot.message = text;
        snapshot.message_at = now_ms();
    }
}

/// Keeps `out` up to date, every 3 seconds, while TableMan runs.
pub async fn watch(st: St, out: Arc<Mutex<Snapshot>>) {
    loop {
        if let Ok(next) = collect(&st).await {
            let mut current = out.lock().unwrap_or_else(|e| e.into_inner());
            let (message, message_at) = (std::mem::take(&mut current.message), current.message_at);
            *current = Snapshot { message, message_at, ..next };
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

async fn collect(st: &St) -> Result<Snapshot, sqlx::Error> {
    let mut c = st.db.acquire().await?;
    let mut restaurants = HashMap::new();
    let mut slugs = Vec::new();
    for row in sqlx::query("SELECT id,name,slug FROM owners ORDER BY id").fetch_all(&mut *c).await? {
        if let (Ok(id), Ok(name)) = (row.int("id"), row.text("name")) {
            restaurants.insert(id, name);
        }
        slugs.push(row.text("slug").unwrap_or_default());
    }
    let guest_path = if slugs.len() == 1 { format!("/r/{}", slugs[0]) } else { String::new() };
    let mut staff = HashMap::new();
    for row in sqlx::query("SELECT id,name FROM staff").fetch_all(&mut *c).await? {
        if let (Ok(id), Ok(name)) = (row.int("id"), row.text("name")) {
            staff.insert(id, name);
        }
    }
    let restaurant = match restaurants.len() {
        0 => "No restaurant yet: open the dashboard to create yours".to_string(),
        1 => restaurants.values().next().cloned().unwrap_or_default(),
        n => format!("{n} restaurants"),
    };
    let now = now_ms();
    let devices = st
        .devices
        .all()
        .into_iter()
        .map(|(restaurant_id, ip, seen)| {
            let person = match seen.staff_id {
                Some(id) => staff.get(&id).cloned().unwrap_or_default(),
                None => "Owner".to_string(),
            };
            let minutes = (now - seen.at) / 60_000;
            let mut detail = vec![person, ip.to_string(), if minutes < 1 { "just now".into() } else { format!("{minutes} min ago") }];
            if restaurants.len() > 1 {
                detail.insert(1, restaurants.get(&restaurant_id).cloned().unwrap_or_default());
            }
            (device_name(&seen.agent), detail.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))
        })
        .collect();
    Ok(Snapshot { restaurant, guest_path, devices, backup_note: autobackup::note(st), ..Snapshot::default() })
}

/// A short name for a device from its browser's description, such as "iPad · Safari".
pub fn device_name(agent: &str) -> String {
    let has = |part: &str| agent.contains(part);
    let kind = if has("iPad") {
        "iPad"
    } else if has("iPhone") {
        "iPhone"
    } else if has("Android") {
        if has("Mobile") { "Android phone" } else { "Android tablet" }
    } else if has("Windows") {
        "Windows computer"
    } else if has("Macintosh") {
        "Mac or iPad"
    } else {
        "Device"
    };
    let browser = if has("Edg/") {
        "Edge"
    } else if has("SamsungBrowser") {
        "Samsung Internet"
    } else if has("Firefox") || has("FxiOS") {
        "Firefox"
    } else if has("Chrome") || has("CriOS") {
        "Chrome"
    } else if has("Safari") {
        "Safari"
    } else {
        ""
    };
    if browser.is_empty() { kind.to_string() } else { format!("{kind} · {browser}") }
}

/// The dark and light modules of a QR code, row by row, with its width (no border).
pub fn qr_modules(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let width = code.width();
    Some((width, code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect()))
}

/// The QR code as RGB pixels, `size` wide and high, with a white border of two modules.
pub fn qr_pixels(text: &str, size: usize) -> Option<Vec<u8>> {
    let (width, dark) = qr_modules(text)?;
    let modules = width + 4;
    let mut pixels = Vec::with_capacity(size * size * 3);
    for y in 0..size {
        for x in 0..size {
            let (mx, my) = (x * modules / size, y * modules / size);
            let inside = (2..width + 2).contains(&mx) && (2..width + 2).contains(&my);
            let on = inside && dark[(my - 2) * width + (mx - 2)];
            pixels.extend_from_slice(if on { &[0x21, 0x35, 0x2f] } else { &[0xff, 0xff, 0xff] });
        }
    }
    Some(pixels)
}

/// Everything the status screen shows, as JSON, for the Android app.
pub fn view(st: &St, snapshot: &Snapshot) -> Value {
    let address = st.cfg.network_url();
    let qr = address.as_ref().and_then(|url| qr_modules(&format!("{url}/?owner=1"))).map(|(width, dark)| {
        json!({"width": width, "modules": dark.iter().map(|&d| if d { '1' } else { '0' }).collect::<String>()})
    });
    let online = tunnel::view();
    json!({
        "restaurant": snapshot.restaurant,
        "address": address,
        "local_address": st.local_url,
        "no_address": NO_ADDRESS,
        "qr": qr,
        "dashboard": format!("http://127.0.0.1:{}/?owner=1", st.cfg.port),
        "devices": snapshot.devices_text(),
        "backup": snapshot.backup_text(),
        "data_folder": st.cfg.data_dir.display().to_string(),
        "online": online.address.map(|a| format!("{a}{}", snapshot.guest_path)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_get_short_names() {
        assert_eq!(device_name("Mozilla/5.0 (Linux; Android 14; SM-X200) AppleWebKit Chrome/120 Safari"), "Android tablet · Chrome");
        assert_eq!(device_name("Mozilla/5.0 (iPhone; CPU iPhone OS 17_0) Safari"), "iPhone · Safari");
    }

    #[test]
    fn qr_codes_fill_their_square() {
        let (width, dark) = qr_modules("http://192.168.1.20:8080/?owner=1").unwrap();
        assert_eq!(dark.len(), width * width);
        assert_eq!(qr_pixels("x", 50).unwrap().len(), 50 * 50 * 3);
    }
}
