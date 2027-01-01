-- Split bills at the checkout screen. paid_part is the money already paid toward an order by
-- part payments, and a part payment's split says what it covers: an equal share of the bill
-- or chosen items (checkout.rs, terminals.rs).
ALTER TABLE orders ADD COLUMN paid_part {INT} NOT NULL DEFAULT 0;
ALTER TABLE payments ADD COLUMN split TEXT;

-- Menus in other languages: the restaurant's languages with its category names, and each dish's
-- name, description and allergens in those languages (menu.rs).
ALTER TABLE owners ADD COLUMN menu_languages TEXT;
ALTER TABLE menu ADD COLUMN translations TEXT;

-- A waitlist for walk-in guests, who join from a QR code at the door (waitlist.rs).
ALTER TABLE owners ADD COLUMN waitlist_enabled {INT} NOT NULL DEFAULT 0;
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
)
