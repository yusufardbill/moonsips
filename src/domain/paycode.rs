//! Kode acak untuk URL halaman bayar publik (`/bayar/{code}`).
//!
//! 10 karakter alfanumerik (62 kemungkinan per karakter) ≈ 59 bit acak.
//! Cukup untuk tidak bisa ditebak, dan ID order tidak pernah muncul di URL publik.

use rand::Rng;
use rand::distr::Alphanumeric;

pub const LEN: usize = 10;

/// Buat kode baru. `rand::rng()` adalah generator acak kriptografis
/// milik thread ini (di-seed dari OS), setara `crypto/rand` di Go.
pub fn generate() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(LEN)
        .map(char::from) // Alphanumeric menghasilkan byte (u8) → ubah ke char
        .collect()
}

/// Cek bentuk kode sebelum query DB — tolak input aneh lebih awal.
pub fn is_well_formed(code: &str) -> bool {
    code.len() == LEN && code.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_codes_are_well_formed_and_differ() {
        let a = generate();
        let b = generate();
        assert!(is_well_formed(&a));
        assert!(is_well_formed(&b));
        assert_ne!(a, b);
    }

    #[test]
    fn rejects_bad_codes() {
        assert!(!is_well_formed("short"));
        assert!(!is_well_formed("../../etc/"));
        assert!(!is_well_formed("abcdefghi!"));
    }
}
