//! What makes a building of Anno 1800 faster than 100 %: the tractor barn or the silo beside a farm,
//! the silo for fertilizer, and power. Each is what the player adds, so each is asked for by name
//! (`Added`); without it a building works at 100 %.
//!
//! The two modules stand in the farm's `ModuleOwner` (`AdditionalModule`, `FertilizerModuleData`).
//! While one works, the buffs that it names in `BuffFactory` (`ProductionBuffs`, `BaseBuff`, both
//! of the scope `ModuleOwner`) hold for the farm. What such a buff does says its `FactoryUpgrade`.
//!
//! How the game joins that (each read again in the exe on 2026-12-29):
//! - 0x14220e270 adds up the `ProductivityUpgrade` of all buffs, called when a buff comes or goes:
//!   B = (base + points) + percent * (base + points) / 100, in whole numbers and never below 0;
//!   base = `BaseProductivity`; `Percental` tells the percents from the points.
//! - 0x140d469a0 asks whether power counts: the building has some, and `BoostedByIndustrialization`
//!   or `MandatoryIndustrialization` is set; then 0x140d46a00 gives E = `ElectricityBoost`.
//! - 0x140d523b0 puts it together, each time that the building is counted anew:
//!   productivity = (B / 100 + E + M) * modules * free area, never below 0. Not counted here is
//!   M = min(boosted modules, limit) / limit * `MaxProductivityBoostForBoostedModules` / 100
//!   (0x140d524ef to 0x140d52538): only the Goat Farm (114456) and the Sanga Farm (114439) name it,
//!   with 100, and it is 0 until something boosts their pastures.
//! - 0x140d51070 runs when a cycle ends: each `AdditionalOutput` gives `Amount` more, of the
//!   building's own product with `ForceProductSameAsFactoryOutput`, in one of
//!   `AdditionalOutputCycle` cycles, and takes nothing for it.
//!
//! So a building makes (own amount + sum of Amount / AdditionalOutputCycle) * productivity in the
//! time in which it makes its own amount at 100 %, and takes its goods productivity times.
//!
//! The modules are at 1 when all are built, also those that the barn allows on top (0x140d4b6ce).
//! What the barn and the silos burn themselves is not counted. Other items, and what a power plant
//! reaches, are the player's.
//!
//! Anno 117 has silos too (`FunctionalEffect`, a buff with the same tags). How its exe joins them
//! was not read again: `Helps` is empty there, and nothing is claimed.
//! Found again by the tags: `ProductivityUpgrade`, `ElectricityBoost`, `AdditionalOutputCycle`.
use crate::facts::entry::{Entry, Reader};
use crate::game::Which;

/// What the player adds. Usual: nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// The one module beside the farm: the tractor barn of a plant farm, the silo of an animal farm.
    pub module: bool,
    /// The silo for fertilizer.
    pub fertilizer: bool,
    pub power: bool,
}

/// What a module does for the building that it belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Buff {
    /// The module.
    pub guid: i64,
    /// Added to the productivity, in points.
    pub points: i32,
    /// By so much of a hundred the productivity grows.
    pub percent: i32,
    /// So much more of its own product in a cycle, on the average.
    pub extra: f64,
}

/// What can help a building, as its asset says it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Helps {
    /// `BaseProductivity`, in points. None: not known, as in Anno 117.
    base: Option<i32>,
    pub module: Option<Buff>,
    pub fertilizer: Option<Buff>,
    /// `ElectricityBoost`: 1 is 100 % more. None: power does nothing for it.
    pub power: Option<f64>,
    /// It does not work without power (`MandatoryIndustrialization`).
    pub needs_power: bool,
}

/// How fast a building works.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed {
    /// 1: 100 %.
    pub productivity: f64,
    /// More of its own product in each cycle, on the average.
    pub extra: f64,
}

impl Default for Speed {
    fn default() -> Self {
        Self { productivity: 1.0, extra: 0.0 }
    }
}

impl Speed {
    /// What it makes in a cycle's time at 100 %, if *amount* is what one cycle gives.
    pub fn makes(&self, amount: f64) -> f64 {
        (amount + self.extra) * self.productivity
    }

    /// What it takes in that time.
    pub fn takes(&self, amount: f64) -> f64 {
        amount * self.productivity
    }
}

/// What the module at *path* of the *owner* does for it.
fn buff(owner: &Entry, path: &str, reader: &Reader) -> Option<Buff> {
    let module = owner.linked(path)?;
    let mut buffs = Vec::new();
    if module.value("bufffactory/productionbuffscope") == "ModuleOwner" {
        let all = module.items("bufffactory/productionbuffs");
        buffs.extend(all.iter().filter_map(|own| own.get("productivitybuff")?.parse::<i64>().ok()));
    }
    if module.value("bufffactory/basebuffscope") == "ModuleOwner" {
        buffs.extend(module.value("bufffactory/basebuff").parse::<i64>());
    }
    let mut found = Buff { guid: module.guid, ..Buff::default() };
    for own in buffs.into_iter().filter_map(|own| reader.entry(own)) {
        let value = own.number("factoryupgrade/productivityupgrade/value") as i32;
        match own.number("factoryupgrade/productivityupgrade/percental") != 0.0 {
            true => found.percent += value,
            false => found.points += value,
        }
        for more in own.items("factoryupgrade/additionaloutput") {
            let number = |name: &str| more.get(name)?.parse::<f64>().ok();
            let is_own = number("forceproductsameasfactoryoutput").is_some_and(|own| own != 0.0);
            let cycle = number("additionaloutputcycle").filter(|own| *own > 0.0);
            if let (true, Some(amount), Some(cycle)) = (is_own, number("amount"), cycle) {
                found.extra += amount / cycle;
            }
        }
    }
    Some(found)
}

impl Helps {
    pub(crate) fn read(own: &Entry, reader: &Reader) -> Self {
        if own.which() != Which::Anno1800 {
            return Self::default();
        }
        let is = |path: &str| own.number(path) != 0.0;
        let boost = own.value("electrifiable/electricityboost").parse::<f64>().ok();
        let is_boosted = is("industrializable/boostedbyindustrialization");
        let is_bound = is("industrializable/mandatoryindustrialization");
        Self {
            base: own.value("factorybase/baseproductivity").parse().ok(),
            module: buff(own, "moduleowner/additionalmodule", reader),
            fertilizer: buff(own, "moduleowner/fertilizermoduledata/module", reader),
            power: boost.filter(|_| is_boosted || is_bound),
            needs_power: is_bound && boost.is_some(),
        }
    }

    /// Whether any of it makes the building faster.
    pub fn is_any(&self) -> bool {
        let power = self.power.is_some_and(|own| own != 0.0);
        self.module.is_some() || self.fertilizer.is_some() || power
    }

    /// How fast the building is with what is *added*. What it has no use for changes nothing.
    pub fn speed(&self, added: Added) -> Speed {
        let Some(base) = self.base else { return Speed::default() };
        let module = self.module.filter(|_| added.module);
        let fertilizer = self.fertilizer.filter(|_| added.fertilizer);
        let buffs = || module.into_iter().chain(fertilizer);
        let points = base + buffs().map(|own| own.points).sum::<i32>();
        let percent: i32 = buffs().map(|own| own.percent).sum();
        let all = (percent * points / 100 + points).max(0);
        let power = self.power.filter(|_| added.power).unwrap_or(0.0);
        Speed {
            productivity: (f64::from(all) / 100.0 + power).max(0.0),
            extra: buffs().map(|own| own.extra).sum(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(one: f64, other: f64) -> bool {
        (one - other).abs() < 1e-9
    }

    /// A grain farm with what its data says, and a factory with power.
    #[test]
    fn what_is_added_makes_it_faster() {
        let third = 1.0 / 3.0;
        let barn = Buff { guid: 1, points: 0, percent: 200, extra: third };
        let silo = Buff { guid: 2, points: 0, percent: 100, extra: third };
        let farm = Helps {
            base: Some(100),
            module: Some(barn),
            fertilizer: Some(silo),
            ..Helps::default()
        };
        assert_eq!(farm.speed(Added::default()), Speed::default());
        let own = farm.speed(Added { module: true, power: true, ..Added::default() });
        assert!(close(own.productivity, 3.0) && close(own.makes(1.0), 4.0));
        assert!(close(own.takes(1.0), 3.0));
        // The percents of both are one sum: 100 + 300 %, not 3 times 2.
        let own = farm.speed(Added { module: true, fertilizer: true, power: false });
        assert!(close(own.productivity, 4.0) && close(own.makes(1.0), 4.0 * 5.0 / 3.0));
        let factory = Helps { base: Some(100), power: Some(1.0), ..Helps::default() };
        let own = factory.speed(Added { module: true, fertilizer: true, power: true });
        assert_eq!(own, Speed { productivity: 2.0, extra: 0.0 });
        // Points come before the percents.
        let own = Helps { module: Some(Buff { points: 50, percent: 10, ..barn }), ..farm };
        let own = own.speed(Added { module: true, ..Added::default() });
        assert!(close(own.productivity, 1.65));
        // Anno 117: nothing is known.
        let own = Helps::default().speed(Added { module: true, fertilizer: true, power: true });
        assert_eq!(own, Speed::default());
    }
}
