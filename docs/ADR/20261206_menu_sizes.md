# ADR — Revisi Kelola Menu: opsi ukuran per menu

**Tanggal:** 6 Desember 2026 · **Status:** Menunggu review Ucup · **Referensi:** `docs/stock_revisi.html`, ADR awal (`20261206_initial_feature.md`)

Revisi ini mengubah **model data menu** dan **logika order**. Penomoran melanjutkan ADR awal.

| # | Topik | Jenis | Perlu keputusan? |
|---|---|---|---|
| 013 | Harga pindah dari menu ke opsi ukuran (`product_variants`) | Stack + feature logic | **Ya** (mengubah PRD) |
| 014 | Ukuran yang dihapus tapi sudah dipesan → diarsipkan | Feature logic | Tidak |
| 015 | Order, rekap, dan tagihan dihitung per ukuran | Feature logic | **Ya** |
| 016 | Migrasi `0002` + kolom `products.price` dibiarkan | Stack | Tidak |
| 017 | Sheet "Atur ukuran" dirender di server per menu | Stack / UI | Tidak |

> **Catatan nama file desain.** File-nya bernama `stock_revisi.html`, tapi isinya **opsi ukuran + harga**,
> tanpa jumlah stok. Jadi yang dikerjakan adalah manajemen menu & ukuran. **Belum ada** pencatatan stok
> (sisa botol/bahan per menu). Kalau memang yang dimaksud stok, perlu desain/aturan tambahan:
> stok per ukuran atau per menu, berkurang saat order dibuat atau saat lunas, boleh minus atau tidak.

---

## ADR-013 — Harga pindah dari menu ke opsi ukuran

**Konteks.** PRD (F1 dan asumsi): "Varian dibuat sebagai menu terpisah", misalnya "Milktea" dan
"Milktea Large" sebagai dua menu. Desain revisi menampilkan **satu menu dengan beberapa ukuran**,
masing-masing punya harga ("Reguler · Rp15.000", "Large · Rp20.000").

**Keputusan.**
- Tabel baru `product_variants (id, product_id, name, price, sort_order, archived)`.
- Menu (`products`) sekarang hanya berisi nama, aktif/nonaktif, dan urutan. **Harga ada di ukuran.**
- Setiap menu minimal 1 dan maksimal 10 ukuran. Nama ukuran wajib (≤ 30 huruf), unik per menu
  (huruf besar/kecil dianggap sama), harga ≥ 0. Aturannya ada di `domain/variant.rs` + unit test.
- Menu baru langsung berisi satu baris "Reguler" (sesuai desain).
- Switch aktif/nonaktif tetap per **menu**, bukan per ukuran (desain tidak punya switch per ukuran).
  Kalau satu ukuran sementara tidak dijual, hapus saja dari sheet; riwayat order tetap aman (ADR-014).

**Dampak ke PRD.** Baris "Varian dibuat sebagai menu terpisah" di F1, tabel Data, dan Asumsi jadi
tidak berlaku. **Mohon PRD diperbarui** kalau keputusan ini disetujui.

## ADR-014 — Ukuran yang dihapus tapi sudah dipesan → diarsipkan

**Konteks.** Admin bisa menghapus baris ukuran di sheet. Order lama mungkin memakai ukuran itu.

**Keputusan.** Saat menyimpan sheet:
- ukuran yang belum pernah dipesan → **dihapus**,
- ukuran yang sudah ada di order mana pun → **diarsipkan** (`archived = 1`): hilang dari Kelola Menu dan form
  order baru, tapi tetap tampil dengan harga terkunci di order lama, halaman bayar, dan rekap.
- Order lama yang memuat ukuran arsip tetap bisa diedit (qty-nya bisa diubah), sesuai ADR-010.
- Nama ukuran arsip boleh dipakai lagi untuk ukuran baru (unique index hanya berlaku untuk `archived = 0`).

**Alasan.** Riwayat order dan omzet tidak boleh berubah atau rusak karena menu diubah.

## ADR-015 — Order, rekap, dan tagihan dihitung per ukuran

**Keputusan.**
- `order_items` menyimpan `variant_id` (ukuran yang dipesan) + `unit_price` terkunci. `product_id` tetap
  disimpan.
- Form order: satu stepper per ukuran. Menu dengan satu ukuran tampil ringkas dalam satu baris
  ("Cendol · Reguler · Rp12.000"); menu dengan beberapa ukuran tampil sebagai judul + baris per ukuran.
- Label item di kartu order, halaman bayar, dan rekap: **"Nama menu + ukuran"**, misalnya "Milktea Large ×2",
  "Cendol Reguler ×1".
- **Rekap produksi dipisah per ukuran** ("Milktea Reguler 15", "Milktea Large 8"), karena botol/cup tiap ukuran
  disiapkan terpisah. Total botol = jumlah semua ukuran.
- Harga terkunci saat edit order (ADR-010) sekarang berlaku per ukuran.

**Mohon diputuskan.**
1. Untuk menu dengan satu ukuran, label "Cendol Reguler" mungkin terasa bertele-tele. Alternatifnya, nama
   ukuran disembunyikan kalau menu cuma punya satu ukuran. Konsekuensinya, label order lama bisa berubah
   kalau ukurannya nanti ditambah.
2. Apakah rekap juga perlu subtotal per menu (Milktea total 23 = 15 Reguler + 8 Large)?

## ADR-016 — Migrasi `0002`, dan kolom `products.price` dibiarkan

**Keputusan.**
- Migrasi baru `migrations/0002_product_variants.sql`, tidak mengedit `0001`. sqlx menolak start kalau isi
  migrasi yang sudah pernah jalan berubah, jadi database yang terlanjur dibuat tetap bisa di-upgrade.
- Data lama dikonversi otomatis: setiap menu jadi satu ukuran "Reguler" dengan harga lamanya, dan setiap
  `order_items` lama diisi `variant_id`-nya. Ini sudah dicoba pada database lama hasil smoke test: order lama utuh,
  totalnya sama.
- `order_items.variant_id` di level DB boleh NULL (batasan `ALTER TABLE ADD COLUMN` di SQLite). Aplikasi
  selalu mengisinya.
- Kolom `products.price` **tidak dipakai lagi** tapi tidak dihapus. Menghapus kolom yang punya CHECK di SQLite
  berarti membangun ulang tabel `products`, padahal tabel itu direferensikan FK dari `order_items`. Itu butuh
  migrasi tanpa transaksi dan `PRAGMA foreign_keys=OFF`, dan risikonya tidak sebanding. Kolom itu diisi harga
  ukuran pertama supaya CHECK lama tetap terpenuhi.

**Alternatif.** Karena aplikasi belum pernah di-deploy, `0001` bisa ditulis ulang langsung dengan skema final
(lebih bersih, tanpa kolom sisa), dengan syarat semua database lokal dihapus dulu. **Bilang saja kalau mau versi ini.**

## ADR-017 — Sheet "Atur ukuran" dirender di server per menu

**Konteks.** Desain mengisi satu bottom sheet lewat JavaScript (`openMenuSheet(nama, [ukuran])`).

**Keputusan.** Setiap menu punya `<dialog>` sendiri yang sudah terisi dari server (`partials/menu_sheet.html`),
ditambah satu dialog "Tambah menu". JavaScript hanya membuka/menutup dialog dan menambah/menghapus baris
(`<template>`). Form mengirim field berulang `size_id`, `size_name`, `size_price` berurutan; `size_id` kosong
berarti ukuran baru.

**Alasan.** Tidak perlu endpoint JSON atau merakit HTML di JS (desain asli rawan XSS karena menyusun
`innerHTML` dari nama ukuran). Kalau validasi gagal, server merender ulang halaman dengan sheet itu
**langsung terbuka** (`data-autoopen`), berisi ketikan admin dan pesan error.

**Lain-lain.** `id` ukuran dari form dicek kepemilikannya. `id` milik menu lain diperlakukan sebagai ukuran baru
(ada test-nya). Menukar nama dua ukuran (S↔M) dalam satu simpan juga didukung (ada test-nya).
