//! AutoIt's own rules for numbers and text files. The expected values in the tests come from the
//! AutoIt interpreter of the original program.

/// `Int(text)`: the whole number at the start of a text, 0 without one. "0x1F" counts only if
/// nothing else is there; up to eight hex digits are a signed 32-bit number.
pub fn autoit_int(text: &str) -> i64 {
    if let Some(hex) = text.strip_prefix("0x").or(text.strip_prefix("0X")) {
        let bits = u64::from_str_radix(hex, 16).unwrap_or(0);
        return match hex.len() {
            0..=8 => i64::from(bits as u32 as i32),
            _ => bits as i64,
        };
    }
    let text = text.trim_start();
    let (sign, digits) = match text.as_bytes().first() {
        Some(b'-') => (-1, &text[1..]),
        Some(b'+') => (1, &text[1..]),
        _ => (1, text),
    };
    digits
        .chars()
        .map_while(|digit| digit.to_digit(10))
        .fold(0_i64, |value, digit| {
            value
                .saturating_mul(10)
                .saturating_add(sign * i64::from(digit))
        })
}

/// What a number field may write: the number itself ("0,5" as "0.5"), nothing for any other text.
/// The original writes whatever was typed, and the game cannot read it.
pub fn typed_number(text: &str) -> Option<String> {
    let text = text.trim().replace(',', ".");
    let number = text.bytes().any(|byte| byte.is_ascii_digit())
        && (text.bytes()).all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+'))
        && text.parse::<f64>().is_ok();
    number.then_some(text)
}

/// The number at the start of a text: "12.5abc" is 12.5. The original stops at a comma, so "5,5"
/// is 5 there; here it is 5.5.
pub fn autoit_number(text: &str) -> Option<f64> {
    let text = text.replace(',', ".");
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut index = 0usize;
    if matches!(bytes[0], b'+' | b'-') {
        index = 1;
    }
    let mut digits = false;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits = true;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits = true;
        }
    }
    if !digits {
        return None;
    }
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        let mut probe = index + 1;
        if probe < bytes.len() && matches!(bytes[probe], b'+' | b'-') {
            probe += 1;
        }
        let start = probe;
        while probe < bytes.len() && bytes[probe].is_ascii_digit() {
            probe += 1;
        }
        if probe > start {
            index = probe;
        }
    }
    trimmed[..index].parse::<f64>().ok()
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

/// A decimal number as text, like C's `%.15g`: 0.1 + 0.2 is "0.3", 1e15 is "1e+015".
pub fn number_text(value: f64) -> String {
    if !value.is_finite() {
        let name = if value.is_nan() { "#IND" } else { "#INF" };
        let sign = if value > 0.0 { "" } else { "-" };
        return format!("{sign}1.{name}");
    }
    let rounded = format!("{value:.14e}");
    let (digits, exponent) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let short = |text: &str| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text.to_owned(),
    };
    if (-4..15).contains(&exponent) {
        return short(&format!("{value:.*}", (14 - exponent) as usize));
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{}e{sign}{:03}", short(digits), exponent.abs())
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
    fn numbers_end_at_the_first_other_letter() {
        assert_eq!(autoit_number(" 12.5abc"), Some(12.5));
        assert_eq!(autoit_number("-.5"), Some(-0.5));
        assert_eq!(autoit_number("5,5"), Some(5.5));
        assert_eq!(autoit_number(""), None);
        assert_eq!(autoit_number("abc"), None);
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
            ("0X1F", 31),
            ("-0x1F", 0),
            (" 0x1F", 0),
            ("0x1g", 0),
            ("0xFFFFFFFF", -1),
            ("0x1FFFFFFFFF", 137438953471),
            ("0x", 0),
            ("\u{a0}7", 7),
            ("- 5", 0),
            ("--3", 0),
            ("99999999999999999999", i64::MAX),
            ("-99999999999999999999", i64::MIN),
        ] {
            assert_eq!(autoit_int(text), expected, "{text:?}");
        }
    }

    #[test]
    fn numbers_have_fifteen_digits() {
        for (value, expected) in [
            (0.1, "0.1"),
            (0.30000000000000004, "0.3"),
            (1.1, "1.1"),
            (2.675, "2.675"),
            (0.00012345, "0.00012345"),
            (0.000012345, "1.2345e-005"),
            (123456.789, "123456.789"),
            (1234567890123.45, "1234567890123.45"),
            (1e14, "100000000000000"),
            (1e15, "1e+015"),
            (123456789012345678.0, "1.23456789012346e+017"),
            (1e16, "1e+016"),
            (1.5e300, "1.5e+300"),
            (-0.5, "-0.5"),
            (-0.00001, "-1e-005"),
            (0.0001, "0.0001"),
            (0.1234567890123456, "0.123456789012346"),
            (4.35, "4.35"),
            (100000.5, "100000.5"),
            (0.0009765625, "0.0009765625"),
            (1e-10, "1e-010"),
            (12345678901234.5, "12345678901234.5"),
            (999999999999999.9, "1e+015"),
            (9999999999999.995, "9999999999999.99"),
            (0.1 + 0.2, "0.3"),
            (1.0 - 0.9, "0.1"),
            (1.1 * 3.0, "3.3"),
            (100.0 * 1.1, "110"),
            (0.07 * 100.0, "7"),
            (1.0 / 49.0, "0.0204081632653061"),
            (1.0 / 0.015, "66.6666666666667"),
            (4.35 * 100.0, "435"),
            (-0.0, "-0"),
            (5.0 / 3.0 * 3.0, "5"),
            (1.0 / 0.00125, "800"),
            (115.0 / 100.0, "1.15"),
            (f64::INFINITY, "1.#INF"),
        ] {
            assert_eq!(number_text(value), expected, "{value}");
        }
    }

    #[test]
    fn only_numbers_are_written_into_number_fields() {
        for (typed, written) in [
            ("20", Some("20")),
            (" -5 ", Some("-5")),
            ("0,5", Some("0.5")),
            ("", None),
            ("abc", None),
            ("12abc", None),
            ("1.2.3", None),
            ("1e5", None),
            ("inf", None),
        ] {
            assert_eq!(typed_number(typed).as_deref(), written, "{typed:?}");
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
