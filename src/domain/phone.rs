//! Normalisasi nomor WhatsApp.
//!
//! Admin boleh mengetik `0812-3456-7890`, `+62 812 3456 7890`, atau `812...`.
//! Semua diubah ke satu bentuk `628xxx` supaya:
//! 1. pembeli yang sama dikenali sebagai satu orang (kolom `customers.phone` UNIQUE),
//! 2. bisa langsung dipakai di link `https://wa.me/628xxx`.

/// Error domain dibuat dengan `thiserror`: cukup tulis pesan di `#[error]`,
/// trait `std::error::Error` + `Display` dibuatkan otomatis.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PhoneError {
    #[error("Nomor WhatsApp harus 10–15 digit, contoh 0812xxxx")]
    Invalid,
}

/// Ubah input bebas jadi nomor `62xxxxxxxxxx`.
///
/// Aturan (TRD §7): buang non-digit → `0…` jadi `62…` → `62…` dibiarkan →
/// `8…` diberi `62` di depan → hasil wajib 10–15 digit.
///
/// `&str` = "pinjam" string tanpa menyalin (borrow). Hasilnya `String` baru
/// yang dimiliki pemanggil. `Result<T, E>` = Rust tidak punya exception;
/// error adalah nilai biasa yang wajib ditangani (mirip `(T, error)` di Go).
pub fn normalize(input: &str) -> Result<String, PhoneError> {
    // Iterator: ambil karakter yang digit saja, kumpulkan jadi String.
    let digits: String = input.chars().filter(|c| c.is_ascii_digit()).collect();

    let normalized = if let Some(rest) = digits.strip_prefix('0') {
        format!("62{rest}")
    } else if digits.starts_with("62") {
        digits
    } else if digits.starts_with('8') {
        format!("62{digits}")
    } else {
        return Err(PhoneError::Invalid);
    };

    if (10..=15).contains(&normalized.len()) {
        Ok(normalized)
    } else {
        Err(PhoneError::Invalid)
    }
}

/// Kebalikan untuk tampilan form: `6281234` → `081234` (lebih familiar buat admin).
pub fn display_local(normalized: &str) -> String {
    match normalized.strip_prefix("62") {
        Some(rest) => format!("0{rest}"),
        None => normalized.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tabel dari TRD §7 — dites persis.
    #[test]
    fn trd_table() {
        assert_eq!(normalize("0812-3456-7890").unwrap(), "6281234567890");
        assert_eq!(normalize("+62 812 3456 7890").unwrap(), "6281234567890");
        assert_eq!(normalize("812345678").unwrap(), "62812345678");
        assert_eq!(normalize("12345"), Err(PhoneError::Invalid));
    }

    #[test]
    fn edge_cases() {
        assert_eq!(normalize(""), Err(PhoneError::Invalid));
        assert_eq!(normalize("0812"), Err(PhoneError::Invalid)); // terlalu pendek
        assert_eq!(normalize("0812345678901234567"), Err(PhoneError::Invalid)); // terlalu panjang
        assert_eq!(normalize("6281234567890").unwrap(), "6281234567890");
    }

    #[test]
    fn local_display() {
        assert_eq!(display_local("6281234567890"), "081234567890");
    }
}
