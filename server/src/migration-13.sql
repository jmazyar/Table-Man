-- The brand kit (restaurant.rs, design): the restaurant's own main colour (else its colour style's),
-- whether pages built from it are light, dark or follow the guest's phone, and its logo, which
-- also makes the home screen icons.
ALTER TABLE owners ADD COLUMN brand_color TEXT;
ALTER TABLE owners ADD COLUMN brand_mode TEXT;
ALTER TABLE owners ADD COLUMN logo {BLOB};
ALTER TABLE owners ADD COLUMN logo_type TEXT;
ALTER TABLE owners ADD COLUMN logo_hash TEXT
