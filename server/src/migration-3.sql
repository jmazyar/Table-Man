-- Online payments. A restaurant's account with a payment provider (its secret API key, which the
-- API never returns), and each payment started with a provider.
CREATE TABLE payment_accounts (
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    secret TEXT NOT NULL,
    account_name TEXT,
    online_enabled {INT} NOT NULL DEFAULT 1,
    created_at {INT} NOT NULL,
    PRIMARY KEY (owner_id, provider)
);

CREATE TABLE payments (
    id {ID},
    owner_id {INT} NOT NULL REFERENCES owners(id) ON DELETE CASCADE,
    order_id {INT},
    provider TEXT NOT NULL,
    reference TEXT NOT NULL,
    amount {INT} NOT NULL,
    currency TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at {INT} NOT NULL,
    updated_at {INT} NOT NULL
);
CREATE INDEX payments_status_idx ON payments(status, created_at);
CREATE INDEX payments_order_idx ON payments(order_id)
