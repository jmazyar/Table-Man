-- A courier booked for one of the restaurant's own delivery orders (see couriers.rs): which
-- courier service, its id for the delivery, the last status it gave and its tracking page.
ALTER TABLE orders ADD COLUMN courier TEXT;
ALTER TABLE orders ADD COLUMN courier_id TEXT;
ALTER TABLE orders ADD COLUMN courier_status TEXT;
ALTER TABLE orders ADD COLUMN courier_url TEXT
