//! The control panel window on the computer that runs TableMan, drawn with FLTK. The server
//! runs on a background thread; this window shows its status, the address and QR code for
//! tablets, the connected devices, the data folder and backups. Built with the `desktop` feature.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    process::Command,
    rc::Rc,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};

use fltk::{
    app, button,
    dialog,
    enums::{Align, Color, ColorDepth, Event, Font, FrameType},
    frame::Frame,
    group::Flex,
    image::{PngImage, RgbImage},
    menu,
    prelude::*,
    window::Window,
};

use crate::{
    autobackup, remote,
    status::{self, Snapshot},
    tunnel::{self, Phase},
    Ready,
};

/// False when started with WINDOW=off or --no-window, for example as a background service.
pub fn wanted() -> bool {
    let off = std::env::var("WINDOW").is_ok_and(|v| matches!(v.to_ascii_lowercase().as_str(), "off" | "false" | "0"));
    !off && !std::env::args().any(|arg| arg == "--no-window")
}

// The web dashboard's colours.
pub(crate) const PAGE: u32 = 0xf7f8f3;
pub(crate) const CARD: u32 = 0xffffff;
pub(crate) const INK: u32 = 0x21352f;
pub(crate) const MUTED: u32 = 0x586c61;
pub(crate) const ACCENT: u32 = 0x245b45;
const ACCENT_DARK: u32 = 0x1b4535;
pub(crate) const ACCENT_SOFT: u32 = 0xe4eee1;
pub(crate) const DANGER: u32 = 0xa33c37;
pub(crate) const DANGER_SOFT: u32 = 0xf8e3e1;
const QR_SIZE: i32 = 170;
const RUST: u32 = 0xb7410e;
const FLTK: u32 = 0x2379f4;

/// The commit a published program was built from; none in builds made for testing.
const BUILD: Option<&str> = option_env!("TABLEMAN_BUILD");
/// The single published release, with its downloads and what changed.
const RELEASES: &str = "https://github.com/jmazyar/Table-Man/releases/latest";
/// The commit the published release was built from, as one line of text.
const LATEST_BUILD: &str = "https://github.com/jmazyar/Table-Man/releases/latest/download/latest.txt";

/// The app icon (drawn by docs/scripts/make_icons.py from the web app's icon).
pub(crate) const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// With a system tray (Windows, macOS) the panel hides there; elsewhere it minimises.
const HAS_TRAY: bool = cfg!(any(windows, target_os = "macos"));

pub(crate) fn hex(value: u32) -> Color {
    Color::from_hex(value)
}

/// FLTK reads "@" and "&" in labels as symbols and shortcuts; this shows them as typed.
fn plain(text: &str) -> String {
    text.replace('@', "@@").replace('&', "&&")
}

pub(crate) fn text(label: &str, size: i32, color: u32, bold: bool) -> Frame {
    let mut frame = Frame::default().with_label(&plain(label));
    frame.set_label_size(size);
    frame.set_label_color(hex(color));
    frame.set_label_font(if bold { Font::HelveticaBold } else { Font::Helvetica });
    frame.set_align(Align::Left | Align::Inside | Align::Wrap);
    frame
}

pub(crate) fn set_text(frame: &mut Frame, label: &str) {
    frame.set_label(&plain(label));
    frame.redraw();
}

pub(crate) fn card() -> Flex {
    let mut card = Flex::default().column();
    card.set_frame(FrameType::RFlatBox);
    card.set_color(hex(CARD));
    card.set_margin(20);
    card.set_pad(10);
    card
}

pub(crate) fn action(label: &str, primary: bool) -> button::Button {
    let mut b = button::Button::default().with_label(label);
    b.set_frame(FrameType::RFlatBox);
    b.set_down_frame(FrameType::RFlatBox);
    b.set_color(hex(if primary { ACCENT } else { ACCENT_SOFT }));
    b.set_selection_color(hex(if primary { ACCENT_DARK } else { 0xd3e2cf }));
    b.set_label_color(hex(if primary { CARD } else { INK }));
    b.set_label_font(Font::HelveticaBold);
    b.set_label_size(15);
    b.clear_visible_focus();
    b
}

/// A small coloured label that opens a website, like the badges on the project page.
fn badge(label: &str, color: u32, site: &'static str) -> button::Button {
    let mut b = button::Button::default().with_label(label);
    b.set_frame(FrameType::RFlatBox);
    b.set_down_frame(FrameType::RFlatBox);
    b.set_color(hex(color));
    b.set_selection_color(hex(color));
    b.set_label_color(hex(CARD));
    b.set_label_font(Font::HelveticaBold);
    b.set_label_size(12);
    b.set_tooltip(site);
    b.clear_visible_focus();
    b.set_callback(move |_| open(site));
    b
}

/// The commit the published release was built from. Run on its own thread: it waits for the
/// internet.
fn latest_version() -> Result<String, String> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let client = reqwest::Client::builder()
            .user_agent(concat!("TableMan/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        let response = client.get(LATEST_BUILD).send().await.map_err(|e| e.without_url().to_string())?;
        let text = if response.status().is_success() { response.text().await.map_err(|e| e.without_url().to_string())? } else { String::new() };
        let build = text.trim().to_string();
        let is_commit = build.len() == 40 && build.bytes().all(|b| b.is_ascii_hexdigit());
        if is_commit { Ok(build) } else { Err("no published TableMan found".to_string()) }
    })
}

/// What to tell after a check, and whether a newer TableMan is out. There is one release, always
/// the newest, so any other commit than the published one is older.
fn update_text(current: Option<&str>, latest: Result<String, String>) -> (String, bool) {
    match (latest, current.filter(|v| !v.is_empty())) {
        (Err(error), _) => (format!("Could not check for updates ({error}). Is this computer online?"), false),
        (Ok(latest), Some(current)) if latest == current => ("You have the latest TableMan.".to_string(), false),
        (Ok(_), Some(_)) => ("A newer TableMan is out. The install guide shows how to update.".to_string(), true),
        (Ok(_), None) => ("This copy is a test build, not the published TableMan.".to_string(), true),
    }
}

/// By default FLTK reads and may create preference files in the user's and system's settings
/// folders (fltk.org in AppData on Windows). TableMan keeps nothing outside its data folder, so
/// all preference file access is turned off before anything else uses FLTK.
pub(crate) fn no_preference_files() {
    // SAFETY: sets one static flag in FLTK; called on the main thread before FLTK starts.
    unsafe { fltk_sys::prefs::Fl_Preferences_set_file_access(0) };
}

/// Starts TableMan again, as a new program, so it can start the other way (see remote.rs). The
/// caller then closes this one.
pub(crate) fn relaunch() {
    let started = std::env::current_exe().and_then(|program| Command::new(program).args(std::env::args().skip(1)).spawn());
    if let Err(error) = started {
        tracing::warn!("Could not start TableMan again: {error}");
        dialog::alert_default("TableMan could not start again by itself. Start it again from its icon.");
    }
}

/// When TableMan cannot write next to the program, says so and lets the person choose a folder for
/// the data. None: they chose to quit.
pub fn choose_data_folder(blocked: &std::path::Path) -> Option<std::path::PathBuf> {
    // FLTK's own folder chooser then keeps no favourites or history anywhere.
    no_preference_files();
    let _app = app::App::default().with_scheme(app::Scheme::Gtk);
    let mut message = crate::config::blocked_message(blocked);
    loop {
        if dialog::choice2_default(&message, "Quit", "Choose a folder…", "") != Some(1) {
            return None;
        }
        let folder = dialog::dir_chooser("Folder for TableMan's data", "", false)?;
        let folder = std::path::PathBuf::from(folder);
        if crate::config::usable(&folder) {
            return Some(folder);
        }
        message = format!("TableMan cannot write to {} either. Choose another folder, such as one in your Documents.", folder.display());
    }
}

/// Shows the panel until it is closed. `started` receives the running server, or why it failed.
pub fn run(started: mpsc::Receiver<Result<Ready, String>>) -> Result<(), FltkError> {
    no_preference_files();
    let app = app::App::default().with_scheme(app::Scheme::Gtk);
    app::background(0xf7, 0xf8, 0xf3);
    app::set_visible_focus(false);

    let mut window = Window::default().with_size(1000, 760).with_label("TableMan").center_screen();
    window.set_color(hex(PAGE));
    if let Ok(icon) = PngImage::from_data(ICON_PNG) {
        window.set_icon(Some(icon));
    }
    window.size_range(860, 724, 0, 0);
    window.make_resizable(true);

    let mut page = Flex::default_fill().column();
    page.set_margin(26);
    page.set_pad(18);

    // Name, status and hiding the window
    let mut header = Flex::default().row();
    header.set_pad(10);
    let mut names = Flex::default().column();
    let title = text("TableMan", 30, INK, true);
    let mut restaurant = text("", 15, MUTED, false);
    names.fixed(&title, 38);
    names.end();
    // The status badge and the hide button, the same size, centred in the header's height.
    let mut badges_column = Flex::default().column();
    Frame::default();
    let mut badges = Flex::default().row();
    badges.set_pad(10);
    let mut status = Frame::default().with_label("Starting…");
    status.set_frame(FrameType::RFlatBox);
    status.set_color(hex(0xe0e9df));
    status.set_label_font(Font::HelveticaBold);
    status.set_label_size(15);
    status.set_label_color(hex(INK));
    let mut hide = action(if HAS_TRAY { "Hide to tray" } else { "Minimise" }, false);
    badges.fixed(&status, 150);
    badges.fixed(&hide, 150);
    badges.end();
    Frame::default();
    badges_column.fixed(&badges, 40);
    badges_column.end();
    header.fixed(&badges_column, 310);
    header.end();
    page.fixed(&header, 64);

    // Why TableMan could not start (hidden while all is well)
    let mut problem_card = card();
    let problem_title = text("TableMan could not start", 22, DANGER, true);
    let mut problem = text("", 15, INK, false);
    let hint = text("The install guide's troubleshooting table covers the usual causes. Details are in tableman.log in the data folder.", 14, MUTED, false);
    problem_card.fixed(&problem_title, 34);
    problem_card.fixed(&hint, 44);
    problem_card.end();
    problem_card.hide();

    // Tablets and phones, and the devices connected
    let mut middle = Flex::default().row();
    middle.set_pad(18);
    let mut connect = card();
    let heading = text("TABLETS AND PHONES", 12, MUTED, true);
    connect.fixed(&heading, 18);
    let mut row = Flex::default().row();
    row.set_pad(20);
    let mut qr = Frame::default();
    row.fixed(&qr, QR_SIZE);
    let mut lines = Flex::default().column();
    let intro = text("On the same Wi-Fi, scan this code with the camera, or open:", 15, MUTED, false);
    let mut address = text("", 24, ACCENT, true);
    let mut local = text("", 14, MUTED, false);
    let outro = text("Then sign in, and add TableMan to the home screen.", 14, MUTED, false);
    lines.fixed(&intro, 44);
    lines.fixed(&address, 64);
    lines.fixed(&outro, 40);
    lines.end();
    row.end();
    connect.fixed(&row, QR_SIZE);
    let mut no_address = text("", 15, INK, false);
    connect.end();

    let mut devices_card = card();
    let heading = text("CONNECTED DEVICES", 12, MUTED, true);
    devices_card.fixed(&heading, 18);
    let mut devices = text("", 14, INK, false);
    devices.set_align(Align::TopLeft | Align::Inside | Align::Wrap);
    devices_card.end();
    middle.fixed(&devices_card, 300);
    middle.end();

    // Data, backups and starting with the computer; guests outside the restaurant
    let mut bottom = Flex::default().row();
    bottom.set_pad(18);
    let mut data = card();
    let heading = text("YOUR DATA", 12, MUTED, true);
    let mut folder = text("", 14, INK, false);
    let mut note = text("", 14, MUTED, false);
    let mut buttons = Flex::default().row();
    buttons.set_pad(10);
    let mut backup = action("Back up now", false);
    let mut open_folder = action("Data folder", false);
    let mut open_log = action("Log", false);
    Frame::default();
    buttons.fixed(&backup, 140);
    buttons.fixed(&open_folder, 130);
    buttons.fixed(&open_log, 80);
    buttons.end();
    let mut startup = button::CheckButton::default().with_label("Start TableMan when this computer starts");
    startup.set_label_size(15);
    startup.set_label_color(hex(INK));
    startup.set_selection_color(hex(ACCENT));
    startup.set_checked(autostart::enabled());
    data.fixed(&heading, 18);
    data.fixed(&folder, 40);
    data.fixed(&note, 40);
    data.fixed(&buttons, 44);
    data.fixed(&startup, 28);
    data.end();

    let mut online = card();
    let heading = text("GUESTS OUTSIDE THE RESTAURANT", 12, MUTED, true);
    let mut online_status = text("", 14, INK, false);
    let mut online_address = text("", 16, ACCENT, true);
    let mut online_buttons = Flex::default().row();
    online_buttons.set_pad(10);
    let mut online_switch = action("Go online", true);
    let mut copy_link = action("Copy link", false);
    let mut own_domain = action("Own address…", false);
    Frame::default();
    online_buttons.fixed(&online_switch, 130);
    online_buttons.fixed(&copy_link, 110);
    online_buttons.fixed(&own_domain, 130);
    online_buttons.end();
    let mut free = text("", 12, MUTED, false);
    online.fixed(&heading, 18);
    online.fixed(&online_status, 44);
    online.fixed(&online_address, 24);
    online.fixed(&online_buttons, 44);
    online.fixed(&free, 20);
    online.end();
    bottom.fixed(&online, 440);
    bottom.end();
    page.fixed(&bottom, 250);

    let mut footer = Flex::default().row();
    let mut dashboard = action("Open dashboard", true);
    // Every screen (Serving, Kitchen, Checkout screen…), which opens at start, and using the
    // TableMan of another computer; filled once TableMan is running.
    let mut screens = menu::MenuButton::default().with_label("Screens");
    screens.set_frame(FrameType::RFlatBox);
    screens.set_down_frame(FrameType::RFlatBox);
    screens.set_color(hex(ACCENT_SOFT));
    screens.set_selection_color(hex(0xd3e2cf));
    screens.set_label_color(hex(INK));
    screens.set_label_font(Font::HelveticaBold);
    screens.set_label_size(15);
    screens.set_text_size(15);
    screens.clear_visible_focus();
    let mut updates = action("Check for updates", false);
    footer.set_pad(14);
    let mut footer_note = text("Keep this window open during service.", 13, MUTED, false);
    // The credit, with badges that open the sites of the language and toolkit TableMan is made with.
    let mut credit = Flex::default().column();
    let mut by = text("Made by Javad Mazyar with", 12, MUTED, false);
    by.set_align(Align::Right | Align::Inside);
    let mut made_with = Flex::default().row();
    made_with.set_pad(6);
    Frame::default();
    let rust = badge("Rust", RUST, "https://www.rust-lang.org");
    let toolkit = badge("FLTK", FLTK, "https://www.fltk.org");
    made_with.fixed(&rust, 56);
    made_with.fixed(&toolkit, 56);
    made_with.end();
    credit.fixed(&by, 20);
    credit.end();
    footer.fixed(&dashboard, 170);
    footer.fixed(&screens, 120);
    footer.fixed(&updates, 170);
    footer.fixed(&credit, 190);
    footer.end();
    page.fixed(&footer, 48);
    page.end();
    window.end();
    window.show();
    backup.deactivate();
    dashboard.deactivate();
    screens.deactivate();
    online_switch.deactivate();
    copy_link.deactivate();
    own_domain.deactivate();

    let ready: Rc<RefCell<Option<Ready>>> = Rc::new(RefCell::new(None));
    let snapshot = Arc::new(Mutex::new(Snapshot::default()));
    let data_dir: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));

    let r = ready.clone();
    dashboard.set_callback(move |_| {
        if let Some(ready) = r.borrow().as_ref() {
            open(&ready.dashboard);
        }
    });
    let d = data_dir.clone();
    open_folder.set_callback(move |_| {
        if let Some(dir) = d.borrow().as_ref() {
            open(&dir.to_string_lossy());
        }
    });
    let d = data_dir.clone();
    open_log.set_callback(move |_| {
        if let Some(dir) = d.borrow().as_ref() {
            open(&dir.join("tableman.log").to_string_lossy());
        }
    });
    let (r, s) = (ready.clone(), snapshot.clone());
    backup.set_callback(move |_| {
        let Some((state, handle)) = r.borrow().as_ref().map(|ready| (ready.state.clone(), ready.handle.clone())) else { return };
        let s = s.clone();
        let say = Snapshot::say;
        say(s.as_ref(), "Backing up…".into());
        handle.spawn(async move {
            let text = match autobackup::backup_now(&state).await {
                Ok(path) => format!("Backup saved: {}", path.display()),
                Err(error) => error,
            };
            say(s.as_ref(), text);
        });
    });
    online_switch.set_callback(|_| {
        if tunnel::view().phase == Phase::Off {
            tunnel::go_online();
        } else {
            tunnel::go_offline();
        }
    });
    let s = snapshot.clone();
    copy_link.set_callback(move |b| {
        let Some(address) = tunnel::address() else { return };
        let path = s.lock().unwrap_or_else(|e| e.into_inner()).guest_path.clone();
        app::copy(&format!("{address}{path}"));
        b.set_label("Copied");
        let mut b = b.clone();
        app::add_timeout3(2.0, move |_| b.set_label("Copy link"));
    });
    let r = ready.clone();
    own_domain.set_callback(move |_| {
        // Where an address set up elsewhere must lead: this computer on the network, or this
        // program for a tunnel program on this computer.
        let network = r.borrow().as_ref().and_then(|ready| ready.state.cfg.network_url());
        ask_own_address(network);
    });
    // Checks for a newer TableMan; once one is found, the button opens the download page.
    let newer = Rc::new(Cell::new(false));
    updates.set_callback(move |b| {
        if newer.get() {
            open(RELEASES);
            return;
        }
        b.deactivate();
        set_text(&mut footer_note, "Looking for a new version…");
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(latest_version());
        });
        let (mut b, mut note, newer) = (b.clone(), footer_note.clone(), newer.clone());
        app::add_timeout3(0.2, move |handle| match receive.try_recv() {
            Err(mpsc::TryRecvError::Empty) => app::repeat_timeout3(0.2, handle),
            result => {
                let latest = result.unwrap_or_else(|_| Err("stopped".into()));
                let (message, offer) = update_text(BUILD, latest);
                set_text(&mut note, &message);
                if offer {
                    b.set_label("Get the new one");
                }
                newer.set(offer);
                b.activate();
                b.redraw();
            }
        });
    });
    startup.set_callback(|b| {
        if let Err(error) = autostart::set(b.is_checked()) {
            tracing::warn!("Could not change starting with the computer: {error}");
            b.set_checked(!b.is_checked());
        }
    });
    hide.set_callback({
        let mut window = window.clone();
        move |_| if HAS_TRAY { window.hide() } else { window.iconize() }
    });
    // Closing stops TableMan for every device, so it asks first.
    let quitting = Rc::new(Cell::new(false));
    let (r, q) = (ready.clone(), quitting.clone());
    window.set_callback(move |w| {
        if app::event() != Event::Close {
            return; // Escape and similar keys do not close the panel
        }
        if r.borrow().is_none() {
            q.set(true);
            return;
        }
        match confirm_close(true) {
            Closing::Close => q.set(true),
            Closing::Hide if HAS_TRAY => w.hide(),
            Closing::Hide => w.iconize(),
            Closing::Keep => {}
        }
    });
    let ready_for_tray = ready.clone();
    let quit = {
        let q = quitting.clone();
        move || q.set(true)
    };

    // Picks up the server once it is listening, then copies the latest snapshot into the window.
    app::add_timeout3(0.3, move |handle| {
        if ready.borrow().is_none() {
            match started.try_recv() {
                Ok(Ok(server)) => {
                    let st = server.state.clone();
                    status.set_label("●  Running");
                    status.set_color(hex(ACCENT_SOFT));
                    status.set_label_color(hex(ACCENT));
                    status.redraw();
                    backup.activate();
                    dashboard.activate();
                    // The screens, and the one chosen to open when TableMan starts.
                    let base = format!("http://localhost:{}", st.cfg.port);
                    let own = remote::Own { network_url: st.cfg.network_url(), name: st.cfg.local_name.clone(), port: st.cfg.port };
                    remote::screens_menu(&mut screens, &base, &st.cfg.data_dir, own, quit.clone());
                    screens.activate();
                    let choice = remote::Choice::load(&st.cfg.data_dir);
                    if let Some(path) = remote::screen_path(&choice.open) {
                        open_screen(&format!("{base}{path}"), choice.full, &st.cfg.data_dir);
                    }
                    online_switch.activate();
                    own_domain.activate();
                    set_text(&mut folder, &format!("Data folder: {}", st.cfg.data_dir.display()));
                    *data_dir.borrow_mut() = Some(st.cfg.data_dir.clone());
                    match st.cfg.network_url() {
                        Some(url) => {
                            set_text(&mut address, &url);
                            if let Some(local_url) = &st.local_url {
                                set_text(&mut local, &format!("or {local_url} on iPhones, iPads, Macs and Windows"));
                            }
                            if let Some(pixels) = status::qr_pixels(&format!("{url}/?owner=1"), QR_SIZE as usize) {
                                if let Ok(image) = RgbImage::new(&pixels, QR_SIZE, QR_SIZE, ColorDepth::Rgb8) {
                                    qr.set_image(Some(image));
                                    qr.redraw();
                                }
                            }
                            no_address.hide();
                        }
                        None => {
                            set_text(&mut no_address, status::NO_ADDRESS);
                            row.hide();
                        }
                    }
                    connect.layout();
                    server.handle.spawn(status::watch(st, snapshot.clone()));
                    *ready.borrow_mut() = Some(server);
                }
                Ok(Err(text)) => {
                    status.set_label("●  Not running");
                    status.set_color(hex(DANGER_SOFT));
                    status.set_label_color(hex(DANGER));
                    status.redraw();
                    set_text(&mut problem, &text);
                    middle.hide();
                    problem_card.show();
                    if let Some(dir) = crate::config::Config::data_dir_hint() {
                        set_text(&mut folder, &format!("Data folder: {}", dir.display()));
                        *data_dir.borrow_mut() = Some(dir);
                    }
                    page.layout();
                    return; // nothing more to wait for
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        } else {
            let snapshot = snapshot.lock().unwrap_or_else(|e| e.into_inner());
            set_text(&mut restaurant, &snapshot.restaurant);
            set_text(&mut note, snapshot.backup_text());
            set_text(&mut devices, &snapshot.devices_text());

            let view = tunnel::view();
            let (state, shown) = match view.phase {
                Phase::Off => (
                    match &view.own_domain {
                        Some(_) => "Off. Go online to take orders at your own address from anywhere.".to_string(),
                        None => "Off. Guests on your Wi-Fi can already scan the table codes, order and pay. Go online to take orders from anywhere too.".to_string(),
                    },
                    view.own_domain.clone().unwrap_or_default(),
                ),
                Phase::Online => (view.message.clone(), view.address.as_ref().map(|a| format!("{a}{}", snapshot.guest_path)).unwrap_or_default()),
                Phase::Working | Phase::Problem => (view.message.clone(), String::new()),
            };
            set_text(&mut online_status, &state);
            set_text(&mut free, match (&view.own_domain, view.elsewhere) {
                (Some(_), true) => "Through your own setup: TableMan runs nothing extra for it.",
                (Some(_), false) => "Through your Cloudflare account.",
                (None, _) => "Free, through Cloudflare. Nothing to install or set up.",
            });
            online_status.set_label_color(hex(if view.phase == Phase::Problem { DANGER } else { INK }));
            set_text(&mut online_address, &shown);
            let label = if view.phase == Phase::Off { "Go online" } else { "Go offline" };
            if online_switch.label() != label {
                online_switch.set_label(label);
                online_switch.redraw();
            }
            if view.phase == Phase::Online { copy_link.activate() } else { copy_link.deactivate() }
        }
        app::repeat_timeout3(0.5, handle);
    });

    // FLTK's own loop ends when no window is shown; this one keeps going while the panel is
    // hidden in the tray, until TableMan is closed.
    #[cfg(any(windows, target_os = "macos"))]
    let tray = tray::Tray::new();
    while !quitting.get() {
        app::wait_for(0.1)?;
        #[cfg(any(windows, target_os = "macos"))]
        match tray.as_ref().and_then(tray::Tray::action) {
            Some(tray::Action::Show) => {
                window.show();
            }
            Some(tray::Action::Dashboard) => {
                if let Some(ready) = ready_for_tray.borrow().as_ref() {
                    open(&ready.dashboard);
                }
            }
            Some(tray::Action::Quit) => {
                if confirm_close(false) == Closing::Close {
                    quitting.set(true);
                }
            }
            None => {}
        }
    }
    let _ = (&ready_for_tray, app);
    Ok(())
}

/// Sets or removes the owner's own domain for the tunnel (see the guide "Guests outside the restaurant").
/// A lasting address for guests outside: through a Cloudflare account, or one the restaurant
/// already set up another way.
fn ask_own_address(network: Option<String>) {
    let view = tunnel::view();
    let intro = match &view.own_domain {
        Some(address) => format!("Guests outside the restaurant reach TableMan at {address}.\n\nHow should they reach it from now on?"),
        None => "A lasting address, such as order.your-restaurant.com, to print on menus and show on Google.\n\nHow do guests reach this computer?".to_string(),
    };
    match dialog::choice2_default(&intro, "Cancel", "Cloudflare tunnel", "Something else") {
        Some(1) => ask_own_domain(view.own_domain.filter(|_| !view.elsewhere)),
        Some(2) => ask_elsewhere(view.own_domain.filter(|_| view.elsewhere), network),
        _ => {}
    }
}

/// An address the restaurant made reach this computer without Cloudflare.
fn ask_elsewhere(current: Option<String>, network: Option<String>) {
    let target = match (network, tunnel::origin()) {
        (Some(network), Some(origin)) => format!("{network} (or {origin} for a tunnel program on this computer)"),
        (network, origin) => network.or(origin).unwrap_or_else(|| "this computer".into()),
    };
    let intro = format!(
        "Your own address, already leading to this computer: through another tunnel service (such as ngrok or Tailscale Funnel), or your router with a free subdomain (such as DuckDNS) and a proxy for https.\n\nPoint it at {target}.\n\nThe address, starting with https://{}:",
        if current.is_some() { " (leave it empty to use a free quick link instead)" } else { "" }
    );
    let Some(address) = dialog::input_default(&intro, current.as_deref().unwrap_or("")) else { return };
    let address = address.trim();
    if address.is_empty() {
        if current.is_some() {
            let _ = tunnel::set_elsewhere(None);
        }
        return;
    }
    if let Err(error) = tunnel::set_elsewhere(Some(address.to_string())) {
        dialog::alert_default(&error);
    }
}

fn ask_own_domain(current: Option<String>) {
    let intro = match &current {
        Some(address) => format!("Your own address is {address}.\n\nTo change it, paste a new tunnel token from Cloudflare. Leave it empty to use a free quick link instead."),
        None => "Use your own address, such as order.your-restaurant.com, with a free Cloudflare account. The guide \"Guests outside the restaurant\" on the TableMan website shows how.\n\nPaste the tunnel token from Cloudflare:".to_string(),
    };
    let Some(token) = dialog::password_default(&intro, "") else { return };
    if token.trim().is_empty() {
        if current.is_some() {
            let _ = tunnel::set_own_domain(None);
        }
        return;
    }
    let Some(address) = dialog::input_default("The address you gave the tunnel in Cloudflare, such as order.your-restaurant.com:", current.as_deref().unwrap_or("")) else { return };
    if let Err(error) = tunnel::set_own_domain(Some((token, address))) {
        dialog::alert_default(&error);
    }
}

/// What to do when someone closes the window.
#[derive(PartialEq)]
enum Closing {
    Keep,
    Hide,
    Close,
}

/// Asks before closing: closing stops TableMan for every device. With `offer_hide`, it also offers
/// to hide the window to the tray (or minimise it), which keeps TableMan running.
fn confirm_close(offer_hide: bool) -> Closing {
    let hide = if !offer_hide { "" } else if HAS_TRAY { "Hide to tray" } else { "Minimise" };
    let text = if offer_hide {
        "Close TableMan?\n\nWhile TableMan is closed, tablets, phones and guests cannot use it. \
         To keep it running out of the way, hide the window instead."
    } else {
        "Close TableMan?\n\nWhile TableMan is closed, tablets, phones and guests cannot use it."
    };
    match dialog::choice2_default(text, "Keep running", "Close TableMan", hide) {
        Some(1) => Closing::Close,
        Some(2) => Closing::Hide,
        _ => Closing::Keep,
    }
}

/// The TableMan icon in the Windows notification area or the macOS menu bar.
#[cfg(any(windows, target_os = "macos"))]
mod tray {
    use tray_icon::{
        menu::{Menu, MenuEvent, MenuId, MenuItem},
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    pub enum Action {
        Show,
        Dashboard,
        Quit,
    }

    pub struct Tray {
        _icon: TrayIcon,
        show: MenuId,
        dashboard: MenuId,
        quit: MenuId,
    }

    impl Tray {
        pub fn new() -> Option<Tray> {
            let image = image::load_from_memory(super::ICON_PNG).ok()?.to_rgba8();
            let (width, height) = image.dimensions();
            let icon = Icon::from_rgba(image.into_raw(), width, height).ok()?;
            let menu = Menu::new();
            let show = MenuItem::new("Show TableMan", true, None);
            let dashboard = MenuItem::new("Open dashboard", true, None);
            let quit = MenuItem::new("Close TableMan", true, None);
            menu.append(&show).ok()?;
            menu.append(&dashboard).ok()?;
            menu.append(&quit).ok()?;
            let tray = TrayIconBuilder::new()
                .with_tooltip("TableMan is running")
                .with_icon(icon)
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build();
            match tray {
                Ok(tray) => Some(Tray { _icon: tray, show: show.id().clone(), dashboard: dashboard.id().clone(), quit: quit.id().clone() }),
                Err(error) => {
                    tracing::warn!("No tray icon: {error}");
                    None
                }
            }
        }

        /// What the person chose in the tray since the last call, if anything.
        pub fn action(&self) -> Option<Action> {
            if let Ok(event) = MenuEvent::receiver().try_recv() {
                let id = event.id();
                return if *id == self.show {
                    Some(Action::Show)
                } else if *id == self.dashboard {
                    Some(Action::Dashboard)
                } else if *id == self.quit {
                    Some(Action::Quit)
                } else {
                    None
                };
            }
            match TrayIconEvent::receiver().try_recv() {
                Ok(TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. })
                | Ok(TrayIconEvent::DoubleClick { button: MouseButton::Left, .. }) => Some(Action::Show),
                _ => None,
            }
        }
    }
}

/// Opens a web address, folder or file with the computer's own program for it.
pub(crate) fn open(target: &str) {
    let result = if cfg!(windows) {
        hidden(Command::new("cmd").args(["/C", "start", "", target])).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(target).spawn()
    } else {
        Command::new("xdg-open").arg(target).spawn()
    };
    if let Err(error) = result {
        tracing::warn!("Could not open {target}: {error}");
    }
}

/// Opens a screen: full screen, or in the usual browser.
pub(crate) fn open_screen(url: &str, full: bool, data_dir: &std::path::Path) {
    if full {
        open_full_screen(url, data_dir);
    } else {
        open(url);
    }
}

/// Opens a screen full screen, with no browser bar, the way a kiosk or checkout screen should
/// look: in Edge, Chrome or Chromium in kiosk mode. It uses a browser profile of its own in the
/// data folder ("browser"), so it opens full screen even when that browser is already open, and
/// keeps its sign-in there. Alt+F4 (Cmd+Q on a Mac) closes it. Without one of those browsers, the
/// screen opens in the usual browser.
pub(crate) fn open_full_screen(url: &str, data_dir: &std::path::Path) {
    let Some(browser) = chromium() else {
        open(url);
        return;
    };
    let profile = data_dir.join("browser");
    let started = Command::new(&browser)
        .arg("--kiosk")
        .arg("--edge-kiosk-type=fullscreen")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check", "--disable-session-crashed-bubble"])
        .arg(url)
        .spawn();
    if let Err(error) = started {
        tracing::warn!("Could not open {} full screen ({error}); opening it in the usual browser.", browser.display());
        open(url);
    }
}

/// Edge, Chrome or Chromium, where they are usually installed; Edge comes with Windows.
fn chromium() -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = if cfg!(windows) {
        let roots = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].iter().filter_map(|name| std::env::var_os(name)).map(PathBuf::from).collect::<Vec<_>>();
        let programs = [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe", r"Chromium\Application\chrome.exe"];
        programs.iter().flat_map(|program| roots.iter().map(move |root| root.join(program))).collect()
    } else if cfg!(target_os = "macos") {
        ["Google Chrome", "Microsoft Edge", "Chromium"].iter().map(|name| PathBuf::from(format!("/Applications/{name}.app/Contents/MacOS/{name}"))).collect()
    } else {
        let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge"];
        let path = std::env::var_os("PATH").unwrap_or_default();
        names.iter().flat_map(|name| std::env::split_paths(&path).map(move |dir| dir.join(name))).collect()
    };
    candidates.into_iter().find(|path| path.is_file())
}

/// On Windows, runs a helper command without flashing a console window.
fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

/// Starting TableMan when the user signs in to the computer.
pub(crate) mod autostart {
    use super::*;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

    fn program() -> Result<PathBuf, String> {
        std::env::current_exe().map_err(|e| e.to_string())
    }

    fn entry() -> Option<PathBuf> {
        if cfg!(target_os = "macos") {
            dirs::home_dir().map(|home| home.join("Library/LaunchAgents/app.tableman.plist"))
        } else {
            dirs::config_dir().map(|config| config.join("autostart/tableman.desktop"))
        }
    }

    pub fn enabled() -> bool {
        if cfg!(windows) {
            return hidden(Command::new("reg").args(["query", RUN_KEY, "/v", "TableMan"])).output().is_ok_and(|out| out.status.success());
        }
        entry().is_some_and(|path| path.exists())
    }

    pub fn set(on: bool) -> Result<(), String> {
        let program = program()?;
        if cfg!(windows) {
            let mut command = Command::new("reg");
            if on {
                command.args(["add", RUN_KEY, "/v", "TableMan", "/t", "REG_SZ", "/f", "/d", &format!("\"{}\"", program.display())]);
            } else {
                command.args(["delete", RUN_KEY, "/v", "TableMan", "/f"]);
            }
            let status = hidden(&mut command).status().map_err(|e| e.to_string())?;
            return if status.success() { Ok(()) } else { Err("the Windows registry refused the change".into()) };
        }
        let path = entry().ok_or("no settings folder")?;
        if !on {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let program = program.display().to_string();
        let text = if cfg!(target_os = "macos") {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\"><dict><key>Label</key><string>app.tableman</string>\
                 <key>ProgramArguments</key><array><string>{}</string></array><key>RunAtLoad</key><true/></dict></plist>\n",
                program.replace('&', "&amp;").replace('<', "&lt;")
            )
        } else {
            format!("[Desktop Entry]\nType=Application\nName=TableMan\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n", program.replace('"', "\\\""))
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, text).map_err(|e| e.to_string())
    }
}
