-- One schema for SQLite and PostgreSQL. {ID}, {INT} and {BLOB} are replaced with each database's
-- types. Times are stored as milliseconds since 1970 (UTC), yes/no values as 0 or 1, opening hours
-- as HH:MM text and order items as JSON text, so the same SQL works on both databases.
-- Semicolons separate statements, so they must not appear anywhere else in this file.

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
    created_at {INT} NOT NULL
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
    photo_hash TEXT
);
CREATE INDEX menu_owner_idx ON menu(owner_id, position);

CREATE TABLE orders (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    table_number {INT},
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
    updated_at {INT} NOT NULL
);
CREATE INDEX orders_owner_status_idx ON orders(owner_id, status);
CREATE INDEX orders_owner_created_idx ON orders(owner_id, created_at);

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
    created_at {INT} NOT NULL
);
CREATE INDEX reservations_owner_start_idx ON reservations(owner_id, starts_at);

-- Weekly opening hours used for reservation availability. Weekday follows ISO-8601 (1 = Monday).
CREATE TABLE opening_hours (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    weekday {INT} NOT NULL CHECK (weekday BETWEEN 1 AND 7),
    opens TEXT NOT NULL,
    closes TEXT NOT NULL CHECK (closes > opens),
    PRIMARY KEY (owner_id, weekday, opens)
)
