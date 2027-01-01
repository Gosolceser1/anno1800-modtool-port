//! Which cart brings the goods of a building, in both games: its files, its load, how fast it is,
//! how long it stands to be loaded, and how many of them a building has.
//!
//! The way through the assets, each step with what nobody says taken from properties.xml:
//! - the building names a transporter (`LogisticNode/TransporterAsset`) and how many it may have
//!   (`TransporterCountMax`);
//! - the transporter (`Transporter7`) says load, speed, `ProcessingTimes`, and a `FeedbackType`;
//! - the region's asset, or the template `Region` for the first region of each game, names a
//!   `FeedbackDescription`; that has for each `FeedbackType` a class (`TransporterClasses`);
//! - the class lists the vehicles (`UnitAssets`) with a `RelativeProbability`, 100 where none is
//!   said (`DefaultContainerValues`); each vehicle has a `CfgPath`.
//!
//! Which transporter it is in Anno 1800 (0x1410eebf0, called when a cart is made, 0x1410f3a41;
//! found again by the text "Create new transporter type {}"), read in the exe on 2026-12-29:
//! - to a consumer, called kind 0 there (0x140d4d4fb): `TransporterAsset`;
//! - to a warehouse kind 1, `FactoryBase/WarehouseTransporterAsset`, of which there is one
//!   (0x1410ef917), but only when the building has consumers assigned to it (0x140d4dea9). Without
//!   them, and when that cart is away, it sends kind 0 there, too (0x140d4dfce);
//! - with power, if `BoostedByIndustrialization`: `TransporterIndustrializationFactory` and
//!   `TransporterIndustrializationWarehouse` of `Industrializable` in place of the two.
//!
//! The same table of names (0x1452d22a0) turns the `FeedbackType` and the tags in
//! `TransporterClasses` into a number (0x142116ad2, 0x142230f6e): so the one leads to the other.
//! A description takes from its base what it does not say itself (0x142230f63, 0x1429107d6).
//!
//! Anno 117 has one transporter for a building, no loading times and no power: its exe knows none
//! of those tags. How it sends its carts was not read.
//!
//! Not here: which goods go by rail (`TrainAsset`), what items change, how the game draws one of
//! several vehicles by their weights, and the unit of the speed.
use std::collections::{BTreeSet, HashMap};

use crate::assets;
use crate::build_menu::Named;
use crate::cfg::resolved;
use crate::facts::entry::{Entry, Reader};
use crate::game::{Game, Which};
use crate::people::Unit;
use crate::{catalogue, inherited, opens_117, states_1800, street_units};

/// Where a cart goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// Straight to a building that takes the goods.
    Consumer,
    /// To a warehouse, from a building that has consumers, too.
    Warehouse,
}

/// One vehicle that a cart can be.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub guid: i64,
    /// Its .cfg file. What it pulls says `trailers`.
    pub file: String,
    /// `RelativeProbability`: how often it comes, against the weights of the others.
    pub weight: f64,
    /// `UnitType`: how it goes its ways (`people::UnitWays`). None: as a kind we do not know.
    pub unit: Option<Unit>,
}

/// What the game says of a unit where its asset or its class says nothing.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Usual {
    weight: Option<f64>,
    unit: Option<Unit>,
}

/// What a transporter can do.
#[derive(Clone, Debug, Default, PartialEq)]
struct Kind {
    own: Named,
    feedback: String,
    capacity: Option<f64>,
    speed: Option<f64>,
    waits: Option<[f64; 2]>,
}

/// The cart of a building in a region.
#[derive(Clone, Debug, PartialEq)]
pub struct Cart<'a> {
    /// The transporter.
    pub own: &'a Named,
    /// `FeedbackType`.
    pub kind: &'a str,
    /// So many at the same time.
    pub most: i64,
    /// So much of a good at once.
    pub capacity: Option<f64>,
    /// `TransporterSpeed`, as it stands there.
    pub speed: Option<f64>,
    /// Anno 1800: `LoadingTime` and `UnloadingTime`. None: the game has no such words.
    pub waits: Option<[f64; 2]>,
    /// Empty: the region has no vehicle for that kind.
    pub looks: &'a [Look],
}

/// The transporters of a building; 0: none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sends {
    most: i64,
    /// To a consumer, and to a warehouse.
    usual: [i64; 2],
    /// The same with power. None: power changes nothing.
    powered: Option<[i64; 2]>,
}

/// The carts of all buildings that were asked for.
#[derive(Debug, Default)]
pub struct Carts {
    sends: HashMap<i64, Sends>,
    kinds: HashMap<i64, Kind>,
    /// By the `RegionID` in small letters and the `FeedbackType`.
    looks: HashMap<(String, String), Vec<Look>>,
    plays: Option<[i64; 4]>,
    size: Option<f64>,
    /// What of the game was not found.
    pub lost: Vec<String>,
}

fn number(own: &Entry, path: &str) -> Option<f64> {
    own.value(path).trim().parse().ok()
}

fn whole(own: &Entry, path: &str) -> i64 {
    own.value(path).trim().parse().unwrap_or(0)
}

fn sends(own: &Entry) -> Option<Sends> {
    let factory = whole(own, "logisticnode/transporterasset");
    let most = own.value("logisticnode/transportercountmax").trim().parse().ok()?;
    if own.which() == Which::Anno117 {
        return Some(Sends { most, usual: [factory; 2], powered: None });
    }
    let has_power = !own.value("electrifiable/electricityboost").is_empty()
        && own.number("industrializable/boostedbyindustrialization") != 0.0;
    let powered = has_power.then(|| {
        ["factory", "warehouse"]
            .map(|to| whole(own, &format!("industrializable/transporterindustrialization{to}")))
    });
    let warehouse = whole(own, "factorybase/warehousetransporterasset");
    Some(Sends { most, usual: [factory, warehouse], powered })
}

fn kind(guid: i64, reader: &Reader) -> Option<Kind> {
    let own = reader.entry(guid)?;
    let waits = ["loadingtime", "unloadingtime"]
        .map(|name| number(&own, &format!("transporter7/processingtimes/{name}")));
    let waits = if let [Some(on), Some(off)] = waits { Some([on, off]) } else { None };
    Some(Kind {
        own: Named { guid, name: own.name(), icon: own.icon() },
        feedback: Some(own.value("transporter7/feedbacktype")).filter(|own| !own.is_empty())?,
        capacity: number(&own, "transporter7/transportercapacity"),
        speed: number(&own, "transporter7/transporterspeed"),
        waits,
    })
}

/// The assets of the regions. *all*: the entries of assets.xml, the text *raw*.
pub(crate) fn regions<'a>(
    raw: &'a [u8],
    all: &'a [assets::Entry],
    reader: &'a Reader,
) -> impl Iterator<Item = Entry<'a>> {
    let is_region = |own: &&assets::Entry| {
        raw[own.template_start as usize..own.template_end as usize] == *b"Region"
    };
    all.iter().filter(is_region).filter_map(|own| reader.entry(own.guid))
}

/// How often a unit of a class comes, and what kind it is, where nothing is said.
pub(crate) fn usual_unit(game: &Game) -> Usual {
    let Some(defaults) = inherited::defaults(game) else { return Usual::default() };
    let of = |group, name| inherited::default(&defaults, group, name);
    let weight = of("defaultcontainervalues", "trafficfeedbackclass")
        .and_then(|own| own.child("unitassets")?.value("relativeprobability").trim().parse().ok());
    let unit = of("defaultvalues", "trafficfeedbackunit");
    Usual { weight, unit: unit.and_then(|own| Unit::named(own.value("unittype"))) }
}

/// The units of a *class*. *usual*: what holds where nothing is said.
pub(crate) fn looks(class: &Entry, usual: Usual, reader: &Reader, game: &Game) -> Vec<Look> {
    let items = class.items("trafficfeedbackclass/unitassets");
    let look = items.iter().filter_map(|own| {
        let guid = own.get("unitasset")?.trim().parse().ok()?;
        let weight = own.get("relativeprobability").and_then(|own| own.trim().parse().ok());
        let own = reader.entry(guid)?;
        let file = resolved("", &own.value("trafficfeedbackunit/cfgpath"));
        let unit = own.value("trafficfeedbackunit/unittype");
        Some(Look {
            guid,
            weight: weight.or(usual.weight)?,
            unit: if unit.trim().is_empty() { usual.unit } else { Unit::named(&unit) },
            file: Some(file).filter(|own| game.has(own))?,
        })
    });
    look.collect()
}

fn plays(game: &Game, assets: &[u8]) -> Result<[i64; 4], String> {
    match game.which {
        Which::Anno1800 => states_1800::carts(game, &catalogue::sequence_ids(assets)),
        Which::Anno117 => {
            let properties = game.bytes(catalogue::sources(game.which).properties)?;
            opens_117::carts(game, assets, &String::from_utf8_lossy(&properties))
        }
    }
}

impl Carts {
    /// Those of the *buildings*. *all*: the entries of assets.xml, the text *raw*.
    pub(crate) fn read(
        game: &Game,
        raw: &[u8],
        all: &[assets::Entry],
        reader: &Reader,
        buildings: impl Iterator<Item = i64>,
    ) -> Self {
        let sends: HashMap<i64, Sends> =
            buildings.filter_map(|own| Some((own, sends(&reader.entry(own)?)?))).collect();
        let named = sends.values().flat_map(|own| [Some(own.usual), own.powered]).flatten();
        let named: BTreeSet<i64> = named.flatten().filter(|own| *own != 0).collect();
        let kinds: HashMap<i64, Kind> =
            named.into_iter().filter_map(|own| Some((own, kind(own, reader)?))).collect();
        let feedback: BTreeSet<&str> = kinds.values().map(|own| own.feedback.as_str()).collect();
        let usual = usual_unit(game);
        let mut found = HashMap::new();
        for region in regions(raw, all, reader) {
            let Some(described) = region.linked("region/feedbackdescription") else { continue };
            let id = region.value("region/regionid").to_ascii_lowercase();
            for kind in &feedback {
                let list = "feedbacksessiondescription/logisticconfig/transporterclasses";
                let path = format!("{list}/{}/transporterclass", kind.to_ascii_lowercase());
                if let Some(class) = described.linked(&path) {
                    let looks = looks(&class, usual, reader, game);
                    found.insert((id.clone(), (*kind).to_owned()), looks);
                }
            }
        }
        let plays = plays(game, raw);
        let size = street_units::size(game.which, raw);
        let small = size.is_none().then(|| "NOT FOUND: how large the game draws carts".to_owned());
        let lost = plays.as_ref().err().cloned().into_iter().chain(small).collect();
        Self { sends, kinds, looks: found, plays: plays.ok(), size, lost }
    }

    /// The numbers of the sequences of a cart: standing empty, going empty, standing with a load,
    /// going with one. Not every model has all four. None: NOT FOUND, `lost` says what.
    pub fn sequences(&self) -> Option<[i64; 4]> {
        self.plays
    }

    /// How large the game draws them, against their models (`street_units`). None: NOT FOUND.
    pub fn size(&self) -> Option<f64> {
        self.size
    }

    /// The cart that takes goods from the *building* in the region with that `RegionID`.
    /// *has_power*: the building has power, which gives some of Anno 1800 another cart. None: it
    /// sends none, as a refinery whose oil goes by rail, or the building is not known.
    pub fn of(&self, building: i64, region: &str, to: To, has_power: bool) -> Option<Cart<'_>> {
        let own = self.sends.get(&building)?;
        let guids = own.powered.filter(|_| has_power).unwrap_or(own.usual);
        let kind = self.kinds.get(&guids[to as usize])?;
        // The one for the warehouse is there besides; Anno 117 has the same for both.
        let is_one_more = to == To::Warehouse && guids[0] != guids[1];
        let most = if is_one_more { 1 } else { own.most };
        let looks = self.looks.get(&(region.to_ascii_lowercase(), kind.feedback.clone()));
        Some(Cart {
            own: &kind.own,
            kind: &kind.feedback,
            most,
            capacity: kind.capacity,
            speed: kind.speed,
            waits: kind.waits,
            looks: looks.map_or(&[], Vec::as_slice),
        })
        .filter(|own| own.most > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_building_with_power_sends_another_cart() {
        let kind = |feedback: &str| Kind { feedback: feedback.into(), ..Kind::default() };
        let look = |guid| vec![Look { guid, file: String::new(), weight: 100.0, unit: None }];
        let at = |feedback: &str| ("moderate".to_owned(), feedback.to_owned());
        let carts = Carts {
            sends: HashMap::from([
                (1, Sends { most: 2, usual: [10, 11], powered: Some([12, 13]) }),
                (2, Sends { most: 0, usual: [10, 11], powered: None }),
                (3, Sends { most: 1, usual: [0, 11], powered: None }),
            ]),
            kinds: HashMap::from([
                (10, kind("A")),
                (11, kind("B")),
                (12, kind("C")),
                (13, kind("D")),
            ]),
            looks: HashMap::from([(at("A"), look(20)), (at("B"), look(21)), (at("C"), look(22))]),
            ..Carts::default()
        };
        let of = |guid, to, has_power| {
            let own = carts.of(guid, "Moderate", to, has_power)?;
            Some((own.kind.to_owned(), own.most, own.looks.first().map(|own| own.guid)))
        };
        assert_eq!(of(1, To::Consumer, false), Some(("A".into(), 2, Some(20))));
        assert_eq!(of(1, To::Warehouse, false), Some(("B".into(), 1, Some(21))));
        assert_eq!(of(1, To::Consumer, true), Some(("C".into(), 2, Some(22))));
        // The region has no vehicle for it.
        assert_eq!(of(1, To::Warehouse, true), Some(("D".into(), 1, None)));
        assert_eq!((of(2, To::Consumer, false), of(3, To::Consumer, false)), (None, None));
        assert_eq!(of(4, To::Consumer, false), None);
    }

    /// Which of the four sequences the models of all carts have, and of what they pull.
    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_carts_have_their_sequences() {
        use crate::{cfg::Node, mounts::Mounts, sequence::Sequences, whole_chain::Chains};
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let carts = Chains::read(&game).unwrap().carts;
            let plays = carts.sequences();
            println!("PLAYS {:?}: {plays:?} {:?}", game.which, carts.lost);
            let plays = plays.unwrap();
            assert_eq!(
                plays,
                match game.which {
                    Which::Anno1800 => [1000, 2000, 6000, 6001],
                    Which::Anno117 => [218137345, 234914561, 218137346, 234914562],
                }
            );
            let mounts = Mounts::read(&game).unwrap();
            let has = |file: &str| {
                let text = game.bytes(&game.loaded_cfg(file)).unwrap();
                let all = Sequences::read(&Node::read(&String::from_utf8_lossy(&text))).all;
                plays.map(|id| all.iter().any(|own| own.id == id))
            };
            let looks = carts.looks.values().flatten();
            let files: BTreeSet<&str> = looks.map(|own| own.file.as_str()).collect();
            assert!(!files.is_empty());
            for file in files {
                println!("HAS {:?} {file}", has(file));
                for own in mounts.pulled(file, &game).all {
                    println!("  PULLS {:?} {}", has(&own.cfg), own.cfg);
                }
                // Each can stand and go empty.
                assert!(has(file)[..2].iter().all(|own| *own), "{file}");
            }
        }
    }
}
