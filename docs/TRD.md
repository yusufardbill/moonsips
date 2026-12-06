# TRD MoonSips Pre-Order
 
**Tanggal:** 6 Desember 2026 · **Penulis:** Ucup · **Referensi:** PRD MoonSips Pre-Order
 
Dokumen ini menjelaskan cara membangun kebutuhan di PRD MoonSips Pre-Order dengan Rust. Prinsipnya: sesederhana mungkin, cukup untuk satu admin.
 
## 1. Keputusan arsitektur
 
Seluruh aplikasi berupa satu binary Rust. Binary ini merender semua halaman sebagai HTML di server dan menyimpan data di satu file SQLite. Tidak ada frontend terpisah, message broker, atau container yang wajib.
 
| Keputusan | Pilihan | Alasan | Yang ditolak |
| --- | --- | --- | --- |
| Bentuk aplikasi | Monolith, satu binary | Satu admin dengan puluhan order per minggu cukup dilayani satu proses | Microservices |
| Database | SQLite (mode WAL) | Tanpa operasional, backup cukup salin satu file, dan lebih dari cukup untuk satu penulis | PostgreSQL |
| UI | HTML server-rendered + htmx | Semua logika ada di Rust, jadi cukup belajar satu bahasa | SPA React/Vue |
| Kirim WA | Link `wa.me` yang dibuka browser | Gratis, tidak perlu persetujuan Meta, dan sesuai PRD (admin tetap yang menekan kirim) | WhatsApp Business API |
| Hosting | VPS yang sudah ada | Tidak ada biaya tambahan | PaaS berbayar |
 
## 2. Arsitektur
 
```mermaid
flowchart LR
  Admin[HP admin<br/>browser] -->|HTTPS| Caddy[Caddy<br/>reverse proxy + TLS]
  Pembeli[HP pembeli] -->|HTTPS /bayar/code| Caddy
  Caddy -->|127.0.0.1:3000| App[moonsips<br/>axum binary]
  App --> DB[(SQLite<br/>moonsips.db)]
  App --> Static[static/<br/>htmx, css, qris.png]
  Cron[cron 02:00] -->|.backup| Backup[(backup/<br/>14 hari)]
  DB -.-> Cron
  Admin -->|buka link wa.me| WA[WhatsApp]
  WA -->|pesan + link bayar| Pembeli
```
 
- Admin membuka aplikasi lewat HTTPS. Caddy meneruskan request ke binary `moonsips` yang hanya listen di localhost.
- Saat admin menekan Kirim tagihan, server membalas dengan redirect ke `wa.me`. WhatsApp di HP admin lalu terbuka dengan pesan yang sudah terisi.
- Pembeli membuka link halaman bayar dari pesan itu. Halamannya publik dan read-only, dan isinya rincian, total, dan QRIS.
 
## 3. Tech stack
 
Ada sembilan crate inti, ditambah `urlencoding` dan `rand`. Versinya dikunci di `Cargo.lock` waktu proyek dibuat.
 
| Kebutuhan | Crate | Padanan di Go | Catatan |
| --- | --- | --- | --- |
| Runtime async | `tokio` | goroutine + runtime | Fitur `full` |
| Web framework | `axum` | `chi` | Router, extractor, middleware lewat `tower` |
| Database | `sqlx` (fitur `sqlite`) | `sqlx` / `pgx` | Query dicek saat compile, migrasi sudah bawaan |
| Template HTML | `askama` | `html/template` | Template dicek saat compile |
| Serialisasi form | `serde` | `encoding/json` + tag | `#[derive(Deserialize)]` untuk form |
| Sesi login | `tower-sessions` + store SQLite | `gorilla/sessions` | Data sesi disimpan di server |
| Hash password | `argon2` | `x/crypto/argon2` | Hash disimpan di env |
| Error | `anyhow` di handler, `thiserror` di domain | `fmt.Errorf` / custom error | |
| Logging | `tracing` + `tracing-subscriber` | `zap` | Log ke stdout, ditangkap journald |
| Encode URL | `urlencoding` | `net/url` | Untuk teks pesan `wa.me` |
| Kode acak | `rand` | `crypto/rand` | Untuk kode halaman bayar |
 
Di sisi browser cukup `htmx` sebagai satu file JS statis, plus CSS sederhana tanpa build step.
 
## 4. Struktur project
 
Kode dibagi jadi tiga bagian. `domain` berisi logika murni tanpa I/O sehingga gampang dites, `db` berisi query, dan `web` berisi handler HTTP. Handler hanya merangkai ketiganya.
 
```
moonsips/
├── Cargo.toml
├── migrations/              # file .sql, dijalankan sqlx saat start
├── templates/               # askama: layout.html, orders/*.html, pay.html
├── static/                  # htmx.min.js, app.css, qris.png (hasil upload)
└── src/
    ├── main.rs              # baca config, buka pool, jalankan migrasi, start server
    ├── config.rs            # env vars → struct Config
    ├── domain/
    │   ├── money.rs         # Rupiah(i64), format "Rp32.000"
    │   ├── phone.rs         # normalisasi nomor WA
    │   ├── order.rs         # hitung total, validasi
    │   └── billing.rs       # render pesan tagihan + link wa.me
    ├── db/
    │   ├── products.rs
    │   ├── batches.rs
    │   ├── orders.rs
    │   └── settings.rs
    └── web/
        ├── mod.rs           # router + AppState { pool, config }
        ├── auth.rs          # login, logout, middleware require_admin
        ├── products.rs
        ├── batches.rs
        ├── orders.rs
        ├── pay.rs           # halaman bayar publik
        └── error.rs         # AppError → respons HTTP
```
 
## 5. Skema database
 
Ada enam tabel. Uang disimpan sebagai `INTEGER` rupiah. Harga menu disalin ke `order_items.unit_price` saat order dibuat. Total tidak disimpan, melainkan dihitung dari item + ongkir.
 
```sql
-- migrations/0001_init.sql
PRAGMA foreign_keys = ON;
 
CREATE TABLE products (
    id         INTEGER PRIMARY KEY,
    name       TEXT    NOT NULL UNIQUE,
    price      INTEGER NOT NULL CHECK (price >= 0),
    active     INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0
);
 
CREATE TABLE batches (
    id            INTEGER PRIMARY KEY,
    name          TEXT NOT NULL,
    delivery_date TEXT NOT NULL,                 -- YYYY-MM-DD
    status        TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','closed')),
    created_at    TEXT NOT NULL DEFAULT (datetime('now'))
);
 
CREATE TABLE customers (
    id    INTEGER PRIMARY KEY,
    name  TEXT NOT NULL,
    phone TEXT UNIQUE                            -- sudah dinormalisasi: 628xxx
);
 
CREATE TABLE orders (
    id          INTEGER PRIMARY KEY,
    batch_id    INTEGER NOT NULL REFERENCES batches(id),
    customer_id INTEGER NOT NULL REFERENCES customers(id),
    shipping    INTEGER NOT NULL DEFAULT 0 CHECK (shipping >= 0),
    pay_status  TEXT    NOT NULL DEFAULT 'unpaid' CHECK (pay_status IN ('unpaid','paid')),
    pay_code    TEXT    NOT NULL UNIQUE,         -- 10 karakter acak untuk halaman bayar
    note        TEXT,
    created_at  TEXT    NOT NULL DEFAULT (datetime('now')),
    UNIQUE (batch_id, customer_id)
);
 
CREATE TABLE order_items (
    id         INTEGER PRIMARY KEY,
    order_id   INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    product_id INTEGER NOT NULL REFERENCES products(id),
    qty        INTEGER NOT NULL CHECK (qty >= 1),
    unit_price INTEGER NOT NULL
);
 
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,                      -- 'bill_template', 'qris_path'
    value TEXT NOT NULL
);
 
CREATE INDEX idx_orders_batch ON orders(batch_id);
```
 
Rekap jumlah per menu dalam satu batch (F7):
 
```sql
SELECT p.name, SUM(oi.qty) AS qty
FROM order_items oi
JOIN orders o   ON o.id = oi.order_id
JOIN products p ON p.id = oi.product_id
WHERE o.batch_id = ?
GROUP BY p.id
ORDER BY p.sort_order;
```
 
Omzet batch:
 
```sql
SELECT COALESCE(SUM(oi.qty * oi.unit_price), 0)
     + (SELECT COALESCE(SUM(shipping), 0) FROM orders WHERE batch_id = ?1)
FROM order_items oi
JOIN orders o ON o.id = oi.order_id
WHERE o.batch_id = ?1;
```
 
## 6. Routes
 
Semua route butuh login admin, kecuali `/login`, `/healthz`, dan `/bayar/{code}`. Form memakai POST biasa. htmx hanya dipakai untuk aksi kecil yang tidak perlu reload, misalnya toggle status bayar.
 
| Method | Path | Fungsi | Fitur PRD |
| --- | --- | --- | --- |
| GET, POST | `/login` | Form login, verifikasi password | Akses |
| POST | `/logout` | Hapus sesi | Akses |
| GET | `/` | Redirect ke batch yang sedang buka | |
| GET, POST | `/products` | Daftar menu dan tambah menu | F1 |
| POST | `/products/{id}` | Ubah nama, harga, status aktif | F1 |
| GET, POST | `/batches` | Daftar batch dan buka batch baru | F2 |
| POST | `/batches/{id}/close` | Tutup batch | F2 |
| GET | `/batches/{id}` | Daftar order, total per order, filter belum bayar | F4, F6 |
| GET | `/batches/{id}/recap` | Jumlah per menu dan omzet batch | F7 |
| GET, POST | `/batches/{id}/orders/new` | Form input order | F3 |
| GET, POST | `/orders/{id}/edit` | Ubah order | F3 |
| POST | `/orders/{id}/paid` | Toggle Belum bayar / Lunas (htmx) | F6 |
| POST | `/orders/{id}/delete` | Hapus order yang belum lunas | Aturan 5 |
| GET | `/orders/{id}/wa` | Redirect 302 ke link `wa.me` berisi tagihan | F5 |
| GET, POST | `/settings` | Atur template pesan dan upload gambar QRIS | F5 |
| GET | `/bayar/{code}` | Halaman bayar publik: rincian, total, QRIS | F5 |
| GET | `/healthz` | Health check | Operasional |
| GET | `/static/*` | File statis | |
 
## 7. Logika domain
 
Empat fungsi inti ditaruh di `src/domain` sebagai fungsi murni, jadi bisa dites tanpa database dan tanpa server.
 
**Uang.** Rupiah dibungkus newtype supaya tidak tertukar dengan angka lain, misalnya qty.
 
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Rupiah(pub i64);
 
impl std::fmt::Display for Rupiah {
    // tampil sebagai "Rp32.000"
}
```
 
**Total order.** Rumusnya `sum(qty × unit_price) + shipping`. Pakai `checked_mul` / `checked_add` supaya overflow jadi error, bukan angka yang salah.
 
**Normalisasi nomor WA.** Buang semua karakter non-digit. Kalau diawali `0`, ganti dengan `62`. Kalau sudah diawali `62`, biarkan. Kalau diawali `8`, tambahkan `62` di depan. Hasil akhirnya harus 10–15 digit. Kalau tidak, kembalikan `Err(PhoneError::Invalid)`.
 
| Input | Output |
| --- | --- |
| `0812-3456-7890` | `6281234567890` |
| `+62 812 3456 7890` | `6281234567890` |
| `812345678` | `62812345678` |
| `12345` | error |
 
**Pesan tagihan.** Template diambil dari `settings.bill_template`. Placeholder-nya sederhana, yaitu `{nama}`, `{total}`, `{link}`, dan `{batch}`, dan diganti pakai `str::replace` tanpa template engine. Hasilnya di-encode dengan `urlencoding::encode`, lalu dirangkai jadi `https://wa.me/{phone}?text={encoded}`.
 
Template default:
 
```
Halo {nama}, terima kasih sudah order MoonSips ({batch}).
Total: {total}
Rincian dan QRIS: {link}
```
 
**Kode bayar.** Kode dibuat bersamaan dengan order: 10 karakter alfanumerik dari `rand::distributions::Alphanumeric` (sekitar 59 bit acak). Panjang ini cukup supaya halaman bayar tidak bisa ditebak, dan ID order tidak pernah muncul di URL publik.
 
## 8. Keamanan dan konfigurasi
 
Hanya ada satu akun admin, jadi tidak perlu tabel user. Password disimpan sebagai hash argon2 di environment, dan sesi disimpan di SQLite.
 
- **Login:** form POST ke `/login`, lalu password diverifikasi terhadap `ADMIN_PASSWORD_HASH`. Kalau gagal 5 kali dalam 10 menit, login dikunci selama 10 menit. Counter-nya cukup disimpan di memori.
- **Sesi:** cookie `HttpOnly`, `Secure`, dan `SameSite=Lax`, berlaku 30 hari dan diperpanjang setiap kali dipakai.
- **CSRF:** semua aksi yang mengubah data memakai POST, dan cookie `SameSite=Lax` sudah menutup CSRF lintas situs. Untuk MVP belum perlu token CSRF terpisah.
- **Halaman bayar:** read-only dan diakses lewat `pay_code` acak. Yang ditampilkan hanya nama depan pembeli, tanpa nomor WA.
- **Upload QRIS:** hanya menerima PNG/JPEG maksimal 2 MB, dan disimpan dengan nama tetap `static/qris.png`.
- **Input:** semua query memakai parameter `sqlx`, bukan string format. Askama sudah meng-escape HTML secara default.
 
**Environment variables**
 
| Variabel | Contoh | Fungsi |
| --- | --- | --- |
| `DATABASE_URL` | `sqlite:///var/lib/moonsips/moonsips.db` | Lokasi database |
| `BIND_ADDR` | `127.0.0.1:3000` | Hanya listen di lokal; akses publik lewat reverse proxy |
| `BASE_URL` | `https://moonsips.example.com` | Dipakai untuk membentuk link halaman bayar |
| `ADMIN_PASSWORD_HASH` | `$argon2id$v=19$...` | Hash password admin |
| `RUST_LOG` | `moonsips=info,tower_http=info` | Level log |
 
Hash password cukup dibuat sekali lewat subcommand `moonsips hash-password`.
 
## 9. Deploy, operasional, dan testing
 
Aplikasi di-deploy sebagai satu binary di VPS, dijalankan oleh systemd, dan berada di belakang Caddy yang mengurus HTTPS otomatis. Backup cukup pakai cron harian.
 
**Deploy**
 
1. Jalankan `cargo build --release`, bisa di VPS atau di lokal dengan target yang sama.
2. Salin `target/release/moonsips` dan folder `static/` ke `/opt/moonsips/`. Folder `templates/` tidak perlu disalin karena askama sudah meng-compile-nya ke dalam binary.
3. Buat service systemd `moonsips.service` dengan `EnvironmentFile=/etc/moonsips.env`, `Restart=on-failure`, dan user khusus `moonsips`.
4. Konfigurasi Caddy: `moonsips.example.com { reverse_proxy 127.0.0.1:3000 }`.
5. Migrasi berjalan otomatis saat aplikasi start lewat `sqlx::migrate!()`.
 
**Operasional**
 
| Hal | Cara |
| --- | --- |
| Backup | Cron jam 02:00 menjalankan `sqlite3 moonsips.db ".backup backup/moonsips-$(date +%F).db"`; backup disimpan 14 hari |
| Log | `tracing` menulis ke stdout; baca dengan `journalctl -u moonsips` |
| Health check | `GET /healthz` mengembalikan 200 kalau `SELECT 1` berhasil |
| Update | Build, salin binary, lalu `systemctl restart moonsips` (downtime beberapa detik masih bisa diterima) |
 
**Testing**
 
- Unit test di `domain/`: format rupiah, normalisasi nomor (pakai tabel di atas), total + overflow, dan render template tagihan.
- Integration test pakai `#[sqlx::test]` dengan database sementara per test: buat batch, input order, cek rekap, dan pastikan order di batch yang sudah ditutup ditolak.
- Test HTTP pakai `tower::ServiceExt::oneshot`: halaman admin tanpa login harus diarahkan ke `/login`, dan `/bayar/{code}` dengan kode yang salah harus mengembalikan 404.
- Sebelum deploy, jalankan `cargo test`, `cargo clippy -- -D warnings`, dan `cargo fmt --check`.
 
## 10. Tahapan implementasi dan risiko
 
Setiap tahap menghasilkan sesuatu yang bisa dijalankan dan sekaligus mengenalkan konsep Rust baru.
 
| Tahap | Hasil | Konsep Rust yang dipelajari |
| --- | --- | --- |
| 1. Domain | `money`, `phone`, `order`, `billing` + unit test | struct, enum, `impl`, `Result`, trait `Display`, `#[test]` |
| 2. Database | Migrasi + modul `db/` + integration test | async/await, `sqlx`, `?`, error dengan `thiserror` |
| 3. Web dasar | Login, CRUD menu, batch, input order (F1–F4) | `axum` extractor, `State`, `askama`, middleware |
| 4. Tagihan | Redirect `wa.me`, halaman bayar, upload QRIS, status bayar, rekap (F5–F7) | multipart, `IntoResponse`, htmx |
| 5. Deploy | systemd + Caddy + backup, uji coba satu batch PO | build release, konfigurasi |
 
**Risiko**
 
| Risiko | Dampak | Mitigasi |
| --- | --- | --- |
| Kurva belajar Rust (borrow checker, async) | MVP molor | Tahap 1 tanpa async; minta bantuan saat compiler error membingungkan |
| Setiap Code Jelaskan Functional| code menjadi kotor| kebutuhan belajar|
| Compile time di VPS lama | Deploy lambat | Build di laptop, atau aktifkan `sccache` |
| Link `wa.me` tidak membuka aplikasi WA di sebagian HP | Tagihan gagal terkirim | Tetap tampilkan teks tagihan dengan tombol salin sebagai cadangan |
| File database rusak atau VPS hilang | Data order hilang | Backup harian; salin backup mingguan ke luar VPS |
