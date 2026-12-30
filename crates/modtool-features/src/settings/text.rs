//! The text encodings of `AssetEditor.ini` and `no_welcome`.

use modtool_core::autoit::cp1252_char;

use super::*;

/// Encoding of a configuration or marker file.
///
/// AutoIt wrote text files in the system ANSI code page, which for the
/// original German/Windows target is Windows-1252. The port accepts modern
/// UTF-8 files as well and remembers which encoding it read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextEncoding {
    /// UTF-8 without BOM.
    Utf8,
    /// UTF-8 with a leading `EF BB BF` byte-order mark.
    Utf8Bom,
    /// Legacy Windows-1252 ("ANSI"), the encoding AutoIt's `FileWriteLine`
    /// produced on the original target.
    #[default]
    Windows1252,
}

impl TextEncoding {
    /// Human-readable name for diagnostics.
    pub const fn name(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf8Bom => "UTF-8 (BOM)",
            TextEncoding::Windows1252 => "Windows-1252",
        }
    }
}

impl fmt::Display for TextEncoding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Windows-1252 mapping for bytes `0x80..=0x9F`. `None` entries are the five
/// undefined bytes, which decode to the same C1 control code point so that a
/// byte-exact round trip remains possible.
fn cp1252_byte(character: char) -> Option<u8> {
    (0..=u8::MAX).find(|&byte| cp1252_char(byte) == character)
}

pub fn decode_text(bytes: &[u8]) -> (String, TextEncoding) {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF])
        && let Ok(text) = std::str::from_utf8(rest)
    {
        return (text.to_owned(), TextEncoding::Utf8Bom);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), TextEncoding::Utf8),
        Err(_) => (
            bytes.iter().map(|&byte| cp1252_char(byte)).collect(),
            TextEncoding::Windows1252,
        ),
    }
}

/// Encode text in the requested encoding.
///
/// [`TextEncoding::Windows1252`] fails with [`SettingsError::Encode`] for
/// characters outside the code page. [`Settings::save_file`] uses that
/// failure to upgrade the file to UTF-8 instead of corrupting data.
pub fn encode_text(text: &str, encoding: TextEncoding) -> Result<Vec<u8>, SettingsError> {
    match encoding {
        TextEncoding::Utf8 => Ok(text.as_bytes().to_vec()),
        TextEncoding::Utf8Bom => {
            let mut bytes = Vec::with_capacity(text.len() + 3);
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            bytes.extend_from_slice(text.as_bytes());
            Ok(bytes)
        }
        TextEncoding::Windows1252 => {
            let mut bytes = Vec::with_capacity(text.len());
            for character in text.chars() {
                match cp1252_byte(character) {
                    Some(byte) => bytes.push(byte),
                    None => {
                        return Err(SettingsError::Encode {
                            encoding,
                            character,
                        });
                    }
                }
            }
            Ok(bytes)
        }
    }
}

/// Best-effort decoding of a legacy one-line value (used for `no_welcome`
/// version checks). UTF-16 byte-order marks are accepted because users may
/// have edited the marker in Notepad; everything else follows
/// [`decode_text`].
pub fn decode_marker_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    decode_text(bytes).0
}
