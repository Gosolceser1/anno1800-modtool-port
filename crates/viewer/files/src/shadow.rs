//! What each game says about the shadow of its sun: the twin of app/shadow_rules.py. Every number is read from the
//! shaders and the exe of the installation, for each game from its own places; one that is missing leaves no rules.
use crate::game::{Game, Which};
use crate::operands::place;
use crate::program::Program;

const SHADOW_CODE: &str = "data/shaders/include/functions_shadow.fxh";
const MAP_CODE: &str = "data/shaders/fx/shadow.fx";
const DEFINES: &str = "data/shaders/include/defines.fxh";

/// The code of Anno1800.exe that makes its rows (0x141ea0830): it multiplies each number by the size of a texel of the
/// map, x in xmm2 and y in xmm3, and stores it at rbx + field. The 8th byte of a row and what follows stay 0.
const MAKES_1800: (u64, &str) =
    (0x141EA08BD, "0f28ca f30f590d???????? 0f5bc0 f30f114b78 f30f5ed8 0f28c3 0f28cb");
const LENGTH_1800: usize = 0x2D0;
const FIRST_FIELD_1800: u32 = 0x78;

/// The code of Anno117.exe that writes its rows number by number (cShadowSampleOffsets).
const WRITES_117: (u64, &str) = (0x1425E5357, "c78398000000???????? 4533c0 4c8983a0000000");
const LENGTH_117: usize = 0x1C3;
const FIRST_FIELD_117: u32 = 0x98; // of the block that it writes into
const ROWS: u32 = 16; // of both games, as many as their code writes
const ROW_BYTES: u32 = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowRules {
    /// zBias = the first * (the length of the map's box) ^ the second.
    pub bias: [f64; 2],
    /// How far grazing faces are pushed along the light at most, and by which power. Each effect takes a share of that
    /// (`Shaders::shadow_push`).
    pub slope_scale: f64,
    pub slope_power: f64,
    /// Before and behind the scene.
    pub depth_margin: f64,
    /// How wide a soft edge is, in pixels of the map, and how often it is asked.
    pub softness: f64,
    pub samples: u32,
    /// The places that a soft edge asks after its middle (`cShadowSampleOffsets`), never none.
    pub rows: Vec<[f32; 2]>,
}

impl ShadowRules {
    /// Err: the names of what was not found.
    pub fn read(game: &Game) -> Result<Self, Vec<String>> {
        let words = |name: &str| {
            let bytes = game.bytes(name).unwrap_or_default();
            words(&String::from_utf8_lossy(&bytes))
        };
        let mut missing = Vec::new();
        let mut need = |name: &str, found: Option<f64>| {
            found.unwrap_or_else(|| {
                missing.push(name.to_owned());
                0.0 // never used: with something missing there are no rules
            })
        };
        let (shadow, defines) = (words(SHADOW_CODE), words(DEFINES));
        let bias = find(&shadow, "zBias = # * AbsPow ( avgLength , # / # )");
        let bias_at = |at: usize| bias.as_ref().map(|own| own[at]);
        let slope_power = match game.which {
            Which::Anno1800 => find(&shadow, "pow ( slopeScale , # ) * maxScaling"),
            Which::Anno117 => find(&shadow, "Pow# ( slopeScale ) * maxScaling"),
        };
        let first = |found: Option<Vec<f64>>| found.map(|own| own[0]);
        let found = Self {
            bias: [
                need("ShadowBiasScale", bias_at(0)),
                need("ShadowBiasPower", bias_at(1)) / need("ShadowBiasRoot", bias_at(2)),
            ],
            slope_scale: need("ShadowSlopeScale", first(find(&shadow, "maxScaling = #"))),
            slope_power: need("ShadowSlopePower", first(slope_power)),
            depth_margin: need(
                "ShadowDepthMargin",
                first(find(&words(MAP_CODE), "float zOffset = #")),
            ),
            softness: need(
                "BRDF_SHADOW_RADIUS",
                first(find(&defines, "define BRDF_SHADOW_RADIUS #")),
            ),
            samples: need(
                "BRDF_SHADOW_SAMPLES",
                first(find(&defines, "define BRDF_SHADOW_SAMPLES #")),
            ) as u32,
            rows: rows(game).unwrap_or_default(),
        };
        if found.rows.is_empty() {
            missing.push("cShadowSampleOffsets".to_owned());
        }
        if missing.is_empty() { Ok(found) } else { Err(missing) }
    }
}

fn rows(game: &Game) -> Option<Vec<[f32; 2]>> {
    let program = Program::open(&game.exe()).ok()?;
    match game.which {
        Which::Anno1800 => {
            let (at, _) = program.located(MAKES_1800.0, MAKES_1800.1)?;
            let number = |place| program.exactly(place).map(f32::from_le_bytes);
            made(at, &program.read(at, LENGTH_1800)?, number)
        }
        Which::Anno117 => {
            let (at, _) = program.located(WRITES_117.0, WRITES_117.1)?;
            written(&program.read(at, LENGTH_117)?)
        }
    }
}

/// The rows that *code* at *start* makes. *number*: what the exe has at an address. None: an instruction that is not
/// known here, or not all of the rows.
fn made(start: u64, code: &[u8], number: impl Fn(u64) -> Option<f32>) -> Option<Vec<[f32; 2]>> {
    const X: usize = 2;
    const Y: usize = 3;
    // Whose size a register has, and its number; None: a number of something else.
    let mut registers = [None, None, Some((X, 1.0)), Some((Y, 1.0))];
    let mut found = std::collections::HashMap::new();
    let end = FIRST_FIELD_1800 + ROW_BYTES * (ROWS - 1) + 4;
    let mut at = 0;
    while !found.contains_key(&end) {
        let own = code.get(at..)?;
        let register = |byte: usize| usize::from(own[byte] >> 3 & 7);
        at += match *own.get(..8)? {
            [0x0F, 0x28, form, ..] if form >= 0xC0 => {
                *registers.get_mut(register(2))? = *registers.get(usize::from(form & 7))?; // movaps
                3
            }
            [0xF3, 0x0F, 0x59, form, ..] if form & 0xC7 == 5 => {
                let own = registers.get_mut(register(3))?; // mulss, [rip + distance]
                let factor = number(place(start + at as u64, &code[at..], 8, 8)?)?;
                *own = own.map(|(size, own)| (size, own * factor));
                8
            }
            [0xF3, 0x0F, 0x11, form, near, ..] if form & 0xC7 == 0x43 => {
                found.insert(u32::from(near), (*registers.get(register(3))?)?); // movss [rbx + near]
                5
            }
            [0xF3, 0x0F, 0x11, form, a, b, c, d] if form & 0xC7 == 0x83 => {
                found.insert(u32::from_le_bytes([a, b, c, d]), (*registers.get(register(3))?)?);
                8
            }
            [0xF3, 0x0F, 0x5E, 0xD8, ..] => 4, // divss xmm3, xmm0: now it has the size
            [0x0F, 0x5B, 0xC0, ..] | [0x48, 0x8B, 0xC6, ..] => 3,
            [0x0F, 0x57, form, ..] if form >= 0xC0 => {
                *registers.get_mut(register(2))? = None; // xorps
                3
            }
            [0x4C, 0x89, 0x93, ..] => 7, // the zeros behind a row
            [0x48, 0xBE, ..] => 10,
            _ => return None,
        };
    }
    let own =
        |field: u32, size: usize| found.get(&field).filter(|own| own.0 == size).map(|own| own.1);
    (0..ROWS)
        .map(|row| FIRST_FIELD_1800 + ROW_BYTES * row)
        .map(|field| Some([own(field, X)?, own(field + 4, Y)?]))
        .collect()
}

/// The rows that *code* writes: mov dword or qword [rbx + field], number.
fn written(code: &[u8]) -> Option<Vec<[f32; 2]>> {
    let mut found = std::collections::HashMap::new();
    let mut at = 0;
    while let Some(own) = code.get(at..at + 10) {
        if own.starts_with(&[0xC7, 0x83]) && own[4..6] == [0, 0] {
            let field = u32::from_le_bytes([own[2], own[3], own[4], own[5]]);
            found.insert(field, f32::from_le_bytes([own[6], own[7], own[8], own[9]]));
            at += own.len();
        } else {
            at += 1;
        }
    }
    (0..ROWS)
        .map(|row| {
            let field = FIRST_FIELD_117 + ROW_BYTES * row;
            Some([*found.get(&field)?, *found.get(&(field + 4))?])
        })
        .collect()
}

/// The words, numbers and signs of a shader, without its remarks.
pub(crate) fn words(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut left = text;
    while let Some(first) = left.chars().next() {
        let taken = if left.starts_with("//") {
            left.find('\n').unwrap_or(left.len())
        } else if left.starts_with("/*") {
            left.find("*/").map_or(left.len(), |end| end + 2)
        } else if first.is_ascii_digit()
            || (first == '.' && left[1..].starts_with(|own: char| own.is_ascii_digit()))
        {
            left.find(|own: char| !own.is_ascii_alphanumeric() && own != '.').unwrap_or(left.len())
        } else if first.is_ascii_alphabetic() || first == '_' {
            left.find(|own: char| !own.is_ascii_alphanumeric() && own != '_').unwrap_or(left.len())
        } else {
            first.len_utf8()
        };
        let own = &left[..taken];
        if !first.is_whitespace() && !own.starts_with("//") && !own.starts_with("/*") {
            found.push(own.to_owned());
        }
        left = &left[taken..];
    }
    found
}

fn number(word: &str) -> Option<f64> {
    word.trim_end_matches(['f', 'F', 'u']).parse().ok().filter(|own: &f64| own.is_finite())
}

/// The numbers at the `#` of *pattern*, where it first fits; `Pow#` is a word that ends in one.
pub(crate) fn find(words: &[String], pattern: &str) -> Option<Vec<f64>> {
    let pattern: Vec<&str> = pattern.split(' ').collect();
    words.windows(pattern.len()).find_map(|own| {
        let mut found = Vec::new();
        for (word, wanted) in own.iter().zip(&pattern) {
            match wanted.strip_suffix('#') {
                Some(before) => found.push(number(word.strip_prefix(before)?)?),
                None if word == wanted => {}
                None => return None,
            }
        }
        Some(found)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_found_whatever_stands_between_them() {
        let own = words(
            "// zBias = 9.0f * no\nzBias = 0.5f*AbsPow(avgLength, 2.0f /4.0);/* x */ a = Pow3(slopeScale) * maxScaling;",
        );
        let found = find(&own, "zBias = # * AbsPow ( avgLength , # / # )");
        assert_eq!(found, Some(vec![0.5, 2.0, 4.0]));
        assert_eq!(find(&own, "Pow# ( slopeScale ) * maxScaling"), Some(vec![3.0]));
        assert_eq!(find(&own, "maxScaling = #"), None);
    }

    #[test]
    fn rows_are_what_the_code_writes() {
        let mut code = vec![0x90];
        for row in 0..ROWS {
            for (part, value) in [(0, row as f32), (4, -1.0)] {
                code.extend([0xC7, 0x83]);
                code.extend((FIRST_FIELD_117 + ROW_BYTES * row + part).to_le_bytes());
                code.extend(value.to_le_bytes());
            }
        }
        assert_eq!(written(&code).unwrap()[3], [3.0, -1.0]);
        code.truncate(code.len() - 10);
        assert_eq!(written(&code), None);
    }
}
