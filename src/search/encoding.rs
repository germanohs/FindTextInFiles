use encoding_rs::{UTF_8, WINDOWS_1252};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Iso8859_1,
    Utf8,
    Ibm850,
}

impl TextEncoding {
    #[cfg(test)]
    pub const ALL: &[Self] = &[Self::Iso8859_1, Self::Utf8, Self::Ibm850];
    /// Nomes exibidos, na mesma ordem de `ALL`.
    pub const NAMES: [&'static str; 3] = ["ISO-8859-1", "UTF-8", "IBM850"];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Iso8859_1 => "ISO-8859-1",
            Self::Utf8 => "UTF-8",
            Self::Ibm850 => "IBM850",
        }
    }

    pub fn parse(name: &str) -> Self {
        let normalized = name.trim();
        if normalized.eq_ignore_ascii_case("UTF-8") || normalized.eq_ignore_ascii_case("UTF8") {
            Self::Utf8
        } else if normalized.eq_ignore_ascii_case("IBM850")
            || normalized.eq_ignore_ascii_case("IBM-850")
            || normalized.eq_ignore_ascii_case("CP850")
            || normalized == "850"
        {
            Self::Ibm850
        } else {
            Self::Iso8859_1
        }
    }

    pub fn decode<'a>(self, bytes: &'a [u8]) -> Cow<'a, str> {
        match self {
            Self::Iso8859_1 => WINDOWS_1252.decode(bytes).0,
            Self::Utf8 => UTF_8.decode(bytes).0,
            Self::Ibm850 => decode_ibm850(bytes),
        }
    }
}

// Tabela oficial Unicode para bytes 0x80..=0xFF da página de código IBM850 (CP850)
const IBM850_HIGH_TABLE: [char; 128] = [
    // 0x80..=0x87
    '\u{00C7}', '\u{00FC}', '\u{00E9}', '\u{00E2}', '\u{00E4}', '\u{00E0}', '\u{00E5}', '\u{00E7}',
    // 0x88..=0x8F
    '\u{00EA}', '\u{00EB}', '\u{00E8}', '\u{00EF}', '\u{00EE}', '\u{00EC}', '\u{00C4}', '\u{00C5}',
    // 0x90..=0x97
    '\u{00C9}', '\u{00E6}', '\u{00C6}', '\u{00F4}', '\u{00F6}', '\u{00F2}', '\u{00FB}', '\u{00F9}',
    // 0x98..=0x9F
    '\u{00FF}', '\u{00D6}', '\u{00DC}', '\u{00F8}', '\u{00A3}', '\u{00D8}', '\u{00D7}', '\u{0192}',
    // 0xA0..=0xA7
    '\u{00E1}', '\u{00ED}', '\u{00F3}', '\u{00FA}', '\u{00F1}', '\u{00D1}', '\u{00AA}', '\u{00BA}',
    // 0xA8..=0xAF
    '\u{00BF}', '\u{00AE}', '\u{00AC}', '\u{00BD}', '\u{00BC}', '\u{00A1}', '\u{00AB}', '\u{00BB}',
    // 0xB0..=0xB7
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{00C1}', '\u{00C2}', '\u{00C0}',
    // 0xB8..=0xBF
    '\u{00A9}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255D}', '\u{00A2}', '\u{00A5}', '\u{2510}',
    // 0xC0..=0xC7
    '\u{2514}', '\u{2534}', '\u{252C}', '\u{251C}', '\u{2500}', '\u{253C}', '\u{00E3}', '\u{00C3}',
    // 0xC8..=0xCF
    '\u{255A}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256C}', '\u{00A4}',
    // 0xD0..=0xD7
    '\u{00F0}', '\u{00D0}', '\u{00CA}', '\u{00CB}', '\u{00C8}', '\u{0131}', '\u{00CD}', '\u{00CE}',
    // 0xD8..=0xDF
    '\u{00CF}', '\u{2518}', '\u{250C}', '\u{2588}', '\u{2584}', '\u{00A6}', '\u{00CC}', '\u{2580}',
    // 0xE0..=0xE7
    '\u{00D3}', '\u{00DF}', '\u{00D4}', '\u{00D2}', '\u{00F5}', '\u{00D5}', '\u{00B5}', '\u{00FE}',
    // 0xE8..=0xEF
    '\u{00DE}', '\u{00DA}', '\u{00DB}', '\u{00D9}', '\u{00FD}', '\u{00DD}', '\u{00AF}', '\u{00B4}',
    // 0xF0..=0xF7
    '\u{00AD}', '\u{00B1}', '\u{2017}', '\u{00BE}', '\u{00B6}', '\u{00A7}', '\u{00F7}', '\u{00B8}',
    // 0xF8..=0xFF
    '\u{00B0}', '\u{00A8}', '\u{00B7}', '\u{00B9}', '\u{00B3}', '\u{00B2}', '\u{25A0}', '\u{00A0}',
];

fn decode_ibm850<'a>(bytes: &'a [u8]) -> Cow<'a, str> {
    if bytes.is_ascii() {
        // SAFETY: `bytes.is_ascii()` garante que todos os bytes estão em 0x00..=0x7F (UTF-8 válido).
        if let Ok(s) = std::str::from_utf8(bytes) {
            return Cow::Borrowed(s);
        }
    }

    let mut out = String::with_capacity(bytes.len() + 8);
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(IBM850_HIGH_TABLE[(b - 0x80) as usize]);
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_all_in_order() {
        let from_all: Vec<&str> = TextEncoding::ALL.iter().map(|e| e.as_str()).collect();
        assert_eq!(from_all, TextEncoding::NAMES);
    }

    #[test]
    fn text_encoding_parse_handles_aliases_and_defaults() {
        assert_eq!(TextEncoding::parse("UTF-8"), TextEncoding::Utf8);
        assert_eq!(TextEncoding::parse("utf8"), TextEncoding::Utf8);
        assert_eq!(TextEncoding::parse("IBM850"), TextEncoding::Ibm850);
        assert_eq!(TextEncoding::parse("ibm-850"), TextEncoding::Ibm850);
        assert_eq!(TextEncoding::parse("CP850"), TextEncoding::Ibm850);
        assert_eq!(TextEncoding::parse("850"), TextEncoding::Ibm850);
        assert_eq!(TextEncoding::parse("ISO-8859-1"), TextEncoding::Iso8859_1);
        assert_eq!(TextEncoding::parse(""), TextEncoding::Iso8859_1);
    }

    #[test]
    fn ibm850_ascii_fast_path_borrows_without_allocation() {
        let ascii = b"SELECT * FROM clientes WHERE id = 1;";
        let decoded = TextEncoding::Ibm850.decode(ascii);
        assert!(matches!(decoded, Cow::Borrowed(_)));
        assert_eq!(decoded, "SELECT * FROM clientes WHERE id = 1;");
    }

    #[test]
    fn ibm850_decodes_portuguese_accents_and_box_drawing() {
        // "Ação", "AÇÃO", "Código", "São Paulo - Nº 10", "É Á Â À Í Ó Ô Ú", e caixa (0xB3='│', 0xC4='─')
        assert_eq!(TextEncoding::Ibm850.decode(b"A\x87\xc6o"), "Ação");
        assert_eq!(TextEncoding::Ibm850.decode(b"A\x80\xc7O"), "AÇÃO");
        assert_eq!(TextEncoding::Ibm850.decode(b"C\xa2digo"), "Código");
        assert_eq!(
            TextEncoding::Ibm850.decode(b"S\xc6o Paulo - N\xa7 10"),
            "São Paulo - Nº 10"
        );
        assert_eq!(
            TextEncoding::Ibm850.decode(b"\x90 \xb5 \xb6 \xb7 \xd6 \xe0 \xe2 \xe9"),
            "É Á Â À Í Ó Ô Ú"
        );
        assert_eq!(TextEncoding::Ibm850.decode(b"\xb3\xc4\xb3"), "│─│");
    }
}
