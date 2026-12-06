//! Input & edit order (F3), total otomatis (F4), kirim tagihan WA (F5),
//! status bayar (F6), hapus order (aturan #5).

use std::collections::HashMap;

use askama::Template;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};

use crate::db::batches::{self, Batch, Summary};
use crate::db::orders::{self, OrderDetail, OrderInput, OrderRow, SaveError};
use crate::db::{customers, products, settings};
use crate::domain::billing::{self, BillData};
use crate::domain::money::Rupiah;
use crate::domain::order::{self as order_rules, Line};
use crate::domain::phone;

use super::error::{AppError, AppResult};
use super::{AppState, is_htmx, parse_amount, render};

// ---------------------------------------------------------------------------
// View model form order
// ---------------------------------------------------------------------------

/// Satu menu di form beserta stepper untuk tiap ukurannya.
struct FormGroup {
    product_id: i64,
    name: String,
    sizes: Vec<FormItem>,
}

/// Satu baris stepper = satu ukuran ("Large · Rp20.000").
struct FormItem {
    variant_id: i64,
    size_name: String,
    price: Rupiah,
    qty: i64,
}

/// Saran nama pembeli (datalist) + nomornya untuk diisi otomatis.
struct CustomerOpt {
    name: String,
    phone: String,
}

/// Info tambahan yang hanya ada saat mengedit order yang sudah tersimpan.
struct Existing {
    id: i64,
    paid: bool,
    pay_link: String,
    bill_text: String,
}

#[derive(Template)]
#[template(path = "orders/form.html")]
struct FormPage {
    nav: &'static str,
    batch: Batch,
    existing: Option<Existing>,
    editable: bool,
    name: String,
    phone: String,
    shipping: String,
    note: String,
    groups: Vec<FormGroup>,
    customers: Vec<CustomerOpt>,
    total: Rupiah,
    error: Option<String>,
    duplicate_id: Option<i64>,
}

/// Nilai mentah dari form, apa adanya — supaya bisa ditampilkan ulang
/// kalau validasi gagal (admin tidak perlu mengetik ulang).
#[derive(Default)]
struct RawForm {
    name: String,
    phone: String,
    shipping: String,
    note: String,
    qtys: HashMap<i64, String>,
}

impl RawForm {
    /// Form punya field dinamis `qty_<id_ukuran>` (variant_id), jadi tidak bisa pakai struct
    /// biasa. `Form<Vec<(String, String)>>` memberi semua pasangan key=value.
    fn from_pairs(pairs: Vec<(String, String)>) -> RawForm {
        let mut f = RawForm::default();
        for (key, value) in pairs {
            match key.as_str() {
                "name" => f.name = value,
                "phone" => f.phone = value,
                "shipping" => f.shipping = value,
                "note" => f.note = value,
                k => {
                    // `strip_prefix` + `parse` → hanya key "qty_123" yang valid.
                    if let Some(id) = k.strip_prefix("qty_").and_then(|s| s.parse::<i64>().ok()) {
                        f.qtys.insert(id, value);
                    }
                }
            }
        }
        f
    }

    /// Validasi + ubah ke `OrderInput`. Error berupa pesan untuk admin.
    fn to_input(&self) -> Result<OrderInput, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Nama pelanggan wajib diisi.".into());
        }
        let phone = phone::normalize(&self.phone).map_err(|e| e.to_string())?;
        let shipping =
            parse_amount(&self.shipping).ok_or("Ongkir harus angka rupiah, contoh 5000.")?;

        let mut items = Vec::new();
        for (&variant_id, raw) in &self.qtys {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            let qty: i64 = raw
                .parse()
                .ok()
                .filter(|q| (0..=9999).contains(q))
                .ok_or("Jumlah menu harus angka 0–9999.")?;
            // qty 0 = menu tidak dipesan → tidak disimpan (aturan #4: yang tersimpan ≥ 1).
            if qty > 0 {
                items.push((variant_id, qty));
            }
        }
        items.sort_unstable();

        let note = self.note.trim();
        Ok(OrderInput {
            customer_name: name.to_string(),
            phone,
            shipping: Rupiah(shipping),
            note: (!note.is_empty()).then(|| note.chars().take(300).collect()),
            items,
        })
    }
}

/// Pesan yang ramah untuk setiap jenis kegagalan simpan.
fn save_error_message(e: &SaveError) -> Option<String> {
    match e {
        SaveError::Db(_) => None, // error teknis → 500
        other => Some(other.to_string()),
    }
}

/// Susun halaman form dari data mentah. Dipakai oleh new / edit / gagal validasi.
async fn build_form(
    state: &AppState,
    batch: Batch,
    raw: &RawForm,
    existing: Option<(&OrderDetail, Existing)>,
    error: Option<String>,
    duplicate_id: Option<i64>,
) -> AppResult<FormPage> {
    // Menu aktif + ukurannya. Saat edit, ukuran/menu yang sudah nonaktif atau
    // diarsipkan tetap ditampilkan kalau memang ada di order ini.
    let mut groups: Vec<FormGroup> = products::list_active(&state.pool)
        .await?
        .into_iter()
        .map(|p| FormGroup {
            product_id: p.id,
            name: p.name,
            sizes: p
                .variants
                .into_iter()
                .map(|v| FormItem {
                    variant_id: v.id,
                    size_name: v.name,
                    price: Rupiah(v.price),
                    qty: 0,
                })
                .collect(),
        })
        .collect();
    if let Some((detail, _)) = &existing {
        for it in &detail.items {
            // Cari grup menunya; kalau tidak ada (menu nonaktif), buat grup baru.
            let idx = match groups.iter().position(|g| g.product_id == it.product_id) {
                Some(i) => i,
                None => {
                    groups.push(FormGroup {
                        product_id: it.product_id,
                        name: it.product_name.clone(),
                        sizes: Vec::new(),
                    });
                    groups.len() - 1
                }
            };
            let group = &mut groups[idx];
            match group
                .sizes
                .iter_mut()
                .find(|f| f.variant_id == it.variant_id)
            {
                // Harga terkunci di order lebih penting daripada harga ukuran sekarang.
                Some(f) => f.price = Rupiah(it.unit_price),
                None => group.sizes.push(FormItem {
                    variant_id: it.variant_id,
                    size_name: it.variant_name.clone(),
                    price: Rupiah(it.unit_price),
                    qty: 0,
                }),
            }
        }
    }
    // `flat_map` meratakan Vec<Vec<_>> → semua ukuran dari semua menu.
    for f in groups.iter_mut().flat_map(|g| g.sizes.iter_mut()) {
        f.qty = raw
            .qtys
            .get(&f.variant_id)
            .and_then(|q| q.trim().parse().ok())
            .unwrap_or(0);
    }

    // Total di server (sama dengan hitungan JS di browser).
    let lines: Vec<Line> = groups
        .iter()
        .flat_map(|g| g.sizes.iter())
        .filter(|f| f.qty > 0)
        .map(|f| Line {
            unit_price: f.price,
            qty: f.qty,
        })
        .collect();
    let shipping = Rupiah(parse_amount(&raw.shipping).unwrap_or(0));
    let total = order_rules::total(&lines, shipping).unwrap_or_default();

    let customers = customers::list_for_suggestions(&state.pool)
        .await?
        .into_iter()
        .map(|c| CustomerOpt {
            name: c.name,
            phone: c
                .phone
                .as_deref()
                .map(phone::display_local)
                .unwrap_or_default(),
        })
        .collect();

    let editable = batch.is_open();
    Ok(FormPage {
        nav: "orders",
        batch,
        existing: existing.map(|(_, e)| e),
        editable,
        name: raw.name.clone(),
        phone: raw.phone.clone(),
        shipping: raw.shipping.clone(),
        note: raw.note.clone(),
        groups,
        customers,
        total,
        error,
        duplicate_id,
    })
}

// ---------------------------------------------------------------------------
// Order baru
// ---------------------------------------------------------------------------

pub async fn new_form(
    State(state): State<AppState>,
    Path(batch_id): Path<i64>,
) -> AppResult<Response> {
    let batch = batches::get(&state.pool, batch_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !batch.is_open() {
        // Aturan #3: batch tertutup tidak menerima order baru.
        return Ok(Redirect::to(&format!("/batches/{batch_id}")).into_response());
    }
    let page = build_form(&state, batch, &RawForm::default(), None, None, None).await?;
    Ok(render(page)?.into_response())
}

pub async fn create(
    State(state): State<AppState>,
    Path(batch_id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> AppResult<Response> {
    let batch = batches::get(&state.pool, batch_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let raw = RawForm::from_pairs(pairs);

    let result = match raw.to_input() {
        Ok(input) => orders::create(&state.pool, batch_id, &input)
            .await
            .map(|_| ()),
        Err(msg) => {
            let page = build_form(&state, batch, &raw, None, Some(msg), None).await?;
            return Ok((StatusCode::UNPROCESSABLE_ENTITY, render(page)?).into_response());
        }
    };
    handle_save(&state, batch, &raw, None, result).await
}

// ---------------------------------------------------------------------------
// Edit order
// ---------------------------------------------------------------------------

async fn load_existing(
    state: &AppState,
    order_id: i64,
) -> AppResult<(OrderDetail, Batch, Existing)> {
    let detail = orders::get_detail(&state.pool, order_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let batch = batches::get(&state.pool, detail.batch_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let template = settings::bill_template(&state.pool).await?;
    let pay_link = billing::pay_link(&state.config.base_url, &detail.pay_code);
    let bill_text = bill_message(&template, &detail, &pay_link);
    let existing = Existing {
        id: detail.id,
        paid: detail.paid,
        pay_link,
        bill_text,
    };
    Ok((detail, batch, existing))
}

pub async fn edit_form(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
) -> AppResult<Response> {
    let (detail, batch, existing) = load_existing(&state, order_id).await?;
    let raw = RawForm {
        name: detail.customer_name.clone(),
        phone: phone::display_local(&detail.phone),
        shipping: detail.shipping.0.to_string(),
        note: detail.note.clone().unwrap_or_default(),
        qtys: detail
            .items
            .iter()
            .map(|i| (i.variant_id, i.qty.to_string()))
            .collect(),
    };
    let page = build_form(&state, batch, &raw, Some((&detail, existing)), None, None).await?;
    Ok(render(page)?.into_response())
}

pub async fn update(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> AppResult<Response> {
    let (detail, batch, existing) = load_existing(&state, order_id).await?;
    let raw = RawForm::from_pairs(pairs);
    let result = match raw.to_input() {
        Ok(input) => orders::update(&state.pool, order_id, &input).await,
        Err(msg) => {
            let page = build_form(
                &state,
                batch,
                &raw,
                Some((&detail, existing)),
                Some(msg),
                None,
            )
            .await?;
            return Ok((StatusCode::UNPROCESSABLE_ENTITY, render(page)?).into_response());
        }
    };
    handle_save(&state, batch, &raw, Some((&detail, existing)), result).await
}

/// Setelah create/update: sukses → kembali ke batch; gagal → tampilkan form lagi.
async fn handle_save(
    state: &AppState,
    batch: Batch,
    raw: &RawForm,
    existing: Option<(&OrderDetail, Existing)>,
    result: Result<(), SaveError>,
) -> AppResult<Response> {
    match result {
        Ok(()) => Ok(Redirect::to(&format!("/batches/{}", batch.id)).into_response()),
        Err(e) => {
            let Some(msg) = save_error_message(&e) else {
                return Err(AppError::Internal(e.into()));
            };
            let duplicate_id = match e {
                SaveError::Duplicate { existing_id } => Some(existing_id),
                _ => None,
            };
            let page = build_form(state, batch, raw, existing, Some(msg), duplicate_id).await?;
            Ok((StatusCode::UNPROCESSABLE_ENTITY, render(page)?).into_response())
        }
    }
}

// ---------------------------------------------------------------------------
// Status bayar (htmx), hapus, dan tagihan WA
// ---------------------------------------------------------------------------

/// Respons htmx untuk toggle lunas: kartu order baru + ringkasan (out-of-band)
/// + toast "ditandai lunas / Urungkan".
#[derive(Template)]
#[template(path = "partials/paid_response.html")]
struct PaidResponse {
    o: OrderRow,
    summary: Summary,
}

pub async fn toggle_paid(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    headers: HeaderMap,
) -> AppResult<Response> {
    orders::toggle_paid(&state.pool, order_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let detail = orders::get_detail(&state.pool, order_id)
        .await?
        .ok_or(AppError::NotFound)?;

    if !is_htmx(&headers) {
        // Tanpa JavaScript: form POST biasa → kembali ke halaman batch.
        return Ok(Redirect::to(&format!("/batches/{}", detail.batch_id)).into_response());
    }
    let summary = batches::summary(&state.pool, detail.batch_id).await?;
    Ok(render(PaidResponse {
        o: OrderRow::from(&detail),
        summary,
    })?
    .into_response())
}

pub async fn delete(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
) -> AppResult<Redirect> {
    match orders::delete(&state.pool, order_id).await {
        Ok(batch_id) => Ok(Redirect::to(&format!("/batches/{batch_id}"))),
        Err(SaveError::NotFound) => Err(AppError::NotFound),
        Err(SaveError::Db(e)) => Err(e.into()),
        Err(e) => Err(AppError::BadRequest(e.to_string())),
    }
}

/// F5: `GET /orders/{id}/wa` → 302 ke `https://wa.me/...?text=...`.
/// Browser HP membuka aplikasi WhatsApp dengan pesan sudah terisi.
pub async fn wa_redirect(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
) -> AppResult<Response> {
    let detail = orders::get_detail(&state.pool, order_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if detail.phone.is_empty() {
        return Err(AppError::BadRequest(
            "Pembeli ini belum punya nomor WhatsApp.".into(),
        ));
    }
    let template = settings::bill_template(&state.pool).await?;
    let pay_link = billing::pay_link(&state.config.base_url, &detail.pay_code);
    let message = bill_message(&template, &detail, &pay_link);
    let link = billing::wa_link(&detail.phone, &message);
    Ok((StatusCode::FOUND, [(header::LOCATION, link)]).into_response())
}

fn bill_message(template: &str, detail: &OrderDetail, pay_link: &str) -> String {
    billing::render_message(
        template,
        &BillData {
            name: &detail.customer_name,
            batch: &detail.batch_name,
            total: detail.total(),
            link: pay_link,
        },
    )
}
