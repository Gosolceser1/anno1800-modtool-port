//! The numbers of Anno 1800's cloth (`CClothManager`), each from the instruction that loads it: the step 0x141c850e0,
//! its forces 0x141d86930, its passes 0x141cf0d80 and 0x141c83590, the frame 0x141d863b0, the levels 0x141d88420 and
//! 0x141c7fe80, the shapes 0x141c85842 and 0x141c89181, the simulations that pieces share 0x141e506c5.
//! Docs: ANNO1800-04-RDM-MESH-SKELETON.md, section 8.
use super::{Blowing, Gust, Marks, Rules, Tears};
use crate::game::Which;
use crate::operands::{loads, place, written};
use crate::program::Program;

pub(super) fn read(program: &Program) -> Option<Rules> {
    let one = |address: u64, code: &str| {
        loads(program, address, &format!("{code}????????"), [code.len() / 2 + 4]).map(|own| own[0])
    };
    let double = |address: u64, code: &str| {
        let (at, code) = program.located(address, &format!("{code}????????"))?;
        Some(f64::from_le_bytes(program.exactly(place(at, &code, code.len(), code.len())?)?))
    };
    let whole = |address: u64, code: &str, at: usize| {
        Some(u32::from_le_bytes(written(program, address, code, [at])?[0]))
    };
    // cmp eax, few; jle; add eax, -few
    let (_, few) = program.located(0x1_41C8_569F, "83f8??7e3183c0??")?;
    let (few, less) = (few[2] as i8, few[7] as i8);
    let gust = |[pace, power, beat, beat_power]: [Option<f64>; 4]| {
        Some(Gust { pace: pace?, power: power?, beat: beat?, beat_power: beat_power? })
    };
    // mov eax, [the count]; xor ecx, ecx; cmp eax, seldom; cmovae eax, ecx
    let (_, seldom) = program.located(0x1_41D8_8439, "8b81c800000033c983f8??0f43c1")?;
    let seconds = one(0x1_41D8_6D71, "f30f5905")?;
    Some(Rules {
        which: Which::Anno1800,
        longest: f64::from(whole(0x1_41D8_64A0, "b8????????488bcf443bf8", 1)?) * seconds,
        reset: one(0x1_41C8_52C3, "0f2f05")?,
        slack: one(0x1_41C8_553B, "f3440f103d")?,
        half: one(0x1_41CF_0DF7, "f3440f1005")?,
        ease: one(0x1_41C8_35C0, "f30f1005")?,
        ease_rate: one(0x1_41C8_35B8, "f30f590d")?,
        blowing: Blowing {
            drift: one(0x1_41D8_6D85, "f30f5935")?,
            wide: [one(0x1_41D8_6D90, "f30f5e05")?, one(0x1_41D8_6DAF, "f30f5e05")?],
            scale: one(0x1_41D8_6A59, "f3440f103d")?,
            gust: gust([
                one(0x1_41D8_6E55, "f30f590d"),
                one(0x1_41D8_6E6D, "f30f100d"),
                one(0x1_41D8_6E7D, "f3440f591d"),
                one(0x1_41D8_6E99, "f30f100d"),
            ])?,
            share: one(0x1_41D8_6EB7, "f30f5935")?,
        },
        own: (
            one(0x1_41D8_6C03, "f30f1025")?,
            gust([
                one(0x1_41D8_6BC9, "f30f5905"),
                one(0x1_41D8_6BD6, "f30f100d"),
                one(0x1_41D8_6BE3, "f30f5935"),
                one(0x1_41D8_6BF6, "f30f100d"),
            ])?,
        ),
        fades: [one(0x1_41D8_6F7C, "f3440f5c2d")?, one(0x1_41D8_6F95, "f3440f5e2d")?],
        faded: one(0x1_41D8_6F1E, "f30f1025")?,
        passes: [
            double(0x1_41C8_5661, "f20f1005")?,
            double(0x1_41C8_5672, "f20f5905")?,
            double(0x1_41C8_5692, "f20f5c05")?,
        ],
        few: [i64::from(few).min(-i64::from(less)), 0],
        counts_more: 1,
        edges: [one(0x1_41C7_FEF9, "f30f1035")?, one(0x1_41C7_FEEC, "f30f1005")?],
        finest: one(0x1_41D8_849E, "f3440f100d")? as usize,
        seldom: usize::from(seldom[10]),
        away: [one(0x1_41D8_8483, "f30f103d")?, one(0x1_41D8_8490, "f3440f1005")?],
        most: whole(0x1_41D8_65A5, "81fe????????7636", 2)? as usize,
        margin: [one(0x1_41C8_5866, "f30f100d")?, one(0x1_41C8_584A, "f30f1005")?],
        clear: one(0x1_41C8_9181, "f3440f1035")?,
        // mov dword ptr [rsi+48h], shared
        shared: whole(0x1_41E5_06C5, "c74648????????488bc64883c450", 3)? as usize,
        tears: tears(program)?,
        marks: Marks::read_1800(program)?,
        own_until: own_until(program)?,
    })
}

/// How damage frees a pin: 0x141c8545f to 0x141c85481, its number `shr 7` of the flags of its vertex; and the number of
/// the middle of an edge, 0x141c85b0f to 0x141c85b22.
fn tears(program: &Program) -> Option<Tears> {
    let code = "f30f1015????????f30f101d????????908b0c914c8b8308010000418b0489c1e8073883ab000000772b";
    let [grows, adds] = loads(program, 0x1_41C8_545F, code, [8, 16])?;
    let code = "c1e807b9????????0fb6c003c03bc10f42c8c1e107";
    let most = u32::from_le_bytes(written(program, 0x1_41C8_5B0F, code, [4])?[0]);
    Some(Tears { grows, adds, most })
}

/// cmp al, that; jbe; and dl, 0FEh: above it the bit goes that lets a cloth blow by itself.
fn own_until(program: &Program) -> Option<u8> {
    let (_, code) = program.located(0x1_41C9_11C2, "3c??760980e2fe8893b0000000")?;
    Some(code[1])
}
