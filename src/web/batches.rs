//! Batch PO (F2), detail batch + daftar order (F4, F6), rekap (F7).

use askama::Template;
use axum::extract::{Form, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::db::batches::{self, Batch, RecapLine, Summary};
use crate::db::orders::{self, OrderRow, PayFilter};
use crate::domain::date::Date;

use super::error::{AppError, AppResult};
use super::{AppState, render};

/// `GET /` → batch yang sedang berjalan, atau daftar batch kalau belum ada.
pub async fn home(State(state): State<AppState>) -> AppResult<Redirect> {
    Ok(match batches::current(&state.pool).await? {
        Some(b) => Redirect::to(&format!("/batches/{}", b.id)),
        None => Redirect::to("/batches"),
    })
}

/// `GET /recap` → rekap batch yang sedang berjalan (tab "Rekap" di navigasi).
pub async fn current_recap(State(state): State<AppState>) -> AppResult<Redirect> {
    Ok(match batches::current(&state.pool).await? {
        Some(b) => Redirect::to(&format!("/batches/{}/recap", b.id)),
        None => Redirect::to("/batches"),
    })
}

// ---------------------------------------------------------------------------
// Daftar + buat batch
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "batches/list.html")]
struct ListPage {
    nav: &'static str,
    batches: Vec<Batch>,
    error: Option<String>,
    form_name: String,
    form_date: String,
}

pub async fn list(State(state): State<AppState>) -> AppResult<Response> {
    list_page(&state, None, String::new(), String::new(), StatusCode::OK).await
}

async fn list_page(
    state: &AppState,
    error: Option<String>,
    form_name: String,
    form_date: String,
    status: StatusCode,
) -> AppResult<Response> {
    let batches = batches::list(&state.pool).await?;
    let html = render(ListPage {
        nav: "orders",
        batches,
        error,
        form_name,
        form_date,
    })?;
    Ok((status, html).into_response())
}

#[derive(Deserialize)]
pub struct BatchForm {
    name: String,
    delivery_date: String,
}

pub async fn create(
    State(state): State<AppState>,
    Form(form): Form<BatchForm>,
) -> AppResult<Response> {
    let name = form.name.trim().to_string();
    let date = form.delivery_date.trim().to_string();
    let error = if name.is_empty() {
        Some("Nama batch wajib diisi, contoh: PO Jumat 12 Des.")
    } else if Date::parse(&date).is_none() {
        Some("Tanggal kirim belum valid.")
    } else {
        None
    };
    if let Some(msg) = error {
        return list_page(
            &state,
            Some(msg.into()),
            name,
            date,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    }
    let id = batches::create(&state.pool, &name, &date).await?;
    Ok(Redirect::to(&format!("/batches/{id}")).into_response())
}

pub async fn close(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Redirect> {
    set_status(&state, id, "closed").await
}

/// Buka lagi batch yang terlanjur ditutup (ADR-005).
pub async fn reopen(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Redirect> {
    set_status(&state, id, "open").await
}

async fn set_status(state: &AppState, id: i64, status: &str) -> AppResult<Redirect> {
    if !batches::set_status(&state.pool, id, status).await? {
        return Err(AppError::NotFound);
    }
    Ok(Redirect::to(&format!("/batches/{id}")))
}

// ---------------------------------------------------------------------------
// Detail batch (halaman utama "Order")
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "batches/show.html")]
struct ShowPage {
    nav: &'static str,
    batch: Batch,
    summary: Summary,
    orders: Vec<OrderRow>,
    recap: Vec<RecapLine>,
    total_qty: i64,
    filter: &'static str,
}

#[derive(Deserialize)]
pub struct ShowQuery {
    status: Option<String>,
}

pub async fn show(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<ShowQuery>,
) -> AppResult<Response> {
    let batch = batches::get(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    // `as_deref()` mengubah Option<String> jadi Option<&str> supaya bisa di-match.
    let (filter, filter_name) = match q.status.as_deref() {
        Some("unpaid") => (PayFilter::Unpaid, "unpaid"),
        Some("paid") => (PayFilter::Paid, "paid"),
        _ => (PayFilter::All, "all"),
    };
    let orders = orders::list_by_batch(&state.pool, id, filter).await?;
    let summary = batches::summary(&state.pool, id).await?;
    let recap = batches::recap_items(&state.pool, id).await?;
    let total_qty = recap.iter().map(|r| r.qty).sum();
    let html = render(ShowPage {
        nav: "orders",
        batch,
        summary,
        orders,
        recap,
        total_qty,
        filter: filter_name,
    })?;
    Ok(html.into_response())
}

// ---------------------------------------------------------------------------
// Rekap produksi (F7)
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "batches/recap.html")]
struct RecapPage {
    nav: &'static str,
    batch: Batch,
    summary: Summary,
    recap: Vec<RecapLine>,
    total_qty: i64,
}

pub async fn recap(State(state): State<AppState>, Path(id): Path<i64>) -> AppResult<Response> {
    let batch = batches::get(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let summary = batches::summary(&state.pool, id).await?;
    let recap = batches::recap_items(&state.pool, id).await?;
    let total_qty = recap.iter().map(|r| r.qty).sum();
    Ok(render(RecapPage {
        nav: "recap",
        batch,
        summary,
        recap,
        total_qty,
    })?
    .into_response())
}
