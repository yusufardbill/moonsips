//! Query tabel `products` (menu) dan `product_variants` (opsi ukuran) — fitur F1.
//!
//! Sejak revisi Kelola Menu (ADR-013), harga melekat di **ukuran**, bukan di menu:
//! "Milktea" punya ukuran "Reguler · Rp15.000" dan "Large · Rp20.000".

use std::collections::{HashMap, HashSet};

use sqlx::SqlitePool;

use crate::domain::money::Rupiah;
use crate::domain::variant::SizeInput;

/// Satu opsi ukuran. `FromRow` membuat sqlx bisa mengisi struct ini langsung
/// dari satu baris hasil query, dicocokkan berdasarkan nama kolom.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Variant {
    pub id: i64,
    pub product_id: i64,
    pub name: String,
    pub price: i64,
}

impl Variant {
    pub fn price(&self) -> Rupiah {
        Rupiah(self.price)
    }
}

/// Menu beserta ukuran-ukurannya yang masih aktif (tidak diarsipkan).
#[derive(Debug, Clone)]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub active: bool,
    pub variants: Vec<Variant>,
}

/// Gabungkan baris produk + baris ukuran jadi `Vec<Product>`.
/// Dua query sederhana lalu dirangkai di Rust — lebih mudah dibaca
/// daripada satu JOIN besar yang harus "dilipat" ulang.
async fn load(pool: &SqlitePool, only_active: bool) -> sqlx::Result<Vec<Product>> {
    let filter = if only_active { "WHERE active = 1" } else { "" };
    let heads: Vec<(i64, String, bool)> = sqlx::query_as(&format!(
        "SELECT id, name, active FROM products {filter} ORDER BY active DESC, sort_order, name"
    ))
    .fetch_all(pool)
    .await?;

    let variants: Vec<Variant> = sqlx::query_as(
        "SELECT id, product_id, name, price FROM product_variants
         WHERE archived = 0 ORDER BY sort_order, id",
    )
    .fetch_all(pool)
    .await?;

    let mut by_product: HashMap<i64, Vec<Variant>> = HashMap::new();
    for v in variants {
        by_product.entry(v.product_id).or_default().push(v);
    }

    Ok(heads
        .into_iter()
        .map(|(id, name, active)| Product {
            id,
            name,
            active,
            variants: by_product.remove(&id).unwrap_or_default(),
        })
        // Menu tanpa ukuran aktif tidak bisa dipesan → jangan tampil di form order.
        .filter(|p| !only_active || !p.variants.is_empty())
        .collect())
}

/// Semua menu (untuk halaman Kelola Menu).
pub async fn list_all(pool: &SqlitePool) -> sqlx::Result<Vec<Product>> {
    load(pool, false).await
}

/// Hanya menu aktif yang punya ukuran — yang muncul di form input order.
pub async fn list_active(pool: &SqlitePool) -> sqlx::Result<Vec<Product>> {
    load(pool, true).await
}

/// Error simpan menu. `#[from]` membuat `?` otomatis mengubah `sqlx::Error`.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("Menu \"{0}\" sudah ada.")]
    DuplicateName(String),
    #[error("Menu tidak ditemukan")]
    NotFound,
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// Tambah menu baru beserta ukurannya. `sizes` sudah divalidasi
/// (`domain::variant::validate`). Mengembalikan id menu baru.
pub async fn create(pool: &SqlitePool, name: &str, sizes: &[SizeInput]) -> Result<i64, SaveError> {
    let mut tx = pool.begin().await?;
    let res = sqlx::query(
        "INSERT INTO products (name, price, sort_order)
         VALUES (?, ?, (SELECT COALESCE(MAX(sort_order), 0) + 1 FROM products))",
    )
    .bind(name)
    .bind(legacy_price(sizes))
    .execute(&mut *tx)
    .await
    .map_err(|e| unique_to_duplicate(e, name))?;
    let product_id = res.last_insert_rowid();

    for (i, s) in sizes.iter().enumerate() {
        insert_variant(&mut tx, product_id, s, i as i64).await?;
    }
    tx.commit().await?;
    Ok(product_id)
}

/// Simpan perubahan dari sheet "Atur ukuran":
/// - baris dengan `id` → ubah nama/harga/urutan,
/// - baris tanpa `id` → ukuran baru,
/// - ukuran lama yang tidak dikirim lagi → dihapus; kalau sudah pernah
///   dipakai di order, diarsipkan saja supaya riwayat order tetap utuh.
///
/// Harga di order lama tidak berubah karena sudah disalin ke `order_items.unit_price`.
pub async fn update(
    pool: &SqlitePool,
    product_id: i64,
    name: &str,
    sizes: &[SizeInput],
) -> Result<(), SaveError> {
    let mut tx = pool.begin().await?;

    let res = sqlx::query("UPDATE products SET name = ?, price = ? WHERE id = ?")
        .bind(name)
        .bind(legacy_price(sizes))
        .bind(product_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| unique_to_duplicate(e, name))?;
    if res.rows_affected() == 0 {
        return Err(SaveError::NotFound);
    }

    // Ukuran aktif milik menu ini sebelum diubah.
    let existing: HashSet<i64> =
        sqlx::query_scalar("SELECT id FROM product_variants WHERE product_id = ? AND archived = 0")
            .bind(product_id)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();

    // `filter_map` = ambil id yang ada saja, dan hanya yang benar milik menu ini
    // (id dari form bisa saja dimanipulasi).
    let kept: HashSet<i64> = sizes
        .iter()
        .filter_map(|s| s.id)
        .filter(|id| existing.contains(id))
        .collect();

    // 1) Singkirkan dulu ukuran yang dihapus, supaya namanya bebas dipakai lagi.
    for &id in existing.difference(&kept) {
        let used: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM order_items WHERE variant_id = ?)")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        let sql = if used {
            "UPDATE product_variants SET archived = 1 WHERE id = ?"
        } else {
            "DELETE FROM product_variants WHERE id = ?"
        };
        sqlx::query(sql).bind(id).execute(&mut *tx).await?;
    }

    // 2) Kosongkan sementara nama ukuran yang dipertahankan. Tanpa ini, menukar
    //    nama dua ukuran ("S"↔"M") melanggar index unik di tengah jalan.
    for &id in &kept {
        sqlx::query("UPDATE product_variants SET name = '#tmp-' || id WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }

    // 3) Tulis ukuran sesuai urutan di form.
    for (i, s) in sizes.iter().enumerate() {
        match s.id.filter(|id| kept.contains(id)) {
            Some(id) => {
                sqlx::query(
                    "UPDATE product_variants SET name = ?, price = ?, sort_order = ? WHERE id = ?",
                )
                .bind(&s.name)
                .bind(s.price.0)
                .bind(i as i64)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            None => insert_variant(&mut tx, product_id, s, i as i64).await?,
        }
    }

    tx.commit().await?;
    Ok(())
}

/// Balik status aktif/nonaktif seluruh menu. Mengembalikan menu setelah diubah.
pub async fn toggle_active(pool: &SqlitePool, id: i64) -> sqlx::Result<Option<Product>> {
    sqlx::query("UPDATE products SET active = 1 - active WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(load(pool, false).await?.into_iter().find(|p| p.id == id))
}

// ---------------------------------------------------------------------------
// Helper internal
// ---------------------------------------------------------------------------

type Tx<'a> = sqlx::Transaction<'a, sqlx::Sqlite>;

async fn insert_variant(
    tx: &mut Tx<'_>,
    product_id: i64,
    s: &SizeInput,
    sort_order: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO product_variants (product_id, name, price, sort_order) VALUES (?, ?, ?, ?)",
    )
    .bind(product_id)
    .bind(&s.name)
    .bind(s.price.0)
    .bind(sort_order)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// `products.price` sudah tidak dipakai (lihat migrasi 0002); diisi harga
/// ukuran pertama supaya constraint lama tetap terpenuhi.
fn legacy_price(sizes: &[SizeInput]) -> i64 {
    sizes.first().map(|s| s.price.0).unwrap_or(0)
}

fn unique_to_duplicate(e: sqlx::Error, name: &str) -> SaveError {
    if super::is_unique_violation(&e) {
        SaveError::DuplicateName(name.to_string())
    } else {
        SaveError::Db(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

    fn size(id: Option<i64>, name: &str, price: i64) -> SizeInput {
        SizeInput {
            id,
            name: name.into(),
            price: Rupiah(price),
        }
    }

    #[tokio::test]
    async fn create_and_edit_sizes() {
        let pool = test_pool().await;
        let id = create(
            &pool,
            "Milktea",
            &[size(None, "Reguler", 15_000), size(None, "Large", 20_000)],
        )
        .await
        .unwrap();

        let p = &list_all(&pool).await.unwrap()[0];
        assert_eq!(p.variants.len(), 2);
        let reg = p.variants[0].id;

        // Tukar nama (uji index unik), hapus Large, tambah XL.
        update(
            &pool,
            id,
            "Milktea",
            &[size(Some(reg), "Large", 21_000), size(None, "XL", 25_000)],
        )
        .await
        .unwrap();
        let p = &list_all(&pool).await.unwrap()[0];
        let names: Vec<_> = p.variants.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Large", "XL"]);
        assert_eq!(p.variants[0].id, reg);
        // Large lama belum pernah dipesan → benar-benar terhapus (tidak diarsipkan).
        // Dicek lewat jumlah baris, bukan id: SQLite boleh memakai ulang id yang dihapus.
        let rows: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM product_variants WHERE product_id = ?")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(rows, 2);
    }

    #[tokio::test]
    async fn duplicate_menu_name_rejected() {
        let pool = test_pool().await;
        create(&pool, "Cendol", &[size(None, "Reguler", 12_000)])
            .await
            .unwrap();
        let err = create(&pool, "Cendol", &[size(None, "Reguler", 12_000)])
            .await
            .unwrap_err();
        assert!(matches!(err, SaveError::DuplicateName(_)));
    }

    #[tokio::test]
    async fn variant_from_other_product_is_ignored() {
        let pool = test_pool().await;
        let a = create(&pool, "A", &[size(None, "Reguler", 1)])
            .await
            .unwrap();
        let b = create(&pool, "B", &[size(None, "Reguler", 2)])
            .await
            .unwrap();
        let a_variant = list_all(&pool).await.unwrap()[0].variants[0].id;
        // Form B mencoba "mengambil" ukuran milik A → diperlakukan sebagai ukuran baru.
        update(&pool, b, "B", &[size(Some(a_variant), "Besar", 3)])
            .await
            .unwrap();
        let all = list_all(&pool).await.unwrap();
        let pa = all.iter().find(|p| p.id == a).unwrap();
        assert_eq!(pa.variants[0].name, "Reguler");
        assert_eq!(pa.variants[0].price, 1);
    }
}
