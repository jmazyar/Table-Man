-- Restaurants can switch off guest ordering or online reservations when they do not use them.
-- Placeholders and rules as in schema.sql.
ALTER TABLE owners ADD COLUMN ordering_enabled {INT} NOT NULL DEFAULT 1;
ALTER TABLE owners ADD COLUMN reservations_enabled {INT} NOT NULL DEFAULT 1
