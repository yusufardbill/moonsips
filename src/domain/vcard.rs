//! Baca file kontak `.vcf` (vCard 2.1 / 3.0 / 4.0) — ADR-023.
//!
//! Safari iOS tidak punya Contact Picker API, jadi admin mengekspor kontak dari
//! HP (Kontak → Bagikan Kontak, atau ekspor daftar) lalu mengunggah file `.vcf`.
//! Modul ini hanya mengambil yang dibutuhkan: **nama** dan **satu nomor WA**.
//!
//! Yang ditangani: baris terlipat (RFC 6350 §3.2), soft line break
//! quoted-printable (vCard 2.1 dari Android), escape `\,` `\;` `\n`,
//! prefix grup (`item1.TEL`), dan nilai URI `tel:+62…` (vCard 4.0).

use super::phone;

/// Satu kontak yang siap diimpor: nama + nomor `62…` yang sudah dinormalisasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    pub name: String,
    pub phone: String,
}

/// Hasil membaca satu file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub contacts: Vec<Contact>,
    /// Kartu yang dilewati: tanpa nama, atau tanpa nomor yang valid.
    pub skipped: usize,
}

/// Panjang nama maksimal, sama dengan `maxlength` input nama di form order.
pub const MAX_NAME_CHARS: usize = 80;

/// Baca isi file `.vcf`. Nomor yang sama muncul dua kali di file → yang
/// pertama dipakai, sisanya dihitung `skipped`.
pub fn parse(text: &str) -> Parsed {
    let mut out = Parsed::default();
    let mut seen = std::collections::HashSet::new();
    let mut card: Option<Card> = None;

    for line in logical_lines(text) {
        let Some((name, params, value)) = split_property(&line) else {
            continue;
        };
        match name.as_str() {
            "BEGIN" if value.eq_ignore_ascii_case("VCARD") => card = Some(Card::default()),
            "END" if value.eq_ignore_ascii_case("VCARD") => {
                if let Some(c) = card.take() {
                    match c.finish() {
                        Some(contact) if seen.insert(contact.phone.clone()) => {
                            out.contacts.push(contact)
                        }
                        _ => out.skipped += 1,
                    }
                }
            }
            _ => {
                if let Some(c) = card.as_mut() {
                    c.add(&name, &params, &value);
                }
            }
        }
    }
    out
}

#[derive(Default)]
struct Card {
    full_name: Option<String>,
    structured_name: Option<String>,
    org: Option<String>,
    /// (nilai mentah, apakah bertipe CELL)
    tels: Vec<(String, bool)>,
}

impl Card {
    fn add(&mut self, name: &str, params: &[String], value: &str) {
        let qp = params.iter().any(|p| {
            p.eq_ignore_ascii_case("ENCODING=QUOTED-PRINTABLE")
                || p.eq_ignore_ascii_case("QUOTED-PRINTABLE")
        });
        let decoded = if qp {
            decode_qp(value)
        } else {
            value.to_string()
        };

        match name {
            "FN" => self.full_name = Some(unescape(&decoded)),
            "N" => {
                // N:Family;Given;Additional;Prefix;Suffix
                let parts: Vec<String> = split_unescaped(&decoded, ';')
                    .iter()
                    .map(|s| unescape(s))
                    .collect();
                let get = |i: usize| parts.get(i).map(|s| s.trim()).unwrap_or("");
                let joined = [get(3), get(1), get(2), get(0), get(4)]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" ");
                self.structured_name = Some(joined);
            }
            "ORG" => {
                let first = split_unescaped(&decoded, ';')
                    .into_iter()
                    .next()
                    .unwrap_or_default();
                self.org = Some(unescape(&first));
            }
            "TEL" => {
                let cell = params.iter().any(|p| {
                    let p = p.to_ascii_uppercase();
                    // "TYPE=CELL", "TYPE=cell,voice", "TYPE=\"cell\"", atau 2.1: "CELL"
                    p.trim_start_matches("TYPE=")
                        .trim_matches('"')
                        .split(',')
                        .any(|t| t == "CELL")
                });
                let raw = decoded.trim();
                let raw = raw
                    .strip_prefix("tel:")
                    .or_else(|| raw.strip_prefix("TEL:"))
                    .unwrap_or(raw);
                self.tels.push((raw.to_string(), cell));
            }
            _ => {}
        }
    }

    fn finish(self) -> Option<Contact> {
        let name = [self.full_name, self.structured_name, self.org]
            .into_iter()
            .flatten()
            .map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "))
            .find(|n| !n.is_empty())?;
        let name: String = name.chars().take(MAX_NAME_CHARS).collect();

        let phone = pick_phone(&self.tels)?;
        Some(Contact { name, phone })
    }
}

/// Satu kontak bisa punya beberapa nomor. Urutan prioritas: nomor HP
/// Indonesia (`628…`) bertipe CELL → nomor HP `628…` lain → nomor valid pertama.
/// Sama semangatnya dengan `pickPhone` di `app.js` (ADR-022).
fn pick_phone(tels: &[(String, bool)]) -> Option<String> {
    let valid: Vec<(String, bool)> = tels
        .iter()
        .filter_map(|(raw, cell)| phone::normalize(raw).ok().map(|p| (p, *cell)))
        .collect();
    let mobile = |p: &String| p.starts_with("628");
    valid
        .iter()
        .find(|(p, cell)| *cell && mobile(p))
        .or_else(|| valid.iter().find(|(p, _)| mobile(p)))
        .or_else(|| valid.first())
        .map(|(p, _)| p.clone())
}

/// Gabungkan baris fisik jadi baris logis.
/// - Baris yang diawali spasi/tab adalah lanjutan baris sebelumnya (folding).
/// - Baris quoted-printable yang diakhiri `=` berlanjut ke baris berikutnya.
fn logical_lines(text: &str) -> Vec<String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines: Vec<String> = Vec::new();
    let mut qp_continues = false;

    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if qp_continues {
            if let Some(last) = lines.last_mut() {
                last.pop(); // buang '=' soft break
                last.push_str(raw.trim_start());
            }
        } else if (raw.starts_with(' ') || raw.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&raw[1..]);
        } else {
            lines.push(raw.to_string());
        }
        let last = lines.last().map(String::as_str).unwrap_or("");
        qp_continues = last.ends_with('=') && is_qp_line(last);
    }
    lines
}

fn is_qp_line(line: &str) -> bool {
    match line.split_once(':') {
        Some((head, _)) => head.to_ascii_uppercase().contains("QUOTED-PRINTABLE"),
        None => false,
    }
}

/// `item1.TEL;TYPE=CELL:+62 812` → ("TEL", ["TYPE=CELL"], "+62 812").
/// Nama properti dijadikan huruf besar, grup dibuang.
fn split_property(line: &str) -> Option<(String, Vec<String>, String)> {
    // Cari ':' pertama di luar tanda kutip (nilai parameter boleh dikutip).
    let mut in_quote = false;
    let colon = line.char_indices().find_map(|(i, c)| match c {
        '"' => {
            in_quote = !in_quote;
            None
        }
        ':' if !in_quote => Some(i),
        _ => None,
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.trim();
    let name = name.rsplit('.').next().unwrap_or(name).to_ascii_uppercase();
    let params = parts.map(|p| p.trim().to_string()).collect();
    Some((name, params, value.to_string()))
}

/// Pisah di `sep` yang tidak didahului backslash.
fn split_unescaped(s: &str, sep: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.last_mut().unwrap().push(c);
            if let Some(n) = chars.next() {
                out.last_mut().unwrap().push(n);
            }
        } else if c == sep {
            out.push(String::new());
        } else {
            out.last_mut().unwrap().push(c);
        }
    }
    out
}

/// `\,` → `,`, `\;` → `;`, `\n` → spasi (nama satu baris), `\\` → `\`.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push(' '),
                Some(n) => out.push(n),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Decode quoted-printable (`=E2=98=95` → byte), lalu baca sebagai UTF-8.
fn decode_qp(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(b) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str, phone: &str) -> Contact {
        Contact {
            name: name.into(),
            phone: phone.into(),
        }
    }

    #[test]
    fn ios_export_v3() {
        // Bentuk ekspor dari app Kontak iPhone.
        let vcf = "BEGIN:VCARD\r\nVERSION:3.0\r\nPRODID:-//Apple Inc.//iPhone OS 18.0//EN\r\n\
N:Putri;Ayu;;;\r\nFN:Ayu Putri\r\n\
item1.TEL;type=pref:+62 21 555 1234\r\n\
TEL;type=CELL;type=VOICE:+62 812-3456-7890\r\nEND:VCARD\r\n\
BEGIN:VCARD\r\nVERSION:3.0\r\nN:;Budi;;;\r\nFN:Budi\r\nTEL;type=HOME:0813 1111 2222\r\nEND:VCARD\r\n";
        let p = parse(vcf);
        assert_eq!(
            p.contacts,
            vec![c("Ayu Putri", "6281234567890"), c("Budi", "6281311112222")]
        );
        assert_eq!(p.skipped, 0);
    }

    #[test]
    fn android_v21_quoted_printable() {
        let vcf = "BEGIN:VCARD\nVERSION:2.1\n\
N;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:;=E2=98=95 Kopi=20=\nSusu;;;\n\
FN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:=E2=98=95 Kopi=20=\nSusu\n\
TEL;CELL:081234567890\nEND:VCARD\n";
        let p = parse(vcf);
        assert_eq!(p.contacts, vec![c("☕ Kopi Susu", "6281234567890")]);
    }

    #[test]
    fn folded_lines_escapes_and_v4_uri() {
        let vcf = "BEGIN:VCARD\nVERSION:4.0\nFN:Toko Bulan\\, Cab\n ang Dua\n\
TEL;VALUE=uri;TYPE=\"cell,voice\":tel:+62-857-1234-5678\nEND:VCARD\n";
        assert_eq!(
            parse(vcf).contacts,
            vec![c("Toko Bulan, Cabang Dua", "6285712345678")]
        );
    }

    #[test]
    fn name_falls_back_to_n_then_org() {
        let vcf = "BEGIN:VCARD\nN:Santoso;Rina;;Bu;\nTEL:081200001111\nEND:VCARD\n\
BEGIN:VCARD\nORG:Kafe Senja;Dapur\nTEL:081200002222\nEND:VCARD\n";
        assert_eq!(
            parse(vcf).contacts,
            vec![
                c("Bu Rina Santoso", "6281200001111"),
                c("Kafe Senja", "6281200002222")
            ]
        );
    }

    #[test]
    fn skips_without_name_or_valid_phone_and_duplicates() {
        let vcf = "BEGIN:VCARD\nFN:Tanpa Nomor\nEND:VCARD\n\
BEGIN:VCARD\nFN:Nomor Pendek\nTEL:12345\nEND:VCARD\n\
BEGIN:VCARD\nTEL:081234567890\nEND:VCARD\n\
BEGIN:VCARD\nFN:Ayu\nTEL:081234567890\nEND:VCARD\n\
BEGIN:VCARD\nFN:Ayu (kantor)\nTEL:+6281234567890\nEND:VCARD\n";
        let p = parse(vcf);
        assert_eq!(p.contacts, vec![c("Ayu", "6281234567890")]);
        assert_eq!(p.skipped, 4);
    }

    #[test]
    fn long_name_is_truncated_and_bom_ignored() {
        let long = "A".repeat(100);
        let vcf = format!("\u{feff}BEGIN:VCARD\nFN:{long}\nTEL:081234567890\nEND:VCARD\n");
        assert_eq!(parse(&vcf).contacts[0].name.chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn not_a_vcard() {
        assert_eq!(parse("halo\nini bukan vcf"), Parsed::default());
    }
}
