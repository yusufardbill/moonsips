//! Halaman bayar publik `/bayar/{code}` — dibuka pembeli tanpa login.
//!
//! Keamanan (TRD §8): diakses lewat kode acak, read-only, hanya menampilkan
//! nama sapaan (bukan nama lengkap / nomor WA), dan tidak diindeks mesin pencari.

use askama::Template;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};

use crate::db::orders::{self, ItemDetail};
use crate::db::settings;
use crate::domain::billing::greeting_name;
use crate::domain::money::Rupiah;
use crate::domain::paycode;

use super::error::{AppError, AppResult};
use super::{AppState, render};

#[derive(Template)]
#[template(path = "pay.html")]
struct PayPage {
    greeting: String,
    batch_name: String,
    items: Vec<ItemDetail>,
    shipping: Rupiah,
    total: Rupiah,
    paid: bool,
    /// URL gambar QRIS, misal "/uploads/qris-1733456789.png" (None = belum diupload).
    qris_url: Option<String>,
}

pub async fn page(State(state): State<AppState>, Path(code): Path<String>) -> AppResult<Response> {
    // Tolak bentuk kode yang aneh tanpa menyentuh database.
    if !paycode::is_well_formed(&code) {
        return Err(AppError::NotFound);
    }
    let detail = orders::get_by_pay_code(&state.pool, &code)
        .await?
        .ok_or(AppError::NotFound)?;
    let qris_url = settings::get(&state.pool, settings::QRIS_PATH)
        .await?
        .map(|file| format!("/uploads/{file}"));

    let total = detail.total();
    let html = render(PayPage {
        greeting: greeting_name(&detail.customer_name),
        batch_name: detail.batch_name,
        items: detail.items,
        shipping: detail.shipping,
        total,
        paid: detail.paid,
        qris_url,
    })?;

    Ok((
        [
            // Jangan simpan di cache bersama, jangan bocorkan URL lewat Referer.
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
            (
                header::HeaderName::from_static("x-robots-tag"),
                "noindex, nofollow",
            ),
        ],
        html,
    )
        .into_response())
}
