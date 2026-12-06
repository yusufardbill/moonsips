//! Pesan tagihan WhatsApp dan link `wa.me`.
//!
//! Aplikasi TIDAK mengirim pesan sendiri. Kita hanya membuat link
//! `https://wa.me/{nomor}?text={pesan}`; saat admin membukanya, WhatsApp
//! terbuka dengan pesan terisi dan admin sendiri yang menekan kirim.

use super::money::Rupiah;

/// Template default (TRD §7). Dipakai kalau admin belum mengubahnya di /settings.
pub const DEFAULT_TEMPLATE: &str = "Halo {nama}, terima kasih sudah order MoonSips ({batch}).\n\
Total: {total}\n\
Rincian dan QRIS: {link}";

/// Data yang dibutuhkan untuk mengisi placeholder.
///
/// `<'a>` adalah lifetime: struct ini hanya *meminjam* string dari luar,
/// jadi compiler memastikan struct tidak hidup lebih lama dari string aslinya.
pub struct BillData<'a> {
    pub name: &'a str,
    pub batch: &'a str,
    pub total: Rupiah,
    pub link: &'a str,
}

/// Ganti `{nama}`, `{total}`, `{link}`, `{batch}` dengan nilai sebenarnya.
/// Sengaja pakai `str::replace` biasa — tidak perlu template engine.
pub fn render_message(template: &str, data: &BillData) -> String {
    template
        .replace("{nama}", data.name)
        .replace("{batch}", data.batch)
        .replace("{total}", &data.total.to_string())
        .replace("{link}", data.link)
}

/// Rangkai link wa.me. `phone` harus sudah dinormalisasi (628xxx).
/// Teks wajib di-URL-encode: spasi → %20, baris baru → %0A, dst.
pub fn wa_link(phone: &str, message: &str) -> String {
    format!(
        "https://wa.me/{phone}?text={}",
        urlencoding::encode(message)
    )
}

/// Link halaman bayar publik, contoh `https://moonsips.example.com/bayar/Ab12Cd34Ef`.
pub fn pay_link(base_url: &str, pay_code: &str) -> String {
    format!("{}/bayar/{pay_code}", base_url.trim_end_matches('/'))
}

/// Nama sapaan untuk halaman bayar publik.
///
/// TRD minta hanya "nama depan" yang tampil (privasi). Tapi pelanggan MoonSips
/// biasa dicatat dengan sapaan, misal "Bu Sari" — kalau diambil kata pertama
/// saja hasilnya "Bu". Jadi: kalau kata pertama adalah sapaan umum, ikutkan
/// satu kata berikutnya. (Lihat ADR-006.)
pub fn greeting_name(full_name: &str) -> String {
    const HONORIFICS: &[&str] = &[
        "bu", "ibu", "pak", "bapak", "mas", "mbak", "mba", "kak", "kakak", "teh", "aa", "a",
        "bang", "abang", "om", "tante", "dek", "cik", "ko", "ci", "uda", "uni",
    ];
    let mut words = full_name.split_whitespace();
    match (words.next(), words.next()) {
        (Some(first), Some(second)) if HONORIFICS.contains(&first.to_lowercase().as_str()) => {
            format!("{first} {second}")
        }
        (Some(first), _) => first.to_string(),
        (None, _) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> BillData<'static> {
        BillData {
            name: "Bu Sari",
            batch: "PO Jumat 12 Des",
            total: Rupiah(47_000),
            link: "https://moonsips.example.com/bayar/Ab12Cd34Ef",
        }
    }

    #[test]
    fn renders_default_template() {
        let msg = render_message(DEFAULT_TEMPLATE, &sample());
        assert_eq!(
            msg,
            "Halo Bu Sari, terima kasih sudah order MoonSips (PO Jumat 12 Des).\n\
             Total: Rp47.000\n\
             Rincian dan QRIS: https://moonsips.example.com/bayar/Ab12Cd34Ef"
        );
    }

    #[test]
    fn placeholders_can_repeat_or_be_missing() {
        let msg = render_message("{nama} {nama}! tanpa total", &sample());
        assert_eq!(msg, "Bu Sari Bu Sari! tanpa total");
    }

    #[test]
    fn wa_link_is_encoded() {
        let link = wa_link("6281234567890", "Halo Bu\nTotal: Rp47.000 & link");
        assert_eq!(
            link,
            "https://wa.me/6281234567890?text=Halo%20Bu%0ATotal%3A%20Rp47.000%20%26%20link"
        );
    }

    #[test]
    fn pay_link_trims_slash() {
        assert_eq!(pay_link("https://x.id/", "abc"), "https://x.id/bayar/abc");
        assert_eq!(pay_link("https://x.id", "abc"), "https://x.id/bayar/abc");
    }

    #[test]
    fn greeting_keeps_honorific() {
        assert_eq!(greeting_name("Bu Sari Wulandari"), "Bu Sari");
        assert_eq!(greeting_name("mas Dika"), "mas Dika");
        assert_eq!(greeting_name("Rina Ayu"), "Rina");
        assert_eq!(greeting_name("Pak"), "Pak");
        assert_eq!(greeting_name("  "), "");
    }
}
