//! Query tabel `batches` — fitur F2 dan rekap F7.

use sqlx::SqlitePool;

use crate::domain::date;
use crate::domain::money::Rupiah;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Batch {
    pub id: i64,
    pub name: String,
    pub delivery_date: String,
    pub status: String,
}

impl Batch {
    pub fn is_open(&self) -> bool {
        self.status == "open"
    }

    /// "Sabtu, 12 Des" untuk tampilan.
    pub fn delivery_pretty(&self) -> String {
        date::pretty(&self.delivery_date)
    }
}

const COLS: &str = "id, name, delivery_date, status";

pub async fn list(pool: &SqlitePool) -> sqlx::Result<Vec<Batch>> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM batches ORDER BY status = 'open' DESC, delivery_date DESC, id DESC"
    ))
    .fetch_all(pool)
    .await
}

pub async fn get(pool: &SqlitePool, id: i64) -> sqlx::Result<Option<Batch>> {
    sqlx::query_as(&format!("SELECT {COLS} FROM batches WHERE id = ?"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Batch "saat ini" untuk halaman awal: batch buka terbaru; kalau tidak ada,
/// batch terakhir yang pernah dibuat.
pub async fn current(pool: &SqlitePool) -> sqlx::Result<Option<Batch>> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM batches ORDER BY status = 'open' DESC, delivery_date DESC, id DESC LIMIT 1"
    ))
    .fetch_optional(pool)
    .await
}

pub async fn create(pool: &SqlitePool, name: &str, delivery_date: &str) -> sqlx::Result<i64> {
    let res = sqlx::query("INSERT INTO batches (name, delivery_date) VALUES (?, ?)")
        .bind(name)
        .bind(delivery_date)
        .execute(pool)
        .await?;
    Ok(res.last_insert_rowid())
}

/// Ubah status buka/tutup ('open' / 'closed').
pub async fn set_status(pool: &SqlitePool, id: i64, status: &str) -> sqlx::Result<bool> {
    let res = sqlx::query("UPDATE batches SET status = ? WHERE id = ?")
        .bind(status)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() == 1)
}

/// Satu baris rekap produksi: "Menu Ukuran", harga ukuran sekarang, total qty.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RecapLine {
    pub name: String,
    pub price: i64,
    pub qty: i64,
}

impl RecapLine {
    pub fn price(&self) -> Rupiah {
        Rupiah(self.price)
    }
}

/// F7: jumlah per menu **per ukuran** yang harus diproduksi (query TRD §5,
/// dipecah per ukuran sejak ADR-013 — "Milktea Large" dan "Milktea Reguler" terpisah),
/// diurutkan dari yang paling banyak seperti di desain.
pub async fn recap_items(pool: &SqlitePool, batch_id: i64) -> sqlx::Result<Vec<RecapLine>> {
    sqlx::query_as(
        "SELECT p.name || ' ' || v.name AS name, v.price AS price, SUM(oi.qty) AS qty
         FROM order_items oi
         JOIN orders o           ON o.id = oi.order_id
         JOIN product_variants v ON v.id = oi.variant_id
         JOIN products p         ON p.id = v.product_id
         WHERE o.batch_id = ?
         GROUP BY v.id
         ORDER BY qty DESC, p.sort_order, p.name, v.sort_order",
    )
    .bind(batch_id)
    .fetch_all(pool)
    .await
}

/// Ringkasan uang satu batch: omzet total dan pembagian lunas / belum.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub order_count: i64,
    pub paid_count: i64,
    pub unpaid_count: i64,
    pub paid_total: Rupiah,
    pub unpaid_total: Rupiah,
}

impl Summary {
    /// Omzet batch = semua order (lunas + belum), sudah termasuk ongkir.
    pub fn revenue(&self) -> Rupiah {
        Rupiah(self.paid_total.0 + self.unpaid_total.0)
    }
}

/// Omzet dihitung per order (Σ item + ongkir) lalu dijumlahkan per status.
/// Hasilnya sama dengan query omzet di TRD §5, ditambah pemisahan lunas/belum
/// yang dibutuhkan desain kartu ringkasan.
pub async fn summary(pool: &SqlitePool, batch_id: i64) -> sqlx::Result<Summary> {
    // Tuple `(String, i64, i64)` juga bisa jadi target `query_as`.
    let rows: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT o.pay_status,
                COUNT(*) AS n,
                SUM(o.shipping + COALESCE(
                    (SELECT SUM(oi.qty * oi.unit_price) FROM order_items oi WHERE oi.order_id = o.id), 0
                )) AS total
         FROM orders o
         WHERE o.batch_id = ?
         GROUP BY o.pay_status",
    )
    .bind(batch_id)
    .fetch_all(pool)
    .await?;

    let mut s = Summary::default();
    for (status, n, total) in rows {
        if status == "paid" {
            s.paid_count = n;
            s.paid_total = Rupiah(total);
        } else {
            s.unpaid_count = n;
            s.unpaid_total = Rupiah(total);
        }
    }
    s.order_count = s.paid_count + s.unpaid_count;
    Ok(s)
}
