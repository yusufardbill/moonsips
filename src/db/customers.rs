//! Query tabel `customers` (pembeli).

use sqlx::{Sqlite, SqlitePool, Transaction};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub phone: Option<String>,
}

/// Cari pembeli berdasarkan nomor (sudah dinormalisasi); kalau belum ada,
/// buat baru. Kalau sudah ada, namanya diperbarui ke yang terakhir diketik.
///
/// Menerima `&mut Transaction` supaya bisa jadi bagian dari transaksi
/// "simpan order" — kalau langkah lain gagal, pembeli baru ini ikut batal.
pub async fn upsert(
    tx: &mut Transaction<'_, Sqlite>,
    name: &str,
    phone: &str,
) -> sqlx::Result<i64> {
    // `ON CONFLICT ... DO UPDATE` = "upsert" bawaan SQLite.
    // `RETURNING id` mengembalikan id baik untuk insert maupun update.
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO customers (name, phone) VALUES (?, ?)
         ON CONFLICT(phone) DO UPDATE SET name = excluded.name
         RETURNING id",
    )
    .bind(name)
    .bind(phone)
    .fetch_one(&mut **tx) // `&mut **tx` = pinjam koneksi di dalam transaksi
    .await?;
    Ok(id)
}

/// Daftar pembeli untuk saran nama di form order (paling sering order dulu).
/// Batas 2000 supaya kontak hasil impor `.vcf` (belum pernah order) ikut muncul.
pub async fn list_for_suggestions(pool: &SqlitePool) -> sqlx::Result<Vec<Customer>> {
    sqlx::query_as(
        "SELECT c.id, c.name, c.phone
         FROM customers c
         LEFT JOIN orders o ON o.customer_id = c.id
         GROUP BY c.id
         ORDER BY COUNT(o.id) DESC, c.name
         LIMIT 2000",
    )
    .fetch_all(pool)
    .await
}

/// Hasil impor kontak `.vcf` (ADR-023).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportCount {
    /// Pelanggan baru yang ditambahkan.
    pub added: usize,
    /// Nomor sudah terdaftar — dibiarkan, nama tersimpan tidak diubah.
    pub existing: usize,
}

/// Tambahkan kontak sebagai pelanggan dalam satu transaksi. Nomor yang sudah
/// ada **tidak** ditimpa namanya, supaya satu pelanggan tidak berganti nama
/// hanya karena di HP disimpan berbeda (sama dengan ADR-022).
pub async fn import(
    pool: &SqlitePool,
    contacts: &[crate::domain::vcard::Contact],
) -> sqlx::Result<ImportCount> {
    let mut tx = pool.begin().await?;
    let mut count = ImportCount::default();
    for c in contacts {
        let res = sqlx::query(
            "INSERT INTO customers (name, phone) VALUES (?, ?)
             ON CONFLICT(phone) DO NOTHING",
        )
        .bind(&c.name)
        .bind(&c.phone)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 1 {
            count.added += 1;
        } else {
            count.existing += 1;
        }
    }
    tx.commit().await?;
    Ok(count)
}
