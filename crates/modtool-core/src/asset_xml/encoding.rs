//! Input decoding: BOM / UTF-16 sniffing, declared and forced encodings, and
//! the Windows-1252 codec used for legacy Anno files.

use super::config::{
    Diagnostic, DiagnosticKind, Encoding, EncodingPolicy, ParseMode, ParseOptions,
};
use super::error::XmlError;

pub(super) fn decode_source(
    bytes: &[u8],
    options: &ParseOptions,
) -> Result<(String, Encoding, Vec<Diagnostic>), XmlError> {
    if bytes.len() > u32::MAX as usize {
        return Err(XmlError::LimitExceeded {
            what: "input size",
            limit: u32::MAX as usize,
            offset: 0,
        });
    }
    let strict = options.mode == ParseMode::Strict;
    let mut diagnostics = Vec::new();
    let (encoding, text) = match options.encoding {
        EncodingPolicy::Auto => decode_auto(bytes, strict, &mut diagnostics)?,
        EncodingPolicy::Force(encoding) => (
            encoding,
            decode_forced(bytes, encoding, strict, &mut diagnostics)?,
        ),
    };
    if text.len() > u32::MAX as usize {
        return Err(XmlError::LimitExceeded {
            what: "decoded input size",
            limit: u32::MAX as usize,
            offset: 0,
        });
    }
    Ok((text, encoding, diagnostics))
}

fn decode_auto(
    bytes: &[u8],
    strict: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(Encoding, String), XmlError> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return match std::str::from_utf8(&bytes[3..]) {
            Ok(text) => Ok((Encoding::Utf8 { bom: true }, text.to_owned())),
            Err(error) if strict => Err(XmlError::Encoding(format!(
                "input starts with a UTF-8 BOM but is not valid UTF-8 (byte {}): {error}",
                3 + error.valid_up_to()
            ))),
            Err(_) => {
                diagnostics.push(Diagnostic::new(
                    DiagnosticKind::EncodingFallback,
                    0,
                    "input starts with a UTF-8 BOM but is not valid UTF-8; decoded as Windows-1252",
                ));
                // Decode the complete stream so the BOM bytes round-trip.
                Ok((Encoding::Windows1252, decode_cp1252(bytes)))
            }
        };
    }
    if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) || bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF])
    {
        return Err(XmlError::Encoding(
            "UTF-32 input is not supported".to_owned(),
        ));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let text = decode_utf16(&bytes[2..], true, strict, diagnostics)?;
        return Ok((Encoding::Utf16Le { bom: true }, text));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let text = decode_utf16(&bytes[2..], false, strict, diagnostics)?;
        return Ok((Encoding::Utf16Be { bom: true }, text));
    }
    if let Some(little_endian) = sniff_utf16(bytes) {
        let text = decode_utf16(bytes, little_endian, strict, diagnostics)?;
        let encoding = if little_endian {
            Encoding::Utf16Le { bom: false }
        } else {
            Encoding::Utf16Be { bom: false }
        };
        return Ok((encoding, text));
    }

    // ASCII-compatible byte streams: the XML declaration can be sniffed as
    // ASCII before choosing a decoder.
    match sniff_declared_encoding(bytes).as_deref() {
        None | Some("utf-8") | Some("utf8") | Some("us-ascii") | Some("ascii") => {
            decode_utf8_or_legacy(bytes, strict, diagnostics)
        }
        Some("utf-16") | Some("utf16") => match sniff_utf16(bytes) {
            Some(little_endian) => {
                let text = decode_utf16(bytes, little_endian, strict, diagnostics)?;
                let encoding = if little_endian {
                    Encoding::Utf16Le { bom: false }
                } else {
                    Encoding::Utf16Be { bom: false }
                };
                Ok((encoding, text))
            }
            None if strict => Err(XmlError::Encoding(
                "XML declaration specifies UTF-16 but the byte stream is not recognizably UTF-16"
                    .to_owned(),
            )),
            None => {
                diagnostics.push(Diagnostic::new(
                    DiagnosticKind::EncodingFallback,
                    0,
                    "XML declaration specifies UTF-16 but the byte stream is not recognizably UTF-16; decoded as UTF-8/Windows-1252",
                ));
                decode_utf8_or_legacy(bytes, false, diagnostics)
            }
        },
        Some("utf-16le") | Some("utf16le") => {
            let text = decode_utf16(bytes, true, strict, diagnostics)?;
            Ok((Encoding::Utf16Le { bom: false }, text))
        }
        Some("utf-16be") | Some("utf16be") => {
            let text = decode_utf16(bytes, false, strict, diagnostics)?;
            Ok((Encoding::Utf16Be { bom: false }, text))
        }
        Some(name) if is_legacy_encoding_name(name) => {
            Ok((Encoding::Windows1252, decode_cp1252(bytes)))
        }
        Some(other) if strict => Err(XmlError::Encoding(format!(
            "unsupported encoding {other:?} in XML declaration"
        ))),
        Some(other) => {
            diagnostics.push(Diagnostic::new(
                DiagnosticKind::EncodingFallback,
                0,
                format!(
                    "unsupported encoding {other:?} in XML declaration; decoded as UTF-8/Windows-1252"
                ),
            ));
            decode_utf8_or_legacy(bytes, false, diagnostics)
        }
    }
}

fn decode_forced(
    bytes: &[u8],
    encoding: Encoding,
    strict: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<String, XmlError> {
    match encoding {
        Encoding::Utf8 { bom } => {
            let data = if bom && bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                &bytes[3..]
            } else {
                bytes
            };
            std::str::from_utf8(data)
                .map(str::to_owned)
                .map_err(|error| {
                    XmlError::Encoding(format!(
                        "input is not valid UTF-8 (byte {}): {error}",
                        error.valid_up_to()
                    ))
                })
        }
        Encoding::Utf16Le { bom } => {
            let data = if bom && bytes.starts_with(&[0xFF, 0xFE]) {
                &bytes[2..]
            } else {
                bytes
            };
            decode_utf16(data, true, strict, diagnostics)
        }
        Encoding::Utf16Be { bom } => {
            let data = if bom && bytes.starts_with(&[0xFE, 0xFF]) {
                &bytes[2..]
            } else {
                bytes
            };
            decode_utf16(data, false, strict, diagnostics)
        }
        Encoding::Windows1252 => Ok(decode_cp1252(bytes)),
    }
}

fn decode_utf8_or_legacy(
    bytes: &[u8],
    strict: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(Encoding, String), XmlError> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok((Encoding::Utf8 { bom: false }, text.to_owned())),
        Err(error) if strict => Err(XmlError::Encoding(format!(
            "input is not valid UTF-8 (byte {}): {error}",
            error.valid_up_to()
        ))),
        Err(error) => {
            diagnostics.push(Diagnostic::new(
                DiagnosticKind::EncodingFallback,
                error.valid_up_to(),
                "input is not valid UTF-8; decoded as Windows-1252",
            ));
            Ok((Encoding::Windows1252, decode_cp1252(bytes)))
        }
    }
}

fn decode_utf16(
    bytes: &[u8],
    little_endian: bool,
    strict: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<String, XmlError> {
    if bytes.len() % 2 != 0 {
        return Err(XmlError::Encoding(
            "UTF-16 input has an odd number of bytes".to_owned(),
        ));
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
        .collect();
    match String::from_utf16(&units) {
        Ok(text) => Ok(text),
        Err(_) if strict => Err(XmlError::Encoding(
            "UTF-16 input contains an unpaired surrogate".to_owned(),
        )),
        Err(_) => {
            diagnostics.push(Diagnostic::new(
                DiagnosticKind::EncodingFallback,
                0,
                "UTF-16 input contains an unpaired surrogate; replaced lossily",
            ));
            Ok(String::from_utf16_lossy(&units))
        }
    }
}

/// Recognises a BOM-less UTF-16 stream by its first XML character (`<`).
fn sniff_utf16(bytes: &[u8]) -> Option<bool> {
    if bytes.len() >= 2 {
        if bytes[0] == b'<' && bytes[1] == 0 {
            return Some(true);
        }
        if bytes[0] == 0 && bytes[1] == b'<' {
            return Some(false);
        }
    }
    None
}

fn is_legacy_encoding_name(name: &str) -> bool {
    matches!(
        name,
        "iso-8859-1"
            | "iso8859-1"
            | "iso_8859-1"
            | "latin1"
            | "latin-1"
            | "l1"
            | "windows-1252"
            | "windows1252"
            | "cp1252"
            | "cp-1252"
            | "win-1252"
    )
}

/// Find the value of a pseudo-attribute in an ASCII-compatible XML declaration.
fn sniff_declared_encoding(bytes: &[u8]) -> Option<String> {
    let head = &bytes[..bytes.len().min(1024)];
    let mut start = 0;
    while start < head.len() && matches!(head[start], b' ' | b'\t' | b'\r' | b'\n') {
        start += 1;
    }
    if !head[start..].starts_with(b"<?xml") {
        return None;
    }
    let after_name = start + 5;
    if after_name >= head.len() || !head[after_name].is_ascii_whitespace() {
        return None;
    }
    let rest = &head[after_name..];
    let end = rest.windows(2).position(|window| window == b"?>")?;
    let declaration = &rest[..end];
    let value = find_pseudo_attr(declaration, b"encoding")?;
    Some(String::from_utf8_lossy(&value).to_ascii_lowercase())
}

fn find_pseudo_attr(declaration: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let mut index = 0;
    while index + key.len() <= declaration.len() {
        if &declaration[index..index + key.len()] == key {
            let previous_ok = index == 0 || declaration[index - 1].is_ascii_whitespace();
            if previous_ok {
                let mut cursor = index + key.len();
                while cursor < declaration.len() && declaration[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if cursor < declaration.len() && declaration[cursor] == b'=' {
                    cursor += 1;
                    while cursor < declaration.len() && declaration[cursor].is_ascii_whitespace() {
                        cursor += 1;
                    }
                    if cursor < declaration.len()
                        && (declaration[cursor] == b'"' || declaration[cursor] == b'\'')
                    {
                        let quote = declaration[cursor];
                        cursor += 1;
                        let value_start = cursor;
                        while cursor < declaration.len() && declaration[cursor] != quote {
                            cursor += 1;
                        }
                        if cursor < declaration.len() {
                            return Some(declaration[value_start..cursor].to_vec());
                        }
                    }
                }
            }
        }
        index += 1;
    }
    None
}

// ---------------------------------------------------------------------------
// Windows-1252 codec
// ---------------------------------------------------------------------------

/// Windows-1252 mapping for 0x80..=0x9F. Bytes that Windows-1252 leaves
/// undefined map to the corresponding C1 control character so that any byte
/// sequence round-trips losslessly.
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

fn decode_cp1252(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        if !(0x80..0xA0).contains(&byte) {
            out.push(byte as char);
        } else {
            out.push(CP1252_HIGH[(byte - 0x80) as usize]);
        }
    }
    out
}

pub(super) fn cp1252_encode_char(ch: char) -> Option<u8> {
    let code = ch as u32;
    if code < 0x80 || (0x80..=0xFF).contains(&code) {
        // Latin-1 range (including C1 controls used bijectively for the
        // undefined Windows-1252 bytes).
        return Some(code as u8);
    }
    CP1252_HIGH
        .iter()
        .position(|&mapped| mapped == ch)
        .map(|index| 0x80 + index as u8)
}
