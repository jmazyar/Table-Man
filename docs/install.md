---
title: Install TableMan
description: Download TableMan, start it on a computer in your restaurant and connect tablets, phones and the kitchen screen.
---

# Install TableMan

TableMan is a single program. You start it on one computer, and every other device opens it in a web browser. This guide takes about ten minutes.

> **Want to look around first?** The [online demo](demo/) runs in your browser with sample data. Nothing is installed.

## What you need

- **One computer that stays on during service.** Windows 10 or 11, a Mac (2017 or newer), or a 64-bit Linux PC. It does not need to be powerful: an old office PC or laptop is fine. An Android tablet (Android 8 or newer) that stays plugged in works too.
- **A Wi-Fi network** that the computer, your tablets and phones share. Guests who order from their table need to be on it too, usually through your guest Wi-Fi (see [Guest Wi-Fi](#guest-wi-fi) below).
- **Any tablets or phones** for staff, and optionally a screen in the kitchen. They only need a web browser.

## 1. Download {#download}

Download the file for the computer, or Android tablet, that will run TableMan. Opened on that computer, this button picks the right one:

<p class="buttons"><a class="button" href="#download" data-download>Download TableMan</a></p>

Or choose it yourself. The links always give the newest TableMan.

| Computer or tablet | File |
| --- | --- |
| Windows (Intel or AMD processor, most PCs) | [tableman-windows-x64.exe](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-windows-x64.exe) |
| Windows on ARM (such as Snapdragon laptops) | [tableman-windows-arm64.exe](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-windows-arm64.exe) |
| Mac (Apple silicon or Intel) | [tableman-macos.zip](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-macos.zip) |
| Linux PC (Intel or AMD processor) | [tableman-linux-x64](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-linux-x64) |
| Linux on ARM with a screen, such as a Raspberry Pi | [tableman-linux-arm64](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-linux-arm64) |
| Linux server without a screen | [tableman-linux-x64-server](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-linux-x64-server) |
| Linux ARM server without a screen | [tableman-linux-arm64-server](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-linux-arm64-server) |
| Android tablet or phone (Android 8 or newer) | [tableman-android.apk](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-android.apk) |

On Windows, **Settings → System → About** shows "ARM-based processor" for Windows on ARM. A Raspberry Pi needs the 64-bit Raspberry Pi OS; a Pi 4 or 5 is recommended.

There is nothing to install. Move the file into a folder of its own, for example a new `TableMan` folder in your Documents (on a Mac, open the zip file first and move **TableMan** from it). TableMan keeps all its data in a `tableman-data` folder next to the program, so the program and its data stay together, and copying the folder moves everything.

## 2. Start it

### Windows

1. Double-click `tableman-windows-x64.exe`.
2. Windows may say it protected your PC, because the program is not from the Microsoft Store. Click **More info**, then **Run anyway**.
3. When Windows Firewall asks, allow access on **private networks**. Tablets and phones cannot reach TableMan without this.

If Windows shows nothing at all, check for a notification that **Smart App Control** or your antivirus blocked the program, and allow it there.

### Mac

1. Double-click **TableMan** in its folder. (Move it out of Downloads with Finder first: macOS runs a downloaded app that was not moved from a hidden read-only copy, where TableMan cannot keep its data. If that happened, TableMan says so: quit, move it, and open it again.)
2. macOS refuses the first time, because the app is not from the App Store. Open **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to TableMan, then confirm. (On older macOS: Control-click the app, choose **Open**, then **Open** again.) This is needed once.
3. If the Mac asks whether TableMan may find devices on your local network or accept incoming network connections, click **Allow**.

### Linux

Mark the file as a program once (right-click → Properties → Permissions → "Allow executing", or `chmod +x tableman-linux-x64`, or `tableman-linux-arm64` on ARM), then double-click it. On a server without a screen, run `tableman-linux-x64-server` (or `tableman-linux-arm64-server`) instead and use the dashboard from another computer's browser.

### Android

1. Open the downloaded `tableman-android.apk` on the tablet. Android asks to allow installing apps from your browser or file manager the first time: allow it, then tap **Install**. (Google Play Protect may warn that it does not know the app; choose to install anyway.)
2. Open **TableMan**. Allow notifications: while TableMan runs, Android shows that in a notification.
3. Tap **Keep running with the screen off** and allow it. Without this, Android pauses TableMan to save battery and the other tablets lose it.

The app's screen is the same as the TableMan window below, without the tray and the start-with-the-computer option. **Open the dashboard** opens it in the tablet's browser. Keep the tablet charging and on the restaurant's Wi-Fi. **Stop TableMan** stops it for every device. Its data stays in the app (`Android/data/io.github.jmazyar.tableman`), and is removed when you uninstall the app, so save a backup from the dashboard (**More → Backup**) first. **Go online** is not available on Android: Android does not let apps run Cloudflare's tunnel program.

### The TableMan window

The TableMan window shows that TableMan is running, the address and QR code for tablets and phones, which devices are connected, and where your data and backups are. **Go online** under **Guests outside the restaurant** gives a free public link, so guests can order from anywhere (see [Guests outside the restaurant](online.md)). Keep it open while you use TableMan: closing it stops TableMan for every tablet and phone, so it asks first, and offers **Hide to tray** (**Minimise** on Linux) instead. **Hide to tray** puts it out of the way as a small TableMan icon in the Windows notification area or the Mac menu bar; click the icon to bring the window back, or right-click it for more. Tick **Start TableMan when this computer starts** to have it ready every morning.

Click **Open dashboard** to run your restaurant. The dashboard opens in your browser, on this computer or any other device.

**Screens** next to it opens any screen straight away in the browser: the Dashboard, Serving, Kitchen, Orders, Bookings, Waitlist, Kitchen display, Checkout screen, Self-order kiosk or Self-checkout. **Screens → Turn screens on or off…** leads to the add-ons in the dashboard, where you choose which ones your restaurant uses, and **Screens → Open when TableMan starts** picks one to open by itself every time, such as Serving on the computer at the bar. Tick **Full screen** in the same list for a screen guests use, such as the self-order kiosk or the checkout screen: it then opens without the browser bar, filling the screen, in Microsoft Edge (part of Windows), Google Chrome or Chromium; without one of them it opens in the usual browser. Sign in there once: the sign-in is kept in the data folder and lasts a year. Alt+F4 (Cmd+Q on a Mac) closes it.

### More than one computer

Run TableMan on one computer only: it holds the restaurant. Other computers, such as the till where guests pay or a screen in the kitchen, use that one. Download the same program on them and start it. When it finds TableMan running on the network, it asks:

- **Use** (followed by the other computer's name): this computer keeps no restaurant of its own. Its TableMan window shows the screens of the other computer, each opening in the browser here: for example **Serving** to take payments at the till, or the **Checkout screen** for guests to pay by themselves. **Open when TableMan starts** picks the screen to open every morning, with **Full screen** beside it for a screen guests use; tick **Start TableMan when this computer starts** too, and the till is ready when it is switched on. If the other computer gets a new address from the router, TableMan finds it again by itself; **Find again** looks for it at once.
- **Run a separate one here**: a new, empty restaurant on this computer, for example for a second restaurant.

The question comes only the first time, and only when nothing is in the data folder yet. A computer that runs TableMan can change later under **Screens → Use another TableMan on the network**, and one that uses another with **Run TableMan here instead**; the choice is kept in `this-computer.txt` in the data folder. Both computers must be on the same network, and the computer that holds the restaurant must be on while the other one is used.

## 3. Create your restaurant

Click **Open dashboard** in the TableMan window, or go to **[http://localhost:8080](http://localhost:8080)** in a browser on the same computer. Click **Create your restaurant** and enter your restaurant's name, your email and a password. This is the owner account. Once TableMan has a restaurant, more can be created only from a device on the restaurant's own network, not through the online link (see `OPEN_REGISTRATION` under [Settings](#settings)).

Then follow the **Ready for service** checklist under **More** in the dashboard. It starts with **Settings**, where you set the number of tables, your currency, opening hours and seats for reservations. The [user guide](guide.md) explains each screen.

## 4. Connect tablets, phones and the kitchen screen

Other devices use the computer's network address instead of `localhost`. TableMan finds it for you:

- The TableMan window shows it with a QR code: scan it with the tablet's camera.
- In the dashboard, **More → Links & QR** shows it in large type with a QR code, for example `http://192.168.1.20:8080`.
- Devices that support it can also use the name **http://tableman.local:8080**, which never changes. It works on iPhones, iPads, Macs, Windows computers and most Linux computers. Many Android phones and tablets don't support these names: use the QR code or the number address there.

On each tablet or phone, connect to the same Wi-Fi, then **scan that QR code with the camera**, or type the address into the browser. Sign in with your account, or with a team account you create under **More → Team**. Each waiter only does this once: after adding TableMan to the home screen (below), it opens with one tap.

To check a device, look at **Connected devices** on **More → Links & QR**: each tablet or phone appears there a few seconds after signing in. If one doesn't connect, the tips below that list cover the usual causes: a guest Wi-Fi network, a mistyped address, or the computer's firewall.

Tips:

- **Add it to the home screen.** In Safari use Share → **Add to Home Screen**; in Chrome use the menu → **Install app** or **Add to Home screen**. TableMan then opens with one tap; [Tips for tablets](guide.md#tips-for-tablets) explains when it opens full screen.
- **Kitchen screen:** open `http://192.168.1.20:8080/?kitchen=1` on the kitchen's tablet or screen for the full-screen kitchen board.
- **Keep the address fixed.** Routers can give the computer a new number address after a restart, which breaks printed QR codes and Android home-screen icons. (`tableman.local` keeps working.) In your router's settings, look for "DHCP reservation" or "static lease" and reserve the current address for this computer. Your internet provider's support can help with this.

## 5. Print the table QR codes

Go to **More → Links & QR** and click **Print all codes**. The codes contain the computer's network address, so they work on guests' phones even when you print them from the TableMan computer itself. Put each code on its table. Guests scan it with their phone camera to see the menu, order and call staff.

### Guest Wi-Fi

Guests' phones must reach the TableMan computer to order. Many routers keep guest Wi-Fi separate from your own network ("client isolation" or "guest network"). Either put the TableMan computer on the network your guests use, or allow guest devices to reach it in your router's settings. Guests on mobile data cannot reach TableMan unless you put it on the internet (see [Guests outside the restaurant](online.md)).

## Every day

- **Start TableMan before service** and leave its window open (minimised is fine). To start it automatically, tick **Start TableMan when this computer starts** in its window.
- **Stop it** by closing its window and choosing **Close TableMan** (the server-only Linux program: press Ctrl+C).
- **Keep the computer awake** during service: turn off sleep in its power settings.

## Back up your data

TableMan copies its database every day into the **`backups`** folder inside the data folder and keeps the last 14 copies. **Back up now** in the TableMan window makes an extra copy at any time. These copies stay on the same computer, so also keep a copy elsewhere:

In the dashboard, open **More → Backup** and click **Save backup**. You get one file with your settings, menu and photos, team, orders and bookings. Save one every week and keep a copy away from the computer, such as on a USB stick or in cloud storage. On a new computer, start TableMan, create a restaurant, then use **Restore a backup** on the same page. The file works with SQLite and PostgreSQL, so it also moves a restaurant from one to the other. Only the owner can save and restore backups.

You can also copy the data folder itself. Everything TableMan stores, including menu photos, is in the **`tableman-data`** folder next to the program, for example `Documents\TableMan\tableman-data`; **Data folder** in the TableMan window opens it. Stop TableMan, copy the whole folder to a USB stick or cloud drive, and start it again. To restore, stop TableMan, put the copied folder back next to the program and start TableMan. To move TableMan to another computer, copy the program together with its `tableman-data` folder.

To go back to a daily copy, close TableMan, replace `tableman.db` in the data folder with a file from `backups` (renamed to `tableman.db`), and start TableMan again.

If the program is in a place it cannot write to, such as Program Files, TableMan does not move its data elsewhere by itself. It says so when it starts and lets you choose a folder for the data; it then asks again at every start, so it is better to move the program to a folder you can write to, such as your Desktop, Documents or a USB stick. The server-only program asks in the terminal instead, or stops with a message when there is none; set `DATA_DIR` to choose the folder for a service.

The folder also holds `secret.key`, which keeps everyone signed in. Treat backups as private. A Stripe key for online payments is stored in the database, so copies of the data folder include it, but backup files from **More → Backup** do not.

## Update TableMan

There is only one download, always the newest TableMan. **Check for updates** at the bottom of the TableMan window tells you whether a newer one is out; when one is, the button changes to **Get the new one** and opens the download page, which also lists what changed. TableMan never updates itself.

1. Save a backup (**More → Backup**), or copy the data folder.
2. Stop TableMan.
3. Download the new file (the links under [Download](#download)) and put it in place of the old one, in the same folder as `tableman-data`.
4. Start TableMan. Your data is kept and updated automatically.

## Settings

TableMan works without any settings. To change something, set it before starting the program. The easiest way is a small start file next to the program:

**Windows:** create `start-tableman.bat` with Notepad:

```bat
set PORT=8080
set PUBLIC_URL=http://192.168.1.20:8080
tableman-windows-x64.exe
```

**Mac and Linux:** create `start-tableman.sh`, mark it as a program with `chmod +x start-tableman.sh` and run it:

```sh
#!/bin/sh
cd "$(dirname "$0")"
export PORT=8080
export PUBLIC_URL=http://192.168.1.20:8080
./TableMan.app/Contents/MacOS/TableMan     # on Linux: ./tableman-linux-x64
```

| Setting | What it does |
| --- | --- |
| `PORT` | The port in the address (default `8080`). Change it if another program already uses 8080. |
| `PUBLIC_URL` | The address people use to open TableMan, for QR codes, links and emails, such as your own address online. Leave it out and QR codes use this computer's network address, found automatically, while emails link to the online link when TableMan is online (otherwise to the network address). |
| `LOCAL_NAME` | The network name, default `tableman` for `http://tableman.local:8080`. Give each copy its own name if two run on one network, such as `cafe-rosa`. `off` turns it off. |
| `WINDOW` | Set to `off` to run without the TableMan window, as a background server. |
| `OPEN_BROWSER` | Server-only program: set to `false` to stop it opening the browser when started by hand. |
| `DATA_DIR` | A different data folder, for example on another drive. |
| `DATABASE_URL` | Use PostgreSQL instead of the built-in database (see below). |
| `JWT_SECRET` | Rarely needed: a fixed secret of at least 32 characters for sign-ins, instead of the `secret.key` TableMan creates in the data folder. |
| `MAIL_HOST`, `MAIL_PORT`, `MAIL_USERNAME`, `MAIL_PASSWORD`, `MAIL_FROM` | Your email provider's SMTP settings, for password resets and reservation emails. |
| `RATE_LIMIT_PER_MINUTE` | How often sign-in, new restaurant and password reset forms can be sent from one device per minute (default 30; guest orders and bookings get four times this). |
| `OPEN_REGISTRATION` | Set to `true` to let anyone who reaches TableMan, also through the online link, create a new restaurant on it. Without it, once there is a restaurant, new ones can be created only from the restaurant's own network. |
| `TRUST_PROXY` | Set to `true` when TableMan runs behind a web server such as Caddy or nginx on the same computer, and only then. Without it, every visitor looks like this computer: the sign-in limits then count everyone together, and visitors from the internet count as being on the restaurant's own network, so they could create new restaurants. |
| `TUNNEL` | `quick` goes online with a free Cloudflare quick link at start, also without the window; `off` keeps it off. Without it, TableMan does what the window's **Go online** switch was last set to. |

### Email

The easiest way is in the app: **More → Settings → Email**, with presets for Gmail, Brevo, Zoho and iCloud and a test email (see [Email in the guide](guide.md#email)). The settings below are for servers set up without the window; when `MAIL_HOST` is set, it is used instead of the account chosen in the app.

Without email settings TableMan works normally, but sends no emails. Instead, each message is written to **`tableman.log`** in the data folder (open it with Notepad or TextEdit). That is also where you find a password reset link if someone forgets their password.

With email, guests get booking confirmations and you get an email for each new reservation. Use the SMTP settings from your email provider. They usually look like this:

```bat
set MAIL_HOST=smtp.example.com
set MAIL_PORT=587
set MAIL_USERNAME=bookings@your-restaurant.com
set MAIL_PASSWORD=your-app-password
set MAIL_FROM=Your Restaurant <bookings@your-restaurant.com>
set PUBLIC_URL=http://192.168.1.20:8080
```

Many providers, such as Gmail and Outlook, require an "app password" for this instead of your normal password.

## Run it on a server

On a server or a computer without a screen, use the `tableman-linux-x64-server` download (`tableman-linux-arm64-server` on ARM): the same program without the window. Start it as you would on Linux; it keeps its data in a `tableman-data` folder next to it.

### With PostgreSQL

The built-in database (SQLite) suits one restaurant well. For a large restaurant, or if you already run PostgreSQL, point TableMan at an empty PostgreSQL database:

```sh
DATABASE_URL=postgres://tableman:password@localhost:5432/tableman ./tableman-linux-x64
```

TableMan creates its tables the first time. Back up with `pg_dump` instead of copying the data folder.

### Online access

To let guests order and book from anywhere, TableMan must be reachable on the internet over HTTPS. [Guests outside the restaurant](online.md) compares the options, starting with the free **Go online** button in the TableMan window. On a rented server, a common setup is a small rented server with a domain name, running TableMan behind [Caddy](https://caddyserver.com/), which handles HTTPS certificates automatically:

```text
bookings.your-restaurant.com {
    reverse_proxy localhost:8080
}
```

Then set `PUBLIC_URL=https://bookings.your-restaurant.com` and `TRUST_PROXY=true` (without it, TableMan sees every visitor as coming from the server itself, so sign-in limits and the new-restaurant rule below do not work), use strong passwords, and set up daily backups. The in-page QR scanner on guests' phones also needs HTTPS. Create your restaurant right after starting TableMan: the first restaurant can be created from anywhere, but after that new ones only from the server's own network, unless `OPEN_REGISTRATION=true` is set.

## Troubleshooting

| Problem | What to do |
| --- | --- |
| The window says "TableMan could not start" | Read the message above it. "Cannot listen" means another program uses port 8080: set `PORT=8081` and use `:8081` in the address. Otherwise the message names the folder or setting at fault. |
| Tablets show "can't connect" | Check the address and `:8080`, that the device is on the same Wi-Fi, and that the firewall allows TableMan (Windows: Settings → Privacy & security → Windows Security → Firewall → **Allow an app through firewall**). |
| Guests can't open the QR code | Their phone must be on a Wi-Fi network that can reach the TableMan computer (see [Guest Wi-Fi](#guest-wi-fi)). |
| `tableman.local` doesn't open | The device may not support `.local` names (common on Android), or another TableMan already uses the name. Use the number address or QR code, or set a different `LOCAL_NAME`. |
| The window says "No network address found" | The computer is not connected to a network. Connect it to your Wi-Fi or router and start TableMan again. |
| QR codes stopped working | The computer's address changed. Reserve its address in the router, then print the codes again. |
| "A new restaurant can be created only on the restaurant's own network" | TableMan already has a restaurant, and this device reaches it through the online link. Create the new restaurant from a device on the restaurant's Wi-Fi, or set `OPEN_REGISTRATION=true`. |
| Forgot a password | Click **Forgot your password?** on the sign-in page. Without email settings, the reset link is written to `tableman.log` in the data folder. The owner can also set a new password for team members under **More → Team**. |
| "This page can't be reached" on the computer itself | Check that the TableMan window is open (Linux: that the terminal says it is running). |
| TableMan says the port is already in use | TableMan is probably already open: look for its window or its icon in the taskbar or Dock. Otherwise set `PORT` to another number. |
| Something else went wrong | Look at `tableman.log` in the data folder: TableMan writes what it does and any errors there. |
