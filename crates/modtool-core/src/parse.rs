//! Small text-to-number parsers shared by the format and feature crates.

/// Decimal digits only, fitting in `u32`.
pub fn parse_decimal_u32(raw: &str) -> Option<u32> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u32>().ok()
}

/// One ASCII hex digit as its nibble value.
pub fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decimal_and_hex_digits() {
        assert_eq!(parse_decimal_u32("1400000000"), Some(1_400_000_000));
        assert_eq!(parse_decimal_u32("12a"), None);
        assert_eq!(parse_decimal_u32(""), None);
        assert_eq!(hex_nibble(b'f'), Some(15));
        assert_eq!(hex_nibble(b'G'), None);
    }
}
