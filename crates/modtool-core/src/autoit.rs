//! AutoIt's own rules for numbers and text files. The expected values in the tests come from the
//! AutoIt interpreter of the original program.

/// `Int(text)`: the whole number at the start of a text, 0 without one.
pub fn autoit_int(text: &str) -> i64 {
    let text = text.trim_start();
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let (radix, digits) = match digits.strip_prefix("0x") {
        Some(hex) => (16, hex),
        None => (10, digits),
    };
    let sign = if negative { -1 } else { 1 };
    digits
        .chars()
        .map_while(|digit| digit.to_digit(radix))
        .fold(0_i64, |value, digit| {
            value
                .saturating_mul(i64::from(radix))
                .saturating_add(sign * i64::from(digit))
        })
}

/// `$GUID >= $G_BASEGUIDLOWEST`. Both are texts, which AutoIt compares letter
/// by letter: "500016" counts as well, not only the numbers of mods.
pub fn reaches_own_guids(guid: &str) -> bool {
    guid.trim() >= "1400000000"
}

/// `Round(value)`: halves go away from zero.
pub fn autoit_round(value: f64) -> i64 {
    value.round() as i64
}

/// A number as text: whole numbers without a point.
pub fn number_text(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 9e15 {
        return format!("{}", value as i64);
    }
    let text = format!("{value}");
    match text.contains(['e', 'E']) {
        true => format!("{value:.6}"),
        false => text,
    }
}

/// [`decode_text`] of a file.
pub fn read_text(path: impl AsRef<std::path::Path>) -> std::io::Result<String> {
    std::fs::read(path).map(|bytes| decode_text(&bytes))
}

/// Text of a file of ModTool: UTF-8, or the old Windows character set (many
/// `xml.List` files have a single "Ä" in it).
pub fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&byte| cp1252_char(byte)).collect(),
    }
}

/// A character of the old Windows character set (1252).
pub fn cp1252_char(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    if (0x80..=0x9F).contains(&byte) {
        HIGH[(byte - 0x80) as usize]
    } else {
        char::from(byte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_guids_are_compared_as_text() {
        assert!(reaches_own_guids("1400000003") && reaches_own_guids("500016"));
        assert!(!reaches_own_guids("1010262") && !reaches_own_guids(""));
    }

    #[test]
    fn int_reads_the_leading_whole_number() {
        for (text, expected) in [
            ("123", 123),
            ("  -45abc", -45),
            ("+7", 7),
            ("\t8", 8),
            ("abc", 0),
            ("", 0),
            ("1.9", 1),
            ("-1.9", -1),
            (".5", 0),
            ("1e3", 1),
            ("0x1F", 31),
            ("0x", 0),
            ("- 5", 0),
            ("--3", 0),
            ("99999999999999999999", i64::MAX),
            ("-99999999999999999999", i64::MIN),
        ] {
            assert_eq!(autoit_int(text), expected, "{text:?}");
        }
    }

    #[test]
    fn round_takes_halves_away_from_zero() {
        for (value, expected) in [
            (0.5, 1),
            (2.5, 3),
            (-0.5, -1),
            (-1.5, -2),
            (1234.4999, 1234),
        ] {
            assert_eq!(autoit_round(value), expected, "{value}");
        }
    }

    #[test]
    fn text_in_the_old_character_set_is_kept() {
        assert_eq!(
            decode_text(b"114330 [\xC4lteste].xml"),
            "114330 [Älteste].xml"
        );
        assert_eq!(decode_text("\u{feff}Älteste".as_bytes()), "Älteste");
    }
}
