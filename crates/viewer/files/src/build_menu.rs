//! The menu in which a player picks what to build, as the data of each game has it: for each region
//! the tiers and categories, what stands in them, and the production chains with all their steps.
//!
//! Each game has one asset `ConstructionMenu`, with lists of categories for each region (`lists`
//! tells which). A category (`ConstructionCategory/BuildingList`) names buildings, chains and
//! other categories in the order in which they are shown. A chain (`ProductionChain`) names its
//! last building and in `Tier1` who delivers to it, each with a `Tier2` of its own, and so on.
//!
//! Not looked up: what is locked, by a tier not reached or a DLC not owned. All that the data lists
//! is here. NOT FOUND in the data: what stands under the ships, troops and building slots of Anno
//! 117; the menu has only a name and an icon for them (`Menu::tabs`).
use crate::assets::{self, Reading, Wanted};
use crate::catalogue::sources;
use crate::cfg::{Node, resolved};
use crate::facts::entry::{Entry, Reader};
use crate::game::{Game, Which};

/// Something with a name, as the game shows it, and an icon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Named {
    pub guid: i64,
    /// "": the game has no text for it.
    pub name: String,
    /// "": none.
    pub icon: String,
}

/// A building in a chain, and who delivers to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub building: Named,
    /// The file of its first look. None: its asset names none.
    pub look: Option<String>,
    pub from: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Category(Vec<Entries>),
    /// Its last step; `Vec`: `SupportBuildings`, those who help and deliver nothing.
    Chain(Step, Vec<Step>),
    /// The file of its first look: a .cfg, or the .prp of a tree. None: its asset names none.
    Building(Option<String>),
}

/// One entry of the menu.
#[derive(Clone, Debug, PartialEq)]
pub struct Entries {
    pub own: Named,
    pub kind: Kind,
}

/// One way to look at what a region has.
#[derive(Clone, Debug, PartialEq)]
pub struct List {
    /// As the data calls it: `tier`, `buildingcategory`, `needcategories`, ...
    pub kind: &'static str,
    pub entries: Vec<Entries>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// `RegionID`.
    pub id: String,
    pub name: String,
    pub lists: Vec<List>,
}

/// The menu of one game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    /// Anno 117: what the buttons beside the menu are called, with their icons.
    pub tabs: Vec<Named>,
    pub regions: Vec<Region>,
    /// Numbers that a list names and no asset has.
    pub lost: Vec<i64>,
}

/// Where the lists of a region stand below it, and in which tag each category.
fn lists(
    which: Which,
) -> &'static [(&'static str, &'static str, &'static [&'static str], &'static str)] {
    match which {
        Which::Anno1800 => &[
            ("tier", "regionmenu", &["categorymode", "tier", "categories"], "category"),
            (
                "buildingcategory",
                "regionmenu",
                &["categorymode", "buildingcategory", "categories"],
                "category",
            ),
            (
                "ornamentssource",
                "regionmenu",
                &["ornamentsmode", "ornamentssource", "categories"],
                "category",
            ),
            (
                "ornamentscategory",
                "regionmenu",
                &["ornamentsmode", "ornamentscategory", "categories"],
                "category",
            ),
        ],
        Which::Anno117 => &[
            ("needcategories", "linearbuildingsmenu", &["needcategories"], "tiercategory"),
            ("infrastructurecategory", "linearbuildingsmenu", &[], "infrastructurecategory"),
            ("materialcategory", "linearbuildingsmenu", &[], "materialcategory"),
            (
                "ornamentscategory",
                "ornamentsmenu",
                &["sortingmode", "ornamentscategory"],
                "content",
            ),
        ],
    }
}

fn number(text: &str) -> Option<i64> {
    text.trim().parse().ok().filter(|own| *own != 0)
}

fn below<'a>(node: &'a Node, path: &[&str]) -> Option<&'a Node> {
    path.iter().try_fold(node, |own, name| own.child(name))
}

/// The numbers under *tag* in a list, or the one that stands there without a list.
fn numbers(node: &Node, tag: &str) -> Vec<i64> {
    let items = node.children.iter().filter(|own| own.name == "item");
    let mut found: Vec<i64> = items.filter_map(|own| number(own.value(tag))).collect();
    found.extend(number(node.value(tag)));
    found
}

struct Walk<'a> {
    reader: &'a Reader<'a>,
    lost: Vec<i64>,
}

fn named(entry: &Entry) -> Named {
    Named { guid: entry.guid, name: entry.name(), icon: entry.icon() }
}

/// The file of the first look. Walls, hedges and aqueducts of Anno 117 are laid of pieces, and name
/// an empty file or none; of these it is what they name to show one tile.
fn look(entry: &Entry) -> Option<String> {
    let first = |list: &str, tag: &str| {
        let own = entry.items(list).first()?.get(tag).filter(|own| !own.is_empty()).cloned()?;
        Some(resolved("", &own))
    };
    first("meshgraphstyle/perskinconfig", "filepath1x1preview")
        .or_else(|| first("object/variations", "filename"))
}

impl Walk<'_> {
    fn lose(&mut self, guid: i64) {
        if !self.lost.contains(&guid) {
            self.lost.push(guid);
        }
    }

    fn step(&mut self, node: &Node, tier: usize) -> Option<Step> {
        let guid = number(node.value("building"))?;
        let Some(entry) = self.reader.entry(guid) else {
            self.lose(guid);
            return None;
        };
        let from = node.child(&format!("tier{tier}")).map(|own| self.steps(own, tier + 1));
        Some(Step { building: named(&entry), look: look(&entry), from: from.unwrap_or_default() })
    }

    fn steps(&mut self, list: &Node, tier: usize) -> Vec<Step> {
        let items = list.children.iter().filter(|own| own.name == "item");
        items.filter_map(|own| self.step(own, tier)).collect()
    }

    /// *above*: the categories that this stands in, so that none is in itself.
    fn entries(&mut self, guids: &[i64], above: &[i64]) -> Vec<Entries> {
        let mut found = Vec::new();
        for &guid in guids.iter().filter(|own| !above.contains(own)) {
            let Some(entry) = self.reader.entry(guid) else {
                self.lose(guid);
                continue;
            };
            let kind = if entry.template == "ConstructionCategory" {
                let inside = entry.items("constructioncategory/buildinglist");
                let inside: Vec<i64> =
                    inside.iter().filter_map(|own| number(own.get("building")?)).collect();
                Kind::Category(self.entries(&inside, &[above, &[guid]].concat()))
            } else if let Some(chain) = entry.node("productionchain") {
                let Some(last) = self.step(chain, 1) else { continue };
                let help = chain.child("supportbuildings").map(|own| self.steps(own, 1));
                Kind::Chain(last, help.unwrap_or_default())
            } else {
                Kind::Building(look(&entry))
            };
            found.push(Entries { own: named(&entry), kind });
        }
        found
    }
}

impl Menu {
    /// Err: what of the game was not readable, or not there.
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = sources(game.which);
        let raw = game.bytes(from.assets)?;
        let wanted = Wanted::new(b"", b"<ConstructionMenu>").ok_or("no tags")?;
        let all = assets::entries(&raw, &wanted, Reading::Bytes);
        let all = all.ok_or_else(|| format!("{}: not readable", from.assets))?;
        let reader = Reader::new(game, &raw, &all)?;
        let mut menus =
            all.iter().filter(|own| own.tags != 0).filter_map(|own| reader.entry(own.guid));
        let menu = menus.find(|own| own.template == "ConstructionMenu");
        let menu = menu.ok_or_else(|| format!("{}: the build menu NOT FOUND", from.assets))?;
        let whole = menu.node("constructionmenu").ok_or("the build menu says nothing")?;
        let mut found = Self::default();
        for tab in whole.child("accessbuttons").into_iter().flat_map(|own| &own.children) {
            let icon = number(tab.value("icon")).and_then(|own| reader.entry(own));
            found.tabs.push(Named {
                guid: icon.as_ref().map_or(0, |own| own.guid),
                name: menu.text(tab.value("headertext")).to_owned(),
                icon: icon.map(|own| own.icon()).unwrap_or_default(),
            });
        }
        let mut work = Walk { reader: &reader, lost: Vec::new() };
        for &(kind, group, path, tag) in lists(game.which) {
            for region in whole.child(group).into_iter().flat_map(|own| &own.children) {
                let Some(list) = below(region, path) else { continue };
                let entries = work.entries(&numbers(list, tag), &[]);
                let (id, name) = reader.region(&region.name).unwrap_or((&region.name, ""));
                let list = List { kind, entries };
                match found.regions.iter_mut().find(|own| own.id == id) {
                    Some(own) => own.lists.push(list),
                    None => found.regions.push(Region {
                        id: id.into(),
                        name: name.into(),
                        lists: vec![list],
                    }),
                }
            }
        }
        found.lost = work.lost;
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_list_has_items_or_one_number() {
        let of = |text: &str| Node::read(text).children[0].clone();
        let list = of("<A><Item><Category>5</Category></Item><Item><Category>0</Category></Item>\
                       <Item><Category>7</Category></Item></A>");
        assert_eq!(numbers(&list, "category"), [5, 7]);
        assert_eq!(numbers(&of("<A><Material>9</Material></A>"), "material"), [9]);
    }

    /// Categories, chains, buildings; of these the ones without a file, and with one not shipped.
    fn count(entries: &[Entries], game: &Game, found: &mut [BTreeSet<i64>; 5]) {
        for own in entries {
            let kind = match &own.kind {
                Kind::Category(inside) => {
                    count(inside, game, found);
                    0
                }
                Kind::Chain(..) => 1,
                Kind::Building(look) => {
                    if look.is_none() {
                        found[3].insert(own.own.guid);
                    } else if look.as_ref().is_some_and(|own| !game.has(own)) {
                        found[4].insert(own.own.guid);
                    }
                    2
                }
            };
            found[kind].insert(own.own.guid);
        }
    }

    fn told(step: &Step) -> String {
        let from: Vec<String> = step.from.iter().map(told).collect();
        let name = &step.building.name;
        if from.is_empty() { name.clone() } else { format!("{name} <- ({})", from.join(", ")) }
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn both_games_have_a_build_menu() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let clock = std::time::Instant::now();
            let menu = Menu::read(&game).unwrap();
            println!("== {:?} read in {:.2} s", game.which, clock.elapsed().as_secs_f64());
            println!("tabs {:?}, lost {:?}", menu.tabs, menu.lost);
            let mut all: [_; 5] = Default::default();
            for region in &menu.regions {
                for list in &region.lists {
                    let mut own: [_; 5] = Default::default();
                    count(&list.entries, &game, &mut own);
                    count(&list.entries, &game, &mut all);
                    let own = own.map(|own| own.len());
                    println!("{} ({}) {}: {own:?}", region.id, region.name, list.kind);
                    for one in &list.entries {
                        let Kind::Category(inside) = &one.kind else { panic!("{one:?}") };
                        let names = inside.iter().map(|own| match &own.kind {
                            Kind::Category(inside) => {
                                format!("[{} {}]", own.own.name, inside.len())
                            }
                            Kind::Chain(last, help) => {
                                format!("{{{} +{}}}", told(last), help.len())
                            }
                            Kind::Building(_) => own.own.name.clone(),
                        });
                        let names = names.collect::<Vec<_>>().join("; ");
                        println!("  {} {}: {names}", one.own.guid, one.own.name);
                    }
                }
            }
            println!("no file: {:?}, not shipped: {:?}", all[3], all[4]);
            println!("all: {:?}", all.each_ref().map(|own| own.len()));
            let is_1800 = game.which == Which::Anno1800;
            assert_eq!(menu.regions.len(), if is_1800 { 4 } else { 3 });
            assert!(menu.regions.iter().all(|own| !own.name.is_empty()) && menu.lost.is_empty());
            assert!(all[4].is_empty());
            // The first of the lowest tier, as assets.xml has them; a chain has a name of its own.
            let first = &menu.regions[usize::from(is_1800)].lists[0].entries[0];
            let Kind::Category(inside) = &first.kind else { panic!("{first:?}") };
            let own: Vec<_> = inside.iter().take(4).map(|own| own.own.name.as_str()).collect();
            let expected = if is_1800 {
                ["Dirt Road", "Marketplace", "Jornalero Residence", "Small Warehouse"]
            } else {
                ["Fishing Hut", "Porridge", "Market", "Tavern"]
            };
            assert_eq!(own, expected);
        }
    }
}
