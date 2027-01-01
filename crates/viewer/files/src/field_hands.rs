//! Who works on the fields of a farm, both games, each by its own exe and files.
//!
//! The way through the assets, in both: the region's `FeedbackDescription` lists the farms
//! (`FarmFieldConfig/FarmFieldBuildings`), each with its `PersonSpawners`: a class of units, how
//! many come (`Amount_Default`) and how long one works in one place. What an entry leaves out
//! stands in properties.xml. The class lists the units as for the carts (`carts`).
//!
//! How many, in both games with the same formula (Anno 1800 0x140beee17, Anno 117 0x143d4a7b2; read
//! 2026-12-29): `round(amount * max(min(2, fields / limit), P kept from 1 to 2) * min(1, P))`, a
//! half away from zero, P the productivity of the farm. A farm at full work (P = 1) with no more
//! fields than its limit has the amount itself, also with few fields: that is what is used here.
//!
//! Anno 1800, read in its exe on 2026-12-29:
//! - Round of a hand 0x1418699d0: walk to a random point in the rectangle around a random module of
//!   the farm (0x141869b47 which one, 0x141869ba6 the rectangle), work there, walk to the next. It
//!   never goes home. Work lasts from `WorkingSequenceTimeMin` to `Max`.
//! - What it plays there (0x141869dc0): one of `SuitableWorkSequences` by chance; a model without
//!   that sequence plays the one at place 1 instead (`RESTS`). On the way: 0x14186d112, the place
//!   that the woodcutters have.
//! - With a tractor barn that works come `Amount_RegularTractor` in their place (0x140beee60).
//!
//! Anno 117, read in its exe on 2026-12-29 (another rule):
//! - Round 0x143e314f0: a worker appears on the field itself, walks 0.5 to 3 tiles (`WANDERS`) to a
//!   point on it, for which it tries five times (0x143e1a8e0), and works there. After the n-th
//!   piece of work a number from 0 to 100 is drawn, and below 5 n it leaves (`LEAVES`); another
//!   comes for it.
//! - It plays event 7 at work (0x143e31ac7) and event 2 on the way (0x143e31895).
//!
//! In both one fades in for 700 ms and out for 1300 (0x140c087c0, 0x143d644b0).
//!
//! The vehicles of Anno 1800 (`VehicleSpawners`) are of `farm_vehicles`.
//!
//! LEFT OUT: the
//! factor of the number of people by the quality setting, and that nobody works in a sandstorm or
//! the like (Anno 117, 0x143d4a5f4: which weather was not read).
use std::collections::HashMap;

use crate::assets::{Reading, Wanted};
use crate::carts::{Look, looks, regions, usual_unit};
use crate::cfg::Node;
use crate::facts::entry::Reader;
use crate::farm_vehicles::{self, Drives, Limits, Vehicle};
use crate::game::{Game, Which};
use crate::operands::{loads, written};
use crate::program::Program;
use crate::{assets, catalogue, inherited, opens_117, states_1800, street_units, woodcutters};

const DESCRIBED: &str = "feedbacksessiondescription";
const LIST: &str = "feedbacksessiondescription/farmfieldconfig/farmfieldbuildings";
const PEOPLE: &str = "personspawners";
const VEHICLES: &str = "vehiclespawners";

/// Take the time in which one that leaves is gone, and that in which one who comes is there.
const FADES_1800: (u64, &str) =
    (0x1_40C0_880D, "41b9????????eb0641b9????????0f57c90f57c0f3490f2ac1");
const FADES_117: (u64, &str) = (0x1_43D6_44FD, "41b9????????eb0641b9????????c5f857c0c4c1fa2ac1");
/// Anno 1800: takes the place of the sequence for a model that lacks the one it was to play.
const RESTS: (u64, &str) = (0x1_4186_9F09, "bb????????488b4e104038694e7509");
/// Anno 117: take the event of the way, and that of the work.
const WALKS: (u64, &str) = (0x1_43E3_1895, "41b9????????c64424500148897c244848897c2440c644243800");
const WORKS: (u64, &str) = (0x1_43E3_1AC7, "ba????????488d8580000000488944243848");
/// Load the farthest and the least way to the next place.
const WANDERS: (u64, &str) = (0x1_43E3_1749, "c5fa1015????????c5fa100d????????488b4958");
/// Stores how often it tries to find one.
const TRIES: (u64, &str) = (0x1_43E3_1788, "c7442420????????c5f828d84c8d4560");
/// Multiplies the drawn number, a share of 2^32, by how many there are; then the pieces of work
/// done by one more than the scale in the last byte but four.
const LEAVES: (u64, &str) = (0x1_43E3_15EE, "486bd1??48c1ea208b47608d0c??3bd17304");

/// Some who come together.
#[derive(Clone, Debug, PartialEq)]
pub struct Hands {
    pub looks: Vec<Look>,
    pub many: u32,
    /// The same while a tractor of the farm works; None: Anno 117.
    pub with_tractor: Option<u32>,
    /// So long one works in a place, at least and at most, in thousandths of a second.
    pub works_for: [f64; 2],
    /// What they play at work: one of these by chance. Empty: `Rules::works`.
    pub works: Vec<i64>,
}

/// Anno 117: how one finds its next place, and when it has done enough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanders {
    /// In tiles.
    pub least: f64,
    pub most: f64,
    pub tries: u32,
    /// Of so many numbers one is drawn after each piece of work; it leaves below so many for each
    /// piece that it has done.
    pub of: u32,
    pub each: u32,
}

/// What all of them do.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// The numbers of the sequences on the way; a model plays the first that it has.
    pub walks: Vec<i64>,
    /// At work where `Hands::works` says none (Anno 117), or for a model without that (Anno 1800).
    pub works: Vec<i64>,
    /// Thousandths of a second.
    pub comes: f64,
    pub goes: f64,
    /// None: Anno 1800, where they go from field to field and never leave.
    pub wanders: Option<Wanders>,
}

/// Who works on the fields, by the number of the farm.
#[derive(Debug, Default)]
pub struct FieldHands {
    farms: HashMap<i64, Vec<Hands>>,
    /// What drives for them, and how many fields each may have; Anno 1800.
    vehicles: HashMap<i64, (Vec<Vehicle>, Limits)>,
    pub drives: Option<Drives>,
    pub rules: Option<Rules>,
    /// How large the game draws them, against their models; None: NOT FOUND.
    pub size: Option<f64>,
    /// What of the game was not found.
    pub lost: Vec<String>,
}

fn rules(game: &Game, raw: &[u8]) -> Result<Rules, String> {
    let program = Program::open(&game.exe())?;
    let missing = || "NOT FOUND: how the workers on a field go about".to_owned();
    let whole = |own: [u8; 4]| f64::from(i32::from_le_bytes(own));
    match game.which {
        Which::Anno1800 => {
            let found = || {
                let [goes, comes] = written(&program, FADES_1800.0, FADES_1800.1, [2, 10])?;
                let (at, code) = woodcutters::WALKS;
                let [walks] = written(&program, at, code, [9])?;
                let [rests] = written(&program, RESTS.0, RESTS.1, [1])?;
                Some(([walks, rests].map(u32::from_le_bytes), [comes, goes].map(whole)))
            };
            let (places, [comes, goes]) = found().ok_or_else(missing)?;
            let listed = catalogue::sequence_ids(raw);
            let [walks, rests] = states_1800::numbers(places, game, &listed)?;
            Ok(Rules { walks: vec![walks], works: vec![rests], comes, goes, wanders: None })
        }
        Which::Anno117 => {
            let found = || {
                let [goes, comes] = written(&program, FADES_117.0, FADES_117.1, [2, 10])?;
                let [walks] = written(&program, WALKS.0, WALKS.1, [2])?;
                let [works] = written(&program, WORKS.0, WORKS.1, [1])?;
                let [most, least] = loads(&program, WANDERS.0, WANDERS.1, [8, 16])?;
                let [tries] = written(&program, TRIES.0, TRIES.1, [4])?;
                let [of, scale] = written(&program, LEAVES.0, LEAVES.1, [3, 13])?;
                let each = 1 + (1 << (scale[0] >> 6));
                let tries = u32::from_le_bytes(tries);
                let wanders = Wanders { least, most, tries, of: of[0].into(), each };
                Some(([walks, works].map(whole), [comes, goes].map(whole), wanders))
            };
            let (events, [comes, goes], wanders) = found().ok_or_else(missing)?;
            let properties = game.bytes(catalogue::sources(game.which).properties)?;
            let properties = String::from_utf8_lossy(&properties);
            let events = events.map(|own| own as i64);
            let [walks, works] = opens_117::shown(game, raw, &properties, events)?;
            Ok(Rules { walks, works, comes, goes, wanders: Some(wanders) })
        }
    }
}

/// What an entry of that *list* has where it says nothing.
fn usual(game: &Game, list: &str) -> Option<Node> {
    let all = inherited::defaults(game)?;
    let own = inherited::default(&all, "defaultcontainervalues", DESCRIBED)?;
    own.find("farmfieldbuildings")?.find(list).cloned()
}

impl FieldHands {
    /// Err: what of the game was not readable.
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = catalogue::sources(game.which).assets;
        let raw = game.bytes(from)?;
        let wanted = Wanted::new(b"", b"<FarmFieldConfig>").ok_or("no tags")?;
        let all = assets::entries(&raw, &wanted, Reading::Bytes);
        let all = all.ok_or_else(|| format!("{from}: not readable"))?;
        let reader = Reader::new(game, &raw, &all)?;
        let missing = "NOT FOUND: what a farm has where nothing is said";
        let usual_vehicle = usual(game, VEHICLES).unwrap_or_default();
        let usual = usual(game, PEOPLE).ok_or(missing)?;
        let unit = usual_unit(game);
        let is_1800 = game.which == Which::Anno1800;
        let listed = if is_1800 { catalogue::sequence_ids(&raw) } else { Vec::new() };
        let mut found = Self::default();
        if is_1800 {
            match Drives::read(game, &reader) {
                Ok(own) => found.drives = Some(own),
                Err(why) => found.lost.push(why),
            }
        }
        let hands = |own: &Node| {
            let text = |name: &str| match own.value(name) {
                "" => usual.value(name).trim().to_owned(),
                own => own.trim().to_owned(),
            };
            let number = |name: &str| text(name).parse::<u32>().ok();
            let class = reader.entry(text("unitclass").parse().ok()?)?;
            let times = [number("workingsequencetimemin")?, number("workingsequencetimemax")?];
            let works = text("suitableworksequences").to_lowercase();
            let numbered = |name: &str| listed.iter().find(|own| own.0 == name).map(|own| own.1);
            Some(Hands {
                looks: looks(&class, unit, &reader, game),
                many: number("amount_default")?,
                with_tractor: number("amount_regulartractor").filter(|_| is_1800),
                works_for: times.map(f64::from),
                works: works.split(';').filter_map(|own| numbered(own.trim())).collect(),
            })
        };
        for region in regions(&raw, &all, &reader) {
            let Some(described) = region.linked("region/feedbackdescription") else { continue };
            for own in described.whole_items(LIST) {
                let Ok(building) = own.value("building").trim().parse::<i64>() else { continue };
                // A farm of several regions has those of the first.
                if found.farms.contains_key(&building) {
                    continue;
                }
                let items = |name: &str| own.child(name).map_or(&[][..], |own| &own.children);
                let people = items(PEOPLE).iter().filter_map(hands).collect();
                found.farms.insert(building, people);
                let vehicles = items(VEHICLES);
                let (Some(drives), false) = (&found.drives, vehicles.is_empty()) else { continue };
                let read = |own| farm_vehicles::vehicle(own, &usual_vehicle, unit, &reader, game);
                let all: Option<Vec<Vehicle>> = vehicles.iter().map(read).collect();
                match (all, drives.limits(building, &reader)) {
                    (Some(all), Some(limits)) => {
                        found.vehicles.insert(building, (all, limits));
                    }
                    _ => found.lost.push(format!("NOT FOUND: what drives for farm {building}")),
                }
            }
        }
        let (rules, size) = (rules(game, &raw), street_units::size(game.which, &raw));
        let small = size.is_none().then(|| "NOT FOUND: how large the game draws them".to_owned());
        found.lost.extend(rules.as_ref().err().cloned().into_iter().chain(small));
        (found.rules, found.size) = (rules.ok(), size);
        Ok(found)
    }

    /// Who works for that *farm*; empty: nobody.
    pub fn of(&self, farm: i64) -> &[Hands] {
        self.farms.get(&farm).map_or(&[], Vec::as_slice)
    }

    /// What drives for that *farm* in the game, and how many fields it may have.
    pub fn vehicles(&self, farm: i64) -> (&[Vehicle], Limits) {
        self.vehicles.get(&farm).map_or((&[], Limits::default()), |own| (&own.0, own.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::Sequences;

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_farms_have_their_hands() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = FieldHands::read(&game).unwrap();
            println!("HANDS {:?} {:?} {:?} {:?}", game.which, own.rules, own.size, own.lost);
            let mut all: Vec<_> = own.farms.iter().collect();
            all.sort_by_key(|own| own.0);
            let rules = own.rules.as_ref().unwrap();
            for (farm, hands) in &all {
                let (cars, limits) = own.vehicles(**farm);
                println!("  {farm}: {limits:?}");
                for car in cars {
                    let looks: Vec<_> =
                        car.looks.iter().map(|own| (&own.0.file, own.0.weight, own.1)).collect();
                    println!("    {:?} {:?} cuts {} {looks:?}", car.kind, car.many, car.cuts);
                    assert!(!car.looks.is_empty());
                }
                for one in *hands {
                    let guids: Vec<_> = one.looks.iter().map(|own| own.guid).collect();
                    let Hands { many, with_tractor, works_for, works, .. } = one;
                    println!("    {many} {with_tractor:?} {works_for:?} {works:?} {guids:?}");
                    assert!(*many > 0 && works_for[0] < works_for[1]);
                }
            }
            let farm = if game.which == Which::Anno1800 { 1_010_262 } else { 2_693 };
            assert!(!own.of(farm).is_empty() && own.of(1).is_empty());
            println!("  {:?}", own.drives);
            assert_eq!(own.drives.is_some(), game.which == Which::Anno1800);
            assert_eq!([rules.comes, rules.goes], [700.0, 1300.0]);
            if game.which == Which::Anno1800 {
                let [hands] = own.of(farm) else { panic!("{:?}", own.of(farm)) };
                assert_eq!((hands.many, hands.with_tractor), (8, Some(4)));
                assert_eq!(
                    (hands.works_for, &hands.works[..]),
                    ([3e4, 6e4], &[3002, 3003, 3004][..])
                );
                assert_eq!((&rules.walks[..], &rules.works[..]), (&[2000][..], &[1000][..]));
                assert_eq!(own.of(1_010_329)[0].many, 12);
            } else {
                let many: u32 = own.of(farm).iter().map(|own| own.many).sum();
                assert_eq!((many, own.of(farm)[0].works_for), (14, [1e4, 4e4]));
                let wanders = Wanders { least: 0.5, most: 3.0, tries: 5, of: 101, each: 5 };
                assert_eq!(rules.wanders, Some(wanders));
                assert!(rules.walks.contains(&100_694_785) && rules.works.contains(&251_691_777));
            }
            let mut files: Vec<_> = all.iter().flat_map(|own| own.1).collect();
            files.dedup();
            let mut seen = std::collections::BTreeSet::new();
            for (one, look) in
                files.iter().flat_map(|own| own.looks.iter().map(move |at| (own, at)))
            {
                if !seen.insert(&look.file) {
                    continue;
                }
                let text = game.bytes(&game.loaded_cfg(&look.file)).unwrap();
                let has = Sequences::read(&Node::read(&String::from_utf8_lossy(&text))).all;
                let which = |wanted: &[i64]| -> Vec<i64> {
                    let has = |id: &&i64| has.iter().any(|own| own.id == **id);
                    wanted.iter().filter(has).copied().collect()
                };
                let walks = which(&rules.walks);
                let speed = has.iter().find(|own| Some(&own.id) == walks.first());
                let speed = speed.map(|own| own.speed);
                let works = [which(&one.works), which(&rules.works)];
                println!("  {}: {walks:?} at {speed:?}, {works:?}", look.file);
            }
        }
    }
}
