//! Router HTTP dan state bersama.
//!
//! Handler hanya merangkai: baca input → panggil `db`/`domain` → render template.

pub mod auth;
pub mod batches;
pub mod error;
pub mod orders;
pub mod pay;
pub mod products;
pub mod settings;

use std::sync::Arc;

use askama::Template;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Router, middleware};
use sqlx::SqlitePool;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tower_sessions::cookie::SameSite;
use tower_sessions::cookie::time::Duration;
use tower_sessions::{Expiry, SessionManagerLayer};
use tower_sessions_sqlx_store::SqliteStore;

use crate::config::Config;
use error::{AppError, AppResult};

/// State yang dibagikan ke semua handler.
///
/// `Clone` di sini murah: `SqlitePool` dan `Arc` hanya menyalin pointer +
/// menaikkan reference count, bukan menyalin isinya.
/// `Arc` = "Atomically Reference Counted", pointer bersama yang aman lintas thread.
#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<Config>,
    pub limiter: Arc<auth::LoginLimiter>,
}

/// Bangun seluruh router. Dipisah dari `main` supaya bisa dipakai di test.
pub async fn router(state: AppState) -> anyhow::Result<Router> {
    // Sesi disimpan di tabel SQLite `tower_sessions` (dibuat otomatis).
    let store = SqliteStore::new(state.pool.clone());
    store.migrate().await?;
    let sessions = SessionManagerLayer::new(store)
        .with_name("moonsips_session")
        .with_secure(state.config.cookie_secure())
        .with_http_only(true)
        .with_same_site(SameSite::Lax)
        // 30 hari, dan diperpanjang setiap kali dipakai.
        .with_expiry(Expiry::OnInactivity(Duration::days(30)));

    // Route yang wajib login. `route_layer` memasang middleware hanya ke
    // route di grup ini (bukan ke fallback 404).
    let admin = Router::new()
        .route("/", get(batches::home))
        .route("/recap", get(batches::current_recap))
        .route("/products", get(products::list).post(products::create))
        .route("/products/{id}", post(products::update))
        .route("/products/{id}/toggle", post(products::toggle))
        .route("/batches", get(batches::list).post(batches::create))
        .route("/batches/{id}", get(batches::show))
        .route("/batches/{id}/close", post(batches::close))
        .route("/batches/{id}/reopen", post(batches::reopen))
        .route("/batches/{id}/recap", get(batches::recap))
        .route(
            "/batches/{id}/orders/new",
            get(orders::new_form).post(orders::create),
        )
        .route(
            "/orders/{id}/edit",
            get(orders::edit_form).post(orders::update),
        )
        .route("/orders/{id}/paid", post(orders::toggle_paid))
        .route("/orders/{id}/delete", post(orders::delete))
        .route("/orders/{id}/wa", get(orders::wa_redirect))
        .route(
            "/settings",
            get(settings::page)
                .post(settings::save)
                // Upload QRIS maks 2 MB + sisa form; default axum 2 MB terlalu pas.
                .layer(DefaultBodyLimit::max(3 * 1024 * 1024)),
        )
        .route(
            "/customers/import",
            post(settings::import_contacts)
                // File .vcf maks 15 MB + sisa form (ADR-023).
                .layer(DefaultBodyLimit::max(settings::MAX_VCF_BYTES + 1024 * 1024)),
        )
        .route("/logout", post(auth::logout))
        .route_layer(middleware::from_fn(auth::require_admin));

    // Route publik.
    let public = Router::new()
        .route("/login", get(auth::login_page).post(auth::login_submit))
        .route("/bayar/{code}", get(pay::page))
        .route("/healthz", get(healthz))
        // PWA (ADR-021). Service worker harus di root supaya scope-nya "/".
        .route_service(
            "/sw.js",
            ServeFile::new(state.config.static_dir.join("sw.js")),
        )
        .route_service(
            "/manifest.webmanifest",
            ServeFile::new(state.config.static_dir.join("manifest.webmanifest")),
        )
        .nest_service("/static", ServeDir::new(&state.config.static_dir))
        .nest_service("/uploads", ServeDir::new(&state.config.upload_dir));

    Ok(admin
        .merge(public)
        .fallback(|| async { AppError::NotFound })
        .layer(sessions)
        .layer(TraceLayer::new_for_http())
        .with_state(state))
}

/// `GET /healthz` → 200 kalau database bisa dijawab.
async fn healthz(State(state): State<AppState>) -> StatusCode {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => StatusCode::OK,
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}

/// Render template askama jadi respons HTML.
///
/// `impl Template` = "tipe apa saja yang mengimplementasikan trait Template"
/// (generic). Template askama sudah di-compile ke dalam binary, jadi salah
/// nama variabel di HTML ketahuan saat `cargo build`, bukan saat runtime.
pub fn render(t: impl Template) -> AppResult<Html<String>> {
    Ok(Html(t.render()?))
}

/// Cek apakah request datang dari htmx (header `HX-Request: true`).
pub fn is_htmx(headers: &axum::http::HeaderMap) -> bool {
    headers.get("HX-Request").is_some_and(|v| v == "true")
}

/// Ubah teks angka dari form ("15.000", "15000", "") jadi i64.
/// Titik/spasi diabaikan supaya admin boleh mengetik pemisah ribuan.
pub fn parse_amount(s: &str) -> Option<i64> {
    let digits: String = s
        .chars()
        .filter(|c| !matches!(c, '.' | ' ' | ','))
        .collect();
    if digits.is_empty() {
        return Some(0);
    }
    digits.parse::<i64>().ok().filter(|v| *v >= 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_amount_accepts_thousand_separators() {
        assert_eq!(parse_amount("15000"), Some(15_000));
        assert_eq!(parse_amount("15.000"), Some(15_000));
        assert_eq!(parse_amount(""), Some(0));
        assert_eq!(parse_amount("-5"), None);
        assert_eq!(parse_amount("abc"), None);
    }
}
