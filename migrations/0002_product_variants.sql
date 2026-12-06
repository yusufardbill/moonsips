-- Revisi "Kelola Menu": satu menu punya beberapa opsi ukuran, masing-masing
-- dengan harga sendiri (docs/stock_revisi.html, ADR-013).
--
-- Migrasi baru (bukan mengedit 0001) supaya database yang sudah terlanjur
-- dibuat tetap bisa di-upgrade: sqlx menolak jalan kalau isi migrasi lama berubah.

CREATE TABLE product_variants (
    id         INTEGER PRIMARY KEY,
    product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    name       TEXT    NOT NULL,                 -- "Reguler", "Large", "250 ml"
    price      INTEGER NOT NULL CHECK (price >= 0),
    sort_order INTEGER NOT NULL DEFAULT 0,
    -- Ukuran yang dihapus admin tapi sudah dipakai di order lama tidak
    -- benar-benar dihapus (riwayat order tetap utuh), hanya disembunyikan.
    archived   INTEGER NOT NULL DEFAULT 0
);

-- Nama ukuran unik per menu (tidak peka huruf besar/kecil), hanya di antara
-- ukuran yang masih aktif — "Large" yang diarsipkan boleh dibuat ulang.
CREATE UNIQUE INDEX idx_variants_name
    ON product_variants(product_id, name COLLATE NOCASE) WHERE archived = 0;
CREATE INDEX idx_variants_product ON product_variants(product_id);

-- Setiap menu lama jadi satu ukuran "Reguler" dengan harga lamanya.
INSERT INTO product_variants (product_id, name, price, sort_order)
SELECT id, 'Reguler', price, 0 FROM products;

-- Item order kini menunjuk ke ukuran. product_id tetap disimpan (mempermudah
-- query per menu). Kolom baru via ALTER TABLE wajib boleh NULL di SQLite;
-- aplikasi selalu mengisinya.
ALTER TABLE order_items ADD COLUMN variant_id INTEGER REFERENCES product_variants(id);
UPDATE order_items
SET variant_id = (SELECT v.id FROM product_variants v WHERE v.product_id = order_items.product_id);
CREATE INDEX idx_order_items_variant ON order_items(variant_id);

-- Catatan: kolom products.price tidak dipakai lagi oleh aplikasi (harga ada
-- di product_variants). Dibiarkan karena menghapus kolom ber-CHECK di SQLite
-- butuh membangun ulang tabel yang direferensikan FK. Aplikasi mengisinya
-- dengan harga ukuran pertama.
