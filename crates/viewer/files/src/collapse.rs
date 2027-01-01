//! How a building goes that is taken away in the build mode: how long, after what delay, how it
//! sinks and tilts, whether it only fades, and the smoke. Each game by its own exe and settings;
//! what one sees of its walls is in the shader of each (`GhostCollapse` in ghost.fx).
//!
//! Read in both exes on 2026-12-30 (leads: job 213). With t the share of its time that is over,
//! and (x, z) where the model stands in the world:
//! - Anno 1800 (0x14106bba0 starts it, 0x141caa990 moves it): nothing sinks, neither
//!   here nor in its shader (CollapseAnimate of ghost.fx has those lines commented out), k = clamp(3.5 t, 0, 1), a and b = k * pi/2 * 0.1 * 0.5 * (p, q);
//! - Anno 117 (0x143760880, 0x1424bb985): it sinks by 0.1 * clamp(t / 0.05, 0, 1)^2 + 3 t^3 tiles,
//!   k = clamp((t - 0.1) / 0.9, 0, 1), a and b = k * pi/2 * 0.05 * 0.5 * (p, q), and what is drawn
//!   of it besides is seen by 1 - clamp((t - 0.7) / 0.3, 0, 1).
//! - (p, q) is (2 frac(|x| / 2) - 1, 2 frac(|z| / 2) - 1), made 1 long. The turn is, before its
//!   own and in the world, the quaternion (-sin a cos b, sin a sin b, -cos a sin b, cos a cos b):
//!   a and b are half angles.
//! - A model with `IgnoreRuinState` does none of this.
//! - What stands beside the models of Anno 1800: a prop (0x141cbd03a, 0x141cbc606) has
//!   h = min(2 t^2, 1), is turned like a model but with the angle h * pi/2 * 0.5 (that is, it falls
//!   over; not one of the type Grass or Pebble), sinks by 2 h^2 tiles, is seen by 1 - h^10, and
//!   its colour is taken times 1 - 1.5 t * 0.5. What lies on the ground is seen by 1 - sqrt(u),
//!   where u goes from 0 to 1 in what is left after 1 / 1.5 of the time (0x141c9d75c, 0x141cc4740);
//!   cloth, lights and particles the same after half of it. Anno 117: a prop goes as a model does, about its own
//!   place (job 220, 0x1424d22be and 0x1424b43e6 confirmed 2026-12-30); how the rest fades is in
//!   protected code (0x14ab99120): NOT FOUND; all is gone when the time is over (0x1424d3110).
//! - It only fades, in half the time (1 - t), when its asset has `ForbidCollapseEffect`.
//! - The delay is int(30 * distance) thousandths of a second (0x14106bce4, 0x143760cc3).
//! - The storeys of a skyscraper of Anno 1800 go one by one (0x140d59a20, 0x140d59c30): the k-th by
//!   `DestructionDelayPerFloor` * k later and by `DestructionDurationPerFloor` * k longer.
use std::collections::HashMap;

use crate::catalogue;
use crate::cfg::Node;
use crate::floors_1800::{self, Stack};
use crate::game::{Game, Which};
use crate::inherited::{Assets, default, defaults, usual};
use crate::mounts::Mounted;
use crate::operands::{loads, place};
use crate::program::Program;

/// Makes the delay of the distance.
const DELAYS_1800: (u64, &str) = (0x1_4106_BCE4, "f30f104344f30f5905????????f3440f2cf8");
const DELAYS_117: (u64, &str) = (0x1_4376_0CC3, "c5fa104748c5fa5905????????c57a2ce0");
/// How much faster than its time it tilts, and by how much; the last is taken twice: of the place
/// and of the angle.
const TILTS_1800: (u64, &str) = (0x1_41CA_A990, "f30f5915????????b800000000836758e0");
const ANGLE_1800: (u64, &str) =
    (0x1_41CA_AAA5, "f3450f59dcf3440f591d????????f3440f591d????????f3450f59d8");
const HALF_1800: (u64, &str) = (0x1_41CA_A9DD, "f3440f1005????????440f298c24a0000000");
/// When it begins to tilt, and how long.
const TILTS_117: (u64, &str) =
    (0x1_424B_B996, "c5b25c05????????c5fa5e0d????????f78388000000007f0000");
/// In which share of its time it gives way, by which power; this share is also in the angle.
const GIVES_117: (u64, &str) = (0x1_424B_B9D5, "c57a102d????????c578297424");
const POWER_117: (u64, &str) = (0x1_424B_B9F1, "c5fa100d????????0f95c0410fbaeb15");
const SINKS_117: (u64, &str) = (
    0x1_424B_BA22,
    "c5fa590d????????488b8424f0000000c57a1015????????c5ba5cd9c4c13259c1c4c17a59d1c5ea590d????????",
);
const ANGLE_117: (u64, &str) = (0x1_424B_BAF6, "c4c17259c6c5fa5905????????c4c17a59cd");
/// When what is drawn besides the shader begins to fade, and how long.
const FADES_117: (u64, &str) =
    (0x1_424B_BC76, "c5fa5c05????????c5fa5e0d????????c5fa109c24d8000000");
/// So many times its share is the time of the shader.
const TIME_1800: (u64, &str) = (0x1_41E3_BC42, "418d47f583f801770ef30f590d????????");
const TIME_117: (u64, &str) = (0x1_4257_B16C, "4080ff0b74064080ff0c7520c5ea5905????????");
/// Takes the name of the file of the smoke.
const SMOKE_1800: (u64, &str) = (0x1_41CC_460C, "f30f1144246c488b05????????488b5808488d15????????");
const SMOKE_117: (u64, &str) = (0x1_424D_2861, "41b835000000488d15????????488d4c2440c5f877");

/// How far a prop falls over, how fast it is not seen any more, and how dark it gets.
const TURNS_1800: (u64, &str) = (0x1_41CB_C6BB, "f3410f59f6f30f5935????????f3410f59f1");
const HALF_TURN_1800: (u64, &str) = (0x1_41CB_C626, "f3440f100d????????440f542d????????f3410f59f1");
const UNSEEN_1800: (u64, &str) = (0x1_41CB_C89F, "f30f100d????????f30f11442424410f28c6e8");
const DARK_1800: (u64, &str) = (0x1_41CB_D04B, "f30f5915????????0fb6c0f30f58c0f30f5fc8");
const DARKER_1800: (u64, &str) = (0x1_41CB_D073, "f30f114b78f30f100d????????f30f59d1f30f58da");
/// What share of the time the ground, and all else beside models and props, stays; the power by
/// which it is seen less then.
const GROUND_1800: (u64, &str) = (0x1_41C9_D756, "80781805751cf30f101d????????4533c0");
const CLOTH_1800: (u64, &str) = (0x1_41C9_1154, "f30f101d????????41b001488b4b08488bd7e8");
const ROOT_1800: (u64, &str) = (0x1_41CC_481A, "4180fa057516f30f100d????????e8");

/// Takes the first of the types of props that do not fall over, and how many more there are: the
/// `Type` of the .prp (`0x141f052f8`), not the kind by its path.
const LYING_1800: (u64, &str) = (0x1_41CB_C60C, "418d45??83f8??0f86????0000f30f10742464");
/// Takes the names of those types: the reader of the .prp looks for its `Type` there.
const TYPES_1800: (u64, &str) = (0x1_41F0_52ED, "41c7471809000000448bfe4c8d35????????4c8b6c2468");

/// What stands beside the models of Anno 1800.
#[derive(Clone, Debug, PartialEq)]
pub struct Beside {
    /// The types of props that do not fall over, in small letters.
    lying: Vec<String>,
    /// Half of the angle by which a prop falls over.
    angle: f64,
    unseen: f64,
    darker: f64,
    /// After such a share of the time what lies on the ground begins to go, and all else.
    pub ground: f64,
    pub others: f64,
    root: f64,
}

/// Where a prop is, at a share of its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Falls {
    pub sunk: f64,
    pub turn: [f64; 4],
    pub seen: f64,
    /// Its colour is taken so many times.
    pub shade: f64,
}

impl Beside {
    fn read(program: &Program) -> Option<Self> {
        let [turns] = loads(program, TURNS_1800.0, TURNS_1800.1, [13])?;
        let [half] = loads(program, HALF_TURN_1800.0, HALF_TURN_1800.1, [9])?;
        let [unseen] = loads(program, UNSEEN_1800.0, UNSEEN_1800.1, [8])?;
        let [dark] = loads(program, DARK_1800.0, DARK_1800.1, [8])?;
        let [darker] = loads(program, DARKER_1800.0, DARKER_1800.1, [13])?;
        let [ground] = loads(program, GROUND_1800.0, GROUND_1800.1, [14])?;
        let [others] = loads(program, CLOTH_1800.0, CLOTH_1800.1, [8])?;
        let [root] = loads(program, ROOT_1800.0, ROOT_1800.1, [14])?;
        let (_, code) = program.located(LYING_1800.0, LYING_1800.1)?;
        let first = u64::from(code[3].wrapping_neg());
        let (at, names) = program.located(TYPES_1800.0, TYPES_1800.1)?;
        let names = place(at, &names, 18, 18)?;
        let name = |number: u64| {
            let own = u64::from_le_bytes(program.exactly(names + 8 * number)?);
            Some(program.text(own)?.to_lowercase())
        };
        let lying = (first..=first + u64::from(code[6])).map(name).collect::<Option<_>>()?;
        let found = Self {
            lying,
            angle: turns * half,
            unseen,
            darker: dark * (1.0 - darker),
            ground: 1.0 / ground,
            others: 1.0 / others,
            root,
        };
        let all = [found.angle, unseen, found.darker, found.ground, found.others, root];
        all.iter().all(|own| own.is_finite()).then_some(found)
    }

    /// Whether a prop of that `Type` stays upright.
    pub fn lies(&self, kind: &str) -> bool {
        self.lying.iter().any(|own| own.eq_ignore_ascii_case(kind))
    }

    /// How much is seen of what begins to go after the share *from* of its time.
    pub fn seen(&self, from: f64, share: f64) -> f64 {
        1.0 - ((share - from) / (1.0 - from)).clamp(0.0, 1.0).powf(self.root)
    }
}

/// How it moves, in each game by its own formula.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Moves {
    Of1800 {
        faster: f64,
    },
    Of117 {
        begins: f64,
        takes: f64,
        gives: f64,
        power: f64,
        dips: f64,
        sinks: f64,
        fades: [f64; 2],
    },
}

/// Where a model of it is, at a share of its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stands {
    /// Tiles.
    pub sunk: f64,
    /// x, y, z and w: turned by it in the world, about the place of the model.
    pub turn: [f64; 4],
    /// How much is seen of what is drawn beside the shader. None: only the shader draws it.
    pub seen: Option<f64>,
}

/// What the exe of a game says of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    moves: Moves,
    /// Half of the largest angle.
    angle: f64,
    half: f64,
    /// Thousandths of a second for each tile.
    delays: f64,
    /// The time of the shader when all of it is over.
    pub time: f64,
    /// None: NOT FOUND, as in Anno 117, whose props go as its models do.
    pub beside: Option<Beside>,
    pub smoke: String,
}

impl Rules {
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let found = match game.which {
            Which::Anno1800 => Self::of_1800(&program),
            Which::Anno117 => Self::of_117(&program),
        };
        let found = found.ok_or("NOT FOUND in the exe: how a building goes that is taken away")?;
        let numbers = [found.angle, found.half, found.delays, found.time];
        if !numbers.iter().all(|own| own.is_finite()) || !game.has(&found.smoke) {
            return Err(format!("NOT FOUND: the smoke or a number of {found:?}"));
        }
        Ok(found)
    }

    fn of_1800(program: &Program) -> Option<Self> {
        let [delays] = loads(program, DELAYS_1800.0, DELAYS_1800.1, [13])?;
        let [faster] = loads(program, TILTS_1800.0, TILTS_1800.1, [8])?;
        let [quarter, share] = loads(program, ANGLE_1800.0, ANGLE_1800.1, [14, 23])?;
        let [half] = loads(program, HALF_1800.0, HALF_1800.1, [9])?;
        let [time] = loads(program, TIME_1800.0, TIME_1800.1, [17])?;
        let (at, code) = program.located(SMOKE_1800.0, SMOKE_1800.1)?;
        let smoke = program.wide_text(place(at, &code, 24, 24)?)?;
        let moves = Moves::Of1800 { faster };
        let (angle, beside) = (quarter * share * half, Beside::read(program));
        Some(Self { moves, angle, half, delays, time, beside, smoke })
    }

    fn of_117(program: &Program) -> Option<Self> {
        let [delays] = loads(program, DELAYS_117.0, DELAYS_117.1, [13])?;
        let [begins, takes] = loads(program, TILTS_117.0, TILTS_117.1, [8, 16])?;
        let [gives] = loads(program, GIVES_117.0, GIVES_117.1, [8])?;
        let [power] = loads(program, POWER_117.0, POWER_117.1, [8])?;
        let [dips, half, sinks] = loads(program, SINKS_117.0, SINKS_117.1, [8, 24, 46])?;
        let [quarter] = loads(program, ANGLE_117.0, ANGLE_117.1, [13])?;
        let fades = loads(program, FADES_117.0, FADES_117.1, [8, 16])?;
        let [time] = loads(program, TIME_117.0, TIME_117.1, [20])?;
        let (at, code) = program.located(SMOKE_117.0, SMOKE_117.1)?;
        let smoke = program.wide_text(place(at, &code, 13, 13)?)?;
        let moves = Moves::Of117 { begins, takes, gives, power, dips, sinks, fades };
        let angle = quarter * gives * half;
        Some(Self { moves, angle, half, delays, time, beside: None, smoke })
    }

    /// Thousandths of a second until it begins, so many tiles away.
    pub fn delay(&self, far: f64) -> f64 {
        (far * self.delays).trunc()
    }

    /// A model that stands at (x, z) in the world, when that *share* of its time is over.
    pub fn stands(&self, at: [f64; 2], share: f64) -> Stands {
        let share = share.clamp(0.0, 1.0);
        let (sunk, tilts, seen) = match self.moves {
            Moves::Of1800 { faster } => (0.0, faster * share, None),
            Moves::Of117 { begins, takes, gives, power, dips, sinks, fades: [from, long] } => {
                let dip = dips * (share / gives).clamp(0.0, 1.0).powf(power);
                let seen = 1.0 - ((share - from) / long).clamp(0.0, 1.0);
                (dip + sinks * share.powi(3), (share - begins) / takes, Some(seen))
            }
        };
        let turn = self.tilted(at, self.angle * tilts.clamp(0.0, 1.0));
        Stands { sunk, turn, seen }
    }

    /// The turn of what stands at (x, z), by twice that *angle*: away from the middle between two
    /// tiles.
    fn tilted(&self, at: [f64; 2], angle: f64) -> [f64; 4] {
        let by = at.map(|own| 2.0 * (own.abs() * self.half).fract() - 1.0);
        let long = by[0].hypot(by[1]);
        let [a, b] = by.map(|own| if long > 0.0 { own / long * angle } else { 0.0 });
        [-a.sin() * b.cos(), a.sin() * b.sin(), -a.cos() * b.sin(), a.cos() * b.cos()]
    }

    /// A prop that stands at (x, z) in the world, when that *share* of its time is over; *stays*:
    /// it does not fall over (`Beside::lies`). None: nothing says how it goes.
    pub fn falls(&self, at: [f64; 2], stays: bool, share: f64) -> Option<Falls> {
        let (own, share) = (self.beside.as_ref()?, share.clamp(0.0, 1.0));
        let over = (2.0 * share * share).min(1.0);
        Some(Falls {
            sunk: 2.0 * over * over,
            turn: self.tilted(at, if stays { 0.0 } else { own.angle * over }),
            seen: 1.0 - over.powf(own.unseen),
            shade: 1.0 - own.darker * share,
        })
    }
}

/// How one building goes; times in thousandths of a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goes {
    pub lasts: f64,
    /// It only fades.
    pub fades: bool,
    /// By how much each storey begins later than the one before it, and how much longer it lasts:
    /// what is shipped is below 0.
    pub storeys: Option<[f64; 2]>,
}

/// How the buildings go, by their files.
#[derive(Debug)]
pub struct Collapses {
    pub rules: Rules,
    usual: Goes,
    others: HashMap<String, Goes>,
    /// Anno 1800: what is piled on a ground floor.
    stacks: HashMap<String, Stack>,
}

/// A number of an asset, its bases, its template, or else of the usual ones.
struct Asks<'a> {
    game: &'a Game,
    raw: &'a [u8],
    usual: &'a Node,
}

impl Asks<'_> {
    /// By the files of each asset that says one of these *names* itself, or by its template: what
    /// it says of each. Err: not readable.
    fn all(&self, group: &str, names: &[&str], tag: &[u8]) -> Option<HashMap<String, Vec<f64>>> {
        let templates = usual(self.game, &[group])?;
        let mut all = Assets::read(self.raw, tag)?;
        all.with_templates(&templates, |own| names.iter().any(|name| own.child(name).is_some()));
        let mut found = HashMap::new();
        for line in all.with_tag() {
            let Some(own) = all.whole(&line, &[group], &templates) else { continue };
            let says =
                |name: &&str| own.value(name).trim().parse().ok().or_else(|| self.of(group, name));
            let Some(says) = names.iter().map(says).collect::<Option<Vec<f64>>>() else { continue };
            for file in all.looks(&line).into_iter().flatten().filter(|own| !own.is_empty()) {
                found.entry(file.to_lowercase()).or_insert_with(|| says.clone());
            }
        }
        Some(found)
    }

    /// What is said where nobody says anything; a switch is off then.
    fn of(&self, group: &str, name: &str) -> Option<f64> {
        let own = default(self.usual, "defaultvalues", group)?.child(name);
        own.map_or(Some(0.0), |own| own.text.trim().parse().ok())
    }
}

const MESH: &str = "mesh";
const LASTS: &str = "deconstructioneffectduration";
const FORBIDS: &str = "forbidcollapseeffect";
const STACK: &str = "floorstackowner";

impl Collapses {
    pub fn read(game: &Game) -> Result<Self, String> {
        let raw = game.bytes(catalogue::sources(game.which).assets)?;
        let settings = defaults(game).ok_or("NOT FOUND: the usual settings")?;
        let asks = Asks { game, raw: &raw, usual: &settings };
        let lasts = asks.of(MESH, LASTS).filter(|own| *own > 0.0);
        let lasts = lasts.ok_or("NOT FOUND: how long a building goes that is taken away")?;
        let of = |lasts: f64, forbids: f64| {
            let fades = forbids != 0.0;
            // The engine halves whole numbers.
            Goes { lasts: if fades { (lasts / 2.0).trunc() } else { lasts }, fades, storeys: None }
        };
        let tag = b"<DeconstructionEffectDuration>\n<ForbidCollapseEffect>";
        let own = asks.all(MESH, &[LASTS, FORBIDS], tag).ok_or("the assets are not readable")?;
        let usual = of(lasts, 0.0);
        let mut others: HashMap<_, _> =
            own.into_iter().map(|own| (own.0, of(own.1[0], own.1[1]))).collect();
        let mut stacks = HashMap::new();
        if game.which == Which::Anno1800 {
            stacks = floors_1800::read(&raw, game).ok_or("NOT FOUND: the storeys")?;
            let names = ["destructiondelayperfloor", "destructiondurationperfloor"];
            let own = asks.all(STACK, &names, b"<FloorStackOwner>\n<FloorStackOwner />");
            for (file, own) in own.ok_or("NOT FOUND: how the storeys go one by one")? {
                others.entry(file).or_insert(usual).storeys = Some([own[0], own[1]]);
            }
        }
        Ok(Self { rules: Rules::read(game)?, usual, others, stacks })
    }

    /// That of the building with the file *cfg*.
    pub fn of(&self, cfg: &str) -> Goes {
        let cfg = cfg.replace('\\', "/").to_lowercase();
        self.others.get(&cfg).copied().unwrap_or(self.usual)
    }

    /// What is piled on the building with the file *cfg*, from below: the file and the height.
    pub fn piled(&self, game: &Game, cfg: &str) -> Vec<(String, f64)> {
        let cfg = cfg.replace('\\', "/").to_lowercase();
        let mut found = Mounted::default();
        if let Some(stack) = self.stacks.get(&cfg) {
            floors_1800::pile(&cfg, stack, game, &mut found);
        }
        found.all.into_iter().map(|own| (own.cfg, own.place.position[1])).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(moves: Moves) -> Rules {
        let (angle, half) = (0.05, 0.5);
        let beside = Some(Beside {
            lying: vec!["grass".into()],
            angle: std::f64::consts::FRAC_PI_4,
            unseen: 10.0,
            darker: 0.75,
            ground: 0.75,
            others: 0.5,
            root: 0.5,
        });
        let smoke = "smoke.cfg".into();
        Rules { moves, angle, half, delays: 30.0, time: 1.5, beside, smoke }
    }

    #[test]
    fn a_prop_falls_over_and_the_ground_goes_last() {
        let own = rules(Moves::Of1800 { faster: 3.5 });
        let at = |stays, share| own.falls([3.0, 4.0], stays, share).unwrap();
        assert_eq!(
            (at(false, 0.0).sunk, at(false, 0.0).seen, at(false, 0.0).shade),
            (0.0, 1.0, 1.0)
        );
        let half = at(false, 0.5);
        assert_eq!((half.sunk, half.shade), (0.5, 0.625));
        assert!((half.seen - (1.0 - 0.5_f64.powi(10))).abs() < 1e-12);
        // All the way over is a quarter of a turn.
        assert!((at(false, 1.0).turn[2].abs() - 0.5_f64.sqrt()).abs() < 1e-12);
        assert_eq!((at(false, 1.0).sunk, at(false, 1.0).seen), (2.0, 0.0));
        assert_eq!(at(true, 1.0).turn[3], 1.0);
        let beside = own.beside.clone().unwrap();
        assert!(beside.lies("Grass") && !beside.lies(""));
        let seen = [0.7, 0.8125, 1.0].map(|share| beside.seen(beside.ground, share));
        assert_eq!(seen, [1.0, 0.5, 0.0]);
        assert_eq!(beside.seen(beside.others, 0.625), 0.5);
        let none = Rules { beside: None, ..own };
        assert!(none.falls([3.0, 4.0], false, 0.5).is_none());
    }

    #[test]
    fn it_tilts_by_where_it_stands_and_only_one_game_sinks_it() {
        let own = rules(Moves::Of1800 { faster: 3.5 });
        assert_eq!(own.stands([2.5, 3.0], 0.0).turn, [-0.0, 0.0, -0.0, 1.0]);
        // x: 2 frac(1.5) - 1 = 0: only the second angle is there.
        let there = own.stands([3.0, -4.0], 0.5);
        let [x, y, z, w] = there.turn;
        assert!(x == 0.0 && y == 0.0 && (z.abs() - 0.05_f64.sin()).abs() < 1e-12);
        assert!((w - 0.05_f64.cos()).abs() < 1e-12 && there.sunk == 0.0 && there.seen.is_none());
        let fades = [0.75, 0.25];
        let (begins, takes) = (0.25, 0.75);
        let own =
            Moves::Of117 { begins, takes, gives: 0.5, power: 2.0, dips: 0.1, sinks: 3.0, fades };
        let own = rules(own);
        let at = |share| own.stands([3.0, 4.0], share);
        assert!((at(0.25).sunk - (0.025 + 3.0 / 64.0)).abs() < 1e-12 && at(0.25).turn[3] == 1.0);
        assert!((at(1.0).sunk - 3.1).abs() < 1e-12);
        assert_eq!([0.75, 0.875, 1.0].map(|own| at(own).seen), [Some(1.0), Some(0.5), Some(0.0)]);
        // In the middle of two tiles, both ways: nothing to tilt to.
        assert_eq!(own.stands([1.0, 3.0], 1.0).turn, [-0.0, 0.0, -0.0, 1.0]);
        assert_eq!(own.delay(2.55), 76.0);
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn each_game_says_how_a_building_goes() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = Collapses::read(&game).unwrap();
            let fades = own.others.values().filter(|own| own.fades).count();
            let storeys = own.others.values().filter(|own| own.storeys.is_some()).count();
            println!("GOES {:?}: {:?}", game.which, own.rules);
            println!("  usual {:?}, {fades} fade, {storeys} by storeys", own.usual);
            let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} is not {b}");
            assert_eq!((own.usual.lasts, own.rules.delays, own.rules.time), (3000.0, 30.0, 1.5));
            near(own.rules.half, 0.5);
            assert!(fades > 0);
            let quarter = std::f64::consts::FRAC_PI_2;
            match own.rules.moves {
                Moves::Of1800 { faster } => {
                    near(faster, 3.5);
                    near(own.rules.angle, quarter * 0.1 * 0.5);
                    let beside = own.rules.beside.as_ref().unwrap();
                    assert_eq!(beside.lying, ["grass", "pebble"]);
                    near(beside.angle, quarter * 0.5);
                    near(beside.unseen, 10.0);
                    near(beside.darker, 0.75);
                    near(beside.ground, 1.0 / 1.5);
                    near(beside.others, 0.5);
                    near(beside.root, 0.5);
                    assert!(storeys > 0);
                    let both = own.others.values().filter_map(|own| own.storeys);
                    both.for_each(|own| assert_eq!(own, [100.0, -75.0]));
                }
                Moves::Of117 { begins, takes, gives, power, dips, sinks, fades } => {
                    near(own.rules.angle, quarter * 0.05 * 0.5);
                    let all = [begins, takes, gives, power, dips, sinks, fades[0], fades[1]];
                    let said = [0.1, 0.9, 0.05, 2.0, 0.1, 3.0, 0.7, 0.3];
                    all.into_iter().zip(said).for_each(|own| near(own.0, own.1));
                    assert_eq!(storeys, 0);
                }
            }
        }
    }
}
