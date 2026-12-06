//! Konfigurasi dari environment variable (TRD §8).

use std::path::PathBuf;

/// `#[derive(Clone)]` supaya Config bisa disalin ke tiap handler lewat state.
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    /// Dipakai untuk membentuk link halaman bayar, tanpa "/" di akhir.
    pub base_url: String,
    pub admin_password_hash: String,
    /// Folder file statis (htmx, css, js).
    pub static_dir: PathBuf,
    /// Folder hasil upload (gambar QRIS). Dipisah dari `static/` — lihat ADR-008.
    pub upload_dir: PathBuf,
}

impl Config {
    /// Baca semua env var. Yang wajib hanya `ADMIN_PASSWORD_HASH`;
    /// sisanya punya default yang cocok untuk development di laptop.
    pub fn from_env() -> anyhow::Result<Config> {
        // Closure kecil: ambil env var, atau pakai default kalau tidak ada.
        let var =
            |key: &str, default: &str| std::env::var(key).unwrap_or_else(|_| default.to_string());

        let admin_password_hash = std::env::var("ADMIN_PASSWORD_HASH").map_err(|_| {
            anyhow::anyhow!(
                "ADMIN_PASSWORD_HASH belum di-set. Buat dengan: `cargo run -- hash-password`"
            )
        })?;

        Ok(Config {
            database_url: var("DATABASE_URL", "sqlite://moonsips.db"),
            bind_addr: var("BIND_ADDR", "127.0.0.1:3000"),
            base_url: var("BASE_URL", "http://localhost:3000")
                .trim_end_matches('/')
                .to_string(),
            admin_password_hash,
            static_dir: var("STATIC_DIR", "static").into(),
            upload_dir: var("UPLOAD_DIR", "uploads").into(),
        })
    }

    /// Cookie `Secure` hanya dikirim browser lewat HTTPS. Saat development
    /// di http://localhost, flag ini dimatikan otomatis (ADR-009).
    pub fn cookie_secure(&self) -> bool {
        self.base_url.starts_with("https://")
    }
}
