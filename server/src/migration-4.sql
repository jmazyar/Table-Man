-- Card terminals. A SumUp account also needs its merchant code. Payments now include card
-- reader payments (kind 'terminal') for a table's bill or one order: the orders they cover (as a
-- JSON list of ids), the reader and the provider's message when a payment fails.
ALTER TABLE payment_accounts ADD COLUMN merchant_code TEXT;
ALTER TABLE payments ADD COLUMN kind TEXT NOT NULL DEFAULT 'online';
ALTER TABLE payments ADD COLUMN table_number {INT};
ALTER TABLE payments ADD COLUMN order_ids TEXT;
ALTER TABLE payments ADD COLUMN reader TEXT;
ALTER TABLE payments ADD COLUMN message TEXT
