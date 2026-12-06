//! Akses database (SQLite lewat `sqlx`).
//!
//! Setiap sub-modul berisi query untuk satu tabel. Semua query memakai
//! parameter `?` (bukan `format!`), jadi aman dari SQL injection.
//!
//! Kita memakai `sqlx::query_as` (dicek saat runtime), bukan makro `query!`
//! (dicek saat compile), supaya `cargo build` tidak butuh database hidup.
//! Alasannya ditulis di ADR-002.

pub mod batches;
pub mod customers;
pub mod orders;
pub mod products;
pub mod settings;

use std::str::FromStr;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

/// Buka pool koneksi dan jalankan migrasi.
///
/// `async fn` = fungsi yang bisa "menunggu" I/O tanpa memblok thread.
/// Pemanggil wajib `.await` hasilnya (mirip goroutine yang ditunggu).
pub async fn connect(database_url: &str) -> anyhow::Result<SqlitePool> {
    let options = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        // WAL: pembaca tidak menghalangi penulis — bagus untuk web app.
        .journal_mode(SqliteJournalMode::Wal)
        // FK wajib diaktifkan per koneksi di SQLite.
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    migrate(&pool).await?;
    Ok(pool)
}

/// `sqlx::migrate!()` meng-embed semua file di `migrations/` ke dalam binary
/// saat compile, lalu menjalankan yang belum pernah dijalankan.
pub async fn migrate(pool: &SqlitePool) -> anyhow::Result<()> {
    sqlx::migrate!("./migrations").run(pool).await?;
    Ok(())
}

/// Pool in-memory untuk test. `max_connections(1)` penting: setiap koneksi
/// `:memory:` adalah database terpisah, jadi semua harus lewat satu koneksi.
pub async fn test_pool() -> SqlitePool {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")
        .expect("url valid")
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("buka sqlite memory");
    migrate(&pool).await.expect("migrasi");
    pool
}

/// Cek apakah error dari DB adalah pelanggaran UNIQUE (misal nama menu dobel).
pub fn is_unique_violation(err: &sqlx::Error) -> bool {
    match err {
        sqlx::Error::Database(db_err) => db_err.is_unique_violation(),
        _ => false,
    }
}
