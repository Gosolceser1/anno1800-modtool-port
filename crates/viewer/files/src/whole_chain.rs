//! A production chain with everything that stands in it, from the first building to the last: each
//! with what makes it whole (`whole_building`: its spot, second piece, modules, ground, fertility),
//! what it takes and makes, and what it hands to the next. Both games, each by its own assets.xml.
//!
//! Which buildings are in a chain and who delivers to whom says the chain of the build menu
//! (`build_menu`). What a building takes and makes says its asset in `FactoryBase`
//! (`FactoryInputs`, `FactoryOutputs`: `Product` and `Amount`; `CycleTime`: seconds). Who takes the
//! goods of a building is not said by name: here it is the first one after it in its line of the
//! chain that takes a product which it makes, and all such products go there. Who stands between
//! the two (the railway, the store and the harbour of the oil) makes and takes nothing by its
//! asset; nothing is claimed of what it does with the goods. Made and taken is by itself, or:
//! - a module works by itself: the pasture of the nandus makes the feathers, a silo takes corn;
//! - while a DLC is active the game builds another asset in place of one (`DlcController`,
//!   `ReplaceBuildingsWhenDLCisActive`): with New World Rising the pasture that makes milk.
//!
//! A building of Anno 1800 that is set to a recipe is an asset of its own; the chains name that one.
//!
//! Six chains of Anno 117 begin with no building but with a good, the obsidian (145102, template
//! `Product`), which the next one takes: it is handed over as what it is, and nobody makes it.
//!
//! How many buildings feed one of the next: no file says it, both games leave it to the player. It
//! follows from how they count the goods of a building in a minute, taken and made alike:
//!     60000 / (CycleTime * 1000) * Amount * productivity
//! (Anno 1800: 0x140d5347d taken, 0x140d53591 made; Anno 117: 0x1437219b2 and 0x143721bac; both
//! found again by the tag `CycleTime`; docs/shared/fixes/assets-and-packages.md, jobs 108 and 109.)
//! For two buildings at the same productivity all but the amounts and seconds cancels out. So the
//! numbers here hold with everything at 100 %: all modules, the ground free, no items, no
//! electricity. No asset of either game has a `BaseProductivity` of its own; all have 100.
//! With a silo, a tractor barn or power (Anno 1800): `Chains::whole_with` and `helps`.
use std::collections::HashMap;

use crate::assets::{self, Reading, Wanted};
use crate::build_menu::{Entries, Kind, Menu, Named, Region, Step};
use crate::carts::Carts;
use crate::catalogue::sources;
use crate::facts::entry::{Entry, Reader};
use crate::game::Game;
use crate::helps::{Added, Helps, Speed};
use crate::modules::Owners;
use crate::whole_building::{Spots, Whole};
use crate::work_area::Areas;

/// A product, and how much of it at once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ware {
    pub product: Named,
    /// None: the data names none.
    pub amount: Option<f64>,
}

/// What a building does with goods.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Works {
    pub takes: Vec<Ware>,
    pub makes: Vec<Ware>,
    /// `CycleTime`: how long it works on that, in seconds. None: it makes and takes nothing.
    pub seconds: Option<f64>,
}

/// By what a building takes or makes something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Itself,
    /// A module of it, or what the game builds in its place (`Chains::instead`).
    Module(i64),
}

/// What the game builds in place of something while a DLC is active.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Instead {
    pub dlc: Named,
    pub of: i64,
    pub comes: Named,
}

/// One product that goes from a building to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Handed {
    pub product: Named,
    /// Who takes it, a place in the list of stages.
    pub to: usize,
    /// How much the one makes at once, and the other takes. Made None: the one is the good itself.
    pub made: Option<f64>,
    pub taken: Option<f64>,
    /// By what the one makes it, and by what the other takes it.
    pub by: [By; 2],
    /// How many that make it keep one busy that takes it, each at its `Stage::speed`: `needs`.
    pub needs: Option<f64>,
}

/// How many that make *made* in some seconds one keeps busy that takes *taken* in its seconds.
fn needs(made: (Option<f64>, Option<f64>), taken: (Option<f64>, Option<f64>)) -> Option<f64> {
    let in_a_second = |(amount, seconds): (Option<f64>, Option<f64>)| {
        Some(amount? / seconds?).filter(|own| own.is_finite() && *own > 0.0)
    };
    Some(in_a_second(taken)? / in_a_second(made)?)
}

/// A building of the chain.
#[derive(Debug)]
pub struct Stage<'a> {
    pub building: &'a Named,
    /// The file of its first look. None: its asset names none.
    pub look: Option<&'a str>,
    /// How many steps are between it and the end: 0 for the last building.
    pub steps: usize,
    /// Its customer, a place in the list of stages. None: the last building, and those who help.
    pub next: Option<usize>,
    /// How many of it stand for one last building, each at its speed. None: the goods do not say
    /// it, or a module makes or takes them, of which a building can have many.
    pub many: Option<f64>,
    /// What goes on from it. Empty with a customer: the goods of the two say nothing of it.
    pub hands: Vec<Handed>,
    /// What it takes itself and nobody in the chain makes for it. A ware without an amount is no
    /// good that is carried: the deposit of a mine, the ground of an orchard.
    pub lacks: Vec<Ware>,
    pub works: &'a Works,
    /// What can make it faster than 100 %, and how fast it is here.
    pub helps: Helps,
    pub speed: Speed,
    pub whole: Whole<'a>,
}

/// A chain in the order in which the goods go: who delivers stands before who takes.
#[derive(Debug)]
pub struct Chain<'a> {
    pub own: &'a Named,
    pub stages: Vec<Stage<'a>>,
    /// Those who help and deliver nothing (`SupportBuildings`), with who delivers to them.
    pub help: Vec<Stage<'a>>,
}

/// All chains of the build menu, and what is known of their buildings.
#[derive(Debug)]
pub struct Chains {
    pub menu: Menu,
    /// By the number of the building or of a module.
    pub works: HashMap<i64, Works>,
    /// What makes them faster, by the same number.
    pub helps: HashMap<i64, Helps>,
    /// What a DLC puts in place of something else.
    pub instead: Vec<Instead>,
    /// The carts that bring the goods, by the number of the building.
    pub carts: Carts,
    owners: Owners,
    areas: Areas,
    spots: Spots,
}

/// The chains below *entries*, each with its last step and those who help.
fn below<'a>(entries: &'a [Entries], found: &mut Vec<(&'a Named, &'a Step, &'a [Step])>) {
    for own in entries {
        match &own.kind {
            Kind::Category(inside) => below(inside, found),
            Kind::Chain(last, help) if found.iter().all(|known| known.0.guid != own.own.guid) => {
                found.push((&own.own, last, help));
            }
            Kind::Chain(..) | Kind::Building(_) => {}
        }
    }
}

/// All chains of the *menu*, each once.
fn chains(menu: &Menu) -> Vec<(&Named, &Step, &[Step])> {
    let mut found = Vec::new();
    menu.regions.iter().flat_map(|own| &own.lists).for_each(|own| below(&own.entries, &mut found));
    found
}

fn guid(text: Option<&String>) -> Option<i64> {
    text?.trim().parse().ok().filter(|own| *own != 0)
}

/// The asset with that number, by what the game shows of it.
fn named(guid: i64, reader: &Reader) -> Named {
    let own = reader.entry(guid);
    own.map_or(Named { guid, ..Named::default() }, |own| Named {
        guid,
        name: own.name(),
        icon: own.icon(),
    })
}

fn works(entry: &Entry, reader: &Reader) -> Works {
    let wares = |list: &str| {
        let items = entry.items(list);
        let ware = items.iter().filter_map(|own| {
            let product = named(guid(own.get("product"))?, reader);
            let amount = own.get("amount").and_then(|own| own.trim().parse().ok());
            Some(Ware { product, amount })
        });
        ware.collect::<Vec<_>>()
    };
    let (takes, makes) = (wares("factorybase/factoryinputs"), wares("factorybase/factoryoutputs"));
    let seconds = entry.value("factorybase/cycletime").trim().parse().ok();
    let is_idle = takes.is_empty() && makes.is_empty();
    Works { takes, makes, seconds: seconds.filter(|_| !is_idle) }
}

/// The buildings of a step and of all that deliver to it.
fn numbers(step: &Step, found: &mut Vec<i64>) {
    found.push(step.building.guid);
    step.from.iter().for_each(|own| numbers(own, found));
}

/// What a DLC puts in place of something else.
fn instead(all: &[assets::Entry], raw: &[u8], reader: &Reader) -> Vec<Instead> {
    let is_own = |own: &&assets::Entry| {
        raw[own.template_start as usize..own.template_end as usize] == *b"DlcController"
    };
    let lists = all.iter().filter(is_own).filter_map(|own| reader.entry(own.guid));
    let items = lists.flat_map(|own| own.items("dlccontroller/replacebuildingswhendlcisactive"));
    let instead = items.filter_map(|own| {
        Some(Instead {
            dlc: named(guid(own.get("activedlc"))?, reader),
            of: guid(own.get("normalbuilding"))?,
            comes: named(guid(own.get("replacementbuilding"))?, reader),
        })
    });
    instead.collect()
}

/// By the number of a building or a module: what it does, and what makes it faster.
type Does = HashMap<i64, (Works, Helps)>;

/// What the buildings of all chains do, and their modules; `Instead`, and the carts.
fn all_works(
    game: &Game,
    menu: &Menu,
    owners: &Owners,
) -> Result<(Does, Vec<Instead>, Carts), String> {
    let from = sources(game.which);
    let raw = game.bytes(from.assets)?;
    let wanted = Wanted::new(b"", b"<FactoryBase>").ok_or("no tags")?;
    let all = assets::entries(&raw, &wanted, Reading::Bytes);
    let all = all.ok_or_else(|| format!("{}: not readable", from.assets))?;
    let reader = Reader::new(game, &raw, &all)?;
    let instead = instead(&all, &raw, &reader);
    let mut waiting: Vec<i64> = instead.iter().map(|own| own.comes.guid).collect();
    for (_, last, help) in chains(menu) {
        std::iter::once(last).chain(help).for_each(|own| numbers(own, &mut waiting));
    }
    let mut found = HashMap::new();
    while let Some(guid) = waiting.pop() {
        if !found.contains_key(&guid)
            && let Some(entry) = reader.entry(guid)
        {
            let own = (works(&entry, &reader), Helps::read(&entry, &reader));
            let modules = owners.numbered(guid).into_iter().flat_map(|own| &own.modules);
            waiting.extend(modules.map(|own| own.guid));
            found.insert(guid, own);
        }
    }
    let carts = Carts::read(game, &raw, &all, &reader, found.keys().copied());
    Ok((found, instead, carts))
}

impl Chains {
    /// Err: what of the game was not readable.
    pub fn read(game: &Game) -> Result<Self, String> {
        std::thread::scope(|threads| {
            let owners = threads.spawn(|| Owners::read(game));
            let areas = threads.spawn(|| Areas::read(game));
            let spots = threads.spawn(|| Spots::read(game));
            let menu = Menu::read(game)?;
            let failed = |_| "reading what belongs to the buildings broke off".to_owned();
            let owners = owners.join().map_err(failed)??;
            let (works, instead, carts) = all_works(game, &menu, &owners)?;
            Ok(Self {
                menu,
                helps: works.iter().map(|(guid, own)| (*guid, own.1)).collect(),
                works: works.into_iter().map(|(guid, own)| (guid, own.0)).collect(),
                instead,
                carts,
                owners,
                areas: areas.join().map_err(failed)??,
                spots: spots.join().map_err(failed)??,
            })
        })
    }

    /// The numbers and names of all chains, in the order of the menu.
    pub fn all(&self) -> Vec<&Named> {
        chains(&self.menu).into_iter().map(|own| own.0).collect()
    }

    /// The regions whose menu has the chain with that number, in the order of the menu.
    pub fn regions(&self, guid: i64) -> Vec<&Region> {
        let has = |own: &&Region| {
            let mut found = Vec::new();
            own.lists.iter().for_each(|own| below(&own.entries, &mut found));
            found.iter().any(|own| own.0.guid == guid)
        };
        self.menu.regions.iter().filter(has).collect()
    }

    /// Everything that stands in the chain with that number, all at 100 %. None: the menu has no
    /// such chain.
    pub fn whole(&self, guid: i64) -> Option<Chain<'_>> {
        self.whole_with(guid, Added::default())
    }

    /// The same with what the player *added* to each building that has a use for it.
    pub fn whole_with(&self, guid: i64, added: Added) -> Option<Chain<'_>> {
        let (own, last, help) = chains(&self.menu).into_iter().find(|own| own.0.guid == guid)?;
        let mut stages = Vec::new();
        self.add(last, 0, added, &mut stages);
        self.flow(&mut stages);
        let mut helps = Vec::new();
        for own in help {
            self.add(own, 0, added, &mut helps);
        }
        self.flow(&mut helps);
        Some(Chain { own, stages, help: helps })
    }

    /// All ways in which a building takes and makes something, itself first.
    fn ways(&self, guid: i64) -> Vec<(By, &Works)> {
        let own = self.works.get(&guid);
        let modules = self.owners.numbered(guid).into_iter().flat_map(|own| &own.modules);
        let modules = modules.flat_map(|module| {
            let instead = self.instead.iter().filter(|own| own.of == module.guid);
            std::iter::once(module.guid).chain(instead.map(|own| own.comes.guid))
        });
        let ways = std::iter::once(By::Itself).chain(modules.map(By::Module));
        let works = |way: By| match way {
            By::Itself => own,
            By::Module(guid) => self.works.get(&guid),
        };
        let ways = ways.filter_map(|own| Some((own, works(own)?)));
        ways.filter(|own| own.1.seconds.is_some()).collect()
    }

    /// What *one* makes, or is, and *other*, the stage *to*, takes: each product once, by the first
    /// way. The speed is that of the building; a module works at 100 %.
    fn handed(&self, [one, other]: [&Stage; 2], to: usize) -> Vec<Handed> {
        let speeds = [one.speed, other.speed];
        let [one, other] = [one, other].map(|own| own.building.guid);
        let speed = |by: By, own: Speed| if by == By::Itself { own } else { Speed::default() };
        let mut found: Vec<Handed> = Vec::new();
        for (by, makes) in self.ways(one) {
            for (of, takes) in self.ways(other) {
                for made in &makes.makes {
                    let is_it = |own: i64| own == made.product.guid;
                    let taken = takes.takes.iter().find(|own| is_it(own.product.guid));
                    let is_new = found.iter().all(|own| !is_it(own.product.guid));
                    if let Some(taken) = taken.filter(|_| is_new) {
                        found.push(Handed {
                            product: made.product.clone(),
                            to,
                            made: made.amount,
                            taken: taken.amount,
                            by: [by, of],
                            needs: needs(
                                (
                                    made.amount.map(|own| speed(by, speeds[0]).makes(own)),
                                    makes.seconds,
                                ),
                                (
                                    taken.amount.map(|own| speed(of, speeds[1]).takes(own)),
                                    takes.seconds,
                                ),
                            ),
                        });
                    }
                }
            }
        }
        for (of, takes) in self.ways(other) {
            let own = takes.takes.iter().find(|own| own.product.guid == one);
            if let Some(own) = own.filter(|_| found.is_empty()) {
                let (product, taken) = (own.product.clone(), own.amount);
                let by = [By::Itself, of];
                found.push(Handed { product, to, made: None, taken, by, needs: None });
            }
        }
        found
    }

    /// What goes from one of the *stages* to another, and what is not made in the chain.
    fn flow(&self, stages: &mut [Stage]) {
        for place in 0..stages.len() {
            let mut next = stages[place].next;
            while let Some(to) = next
                && stages[place].hands.is_empty()
            {
                stages[place].hands = self.handed([&stages[place], &stages[to]], to);
                next = stages[to].next;
            }
        }
        for place in 0..stages.len() {
            let comes = stages.iter().flat_map(|own| &own.hands).filter(|own| own.to == place);
            let comes: Vec<i64> = comes.map(|own| own.product.guid).collect();
            let takes = stages[place].works.takes.iter();
            let lacks = takes.filter(|own| !comes.contains(&own.product.guid)).cloned();
            stages[place].lacks = lacks.collect();
        }
        // A customer stands behind those who deliver to it.
        for place in (0..stages.len()).rev() {
            let own = &stages[place];
            let of = |own: &Handed| {
                let is_whole = own.by == [By::Itself; 2];
                Some(own.needs.filter(|_| is_whole)? * stages[own.to].many?)
            };
            let all: Option<Vec<f64>> = own.hands.iter().map(of).collect();
            let most = all.and_then(|own| own.into_iter().reduce(f64::max));
            stages[place].many = if own.next.is_none() { Some(1.0) } else { most };
        }
    }

    /// Adds those who deliver to a *step*, then the building of the step. Gives back its place.
    fn add<'a>(
        &'a self,
        step: &'a Step,
        steps: usize,
        added: Added,
        found: &mut Vec<Stage<'a>>,
    ) -> usize {
        static NOTHING: Works = Works { takes: Vec::new(), makes: Vec::new(), seconds: None };
        let from = step.from.iter().map(|own| self.add(own, steps + 1, added, found));
        let from: Vec<usize> = from.collect();
        let (own, place) = (step.building.guid, found.len());
        let helps = self.helps.get(&own).copied().unwrap_or_default();
        from.into_iter().for_each(|one| found[one].next = Some(place));
        found.push(Stage {
            building: &step.building,
            look: step.look.as_deref(),
            steps,
            next: None,
            many: None,
            hands: Vec::new(),
            lacks: Vec::new(),
            works: self.works.get(&own).unwrap_or(&NOTHING),
            helps,
            speed: helps.speed(added),
            whole: self.spots.whole(own, &self.owners, &self.areas),
        });
        place
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::carts::To;
    use crate::game::Which;
    use crate::modules::{Module, Owner};

    fn ware(guid: i64, amount: f64) -> Ware {
        Ware { product: Named { guid, ..Named::default() }, amount: Some(amount) }
    }

    fn step(guid: i64, from: Vec<Step>) -> Step {
        Step { building: Named { guid, ..Named::default() }, look: None, from }
    }

    /// 1 takes 20 and 21; 2 makes 20 out of 30, which 3 makes. 5 carries what 7
    /// has, whose module 60 makes 21 where a DLC puts 61 in its place.
    #[test]
    fn who_delivers_stands_before_who_takes() {
        let works = |takes: &[Ware], makes: &[Ware]| Works {
            takes: takes.to_vec(),
            makes: makes.to_vec(),
            seconds: Some(30.0),
        };
        let modules = vec![Module { guid: 60, ..Module::default() }];
        let mut owners = Owners::default();
        owners.all.push(Owner { guid: 7, modules, ..Owner::default() });
        let mut chains = Chains {
            menu: Menu::default(),
            works: HashMap::from([
                (1, works(&[ware(20, 2.0), ware(21, 1.0)], &[ware(10, 1.0)])),
                (2, works(&[ware(30, 1.0)], &[ware(20, 1.0)])),
                (3, works(&[], &[ware(30, 3.0)])),
                (7, works(&[], &[ware(40, 1.0)])),
                (61, works(&[], &[ware(21, 5.0)])),
            ]),
            helps: HashMap::new(),
            instead: vec![Instead {
                of: 60,
                comes: Named { guid: 61, ..Named::default() },
                ..Instead::default()
            }],
            carts: Carts::default(),
            owners,
            areas: Areas::empty(Which::Anno1800),
            spots: Spots::default(),
        };
        let carried = step(5, vec![step(7, Vec::new())]);
        let last = step(1, vec![step(2, vec![step(3, Vec::new())]), carried]);
        let mut found = Vec::new();
        assert_eq!(chains.add(&last, 0, Added::default(), &mut found), 4);
        chains.flow(&mut found);
        let order = found.iter().map(|own| (own.building.guid, own.steps, own.next));
        let expected =
            [(3, 2, Some(1)), (2, 1, Some(4)), (7, 2, Some(3)), (5, 1, Some(4)), (1, 0, None)];
        assert_eq!(order.collect::<Vec<_>>(), expected);
        let hands = |place: usize| {
            let own = found[place].hands.iter();
            own.map(|own| (own.product.guid, own.to, own.made, own.by)).collect::<Vec<_>>()
        };
        assert_eq!(hands(0), [(30, 1, Some(3.0), [By::Itself; 2])]);
        assert_eq!(hands(1), [(20, 4, Some(1.0), [By::Itself; 2])]);
        assert_eq!(hands(2), [(21, 4, Some(5.0), [By::Module(61), By::Itself])]);
        // 1 takes two of what 2 makes one of; 3 makes three of what 2 takes one of.
        let many: Vec<_> = found.iter().map(|own| own.many).collect();
        assert_eq!(many, [Some(2.0 / 3.0), Some(2.0), None, None, Some(1.0)]);
        // The oil of Anno 1800: one in 15 s made, one in 5 s taken.
        let one = |seconds| (Some(1.0), Some(seconds));
        assert_eq!(needs(one(15.0), one(5.0)), Some(3.0));
        assert_eq!([needs(one(0.0), one(5.0)), needs((None, None), one(5.0))], [None; 2]);
        assert!(hands(3).is_empty() && found.iter().all(|own| own.lacks.is_empty()));
        // The good itself stands at the beginning of a chain.
        let good = step(1, vec![step(20, Vec::new())]);
        let mut its = Vec::new();
        chains.add(&good, 0, Added::default(), &mut its);
        chains.flow(&mut its);
        let own = &its[0].hands[0];
        assert_eq!(
            (own.product.guid, own.made, own.taken, its[0].many),
            (20, None, Some(2.0), None)
        );
        assert_eq!(its[1].lacks, [ware(21, 1.0)]);
        chains.instead.clear();
        let mut found = Vec::new();
        chains.add(&last, 0, Added::default(), &mut found);
        chains.flow(&mut found);
        assert_eq!(found[4].lacks, [ware(21, 1.0)]);
    }

    fn told(own: &Stage, chains: &Chains) -> String {
        let wares = |own: &[Ware]| {
            let own = own.iter().map(|own| format!("{:?} {}", own.amount, own.product.name));
            own.collect::<Vec<_>>().join(" + ")
        };
        let mut text = format!(
            "{}{} {} [{}] -> [{}] in {:?} s",
            "  ".repeat(own.steps + 1),
            own.building.guid,
            own.building.name,
            wares(&own.works.takes),
            wares(&own.works.makes),
            own.works.seconds
        );
        text += &own.many.map_or(String::new(), |own| format!("; MANY {own:.3}"));
        if own.helps.is_any() || own.helps.needs_power {
            text += &format!("; HELPS {:?}", own.helps);
        }
        for own in &own.hands {
            text += &format!(
                "; hands {:?} of {} to {} {:?}",
                own.made, own.product.name, own.to, own.by
            );
        }
        if !own.lacks.is_empty() {
            text += &format!("; LACKS {}", wares(&own.lacks));
        }
        if let Some(stand) = own.whole.stands_on {
            text += &format!("; on {} ({} spots)", stand.kind, stand.spots.len());
            text += &stand.second.as_ref().map_or(String::new(), |own| format!(" + {}", own.name));
        }
        if let Some(own) = own.whole.fertility {
            text += &format!("; fertility {}", own.name);
        }
        for (module, stand) in &own.whole.modules {
            let most = own.whole.owner.and_then(|own| own.limits.get(&module.kind));
            text += &format!("; module {} up to {most:?}", module.name);
            text += &stand.map_or(String::new(), |own| format!(" on {}", own.kind));
            if let Some(own) = chains.works.get(&module.guid).filter(|own| own.seconds.is_some()) {
                let (takes, makes) = (wares(&own.takes), wares(&own.makes));
                text += &format!(" [{takes}] -> [{makes}] in {:?} s", own.seconds);
            }
        }
        if let Some(own) = own.whole.area {
            text += &format!("; ground {} within {}", own.kind, own.radius);
        }
        text
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn both_games_tell_whole_chains() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let clock = std::time::Instant::now();
            let chains = Chains::read(&game).unwrap();
            println!("== {:?} read in {:.2} s", game.which, clock.elapsed().as_secs_f64());
            println!("instead {:?}", chains.instead);
            let (mut stages, mut mute, mut lacking, mut counted) = (0, 0, 0, 0);
            let mut in_regions = [0; 3];
            let mut carts: BTreeMap<(String, String, bool, String), usize> = BTreeMap::new();
            // Of several outputs the game would count the last one alone (0x140d50e42).
            let several = chains.works.values().filter(|own| own.makes.len() > 1).count();
            assert_eq!(several, 0);
            for own in chains.all() {
                let chain = chains.whole(own.guid).unwrap();
                println!("CHAIN {} {}", own.guid, own.name);
                for own in chain.stages.iter().chain(&chain.help) {
                    stages += 1;
                    let is_mute = own.next.is_some() && own.hands.is_empty();
                    mute += usize::from(is_mute);
                    counted += usize::from(own.many.is_some());
                    lacking += usize::from(!own.lacks.is_empty());
                    let to = own.next.map(|own| chain.stages[own].building.guid);
                    println!(
                        "{} to {to:?}{}",
                        told(own, &chains),
                        if is_mute { "; MUTE" } else { "" }
                    );
                }
                let alone = |added| {
                    let with = chains.whole_with(own.guid, added).unwrap();
                    let many = with.stages.iter().map(|own| {
                        format!("{:.3} at {:.2}", own.many.unwrap_or(-1.0), own.speed.productivity)
                    });
                    many.collect::<Vec<_>>().join(", ")
                };
                if chain.stages.iter().any(|own| own.helps.is_any()) {
                    let none = Added::default();
                    println!("  usual       {}", alone(none));
                    println!("  module      {}", alone(Added { module: true, ..none }));
                    println!("  fertilizer  {}", alone(Added { fertilizer: true, ..none }));
                    println!("  power       {}", alone(Added { power: true, ..none }));
                }
                let regions = chains.regions(own.guid);
                assert!(!regions.is_empty());
                in_regions[regions.len().min(3) - 1] += 1;
                for own in chain.stages.iter().filter(|own| !own.hands.is_empty()) {
                    let guid = own.building.guid;
                    for (region, to, has_power) in regions.iter().flat_map(|own| {
                        let all =
                            [(To::Consumer, false), (To::Consumer, true), (To::Warehouse, false)];
                        all.map(|(to, has_power)| (&own.id, to, has_power))
                    }) {
                        let cart = chains.carts.of(guid, region, to, has_power);
                        let what = cart.map(|own| {
                            assert!(!own.looks.is_empty(), "{guid} {region} {own:?}");
                            let looks = own.looks.iter().map(|own| {
                                let name = own.file.rsplit('/').next().unwrap_or("");
                                format!("{name} {}", own.weight)
                            });
                            let looks = looks.collect::<Vec<_>>().join(" or ");
                            let (kind, most) = (own.kind, own.most);
                            let does = (own.capacity, own.speed, own.waits);
                            format!("{most} {kind} {does:?} {looks}")
                        });
                        let what = what.unwrap_or_else(|| format!("none {guid}"));
                        *carts
                            .entry((region.clone(), format!("{to:?}"), has_power, what))
                            .or_default() += 1;
                    }
                }
                let is_plain = |own: &Stage| own.speed == Speed::default();
                assert!(chain.stages.iter().all(is_plain));
                for (place, own) in chain.stages.iter().enumerate() {
                    assert!(own.next.map_or(own.steps == 0, |next| next > place));
                }
            }
            let many = chains.all().len();
            println!(
                "REGIONS one {}, two {}, more {}",
                in_regions[0], in_regions[1], in_regions[2]
            );
            for ((region, to, has_power, what), many) in &carts {
                println!("CART {many} {region} {to} power {has_power}: {what}");
            }
            println!(
                "SUM {many} chains, {stages} stages, {mute} mute, {lacking} lack something, {counted} counted"
            );
            assert!(many > 0);
        }
    }
}
