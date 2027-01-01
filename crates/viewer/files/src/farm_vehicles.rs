//! Anno 1800: what drives on the fields of a farm: its tractor or harvester, once the tractor barn
//! stands (`AdditionalModule`), and the fertilizer cart with the silo (`FertilizerModule`). The
//! farm's entry in `FarmFieldConfig` lists them under `VehicleSpawners` (`field_hands`).
//!
//! Read in its exe on 2026-12-30:
//! - How many (0x140beec00): none below 20 fields (`least`); else with `limit` fields
//!   `Amount_BaseModulesCount`, growing evenly to `Amount_AdditionalModulesCount` at the most
//!   fields that barn and silo allow, times the farm's work, a half rounded away from zero; one
//!   at least when the farm works for more than a fifth. That many are shared out one by one to
//!   the kinds that are there, in the order Tractor, Harvester, Fertilizer.
//! - The most fields (0x140ee653e): `limit + limit * percent / 100` without a remainder, with the
//!   `ModuleLimitPercent` of two buffs for a farm whose own `MotorizableType` is Tractor.
//! - The driver 0x14186ae80 looks each 100 ms: with half a second or less of its way left it stops
//!   by a chance of 1 in 6 for 4 s, or goes on at once.
//! - Speed 0x140c06510: `OverwriteSpeed` for `SpeedSource` TakeFromAsset, in tiles a second.
//!
//! LEFT OUT: more fields by the buffs of the silo (0x140ee666e): the shipped ones have none.
use crate::carts::{Look, Usual, looks};
use crate::cfg::Node;
use crate::facts::entry::Reader;
use crate::game::Game;
use crate::operands::{loads, written};
use crate::program::Program;
use lays::Lays;

pub mod lays;

/// Compares the fields that are built with the least.
const LEAST: (u64, &str) = (0x1_40BE_EC88, "83fd??0f8c????????448b5740458bca");
/// Compares the work of the farm with the share above which one comes at least.
const WORKS: (u64, &str) = (0x1_40BE_ED5F, "0f2f35????????f3440f2cc8761085ff7e0c");
/// Take the numbers of the two buffs of a farm with a tractor.
const BUFFS: [(u64, &str); 2] = [
    (0x1_40EE_65EF, "ba????????ff50184885c0740d488bc8e8????????488bd8eb03"),
    (0x1_40EE_6616, "ba????????ff50184885c0740a488bc8e8????????eb03498bc7"),
];
/// Compares what is left of the way, in thousandths of a second.
const NEAR: (u64, &str) = (0x1_4186_AEF8, "48817c2420????????7f2e");
/// The multiplier that divides by 6, then twice three times that.
const CHANCE: (u64, &str) = (0x1_4186_AF0B, "b8????????41f7e88bcac1e91f03d18d0c5203c9443bc17505");
/// So long it stops then.
const STOPS: (u64, &str) = (0x1_4186_AFA3, "48c74358????????40887b4832c0");

/// The kinds, in the order in which they are shared out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Tractor,
    Harvester,
    Fertilizer,
}

impl Kind {
    /// *own*: `VehicleType`; an entry that says nothing is a tractor (properties.xml).
    fn of(own: &str) -> Option<Self> {
        match own.trim() {
            "" | "Tractor" => Some(Self::Tractor),
            "Harvester" => Some(Self::Harvester),
            "Fertilizer" => Some(Self::Fertilizer),
            _ => None,
        }
    }

    /// The `ModuleType` of what has to stand there for it, in small letters.
    pub fn needs(self) -> &'static str {
        if self == Self::Fertilizer { "fertilizermodule" } else { "additionalmodule" }
    }
}

/// One entry of `VehicleSpawners`.
#[derive(Clone, Debug, PartialEq)]
pub struct Vehicle {
    pub kind: Kind,
    /// Each with its speed in tiles a second.
    pub looks: Vec<(Look, f64)>,
    /// With as many fields as the farm may have, and with the most that its modules allow.
    pub many: [f64; 2],
    /// `ShrinksFieldsOnTouch`: it cuts what grows where it drives.
    pub cuts: bool,
}

/// What of a farm says how many come.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    /// `ModuleLimits/Main`.
    pub usual: u32,
    pub most: u32,
}

/// What all drivers do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drives {
    /// Nobody drives on fewer fields.
    pub least: u32,
    /// A farm that works more than this share has one at least.
    pub works: f64,
    /// Thousandths of a second.
    pub near: f64,
    pub stops: f64,
    /// It stops in one case of so many.
    pub of: u32,
    /// `ModuleLimitPercent` of the two buffs together.
    pub percent: i32,
    /// How the rows lie and where one may drive.
    pub lays: Lays,
}

impl Drives {
    pub(crate) fn read(game: &Game, reader: &Reader) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let one = |(at, code): (u64, &str), place: usize| {
            Some(u32::from_le_bytes(written(&program, at, code, [place])?[0]))
        };
        let found = || {
            let [works] = loads(&program, WORKS.0, WORKS.1, [7])?;
            let buff = |own: (u64, &str)| {
                let own = reader.entry(one(own, 1)?.into())?;
                Some(own.number("moduleownerupgrade/modulelimitpercent") as i32)
            };
            Some(Self {
                least: one(LEAST, 2)? & 0xFF,
                works,
                near: one(NEAR, 5)?.into(),
                stops: one(STOPS, 4)?.into(),
                // The multiplier is 2^32 / n, rounded up; n is a whole number.
                of: ((1_u64 << 32) / u64::from(one(CHANCE, 1)?) + 1) as u32,
                percent: buff(BUFFS[0])? + buff(BUFFS[1])?,
                lays: Lays::read(&program)?,
            })
        };
        found().ok_or_else(|| "NOT FOUND: how the vehicles on a field go about".to_owned())
    }

    /// How many fields the farm *guid* may have.
    pub(crate) fn limits(&self, guid: i64, reader: &Reader) -> Option<Limits> {
        let own = reader.entry(guid)?;
        let usual = own.number("moduleowner/modulelimits/main/limit") as i32;
        let has_tractor = own.value("motorizable/motorizabletype").trim() == "Tractor";
        let more = if has_tractor { usual * self.percent / 100 } else { 0 };
        Some(Limits { usual: usual.max(0) as u32, most: (usual + more).max(0) as u32 })
    }

    /// How many of each of these come to a farm at full work with so many *fields*, by their
    /// place. *there*: their kinds, only those whose module stands.
    pub fn many(&self, there: &[(Kind, [f64; 2])], limits: Limits, fields: u32) -> Vec<u32> {
        let mut kinds: Vec<Kind> = there.iter().map(|own| own.0).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let of = |(kind, [base, more]): &(Kind, [f64; 2])| {
            if fields < self.least {
                return 0;
            }
            let [usual, most] = [limits.usual, limits.most].map(f64::from);
            let share = if most > usual {
                ((f64::from(fields) - usual) / (most - usual)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let all = ((1.0 - share) * base + share * more).round() as u32;
            let all = if self.works < 1.0 && *base > 0.0 { all.max(1) } else { all };
            let (each, at) = (kinds.len() as u32, kinds.iter().position(|own| own == kind));
            let is_more = at.is_some_and(|at| (at as u32) < all % each);
            all / each + u32::from(is_more)
        };
        there.iter().map(of).collect()
    }
}

/// An *item* of `VehicleSpawners`; *usual*: what it has where it says nothing. None: not readable.
pub(crate) fn vehicle(
    item: &Node,
    usual: &Node,
    unit: Usual,
    reader: &Reader,
    game: &Game,
) -> Option<Vehicle> {
    let text = |name: &str| match item.value(name).trim() {
        "" => usual.value(name).trim().to_owned(),
        own => own.to_owned(),
    };
    let number = |name: &str| text(name).parse::<f64>().ok();
    let class = reader.entry(text("unitclass").parse().ok()?)?;
    let speed = |own: &Look| {
        let own = reader.entry(own.guid)?;
        let is_own = own.value("trafficfeedbackunit/speedsource").trim() == "TakeFromAsset";
        let speed = own.number("trafficfeedbackunit/overwritespeed");
        (is_own && speed > 0.0).then_some(speed)
    };
    let looks = looks(&class, unit, reader, game).into_iter();
    Some(Vehicle {
        kind: Kind::of(&text("vehicletype"))?,
        looks: looks.filter_map(|own| speed(&own).map(|speed| (own, speed))).collect(),
        many: [number("amount_basemodulescount")?, number("amount_additionalmodulescount")?],
        cuts: number("shrinksfieldsontouch").is_some_and(|own| own != 0.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYS: Lays = Lays {
        farm: 0.0,
        all: 0.0,
        strip: 0.0,
        quarter: 0.0,
        eighth: 0.0,
        half: 0.0,
        nearly: 0.0,
        nearer: 0,
        across: 0,
        apart: 0,
        apart_times: 0,
        short: 0,
        long: 0,
        rows: 0,
        tiles: 0,
        ways: [[0; 2]; 4],
        back: [0; 4],
        sides: [[[0; 2]; 2]; 4],
        order: [[0; 2]; 16],
    };
    const DRIVES: Drives = Drives {
        least: 20,
        works: 0.2,
        near: 500.0,
        stops: 4000.0,
        of: 6,
        percent: 50,
        lays: LAYS,
    };

    #[test]
    fn more_come_with_more_fields() {
        let limits = Limits { usual: 144, most: 216 };
        let both = [(Kind::Tractor, [1.0, 2.0]), (Kind::Fertilizer, [1.0, 2.0])];
        let many = |fields| DRIVES.many(&both, limits, fields);
        assert_eq!(many(19), [0, 0]);
        // One alone is the tractor; the second is the cart, from half way on.
        assert_eq!(many(20), [1, 0]);
        assert_eq!(many(179), [1, 0]);
        assert_eq!(many(180), [1, 1]);
        assert_eq!(DRIVES.many(&both[1..], limits, 216), [2]);
        assert_eq!(DRIVES.many(&[], limits, 216), Vec::<u32>::new());
    }
}
