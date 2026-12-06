# ADR — Deploy lewat Dokploy (menggantikan systemd + Caddy)

**Tanggal:** 6 Desember 2026 · **Status:** Menunggu review Ucup · **Referensi:** TRD §1, §2, §9

| # | Topik | Perlu keputusan? |
|---|---|---|
| 018 | Deploy sebagai container Docker lewat Dokploy, di dalam project `ucups-playground` | Tidak (sudah diminta) |
| 019 | Data di volume Docker `/data` | Tidak |
| 020 | Backup harian | **Ya** |

## ADR-018 — Container Docker lewat Dokploy

**Konteks.** TRD §9: binary di `/opt/moonsips`, dijalankan systemd, di belakang Caddy. VPS-nya ternyata VPS
bersama yang sudah memakai Dokploy, dan aplikasi lain dikelompokkan di project lama `ucups-playground`.

**Keputusan.**
- `Dockerfile` multi-stage: `rust:1.85-slim-bookworm` untuk build, `debian:bookworm-slim` untuk runtime
  (binary + `static/` + `sqlite3` + `curl`). Ukuran image ±124 MB. Jalan sebagai user non-root `moonsips` (uid 10001).
- Dokploy build langsung dari GitHub (`yusufardbill/moonsips`, branch `main`).
- MoonSips jadi **aplikasi baru di dalam project `ucups-playground`**, tanpa mengubah aplikasi lain di sana.
- HTTPS dan domain diurus Traefik bawaan Dokploy. `deploy/Caddyfile` dan `deploy/moonsips.service` tidak dipakai,
  tapi disimpan sebagai cadangan kalau suatu saat pindah ke VPS sendiri.
- Healthcheck memakai `GET /healthz` (sudah ada).
- Env bawaan image: `BIND_ADDR=0.0.0.0:3000` (di dalam container wajib listen ke semua interface; yang terbuka ke
  publik tetap hanya lewat Traefik), `DATABASE_URL=sqlite:///data/moonsips.db`, `UPLOAD_DIR=/data/uploads`,
  `STATIC_DIR=/app/static`. Yang **wajib diisi di Dokploy**: `ADMIN_PASSWORD_HASH` dan `BASE_URL`.

**Catatan isi `ADMIN_PASSWORD_HASH`.** Hash argon2 mengandung `$`. Di panel env Dokploy, isi nilainya **tanpa kutip**.
Kalau hash-nya terpotong, login akan selalu gagal, dan log akan menampilkan "bukan hash argon2 yang valid".

**Deploy ulang** = push ke `main` lalu Deploy di Dokploy (atau aktifkan auto-deploy). Downtime beberapa detik masih
bisa diterima (PRD/TRD).

## ADR-019 — Data di volume Docker `/data`

**Keputusan.** Mount **volume bernama** (Dokploy: *Volume Mount*, bukan *Bind Mount*) ke `/data`. Isinya database
SQLite (+ file WAL) dan `uploads/` (gambar QRIS).

**Alasan.** Tanpa volume, semua order hilang setiap kali redeploy. Volume bernama otomatis mewarisi kepemilikan
folder `/data` dari image (user `moonsips`). Bind mount ke folder host akan dimiliki root, sehingga aplikasi gagal
menulis kecuali permission-nya diatur manual.

**Batasan.** SQLite = satu penulis, jadi aplikasi ini **harus 1 replika**. Jangan di-scale ke lebih dari 1 di Dokploy.
Ini sesuai keputusan TRD (satu admin, satu proses).

## ADR-020 — Backup harian (perlu dipilih)

TRD: cron 02:00 menjalankan `sqlite3 .backup`, simpan 14 hari, dan salin mingguan ke luar VPS. Di Dokploy, opsinya:

1. **Volume Backups bawaan Dokploy** ke S3/R2/Backblaze. Paling rapi dan backup-nya otomatis keluar VPS, tapi butuh
   akun object storage. Perlu dicek di Dokploy-mu apakah fitur ini tersedia untuk volume (fitur backup Dokploy
   awalnya untuk database terkelola).
2. **Scheduled Job Dokploy** di container aplikasi, harian:
   `sqlite3 /data/moonsips.db ".backup /data/backup/moonsips-$(date +%F).db" && find /data/backup -mtime +14 -delete`.
   Gratis, tapi backup-nya masih di VPS yang sama, jadi tetap perlu disalin keluar secara berkala.
3. Gabungan 2 + salin manual mingguan.

**Rekomendasi:** opsi 2 sekarang (bisa langsung jalan), lalu opsi 1 kalau sudah punya bucket object storage.
