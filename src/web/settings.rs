//! Pengaturan: template pesan tagihan + upload gambar QRIS (F5).

use askama::Template;
use axum::extract::{Multipart, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::db::settings;

use super::error::{AppError, AppResult};
use super::{AppState, render};

const MAX_QRIS_BYTES: usize = 2 * 1024 * 1024;
const MAX_TEMPLATE_CHARS: usize = 1000;

#[derive(Template)]
#[template(path = "settings.html")]
struct SettingsPage {
    nav: &'static str,
    template: String,
    qris_url: Option<String>,
    saved: bool,
    error: Option<String>,
}

#[derive(Deserialize)]
pub struct PageQuery {
    saved: Option<String>,
}

pub async fn page(
    State(state): State<AppState>,
    Query(q): Query<PageQuery>,
) -> AppResult<Response> {
    let template = settings::bill_template(&state.pool).await?;
    render_page(&state, template, q.saved.is_some(), None, StatusCode::OK).await
}

async fn render_page(
    state: &AppState,
    template: String,
    saved: bool,
    error: Option<String>,
    status: StatusCode,
) -> AppResult<Response> {
    let qris_url = settings::get(&state.pool, settings::QRIS_PATH)
        .await?
        .map(|f| format!("/uploads/{f}"));
    let html = render(SettingsPage {
        nav: "settings",
        template,
        qris_url,
        saved,
        error,
    })?;
    Ok((status, html).into_response())
}

/// Jenis gambar dikenali dari "magic bytes" (beberapa byte pertama file),
/// bukan dari nama file atau header Content-Type yang bisa dipalsukan.
fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else {
        None
    }
}

/// `POST /settings` (multipart): field `template` dan file opsional `qris`.
pub async fn save(State(state): State<AppState>, mut multipart: Multipart) -> AppResult<Response> {
    let mut template: Option<String> = None;
    let mut qris: Option<Vec<u8>> = None;

    // Multipart dibaca field demi field secara streaming.
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Form tidak valid: {e}")))?
    {
        match field.name() {
            Some("template") => {
                template = Some(
                    field
                        .text()
                        .await
                        .map_err(|e| AppError::BadRequest(e.to_string()))?,
                );
            }
            Some("qris") => {
                let bytes = field.bytes().await.map_err(|_| {
                    AppError::BadRequest("Gambar QRIS terlalu besar (maks 2 MB).".into())
                })?;
                // Input file kosong (tidak memilih file) tetap terkirim dengan 0 byte.
                if !bytes.is_empty() {
                    qris = Some(bytes.to_vec());
                }
            }
            _ => {}
        }
    }

    // Normalisasi baris baru dari browser (\r\n → \n) supaya pesan WA rapi.
    let template = template.unwrap_or_default().replace("\r\n", "\n");
    let template_trimmed = template.trim();
    if template_trimmed.is_empty() {
        return render_page(
            &state,
            template,
            false,
            Some("Template pesan tidak boleh kosong.".into()),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    }
    if template_trimmed.chars().count() > MAX_TEMPLATE_CHARS {
        return render_page(
            &state,
            template,
            false,
            Some(format!("Template maksimal {MAX_TEMPLATE_CHARS} karakter.")),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    }

    if let Some(bytes) = qris {
        if bytes.len() > MAX_QRIS_BYTES {
            return render_page(
                &state,
                template,
                false,
                Some("Gambar QRIS maksimal 2 MB.".into()),
                StatusCode::UNPROCESSABLE_ENTITY,
            )
            .await;
        }
        let Some(ext) = image_extension(&bytes) else {
            return render_page(
                &state,
                template,
                false,
                Some("Gambar QRIS harus PNG atau JPEG.".into()),
                StatusCode::UNPROCESSABLE_ENTITY,
            )
            .await;
        };
        store_qris(&state, &bytes, ext).await?;
    }

    settings::set(&state.pool, settings::BILL_TEMPLATE, template_trimmed).await?;
    Ok(Redirect::to("/settings?saved=1").into_response())
}

/// Simpan file QRIS dengan nama unik per upload (`qris-<detik>.png`) supaya
/// cache browser pembeli otomatis memakai gambar baru (ADR-008).
async fn store_qris(state: &AppState, bytes: &[u8], ext: &str) -> AppResult<()> {
    let dir = &state.config.upload_dir;
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(anyhow::Error::from)?;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let file_name = format!("qris-{stamp}.{ext}");

    // Tulis ke file sementara lalu rename → file tidak pernah setengah jadi.
    let tmp = dir.join(format!(".{file_name}.tmp"));
    tokio::fs::write(&tmp, bytes)
        .await
        .map_err(anyhow::Error::from)?;
    tokio::fs::rename(&tmp, dir.join(&file_name))
        .await
        .map_err(anyhow::Error::from)?;

    let old = settings::get(&state.pool, settings::QRIS_PATH).await?;
    settings::set(&state.pool, settings::QRIS_PATH, &file_name).await?;

    // Hapus file lama (kalau gagal, cukup dicatat — bukan masalah besar).
    if let Some(old) = old.filter(|o| o != &file_name) {
        if let Err(e) = tokio::fs::remove_file(dir.join(&old)).await {
            tracing::warn!(error = %e, file = %old, "gagal hapus QRIS lama");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::image_extension;

    #[test]
    fn detects_png_and_jpeg() {
        assert_eq!(image_extension(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(image_extension(b"\xFF\xD8\xFF\xE0rest"), Some("jpg"));
        assert_eq!(image_extension(b"GIF89a"), None);
        assert_eq!(image_extension(b"<svg"), None);
    }
}
