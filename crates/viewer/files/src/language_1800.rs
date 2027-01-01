//! In which language Anno 1800 has its texts: the names of its languages, the file of each, and what stands in for a
//! text that is missing. PROVEN; docs/anno1800/engine/data-loading-speed.md, "text language", tells how it was found.
//!
//! What a player picks in the menu of the game is kept in accountdata.a7s, which is not read here: OPEN. So is what a
//! store says (0x1402289f7). Without both the game takes `TextLanguage` of its engine.ini (0x1402288d4).
use crate::language::{Languages, around, names, target};
use crate::program::Program;

/// `if id > last: that of the object`, twice; `lea r8, [table]`; `mov r8, [r8+rax*8]`
const TABLE: (u64, &str) = (
    0x1_4402_956F,
    "66 41 83 f8 ?? 76 15 44 0f b7 41 20 66 41 83 f8 ?? 76 09 4c 8d 05 ?? ?? ?? ?? eb 0f \
     49 0f bf c0 4c 8d 05 ?? ?? ?? ?? 4d 8b 04 c0",
);
/// `lea rdx, [data/config/gui/texts_%hs.xml]`; `mov rcx, rdi`
const FORM: (u64, &str) = (0x1_4402_959A, "48 8d 15 ?? ?? ?? ?? 48 8b cf");
/// `mov r8d, ebx`; `lea rdx, [TextID %d Added]`
const MISSING: (u64, &str) = (0x1_4402_876B, "44 8b c3 48 8d 15 ?? ?? ?? ??");
/// `lea rdx, [the part of engine.ini]`; `mov rcx, rbx`
const PART: (u64, &str) = (0x1_40A6_FB4E, "48 8d 15 ?? ?? ?? ?? 48 8b cb");
/// `lea r8, [rdi+100h]`; `lea rdx, [TextLanguage]`
const SETTING: (u64, &str) = (0x1_40A6_FB65, "4c 8d 87 00 01 00 00 48 8d 15 ?? ?? ?? ??");
/// `xor edx, edx` before 0x142148b90: a name that is not in the table counts as the first.
const UNKNOWN: (u64, &str) = (0x1_4022_8989, "33 d2 48 8d 4c 24 70 e8");

pub(crate) fn read(program: &Program) -> Option<Languages> {
    let address = |(at, form): (u64, &str), end| {
        let (at, code) = program.located(at, form)?;
        target(at, &code, end)
    };
    program.located(UNKNOWN.0, UNKNOWN.1)?;
    let (at, code) = program.located(TABLE.0, TABLE.1)?;
    Some(Languages {
        names: names(program, target(at, &code, 39)?, code[4])?,
        file: around(&program.wide_text(address(FORM, 7)?)?, "%hs")?,
        // 0x1440285e0: no English.
        missing: Some(around(&program.wide_text(address(MISSING, 10)?)?, "%d")?),
        setting: Some([program.text(address(PART, 7)?)?, program.text(address(SETTING, 14)?)?]),
        account: None,
        speech: None,
    })
}
