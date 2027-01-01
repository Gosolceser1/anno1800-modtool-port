//! What assets.xml says about an object: its name, its description, and the lines that the rules of its game make of its
//! entry, for the Info panel.
//!
//! The twin of app/asset_facts.py, asset_variations.py, product_links.py and cfg_hosts.py. Each game has its rules in a
//! file of its own.
pub(crate) mod entry;
mod homes;
mod hosts;
mod links;
mod prices;
mod rules_117;
mod rules_1800;

use std::collections::HashMap;

pub use entry::Good;
use entry::{Entry, Reader, in_words};
pub use homes::Home;
pub use hosts::Hosts;
pub use links::Link;
use links::Works;
pub use prices::{Price, prices};

use crate::assets::{self, Reading, Wanted};
use crate::catalogue::{self, Catalogue};
use crate::cfg::resolved;
use crate::game::{Game, Which};

/// So many of the other assets with the same .cfg are named.
const MOST_GUIDS: usize = 3;
const LOOKS: &str = "object/variations";
const SKINS: &str = "object/skins/skinlist";
/// Which lists of an entry are amounts of goods, and the field that names the good. The same in both games' files.
const GOODS: [(&str, &str, &str); 4] = [
    ("Build cost", "cost/costs", "ingredient"),
    ("Upkeep", "maintenance/maintenances", "product"),
    ("Needs", INPUTS, "product"),
    ("Makes", OUTPUTS, "product"),
];
const INPUTS: &str = "factorybase/factoryinputs";
const OUTPUTS: &str = "factorybase/factoryoutputs";

/// A line of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub label: &'static str,
    pub text: String,
    /// What a click copies, where that is more than the text.
    pub copies: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// Both are "" for a file that only other objects place (`Book::of`).
    pub name: String,
    pub description: String,
    pub lines: Vec<Line>,
    /// How to find it in assets.xml.
    pub entry: Vec<Line>,
    /// The .cfg files that it lists itself, "" for a look without one.
    pub variations: Vec<String>,
    /// The buildings that its goods come from and go to, by their label.
    pub links: Vec<(&'static str, Vec<Link>)>,
    /// The goods among the lines, by the label of the line. Its text begins with them.
    pub goods: Vec<(&'static str, Vec<Good>)>,
}

/// The facts of every asset that names a .cfg.
#[derive(Debug)]
pub struct Book {
    which: Which,
    all: HashMap<i64, Facts>,
    homes: Vec<Home>,
}

impl Line {
    fn new(label: &'static str, text: impl Into<String>) -> Self {
        Self { label, text: text.into(), copies: None }
    }
}

/// The lines that say something.
fn said(lines: Vec<Line>) -> Vec<Line> {
    lines.into_iter().filter(|line| !line.text.is_empty()).collect()
}

fn goods(entry: &Entry, label: &str) -> Vec<Good> {
    let own = GOODS.iter().find(|one| one.0 == label);
    own.map_or(Vec::new(), |(_, list, field)| entry.goods(list, field))
}

/// What a building costs, needs and makes, as both games have it.
fn economy(entry: &Entry) -> Vec<Line> {
    let line = |label| Line::new(label, in_words(&goods(entry, label)));
    let mut makes = line("Makes");
    if !makes.text.is_empty() {
        makes.text += &format!(" every {} s", entry::shown(entry.number("factorybase/cycletime")));
    }
    let fertility = entry.name_of(&entry.value("factory7/neededfertility"));
    vec![
        line("Build cost"),
        line("Upkeep"),
        line("Needs"),
        makes,
        Line::new("Fertility", fertility),
    ]
}

fn modules(entry: &Entry) -> Line {
    let most = entry.number("moduleowner/modulelimits/main/limit");
    let all = entry.names("moduleowner/constructionoptions", "moduleguid");
    let text = if most != 0.0 && !all.is_empty() {
        format!("up to {}: {all}", entry::shown(most))
    } else {
        all
    };
    Line::new("Modules", text)
}

/// A number, or nothing for 0.
fn amount(entry: &Entry, label: &'static str, path: &str) -> Line {
    let number = entry.number(path);
    Line::new(label, if number == 0.0 { String::new() } else { entry::shown(number) })
}

fn of_entry(entry: &Entry) -> Facts {
    let lines = match entry.which() {
        Which::Anno1800 => rules_1800::lines(entry),
        Which::Anno117 => rules_117::lines(entry),
    };
    let known = vec![
        Line::new("GUID", entry.guid.to_string()),
        Line::new("Template", &*entry.template),
        Line::new("Asset name", entry.own("standard/name")),
    ];
    let goods = GOODS.iter().map(|(label, ..)| (*label, goods(entry, label)));
    Facts {
        name: entry.name(),
        description: entry.text(&entry.value("standard/infodescription")).into(),
        lines: said(lines),
        entry: said(known),
        variations: entry.own_texts(LOOKS, "filename"),
        links: Vec::new(),
        goods: goods.filter(|(_, goods)| !goods.is_empty()).collect(),
    }
}

impl Book {
    /// Reads all of assets.xml: call it once, in a thread of its own.
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = catalogue::sources(game.which);
        let raw = game.bytes(from.assets)?;
        let wanted = Wanted::new(b"", b"<Building>").ok_or("no tags")?;
        let entries = assets::entries(&raw, &wanted, Reading::Bytes);
        let entries = entries.ok_or_else(|| format!("{}: not readable", from.assets))?;
        let reader = Reader::new(game, &raw, &entries)?;
        let (mut all, mut works) = (HashMap::new(), HashMap::new());
        let mut skins: Vec<(i64, i64)> = Vec::new();
        let mut homes = Vec::new();
        for one in &entries {
            let text = &raw[one.start as usize..one.end as usize];
            if !has(text, b".cfg<") {
                continue;
            }
            let Some(entry) = reader.entry(one.guid) else { continue };
            homes.extend(homes::of(&entry, text));
            let facts = of_entry(&entry);
            let own = Works::of(&entry, &facts.name);
            if !own.is_idle() {
                works.insert(one.guid, own);
            }
            let listed = entry.items(SKINS);
            skins.extend(
                listed
                    .iter()
                    .filter_map(|item| Some((item.get("skinassetguid")?.parse().ok()?, one.guid))),
            );
            all.insert(one.guid, facts);
        }
        let offered = links::offered(&raw, &entries);
        for guid in works.keys() {
            if let Some(facts) = all.get_mut(guid) {
                facts.links = links::of(*guid, &works, &offered);
            }
        }
        dress(&mut all, &skins);
        Ok(Self { which: game.which, all, homes })
    }

    /// Who lives in which house, in the order of assets.xml.
    pub fn homes(&self) -> &[Home] {
        &self.homes
    }

    /// What the game says of the object *cfg*: of the asset that gives it its name in the list, the first with that .cfg
    /// that says something, else the first. A file that no asset names has the lines of an object that places it.
    pub fn of(
        &self,
        cfg: &str,
        catalogue: &Catalogue,
        hosts: impl FnOnce() -> Hosts,
    ) -> Option<Facts> {
        let cfg = source(cfg, self.which);
        self.of_assets(&cfg, catalogue).or_else(|| {
            let hosts = hosts();
            let named = hosts
                .of(&cfg)
                .iter()
                .filter_map(|host| Some((host, self.of_assets(host, catalogue)?)));
            let told: Vec<(&String, Facts)> = named.collect();
            let (host, facts) =
                told.iter().find(|(_, facts)| !facts.lines.is_empty()).or(told.first())?;
            let mut lines = hosts::lines(host, &facts.name, told.len() - 1);
            lines.extend(facts.lines.iter().cloned());
            // They are not its own: a crane is not the monument that it helps to build.
            Some(Facts { name: String::new(), description: String::new(), lines, ..facts.clone() })
        })
    }

    fn of_assets(&self, cfg: &str, catalogue: &Catalogue) -> Option<Facts> {
        let known =
            catalogue.assets_of(cfg).iter().filter_map(|guid| Some((*guid, self.all.get(guid)?)));
        let known: Vec<(i64, &Facts)> = known.collect();
        let says = |facts: &Facts| !facts.lines.is_empty() || !facts.description.is_empty();
        let (guid, facts) = *known.iter().find(|(_, facts)| says(facts)).or(known.first())?;
        let mut found = facts.clone();
        found.entry.extend(variation(guid, &found.variations, cfg));
        let others: Vec<String> =
            known.iter().filter(|one| one.0 != guid).map(|one| one.0.to_string()).collect();
        if !others.is_empty() {
            let mut text = others[..others.len().min(MOST_GUIDS)].join(", ");
            if others.len() > MOST_GUIDS {
                text += &format!(" and {} more", others.len() - MOST_GUIDS);
            }
            found.entry.push(Line { label: "Same CFG", text, copies: Some(others.join(", ")) });
        }
        Some(found)
    }
}

/// A skin says little itself: it has the lines of the first building that lists it.
fn dress(all: &mut HashMap<i64, Facts>, skins: &[(i64, i64)]) {
    let mut dressed = HashMap::new();
    for (skin, building) in skins {
        let Some(own) = all.get(skin).filter(|own| own.lines.is_empty()) else { continue };
        dressed.entry(*skin).or_insert_with(|| {
            let from = &all[building];
            let or = |own: &String, from: &String| {
                if own.is_empty() { from.clone() } else { own.clone() }
            };
            let mut lines = said(vec![Line::new("Skin of", &*from.name)]);
            lines.extend(from.lines.iter().cloned());
            Facts {
                name: or(&own.name, &from.name),
                description: or(&own.description, &from.description),
                lines,
                links: from.links.clone(),
                goods: from.goods.clone(),
                ..own.clone()
            }
        });
    }
    all.extend(dressed);
}

/// Which of the looks of the asset *guid* the file *cfg* is. A click copies the patch that puts another there, as the mod
/// loader of both games reads it: its path starts below the asset.
fn variation(guid: i64, all: &[String], cfg: &str) -> Option<Line> {
    let at = all.iter().position(|file| !file.is_empty() && resolved("", file) == cfg)?;
    let number = at + 1;
    let patch = format!(
        "<ModOp GUID=\"{guid}\" Type=\"replace\" Path=\"/Values/Object/Variations/Item[{number}]/Filename\">\n  \
         <Filename>{}</Filename>\n</ModOp>",
        all[at]
    );
    Some(Line {
        label: "Variation",
        text: format!("{number} of {}", all.len()),
        copies: Some(patch),
    })
}

fn has(text: &[u8], wanted: &[u8]) -> bool {
    text.windows(wanted.len()).any(|part| part == wanted)
}

/// The file as assets.xml names it: the shared folder of Anno 117 has copies.
fn source(cfg: &str, which: Which) -> String {
    let path = resolved("", cfg);
    if which != Which::Anno117 {
        return path;
    }
    path.strip_prefix("shared/").map(|rest| format!("data/{rest}")).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skin_has_what_its_first_building_says() {
        let facts = |name: &str, lines| Facts { name: name.into(), lines, ..Facts::default() };
        let line = Line::new("Hit points", "50");
        let mut all = HashMap::from([
            (1, facts("House", vec![line.clone()])),
            (2, facts("", Vec::new())),
            (3, facts("Mine", vec![line.clone()])),
        ]);
        dress(&mut all, &[(2, 1), (2, 3), (3, 1), (9, 1)]);
        assert_eq!(all[&2], facts("House", vec![Line::new("Skin of", "House"), line.clone()]));
        assert_eq!((&all[&3], all.len()), (&facts("Mine", vec![line]), 3));
    }

    #[test]
    fn a_file_is_one_of_the_looks() {
        let all = ["", "data\\A\\b.cfg"].map(str::to_string);
        let found = variation(7, &all, "data/a/b.cfg").unwrap();
        assert_eq!(found.text, "2 of 2");
        assert!(
            found
                .copies
                .unwrap()
                .contains("Item[2]/Filename\">\n  <Filename>data\\A\\b.cfg</Filename>\n</ModOp>")
        );
        assert_eq!(variation(7, &all, "data/c.cfg"), None);
    }
}
