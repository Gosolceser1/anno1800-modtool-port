//! The things of a game by the names that it shows, each with the .cfg files of its looks, and a search over them.
//!
//! assets.xml says which asset has which files, the texts of a language how it is called, templates.xml in which group its
//! template is. The twin of `_asset_guid_index_from_xml` and `game_identity_map` of app/anno_asset_browser.py and of
//! app/asset_search.py. What an asset puts on its object beside its .cfg is in mounts.rs.
use std::collections::{HashMap, HashSet};
use std::thread;

use crate::assets::{self, Reading, Wanted};
use crate::build_grid;
use crate::cfg::{Node, resolved};
use crate::cloth::sails_1800::{self, Walks};
use crate::destroyed_1800::{self, Destroyed, Said};
use crate::facing::Facing;
use crate::game::{Game, Which};
use crate::language::{self, Languages};
use crate::looks::{Look, Looks};
use crate::noise_117::Noise;
use crate::on_water;
use crate::opens_117::{self, Opens};
use crate::parts::gather;
use crate::plans;
use crate::program::Program;
use crate::scenarios_1800;
use crate::shakes_117::{self, Shakes};
use crate::states_1800::States;
use crate::struck_117::{self, Struck};

/// The files with the assets of a game and what belongs to them.
pub struct Sources {
    pub assets: &'static str,
    pub templates: &'static str,
    pub properties: &'static str,
    pub texts: &'static str,
}

pub fn sources(which: Which) -> Sources {
    match which {
        Which::Anno1800 => Sources {
            assets: "data/config/export/main/asset/assets.xml",
            templates: "data/config/export/main/asset/templates.xml",
            properties: "data/config/export/main/asset/properties.xml",
            texts: "data/config/gui/texts_english.xml",
        },
        Which::Anno117 => Sources {
            assets: "data/base/config/export/assets.xml",
            templates: "data/base/config/export/templates.xml",
            properties: "data/base/config/export/properties.xml",
            texts: "data/base/config/gui/texts_english.xml",
        },
    }
}

/// How much a player has to do with a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// It has a group in the building menu.
    Built,
    /// Its template has a group in templates.xml.
    Grouped,
    Other,
}

/// All assets that the game shows under one name in one group.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub name: String,
    pub group: String,
    pub rank: Rank,
    /// In the order of assets.xml.
    pub guids: Vec<i64>,
    /// The .cfg files of its looks, those of the first asset first.
    pub files: Vec<String>,
    /// The picture of the first asset that has one, as assets.xml names it.
    pub icon: String,
    /// What the search looks at, in lower case: names, templates and files.
    words: String,
    /// The names alone, as words: that in the game, those in assets.xml and those of the files.
    names: Vec<String>,
    /// The numbers of the texts that its name and its group are; "" for one that is no text of the game.
    said: [String; 2],
}

/// Anno 117: a quay or a pattern that is laid over an area from pieces.
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    /// The .cfg files of its folder (`Polygon/Path`), by their names.
    pub files: Vec<String>,
    /// They lie along a direction (`Polygon/IsDirected`).
    pub is_directed: bool,
}

#[derive(Debug, Default)]
pub struct Catalogue {
    /// What there is to tell of names in another language than English.
    pub names_told: Option<String>,
    /// How many objects are only in scenarios, or why they are not known. `None` for Anno 117.
    pub scenarios_told: Option<String>,
    /// By group and name, those of rank `Other` last.
    pub things: Vec<Thing>,
    /// The .cfg files that no asset names, by name.
    pub others: Vec<String>,
    /// The first colour in the game's list of owners, red, green, blue from 0 to 1. `Shaders::owner` makes it ready.
    pub owner: Option<[f64; 3]>,
    /// Anno 1800: the names of the sequences in lower case and their numbers, in the order of assets.xml. Some numbers
    /// have several names. Empty for Anno 117.
    pub sequences: Vec<(String, i64)>,
    /// How Anno 117 shakes the picture. `None` for Anno 1800, which never does.
    pub shakes: Option<Shakes>,
    /// `falls` by the .cfg.
    falls: HashMap<String, f64>,
    /// What the settings say of the plans of buildings.
    pub plans: plans::Said,
    /// What they say of the grid that one builds on.
    pub grid: build_grid::Said,
    /// To which side its objects look.
    pub facing: Facing,
    /// How long `plans::LASTS` are at an object, in seconds, by the .cfg.
    lasts: HashMap<String, [Option<f64>; 2]>,
    /// Anno 117: what is laid from the pieces of a folder, by the first of its files.
    grounds: HashMap<String, Ground>,
    /// `destroyed` by the .cfg.
    destroyed: HashMap<String, Destroyed>,
    struck: Struck,
    /// `starts` by the .cfg.
    starts: HashMap<String, i64>,
    /// `opens` by the .cfg, for those that an asset names, and what all others have.
    opens: HashMap<String, Vec<i64>>,
    opens_usual: Vec<i64>,
    /// The .cfg files of what the game puts on the water.
    on_water: HashSet<String>,
    walks: HashMap<String, Walks>,
    /// The .cfg files that assets name, in the order of assets.xml, each with its assets.
    named: Vec<(String, Vec<i64>)>,
    /// Where each of them is in `named`.
    places: HashMap<String, usize>,
    /// Which look of a thing each of them is, and who else has it.
    pub looks: Looks,
}

/// The `guid` of what only a scenario has: the number of its asset belongs to something else, or is only there then.
const OF_SCENARIO: i64 = 0;

/// An asset as assets.xml has it.
struct Asset {
    guid: i64,
    /// The asset from which it has what it does not say itself.
    base: i64,
    template: String,
    name: String,
    text: String,
    menu: String,
    icon: String,
    files: Vec<String>,
    /// Anno 117: the folder of the pieces from which its ground is laid (Polygon/Path), without a line at its end. A quay,
    /// a field or a fence of a pasture names no .cfg, only this.
    folder: String,
    /// Its pieces lie along a direction (Polygon/IsDirected); None: it does not say.
    is_directed: Option<bool>,
    /// Its pieces are beds of a farm (Polygon/Category is Field); None: it does not say.
    is_field: Option<bool>,
    /// The files of Object/Variations in their order, "" for a look without one that is shipped.
    looks: Vec<String>,
    /// The name of the sequence that it starts with (Mesh/DefaultSequence).
    start: String,
    /// Anno 117: the same there.
    opens: opens_117::Own,
    /// Anno 117: Building/SteepnessMaxHeightDiff. None: it does not say.
    fall: Option<f64>,
    /// `plans::LASTS` in its Mesh, in seconds.
    lasts: [Option<f64>; 2],
    /// Anno 1800: what goes off when it is destroyed.
    destroyed: Said,
    /// Anno 117: its material, or what a projectile shows where it hits.
    struck: struck_117::Said,
    /// None: it does not say where it stands.
    on_water: Option<bool>,
    /// Anno 1800: how it goes somewhere by itself. None: its asset does not say.
    walks: Option<sails_1800::Said>,
    /// The assets of its skins, which say nothing of how it goes.
    skins: Vec<i64>,
}

/// Follow the names of *path* from child to child.
fn at<'a>(node: &'a Node, path: &[&str]) -> &'a str {
    let found = path.iter().try_fold(node, |node, name| node.child(name));
    found.map_or("", |found| &found.text)
}

/// The .cfg files that an asset names.
pub(crate) fn files(node: &Node, game: &Game, found: &mut Vec<String>) {
    for one in node.children.iter().filter(|one| one.name != "asset") {
        if matches!(one.name.as_str(), "cfg" | "filename")
            && one.text.to_ascii_lowercase().ends_with(".cfg")
        {
            let path = resolved("", &one.text);
            if game.has(&path) && !found.contains(&path) {
                found.push(path);
            }
        }
        files(one, game, found);
    }
}

/// The looks that an asset lists itself, in both games Values/Object/Variations.
fn looks(node: &Node, has: impl Fn(&str) -> bool) -> Vec<String> {
    let list =
        ["values", "object", "variations"].iter().try_fold(node, |node, name| node.child(name));
    let items = list.into_iter().flat_map(|own| &own.children).filter(|own| own.name == "item");
    items
        .map(|own| {
            Some(resolved("", own.value("filename"))).filter(|own| has(own)).unwrap_or_default()
        })
        .collect()
}

/// Anno 1800: the assets of the skins that an asset names.
pub fn skins(node: &Node) -> Vec<i64> {
    let mut found = Vec::new();
    gather(node, "skinassetguid", &mut found);
    found.iter().filter_map(|own| own.text.trim().parse().ok()).collect()
}

/// Every look of every *thing*.
fn all_looks(things: &[Thing], assets: &[Asset]) -> Looks {
    let by_guid: HashMap<i64, &Asset> = assets.iter().map(|one| (one.guid, one)).collect();
    Looks::new(things.iter().flat_map(|thing| {
        let by_guid = &by_guid;
        let assets = thing.guids.iter().filter_map(move |guid| by_guid.get(guid));
        assets.flat_map(move |asset| {
            asset.files.iter().map(move |file| {
                let at = asset.looks.iter().position(|own| own == file);
                let (number, of) = at.map_or((0, 0), |at| (at + 1, asset.looks.len()));
                (file.clone(), Look { guid: thing.guids[0], name: thing.name.clone(), number, of })
            })
        })
    }))
}

fn asset(guid: i64, base: i64, text: &[u8], game: &Game) -> Asset {
    of_node(guid, base, &Node::read(&String::from_utf8_lossy(text)), game)
}

fn of_node(guid: i64, base: i64, node: &Node, game: &Game) -> Asset {
    let mut own = Vec::new();
    files(node, game, &mut own);
    let start = node.find("defaultsequence").map_or(String::new(), |own| own.text.to_lowercase());
    let menu = node.find("buildingcategoryname").map_or("", |own| &own.text);
    Asset {
        guid,
        base,
        template: node.value("template").into(),
        name: plain(at(node, &["values", "standard", "name"])),
        text: at(node, &["values", "text", text_tag(game.which)]).into(),
        menu: menu.into(),
        icon: at(node, &["values", "standard", "iconfilename"]).into(),
        files: own,
        folder: match game.which {
            Which::Anno1800 => String::new(),
            Which::Anno117 => {
                let own = at(node, &["values", "polygon", "path"]).trim();
                if own.is_empty() { String::new() } else { resolved("", own.trim_end_matches('/')) }
            }
        },
        is_directed: match at(node, &["values", "polygon", "isdirected"]).trim() {
            "" => None,
            own => Some(own == "1"),
        },
        is_field: match at(node, &["values", "polygon", "category"]).trim() {
            "" => None,
            own => Some(own == "Field"),
        },
        looks: looks(node, |own| game.has(own)),
        start,
        opens: match game.which {
            Which::Anno1800 => Default::default(),
            Which::Anno117 => opens_117::Own::of(node.child("values")),
        },
        fall: at(node, &["values", "building", "steepnessmaxheightdiff"]).parse().ok(),
        struck: match game.which {
            Which::Anno1800 => Default::default(), // `OnImpact` there: another rule
            Which::Anno117 => struck_117::Said::of(node.child("values")),
        },
        destroyed: match game.which {
            Which::Anno1800 => Said::of(node.child("values")),
            Which::Anno117 => Said::default(),
        },
        on_water: on_water::of(node.child("values")),
        walks: match game.which {
            Which::Anno1800 => sails_1800::Said::of(node.child("values")),
            Which::Anno117 => None,
        },
        skins: match game.which {
            Which::Anno1800 => skins(node),
            Which::Anno117 => Vec::new(),
        },
        lasts: plans::LASTS.map(|tag| {
            let own = at(node, &["values", "mesh", &tag.to_lowercase()]).parse::<f64>();
            own.ok().map(|own| own / 1000.0)
        }),
    }
}

/// What says in its Text that an asset is called by another number than its own.
///
/// Anno1800.exe reads `TextOverride` into +0x24 of the Text (0x1420fc0ad), and 0x142044390 keeps for every asset that has
/// one which number stands for its own (0x14204441c). A copy of a base or a template has it too (0x1420fc1ec).
fn text_tag(which: Which) -> &'static str {
    match which {
        Which::Anno1800 => "textoverride",
        Which::Anno117 => "oasisid",
    }
}

impl Asset {
    /// It is a copy of *from*, over which lies what it says itself.
    fn takes(&mut self, from: &Self) {
        for (own, from) in [
            (&mut self.template, &from.template),
            (&mut self.menu, &from.menu),
            (&mut self.icon, &from.icon),
            // `text_tag`: a number that is not said stays that of the base (0x1429c7c21 of Anno 117 copies all).
            (&mut self.text, &from.text),
        ] {
            if own.is_empty() {
                own.clone_from(from);
            }
        }
        if self.files.is_empty() {
            self.files.clone_from(&from.files);
            self.looks.clone_from(&from.looks);
        }
        self.is_directed = self.is_directed.or(from.is_directed);
        self.is_field = self.is_field.or(from.is_field);
        self.fall = self.fall.or(from.fall);
        self.destroyed.fills(&from.destroyed);
        self.struck.fills(&from.struck);
        self.on_water = self.on_water.or(from.on_water);
        goes_as(&mut self.walks, from.walks.as_ref());
        if self.skins.is_empty() {
            self.skins.clone_from(&from.skins);
        }
        self.lasts = [0, 1].map(|at| self.lasts[at].or(from.lasts[at]));
    }
}

/// Give each of *assets* what only its base says, or the base of that.
fn inherit(assets: &mut [Asset]) {
    let places: HashMap<i64, usize> =
        assets.iter().enumerate().map(|(place, one)| (one.guid, place)).collect();
    for place in 0..assets.len() {
        let mut above = HashSet::from([place]);
        let mut base = assets[place].base;
        while let Some(&from) = places.get(&base).filter(|&&from| above.insert(from)) {
            let [own, from] = assets.get_disjoint_mut([place, from]).expect("two different assets");
            for (own, from) in [
                (&mut own.template, &from.template),
                (&mut own.menu, &from.menu),
                (&mut own.icon, &from.icon),
                // `text_tag`: a number that is not said stays that of the base (0x1429c7c21 of Anno 117 copies all).
                (&mut own.text, &from.text),
            ] {
                if own.is_empty() {
                    own.clone_from(from);
                }
            }
            if own.files.is_empty() {
                own.files.clone_from(&from.files);
                own.looks.clone_from(&from.looks);
            }
            own.is_directed = own.is_directed.or(from.is_directed);
            own.is_field = own.is_field.or(from.is_field);
            own.fall = own.fall.or(from.fall);
            own.opens.fill(&from.opens);
            own.destroyed.fills(&from.destroyed);
            own.struck.fills(&from.struck);
            own.on_water = own.on_water.or(from.on_water);
            goes_as(&mut own.walks, from.walks.as_ref());
            if own.skins.is_empty() {
                own.skins.clone_from(&from.skins);
            }
            own.lasts = [0, 1].map(|at| own.lasts[at].or(from.lasts[at]));
            base = from.base;
        }
    }
}

/// Anno 1800: what the scenario in *node* shows with files that none of *assets* has, each called as it is there. The
/// second number: how many lie over an asset without a file, which gives neither name nor group.
fn of_scenario(node: &Node, assets: &[Asset], game: &Game) -> (Vec<Asset>, usize) {
    fn gather<'a>(node: &'a Node, found: &mut Vec<&'a Node>) {
        for one in &node.children {
            if one.name == "asset" { found.push(one) } else { gather(one, found) }
        }
    }
    let known: HashSet<&str> =
        assets.iter().flat_map(|one| &one.files).map(String::as_str).collect();
    let by_guid: HashMap<i64, &Asset> = assets.iter().map(|one| (one.guid, one)).collect();
    let (mut all, mut found, mut lost) = (Vec::new(), Vec::new(), 0);
    gather(node, &mut all);
    for one in all {
        let mut own = of_node(OF_SCENARIO, OF_SCENARIO, one, game);
        own.files.retain(|file| !known.contains(file.as_str()));
        if own.files.is_empty() {
            continue;
        }
        let number = |tag: &str| one.value(tag).parse::<i64>().ok();
        let base = number("baseassetguid").or_else(|| number("scenariobaseassetguid"));
        let from = base.and_then(|base| by_guid.get(&base));
        if let Some(from) = from {
            own.takes(from);
            if own.name.is_empty() {
                own.name.clone_from(&from.name);
            }
        }
        if own.template.is_empty() {
            lost += 1;
            continue;
        }
        if own.text.is_empty() {
            // Without another number it is called by that of the asset itself.
            let guid = at(one, &["values", "standard", "guid"]);
            own.text = if guid.is_empty() {
                from.map_or(String::new(), |own| own.guid.to_string())
            } else {
                guid.into()
            };
        }
        found.push(own);
    }
    (found, lost)
}

/// An asset begins as a copy of its template, and what it says itself lies over that: Anno 117 0x142a2d5f0, 0x1429c73d0,
/// Anno 1800 0x142034350, 0x141fea8e0.
fn of_templates(which: Which, node: &Node, assets: &mut [Asset]) {
    fn gather<'a>(node: &'a Node, found: &mut HashMap<&'a str, &'a Node>) {
        for one in &node.children {
            match one.child("properties").filter(|_| one.name == "template") {
                Some(own) => _ = found.insert(one.value("name"), own),
                None => gather(one, found),
            }
        }
    }
    let mut all = HashMap::new();
    gather(node, &mut all);
    for one in assets {
        let Some(from) = all.get(one.template.as_str()) else { continue };
        for (own, path) in [
            (&mut one.menu, ["building", "buildingcategoryname"]),
            (&mut one.icon, ["standard", "iconfilename"]),
            (&mut one.text, ["text", text_tag(which)]),
        ] {
            if own.is_empty() {
                *own = at(from, &path).into();
            }
        }
    }
}

/// *text* with the signs that XML writes as `&amp;` or `&#39;`.
pub(crate) fn plain(text: &str) -> String {
    let mut found = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        found.push_str(&rest[..start]);
        rest = &rest[start..];
        let sign = rest.find(';').and_then(|end| Some((sign(&rest[1..end])?, end + 1)));
        let (sign, length) = sign.unwrap_or(('&', 1));
        found.push(sign);
        rest = &rest[length..];
    }
    found + rest
}

fn sign(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let hex = number.strip_prefix(['x', 'X']);
            char::from_u32(
                hex.map_or_else(|| number.parse(), |hex| u32::from_str_radix(hex, 16)).ok()?,
            )
        }
    }
}

/// Some names have line breaks for the place where the game shows them.
pub(crate) fn one_line(text: &str) -> String {
    let text: String = text.chars().filter(|&own| own != MAY_BREAK).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// ZERO WIDTH SPACE of Unicode: in the Japanese, Korean and Chinese texts of Anno 117 it says between words where a line
/// may break. Nobody types it, so that a name with it would not be found. It says nothing else in any text, so the names
/// of Anno 1800 go without it too.
const MAY_BREAK: char = '\u{200b}';

/// The texts by their numbers: Anno 117 calls these LineId, Anno 1800 GUID.
pub(crate) fn texts(text: &str) -> HashMap<&str, String> {
    let mut found = HashMap::new();
    for part in text.split("<Text>").collect::<Vec<_>>().windows(2) {
        let Some(shown) = part[1].split_once('<').filter(|(_, rest)| rest.starts_with("/Text>"))
        else {
            continue;
        };
        let Some((before, end)) = part[0].trim_end().rsplit_once("</") else { continue };
        if matches!(end, "LineId>" | "GUID>") {
            found.insert(before.rsplit('>').next().unwrap_or(""), one_line(&plain(shown.0)));
        }
    }
    found
}

/// The path of the groups that each template is in. The outermost two of the game's own tools count as none.
fn groups(node: &Node, path: &str, found: &mut HashMap<String, String>) {
    for one in &node.children {
        match one.name.as_str() {
            "group" => {
                let name = one.value("name");
                let path = if path.is_empty() || name.is_empty() {
                    format!("{path}{name}")
                } else {
                    format!("{path} / {name}")
                };
                groups(one, &path, found);
            }
            "template" if !one.value("name").is_empty() => {
                let is_tool =
                    matches!(path.split(" / ").next(), Some("AutoCreateTemplates" | "Editor"));
                found.insert(
                    one.value("name").into(),
                    if is_tool { String::new() } else { path.into() },
                );
            }
            _ => groups(one, path, found),
        }
    }
}

/// `OrnamentalBuilding` as words.
fn spaced(template: &str) -> String {
    let mut found = String::new();
    let mut last = ' ';
    for letter in template.trim_start_matches("DEPRECATED").chars() {
        let is_edge = last.is_ascii_lowercase() && letter.is_ascii_uppercase()
            || last.is_ascii_alphabetic() && letter.is_ascii_digit();
        if is_edge {
            found.push(' ');
        }
        found.push(letter);
        last = letter;
    }
    found
}

/// The inner name `tree_beech_02` as words; one that has spaces stays.
fn readable(name: &str) -> String {
    if !name.contains('_') || name.contains(' ') {
        return name.into();
    }
    let words = name.split('_').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

/// What stands in *text* behind *tags*, one after the other, up to the next tag.
fn behind<'a>(text: &'a [u8], tags: &[&str]) -> Option<&'a [u8]> {
    let rest = tags.iter().try_fold(text, |rest, tag| {
        let at = rest.windows(tag.len()).position(|part| part == tag.as_bytes())?;
        Some(&rest[at + tag.len()..])
    })?;
    Some(rest[..rest.iter().position(|&letter| letter == b'<')?].trim_ascii())
}

/// Anno 1800 has the colours in the list. Anno 117 names assets there; `None` is their colour without a mode for the
/// colour-blind.
fn owner(which: Which, assets: &[u8]) -> Option<[f64; 3]> {
    let number = |raw: &[u8]| std::str::from_utf8(raw).ok()?.parse::<i64>().ok();
    let color = match which {
        Which::Anno1800 => {
            behind(assets, &["<ParticipantColors>", "<Color1>", "<ParticipantColor>"])?
        }
        Which::Anno117 => {
            let guid = number(behind(assets, &["<ParticipantColors>", "<Item>", "<Color>"])?)?;
            behind(
                assets,
                &[&format!("<GUID>{guid}</GUID>"), "<ParticipantInGameColor>", "<None>"],
            )?
        }
    };
    let color = number(color)?;
    Some([16, 8, 0].map(|shift| f64::from((color >> shift) as u8) / 255.0))
}

/// The names of the sequences in lower case and their numbers, in the order of the file: `<SequenceIDs>` in the assets of Anno 1800.
pub fn sequence_ids(assets: &[u8]) -> Vec<(String, i64)> {
    let (from, until) = (b"<SequenceIDs>", b"</SequenceIDs>");
    let find = |own: &[u8], what: &[u8]| own.windows(what.len()).position(|part| part == what);
    let list = find(assets, from)
        .and_then(|at| Some(&assets[at..at + find(&assets[at..], until)? + until.len()]));
    let root = Node::read(&String::from_utf8_lossy(list.unwrap_or_default()));
    let names = root.find("sequenceids").into_iter().flat_map(|list| &list.children);
    names.filter_map(|one| Some((one.name.clone(), one.text.parse().ok()?))).collect()
}

/// By the file of the object.
fn destroyed(
    assets: &[Asset],
    templates: &Node,
    properties: &Node,
    game: &Game,
) -> HashMap<String, Destroyed> {
    let (mut by_template, usual) = (HashMap::new(), destroyed_1800::usual(properties));
    destroyed_1800::of_templates(templates, &mut by_template);
    let files: HashMap<i64, &String> =
        assets.iter().filter_map(|one| Some((one.guid, one.files.first()?))).collect();
    let mut found = HashMap::new();
    for one in assets.iter().filter(|one| !one.files.is_empty()) {
        let mut said = one.destroyed.clone();
        if let Some(own) = by_template.get(&one.template) {
            said.fills(own);
        }
        let Some(own) =
            said.done(usual.as_deref(), |guid| files.get(&guid).map(|own| own.to_string()), game)
        else {
            continue;
        };
        for file in &one.files {
            found.entry(file.clone()).or_insert_with(|| own.clone());
        }
    }
    found
}

fn struck(
    assets: &[Asset],
    table: Option<struck_117::Said>,
    templates: &Node,
    properties: &Node,
) -> Struck {
    let mut by_template = HashMap::new();
    struck_117::of_templates(templates, &mut by_template);
    let mut found = Struck::new(struck_117::usual(properties));
    found.takes(0, &[], table.unwrap_or_default());
    for one in assets {
        let mut said = one.struck.clone();
        if let Some(own) = by_template.get(&one.template) {
            said.fills(own);
        }
        found.takes(one.guid, &one.files, said);
    }
    found
}

/// The files of what is on the water, as the first asset says that has the file and says where it stands.
fn on_water(assets: &[Asset], templates: &Node) -> HashSet<String> {
    let (mut by_template, mut found) = (HashMap::new(), HashMap::new());
    on_water::of_templates(templates, &mut by_template);
    for one in assets {
        let Some(own) = one.on_water.or_else(|| by_template.get(&one.template).copied()) else {
            continue;
        };
        for file in &one.files {
            found.entry(file.clone()).or_insert(own);
        }
    }
    found.into_iter().filter_map(|(file, own)| own.then_some(file)).collect()
}

/// *own* says nothing of its own, or not all.
fn goes_as(own: &mut Option<sails_1800::Said>, from: Option<&sails_1800::Said>) {
    if let Some(from) = from {
        own.get_or_insert_default().fills(from);
    }
}

/// Anno 1800: how what goes somewhere by itself does it, by its file, as the first asset says that
/// has it.
fn walks(
    assets: &[Asset],
    templates: &Node,
    properties: &Node,
    sequences: &[(String, i64)],
) -> HashMap<String, Walks> {
    let numbers = sequences.iter().map(|(name, number)| (name.as_str(), *number)).collect();
    let files: HashMap<i64, &[String]> =
        assets.iter().map(|own| (own.guid, own.files.as_slice())).collect();
    let (mut by_template, mut found) = (HashMap::new(), HashMap::new());
    sails_1800::of_templates(templates, &mut by_template);
    let usual = sails_1800::usual(properties);
    for one in assets {
        let mut said = one.walks.clone();
        goes_as(&mut said, by_template.get(&one.template));
        let Some(mut said) = said else { continue };
        usual.iter().for_each(|own| said.fills(own));
        let Some(own) = Walks::new(&said, &numbers) else { continue };
        let skins = one.skins.iter().filter_map(|own| files.get(own)).copied().flatten();
        for file in one.files.iter().chain(skins) {
            found.entry(file.clone()).or_insert(own);
        }
    }
    found
}

fn starts(assets: &[Asset], sequences: &[(String, i64)]) -> HashMap<String, i64> {
    let numbers: HashMap<&str, i64> =
        sequences.iter().map(|(name, number)| (name.as_str(), *number)).collect();
    let mut found = HashMap::new();
    for one in assets.iter().filter(|one| !one.start.is_empty()) {
        for file in &one.files {
            found
                .entry(file.clone())
                .or_insert(numbers.get(one.start.as_str()).copied().unwrap_or(0));
        }
    }
    found.retain(|_, number| *number != 0);
    found
}

/// How far the ground under the objects with each file may differ in height, by the file: the most that one of the
/// assets with it allows. None where one of them has no limit, which is what 0 says too.
///
/// Anno117.exe: 0x142a7ab81 reads it into +0x1a4 of the building. Placing it fails at 0x142fde748 when it is not 0 and
/// less than the difference between the highest and the lowest ground at the middle and the corners (0x143529680). A
/// building stands on the highest ground below it (0x143529200), so the ground falls away by that much and never rises.
fn falls(assets: &[Asset]) -> HashMap<String, f64> {
    let mut found: HashMap<String, Option<f64>> = HashMap::new();
    for one in assets {
        let own = one.fall.filter(|&own| own > 0.0);
        for file in &one.files {
            found
                .entry(file.clone())
                .and_modify(|most| *most = most.zip(own).map(|(a, b)| a.max(b)))
                .or_insert(own);
        }
    }
    found.into_iter().filter_map(|(file, own)| Some((file, own?))).collect()
}

/// What is said for the text *id* that the file of its language does not have. As Anno 1800 does it; what Anno 117 shows
/// is not known, and the *english* text here is our choice.
fn stands_in(languages: &Languages, id: &str, english: &str) -> String {
    languages.missing(id).unwrap_or_else(|| english.to_string())
}

/// All texts of the *game* by their numbers, in the language that was taken (`language::takes`).
pub(crate) fn shown(game: &Game) -> Result<HashMap<String, String>, String> {
    let read = |name: &str| game.bytes(name).map(|own| String::from_utf8_lossy(&own).into_owned());
    let owned =
        |text: &str| texts(text).into_iter().map(|(id, own)| (id.to_string(), own)).collect();
    let from = sources(game.which).texts;
    let english: HashMap<String, String> = owned(&read(from)?);
    let Some(own) = language::taken(game) else { return Ok(english) };
    let file = own.0.file(&own.1);
    if file == from {
        return Ok(english);
    }
    // When there is no such file the list tells it.
    let Ok(text) = read(&file) else { return Ok(english) };
    let mut all: HashMap<String, String> = owned(&text);
    for (id, english) in english {
        all.entry(id).or_insert_with_key(|id| stands_in(&own.0, id, &english));
    }
    Ok(all)
}

/// Give the *things* the names of another language, by its texts *shown*. The rows stay those of the English names, and
/// so do the groups: each is called as the first thing in it says. How many texts were missing, and how many empty: those
/// stay English.
fn tell(
    things: &mut [Thing],
    shown: &HashMap<&str, String>,
    missing: impl Fn(&str, &str) -> String,
) -> [usize; 2] {
    let mut counts = [0; 2];
    let mut said = |id: &str, english: &str| match shown.get(id) {
        _ if id.is_empty() => english.to_string(),
        Some(own) if !own.is_empty() => own.clone(),
        Some(_) => {
            counts[1] += 1;
            english.to_string()
        }
        None => {
            counts[0] += 1;
            missing(id, english)
        }
    };
    let mut groups: HashMap<String, String> = HashMap::new();
    for one in &mut *things {
        let group = groups
            .entry(one.group.clone())
            .or_insert_with(|| said(&one.said[1], &one.group))
            .clone();
        let name = said(&one.said[0], &one.name);
        // The English ones are among the words already.
        one.words += &format!(" {name} {group}").to_lowercase();
        let own = words_of(&name).join(" ");
        if !one.names.contains(&own) {
            one.names.push(own);
        }
        (one.name, one.group) = (name, group);
    }
    in_order(things);
    counts
}

/// By group and name, those of rank `Other` last.
fn in_order(things: &mut [Thing]) {
    things.sort_by_cached_key(|one| {
        (one.rank == Rank::Other, one.group.to_lowercase(), one.name.to_lowercase())
    });
}

impl Catalogue {
    /// With the names in the language that was taken (`language::takes`).
    pub fn read(game: &Game) -> Result<Self, String> {
        let own = language::taken(game);
        Self::read_in(game, own.as_deref().map(|(all, name)| (all, name.as_str())))
    }

    /// With the names in that *language* of the game. None: English.
    pub fn read_in(game: &Game, language: Option<(&Languages, &str)>) -> Result<Self, String> {
        let from = sources(game.which);
        let text =
            |name: &str| game.bytes(name).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let other =
            language.map(|(all, name)| (all, all.file(name))).filter(|own| own.1 != from.texts);
        let (shown, other) = thread::scope(|scope| {
            let other = other
                .map(|(all, file)| (all, scope.spawn(move || text(&file).map(|own| (file, own)))));
            (text(from.texts), other.map(|(all, own)| (all, own.join().expect("the texts"))))
        });
        let shown = shown?;
        let shown = texts(&shown);
        let mut by_template = HashMap::new();
        let templates = text(from.templates)?;
        let nodes = Node::read(&templates);
        groups(&nodes, "", &mut by_template);
        let raw = game.together(from.assets)?;
        let (assets, shakes, scenarios) = thread::scope(|scope| {
            let scenarios = (game.which == Which::Anno1800).then(|| {
                scope.spawn(|| {
                    let files = scenarios_1800::files(&Program::open(&game.exe())?, &raw)?;
                    files
                        .iter()
                        .map(|own| Ok(Node::read(&text(own)?)))
                        .collect::<Result<Vec<Node>, String>>()
                })
            });
            let shakes = (game.which == Which::Anno117).then(|| {
                scope.spawn(|| {
                    let noise = Program::open(&game.exe()).ok().and_then(|own| Noise::read(&own));
                    Some(shakes_117::read(&raw, &game.bytes(from.properties).ok()?, noise))
                })
            });
            let assets = read_assets(&raw, game);
            let shakes = shakes.map(|own| own.join().expect("the shakes").unwrap_or_default());
            (assets, shakes, scenarios.map(|own| own.join().expect("the scenarios")))
        });
        let mut assets = assets.ok_or_else(|| format!("{}: not readable", from.assets))?;
        let of_main = assets.len();
        let scenarios_told = scenarios.map(|own| match own {
            Ok(all) => {
                let found: Vec<_> = all.iter().map(|one| of_scenario(one, &assets, game)).collect();
                let lost: usize = found.iter().map(|own| own.1).sum();
                assets.extend(found.into_iter().flat_map(|own| own.0));
                let own = assets.len() - of_main;
                format!(
                    "{} scenarios: {own} objects with files of their own, {lost} without a name",
                    all.len()
                )
            }
            Err(why) => why,
        });
        of_templates(game.which, &nodes, &mut assets);
        let named: HashSet<&str> =
            assets.iter().flat_map(|one| &one.files).map(String::as_str).collect();
        let is_copy = |name: &str| {
            name.strip_prefix("shared/").is_some_and(|rest| game.has(&format!("data/{rest}")))
        };
        let mut others: Vec<String> = game
            .names()
            .filter(|name| name.ends_with(".cfg") && !named.contains(name) && !is_copy(name))
            .map(str::to_string)
            .collect();
        others.sort_unstable();
        let mut files: Vec<(String, Vec<i64>)> = Vec::new();
        let mut places: HashMap<String, usize> = HashMap::new();
        for one in &assets[..of_main] {
            for file in &one.files {
                let place = *places.entry(file.clone()).or_insert(files.len());
                if place == files.len() {
                    files.push((file.clone(), Vec::new()));
                }
                files[place].1.push(one.guid);
            }
        }
        let sequences = match game.which {
            Which::Anno1800 => sequence_ids(&raw),
            Which::Anno117 => Vec::new(), // its assets have none
        };
        let starts = starts(&assets, &sequences);
        let (mut opens, mut opens_usual): (HashMap<String, Vec<i64>>, _) = Default::default();
        if game.which == Which::Anno1800 {
            match States::read(game, &sequences) {
                Ok(own) => opens_usual = vec![own.works, own.rests],
                Err(problem) => eprintln!("which sequence a building plays: {problem}"),
            }
        }
        if game.which == Which::Anno117 {
            match Opens::read(game, &raw, &text(from.properties)?) {
                Ok(all) => {
                    opens_usual = all.of_part();
                    let mut by_template = HashMap::new();
                    opens_117::of_templates(&nodes, &mut by_template);
                    let mut said: HashMap<String, (bool, opens_117::Own)> = HashMap::new();
                    for one in &assets {
                        let mut own = one.opens.clone();
                        if let Some(above) = by_template.get(&one.template) {
                            own.fill(above);
                        }
                        let Some(weight) = own.weight() else { continue };
                        for file in &one.files {
                            if said.get(file).is_none_or(|own| !own.0 && weight) {
                                said.insert(file.clone(), (weight, own.clone()));
                            }
                        }
                    }
                    opens = said.into_iter().map(|(file, own)| (file, all.of(&own.1))).collect();
                }
                Err(problem) => eprintln!("which sequences the objects open with: {problem}"),
            }
        }
        // Of Anno 117 no asset names a file that goes off, and its .cfg files say how it goes:
        // `sails_117`.
        let (destroyed, walks) = match game.which {
            Which::Anno1800 => {
                let usual = Node::read(&text(from.properties)?);
                (
                    destroyed(&assets, &nodes, &usual, game),
                    walks(&assets, &nodes, &usual, &sequences),
                )
            }
            Which::Anno117 => Default::default(),
        };
        let struck = match game.which {
            Which::Anno1800 => Struck::default(),
            Which::Anno117 => struck(
                &assets,
                struck_117::table(&raw),
                &nodes,
                &Node::read(&text(from.properties)?),
            ),
        };
        let falls = match game.which {
            Which::Anno1800 => HashMap::new(), // NOT FOUND: its rule
            Which::Anno117 => falls(&assets),
        };
        let plans = plans::Said::read(game.which, &raw, &templates, &text(from.properties)?);
        let own = assets.iter().map(|one| (one.guid, one.template.as_str(), one.files.as_slice()));
        let grid = build_grid::Said::read(game.which, &raw, &text(from.properties)?);
        let facing = Facing::read(game.which, &nodes, &raw, own);
        let on_water = on_water(&assets, &nodes);
        let mut lasts = HashMap::new();
        for one in assets.iter().filter(|one| one.lasts != [None; 2]) {
            for file in &one.files {
                lasts.entry(file.clone()).or_insert(one.lasts); // the first asset with it
            }
        }
        let grounds = grounds(&assets);
        let mut things = things(&assets, &shown, &by_template);
        let mut names_told = None;
        match other {
            Some((all, Ok((file, own)))) => {
                let [missing, empty] =
                    tell(&mut things, &texts(&own), |id, english| stands_in(all, id, english));
                names_told = Some(match all.missing("") {
                    Some(_) => format!(
                        "{file}: {missing} names are not there, {empty} are empty and stay English"
                    ),
                    // An empty text of Anno 117 has no end of its own, so both are the same here.
                    None => format!(
                        "{file}: names without a text: {}. They stay English: what the game shows for them is not known",
                        missing + empty
                    ),
                });
            }
            Some((_, Err(why))) => {
                names_told = Some(format!("NOT FOUND, so the names are English: {why}"))
            }
            None => {}
        }
        let looks = all_looks(&things, &assets[..of_main]);
        Ok(Self {
            names_told,
            scenarios_told,
            looks,
            plans,
            grid,
            facing,
            on_water,
            walks,
            lasts,
            grounds,
            things,
            others,
            owner: owner(game.which, &raw),
            sequences,
            shakes,
            falls,
            destroyed,
            struck,
            starts,
            opens,
            opens_usual,
            named: files,
            places,
        })
    }

    /// The assets that show the file *cfg*, in the order of assets.xml.
    pub fn assets_of(&self, cfg: &str) -> &[i64] {
        self.places.get(cfg).map_or(&[], |&place| &self.named[place].1)
    }

    /// The .cfg files that assets name, in the order of assets.xml.
    pub fn named(&self) -> impl Iterator<Item = &str> {
        self.named.iter().map(|(file, _)| file.as_str())
    }

    /// Anno 117: the ground that the .cfg stands for: it is the first of the pieces from which that is laid.
    pub fn ground(&self, cfg: &str) -> Option<&Ground> {
        self.grounds.get(cfg)
    }

    /// How long the effects of the object with this .cfg last, as far as its asset says it.
    pub fn lasts(&self, cfg: &str) -> [Option<f64>; 2] {
        self.lasts.get(&cfg.to_lowercase()).copied().unwrap_or_default()
    }

    /// Anno 117: how far the ground may fall away under the object with this .cfg; None: the game knows no limit.
    pub fn falls(&self, cfg: &str) -> Option<f64> {
        self.falls.get(&cfg.to_lowercase()).copied()
    }

    /// Anno 117: what a projectile shows where it hits; empty in Anno 1800.
    pub fn struck(&self) -> &Struck {
        &self.struck
    }

    /// Anno 1800: what goes off when the object with this .cfg is destroyed, as the first asset says that has some.
    pub fn destroyed(&self, cfg: &str) -> Option<&Destroyed> {
        self.destroyed.get(&cfg.to_lowercase())
    }

    /// Anno 1800: how the object with this .cfg goes somewhere by itself. None: it does not.
    pub fn walks(&self, cfg: &str) -> Option<Walks> {
        self.walks.get(&cfg.to_lowercase()).copied()
    }

    /// Whether the game puts the object with this .cfg on the water.
    pub fn is_on_water(&self, cfg: &str) -> bool {
        self.on_water.contains(&cfg.to_lowercase())
    }

    /// Anno 1800: the sequence that an object starts with, as the first asset says that names this .cfg and has one.
    /// The .cfg may not have it. What its .fc orders comes before (`People::orders`).
    pub fn starts(&self, cfg: &str) -> Option<i64> {
        self.starts.get(&cfg.to_lowercase()).copied()
    }

    /// The numbers of the sequences that the object with this .cfg opens with, the best first; it plays the first that
    /// it has. Anno 1800: what its buildings play at work, then what they play at rest (`states_1800`).
    pub fn opens(&self, cfg: &str) -> &[i64] {
        let cfg = cfg.to_lowercase();
        // A copy is what the file is that it was made from.
        let from = || self.opens.get(&format!("data/{}", cfg.strip_prefix("shared/")?));
        self.opens.get(&cfg).or_else(from).unwrap_or(&self.opens_usual)
    }

    /// The things that answer to *query*, in the order of `search`.
    pub fn find(&self, query: &str) -> Vec<&Thing> {
        self.search(query).things
    }

    /// What answers to *query*: things that have all of its words somewhere, in any order and spelling. A number of three
    /// digits or more is a GUID too; a path without spaces means that path; * and ? stand for any letters.
    ///
    /// Things of one group stay together. First comes the group with the best match, and in it the best thing: its
    /// name is the query, or has it, or the words are only somewhere.
    pub fn search(&self, query: &str) -> Found<'_> {
        let Some(asked) = Query::of(query) else {
            let others = self.others.iter().map(String::as_str).collect();
            return Found { things: self.things.iter().collect(), others, is_other_better: false };
        };
        let things = self.things.iter().filter_map(|one| Some((asked.tier(one)?, one)));
        let mut things: Vec<(u8, &Thing)> = things.collect();
        let mut groups: HashMap<&str, (u8, usize)> = HashMap::new();
        for (place, (tier, thing)) in things.iter().enumerate() {
            let own = groups.entry(&thing.group).or_insert((*tier, place));
            own.0 = own.0.min(*tier);
        }
        things.sort_by_key(|(tier, thing)| (groups[thing.group.as_str()], *tier));
        let others = self.others.iter().filter(|file| asked.has(file));
        let mut others: Vec<(u8, &str)> =
            others.map(|file| (asked.nearness(&[stem(file)]), file.as_str())).collect();
        others.sort_by_key(|(tier, _)| *tier);
        let is_other_better = things.iter().all(|(tier, _)| *tier == FAR)
            && others.iter().any(|(tier, _)| *tier < FAR);
        Found {
            things: things.into_iter().map(|(_, thing)| thing).collect(),
            others: others.into_iter().map(|(_, file)| file).collect(),
            is_other_better,
        }
    }
}

/// The answer to a search.
#[derive(Clone, Debug, Default)]
pub struct Found<'a> {
    pub things: Vec<&'a Thing>,
    /// Files that no asset names.
    pub others: Vec<&'a str>,
    /// The others belong before the things: the name of one is near to the query, and that of no thing is.
    pub is_other_better: bool,
}

/// The query is only somewhere in the words of a thing, not in its name.
const FAR: u8 = 2;

/// What a search asks for: words in any order, a path from the start of a folder on, or a pattern.
pub enum Query {
    Words { words: Vec<Vec<String>>, pairs: Vec<String>, phrases: Vec<String>, guid: Option<i64> },
    Path(String),
    Pattern(String),
}

impl Query {
    /// None: it asks for nothing, so everything answers.
    pub fn of(query: &str) -> Option<Self> {
        let query = query.trim().to_lowercase();
        if query.contains(['*', '?']) {
            return Some(Self::Pattern(format!("*{query}*")));
        }
        let path = query.replace('\\', "/");
        if path.contains('/') && !path.contains(char::is_whitespace) {
            return Some(Self::Path(format!("/{}", path.trim_matches('/'))));
        }
        let words = words_of(&query);
        if words.is_empty() {
            return None;
        }
        let number = query
            .strip_prefix("guid")
            .map_or(query.as_str(), |rest| rest.trim_matches([' ', ':', '=', '#']));
        let is_guid = (3..=10).contains(&number.len())
            && number.bytes().all(|letter| letter.is_ascii_digit());
        Some(Self::Words {
            phrases: spellings(&words.join(" ")),
            // Folders write "pirate outpost" as one word.
            pairs: words.windows(2).map(|two| two.concat()).collect(),
            words: words.iter().map(|word| spellings(word)).collect(),
            guid: number.parse().ok().filter(|_| is_guid),
        })
    }

    /// Whether *text*, in lower case, answers.
    pub fn has(&self, text: &str) -> bool {
        match self {
            Self::Words { words, pairs, .. } => words.iter().enumerate().all(|(at, own)| {
                let mut joined = pairs[at.saturating_sub(1)..pairs.len().min(at + 1)].iter();
                own.iter().any(|word| text.contains(word.as_str()))
                    || joined.any(|pair| text.contains(pair.as_str()))
            }),
            Self::Path(path) => format!("/{text}").contains(path.as_str()),
            Self::Pattern(pattern) => fits(pattern, text),
        }
    }

    /// 0: one of *names* is the query, 1: one has it, else `FAR`.
    fn nearness(&self, names: &[String]) -> u8 {
        let Self::Words { phrases, .. } = self else { return FAR };
        let of_one = |name: &String| match () {
            () if phrases.contains(name) => 0,
            () if phrases.iter().any(|phrase| name.contains(phrase.as_str())) => 1,
            () => FAR,
        };
        names.iter().map(of_one).min().unwrap_or(FAR)
    }

    /// How near *thing* is; None: it does not answer.
    fn tier(&self, thing: &Thing) -> Option<u8> {
        match self {
            Self::Words { guid: Some(guid), .. } if thing.guids.contains(guid) => Some(0),
            Self::Words { .. } => self.has(&thing.words).then(|| self.nearness(&thing.names)),
            Self::Pattern(_) => self.has(&thing.words).then_some(FAR),
            Self::Path(_) => thing.files.iter().any(|file| self.has(file)).then_some(FAR),
        }
    }
}

/// Whether *text* is as *pattern* says, where * is any letters and ? is one.
fn fits(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), text.chars().collect());
    let (mut at, mut from, mut star) = (0, 0, None);
    while from < text.len() {
        match pattern.get(at) {
            Some('*') => (star, at) = (Some((at, from)), at + 1),
            Some(&letter) if letter == '?' || letter == text[from] => {
                (at, from) = (at + 1, from + 1)
            }
            _ => {
                // The last star takes one letter more.
                let Some((place, begun)) = star else { return false };
                star = Some((place, begun + 1));
                (at, from) = (place + 1, begun + 1);
            }
        }
    }
    pattern[at..].iter().all(|&letter| letter == '*')
}

/// The name of a file as words, without folder and ending.
fn stem(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    words_of(name.rsplit_once('.').map_or(name, |(stem, _)| stem)).join(" ")
}

fn words_of(text: &str) -> Vec<String> {
    let is_between = |letter: char| letter.is_whitespace() || "_-/\\.·…[]()|,".contains(letter);
    text.to_lowercase()
        .split(is_between)
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// British and American spellings: the game shows "Stage Theater", its folder is stage_theatre.
const SPELLINGS: [(&str, &str); 9] = [
    ("theatre", "theater"),
    ("harbour", "harbor"),
    ("centre", "center"),
    ("colour", "color"),
    ("armoury", "armory"),
    ("jewellery", "jewelry"),
    ("grey", "gray"),
    ("labour", "labor"),
    ("neighbour", "neighbor"),
];

/// The *word*, and how it is written on the other side of the sea.
fn spellings(word: &str) -> Vec<String> {
    let mut found = vec![word.to_string()];
    for (one, other) in SPELLINGS {
        for (from, to) in [(one, other), (other, one)] {
            if word.contains(from) {
                found.push(word.replace(from, to));
            }
        }
    }
    found
}

/// Those of the *assets* that name a folder of pieces and no file have the .cfg files that lie in it, by their names.
fn laid_of(assets: &mut [Asset], game: &Game) {
    let is_laid = |own: &Asset| own.files.is_empty() && !own.folder.is_empty();
    let mut pieces: HashMap<String, Vec<String>> =
        assets.iter().filter(|own| is_laid(own)).map(|own| (own.folder.clone(), vec![])).collect();
    if pieces.is_empty() {
        return;
    }
    for name in game.names().filter(|own| own.ends_with(".cfg")) {
        let folder = name.rsplit_once('/').and_then(|own| pieces.get_mut(own.0));
        folder.into_iter().for_each(|own| own.push(name.to_owned()));
    }
    pieces.values_mut().for_each(|own| own.sort_unstable());
    for own in assets.iter_mut().filter(|own| is_laid(own)) {
        own.files.clone_from(&pieces[&own.folder]);
    }
}

/// What opens as an area. A field does not, though the game lays it so too: who opens one wants to see the bed, and it is
/// laid round its farm (`modules`).
fn grounds(assets: &[Asset]) -> HashMap<String, Ground> {
    let lies_there = |own: &Asset| {
        let within = |file: &String| file.rsplit_once('/').is_some_and(|at| at.0 == own.folder);
        own.is_field != Some(true) && !own.folder.is_empty() && own.files.iter().all(within)
    };
    let mut found = HashMap::new();
    for own in assets.iter().filter(|own| lies_there(own)) {
        let Some(first) = own.files.first() else { continue };
        let is_directed = own.is_directed.unwrap_or(false);
        let ground = || Ground { files: own.files.clone(), is_directed };
        found.entry(first.clone()).or_insert_with(ground); // the first asset with it
    }
    found
}

/// The assets that have a shipped .cfg and a template, their own or that of their base. All cores read.
fn read_assets(text: &[u8], game: &Game) -> Option<Vec<Asset>> {
    let tags: &[u8] = match game.which {
        Which::Anno1800 => b"<Filename>\n<Cfg>\n<CFG>\n<FileName>",
        Which::Anno117 => b"<Filename>\n<Cfg>\n<CFG>\n<FileName>\n<Polygon>",
    };
    let wanted = Wanted::new(b"", tags)?;
    let mut entries = assets::entries(text, &wanted, Reading::Bytes)?;
    let bases: HashMap<i64, i64> = entries.iter().map(|one| (one.guid, one.base)).collect();
    let mut needed: HashSet<i64> = HashSet::new();
    for one in entries.iter().filter(|one| one.tags != 0 || one.base != -1) {
        let mut guid = one.guid;
        while needed.insert(guid) {
            let Some(&base) = bases.get(&guid) else { break };
            guid = base;
        }
    }
    entries.retain(|one| needed.contains(&one.guid));
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get());
    let parts = entries.chunks(entries.len().div_ceil(cores).max(1));
    let mut found: Vec<Asset> = thread::scope(|scope| {
        let running: Vec<_> = parts
            .map(|part| {
                scope.spawn(move || {
                    let one = |one: &assets::Entry| {
                        asset(one.guid, one.base, &text[one.start as usize..one.end as usize], game)
                    };
                    part.iter().map(one).collect::<Vec<Asset>>()
                })
            })
            .collect();
        running.into_iter().flat_map(|one| one.join().expect("a part of the assets")).collect()
    });
    laid_of(&mut found, game);
    inherit(&mut found);
    found.retain(|one| !one.files.is_empty() && !one.template.is_empty());
    Some(found)
}

fn things(
    assets: &[Asset],
    shown: &HashMap<&str, String>,
    by_template: &HashMap<String, String>,
) -> Vec<Thing> {
    let mut found: Vec<Thing> = Vec::new();
    let mut numbers = HashMap::new();
    for one in assets {
        let guid = one.guid.to_string();
        let text = |key: &str| shown.get(key).filter(|text| !text.is_empty()).cloned();
        let known = [&one.text, &guid].into_iter().find_map(|id| Some((id, text(id)?)));
        let (id, name) =
            known.map_or_else(|| ("", readable(&one.name)), |(id, name)| (id.as_str(), name));
        let menu = text(&one.menu);
        let said = [id.to_string(), menu.as_ref().map_or(String::new(), |_| one.menu.clone())];
        let category = by_template.get(&one.template).map_or("", String::as_str);
        let rank = match (&menu, category) {
            (Some(_), _) => Rank::Built,
            (None, "") => Rank::Other,
            _ => Rank::Grouped,
        };
        let group = menu.unwrap_or_else(|| spaced(&one.template));
        let number =
            *numbers.entry((name.to_lowercase(), group.to_lowercase())).or_insert(found.len());
        if number == found.len() {
            let (guids, files, words) =
                (Vec::new(), Vec::new(), format!("{name} {group}").to_lowercase());
            let names = vec![words_of(&name).join(" ")];
            found.push(Thing {
                name,
                group,
                rank,
                guids,
                files,
                icon: String::new(),
                words,
                names,
                said,
            });
        }
        let thing = &mut found[number];
        thing.rank = thing.rank.min(rank);
        if one.guid != OF_SCENARIO {
            thing.guids.push(one.guid);
        }
        if thing.icon.is_empty() {
            thing.icon.clone_from(&one.icon);
        }
        thing.words += &format!(" {} {} {category}", one.name, one.template).to_lowercase();
        let inner = words_of(&one.name).join(" ");
        if !thing.names.contains(&inner) {
            thing.names.push(inner);
        }
        for file in &one.files {
            if !thing.files.contains(file) {
                thing.words.push(' ');
                thing.words += file;
                thing.names.push(stem(file));
                thing.files.push(file.clone());
            }
        }
    }
    in_order(&mut found);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(guid: i64, name: &str, template: &str, file: &str) -> Asset {
        let [name, template, text] = [name, template, ""].map(str::to_string);
        let [menu, icon, start] = [const { String::new() }; 3];
        Asset {
            guid,
            base: -1,
            template,
            name,
            text,
            menu,
            icon,
            files: vec![file.into()],
            folder: String::new(),
            is_directed: None,
            is_field: None,
            looks: Vec::new(),
            start,
            opens: Default::default(),
            fall: None,
            lasts: [None; 2],
            destroyed: Said::default(),
            struck: Default::default(),
            on_water: None,
            walks: None,
            skins: Vec::new(),
        }
    }

    #[test]
    fn the_first_owner_has_a_colour() {
        let text =
            b"<ParticipantColors><Color1><ParticipantColor>-65536</ParticipantColor></Color1>";
        assert_eq!(owner(Which::Anno1800, text), Some([1.0, 0.0, 0.0]));
        assert_eq!(owner(Which::Anno117, text), None);
    }

    #[test]
    fn an_object_starts_with_what_its_first_asset_names() {
        let numbers = sequence_ids(
            b"<A><SequenceIDs><default>0</default><Work01>1000</Work01></SequenceIDs></A>",
        );
        let mut all = [1, 2, 3]
            .map(|guid| asset(guid, "a", "Farm", if guid < 3 { "a.cfg" } else { "b.cfg" }));
        (all[1].start, all[2].start) = ("work01".into(), "default".into());
        let found = starts(&all, &numbers);
        assert_eq!((found.get("a.cfg"), found.get("b.cfg")), (Some(&1000), None));
    }

    #[test]
    fn what_an_asset_does_not_say_comes_from_its_base_and_then_from_its_template() {
        let mut all = [1, 2, 3].map(|guid| asset(guid, "a", "Wall", "a.cfg"));
        all[1].base = 1;
        all[0].text = "5".into();
        (all[2].text, all[2].menu) = ("6".into(), "9".into());
        inherit(&mut all);
        let templates = "<Templates><Group><Name>g</Name><Template><Name>Wall</Name><Properties><Building>\
            <BuildingCategoryName>7</BuildingCategoryName></Building><Text><OasisId>8</OasisId></Text>\
            </Properties></Template></Group></Templates>";
        of_templates(Which::Anno117, &Node::read(templates), &mut all);
        assert_eq!(all.each_ref().map(|one| one.text.as_str()), ["5", "5", "6"]);
        assert_eq!(all.each_ref().map(|one| one.menu.as_str()), ["7", "7", "9"]);
        // Each game has its own tag for the text.
        let text = |which, tag: &str| {
            let mut own = [asset(4, "a", "Wall", "a.cfg")];
            of_templates(which, &Node::read(&templates.replace("OasisId", tag)), &mut own);
            own[0].text.clone()
        };
        let both = ["OasisId", "TextOverride"];
        assert_eq!(both.map(|tag| text(Which::Anno117, tag)), ["8", ""]);
        assert_eq!(both.map(|tag| text(Which::Anno1800, tag)), ["", "8"]);
    }

    /// No thing has a name of the makers where the game would show one (counted 2026-12-27: 111 of Anno 117 and 454 of
    /// Anno 1800 had), and what only the template says of the menu is there (273 and 489 had it not).
    #[test]
    #[ignore = "needs the games"]
    fn another_ship_has_the_name_of_its_base() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = Catalogue::read_in(&game, None).unwrap();
            let name = |guid: i64| own.things.iter().find(|one| one.guids.contains(&guid));
            let built = own.things.iter().filter(|one| one.rank == Rank::Built).count();
            println!("THINGS {:?}: {}, of them built {built}", game.which, own.things.len());
            let called = |guid| name(guid).unwrap().name.as_str();
            let group = |guid| name(guid).unwrap().group.as_str();
            match game.which {
                Which::Anno117 => {
                    assert_eq!(
                        (called(150441), group(153386)),
                        ("Penteconter", "Defensive Building")
                    );
                }
                Which::Anno1800 => {
                    // The second one has a text of its own too: "Clipper".
                    assert_eq!((called(5187), called(105538)), ("Square Tower", "Paddle Steamer"));
                    assert_eq!(group(1010343), "Residence");
                }
            }
        }
    }

    #[test]
    fn assets_of_one_name_are_one_thing() {
        let shown = texts(
            "<Text><GUID>71</GUID><Text>Stage &amp; Theater</Text></Text><Text><LineId>5</LineId>\n<Text>No</Text>",
        );
        assert_eq!(shown["71"], "Stage & Theater");
        assert_eq!(shown["5"], "No");
        let all = [
            asset(9, "tree_beech_02", "Prop", "data/a/tree.cfg"),
            asset(71, "stage_01", "CultureBuilding", "data/a/stage_theatre.cfg"),
            asset(71, "stage_02", "CultureBuilding", "data/a/stage_theatre_2.cfg"),
        ];
        let by_template = [("CultureBuilding".into(), "Objects / Buildings".into())].into();
        let own = Catalogue {
            things: things(&all, &shown, &by_template),
            others: Vec::new(),
            ..Catalogue::default()
        };
        assert_eq!(own.things.len(), 2);
        assert_eq!(
            (own.things[0].files.len(), own.things[0].group.as_str()),
            (2, "Culture Building")
        );
        assert_eq!(own.things[1].name, "Tree beech 02");
        let first = |query: &str| own.find(query).first().map(|one| one.guids[0]);
        assert_eq!(
            [first("theatre stage"), first("guid 071"), first("beech"), first("ship")],
            [Some(71), Some(71), Some(9), None]
        );
    }

    #[test]
    fn a_place_where_a_line_may_break_is_no_letter() {
        assert_eq!(one_line("\u{200b}燕麦\u{200b}农场  2"), "燕麦农场 2");
    }

    #[test]
    fn another_language_has_the_same_rows_and_both_names_answer() {
        let mut assets = [
            asset(1, "a_01", "Farm", "data/a.cfg"),
            asset(2, "b_01", "Farm", "data/b.cfg"),
            asset(3, "c_01", "Farm", "data/c.cfg"),
            asset(4, "d_01", "Farm", "data/d.cfg"),
        ];
        assets[..2].iter_mut().for_each(|own| own.menu = "9".into());
        let english = HashMap::from([("1", "Mill"), ("2", "Mill"), ("3", "Barn"), ("9", "Food")]);
        // The two mills are one row, also where they are called otherwise in the other language.
        let other = HashMap::from([("1", "Zmühle"), ("2", "Windrad"), ("9", "Essen")]);
        let texts = |own: HashMap<&'static str, &str>| -> HashMap<&str, String> {
            own.into_iter().map(|(id, own)| (id, own.to_string())).collect()
        };
        let mut found = things(&assets, &texts(english), &HashMap::new());
        let rows = |all: &[Thing]| {
            let mut own: Vec<_> = all.iter().map(|own| own.guids.clone()).collect();
            own.sort();
            own
        };
        let before = rows(&found);
        let counts = tell(&mut found, &texts(other), |id, _| format!("No {id}"));
        assert_eq!((rows(&found), counts), (before, [1, 0]));
        let names = |query: &str| -> Vec<String> {
            let asked = Query::of(query).unwrap();
            found
                .iter()
                .filter(|own| asked.tier(own).is_some_and(|own| own < FAR))
                .map(|own| own.name.clone())
                .collect()
        };
        assert_eq!(
            [names("mill"), names("zmühle")],
            [["Zmühle"], ["Zmühle"]].map(|own| own.map(String::from).to_vec())
        );
        assert_eq!(names("barn"), ["No 3"]);
        // One without a text keeps its inner name.
        assert_eq!(names("d 01"), ["D 01"]);
    }

    /// What names no .cfg but a folder of pieces stands in the list too, and all else as before.
    #[test]
    #[ignore = "needs the games"]
    fn grounds_that_are_laid_from_pieces_are_in_the_list() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let text = game.bytes(sources(game.which).assets).unwrap();
            let clock = std::time::Instant::now();
            let assets = read_assets(&text, &game).unwrap();
            println!("{:?}: read in {:.2} s", game.which, clock.elapsed().as_secs_f64());
            let laid: Vec<_> = assets.iter().filter(|own| !own.folder.is_empty()).collect();
            let mut kinds: std::collections::BTreeMap<&str, usize> = Default::default();
            laid.iter().for_each(|own| *kinds.entry(own.template.as_str()).or_default() += 1);
            println!("  {} laid from pieces: {kinds:?}", laid.len());
            let mut areas: std::collections::BTreeMap<(&str, bool), usize> = Default::default();
            let own = grounds(&assets);
            for one in &laid {
                *areas.entry((&one.template, own.contains_key(&one.files[0]))).or_default() += 1;
            }
            println!("  {} open as an area, by their template: {areas:?}", own.len());
            for own in laid.iter().filter(|own| own.is_field == Some(true)) {
                println!("  a field: {} {}", own.name, own.files[0]);
                assert!(!areas.contains_key(&(&own.template, true)), "{areas:?}");
            }
            assert!(!areas.contains_key(&("PolygonObject", false)), "{areas:?}");
            assert_eq!(laid.is_empty(), game.which == Which::Anno1800);
            let is_there = |own: &&&Asset| own.files.iter().all(|file| game.has(file));
            assert_eq!(laid.iter().filter(is_there).count(), laid.len());
            let all = Catalogue::read(&game).unwrap();
            let is_new = |own: &&Thing| {
                own.guids.iter().all(|guid| laid.iter().any(|own| own.guid == *guid))
            };
            for own in all.things.iter().filter(is_new).filter(|_| !laid.is_empty()) {
                let first = &own.files[0];
                println!("  {} / {}: {} files, {first}", own.group, own.name, own.files.len());
            }
            println!("  {} rows, {} files that no asset names", all.things.len(), all.others.len());
        }
    }

    /// Anno 117: the names of 20 objects in each language that it ships, beside the lines of the game's own files; and what
    /// falls back on the English name.
    #[test]
    #[ignore = "needs Anno 117"]
    fn each_language_of_117_has_the_names_of_its_own_file() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            if game.which != Which::Anno117 {
                continue;
            }
            let all = Languages::read(&game).unwrap();
            let english = Catalogue::read_in(&game, None).unwrap();
            let mut asked: Vec<(i64, String, String)> = english
                .things
                .iter()
                .filter(|own| own.rank != Rank::Other && !own.said[0].is_empty())
                .map(|own| (own.guids[0], own.said[0].clone(), own.name.clone()))
                .collect();
            asked.sort();
            let step = asked.len() / 20;
            let asked: Vec<_> = asked.into_iter().step_by(step).take(20).collect();
            assert_eq!(asked.len(), 20);
            let mut languages = 0;
            for language in all.shipped(&game) {
                let file = all.file(language);
                let text = String::from_utf8(game.bytes(&file).unwrap()).unwrap().replace('\r', "");
                let own = Catalogue::read_in(&game, Some((&all, language))).unwrap();
                let (mut from_file, mut stays) = (0, Vec::new());
                for (guid, id, english) in &asked {
                    let shown =
                        &own.things.iter().find(|own| own.guids.contains(guid)).unwrap().name;
                    // The line of the file itself, without `texts`.
                    let line = text.split_once(&format!("<LineId>{id}</LineId>")).map(|own| own.1);
                    let line = line.and_then(|own| own.trim_start().strip_prefix("<Text>"));
                    match line.and_then(|own| own.split_once("</Text>")) {
                        Some((line, _)) => {
                            let line = plain(&line.replace('\u{200b}', ""));
                            assert_eq!(shown, &one_line(&line), "{language} {guid}");
                            // Whoever types what one sees finds it.
                            let typed = Query::of(shown).unwrap();
                            let found = own.things.iter().any(|own| {
                                own.guids.contains(guid)
                                    && typed.tier(own).is_some_and(|own| own < FAR)
                            });
                            assert!(found, "{language} {guid}: {shown} is not found by its name");
                            from_file += 1;
                        }
                        None => {
                            assert_eq!(shown, english, "{language} {guid}");
                            stays.push(guid);
                        }
                    }
                    println!("NAME\t{language}\t{guid}\t{id}\t{shown}");
                }
                let of_file = texts(&text);
                for own in &english.things {
                    if !own.said[0].is_empty()
                        && of_file.get(own.said[0].as_str()).is_none_or(String::is_empty)
                    {
                        println!(
                            "STAYS ENGLISH\t{language}\t{:?}\t{}\t{}",
                            own.guids, own.said[0], own.name
                        );
                    }
                }
                languages += 1;
                println!(
                    "LANGUAGE\t{language}\t{file}\t{from_file} of 20\t{stays:?}\t{:?}",
                    own.names_told
                );
            }
            assert_eq!(languages, 12);
        }
    }

    /// Each language of both games: the rows are those of the English list, and what the second file costs.
    #[test]
    #[ignore = "needs the games"]
    fn every_language_has_the_rows_of_the_english_list() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let all = Languages::read(&game).unwrap();
            let timed = |own: Option<(&Languages, &str)>| {
                let began = std::time::Instant::now();
                let found = Catalogue::read_in(&game, own).unwrap();
                let mut rows: Vec<_> =
                    found.things.iter().map(|own| (own.guids.clone(), own.files.clone())).collect();
                rows.sort();
                (
                    began.elapsed().as_millis(),
                    rows,
                    found.things.iter().map(|own| own.name.clone()).collect::<Vec<_>>(),
                )
            };
            timed(None); // the first one waits for the disk
            let (usual, rows, english) = timed(None);
            for name in all.shipped(&game) {
                let (time, own, names) = timed(Some((&all, name)));
                assert!(own == rows, "{name}");
                assert!(
                    (names == english) == (all.file(name) == sources(game.which).texts),
                    "{name}"
                );
                println!(
                    "LANGUAGE {name}: {} rows, {time} ms, the English list {usual} ms",
                    own.len()
                );
            }
        }
    }

    #[test]
    fn an_asset_has_what_its_base_says() {
        let mut all = [
            asset(1, "a", "Farm", "a.cfg"),
            asset(2, "b", "", "b.cfg"),
            asset(3, "c", "", "c.cfg"),
        ];
        all[2].files.clear();
        (all[0].base, all[1].base, all[2].base) = (3, 1, 2);
        inherit(&mut all);
        assert_eq!(all.each_ref().map(|one| one.template.as_str()), ["Farm"; 3]);
        assert_eq!(all.each_ref().map(|one| one.files[0].as_str()), ["a.cfg", "b.cfg", "b.cfg"]);
    }

    /// Files of a scenario have the name that they have there, else that of what they stand for.
    #[test]
    #[ignore = "needs Anno 1800"]
    fn what_only_scenarios_have_is_called_as_there() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let begins = std::time::Instant::now();
            let own = Catalogue::read_in(&game, None).unwrap();
            println!(
                "SCENARIOS {:?}: {:?}, {:?}, {} others",
                game.which,
                own.scenarios_told,
                begins.elapsed(),
                own.others.len()
            );
            if game.which == Which::Anno117 {
                // No asset of it names such a file, so there is nothing to lay over the others.
                let raw = game.bytes(sources(game.which).assets).unwrap();
                assert!(plans::memmem(&raw, b"<ScenarioAssetFile>").is_none());
                assert!(own.scenarios_told.is_none());
                continue;
            }
            for file in own
                .things
                .iter()
                .flat_map(|one| &one.files)
                .filter(|own| own.contains("/scenario") || own.contains("/eoy21/"))
            {
                let thing = own.things.iter().find(|one| one.files.contains(file)).unwrap();
                println!(
                    "SCENARIO {file}: {} ({}) {:?} {}",
                    thing.name,
                    thing.group,
                    thing.guids,
                    thing.files.len()
                );
            }
            let called = |end: &str| {
                let own =
                    own.things.iter().find(|one| one.files.iter().any(|own| own.ends_with(end)));
                own.map(|own| own.name.as_str())
            };
            assert_ne!(called("/goat_farm.cfg"), None);
            assert_ne!(called("/goat_farm.cfg"), called("/agriculture_colony01_09.cfg"));
        }
    }

    #[test]
    fn a_look_that_two_things_have_says_so_at_each() {
        // As Tropical Forest and Small Palm Tree of Anno 1800, and with the folders of Anno 117.
        for (first, shared) in [
            ("data/graphics/park/park_01.cfg", "data/graphics/park/park_16.cfg"),
            ("data/base/graphics/park/park_01.cfg", "data/base/graphics/park/park_16.cfg"),
        ] {
            let item = |file: &str| format!("<Item><Filename>{file}</Filename></Item>");
            let text = format!(
                "<Asset><Values><Object><Variations>{}{}{}</Variations></Object></Values></Asset>",
                item(first),
                item("data/gone.cfg"),
                item(&shared.to_uppercase().replace(".CFG", ".cfg"))
            );
            let node = Node::read(&text);
            let node = node.child("asset").unwrap_or(&node);
            let own = looks(node, |file| file == first || file == shared);
            assert_eq!(own, [first, "", shared]);
            let mut all =
                [asset(1, "forest", "Ornament", first), asset(2, "palm", "Ornament", shared)];
            all[0].files.push(shared.into());
            (all[0].looks, all[1].looks) = (own, vec![shared.into()]);
            let told = all_looks(&things(&all, &HashMap::new(), &HashMap::new()), &all);
            assert_eq!(told.told(first, 1), "variation 1 of 3");
            assert_eq!(told.told(shared, 1), "variation 3 of 3 · also palm");
            assert_eq!(told.told(shared, 2), "also forest");
        }
    }

    #[test]
    fn queries_can_be_patterns_paths_and_joined_words() {
        assert!(fits("*a?c*", "xxabcxx") && fits("*a*c*", "aac") && !fits("*a?c*", "ac"));
        let has = |query: &str, text: &str| Query::of(query).unwrap().has(text);
        assert!(
            has("pirate outpost 02", "data/pirateoutpost_02.cfg")
                && !has("pirate outpost 03", "data/pirateoutpost_02.cfg")
        );
        assert!(has("roman/a", "data/roman/a.cfg") && !has("oman/a", "data/roman/a.cfg"));
        assert!(matches!(Query::of("house 123"), Some(Query::Words { guid: None, .. })));
        assert!(matches!(Query::of("GUID: 123"), Some(Query::Words { guid: Some(123), .. })));
    }

    #[test]
    fn templates_are_in_groups() {
        let mut found = HashMap::new();
        let text = "<T><Group><Name>Objects</Name><Group><Name>Buildings</Name><Template><Name>A</Name></Template>\
                    </Group></Group><Group><Name>Editor</Name><Template><Name>B</Name></Template></Group></T>";
        groups(&Node::read(text), "", &mut found);
        assert_eq!((found["A"].as_str(), found["B"].as_str()), ("Objects / Buildings", ""));
    }
}
