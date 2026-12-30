//! Session files: from the format of the game to XML and back.

use super::*;

fn hex_encode(bytes: &[u8], out: &mut Vec<u8>) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &byte in bytes {
        out.push(HEX[usize::from(byte >> 4)]);
        out.push(HEX[usize::from(byte & 0x0F)]);
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Replace `</>` short closing tags with the corresponding closing tag.
///
/// FileDBReader's `CorrectEmptyClosingTag` pushes every open tag but only pops
/// on a short close, which mis-tags files that mix normal and short closes.
/// This port maintains a proper stack for both. FC files that only use normal
/// closing tags are copied unchanged.
fn fix_short_closing_tags(input: &[u8]) -> Result<Vec<u8>, WorldMapError> {
    let mut out = Vec::with_capacity(input.len());
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut index = 0usize;
    while index < input.len() {
        if input[index] != b'<' {
            out.push(input[index]);
            index += 1;
            continue;
        }
        if input[index..].starts_with(b"</>") {
            let name = stack
                .pop()
                .ok_or_else(|| WorldMapError::MalformedFc("unmatched </> tag".to_owned()))?;
            out.extend_from_slice(b"</");
            out.extend_from_slice(&name);
            out.push(b'>');
            index += 3;
            continue;
        }
        if input[index..].starts_with(b"<!--") {
            let end = input[index..]
                .windows(3)
                .position(|window| window == b"-->")
                .map(|position| index + position + 3)
                .ok_or_else(|| WorldMapError::MalformedFc("unterminated comment".to_owned()))?;
            out.extend_from_slice(&input[index..end]);
            index = end;
            continue;
        }
        if input[index..].starts_with(b"<![CDATA[") {
            let end = input[index..]
                .windows(3)
                .position(|window| window == b"]]>")
                .map(|position| index + position + 3)
                .ok_or_else(|| {
                    WorldMapError::MalformedFc("unterminated CDATA section".to_owned())
                })?;
            out.extend_from_slice(&input[index..end]);
            index = end;
            continue;
        }
        let Some(relative_end) = input[index..].iter().position(|&byte| byte == b'>') else {
            out.extend_from_slice(&input[index..]);
            break;
        };
        let end = index + relative_end + 1;
        out.extend_from_slice(&input[index..end]);
        let tag = &input[index + 1..end - 1];
        let is_closing = tag.first() == Some(&b'/');
        let is_special = matches!(tag.first(), Some(b'!') | Some(b'?'));
        let self_closing = tag.last() == Some(&b'/');
        if !is_special {
            if is_closing {
                stack.pop();
            } else if !self_closing {
                let name_end = tag
                    .iter()
                    .position(|byte| byte.is_ascii_whitespace())
                    .unwrap_or(tag.len());
                stack.push(tag[..name_end].to_vec());
            }
        }
        index = end;
    }
    Ok(out)
}

/// `FileDBReader fctohex` (in-process): convert an Anno FC text file into a
/// well-formed `<Content>` XML document.
///
/// The input is wrapped in `<Content>...</Content>` (as `CorrectMultiRoots`
/// does), every `CDATA[<int32 LE length><bytes>]` block is replaced with
/// `CDATA[<uppercase hex>]`, and `</>` short closing tags are expanded. The
/// reverse operation is [`xml_to_fc_bytes`].
pub fn fc_to_xml_bytes(fc: &[u8]) -> Result<Vec<u8>, WorldMapError> {
    let mut step = Vec::with_capacity(fc.len() + 64);
    let mut index = 0usize;
    while index < fc.len() {
        if fc[index..].starts_with(b"CDATA[") {
            let length_start = index + 6;
            if length_start + 4 > fc.len() {
                return Err(WorldMapError::MalformedFc(
                    "truncated CDATA block length".to_owned(),
                ));
            }
            let length = i32::from_le_bytes([
                fc[length_start],
                fc[length_start + 1],
                fc[length_start + 2],
                fc[length_start + 3],
            ]);
            if length < 0 {
                return Err(WorldMapError::MalformedFc(format!(
                    "negative CDATA block length {length} at offset {index}"
                )));
            }
            let data_start = length_start + 4;
            let data_end = data_start + length as usize;
            if data_end > fc.len() {
                return Err(WorldMapError::MalformedFc(format!(
                    "CDATA block at offset {index} exceeds the file"
                )));
            }
            step.extend_from_slice(b"CDATA[");
            hex_encode(&fc[data_start..data_end], &mut step);
            step.push(b']');
            index = data_end;
            if index < fc.len() && fc[index] == b']' {
                index += 1;
            } else {
                return Err(WorldMapError::MalformedFc(format!(
                    "CDATA block at offset {index} is not closed by ']'"
                )));
            }
        } else {
            step.push(fc[index]);
            index += 1;
        }
    }
    let fixed = fix_short_closing_tags(&step)?;
    let mut out = Vec::with_capacity(fixed.len() + 32);
    out.extend_from_slice(b"<Content>");
    out.extend_from_slice(&fixed);
    out.extend_from_slice(b"</Content>");
    Ok(out)
}

/// `FileDBReader hextofc` (in-process): turn the edited `<Content>` XML back
/// into the Anno FC text dialect.
///
/// The `<Content>` wrapper is removed, every `CDATA[<hex>]` block becomes
/// `CDATA[<int32 LE byte length><bytes>]`, and the result is returned as raw
/// FC bytes.
pub fn xml_to_fc_bytes(xml: &[u8]) -> Result<Vec<u8>, WorldMapError> {
    let text = std::str::from_utf8(xml)
        .map_err(|error| WorldMapError::MalformedFc(format!("XML is not UTF-8: {error}")))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let trimmed = text.trim_start();
    // Drop an XML declaration if a caller supplied one.
    let body = if let Some(rest) = trimmed.strip_prefix("<?xml") {
        match rest.find("?>") {
            Some(end) => rest[end + 2..].trim_start(),
            None => trimmed,
        }
    } else {
        trimmed
    };
    let inner = if let Some(rest) = body.strip_prefix("<Content>") {
        let end = rest
            .rfind("</Content>")
            .ok_or_else(|| WorldMapError::MalformedFc("missing </Content>".to_owned()))?;
        &rest[..end]
    } else if let Some(end) = body.rfind("</Content>") {
        // Tolerate insignificant whitespace or attributes after </Content>.
        let _ = end;
        body
    } else {
        body
    };
    // `FileDBReader` writes the lines without indentation.
    let lines: Vec<&str> = inner
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let inner = lines.join("\r\n").replace(" />", "/>");
    let bytes = inner.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index..].starts_with(b"CDATA[")
            && !(index >= 3 && &bytes[index - 3..index] == b"<![")
        {
            let hex_start = index + 6;
            let Some(relative_end) = bytes[hex_start..].iter().position(|&b| b == b']') else {
                return Err(WorldMapError::MalformedFc(
                    "hex CDATA block is not closed by ']'".to_owned(),
                ));
            };
            let hex_end = hex_start + relative_end;
            let hex = &bytes[hex_start..hex_end];
            if hex.len() % 2 != 0 {
                return Err(WorldMapError::MalformedFc(format!(
                    "odd hex length in CDATA block at offset {index}"
                )));
            }
            let mut data = Vec::with_capacity(hex.len() / 2);
            let mut cursor = 0usize;
            while cursor < hex.len() {
                let high = hex_value(hex[cursor]).ok_or_else(|| {
                    WorldMapError::MalformedFc(format!(
                        "invalid hex digit in CDATA block at offset {index}"
                    ))
                })?;
                let low = hex_value(hex[cursor + 1]).ok_or_else(|| {
                    WorldMapError::MalformedFc(format!(
                        "invalid hex digit in CDATA block at offset {index}"
                    ))
                })?;
                data.push((high << 4) | low);
                cursor += 2;
            }
            let length = i32::try_from(data.len()).map_err(|_| {
                WorldMapError::MalformedFc("CDATA block is too large for int32".to_owned())
            })?;
            out.extend_from_slice(b"CDATA[");
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(&data);
            out.push(b']');
            index = hex_end + 1;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    Ok(out)
}
