-- A payment that needs the restaurant's attention: paid after its order was cancelled, or more
-- than was left to pay. "attention" says why, "refund" is what to give back, "resolved_at" when
-- someone marked it handled.
ALTER TABLE payments ADD COLUMN attention TEXT;
ALTER TABLE payments ADD COLUMN refund {INT} NOT NULL DEFAULT 0;
ALTER TABLE payments ADD COLUMN resolved_at {INT};
-- Setup checklist steps the restaurant marked done, as a JSON object, so every device sees them
ALTER TABLE owners ADD COLUMN setup_done TEXT
