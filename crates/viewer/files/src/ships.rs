//! How Anno 117 puts a modular ship together: an invisible hull, and pieces and modules that its asset names.
//!
//! The twin of app/ship_modules_117.py and app/ship_placement_117.py, which name the code of the game and what of this
//! is INFERRED.
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::cfg::{Node, Place, resolved};
use crate::game::Game;
use crate::mounts::{Mount, Mounted, dummies};
use crate::parts::gather;
use crate::rdm::fnv1a;

const PROPERTIES: &str = "data/base/config/export/properties.xml";
const MODULE_RULES: [&str; 2] = ["shipmoduleconfig", "moduleplacement"];
const HULL_PLACES: [&str; 2] = ["hullconfig", "hullplacements"];
/// The last of the eight kinds of modules (the names at 0x1456729a0).
const COSMETIC: &str = "cosmetic";

/// A ship or a skin of one. Names in the files are in lower case, as `Node` has them.
#[derive(Clone, Debug, Default)]
struct Ship {
    base: i64,
    /// ShipRenderConfiguration: the files of its pieces.
    render: Option<Node>,
    /// ShipModuleOwner: its places and modules. A skin has none.
    owner: Option<Node>,
    skins: Vec<i64>,
    files: Vec<String>,
}

/// A soldier or weapon that comes with a module.
struct Element {
    base: i64,
    models: Option<Node>,
}

#[derive(Default)]
struct Rule {
    priority: i64,
    spread: String,
}

#[derive(Default)]
pub struct Ships {
    /// By GUID, in the order of assets.xml.
    order: Vec<i64>,
    all: HashMap<i64, Ship>,
    elements: HashMap<i64, Element>,
    /// The files of each element, with how often one of them is taken (RelativeWeight).
    models: HashMap<i64, Vec<(String, f64)>>,
    /// Where each kind of module may stand; None: NOT FOUND.
    rules: Option<HashMap<String, Rule>>,
    placement: Option<Node>,
    /// The ships and skins that are built on a hull.
    hulls: HashMap<String, Vec<i64>>,
}

pub(crate) fn down<'a>(node: &'a Node, path: &[&str]) -> Option<&'a Node> {
    path.iter().try_fold(node, |node, name| node.child(name))
}

fn is_list(node: &Node) -> bool {
    !node.children.is_empty() && node.children.iter().all(|one| one.name == "item")
}

/// *own* with what it leaves to *base*. A list takes the place of that of its base: its items are new, or the item with
/// the number InheritedIndex with changes.
pub(crate) fn merged(base: Option<&Node>, own: Option<&Node>) -> Option<Node> {
    let (Some(base), Some(own)) = (base, own) else { return own.or(base).cloned() };
    if own.children.is_empty() {
        return Some(if own.text.is_empty() && !is_list(base) {
            base.clone()
        } else {
            own.clone()
        });
    }
    let mut found = Node { name: own.name.clone(), ..Node::default() };
    if is_list(own) {
        for item in &own.children {
            let index = down(item, &["vectorelement", "inheritedindex"]);
            let number = index.and_then(|one| one.text.parse::<usize>().ok());
            let mut changes = item.clone();
            changes.text.clear();
            changes.children.retain(|one| one.name != "vectorelement");
            let from = number.and_then(|number| {
                base.children.iter().filter(|one| one.name == "item").nth(number)
            });
            found.children.extend(merged(from, Some(&changes)));
        }
        return Some(found);
    }
    for one in &base.children {
        found.children.extend(merged(Some(one), own.child(&one.name)));
    }
    found
        .children
        .extend(own.children.iter().filter(|one| base.child(&one.name).is_none()).cloned());
    Some(found)
}

impl Ship {
    fn places(&self) -> Vec<&Node> {
        let list = self.owner.as_ref().and_then(|owner| down(owner, &HULL_PLACES));
        list.into_iter().flat_map(|list| &list.children).filter(|one| one.name == "item").collect()
    }

    /// Not a ship that is whole in its own .cfg.
    fn can_be_built(&self) -> bool {
        self.render.is_some() && (self.owner.is_none() || !self.places().is_empty())
    }
}

impl Ships {
    pub(crate) fn add(&mut self, guid: i64, base: i64, asset: &Node, files: Vec<String>) {
        let Some(values) = asset.child("values") else { return };
        let part = |name| values.child(name).cloned();
        let (render, owner) = (part("shiprenderconfiguration"), part("shipmoduleowner"));
        if render.is_some() || owner.is_some() {
            let mut skins = Vec::new();
            gather(asset, "skinassetguid", &mut skins);
            let skins = skins.iter().filter_map(|one| one.text.parse().ok()).collect();
            self.order.push(guid);
            self.all.insert(guid, Ship { base, render, owner, skins, files });
        }
        if values.child("linkedelement").is_some() {
            let models = down(values, &["baseelement", "visual", "models"]).cloned();
            self.elements.insert(guid, Element { base, models });
        }
        if self.placement.is_none() {
            self.placement = down(values, &MODULE_RULES).cloned();
        }
    }

    /// Once all are there: what they inherit, and which are built on which hull.
    pub(crate) fn finish(&mut self, game: &Game) {
        self.all =
            self.order.iter().map(|&guid| (guid, self.whole(guid, &mut Vec::new()))).collect();
        let files = |&guid: &i64| {
            let list = self.element(guid, &mut Vec::new());
            let item = |one: &Node| {
                let path = Some(one.value("modelpath")).filter(|own| !own.is_empty())?;
                // One that says none, and inherits none, has 0 (0x14299508a).
                Some((resolved("", path), one.value("relativeweight").parse().unwrap_or(0.0)))
            };
            (guid, list.iter().flat_map(|list| &list.children).filter_map(item).collect())
        };
        self.models = self.elements.keys().map(files).collect();
        self.list_hulls();
        self.rules = self.read_rules(game);
    }

    fn whole(&self, guid: i64, below: &mut Vec<i64>) -> Ship {
        let own = &self.all[&guid];
        below.push(guid);
        let has_base = self.all.contains_key(&own.base) && !below.contains(&own.base);
        let base = if has_base { self.whole(own.base, below) } else { Ship::default() };
        let part = |base: &Option<Node>, own: &Option<Node>| {
            merged(base.as_ref(), own.as_ref()).filter(|one| !one.children.is_empty())
        };
        Ship {
            render: part(&base.render, &own.render),
            owner: part(&base.owner, &own.owner),
            skins: if own.skins.is_empty() { base.skins } else { own.skins.clone() },
            ..own.clone()
        }
    }

    fn element(&self, guid: i64, below: &mut Vec<i64>) -> Option<Node> {
        let own = self.elements.get(&guid).filter(|_| !below.contains(&guid))?;
        below.push(guid);
        merged(self.element(own.base, below).as_ref(), own.models.as_ref())
    }

    fn list_hulls(&mut self) {
        let mut hulls: HashMap<String, Vec<i64>> = HashMap::new();
        let mut add = |file: &String, guid| {
            let ships = hulls.entry(file.clone()).or_default();
            if !ships.contains(&guid) {
                ships.push(guid);
            }
        };
        let ships = || {
            self.order
                .iter()
                .map(|guid| (*guid, &self.all[guid]))
                .filter(|(_, ship)| ship.can_be_built())
        };
        for (guid, ship) in ships() {
            ship.files.iter().for_each(|file| add(file, guid));
        }
        // One that names no file is built on that of its base.
        for (guid, ship) in ships().filter(|(_, ship)| ship.files.is_empty()) {
            let (mut base, mut seen) = (ship.base, HashSet::from([guid]));
            while let Some(own) = self.all.get(&base).filter(|_| seen.insert(base)) {
                if !own.files.is_empty() {
                    own.files.iter().for_each(|file| add(file, guid));
                    break;
                }
                base = own.base;
            }
        }
        self.hulls = hulls;
    }

    fn read_rules(&self, game: &Game) -> Option<HashMap<String, Rule>> {
        let text = game.bytes(PROPERTIES).ok()?;
        let properties = Node::read(&String::from_utf8_lossy(&text));
        let mut values = Vec::new();
        gather(&properties, "defaultcontainervalues", &mut values);
        let path = [MODULE_RULES[0], MODULE_RULES[1], "placementtype"];
        let usual = &values.iter().find_map(|one| down(one, &path))?.text;
        let rule = |node: &Node| Rule {
            priority: node.value("placementpriority").parse().unwrap_or(0),
            spread: Some(node.value("placementtype"))
                .filter(|own| !own.is_empty())
                .unwrap_or(usual)
                .to_string(),
        };
        let mut found: HashMap<String, Rule> = self
            .placement
            .as_ref()?
            .children
            .iter()
            .map(|one| (one.name.clone(), rule(one)))
            .collect();
        found.insert(String::new(), rule(&Node::default()));
        Some(found)
    }

    /// The hulls that several ships or skins are built on, by their names.
    pub fn shared(&self) -> Vec<&str> {
        let mut all: Vec<&str> =
            self.hulls.iter().filter(|own| own.1.len() > 1).map(|own| own.0.as_str()).collect();
        all.sort_unstable();
        all
    }

    /// The assets that are built on the hull *cfg*: ships, and skins of them.
    pub fn of(&self, cfg: &str) -> &[i64] {
        let own = self.hulls.get(cfg);
        let source = || self.hulls.get(&format!("data/{}", cfg.strip_prefix("shared/")?));
        own.or_else(source).map_or(&[], Vec::as_slice)
    }

    /// The ship whose places and modules *guid* has: its own; for a skin those of the ship that lists it, else of the
    /// first on that hull.
    fn owner(&self, guid: i64, among: &[i64]) -> Option<&Ship> {
        let own = &self.all[&guid];
        if own.owner.is_some() {
            return Some(own);
        }
        let mut owners = among.iter().map(|one| &self.all[one]).filter(|one| one.owner.is_some());
        owners.clone().find(|one| one.skins.contains(&guid)).or_else(|| owners.next())
    }

    /// The file of the soldier or weapon *guid* that stands on that *place*: always the same there.
    pub(crate) fn element_at(&self, guid: i64, place: &str) -> Option<&str> {
        always(self.models.get(&guid)?, place)
    }

    /// The pieces of the ship *guid*, or of the first one, on the hull *cfg*.
    pub(crate) fn assembled(&self, cfg: &str, guid: Option<i64>, game: &Game) -> Mounted {
        let among = self.of(cfg);
        let mut build =
            Builder { ships: self, game, dummies: HashMap::new(), found: Mounted::default() };
        let asked = guid.filter(|guid| among.contains(guid));
        let Some(guid) = asked.or(among.first().copied()) else { return build.found };
        let look =
            self.all[&guid].render.as_ref().and_then(|own| down(own, &["variations", "item"]));
        match (self.owner(guid, among), look) {
            (Some(ship), Some(look)) => build.ship(cfg, ship, look),
            (None, _) => {
                build.found.notes.push("no ship of this hull has a ShipModuleOwner".into())
            }
            (_, None) => build.found.notes.push("its ShipRenderConfiguration is empty".into()),
        }
        build.found
    }
}

/// A kind of module that a ship can carry.
struct Module<'a> {
    kind: &'a str,
    /// The dummy of the piece below it.
    dummy: &'a str,
    /// The places where it always shows.
    places: Vec<usize>,
    /// How many of them a ship has at first.
    count: usize,
    element: i64,
    /// The dummies of its element, and whether they may be missing.
    stands: Vec<(&'a str, bool)>,
}

fn items<'a>(node: &'a Node, path: &[&str]) -> impl Iterator<Item = &'a Node> {
    down(node, path).into_iter().flat_map(|list| &list.children).filter(|one| one.name == "item")
}

pub(crate) fn is_on(node: &Node, name: &str) -> bool {
    !matches!(node.value(name), "" | "0")
}

impl<'a> Module<'a> {
    /// *is_prebuilt*: nobody builds that ship out of modules. Then it has the most of every kind but the last, any other
    /// ship the usual number of each (0x14fc8d7e0); what nobody tells is 0 (0x14281e241).
    fn of(node: &'a Node, is_prebuilt: bool) -> Self {
        let text = |path: &[&str]| down(node, path).map_or("", |one| &one.text);
        let count = match is_prebuilt {
            true if node.name == COSMETIC => "",
            true => text(&["maximummodulecount"]),
            false => text(&["defaultmodulecount"]),
        };
        let stands = items(node, &["unitelementplacement", "linkedunitdummies"]);
        Self {
            kind: &node.name,
            dummy: text(&["cfgplacement", "cfgslotdummy"]),
            places: items(node, &["preplacedvisualmodules"])
                .map(|one| one.value("athullindex").parse().unwrap_or(0))
                .collect(),
            count: count.parse().unwrap_or(0),
            element: text(&["unitelementplacement", "linkedunitelement"]).parse().unwrap_or(0),
            stands: stands
                .filter(|one| !one.value("unitdummy").is_empty() && !is_on(one, "alwayshide"))
                .map(|one| (one.value("unitdummy"), is_on(one, "allowdynamicplacement")))
                .collect(),
        }
    }
}

fn words(node: &Node, name: &str) -> Vec<String> {
    node.value(name).split(';').filter(|word| !word.is_empty()).map(str::to_lowercase).collect()
}

/// The first of its files; the game draws one at random.
fn first_file(node: &Node) -> Option<String> {
    let named = down(node, &["cfgvariations", "item", "cfgfile"])?;
    (!named.text.is_empty()).then(|| resolved("", &named.text))
}

/// The file of *node*, or of its first overwrite that names one of *wanted*.
fn chosen(node: Option<&Node>, overwrites: &str, name: &str, wanted: &[&str]) -> Option<String> {
    let node = node?;
    let is_meant =
        |one: &&Node| words(one, name).iter().any(|word| wanted.contains(&word.as_str()));
    let own = items(node, &[overwrites]).find(is_meant);
    first_file(own.unwrap_or(node))
}

struct Builder<'a> {
    ships: &'a Ships,
    game: &'a Game,
    dummies: HashMap<String, BTreeMap<String, Place>>,
    found: Mounted,
}

impl Builder<'_> {
    fn dummy(&mut self, cfg: &str, name: &str) -> Option<Place> {
        let game = self.game;
        let own = self
            .dummies
            .entry(cfg.into())
            .or_insert_with(|| dummies(cfg, game).into_iter().collect());
        own.get(name).copied()
    }

    fn note(&mut self, text: String) {
        self.found.notes.push(text);
    }

    fn add(&mut self, cfg: String, base: &Mount, dummy: Place, label: String) -> Mount {
        let mut place = base.place;
        place.then(dummy);
        let own = Mount { cfg, place, joint: base.joint.clone(), label };
        self.found.all.push(own.clone());
        own
    }

    fn ship(&mut self, cfg: &str, ship: &Ship, look: &Node) {
        let places = ship.places();
        let is_prebuilt = ship.owner.as_ref().is_some_and(|owner| is_on(owner, "prebuiltship"));
        let modules: Vec<Module> = ship
            .owner
            .iter()
            .flat_map(|owner| owner.child("shipmodulesconfig"))
            .flat_map(|list| &list.children)
            .map(|own| Module::of(own, is_prebuilt))
            .collect();
        let takes: Vec<Vec<String>> =
            places.iter().map(|place| words(place, "supportsmoduleslots")).collect();
        let standing = match &self.ships.rules {
            Some(rules) => spread(&takes, &modules, rules, &mut self.found.notes),
            None => {
                self.note("modules: the game's placement rules are NOT FOUND".into());
                vec![Vec::new(); places.len()]
            }
        };
        for (index, (place, on_it)) in places.iter().zip(standing).enumerate() {
            let name = place.value("cfgdummyname");
            let hull_type = match index {
                0 => "nose",
                _ if index == places.len() - 1 => "rear",
                _ => "deck",
            };
            let kinds: Vec<&str> = on_it.iter().map(|&module| modules[module].kind).collect();
            let own = down(look, &[HULL_PLACES[0], HULL_PLACES[1], hull_type]);
            let file = chosen(own, "moduletypeoverwrites", "requiredmoduletype", &kinds);
            let label = format!("{hull_type} at {name}");
            let (Some(file), Some(dummy)) = (file, self.dummy(cfg, name)) else {
                self.note(format!("{label}: no file or no dummy"));
                continue;
            };
            let joint =
                Some(place.value("shipbonelink").to_string()).filter(|joint| !joint.is_empty());
            let hull =
                Mount { cfg: cfg.into(), place: Place::default(), joint, label: String::new() };
            let hull = self.add(file, &hull, dummy, label);
            for module in on_it {
                let own = down(look, &["moduleconfig", "modulesplacement", modules[module].kind]);
                let file = chosen(own, "hulltypeoverwrites", "forhulltypes", &[hull_type]);
                self.module(&modules[module], file, &hull, name);
            }
        }
    }

    /// Some modules have a file of their own, some are only their element.
    fn module(&mut self, module: &Module, file: Option<String>, hull: &Mount, name: &str) {
        let label = format!("{} at {name}", module.kind);
        let has_file = file.is_some();
        let mut base = hull.clone();
        if let Some(file) = file {
            let Some(dummy) = self.dummy(&hull.cfg, module.dummy) else {
                return self.note(format!("{label}: no dummy {}", module.dummy));
            };
            base = self.add(file, hull, dummy, label.clone());
        }
        let before = self.found.all.len();
        self.crew(module, hull, &base, &label);
        if !has_file && self.found.all.len() == before {
            self.note(format!("{label}: no file"));
        }
    }

    fn crew(&mut self, module: &Module, hull: &Mount, base: &Mount, label: &str) {
        if module.element == 0 {
            return;
        }
        let files = self.ships.models.get(&module.element).map_or(&[][..], Vec::as_slice);
        if files.is_empty() {
            return self.note(format!("{label}: no model for the element {}", module.element));
        }
        for &(name, may_miss) in &module.stands {
            match self.dummy(&hull.cfg, name).or_else(|| self.dummy(&base.cfg, name)) {
                Some(dummy) => {
                    // The game rolls while it runs; here everybody stays who they are.
                    let place = format!("{} {name} {label} {}", self.found.all.len(), hull.cfg);
                    let roll = f64::from(fnv1a(place.as_bytes())) / f64::from(u32::MAX);
                    let Some(file) = drawn(files, roll) else {
                        self.note(format!("{label}: its models have no weight"));
                        continue;
                    };
                    self.add(
                        file.to_owned(),
                        base,
                        dummy,
                        format!("{label}, its element on {name}"),
                    );
                }
                None if may_miss => {}
                None => self.note(format!("{label}: no dummy {name}")),
            }
        }
    }
}

/// Which of the *models* stands on that *place*: always the same there.
pub(crate) fn always<'a>(models: &'a [(String, f64)], place: &str) -> Option<&'a str> {
    drawn(models, f64::from(fnv1a(place.as_bytes())) / f64::from(u32::MAX))
}

/// Which of the *models* with their weights a *roll* from 0 to 1 takes: the first at which their sum reaches it; none
/// when they weigh nothing (Anno117.exe 0x143851610, `RelativeWeight` by 0x14386feb0).
fn drawn(models: &[(String, f64)], roll: f64) -> Option<&str> {
    let whole: f64 = models.iter().map(|own| own.1).sum();
    if whole.abs() < 1e-6 {
        return None;
    }
    let mut sum = 0.0;
    let is_it = |own: &&(String, f64)| {
        sum += own.1;
        sum >= roll * whole
    };
    models.iter().find(is_it).or(models.last()).map(|own| own.0.as_str())
}

/// One of it stands on every place, and others may stand there too.
const EVERYWHERE: &str = "OccupyAll";

/// Which modules, by number, stand on each place, which *takes* some kinds.
fn spread(
    takes: &[Vec<String>],
    modules: &[Module],
    rules: &HashMap<String, Rule>,
    notes: &mut Vec<String>,
) -> Vec<Vec<usize>> {
    let rule = |module: usize| rules.get(modules[module].kind).unwrap_or(&rules[""]);
    let mut standing: Vec<Vec<usize>> = vec![Vec::new(); takes.len()];
    let mut order: Vec<usize> = (0..modules.len()).collect();
    order.sort_by_key(|&module| std::cmp::Reverse(rule(module).priority));
    for number in order {
        let (module, how) = (&modules[number], rule(number).spread.as_str());
        let is_free = |place: &usize| {
            takes[*place].iter().any(|kind| kind == module.kind)
                && (how == EVERYWHERE
                    || standing[*place].iter().all(|&other| rule(other).spread == EVERYWHERE))
        };
        let free: Vec<usize> = (0..takes.len()).filter(is_free).collect();
        let mut chosen: Vec<usize> =
            module.places.iter().copied().filter(|place| free.contains(place)).collect();
        if module.count > free.len() {
            notes.push(format!(
                "{}: {} at first, places for {}",
                module.kind,
                module.count,
                free.len()
            ));
        } else if module.count > 0 {
            match how {
                "FrontBackAlternating" => chosen.extend(front_and_back(&free, module.count)),
                "CenterDistributed" => chosen.extend(from_the_middle(&free, module.count)),
                EVERYWHERE if module.count == 1 => chosen.extend(&free),
                EVERYWHERE => {}
                _ => notes.push(format!("{}: PlacementType {how} NOT FOUND", module.kind)),
            }
        }
        for place in chosen {
            // Always shown there and carried too: once is enough.
            if !standing[place].contains(&number) {
                standing[place].push(number);
            }
        }
    }
    standing
}

/// The first place, the last, the second, the last but one.
fn front_and_back(places: &[usize], count: usize) -> Vec<usize> {
    let place = |turn: usize| if turn % 2 == 0 { turn / 2 } else { places.len() - 1 - turn / 2 };
    (0..count).map(|turn| places[place(turn)]).collect()
}

/// The middle, then the middle of each half.
fn from_the_middle(places: &[usize], count: usize) -> Vec<usize> {
    if places.is_empty() || count == 0 {
        return Vec::new();
    }
    let (half, is_odd) = (places.len() / 2, places.len() % 2 == 1);
    if count == 1 {
        return vec![places[if is_odd { half } else { half - 1 }]];
    }
    let has_middle = is_odd && count % 2 == 1;
    let mut found = if has_middle { vec![places[half]] } else { Vec::new() };
    let rest = count - found.len();
    found.extend(from_the_middle(&places[..half], rest.div_ceil(2)));
    found.extend(from_the_middle(&places[half + usize::from(is_odd)..], rest / 2));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ship_takes_from_its_base_what_it_does_not_say() {
        let base =
            Node::read("<A><X>1</X><L><Item><P>1</P><Q>2</Q></Item><Item><P>3</P></Item></L></A>");
        let own = Node::read(
            "<A><Y>5</Y><L><Item><VectorElement><InheritedIndex>0</InheritedIndex></VectorElement><P>9</P></Item></L>
            </A>",
        );
        let found = merged(Some(&base), Some(&own)).unwrap();
        let found = found.child("a").unwrap();
        assert_eq!((found.value("x"), found.value("y")), ("1", "5"));
        let list = &found.child("l").unwrap().children;
        assert_eq!((list.len(), list[0].value("p"), list[0].value("q")), (1, "9", "2"));
    }

    #[test]
    fn a_ship_that_comes_ready_has_the_most_of_each_module() {
        let each =
            "<MaximumModuleCount>3</MaximumModuleCount><DefaultModuleCount>1</DefaultModuleCount>";
        let all =
            Node::read(&format!("<Archers>{each}</Archers><Cosmetic>{each}</Cosmetic><Ram></Ram>"));
        let counts = |is_prebuilt| {
            all.children.iter().map(|own| Module::of(own, is_prebuilt).count).collect::<Vec<_>>()
        };
        assert_eq!((counts(true), counts(false)), (vec![3, 0, 0], vec![1, 1, 0]));
    }

    #[test]
    fn a_model_is_taken_by_its_weight() {
        let models =
            [("a", 1.0), ("b", 2.0), ("c", 0.0), ("d", 1.0)].map(|own| (own.0.to_owned(), own.1));
        let taken = [0.0, 0.25, 0.26, 0.75, 0.76, 1.0].map(|roll| drawn(&models, roll).unwrap());
        assert_eq!(taken, ["a", "a", "b", "b", "d", "d"]);
        assert_eq!(drawn(&models[2..3], 0.5), None);
    }

    /// ANNO_GAMES: Voada's torcher ship has five kinds of people, and the first has the weight of its base.
    #[test]
    #[ignore = "reads the installed games"]
    fn the_torchers_of_voada_are_not_all_alike() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            if game.which != crate::game::Which::Anno117 {
                continue;
            }
            let ships = crate::mounts::Mounts::read(&game).unwrap().ships;
            let weights: Vec<f64> = ships.models[&87352].iter().map(|own| own.1).collect();
            assert_eq!(weights, [1.0, 2.0, 3.0, 2.0, 1.0]);
            assert!(ships.models.values().flatten().all(|own| own.1 > 0.0));
            let hull = ships.hulls.iter().find(|own| own.1.contains(&68556)).unwrap().0;
            let all = ships.assembled(hull, Some(68556), &game);
            let mut crew: Vec<&str> = all.all.iter().map(|own| own.cfg.as_str()).collect();
            crew.retain(|own| own.contains("torchers") || own.contains("axe_infantry"));
            println!("CREW {hull}: {crew:#?} {:?}", all.notes);
            let kinds: std::collections::HashSet<_> = crew.iter().collect();
            assert!(kinds.len() > 1, "{crew:?}");
        }
    }

    #[test]
    fn modules_spread_over_the_places() {
        let places = [0, 1, 2, 3, 4];
        assert_eq!(front_and_back(&places, 4), [0, 4, 1, 3]);
        assert_eq!(from_the_middle(&places, 1), [2]);
        assert_eq!(from_the_middle(&places, 3), [2, 0, 3]);
        assert_eq!(from_the_middle(&places[..4], 1), [1]);
    }
}
