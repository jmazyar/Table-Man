//! Using a TableMan that already runs on another computer of the restaurant. A second computer,
//! such as the till where guests pay, then needs no restaurant of its own: TableMan finds the one
//! on the network when it starts, and this small window opens its screens (Serving, Kitchen,
//! Checkout screen…) in the browser. Nothing is stored here but the choice, in this-computer.txt
//! in the data folder. Built with the `desktop` feature.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};

use fltk::{
    app, button, dialog,
    enums::{Align, FrameType, Shortcut},
    frame::Frame,
    group::Flex,
    image::PngImage,
    menu::{self, MenuFlag},
    prelude::*,
    window::Window,
};

use crate::{
    mdns::{self, Found},
    panel::{self, action, card, hex, set_text, text, ACCENT, ACCENT_SOFT, DANGER, DANGER_SOFT, INK, MUTED, PAGE},
};

/// Every screen a computer can open: its id (as in the web app), its name and its page.
pub const SCREENS: [(&str, &str, &str); 10] = [
    ("dashboard", "Dashboard", "/?owner=1#home"),
    ("floor", "Serving", "/?owner=1#floor"),
    ("kitchen", "Kitchen", "/?owner=1#kitchen"),
    ("orders", "Orders", "/?owner=1#orders"),
    ("reservations", "Bookings", "/?owner=1#reservations"),
    ("waitlist", "Waitlist", "/?owner=1#waitlist"),
    ("kitchen-display", "Kitchen display", "/?kitchen=1"),
    ("checkout-screen", "Checkout screen", "/?checkout=1"),
    ("kiosk-screen", "Self-order kiosk", "/?kiosk=1"),
    ("self-checkout", "Self-checkout", "/?kiosk=scan"),
];

/// The dashboard page where screens and other add-ons are turned on or off.
pub const ADDONS: &str = "/?owner=1#addons";

/// How long to listen for TableMans on the network.
const LOOK: Duration = Duration::from_secs(3);

/// The page of a screen, by its id.
pub fn screen_path(id: &str) -> Option<&'static str> {
    SCREENS.iter().find(|(screen, ..)| *screen == id).map(|(.., path)| *path)
}

/// What this computer does, kept in this-computer.txt in the data folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// Uses the TableMan of another computer.
    pub connect: Option<Found>,
    /// Runs its own TableMan, without asking again when another is found.
    pub here: bool,
    /// The screen opened when TableMan starts, by id; empty for none.
    pub open: String,
    /// Opens that screen full screen (see `panel::open_full_screen`).
    pub full: bool,
}

const FILE: &str = "this-computer.txt";

impl Choice {
    pub fn load(dir: &Path) -> Choice {
        Choice::parse(&fs::read_to_string(dir.join(FILE)).unwrap_or_default())
    }

    fn parse(text: &str) -> Choice {
        let mut choice = Choice::default();
        let (mut url, mut name) = (None, None);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim().to_string();
            match key.trim() {
                "connect" if value.starts_with("http://") || value.starts_with("https://") => url = Some(value),
                "name" => name = Some(value),
                "here" => choice.here = value == "yes",
                "open" if screen_path(&value).is_some() => choice.open = value,
                "full" => choice.full = value == "yes",
                _ => {}
            }
        }
        choice.connect = url.map(|url| Found { name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| "tableman".into()), url });
        choice
    }

    fn text(&self) -> String {
        let mut text = String::from("# What TableMan does on this computer; changed in the TableMan window.\n");
        if let Some(server) = &self.connect {
            text += &format!("connect={}\nname={}\n", server.url, server.name);
        }
        if self.here {
            text += "here=yes\n";
        }
        if !self.open.is_empty() {
            text += &format!("open={}\n", self.open);
        }
        if self.full {
            text += "full=yes\n";
        }
        text
    }

    pub fn save(&self, dir: &Path) {
        if let Err(error) = fs::create_dir_all(dir).and_then(|()| fs::write(dir.join(FILE), self.text())) {
            tracing::warn!("Could not save {FILE}: {error}");
        }
    }
}

/// How TableMan starts on this computer.
pub enum Start {
    /// Runs the restaurant here (the server and its control panel).
    Here,
    /// Uses the TableMan of another computer.
    Use(Found),
}

/// Decides how TableMan starts. A computer that already runs a restaurant keeps doing so; a new
/// one looks on the network first, and when another TableMan answers, asks whether to use it.
pub fn startup(dir: &Path) -> Start {
    let mut choice = Choice::load(dir);
    if let Some(server) = choice.connect.take() {
        return Start::Use(server);
    }
    let has_data = dir.join("tableman.db").exists() || std::env::var("DATABASE_URL").is_ok_and(|v| !v.trim().is_empty());
    if choice.here || has_data {
        return Start::Here;
    }
    panel::no_preference_files();
    let _app = app::App::default().with_scheme(app::Scheme::Gtk);
    let Some(server) = look_with_window().into_iter().next() else { return Start::Here };
    let question = format!(
        "TableMan is already running on this network, on {} ({}).\n\n\
         Use it from this computer: open its screens here, such as Serving to take payments, the kitchen or the dashboard. \
         Everything stays on that computer.\n\n\
         Or run a separate TableMan on this computer, with its own menu, tables and orders.",
        server.name, server.url
    );
    match dialog::choice2_default(&question, "Run a separate one here", &format!("Use {}", server.name), "") {
        Some(1) => {
            choice.connect = Some(server.clone());
            choice.save(dir);
            Start::Use(server)
        }
        Some(0) => {
            choice.here = true;
            choice.save(dir);
            Start::Here
        }
        _ => Start::Here,
    }
}

/// Looks for TableMans on the network, showing a small window meanwhile.
fn look_with_window() -> Vec<Found> {
    let mut window = Window::default().with_size(440, 110).with_label("TableMan").center_screen();
    window.set_color(hex(PAGE));
    let mut message = text("Looking for TableMan on this network…", 16, INK, false);
    message.set_align(Align::Center | Align::Inside | Align::Wrap);
    message.resize(0, 0, 440, 110);
    window.end();
    window.show();
    let receive = look();
    let found = loop {
        if app::wait_for(0.1).is_err() {
            break Vec::new();
        }
        match receive.try_recv() {
            Ok(found) => break found,
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => break Vec::new(),
        }
    };
    window.hide();
    found
}

/// Starts looking on a thread of its own; the answer arrives once.
pub fn look() -> mpsc::Receiver<Vec<Found>> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(mdns::find(LOOK));
    });
    receive
}

/// One TableMan of several, chosen from a menu under `widget`; the only one without asking.
pub fn pick(found: Vec<Found>, widget: &impl WidgetExt) -> Option<Found> {
    if found.len() < 2 {
        return found.into_iter().next();
    }
    // FLTK keeps a menu's labels for good, so they are made to last: a few short lines, and only
    // when someone chooses between several TableMans.
    let labels: Vec<&'static str> = found.iter().map(|f| &*Box::leak(format!("{}  ({})", f.name, f.url).into_boxed_str())).collect();
    let chosen = menu::MenuItem::new(&labels).popup(widget.x(), widget.y() + widget.h())?.label()?;
    let index = labels.iter().position(|label| *label == chosen)?;
    found.into_iter().nth(index)
}

/// The address and name of the TableMan running on this computer, so it is not offered as another one.
pub struct Own {
    pub network_url: Option<String>,
    pub name: Option<String>,
    pub port: u16,
}

impl Own {
    fn is(&self, found: &Found) -> bool {
        self.network_url.as_deref() == Some(found.url.as_str())
            || (self.name.as_deref() == Some(found.name.as_str()) && found.url.ends_with(&format!(":{}", self.port)))
    }
}

/// Fills the Screens menu of the control panel, for the TableMan running here at `base` (such as
/// http://localhost:8080): each screen, turning screens on or off, the screen opened at start, and
/// using another computer's TableMan instead (then `quit` closes this one).
pub fn screens_menu(menu: &mut menu::MenuButton, base: &str, dir: &Path, own: Own, quit: impl Fn() + Clone + 'static) {
    const AT_START: &str = "Open when TableMan starts";
    menu.clear();
    for (i, (_, label, path)) in SCREENS.into_iter().enumerate() {
        let url = format!("{base}{path}");
        let flag = if i + 1 == SCREENS.len() { MenuFlag::MenuDivider } else { MenuFlag::Normal };
        menu.add(label, Shortcut::None, flag, move |_| panel::open(&url));
    }
    let url = format!("{base}{ADDONS}");
    menu.add("Turn screens on or off…", Shortcut::None, MenuFlag::MenuDivider, move |_| panel::open(&url));
    let Choice { open: chosen, full, .. } = Choice::load(dir);
    for (i, (id, label)) in std::iter::once(("", "Nothing")).chain(SCREENS.iter().map(|(id, label, _)| (*id, *label))).enumerate() {
        let dir = dir.to_path_buf();
        let path = format!("{AT_START}/{label}");
        let flag = if i == SCREENS.len() { MenuFlag::Radio | MenuFlag::MenuDivider } else { MenuFlag::Radio };
        menu.add(&path, Shortcut::None, flag, move |_| {
            let mut choice = Choice::load(&dir);
            choice.open = id.to_string();
            choice.save(&dir);
        });
        if id == chosen {
            if let Some(mut item) = menu.find_item(&path) {
                item.set();
            }
        }
    }
    // Full screen: for a screen guests use, such as the kiosk or the checkout screen.
    let full_path = format!("{AT_START}/Full screen");
    let d = dir.to_path_buf();
    menu.add(&full_path, Shortcut::None, MenuFlag::Toggle, move |m| {
        let mut choice = Choice::load(&d);
        choice.full = m.find_item(&format!("{AT_START}/Full screen")).is_some_and(|item| item.value());
        choice.save(&d);
    });
    if full {
        if let Some(mut item) = menu.find_item(&full_path) {
            item.set();
        }
    }
    let dir = dir.to_path_buf();
    let own = Rc::new(own);
    menu.add("Use another TableMan on the network…", Shortcut::None, MenuFlag::Normal, move |m| {
        let receive = look();
        let (dir, own, quit, m) = (dir.clone(), own.clone(), quit.clone(), m.clone());
        app::add_timeout3(0.2, move |handle| match receive.try_recv() {
            Err(mpsc::TryRecvError::Empty) => app::repeat_timeout3(0.2, handle),
            result => {
                let found: Vec<Found> = result.unwrap_or_default().into_iter().filter(|f| !own.is(f)).collect();
                if found.is_empty() {
                    dialog::message_default("No other TableMan answered on this network. Check that the computer running it is on, and that both are on the same network.");
                    return;
                }
                let Some(server) = pick(found, &m) else { return };
                let question = format!(
                    "Use the TableMan on {} ({}) from this computer?\n\n\
                     TableMan on this computer stops, so tablets and guests using it here must use the other one. \
                     Its data stays in the data folder; \"Run TableMan here instead\" brings it back.",
                    server.name, server.url
                );
                if dialog::choice2_default(&question, "Cancel", &format!("Use {}", server.name), "") != Some(1) {
                    return;
                }
                let mut choice = Choice::load(&dir);
                choice.connect = Some(server);
                choice.here = false;
                choice.save(&dir);
                panel::relaunch();
                quit();
            }
        });
    });
}

/// The window of a computer that uses another computer's TableMan, until it is closed.
pub fn run(server: Found, dir: PathBuf) -> Result<(), FltkError> {
    panel::no_preference_files();
    let app = app::App::default().with_scheme(app::Scheme::Gtk);
    app::background(0xf7, 0xf8, 0xf3);
    app::set_visible_focus(false);
    let choice = Rc::new(RefCell::new(Choice::load(&dir)));
    let server = Arc::new(Mutex::new(server));
    let current = {
        let server = server.clone();
        move || server.lock().unwrap_or_else(|e| e.into_inner()).clone()
    };
    let first = current();

    let mut window = Window::default().with_size(780, 600).with_label("TableMan").center_screen();
    window.set_color(hex(PAGE));
    if let Ok(icon) = PngImage::from_data(panel::ICON_PNG) {
        window.set_icon(Some(icon));
    }
    window.size_range(700, 580, 0, 0);
    window.make_resizable(true);

    let mut page = Flex::default_fill().column();
    page.set_margin(26);
    page.set_pad(18);

    let mut header = Flex::default().row();
    let mut names = Flex::default().column();
    let title = text("TableMan", 30, INK, true);
    let using = text(&format!("Using the TableMan on {}", first.name), 15, MUTED, false);
    names.fixed(&title, 38);
    names.end();
    let mut status_column = Flex::default().column();
    Frame::default();
    let mut status = Frame::default().with_label("Connecting…");
    status.set_frame(FrameType::RFlatBox);
    status.set_color(hex(0xe0e9df));
    status.set_label_font(fltk::enums::Font::HelveticaBold);
    status.set_label_size(15);
    status.set_label_color(hex(INK));
    Frame::default();
    status_column.fixed(&status, 40);
    status_column.end();
    header.fixed(&status_column, 170);
    header.end();
    page.fixed(&header, 64);

    // The screens, opened in the browser
    let mut screens = card();
    let heading = text("SCREENS", 12, MUTED, true);
    let intro = text("Each opens in the browser on this computer. Sign in once; the browser remembers it.", 14, MUTED, false);
    screens.fixed(&heading, 18);
    screens.fixed(&intro, 24);
    // Five to a row, so the card keeps its height.
    for row_screens in SCREENS.chunks(5) {
        let mut row = Flex::default().row();
        row.set_pad(10);
        for (id, label, path) in row_screens {
            let mut b = action(label, *id == "floor" || *id == "checkout-screen");
            let (current, path) = (current.clone(), *path);
            b.set_callback(move |_| panel::open(&format!("{}{path}", current().url)));
        }
        row.end();
        screens.fixed(&row, 44);
    }
    let mut start_row = Flex::default().row();
    start_row.set_pad(10);
    let start_label = text("Open when TableMan starts:", 14, INK, false);
    let mut start_choice = menu::Choice::default();
    start_choice.add_choice(&std::iter::once("Nothing").chain(SCREENS.iter().map(|(_, label, _)| *label)).collect::<Vec<_>>().join("|"));
    let open_now = choice.borrow().open.clone();
    start_choice.set_value(SCREENS.iter().position(|(id, ..)| *id == open_now).map_or(0, |i| i as i32 + 1));
    let mut full_screen = button::CheckButton::default().with_label("Full screen");
    full_screen.set_label_size(14);
    full_screen.set_label_color(hex(INK));
    full_screen.set_selection_color(hex(ACCENT));
    full_screen.set_checked(choice.borrow().full);
    Frame::default();
    start_row.fixed(&start_label, 200);
    start_row.fixed(&start_choice, 200);
    start_row.fixed(&full_screen, 130);
    start_row.end();
    screens.fixed(&start_row, 32);
    let mut addons = Flex::default().row();
    let mut turn_on = action("Turn screens on or off…", false);
    Frame::default();
    addons.fixed(&turn_on, 220);
    addons.end();
    screens.fixed(&addons, 40);
    screens.end();
    page.fixed(&screens, 330);

    // This computer
    let mut here = card();
    let heading = text("THIS COMPUTER", 12, MUTED, true);
    let address = text(&format!("Connected to {}", first.url), 15, INK, false);
    let mut buttons = Flex::default().row();
    buttons.set_pad(10);
    let mut find = action("Find again", false);
    let mut run_here = action("Run TableMan here instead", false);
    Frame::default();
    buttons.fixed(&find, 130);
    buttons.fixed(&run_here, 240);
    buttons.end();
    let mut startup = button::CheckButton::default().with_label("Start TableMan when this computer starts");
    startup.set_label_size(15);
    startup.set_label_color(hex(INK));
    startup.set_selection_color(hex(ACCENT));
    startup.set_checked(panel::autostart::enabled());
    here.fixed(&heading, 18);
    here.fixed(&address, 24);
    here.fixed(&buttons, 44);
    here.fixed(&startup, 28);
    here.end();

    let mut note = text("Closing this window does not stop TableMan on the other computer.", 13, MUTED, false);
    note.set_align(Align::Left | Align::Inside | Align::Wrap);
    page.fixed(&note, 24);
    page.end();
    window.end();
    window.show();
    // Escape and similar keys do not close the window; only closing it does.
    window.set_callback(|w| {
        if app::event() == fltk::enums::Event::Close {
            w.hide();
        }
    });

    // Shows the other computer, after a search or when it moved to a new address.
    let show_server = {
        let (mut using, mut address) = (using.clone(), address.clone());
        move |server: &Found| {
            set_text(&mut using, &format!("Using the TableMan on {}", server.name));
            set_text(&mut address, &format!("Connected to {}", server.url));
        }
    };

    let (c, d) = (choice.clone(), dir.clone());
    start_choice.set_callback(move |menu| {
        let index = menu.value();
        c.borrow_mut().open = if index > 0 { SCREENS.get(index as usize - 1).map(|(id, ..)| id.to_string()).unwrap_or_default() } else { String::new() };
        c.borrow().save(&d);
    });
    let (c, d) = (choice.clone(), dir.clone());
    full_screen.set_callback(move |b| {
        c.borrow_mut().full = b.is_checked();
        c.borrow().save(&d);
    });
    let cur = current.clone();
    turn_on.set_callback(move |_| panel::open(&format!("{}{ADDONS}", cur().url)));
    startup.set_callback(|b| {
        if let Err(error) = panel::autostart::set(b.is_checked()) {
            tracing::warn!("Could not change starting with the computer: {error}");
            b.set_checked(!b.is_checked());
        }
    });
    let (c, d, s, show) = (choice.clone(), dir.clone(), server.clone(), show_server.clone());
    find.set_callback(move |b| {
        b.deactivate();
        b.set_label("Looking…");
        let receive = look();
        let (c, d, s, mut show, mut b) = (c.clone(), d.clone(), s.clone(), show.clone(), b.clone());
        app::add_timeout3(0.2, move |handle| match receive.try_recv() {
            Err(mpsc::TryRecvError::Empty) => app::repeat_timeout3(0.2, handle),
            result => {
                b.set_label("Find again");
                b.activate();
                let found = result.unwrap_or_default();
                if found.is_empty() {
                    dialog::message_default("No TableMan answered on this network. Check that the computer running it is on, and that both are on the same network.");
                    return;
                }
                if let Some(chosen) = pick(found, &b) {
                    *s.lock().unwrap_or_else(|e| e.into_inner()) = chosen.clone();
                    c.borrow_mut().connect = Some(chosen.clone());
                    c.borrow().save(&d);
                    show(&chosen);
                }
            }
        });
    });
    let (c, d, cur) = (choice.clone(), dir.clone(), current.clone());
    let mut w = window.clone();
    run_here.set_callback(move |_| {
        let question = format!(
            "Run a separate TableMan on this computer?\n\nIt starts empty, with its own menu, tables and orders, and this computer stops using the TableMan on {}. \
             To use it again later, choose \"Use another TableMan\" under Screens in the TableMan window.",
            cur().name
        );
        if dialog::choice2_default(&question, "Cancel", "Run TableMan here", "") != Some(1) {
            return;
        }
        let mut choice = c.borrow_mut();
        choice.connect = None;
        choice.here = true;
        choice.save(&d);
        panel::relaunch();
        w.hide();
    });

    // Checks the other computer every 10 seconds. When it does not answer, it may have a new
    // address from the router: it is looked for again by name.
    let (send, receive) = mpsc::channel::<(bool, Option<Found>)>();
    let s = server.clone();
    std::thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(5)).build() else { return };
        loop {
            let known = s.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let health = format!("{}/api/health", known.url);
            let up = runtime.block_on(async { client.get(&health).send().await.is_ok_and(|r| r.status().is_success()) });
            let message = if up {
                (true, None)
            } else {
                match mdns::find(LOOK).into_iter().find(|f| f.name == known.name && f.url != known.url) {
                    Some(moved) => {
                        *s.lock().unwrap_or_else(|e| e.into_inner()) = moved.clone();
                        (true, Some(moved))
                    }
                    None => (false, None),
                }
            };
            if send.send(message).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
    let (c, d, cur) = (choice.clone(), dir.clone(), current.clone());
    let mut opened = false;
    let mut show = show_server;
    app::add_timeout3(0.5, move |handle| {
        while let Ok((up, moved)) = receive.try_recv() {
            if let Some(moved) = moved {
                c.borrow_mut().connect = Some(moved.clone());
                c.borrow().save(&d);
                show(&moved);
            }
            status.set_label(if up { "●  Connected" } else { "●  Not reachable" });
            status.set_color(hex(if up { ACCENT_SOFT } else { DANGER_SOFT }));
            status.set_label_color(hex(if up { ACCENT } else { DANGER }));
            status.redraw();
            // The chosen screen opens once, when the other computer first answers.
            if up && !opened {
                opened = true;
                let choice = c.borrow();
                if let Some(path) = screen_path(&choice.open) {
                    panel::open_screen(&format!("{}{path}", cur().url), choice.full, &d);
                }
            }
        }
        app::repeat_timeout3(0.5, handle);
    });

    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_is_read_as_written() {
        let choice = Choice {
            connect: Some(Found { name: "till".into(), url: "http://192.168.1.20:8080".into() }),
            here: false,
            open: "checkout-screen".into(),
            full: true,
        };
        assert_eq!(Choice::parse(&choice.text()), choice);
        let here = Choice { connect: None, here: true, open: String::new(), full: false };
        assert_eq!(Choice::parse(&here.text()), here);
    }

    #[test]
    fn unknown_lines_and_screens_are_left_out() {
        let choice = Choice::parse("connect=ftp://x\nopen=nowhere\nother=1\n");
        assert_eq!(choice, Choice::default());
        assert_eq!(screen_path("floor"), Some("/?owner=1#floor"));
    }
}
