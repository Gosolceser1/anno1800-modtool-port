//! How damaged an object looks by the hit points that it lost: a byte of the share that is gone, of which the shader of
//! cloth makes a number. PROVEN, each game on its own.
//!
//! Anno117.exe: `OnHitpointsChanged` (0x143730280) makes the byte, the cloth packs its upper four bits for the card
//! (0x14231c680), and `GetDamage` of cloth.fx divides them by the most there can be. Anno1800.exe: `SetHitpoints`
//! (0x140cf2d00) ends in 0x140cedef0, which makes the byte; the cloth (0x141c90dc0) hands it on as it is, and
//! `GetDamage` of its cloth.fx divides it by a number that stands there.
use crate::game::{Game, Which};
use crate::program::Program;
use crate::shadow::{find, words};

/// 1 - left, `vmulss xmm0, xmm0, [??]`, cut to a whole number.
const LOST_117: (u64, &str) =
    (0x1_4373_0520, "c5 c2 5c c0 c5 fa 59 05 ?? ?? ?? ?? c5 fa 2c d0 48 8b cf e8");
/// `mov edi, ??`: the most.
const MOST_117: (u64, &str) = (0x1_4231_CA0A, "bf ?? ?? ?? ?? 41 0b cf 44 8b f9 8b c1 41 c1 ef 05");
/// `add eax, ??`, not above the most, `shr edi, ??`.
const PACKS_117: (u64, &str) = (
    0x1_4231_CA6A,
    "0f b6 46 28 41 c1 ec 04 83 c0 ?? 44 0b e1 41 c1 ec 04 3b c7 0f 42 f8 c1 ef ??",
);
/// The hit points that it can have, `movss xmm1, [??]` for a whole one, less what is left of them, `mulss xmm1, [??]`,
/// cut to a whole number.
const LOST_1800: (u64, &str) = (
    0x1_40CE_DF14,
    "0f bf 4b 40 f3 0f 10 0d ?? ?? ?? ?? 66 0f 6e d2 66 0f 6e c1 48 8b c8 0f 5b d2 0f 5b c0 \
     f3 0f 5e d0 f3 0f 5c ca f3 0f 59 0d ?? ?? ?? ?? f3 0f 2c d1 e8",
);
/// `movzx eax, [the byte]`, `shl eax, ??`: so high it stands in what the card gets.
const PACKS_1800: (u64, &str) = (0x1_41C9_13EC, "0f b6 47 20 c1 e0 ?? c1 e9 08 0b c8 8b 84 24");
/// There the shader takes it out again.
const SHADER_1800: &str = "data/shaders/fx/cloth.fx";
const SEEN_1800: &str = "return ( ( clothConstant . y > > # ) & 0xff ) / # ;";

/// What the models of Anno 117 do with the byte: `movzx r13d, byte [the record + 28h]`, `shr r13d, ??`. Nothing is
/// added to it, as cloth does.
const MODELS_117: (u64, &str) = (0x1_424B_392E, "44 0f b6 6a 28 41 c1 ed ?? f7 87 88 00 00 00");
/// Where their shader takes it out again.
const MODELS_SHADER_117: &str = "data/shaders/include/functions_model.fxh";
const MODELS_SEEN_117: &str = "damageInt = ( instanceData . Data . y ) & 0x0F ; return saturate ( ( float ) damageInt / # ) ;";

/// The brown dirt on the damaged models of Anno 117 (`cApplyDamageDirt`): the number that `GetDamage` of
/// functions_model.fxh makes of the hit points that are gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stains {
    hurt: Hurt,
    shift: u32,
    most: f64,
}

impl Stains {
    /// None: Anno 1800, whose models were not looked at.
    pub fn read(game: &Game) -> Result<Option<Self>, String> {
        if game.which != Which::Anno117 {
            return Ok(None);
        }
        let hurt = Hurt::read(game)?;
        let program = Program::open(&game.exe())?;
        let shader = words(&String::from_utf8_lossy(&game.bytes(MODELS_SHADER_117)?));
        let own = || {
            let (_, code) = program.located(MODELS_117.0, MODELS_117.1)?;
            let most = *find(&shader, MODELS_SEEN_117)?.first()?;
            Some(Self { hurt, shift: u32::from(*code.get(8)?), most })
        };
        let fits = |own: &Self| own.shift < u8::BITS && own.most > 0.0;
        let own = own().filter(fits);
        own.map(Some).ok_or_else(|| "NOT FOUND: how damage makes models dirty".into())
    }

    /// 0 to 1 for an object that *lost* so much of its hit points.
    pub fn seen(&self, lost: f64) -> f64 {
        (f64::from(self.hurt.byte(lost) >> self.shift) / self.most).min(1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hurt {
    /// The byte of one that has no hit point left.
    all: f32,
    /// What the cloth adds to it, the most it can be then, and how many bits it leaves out.
    adds: u32,
    most: u32,
    shift: u32,
}

impl Hurt {
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let own = match game.which {
            Which::Anno117 => Self::of_117(&program),
            Which::Anno1800 => {
                let shader = words(&String::from_utf8_lossy(&game.bytes(SHADER_1800)?));
                Self::of_1800(&program, &shader)
            }
        };
        let fits = |own: &Self| own.all > 0.0 && own.shift < u32::BITS && own.most >> own.shift > 0;
        own.filter(fits).ok_or_else(|| "NOT FOUND: what damage makes of cloth, in the exe".into())
    }

    fn of_117(program: &Program) -> Option<Self> {
        let (at, code) = program.located(LOST_117.0, LOST_117.1)?;
        let all = number(program, at, &code, 8)?;
        let (_, code) = program.located(MOST_117.0, MOST_117.1)?;
        let most = u32::from_le_bytes(code.get(1..5)?.try_into().ok()?);
        let (_, code) = program.located(PACKS_117.0, PACKS_117.1)?;
        Some(Self { all, adds: u32::from(*code.get(10)?), most, shift: u32::from(*code.get(25)?) })
    }

    fn of_1800(program: &Program, shader: &[String]) -> Option<Self> {
        let (at, code) = program.located(LOST_1800.0, LOST_1800.1)?;
        let (whole, all) = (number(program, at, &code, 8)?, number(program, at, &code, 41)?);
        let (_, code) = program.located(PACKS_1800.0, PACKS_1800.1)?;
        let [stands, most] = find(shader, SEEN_1800)?.try_into().ok()?;
        let fits = whole == 1.0 && stands == f64::from(*code.get(6)?);
        fits.then_some(Self { all, adds: 0, most: most as u32, shift: 0 })
    }

    /// The byte of an object that *lost* so much of its hit points, 0 to 1.
    pub fn byte(&self, lost: f64) -> u8 {
        (lost.clamp(0.0, 1.0) as f32 * self.all) as u8
    }

    /// What the shader of cloth makes of that, 0 to 1.
    pub fn seen(&self, lost: f64) -> f64 {
        let packed = (u32::from(self.byte(lost)) + self.adds).min(self.most) >> self.shift;
        f64::from(packed) / f64::from(self.most >> self.shift)
    }
}

/// The number that an instruction loads: *code* stands at that place of the *program*, and the way to it ends it.
fn number(program: &Program, at: u64, code: &[u8], way: usize) -> Option<f32> {
    let next = at + way as u64 + 4;
    let way = i32::from_le_bytes(code.get(way..way + 4)?.try_into().ok()?);
    Some(f32::from_le_bytes(program.exactly(next.checked_add_signed(way.into())?)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_sail_has_no_damage_and_a_lost_one_all() {
        let new = Hurt { all: 255.0, adds: 7, most: 255, shift: 4 };
        assert_eq!([new.byte(0.0), new.byte(0.5), new.byte(1.0)], [0, 127, 255]);
        assert_eq!([new.seen(0.0), new.seen(8.5 / 255.0), new.seen(1.0)], [0.0, 0.0, 1.0]);
        assert_eq!(new.seen(9.5 / 255.0), 1.0 / 15.0);
        // Anno 1800 leaves nothing of the byte out.
        let old = Hurt { all: 255.0, adds: 0, most: 255, shift: 0 };
        assert_eq!([old.seen(0.0), old.seen(9.5 / 255.0), old.seen(1.0)], [0.0, 9.0 / 255.0, 1.0]);
    }

    #[test]
    fn a_model_gets_dirty_in_sixteen_steps() {
        let hurt = Hurt { all: 255.0, adds: 7, most: 255, shift: 4 };
        let own = Stains { hurt, shift: 4, most: 15.0 };
        assert_eq!([own.seen(0.0), own.seen(15.5 / 255.0), own.seen(1.0)], [0.0, 0.0, 1.0]);
        assert_eq!(own.seen(16.5 / 255.0), 1.0 / 15.0);
        // Cloth is a step further there: it adds 7.
        assert_eq!([own.seen(9.5 / 255.0), hurt.seen(9.5 / 255.0)], [0.0, 1.0 / 15.0]);
    }

    #[test]
    fn the_shader_of_anno_1800_says_where_the_byte_is_and_its_most() {
        let text = words(
            "float GetDamage(uint4 clothConstant)\n{ return ((clothConstant.y >> 8) & 0xff) / 255.0; }",
        );
        assert_eq!(find(&text, SEEN_1800), Some(vec![8.0, 255.0]));
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn both_games_say_it() {
        let steam = "C:/Program Files (x86)/Steam/steamapps/common/";
        let own = [("Anno 1800", 0, 0), ("Anno 117 - Pax Romana", 7, 4)];
        for (folder, adds, shift) in own {
            let game = Game::open(format!("{steam}{folder}").as_ref()).unwrap();
            let hurt = Hurt { all: 255.0, adds, most: 255, shift };
            assert_eq!(Hurt::read(&game), Ok(hurt), "{folder}");
            let dirt =
                (game.which == Which::Anno117).then_some(Stains { hurt, shift: 4, most: 15.0 });
            assert_eq!(Stains::read(&game), Ok(dirt), "{folder}");
        }
    }
}
