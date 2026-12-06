# MoonSips Pre-Order

Aplikasi web (dipakai dari HP) untuk mencatat pre-order MoonSips, menghitung total otomatis,
dan mengirim tagihan lewat WhatsApp dengan satu ketukan.

- Kebutuhan produk: [`docs/PRD MoonSips Pre-Order.md`](docs/PRD%20MoonSips%20Pre-Order.md)
- Rancangan teknis: [`docs/TRD.md`](docs/TRD.md)
- Keputusan yang berbeda dari TRD/desain: [`docs/ADR/20261206_initial_feature.md`](docs/ADR/20261206_initial_feature.md), revisi menu & ukuran: [`docs/ADR/20261206_menu_sizes.md`](docs/ADR/20261206_menu_sizes.md), deploy Dokploy: [`docs/ADR/20261206_deploy_dokploy.md`](docs/ADR/20261206_deploy_dokploy.md), PWA: [`docs/ADR/20261206_pwa.md`](docs/ADR/20261206_pwa.md)

## Stack

Rust 1.85+ · axum 0.8 · sqlx 0.8 (SQLite, WAL) · askama 0.14 · tower-sessions · argon2 · htmx 2 · CSS biasa (tanpa build step).

## Menjalankan di laptop

```bash
# 1. Buat hash password admin (password minimal 8 karakter)
cargo run -- hash-password

# 2. Siapkan env
cp .env.example .env        # lalu tempel hash ke ADMIN_PASSWORD_HASH (pakai kutip tunggal)
set -a; source .env; set +a

# 3. Jalankan (migrasi database otomatis saat start)
cargo run
# buka http://localhost:3000
```

Alur pertama kali: **Menu** → tambah menu → **Order** → buka batch → **Order baru** →
ikon WhatsApp untuk kirim tagihan → ketuk "Belum bayar" untuk tandai lunas.
Gambar QRIS diupload di **Atur**.

## Cek sebelum deploy

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Struktur

```
src/
├── main.rs        # config → pool + migrasi → server; subcommand hash-password
├── lib.rs
├── config.rs      # env vars → Config
├── domain/        # logika murni + unit test (money, phone, order, billing, date, paycode, variant)
├── db/            # query SQLite + integration test (orders.rs)
└── web/           # router, auth, handler per halaman, AppError
templates/         # askama (di-compile ke binary)
static/            # htmx.min.js, app.css, app.js
migrations/        # dijalankan otomatis oleh sqlx
tests/http.rs      # test HTTP lewat tower::ServiceExt::oneshot
deploy/            # systemd, Caddy, contoh env, skrip backup
```

## Deploy (Dokploy)

Aplikasi di-deploy sebagai container dari `Dockerfile` lewat Dokploy (lihat ADR-018–020):

- Sumber: GitHub `yusufardbill/moonsips`, branch `main`, build type **Dockerfile**, port container **3000**.
- **Volume Mount** (bukan bind) ke `/data`. Wajib, karena database dan QRIS disimpan di sana.
- Env wajib: `ADMIN_PASSWORD_HASH` (tanpa kutip), `BASE_URL=https://domain-kamu`.
- Domain + HTTPS lewat Traefik Dokploy. Jalankan **1 replika saja** (SQLite).

Tes image di laptop:

```bash
docker build -t moonsips .
docker run --rm -p 3000:3000 -v moonsips-data:/data \
  -e ADMIN_PASSWORD_HASH='...' -e BASE_URL=http://localhost:3000 moonsips
```

## Deploy manual ke VPS tanpa Dokploy (cadangan)


```bash
cargo build --release
# di VPS (sekali):
sudo useradd --system --home /var/lib/moonsips moonsips
sudo mkdir -p /opt/moonsips /var/lib/moonsips && sudo chown moonsips: /var/lib/moonsips
# setiap update:
scp target/release/moonsips deploy/backup.sh vps:/opt/moonsips/
scp -r static vps:/opt/moonsips/
# sekali: deploy/moonsips.service → /etc/systemd/system/, deploy/moonsips.env.example → /etc/moonsips.env
sudo systemctl daemon-reload && sudo systemctl enable --now moonsips
sudo systemctl restart moonsips   # setelah update
```

Caddy: lihat `deploy/Caddyfile`. Backup: `crontab -u moonsips -e` → `0 2 * * * /opt/moonsips/backup.sh`.
Salin folder `backup/` ke luar VPS secara berkala (mingguan).
