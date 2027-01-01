# How TableMan works

TableMan is one program. It serves the React web app and the API from the same address, and stores its data in a single SQLite file, or in PostgreSQL for larger setups. On the computer that runs it, a small control panel window shows its status, the address for tablets and the data folder. Restaurant owners and their team open the web app in a browser to run the dining room, the kitchen, reservations and the menu. Guests use a restaurant-specific page to browse the menu, order, call staff to their table, follow their order and book a table.

```mermaid
flowchart LR
    Owner[Owner, managers and staff] --> Browser[Browser on computer, tablet or phone]
    Guest[Restaurant guest] --> Browser
    Panel[Control panel window\non the server computer] --- App
    Browser -->|HTTP on port 8080| App[tableman program\nweb app + API]
    App --> DB[(SQLite file in the data folder\nor PostgreSQL)]
    App -.->|optional SMTP| Mail[Mail server]
```

## The program and requests

- The program is written in Rust (`axum` web framework, `sqlx` database access). The built web app (`web/dist`) is embedded in the program at build time, so one file is all a restaurant needs.
- Requests under `/api/` go to the API. Every other path returns a file of the web app, or `index.html` for app routes such as `/r/<slug>`. Hashed files under `assets/` are cached for a year; everything else is revalidated.
- Every response carries security headers (Content Security Policy, frame denial, `nosniff`, referrer policy). Responses are gzip-compressed and request bodies are limited to 6 MB (512 MB for restoring a backup).
- Other devices on the same network open the computer's address, for example `http://192.168.1.20:8080`. The program finds that address at startup and logs it, announces `tableman.local` with multicast DNS for devices that support `.local` names (Apple devices, Windows, most Linux; often not Android), and `GET /api/network` gives it to the dashboard (or `PUBLIC_URL` when set). The dashboard then uses it for table QR codes and links even when it was opened as `localhost`, and shows it with a QR code for staff devices. Each signed-in request also records the device's address and browser in memory (not this computer's own requests), so `GET /api/network` can list, to managers, the devices seen in the last 15 minutes.
- The program stops cleanly on Ctrl+C or a stop signal from the system.

## Data folder and configuration

All settings come from environment variables (listed under Configuration in the README); none are required.

| Setting | Default | Purpose |
| --- | --- | --- |
| `PORT`, `HOST` | `8080`, `0.0.0.0` | Where the program listens. |
| `DATA_DIR` | `tableman-data` next to the program | Holds `tableman.db` and `secret.key`. Falls back to the system's app-data folder when the program's folder is read-only. |
| `DATABASE_URL` | `sqlite://<DATA_DIR>/tableman.db` | Use `postgres://user:password@host/db` for PostgreSQL. |
| `JWT_SECRET` | generated once and kept in `secret.key` | Signs sign-in tokens; at least 32 bytes when set. |
| `PUBLIC_URL` | this computer's network address | Address used in QR codes, links and emails. |
| `LOCAL_NAME` | `tableman` | Announced as `<name>.local` on the network; `off` turns it off. |
| `MAIL_*` | empty | SMTP server for emails. |
| `RATE_LIMIT_PER_MINUTE` | `30` | Limit for sign-in and guest submissions per client address. |
| `TRUST_PROXY` | `false` | Read the client address from `X-Real-IP`; only behind a reverse proxy you control. |

Backing up TableMan with SQLite means copying the data folder while the program is stopped.

## Source layout

### Server (`server/src`)

| File | Responsibility |
| --- | --- |
| `main.rs` | Startup, shared state, routing, middleware and the log (console and `tableman.log` in the data folder). With the control panel, the server runs on a background thread. |
| `panel.rs` | The control panel window (FLTK through the `fltk` crate, `desktop` feature; FLTK is built from source and linked into the program): status, address and QR code, connected devices, data folder, backups, going online, starting with the computer and the Screens menu. Closing it stops TableMan. `WINDOW=off` runs without it. The Linux server-only build leaves the feature out. |
| `../assets/` | The app icon as PNG and ICO (made by `docs/scripts/make_icons.py` from the web app's `icon.svg`): window and tray icon, the Windows program icon (`build.rs`) and the Mac app icon (built by the release workflow). |
| `autobackup.rs` | Daily SQLite copies (`VACUUM INTO`) in the data folder's `backups` folder, the last 14 kept, and "Back up now". Each copy also goes to the backup folder chosen in `install.rs`, if any, where the last 14 are kept too. |
| `install.rs` | Settings of the installation rather than of one restaurant, in `settings.json` in the data folder (readable only by the user running TableMan): the email account TableMan sends from, with a test email, and the folder that receives copies of the daily backups, such as a cloud drive folder. Only the owner of the first restaurant changes them. |
| `config.rs` | Environment settings, data folder, the stored secret and the computer's network address. |
| `mdns.rs` | Announces `tableman.local` (multicast DNS) so devices can use a name instead of a number, and finds other TableMans on the network (`find`). |
| `remote.rs` | A computer using another computer's TableMan (`desktop` feature): at the first start, with no data yet, it looks on the network and asks; its small window opens the other computer's screens in the browser and follows it to a new address. The choice and the screen opened at start are in `this-computer.txt` in the data folder. Also fills the panel's Screens menu. |
| `db.rs` | Connecting, migrations, the `Sql` query builder and turning rows into JSON. |
| `migrations/schema.sql` | The database schema, written once for both SQLite and PostgreSQL. The `migrations/` folder holds it and the numbered changes after it. |
| `migrations/migration-2.sql` | Adds the `ordering_enabled` and `reservations_enabled` switches to restaurants. |
| `migrations/migration-3.sql` | Adds `payment_accounts` and `payments` for online payments. |
| `migrations/migration-4.sql` | Card reader payments: what they pay for, the reader and the provider's message, and the SumUp merchant code. |
| `migrations/migration-5.sql` | The restaurant's address, phone, kind of food and Search Console code, for Google; sandbox PayPal accounts; checkout screen payments (method, code, receipt token), the methods left off the screen and the receipt printer. |
| `migrations/migration-6.sql` | Split bills (the paid part of each order and each payment's split), menu languages and translations, the walk-in waitlist and day closes. |
| `migrations/migration-7.sql` | Bank details for transfer codes, the tax rate included in prices (per restaurant and per order), tips on payments, the kitchen printer and the bookings calendar token. |
| `migrations/migration-8.sql` | The guest page layout. |
| `migrations/migration-9.sql` | Whether tax is added on top of menu prices. With it, each dish on an order carries its price with tax and its menu price (`net`). |
| `migrations/migration-10.sql` | Marks payments that need a refund (`attention`, `refund`, `resolved_at`) and keeps the setup checklist with the restaurant (`owners.setup_done`). |
| `migrations/migration-11.sql` | The `addons` table: add-ons a restaurant turned on or off, with a connected service's settings and keys (see `addons.rs`, `services.rs`); where an order or booking came from outside. |
| `migrations/migration-12.sql` | A courier booked for an own delivery order: the courier service, its delivery id, status and tracking page (see `couriers.rs`). |
| `migrations/migration-13.sql` | The brand kit: the restaurant's own main colour, light or dark pages, and its logo. |
| `migrations/migration-14.sql` | The code a device makes for each order it sends (`orders.request_id`), so an order sent again after a dropped connection is not made twice. |
| `migrations/migration-15.sql` | What kind of place the restaurant is (`owners.shop_kind`). |
| `migrations/migration-16.sql` | Kiosk and self-checkout: each order's number for the day (`daily_number`), menu item barcodes and the kiosk settings (`owners.kiosk_settings`). |
| `migrations/migration-17.sql` | Indexes for the payments of a restaurant by status and its orders by payment time (the checks every device makes, and the day report). |
| `error.rs` | Error responses (`{"detail": ...}`) and the JSON body and path extractors. |
| `util.rs` | Times, tokens, input rules, the rate limiter, photo checks and the mailer (the account from `install.rs`, or the `MAIL_` settings, which take its place). |
| `auth.rs` | Registration, sign-in, password change and reset, tokens, and the `AuthUser` extractor that checks the signed-in person on every request. |
| `restaurant.rs` | Restaurant profile and settings, guest page design and brand kit (own colour, light or dark, logo; `web/src/lib/brand.js` makes the shades and applies them), account deletion and the list of countries (`countries.rs`). |
| `menu.rs` | Menu items, photos, availability, display order, and the menu's languages with each dish's translations. |
| `orders.rs` | Placing orders for guests and staff (including staff typing in an order from a delivery app's tablet, paid in the app), the staff order queue, status and payment, and kitchen tickets printed on the kitchen printer when an order is accepted. |
| `tunnel.rs` | "Go online": downloads Cloudflare's `cloudflared` into the data folder's `tools` folder (checked against the release checksum), runs it for a quick link or the owner's own domain (or, for an address the owner set up another way, runs nothing and only checks that it reaches TableMan), keeps it running and ends it with TableMan. Its home and app-data folders point into the data folder. |
| `terminals.rs` | Bill payments: card readers (Stripe Terminal smart readers, SumUp Solo through SumUp's Cloud API), codes to scan (Stripe WeChat Pay and PayNow, payment pages of Stripe, Mollie and PayPal) and cash and bank transfer codes confirmed by staff, each with an optional tip. Pairing readers, charging a table's bill or an order, checking the result with the provider and recording it. |
| `payments.rs` | Online payments: connecting the owner's Stripe, Mollie, PayPal, Razorpay, Mercado Pago, Paystack or SumUp account, payment pages for guest orders (Stripe Checkout, Mollie payments, PayPal orders, Razorpay payment links, Mercado Pago preferences, Paystack transactions), checking payments and cancelling unpaid online orders, and the list of payments to refund (paid after cancelling, paid twice, overpaid). |
| `checkout.rs` | The checkout screen: the payment methods by currency and connected account, a bill to review, splitting it (equal shares or by item), leaving the screen with a password, receipts with tips and the tax included (public by token) and ESC/POS receipt printing over the network. |
| `kiosk.rs` | The self-order kiosk and self-checkout (`/?kiosk=1`, `/?kiosk=scan`): their settings, placing an order from the screen (unpaid while it is paid there, or paid at the counter), cancelling an unfinished one and printing the order number on the receipt printer. |
| `bankqr.rs` | Payment codes for the restaurant's own bank account, with no provider: SEPA "GiroCode" (EPC QR) in euros, PayNow (SGQR) in Singapore dollars, UPI in rupees, Pix in reais and PromptPay in baht. Checks the bank details (IBAN check digits and the like) and builds each code. |
| `tables.rs` | Dining-room grid, table status, open bills and settling a table. |
| `service.rs` | Table service requests (assistance, water, bill). |
| `addons.rs` | The add-on catalog (guest features, payment services, extras), whether each is on for a restaurant, switching them, and `require` for routes of an add-on that is off. |
| `services.rs` | Booking sites (TheFork, OpenTable, Collins) and delivery apps (HubRise, Mergeport, iFood) connected with the restaurant's keys, one file per service under `services/`: connecting and checking keys, fetching bookings and orders on a timer and on request, saving them once (`external_service`, `external_id`), and telling the service when staff cancel a booking or change an order's status. |
| `couriers.rs` | Couriers for own delivery orders (DoorDash Drive with its self-signed token, Stuart; one file each under `couriers/`): sending and calling off a courier, and asking where each is every minute; a delivered order is completed. |
| `setup.rs` | The setup checklist: progress counted from the restaurant's data, and steps marked by hand, kept with the restaurant. |
| `reservations.rs` | The pure booking rules, the staff reservation book, reservation settings, guest bookings with emails, and the bookings calendar (iCalendar) at a private address for calendar apps. |
| `reports.rs` | Sales and activity report for a date range, the CSV order export with the tax included, and the end-of-day report with the cash count, tips and tax. |
| `waitlist.rs` | The walk-in waitlist: staff list, calling a party to its table, and the guest's join, status and leave. |
| `backup.rs` | Backup and restore of one restaurant as a JSON file (photos in base64), the same for SQLite and PostgreSQL. Restore replaces the restaurant's rows in one transaction and renumbers menu ids inside orders. |
| `staff.rs` | Team accounts managed by the owner. |
| `public.rs` | Everything guests call without signing in, under `/api/public/<slug>`. |
| `web.rs` | The embedded web app and security headers. A guest page (`/r/<slug>`) also gets the restaurant's title, description, link preview tags and schema.org `Restaurant` data (address, menu with prices, opening hours, booking and ordering links) in the page itself, for search engines and link previews. |

Unit tests sit next to the code they test (`cargo test`). The API checks in `docs/scripts` run against a started program, with SQLite and with PostgreSQL at the same time (each with its own program, ports and stand-ins), in the Checks workflow. `fake_providers.py` stands in for Stripe, SumUp, Mollie, PayPal, Razorpay, Mercado Pago and Paystack there (`STRIPE_API_BASE`, `SUMUP_API_BASE`, `MOLLIE_API_BASE`, `PAYPAL_API_BASE`, `RAZORPAY_API_BASE`, `MERCADOPAGO_API_BASE`, `PAYSTACK_API_BASE`), so payments are tested without accounts or the internet. `fake_services.py` does the same for the booking sites and delivery apps (`THEFORK_AUTH_URL`, `THEFORK_API_BASE`, `OPENTABLE_OAUTH_BASE`, `OPENTABLE_API_BASE`, `COLLINS_API_BASE`, `MERGEPORT_API_BASE`, `IFOOD_API_BASE`, `HUBRISE_OAUTH_BASE`, `HUBRISE_API_BASE`, `DOORDASH_API_BASE`, `STUART_API_BASE`).

### Web (`web/src`)

| Folder | Contents |
| --- | --- |
| `App.jsx`, `main.jsx` | Entry point and routing between the landing page, sign-in, password reset, dashboard, kitchen screen and guest page. |
| `lib/` | API client and session (`api.js`), the online demo's in-browser stand-in for the server (`demo/`, one file per area with the shared state in `demo/state.js`, only in demo builds), printing one part of a page (`print.js`), formatting and labels (`format.js`), hooks for polling, loading and actions (`hooks.js`), drag and drop for fingers and mice (`drag.jsx`), whether this device reaches TableMan and order request codes (`connection.js`, shown by `components/ConnectionBar.jsx`), guest page presets and dashboard sound alerts. |
| `styles/` | The styles. `main.jsx` imports the general ones in a fixed order, which the cascade depends on: `base.css` (tokens, base elements, layout), `landing.css`, `dashboard.css`, `guest.css` (guest page and its colour styles), `responsive.css`, `widgets.css`, `checkout.css`, `features.css`, `layouts.css`, `touch.css`, `kiosk.css`. Screens import their own (`home.css`, `floor.css`, `design.css`, `connection.css` and others). |
| `fonts/` | DM Sans and Instrument Serif (WOFF2, Latin and Latin Extended), built into the program so pages need no internet and load nothing from other sites. Their SIL Open Font License is in `web/public/fonts` and served with the app. |
| `components/` | Header, table QR card with printing, and the camera QR scanner. |
| `pages/` | Landing, sign-in and registration with "forgot password", and the reset-password page. |
| `dashboard/` | One file per dashboard tab. `live.jsx` polls active orders and requests every 10 seconds and shares them with the tabs, badges and alerts. `Dashboard.jsx` shows the tabs that the signed-in role may use. |
| `guest/` | Guest page with menu and ordering, live order tracking (`MyOrders.jsx`) and booking with availability (`Booking.jsx`). |

The large QR scanner library loads only when a guest opens the scanner, and React and the QR code generator are built into separate files that browsers keep cached between releases. `package-lock.json` pins every dependency, and ESLint (`npm run lint`) checks for undefined names, unused code and hook misuse. `public/manifest.webmanifest` serves the demo; the server answers `/manifest.webmanifest?start=...` itself (web.rs), so each screen a device adds to its home screen (an owner area, the kitchen display, checkout, a guest page) becomes its own app with its own name and start page; the kitchen display, checkout, kiosk and self-checkout open full screen (`"display": "fullscreen"`), the rest as a normal app window. `main.jsx` keeps the manifest link and the Apple title in step with the page shown. The server also makes the 192, 512 and 180 pixel PNG icons from `assets/icon-1024.png` on first request.

## Accounts and permissions

A restaurant is an `owners` row; the person who registered is its owner. The owner can add team accounts (`staff` table) with one of two roles:

| Capability | Staff | Manager | Owner |
| --- | :---: | :---: | :---: |
| Tables, kitchen, service requests, orders, payments, reservations | ✓ | ✓ | ✓ |
| Mark dishes sold out or available | ✓ | ✓ | ✓ |
| Edit the menu, guest page design, settings, opening hours | | ✓ | ✓ |
| Reports and CSV export, links and QR codes | | ✓ | ✓ |
| Team accounts, delete the restaurant | | | ✓ |

Every person signs in with their own email and password; emails are unique across owners and staff. The API issues a JWT signed with `JWT_SECRET` that lasts seven days. The token carries the restaurant id, the staff id for team accounts, and a token version. On every request the API reads the account from the database: deleted accounts are refused, a staff member's current role applies immediately, and a token whose version no longer matches is refused. Changing or resetting a password increments the version, which signs out every other session.

Password reset stores only a SHA-256 hash of a random token, valid for one hour and usable once. The reset link uses `PUBLIC_URL`, never the address of the request, so a reset email cannot point to another site. The "forgot password" response is the same whether or not the email exists.

## Guest ordering

1. A guest opens `/r/<slug>` from a shared link, or `/r/<slug>?table=N` from a table QR code. Older links with `?restaurant=<slug>` still work.
2. React loads the restaurant, menu and opening hours from `GET /api/public/<slug>`. Without a table, the guest chooses eat in, takeaway or, when enabled, restaurant delivery with contact details.
3. The guest adds dishes, optionally writes a note for the kitchen and chooses a payment preference. The API checks the table number, delivery details and payment preference against the settings, rejects unavailable dishes and calculates the total from stored prices. It saves item and currency snapshots with the order and returns a private tracking token. A table order marks an available table as occupied.
4. The browser keeps recent tracking tokens and polls `GET /api/public/<slug>/orders/<token>` to show progress: received, accepted, being prepared, ready.
5. At a table, guests can call for assistance, water or the bill. A repeat request while one is still open is not duplicated.

Staff can also place orders from the Tables tab. Those orders are marked as entered by staff.

### Paying online

When the owner has connected Stripe, Mollie, PayPal, Razorpay, Mercado Pago or Paystack (`PUT /api/payments/<provider>` with the key, checked with the provider before it is stored) and turned on online payment for it, the guest page offers **Pay online now**. One provider takes online payments at a time:

1. The order is saved with status `awaiting_payment`, which keeps it out of the kitchen, the open bills and the active order list. The guest's browser sends the guest page's own address as `return_url`; it must be on the host the guest used.
2. The program creates a payment page for the order total and the browser goes to it: a Stripe Checkout session (`POST /v1/checkout/sessions`), a Mollie payment (`POST /v2/payments`) or a PayPal order (`POST /v2/checkout/orders`, with a token from the app's client id and secret), a Razorpay payment link (`POST /v1/payment_links`), a Mercado Pago preference (`POST /checkout/preferences`, its payments found by `external_reference`) or a Paystack transaction (`POST /transaction/initialize`, checked with `/transaction/verify`). The page shows the methods the owner turned on with the provider.
3. The provider sends the guest back to the guest page. Tracking the order (`GET /api/public/<slug>/orders/<token>`) asks the provider about the payment; once it is paid, the order becomes `new`, paid, with method `online`, and reaches the kitchen. An approved PayPal order is captured at this point, with a fixed `PayPal-Request-Id` so it is captured once.
4. A background task checks open sessions every 20 seconds, in case the guest does not come back, and cancels online orders still unpaid after 35 minutes. `POST /api/public/<slug>/orders/<token>/pay` opens a new payment page for an unpaid order.

Because TableMan asks the provider rather than waiting for it to call, payments work without a public address or webhooks. Secret keys are never sent back to the browser and are left out of backup files.

### Card readers

Staff charge a table's open bill (`POST /api/terminal-payments` with `table_number`) or one order (`order_id`) on a reader of the restaurant's Stripe or SumUp account:

1. TableMan records which orders are unpaid now, their total and currency, in a `payments` row of kind `terminal`. One reader takes one payment at a time.
2. Stripe: a PaymentIntent for `card_present` is created and handed to the reader (`process_payment_intent`). SumUp: a checkout is sent to the reader (`/v0.1/merchants/<code>/readers/<id>/checkout`).
3. The staff screen asks for the result every two seconds (`GET /api/terminal-payments/<id>`), and a background task checks open payments every 20 seconds. TableMan asks the provider: the PaymentIntent and the reader's action at Stripe, the transaction by its `client_transaction_id` at SumUp.
4. When paid, the recorded orders are marked paid by card. If the table has nothing left to pay, its requests are closed and it is marked for cleaning, as settling does. Orders added during the payment stay unpaid.

A cancelled SumUp payment is still checked for 15 minutes, because the cancel can reach the reader after the guest has paid; a payment that went through is recorded. Payments with no answer for 15 minutes are given up. `SUMUP_API_BASE`, like `STRIPE_API_BASE`, points the calls at the checks' stand-in.

### Search engines

A guest page (`/r/<slug>`) is served with its own title, description, link preview tags, schema.org `Restaurant` data and, when the owner pasted one, Google Search Console's `google-site-verification` tag. `/robots.txt` lets crawlers read guest pages and keeps them out of `/api/` and the app's own pages; `/sitemap.xml` lists every restaurant's guest page at the address the crawler used.

### Checkout screen

`/?checkout=1` is a full-screen page for a tablet at the counter, signed in as a member of staff. `GET /api/checkout` lists the payment methods (`checkout::METHODS`) that fit the restaurant's currency and connected accounts, each shown once (through the online provider when two offer it), minus those the restaurant left off. `GET /api/checkout/bill?table=<n>` or `?order=<id>` gives the bill to review, item by item.

The guest's choice starts a bill payment (`POST /api/terminal-payments`) like a card reader payment, with a `method` instead of a `reader`:

- `stripe:wechat_pay`, `stripe:paynow`: a confirmed PaymentIntent of that type; the code from its `next_action` is shown for the guest's app to scan.
- Other `stripe:…` methods: a Checkout session limited to that method. `mollie:…`: a Mollie payment with that `method`. `paypal:paypal`, `razorpay:link`, `mercadopago:checkout`, `paystack:checkout`: the provider's payment page. A cancelled Mercado Pago or Paystack payment is still checked for 15 minutes, since its page cannot be closed. The payment page's address is shown as a code; the guest pays on the phone and comes back to the payment's receipt page (`/?receipt=<token>`), at the public address when TableMan is online, otherwise at the network address the screen sends.
- `cash`: no provider; paid when staff confirm with their password (`POST /api/terminal-payments/<id>/cash`) or when the orders are settled another way.

A payment can cover part of the bill: `people` (2–50) charges one equal share, rounded up, and `items` (name, price and count per line) charges the chosen dishes. The split is stored on the payment. When it is paid, `checkout::apply` marks the chosen items `"paid": true` in the orders' item JSON, or spreads a share over the orders from the oldest, and adds to each order's `paid_part`; an order whose `paid_part` reaches its total is paid. Bills, table totals and reports count `total - paid_part` as still open. While a split payment is pending, another payment for the same orders is refused (409), so two guests cannot pay the same dishes. A split paid in cash waits for staff to confirm it, even when the table is settled meanwhile.

The result is checked as for card readers; paid orders get the method `card`, `cash` or `online`. `GET /api/receipts/<token>` (no sign-in, the token is random) gives the receipt, checking an open payment first. `POST /api/terminal-payments/<id>/print` sends it as ESC/POS to the restaurant's receipt printer (TCP, port 9100 unless given). `POST /api/checkout/unlock` checks the signed-in person's password to leave the screen; a wrong password answers 400, not 401, so the screen stays signed in.

### Self-order kiosk and self-checkout

`/?kiosk=1` (ordering) and `/?kiosk=scan` (scanning barcodes) are one full-screen page for a tablet signed in as staff, behind the `kiosk` add-on. `GET /api/kiosk` gives its settings (ways to pay, eat in or takeaway, printing), changed by managers with `PUT /api/kiosk`. `POST /api/kiosk/orders` places the order through `orders::create_as` with the source `kiosk` or `self_checkout` and a `request_id`. Paid at the screen, it waits as `awaiting_payment` and is paid like a checkout bill (`POST /api/terminal-payments` with its `order_id`); once paid it becomes `new` (kiosk) or `completed` (self-checkout), so the kitchen only sees paid orders, and the payments sweep cancels one left unpaid. `POST /api/kiosk/orders/<id>/counter` sends it in unpaid instead, `/cancel` drops an unfinished one and `/print` prints the number ticket.

Every order placed through `orders::create_as` gets `daily_number`, one more than the highest since midnight in the restaurant's timezone, counted under the order lock. Menu items may carry a `barcode`, unique per restaurant.

## Kitchen and dining room

The dashboard polls active orders and open requests every 10 seconds. New ones raise a badge, a title counter and, when sound alerts are on, a chime and a browser notification. The kitchen board groups tickets by stage and highlights tickets older than 20 minutes. `/?kitchen=1` opens the board full screen for a kitchen display.

The Tables tab shows each table's status (available, occupied, reserved, cleaning), active orders, open requests, unpaid total and any confirmed booking in the next three hours. Opening a table shows its open bill. Settling records the payment method on every unpaid order, completes orders that were ready, closes the table's requests and marks the table for cleaning. Single orders can also be marked paid or unpaid on the Orders tab.

Settling a table records how it was paid. Card readers, the checkout screen and online payments charge through the restaurant's own provider accounts; see [Paying online](#paying-online), [Card readers](#card-readers) and [Checkout screen](#checkout-screen).

## Reservations

Managers set the restaurant time zone, the seating time per booking (default 90 minutes), the number of seats available for reservations (default four per table), weekly opening hours and whether available bookings are confirmed automatically.

- **With opening hours**, the guest picks a party size and date, and `GET /api/public/<slug>/availability` returns start times every 30 minutes. A time is offered when the whole seating fits inside an opening period and the guests already booked during that seating, plus the new party, stay within the seat count. Pending, confirmed and seated bookings count toward capacity. The API checks the same rules again when the request arrives, holding the server's write lock so two guests cannot take the last seats at once.
- **Without opening hours**, guests may request any future time and staff decide.

Requests are `pending` unless automatic confirmation is on. Staff can confirm, decline, mark seated or no-show, cancel and assign a table. Phone bookings entered by staff are confirmed without availability checks. Guests receive a private link where they can see the status and cancel a future booking. When the guest's contact is an email address, they receive an email on request, confirmation, decline and cancellation. The owner receives an email for each new request and each guest cancellation.

The booking rules at the top of `reservations.rs` have no I/O and are covered by unit tests, including daylight-saving gaps and overlapping bookings.

## Email

When `MAIL_HOST` is set, the program sends plain-text email through that SMTP server in the background, so a slow mail server never delays a request. When it is empty, each message is written to the program's output instead, which is how password reset works on a local machine. Email is used for password reset and reservation updates.

## Reports

The Reports tab covers a date range in the restaurant's time zone. Revenue counts completed orders; the report also shows how much of that was recorded as paid, the average order, daily revenue, the ten best-selling dishes, completed orders by type, all orders by status, reservations with guest and no-show counts, and table requests. The CSV export lists every order in the range. Cells that a spreadsheet would treat as a formula are prefixed with an apostrophe.

### End of day

`GET /api/reports/day?date=` gives one day's takings in the restaurant's time zone: orders paid that day (minus parts paid earlier by split) and paid split payments, grouped by method into cash, card, online and app payments, other and not recorded. Expected cash is the cash part. `POST /api/reports/day/close` stores the counted cash, the expected cash at that moment, a note and who closed it in `day_closes`, one row per day. `POST /api/reports/day/print` sends the report to the receipt printer.

## Menu languages and the waitlist

`GET`/`PUT /api/menu/languages` hold the menu's base language, up to eight more from `menu::LANGUAGES`, and translated category names, in `owners.menu_languages`. Each dish keeps `translations` as `{"<code>": {"name", "description", "allergens"}}`. The guest page picks the stored language, else the browser's, and falls back field by field to the base language; right-to-left languages set `dir="rtl"` on the menu.

The waitlist (`owners.waitlist_enabled`) is a table of parties with a random guest token. Guests join with `POST /api/public/<slug>/waitlist` and poll `GET /api/public/<slug>/waitlist/<token>` every 10 seconds, which gives their status and the number of parties ahead, never the contact details. Staff use `/api/waitlist`; calling a party records the time and emails the guest when the contact is an email address. Parties older than 12 hours are left out.

## Database

| Table | Contents |
| --- | --- |
| `owners` | Restaurant and owner account: credentials, settings, guest page design, time zone and reservation rules. |
| `staff` | Team accounts with role and token version. |
| `password_resets` | Hashed single-use reset tokens. |
| `menu` | Dishes with price, category, allergens, availability, display position and optional photo. |
| `orders` | Item snapshots, total, currency, type, delivery details, note, status, payment status and method, tracking token, source. |
| `service_requests` | Table requests and when they were completed. |
| `restaurant_tables` | Staff-selected status per table number. |
| `reservations` | Guest, contact, party size, start time, status, note, assigned table, guest token. |
| `opening_hours` | Weekly opening periods per restaurant. |
| `restaurant_provider_preferences` | No longer used (the add-ons replaced it); kept so older backups restore. |
| `payment_accounts` | The owner's connected payment providers: secret key, account name, SumUp merchant code or PayPal client id, whether it is a test account and whether guests pay online with it (Stripe, Mollie or PayPal; one at a time). |
| `waitlist` | Walk-in parties: name, size, contact, status (`waiting`, `called`, `seated`, `left`), table, guest token and times. |
| `day_closes` | One row per closed day: cash counted and expected, note, who closed it and when. |
| `payments` | Each payment attempt (with its split, if any), online (`kind` `online`, a Stripe Checkout session) or a bill payment (`terminal`: the method, the reader or the code shown, the table or order and the order ids it covers, and the receipt token): provider reference, amount, currency, status (`pending`, `paid`, `failed`, `cancelled`, `expired`) and the provider's message. |

Deleting a restaurant deletes its rows in every table. Prices are integer hundredths of the restaurant currency. Changing currency does not convert menu prices; past orders keep the currency they were placed in. Photos (JPEG or PNG, under 5 MB and 25 megapixels, decoded to verify them) are stored in the database, so a backup includes them. Image URLs contain a content hash, so browsers cache them for a year.

The same SQL runs on both databases, so the schema keeps to what both support: times are whole milliseconds since 1970 (UTC), yes/no values are `0` or `1`, opening hours are `HH:MM` text and order items are JSON text. SQLite runs with a single connection in WAL mode. Changes that read and then write, such as placing an order or booking the last seats, run one at a time under a lock inside the program.

### Migrations

Migrations are numbered SQL files listed in `MIGRATIONS` in `db.rs`; they are in `src/migrations/`: `schema.sql` is the first, then `migration-2.sql`, `migration-3.sql` and so on. At startup the program applies, in one transaction, every migration newer than the version recorded in the `tableman_schema` table. A schema change goes in a new file with the next number; never edit one that has already been applied. Back up the data folder (or run `pg_dump`) before upgrading. PostgreSQL databases from the earlier Java version of TableMan are not converted: the program refuses to start against one.

## Security measures

- Passwords are hashed with bcrypt. Tokens are signed with HS256; the program refuses to start with a `JWT_SECRET` shorter than 32 bytes, and without one it generates a random secret and keeps it in the data folder.
- Sign-in, registration, password reset and guest submissions are rate-limited per client address (`RATE_LIMIT_PER_MINUTE`, four times that for guest submissions, because guests often share venue Wi-Fi). Sign-in is also limited to 10 attempts per email per minute, and reset emails to three per email per minute. The limiter is in memory, so it applies per running program.
- Every query is parameterised. Every owner query is scoped to the signed-in restaurant. Guests reach orders and reservations only through unguessable tokens.
- Uploaded images are decoded before they are stored. Google review links must be HTTPS on a Google host.
- Unexpected errors are logged on the server and return a generic message.
- Behind the Cloudflare tunnel, guests' requests arrive from this computer, so rate limits use the guest address Cloudflare reports (`CF-Connecting-IP`), trusted only on requests from this computer itself. The tunnel token is kept in `tunnel.json` in the data folder, readable only by the user running TableMan, and passed to `cloudflared` in its environment rather than on the command line. The email password in `settings.json` is kept the same way and never sent back to the browser.
- The bookings calendar is public to anyone with its address, which holds a random token; managers can replace it, which stops the old address.

## Deploying beyond one machine

The same program runs on a server: the `tableman-linux-x64-server` download has no window. A public deployment needs HTTPS in front of the program (camera scanning also requires it, and set `TRUST_PROXY=true` behind the proxy), a strong `JWT_SECRET`, PostgreSQL or regular backups of the data folder, and a shared rate limiter at the load balancer when more than one copy runs. This repository does not provision cloud resources.

## Not included

- Online payment providers other than Stripe, Mollie, PayPal, Razorpay, Mercado Pago and Paystack, card readers other than Stripe's and SumUp's, and sending orders to delivery platforms. Provider choices in settings are recorded preferences only.
- Native mobile apps. The web app is responsive and installable to the home screen.
- Push notifications when the dashboard is closed, and SMS.
- Accounts for guests. Guests stay anonymous; their browser remembers their own orders and reservations.
