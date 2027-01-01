-- What kind of place the restaurant is (restaurant.rs, save_settings): a café, a restaurant with
-- tables, takeaway and delivery, or a bar. The dashboard suggests add-ons and orders its start
-- page by it. Empty for restaurants set up before it was asked.
ALTER TABLE owners ADD COLUMN shop_kind TEXT
