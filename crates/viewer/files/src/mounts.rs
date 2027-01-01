//! What an asset puts on its object from outside of the .cfg: in Anno 1800 turrets, the flag of war, the storeys of
//! skyscrapers and the quay under a building, in Anno 117 the pieces of the modular ships, the crowds of the race track, soldiers and the gates of
//! walls, in both what a vehicle pulls. Nearly all of them stand on dummies of the .ifo beside a .cfg.
//!
//! The twin of app/turret_mounts.py and of `full_house` in app/audience_117.py, which name the code of the games;
//! ships.rs has the ships. `parts::with_mounts` places them.
use std::collections::HashMap;

use crate::assets::{self, Reading, Wanted};
use crate::catalogue;
use crate::cfg::{Node, Place, resolved, unit};
use crate::elements_117::{self, Crew};
use crate::floors_1800::{self, Stack};
use crate::game::{Game, Which};
use crate::inherited::{self, Assets};
use crate::parts::gather;
use crate::quay_1800::Quays;
use crate::ships::{Ships, down};
use crate::trailers::{self, Trailer};
use crate::troops_117::Troops;
use crate::{turrets_1800, war_flag_1800};

/// The dummies of a ship that turrets stand on have this name and a number.
const TURRET: &str = "turret";

#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    /// A .cfg, or the .prp of a prop.
    pub cfg: String,
    /// Where it stands on its object.
    pub place: Place,
    /// The joint of the object that it follows.
    pub joint: Option<String>,
    /// What it is and where it hangs, for a report.
    pub label: String,
}

#[derive(Clone, Debug, Default)]
pub struct Mounted {
    pub all: Vec<Mount>,
    /// What is left out, and why.
    pub notes: Vec<String>,
    /// What is to be said of something that is shown.
    pub told: Vec<String>,
    /// What of *all* the game hides in peace, by its place there. All of it is shown (user, 2026-12-27: "Yes, show
    /// them"); a switch would leave out these.
    pub hidden: Vec<(usize, Until)>,
}

/// When the game shows a part that it hides in peace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Until {
    /// Anno 1800, the flag of war: while the owner of the island is at war (0x140cebae1; job 88).
    War,
    /// Anno 117, who stands on a tower or a gate: while the building is in a fight. The switch
    /// `HidesElementsWhenOutOfCombat` (elements_117.rs) lets them play the hidden idle otherwise: 0x1435c4f80, in
    /// docs/shared/fixes/assets-and-packages.md, "Job 95 (Anno 117)", confirmed 2026-12-28.
    Fight,
}

impl Mounted {
    /// The parts from the place *from* on are hidden in peace.
    pub fn hides(&mut self, from: usize, until: Until) {
        let count = self.all.len().saturating_sub(from);
        if count == 0 {
            return;
        }
        self.hidden.extend((from..self.all.len()).map(|own| (own, until)));
        self.told.push(match until {
            Until::War => "the flag of war is shown, which the game puts up only in war".into(),
            Until::Fight => {
                format!("{count} soldiers or weapons are shown that the game hides out of combat")
            }
        });
    }

    /// What the game hides in peace, and until when.
    pub fn hidden_in_peace(&self) -> impl Iterator<Item = (&Mount, Until)> {
        self.hidden.iter().filter_map(|&(at, until)| Some((self.all.get(at)?, until)))
    }
}

struct Pool {
    rank: i64,
    crowds: Vec<String>,
}

struct Stand {
    dummies: Vec<String>,
    pools: Vec<Pool>,
}

/// What all assets of a game put on their objects.
#[derive(Default)]
pub struct Mounts {
    /// For each .cfg the turrets of every asset that shows it.
    turrets: HashMap<String, Vec<turrets_1800::List>>,
    stands: HashMap<String, Vec<Stand>>,
    /// Anno 117: who and what stands on a building, by its .cfg.
    crews: HashMap<String, Crew>,
    /// Anno 117: the gate in a piece of wall, by the .cfg of the piece.
    gates: HashMap<String, String>,
    /// Anno 1800: the file of the flag of war on a building, by its .cfg.
    flags: HashMap<String, String>,
    /// Anno 1800: the storeys of a skyscraper, by the .cfg of its ground floor.
    stacks: HashMap<String, Stack>,
    /// Anno 1800: the rails of a mine or the water of a channel, by the .cfg of its place. INFERRED, 2026-12-27:
    /// that the game lays none without the curve of an island; so it is only told.
    rails: HashMap<String, String>,
    /// Anno 1800: the quay or the fence that lies under a building.
    quays: Quays,
    /// What a vehicle pulls, by its .cfg.
    trailers: HashMap<String, Trailer>,
    pub ships: Ships,
    /// Anno 117: what the soldier of a .cfg can stand in.
    troops: Troops,
}

/// The .ifo beside a .cfg.
fn beside(cfg: &str, game: &Game) -> Option<Node> {
    let ifo = |cfg: &str| game.bytes(&format!("{}.ifo", cfg.strip_suffix(".cfg")?)).ok();
    let bytes = ifo(cfg).or_else(|| ifo(&source(cfg)?))?;
    Some(Node::read(&tags_once(&String::from_utf8_lossy(&bytes))))
}

/// The *text* with every MetaTag of a dummy once: that of a volcano of Anno 117 has one of them over a million times.
fn tags_once(text: &str) -> String {
    let mut parts = text.split("<MetaTags>");
    let mut own = parts.next().unwrap_or("").to_string();
    for part in parts {
        let Some((tags, rest)) = part.split_once("</MetaTags>") else {
            own += part;
            continue;
        };
        let mut seen: Vec<&str> = Vec::new();
        for value in tags.split("<Value>").skip(1).filter_map(|own| own.split_once('<')) {
            if !seen.contains(&value.0) {
                seen.push(value.0);
            }
        }
        own += "<MetaTags>";
        seen.iter().for_each(|value| own += &format!("<Value>{value}</Value>"));
        own += "</MetaTags>";
        own += rest;
    }
    own
}

/// Anno 117: the numbers in the MetaTags of the dummies, each with the place of its dummy.
pub(crate) fn tagged(cfg: &str, game: &Game) -> Vec<(i64, Place)> {
    let Some(root) = beside(cfg, game) else { return Vec::new() };
    let list =
        root.children.iter().flat_map(|root| &root.children).filter(|one| one.name == "dummy");
    let of = |one: &Node| {
        let mut own = Vec::new();
        one.child("metatags").into_iter().for_each(|tags| gather(tags, "value", &mut own));
        own.iter()
            .filter_map(|own| Some((own.text.parse().ok()?, standing(one))))
            .collect::<Vec<_>>()
    };
    list.flat_map(of).collect()
}

/// The dummies of a .ifo in their order: name and place.
pub fn dummies(cfg: &str, game: &Game) -> Vec<(String, Place)> {
    let Some(root) = beside(cfg, game) else { return Vec::new() };
    let list =
        root.children.iter().flat_map(|root| &root.children).filter(|one| one.name == "dummy");
    let named = |one: &Node| {
        Some(one.value("name")).filter(|name| !name.is_empty()).unwrap_or("Dummy").to_string()
    };
    list.map(|one| (named(one), standing(one))).collect()
}

/// The marks on the sequences of a .cfg as its .ifo has them: the sequence, the number of the mark and the second.
pub fn marks(cfg: &str, game: &Game) -> Vec<(i64, i64, f64)> {
    let root = beside(cfg, game);
    let all = root.iter().flat_map(|own| &own.children).flat_map(|own| &own.children);
    let mut found = Vec::new();
    for own in all.filter(|own| own.name == "sequence") {
        for mark in own.children.iter().filter(|own| own.name == "sequencemarker") {
            let numbers = (own.number("id"), mark.number("sequencemarkerid"));
            if let ((Some(id), Some(number)), Some(at)) = (numbers, mark.number("markerposition")) {
                found.push((id as i64, number as i64, at / 1000.0));
            }
        }
    }
    found
}

/// The games leave out what is 0.
fn standing(dummy: &Node) -> Place {
    let numbers = |name: &str, axis: &str, without| {
        dummy.child(name).and_then(|own| own.number(axis)).unwrap_or(without)
    };
    let position = ["xf", "yf", "zf"].map(|axis| numbers("position", axis, 0.0));
    let [x, y, z] = ["xf", "yf", "zf"].map(|axis| numbers("rotation", axis, 0.0));
    let rotation = [x, y, z, numbers("rotation", "wf", 1.0)];
    Place { position, rotation: unit(rotation), ..Place::default() }
}

/// The file under data/ of which one under shared/ is the copy.
fn source(cfg: &str) -> Option<String> {
    cfg.strip_prefix("shared/").map(|rest| format!("data/{rest}"))
}

impl Stand {
    fn all(node: &Node, found: &mut Vec<Self>) {
        for item in &node.children {
            if let (Some(pools), Some(places)) =
                (item.child("cfgpools"), item.child("dummyplacements"))
            {
                let texts = |node: &Node, name: &str| {
                    let mut own = Vec::new();
                    gather(node, name, &mut own);
                    own.into_iter()
                        .map(|one| one.text.clone())
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                };
                let pool = |pool: &Node| Pool {
                    rank: texts(pool, "minbuildingrank")
                        .first()
                        .and_then(|rank| rank.parse().ok())
                        .unwrap_or(0),
                    crowds: texts(pool, "filepath").iter().map(|path| resolved("", path)).collect(),
                };
                let pools = pools.children.iter().map(pool).collect();
                found.push(Self { dummies: texts(places, "dummyname"), pools });
            }
            Self::all(item, found);
        }
    }
}

impl Mounts {
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = catalogue::sources(game.which).assets;
        let text = game.bytes(from)?;
        let fails = |what: &str| format!("{from}: {what} not readable");
        let pulls = || trailers::read(&text, game).ok_or_else(|| fails("what vehicles pull is"));
        if game.which == Which::Anno1800 {
            // Each goes through all assets: side by side.
            let (turrets, flags, stacks, rails, quays, trailers) = std::thread::scope(|all| {
                let turrets = all.spawn(|| turrets_1800::read(&text, game));
                let flags = all.spawn(|| war_flag_1800::read(&text, game));
                let stacks = all.spawn(|| floors_1800::read(&text, game));
                let rails = all.spawn(|| rails(&text, game));
                let quays = all.spawn(|| Quays::read(&text, game));
                let trailers = pulls();
                let (rails, quays) = (rails.join().ok().flatten(), quays.join().ok().flatten());
                let (turrets, flags) = (turrets.join().ok().flatten(), flags.join().ok().flatten());
                (turrets, flags, stacks.join().ok().flatten(), rails, quays, trailers)
            });
            let turrets = turrets.ok_or_else(|| fails("the turrets are"))?;
            let flags = flags.ok_or_else(|| fails("the flags of war are"))?;
            let stacks = stacks.ok_or_else(|| fails("the storeys of skyscrapers are"))?;
            let rails = rails.ok_or_else(|| fails("the rails of mines are"))?;
            let quays = quays.ok_or_else(|| fails("the quays under buildings are"))?;
            let trailers = trailers?;
            return Ok(Self { turrets, flags, stacks, rails, quays, trailers, ..Self::default() });
        }
        let (troops, trailers) = std::thread::scope(|all| {
            let troops = all.spawn(|| Troops::read(&text, game));
            let trailers = pulls();
            (troops.join().ok().flatten(), trailers)
        });
        let (troops, trailers) = (troops.ok_or_else(|| fails("the troops are"))?, trailers?);
        let tags = b"<CfgPools\n<ShipRenderConfiguration\n<ShipModuleOwner\n<LinkedElement\n<ShipModuleConfig";
        let entries = Wanted::new(b"", tags)
            .and_then(|wanted| assets::entries(&text, &wanted, Reading::Bytes));
        let entries = entries.ok_or_else(|| format!("{from}: not readable"))?;
        let mut own = Self { trailers, troops, ..Self::default() };
        for entry in entries.iter().filter(|entry| entry.tags != 0) {
            let node = Node::read(&String::from_utf8_lossy(
                &text[entry.start as usize..entry.end as usize],
            ));
            let mut files = Vec::new();
            catalogue::files(&node, game, &mut files);
            own.add_stands(&node, &files);
            own.ships.add(entry.guid, entry.base, &node, files);
        }
        own.ships.finish(game);
        own.crews =
            elements_117::read(&text, game).ok_or_else(|| fails("who stands on buildings is"))?;
        own.gates =
            elements_117::gates(&text, game).ok_or_else(|| fails("the gates of walls are"))?;
        Ok(own)
    }

    fn add_stands(&mut self, asset: &Node, files: &[String]) {
        for file in files {
            let mut found = Vec::new();
            Stand::all(asset, &mut found);
            if !found.is_empty() {
                self.stands.entry(file.clone()).or_insert(found);
            }
        }
    }

    /// What the object *cfg* can be: the ships that share a hull, a soldier and the troops made of it. The first is
    /// what it is when nobody chooses.
    pub fn choices(&self, cfg: &str) -> &[i64] {
        let ships = self.ships.of(cfg);
        if ships.is_empty() { self.troops.of(cfg) } else { ships }
    }

    /// What assets.xml calls one of the `choices` that is no ship: a troop has no .cfg, so it is not in the list.
    pub fn name(&self, guid: i64) -> Option<&str> {
        self.troops.name(guid)
    }

    /// What the object *cfg* has on it. *ship*: which of its `choices` it is; None: the first.
    pub fn on(&self, cfg: &str, ship: Option<i64>, game: &Game) -> Mounted {
        let cfg = cfg.to_lowercase();
        let source = source(&cfg).unwrap_or_default();
        let mut found = self.ships.assembled(&cfg, ship, game);
        if let Some(lists) = self.turrets.get(&cfg) {
            turrets(&cfg, lists, game, &mut found);
        }
        if let Some(stands) = self.stands.get(&cfg).or_else(|| self.stands.get(&source)) {
            full_house(&cfg, stands, game, &mut found);
        }
        if let Some(crew) = self.crews.get(&cfg).or_else(|| self.crews.get(&source)) {
            self.manned(&cfg, crew, game, &mut found);
        }
        if let Some(flag) = self.flags.get(&cfg) {
            war_flag_1800::hoist(&cfg, flag, game, &mut found);
        }
        if let Some(stack) = self.stacks.get(&cfg) {
            floors_1800::pile(&cfg, stack, game, &mut found);
        }
        let pulled = self.pulled(&cfg, game);
        found.all.extend(pulled.all);
        found.notes.extend(pulled.notes);
        found.told.extend(pulled.told);
        self.quays.lay(&cfg, game, &mut found);
        self.troops.line_up(&cfg, ship, &mut found);
        if let Some(rails) = self.rails.get(&cfg) {
            found.notes.push(format!(
                "{rails}: it follows a curve of the island, and an object alone has none"
            ));
        }
        // The gate with who stands on it; a gate has none in it itself.
        if let Some(gate) = self.gates.get(&cfg).filter(|own| **own != cfg) {
            let label = "gate in the wall".into();
            found.all.push(Mount {
                cfg: gate.clone(),
                place: Place::default(),
                joint: None,
                label,
            });
            if let Some(crew) = self.crews.get(gate) {
                self.manned(gate, crew, game, &mut found);
            }
        }
        found
    }

    /// Only what the vehicle *cfg* pulls, one behind the other.
    pub fn pulled(&self, cfg: &str, game: &Game) -> Mounted {
        let (cfg, mut found) = (cfg.to_lowercase(), Mounted::default());
        if let Some(trailer) = self.trailers.get(&cfg) {
            trailers::hang(&cfg, trailer, game, &mut found);
        }
        found
    }

    /// Lays the quays and fences under objects of one scene together (`Quays::together`). *all*: the .cfg of each,
    /// where it stands, and what `on` gave for it. What there is to tell, and what is not drawn.
    pub fn side_by_side(
        &self,
        all: &mut [(&str, Place, &mut Vec<Mount>)],
        game: &Game,
    ) -> [Vec<String>; 2] {
        self.quays.together(all, game)
    }

    /// Anno 117: the soldiers and weapons on a building. Those that the game hides in peace are shown too, and
    /// told (user, 2026-12-27: "Yes, show them").
    fn manned(&self, cfg: &str, crew: &Crew, game: &Game, found: &mut Mounted) {
        let before = found.all.len();
        let places: HashMap<String, Place> = dummies(cfg, game).into_iter().collect();
        for (element, name) in &crew.all {
            let file = self.ships.element_at(*element, &format!("{name} {cfg}"));
            match (file, places.get(name)) {
                (Some(file), Some(&place)) => {
                    let label = format!("element {element} on {name}");
                    found.all.push(Mount { cfg: file.into(), place, joint: None, label });
                }
                _ => found
                    .notes
                    .push(format!("no model or place for the element {element} on {name}")),
            }
        }
        if crew.hides {
            found.hides(before, Until::Fight);
        }
    }
}

/// The files of `WorkAreaPath/AreaPathConfig`, for each .cfg of the first asset that has one.
fn rails(text: &[u8], game: &Game) -> Option<HashMap<String, String>> {
    let mut assets = Assets::read(text, b"<AreaPathConfig")?;
    let path = |own: &Node| {
        let own = down(own, &["values", "workareapath"])
            .map(|own| own.value("areapathconfig").to_owned());
        own.into_iter().filter(|own| !own.is_empty()).map(|own| resolved("", &own)).collect()
    };
    let mut found = HashMap::new();
    for line in assets.with_tag() {
        let Some(own) = assets.first(&line, path).into_iter().next() else { continue };
        for file in assets.first(&line, |own| inherited::files(own, game)) {
            found.entry(file).or_insert_with(|| own.clone());
        }
    }
    Some(found)
}

/// Of the assets that share a .cfg that counts which has most turrets in the folder of the .cfg, else the first of
/// assets.xml: which of them is meant, a file does not say. The first turret stands on the first dummy, and so on, as
/// many as there are of both (0x1418e6ab7, 0x1418e6e14, 0x1418e6e1f); one without a file keeps its place (0x1418e6c09).
fn turrets(cfg: &str, lists: &[turrets_1800::List], game: &Game, found: &mut Mounted) {
    let folder = cfg.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
    let own = |list: &turrets_1800::List| {
        list.all.iter().filter(|turret| turret.starts_with(&folder)).count()
    };
    let most = lists.iter().map(own).max();
    let Some(list) = lists.iter().find(|list| Some(own(list)) == most) else { return };
    let turrets = &list.all;
    let ship = list.ship.iter();
    found.told.extend(ship.map(|own| {
        format!("a skin: its turrets are those of the ship {own}, the first that lists it")
    }));
    let is_wanted = |name: &str| {
        name.trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == '_')
            .eq_ignore_ascii_case(TURRET)
    };
    let places: Vec<(String, Place)> =
        dummies(cfg, game).into_iter().filter(|(name, _)| is_wanted(name)).collect();
    if turrets.len() > places.len() {
        found.notes.push(format!("{} turrets, places for {}", turrets.len(), places.len()));
    }
    let pairs = turrets.iter().zip(places).filter(|(turret, _)| !turret.is_empty());
    for (turret, (name, place)) in pairs {
        found.all.push(Mount {
            cfg: turret.clone(),
            place,
            joint: None,
            label: format!("turret on {name}"),
        });
    }
}

/// The crowds of a building of the highest rank: a viewer has no rank.
fn full_house(cfg: &str, stands: &[Stand], game: &Game, found: &mut Mounted) {
    let places: HashMap<String, Place> =
        dummies(cfg, game).into_iter().map(|(name, place)| (name.to_lowercase(), place)).collect();
    for stand in stands {
        let highest = stand.pools.iter().map(|pool| pool.rank).max();
        let pool = stand.pools.iter().find(|pool| Some(pool.rank) == highest);
        let crowd = pool.and_then(|pool| pool.crowds.first());
        for name in &stand.dummies {
            match (crowd, places.get(&name.to_lowercase())) {
                (Some(crowd), Some(&place)) => {
                    let label = format!("crowd on {name}");
                    found.all.push(Mount { cfg: crowd.clone(), place, joint: None, label });
                }
                _ => found.notes.push(format!("no place or crowd for {name}")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_peace_hides_is_told_and_shown() {
        let one = |label: &str| Mount {
            cfg: String::new(),
            place: Place::default(),
            joint: None,
            label: label.into(),
        };
        let mut own = Mounted { all: vec![one("gate"), one("flag")], ..Mounted::default() };
        own.hides(1, Until::War);
        own.all.extend([one("archer"), one("archer")]);
        own.hides(2, Until::Fight);
        own.hides(4, Until::Fight);
        let hidden: Vec<_> =
            own.hidden_in_peace().map(|(own, until)| (own.label.as_str(), until)).collect();
        assert_eq!(
            hidden,
            [("flag", Until::War), ("archer", Until::Fight), ("archer", Until::Fight)]
        );
        assert_eq!((own.all.len(), own.told.len()), (4, 2));
    }

    #[test]
    fn a_tag_counts_once() {
        let tag = |value| format!("<Tag><Type>1</Type><Value>{value}</Value></Tag>");
        let text = format!("a<MetaTags>{}{}{}</MetaTags>b", tag(4), tag(4), tag(5));
        assert_eq!(tags_once(&text), "a<MetaTags><Value>4</Value><Value>5</Value></MetaTags>b");
    }
}
