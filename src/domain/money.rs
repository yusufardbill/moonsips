//! Tipe uang: `Rupiah`.
//!
//! Kenapa newtype? `Rupiah(i64)` dan `i64` biasa beda tipe di mata compiler,
//! jadi kita tidak mungkin tidak sengaja menjumlahkan harga dengan qty.
//! Mirip `type Rupiah int64` di Go, tapi di Rust newtype tidak otomatis
//! bisa dioperasikan dengan i64 — harus eksplisit.

use std::fmt;

/// Nominal rupiah bulat (aturan bisnis #1: tanpa desimal).
///
/// `derive` di bawah membuat compiler menulis kode untuk kita:
/// - `Debug` → bisa di-print dengan `{:?}`
/// - `Clone, Copy` → nilainya disalin (seperti int), bukan dipindah (move)
/// - `PartialEq, Eq, PartialOrd, Ord` → bisa dibandingkan `==`, `<`
/// - `Default` → `Rupiah::default()` = `Rupiah(0)`
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Rupiah(pub i64);

impl Rupiah {
    /// Tambah dua nominal; `None` kalau overflow (bukan angka ngawur).
    pub fn checked_add(self, other: Rupiah) -> Option<Rupiah> {
        self.0.checked_add(other.0).map(Rupiah)
    }

    /// Kali nominal dengan jumlah (qty); `None` kalau overflow.
    pub fn checked_mul(self, qty: i64) -> Option<Rupiah> {
        self.0.checked_mul(qty).map(Rupiah)
    }
}

/// Trait `Display` = cara tipe ini tampil di `format!("{}")` dan di template.
/// Hasilnya "Rp32.000" (pemisah ribuan titik, gaya Indonesia).
impl fmt::Display for Rupiah {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `unsigned_abs` supaya i64::MIN pun aman (tidak panic saat dibalik tanda).
        let digits = self.0.unsigned_abs().to_string();
        let mut out = String::with_capacity(digits.len() + digits.len() / 3);
        for (i, ch) in digits.chars().enumerate() {
            // Sisipkan titik setiap 3 digit dihitung dari kanan.
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push('.');
            }
            out.push(ch);
        }
        let sign = if self.0 < 0 { "-" } else { "" };
        write!(f, "{sign}Rp{out}")
    }
}

// `#[cfg(test)]` = modul ini hanya di-compile saat `cargo test`.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_rupiah() {
        assert_eq!(Rupiah(0).to_string(), "Rp0");
        assert_eq!(Rupiah(500).to_string(), "Rp500");
        assert_eq!(Rupiah(5_000).to_string(), "Rp5.000");
        assert_eq!(Rupiah(32_000).to_string(), "Rp32.000");
        assert_eq!(Rupiah(612_000).to_string(), "Rp612.000");
        assert_eq!(Rupiah(1_250_000).to_string(), "Rp1.250.000");
        assert_eq!(Rupiah(-5_000).to_string(), "-Rp5.000");
    }

    #[test]
    fn checked_ops_detect_overflow() {
        assert_eq!(Rupiah(10).checked_mul(3), Some(Rupiah(30)));
        assert_eq!(Rupiah(i64::MAX).checked_mul(2), None);
        assert_eq!(Rupiah(i64::MAX).checked_add(Rupiah(1)), None);
    }
}
