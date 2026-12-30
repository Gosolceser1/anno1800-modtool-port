//! Scalar, list, Cdata, enum, string and hex conversions for the FileDB
//! interpreter.
//!
//! This module implements the read and write conversions, the `<Default>`
//! type and the per-node bytesize checks copied from FileDBReader. Conversion
//! failures are returned to the pipeline for reporting.

// Keep to the declared MSRV; `slice::as_chunks` is newer than Rust 1.88.
#![allow(clippy::chunks_exact_to_as_chunks)]

use super::{ConversionFailure, InterpreterError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ValueType {
    Boolean,
    Byte,
    SByte,
    Int16,
    UInt16,
    Int32,
    UInt32,
    Int64,
    UInt64,
    Single,
    Double,
    String,
}

impl ValueType {
    pub(super) fn parse(name: &str) -> Result<Self, InterpreterError> {
        Ok(match name {
            "Boolean" => Self::Boolean,
            "Byte" => Self::Byte,
            "SByte" => Self::SByte,
            "Int16" => Self::Int16,
            "UInt16" => Self::UInt16,
            "Int32" => Self::Int32,
            "UInt32" => Self::UInt32,
            "Int64" => Self::Int64,
            "UInt64" => Self::UInt64,
            "Single" => Self::Single,
            "Double" => Self::Double,
            "String" => Self::String,
            other => return Err(InterpreterError::UnsupportedType(other.to_owned())),
        })
    }

    fn fixed_width(self) -> Option<usize> {
        Some(match self {
            Self::Boolean | Self::Byte | Self::SByte => 1,
            Self::Int16 | Self::UInt16 => 2,
            Self::Int32 | Self::UInt32 | Self::Single => 4,
            Self::Int64 | Self::UInt64 | Self::Double => 8,
            Self::String => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Boolean => "Boolean",
            Self::Byte => "Byte",
            Self::SByte => "SByte",
            Self::Int16 => "Int16",
            Self::UInt16 => "UInt16",
            Self::Int32 => "Int32",
            Self::UInt32 => "UInt32",
            Self::Int64 => "Int64",
            Self::UInt64 => "UInt64",
            Self::Single => "Single",
            Self::Double => "Double",
            Self::String => "String",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Structure {
    Default,
    List,
    Cdata,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl TextEncoding {
    pub(super) fn parse(value: Option<&str>) -> Result<Self, InterpreterError> {
        // FileDBReader defaults String to new UnicodeEncoding() = UTF-16LE.
        Ok(match value.unwrap_or("UTF-16") {
            "UTF-8" => Self::Utf8,
            "UTF-16" | "UTF-16LE" => Self::Utf16Le,
            "UTF-16BE" => Self::Utf16Be,
            other => {
                return Err(InterpreterError::Unsupported(format!(
                    "string encoding {other}"
                )));
            }
        })
    }
}

pub(super) fn export_value(
    text: &str,
    value_type: ValueType,
    structure: Structure,
    encoding: TextEncoding,
    enum_entries: &[(String, String)],
) -> Result<Option<Vec<u8>>, ConversionFailure> {
    match structure {
        Structure::Default => {
            let mapped = if enum_entries.is_empty() {
                text
            } else {
                enum_entries
                    .iter()
                    .find(|(_, name)| name == text)
                    .map(|(value, _)| value.as_str())
                    .ok_or_else(|| ConversionFailure::UnknownEnumValue {
                        value: text.to_owned(),
                    })?
            };
            encode_scalar(mapped, value_type, encoding)
                .map(Some)
                .map_err(ConversionFailure::InvalidValue)
        }
        Structure::List | Structure::Cdata => {
            let list_text = if structure == Structure::Cdata {
                text.strip_prefix("CDATA[")
                    .and_then(|value| value.strip_suffix(']'))
                    .ok_or_else(|| {
                        ConversionFailure::InvalidValue(
                            "Cdata value is not wrapped as CDATA[...]".to_owned(),
                        )
                    })?
            } else {
                text
            };
            // The original splits on a single literal space, not on arbitrary
            // whitespace: a leading space means "leave the node alone" (no
            // error logged) and an empty token in the middle fails the node.
            let mut tokens = list_text.split(' ');
            let Some(first) = tokens.next() else {
                return Ok(None);
            };
            if first.is_empty() {
                return Ok(None);
            }
            let mut bytes = Vec::new();
            for token in std::iter::once(first).chain(tokens) {
                bytes.extend_from_slice(
                    &encode_scalar(token, value_type, encoding)
                        .map_err(ConversionFailure::InvalidValue)?,
                );
            }
            Ok(Some(bytes))
        }
    }
}

fn encode_scalar(
    text: &str,
    value_type: ValueType,
    encoding: TextEncoding,
) -> Result<Vec<u8>, String> {
    // FileDBReader's String export is `Encoding.GetBytes(innerText)` and does
    // not trim; numeric `Parse` calls accept surrounding whitespace.
    if value_type == ValueType::String {
        return Ok(encode_string(text, encoding));
    }
    let text = text.trim();
    Ok(match value_type {
        ValueType::Boolean => vec![u8::from(match text.to_ascii_lowercase().as_str() {
            "true" => true,
            "false" => false,
            _ => return Err(format!("invalid Boolean {text:?}")),
        })],
        ValueType::Byte => text
            .parse::<u8>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::SByte => text
            .parse::<i8>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::Int16 => text
            .parse::<i16>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::UInt16 => text
            .parse::<u16>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::Int32 => text
            .parse::<i32>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::UInt32 => text
            .parse::<u32>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::Int64 => text
            .parse::<i64>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::UInt64 => text
            .parse::<u64>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::Single => text
            .parse::<f32>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::Double => text
            .parse::<f64>()
            .map_err(|error| error.to_string())?
            .to_le_bytes()
            .to_vec(),
        ValueType::String => unreachable!(),
    })
}

fn encode_string(text: &str, encoding: TextEncoding) -> Vec<u8> {
    match encoding {
        TextEncoding::Utf8 => text.as_bytes().to_vec(),
        TextEncoding::Utf16Le => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        TextEncoding::Utf16Be => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
    }
}

pub(super) fn interpret_value(
    text: &str,
    value_type: ValueType,
    structure: Structure,
    encoding: TextEncoding,
    enum_entries: &[(String, String)],
) -> Result<String, ConversionFailure> {
    match structure {
        Structure::Default => {
            if value_type != ValueType::String {
                let width = value_type.fixed_width().expect("numeric widths");
                let found_hex_chars = text.len();
                let expected_hex_chars = if value_type == ValueType::Boolean {
                    2
                } else {
                    width * 2
                };
                // FileDBReader `BytesizeCheck`: `Boolean` must be exactly one
                // byte (2 hex chars); other non-string scalars must match
                // `Marshal.SizeOf` (`BinHexLength / 2 == size`).
                let wrong = if value_type == ValueType::Boolean {
                    found_hex_chars != expected_hex_chars
                } else {
                    found_hex_chars / 2 != width
                };
                if wrong {
                    return Err(ConversionFailure::WrongByteSize {
                        expected_hex_chars,
                        found_hex_chars,
                    });
                }
            }
            let bytes = decode_hex(text).map_err(ConversionFailure::InvalidValue)?;
            let decoded = decode_scalar(&bytes, value_type, encoding)
                .map_err(ConversionFailure::InvalidValue)?;
            if enum_entries.is_empty() {
                Ok(decoded)
            } else {
                // `RuntimeEnum.GetValue` throws for unknown values; the
                // per-node catch then leaves the original hex in place.
                map_enum_interpret(&decoded, enum_entries)
                    .ok_or(ConversionFailure::UnknownEnumValue { value: decoded })
            }
        }
        Structure::List | Structure::Cdata => {
            // `ListFunctionsInterpret` in the recovered FileDBReader only has
            // Boolean/Byte/SByte/Int16/UInt16/Int32/UInt32/Int64/UInt64/Single
            // entries: String and Double list rules fail per node.
            if matches!(value_type, ValueType::Double | ValueType::String) {
                return Err(ConversionFailure::InvalidValue(format!(
                    "{} is not supported as a FileDB list element",
                    value_type.name()
                )));
            }
            let bytes = decode_hex(text).map_err(ConversionFailure::InvalidValue)?;
            let width = value_type
                .fixed_width()
                .expect("supported list types have a fixed width");
            if !bytes.len().is_multiple_of(width) {
                return Err(ConversionFailure::InvalidValue(format!(
                    "list byte length {} is not a multiple of the {width}-byte element size",
                    bytes.len()
                )));
            }
            let mut values = Vec::with_capacity(bytes.len() / width);
            for chunk in bytes.chunks_exact(width) {
                values.push(
                    decode_scalar(chunk, value_type, encoding)
                        .map_err(ConversionFailure::InvalidValue)?,
                );
            }
            let joined = values.join(" ");
            if structure == Structure::Cdata {
                Ok(format!("CDATA[{joined}]"))
            } else {
                Ok(joined)
            }
        }
    }
}

fn map_enum_interpret(text: &str, entries: &[(String, String)]) -> Option<String> {
    entries
        .iter()
        .find(|(value, _)| value == text)
        .map(|(_, name)| name.clone())
}

fn decode_scalar(
    bytes: &[u8],
    value_type: ValueType,
    encoding: TextEncoding,
) -> Result<String, String> {
    if value_type == ValueType::String {
        return decode_string(bytes, encoding);
    }
    let width = value_type.fixed_width().expect("numeric widths");
    if bytes.len() != width {
        return Err(format!(
            "expected {width} bytes for {value_type:?}, got {}",
            bytes.len()
        ));
    }
    Ok(match value_type {
        ValueType::Boolean => {
            if bytes[0] == 0 {
                "False".into()
            } else {
                "True".into()
            }
        }
        ValueType::Byte => bytes[0].to_string(),
        ValueType::SByte => (bytes[0] as i8).to_string(),
        ValueType::Int16 => i16::from_le_bytes(bytes.try_into().unwrap()).to_string(),
        ValueType::UInt16 => u16::from_le_bytes(bytes.try_into().unwrap()).to_string(),
        ValueType::Int32 => i32::from_le_bytes(bytes.try_into().unwrap()).to_string(),
        ValueType::UInt32 => u32::from_le_bytes(bytes.try_into().unwrap()).to_string(),
        ValueType::Int64 => i64::from_le_bytes(bytes.try_into().unwrap()).to_string(),
        ValueType::UInt64 => u64::from_le_bytes(bytes.try_into().unwrap()).to_string(),
        ValueType::Single => f32::from_le_bytes(bytes.try_into().unwrap()).to_string(),
        ValueType::Double => f64::from_le_bytes(bytes.try_into().unwrap()).to_string(),
        ValueType::String => unreachable!(),
    })
}

fn decode_string(bytes: &[u8], encoding: TextEncoding) -> Result<String, String> {
    match encoding {
        TextEncoding::Utf8 => String::from_utf8(bytes.to_vec()).map_err(|error| error.to_string()),
        TextEncoding::Utf16Le | TextEncoding::Utf16Be => {
            if bytes.len() % 2 != 0 {
                return Err("odd byte length for UTF-16 string".into());
            }
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|pair| {
                    if encoding == TextEncoding::Utf16Le {
                        u16::from_le_bytes([pair[0], pair[1]])
                    } else {
                        u16::from_be_bytes([pair[0], pair[1]])
                    }
                })
                .collect();
            String::from_utf16(&units).map_err(|error| error.to_string())
        }
    }
}

pub(super) fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 {
        return Err("odd-length raw value hex".into());
    }
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks_exact(2) {
        let high = hex_nibble(pair[0]).ok_or_else(|| "invalid hex digit".to_owned())?;
        let low = hex_nibble(pair[1]).ok_or_else(|| "invalid hex digit".to_owned())?;
        bytes.push((high << 4) | low);
    }
    Ok(bytes)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub(super) fn hex_upper(bytes: &[u8]) -> String {
    let mut for_display = Vec::with_capacity(bytes.len() * 2);
    for byte in bytes {
        for_display.push(b"0123456789ABCDEF"[(byte >> 4) as usize]);
        for_display.push(b"0123456789ABCDEF"[(byte & 0x0f) as usize]);
    }
    String::from_utf8(for_display).expect("ASCII hex")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_decode_little_endian_and_enums() {
        assert_eq!(
            decode_scalar(&[0x38, 0x07, 0, 0], ValueType::Int32, TextEncoding::Utf16Le).unwrap(),
            "1848"
        );
        assert_eq!(
            decode_scalar(
                &[0, 0, 0x80, 0x3f],
                ValueType::Single,
                TextEncoding::Utf16Le
            )
            .unwrap(),
            "1"
        );
        assert_eq!(
            decode_scalar(&[1], ValueType::Boolean, TextEncoding::Utf16Le).unwrap(),
            "True"
        );
        assert_eq!(
            map_enum_interpret("1", &[("1".into(), "Small".into())]),
            Some("Small".to_owned())
        );
        assert_eq!(
            map_enum_interpret("2", &[("1".into(), "Small".into())]),
            None
        );
        assert_eq!(decode_hex("00ff10").unwrap(), [0, 255, 16]);
    }
}
