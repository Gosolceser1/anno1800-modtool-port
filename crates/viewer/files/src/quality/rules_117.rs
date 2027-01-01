//! Where Anno 117 has its presets and levels, and the names of its engine.ini.
//! docs/anno117/engine/data-loading-speed.md tells how they were found.
use std::path::PathBuf;

use super::{Levels, Setting, names, target};
use crate::program::Program;

pub(super) const DEFAULT: &str = "data/base/config/engine/enginesettings/default.xml";
pub(super) const EXTENDED: &str = "data/base/config/engine/enginesettings/extended.xml";
/// The part of engine.ini with `ExtendedCameraDistance`.
pub(super) const CAMERA: &str = "RenderEngine";
pub(super) const FADE: &str = "fadedistancemultiplier";

/// A preset in the memory of the game has 28 bytes: a byte for each level, and FeedbackQualityLevel at 0x18.
const PRESET: usize = 0x1c;
const STREET: usize = 0x18;
/// The code that writes a preset has its address 2 bytes behind the start.
const BEHIND: i64 = 2;
/// More steps than the longest preset has.
const MOST_STEPS: usize = 16;

/// 0x143213b70, which reads the player's own levels: names, largest levels, and which of them it asks for.
pub(super) fn settings(program: &Program) -> Option<Vec<Setting>> {
    let find = |at, code: &str| program.located(at, code);
    let (at, code) =
        find(0x1_4321_3ba1, "48 8d 35 ?? ?? ?? ?? 48 89 7c 24 ?? 48 8d bd d4 00 00 00")?;
    let largest = target(at, &code, 7)?; // lea rsi
    let (at, code) = find(
        0x1_4321_3bb9,
        "4c 8d 35 ?? ?? ?? ?? 8d 43 ?? 83 f8 05 76 28 f7 c3 f0 ff ff ff 75 20 83 fb ?? 74",
    )?;
    let count = usize::from((code[9] as i8).unsigned_abs()); // lea eax, [rbx - 10]
    let without = usize::from(code[25]); // cmp ebx, 6
    // The value of the file or the largest, whichever is less.
    find(
        0x1_4321_3be3,
        "0f b6 0e 0f b6 07 3a c8 0f 42 c1 88 07 ff c3 48 ff c7 49 83 c6 08 48 83 c6 04",
    )?;
    let names = names(program, target(at, &code, 7)?, count)?;
    let all = names.into_iter().enumerate().map(|(index, name)| {
        let largest = u32::from_le_bytes(program.exactly(largest + 4 * index as u64)?);
        Some(Setting { name, largest: largest.try_into().ok()?, is_own: index != without })
    });
    all.collect()
}

/// The bytes that the case at *at* writes into a preset. edi is 0.
fn written(program: &Program, mut at: u64) -> Option<[u8; PRESET]> {
    let mut found = [None; PRESET];
    for _ in 0..MOST_STEPS {
        let code = program.read(at, 10)?;
        let mut put = |place: u8, bytes: &[u8]| {
            let first = usize::try_from(i64::from(place as i8) + BEHIND).ok()?;
            for (own, byte) in found.get_mut(first..first + bytes.len())?.iter_mut().zip(bytes) {
                *own = Some(*byte);
            }
            Some(())
        };
        let size = match code[..] {
            [0xc7, 0x42, 8, ..] => {
                // Here the cases come together. What none of them wrote is not a level.
                let is_whole = found[..10].iter().chain(&found[STREET..]).all(Option::is_some);
                return is_whole.then(|| found.map(Option::unwrap_or_default));
            }
            [0xc7, 0x42, place, ..] => put(place, &code[3..7]).map(|()| 7),
            [0x66, 0xc7, 0x42, place, ..] => put(place, &code[4..6]).map(|()| 6),
            [0x66, 0x89, 0x7a, place, ..] => put(place, &[0; 2]).map(|()| 4),
            [0x89, 0x7a, place, ..] => put(place, &[0; 4]).map(|()| 3),
            [0xeb, away, ..] => Some(2 + i64::from(away as i8)),
            [0xe9, a, b, c, d, ..] => Some(5 + i64::from(i32::from_le_bytes([a, b, c, d]))),
            _ => None,
        }?;
        at = at.checked_add_signed(size)?;
    }
    None
}

/// 0x14ecbea40, which fills the presets, and which of them it takes for a new game.
pub(super) fn presets(program: &Program, count: usize) -> Option<(Vec<Levels>, usize)> {
    let find = |at, code: &str| program.located(at, code);
    find(0x1_4ecb_ea4a, "c7 81 08 04 00 00 ?? ?? ?? ?? 31 ff 66 c7 02 00 00")?; // edi = 0
    let (_, usual) = find(0x1_4ecb_eab6, "45 84 c9 75 07 c7 42 3c ?? ?? ?? ?? 41 89 f8")?;
    let (_, code) = find(
        0x1_4ecb_ead5,
        "41 83 f8 ?? 0f 84 ?? ?? ?? ?? 49 63 c0 41 8b 8c 82 ?? ?? ?? ?? 4c 01 d1 ff e1",
    )?;
    let table = program.base + u64::from(u32::from_le_bytes(code[17..21].try_into().ok()?));
    let all = (0..=u64::from(code[3])).map(|index| {
        let away = u32::from_le_bytes(program.exactly(table + 4 * index)?);
        let own = written(program, program.base + u64::from(away))?;
        let street_life = u32::from_le_bytes(own[STREET..].try_into().ok()?);
        Some(Levels { all: own.get(..count)?.to_vec(), street_life })
    });
    Some((all.collect::<Option<_>>()?, u32::from_le_bytes(usual[8..12].try_into().ok()?) as usize))
}

/// Their names, from the code that looks for the one in engine.ini.
pub(super) fn preset_names(program: &Program) -> Option<Vec<String>> {
    let (at, code) =
        program.located(0x1_4321_2eb7, "48 8d 3d ?? ?? ?? ?? 83 f8 ?? 77 06 48 8b 14 c7")?;
    names(program, target(at, &code, 7)?, usize::from(code[9]) + 1)
}

/// `Anno 117 - Pax Romana/config/engine.ini`, put together from the names in the exe.
pub(super) fn file(program: &Program) -> Option<PathBuf> {
    let place = |at, code: &str| {
        let (at, code) = program.located(at, code)?;
        target(at, &code, 13)
    };
    let folder =
        program.text(place(0x1_42e1_13bc, "41 b8 15 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8b cf")?)?;
    let config = program
        .wide_text(place(0x1_4ecd_0f15, "41 b8 06 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4d ef")?)?;
    let name = program
        .wide_text(place(0x1_4ecd_0eed, "41 b8 0a 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4d 0f")?)?;
    Some([folder, config, name].iter().collect())
}
