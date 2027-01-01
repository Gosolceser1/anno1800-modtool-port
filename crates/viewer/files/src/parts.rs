//! All parts of a .cfg in one list: what is drawn, where it stands, its materials, and the joints it hangs on.
//!
//! The twin of `_collect_cfg_package_nodes` of the browser and of app/package_glb.py, app/terrain_adapt.py and
//! app/joint_hosts.py, which name the code of the games. Places are as the files have them: the mirror that Anno 1800
//! needs is left to whoever draws.
//!
//! Not in it: the colours of the figures of a crowd that a .bfg draws at many places, sails of Anno 117 that are
//! taken in, and the steps that move an entry while the picture moves.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use crate::audience::{self, Audience, Row};
use crate::cfg::{Joint, Node, Place, product, resolved};
use crate::cloth::furling::Furling;
use crate::cloth::{Sheet, furling_117, furling_1800, sails_117, sails_1800};
use crate::emitter::{self, Emitter, Growth};
use crate::game::{Game, Which};
use crate::gate::{Gate, shaded};
use crate::lamps::{self, Lamp};
use crate::layers;
use crate::level_materials::{self, Covers};
use crate::links::{self, FOLLOWED, GROUND, HEIGHT};
use crate::material::{self, Material, Origin};
use crate::mesh_levels;
use crate::mounts::Mount;
use crate::people::{Actor, Asked, Night, People, Reach};
use crate::phases;
use crate::probes::Standing;
use crate::program::Program;
use crate::rdm;
use crate::sequence::{Play, Run, Script, Sequences, State, Turns};
use crate::shaders::Class;
use crate::turning::{Turn, Whole};

/// Files in files deeper than this are left out.
const DEEPEST: usize = 8;
/// Bit 0 of the flags of a prop (functions_prop.fxh UnpackAdaptTerrainHeight) and of UNEVENTERRAIN_TRANSFORM.
const ON_GROUND: u32 = 1;
const NO_SAILS: &str = "the bits that take in a sail, in the exe";
const NO_FURLING: &str = "how long a sail takes to go in or out, in the exe";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Model,
    Cloth,
    /// A flat square from -1 to 1 along x and z, not a mesh. Its picture runs with x and against z: u = (1 + x) / 2,
    /// v = (1 - z) / 2 (decal_terrain.fx vsDecal of both games).
    Decal,
    Prop,
}

/// A joint that a part, or a file that holds it, hangs on.
#[derive(Clone, Debug, PartialEq)]
pub struct Hung {
    pub joint: Joint,
    /// Which part of the list has the joint; None: it is not drawn or not there.
    pub host: Option<usize>,
    /// Where the .cfg stands that both are in.
    pub parent: Place,
    /// How large the state is at the link; it keeps that when the joint takes over.
    pub scale: [f64; 3],
    /// What runs behind the link, in order, each as `Place::then` takes it: until the part, or until the .cfg with the
    /// next link. `Part::place` is their sum as if the joint were not turned. What sets a part on the ground is only
    /// in that sum.
    pub steps: Vec<Place>,
}

/// Let *entry* run behind the last link of *hung*, or behind one of its own. *above*: where its .cfg stands.
fn hang(
    hung: &mut Vec<Hung>,
    entry: &Node,
    raised: u32,
    above: &Place,
    hosts: &HashMap<u32, usize>,
) {
    let ran = entry.ran(raised);
    if let Some(joint) = ran.joint {
        let (host, scale) = (hosts.get(&joint.model).copied(), product(above.scale, ran.scale));
        hung.push(Hung { joint, host, parent: *above, scale, steps: ran.steps });
    } else if let Some(last) = hung.last_mut() {
        last.steps.extend(ran.steps);
    }
}

/// The links of *above* with one more step behind the last.
fn with_step(above: &[Hung], step: Place) -> Vec<Hung> {
    let mut hung = above.to_vec();
    hung.iter_mut().last().into_iter().for_each(|last| last.steps.push(step));
    hung
}

#[derive(Clone, Debug)]
pub struct Part {
    pub kind: Kind,
    /// The shipped mesh; "" for a decal.
    pub mesh: String,
    /// Which of its levels that is, for the simpler ones (`mesh_levels`). None: it keeps this one.
    pub level: Option<usize>,
    /// Which of several objects it belongs to (`together`).
    pub object: usize,
    /// The file that names it, and its number among the entries of its kind there.
    pub cfg: String,
    pub entry: usize,
    /// Anno 1800: the number of the PROPCONTAINER that a prop stands in, among those of its .cfg. None: a FILE names it.
    pub container: Option<usize>,
    /// The .prp that names the mesh of a prop; "" for none.
    pub prop: String,
    /// The sequence that moves a model, a number in `Sequences::all` of its file. `Animations::of` has the files.
    pub sequence: Option<i64>,
    /// Where it stands. What hangs on a joint stands as if the joint were where its .cfg is.
    pub place: Place,
    /// The size of a decal along its own axes, already in `place`.
    pub extents: Option<[f64; 3]>,
    pub materials: Rc<Vec<Material>>,
    /// What covers the simpler meshes of a MODEL; None: the same materials.
    pub covers: Option<Rc<Covers>>,
    /// From the outside to the inside.
    pub hung: Vec<Hung>,
    /// What moves it by itself, from the outside to the inside: its own steps and those of the files that hold it.
    pub turns: Vec<Turn>,
    /// Whether what plays shows it at some times and hides it at others.
    pub comes_and_goes: bool,
    /// What says when it is seen while it plays, from the outside to the inside: `gate::through`. The seconds of a
    /// person's part are those since the `since` of the run of their script.
    pub gates: Vec<Gate>,
    /// The parts of the day in which it is there, one for each entry above it that names one (DAYNIGHT_TRANSFORM).
    pub time_slices: Vec<i64>,
    /// The colour that COLOR_TRANSFORMs of it and of what holds it give it all the time, and its alpha; None: none
    /// does.
    pub shade: Option<[f64; 4]>,
    /// Anno 117: a figure of a crowd is drawn at all of these places; empty: once.
    pub places: Rc<Vec<Row>>,
    /// Another file of the object holds the one that names it: else that is the file of the object itself.
    pub is_held: bool,
    /// How far a MODEL or CLOTH stands above the ground, for its materials that follow it (`Material::follow`).
    pub above_ground: f64,
    /// What a CLOTH says of how it moves.
    pub sheet: Option<Rc<Sheet>>,
    /// It, or a file that holds it, stands on the ground and goes up and down with it. Else it keeps the height of the
    /// object.
    pub goes_with_ground: bool,
    /// Its file and all that hold it let it throw a shadow (`casters`).
    pub casts: bool,
    /// Which of `Around::mounts` it is of, also when it hangs on something that this one brings along; None: of the
    /// object itself.
    pub mount: Option<usize>,
}

/// What a viewer wants to see.
pub struct Wish<'a> {
    pub play: Play,
    /// Anno 117: the bits of the variant of the building, 0: `Game::variant_of`. An entry with other ones is left out.
    pub variant: u32,
    /// The height of the flat ground.
    pub ground: f64,
    /// Any number, for each container that shows one of its props or none (Anno 1800), and for each person.
    pub random: &'a dyn Fn() -> u32,
}

/// What stands on an object beside the entries of its own file.
#[derive(Clone, Copy, Default)]
pub struct Around<'a> {
    pub mounts: &'a [Mount],
    /// The people of the .fc files.
    pub people: Option<&'a People>,
    /// What the object shows, a number for `People::state_name`; None: what the game would show.
    pub state: Option<i64>,
    /// Where the object itself stands.
    pub place: Place,
}

/// Somebody on the object. Their parts stand where they are put at first: after so many seconds they have gone from
/// `owner` with `actor.place` to `owner` with `actor.timeline.place(seconds)`.
#[derive(Clone, Debug)]
pub struct Person {
    pub actor: Actor,
    /// Where the object stands whose .fc has them.
    pub owner: Place,
    /// Which of `Parts::all` are theirs. Their models play `actor.timeline.clip(seconds)`.
    pub parts: Range<usize>,
    /// Which of `Parts::effects` are theirs, and the runs of the script in which each is there. Its own time, and that
    /// of its gates, begins at the `since` of the run.
    pub effects: Vec<(usize, Vec<Run>)>,
    /// The same of `Parts::lamps`.
    pub lamps: Vec<(usize, Vec<Run>)>,
    pub script: Script,
    /// When they are out; None: always.
    pub night: Option<Night>,
    /// From how far they are seen; None: from everywhere.
    pub reach: Option<Reach>,
}

/// Why an entry is left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unseen {
    /// It waits for a state that does not play, or its colour hides it.
    Waits,
    /// Anno 117: it belongs to another look of the object.
    Other,
    /// Other sequences move it, and none that plays does.
    PutAway,
    /// It hangs on a model that is not drawn.
    Hangs,
    /// A sail that is taken in.
    TakenIn,
    /// An effect that is off now, or whose model is not drawn.
    Off,
    /// A light of which something was NOT FOUND in the exe.
    Unread,
    /// Anno 1800: of the props of its container one is shown at most: the dice chose another, or none.
    NotRolled,
    /// Anno 1800: it fell down when the object became a ruin.
    Collapsed,
}

/// An entry that is not among the parts.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LeftOut {
    /// Its ConfigType: MODEL, CLOTH, DECAL, FILE, PROPCONTAINER, PROP, PARTICLE or LIGHT.
    pub kind: String,
    pub cfg: String,
    pub entry: usize,
    /// Its Name, else the file that it names; empty: it has neither.
    pub name: String,
    pub why: Unseen,
}

impl LeftOut {
    fn is_counted_as_hidden(&self) -> bool {
        !matches!(self.why, Unseen::Off | Unseen::Unread | Unseen::NotRolled)
    }
}

#[derive(Debug, Default)]
pub struct Parts {
    pub all: Vec<Part>,
    pub people: Vec<Person>,
    pub effects: Vec<Emitter>,
    pub lamps: Vec<Lamp>,
    /// How many LIGHT entries leave out something that was NOT FOUND in the exe.
    pub unread_lamps: usize,
    /// How many effects are left out because what plays keeps them off, or their model is not drawn.
    pub quiet: usize,
    /// How many of these would be seen if another sequence played.
    pub waiting: usize,
    /// Files that are named and not shipped, and .prp files that name no mesh.
    pub missing: Vec<String>,
    /// What is known and read and left out all the same, each with its reason.
    pub not_drawn: Vec<String>,
    /// How many figures of a crowd have a colour that `Part::places` does not say.
    pub tinted: usize,
    /// How many entries are left out because what plays does not show them.
    pub hidden: usize,
    /// Those of `hidden`, `quiet` and `unread_lamps`, one by one.
    pub left_out: Vec<LeftOut>,
    /// The .cfg files it is made of, without its people: `probes`.
    pub standing: Vec<Standing>,
    /// The same, each once and with those of effects alone, by `Part::object`: whose timelines there are.
    pub timed: Vec<Timed>,
}

/// A file that belongs to an object, with what runs in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timed {
    /// `Part::object`.
    pub object: usize,
    pub cfg: String,
    /// The sequence that it plays; None: none of its own.
    pub plays: Option<i64>,
}

/// The parts of the file *cfg*.
pub fn parts(cfg: &str, wish: &Wish, game: &Game) -> Parts {
    with_mounts(cfg, &[], wish, game)
}

/// The parts of the file *cfg* and of what its asset puts on it (`mounts::Mounts::on`).
pub fn with_mounts(cfg: &str, mounts: &[Mount], wish: &Wish, game: &Game) -> Parts {
    whole(cfg, &Around { mounts, ..Around::default() }, wish, game)
}

/// The parts of the file *cfg* and of all that is on it.
pub fn whole(cfg: &str, around: &Around, wish: &Wish, game: &Game) -> Parts {
    let own = game.placed();
    let bits = own.unwrap_or_default();
    let wish_raised = wish.play.placed;
    let play = Play {
        placed: wish.play.placed | bits.placed,
        fates: wish.play.fates | bits.fates,
        ..wish.play.clone()
    };
    let wish = &Wish { play, ..*wish };
    let mut walk = Walk::new(cfg, around, wish, wish_raised, game);
    walk.start(cfg);
    // A shot that hits is only its explosion: the sequence that was asked for starts it and hides
    // the ball.
    let is_burst = wish.play.sequence.is_some()
        && walk.found.effects.iter().any(|own| matches!(own.run, emitter::Run::Windows { .. }));
    if walk.found.all.is_empty() && walk.found.hidden > 0 && !is_burst {
        // All of it waits for something that nothing raises: it is shown in the lowest state that shows a part, and if
        // even that shows none, whole.
        walk.fallback = lowest(&walk.needs);
        let (hidden, mut left_out) = (walk.found.hidden, std::mem::take(&mut walk.found.left_out));
        left_out.retain(LeftOut::is_counted_as_hidden);
        if walk.fallback != 0 {
            walk.start(cfg);
        }
        if walk.found.all.is_empty() {
            (walk.fallback, walk.shows_all) = (0, true);
            walk.start(cfg);
        }
        walk.found.hidden = hidden;
        walk.forgets_hidden(0);
        walk.found.left_out.append(&mut left_out);
    }
    if let Err(why) = own {
        walk.found.missing.push(format!("{why}: the bits of an object that stands on an island"));
    }
    if let Err(why) = game.healthy() {
        walk.found.missing.push(why.into());
    }
    phases::add(cfg, around, wish, game, &mut walk.found);
    walk.found
}

/// Only those who go somewhere, each on its way beside its owner: what a caller sends along
/// (`Actor::going`), to be joined with a scene by `together`. Always out, seen from everywhere.
pub fn walkers(all: &[(Actor, Place)], wish: &Wish, game: &Game) -> Parts {
    let bits = game.placed();
    let own = bits.unwrap_or_default();
    let (placed, fates) = (wish.play.placed | own.placed, wish.play.fates | own.fates);
    let play = Play { placed, fates, ..wish.play.clone() };
    let (raised, wish, around) = (wish.play.placed, Wish { play, ..*wish }, Around::default());
    let mut walk = Walk::new("", &around, &wish, raised, game);
    for (actor, owner) in all {
        walk.person(actor.clone(), *owner, (None, None));
    }
    if let Err(why) = bits {
        walk.found.missing.push(format!("{why}: the bits of an object that stands on an island"));
    }
    if let Err(why) = game.healthy() {
        walk.found.missing.push(why.into());
    }
    walk.found
}

/// Several objects as if they were one.
pub fn together(all: Vec<Parts>) -> Parts {
    let mut found = Parts::default();
    for (object, mut own) in all.into_iter().enumerate() {
        let (parts, effects, lamps) = (found.all.len(), found.effects.len(), found.lamps.len());
        for part in &mut own.all {
            part.object = object;
        }
        let hung = own.all.iter_mut().map(|own| &mut own.hung);
        let hung = hung.chain(own.effects.iter_mut().map(|own| &mut own.hung));
        for hung in hung.chain(own.lamps.iter_mut().map(|own| &mut own.hung)) {
            hung.iter_mut().filter_map(|own| own.host.as_mut()).for_each(|own| *own += parts);
        }
        for person in &mut own.people {
            person.parts = person.parts.start + parts..person.parts.end + parts;
            person.effects.iter_mut().for_each(|own| own.0 += effects);
            person.lamps.iter_mut().for_each(|own| own.0 += lamps);
        }
        found.all.append(&mut own.all);
        found.people.append(&mut own.people);
        found.effects.append(&mut own.effects);
        found.lamps.append(&mut own.lamps);
        found.unread_lamps += own.unread_lamps;
        found.standing.append(&mut own.standing);
        found.timed.extend(own.timed.drain(..).map(|own| Timed { object, ..own }));
        found.missing.append(&mut own.missing);
        found.not_drawn.append(&mut own.not_drawn);
        found.quiet += own.quiet;
        found.waiting += own.waiting;
        found.tinted += own.tinted;
        found.hidden += own.hidden;
        found.left_out.append(&mut own.left_out);
    }
    found
}

/// Those of *all* from *before* on are what somebody has while *runs*. One that is there already, from *first* on, is
/// kept once, with all its runs in *times*.
fn once<T: PartialEq>(
    all: &mut Vec<T>,
    (first, before): (usize, usize),
    times: &mut Vec<(usize, Vec<Run>)>,
    runs: &[Run],
) {
    for own in all.split_off(before) {
        match all[first..].iter().position(|other| *other == own) {
            Some(place) => times[place].1.extend(runs),
            None => {
                times.push((all.len(), runs.to_vec()));
                all.push(own);
            }
        }
    }
}

fn lowest(needs: &[u32]) -> u32 {
    needs
        .iter()
        .filter(|&&need| need != 0)
        .map(|need| need & need.wrapping_neg())
        .min()
        .unwrap_or(0)
}

/// A .cfg as it is walked.
struct File {
    root: Node,
    /// Where each list that somebody asked for stands in it: each person that has the file walks it.
    lists: RefCell<HashMap<&'static str, Option<Vec<usize>>>>,
    sequences: Sequences,
    /// For each MODEL and CLOTH entry that names a shipped mesh.
    meshes: HashMap<(bool, usize), ((String, usize), Worn)>,
    /// The materials of a MODEL entry without their glow by day, once somebody asked: all copies of the file share them.
    dark: RefCell<HashMap<usize, Worn>>,
    missing: Vec<String>,
    crowd: Audience,
}

impl File {
    /// `Node::entries` of the whole file.
    fn entries(
        &self,
        section: &'static str,
        kind: &'static str,
    ) -> impl Iterator<Item = (usize, &Node)> {
        let mut lists = self.lists.borrow_mut();
        let way = lists.entry(section).or_insert_with(|| self.root.way_to(section));
        let go = |way: &Vec<usize>| way.iter().fold(&self.root, |own, &at| &own.children[at]);
        let list = way.as_ref().map(go);
        list.into_iter()
            .flat_map(|list| &list.children)
            .filter(move |one| one.is_type(kind))
            .enumerate()
    }
}

/// The ground, as an entry meets it.
#[derive(Clone, Copy, Default)]
struct Ground {
    height: f64,
    /// Anno 117: the heights of the FILE entries above it, and whether one of them follows the ground with all it has.
    lift: f64,
    deforms: bool,
    /// What stands in it goes with the ground, as an entry above it does.
    carries: bool,
}

/// What the entries of a file inherit.
#[derive(Clone, Default)]
struct Above {
    place: Place,
    ground: Ground,
    state: Option<State>,
    hung: Vec<Hung>,
    turns: Vec<Turn>,
    comes_and_goes: bool,
    time_slices: Vec<i64>,
    gates: Vec<Gate>,
    shade: Option<[f64; 4]>,
    /// `Walk::shows_all`.
    shows_all: bool,
    /// The files of the game's effects and lights have no part of the object in them.
    is_effect: bool,
    /// Another file of the same object holds the file.
    is_held: bool,
    /// The draw flags that a FILE hands on (`sails_117`, `sails_1800`).
    flags: u32,
    /// None: it did not play anything else just now.
    before: Option<Before>,
    /// A file above it, or its own, lets nothing throw a shadow.
    casts_none: bool,
    /// By whose distance from the camera its parts grow.
    whole: Arc<Whole>,
    /// Anno 1800: the object is a ruin, and what a FILE names with it: 0x141ca0e41 to 0x141ca0e5d.
    is_ruin: bool,
}

/// What an entry had in the sequence before (`Turns::From`).
#[derive(Clone, Default)]
struct Before {
    state: Option<State>,
    flags: u32,
}

/// Somebody whose files are walked.
struct Acting {
    /// What they play most of the time, all that they play, and when.
    main: Option<i64>,
    played: Vec<i64>,
    script: Script,
    /// Only the effects are wanted, for the models with these numbers of these files.
    hosts: Option<HashMap<(String, u32), usize>>,
    /// The first of their effects under what they play now.
    first_effect: usize,
}

struct Walk<'a> {
    /// The file of the whole object.
    whole: &'a str,
    /// Every file that was walked, where it stands, and how high the ground is there.
    placed: Vec<(String, Place, f64)>,
    /// Those of `Parts::timed`.
    walked: HashSet<String>,
    acting: Option<Acting>,
    game: &'a Game,
    wish: &'a Wish<'a>,
    /// `Play::placed` as the caller had it.
    wish_raised: u32,
    around: &'a Around<'a>,
    files: HashMap<String, Option<Rc<File>>>,
    props: HashMap<String, Rc<Vec<PropMesh>>>,
    /// The bits that are raised everywhere, because nothing would be there without them.
    fallback: u32,
    shows_all: bool,
    /// The sequence that the object hands to its files.
    handed: Option<i64>,
    /// Nobody said that the game starts this one, it is our choice. A file without it then plays what it opens with, so
    /// that nothing is missing for a guess of ours.
    is_guess: bool,
    /// Both of these in the sequence before (`Turns::From`).
    was: (Option<i64>, bool),
    /// What the hidden entries wait for.
    needs: Vec<u32>,
    /// Asked for once.
    sails: Option<Option<sails_117::Bits>>,
    /// `Part::mount`.
    mount: Option<usize>,
    found: Parts,
}

/// One file while its entries are placed.
struct Here<'a> {
    cfg: &'a str,
    above: &'a Above,
    /// In how many other files it is.
    depth: usize,
    state: Option<State>,
    before: Option<Before>,
    /// The MODEL entries that are not drawn, and where the others are in the list.
    undrawn: HashSet<u32>,
    hosts: HashMap<u32, usize>,
}

impl Here<'_> {
    fn raised(&self, entry: &Node) -> u32 {
        self.state.as_ref().map_or(0, |state| state.first(entry.need()))
    }

    fn joint(&self, entry: &Node) -> Option<Joint> {
        entry.place(self.raised(entry)).1
    }

    fn hangs_on_undrawn(&self, entry: &Node) -> bool {
        self.joint(entry).is_some_and(|joint| self.undrawn.contains(&joint.model))
    }

    /// What *entry*, which stands at *place* in *parent*, hands to what is in it.
    fn below(&self, entry: &Node, parent: &Above, place: Place) -> Above {
        let mut own = Above { place, ..parent.clone() };
        let raised = self.raised(entry);
        hang(&mut own.hung, entry, raised, &parent.place, &self.hosts);
        // What sets it on the ground moves all that it does.
        let still = placed(&parent.place, entry, raised).position;
        let lift: [f64; 3] = std::array::from_fn(|axis| place.position[axis] - still[axis]);
        let lifted = |mut at: Place| {
            at.position = std::array::from_fn(|axis| at.position[axis] + lift[axis]);
            at
        };
        own.turns.extend(self.state.as_ref().and_then(|state| {
            let joint = entry.place(raised).1;
            Turn::switch(entry, state, own.hung.len(), |raised| {
                let is_same = entry.place(raised).1 == joint;
                is_same.then(|| lifted(placed(&parent.place, entry, raised)))
            })
        }));
        let before = |step: &Node| {
            let mut at = parent.place;
            at.then(entry.before(raised, step)?);
            Some(lifted(at))
        };
        let (joints, drawn) = (own.hung.len(), entry.drawn_state(raised));
        let mut turns = Turn::all(entry, self.state.as_ref(), joints, before);
        let whole = (lifted(parent.place), &parent.whole);
        turns.extend(Turn::sizes(entry, drawn, joints, whole, before));
        turns.sort_by_key(|own| own.0);
        own.turns.extend(turns.into_iter().map(|own| own.1));
        own.comes_and_goes |=
            self.state.as_ref().is_some_and(|state| listens(entry, state.changing()));
        own.time_slices.extend(time_slice(entry));
        own.gates.extend(Gate::of(entry, self.state.as_ref(), own.shade.is_some()));
        own.shade = shaded(own.shade, entry, self.state.as_ref(), parent.shows_all);
        own.flags |= entry.flags(sails_117::STEP, self.raised(entry));
        own.before = self.before.clone().map(|before| {
            let raised = before.state.as_ref().map_or(0, |state| state.first(entry.need()));
            let above = parent.before.as_ref().map_or(0, |own| own.flags);
            Before { flags: above | entry.flags(sails_117::STEP, raised), ..before }
        });
        own
    }
}

/// Whether an entry is shown or coloured by one of these bits.
fn listens(entry: &Node, bits: u32) -> bool {
    let kinds = ["VISIBILITY_TRANSFORM", "COLOR_TRANSFORM"];
    entry.steps().any(|step| {
        kinds.iter().any(|kind| step.is_type(kind)) && step.bits("conditions") & bits != 0
    })
}

fn time_slice(entry: &Node) -> Option<i64> {
    entry.steps().find(|step| step.is_type("DAYNIGHT_TRANSFORM"))?.value("timeslice").parse().ok()
}

/// All elements of that name in it, however deep, but none inside of another one.
pub(crate) fn gather<'a>(node: &'a Node, name: &str, found: &mut Vec<&'a Node>) {
    for one in &node.children {
        if one.name == name {
            found.push(one);
        } else {
            gather(one, name, found);
        }
    }
}

/// Whether what plays keeps an entry hidden for good. *state* None: nothing plays, and nothing is hidden by its bits.
/// *shade*: the colour of what holds it.
fn is_hidden(entry: &Node, shade: Option<[f64; 4]>, state: Option<&State>) -> bool {
    if state.is_some_and(|state| listens(entry, state.changing())) {
        return false;
    }
    let waits = |step: &Node| {
        let need = step.bits("conditions");
        need != 0 && state.is_some_and(|state| state.bits & need == 0)
    };
    entry.steps().any(|step| step.is_type("VISIBILITY_TRANSFORM") && waits(step))
        || shaded(shade, entry, state, false).is_some_and(|own| own[3] <= 0.0)
}

/// Whether an entry shows a damage that the object does not have.
fn shows_damage(entry: &Node) -> bool {
    Growth::of(entry).is_some_and(|growth| growth.at(0.0) <= 0.0)
}

fn is_switched_on(entry: &Node, name: &str) -> bool {
    entry.child(name).is_some_and(|own| own.text != "0")
}

/// The number of an effect or a lamp, and the runs of the sequence in which it is there.
type Shown = (usize, Vec<Run>);

/// The mesh of a prop, which of its levels that is (`mesh_levels`), and its materials.
type PropMesh = ((String, usize), Rc<Vec<Material>>);

/// The materials of the finest mesh of an entry, and what covers the simpler ones.
type Worn = (Rc<Vec<Material>>, Option<Rc<Covers>>);

/// The same without their glow by day.
fn dimmed((materials, covers): Worn) -> Worn {
    let more = covers.iter().flat_map(|own| &own.more);
    if materials.iter().chain(more).all(|own| own.surface.emissive.is_none()) {
        return (materials, covers);
    }
    let dims = |all: &[Material]| {
        let mut own = all.to_vec();
        own.iter_mut().for_each(|own| own.surface.dimmed = true);
        own
    };
    let covers =
        covers.map(|own| Rc::new(Covers { parts: own.parts.clone(), more: dims(&own.more) }));
    (Rc::new(dims(&materials)), covers)
}

fn is_of_effects(target: &str) -> bool {
    target.contains("/effects/") || target.contains("/lights/")
}

/// The place of *entry* in *parent*.
fn placed(parent: &Place, entry: &Node, raised: u32) -> Place {
    let mut place = *parent;
    place.then(entry.place(raised).0);
    place
}

impl<'a> Walk<'a> {
    fn new(
        cfg: &'a str,
        around: &'a Around<'a>,
        wish: &'a Wish<'a>,
        wish_raised: u32,
        game: &'a Game,
    ) -> Self {
        Self {
            whole: cfg,
            game,
            wish,
            wish_raised,
            around,
            placed: Vec::new(),
            walked: HashSet::new(),
            acting: None,
            files: HashMap::new(),
            props: HashMap::new(),
            fallback: 0,
            shows_all: false,
            handed: None,
            is_guess: false,
            was: (None, false),
            needs: Vec::new(),
            sails: None,
            mount: None,
            found: Parts::default(),
        }
    }
}

impl Walk<'_> {
    fn is_117(&self) -> bool {
        self.game.which == Which::Anno117
    }

    fn start(&mut self, cfg: &str) {
        (self.needs, self.found) = (Vec::new(), Parts::default());
        self.placed.clear();
        self.walked.clear();
        let cfg = self.game.loaded_cfg(cfg);
        self.hands(&cfg);
        let ground = Ground { height: self.wish.ground, ..Ground::default() };
        let (main, place) = (self.whole, self.around.place);
        let whole = |cfg: &str| Arc::new(Whole { cfg: cfg.into(), measured: (main.into(), place) });
        let shows_all = self.shows_all;
        // Only who asks for a ruin raises that bit. What is mounted on it has draw flags of its own (0x141ca65fe).
        let ruin = self.game.placed().map_or(0, |own| own.ruin);
        let is_ruin = self.wish_raised & ruin != 0;
        let flags = self.wish.play.flags;
        let above = Above {
            place,
            ground,
            whole: whole(main),
            shows_all,
            is_ruin,
            flags,
            ..Above::default()
        };
        self.walk(&cfg, &above, 0);
        let own = self.found.all.len();
        for (number, mount) in self.around.mounts.iter().enumerate() {
            self.mount = Some(number);
            let mut hung = mount.joint.as_ref().and_then(|name| self.joint_named(name, own));
            if let Some(hung) = &mut hung {
                (hung.parent, hung.scale) = (self.around.place, self.around.place.scale);
                hung.steps.push(mount.place);
            }
            if mount.joint.is_some() && hung.is_none() {
                self.found.missing.push(format!(
                    "{}: joint {}",
                    mount.label,
                    mount.joint.as_deref().unwrap_or("")
                ));
            }
            let Some(file) = self.game.pick(&mount.cfg) else {
                self.found.missing.push(mount.cfg.clone());
                continue;
            };
            // It goes with the object that it is put on, wherever that stands.
            let mut place = self.around.place;
            place.then(mount.place);
            // It is an object of its own, and stands on the ground at its own height.
            let ground = Ground { height: place.position[1], ..Ground::default() };
            let above = Above {
                place,
                ground,
                hung: hung.into_iter().collect(),
                whole: whole(&file),
                ..Above::default()
            };
            if file.ends_with(".prp") {
                let first = self.found.all.len();
                // Not of the object: its .cfg has no entry for this one.
                self.prop(&file, 0, &file, &above);
                self.found.all[first..].iter_mut().for_each(|own| own.prop.clone_from(&file));
                continue;
            }
            let file = self.game.loaded_cfg(&file);
            let handed = (self.handed, self.is_guess, self.was);
            let before = self.play_before().and_then(|own| self.begun(&file, self.was.0, &own));
            let now = self.begun(&file, self.handed, &self.wish.play);
            (self.handed, self.is_guess, self.was) = (now, false, (before, false));
            self.walk(&file, &above, 1);
            (self.handed, self.is_guess, self.was) = handed;
        }
        self.mount = None;
        if let Some(people) = self.around.people {
            self.people(people);
        }
    }

    /// What the object with the file *cfg* hands to its files: what it plays. A crowd of Anno 1800 often shows nothing
    /// itself, but its first looped sequence tells its people what to do (a wedding, a quarrel).
    ///
    /// Known is the number that was asked for, by the game's files or in the player bar, and in Anno 117 that which the
    /// files say an object opens with (`Play::preferred`). In Anno 1800 it is ours to show a building at work.
    fn hands(&mut self, cfg: &str) {
        let file = self.file(cfg);
        let handed =
            |play: &Play| file.as_ref().map_or((None, false), |file| self.handing(file, play));
        let was = self.play_before().map_or((None, false), |own| handed(&own));
        ((self.handed, self.is_guess), self.was) = (handed(&self.wish.play), was);
    }

    /// The same for that *play*, and whether it is a guess.
    fn handing(&self, file: &File, play: &Play) -> (Option<i64>, bool) {
        let is_117 = self.is_117();
        let plays = file.sequences.playing(play).and_then(|own| own.sequence);
        let is_said = |id: i64| {
            play.sequence == Some(id)
                || is_117 && play.preferred.iter().any(|own| own.contains(&id))
        };
        let is_guess = !plays.is_some_and(is_said);
        (plays.or_else(|| file.sequences.hands(play).filter(|_| !is_117)), is_guess)
    }

    /// What the object was asked to play before (`Turns::From`).
    fn play_before(&self) -> Option<Play> {
        match self.wish.play.turns? {
            Turns::From(sequence) => Some(Play { sequence, ..self.wish.play.clone() }),
            Turns::After(_) => None,
        }
    }

    /// What an object that an asset puts on this one plays, and hands to its own files: in Anno 1800 the same if it has
    /// it, else, and in Anno 117, what it opens with. It is no file of the object, so the rule of those
    /// (`Sequences::handed`) is not its. How the games start it is not read.
    fn begun(&mut self, cfg: &str, handed: Option<i64>, play: &Play) -> Option<i64> {
        let file = self.file(cfg)?;
        let sequences = &file.sequences;
        let is_there = |id: &i64| sequences.all.iter().any(|own| own.id == *id);
        let is_117 = self.is_117();
        let sequence = play.sequence.filter(|_| is_117);
        let play = Play { sequence, ..play.clone() };
        handed.filter(|own| !is_117 && is_there(own)).or_else(|| sequences.playing(&play)?.sequence)
    }

    /// Put the people of every file that was walked on it.
    fn people(&mut self, people: &People) {
        let state = self.around.state;
        // The building's own stand-in bits are not up on them.
        let fallback = std::mem::take(&mut self.fallback);
        let mut all = Vec::new();
        let placed = std::mem::take(&mut self.placed);
        for (cfg, owner, ground) in &placed {
            let asked = Asked { state, ground: ground - owner.position[1] };
            let found = people.on_at(cfg, owner.position, &asked, self.game);
            all.extend(
                found.into_iter().flat_map(|found| found.actors).map(|actor| (actor, cfg, *owner)),
            );
        }
        for (actor, cfg, owner) in all {
            let lot = (self.wish.random)();
            let out = (people.night(cfg, &placed[0].0, &actor, lot), people.reach(&actor, lot));
            self.person(actor, owner, out);
        }
        self.acting = None;
        self.fallback = fallback;
    }

    fn person(
        &mut self,
        actor: Actor,
        owner: Place,
        (night, reach): (Option<Night>, Option<Reach>),
    ) {
        let Some(asked) = actor.cfg.clone() else {
            return self.found.missing.push(format!("a look of {}", actor.guid));
        };
        let cfg = self.game.loaded_cfg(&asked);
        let mut place = owner;
        place.then(actor.place);
        let ground = Ground { height: place.position[1], ..Ground::default() };
        let whole = Arc::new(Whole { cfg: asked.clone(), measured: (asked, place) });
        let above = Above { place, ground, whole, ..Above::default() };
        let (script, played) = (actor.timeline.script(), actor.timeline.sequences());
        let main = actor.timeline.main_sequence();
        let first = self.found.all.len();
        let (own, hosts) = (script.clone(), None);
        self.acting =
            Some(Acting { main, played: played.clone(), script: own, hosts, first_effect: 0 });
        self.walk(&cfg, &above, 1);
        let parts = first..self.found.all.len();
        let mut hosts = HashMap::new();
        for index in parts.clone().filter(|&index| self.found.all[index].kind == Kind::Model) {
            let own = &self.found.all[index];
            hosts.entry((own.cfg.clone(), own.entry as u32)).or_insert(index);
        }
        // Which effects and lamps there are follows from the sequence.
        let (hidden, missing) = (self.found.hidden, self.found.missing.len());
        let (not_drawn, left_out) = (self.found.not_drawn.len(), self.found.left_out.len());
        let (first_effect, first_lamp) = (self.found.effects.len(), self.found.lamps.len());
        let (mut effects, mut lamps): (Vec<Shown>, Vec<Shown>) = Default::default();
        for (number, run) in script.runs.iter().enumerate() {
            if script.runs[..number].iter().any(|other| other.sequence == run.sequence) {
                continue;
            }
            let runs: Vec<Run> = script
                .runs
                .iter()
                .copied()
                .filter(|other| other.sequence == run.sequence)
                .collect();
            let (main, hosts) = (Some(run.sequence), Some(hosts.clone()));
            let (before, lit_before) = (self.found.effects.len(), self.found.lamps.len());
            let script = Script::default();
            self.acting =
                Some(Acting { main, played: played.clone(), script, hosts, first_effect: before });
            self.walk(&cfg, &above, 1);
            once(&mut self.found.effects, (first_effect, before), &mut effects, &runs);
            once(&mut self.found.lamps, (first_lamp, lit_before), &mut lamps, &runs);
        }
        for (_, runs) in effects.iter_mut().chain(&mut lamps) {
            runs.sort_by(|one, other| one.start.total_cmp(&other.start));
        }
        self.found.hidden = hidden;
        self.forgets_hidden(left_out);
        self.found.missing.truncate(missing);
        self.found.not_drawn.truncate(not_drawn);
        self.found.people.push(Person {
            actor,
            owner,
            parts,
            effects,
            lamps,
            script,
            night,
            reach,
        });
    }

    /// The first of the *count* parts of the object itself that has a joint of that name.
    fn joint_named(&self, name: &str, count: usize) -> Option<Hung> {
        let (host, model) = self.found.all[..count].iter().enumerate().find(|(_, part)| {
            let model = || rdm::read(&self.game.bytes(&part.mesh).ok()?, false).ok();
            part.kind == Kind::Model
                && model().is_some_and(|own| {
                    own.skeleton.iter().any(|one| one.name.trim_end_matches('\0') == name)
                })
        })?;
        let joint = Joint {
            model: model.entry as u32,
            hash: rdm::fnv1a(name.as_bytes()),
            number: 0,
            skeleton: 0,
        };
        Some(Hung {
            joint,
            host: Some(host),
            parent: Place::default(),
            scale: [1.0; 3],
            steps: Vec::new(),
        })
    }

    fn file(&mut self, cfg: &str) -> Option<Rc<File>> {
        if let Some(known) = self.files.get(cfg) {
            return known.clone();
        }
        let found = self.game.bytes(cfg).ok().map(|bytes| Rc::new(self.read(cfg, &bytes)));
        self.files.insert(cfg.into(), found.clone());
        found
    }

    fn read(&self, cfg: &str, bytes: &[u8]) -> File {
        let mut root = Node::read(&String::from_utf8_lossy(bytes));
        links::follow(&mut root, self.game.which);
        let (mut meshes, mut missing) = (HashMap::new(), Vec::new());
        for (section, kind, class) in
            [("models", "MODEL", Class::Model), ("clothes", "CLOTH", Class::Cloth)]
        {
            for (number, entry) in root.entries(section, kind).enumerate() {
                let named = entry.value("filename");
                if named.is_empty() {
                    continue;
                }
                let target = resolved(cfg, named);
                match mesh_levels::finest(self.game, &target) {
                    Some((mesh, level)) => {
                        let all = material::listed(&root, entry, class, cfg, self.game);
                        let own = level_materials::numbers(entry, level, all.len());
                        let beside = |at| {
                            at > level && self.game.has(&mesh_levels::beside(&mesh, level, at))
                        };
                        let covers = (class == Class::Model)
                            .then(|| Rc::new(Covers::new(entry, &all, &own, beside)));
                        let worn = (Rc::new(level_materials::chosen(&own, &all)), covers);
                        meshes.insert((class == Class::Cloth, number), ((mesh, level), worn));
                    }
                    None => missing.push(target),
                }
            }
        }
        let sequences = Sequences::read(&root);
        let beside = || self.game.bytes(&format!("{}.bfg", cfg.strip_suffix(".cfg")?)).ok();
        let crowd = beside()
            .filter(|_| self.is_117())
            .map_or(Some(Audience::default()), |raw| audience::read(&raw));
        if crowd.is_none() {
            missing.push(format!("{cfg}: its .bfg cannot be read"));
        }
        File {
            dark: RefCell::default(),
            lists: RefCell::default(),
            root,
            sequences,
            meshes,
            missing,
            crowd: crowd.unwrap_or_default(),
        }
    }

    /// The state in which the entries of a file are shown.
    fn state(
        &self,
        (cfg, file): (&str, &File),
        above: Option<&State>,
        depth: usize,
        play: &Play,
        (handed, is_guess): (Option<i64>, bool),
    ) -> Option<State> {
        let own = match handed.filter(|_| depth > 0) {
            _ if self.acting.is_some() => self
                .acting
                .as_ref()
                .and_then(|who| file.sequences.scripted(who.main, &who.script, play)),
            Some(handed) => {
                let own = file.sequences.handed(handed, play);
                let opens = || file.sequences.playing(&Play { sequence: None, ..play.clone() });
                if is_guess && own.as_ref().is_some_and(|own| own.is_idle) { opens() } else { own }
            }
            None => file.sequences.playing(play),
        };
        let own = match (own, above) {
            (own, None) => own,
            (own, Some(above)) => Some(own.unwrap_or_else(|| State::steady(0)).under(above)),
        };
        // An object of its own: the file that was asked for, and what an asset puts on it.
        let healthy = match depth {
            0 if self.acting.is_none() => {
                self.game.healthy().ok().and_then(|own| own.get(cfg).copied()).unwrap_or(0)
            }
            _ => 0,
        };
        if healthy != 0 {
            return Some(own.unwrap_or_else(|| State::steady(0)).under(&State::steady(healthy)));
        }
        self.standing_in(file, own)
    }

    /// With the bits that are up although nothing that plays raises them.
    fn standing_in(&self, file: &File, own: Option<State>) -> Option<State> {
        let bits =
            if self.fallback != 0 { self.fallback } else { self.standing(file, own.as_ref()) };
        if bits == 0 {
            return own;
        }
        Some(own.unwrap_or_else(|| State::steady(0)).under(&State::steady(bits)))
    }

    /// Anno 117: a file that shows none of its models waits for the game to raise a bit. The lowest that shows one is
    /// that of an intact building; the higher ones are its ruins.
    fn standing(&self, file: &File, state: Option<&State>) -> u32 {
        if !self.is_117() {
            return 0;
        }
        let Some(state) = state else {
            let mut found = Vec::new();
            holders(&file.root, &mut found);
            return lowest(&found.into_iter().map(Node::need).collect::<Vec<_>>());
        };
        let needs: Vec<u32> = file.entries("models", "MODEL").map(|own| own.1.need()).collect();
        if needs.iter().any(|need| *need == 0 || need & state.bits != 0) {
            0
        } else {
            lowest(&needs)
        }
    }

    fn walk(&mut self, cfg: &str, above: &Above, depth: usize) {
        let Some(file) = self.file(cfg).filter(|_| depth <= DEEPEST) else {
            self.found.missing.push(cfg.into());
            return;
        };
        self.found.missing.extend(file.missing.iter().cloned());
        self.found.tinted += file.crowd.tinted;
        if self.acting.is_none() && !above.is_effect {
            self.placed.push((cfg.into(), above.place, above.ground.height));
            let (place, ground) = (above.place, above.ground.height);
            self.found.standing.push(Standing { cfg: cfg.into(), place, depth, ground });
        }
        let lets = self.game.shaders().casters.allows(material::flags(&file.root));
        let dark =
            (!lets && !above.casts_none).then(|| Above { casts_none: true, ..above.clone() });
        let above = dark.as_ref().unwrap_or(above);
        let play = &self.wish.play;
        let state = self.state(
            (cfg, &file),
            above.state.as_ref(),
            depth,
            play,
            (self.handed, self.is_guess),
        );
        if self.acting.is_none() && self.walked.insert(cfg.into()) {
            let plays = state.as_ref().and_then(|own| own.sequence);
            self.found.timed.push(Timed { object: 0, cfg: cfg.into(), plays });
        }
        let play = self.play_before().filter(|_| self.acting.is_none());
        let before = play.map(|play| {
            let own = above.before.clone().unwrap_or_default();
            let state = self.state((cfg, &file), own.state.as_ref(), depth, &play, self.was);
            Before { state, ..own }
        });
        let (undrawn, hosts) = (HashSet::new(), HashMap::new());
        let mut here = Here { cfg, above, depth, state, before, undrawn, hosts };
        if !above.is_effect {
            self.models(&file, &mut here);
            self.decals(&file, &here);
        }
        if self.acting.as_ref().is_none_or(|who| who.hosts.is_some()) {
            self.effects(&file, &here, depth);
            self.lamps(&file, &here, depth);
        }
        if depth == DEEPEST {
            let more = [("files", "FILE"), ("propcontainers", "PROPCONTAINER")];
            if more.iter().any(|&(list, kind)| file.entries(list, kind).next().is_some()) {
                let why = format!("what is in {cfg}: too deep, the {DEEPEST}th in others");
                self.found.missing.push(why);
            }
            return;
        }
        for own in file.entries("files", "FILE") {
            self.child(own, &here, depth);
        }
        if !self.is_117() && !above.is_effect {
            for container in file.entries("propcontainers", "PROPCONTAINER") {
                self.container(container, &here, depth);
            }
        }
    }

    /// Whether an entry with these `VisibleFlags` belongs to another variant of the whole object.
    fn is_other(&self, flags: u32) -> bool {
        let own = || match self.wish.variant {
            0 => self.game.variant_of(self.whole),
            own => own,
        };
        self.is_117() && flags != 0 && flags & own() == 0
    }

    /// Name an entry that is left out.
    fn tells(&mut self, (number, entry): (usize, &Node), here: &Here, why: Unseen) {
        let name = ["name", "filename", "meshfilename"].map(|own| entry.value(own));
        self.found.left_out.push(LeftOut {
            kind: entry.value("configtype").into(),
            cfg: here.cfg.into(),
            entry: number,
            name: name.into_iter().find(|own| !own.is_empty()).unwrap_or_default().into(),
            why,
        });
    }

    /// The hidden ones from number *from* on do not count.
    fn forgets_hidden(&mut self, from: usize) {
        let mut own = self.found.left_out.split_off(from);
        own.retain(|own| !own.is_counted_as_hidden());
        self.found.left_out.append(&mut own);
    }

    fn is_left_out(&mut self, (number, entry): (usize, &Node), here: &Here) -> bool {
        let flags = entry.bits("visibleflags");
        let is_other = self.is_other(flags);
        let is_hidden = !self.shows_all && is_hidden(entry, here.above.shade, here.state.as_ref());
        if is_hidden {
            self.needs.push(entry.need());
        }
        if is_hidden || is_other {
            self.found.hidden += 1;
            let why = if is_other { Unseen::Other } else { Unseen::Waits };
            self.tells((number, entry), here, why);
        }
        is_hidden || is_other
    }

    /// Whether other sequences move the model, and none that plays does.
    fn is_put_away(&self, file: &File, model: usize, here: &Here) -> bool {
        match &self.acting {
            // Only the file of the person has what the person holds.
            Some(who) => here.depth == 1 && file.sequences.puts_away_for(model, &who.played),
            None => !self.shows_all && file.sequences.puts_away(model, here.state.as_ref()),
        }
    }

    fn models(&mut self, file: &File, here: &mut Here) {
        let models: Vec<(bool, usize, &Node)> =
            [(false, "models", "MODEL"), (true, "clothes", "CLOTH")]
                .into_iter()
                .flat_map(|(is_cloth, section, kind)| {
                    file.entries(section, kind)
                        .map(move |(number, entry)| (is_cloth, number, entry))
                })
                .filter(|(is_cloth, number, _)| file.meshes.contains_key(&(*is_cloth, *number)))
                .collect();
        let mesh = |is_cloth: bool, number: usize| &file.meshes[&(is_cloth, number)];
        // A second look of the same mesh for uneven ground.
        let is_second = |name: &str| {
            name.contains("_uneven") && {
                let even = name.replace("_uneven", "");
                file.meshes.values().any(|own| own.0.0 == even)
            }
        };
        let mut shown = Vec::new();
        for (is_cloth, number, entry) in models {
            let is_away = !is_cloth && self.is_put_away(file, number, here);
            let is_hidden = self.is_left_out((number, entry), here);
            if is_away && !is_hidden {
                self.found.hidden += 1;
                self.tells((number, entry), here, Unseen::PutAway);
            }
            // 0x141caaf31 to 0x141caaf58: only its GhostCollapse is drawn, which has dissolved at its end (ghost.fx).
            let is_fallen = here.above.is_ruin && !is_cloth && !is_on(entry, "ignoreruinstate");
            if is_fallen && !is_away && !is_hidden {
                self.found.hidden += 1;
                self.tells((number, entry), here, Unseen::Collapsed);
            }
            if !is_away && !is_hidden && !is_fallen {
                if !is_second(&mesh(is_cloth, number).0.0) {
                    shown.push((is_cloth, number, entry));
                }
            } else if !is_cloth {
                here.undrawn.insert(number as u32);
            }
        }
        // What hangs on a model that is not drawn is not drawn either.
        loop {
            let count = shown.len();
            shown.retain(|&(is_cloth, number, entry)| {
                let is_away = here.hangs_on_undrawn(entry);
                if is_away && !is_cloth {
                    here.undrawn.insert(number as u32);
                }
                if is_away {
                    self.found.hidden += 1;
                    self.tells((number, entry), here, Unseen::Hangs);
                }
                !is_away
            });
            if shown.len() == count {
                break;
            }
        }
        if let Some(hosts) = self.acting.as_ref().and_then(|who| who.hosts.as_ref()) {
            let own = hosts.iter().filter(|((cfg, _), _)| cfg == here.cfg);
            here.hosts = own.map(|((_, number), &index)| (*number, index)).collect();
            return;
        }
        let first = self.found.all.len();
        for (index, (_, number, _)) in
            shown.iter().enumerate().filter(|(_, (is_cloth, _, _))| !is_cloth)
        {
            here.hosts.insert(*number as u32, first + index);
        }
        for (is_cloth, number, entry) in shown {
            let kind = if is_cloth { Kind::Cloth } else { Kind::Model };
            let (place, follows) = self.stood(entry, kind, here);
            let above_ground = self.above_ground(entry, kind, here, &place, follows);
            let (mesh, worn) = mesh(is_cloth, number).clone();
            let mut below = here.below(entry, here.above, place);
            below.ground.carries |= follows;
            let sail = self.sail(below.flags);
            let furls = is_cloth.then(|| self.furls(sail, &below, &mesh.0)).flatten();
            if furls.is_none() && is_cloth && self.is_taken_in(sail, &mesh.0) {
                self.found.hidden += 1;
                self.tells((number, entry), here, Unseen::TakenIn);
                continue;
            }
            let sheet = is_cloth.then(|| {
                let raised = here.raised(entry);
                let stands = entry.place(raised).0;
                let own = Sheet::of(&file.root, entry, &stands, raised, self.game.which);
                let blows_itself =
                    own.is_let && sail.is_some_and(|(flags, bits)| flags & bits.own_wind != 0);
                Rc::new(Sheet { blows_itself, furls, ..own })
            });
            let (materials, covers) =
                match here.state.as_ref().is_some_and(|own| own.dims) && !is_cloth {
                    true => {
                        file.dark.borrow_mut().entry(number).or_insert_with(|| dimmed(worn)).clone()
                    }
                    false => worn,
                };
            self.add(kind, mesh, number, materials, here.cfg, below);
            let Some(own) = self.found.all.last_mut() else { continue };
            own.sheet = sheet;
            let more = covers.as_ref().and_then(|all| layers::sized(&all.more, own.place.scale));
            own.covers = match (covers, more) {
                (Some(all), Some(more)) => Some(Rc::new(Covers { more, ..(*all).clone() })),
                (covers, _) => covers,
            };
            own.above_ground = above_ground;
            if !is_cloth {
                own.sequence = here.state.as_ref().and_then(|state| state.sequence);
                own.places = file.crowd.places.get(number).cloned().unwrap_or_default();
            }
        }
    }

    fn add(
        &mut self,
        kind: Kind,
        (mesh, level): (String, usize),
        entry: usize,
        materials: Rc<Vec<Material>>,
        cfg: &str,
        own: Above,
    ) {
        if self.acting.as_ref().is_some_and(|who| who.hosts.is_some()) {
            return;
        }
        let materials = layers::sized(&materials, own.place.scale).map_or(materials, Rc::new);
        self.found.all.push(Part {
            kind,
            level: (!mesh.is_empty()).then_some(level),
            mesh,
            object: 0,
            cfg: cfg.into(),
            entry,
            container: None,
            prop: String::new(),
            sequence: None,
            place: own.place,
            extents: None,
            materials,
            covers: None,
            hung: own.hung,
            turns: own.turns,
            comes_and_goes: own.comes_and_goes,
            gates: own.gates,
            time_slices: own.time_slices,
            shade: own.shade,
            places: Rc::default(),
            is_held: own.is_held,
            above_ground: 0.0,
            sheet: None,
            goes_with_ground: own.ground.carries,
            casts: !own.casts_none,
            mount: self.mount,
        });
    }

    /// Those draw *flags* and what their bits mean; None: they say nothing of a sail.
    fn sail(&mut self, flags: u32) -> Option<(u32, sails_117::Bits)> {
        if flags == 0 {
            return None;
        }
        let of_game = match self.game.which {
            Which::Anno1800 => sails_1800::bits,
            Which::Anno117 => sails_117::Bits::read,
        };
        let read = || of_game(&Program::open(&self.game.exe()).ok()?);
        let bits = *self.sails.get_or_insert_with(read);
        if bits.is_none() && !self.found.missing.iter().any(|own| own == NO_SAILS) {
            self.found.missing.push(NO_SAILS.into());
        }
        bits.map(|bits| (flags, bits))
    }

    /// Whether that cloth is a sail that is taken in.
    fn is_taken_in(&self, sail: Option<(u32, sails_117::Bits)>, mesh: &str) -> bool {
        let read = || rdm::read(&self.game.bytes(mesh).ok()?, false).ok();
        sail.is_some_and(|(flags, bits)| {
            flags & bits.taken_in != 0 && read().is_some_and(|own| bits.has_line(&own))
        })
    }

    /// How that cloth is let out now, or taken in *after* so many seconds; None: neither, or NOT
    /// FOUND.
    fn furls(
        &mut self,
        sail: Option<(u32, sails_117::Bits)>,
        below: &Above,
        mesh: &str,
    ) -> Option<Furling> {
        let (after, bits) = match self.wish.play.turns? {
            Turns::After(after) => {
                let (flags, bits) = sail?;
                let after = (flags & bits.taken_in != 0).then_some(after);
                (after.is_some() || flags & bits.own_wind != 0).then_some((after, bits))?
            }
            Turns::From(_) => {
                let before = below.before.as_ref()?.flags;
                let (_, bits) = self.sail(before | below.flags)?;
                let [before, now] = [before, below.flags].map(|own| own & bits.taken_in != 0);
                (before != now).then_some((now.then_some(0.0), bits))?
            }
        };
        let ends = bits.line(&rdm::read(&self.game.bytes(mesh).ok()?, false).ok()?)?;
        let read = Program::open(&self.game.exe()).ok();
        let numbers = match self.game.which {
            Which::Anno1800 => furling_1800::numbers,
            Which::Anno117 => furling_117::numbers,
        };
        let own = read.and_then(|exe| Furling::new(ends, after, numbers(&exe)?));
        if own.is_none() && !self.found.missing.iter().any(|own| own == NO_FURLING) {
            self.found.missing.push(NO_FURLING.into());
        }
        own
    }

    /// The place of a MODEL, CLOTH or FILE entry (Kind::Prop stands for a FILE), and whether the ground decides its
    /// height. One on a joint is left where it is: the games ask for the ground below the joint in each picture.
    fn stood(&self, entry: &Node, kind: Kind, here: &Here) -> (Place, bool) {
        let (raised, ground, parent) = (here.raised(entry), here.above.ground, &here.above.place);
        let mut place = placed(parent, entry, raised);
        if here.joint(entry).is_some() {
            return (place, false);
        }
        let own = self.own_height(entry, raised);
        let mut follows = self.set_down(entry, raised, parent, &mut place, ground);
        let adapts = is_switched_on(entry, "adaptterrainheight");
        if self.is_117() {
            if kind == Kind::Cloth && ground.deforms {
                place.position[1] = ground.height + own.max(0.0);
                follows = true;
            } else if adapts
                || kind == Kind::Model && (is_switched_on(entry, DEFORMS) || ground.deforms)
            {
                place.position[1] = ground.height + ground.lift + own;
                follows = true;
            }
        } else if adapts && kind != Kind::Model {
            place.position[1] = ground.height + place.position[1] - parent.position[1];
            follows = true;
        }
        (place, follows)
    }

    /// How far the rule of its vertices lowers a part.
    fn above_ground(
        &self,
        entry: &Node,
        kind: Kind,
        here: &Here,
        place: &Place,
        follows: bool,
    ) -> f64 {
        let above = place.position[1] - here.above.ground.height;
        match kind {
            Kind::Cloth => {
                // It hangs from the ground by its own height alone.
                let own = self.own_height(entry, here.raised(entry));
                above - if self.is_117() { own.max(0.0) } else { own }
            }
            _ if follows && self.is_117() => 0.0,
            _ => above,
        }
    }

    /// Run the step that sets an entry on the ground; the steps behind it add to that height.
    fn set_down(
        &self,
        entry: &Node,
        raised: u32,
        parent: &Place,
        place: &mut Place,
        ground: Ground,
    ) -> bool {
        let is_117 = self.is_117();
        let step = entry.grounded(raised, |step| match is_117 {
            true if step.is_type(FOLLOWED) => step.number(HEIGHT),
            false if step.is_type(GROUND) && step.bits("flags") & ON_GROUND != 0 => Some(0.0),
            _ => None,
        });
        let Some((before, height)) = step else { return false };
        if !is_117 && self.game.is_on_slot(self.whole) {
            // The height of its file stands for the ground there. What holds it may have been moved already.
            place.position[1] += if ground.carries { 0.0 } else { ground.height };
            return true;
        }
        let mut stood = *parent;
        stood.then(before);
        // Only Anno 117 counts the heights of the files above it.
        let lift = if is_117 { ground.lift } else { 0.0 };
        place.position[1] += ground.height + lift + height - stood.position[1];
        true
    }

    fn own_height(&self, entry: &Node, raised: u32) -> f64 {
        if self.is_117() {
            return links::measured_height(entry);
        }
        let (place, joint) = entry.place(raised);
        if joint.is_some() { 0.0 } else { place.position[1] }
    }

    fn decals(&mut self, file: &File, here: &Here) {
        for (number, entry) in file.entries("decals", "DECAL") {
            if self.is_left_out((number, entry), here) || here.hangs_on_undrawn(entry) {
                continue;
            }
            let kind = entry.child("type").map_or("terrain".into(), |own| own.text.to_lowercase());
            let details =
                is_on(entry, "hasdetails") && !is_on(entry, "detailmeshempty") && kind == "terrain";
            let detail =
                self.game.shaders().detail(here.cfg, number).filter(|_| details && !self.is_117());
            if let Some(prop) = detail {
                // It grows on the ground, and has nothing of the decal's size.
                let mut own = entry.place(0).0;
                own.position[1] = 0.0;
                let mut place = here.above.place;
                place.then(own);
                place.position[1] += here.above.ground.height - here.above.place.position[1];
                let mut below =
                    Above { place, hung: with_step(&here.above.hung, own), ..here.above.clone() };
                below.ground.carries = true;
                self.prop(&prop, number, here.cfg, &below);
            }
            if kind == "projected" && !self.is_117() {
                self.found.not_drawn.push(format!("decal {number} of {}: {THROWN}", here.cfg));
                continue;
            }
            let Some(mut material) = material::of_decal(entry, here.cfg, self.game) else {
                continue;
            };
            if kind == "terrain-baked" && material.opacity == 0.0 && !self.is_117() {
                self.found.not_drawn.push(format!("decal {number} of {}: {RELIEF}", here.cfg));
            }
            let is_ground = matches!(kind.as_str(), "terrain" | "terrain-baked");
            let written = material.origin.written;
            let flags = material::flags(&file.root);
            material.origin = Origin { flags, is_ground, written, ..Origin::default() };
            // Without a size the games take one of their own (0x141c9ea63, 0x14a4d8b67); no shipped file needs it.
            let [Some(x), Some(y), Some(z)] =
                ["x", "y", "z"].map(|axis| entry.number(&format!("extents.{axis}")))
            else {
                self.found.missing.push(format!("the size of decal {number} of {}", here.cfg));
                continue;
            };
            let extents = [x, y, z].map(f64::abs);
            let mut own = entry.place(here.raised(entry)).0;
            own.scale = extents;
            if is_ground {
                own.position[1] = 0.0;
            }
            let mut place = here.above.place;
            place.then(own);
            if is_ground {
                place.position[1] = here.above.ground.height;
            }
            let below = here.below(entry, here.above, place);
            // Its own joint is no part of the twin yet: it stays where the file has it.
            let mut below = Above { hung: with_step(&here.above.hung, own), ..below };
            below.ground.carries |= is_ground;
            if kind == "vehicle" {
                below.shade = None; // 0x141c9d98d of Anno 1800, 0x14232a2da of Anno 117
            } else if here.above.is_ruin {
                match self.game.ruin_dims() {
                    Ok(own) => {
                        let [red, green, blue, alpha] = below.shade.unwrap_or([1.0; 4]);
                        below.shade = Some([red * own, green * own, blue * own, alpha]);
                    }
                    Err(why) => self.found.missing.push(why.into()),
                }
            }
            self.add(
                Kind::Decal,
                Default::default(),
                number,
                Rc::new(vec![material]),
                here.cfg,
                below,
            );
            if let Some(last) = self.found.all.last_mut().filter(|own| own.kind == Kind::Decal) {
                last.extents = Some(extents);
            }
        }
    }

    /// The file or prop that *entry* names, unless it is an effect or a light, which have no mesh.
    fn target(&self, entry: &Node, cfg: &str) -> Option<String> {
        let named = Some(entry.value("filename")).filter(|named| !named.is_empty())?;
        let target = resolved(cfg, named);
        (!target.ends_with(".rdp") && !is_of_effects(&target)).then_some(target)
    }

    /// The file of effects or lights that *entry* names. Whether it is shown says nothing of the object.
    fn effect_file(&mut self, (number, entry): (usize, &Node), here: &Here, depth: usize) {
        let named = Some(entry.value("filename")).filter(|named| !named.is_empty());
        let target = named.map(|named| resolved(here.cfg, named));
        let is_wanted = |target: &String| {
            target.ends_with(".cfg") && (here.above.is_effect || is_of_effects(target))
        };
        let Some(target) = target.filter(is_wanted) else { return };
        let (hidden, needs) = (self.found.hidden, self.needs.len());
        let left_out = self.found.left_out.len();
        self.child_file(&target, (number, entry), here, depth, true);
        self.found.hidden = hidden;
        self.forgets_hidden(left_out);
        self.needs.truncate(needs);
    }

    /// The state in which the effects of a file run. Those of an object that moves nothing follow its first looped
    /// sequence.
    fn effect_state(&self, file: &File, here: &Here, depth: usize) -> Option<State> {
        let handed = if depth == 0 { file.sequences.hands(&self.wish.play) } else { None };
        let Some(handed) = handed else { return here.state.clone() };
        let own = file.sequences.handed(handed, &self.wish.play);
        self.standing_in(file, own)
    }

    fn effects(&mut self, file: &File, here: &Here, depth: usize) {
        let state = self.effect_state(file, here, depth);
        for (index, entry) in file.entries("particles", "PARTICLE") {
            let flags = entry.bits("visibleflags");
            if self.is_other(flags) {
                continue;
            }
            let size = Growth::of(entry).map_or(1.0, |growth| growth.at(0.0));
            let joint = here.joint(entry);
            // Its own model has to be drawn; `Hung::host` of a file above it can be None.
            let is_loose = joint.is_some_and(|joint| !here.hosts.contains_key(&joint.model));
            let shade = here.above.shade;
            let (look, run, own_gate) = emitter::read(
                (index, entry),
                shade,
                state.as_ref(),
                &file.sequences,
                self.game.unsaid(),
            );
            let is_there = size > 0.0 && !is_loose;
            let is_seen = is_there && look.tint[3] > 0.0;
            let Some(run) = run.filter(|_| is_seen) else {
                self.found.quiet += 1;
                self.tells((index, entry), here, Unseen::Off);
                // What a colour hides can be seen while another state is up.
                let changes =
                    |step: &Node| step.is_type("COLOR_TRANSFORM") && step.bits("conditions") != 0;
                let comes = is_seen || is_there && entry.steps().any(changes);
                self.found.waiting += usize::from(comes);
                continue;
            };
            let mut place = self.stood(entry, Kind::Prop, here).0;
            place.scale = place.scale.map(|scale| scale * size);
            let mut hung = here.above.hung.clone();
            hang(&mut hung, entry, here.raised(entry), &here.above.place, &here.hosts);
            if let Some(last) = hung.last_mut() {
                last.steps.push(Place { scale: [size; 3], ..Place::default() });
            }
            let gates = here.above.gates.iter().cloned().map(Gate::colorless);
            let gates = gates.chain(own_gate).collect();
            let turns = here.below(entry, here.above, place).turns;
            let named = emitter::named(entry);
            let own = Emitter {
                file: named,
                cfg: here.cfg.into(),
                entry: index,
                place,
                hung,
                look,
                run,
                gates,
                turns,
            };
            // The same file twice at one place is seen once.
            let first = self.acting.as_ref().map_or(0, |who| who.first_effect);
            if !self.found.effects[first..].contains(&own) {
                self.found.effects.push(own);
            }
        }
    }

    fn lamps(&mut self, file: &File, here: &Here, depth: usize) {
        let state = self.effect_state(file, here, depth);
        for (index, entry) in file.entries("lights", "LIGHT") {
            let flags = entry.bits("visibleflags");
            let is_other = self.is_other(flags);
            let is_away =
                !self.shows_all && is_hidden(entry, here.above.shade, here.state.as_ref());
            let is_loose =
                here.joint(entry).is_some_and(|joint| !here.hosts.contains_key(&joint.model));
            if is_other || is_away || is_loose || shows_damage(entry) {
                continue;
            }
            let unsaid = self.game.unsaid_of_lamps();
            let Some(own) = lamps::read(entry, here.above.shade, state.as_ref(), unsaid) else {
                self.found.unread_lamps += 1;
                self.tells((index, entry), here, Unseen::Unread);
                continue;
            };
            let place = self.stood(entry, Kind::Prop, here).0;
            let mut hung = here.above.hung.clone();
            hang(&mut hung, entry, here.raised(entry), &here.above.place, &here.hosts);
            let gates = here.above.gates.iter().cloned().chain(own.gates).collect();
            let turns = here.below(entry, here.above, place).turns;
            self.found.lamps.push(Lamp {
                cfg: here.cfg.into(),
                entry: index,
                place,
                hung,
                gates,
                turns,
                ..own
            });
        }
    }

    fn child(&mut self, (number, entry): (usize, &Node), here: &Here, depth: usize) {
        match self.target(entry, here.cfg).filter(|_| !here.above.is_effect) {
            Some(target) => self.child_file(&target, (number, entry), here, depth, false),
            None => self.effect_file((number, entry), here, depth),
        }
    }

    fn child_file(
        &mut self,
        target: &str,
        (number, entry): (usize, &Node),
        here: &Here,
        depth: usize,
        is_effect: bool,
    ) {
        if self.is_left_out((number, entry), here)
            || here.hangs_on_undrawn(entry)
            || shows_damage(entry)
        {
            return;
        }
        let (place, follows) = self.stood(entry, Kind::Prop, here);
        let mut below = here.below(entry, here.above, place);
        below.ground.carries |= follows;
        below.ground.lift += self.own_height(entry, here.raised(entry));
        below.ground.deforms |= is_switched_on(entry, DEFORMS);
        below.is_effect = is_effect;
        self.named(target, (None, number), here, below, depth);
    }

    /// *stands*: the number of its container and its own.
    fn named(
        &mut self,
        target: &str,
        stands: (Option<usize>, usize),
        here: &Here,
        mut below: Above,
        depth: usize,
    ) {
        let first = self.found.all.len();
        match self.game.pick(target) {
            Some(path) if path.ends_with(".cfg") => {
                below.state.clone_from(&here.state);
                below.is_held = true;
                self.walk(&self.game.loaded_cfg(&path), &below, depth + 1);
            }
            Some(path) if path.ends_with(".prp") => {
                self.prop(&path, stands.1, here.cfg, &below);
                self.found.all[first..].iter_mut().for_each(|own| {
                    own.container = stands.0;
                    own.prop.clone_from(&path);
                });
            }
            Some(path) if path.ends_with(".rdm") => {
                let mesh = (path.clone(), mesh_levels::level(target, &path));
                self.add(Kind::Prop, mesh, stands.1, Rc::default(), here.cfg, below);
                self.found.all[first..].iter_mut().for_each(|own| own.container = stands.0);
            }
            _ => self.found.missing.push(target.into()),
        }
    }

    /// Anno 1800: props that stand in a frame of their own.
    fn container(&mut self, (own, container): (usize, &Node), here: &Here, depth: usize) {
        if here.above.is_ruin {
            // 0x141cbd122: the colour of all of its props is 0, and their alpha.
            self.found.hidden += 1;
            self.tells((own, container), here, Unseen::Collapsed);
            return;
        }
        let props: Vec<&Node> = container.entries("props", "PROP").collect();
        let is_varied = !matches!(
            container.value("variationenabled").to_lowercase().as_str(),
            "" | "0" | "false" | "no"
        );
        let picked = if is_varied { self.picked(container, props.len()) } else { None };
        let raised = here.raised(container);
        let mut frame = placed(&here.above.place, container, raised);
        let follows =
            self.set_down(container, raised, &here.above.place, &mut frame, here.above.ground);
        let mut outer = here.below(container, here.above, frame);
        outer.ground.carries |= follows;
        for (number, entry) in props.into_iter().enumerate() {
            if is_varied && picked != Some(number) {
                self.tells((number, entry), here, Unseen::NotRolled);
                continue;
            }
            let Some(target) = self.target(entry, here.cfg) else { continue };
            if self.is_left_out((own, container), here)
                || self.is_left_out((number, entry), here)
                || [container, entry]
                    .iter()
                    .any(|one| here.hangs_on_undrawn(one) || shows_damage(one))
            {
                continue;
            }
            let raised = here.raised(entry);
            let mut place = placed(&frame, entry, raised);
            let is_hung = here.joint(container).is_some() || here.joint(entry).is_some();
            let follows = !is_hung && entry.bits("flags") & ON_GROUND != 0;
            if follows {
                place.position[1] = here.above.ground.height + self.own_height(entry, raised);
            }
            let mut below = here.below(entry, &outer, place);
            below.ground.carries |= follows;
            self.named(&target, (Some(own), number), here, below, depth);
        }
    }

    /// Which of its props a container shows. One number decides both: its remainder against the chance, then by the
    /// number of props.
    fn picked(&self, container: &Node, count: usize) -> Option<usize> {
        let (percent, without) = self.game.shaders().chance?;
        let chance = container.value("variationprobability").parse().unwrap_or(without);
        let roll = (self.wish.random)();
        (count > 0 && roll.checked_rem(percent)? < chance).then(|| roll as usize % count)
    }

    fn prop(&mut self, path: &str, number: usize, cfg: &str, own: &Above) {
        if !self.props.contains_key(path) {
            let found =
                self.game.bytes(path).map_or(Vec::new(), |bytes| self.meshes_of(path, &bytes));
            if found.is_empty() {
                self.found.missing.push(path.into());
            }
            self.props.insert(path.into(), Rc::new(found));
        }
        for (mesh, materials) in self.props[path].clone().iter() {
            self.add(Kind::Prop, mesh.clone(), number, materials.clone(), cfg, own.clone());
        }
    }

    fn meshes_of(&mut self, path: &str, bytes: &[u8]) -> Vec<PropMesh> {
        let root = Node::read(&String::from_utf8_lossy(bytes));
        let (mut props, mut found) = (Vec::new(), Vec::new());
        gather(&root, "prop", &mut props);
        for prop in props {
            let materials = Rc::new(material::of_prop(prop, path, self.game));
            for mesh in prop.children.iter().filter(|one| one.name == "meshfilename") {
                let target = resolved(path, &mesh.text);
                match mesh_levels::finest(self.game, &target) {
                    Some(mesh) => found.push((mesh, materials.clone())),
                    None => self.found.missing.push(target),
                }
            }
        }
        found
    }
}

/// Anno 117: a file entry with it makes everything in it follow the ground.
const DEFORMS: &str = "deformtoterrainheight";

fn is_on(entry: &Node, name: &str) -> bool {
    !matches!(entry.value(name), "" | "0")
}

/// Every element that has steps.
fn holders<'a>(node: &'a Node, found: &mut Vec<&'a Node>) {
    if node.child("transformer").is_some() {
        found.push(node);
    }
    node.children.iter().for_each(|one| holders(one, found));
}

/// Anno 1800: what the light of the game draws onto all that lies there, with the pictures decal_atlas_01 (0x141e44a90),
/// not with that of the material. Two shipped files have one, birdscat.cfg and wreckage_01.cfg.
const THROWN: &str = "a projected picture: the game's light draws it, from an atlas of its own";
/// Anno 1800: the colour of a painted picture is not there, but its normals are painted into the ground, and its ice and snow
/// (terrain_baking.fx psBakeDecal).
const RELIEF: &str = "no colour, only relief that the game paints into the ground";

#[cfg(test)]
mod tests {
    use super::*;

    /// Every object of both games that has something put on it: when it stands somewhere else, turned,
    /// all of it goes along, and what hangs on a joint keeps its place there. `Place::then` stretches after it
    /// turned, so what is stretched along one axis alone can only be near; those are counted.
    #[test]
    #[ignore = "needs the installed games"]
    fn what_is_put_on_an_object_goes_with_it() {
        let turn = [0.0, 0.6, 0.0, 0.8];
        let at = Place { position: [40.0, 0.0, -25.0], rotation: turn, ..Place::default() };
        for game in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(game.as_ref()).unwrap();
            let mounts = crate::mounts::Mounts::read(&game).unwrap();
            let mut files: Vec<_> = game.names().filter(|own| own.ends_with(".cfg")).collect();
            files.sort_unstable();
            let (mut objects, mut put_on, mut on_joints, mut stretched) = (0, 0, 0, 0);
            let mut largest = [0.0_f64; 2];
            for cfg in files {
                let mounted = mounts.on(cfg, None, &game).all;
                if mounted.is_empty() {
                    continue;
                }
                let stands = |place| {
                    let wish =
                        Wish { play: Play::default(), variant: 0, ground: 0.0, random: &|| 0 };
                    whole(
                        cfg,
                        &Around { mounts: &mounted, place, ..Around::default() },
                        &wish,
                        &game,
                    )
                };
                let (alone, moved) = (stands(Place::default()), stands(at));
                let all = |own: &Parts| -> Vec<(Place, Vec<Hung>)> {
                    let parts = own.all.iter().map(|own| (own.place, own.hung.clone()));
                    let effects = own.effects.iter().map(|own| (own.place, own.hung.clone()));
                    let lamps = own.lamps.iter().map(|own| (own.place, own.hung.clone()));
                    parts.chain(effects).chain(lamps).collect()
                };
                let (alone, moved) = (all(&alone), all(&moved));
                assert_eq!(alone.len(), moved.len(), "{cfg}");
                let mut same = |was: Place, is: Place, is_stretched: bool| {
                    let mut wanted = at;
                    wanted.then(was);
                    let pairs = wanted.matrix().into_iter().zip(is.matrix());
                    let off = pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                    assert!(is_stretched || off < 1e-9, "{cfg}: {off}, {was:?} became {is:?}");
                    largest[usize::from(is_stretched)] =
                        largest[usize::from(is_stretched)].max(off);
                };
                for ((was, hung_was), (is, hung_is)) in alone.iter().zip(&moved) {
                    let uneven = |own: [f64; 3]| own.iter().any(|one| (one - own[0]).abs() > 1e-9);
                    let mut steps = hung_was.iter().flat_map(|own| &own.steps);
                    let is_stretched = uneven(was.scale) || steps.any(|own| uneven(own.scale));
                    stretched += usize::from(is_stretched);
                    same(*was, *is, is_stretched);
                    assert_eq!(hung_was.len(), hung_is.len(), "{cfg}");
                    hung_was
                        .iter()
                        .zip(hung_is)
                        .for_each(|(a, b)| same(a.parent, b.parent, is_stretched));
                }
                objects += 1;
                put_on += mounted.len();
                on_joints += mounted.iter().filter(|own| own.joint.is_some()).count();
            }
            println!(
                "{:?}: {objects} objects, {put_on} put on, {on_joints} on joints, {stretched} parts \
                 stretched, off by {largest:?} at most",
                game.which
            );
            assert!(objects > 0);
        }
    }

    /// Reads the installed Anno 1800: ground pictures that are not drawn are told, one line for each.
    #[test]
    #[ignore = "needs the installed game"]
    fn ground_pictures_that_are_not_drawn_are_told() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let decals = "data/graphics/landscape/terrain/decals";
        let arctic = "data/dlc03/graphics/landscape/terrain/decals";
        for (cfg, seen, why) in [
            ("data/graphics/particles/decals/bird_scat/birdscat.cfg".to_string(), 0, THROWN),
            ("data/graphics/quest/objects/wreckage/wreckage_01.cfg".to_string(), 0, THROWN),
            (format!("{arctic}/arctic_ground_norm/arctic_ground_norm_01.cfg"), 1, RELIEF),
            (format!("{decals}/gras/gras_decal_02_colony01.cfg"), 1, ""),
        ] {
            let wish = Wish { play: Play::default(), variant: 0, ground: 0.0, random: &|| 0 };
            let found = parts(&cfg, &wish, &game);
            assert_eq!(
                found.all.iter().filter(|own| own.kind == Kind::Decal).count(),
                seen,
                "{cfg}"
            );
            assert_eq!(found.missing, Vec::<String>::new(), "{cfg}");
            assert_eq!(found.not_drawn.len(), usize::from(!why.is_empty()), "{cfg}");
            assert!(found.not_drawn.iter().all(|own| own.ends_with(why)), "{cfg}");
        }
    }

    /// Reads the installed Anno 1800: an effect of a file that its holder makes larger is larger by as much, and so it
    /// counts from far away (`effect_afar`).
    #[test]
    #[ignore = "needs the installed game"]
    fn the_scale_of_a_holder_makes_its_effects_larger() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let folder = "data/graphics/buildings/3rd_party";
        let held = format!("{folder}/3rd_party_04_kontor/3rd_party_04_brazier_01.cfg");
        let scales = |cfg: &str| -> Vec<(usize, f64)> {
            let wish = Wish { play: Play::default(), variant: 0, ground: 0.0, random: &|| 0 };
            let found = parts(cfg, &wish, &game).effects.into_iter();
            found.filter(|own| own.cfg == held).map(|own| (own.entry, own.place.scale[0])).collect()
        };
        let (alone, inside) = (
            scales(&held),
            scales(&format!("{folder}/3rd_party_03_kontor/3rd_party_03_kontor.cfg")),
        );
        assert!(!alone.is_empty() && !inside.is_empty(), "{alone:?} {inside:?}");
        for (entry, scale) in &inside {
            let own = alone.iter().find(|own| own.0 == *entry).unwrap().1;
            println!("{entry}: {own} alone, {scale} inside");
            assert!((scale / own - 3.5).abs() < 1e-4, "{own} {scale}");
        }
    }

    /// Of a container that shows one of its props, those that the dice left out are told, and nothing else
    /// changes in the counts.
    #[test]
    #[ignore = "needs the installed game"]
    fn props_that_the_dice_left_out_are_told() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let varies = |own: &&str| {
            let text = own.ends_with(".cfg").then(|| game.bytes(own).unwrap_or_default());
            text.is_some_and(|text| String::from_utf8_lossy(&text).contains("<VariationEnabled>1<"))
        };
        let mut most = 0;
        for cfg in game.names().filter(varies).take(4) {
            let told = [0_u32, 1, 2, 99].map(|roll| {
                let random = || roll;
                let wish = Wish { play: Play::default(), variant: 0, ground: 0.0, random: &random };
                let found = parts(cfg, &wish, &game);
                let is_told = |own: &&LeftOut| own.why == Unseen::NotRolled;
                let told = found.left_out.iter().filter(is_told).count();
                let counted = found.hidden + found.quiet + found.unread_lamps;
                assert_eq!(found.left_out.len() - told, counted);
                told
            });
            println!("ROLLED {cfg}: {told:?} props left out");
            most = most.max(told[0]);
        }
        assert!(most > 0);
    }

    /// Reads the installed Anno 1800: the ball is gone when it hits, and its explosion is there.
    #[test]
    #[ignore]
    fn a_shot_that_hits_is_its_explosion() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 1800";
        let game = Game::open(std::path::Path::new(folder)).unwrap();
        let cfg = "data/graphics/effects/military/projectiles/projectile_howitzer_01.cfg";
        for (sequence, balls, effects) in [(None, 1, 1), (Some(2403), 0, 4), (Some(2400), 0, 4)] {
            let play = Play { sequence, ..Play::default() };
            let found = parts(cfg, &Wish { play, variant: 0, ground: 0.0, random: &|| 0 }, &game);
            // Those that belong to no sequence run from the shot on.
            let begun =
                found.effects.iter().filter(|own| matches!(own.run, emitter::Run::Windows { .. }));
            assert_eq!((found.all.len(), begun.count()), (balls, effects), "{sequence:?}");
        }
    }

    /// Reads the installed games: a prop is found again by the numbers that its part says.
    #[test]
    #[ignore]
    fn a_prop_says_where_it_stands() {
        let steam = std::path::Path::new("C:/Program Files (x86)/Steam/steamapps/common");
        for (name, cfg) in [
            (
                "Anno 1800",
                "data/cdlc16/graphics/buildings/residence/residence_tier05_01/residence_tier05_01.cfg",
            ),
            (
                "Anno 117 - Pax Romana",
                "data/base/graphics/roman/buildings/public/theatre/theatre_01.cfg",
            ),
        ] {
            let game = Game::open(&steam.join(name)).unwrap();
            let wish = Wish { play: Play::default(), variant: 0, ground: 0.0, random: &|| 0 };
            let found = parts(cfg, &wish, &game);
            let (mut contained, mut others) = (0, 0);
            for own in found.all.iter().filter(|own| own.kind == Kind::Prop) {
                let root = Node::read(&String::from_utf8_lossy(&game.bytes(&own.cfg).unwrap()));
                let entry = match own.container {
                    Some(at) => {
                        contained += 1;
                        let container =
                            root.entries("propcontainers", "PROPCONTAINER").nth(at).unwrap();
                        container.entries("props", "PROP").nth(own.entry)
                    }
                    None => {
                        others += 1;
                        root.entries("files", "FILE").nth(own.entry)
                    }
                };
                let target = game.pick(&resolved(&own.cfg, entry.unwrap().value("filename")));
                assert_eq!(
                    target.as_ref(),
                    Some(if own.prop.is_empty() { &own.mesh } else { &own.prop })
                );
            }
            println!("{name}: {contained} props in containers, {others} of files");
        }
    }

    /// A cart of each game goes from one point to another and back, with what it pulls behind it.
    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn a_cart_goes_where_it_is_sent() {
        use crate::mounts::Mounts;
        use crate::people::{Step, Timeline};
        for game in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(game.as_ref()).unwrap();
            let name = match game.which {
                Which::Anno1800 => "/economy_market_horse_carriage_01.cfg",
                Which::Anno117 => "/roman_oxen_cart_front_01.cfg",
            };
            let cfg = game.names().find(|own| own.ends_with(name)).unwrap().to_owned();
            let text = game.bytes(&cfg).unwrap();
            let sequences = Sequences::read(&Node::read(&String::from_utf8_lossy(&text)));
            let ids: Vec<i64> = sequences.all.iter().map(|own| own.id).collect();
            println!("{:?}: {cfg} plays {ids:?}", game.which);
            let (full, empty) = (ids[0], *ids.last().unwrap());
            let there = [12.0, 0.0, 5.0];
            let goes = |to, sequence| Step::Goes { to, speed: 2.0, sequence: Some(sequence) };
            let steps = [
                goes(there, full),
                Step::Stands { seconds: 3.0, sequence: Some(empty) },
                goes([0.0; 3], empty),
            ];
            let way = Timeline::of_steps([0.0; 3], 0.0, &steps).unwrap();
            let pulled = Mounts::read(&game).unwrap().pulled(&cfg, &game);
            println!("  pulls {:?} {:?}", pulled.all, pulled.notes);
            let mut all = vec![(Actor::going(cfg.clone(), way.clone()), Place::default())];
            for own in &pulled.all {
                let [x, _, z] = own.place.position;
                let actor = Actor::going(own.cfg.clone(), way.clone().behind([x, z]));
                all.push((actor, Place::default()));
            }
            let wish = Wish { play: Play::default(), variant: 0, ground: 0.0, random: &|| 0 };
            let found = walkers(&all, &wish, &game);
            assert!(found.missing.is_empty(), "{:?}", found.missing);
            assert_eq!(found.people.len(), all.len());
            for (own, (_, _)) in found.people.iter().zip(&all) {
                let models = own.parts.clone().filter(|at| found.all[*at].kind == Kind::Model);
                let (models, runs) = (models.count(), &own.script.runs);
                println!(
                    "  {:?}: {models} models, {} effects, {} lamps, {runs:?}",
                    own.actor.cfg,
                    own.effects.len(),
                    own.lamps.len()
                );
                assert!(models > 0);
            }
            // 13 m at 2 m a second.
            let cart = &found.people[0].actor.timeline;
            let near = |seconds: f64, at: [f64; 3]| {
                let own = cart.place(seconds).position;
                (0..3).all(|axis| (own[axis] - at[axis]).abs() < 3e-3)
            };
            assert!(near(0.0, [0.0; 3]) && near(6.5, there) && near(9.0, there));
            assert!(near(15.999, [0.0; 3]) && near(22.5, there));
            let plays = [3.0, 8.0, 12.0].map(|own| cart.clip(own).0);
            assert_eq!(plays, [full, empty, empty].map(Some));
            // Joined with something else its parts are found where they went.
            let base = parts(&cfg, &wish, &game);
            let (before, own) = (base.all.len(), found.people[0].parts.clone());
            let both = together(vec![base, found]);
            assert_eq!(both.people[0].parts, own.start + before..own.end + before);
        }
    }
}
