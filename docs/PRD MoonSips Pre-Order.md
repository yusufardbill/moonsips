# PRD MoonSips Pre-Order
 
**Tanggal:** 6 Desember 2026 · **Penulis:** Ucup
 
## Ringkasan
 
MoonSips Pre-Order adalah aplikasi web sederhana yang nyaman dipakai dari HP. Fungsinya mencatat pesanan pre-order MoonSips, menghitung total secara otomatis, dan mengirim tagihan ke pembeli lewat WhatsApp dengan satu ketukan.
 
MoonSips adalah usaha minuman kemasan rumahan (jamu, milk tea, cendol, dan lainnya) yang dikelola satu orang. Sekarang semua pesanan masih dicatat di aplikasi notes, totalnya dihitung manual, dan tagihan diketik ulang satu per satu di WhatsApp.
 
Pengembangan dilakukan bertahap. Cakupan MVP sengaja dibuat kecil supaya bisa langsung dipakai di batch PO berikutnya.
 
## Masalah dan tujuan
 
Tujuan utama: satu batch pre-order bisa direkap dan ditagih tanpa hitung manual dan tanpa mengetik ulang pesan.
 
**Masalah saat ini**
 
- Hitungan manual rawan salah, apalagi kalau pembeli memesan beberapa jenis minuman.
- Mengetik tagihan WhatsApp satu per satu makan waktu, dan isinya bisa tidak seragam.
- Siapa yang belum bayar sulit dilacak karena status pembayaran tidak tercatat.
- Jumlah produksi per menu (berapa botol jamu, berapa cup cendol) harus dijumlahkan sendiri.
- Catatan lama tercecer di notes, jadi omzet per batch tidak terlacak.
 
**Metrik sukses**
 
| Metrik | Kondisi sekarang | Target |
| --- | --- | --- |
| Waktu rekap satu batch PO | perlu diukur | turun minimal setengahnya |
| Salah hitung total | ada, jumlahnya belum diketahui | nol |
| Tagihan yang diketik manual | semua | nol, semuanya lewat tombol kirim |
| Order yang dicatat di notes | semua | nol setelah 2 batch PO |
 
## Pengguna
 
Pengguna utamanya hanya satu orang, yaitu pemilik MoonSips. Pembeli tidak login dan tidak memakai aplikasi secara langsung.
 
| Peran | Siapa | Kebutuhan | Perangkat |
| --- | --- | --- | --- |
| Admin (pemilik) | Pemilik MoonSips | Mencatat order secepat menulis di notes, melihat total, mengirim tagihan, menandai lunas | HP |
| Pembeli | Pelanggan PO | Menerima tagihan WA yang jelas, lalu melihat rincian dan QRIS untuk membayar | HP, WhatsApp |
 
## Alur kerja
 
Order tetap masuk lewat WhatsApp seperti biasa. Yang pindah ke aplikasi adalah pencatatan, perhitungan, penagihan, dan pelacakan pembayaran.
 
```mermaid
flowchart LR
  subgraph Sekarang
    A1[Order masuk lewat WA] --> A2[Tulis di notes] --> A3[Hitung total manual] --> A4[Ketik tagihan satu per satu] --> A5[Ingat siapa belum bayar]
  end
  subgraph Dengan aplikasi
    B1[Order masuk lewat WA] --> B2[Input di aplikasi, total otomatis] --> B3[Tap Kirim tagihan, WA terbuka terisi] --> B4[Tandai Lunas, rekap otomatis]
  end
```
 
Bagi pembeli tidak ada yang berubah, kecuali tagihannya jadi lebih rapi dan seragam.
 
## Fitur dan requirement
 
MVP berisi tujuh fitur P0. Fitur-fitur ini sudah cukup untuk menggantikan notes, hitungan manual, dan tagihan manual dalam satu batch PO.
 
| ID | Fitur | User story | Prioritas |
| --- | --- | --- | --- |
| F1 | Kelola menu | Sebagai admin, saya bisa menambah menu, mengubah harga, dan menonaktifkan menu supaya daftar selalu sesuai dengan yang dijual. Varian (ukuran, level manis) dibuat sebagai menu terpisah. | P0 |
| F2 | Batch PO | Sebagai admin, saya bisa membuka batch PO (nama, tanggal kirim) dan menutupnya, supaya order tiap periode terpisah. | P0 |
| F3 | Input order cepat | Sebagai admin, saya bisa mencatat nama pembeli, nomor WA, jumlah per menu, dan ongkir (diisi manual) dalam satu layar, kurang dari 30 detik per order. | P0 |
| F4 | Total otomatis | Sebagai admin, saya langsung melihat subtotal per item, ongkir, dan total per pembeli tanpa menghitung. | P0 |
| F5 | Kirim tagihan WA | Sebagai admin, saya cukup menekan satu tombol, lalu WhatsApp terbuka dengan pesan tagihan yang sudah terisi untuk pembeli itu. | P0 |
| F6 | Status bayar | Sebagai admin, saya bisa menandai order Belum bayar atau Lunas, dan memfilter yang belum bayar. | P0 |
| F7 | Rekap batch | Sebagai admin, saya bisa melihat jumlah per menu yang harus diproduksi dan total omzet batch. | P0 |
| F8 | Pelanggan tersimpan | Sebagai admin, saya cukup mengetik beberapa huruf nama, lalu nomor WA terisi sendiri. | P1 |
| F9 | Pengingat bayar | Sebagai admin, saya bisa mengirim pesan pengingat ke semua yang belum bayar, satu per satu, dengan template yang berbeda dari tagihan. | P1 |
| F10 | Ekspor rekap | Sebagai admin, saya bisa mengunduh rekap batch sebagai CSV. | P1 |
| F11 | Status kirim | Sebagai admin, saya bisa menandai order sudah diantar atau sudah diambil. | P2 |
| F12 | Riwayat omzet | Sebagai admin, saya bisa melihat omzet per batch dari waktu ke waktu. | P2 |
 
**Detail F5: kirim tagihan WA**
 
- Admin menekan tombol Kirim tagihan, lalu WhatsApp terbuka ke chat pembeli dengan pesan yang sudah terisi.
- Nomor WA boleh ditulis dengan format 08xx atau +62xx. Keduanya dikenali sebagai nomor yang sama.
- Template pesan bisa diubah admin. Isi default-nya: sapaan, total tagihan, dan link ke halaman bayar yang memuat rincian order serta QRIS statis.
- Pesan tetap dikirim oleh admin sendiri. Aplikasi tidak pernah mengirim pesan secara otomatis.
 
**QRIS di tagihan.** Pesan WhatsApp dari tombol Kirim tagihan hanya bisa berisi teks, jadi QRIS ditampilkan lewat halaman bayar:
 
- **P0:** setiap order punya halaman bayar sendiri yang bisa dibuka pembeli tanpa login. Halaman ini berisi rincian order, total, dan gambar QRIS yang bisa disimpan atau di-screenshot.
- **P1:** tombol Bagikan QRIS untuk mengirim gambar QRIS lewat menu berbagi di HP admin.
 
## Data dan aturan bisnis
 
Aplikasi mencatat empat hal: menu, batch PO, pembeli, dan order. Harga di order dikunci saat order dibuat, jadi kalau harga menu berubah, order lama tidak ikut berubah.
 
| Data | Yang dicatat | Catatan |
| --- | --- | --- |
| Menu | Nama, harga, aktif atau tidak | Varian dibuat sebagai menu terpisah; menu nonaktif tidak muncul saat input order |
| Batch PO | Nama, tanggal kirim, buka atau tutup | Contoh: "PO Jumat 12 Des" |
| Pembeli | Nama, nomor WA | Dipakai ulang di batch berikutnya (F8) |
| Order | Pembeli, batch, menu dan jumlah, ongkir, status bayar, catatan | Satu pembeli satu order per batch |
 
**Aturan bisnis**
 
1. Semua nominal dalam rupiah bulat, tanpa desimal.
2. Total order = jumlah (harga × jumlah) semua menu + ongkir.
3. Batch yang sudah ditutup tidak menerima order baru, tapi status bayarnya masih bisa diubah.
4. Jumlah per menu minimal 1.
5. Order hanya bisa dihapus selama statusnya belum Lunas.
 
## Kebutuhan non-fungsional
 
Aplikasi harus terasa secepat dan semudah menulis di notes, dari HP.
 
| Aspek | Kebutuhan |
| --- | --- |
| Tampilan | Nyaman di layar HP kecil, tombol besar, berbahasa Indonesia |
| Kecepatan | Setiap halaman tampil dalam 1 detik di koneksi 4G |
| Akses | Hanya pemilik yang bisa masuk; login bertahan sekitar 30 hari |
| Halaman bayar | Bisa dibuka pembeli tanpa login, tapi tidak bisa ditebak dan tidak bisa dipakai untuk melihat order lain |
| Keamanan data | Data order tidak boleh hilang; ada cadangan harian |
| Biaya | Tanpa biaya langganan bulanan tambahan |
 
## Cakupan dan rilis
 
**Di luar cakupan MVP**
 
- Pembeli memesan sendiri lewat link (katalog publik)
- Pembayaran online atau verifikasi transfer otomatis
- Pengiriman WhatsApp otomatis lewat API
- Stok bahan baku, HPP, laporan laba, serta diskon dan promo
- Multi-admin atau multi-toko
 
**Rilis bertahap**
 
| Tahap | Isi | Kapan dipakai |
| --- | --- | --- |
| 1. MVP | F1 sampai F7 | Satu batch PO percobaan |
| 2. Penyempurnaan | F8 sampai F10, berdasarkan masukan setelah 2 batch | Setiap batch |
| 3. Nanti | F11, F12, dan item di luar cakupan kalau memang dibutuhkan | Setiap batch |
 
**Asumsi**
 
- Pre-order berjalan per batch dengan tanggal kirim tertentu, sekitar seminggu sekali.
- Pembayaran lewat transfer atau QRIS, dan pembeli mengonfirmasi lewat WhatsApp.
- Varian seperti ukuran atau level manis dicatat sebagai menu terpisah dengan harga masing-masing.
 
## Keputusan pemilik
 
| Topik | Keputusan |
| --- | --- |
| Menu dan varian | Varian ada, tapi tidak diurus khusus. Nama menu dan harga dikonfigurasi dulu sebelum input pesanan. |
| Format catatan sekarang | Sederhana: nama pembeli, lalu baris `- Milktea 2`, `- Cendol 1` |
| Ongkir | Ada, diisi manual per order |
| Isi tagihan WA | Total pembayaran dan link ke halaman detail yang memuat QRIS statis |
| Frekuensi batch | Paling sering seminggu sekali; sistem menampilkan total penghasilan per batch |
| Diskon | Belum ada; fokus ke pencatatan |
 