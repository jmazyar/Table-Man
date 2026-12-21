-- Whether tax is added on top of menu prices at checkout (as sales tax in the United States) rather than included in them
ALTER TABLE owners ADD COLUMN tax_added {INT} NOT NULL DEFAULT 0
