# ADR — Implementasi awal MoonSips Pre-Order (MVP F1–F7)

**Tanggal:** 6 Desember 2026 · **Status:** Menunggu review Ucup · **Referensi:** PRD, TRD, `docs/design_reference.html`

Dokumen ini mencatat setiap keputusan saat implementasi yang **berbeda dari TRD/desain**, atau
yang **tidak diatur** di sana. Yang tidak disebut di sini berarti mengikuti TRD apa adanya.

Ringkasan cepat:

| # | Topik | Jenis | Perlu keputusan? |
|---|---|---|---|
| 001 | Versi crate & `tower-sessions` 0.15 | Stack | Tidak |
| 002 | Query sqlx dicek saat runtime, bukan compile time | Stack | **Ya** |
| 003 | `PRAGMA foreign_keys` dipindah dari migrasi ke kode | Stack | Tidak |
| 004 | CSS biasa dari token desain, bukan Tailwind CDN | Stack / UI | Tidak |
| 005 | Batch tertutup = read-only; ada tombol "Buka lagi batch" | Feature logic | **Ya** |
| 006 | Nama di halaman bayar: sapaan + nama depan | Feature logic | **Ya** |
| 007 | Hitung hari tanpa crate tanggal | Stack | Tidak |
| 008 | QRIS disimpan di `UPLOAD_DIR`, nama file unik per upload | Stack / ops | Tidak |
| 009 | Cookie `Secure` mengikuti `BASE_URL` | Stack | Tidak |
| 010 | Edit order: harga terkunci tetap, menu baru pakai harga saat ini | Feature logic | **Ya** |
| 011 | Tambahan kecil di luar F1–F7 | Feature | Tidak (bisa dihapus) |
| 012 | Struktur project: `lib.rs`, `web/settings.rs`, `tests/` | Stack | Tidak |

---

## ADR-001 — Versi crate dan `tower-sessions` 0.15

**Konteks.** Toolchain di laptop: Rust 1.85.1 (Homebrew). TRD tidak mengunci versi.

**Keputusan.** Edition 2024 (resolver MSRV-aware). Versi yang terpasang: axum 0.8, sqlx 0.8.6,
askama 0.14, tower-sessions **0.15** + tower-sessions-sqlx-store 0.15, argon2 0.5, rand 0.9,
tower-http 0.6. Ditambah `tower` dan `tower-http` (ServeDir untuk `/static`, TraceLayer untuk log) —
keduanya bagian dari ekosistem axum.

**Alasan.** `tower-sessions-sqlx-store` 0.15 hanya kompatibel dengan `tower-sessions` 0.15
(versi 0.14 + store 0.15 gagal compile karena beda `tower-sessions-core`).
`rand` 0.9 mengganti nama `rand::distributions::Alphanumeric` di TRD menjadi `rand::distr::Alphanumeric` — perilakunya sama.

**Dampak.** Tidak ada perubahan perilaku. Upgrade ke Rust lebih baru nanti cukup `cargo update`.

## ADR-002 — Query sqlx dicek saat runtime (`query_as`), bukan makro `query!`

**Konteks.** TRD §3 menyebut "query dicek saat compile". Makro `sqlx::query!` butuh
`DATABASE_URL` yang hidup saat `cargo build`, atau folder `.sqlx/` hasil `cargo sqlx prepare`
yang harus diperbarui setiap kali query berubah (butuh `sqlx-cli`).

**Keputusan.** Pakai `sqlx::query_as::<_, T>()` + `#[derive(FromRow)]`. Kebenaran query dijaga oleh
integration test di `src/db/orders.rs` (SQLite in-memory + migrasi asli) dan `tests/http.rs`.

**Alasan.** Satu langkah lebih sedikit untuk dipelajari di awal; build di laptop/VPS tidak perlu DB.
Template askama tetap dicek saat compile.

**Alternatif.** Pindah ke `query!` + `cargo sqlx prepare` setelah skema stabil. **Mohon diputuskan**
apakah mau dipindah sekarang atau nanti.

## ADR-003 — `PRAGMA foreign_keys = ON` dipindah ke kode koneksi

**Konteks.** TRD menaruh `PRAGMA foreign_keys = ON;` di `0001_init.sql`.

**Keputusan.** Baris itu dihapus dari migrasi; FK diaktifkan lewat
`SqliteConnectOptions::foreign_keys(true)` di `src/db/mod.rs` (berlaku di setiap koneksi pool).

**Alasan.** PRAGMA ini berlaku per koneksi dan diabaikan di dalam transaksi — sqlx menjalankan migrasi
di dalam transaksi, jadi baris itu tidak berefek. Ditambah index `idx_order_items_order` untuk query per order.

## ADR-004 — CSS biasa dari token desain, bukan Tailwind CDN

**Konteks.** `design_reference.html` memakai `cdn.tailwindcss.com` (compiler Tailwind ~300 KB yang
jalan di browser). TRD §3: "CSS sederhana tanpa build step". PRD: halaman tampil ≤ 1 detik di 4G.

**Keputusan.** Token warna/spasi/radius/tipografi dari konfigurasi Tailwind di desain diterjemahkan
jadi CSS variable dan class kecil di `static/app.css` (~13 KB, ditambah `app.js` ~5 KB). Font tetap Google Fonts
(Cormorant Garamond + Plus Jakarta Sans, `display=swap`, fallback font sistem).

**Detail kecil.** Angka memakai `lining-nums` — Cormorant bawaannya memakai angka gaya lama sehingga
"Rp0" terbaca "Rpo". Di desktop (≥ 1024px) navigasi pindah ke atas dan detail batch jadi 2 kolom,
mengikuti layar "Detail Batch (Desktop)".

## ADR-005 — Batch tertutup bersifat read-only, dan bisa dibuka lagi

**Konteks.** PRD aturan #3: batch tertutup tidak menerima order baru, status bayar tetap bisa diubah.
Tidak diatur: apakah order lama masih boleh **diedit/dihapus**, dan apakah batch bisa **dibuka lagi**.

**Keputusan.**
1. Di batch tertutup, order **tidak bisa diedit dan tidak bisa dihapus** (form tampil read-only).
   Hanya status bayar dan kirim tagihan WA yang tetap jalan.
2. Ditambah route `POST /batches/{id}/reopen` (tombol "Buka lagi batch", dengan konfirmasi).

**Alasan.** Batch biasanya ditutup saat produksi dimulai; kalau order masih bisa berubah, rekap
produksi bisa tidak cocok dengan yang sudah dibuat. Tombol buka lagi menjadi jalan keluar kalau
salah tutup — tanpa harus edit database manual.

**Mohon diputuskan.** Kalau mau batch tertutup tetap bisa edit/hapus order, cukup hapus pemanggilan
`ensure_batch_open` di `db::orders::update` / `delete`.

## ADR-006 — Nama di halaman bayar: sapaan + nama depan

**Konteks.** TRD §8: halaman bayar hanya menampilkan **nama depan**. Desain menampilkan
"Halo **Bu Sari**". Pelanggan biasa dicatat dengan sapaan, jadi "nama depan" murni = "Bu".

**Keputusan.** Fungsi `domain::billing::greeting_name`: kalau kata pertama adalah sapaan umum
(Bu, Pak, Mas, Mbak, Kak, Teh, A, Bang, Om, Tante, …) ikutkan satu kata berikutnya; selain itu
hanya kata pertama. "Bu Sari Wulandari" → "Bu Sari", "Rina Ayu" → "Rina".
Nomor WA tidak pernah tampil di halaman bayar (ada test-nya).

**Mohon diputuskan.** Daftar sapaan bisa ditambah, atau diganti jadi "tampilkan nama apa adanya".

## ADR-007 — Hitung hari tanpa crate tanggal

**Konteks.** Desain menampilkan "Kirim Jumat, 12 Des". Perlu tahu nama hari dari `YYYY-MM-DD`.

**Keputusan.** `src/domain/date.rs` (±30 baris + test) memakai rumus *days from civil*, tanpa
menambah `chrono`/`time`. Input tanggal di form memakai `<input type="date">`.

**Catatan.** Data contoh di desain ("PO Jumat 12 Des") tidak cocok kalender: 12 Des 2026 jatuh di
hari **Sabtu**. Nama batch tetap teks bebas dari admin; hanya label "Kirim …" yang dihitung.

## ADR-008 — QRIS disimpan di `UPLOAD_DIR`, nama file unik per upload

**Konteks.** TRD: simpan sebagai `static/qris.png` (nama tetap).

**Keputusan.**
- Env baru `UPLOAD_DIR` (default `uploads/`, di VPS `/var/lib/moonsips/uploads`), di-serve di `/uploads/*`.
  Env baru `STATIC_DIR` (default `static/`).
- Nama file `qris-<unix-detik>.png|jpg`, disimpan di `settings.qris_path`; file lama dihapus.
- Jenis file dicek dari *magic bytes* (bukan ekstensi/Content-Type); maks 2 MB.

**Alasan.**
- `/opt/moonsips/static` adalah folder kode yang ditimpa saat deploy, dan di systemd dibuat read-only
  (`ProtectSystem=strict`). Data upload lebih aman di folder data yang ikut dibackup.
- Nama tetap membuat HP pembeli bisa menampilkan QRIS lama dari cache setelah admin mengganti gambar.
- JPEG yang disimpan sebagai `.png` (sesuai TRD) akan punya Content-Type yang salah.

## ADR-009 — Cookie `Secure` mengikuti `BASE_URL`

**Konteks.** TRD: cookie `HttpOnly`, `Secure`, `SameSite=Lax`, 30 hari, diperpanjang tiap dipakai.

**Keputusan.** `Secure` aktif hanya kalau `BASE_URL` diawali `https://`. Sisanya sesuai TRD.
Ditambah: ID sesi diganti setelah login berhasil (`cycle_id`, mencegah session fixation), dan argon2
diverifikasi di `spawn_blocking` supaya tidak memblok server.

**Alasan.** Safari tidak menyimpan cookie `Secure` di `http://localhost`, jadi development lokal tidak bisa
login. Di produksi `BASE_URL` selalu https, jadi perilakunya sama dengan TRD (ada test-nya).

## ADR-010 — Edit order: harga terkunci tetap, menu baru pakai harga saat ini

**Konteks.** PRD: harga dikunci saat order dibuat. Tidak diatur: apa yang terjadi saat order **diedit**.

**Keputusan.**
- Menu yang sudah ada di order → tetap `unit_price` lama, walau qty diubah.
- Menu yang baru ditambahkan saat edit → harga menu saat ini.
- Menu yang sudah dinonaktifkan tetap muncul di form edit kalau sudah ada di order itu.
- Order wajib berisi minimal 1 menu (qty 0 = tidak dipesan, tidak disimpan).

**Mohon diputuskan** kalau mau aturan lain (misalnya: edit selalu memakai harga terbaru).

## ADR-011 — Tambahan kecil di luar F1–F7

Ditambahkan karena murah dan langsung terlihat di desain / mitigasi risiko TRD. Semua bisa dihapus.

| Tambahan | Asal | Lokasi |
|---|---|---|
| Saran nama pembeli + nomor WA terisi otomatis (versi ringan **F8**, pakai `<datalist>`) | Layar "Order Baru" di desain | `orders/form.html`, `app.js` |
| Tombol "Salin teks tagihan" di halaman edit order | Mitigasi risiko TRD §10 (wa.me tidak membuka WA) | `orders/form.html` |
| Toast "ditandai lunas" + **Urungkan** | Layar "Detail Batch" di desain | `partials/paid_response.html` |
| Badge "Lunas" bisa diketuk untuk membatalkan (dengan konfirmasi) | Jalan keluar kalau salah tandai setelah toast hilang | `partials/order_card.html` |
| Halaman bayar menampilkan "Lunas, terima kasih" jika sudah dibayar (QRIS disembunyikan) | Mencegah pembeli bayar dua kali | `pay.html` |
| `GET /recap` → rekap batch yang sedang berjalan | Tab "Rekap" di navigasi bawah tidak tahu batch mana | `web/batches.rs` |
| Route `POST /products/{id}/toggle` | Switch aktif/nonaktif di desain (htmx) | `web/products.rs` |
| Header `Cache-Control: no-store`, `Referrer-Policy: no-referrer`, `X-Robots-Tag: noindex` di halaman bayar | Halaman bayar "tidak bisa ditebak" juga berarti tidak bocor lewat cache/Referer/mesin pencari | `web/pay.rs` |
| Graceful shutdown (SIGTERM dari systemd) | Request yang berjalan selesai dulu saat restart | `main.rs` |

Belum dikerjakan (sesuai rilis bertahap PRD): F9 pengingat bayar, F10 ekspor CSV, F11, F12, tombol
Bagikan QRIS (P1).

## ADR-012 — Struktur project

Sesuai TRD §4, dengan tambahan:
- `src/lib.rs` — semua modul ada di library crate supaya `tests/http.rs` bisa memakainya; `main.rs` tipis.
- `src/db/customers.rs` dan `src/web/settings.rs` — TRD menyebut tabel/route-nya tapi tidak filenya.
- `src/domain/date.rs` (ADR-007) dan `src/domain/paycode.rs` (kode bayar, TRD §7).
- `templates/partials/` — potongan HTML yang dipakai halaman penuh dan respons htmx.
- `deploy/` — unit systemd, Caddyfile, contoh env, `backup.sh` (TRD §9).
- Komentar di kode sengaja agak panjang dan berbahasa Indonesia, menjelaskan konsep Rust yang baru
  (ownership, `Result`/`?`, trait, lifetime, async) — sesuai catatan risiko TRD §10 "Setiap code jelaskan fungsinya".
