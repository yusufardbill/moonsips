//! Tabel `settings` — key/value sederhana.

use sqlx::SqlitePool;

use crate::domain::billing::DEFAULT_TEMPLATE;

pub const BILL_TEMPLATE: &str = "bill_template";
/// Nama file gambar QRIS di folder upload, misal "qris.png" atau "qris.jpg".
pub const QRIS_PATH: &str = "qris_path";

pub async fn get(pool: &SqlitePool, key: &str) -> sqlx::Result<Option<String>> {
    // `query_scalar` = ambil satu kolom saja.
    sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(pool)
        .await
}

pub async fn set(pool: &SqlitePool, key: &str, value: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}

/// Template tagihan; pakai default kalau admin belum pernah menyimpan.
pub async fn bill_template(pool: &SqlitePool) -> sqlx::Result<String> {
    Ok(get(pool, BILL_TEMPLATE)
        .await?
        .unwrap_or_else(|| DEFAULT_TEMPLATE.to_string()))
}
