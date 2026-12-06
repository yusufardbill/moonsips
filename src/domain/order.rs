//! Aturan order: hitung total dan validasi isi order.
//!
//! Semua fungsi di sini murni (tanpa database / HTTP), jadi bisa dites
//! langsung dengan `cargo test` dalam hitungan milidetik.

use super::money::Rupiah;

/// Satu baris item: harga satuan (yang sudah dikunci) × qty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub unit_price: Rupiah,
    pub qty: i64,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum OrderError {
    #[error("Pilih minimal satu menu")]
    NoItems,
    #[error("Jumlah per menu minimal 1")]
    InvalidQty,
    #[error("Ongkir tidak boleh negatif")]
    NegativeShipping,
    #[error("Angka terlalu besar")]
    Overflow,
}

/// Subtotal satu baris = harga × qty. Overflow jadi error, bukan angka salah.
pub fn line_subtotal(line: &Line) -> Result<Rupiah, OrderError> {
    line.unit_price
        .checked_mul(line.qty)
        .ok_or(OrderError::Overflow)
}

/// Aturan bisnis #2: total = Σ(harga × jumlah) + ongkir.
///
/// `&[Line]` = slice, "pinjaman" ke deretan Line (bisa dari Vec atau array).
/// Operator `?` = kalau hasilnya Err, langsung return Err itu dari fungsi ini
/// (pengganti `if err != nil { return err }` di Go).
pub fn total(lines: &[Line], shipping: Rupiah) -> Result<Rupiah, OrderError> {
    let mut sum = Rupiah(0);
    for line in lines {
        sum = sum
            .checked_add(line_subtotal(line)?)
            .ok_or(OrderError::Overflow)?;
    }
    sum.checked_add(shipping).ok_or(OrderError::Overflow)
}

/// Validasi sebelum order disimpan:
/// - minimal satu item (order kosong tidak ada artinya),
/// - aturan #4: qty ≥ 1,
/// - ongkir tidak negatif,
/// - total tidak overflow.
pub fn validate(lines: &[Line], shipping: Rupiah) -> Result<(), OrderError> {
    if lines.is_empty() {
        return Err(OrderError::NoItems);
    }
    if lines.iter().any(|l| l.qty < 1) {
        return Err(OrderError::InvalidQty);
    }
    if shipping.0 < 0 {
        return Err(OrderError::NegativeShipping);
    }
    total(lines, shipping).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(price: i64, qty: i64) -> Line {
        Line {
            unit_price: Rupiah(price),
            qty,
        }
    }

    #[test]
    fn total_matches_design_example() {
        // Contoh di halaman bayar: Milktea ×2 (15rb) + Cendol ×1 (12rb) + ongkir 5rb = 47rb
        let lines = [line(15_000, 2), line(12_000, 1)];
        assert_eq!(total(&lines, Rupiah(5_000)), Ok(Rupiah(47_000)));
    }

    #[test]
    fn total_overflow_is_error() {
        let lines = [line(i64::MAX, 2)];
        assert_eq!(total(&lines, Rupiah(0)), Err(OrderError::Overflow));
        let lines = [line(i64::MAX, 1)];
        assert_eq!(total(&lines, Rupiah(1)), Err(OrderError::Overflow));
    }

    #[test]
    fn validation_rules() {
        assert_eq!(validate(&[], Rupiah(0)), Err(OrderError::NoItems));
        assert_eq!(
            validate(&[line(10_000, 0)], Rupiah(0)),
            Err(OrderError::InvalidQty)
        );
        assert_eq!(
            validate(&[line(10_000, 1)], Rupiah(-1)),
            Err(OrderError::NegativeShipping)
        );
        assert_eq!(validate(&[line(10_000, 1)], Rupiah(0)), Ok(()));
    }
}
