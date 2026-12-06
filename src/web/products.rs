//! Halaman Kelola Menu — fitur F1, dengan opsi ukuran per menu (ADR-013).

use askama::Template;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};

use crate::db::products::{self, Product, SaveError};
use crate::domain::variant::{self, RawSize, SizeInput};

use super::error::{AppError, AppResult};
use super::{AppState, is_htmx, render};

#[derive(Template)]
#[template(path = "products/list.html")]
struct ListPage {
    nav: &'static str,
    products: Vec<Product>,
    /// Satu sheet "Atur ukuran" per menu + satu sheet "Tambah menu" (paling akhir).
    sheets: Vec<Sheet>,
}

/// Isi bottom sheet menu & ukuran. Dirender di server; JavaScript hanya
/// membuka/menutup dan menambah/menghapus baris ukuran.
struct Sheet {
    /// id elemen <dialog>, misal "sheet-3" atau "sheet-new".
    dom_id: String,
    action: String,
    title: &'static str,
    name: String,
    rows: Vec<RawSize>,
    error: Option<String>,
    /// `true` → langsung terbuka saat halaman dimuat (dipakai saat validasi gagal).
    open: bool,
}

impl Sheet {
    fn for_product(p: &Product) -> Sheet {
        Sheet {
            dom_id: format!("sheet-{}", p.id),
            action: format!("/products/{}", p.id),
            title: "Atur menu & ukuran",
            name: p.name.clone(),
            rows: p
                .variants
                .iter()
                .map(|v| RawSize {
                    id: v.id.to_string(),
                    name: v.name.clone(),
                    price: v.price.to_string(),
                })
                .collect(),
            error: None,
            open: false,
        }
    }

    fn new_menu() -> Sheet {
        Sheet {
            dom_id: "sheet-new".into(),
            action: "/products".into(),
            title: "Tambah menu",
            name: String::new(),
            // Desain: menu baru langsung punya satu baris "Reguler".
            rows: vec![RawSize {
                id: String::new(),
                name: "Reguler".into(),
                price: String::new(),
            }],
            error: None,
            open: false,
        }
    }
}

/// Fragment satu baris menu — dikirim balik ke htmx setelah toggle aktif.
#[derive(Template)]
#[template(path = "partials/product_row.html")]
struct RowFragment {
    p: Product,
}

pub async fn list(State(state): State<AppState>) -> AppResult<Response> {
    page(&state, None).await
}

/// Render halaman. `failed` = sheet yang gagal disimpan: ditampilkan ulang
/// (terbuka, berisi ketikan admin + pesan error) menggantikan sheet aslinya.
async fn page(state: &AppState, failed: Option<Sheet>) -> AppResult<Response> {
    let products = products::list_all(&state.pool).await?;
    let mut sheets: Vec<Sheet> = products.iter().map(Sheet::for_product).collect();
    sheets.push(Sheet::new_menu());

    let status = if failed.is_some() {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        StatusCode::OK
    };
    if let Some(f) = failed {
        if let Some(slot) = sheets.iter_mut().find(|s| s.dom_id == f.dom_id) {
            *slot = f;
        }
    }
    let html = render(ListPage {
        nav: "menu",
        products,
        sheets,
    })?;
    Ok((status, html).into_response())
}

/// Isi form sheet: `name` + baris berulang `size_id`, `size_name`, `size_price`.
/// Field berulang tidak bisa jadi struct biasa, jadi dibaca sebagai daftar pasangan.
struct MenuForm {
    name: String,
    rows: Vec<RawSize>,
}

impl MenuForm {
    fn from_pairs(pairs: Vec<(String, String)>) -> MenuForm {
        let mut f = MenuForm {
            name: String::new(),
            rows: Vec::new(),
        };
        for (key, value) in pairs {
            match key.as_str() {
                "name" => f.name = value,
                // `size_id` selalu field pertama di tiap baris → tanda baris baru.
                "size_id" => f.rows.push(RawSize {
                    id: value,
                    ..RawSize::default()
                }),
                "size_name" | "size_price" => {
                    if f.rows.is_empty() {
                        f.rows.push(RawSize::default());
                    }
                    // `last_mut()` = pinjam elemen terakhir supaya bisa diubah.
                    if let Some(row) = f.rows.last_mut() {
                        if key == "size_name" {
                            row.name = value;
                        } else {
                            row.price = value;
                        }
                    }
                }
                _ => {}
            }
        }
        f
    }

    /// Validasi nama menu + baris ukuran.
    fn validate(&self) -> Result<(String, Vec<SizeInput>), String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Nama menu wajib diisi.".into());
        }
        if name.chars().count() > 80 {
            return Err("Nama menu terlalu panjang (maks 80 huruf).".into());
        }
        let sizes = variant::validate(&self.rows).map_err(|e| e.to_string())?;
        Ok((name.to_string(), sizes))
    }

    /// Sheet berisi ketikan admin + pesan error, untuk ditampilkan ulang.
    fn into_failed_sheet(self, base: Sheet, error: String) -> Sheet {
        Sheet {
            name: self.name,
            rows: if self.rows.is_empty() {
                base.rows.clone()
            } else {
                self.rows
            },
            error: Some(error),
            open: true,
            ..base
        }
    }
}

pub async fn create(
    State(state): State<AppState>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> AppResult<Response> {
    let form = MenuForm::from_pairs(pairs);
    let result = match form.validate() {
        Ok((name, sizes)) => products::create(&state.pool, &name, &sizes)
            .await
            .map(|_| ()),
        Err(msg) => {
            return page(&state, Some(form.into_failed_sheet(Sheet::new_menu(), msg))).await;
        }
    };
    finish(&state, form, Sheet::new_menu(), result).await
}

pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> AppResult<Response> {
    let current = products::list_all(&state.pool)
        .await?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or(AppError::NotFound)?;
    let base = Sheet::for_product(&current);
    let form = MenuForm::from_pairs(pairs);
    let result = match form.validate() {
        Ok((name, sizes)) => products::update(&state.pool, id, &name, &sizes).await,
        Err(msg) => return page(&state, Some(form.into_failed_sheet(base, msg))).await,
    };
    finish(&state, form, base, result).await
}

/// Setelah simpan: sukses → kembali ke daftar; gagal → buka lagi sheet-nya.
async fn finish(
    state: &AppState,
    form: MenuForm,
    base: Sheet,
    result: Result<(), SaveError>,
) -> AppResult<Response> {
    match result {
        Ok(()) => Ok(Redirect::to("/products").into_response()),
        Err(SaveError::NotFound) => Err(AppError::NotFound),
        Err(SaveError::Db(e)) => Err(e.into()),
        Err(e @ SaveError::DuplicateName(_)) => {
            page(state, Some(form.into_failed_sheet(base, e.to_string()))).await
        }
    }
}

/// Toggle aktif/nonaktif. htmx → kirim fragment baris; tanpa JS → redirect.
pub async fn toggle(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let p = products::toggle_active(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if is_htmx(&headers) {
        Ok(render(RowFragment { p })?.into_response())
    } else {
        Ok(Redirect::to("/products").into_response())
    }
}
