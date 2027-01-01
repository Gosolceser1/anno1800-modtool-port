//! Where Anno 1800 has its presets and levels, and the names of its engine.ini.
//! docs/anno1800/engine/data-loading-speed.md tells how they were found.
use std::path::PathBuf;

use super::{Levels, Setting, names, target};
use crate::program::Program;

pub(super) const DEFAULT: &str = "data/config/engine/enginesettings/default.xml";
pub(super) const EXTENDED: &str = "data/config/engine/enginesettings/extended.xml";
/// The part of engine.ini with `ExtendedCameraDistance`. It reaches the choice between the two files as bit 1 of a
/// flag: 0x140a6fb91, 0x1400e2c9b, 0x141c3f835.
pub(super) const CAMERA: &str = "Gameplay - default values";
pub(super) const FADE: &str = "propfadedistancemultiplier";

/// More steps than the longest preset has.
const MOST_STEPS: usize = 48;

fn number(code: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(code.get(at..at + 4)?.try_into().ok()?))
}

/// 0x140a70580, which reads the levels of a preset. It takes the level in the file or the largest, whichever is less.
pub(super) fn settings(program: &Program) -> Option<Vec<Setting>> {
    let (_, table) = program.located(0x1_40a7_0605, "49 8b bc f5 ?? ?? ?? ?? 48 83 7b 10 00")?;
    let (_, most) = program.located(
        0x1_40a7_06c1,
        "41 0f b6 94 b5 ?? ?? ?? ?? 49 8b 4c 24 40 0f b6 04 31 3a c2 0f 43 c2 88 04 31 48 ff c6 48 83 fe ??",
    )?;
    let largest = program.base + u64::from(number(&most, 5)?);
    let names =
        names(program, program.base + u64::from(number(&table, 4)?), usize::from(most[32]))?;
    let all = names.into_iter().enumerate().map(|(index, name)| {
        let largest = u32::from_le_bytes(program.exactly(largest + 4 * index as u64)?);
        Some(Setting { name, largest: largest.try_into().ok()?, is_own: true })
    });
    all.collect()
}

/// What the case at *at* writes into its preset, which begins as *count* zeros (0x140092240).
fn written(program: &Program, mut at: u64, count: usize) -> Option<Levels> {
    let mut all = vec![0; count];
    let mut is_made = false;
    for _ in 0..MOST_STEPS {
        let code = program.read(at, 10)?;
        at += match code[..] {
            [0xba, ..] => {
                is_made = number(&code, 1)? as usize == count;
                5
            }
            [0xc6, 0, level, ..] => {
                *all.first_mut()? = level;
                3
            }
            [0xc6, 0x40, place, level, ..] => {
                *all.get_mut(usize::from(place))? = level;
                4
            }
            // The last step: FeedbackQualityLevel.
            [0xc7, 0x87, ..] => {
                return is_made.then_some(Levels { all, street_life: number(&code, 6)? });
            }
            // What only finds the preset in memory.
            [0x48, 0x8d, 0x9f, ..] => 7,
            [0x48, 0x8b, 0x5c, 0x24, _, ..] | [0xe8, ..] => 5,
            [0x48, 0x8d, 0x4f, ..] | [0x48, 0x8b, 0x47, ..] => 4,
            [0x48, 0x8b, 0xcb | 0x03, ..] => 3,
            _ => return None,
        };
    }
    None
}

/// 0x140a6ee10, which fills the presets, and which of them 0x140a6f1c0 takes for a new game.
pub(super) fn presets(program: &Program, count: usize) -> Option<(Vec<Levels>, usize)> {
    let (_, usual) =
        program.located(0x1_40a6_f254, "c7 43 3c ?? ?? ?? ?? 8b fd 0f 1f 00 40 84 f6")?;
    let (_, code) = program.located(
        0x1_40a6_ee10,
        "83 fa ?? 0f 87 ?? ?? ?? ?? 57 48 83 ec 20 8b c2 48 8b f9 48 8d 0d ?? ?? ?? ?? 48 89 5c 24 30 \
         8b 94 81 ?? ?? ?? ?? 48 03 d1 ff e2",
    )?;
    let table = program.base + u64::from(number(&code, 34)?);
    let all = (0..=u64::from(code[2])).map(|index| {
        let away = u32::from_le_bytes(program.exactly(table + 4 * index)?);
        written(program, program.base + u64::from(away), count)
    });
    Some((all.collect::<Option<_>>()?, number(&usual, 3)? as usize))
}

/// Their names, from the code that looks for the one in engine.ini (0x140a70370).
pub(super) fn preset_names(program: &Program) -> Option<Vec<String>> {
    let (at, code) = program.located(0x1_40a7_0394, "48 8d 35 ?? ?? ?? ?? 45 33 ff 4c 89 7d d0")?;
    let (_, last) = program.located(0x1_40a7_04ee, "48 83 c6 08 83 ff ?? 73 09")?;
    names(program, target(at, &code, 7)?, usize::from(last[6]))
}

/// The folder of the game below the documents, as the exe names it for engine.ini (0x140a71800).
pub(super) fn folder(program: &Program) -> Option<String> {
    let (at, code) = program.located(0x1_40a7_182f, "48 8d 15 ?? ?? ?? ?? 48 8d 4c 24 68")?;
    program.wide_text(target(at, &code, 7)?)
}

/// `Anno 1800/config/engine.ini`, put together from the names in the exe (0x140a71800).
pub(super) fn file(program: &Program) -> Option<PathBuf> {
    let name = |at, code: &str, end| {
        let (at, code) = program.located(at, code)?;
        program.wide_text(target(at, &code, end)?)
    };
    let folder = folder(program)?;
    let config = name(0x1_40a7_181d, "48 8d 15 ?? ?? ?? ?? 48 8d 4c 24 48", 7)?;
    let file = name(0x1_40a7_18dd, "41 b8 0a 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8b cf", 13)?;
    Some([folder, config, file].iter().collect())
}
