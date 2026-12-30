//! Cleaning and cutting texts.

use super::*;

/// Port of `TXTCORRECTSTRANGEHEX` (44215–44219): remove zero-width spaces
/// (UTF-8 `E2 80 8B`, U+200B) from text. German retail texts contain 2,167 of
/// them inside ordinary words.
pub fn txt_correct_strange_hex(text: &str) -> String {
    text.replace('\u{200B}', "")
}

/// Remove line-break markup from decoded game text.
///
/// The C# cache tools only replaced the exact strings `<br/>` and `<br>`.
/// Retail English/German files escape `<br />` (with a space) in 1,445 entries
/// as `&lt;br /&gt;`, which the original cleanup missed. This helper removes
/// `<br>`, `<br/>`, `<br />` and whitespace/case variants. The tolerant DOM
/// has already decoded entities, so escaped tags are seen in their literal
/// form here.
pub fn strip_br_markup(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'<'
            && let Some(end) = br_tag_end(bytes, index)
        {
            index = end;
            continue;
        }
        let character = text[index..]
            .chars()
            .next()
            .expect("index always lies on a UTF-8 character boundary");
        output.push(character);
        index += character.len_utf8();
    }
    output
}

/// End offset of a `<br>`-like tag starting at `start`, if one is present.
fn br_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut index = start + 1;
    if index + 1 >= bytes.len() {
        return None;
    }
    if !bytes[index].eq_ignore_ascii_case(&b'b') {
        return None;
    }
    index += 1;
    if !bytes[index].eq_ignore_ascii_case(&b'r') {
        return None;
    }
    index += 1;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if index < bytes.len() && bytes[index] == b'/' {
        index += 1;
    }
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if index < bytes.len() && bytes[index] == b'>' {
        Some(index + 1)
    } else {
        None
    }
}

/// Cleanup applied whenever game text enters the dictionary: strip line-break
/// markup and zero-width spaces. C# `integrateAnnoLang`/`integrateLanguage`
/// stripped `<br/>`/`<br>` and AutoIt's `TXTCORRECTSTRANGEHEX` removed U+200B;
/// this single helper does both, including the `<br />` form the C# missed.
pub fn clean_game_text(text: &str) -> String {
    txt_correct_strange_hex(&strip_br_markup(text))
}

/// `$CLEAN` / `$LOW` modes of `CLEANSTRING` (44131–44182).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CleanStringMode {
    /// `$LOW = 1` (the default): filename mode — generic punctuation table,
    /// spaces to `_`, umlaut/`é` transliteration, lower-case and every
    /// character outside `[0-9a-z_]` mapped to `_`. Because `.` becomes `_`
    /// in the generic table, a `.xml` suffix becomes `_xml` (AutoIt's later
    /// `.xml` removal can never match).
    Lower,
    /// `$LOW = 2`: generic punctuation table and umlaut/`é` transliteration;
    /// keeps case, spaces and all other remaining characters. Like
    /// [`Self::Lower`], `.xml` becomes `_xml` because the source's `.xml`
    /// removal is dead.
    KeepCase,
    /// Any other `$LOW` (notably `$LOW = 0`): only the generic punctuation
    /// table (delete `| ? \ „ “ " * ' < = > : ,`; `/` → `-`; `@` and `.` →
    /// `_`). No space, umlaut, case or ASCII sanitisation is applied.
    Other,
}

/// Port of `CLEANSTRING` (44131–44182), used by `TEXTFORID` when `$CLEAN` is
/// non-zero and by mod/icon naming elsewhere.
///
/// The replacement order follows the AutoIt source exactly:
///
/// 1. the unconditional table at 44132–44147 (`| ? \ „ “ " * ' < = > : ,`
///    are deleted; `/` → `-`; `@` and `.` → `_`);
/// 2. for [`CleanStringMode::Lower`] (`$LOW = 1`): space → `_`, the dead
///    `.xml` removal (44150), umlaut/`é` transliteration, lower-case and the
///    ASCII sanitisation loop (44160–44168, everything outside `[0-9A-Za-z_]`
///    becomes `_`);
/// 3. for [`CleanStringMode::KeepCase`] (`$LOW = 2`): the dead `.xml` removal
///    (44170) and umlaut/`é` transliteration only;
/// 4. for [`CleanStringMode::Other`]: nothing further.
///
/// Because `.` is mapped to `_` in step 1, a trailing `.xml` is kept as
/// `_xml` in every mode (`"Icon.xml"` → `"icon_xml"` / `"Icon_xml"` /
/// `"Icon_xml"`). This is the original behaviour; `editors.rs` deviation 17
/// documents the same parity choice.
pub fn clean_string(name: &str, mode: CleanStringMode) -> String {
    let mut value = name.to_owned();
    for (from, to) in [
        ("|", ""),
        ("?", ""),
        ("\\", ""),
        ("/", "-"),
        ("„", ""),
        ("“", ""),
        ("\"", ""),
        ("*", ""),
        ("'", ""),
        ("<", ""),
        ("=", ""),
        (">", ""),
        (":", ""),
        ("@", "_"),
        (".", "_"),
        (",", ""),
    ] {
        value = value.replace(from, to);
    }
    match mode {
        CleanStringMode::Lower => {
            value = value.replace(' ', "_");
            // AutoIt still calls StringReplace(..., ".xml", "") here (44150),
            // but the `.` → `_` mapping at 44146 already ran, so it cannot
            // match. Kept for source order/completeness; `.xml` stays `_xml`.
            value = value.replace(".xml", "");
            for (from, to) in [
                ("Ä", "Ae"),
                ("Ü", "Ue"),
                ("Ö", "Oe"),
                ("ä", "ae"),
                ("ü", "ue"),
                ("ö", "oe"),
                ("ß", "ss"),
                ("é", "e"),
            ] {
                value = value.replace(from, to);
            }
            value = value.to_lowercase();
            value = value
                .chars()
                .map(|character| {
                    let code = character as u32;
                    // AutoIt mapped everything outside [0-9A-Za-z] to '_';
                    // 95 is already '_', so the original 91..=96 check can
                    // be expressed as an explicit invalid-range test.
                    if !(48..=122).contains(&code) || (91..=96).contains(&code) {
                        '_'
                    } else {
                        character
                    }
                })
                .collect();
        }
        CleanStringMode::KeepCase => {
            // Dead in the source for the same reason as in `Lower` (44170).
            value = value.replace(".xml", "");
            for (from, to) in [
                ("Ä", "Ae"),
                ("Ü", "Ue"),
                ("Ö", "Oe"),
                ("ä", "ae"),
                ("ü", "ue"),
                ("ö", "oe"),
                ("ß", "ss"),
                ("é", "e"),
            ] {
                value = value.replace(from, to);
            }
        }
        CleanStringMode::Other => {}
    }
    value
}

/// AutoIt `Int()`-style numeric prefix: leading whitespace, an optional sign
/// and decimal digits; anything else yields 0. Used for GUID threshold
/// comparisons (`$CHAINGUID >= $G_BASEGUIDLOWEST`, `Int($CHAINGUID) > 0`).
fn numeric_prefix(value: &str) -> i128 {
    let trimmed = value.trim();
    let (negative, rest) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return 0;
    }
    let magnitude = digits.parse::<i128>().unwrap_or(i128::MAX);
    if negative { -magnitude } else { magnitude }
}

pub(super) fn numeric_at_least(value: &str, base: i64) -> bool {
    numeric_prefix(value) >= i128::from(base)
}

pub(super) fn numeric_positive(value: &str) -> bool {
    numeric_prefix(value) > 0
}

/// Resolve every `[AssetData(<guid>) Text]` placeholder in `text` by
/// `TEXTFORID` lookup, preserving surrounding text. Returns the result and the
/// number of substituted placeholders. Unclosed markers are left literal.
pub(super) fn resolve_asset_data_placeholders(
    text: &str,
    dictionary: &GameTextDictionary,
) -> (String, usize) {
    const PREFIX: &str = "[AssetData(";
    const SUFFIX: &str = ") Text]";
    if !text.contains(PREFIX) {
        return (text.to_owned(), 0);
    }
    let mut output = String::with_capacity(text.len());
    let mut remaining = text;
    let mut resolved = 0;
    while let Some(start) = remaining.find(PREFIX) {
        output.push_str(&remaining[..start]);
        let after = &remaining[start + PREFIX.len()..];
        if let Some(end) = after.find(SUFFIX) {
            let guid = after[..end].trim();
            output.push_str(&dictionary.text_for_id(guid));
            resolved += 1;
            remaining = &after[end + SUFFIX.len()..];
        } else {
            output.push_str(PREFIX);
            remaining = after;
        }
    }
    output.push_str(remaining);
    (output, resolved)
}
