//! The numbers of Anno 117's cloth, each from the instruction that loads it (addresses of the analysed build): the
//! step 0x14230fae0, its forces 0x1425322c0, the frame 0x14acd624c, the levels 0x14acf7278 and 0x14230bdc0, the
//! shapes 0x14231190c and 0x142314d91, the simulations that pieces share 0x14acbb891.
use super::{Blowing, Gust, Marks, Rules, Tears};
use crate::game::Which;
use crate::operands::{loads, place, written};
use crate::program::Program;

const ANY: &str = "????????";

pub(super) fn read(program: &Program) -> Option<Rules> {
    let whole = |address: u64, code: &str, at: usize| {
        Some(u32::from_le_bytes(written(program, address, code, [at])?[0]))
    };
    let [half] = loads(program, 0x1_4231_0C55, &format!("c578294888c57829642470c57a1025{ANY}4532ff"), [19])?;
    let code = format!("c5fa1083cc00000049c1e6054c03b350010000c5f82f05{ANY}488b3cc8");
    let [reset] = loads(program, 0x1_4231_0DFE, &code, [27])?;
    let code = format!("c578297c2440c57a103d{ANY}4c8bf1488bb310010000458bfc438b04be4b8d2c7f");
    let [slack] = loads(program, 0x1_4231_1050, &code, [14])?;
    let code = format!("c5f2590d{ANY}c5fa1005{ANY}e8{ANY}4531c0c5f828e0443903764c4c8b0f488b9610010000");
    let [ease_rate, ease] = loads(program, 0x1_4A44_4EA8, &code, [8, 16])?;
    let code = format!(
        "8b83c8000000c5fa1005{ANY}c59a59b718020000c5f057c9c4e1f22ac8c4c1725ccee8{ANY}488b8bd8000000498bec488b83e0000000\
         c5fa100d{ANY}"
    );
    let [growth, margin] = loads(program, 0x1_4231_190C, &code, [14, 66])?;
    let code = format!("c57a105c2430c578296c2450c57a102d{ANY}6666660f1f840000000000c5fa1003");
    let [clear] = loads(program, 0x1_4231_4D91, &code, [20])?;
    let code = format!("c5f829b424f0000000c5fa1035{ANY}c5f829bc24e0000000c5fa103d{ANY}c578298424d0000000c57a1005{ANY}\
         c578298c24c0000000c578299424b0000000c57a1015{ANY}");
    let [near, span, finest] = loads(program, 0x1_4ACF_7278, &code, [34, 51, 77])?;
    let code = format!("c5f057c9c5f22ac9c5fa1005{ANY}e8{ANY}c5fa100d{ANY}c5f25ef0");
    let [shorter, longest_edge] = loads(program, 0x1_4230_BDC0, &code, [16, 29])?;
    let frame = whole(0x1_4ACD_624C, &format!("c78520020000{ANY}4889e9e8{ANY}"), 6)?;
    let shared = whole(0x1_4ACB_B891, &format!("48893d{ANY}c787c0000000{ANY}4c89a7c0010000"), 13)?;
    // mov eax, [the count]; inc eax; mov [the count], eax; cmp eax, seldom; jb
    let code = "8b81280200004531edffc04989cf89812802000083f8??7207";
    let (_, seldom) = program.located(0x1_4ACF_722F, code)?;
    let (passes, few) = passes(program)?;
    let (own, seconds) = own_wind(program)?;
    let (fades, faded) = fades(program)?;
    Some(Rules {
        which: Which::Anno117,
        longest: f64::from(frame) * seconds,
        reset,
        slack,
        half,
        ease,
        ease_rate,
        blowing: blowing(program)?,
        own,
        fades,
        faded,
        passes,
        few,
        counts_more: 0,
        edges: [longest_edge, shorter],
        finest: finest as usize,
        seldom: usize::from(seldom[22]),
        away: [near, span],
        most: whole(0x1_4ACD_6350, "c5f82874247081fe????????7636488b8df0010000", 8)? as usize,
        margin: [margin, growth],
        clear,
        shared: shared as usize,
        tears: tears(program)?,
        marks: Marks::read_117(program)?,
        own_until: own_until(program)?,
    })
}

/// cmp cl, that; jbe; btr edx, 19h: above it the bit goes that lets a cloth blow by itself.
fn own_until(program: &Program) -> Option<u8> {
    let (_, code) = program.located(0x1_4231_C925, "80f9??760a0fbaf219899308010000")?;
    Some(code[2])
}

/// How damage frees a pin: 0x142310fbe to 0x142310fec, its number `shr 7` of the flags of its vertex; and the number of
/// the middle of an edge, 0x142312055 to 0x142312070.
fn tears(program: &Program) -> Option<Tears> {
    let code = format!("c5fa101d{ANY}c5fa1025{ANY}0f1f80000000008b0c914c8b8308010000418b0489c1e8073883ab0000007723");
    let [grows, adds] = loads(program, 0x1_4231_0F99, &code, [8, 16])?;
    let code = format!("418b02c1e8070fb6c8b8{ANY}03c93bc80f42c1c1e007410bc0418901");
    let most = u32::from_le_bytes(written(program, 0x1_4231_2055, &code, [10])?[0]);
    Some(Tears { grows, adds, most })
}

fn passes(program: &Program) -> Option<([f64; 3], [i64; 2])> {
    let code = format!(
        "c5fb1005{ANY}c5f057c9c5f32a8bc8000000e8{ANY}c5fb590d{ANY}c5f35c05{ANY}c4e1fb2cc083f8??7e0cffc885c00f8e{ANY}\
         eb05b8{ANY}448be8"
    );
    let (at, code) = program.located(0x1_4231_113F, &code)?;
    let double = |end: usize| Some(f64::from_le_bytes(program.exactly(place(at, &code, end, end)?)?));
    let least = i32::from_le_bytes(code.get(64..68)?.try_into().ok()?);
    Some(([double(8)?, double(33)?, double(41)?], [i64::from(*code.get(48)?), i64::from(least)]))
}

/// The wind that a cloth makes for itself, and how many seconds a millisecond is there.
fn own_wind(program: &Program) -> Option<((f64, Gust), f64)> {
    let code = format!("c5fa1035{ANY}c4c178297bb8c441782943a8c44178294b98c44178295388c57a1015{ANY}c57829742440");
    let [seconds, strength] = loads(program, 0x1_4253_344C, &code, [8, 40])?;
    let code = format!(
        "c5fa59fec5c25905{ANY}e8{ANY}c5fa100d{ANY}e8{ANY}c5f828f0c5c25905{ANY}e8{ANY}c5fa100d{ANY}e8{ANY}c5ca59c8\
         c4c12a5986d4000000"
    );
    let [pace, power, beat, beat_power] = loads(program, 0x1_4253_3696, &code, [12, 25, 42, 55])?;
    Some(((strength, Gust { pace, power, beat, beat_power }), seconds))
}

fn blowing(program: &Program) -> Option<Blowing> {
    let code = format!(
        "8b412cc4e1fa2ac0c5fa59c6c5fa5935{ANY}c5fa11842408010000c5f25e05{ANY}c5fa58c6e8{ANY}c5f85405{ANY}\
         c4c11a59cdc57a1025{ANY}c4c17259d4c5fa59c2c5fa11842410010000"
    );
    let [drift, x, scale] = loads(program, 0x1_4253_3811, &code, [20, 37, 67])?;
    let code = format!("c5f96ec3c5fa5e05{ANY}c5fa58c6e8{ANY}c4c1782ff8c5f85405{ANY}");
    let [z] = loads(program, 0x1_4253_387E, &code, [12])?;
    let code = format!(
        "c5c25905{ANY}c5ea58d9c5f96eebc5da59d5c5e258e2c5da58c0e8{ANY}c5f85405{ANY}c5fa100d{ANY}e8{ANY}c5f828f0\
         c5c25905{ANY}e8{ANY}c5f85405{ANY}c5fa100d{ANY}e8{ANY}c4c13a5caee8000000c5ca59c8c5f2590d{ANY}c4c17258c6"
    );
    let [pace, power, beat, beat_power, share] = loads(program, 0x1_4253_38DF, &code, [8, 49, 66, 87, 113])?;
    Some(Blowing { drift, wide: [x, z], scale, gust: Gust { pace, power, beat, beat_power }, share })
}

fn fades(program: &Program) -> Option<([f64; 2], f64)> {
    let code = format!("c5825c05{ANY}c5fa5e0d{ANY}c5ba5fc1c4c17a5dd6c58a5ccac5f25905{ANY}c5fa58da");
    let [start, span, faded] = loads(program, 0x1_4253_399D, &code, [8, 16, 37])?;
    Some(([start, span], faded))
}
