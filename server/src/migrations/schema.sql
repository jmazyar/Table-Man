-- The starting schema (version 1). Later changes go in migration-2.sql, migration-3.sql and so on,
-- listed in db.rs. Never edit a file that may already have been applied to a database.
-- One schema for SQLite and PostgreSQL. {ID}, {INT} and {BLOB} are replaced with each database's
-- types. Times are stored as milliseconds since 1970 (UTC), yes/no values as 0 or 1, opening hours
-- as HH:MM text and order items as JSON text, so the same SQL works on both databases.
-- Semicolons separate statements, so they must not appear anywhere else in this file.
-- Comment lines must start with two dashes (db.rs drops them before running the SQL).

CREATE TABLE owners (
    id {ID},
    email TEXT NOT NULL UNIQUE,
    password TEXT NOT NULL,
    name TEXT NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    tables_count {INT} NOT NULL DEFAULT 1,
    currency TEXT NOT NULL DEFAULT 'EUR',
    delivery_enabled {INT} NOT NULL DEFAULT 0,
    google_review_url TEXT,
    country_code TEXT,
    accept_cash {INT} NOT NULL DEFAULT 1,
    accept_card {INT} NOT NULL DEFAULT 1,
    hero_color TEXT NOT NULL DEFAULT '#355e43',
    hero_message TEXT NOT NULL DEFAULT 'Make yourself at home. Good food is just a few taps away.',
    hero_style TEXT NOT NULL DEFAULT 'garden',
    hero_image {BLOB},
    hero_image_type TEXT,
    hero_image_hash TEXT,
    token_version {INT} NOT NULL DEFAULT 0,
    timezone TEXT NOT NULL DEFAULT 'UTC',
    reservation_duration_minutes {INT} NOT NULL DEFAULT 90,
    reservation_capacity {INT},
    reservation_auto_confirm {INT} NOT NULL DEFAULT 0,
    created_at {INT} NOT NULL,
    -- Switches for restaurants that do not use guest ordering or online reservations.
    ordering_enabled {INT} NOT NULL DEFAULT 1,
    reservations_enabled {INT} NOT NULL DEFAULT 1,
    -- Details for Google and other search engines, shown on the guest page and in its structured
    -- data (web.rs), and the code from Google Search Console's HTML tag, so Google confirms the page.
    address TEXT,
    phone TEXT,
    cuisine TEXT,
    google_verification TEXT,
    -- Payment methods the checkout screen hides, and a network receipt printer.
    checkout_hidden TEXT,
    receipt_printer TEXT,
    -- Menu languages with their category names (menu.rs).
    menu_languages TEXT,
    -- The waitlist for walk-in guests (waitlist.rs).
    waitlist_enabled {INT} NOT NULL DEFAULT 0,
    -- Bank transfer details (JSON) for payment codes the restaurant's own bank app accepts.
    bank_details TEXT,
    -- Tax in menu prices, in hundredths of a percent (1900 is 19 percent), and its name on receipts.
    tax_rate {INT} NOT NULL DEFAULT 0,
    tax_label TEXT,
    -- Tip buttons on the checkout screen.
    tips_enabled {INT} NOT NULL DEFAULT 0,
    -- A network printer for kitchen tickets.
    kitchen_printer TEXT,
    -- The private address of the bookings calendar.
    calendar_token TEXT,
    -- The guest page layout: classic, menu, gallery, bold or minimal.
    guest_layout TEXT NOT NULL DEFAULT 'classic',
    -- 1 when tax is added on top of menu prices at checkout (as sales tax in the United States).
    tax_added {INT} NOT NULL DEFAULT 0,
    -- Setup checklist steps marked done (JSON object), so every device sees them.
    setup_done TEXT,
    -- The brand kit (restaurant.rs): main colour (else the colour style's), light, dark or
    -- following the guest's phone, and the logo, which also makes the home screen icons.
    brand_color TEXT,
    brand_mode TEXT,
    logo {BLOB},
    logo_type TEXT,
    logo_hash TEXT,
    -- What kind of place it is (café, restaurant, takeaway and delivery, bar), which decides the
    -- suggested add-ons and the dashboard start page. Empty until asked.
    shop_kind TEXT,
    -- Kiosk settings (kiosk.rs): ways to pay, printed numbers, eat here or take away.
    kiosk_settings TEXT
);

-- Staff accounts belong to one restaurant and sign in with their own credentials.
CREATE TABLE staff (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    email TEXT NOT NULL UNIQUE,
    password TEXT NOT NULL,
    name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('manager', 'staff')),
    token_version {INT} NOT NULL DEFAULT 0,
    created_at {INT} NOT NULL
);
CREATE INDEX staff_owner_idx ON staff(owner_id);

-- Single-use password reset tokens. Only a SHA-256 hash of the token is stored.
CREATE TABLE password_resets (
    token_hash TEXT PRIMARY KEY,
    account_type TEXT NOT NULL CHECK (account_type IN ('owner', 'staff')),
    account_id {INT} NOT NULL,
    expires_at {INT} NOT NULL,
    used {INT} NOT NULL DEFAULT 0
);

CREATE TABLE menu (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    price {INT} NOT NULL CHECK (price >= 0),
    category TEXT NOT NULL DEFAULT '',
    allergens TEXT NOT NULL DEFAULT '',
    available {INT} NOT NULL DEFAULT 1,
    position {INT} NOT NULL DEFAULT 0,
    photo {BLOB},
    photo_type TEXT,
    photo_hash TEXT,
    -- Name, description and allergens in the restaurant's other languages (JSON, menu.rs).
    translations TEXT,
    -- An optional barcode, scanned at the self-checkout (kiosk.rs).
    barcode TEXT
);
CREATE INDEX menu_owner_idx ON menu(owner_id, position);
CREATE INDEX menu_barcode ON menu (owner_id, barcode);

CREATE TABLE orders (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    table_number {INT},
    -- The dishes as JSON. When tax is added on top of prices, each carries its price with tax and
    -- its menu price (net).
    items TEXT NOT NULL,
    total {INT} NOT NULL,
    currency TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'new',
    fulfillment TEXT NOT NULL,
    payment_method TEXT,
    payment_status TEXT NOT NULL DEFAULT 'unpaid',
    paid_at {INT},
    delivery_name TEXT,
    delivery_phone TEXT,
    delivery_address TEXT,
    note TEXT,
    public_token TEXT NOT NULL UNIQUE,
    source TEXT NOT NULL DEFAULT 'guest',
    created_at {INT} NOT NULL,
    updated_at {INT} NOT NULL,
    -- Money already paid toward the order by part payments of a split bill (checkout.rs).
    paid_part {INT} NOT NULL DEFAULT 0,
    -- The tax rate when the order was placed.
    tax_rate {INT} NOT NULL DEFAULT 0,
    -- An order from another service: which one and its own id, so each arrives once and status
    -- changes can be sent back.
    external_service TEXT,
    external_id TEXT,
    -- A courier booked for the restaurant's own delivery (couriers.rs): the courier service, its id
    -- for the delivery, the last status it gave and its tracking page.
    courier TEXT,
    courier_id TEXT,
    courier_status TEXT,
    courier_url TEXT,
    -- A code the ordering device made, so sending the same order again after a dropped connection
    -- finds the first one instead of making a second (orders.rs).
    request_id TEXT,
    -- A short number that starts again at 1 each day in the restaurant's time zone, for guests to
    -- listen for and staff to call out (kiosk.rs).
    daily_number {INT}
);
CREATE INDEX orders_owner_status_idx ON orders(owner_id, status);
CREATE INDEX orders_owner_created_idx ON orders(owner_id, created_at);
CREATE UNIQUE INDEX orders_external_idx ON orders(owner_id, external_service, external_id);
CREATE INDEX orders_request ON orders (owner_id, request_id);
-- Day close and reports look up orders by the time they were paid.
CREATE INDEX orders_owner_paid_idx ON orders (owner_id, paid_at);

-- Guest requests from a table: assistance, water or the bill.
CREATE TABLE service_requests (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    table_number {INT} NOT NULL,
    request_type TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'new',
    created_at {INT} NOT NULL,
    completed_at {INT}
);
CREATE INDEX service_requests_owner_status_idx ON service_requests(owner_id, status);

CREATE TABLE restaurant_tables (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    table_number {INT} NOT NULL CHECK (table_number > 0),
    status TEXT NOT NULL DEFAULT 'available',
    PRIMARY KEY (owner_id, table_number)
);

CREATE TABLE restaurant_provider_preferences (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    country_code TEXT NOT NULL,
    provider_id TEXT NOT NULL,
    PRIMARY KEY (owner_id, country_code, provider_id)
);

CREATE TABLE reservations (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    guest_name TEXT NOT NULL,
    contact TEXT NOT NULL,
    party_size {INT} NOT NULL,
    starts_at {INT} NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    note TEXT,
    table_number {INT},
    public_token TEXT NOT NULL UNIQUE,
    created_at {INT} NOT NULL,
    -- A booking from another service: which one and its own id for it.
    external_service TEXT,
    external_id TEXT
);
CREATE INDEX reservations_owner_start_idx ON reservations(owner_id, starts_at);
CREATE UNIQUE INDEX reservations_external_idx ON reservations(owner_id, external_service, external_id);

-- Weekly opening hours used for reservation availability. Weekday follows ISO-8601 (1 = Monday).
CREATE TABLE opening_hours (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    weekday {INT} NOT NULL CHECK (weekday BETWEEN 1 AND 7),
    opens TEXT NOT NULL,
    closes TEXT NOT NULL CHECK (closes > opens),
    PRIMARY KEY (owner_id, weekday, opens)
);

-- A restaurant's account with a payment provider. The secret API key is never returned by the API.
CREATE TABLE payment_accounts (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    secret TEXT NOT NULL,
    account_name TEXT,
    online_enabled {INT} NOT NULL DEFAULT 1,
    created_at {INT} NOT NULL,
    -- SumUp's merchant code, or PayPal's client id.
    merchant_code TEXT,
    -- 1 for a sandbox account, which the key alone does not show (PayPal).
    test_mode {INT} NOT NULL DEFAULT 0,
    PRIMARY KEY (owner_id, provider)
);

-- Each payment: online with a provider (kind 'online') or a bill payment at the checkout screen
-- or a card reader (kind 'terminal') for a table's bill or one order.
CREATE TABLE payments (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    order_id {INT},
    provider TEXT NOT NULL,
    reference TEXT NOT NULL,
    amount {INT} NOT NULL,
    currency TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at {INT} NOT NULL,
    updated_at {INT} NOT NULL,
    kind TEXT NOT NULL DEFAULT 'online',
    table_number {INT},
    -- The orders a bill payment covers, as a JSON list of ids.
    order_ids TEXT,
    -- The card reader, and the provider's message when a payment fails.
    reader TEXT,
    message TEXT,
    -- How a bill payment is paid: card reader, cash or a QR code (such as 'stripe:wechat_pay'),
    -- what the QR code holds, and the token of its receipt page.
    method TEXT,
    qr TEXT,
    receipt_token TEXT,
    -- What a part payment covers: an equal share of the bill or chosen items (JSON).
    split TEXT,
    -- A tip paid with a bill payment, included in its amount.
    tip {INT} NOT NULL DEFAULT 0,
    -- Why the payment needs attention (paid after its order was cancelled, or more than was left
    -- to pay), what to give back, and when someone marked it handled.
    attention TEXT,
    refund {INT} NOT NULL DEFAULT 0,
    resolved_at {INT}
);
CREATE INDEX payments_status_idx ON payments(status, created_at);
CREATE INDEX payments_order_idx ON payments(order_id);
CREATE INDEX payments_receipt_idx ON payments(receipt_token);
-- The checkout screen, the card reader and the sweep that expires old payments look them up by state.
CREATE INDEX payments_owner_status_idx ON payments (owner_id, status);

-- The waitlist for walk-in guests, who join from a QR code at the door (waitlist.rs).
CREATE TABLE waitlist (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    guest_name TEXT NOT NULL,
    party_size {INT} NOT NULL,
    contact TEXT,
    status TEXT NOT NULL DEFAULT 'waiting',
    table_number {INT},
    public_token TEXT NOT NULL UNIQUE,
    created_at {INT} NOT NULL,
    called_at {INT},
    updated_at {INT} NOT NULL
);
CREATE INDEX waitlist_owner_idx ON waitlist(owner_id, created_at);

-- Closing the day: the cash counted against what the day's payments say should be there (reports.rs).
CREATE TABLE day_closes (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    day TEXT NOT NULL,
    currency TEXT NOT NULL,
    counted_cash {INT} NOT NULL,
    expected_cash {INT} NOT NULL,
    note TEXT,
    closed_by TEXT NOT NULL,
    closed_at {INT} NOT NULL,
    PRIMARY KEY (owner_id, day)
);

-- Add-ons a restaurant turned on or off (addons.rs). Without a row the add-on's default applies.
-- The older switches (ordering_enabled and so on) stay in owners. A connected service keeps its
-- settings (such as its store id) as JSON, and its keys separately, never in backups.
CREATE TABLE addons (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    addon_id TEXT NOT NULL,
    enabled {INT} NOT NULL,
    settings TEXT,
    secret TEXT,
    updated_at {INT} NOT NULL,
    PRIMARY KEY (owner_id, addon_id)
)
