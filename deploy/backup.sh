#!/usr/bin/env bash
# Backup harian SQLite (TRD §9). Pasang di crontab user moonsips:
#   0 2 * * * /opt/moonsips/backup.sh
# `.backup` aman dijalankan saat aplikasi hidup (konsisten walau mode WAL).
set -euo pipefail
DATA=/var/lib/moonsips
DEST="$DATA/backup"
mkdir -p "$DEST"
sqlite3 "$DATA/moonsips.db" ".backup '$DEST/moonsips-$(date +%F).db'"
# Ikutkan gambar QRIS.
tar -czf "$DEST/uploads-$(date +%F).tar.gz" -C "$DATA" uploads 2>/dev/null || true
# Simpan 14 hari terakhir.
find "$DEST" -type f -mtime +14 -delete
