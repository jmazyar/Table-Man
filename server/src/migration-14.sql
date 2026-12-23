-- A code the device that placed an order made for it (orders.rs, create): sending the same order
-- again, after the connection dropped before the answer came, finds the first one instead of
-- making a second.
ALTER TABLE orders ADD COLUMN request_id TEXT;
CREATE INDEX orders_request ON orders (owner_id, request_id)
