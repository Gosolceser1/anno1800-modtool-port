//! A .fc file: the places on an object where people, animals and carts stand and walk, and what each of them does.
//!
//! The twin of app/fc_codec.py and of the reader in app/feedback_actors.py, which name the code of the games.
use std::collections::HashMap;

use super::numbers::Usual;
use crate::cfg::Node;
use crate::game::Which;

const LIST: &[u8] = b"CDATA[";

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Dummy {
    pub name: String,
    pub position: [f64; 3],
    /// RotationY in radians.
    pub yaw: f64,
    /// HeightAdaptationMode.
    pub height_mode: i64,
    /// The height of the ground was used for it.
    pub on_ground: bool,
}

/// A way that somebody walks along.
#[derive(Clone, Debug, Default)]
pub(super) struct Spline {
    pub points: Vec<[f64; 3]>,
    /// The stops count the points it was drawn with; *mapping* says which of `points` each of them is.
    pub control_count: usize,
    pub mapping: Vec<i64>,
}

/// One step of what somebody does.
#[derive(Clone, Debug, Default)]
pub(super) struct Element {
    pub kind: i64,
    fields: HashMap<String, String>,
    /// How likely each is, in percent, and its steps.
    pub branches: Vec<(i64, Vec<Element>)>,
    pub elements: Vec<Element>,
}

/// A loop and the state it starts from (DefaultState).
#[derive(Clone, Debug, Default)]
pub(super) struct Loop {
    dummy: String,
    group: String,
    pub sequence: Option<i64>,
    pub is_visible: bool,
    pub elements: Vec<Element>,
    pub restarts: bool,
    pub fades: bool,
    pub resets: bool,
}

/// The first loop runs once, the second again and again, the third at the end.
pub(super) type Loops = [Option<Loop>; 3];

#[derive(Clone, Debug, Default)]
pub(super) struct Config {
    /// GUID and variation of those that can be here.
    pub actors: Vec<(i64, i64)>,
    /// Which of the definitions belongs to a state of the object.
    pub loops: HashMap<i64, i64>,
    pub definitions: Vec<Loops>,
    pub actor_count: i64,
    pub most_actors: i64,
    pub multiply_by: String,
    pub is_main_object: bool,
    pub create_chance: i64,
    pub render_flags: i64,
    pub is_always_visible: bool,
    pub scales_speed: bool,
    pub ignores_forced: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Group {
    pub dummies: Vec<Dummy>,
    pub groups: Vec<Group>,
}

/// Where people can stand and walk.
#[derive(Clone, Debug, Default)]
pub(super) struct Places {
    /// The first of each name.
    pub dummies: HashMap<String, Dummy>,
    pub groups: Vec<Group>,
    /// How many dummies a group has itself.
    counts: HashMap<String, usize>,
    pub splines: HashMap<String, Spline>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Document {
    pub places: Places,
    pub configs: Vec<Config>,
    /// The states that it has something for.
    pub states: Vec<i64>,
}

/// The lists of numbers in a .fc are bytes: their length, then four for each number. None: they do not fit.
fn text(raw: &[u8]) -> Option<String> {
    let (mut found, mut rest) = (Vec::with_capacity(raw.len()), raw);
    while let Some(at) = rest.windows(LIST.len()).position(|part| part == LIST) {
        let (before, list) = rest.split_at(at + LIST.len());
        found.extend_from_slice(before);
        let size = u32::from_le_bytes(list.get(..4)?.try_into().ok()?) as usize;
        let (numbers, behind) =
            list[4..].split_at_checked(size).filter(|_| size.is_multiple_of(4))?;
        let numbers = numbers
            .as_chunks::<4>()
            .0
            .iter()
            .map(|four| i32::from_le_bytes([four[0], four[1], four[2], four[3]]));
        let words: Vec<String> = numbers.map(|number| number.to_string()).collect();
        found.extend_from_slice(words.join(" ").as_bytes());
        rest = Some(behind).filter(|behind| behind.first() == Some(&b']'))?;
    }
    found.extend_from_slice(rest);
    Some(String::from_utf8_lossy(&found).into_owned())
}

/// The numbers of a list, or the one that stands there alone.
fn numbers(text: &str) -> Vec<i64> {
    let list = text.split_once("CDATA[").and_then(|(_, list)| list.split_once(']'));
    list.map_or(text, |(list, _)| list)
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect()
}

fn list(node: &Node, name: &str) -> Vec<i64> {
    node.child(name).map_or(Vec::new(), |one| numbers(&one.text))
}

fn down<'a>(node: &'a Node, path: &[&str]) -> Option<&'a Node> {
    path.iter().try_fold(node, |node, name| node.child(name))
}

/// The entries of a list that are really there.
fn items(node: Option<&Node>) -> impl Iterator<Item = &Node> {
    node.into_iter()
        .flat_map(|list| &list.children)
        .filter(|one| one.name == "i" && one.value("hasvalue") != "0")
}

fn whole(node: &Node, name: &str) -> Option<i64> {
    let text = node.value(name);
    text.parse().ok().or_else(|| text.parse::<f64>().ok().map(|number| number as i64))
}

fn is_on(node: &Node, name: &str) -> bool {
    !matches!(node.value(name), "" | "0" | "false" | "False")
}

fn point(node: &Node) -> [f64; 3] {
    ["x", "y", "z"].map(|axis| node.number(axis).unwrap_or(0.0))
}

/// Pairs of a key and what it leads to.
fn pairs(node: Option<&Node>) -> impl Iterator<Item = (&str, &Node)> {
    let mut key = None;
    node.into_iter().flat_map(|node| &node.children).filter_map(move |one| {
        match one.name.as_str() {
            "k" => {
                key = Some(one.text.as_str());
                None
            }
            "v" => key.take().map(|key| (key, one)),
            _ => None,
        }
    })
}

impl Element {
    fn all(node: Option<&Node>) -> Vec<Self> {
        items(node).map(Self::of).collect()
    }

    fn of(item: &Node) -> Self {
        let lists = item.children.iter().filter(|one| one.name == "branchlist");
        let branch = |one: &Node| {
            (whole(one, "pair1").unwrap_or(0), Self::all(down(one, &["pair2", "elements"])))
        };
        let leaves =
            item.children.iter().filter(|one| one.children.is_empty() && one.name != "hasvalue");
        Self {
            kind: whole(item, "elementtype").unwrap_or(-1),
            fields: leaves.map(|one| (one.name.clone(), one.text.clone())).collect(),
            branches: lists.flat_map(|list| items(Some(list))).map(branch).collect(),
            elements: Self::all(item.child("elements")),
        }
    }

    /// What it says; "" where it says nothing.
    pub fn text(&self, name: &str) -> &str {
        self.fields.get(name).map_or("", String::as_str)
    }

    pub fn is_on(&self, name: &str, without: bool) -> bool {
        match self.text(name) {
            "" => without,
            text => !matches!(text, "0" | "false" | "False"),
        }
    }

    pub fn whole(&self, name: &str, without: i64) -> i64 {
        let text = self.text(name);
        let own =
            text.parse().ok().or_else(|| text.parse::<f64>().ok().map(|number| number as i64));
        own.unwrap_or(without)
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.text(name).parse().ok()
    }

    pub fn list(&self, name: &str) -> Vec<i64> {
        numbers(self.text(name))
    }
}

/// The whole .fc as a tree. None: its lists do not fit.
pub(super) fn tree(raw: &[u8]) -> Option<Node> {
    Some(Node::read(&text(raw)?))
}

/// All loops of the people of the file *root*. Those that are counted by a group without places are
/// nobody (`MultiplyActorByDummyCount`): the studio left many behind.
pub(super) fn loops(root: &Node, places: &Places) -> Vec<Loop> {
    let configs = items(down(root, &["feedbackdefinition", "feedbackconfigs"]));
    let is_there = |one: &&Node| {
        let group = one.value("multiplyactorbydummycount");
        group.is_empty() || places.count(group) > 0
    };
    let all = configs.filter(is_there).flat_map(|one| items(one.child("sequencedefinitions")));
    let of = |one: &Node| {
        let own = ["loop0", "loop1", "loop2"]
            .map(|name| one.child(name).filter(|own| own.value("hasvalue") != "0").map(Loop::of));
        own.into_iter().flatten().collect::<Vec<_>>()
    };
    all.flat_map(of).collect()
}

impl Loop {
    /// The names of where it starts: the group and the dummy.
    pub fn starts(&self) -> impl Iterator<Item = &str> {
        [self.group.as_str(), self.dummy.as_str()].into_iter()
    }

    fn of(node: &Node) -> Self {
        let nothing = Node::default();
        let state = node.child("defaultstate").unwrap_or(&nothing);
        Self {
            dummy: state.value("dummyname").into(),
            group: state.value("startdummygroup").into(),
            sequence: Some(whole(state, "sequenceid").unwrap_or(-1)).filter(|&number| number != -1),
            is_visible: state.value("visible") == "1",
            elements: Element::all(down(node, &["elementcontainer", "elements"])),
            restarts: state.value("forcesequencerestart") == "1",
            fades: state.value("fadevisibility") == "1",
            resets: state.value("resettodefaulteveryloop") == "1",
        }
    }

    /// The sequences that it starts, in their order: its own, and those of the steps that play a single one.
    pub fn ordered(&self) -> impl Iterator<Item = i64> {
        let steps = self.elements.iter().filter(|one| one.kind == super::script::PLAY);
        self.sequence.into_iter().chain(steps.map(|one| one.whole("idlesequenceid", 0)))
    }
}

impl Config {
    fn of(item: &Node, which: Which, usual: &Usual) -> Self {
        let variations = item.child("assetvariationlist");
        let listed = variations.map_or(Vec::new(), |one| list(one, "guidvariationlist"));
        let mut actors: Vec<(i64, i64)> =
            listed.as_chunks::<2>().0.iter().map(|two| (two[0], two[1])).collect();
        if which == Which::Anno117 {
            // Its reader (0x14456edb0) knows a second form.
            let pairs = items(variations.and_then(|one| one.child("assetvariations")))
                .filter_map(|one| one.child("guidvariation"))
                .map(|one| (whole(one, "pair1").unwrap_or(0), whole(one, "pair2").unwrap_or(0)));
            actors.extend(pairs.filter(|(guid, _)| *guid > 0));
        }
        let mut loops = HashMap::new();
        for (key, value) in pairs(item.child("feedbackloops")) {
            loops.entry(key.parse().unwrap_or(0)).or_insert(value.text.parse().unwrap_or(0));
        }
        let definition = |one: &Node| {
            ["loop0", "loop1", "loop2"].map(|name| {
                one.child(name).filter(|own| own.value("hasvalue") != "0").map(Loop::of)
            })
        };
        let actor_count = whole(item, "actorcount").unwrap_or(usual.actor_count);
        Self {
            actors,
            loops,
            definitions: items(item.child("sequencedefinitions")).map(definition).collect(),
            actor_count,
            most_actors: whole(item, "maxactorcount").unwrap_or(usual.most_actors).max(actor_count),
            multiply_by: item.value("multiplyactorbydummycount").into(),
            is_main_object: is_on(item, "mainobject"),
            create_chance: whole(item, "createchance").unwrap_or(usual.create_chance),
            render_flags: whole(item, "renderflags").unwrap_or(usual.render_flags),
            is_always_visible: is_on(item, "isalwaysvisibleactor"),
            scales_speed: is_on(item, "applyscaletomovementspeed"),
            ignores_forced: is_on(item, "ignoreforceactorvariation"),
        }
    }
}

impl Group {
    fn of(node: &Node) -> Self {
        let dummy = |one: &Node| Dummy {
            name: one.value("name").into(),
            position: one.child("position").map_or([0.0; 3], point),
            yaw: one.number("rotationy").unwrap_or(0.0),
            height_mode: whole(one, "heightadaptationmode").unwrap_or(0),
            on_ground: false,
        };
        Self {
            dummies: items(node.child("dummies")).map(dummy).collect(),
            groups: items(node.child("groups")).map(Self::of).collect(),
        }
    }

    fn name(&self, found: &mut HashMap<String, Dummy>) {
        for dummy in &self.dummies {
            found.entry(dummy.name.clone()).or_insert_with(|| dummy.clone());
        }
        self.groups.iter().for_each(|group| group.name(found));
    }

    fn changed(&self, change: &impl Fn(&Dummy) -> Dummy) -> Self {
        Self {
            dummies: self.dummies.iter().map(change).collect(),
            groups: self.groups.iter().map(|group| group.changed(change)).collect(),
        }
    }

    fn has_mode(&self, modes: &[i64]) -> bool {
        self.dummies.iter().any(|dummy| modes.contains(&dummy.height_mode))
            || self.groups.iter().any(|group| group.has_mode(modes))
    }
}

impl Places {
    pub fn of(root: &Node) -> Self {
        let mut found = Self::default();
        if let Some(own) = root.child("dummyroot") {
            for group in items(own.child("groups")) {
                let count = items(group.child("dummies")).count();
                found.counts.entry(group.value("name").into()).or_insert(count);
            }
            let whole = Group::of(own);
            whole.name(&mut found.dummies);
            found.groups = whole.groups;
        }
        for (key, value) in pairs(root.child("splinedata")) {
            let points = |name| -> Vec<[f64; 3]> {
                let list = value.child(name).into_iter().flat_map(|list| &list.children);
                list.filter(|one| one.name == "i").map(point).collect()
            };
            let (control, drawn) = (points("controlpoints"), points("approximationpoints"));
            let own = Spline {
                control_count: control.len(),
                points: if drawn.is_empty() { control } else { drawn },
                mapping: list(value, "approximationmapping"),
            };
            found.splines.insert(key.into(), own);
        }
        found
    }

    /// The same with every dummy where *change* puts it.
    pub fn changed(&self, change: impl Fn(&Dummy) -> Dummy) -> Self {
        Self {
            dummies: self
                .dummies
                .iter()
                .map(|(name, dummy)| (name.clone(), change(dummy)))
                .collect(),
            groups: self.groups.iter().map(|group| group.changed(&change)).collect(),
            ..self.clone()
        }
    }

    /// Does a dummy have one of these height modes?
    pub fn has_mode(&self, modes: &[i64]) -> bool {
        self.dummies.values().any(|dummy| modes.contains(&dummy.height_mode))
            || self.groups.iter().any(|group| group.has_mode(modes))
    }

    /// How many places the group *name* has. One that is no group of its own counts by the names without number.
    pub fn count(&self, name: &str) -> usize {
        let is_in = |dummy: &&String| {
            dummy.trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == '_') == name
        };
        self.counts.get(name).copied().unwrap_or_else(|| self.dummies.keys().filter(is_in).count())
    }

    /// Where the loop puts the actor *index*: a dummy, else the start of the way with that name.
    pub fn start(&self, own: &Loop, index: usize) -> Option<Dummy> {
        let numbered = (!own.group.is_empty()).then(|| format!("{}_{index}", own.group));
        let names = || numbered.iter().chain(Some(&own.dummy)).filter(|name| !name.is_empty());
        let dummy = names().find_map(|name| self.dummies.get(name)).cloned();
        dummy.or_else(|| {
            names().find_map(|name| {
                let points = &self.splines.get(name)?.points;
                let first = *points.first()?;
                let yaw = points.get(1).map_or(0.0, |next| super::movement::heading(first, *next));
                Some(Dummy { name: name.clone(), position: first, yaw, ..Dummy::default() })
            })
        })
    }
}

/// The dummies in the groups with that *name*, without all else that is in the file.
pub fn marks(raw: &[u8], name: &str) -> Vec<Dummy> {
    fn look(node: &Node, name: &str, found: &mut Vec<Dummy>) {
        for group in items(node.child("groups")) {
            if group.value("name").eq_ignore_ascii_case(name) {
                found.extend(Group::of(group).dummies);
            }
            look(group, name, found);
        }
    }
    let root = text(raw).map(|own| Node::read(&own));
    let mut found = Vec::new();
    if let Some(own) = root.as_ref().and_then(|own| own.child("dummyroot")) {
        look(own, name, &mut found);
    }
    found
}

impl Document {
    pub fn read(raw: &[u8], which: Which, usual: &Usual) -> Option<Self> {
        let root = Node::read(&text(raw)?);
        let definition = root.child("feedbackdefinition");
        let configs = items(definition.and_then(|one| one.child("feedbackconfigs")));
        Some(Self {
            configs: configs.map(|one| Config::of(one, which, usual)).collect(),
            states: definition.map_or(Vec::new(), |one| list(one, "validsequenceids")),
            places: Places::of(&root),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_of_bytes_are_numbers() {
        let mut raw = b"<A>CDATA[".to_vec();
        raw.extend([8, 0, 0, 0, 0x5d, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
        raw.extend(b"]</A>");
        assert_eq!(text(&raw).as_deref(), Some("<A>CDATA[93 -1]</A>"));
        assert_eq!(
            (numbers("CDATA[93 -1]"), numbers("7"), numbers("")),
            (vec![93, -1], vec![7], vec![])
        );
        assert_eq!(text(&raw[..14]), None);
    }

    #[test]
    fn marks_are_found_by_the_name_of_their_group() {
        let raw = b"<DummyRoot><Groups><i><Name>all</Name><Groups><i><Name>Feedback_Door</Name>\
            <Dummies><i><Name>feedback_door_0</Name><RotationY>1.5</RotationY></i></Dummies>\
            <Groups /></i></Groups></i><i><Name>door_guards</Name><Dummies><i><Name>x</Name></i>\
            </Dummies></i></Groups></DummyRoot><FeedbackDefinition />";
        let found = marks(raw, "feedback_door");
        assert_eq!(found.iter().map(|own| own.yaw).collect::<Vec<_>>(), [1.5]);
        assert!(marks(b"<A></A>", "feedback_door").is_empty());
    }
}
