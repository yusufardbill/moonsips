//! Opsi ukuran menu (varian): validasi isi sheet "Atur ukuran".
//!
//! Fungsi murni tanpa database, jadi aturannya bisa dites cepat.

use std::collections::HashSet;

use super::money::Rupiah;

/// Satu baris ukuran dari form. `id` = `None` untuk ukuran baru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeInput {
    pub id: Option<i64>,
    pub name: String,
    pub price: Rupiah,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SizeError {
    #[error("Isi minimal satu opsi ukuran.")]
    Empty,
    #[error("Nama ukuran wajib diisi, contoh: Reguler, Large, 250 ml.")]
    MissingName,
    #[error("Nama ukuran maksimal 30 huruf.")]
    NameTooLong,
    #[error("Ukuran \"{0}\" ditulis dua kali.")]
    Duplicate(String),
    #[error("Harga harus angka rupiah 0 atau lebih, contoh 15000.")]
    InvalidPrice,
    #[error("Maksimal 10 opsi ukuran per menu.")]
    TooMany,
}

pub const MAX_SIZES: usize = 10;

/// Baris mentah dari form (teks apa adanya) — dipakai juga untuk menampilkan
/// ulang form kalau validasi gagal.
#[derive(Debug, Clone, Default)]
pub struct RawSize {
    pub id: String,
    pub name: String,
    pub price: String,
}

/// Ubah teks harga ("15.000", "15000") jadi angka. `None` kalau kosong/salah.
fn parse_price(s: &str) -> Option<i64> {
    let digits: String = s
        .chars()
        .filter(|c| !matches!(c, '.' | ' ' | ','))
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i64>().ok().filter(|v| *v >= 0)
}

/// Validasi semua baris:
/// - baris yang nama DAN harganya kosong diabaikan (baris sisa yang tak diisi),
/// - minimal 1, maksimal 10 ukuran,
/// - nama wajib, ≤ 30 huruf, tidak boleh dobel (tidak peka huruf besar/kecil),
/// - harga ≥ 0.
pub fn validate(rows: &[RawSize]) -> Result<Vec<SizeInput>, SizeError> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for r in rows {
        let name = r.name.trim();
        let price = r.price.trim();
        if name.is_empty() && price.is_empty() {
            continue;
        }
        if name.is_empty() {
            return Err(SizeError::MissingName);
        }
        if name.chars().count() > 30 {
            return Err(SizeError::NameTooLong);
        }
        // `insert` mengembalikan false kalau nilai sudah ada di set.
        if !seen.insert(name.to_lowercase()) {
            return Err(SizeError::Duplicate(name.to_string()));
        }
        let price = parse_price(price).ok_or(SizeError::InvalidPrice)?;
        out.push(SizeInput {
            id: r.id.trim().parse().ok(),
            name: name.to_string(),
            price: Rupiah(price),
        });
    }
    if out.is_empty() {
        return Err(SizeError::Empty);
    }
    if out.len() > MAX_SIZES {
        return Err(SizeError::TooMany);
    }
    Ok(out)
}

/// Label item di order/tagihan: "Milktea Large".
pub fn item_label(product: &str, size: &str) -> String {
    format!("{product} {size}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(id: &str, name: &str, price: &str) -> RawSize {
        RawSize {
            id: id.into(),
            name: name.into(),
            price: price.into(),
        }
    }

    #[test]
    fn valid_rows_and_blank_rows_skipped() {
        let out = validate(&[
            raw("3", "Reguler", "15.000"),
            raw("", "", ""),
            raw("", "Large", "20000"),
        ])
        .unwrap();
        assert_eq!(
            out,
            vec![
                SizeInput {
                    id: Some(3),
                    name: "Reguler".into(),
                    price: Rupiah(15_000)
                },
                SizeInput {
                    id: None,
                    name: "Large".into(),
                    price: Rupiah(20_000)
                },
            ]
        );
    }

    #[test]
    fn rejects_bad_rows() {
        assert_eq!(validate(&[]), Err(SizeError::Empty));
        assert_eq!(validate(&[raw("", "", "")]), Err(SizeError::Empty));
        assert_eq!(
            validate(&[raw("", "", "1000")]),
            Err(SizeError::MissingName)
        );
        assert_eq!(
            validate(&[raw("", "Large", "")]),
            Err(SizeError::InvalidPrice)
        );
        assert_eq!(
            validate(&[raw("", "Large", "-5")]),
            Err(SizeError::InvalidPrice)
        );
        assert_eq!(
            validate(&[raw("", "Large", "1"), raw("", "large", "2")]),
            Err(SizeError::Duplicate("large".into()))
        );
        let many: Vec<RawSize> = (0..11).map(|i| raw("", &format!("S{i}"), "1")).collect();
        assert_eq!(validate(&many), Err(SizeError::TooMany));
    }
}
