//! Several objects of one game side by side: the twin of app/scene_layout.py. It is the viewer's
//! own, no game has it. Places are those of the picture, where x is mirrored in both games.
use std::collections::{BTreeMap, BTreeSet};

use crate::cfg::Place;
use crate::helps::Added;
use crate::json::Json;
use crate::markers::Markers;
use crate::placement::Placement;
use crate::plot::{Piece, eighths};

/// What a scene is called where an object has its file. No archive has it.
pub const SCENE: &str = "scene/__scene__.cfg";
const GAP: f64 = 2.0; // metres between two footprints
const WIDTH: f64 = 8.0; // of what has none
pub const SNAP: f64 = 1.0; // a tile
/// As buildings turn in both games. What of Anno 117 may lie between them, `turns` tells.
pub const TURNS: [f64; 4] = [0.0, 90.0, 180.0, 270.0];
const EIGHTH: f64 = 45.0;
const FORMAT: &str = "anno-asset-browser-scene";
const VERSION: f64 = 1.0;
pub const SUFFIX: &str = ".annoscene.json";

/// One object, and where it stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stand {
    pub cfg: String,
    pub x: f64,
    pub z: f64,
    /// In degrees.
    pub turn: f64,
    /// A building and its modules have the same number, the building first; 0: it belongs to none. The
    /// stamps of Anno 1800 keep a farm so, too (`ComplexOwnerID`, 0 names none, `layouts.rs`).
    pub farm: u32,
}

/// The lowest and highest x of what an object stands on.
pub type Extent = [f64; 2];

fn turned([x, z]: [f64; 2], turn: f64) -> [f64; 2] {
    let (sin, cos) = turn.to_radians().sin_cos();
    [x * cos + z * sin, -x * sin + z * cos]
}

/// That of all outlines of its .ifo, quay and water too: the pier of a fishery is only in those.
pub fn extent(markers: &Markers, turn: f64) -> Extent {
    let points = markers.outlines.iter().flat_map(|own| &own.1);
    let all = points.map(|&[x, z]| turned([-x, z], turn)[0]);
    let [low, high] =
        all.fold([f64::INFINITY, f64::NEG_INFINITY], |own, x| [own[0].min(x), own[1].max(x)]);
    if high - low < 1.0 || !low.is_finite() { [-WIDTH / 2.0, WIDTH / 2.0] } else { [low, high] }
}

/// The objects that one moves: all but the modules, which go with their building.
pub fn heads(all: &[Stand]) -> Vec<Stand> {
    let mut known = BTreeSet::new();
    all.iter().filter(|own| own.farm == 0 || known.insert(own.farm)).cloned().collect()
}

/// These *heads* with the modules that each had *before*: moved and turned with it, as if they were
/// one piece. Those whose building is gone are gone, too.
pub fn with_farms(heads: &[Stand], before: &[Stand]) -> Vec<Stand> {
    let mut all = Vec::new();
    // One of each farm, or its modules would come once for each of them.
    for head in &self::heads(heads) {
        all.push(head.clone());
        if head.farm == 0 {
            continue;
        }
        let mut its = before.iter().filter(|own| own.farm == head.farm);
        let Some(old) = its.next() else { continue };
        let by = head.turn - old.turn;
        if head == old {
            all.extend(its.cloned()); // not even the last digit changes
            continue;
        }
        let round = |own: f64| (own * 1e6).round() / 1e6 + 0.0;
        all.extend(its.map(|own| {
            let [x, z] = turned([own.x - old.x, own.z - old.z], by);
            let turn = (own.turn + by).rem_euclid(360.0);
            Stand { x: round(head.x + x), z: round(head.z + z), turn, ..own.clone() }
        }));
    }
    all
}

/// The extent of a building and of the modules after it, each with its own, from the building on.
pub fn whole(all: &[(&Stand, Extent)]) -> Extent {
    let first = all.first().map_or(0.0, |own| own.0.x);
    let one = |own: &(&Stand, Extent)| own.1.map(|x| x + own.0.x - first);
    let join = |one: Extent, other: Extent| [one[0].min(other[0]), one[1].max(other[1])];
    all.iter().map(one).reduce(join).unwrap_or_default()
}

/// All in one row, in this order, each as it is turned, and the middle of the row in the middle.
pub fn lined_up(all: &[Stand], extents: &[Extent]) -> Vec<Stand> {
    let wide: f64 = extents.iter().map(|own| own[1] - own[0]).sum();
    let mut at = -(wide + GAP * all.len().saturating_sub(1) as f64) / 2.0;
    let put = |(own, [low, high]): (&Stand, &Extent)| {
        let found = Stand { x: at - low, z: 0.0, ..own.clone() };
        at += high - low + GAP;
        found
    };
    all.iter().zip(extents).map(put).collect()
}

/// *all* and *its* at the right of them: one object, or a building with its modules, which get a
/// number of their own. The first one stands in the middle. *extents*: those of the `heads` of all.
pub fn joined(all: &[Stand], extents: &[Extent], its: &[Stand], own: Extent) -> Vec<Stand> {
    let heads = heads(all);
    let right = heads.iter().zip(extents).map(|(own, extent)| own.x + extent[1]).reduce(f64::max);
    let x = right.map_or(-(own[0] + own[1]) / 2.0, |right| right + GAP - own[0]);
    let from = its.first().map_or([0.0; 2], |own| [own.x, own.z]);
    let last = all.iter().map(|own| own.farm).max().unwrap_or(0);
    let farm = if its.len() > 1 { last + 1 } else { 0 };
    let put =
        |own: &Stand| Stand { x: own.x - from[0] + x, z: own.z - from[1], farm, ..own.clone() };
    all.iter().cloned().chain(its.iter().map(put)).collect()
}

/// The turns in which the game lets that *piece* stand: quarters, and in Anno 117 also those between
/// them. One without a ground turns by quarters.
pub fn turns(piece: &Piece) -> Vec<f64> {
    let may = piece.may_stand();
    let may = if may == [false; 2] { [true, false] } else { may };
    (0..8).filter(|own| may[own % 2]).map(|own| own as f64 * EIGHTH).collect()
}

/// Where the tiles of a scene begin, so that it need not move when it is put on them: by the first that
/// has a ground. A straight one comes first, as a slanted one fits also between the tiles.
pub fn offset(all: &[(&Stand, Option<&Piece>)], by: &Placement) -> [f64; 2] {
    let of = |own: &(&Stand, Option<&Piece>)| {
        let (stand, piece) = (own.0, own.1?);
        let (at, turn) = (stand.on_map([0.0; 2]), eighths(stand.turn.to_radians() as f32));
        let to = piece.snaps(by, at, turn)?;
        Some((turn % 2, [0, 1].map(|axis| to[axis] - at[axis])))
    };
    let all: Vec<(i32, [f64; 2])> = all.iter().filter_map(of).collect();
    all.iter().min_by_key(|own| own.0).map(|own| own.1).unwrap_or_default()
}

/// How far two turns are from each other, in degrees.
fn apart(one: f64, other: f64) -> f64 {
    ((one - other + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// A half goes to the even number, as in Python.
fn stepped(own: f64) -> f64 {
    (own / SNAP).round_ties_even() * SNAP + 0.0
}

impl Stand {
    /// On the next tile, turned to the next quarter.
    pub fn snapped(&self) -> Self {
        let far = |turn: &f64| apart(self.turn, *turn);
        let near = TURNS.into_iter().min_by(|one, other| far(one).total_cmp(&far(other)));
        let turn = near.unwrap_or_default();
        Self { x: stepped(self.x), z: stepped(self.z), turn, ..self.clone() }
    }

    /// Its place on the map, where the tiles are: the picture is mirrored.
    pub fn on_map(&self, off: [f64; 2]) -> [f64; 2] {
        [off[0] - self.x, off[1] + self.z]
    }

    /// In the nearest turn that the game lets that *piece* have, and there on the tiles, or on the
    /// nearer of the two slanted grids of Anno 117. One without a ground: as `snapped`. *off*: where
    /// the tiles of the scene begin (`offset`).
    pub fn snapped_on(&self, piece: &Piece, by: &Placement, off: [f64; 2]) -> Self {
        let far = |turn: &f64| apart(self.turn, *turn);
        let near = turns(piece).into_iter().min_by(|one, other| far(one).total_cmp(&far(other)));
        let turn = near.unwrap_or_default();
        let (held, eighths) = (self.on_map(off), eighths(turn.to_radians() as f32));
        let snaps = |at| piece.snaps(by, at, eighths);
        // One that may lie on only one of the two slanted grids goes over to that.
        let beside = [[0.0; 2], [0.5, 0.5], [-0.5, 0.5], [0.5, -0.5], [-0.5, -0.5]];
        let beside = beside.map(|own| snaps([held[0] + own[0], held[1] + own[1]]));
        let may = beside.into_iter().flatten().filter(|own| piece.may_be(by, *own, eighths));
        let way = |own: &[f64; 2]| (own[0] - held[0]).hypot(own[1] - held[1]);
        let at = may.min_by(|one, other| way(one).total_cmp(&way(other)));
        let Some([x, z]) = at.or_else(|| snaps(held)) else { return self.snapped() };
        // Without what a sine leaves behind: the same place is the same number each time.
        let round = |own: f64| (own * 1e6).round() / 1e6 + 0.0;
        Self { x: round(off[0] - x), z: round(z - off[1]), turn, ..self.clone() }
    }

    /// Pulled so far in the picture, and not on the tiles yet.
    pub fn pulled(&self, [x, z]: [f64; 2]) -> Self {
        Self { x: self.x + x, z: self.z + z, ..self.clone() }
    }

    /// Where that is in the game, which is mirrored in the picture.
    pub fn place(&self) -> Place {
        let (sin, cos) = (-self.turn.to_radians() / 2.0).sin_cos();
        let rotation = [0.0, sin, 0.0, cos];
        Place { position: [-self.x, 0.0, self.z], rotation, ..Place::default() }
    }
}

/// The markers of all objects where these stand.
pub fn markers(all: &[(Stand, Markers)]) -> Markers {
    let mut found = Markers::default();
    for (stand, own) in all {
        let place = stand.place();
        let put = |position: [f64; 3], rotation: [f64; 4]| {
            let mut at = place;
            at.then(Place { position, rotation, ..Place::default() });
            at
        };
        found.boxes.extend(own.boxes.iter().cloned().map(|mut own| {
            let at = put(own.place, own.turn);
            (own.place, own.turn) = (at.position, at.rotation);
            own
        }));
        found.outlines.extend(own.outlines.iter().map(|(kind, points)| {
            let put = |&[x, z]: &[f64; 2]| {
                let [x, _, z] = put([x, 0.0, z], Place::default().rotation).position;
                [x, z]
            };
            (*kind, points.iter().map(put).collect())
        }));
        if found.path.is_empty() && !own.path.is_empty() {
            found.path = SCENE.into();
        }
    }
    found
}

/// A scene as a file keeps it: all that stands there, with the modules of each building and the look
/// that each has, as each is an object of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    /// "1800" or "117".
    pub game: String,
    pub stands: Vec<Stand>,
    /// The building whose whole production chain this is, as the program laid it, and what helps
    /// there. With it the carts come back: they belong to the chain and stand nowhere.
    pub chain: Option<(i64, Added)>,
    /// The streets: the middle of each tile in quarters of a tile, x and z as those of a stand, with the
    /// number of the street that lies there.
    pub streets: BTreeMap<[i64; 2], i64>,
    /// The painted trees, kept in the same way, each with the number of its asset (`brush::Tree`).
    pub trees: BTreeMap<[i64; 2], i64>,
}

/// What `Added` is called in the file.
const HELPS: [&str; 3] = ["module", "fertilizer", "power"];

impl Kept {
    /// The text, as the Python program writes it. That one reads it, too, and passes over the chain.
    pub fn text(&self) -> String {
        let one = |own: &Stand| {
            let cfg = Json::from(own.cfg.as_str());
            let [x, z, turn] = [own.x, own.z, own.turn].map(|own| format!("{own:?}"));
            let farm = if own.farm > 0 {
                format!(",\n      \"farm\": {}", own.farm)
            } else {
                String::new()
            };
            format!(
                "    {{\n      \"cfg\": {cfg},\n      \"x\": {x},\n      \"z\": {z},\n      \"turn\": {turn}{farm}\n    }}"
            )
        };
        let all: Vec<String> = self.stands.iter().map(one).collect();
        let all = if all.is_empty() { "[]".into() } else { format!("[\n{}\n  ]", all.join(",\n")) };
        let chain = self.chain.map(|(building, with)| {
            let with = HELPS.iter().zip([with.module, with.fertilizer, with.power]);
            let with = with.filter(|own| own.1).map(|own| format!("\"{}\"", own.0));
            let with = with.collect::<Vec<_>>().join(", ");
            format!("  \"chain\": {{ \"building\": {building}, \"with\": [{with}] }},\n")
        });
        let chain = chain.unwrap_or_default();
        let one = |([x, z], own): (&[i64; 2], &i64)| format!("    [{x}, {z}, {own}]");
        let list = |name: &str, all: &BTreeMap<[i64; 2], i64>| match all.is_empty() {
            true => String::new(),
            false => {
                let all = all.iter().map(one).collect::<Vec<_>>().join(",\n");
                format!(",\n  \"{name}\": [\n{all}\n  ]")
            }
        };
        let streets = list("streets", &self.streets) + &list("trees", &self.trees);
        format!(
            "{{\n  \"format\": \"{FORMAT}\",\n  \"version\": {VERSION},\n  \"game\": {},\n{chain}  \"assets\": {all}{streets}\n}}",
            Json::from(self.game.as_str())
        )
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let root = Json::read(text).ok_or("not a scene file")?;
        let of = |name: &str| root.get(name).and_then(Json::text).unwrap_or_default();
        if of("format") != FORMAT {
            return Err("not an Anno Asset Browser scene file".into());
        }
        let number = |name: &str| root.get(name).and_then(Json::number);
        let version = number("version").unwrap_or_default();
        if version > VERSION {
            return Err(format!("scene file version {version} is newer than this app"));
        }
        let all = match root.get("assets") {
            Some(Json::List(all)) => all.as_slice(),
            _ => &[],
        };
        let one = |own: &Json| {
            let cfg = own.get("cfg")?.text()?.trim().to_lowercase();
            let number = |name: &str| own.get(name).and_then(Json::number).unwrap_or_default();
            let (x, z, turn) = (number("x"), number("z"), number("turn").rem_euclid(360.0));
            let farm = number("farm");
            let is_one = farm.fract() == 0.0 && (0.0..f64::from(u32::MAX)).contains(&farm);
            let farm = if is_one { farm as u32 } else { 0 };
            (!cfg.is_empty()).then_some(Stand { cfg, x, z, turn, farm })
        };
        let chain = root.get("chain").and_then(|own| {
            let building = own.get("building").and_then(Json::number);
            let building = building.filter(|own| *own > 0.0 && own.fract() == 0.0)?;
            let with = match own.get("with") {
                Some(Json::List(all)) => all.iter().filter_map(Json::text).collect(),
                _ => Vec::new(),
            };
            let [module, fertilizer, power] = HELPS.map(|own| with.contains(&own));
            Some((building as i64, Added { module, fertilizer, power }))
        });
        let whole = |own: &Json| {
            let own = own.number().filter(|own| own.fract() == 0.0 && own.abs() < 1e12)?;
            Some(own as i64)
        };
        let tile = |own: &Json| {
            let Json::List(own) = own else { return None };
            let [x, z, asset] = &own[..] else { return None };
            Some(([whole(x)?, whole(z)?], whole(asset).filter(|own| *own > 0)?))
        };
        let tiles = |name: &str| match root.get(name) {
            Some(Json::List(all)) => all.iter().filter_map(tile).collect(),
            _ => BTreeMap::new(),
        };
        let (streets, trees) = (tiles("streets"), tiles("trees"));
        let stands = all.iter().filter_map(one).collect();
        Ok(Self { game: of("game").into(), stands, chain, streets, trees })
    }
}

/// Whether the same objects stand at the same places. Then the carts of a chain that was laid anew fit
/// what a file kept; after an update of the game or of the program it can be laid otherwise.
pub fn is_same(one: &[Stand], other: &[Stand]) -> bool {
    const NEAR: f64 = 1e-3; // a millimetre, and as little in degrees
    let near = |one: f64, other: f64| (one - other).abs() < NEAR;
    one.len() == other.len()
        && one.iter().zip(other).all(|(one, other)| {
            let turn = (one.turn - other.turn + 180.0).rem_euclid(360.0) - 180.0;
            one.cfg == other.cfg && near(one.x, other.x) && near(one.z, other.z) && near(turn, 0.0)
        })
}

/// `Kept::text` of a scene that is no chain. *game*: "1800" or "117".
pub fn kept(game: &str, all: &[Stand]) -> String {
    Kept { game: game.into(), stands: all.into(), ..Kept::default() }.text()
}

/// The game and the objects of such a file.
pub fn read(text: &str) -> Result<(String, Vec<Stand>), String> {
    Kept::read(text).map(|own| (own.game, own.stands))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markers::BUILDS;

    fn stand(x: f64, z: f64, turn: f64) -> Stand {
        Stand { cfg: "a.cfg".into(), x, z, turn, farm: 0 }
    }

    #[test]
    fn they_stand_beside_each_other() {
        let one = joined(&[], &[], &[stand(0.0, 0.0, 0.0)], [-2.0, 4.0]);
        assert_eq!(one, [stand(-1.0, 0.0, 0.0)]);
        let two = joined(&one, &[[-2.0, 4.0]], &[stand(0.0, 0.0, 0.0)], [-3.0, 3.0]);
        assert_eq!(two[1].x, 8.0);
        let row = lined_up(&two, &[[-2.0, 4.0], [-3.0, 3.0]]);
        assert_eq!([row[0].x, row[1].x], [-5.0, 4.0]);
    }

    #[test]
    fn a_pulled_one_goes_to_the_next_tile() {
        assert_eq!(stand(0.0, 1.0, 300.0).pulled([1.4, 1.5]).snapped(), stand(1.0, 2.0, 270.0));
        assert_eq!(stand(0.0, 0.0, 350.0).snapped().turn, 0.0);
    }

    #[test]
    fn a_turned_place_is_the_same_in_the_game_and_in_the_picture() {
        let own = Markers {
            outlines: vec![(BUILDS, vec![[-1.0, 0.0], [3.0, 5.0]])],
            ..Markers::default()
        };
        let stand = stand(10.0, 20.0, 90.0);
        let found = markers(&[(stand.clone(), own.clone())]);
        for (before, after) in own.outlines[0].1.iter().zip(&found.outlines[0].1) {
            let [x, z] = turned([-before[0], before[1]], stand.turn);
            assert!(
                (-after[0] - x - stand.x).abs() < 1e-9 && (after[1] - z - stand.z).abs() < 1e-9
            );
        }
        let [low, high] = extent(&own, 90.0);
        assert!(low.abs() < 1e-9 && (high - 5.0).abs() < 1e-9);
        assert_eq!(extent(&Markers::default(), 0.0), [-4.0, 4.0]);
    }

    #[test]
    fn a_farm_goes_as_one() {
        let its = [stand(5.0, 1.0, 0.0), stand(8.0, 1.0, 90.0), stand(5.0, 6.5, 0.0)];
        let house = stand(0.0, 0.0, 0.0);
        let all = joined(std::slice::from_ref(&house), &[[-2.0, 2.0]], &its, [-1.0, 4.0]);
        let all = joined(&all, &[[-2.0, 2.0], [-1.0, 4.0]], &its, [-1.0, 4.0]);
        assert_eq!(all.iter().map(|own| own.farm).collect::<Vec<_>>(), [0, 1, 1, 1, 2, 2, 2]);
        // Two metres beside the house, and the field three from its farm.
        assert_eq!([all[1].x, all[2].x, all[3].z, all[4].x], [5.0, 8.0, 5.5, 12.0]);
        let mut now = heads(&all);
        assert_eq!(now.len(), 3);
        assert_eq!(with_farms(&now, &all), all);
        assert_eq!(with_farms(&all, &all), all);
        (now[1].x, now[1].turn) = (105.0, 90.0);
        let other = with_farms(&now, &all);
        // Turned as the picture turns what one object has: `a_turned_place_is_the_same_...`.
        let [x, z] = turned([3.0, 0.0], 90.0);
        assert_eq!([other[2].x, other[2].z, other[2].turn], [105.0 + x.round(), z.round(), 180.0]);
        assert_eq!((&other[0], &other[4..]), (&house, &all[4..]));
        now.remove(1);
        assert_eq!(with_farms(&now, &other).len(), 4);
        assert_eq!(whole(&[(&all[1], [-1.0, 1.0]), (&all[2], [-2.0, 2.0])]), [-1.0, 5.0]);
        // The file keeps it, and one without farms is as it was.
        let text = kept("117", &all);
        assert_eq!((read(&text).unwrap().1, text.matches("farm").count()), (all, 6));
        let wrong = read(&text.replace("\"farm\": 1", "\"farm\": -1.5")).unwrap().1;
        assert_eq!(wrong[1].farm, 0);
        assert!(!kept("117", &[house]).contains("farm"));
    }

    #[test]
    fn a_kept_scene_comes_back() {
        let all = vec![
            stand(1.0, -2.5, 90.0),
            Stand { cfg: "b \"ü\".cfg".into(), ..stand(0.0, 0.0, 0.0) },
        ];
        assert_eq!(read(&kept("117", &all)), Ok(("117".into(), all)));
        assert!(read("{}").is_err() && read("x").is_err());
    }

    #[test]
    fn the_painted_trees_come_back() {
        let streets = BTreeMap::from([([2, 2], 1_010_136)]);
        let trees = BTreeMap::from([([-6, 2], 133_885), ([10, -2], 27_744)]);
        for streets in [BTreeMap::new(), streets] {
            let own =
                Kept { game: "1800".into(), streets, trees: trees.clone(), ..Kept::default() };
            assert_eq!(Kept::read(&own.text()).unwrap(), own);
        }
        assert!(!kept("1800", &[stand(1.0, 2.0, 0.0)]).contains("trees"));
    }

    #[test]
    fn the_streets_come_back() {
        let streets = BTreeMap::from([([-6, 2], 1_000_178), ([-2, 2], 1_010_136)]);
        let stands = vec![stand(1.0, 2.0, 0.0)];
        let own = Kept { game: "1800".into(), stands, streets, ..Kept::default() };
        let text = own.text();
        assert_eq!(Kept::read(&text), Ok(own.clone()));
        // A file without them is as it was, and one that is wrong there loses only that tile.
        assert!(!kept("1800", &own.stands).contains("streets"));
        assert_eq!(Kept::read(&kept("1800", &own.stands)).unwrap().streets, BTreeMap::new());
        for wrong in ["1000178.5", "-3", "\"a\"", "1, 2"] {
            let own = Kept::read(&text.replace("1000178", wrong)).unwrap();
            assert_eq!((own.streets.len(), own.stands.len()), (1, 1), "{wrong}");
        }
    }

    #[test]
    fn a_chain_is_known_again() {
        let stands = vec![stand(1.0, 2.0, 0.0), stand(3.5, 2.0, 45.0)];
        let with = Added { module: true, fertilizer: false, power: true };
        let chain = Some((1_010_278, with));
        let own = Kept { game: "1800".into(), stands, chain, ..Kept::default() };
        assert_eq!(Kept::read(&own.text()), Ok(own.clone()));
        // A program that knows no chains still finds what stands there, and a scene is no chain.
        assert_eq!(read(&own.text()).unwrap().1, own.stands);
        assert_eq!(Kept::read(&kept("117", &own.stands)).unwrap().chain, None);
        for wrong in ["-1", "1.5", "\"a\"", "1e400"] {
            let text = own.text().replace("1010278", wrong);
            assert!(Kept::read(&text).map_or(true, |own| own.chain.is_none()), "{wrong}");
        }
        let mut moved = own.stands.clone();
        assert!(is_same(&own.stands, &moved));
        moved[0].turn = 359.9999;
        assert!(is_same(&own.stands, &moved));
        moved[1].x += 1.0;
        assert!(!is_same(&own.stands, &moved) && !is_same(&own.stands, &moved[..1]));
    }
}
