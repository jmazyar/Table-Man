# <img src="web/public/icon.svg" width="32" alt=""> TableMan

TableMan is a restaurant operations app. Owners set up their restaurant, menu and tables, and give their team their own sign-ins. Guests scan a table QR code or open the restaurant link to order, call staff to their table, follow their order and book a table.

[![Latest release](https://img.shields.io/github/v/release/jmazyar/Table-Man?label=latest%20release&logo=github&sort=semver)](https://github.com/jmazyar/Table-Man/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/jmazyar/Table-Man/total?logo=github)](https://github.com/jmazyar/Table-Man/releases)
[![Checks](https://github.com/jmazyar/Table-Man/actions/workflows/checks.yml/badge.svg)](https://github.com/jmazyar/Table-Man/actions/workflows/checks.yml)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-B7410E?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Built with FLTK](https://img.shields.io/badge/built%20with-FLTK-2379F4)](https://www.fltk.org)
[![Web app: React](https://img.shields.io/badge/web%20app-React-149ECA?logo=react&logoColor=white)](https://react.dev)

<p align="center">
  <a href="https://jmazyar.github.io/Table-Man/"><kbd>&nbsp;🌐&nbsp;Website&nbsp;</kbd></a>&nbsp;
  <a href="https://jmazyar.github.io/Table-Man/demo/"><kbd>&nbsp;▶&nbsp;Try&nbsp;the&nbsp;demo&nbsp;</kbd></a>&nbsp;
  <a href="https://github.com/jmazyar/Table-Man/releases/latest"><kbd>&nbsp;⬇&nbsp;Download&nbsp;</kbd></a>&nbsp;
  <a href="https://jmazyar.github.io/Table-Man/install.html"><kbd>&nbsp;🛠&nbsp;Install&nbsp;guide&nbsp;</kbd></a>&nbsp;
  <a href="https://jmazyar.github.io/Table-Man/guide.html"><kbd>&nbsp;📖&nbsp;User&nbsp;guide&nbsp;</kbd></a>
</p>

<table>
  <tr>
    <td width="64%"><img src="docs/screenshots/tables.png" alt="Tables view with a selected table, its open bill and settle buttons"><br><sub>Tables: status, taking an order and settling the bill</sub></td>
    <td width="36%"><img src="docs/screenshots/guest-layout-menu.png" alt="Guest page on a phone in the Menu card layout"><br><sub>The guest page on a phone</sub></td>
  </tr>
</table>

More in [Screenshots](#screenshots) below.

**For guests**
- Menu with categories, photos, allergens, search and sold-out dishes.
- Order at a table, or as eat in, takeaway or restaurant delivery, with a note for the kitchen and a payment preference.
- Go online with one button: a free public link through Cloudflare, or your own domain, so guests can order from anywhere.
- Found on Google, for free: menu, prices, opening hours and booking and ordering links in a format Google reads, a sitemap, Search Console verification, step-by-step linking of the Google Business Profile, directions, and review prompts after paying and on receipts.
- Card readers at the table: charge the bill on a Stripe reader or SumUp Solo from the dashboard; the bill is marked paid when the guest has paid.
- Online payment with the restaurant's own Stripe, Mollie, PayPal, Razorpay, Mercado Pago or Paystack account: cards, Apple Pay, Google Pay, WeChat Pay, Alipay, iDEAL, TWINT, UPI, Pix, mobile money and other local methods. Orders reach the kitchen once paid.
- Checkout screen at the counter: guests find their bill, check the items, split it in equal shares, by each guest's own dishes or by who had what (shared dishes divided), add a tip, and pay by card reader, WeChat Pay, Alipay, PayNow and PayLah!, PayPal, local methods or cash, then print the receipt or scan it to their phone.
- Bank transfer codes with no payment provider and no provider fees (your bank's usual charges still apply), straight to the restaurant's own account: SEPA GiroCode in euros, Swiss QR-bill, PayNow, UPI, Pix, PromptPay, VietQR, DuitNow and QRIS, on the checkout screen or printed on the bill, confirmed by staff like cash.
- The menu in up to eight more languages, chosen by the guest, with right-to-left scripts such as Arabic and Hebrew.
- Walk-in waitlist: guests join from a QR code at the door, see how many parties are ahead and are told on their phone when their table is ready.
- Live order status: received, accepted, being prepared, ready.
- Call for assistance, water or the bill from the table.
- Book a table from the available times, see the booking's status and cancel it online.

**For the restaurant**
- Made for a tablet at the counter: four large service buttons (Tables, Kitchen, Orders, Bookings), everything else under More, and a checklist that walks a new restaurant to its first service.
- Add-ons, turned on during setup or later: guest ordering, online booking, delivery, waitlist, checkout and tips, payment services, delivery apps (Uber Eats, Deliveroo, Just Eat and Lieferando, Glovo, Wolt and more through HubRise or Mergeport; iFood), couriers for your own deliveries (DoorDash Drive, Stuart) and booking sites (TheFork, OpenTable, Collins), offered by country. Orders from any other app are typed in with a few taps.
- Works by touch everywhere: drag kitchen tickets between stages and dishes into place on the menu, big buttons on tablets and phones.
- Tables view with status, waiting table requests, open bills, quick dish search when adding to a bill, and settling the bill by cash, card or other method.
- Kitchen board by stage, with tickets dragged or tapped to the next stage, late-ticket highlighting, a full-screen kitchen display, kitchen tickets on a network printer, and sound and browser alerts for new orders and requests.
- Reservation book by day with confirm, decline, seated, no-show and table assignment. Opening hours, seating time, seat capacity and automatic confirmation control what guests can book. Phone bookings can be added by staff. The bookings also appear in Google Calendar, Apple Calendar or Outlook through a private calendar address.
- Menu editing with photos, ordering and availability, and a printable paper menu in any of the menu's languages.
- Reports for any date range: revenue, daily chart, best-selling dishes, order types, reservations, and CSV export.
- Tax included in prices (VAT, GST) or added on top (sales tax), on orders, receipts, the CSV export and the day report.
- End of day: takings by cash, card, bank transfer and app payments, tips, the cash in the drawer counted against what is expected, and a day report to print on paper or the receipt printer.
- A brand kit, set once: logo, main colour (light, dark or following the guest's phone) and look, used by the guest pages, receipts, checkout screen, printed QR codes, staff screens' buttons and the home screen icons, with a live preview, starting points for kinds of restaurant and a file to reuse it elsewhere.
- Guest page designs: five layouts (classic cards, printed menu card, photo grid, bold street food, minimal), each with 20 colour styles (four of them dark) with their own background patterns, and a title photo, shareable links and printable table QR codes.
- Team accounts with owner, manager and staff roles, password change and email password reset. Email through a free Gmail, Brevo, Zoho or iCloud account, set up in the app with a test email.
- Backup and restore of the whole restaurant as one file, daily copies that can also go to a Google Drive, OneDrive or Dropbox folder, and a list of connected tablets and phones to check that each device reaches TableMan.

## Run TableMan

TableMan is one program. It serves the dashboard and the guest pages, and keeps its data in a folder on the computer it runs on. Other devices on the same network, such as a tablet at the counter or guests' phones, open it in a browser.

The [install guide](https://jmazyar.github.io/Table-Man/install.html) covers each step in detail, including connecting tablets, printing QR codes, email, backups and updates.

1. Download the program for your computer. The links always give the [latest release](https://github.com/jmazyar/Table-Man/releases/latest); the [website](https://jmazyar.github.io/Table-Man/install.html#download) picks the right one for you.

   | Computer or tablet | File |
   | --- | --- |
   | Windows (Intel or AMD, most PCs) | [tableman-windows-x64.exe](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-windows-x64.exe) |
   | Windows on ARM (Snapdragon) | [tableman-windows-arm64.exe](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-windows-arm64.exe) |
   | Mac with Apple silicon (M1 or newer) | [tableman-macos-arm64.zip](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-macos-arm64.zip) |
   | Mac with Intel | [tableman-macos-x64.zip](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-macos-x64.zip) |
   | Linux PC | [tableman-linux-x64](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-linux-x64) |
   | Linux on ARM, such as a Raspberry Pi | [tableman-linux-arm64](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-linux-arm64) |
   | Linux server without a screen | [tableman-linux-x64-server](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-linux-x64-server) |
   | Linux ARM server without a screen | [tableman-linux-arm64-server](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-linux-arm64-server) |
   | Android tablet or phone (Android 8 or newer) | [tableman-android.apk](https://github.com/jmazyar/Table-Man/releases/latest/download/tableman-android.apk) |

2. Put it in a folder of its own and start it: nothing is installed, and the data stays in a `tableman-data` folder next to it. Windows and macOS show a one-time warning because the program is not signed; on Linux, mark it as a program first (`chmod +x tableman-linux-x64`, or the arm64 file).
3. The TableMan window shows that it is running, the address and QR code for tablets and phones, connected devices, and the data folder and daily backups. Click **Open dashboard** and create a restaurant. The dashboard's **More → Links & QR** page shows the address for tablets and phones, such as `http://192.168.1.20:8080`, with a QR code to scan. Devices that support it can also use `http://tableman.local:8080`.

Data is kept in a `tableman-data` folder next to the program, so keep the program in a folder of its own, such as `Documents\TableMan`. Back up by copying that folder while TableMan is stopped. TableMan never puts its data anywhere else on its own: if the program sits somewhere it cannot write, such as Program Files, it says so when it starts and asks you to choose a folder (or to move the program).

Useful addresses:

- `/?owner=1` opens the dashboard or sign-in.
- `/?kitchen=1` opens the full-screen kitchen display for a screen in the kitchen.
- `/r/<slug>` is the guest page. The dashboard's **More → Links & QR** page shows the links and prints table QR codes.

Table QR codes and links use the computer's network address (or `PUBLIC_URL` when set), even when the dashboard is opened as `localhost`. The in-page camera scanner needs HTTPS or localhost; phone cameras can scan the printed codes directly.

## Configuration

Every setting is optional. Set them as environment variables before starting the program.

| Variable | Purpose |
| --- | --- |
| `PORT` | Port TableMan listens on (default 8080). |
| `DATABASE_URL` | Empty for SQLite, a single file in the data folder. Set a PostgreSQL address such as `postgres://user:password@host:5432/tableman` for larger setups; the database must be empty the first time. |
| `DATA_DIR` | Folder for the SQLite database and the sign-in secret. |
| `JWT_SECRET` | Signs sign-in tokens. Without it, a random secret is created once and kept in the data folder. |
| `PUBLIC_URL` | The address people use to open TableMan, for QR codes, links and emails. Empty means this computer's network address, found automatically. Set it for a domain name. |
| `LOCAL_NAME` | Name announced on the network, so devices can open `http://tableman.local:8080` (default `tableman`; `off` to turn it off). |
| `OPEN_BROWSER` | `false` stops TableMan opening the dashboard in the browser when started from a desktop. |
| `MAIL_HOST`, `MAIL_PORT`, `MAIL_USERNAME`, `MAIL_PASSWORD`, `MAIL_FROM` | SMTP server for email. Without `MAIL_HOST`, emails are written to the program's log, which is where password reset links appear on a local installation. |
| `RATE_LIMIT_PER_MINUTE` | Sign-in, registration and reset requests per client address per minute (default 30; guest submissions get four times this). |
| `TRUST_PROXY` | `true` only behind a reverse proxy that sets `X-Real-IP`. |
| `TUNNEL` | `quick` goes online with a free Cloudflare quick link at start; `off` keeps it off. Otherwise the window's **Go online** switch decides. |

## Project structure

- `server/` is the program, written in Rust. It serves the API and the web app, which is built into it.
- `web/` is the React web app, built with Vite.
- `android/` is the Android app: the same server from `server/` (through the small bridge in `android/native/`) with a status screen like the computer's TableMan window. On other tablets the same app can instead show a screen, full screen, from the TableMan on the Wi-Fi (`ScreenActivity`, a WebView that finds it by its `_http._tcp` announcement).
- `docs/` is the website: home page, install guide, user guide and architecture guide, plus the screenshots and helper scripts.
- `.github/workflows/checks.yml` (**Check and publish**) tests everything and builds the programs (downloadable from the run's page) when a commit message ends with ", check". Under Actions → Check and publish → Run workflow, choose **Check only** or **Publish**: once every check has passed, Publish turns the programs into a release and puts the website and online demo live. Leave **Version** empty for the next version (v0.0.2 → v0.0.3), or enter one such as `v1.0.0`. Tick **Update README screenshots** to refresh the screenshots too, with either. Once, set Settings → Pages → Source to "GitHub Actions".

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains the design, permissions, reservation rules, data model and security measures.

## Scope

Online payments go through Stripe, Mollie, PayPal, Razorpay, Mercado Pago or Paystack, and card readers through Stripe or SumUp. Other payment providers are not connected yet, and provider choices in settings are only a list. SMS and push notifications while the dashboard is closed are not included. Before opening TableMan to the internet, run it behind HTTPS and set up backups.

## Screenshots

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screenshots/landing.png" alt="Landing page"><br><sub>Landing page</sub></td>
    <td width="50%" valign="top"><img src="docs/screenshots/kitchen-screen.png" alt="Full-screen kitchen display"><br><sub>Full-screen kitchen display</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="47%" valign="top"><img src="docs/screenshots/kitchen.png" alt="Kitchen board with a new order and a kitchen note"><br><sub>Kitchen board by stage, with the guest's note</sub></td>
    <td width="53%" valign="top"><img src="docs/screenshots/reservations.png" alt="Reservation book with a pending request"><br><sub>Reservation book with confirm, decline and table assignment</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screenshots/checkout.png" alt="Checkout screen showing a table's bill to review"><br><sub>Checkout screen: the guest checks the bill</sub></td>
    <td width="50%" valign="top"><img src="docs/screenshots/checkout-split.png" alt="Checkout screen splitting the bill in equal shares or by item"><br><sub>Splitting the bill: equal shares, own dishes, or who had what</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screenshots/checkout-tip.png" alt="Checkout screen asking for a tip of 5, 10 or 15 percent"><br><sub>Tips at the checkout screen</sub></td>
    <td width="50%" valign="top"><img src="docs/screenshots/checkout-bank.png" alt="Checkout screen showing a SEPA bank transfer code"><br><sub>A bank transfer code for the restaurant's own account: no payment provider in between</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screenshots/checkout-paid.png" alt="Checkout screen after paying, with the receipt"><br><sub>Paid, with the receipt to print or scan</sub></td>
    <td width="50%" valign="top"><img src="docs/screenshots/waitlist.png" alt="Waitlist with a party told their table is ready"><br><sub>Waitlist for walk-ins</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="60%" valign="top"><img src="docs/screenshots/quick-start.png" alt="Quick start: a menu typed as text, with a preview of the dishes it adds"><br><sub>Quick start: a new restaurant's details, its whole menu typed or pasted as text, and how guests pay</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="37%" valign="top"><img src="docs/screenshots/end-of-day.png" alt="End-of-day report with takings by payment method and the cash count"><br><sub>End of day: takings and the cash count</sub></td>
    <td width="34%" valign="top"><img src="docs/screenshots/menu.png" alt="Menu editor with categories and prices"><br><sub>Menu editing</sub></td>
    <td width="28%" valign="top"><img src="docs/screenshots/more.png" alt="The More page with the setup checklist and management tiles"><br><sub>More: the setup checklist and everything else</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="54%" valign="top"><img src="docs/screenshots/design.png" alt="Guest page design: layouts and colour styles"><br><sub>Choosing the guest page layout and colours</sub></td>
    <td width="46%" valign="top"><img src="docs/screenshots/settings.png" alt="Settings with tax and tips, the bookings calendar and email"><br><sub>Settings: tax and tips, bookings calendar, email</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="26%" valign="top"><img src="docs/screenshots/guest-layout-gallery.png" alt="Guest page in the Photo grid layout with the Peach colours"><br><sub>Photo grid layout</sub></td>
    <td width="26%" valign="top"><img src="docs/screenshots/guest-layout-bold.png" alt="Guest page in the Bold layout with the dark Charcoal colours"><br><sub>Bold layout</sub></td>
    <td width="26%" valign="top"><img src="docs/screenshots/guest-layout-minimal.png" alt="Guest page in the Minimal layout with the Sky colours"><br><sub>Minimal layout</sub></td>
    <td width="22%" valign="top"><img src="docs/screenshots/guest-waitlist.png" alt="A guest's place on the waitlist on their phone"><br><sub>A walk-in's place on the waitlist</sub></td>
  </tr>
</table>

<p>
  <img src="docs/screenshots/guest-order.png" alt="Guest page on a phone: order status, menu and table requests" width="220">
  &nbsp;
  <img src="docs/screenshots/guest-booking.png" alt="Guest booking on a phone with available times" width="262">
</p>
<sub>The whole guest page on a phone: ordering with live status and table requests (left), and booking from available times (right).</sub>
