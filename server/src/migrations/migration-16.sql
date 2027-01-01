-- The self-order kiosk and self-checkout (kiosk.rs). Orders get a short number that starts again
-- at 1 each day in the restaurant's time zone, for guests to listen for and staff to call out.
-- Menu items get an optional barcode, scanned at the self-checkout. The kiosk's settings: which
-- ways to pay it offers, whether it prints numbers, and eat here or take away.
ALTER TABLE orders ADD COLUMN daily_number {INT};
ALTER TABLE menu ADD COLUMN barcode TEXT;
CREATE INDEX menu_barcode ON menu (owner_id, barcode);
ALTER TABLE owners ADD COLUMN kiosk_settings TEXT
