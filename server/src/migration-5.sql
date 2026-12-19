-- Restaurant details for Google and other search engines: the address, phone number and kind of
-- food, shown on the guest page and in its structured data (web.rs).
ALTER TABLE owners ADD COLUMN address TEXT;
ALTER TABLE owners ADD COLUMN phone TEXT;
ALTER TABLE owners ADD COLUMN cuisine TEXT;
-- The code from Google Search Console's HTML tag, shown on the guest page so Google confirms it.
ALTER TABLE owners ADD COLUMN google_verification TEXT;

-- More online payment providers. PayPal needs a client id next to its secret (kept in
-- merchant_code), and whether the account is a sandbox one, which its key does not show.
ALTER TABLE payment_accounts ADD COLUMN test_mode {INT} NOT NULL DEFAULT 0
;

-- The checkout screen. A bill payment (kind 'terminal') now has a method: a card reader, cash, or
-- a QR code the guest scans (method such as 'stripe:wechat_pay', qr is what the code holds); and a
-- token for its receipt page. The restaurant chooses which methods the screen offers and may have
-- a network receipt printer.
ALTER TABLE payments ADD COLUMN method TEXT;
ALTER TABLE payments ADD COLUMN qr TEXT;
ALTER TABLE payments ADD COLUMN receipt_token TEXT;
CREATE INDEX payments_receipt_idx ON payments(receipt_token);
ALTER TABLE owners ADD COLUMN checkout_hidden TEXT;
ALTER TABLE owners ADD COLUMN receipt_printer TEXT
