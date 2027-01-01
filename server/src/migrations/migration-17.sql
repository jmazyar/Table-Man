-- Indexes for lookups that grew with payments and reports: a restaurant's payments by state (the
-- checkout screen, the card reader and the sweep that expires old ones), and its orders by the
-- time they were paid (day close and reports).
CREATE INDEX payments_owner_status_idx ON payments (owner_id, status);
CREATE INDEX orders_owner_paid_idx ON orders (owner_id, paid_at)
