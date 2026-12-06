//! Query tabel `orders` + `order_items` — fitur F3–F6.
//!
//! Menyimpan order melibatkan beberapa tabel (customers, orders, order_items),
//! jadi semuanya dibungkus satu transaksi: berhasil semua atau batal semua.

use std::collections::HashMap;

use sqlx::SqlitePool;

use crate::domain::money::Rupiah;
use crate::domain::order::{self, Line, OrderError};
use crate::domain::paycode;

use super::customers;

/// Data dari form order, sudah dibersihkan oleh handler
/// (nomor sudah dinormalisasi, qty 0 sudah dibuang).
#[derive(Debug, Clone)]
pub struct OrderInput {
    pub customer_name: String,
    pub phone: String,
    pub shipping: Rupiah,
    pub note: Option<String>,
    /// (variant_id, qty) — yang dipesan adalah **ukuran** tertentu dari menu.
    pub items: Vec<(i64, i64)>,
}

/// Semua alasan order gagal disimpan. `#[from]` membuat operator `?`
/// otomatis mengubah `sqlx::Error` / `OrderError` jadi `SaveError`.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("Batch sudah ditutup, order tidak bisa ditambah atau diubah")]
    BatchClosed,
    #[error("Pembeli ini sudah punya order di batch ini")]
    Duplicate { existing_id: i64 },
    #[error("Order yang sudah lunas tidak bisa dihapus")]
    AlreadyPaid,
    #[error("Menu/ukuran tidak ditemukan atau sudah nonaktif")]
    UnknownProduct,
    #[error("Order tidak ditemukan")]
    NotFound,
    #[error(transparent)]
    Invalid(#[from] OrderError),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// Ringkasan satu order untuk daftar di halaman batch.
#[derive(Debug, Clone)]
pub struct OrderRow {
    pub id: i64,
    pub customer_name: String,
    pub paid: bool,
    pub items_text: String, // "Milktea Large ×2, Cendol Reguler ×1"
    pub total: Rupiah,
}

/// Satu item lengkap dengan nama menu + ukuran (untuk halaman bayar & form edit).
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ItemDetail {
    pub product_id: i64,
    pub variant_id: i64,
    pub product_name: String,
    pub variant_name: String,
    /// Label siap tampil, contoh "Milktea Large".
    pub name: String,
    pub qty: i64,
    pub unit_price: i64,
}

impl ItemDetail {
    pub fn subtotal(&self) -> Rupiah {
        Rupiah(self.unit_price.saturating_mul(self.qty))
    }
}

/// Order lengkap untuk halaman bayar, form edit, dan link WA.
#[derive(Debug, Clone)]
pub struct OrderDetail {
    pub id: i64,
    pub batch_id: i64,
    pub batch_name: String,
    pub batch_open: bool,
    pub customer_name: String,
    pub phone: String,
    pub shipping: Rupiah,
    pub paid: bool,
    pub pay_code: String,
    pub note: Option<String>,
    pub items: Vec<ItemDetail>,
}

impl OrderDetail {
    pub fn total(&self) -> Rupiah {
        let lines: Vec<Line> = self
            .items
            .iter()
            .map(|i| Line {
                unit_price: Rupiah(i.unit_price),
                qty: i.qty,
            })
            .collect();
        // Data di DB sudah tervalidasi saat disimpan, jadi overflow praktis
        // mustahil; kalau terjadi, tampilkan 0 daripada panic.
        order::total(&lines, self.shipping).unwrap_or_default()
    }
}

/// Ubah detail order jadi baris ringkas (dipakai saat htmx minta 1 kartu).
/// Implementasi trait `From` = cara standar Rust untuk konversi antar tipe.
impl From<&OrderDetail> for OrderRow {
    fn from(d: &OrderDetail) -> Self {
        OrderRow {
            id: d.id,
            customer_name: d.customer_name.clone(),
            paid: d.paid,
            items_text: d
                .items
                .iter()
                .map(|i| format!("{} ×{}", i.name, i.qty))
                .collect::<Vec<_>>()
                .join(", "),
            total: d.total(),
        }
    }
}

/// Filter daftar order (F6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayFilter {
    All,
    Unpaid,
    Paid,
}

// ---------------------------------------------------------------------------
// Baca
// ---------------------------------------------------------------------------

/// Daftar order satu batch beserta teks item dan total (F4, F6).
pub async fn list_by_batch(
    pool: &SqlitePool,
    batch_id: i64,
    filter: PayFilter,
) -> sqlx::Result<Vec<OrderRow>> {
    let status_clause = match filter {
        PayFilter::All => "",
        PayFilter::Unpaid => "AND o.pay_status = 'unpaid'",
        PayFilter::Paid => "AND o.pay_status = 'paid'",
    };

    // Query 1: order + nama pembeli. Belum bayar ditaruh di atas.
    let orders: Vec<(i64, String, String, i64)> = sqlx::query_as(&format!(
        "SELECT o.id, c.name, o.pay_status, o.shipping
         FROM orders o JOIN customers c ON c.id = o.customer_id
         WHERE o.batch_id = ? {status_clause}
         ORDER BY o.pay_status = 'paid', o.created_at, o.id"
    ))
    .bind(batch_id)
    .fetch_all(pool)
    .await?;

    // Query 2: semua item di batch ini sekaligus (hindari N+1 query).
    let items: Vec<(i64, String, i64, i64)> = sqlx::query_as(
        "SELECT oi.order_id, p.name || ' ' || v.name, oi.qty, oi.unit_price
         FROM order_items oi
         JOIN orders o           ON o.id = oi.order_id
         JOIN product_variants v ON v.id = oi.variant_id
         JOIN products p         ON p.id = v.product_id
         WHERE o.batch_id = ?
         ORDER BY oi.id",
    )
    .bind(batch_id)
    .fetch_all(pool)
    .await?;

    // Kelompokkan item per order_id. `HashMap` = map di Go.
    // `entry().or_default()` = ambil Vec untuk key itu, buat kosong kalau belum ada.
    let mut by_order: HashMap<i64, Vec<(String, i64, i64)>> = HashMap::new();
    for (order_id, name, qty, price) in items {
        by_order
            .entry(order_id)
            .or_default()
            .push((name, qty, price));
    }

    // `into_iter().map(...).collect()` = ubah tiap order jadi OrderRow.
    let rows = orders
        .into_iter()
        .map(|(id, customer_name, status, shipping)| {
            let its = by_order.remove(&id).unwrap_or_default();
            let lines: Vec<Line> = its
                .iter()
                .map(|(_, qty, price)| Line {
                    unit_price: Rupiah(*price),
                    qty: *qty,
                })
                .collect();
            let items_text = its
                .iter()
                .map(|(name, qty, _)| format!("{name} ×{qty}"))
                .collect::<Vec<_>>()
                .join(", ");
            OrderRow {
                id,
                customer_name,
                paid: status == "paid",
                items_text,
                total: order::total(&lines, Rupiah(shipping)).unwrap_or_default(),
            }
        })
        .collect();
    Ok(rows)
}

/// Satu order lengkap berdasarkan id (admin).
pub async fn get_detail(pool: &SqlitePool, id: i64) -> sqlx::Result<Option<OrderDetail>> {
    load_detail(pool, "o.id = ?", Bind::Int(id)).await
}

/// Satu order lengkap berdasarkan kode bayar (halaman publik).
pub async fn get_by_pay_code(pool: &SqlitePool, code: &str) -> sqlx::Result<Option<OrderDetail>> {
    load_detail(pool, "o.pay_code = ?", Bind::Text(code.to_string())).await
}

/// Nilai untuk `bind` yang bisa angka atau teks. `enum` di Rust bisa membawa
/// data di tiap variannya (tagged union) — tidak ada padanan langsung di Go.
enum Bind {
    Int(i64),
    Text(String),
}

async fn load_detail(
    pool: &SqlitePool,
    where_clause: &str,
    bind: Bind,
) -> sqlx::Result<Option<OrderDetail>> {
    type Head = (
        i64,
        i64,
        String,
        String,
        String,
        Option<String>,
        i64,
        String,
        String,
        Option<String>,
    );
    let sql = format!(
        "SELECT o.id, o.batch_id, b.name, b.status, c.name, c.phone,
                o.shipping, o.pay_status, o.pay_code, o.note
         FROM orders o
         JOIN batches b   ON b.id = o.batch_id
         JOIN customers c ON c.id = o.customer_id
         WHERE {where_clause}"
    );
    let query = sqlx::query_as::<_, Head>(&sql);
    let query = match bind {
        Bind::Int(v) => query.bind(v),
        Bind::Text(v) => query.bind(v),
    };
    // `let ... else` = kalau pola tidak cocok (None), jalankan blok else.
    let Some(head) = query.fetch_optional(pool).await? else {
        return Ok(None);
    };
    let (
        id,
        batch_id,
        batch_name,
        batch_status,
        customer_name,
        phone,
        shipping,
        pay_status,
        pay_code,
        note,
    ) = head;

    let items: Vec<ItemDetail> = sqlx::query_as(
        "SELECT v.product_id, oi.variant_id,
                p.name AS product_name, v.name AS variant_name,
                p.name || ' ' || v.name AS name,
                oi.qty, oi.unit_price
         FROM order_items oi
         JOIN product_variants v ON v.id = oi.variant_id
         JOIN products p         ON p.id = v.product_id
         WHERE oi.order_id = ?
         ORDER BY p.sort_order, p.name, v.sort_order",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    Ok(Some(OrderDetail {
        id,
        batch_id,
        batch_name,
        batch_open: batch_status == "open",
        customer_name,
        phone: phone.unwrap_or_default(),
        shipping: Rupiah(shipping),
        paid: pay_status == "paid",
        pay_code,
        note,
        items,
    }))
}

// ---------------------------------------------------------------------------
// Tulis
// ---------------------------------------------------------------------------

/// Simpan order baru (F3). Harga menu dikunci ke `unit_price` saat ini.
pub async fn create(
    pool: &SqlitePool,
    batch_id: i64,
    input: &OrderInput,
) -> Result<i64, SaveError> {
    // `begin()` memulai transaksi. Kalau fungsi keluar karena error sebelum
    // `commit()`, transaksi otomatis di-rollback saat variabel `tx` di-drop.
    let mut tx = pool.begin().await?;

    ensure_batch_open(&mut tx, batch_id).await?;
    let customer_id = customers::upsert(&mut tx, &input.customer_name, &input.phone).await?;
    ensure_no_duplicate(&mut tx, batch_id, customer_id, None).await?;

    // Ambil harga terkini untuk setiap ukuran yang dipilih (harus aktif).
    let mut priced: Vec<Priced> = Vec::new();
    for &(variant_id, qty) in &input.items {
        let (product_id, price) = current_price(&mut tx, variant_id).await?;
        priced.push(Priced {
            variant_id,
            product_id,
            qty,
            price,
        });
    }
    validate(&priced, input.shipping)?;

    // Kode bayar acak; peluang tabrakan ~1 banding 2^59, jadi tidak di-retry.
    let order_id = sqlx::query(
        "INSERT INTO orders (batch_id, customer_id, shipping, pay_code, note) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(batch_id)
    .bind(customer_id)
    .bind(input.shipping.0)
    .bind(paycode::generate())
    .bind(&input.note)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();

    insert_items(&mut tx, order_id, &priced).await?;
    tx.commit().await?;
    Ok(order_id)
}

/// Ubah order (F3). Menu yang sudah ada di order tetap memakai harga lama
/// (harga terkunci); menu yang baru ditambahkan memakai harga saat ini.
pub async fn update(pool: &SqlitePool, order_id: i64, input: &OrderInput) -> Result<(), SaveError> {
    let mut tx = pool.begin().await?;

    let batch_id: i64 = sqlx::query_scalar("SELECT batch_id FROM orders WHERE id = ?")
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(SaveError::NotFound)?;
    ensure_batch_open(&mut tx, batch_id).await?;

    let customer_id = customers::upsert(&mut tx, &input.customer_name, &input.phone).await?;
    ensure_no_duplicate(&mut tx, batch_id, customer_id, Some(order_id)).await?;

    // Harga yang sudah terkunci di order ini, per ukuran: variant_id → (product_id, harga).
    let locked: HashMap<i64, (i64, i64)> = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT variant_id, product_id, unit_price FROM order_items WHERE order_id = ?",
    )
    .bind(order_id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(variant_id, product_id, price)| (variant_id, (product_id, price)))
    .collect();

    let mut priced = Vec::new();
    for &(variant_id, qty) in &input.items {
        // Ukuran yang sudah ada di order → harga lama (walau ukurannya kini
        // diarsipkan/menunya nonaktif). Ukuran baru → harga saat ini.
        let (product_id, price) = match locked.get(&variant_id) {
            Some(&(product_id, price)) => (product_id, Rupiah(price)),
            None => current_price(&mut tx, variant_id).await?,
        };
        priced.push(Priced {
            variant_id,
            product_id,
            qty,
            price,
        });
    }
    validate(&priced, input.shipping)?;

    sqlx::query("UPDATE orders SET customer_id = ?, shipping = ?, note = ? WHERE id = ?")
        .bind(customer_id)
        .bind(input.shipping.0)
        .bind(&input.note)
        .bind(order_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM order_items WHERE order_id = ?")
        .bind(order_id)
        .execute(&mut *tx)
        .await?;
    insert_items(&mut tx, order_id, &priced).await?;

    tx.commit().await?;
    Ok(())
}

/// Aturan #5: hanya order Belum bayar yang boleh dihapus.
/// Mengembalikan batch_id supaya handler tahu harus redirect ke mana.
pub async fn delete(pool: &SqlitePool, order_id: i64) -> Result<i64, SaveError> {
    let mut tx = pool.begin().await?;
    let (batch_id, status): (i64, String) =
        sqlx::query_as("SELECT batch_id, pay_status FROM orders WHERE id = ?")
            .bind(order_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(SaveError::NotFound)?;
    ensure_batch_open(&mut tx, batch_id).await?;
    if status == "paid" {
        return Err(SaveError::AlreadyPaid);
    }
    // order_items ikut terhapus lewat ON DELETE CASCADE.
    sqlx::query("DELETE FROM orders WHERE id = ?")
        .bind(order_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(batch_id)
}

/// F6: balik status Belum bayar ⇄ Lunas. Aturan #3: tetap boleh walau
/// batch sudah ditutup. Mengembalikan status baru (`true` = lunas).
pub async fn toggle_paid(pool: &SqlitePool, order_id: i64) -> sqlx::Result<Option<bool>> {
    let status: Option<String> = sqlx::query_scalar(
        "UPDATE orders
         SET pay_status = CASE pay_status WHEN 'paid' THEN 'unpaid' ELSE 'paid' END
         WHERE id = ?
         RETURNING pay_status",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    Ok(status.map(|s| s == "paid"))
}

// ---------------------------------------------------------------------------
// Helper internal (tanpa `pub` = hanya bisa dipakai di file ini)
// ---------------------------------------------------------------------------

type Tx<'a> = sqlx::Transaction<'a, sqlx::Sqlite>;

/// Aturan #3: batch tertutup tidak menerima order baru / perubahan.
async fn ensure_batch_open(tx: &mut Tx<'_>, batch_id: i64) -> Result<(), SaveError> {
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM batches WHERE id = ?")
        .bind(batch_id)
        .fetch_optional(&mut **tx)
        .await?;
    match status.as_deref() {
        Some("open") => Ok(()),
        Some(_) => Err(SaveError::BatchClosed),
        None => Err(SaveError::NotFound),
    }
}

/// Satu pembeli satu order per batch (PRD "Data dan aturan bisnis").
/// Dicek manual supaya bisa kasih link ke order yang sudah ada.
async fn ensure_no_duplicate(
    tx: &mut Tx<'_>,
    batch_id: i64,
    customer_id: i64,
    except_order: Option<i64>,
) -> Result<(), SaveError> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM orders WHERE batch_id = ? AND customer_id = ? AND id != ?",
    )
    .bind(batch_id)
    .bind(customer_id)
    .bind(except_order.unwrap_or(-1))
    .fetch_optional(&mut **tx)
    .await?;
    match existing {
        Some(existing_id) => Err(SaveError::Duplicate { existing_id }),
        None => Ok(()),
    }
}

/// Satu item yang harganya sudah ditentukan, siap disimpan.
struct Priced {
    variant_id: i64,
    product_id: i64,
    qty: i64,
    price: Rupiah,
}

/// Harga ukuran saat ini. Ukuran harus belum diarsipkan dan menunya aktif.
async fn current_price(tx: &mut Tx<'_>, variant_id: i64) -> Result<(i64, Rupiah), SaveError> {
    let row: Option<(i64, i64)> = sqlx::query_as(
        "SELECT v.product_id, v.price
         FROM product_variants v JOIN products p ON p.id = v.product_id
         WHERE v.id = ? AND v.archived = 0 AND p.active = 1",
    )
    .bind(variant_id)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|(product_id, price)| (product_id, Rupiah(price)))
        .ok_or(SaveError::UnknownProduct)
}

fn validate(priced: &[Priced], shipping: Rupiah) -> Result<(), OrderError> {
    let lines: Vec<Line> = priced
        .iter()
        .map(|p| Line {
            unit_price: p.price,
            qty: p.qty,
        })
        .collect();
    order::validate(&lines, shipping)
}

async fn insert_items(tx: &mut Tx<'_>, order_id: i64, priced: &[Priced]) -> sqlx::Result<()> {
    for p in priced {
        sqlx::query(
            "INSERT INTO order_items (order_id, product_id, variant_id, qty, unit_price)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(order_id)
        .bind(p.product_id)
        .bind(p.variant_id)
        .bind(p.qty)
        .bind(p.price.0)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Integration test: memakai SQLite in-memory + migrasi asli.
// `#[tokio::test]` = test async (butuh runtime tokio).
// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{batches, products, test_pool};
    use crate::domain::variant::SizeInput;

    fn size(id: Option<i64>, name: &str, price: i64) -> SizeInput {
        SizeInput {
            id,
            name: name.into(),
            price: Rupiah(price),
        }
    }

    /// Buat menu satu ukuran "Reguler", kembalikan id ukurannya (variant_id).
    async fn menu(pool: &SqlitePool, name: &str, price: i64) -> i64 {
        let product = products::create(pool, name, &[size(None, "Reguler", price)])
            .await
            .unwrap();
        sqlx::query_scalar("SELECT id FROM product_variants WHERE product_id = ?")
            .bind(product)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn product_of(pool: &SqlitePool, variant: i64) -> i64 {
        sqlx::query_scalar("SELECT product_id FROM product_variants WHERE id = ?")
            .bind(variant)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// Mengembalikan (pool, batch, variant Milktea Reguler, variant Cendol Reguler).
    async fn setup() -> (SqlitePool, i64, i64, i64) {
        let pool = test_pool().await;
        let milktea = menu(&pool, "Milktea", 15_000).await;
        let cendol = menu(&pool, "Cendol", 12_000).await;
        let batch = batches::create(&pool, "PO Jumat 12 Des", "2026-12-12")
            .await
            .unwrap();
        (pool, batch, milktea, cendol)
    }

    fn input(name: &str, phone: &str, items: Vec<(i64, i64)>) -> OrderInput {
        OrderInput {
            customer_name: name.into(),
            phone: phone.into(),
            shipping: Rupiah(5_000),
            note: None,
            items,
        }
    }

    #[tokio::test]
    async fn create_order_and_recap() {
        let (pool, batch, milktea, cendol) = setup().await;
        let id = create(
            &pool,
            batch,
            &input("Bu Sari", "6281234567890", vec![(milktea, 2), (cendol, 1)]),
        )
        .await
        .unwrap();
        create(
            &pool,
            batch,
            &input("Mas Dika", "6281398765432", vec![(milktea, 1)]),
        )
        .await
        .unwrap();

        let detail = get_detail(&pool, id).await.unwrap().unwrap();
        assert_eq!(detail.total(), Rupiah(47_000));
        assert!(paycode::is_well_formed(&detail.pay_code));

        let recap = batches::recap_items(&pool, batch).await.unwrap();
        assert_eq!(recap[0].name, "Milktea Reguler");
        assert_eq!(recap[0].qty, 3);
        assert_eq!(recap[1].qty, 1);

        let s = batches::summary(&pool, batch).await.unwrap();
        assert_eq!(s.order_count, 2);
        // 47.000 + (15.000 + 5.000)
        assert_eq!(s.revenue(), Rupiah(67_000));
    }

    #[tokio::test]
    async fn price_is_locked_after_product_change() {
        let (pool, batch, milktea, _) = setup().await;
        let id = create(
            &pool,
            batch,
            &input("Bu Sari", "6281234567890", vec![(milktea, 2)]),
        )
        .await
        .unwrap();
        let product = product_of(&pool, milktea).await;
        products::update(
            &pool,
            product,
            "Milktea",
            &[size(Some(milktea), "Reguler", 20_000)],
        )
        .await
        .unwrap();

        // Order lama tetap pakai harga 15.000
        assert_eq!(
            get_detail(&pool, id).await.unwrap().unwrap().total(),
            Rupiah(35_000)
        );
        // Edit qty: harga tetap terkunci
        update(
            &pool,
            id,
            &input("Bu Sari", "6281234567890", vec![(milktea, 3)]),
        )
        .await
        .unwrap();
        assert_eq!(
            get_detail(&pool, id).await.unwrap().unwrap().total(),
            Rupiah(50_000)
        );
    }

    #[tokio::test]
    async fn closed_batch_rejects_new_orders_but_allows_pay_toggle() {
        let (pool, batch, milktea, _) = setup().await;
        let id = create(
            &pool,
            batch,
            &input("Bu Sari", "6281234567890", vec![(milktea, 1)]),
        )
        .await
        .unwrap();
        batches::set_status(&pool, batch, "closed").await.unwrap();

        let err = create(
            &pool,
            batch,
            &input("Mas Dika", "6281398765432", vec![(milktea, 1)]),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, SaveError::BatchClosed));

        assert_eq!(toggle_paid(&pool, id).await.unwrap(), Some(true));
    }

    #[tokio::test]
    async fn one_order_per_customer_per_batch() {
        let (pool, batch, milktea, _) = setup().await;
        let first = create(
            &pool,
            batch,
            &input("Bu Sari", "6281234567890", vec![(milktea, 1)]),
        )
        .await
        .unwrap();
        let err = create(
            &pool,
            batch,
            &input("Sari", "6281234567890", vec![(milktea, 1)]),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, SaveError::Duplicate { existing_id } if existing_id == first));
    }

    #[tokio::test]
    async fn paid_order_cannot_be_deleted() {
        let (pool, batch, milktea, _) = setup().await;
        let id = create(
            &pool,
            batch,
            &input("Bu Sari", "6281234567890", vec![(milktea, 1)]),
        )
        .await
        .unwrap();
        toggle_paid(&pool, id).await.unwrap();
        assert!(matches!(
            delete(&pool, id).await,
            Err(SaveError::AlreadyPaid)
        ));
        toggle_paid(&pool, id).await.unwrap();
        assert_eq!(delete(&pool, id).await.unwrap(), batch);
        assert!(get_detail(&pool, id).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn inactive_product_and_empty_order_rejected() {
        let (pool, batch, milktea, _) = setup().await;
        let product = product_of(&pool, milktea).await;
        products::toggle_active(&pool, product).await.unwrap();
        let err = create(
            &pool,
            batch,
            &input("Bu Sari", "6281234567890", vec![(milktea, 1)]),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, SaveError::UnknownProduct));

        let err = create(&pool, batch, &input("Bu Sari", "6281234567890", vec![]))
            .await
            .unwrap_err();
        assert!(matches!(err, SaveError::Invalid(OrderError::NoItems)));
    }

    #[tokio::test]
    async fn sizes_are_separate_lines_and_survive_removal() {
        let (pool, batch, milktea, _) = setup().await;
        let product = product_of(&pool, milktea).await;
        products::update(
            &pool,
            product,
            "Milktea",
            &[
                size(Some(milktea), "Reguler", 15_000),
                size(None, "Large", 20_000),
            ],
        )
        .await
        .unwrap();
        let large: i64 = sqlx::query_scalar("SELECT id FROM product_variants WHERE name = 'Large'")
            .fetch_one(&pool)
            .await
            .unwrap();

        let id = create(
            &pool,
            batch,
            &input("Bu Sari", "6281234567890", vec![(milktea, 1), (large, 2)]),
        )
        .await
        .unwrap();
        let d = get_detail(&pool, id).await.unwrap().unwrap();
        assert_eq!(d.total(), Rupiah(15_000 + 40_000 + 5_000));
        assert_eq!(
            OrderRow::from(&d).items_text,
            "Milktea Reguler ×1, Milktea Large ×2"
        );

        // Rekap dipisah per ukuran.
        let recap = batches::recap_items(&pool, batch).await.unwrap();
        assert_eq!(recap[0].name, "Milktea Large");
        assert_eq!(recap[0].qty, 2);

        // Hapus ukuran Large dari menu: sudah dipakai → diarsipkan, order lama utuh.
        products::update(
            &pool,
            product,
            "Milktea",
            &[size(Some(milktea), "Reguler", 15_000)],
        )
        .await
        .unwrap();
        let d = get_detail(&pool, id).await.unwrap().unwrap();
        assert_eq!(d.items.len(), 2);
        assert_eq!(d.total(), Rupiah(60_000));

        // Order baru tidak bisa memakai ukuran yang diarsipkan…
        let err = create(
            &pool,
            batch,
            &input("Mas Dika", "6281398765432", vec![(large, 1)]),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, SaveError::UnknownProduct));
        // …tapi order lama yang sudah memuatnya tetap bisa diedit (harga terkunci).
        update(
            &pool,
            id,
            &input("Bu Sari", "6281234567890", vec![(large, 3)]),
        )
        .await
        .unwrap();
        assert_eq!(
            get_detail(&pool, id).await.unwrap().unwrap().total(),
            Rupiah(65_000)
        );
    }
}
