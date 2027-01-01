-- Bank transfer details for payment codes the restaurant's own bank app accepts, without a payment provider (JSON)
ALTER TABLE owners ADD COLUMN bank_details TEXT;
-- Tax included in menu prices, in hundredths of a percent (1900 is 19 percent), and its name on receipts
ALTER TABLE owners ADD COLUMN tax_rate {INT} NOT NULL DEFAULT 0;
ALTER TABLE owners ADD COLUMN tax_label TEXT;
-- Tip buttons on the checkout screen
ALTER TABLE owners ADD COLUMN tips_enabled {INT} NOT NULL DEFAULT 0;
-- A network printer for kitchen tickets
ALTER TABLE owners ADD COLUMN kitchen_printer TEXT;
-- The private address of the bookings calendar
ALTER TABLE owners ADD COLUMN calendar_token TEXT;
-- The tax rate when the order was placed
ALTER TABLE orders ADD COLUMN tax_rate {INT} NOT NULL DEFAULT 0;
-- A tip paid with a bill payment, included in its amount
ALTER TABLE payments ADD COLUMN tip {INT} NOT NULL DEFAULT 0
