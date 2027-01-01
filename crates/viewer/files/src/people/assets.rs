//! What assets.xml says of those who can be at an object: their looks, how they move, and what an object shows.
//!
//! The twin of `_asset_movement_values` and `_feedback_variations` of the browser, of app/feedback_state_1800.py and
//! _117.py and of app/sequence_events.py, which name the code of the games.
use std::collections::{HashMap, HashSet};

use super::numbers::Numbers;
use super::reach::{self, Clips};
use super::working_1800;
use crate::assets::{self, Reading, Wanted};
use crate::catalogue;
use crate::cfg::{Node, resolved};
use crate::game::{Game, Which};
use crate::parts::gather;
use crate::program::Program;

/// An asset inherits from at most so many others.
const MOST_PARENTS: usize = 16;
const DATASETS: &str = "data/base/config/game/datasets.xml";
/// What the list of the states leaves out has the number none.
const DEFAULT: i64 = 0;
/// The state of what works, in that list.
const WORK: &str = "Work";

/// Where a game says how somebody moves: the property, and its fields in the order of `Moves::numbers`.
const WALKING_1800: (&str, [&str; 8]) = (
    "walking",
    [
        "forwardspeed",
        "acceleration",
        "deceleration",
        "turnspeed",
        "turnspeedinplace",
        "turnradius",
        "turndeceleration",
        "turnmovement",
    ],
);
const WALKING_117: (&str, [&str; 8]) = (
    "movement",
    [
        "basespeed",
        "acceleration",
        "deceleration",
        "rotationspeed",
        "spotturnrotationspeed",
        "turncornerradius",
        "turndecelerationfactor",
        "rotatewhilemovingfactor",
    ],
);

/// What an asset or a template says itself; "" and 0 where it says nothing.
#[derive(Default)]
struct Said {
    base: Option<i64>,
    template: String,
    state: String,
    /// Anno 1800: DefaultActorVariation, the modules of an owner, and the area where it works.
    forced: i64,
    modules: Vec<i64>,
    work_area: i64,
    /// Who hides at a building at night, and whether this asset does.
    hides: String,
    /// `UpdateMeshSequence`; 0: it keeps its sequence, whether it works or not.
    changes: String,
    own_night: String,
    /// By which distances it is seen: LocalFeedbackObjectSizeCategory.
    size: String,
    /// Anno 117.
    pauses: String,
    gui_type: String,
    /// The names of `Numbers` that it has.
    properties: Vec<String>,
    /// The fields of its movement, then the density of a curve and whether it is forced to the primitive movement.
    moves: [String; 10],
    /// Its looks, in their order.
    looks: Vec<String>,
}

/// How an asset moves, in the units of the game's files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Moves {
    pub numbers: [f64; 8],
    /// Low, medium or high.
    pub density: usize,
    pub is_primitive: bool,
}

/// A sequence event of Anno 117: what it can show and how likely each is, and what shows on those who have none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub choices: Vec<(i64, f64)>,
    pub usual: Option<i64>,
}

impl Event {
    /// What it can show on an object that has the sequences *owned*.
    pub fn shown_by(&self, owned: &HashSet<i64>) -> Vec<i64> {
        let mut found: Vec<i64> =
            self.choices.iter().map(|own| own.0).filter(|own| owned.contains(own)).collect();
        if found.is_empty() {
            found.extend(self.usual.filter(|own| owned.contains(own)));
        }
        found
    }
}

/// The sequence events of Anno 117 as its exe numbers them: by their place in datasets.xml, and not by the ids there,
/// which the files use. *config*: what assets.xml has in GlobalConfig/SequenceEvents, *usual*: properties.xml.
pub fn events(game: &Game, config: &Node, usual: &Node) -> Result<HashMap<i64, Event>, String> {
    let names = Datasets::read(&String::from_utf8_lossy(&game.bytes(DATASETS)?));
    let mut by_id = names.events(config, usual, &super::numbers::legacy(game)?);
    let places = names.all("SequenceEvent").iter().enumerate();
    Ok(places.filter_map(|(place, (_, id))| Some((place as i64, by_id.remove(id)?))).collect())
}

/// Anno 117: what those events show, by their *names* in datasets.xml. *config*, *usual*: as in
/// `events`.
pub(crate) fn events_called<const N: usize>(
    game: &Game,
    config: &Node,
    usual: &Node,
    names: [&str; N],
) -> Result<[Event; N], String> {
    let sets = Datasets::read(&String::from_utf8_lossy(&game.bytes(DATASETS)?));
    let mut by_id = sets.events(config, usual, &super::numbers::legacy(game)?);
    let mut found = [(); N].map(|()| Event::default());
    for (own, name) in found.iter_mut().zip(names) {
        let id = sets.all("SequenceEvent").iter().find(|own| own.0 == name).map(|own| own.1);
        let event = id.and_then(|id| by_id.remove(&id));
        *own = event.ok_or_else(|| format!("NOT FOUND: the sequence event {name}"))?;
    }
    Ok(found)
}

/// Anno 117: the same of all events, by name.
pub(crate) fn events_by_name(
    game: &Game,
    config: &Node,
    usual: &Node,
) -> Result<HashMap<String, Event>, String> {
    let sets = Datasets::read(&String::from_utf8_lossy(&game.bytes(DATASETS)?));
    let mut by_id = sets.events(config, usual, &super::numbers::legacy(game)?);
    let named = sets.all("SequenceEvent").iter();
    Ok(named.filter_map(|own| Some((own.0.to_string(), by_id.remove(&own.1)?))).collect())
}

/// Anno 117: what gives the number of a sequence in a .cfg from the names of its action and info, and its variant.
pub(crate) fn sequence_117(
    game: &Game,
) -> Result<impl Fn([&str; 3]) -> Option<i64> + use<>, String> {
    let names = Datasets::read(&String::from_utf8_lossy(&game.bytes(DATASETS)?));
    let legacy = super::numbers::legacy(game)?;
    Ok(move |own: [&str; 3]| names.number(own, &legacy))
}

/// How Anno 117 names the sequences of its .cfg files: by an action, an info and a variant.
#[derive(Debug, Default)]
pub struct SequenceNames {
    sets: Datasets,
    legacy: Vec<Vec<(u8, i64)>>,
}

impl SequenceNames {
    pub fn read(game: &Game) -> Result<Self, String> {
        let sets = Datasets::read(&String::from_utf8_lossy(&game.bytes(DATASETS)?));
        Ok(Self { sets, legacy: super::numbers::legacy(game)? })
    }

    /// The number that the .cfg files have for it.
    pub fn number(&self, own: [&str; 3]) -> Option<i64> {
        self.sets.number(own, &self.legacy)
    }

    /// The number of an action: the highest byte of a sequence.
    pub fn action(&self, name: &str) -> Option<i64> {
        self.sets.all("SequenceAction").iter().find(|own| own.0 == name).map(|own| own.1)
    }

    /// Its action, info and variant. One of the action 0 has an old number, which only the exe knows.
    pub fn of(&self, id: i64) -> Option<(&str, &str, i64)> {
        let named = |set: &str, id: i64| {
            self.sets.all(set).iter().find(|own| own.1 == id).map(|own| &own.0[..])
        };
        let action = named("SequenceAction", id >> 24)?;
        if id >> 24 != 0 {
            return Some((action, named("SequenceInfo", (id >> 8) & 0xffff)?, id & 0xff));
        }
        let mut infos = self.sets.all("SequenceInfo").iter().zip(&self.legacy);
        infos.find_map(|((info, _), cases)| {
            let (variant, _) = cases.iter().find(|own| own.1 == id)?;
            Some((action, &info[..], i64::from(*variant)))
        })
    }
}

/// What an object can show, by number: properties.xml of both games has the names in FeedbackSequenceIDs, without *usual*,
/// which is what nothing else is. None: NOT FOUND.
fn states(properties: &str, usual: &str) -> Option<Vec<String>> {
    let list =
        properties.split_once("<FeedbackSequenceIDs>")?.1.split_once("</FeedbackSequenceIDs>")?.0;
    let mut found = vec![usual.to_owned()];
    for own in list.split('<').filter(|own| !own.starts_with('/')) {
        let Some((name, number)) = own.split_once('>') else { continue };
        let place: usize =
            number.trim().parse().ok().filter(|&own| own > 0 && own < u8::MAX.into())?;
        found.resize(found.len().max(place + 1), String::new());
        found[place] = name.to_owned();
    }
    (found.len() > 1 && !usual.is_empty()).then_some(found)
}

#[derive(Default)]
pub(super) struct Assets {
    /// What an object can show, by number.
    pub states: Vec<String>,
    /// The number of `WORK`.
    work: i64,
    all: HashMap<i64, Said>,
    templates: HashMap<String, Said>,
    /// What properties.xml says.
    usual: Said,
    /// The share of the people that stay out all night.
    pub least_at_night: Option<f64>,
    /// The assets that show a file, in the order of assets.xml.
    shown: HashMap<String, Vec<i64>>,
    /// Anno 1800: templates that can work, and what works for an owner.
    working: HashSet<String>,
    owned: HashSet<i64>,
    pub events: HashMap<i64, Event>,
    /// Anno 117: the sequences of what works and of what does not, the usual one of each last.
    at_work: Option<[Vec<i64>; 2]>,
    /// How far each kind is seen.
    pub clips: Clips,
}

fn down<'a>(node: &'a Node, path: &[&str]) -> Option<&'a Node> {
    path.iter().try_fold(node, |node, name| node.child(name))
}

/// The first text of that name, however deep.
fn first(node: &Node, name: &str) -> String {
    let mut found = Vec::new();
    gather(node, name, &mut found);
    found.iter().find(|one| !one.text.is_empty()).map_or(String::new(), |one| one.text.clone())
}

fn walking(which: Which) -> (&'static str, [&'static str; 8]) {
    match which {
        Which::Anno1800 => WALKING_1800,
        Which::Anno117 => WALKING_117,
    }
}

impl Said {
    fn of(node: &Node, which: Which, properties: &[&str]) -> Self {
        let nothing = Node::default();
        let mut controllers = Vec::new();
        gather(node, "feedbackcontroller", &mut controllers);
        // properties.xml has empty ones before it.
        let controller =
            controllers.into_iter().find(|one| !one.children.is_empty()).unwrap_or(&nothing);
        let (section, fields) = walking(which);
        let mut sections = Vec::new();
        gather(node, section, &mut sections);
        let own =
            |name: &str| sections.iter().map(|one| first(one, name)).find(|text| !text.is_empty());
        let own = |name: &str| own(name).unwrap_or_default();
        let mut moves: [String; 10] = Default::default();
        for (place, name) in fields.into_iter().enumerate() {
            moves[place] = own(name);
        }
        let mut found = Self { moves, ..Self::default() };
        found.state = first(controller, "defaultfeedbacksequence");
        found.changes = first(controller, "updatemeshsequence");
        (found.hides, found.own_night) =
            (first(controller, "nightbehavior"), first(node, "unitnightbehavior"));
        found.size = first(node, "localfeedbackobjectsizecategory");
        match which {
            Which::Anno1800 => {
                found.moves[8] = own("curvesegmentdensity");
                found.moves[9] = own("forceprimitivemovement");
                found.forced = first(controller, "defaultactorvariation").parse().unwrap_or(0);
                if let Some(owner) = node.find("moduleowner") {
                    let mut modules = Vec::new();
                    for name in ["moduleguid", "additionalmodule", "module"] {
                        gather(owner, name, &mut modules);
                    }
                    found.modules =
                        modules.iter().filter_map(|one| one.text.parse().ok()).collect();
                }
                found.work_area = node
                    .find("slot")
                    .map_or(0, |slot| first(slot, "workarea").parse().unwrap_or(0));
            }
            Which::Anno117 => {
                found.pauses = first(controller, "pausemeshsequence");
                found.gui_type = first(node, "guitype");
                found.properties = properties
                    .iter()
                    .filter(|name| node.find(&name.to_lowercase()).is_some())
                    .map(|name| name.to_string())
                    .collect();
            }
        }
        found
    }

    fn set_looks(&mut self, node: &Node, game: &Game) {
        let list = down(node, &["values", "object", "variations"]);
        let items =
            list.into_iter().flat_map(|list| &list.children).filter(|one| one.name == "item");
        for item in items {
            let mut own = Vec::new();
            catalogue::files(item, game, &mut own);
            own.retain(|file| !file.starts_with("shared/"));
            own.sort();
            self.looks.extend(own);
        }
    }
}

/// The templates of templates.xml by name. One can hold others, so each runs to the next that has a name.
fn templates(text: &str) -> Vec<(&str, &str)> {
    let starts: Vec<(usize, &str)> = text
        .match_indices("<Template>")
        .filter_map(|(at, tag)| {
            let (name, _) = text[at + tag.len()..]
                .trim_start()
                .strip_prefix("<Name>")?
                .split_once("</Name>")?;
            Some((at, name))
        })
        .collect();
    let end = |index: usize| starts.get(index + 1).map_or(text.len(), |(at, _)| *at);
    starts.iter().enumerate().map(|(index, &(at, name))| (name, &text[at..end(index)])).collect()
}

impl Assets {
    pub fn read(game: &Game, numbers: &Numbers) -> Result<Self, String> {
        let which = game.which;
        let from = catalogue::sources(which);
        let own_117 = numbers.own_117.as_ref();
        let properties: Vec<&str> = own_117.map_or(Vec::new(), |own| {
            vec![&own.race_track, &own.monument_event, &own.movement_feedback, &own.factory]
        });
        let mut tags: Vec<String> =
            ["Cfg>", "Filename>", "FileName>", "FeedbackController>", "UnitNightBehavior>"]
                .map(|tag| format!("<{tag}"))
                .into();
        tags.extend(
            [
                "ModuleOwner>",
                "Slot>",
                "SequenceEvents>",
                "LocalFeedbackObjectSizeCategory>",
                "ClippingInfos>",
            ]
            .map(|tag| format!("<{tag}")),
        );
        let of_game: &[&str] = match which {
            Which::Anno1800 => &["<Walking>"],
            Which::Anno117 => &["<Movement>", "<GUIType>"],
        };
        tags.extend(of_game.iter().map(|tag| tag.to_string()));
        tags.extend(properties.iter().map(|name| format!("<{name}")));
        let text = game.bytes(from.assets)?;
        let tags = tags.join("\n");
        let wanted = Wanted::new(b"", tags.as_bytes()).ok_or("too many tags")?;
        let entries = assets::entries(&text, &wanted, Reading::Bytes);
        let entries = entries.ok_or_else(|| format!("{}: not readable", from.assets))?;
        let mut own = Self::default();
        let (mut config, mut clipping): (_, Vec<Node>) = (None, Vec::new());
        let gather_clipping = |node: &Node, all: &mut Vec<Node>| {
            let mut found = Vec::new();
            gather(node, "clippinginfos", &mut found);
            all.extend(found.into_iter().cloned());
        };
        let cut =
            |start: i64, end: i64| String::from_utf8_lossy(&text[start as usize..end as usize]);
        for entry in &entries {
            let mut said = Said::default();
            if entry.tags != 0 {
                let node = Node::read(&cut(entry.start, entry.end));
                said = Said::of(&node, which, &properties);
                said.set_looks(&node, game);
                gather_clipping(&node, &mut clipping);
                let mut files = Vec::new();
                catalogue::files(&node, game, &mut files);
                files
                    .into_iter()
                    .for_each(|file| own.shown.entry(file).or_default().push(entry.guid));
                config =
                    down(&node, &["values", "globalconfig", "sequenceevents"]).cloned().or(config);
            }
            said.base = Some(entry.base).filter(|&base| base != -1);
            said.template = cut(entry.template_start, entry.template_end).into_owned();
            own.all.insert(entry.guid, said);
        }
        let small =
            |name: &str| game.bytes(name).map(|raw| String::from_utf8_lossy(&raw).into_owned());
        let text = small(from.properties)?;
        let usual = Node::read(&text);
        own.usual = Said::of(&usual, which, &properties);
        gather_clipping(&usual, &mut clipping);
        own.clips = reach::clips(&clipping);
        own.usual.state = first(&usual, "defaultfeedbacksequence");
        own.states = states(&text, &own.usual.state)
            .ok_or("NOT FOUND: the states of an object in properties.xml")?;
        own.work =
            own.number_of(WORK).ok_or("NOT FOUND: the state of what works in properties.xml")?;
        let least = match which {
            Which::Anno1800 => "nightpopulationfactorpersons", // +0x14: 0x142239647
            Which::Anno117 => "nightpopulationfactorpersonslocalfeedack", // +0x18: 0x14291aab0
        };
        own.least_at_night = first(&usual, least).parse().ok();
        let working = match which {
            Which::Anno1800 => working_1800::names(&Program::open(&game.exe())?)?,
            Which::Anno117 => Vec::new(),
        };
        for (name, block) in templates(&small(from.templates)?) {
            let node = Node::read(block);
            if working.iter().any(|name| node.find(name).is_some()) {
                own.working.insert(name.into());
            }
            let mut said = Said::of(&node, which, &properties);
            if which == Which::Anno1800 {
                said.state = first(&node, "defaultfeedbacksequence");
            }
            own.templates.insert(name.into(), said);
        }
        if which == Which::Anno1800 {
            own.owned = own.find_owned();
        }
        if let (Some(own_117), Some(config)) = (own_117, config) {
            let names = Datasets::read(&small(DATASETS)?);
            own.events = names.events(&config, &usual, &own_117.legacy);
            // The exe counts the events by their place, the files by their number.
            let of = |place: i64| {
                let id = names.all("SequenceEvent").get(usize::try_from(place).ok()?)?.1;
                let event = own.events.get(&id)?;
                Some(event.choices.iter().map(|own| own.0).chain(event.usual).collect())
            };
            own.at_work =
                of(own_117.idle + 1).zip(of(own_117.idle)).map(|(works, rests)| [works, rests]);
        }
        Ok(own)
    }

    /// The asset and those that it inherits from.
    fn chain(&self, guid: i64) -> impl Iterator<Item = &Said> {
        let next = |own: &&Said| self.all.get(&own.base?);
        std::iter::successors(self.all.get(&guid), next).take(MOST_PARENTS)
    }

    fn template(&self, guid: i64) -> &str {
        self.chain(guid)
            .map(|own| own.template.as_str())
            .find(|name| !name.is_empty())
            .unwrap_or("")
    }

    /// The first text that the asset, one above it, its template or properties.xml has.
    fn text<'a>(&'a self, guid: i64, of: impl Fn(&'a Said) -> &'a str) -> &'a str {
        let template = self.templates.get(self.template(guid));
        let all = self.chain(guid).chain(template).chain([&self.usual]);
        all.map(of).find(|text| !text.is_empty()).unwrap_or("")
    }

    /// The assets that show the file *cfg*, also where it is the copy of the one that they name.
    pub fn of(&self, cfg: &str) -> &[i64] {
        let source = || self.shown.get(&format!("data/{}", cfg.strip_prefix("shared/")?));
        self.shown.get(cfg).or_else(source).map_or(&[], Vec::as_slice)
    }

    /// The looks of an asset, or of the next above it that has any.
    pub fn looks(&self, guid: i64) -> &[String] {
        self.chain(guid).map(|own| &own.looks[..]).find(|looks| !looks.is_empty()).unwrap_or(&[])
    }

    pub fn moves(&self, guid: i64, numbers: &Numbers) -> Option<Moves> {
        self.all.get(&guid)?;
        let last = self.chain(guid).last().filter(|last| last.base.is_none());
        let template = last.and_then(|last| self.templates.get(&last.template));
        let value = |place: usize| {
            let all = self.chain(guid).chain(template).chain([&self.usual]);
            all.map(|own| own.moves[place].as_str()).find(|text| !text.is_empty())
        };
        let mut found = [0.0; 8];
        for (place, number) in found.iter_mut().enumerate() {
            *number = value(place)?.parse().ok()?;
        }
        let Some(own) = &numbers.own_117 else {
            let density =
                ["Low", "Medium", "High"].iter().position(|&name| Some(name) == value(8))?;
            return Some(Moves { numbers: found, density, is_primitive: value(9) == Some("1") });
        };
        Some(Moves {
            numbers: found,
            density: 0,
            is_primitive: self.has(guid, &own.movement_feedback),
        })
    }

    /// Anno 117: does the object have that property?
    fn has(&self, guid: i64, name: &str) -> bool {
        let template = self.templates.get(self.template(guid));
        self.chain(guid).chain(template).any(|own| own.properties.iter().any(|one| one == name))
    }

    /// What the asset of a person, or one above it, says of the night.
    pub fn own_night(&self, guid: i64) -> &str {
        self.text(guid, |own| &own.own_night)
    }

    /// Its kind of `reach::clips`.
    pub fn size_category(&self, guid: i64) -> &str {
        self.text(guid, |own| &own.size)
    }

    pub fn building_night(&self, guid: Option<i64>) -> &str {
        guid.map_or(&self.usual.hides, |guid| self.text(guid, |own| &own.hides))
    }

    fn number_of(&self, state: &str) -> Option<i64> {
        self.states.iter().position(|own| own == state).map(|place| place as i64)
    }

    fn usual_state(&self, guid: i64) -> i64 {
        self.number_of(self.text(guid, |own| &own.state)).unwrap_or(DEFAULT)
    }

    fn works_itself(&self, guid: i64) -> bool {
        self.working.contains(self.template(guid))
    }

    /// Anno 1800: whether one of the assets *guids* plays another sequence at work than at rest: it
    /// can work or belongs to what does, and does not keep its sequence (`UpdateMeshSequence` 0).
    pub fn changes_at_work(&self, guids: &[i64]) -> bool {
        let works = |&guid: &i64| self.works_itself(guid) || self.owned.contains(&guid);
        guids.iter().any(|guid| works(guid) && self.text(*guid, |own| &own.changes) != "0")
    }

    /// Anno 117: the sequences that one of the assets *guids* plays at work and at rest. None: it
    /// produces nothing, keeps its sequence (`UpdateMeshSequence` 0) or only stops it
    /// (`PauseMeshSequence`). The exe asks for the pause first: 0x1437259a2, then 0x143725db2.
    pub fn at_work_117(&self, guids: &[i64], numbers: &Numbers) -> Option<[Vec<i64>; 2]> {
        let own = numbers.own_117.as_ref()?;
        let changes = |&guid: &i64| {
            self.has(guid, &own.factory)
                && self.text(guid, |own| &own.changes) != "0"
                && self.text(guid, |own| &own.pauses) != "1"
        };
        guids.iter().any(changes).then(|| self.at_work.clone())?
    }

    /// Anno 1800: the modules and work areas of all owners that show Work.
    fn find_owned(&self) -> HashSet<i64> {
        let mut found = HashSet::new();
        for &guid in self.all.keys() {
            let modules =
                self.chain(guid).map(|own| &own.modules).find(|modules| !modules.is_empty());
            let area = self.chain(guid).map(|own| own.work_area).find(|&area| area != 0);
            if modules.is_none() && area.is_none() {
                continue;
            }
            if self.works_itself(guid) || self.usual_state(guid) == self.work {
                found.extend(modules.into_iter().flatten().copied().chain(area));
            }
        }
        found
    }

    /// The state that an object shows which is one of the assets *guids*. A factory produces and a shipyard builds:
    /// that is the viewer's choice. *states*: those that its .fc lists.
    pub fn state(&self, guids: &[i64], states: &[i64], numbers: &Numbers) -> i64 {
        let is_allowed = |state: &i64| {
            *state != DEFAULT
                && (numbers.accepted_states >> state & 1 == 1 || states.contains(state))
        };
        let Some(own) = &numbers.own_117 else {
            if guids.is_empty() {
                return self.work; // no asset names it: show what it can do
            }
            let wanted = |&guid: &i64| {
                let is_working = self.works_itself(guid) || self.owned.contains(&guid);
                if is_working { self.work } else { self.usual_state(guid) }
            };
            return guids.iter().map(wanted).find(is_allowed).unwrap_or(DEFAULT);
        };
        let planned = |&guid: &i64| {
            let rests = self.text(guid, |own| &own.pauses) == "1"
                || self.has(guid, &own.race_track)
                || !self.has(guid, &own.monument_event)
                    && self.text(guid, |own| &own.gui_type) == own.music_hall;
            if rests { self.usual_state(guid) } else { self.work }
        };
        let work = guids.is_empty().then_some(self.work);
        let usual = guids.iter().map(|&guid| self.usual_state(guid));
        guids.iter().map(planned).chain(work).chain(usual).find(is_allowed).unwrap_or(DEFAULT)
    }

    /// Anno 1800: the asset that every actor of an object has to be; 0: none.
    pub fn forced(&self, guids: &[i64]) -> i64 {
        let own = |&guid: &i64| self.chain(guid).map(|own| own.forced).find(|&forced| forced != 0);
        guids.iter().find_map(own).unwrap_or(0)
    }
}

/// The names of datasets.xml with their numbers, in the order of the file.
#[derive(Debug, Default)]
struct Datasets(HashMap<String, Vec<(String, i64)>>);

impl Datasets {
    fn read(text: &str) -> Self {
        let root = Node::read(text);
        let mut sets = Vec::new();
        gather(&root, "dataset", &mut sets);
        let names = |set: &Node| {
            let mut items = Vec::new();
            gather(set, "item", &mut items);
            let named = items.iter().filter(|one| !one.value("name").is_empty());
            named
                .map(|one| (one.value("name").to_string(), one.value("id").parse().unwrap_or(0)))
                .collect()
        };
        Self(sets.iter().map(|set| (set.value("name").to_string(), names(set))).collect())
    }

    fn all(&self, set: &str) -> &[(String, i64)] {
        self.0.get(set).map_or(&[], Vec::as_slice)
    }

    /// The number of a sequence in a .cfg. Those of the action 0 have their old numbers, from the exe.
    fn number(&self, [action, info, variant]: [&str; 3], legacy: &[Vec<(u8, i64)>]) -> Option<i64> {
        let action = self.all("SequenceAction").iter().find(|(name, _)| name == action)?.1;
        let infos = self.all("SequenceInfo");
        let place = infos.iter().position(|(name, _)| name == info)?;
        let variant: i64 = variant.parse().ok().filter(|&variant| variant != 0)?;
        let old = legacy.get(place).filter(|_| action == 0);
        let old = old.and_then(|cases| cases.iter().find(|(own, _)| i64::from(*own) == variant));
        Some(old.map_or((action << 16 | infos[place].1) << 8 | variant, |(_, number)| *number))
    }

    /// The events of *config* by number. *usual*: properties.xml, for what an entry leaves out.
    fn events(
        &self,
        config: &Node,
        usual: &Node,
        legacy: &[Vec<(u8, i64)>],
    ) -> HashMap<i64, Event> {
        const TAGS: [&str; 3] = ["actiontag", "infotag", "variant"];
        let mut values = Vec::new();
        gather(usual, "defaultcontainervalues", &mut values);
        let path = ["globalconfig", "sequenceevents", "containervalues"];
        let nothing = Node::default();
        let usual = values.iter().find_map(|one| down(one, &path)).unwrap_or(&nothing);
        let sequences = usual.child("sequences").unwrap_or(&nothing);
        let of_item = TAGS.map(|tag| sequences.find(tag).map_or("", |one| &one.text));
        let of_usual = TAGS.map(|tag| down(usual, &["default", tag]).map_or("", |one| &one.text));
        let usual_weight = sequences.find("probability").map_or("", |one| &one.text);
        let number = |node: Option<&Node>, without: [&str; 3]| {
            let own = |tag| node.map_or("", |node| node.value(tag));
            let said = |place: usize| {
                Some(own(TAGS[place])).filter(|own| !own.is_empty()).unwrap_or(without[place])
            };
            self.number([said(0), said(1), said(2)], legacy)
        };
        let event = |node: &Node| {
            let items = down(node, &["sequences"]).into_iter().flat_map(|list| &list.children);
            let choice = |item: &Node| {
                let own = Some(item.value("probability"))
                    .filter(|own| !own.is_empty())
                    .unwrap_or(usual_weight);
                Some((number(item.child("cfg_sequence"), of_item)?, own.parse().unwrap_or(0.0)))
            };
            let choices = items.filter(|one| one.name == "item").filter_map(choice).collect();
            Event { choices, usual: number(node.child("default"), of_usual) }
        };
        let named = |(name, number): &(String, i64)| {
            Some((*number, event(config.child(&name.to_lowercase())?)))
        };
        self.all("SequenceEvent").iter().filter_map(named).collect()
    }
}

/// The sequences of a .cfg from the .ifo beside it: their milliseconds, already with their speed, and that speed.
pub(super) fn sequences(cfg: &str, game: &Game) -> HashMap<i64, (i64, f64)> {
    let Some(text) = beside(cfg, game) else { return HashMap::new() };
    let (root, mut all) = (Node::read(&text), Vec::new());
    gather(&root, "sequence", &mut all);
    let own = |one: &&Node| {
        let ms = one.number("duration").unwrap_or(0.0) as i64;
        Some((one.value("id").parse().ok()?, (ms, one.number("speed").unwrap_or(1.0))))
    };
    all.iter().filter_map(own).collect()
}

/// The text of the .ifo of a .cfg.
pub(super) fn beside(cfg: &str, game: &Game) -> Option<String> {
    let raw = game.bytes(&format!("{}.ifo", resolved("", cfg).strip_suffix(".cfg")?)).ok()?;
    Some(String::from_utf8_lossy(&raw).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_holds_what_has_no_name() {
        let text = "<A><Template><Name>One</Name><Template><B/></Template></Template><Template>\n<Name>Two</Name></A>";
        let found = templates(text);
        assert_eq!(found.iter().map(|(name, _)| *name).collect::<Vec<_>>(), ["One", "Two"]);
        assert!(
            Node::read(found[0].1).find("b").is_some()
                && Node::read(found[1].1).find("b").is_none()
        );
    }

    #[test]
    fn the_states_have_the_names_of_the_game() {
        let text = "<A><FeedbackSequenceIDs><Go>1</Go><Rest>3</Rest></FeedbackSequenceIDs><Else>2</Else></A>";
        assert_eq!(
            states(text, "Usual"),
            Some(["Usual", "Go", "", "Rest"].map(str::to_owned).into())
        );
        assert_eq!(states(text, ""), None);
        assert_eq!(states("<Else>2</Else>", "Usual"), None);
        assert_eq!(states("<FeedbackSequenceIDs><Go>x</Go></FeedbackSequenceIDs>", "Usual"), None);
    }

    #[test]
    fn a_sequence_has_a_new_or_an_old_number() {
        let sets = Datasets::read(
            "<X><DataSet><Name>SequenceAction</Name><Items><Item><Name>Old</Name></Item><Item><Name>Go</Name><Id>2</Id>
            </Item></Items></DataSet><DataSet><Name>SequenceInfo</Name><Item><Name>Fast</Name><Id>3</Id></Item>
            </DataSet></X>",
        );
        let legacy = [vec![(1, 1000)]];
        assert_eq!(sets.number(["Go", "Fast", "1"], &legacy), Some((2 << 16 | 3) << 8 | 1));
        assert_eq!(sets.number(["Old", "Fast", "1"], &legacy), Some(1000));
        assert_eq!(sets.number(["Old", "Slow", "1"], &legacy), None);
        let names = SequenceNames { sets, legacy: legacy.into() };
        assert_eq!(names.of((2 << 16 | 3) << 8 | 4), Some(("Go", "Fast", 4)));
        assert_eq!(names.of(1000), Some(("Old", "Fast", 1)));
        // 3 << 8 looks like an info of the new kind, and is an old number that nobody has.
        assert_eq!((names.of(3 << 8 | 1), names.of(2 << 24 | 9 << 8)), (None, None));
        assert_eq!(names.action("Go"), Some(2));
    }
}
