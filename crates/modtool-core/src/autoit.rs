//! AutoIt's own number rules. The expected values in the tests come from the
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

/// `Round(value)`: halves go away from zero.
pub fn autoit_round(value: f64) -> i64 {
    value.round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
