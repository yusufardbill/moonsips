-- Skema awal MoonSips Pre-Order (TRD §5).
-- Catatan: `PRAGMA foreign_keys = ON` tidak ditaruh di sini karena sqlx
-- menjalankan migrasi di dalam transaksi (PRAGMA itu diabaikan di transaksi)
-- dan PRAGMA berlaku per koneksi. FK diaktifkan lewat SqliteConnectOptions
-- di src/db/mod.rs (lihat ADR-003).

CREATE TABLE products (
    id         INTEGER PRIMARY KEY,
    name       TEXT    NOT NULL UNIQUE,
    price      INTEGER NOT NULL CHECK (price >= 0),
    active     INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE batches (
    id            INTEGER PRIMARY KEY,
    name          TEXT NOT NULL,
    delivery_date TEXT NOT NULL,                 -- YYYY-MM-DD
    status        TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','closed')),
    created_at    TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE customers (
    id    INTEGER PRIMARY KEY,
    name  TEXT NOT NULL,
    phone TEXT UNIQUE                            -- sudah dinormalisasi: 628xxx
);

CREATE TABLE orders (
    id          INTEGER PRIMARY KEY,
    batch_id    INTEGER NOT NULL REFERENCES batches(id),
    customer_id INTEGER NOT NULL REFERENCES customers(id),
    shipping    INTEGER NOT NULL DEFAULT 0 CHECK (shipping >= 0),
    pay_status  TEXT    NOT NULL DEFAULT 'unpaid' CHECK (pay_status IN ('unpaid','paid')),
    pay_code    TEXT    NOT NULL UNIQUE,         -- 10 karakter acak untuk halaman bayar
    note        TEXT,
    created_at  TEXT    NOT NULL DEFAULT (datetime('now')),
    UNIQUE (batch_id, customer_id)
);

CREATE TABLE order_items (
    id         INTEGER PRIMARY KEY,
    order_id   INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    product_id INTEGER NOT NULL REFERENCES products(id),
    qty        INTEGER NOT NULL CHECK (qty >= 1),
    unit_price INTEGER NOT NULL
);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,                      -- 'bill_template', 'qris_path'
    value TEXT NOT NULL
);

CREATE INDEX idx_orders_batch ON orders(batch_id);
CREATE INDEX idx_order_items_order ON order_items(order_id);
