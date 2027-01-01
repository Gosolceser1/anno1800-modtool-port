//! Where Anno1800.exe has the numbers of its shade in corners: the twin of app/ambient_occlusion_1800.py. The settings
//! are those of the constructor 0x141c34cd0, the counts those of 0x14f8db900 for the level of Lighting.
//! The instructions are short and alike, so nobody looks for them alone: `PLACES` has longer pieces of the code around
//! them, which are there once, and in another build all near one has moved as far as that.
use crate::game::{Game, Which};
use crate::occlusion::{Counts, Dice, InCode, Occlusion, Rule, lighting, turns, view_distance};
use crate::operands::{float, pointed, written};
use crate::program::Program;
use crate::shaders::prop_types;

const SETTINGS: &str = "data/config/engine/enginesettings/default.xml";

/// Pieces of the code that are there once; what the instructions near them hold is left open.
const PLACES: [(u64, &str); 8] = [
    (0x1_40A6_F0A8, "?? c7 87 e0 00 00 00 04 00 00 00 48 83 c4 20 5f"),
    (
        0x1_41DC_3DC9,
        "8b e9 0f 29 78 d8 b9 ?? ?? ?? ?? 44 0f 29 40 c8 44 0f 29 48 b8 44 0f 29 50 a8 e8",
    ),
    (
        0x1_443F_7AAC,
        "48 83 ec 28 e8 ?? ?? ?? ?? 69 48 28 ?? ?? ?? ?? 81 c1 ?? ?? ?? ?? 89 48 28 c1 e9 ?? 81 e1",
    ),
    (
        0x1_41C3_4E8D,
        "c7 87 28 01 00 00 ?? ?? ?? ?? c7 87 2c 01 00 00 ?? ?? ?? ?? c7 87 30 01 00 00 ?? ?? ?? ?? c7 87 34",
    ),
    (0x1_40B5_0F7D, "c7 43 50 ?? ?? ?? ?? c7 43 54 ?? ?? ?? ?? c7 43 58 ?? ?? ?? ?? 48 c7 43 5c"),
    (
        0x1_41DC_4253,
        "f3 0f 10 2d ?? ?? ?? ?? 0f 57 c0 f3 0f 10 25 ?? ?? ?? ?? 0f 28 ce f3 44 0f 10 0d ?? ?? ?? ?? 45 0f 57 d2",
    ),
    (
        0x1_4F8D_B96C,
        "66 c7 87 e8 00 00 00 ?? ?? c7 87 54 01 00 00 ?? ?? ?? ?? c7 87 58 01 00 00 ?? ?? ?? ?? c7 87 5c",
    ),
    (0x1_41CA_B920, "0f ba e2 ?? 72 11 83 f9 ?? 74 08 83 c1 ?? 83 f9 ?? 77 04 0f ba e8 08 c3"),
];
const MORE_PLACES: [(u64, &str); 2] = [
    (0x1_41CC_5E80, "81 63 38 ?? ?? ?? ?? eb 16 8b 43 38 4c 8d 44 24 50 25"),
    (0x1_41D8_2C1B, "8d 41 ?? 83 f8 ?? 76 10 8d 41 ?? 83 f8 ?? 76 08 41 8b c0 83 f9 ?? 75 09"),
];
/// How far from such a piece the instructions are that belong to it.
const NEAR: u64 = 0x400;

struct Code<'a> {
    program: &'a Program,
    /// Where the pieces were in the build that was analysed, and where they are.
    places: Vec<(u64, u64)>,
}

impl<'a> Code<'a> {
    fn new(program: &'a Program) -> Self {
        let found = |(at, code): &(u64, &str)| Some((*at, program.located(*at, code)?.0));
        Self { program, places: PLACES.iter().chain(&MORE_PLACES).filter_map(found).collect() }
    }

    /// Where the instruction is that was at *address*.
    fn now(&self, address: u64) -> Option<u64> {
        let (was, is) = self.places.iter().min_by_key(|own| own.0.abs_diff(address))?;
        (was.abs_diff(address) <= NEAR).then(|| address.wrapping_add(is.wrapping_sub(*was)))
    }

    /// Where the instruction ends that was at *address* and begins with *form*, and the N bytes behind that.
    fn after<const N: usize>(&self, address: u64, form: &[u8]) -> Result<(u64, [u8; N]), String> {
        let missing = || format!("the shade in corners: the instruction at {address:#x}");
        let now = self.now(address).ok_or_else(missing)?;
        let code = self.program.read(now, form.len() + N).unwrap_or_default();
        let own =
            code.strip_prefix(form).and_then(|own| own.try_into().ok()).ok_or_else(missing)?;
        Ok((now + (form.len() + N) as u64, own))
    }

    fn whole(&self, address: u64, form: &[u8]) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.after(address, form)?.1))
    }

    fn byte(&self, address: u64, form: &[u8]) -> Result<u8, String> {
        self.after::<1>(address, form).map(|(_, [own])| own)
    }

    fn number(&self, address: u64, form: &[u8]) -> Result<f64, String> {
        Ok(float(self.after(address, form)?.1))
    }

    /// What the load at *address* takes from the memory.
    fn held<const N: usize>(&self, address: u64, form: &[u8]) -> Result<[u8; N], String> {
        let (next, away) = self.after(address, form)?;
        let at = next.checked_add_signed(i32::from_le_bytes(away).into());
        at.and_then(|at| self.program.exactly(at)).ok_or_else(|| format!("what {address:#x} loads"))
    }

    fn loaded(&self, address: u64, form: &[u8]) -> Result<f64, String> {
        self.held(address, form).map(float)
    }
}

/// Err: what was not found.
pub(crate) fn read(game: &Game) -> Result<Occlusion, String> {
    let program = &Program::open(&game.exe())?;
    let code = Code::new(program);
    // mov dword [rdi + field], number
    let setting = |address, field: u8| code.number(address, &[0xC7, 0x87, field, 1, 0, 0]);
    let count = |address, field: u8| code.whole(address, &[0xC7, 0x87, field, 1, 0, 0]);
    let load = |address, register: u8| code.loaded(address, &[0xF3, 0x0F, 0x10, register]);
    let high_load =
        |address, register: u8| code.loaded(address, &[0xF3, 0x44, 0x0F, 0x10, register]);
    let times = |address, register: u8| code.loaded(address, &[0xF3, 0x0F, 0x59, register]);
    let level = code.byte(0x1_40A6_F0A5, &[0xC6, 0x40, 0x0B])?; // that of the preset "ultra high", 0x140a6ee10
    let mut own = Counts {
        is_on: true,
        directions: count(0x1_4F8D_B975, 0x54)?,
        steps: count(0x1_4F8D_B97F, 0x58)?,
        kernel: count(0x1_4F8D_B989, 0x5C)?,
        is_adaptive: code.byte(0x1_4F8D_B993, &[0xC6, 0x87, 0x60, 1, 0, 0])? != 0,
        shrink: 1, // its ambient_ssao.fx has no smaller picture
        radius: None,
    };
    let chosen = lighting(Which::Anno1800);
    if chosen < 2 {
        let of = lower(program, chosen).ok_or("the shade in corners: the lower levels of Lighting");
        own = of?;
    }
    let directions = own.directions;
    let dice = Dice {
        seed: code.whole(0x1_41DC_3DCF, &[0xB9])?,
        rows: code.whole(0x1_41DC_3DFF, &[0xBF])?,
        multiplier: code.whole(0x1_443F_7AB5, &[0x69, 0x48, 0x28])?,
        increment: code.whole(0x1_443F_7ABC, &[0x81, 0xC1])?,
        shift: code.byte(0x1_443F_7AC5, &[0xC1, 0xE9])?.into(),
        mask: code.whole(0x1_443F_7AC8, &[0x81, 0xE1])?,
        range: f64::from_le_bytes(code.held(0x1_41DC_3DF6, &[0xF2, 0x44, 0x0F, 0x10, 0x0D])?),
        two_pi: high_load(0x1_41DC_3E04, 0x15)?,
    };
    Ok(Occlusion {
        is_on: own.is_on,
        radius: setting(0x1_41C3_4E8D, 0x28)?,
        bias: setting(0x1_41C3_4E97, 0x2C)?,
        power: setting(0x1_41C3_4EA1, 0x30)?,
        sharpness: setting(0x1_41C3_4EAB, 0x34)?,
        near_sharpness: code.number(0x1_41C3_4EB5, &[0x48, 0xC7, 0x87, 0x38, 1, 0, 0])?,
        near_depth: 0.0, // the upper half of that store, which is 64 bits wide
        far_depth: setting(0x1_41C3_4EC0, 0x40)?,
        small_scale: setting(0x1_41C3_4ECA, 0x44)?,
        large_scale: setting(0x1_41C3_4ED4, 0x48)?,
        foreground: setting(0x1_41C3_4EDE, 0x4C)?,
        background: setting(0x1_41C3_4EE8, 0x50)?,
        nearest: code.number(0x1_40B5_0F7D, &[0xC7, 0x43, 0x50])?,
        farthest: view_distance(game, SETTINGS, Some(level))?,
        code: InCode {
            one: load(0x1_41DC_4142, 0x35)?,
            four: load(0x1_41DC_4253, 0x2D)?,
            minus_one: load(0x1_41DC_425E, 0x25)?,
            epsilon: high_load(0x1_41DC_4269, 0x0D)?,
            half: load(0x1_41DC_4276, 0x3D)?,
            minus_two: times(0x1_41DC_4318, 0x0D)?,
            radius_scale: times(0x1_41DC_4347, 0x05)?,
            fifth: high_load(0x1_41DC_4375, 0x05)?,
            two_fifths: times(0x1_41DC_43DF, 0x05)?,
            power_max: load(0x1_41DC_440D, 0x0D)?,
            near_depth_scale: times(0x1_41DC_4494, 0x15)?,
            large_factor: load(0x1_41DC_4529, 0x15)?,
        },
        directions,
        steps: own.steps,
        kernel: own.kernel,
        is_adaptive: own.is_adaptive,
        shrink: own.shrink,
        turns: turns(&dice, directions),
    })
}

/// The two lower levels of Lighting; the lowest only switches it off (+0x124). The counts are scrambled in the exe:
/// `mov ecx, [rip+d]; xor ecx, key`.
fn lower(program: &Program, level: usize) -> Option<Counts> {
    let count = |address, field: &str| {
        let form = format!("8b0d????????81f1????????898f{field}010000");
        let (at, code) = program.located(address, &form)?;
        let key = u32::from_le_bytes(code[8..12].try_into().ok()?);
        Some(u32::from_le_bytes(pointed(program, at, &code, 6, 6)?) ^ key)
    };
    let off = "66c787e80000000000c687ea000000??41c601??668b0d";
    let [adaptive] = written(program, 0x1_4F8D_BA15, "c68760010000??eb1466c7", [6])?;
    Some(Counts {
        is_on: level > 0 || written(program, 0x1_4F8D_BA1E, off, [19])?[0][0] != 0,
        directions: count(0x1_4F8D_B9DF, "54")?,
        steps: count(0x1_4F8D_B9F1, "58")?,
        kernel: count(0x1_4F8D_BA03, "5c")?,
        is_adaptive: adaptive[0] != 0,
        shrink: 1,
        radius: None,
    })
}

const PROP_NORMALS: &str = "data/shaders/fx/prop_simple_pbr.fx";

/// Who takes part. The models are those of the category function 0x141cab7b0, the props those of 0x141d82b70: two runs
/// of types and a single one.
pub(crate) fn rule(game: &Game) -> Result<Rule, String> {
    let program = &Program::open(&game.exe())?;
    let code = Code::new(program);
    let least = |address, form: &[u8]| {
        code.byte(address, form).map(|own| u32::from((own as i8).unsigned_abs()))
    };
    let byte = |address, form: &[u8]| code.byte(address, form).map(u32::from);
    let first = least(0x1_41CA_B92B, &[0x83, 0xC1])?; // add ecx, -18
    let mut models: std::collections::BTreeSet<u32> =
        (first..=first + byte(0x1_41CA_B92E, &[0x83, 0xF9])?).collect();
    models.insert(byte(0x1_41CA_B926, &[0x83, 0xF9])?);
    let mut types = Vec::new();
    for (start, count) in [(0x1_41D8_2C1B, 0x1_41D8_2C1E), (0x1_41D8_2C23, 0x1_41D8_2C26)] {
        let first = least(start, &[0x8D, 0x41])?; // lea eax, [rcx - 1]
        types.extend(first..=first + byte(count, &[0x83, 0xF8])?);
    }
    types.push(byte(0x1_41D8_2C2E, &[0x83, 0xF9])?);
    let names = prop_types(program).ok_or("the names of the types of props")?;
    let name = |own: u32| {
        names
            .get(own as usize)
            .map(|own| own.to_lowercase())
            .ok_or_else(|| format!("prop type {own}"))
    };
    let bit = byte(0x1_41CA_B920, &[0x0F, 0xBA, 0xE2])?;
    let kept = code.whole(0x1_41CC_5E80, &[0x81, 0x63, 0x38])?;
    Ok(Rule::Anno1800 {
        models,
        props: types.into_iter().map(name).collect::<Result<_, _>>()?,
        skip: 1_u32.checked_shl(bit).unwrap_or(0) & kept,
        limit: limit(&String::from_utf8_lossy(&game.bytes(PROP_NORMALS)?))
            .ok_or("the alpha limit of the props' normals")?,
    })
}

/// The number in `psPropNormalsDepth(...) { ... clip(alphaSample - 0.5) ... }`.
fn limit(code: &str) -> Option<f64> {
    let tight: String = code.split_once("psPropNormalsDepth(")?.1.split_whitespace().collect();
    let own = tight.split_once("clip(alphaSample-")?.1;
    own.split(')').next()?.trim_end_matches('f').parse().ok()
}
