-- Add-ons a restaurant turned on or off (see addons.rs). Without a row, the add-on's default
-- applies; the older switches (ordering_enabled and so on) stay in owners. A connected service
-- keeps its settings (such as its store id) as JSON, and its keys separately, never in backups.
CREATE TABLE addons (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    addon_id TEXT NOT NULL,
    enabled {INT} NOT NULL,
    settings TEXT,
    secret TEXT,
    updated_at {INT} NOT NULL,
    PRIMARY KEY (owner_id, addon_id)
);
-- Orders and bookings that came from another service: which one, and its own id for them, so each
-- arrives once and status changes can be sent back.
ALTER TABLE orders ADD COLUMN external_service TEXT;
ALTER TABLE orders ADD COLUMN external_id TEXT;
CREATE UNIQUE INDEX orders_external_idx ON orders(owner_id, external_service, external_id);
ALTER TABLE reservations ADD COLUMN external_service TEXT;
ALTER TABLE reservations ADD COLUMN external_id TEXT;
CREATE UNIQUE INDEX reservations_external_idx ON reservations(owner_id, external_service, external_id)
