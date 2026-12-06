//! Tanggal kirim batch.
//!
//! Disimpan sebagai teks `YYYY-MM-DD` (TRD §5) dan ditampilkan sebagai
//! "Jumat, 12 Des" seperti di desain. Hitungan hari dibuat sendiri (± 20 baris)
//! supaya tidak perlu menambah crate `chrono`/`time` hanya untuk ini (ADR-007).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: u32, // 1..=12
    pub day: u32,   // 1..=31
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];
const WEEKDAYS: [&str; 7] = [
    "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
];

fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(y) => 29,
        2 => 28,
        _ => 0,
    }
}

impl Date {
    /// Parse "2026-12-12". `Option` = bisa ada (`Some`) atau tidak (`None`).
    pub fn parse(s: &str) -> Option<Date> {
        let mut parts = s.trim().splitn(3, '-');
        // `?` pada Option: kalau None, langsung return None.
        let year: i32 = parts.next()?.parse().ok()?;
        let month: u32 = parts.next()?.parse().ok()?;
        let day: u32 = parts.next()?.parse().ok()?;
        if !(2000..=9999).contains(&year) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// Hari dalam minggu, 0 = Senin … 6 = Minggu.
    /// Rumus "days from civil" (Howard Hinnant): hitung jumlah hari sejak
    /// 1970-01-01 (hari Kamis), lalu modulo 7.
    pub fn weekday(&self) -> usize {
        let y = if self.month <= 2 {
            self.year - 1
        } else {
            self.year
        } as i64;
        let m = self.month as i64;
        let d = self.day as i64;
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        // 1970-01-01 = Kamis = indeks 3 (Senin=0).
        (days + 3).rem_euclid(7) as usize
    }

    /// "Jumat, 12 Des"
    pub fn display_long(&self) -> String {
        format!(
            "{}, {} {}",
            WEEKDAYS[self.weekday()],
            self.day,
            MONTHS[(self.month - 1) as usize]
        )
    }
}

/// Helper untuk template: teks dari DB → "Jumat, 12 Des" (atau apa adanya kalau rusak).
pub fn pretty(iso: &str) -> String {
    Date::parse(iso)
        .map(|d| d.display_long())
        .unwrap_or_else(|| iso.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_and_invalid() {
        assert_eq!(
            Date::parse("2026-12-12"),
            Some(Date {
                year: 2026,
                month: 12,
                day: 12
            })
        );
        assert_eq!(Date::parse("2026-02-29"), None); // 2026 bukan kabisat
        assert!(Date::parse("2028-02-29").is_some());
        assert_eq!(Date::parse("2026-13-01"), None);
        assert_eq!(Date::parse("besok"), None);
    }

    #[test]
    fn weekday_known_dates() {
        assert_eq!(pretty("2026-12-12"), "Sabtu, 12 Des");
        assert_eq!(pretty("2026-12-11"), "Jumat, 11 Des");
        assert_eq!(pretty("1970-01-01"), "1970-01-01"); // di luar rentang parse → apa adanya
        assert_eq!(pretty("2000-01-01"), "Sabtu, 1 Jan");
        assert_eq!(pretty("2024-02-29"), "Kamis, 29 Feb");
    }
}
