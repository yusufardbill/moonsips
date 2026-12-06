//! `AppError` → respons HTTP.
//!
//! Handler axum boleh mengembalikan `Result<T, AppError>`. Karena `AppError`
//! mengimplementasikan `IntoResponse`, axum tahu cara mengubahnya jadi
//! halaman error. Di dalam handler cukup pakai `?`.

use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};

#[derive(Debug)]
pub enum AppError {
    NotFound,
    BadRequest(String),
    Internal(anyhow::Error),
}

/// `From` = konversi otomatis yang dipakai operator `?`.
/// Jadi `sqlx_call().await?` di handler otomatis jadi `AppError::Internal`.
impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Internal(e.into())
    }
}

impl From<askama::Error> for AppError {
    fn from(e: askama::Error) -> Self {
        AppError::Internal(e.into())
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Internal(e)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            AppError::NotFound => (
                StatusCode::NOT_FOUND,
                "Halaman tidak ditemukan.".to_string(),
            ),
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            AppError::Internal(e) => {
                // Detail error hanya ke log, jangan ke browser.
                tracing::error!(error = ?e, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Ada yang salah di server. Coba lagi sebentar.".to_string(),
                )
            }
        };
        // Halaman error minimal tanpa template, supaya tetap bisa tampil
        // walaupun yang rusak justru template-nya.
        let body = format!(
            r#"<!doctype html><html lang="id"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="stylesheet" href="/static/app.css"><title>MoonSips</title></head>
<body><main class="page page-center"><div class="card stack">
<p class="h-page">MoonSips</p><p>{}</p><a class="btn btn-secondary" href="/">Kembali</a>
</div></main></body></html>"#,
            html_escape(&msg)
        );
        (status, Html(body)).into_response()
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Alias supaya tanda tangan handler lebih pendek.
pub type AppResult<T> = Result<T, AppError>;
