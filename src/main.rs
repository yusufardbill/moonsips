//! Titik masuk binary `moonsips`.
//!
//! - `moonsips`               → jalankan web server
//! - `moonsips hash-password` → buat hash argon2 untuk ADMIN_PASSWORD_HASH

use std::io::{self, BufRead, Write};
use std::sync::Arc;

use moonsips::config::Config;
use moonsips::web::{self, AppState, auth};
use tracing_subscriber::EnvFilter;

/// `#[tokio::main]` mengubah `main` jadi async dengan menyalakan runtime tokio.
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Subcommand sederhana tanpa crate CLI.
    if std::env::args().nth(1).as_deref() == Some("hash-password") {
        return hash_password_cli();
    }

    // Log ke stdout; level diatur lewat RUST_LOG (default: info untuk app ini).
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("moonsips=info,tower_http=info")),
        )
        .init();

    let config = Config::from_env()?;
    let pool = moonsips::db::connect(&config.database_url).await?;
    tracing::info!(db = %config.database_url, "database siap, migrasi selesai");

    let bind_addr = config.bind_addr.clone();
    let state = AppState {
        pool,
        config: Arc::new(config),
        limiter: Arc::new(auth::LoginLimiter::default()),
    };
    let app = web::router(state).await?;

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!("MoonSips jalan di http://{bind_addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

/// Tunggu Ctrl+C atau SIGTERM (dikirim systemd saat `systemctl restart`),
/// supaya request yang sedang berjalan diselesaikan dulu sebelum mati.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    // `select!` = tunggu mana yang selesai duluan (seperti `select` di Go).
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("mematikan server…");
}

/// Baca password dari stdin, cetak hash-nya. Password tidak disimpan di mana pun.
fn hash_password_cli() -> anyhow::Result<()> {
    eprint!("Password admin: ");
    io::stderr().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    let password = line.trim_end_matches(['\r', '\n']);
    if password.len() < 8 {
        anyhow::bail!("password minimal 8 karakter");
    }
    println!("{}", auth::hash_password(password)?);
    eprintln!("Simpan sebagai ADMIN_PASSWORD_HASH (pakai tanda kutip tunggal di shell).");
    Ok(())
}
