//! The ground that a building or a module takes on the grid of the game, and what its asset says of
//! where it may stand. Both games, each by its own files. From an exe there is only how Anno 1800
//! lays its grid (`work_area::grid_1800`), also under corners that lie on no grid.
//!
//! The shape is `BuildBlocker` of the .ifo beside the .cfg (`markers`): one or more outlines around
//! the middle of the piece, a tile being 1 x 1. A tile is taken when its middle lies inside. The
//! middle of a piece lies on a line between tiles or on the middle of one, for x and z apart
//! (`work_area::on_lines`), and so its tiles are told by their middles, from that of the piece.
//!
//! Turned by `Direction` d, a point (x, z) comes to (x cos d - z sin d, x sin d + z cos d): so
//! `layouts` has it for both games. That it holds for the tiles too is tested with every farm that
//! the games ship: the pieces fall on one grid, and none stands on another; and with all lopsided
//! buildings of the maps: turned the other way round, many more stand on each other.
//!
//! What it may stand on (`Building`): in Anno 1800 one of the names of `TerrainType`, in Anno 117
//! one or more in `TerrainType2`, and there also `CanBeBuildOnAreasWithState`. They are given as
//! they stand there. The spot that some need is in `whole_building`, how far a module may be from
//! its building in `placement`.
//!
//! `BuildModePlacement` of Anno 117 names three grids: `AllowXZ`, the straight one, which `Ground`
//! is, and two slanted ones, `AllowAQ00` and `AllowAQ10`. What a piece takes of those, and how the
//! radius counts: `placement`.
use std::collections::HashMap;

use crate::catalogue::{skins, sources};
use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::inherited::{Assets, defaults};
use crate::markers::{BUILDS, Markers};
use crate::modules::Part;
use crate::whole_building::{Spots, Stand};
use crate::work_area::{grid_1800, on_lines};

const TAGS: &[u8] = b"<Building>\n<Building />\n<Blocking>\n<Blocking />";

/// The tiles of a piece that is not turned.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground {
    /// The middle of each, x and z, from the middle of the piece.
    pub tiles: Vec<[f64; 2]>,
    /// Whether the middle of the piece lies on a line between tiles, along x and along z.
    pub is_on_line: [bool; 2],
    /// The outlines run along the lines of the tiles, so that these are all of the ground.
    pub is_exact: bool,
    pub outlines: Vec<Vec<[f64; 2]>>,
}

/// Whether the *place* lies in the *outline*.
fn is_in(outline: &[[f64; 2]], [x, z]: [f64; 2]) -> bool {
    let ends = outline.iter().zip(outline.iter().cycle().skip(1));
    let past = ends.filter(|&(&[ax, az], &[bx, bz])| {
        (az > z) != (bz > z) && x < ax + (z - az) / (bz - az) * (bx - ax)
    });
    past.count() % 2 == 1
}

/// The same as Anno 1800 asks it (0x141fbdf73 to 0x141fbdff9, read 2026-12-29): a middle that lies
/// on the outline itself is inside at the higher x and z, and outside at the lower ones. That
/// happens only with corners on no grid and with slanted sides.
fn is_in_1800(outline: &[[f64; 2]], [x, z]: [f64; 2]) -> bool {
    let ends = outline.iter().zip(outline.iter().cycle().skip(1));
    let past = ends.filter(|&(&[ax, az], &[bx, bz])| {
        (az >= z) != (bz >= z) && ax + (z - az) / (bz - az) * (bx - ax) >= x
    });
    past.count() % 2 == 1
}

fn area(outline: &[[f64; 2]]) -> f64 {
    let ends = outline.iter().zip(outline.iter().cycle().skip(1));
    ends.map(|([ax, az], [bx, bz])| ax * bz - bx * az).sum::<f64>().abs() / 2.0
}

impl Ground {
    /// None: the .ifo beside the *cfg* names no ground, or in Anno 117 one that lies on no grid.
    pub fn read(cfg: &str, game: &Game) -> Option<Self> {
        Self::of(&Markers::read(cfg, game), game.which)
    }

    pub fn of(markers: &Markers, which: Which) -> Option<Self> {
        let is_on_line = on_lines(markers, which)?;
        let grid = if which == Which::Anno1800 { Some(grid_1800(markers)?) } else { None };
        let outlines: Vec<Vec<[f64; 2]>> =
            markers.of_kind(BUILDS).filter(|own| area(own) > 0.0).cloned().collect();
        let (mut tiles, mut is_exact) = (Vec::<[f64; 2]>::new(), true);
        for own in &outlines {
            let ends = |axis: usize| {
                if let Some(grid) = grid {
                    let (from, count) = grid[axis];
                    return (0..count).map(|own| own as f64 + from + 0.5).collect::<Vec<_>>();
                }
                let all = own.iter().map(|own| own[axis]);
                let least = all.clone().fold(f64::INFINITY, f64::min);
                let first = if is_on_line[axis] { 0.5 } else { 0.0 };
                let most = all.fold(f64::NEG_INFINITY, f64::max);
                let from = (least - first).ceil() as i64;
                (from..)
                    .map(move |own| own as f64 + first)
                    .take_while(move |own| *own < most)
                    .collect()
            };
            let (along, up) = (ends(0), ends(1));
            let all = along.iter().flat_map(|x| up.iter().map(move |z| [*x, *z]));
            let is_in = if grid.is_some() { is_in_1800 } else { is_in };
            let its: Vec<[f64; 2]> = all.filter(|place| is_in(own, *place)).collect();
            let straight = own.iter().zip(own.iter().cycle().skip(1));
            is_exact &= straight.into_iter().all(|(a, b)| a[0] == b[0] || a[1] == b[1])
                && its.len() as f64 == area(own);
            tiles.extend(its.into_iter().filter(|own| !tiles.contains(own)).collect::<Vec<_>>());
        }
        (!tiles.is_empty()).then_some(Self { tiles, is_on_line, is_exact, outlines })
    }

    /// The same after so many quarters of `Direction`.
    pub fn turned(&self, quarters: i32) -> Self {
        let turn = |[x, z]: [f64; 2]| match quarters.rem_euclid(4) {
            0 => [x, z],
            1 => [-z, x],
            2 => [-x, -z],
            _ => [z, -x],
        };
        let [x, z] = self.is_on_line;
        Self {
            tiles: self.tiles.iter().map(|own| turn(*own)).collect(),
            is_on_line: if quarters % 2 == 0 { [x, z] } else { [z, x] },
            is_exact: self.is_exact,
            outlines: self
                .outlines
                .iter()
                .map(|own| own.iter().map(|own| turn(*own)).collect())
                .collect(),
        }
    }
}

/// What an asset says of where it may stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rule {
    /// The kinds of ground, one of which it needs: `Terrain`, `Coast`, ... in Anno 1800,
    /// `NormalLand`, `Marsh`, ... in Anno 117.
    pub grounds: Vec<String>,
    /// Anno 117: whose the land has to be, `FullyClaimed` and the like.
    pub states: Vec<String>,
    /// Another building may not stand where it does (`BlocksBuilding`).
    pub blocks: bool,
    /// Anno 1800, a gate: buildings up to so many tiles high may stand below it (`ArchHeight`, where
    /// `HasBuildableTilesBelowArch` is set).
    pub arch: Option<f64>,
    /// Anno 1800: how high it counts there, whatever its model says (`BelowArchBuildHeight`, where
    /// `OverwriteBelowArchBuildHeight` is set).
    pub counts_as: Option<f64>,
    /// `PlazaSize`: above 0 many of it are laid in one go, as the fields of a farm. What the number
    /// itself means is not looked up.
    pub plaza: u32,
    /// Anno 117: whether it may stand on the grids `AllowXZ`, `AllowAQ00`, `AllowAQ10`.
    pub grids: Option<[bool; 3]>,
    /// Its modules may stand elsewhere in the same harbour (`AllowModulesInSameHarbor`).
    pub same_harbour: bool,
}

/// A building or a module as it is laid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece<'a> {
    pub guid: i64,
    /// What each of its looks takes. None: its .ifo names no ground, as for the pieces that Anno
    /// 117 puts into a field with a drawn border (`Module::folder`).
    pub looks: Vec<(&'a str, Option<Ground>)>,
    /// None: its asset is no building.
    pub rule: Option<&'a Rule>,
    /// The spot that it needs.
    pub stands_on: Option<&'a Stand>,
}

/// The rules of all assets that are buildings, by their numbers.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub all: HashMap<i64, Rule>,
    /// Anno 1800: the asset of a skin, and those of the buildings that name it (`SkinAssetGUID`). It has no rule of its
    /// own.
    pub skins: HashMap<i64, Vec<i64>>,
}

fn names(own: Option<&Node>, tag: &str) -> Vec<String> {
    let all = own.map_or("", |own| own.value(tag)).split(';').map(str::trim);
    all.filter(|own| !own.is_empty()).map(String::from).collect()
}

fn is_said(own: Option<&Node>, tag: &str) -> bool {
    own.is_some_and(|own| own.value(tag).trim() == "1")
}

impl Rules {
    /// Err: what of the game was not readable.
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = sources(game.which);
        let text = game.bytes(from.assets)?;
        let fails = |path: &str| format!("{path}: not readable");
        let mut assets = Assets::read(&text, TAGS).ok_or_else(|| fails(from.assets))?;
        let all = defaults(game).ok_or_else(|| fails(from.properties))?;
        let part = |path| Part::new(path, game, &all);
        let (building, blocking) = (part("building")?, part("blocking")?);
        let (module, owner) = (part("buildingmodule")?, part("moduleowner")?);
        assets.with_templates(&building.usual, |_| true);
        let mut found = Self::default();
        for line in assets.with_tag() {
            // Only `usual` says whether it is one: the defaults are there for all.
            if assets.whole(&line, &["building"], &building.usual).is_none() {
                continue;
            }
            let own = building.of(&mut assets, &line);
            let own = own.as_ref();
            let its = blocking.of(&mut assets, &line);
            let plaza = module.of(&mut assets, &line);
            let plaza = plaza.and_then(|own| own.value("plazasize").trim().parse().ok());
            let ground = match game.which {
                Which::Anno1800 => "terraintype",
                Which::Anno117 => "terraintype2",
            };
            let grids = own.and_then(|own| own.child("buildmodeplacement"));
            let grids = grids.filter(|_| game.which == Which::Anno117);
            let its = its.as_ref();
            let height = |is_on: &str, tag: &str| {
                let is_on = game.which == Which::Anno1800 && is_said(its, is_on);
                its.filter(|_| is_on).map(|own| own.value(tag).trim().parse().unwrap_or(0.0))
            };
            let rule = Rule {
                grounds: names(own, ground),
                states: names(own, "canbebuildonareaswithstate"),
                blocks: is_said(its, "blocksbuilding"),
                arch: height("hasbuildabletilesbelowarch", "archheight"),
                counts_as: height("overwritebelowarchbuildheight", "belowarchbuildheight"),
                plaza: plaza.unwrap_or(0),
                grids: grids.map(|own| {
                    ["allowxz", "allowaq00", "allowaq10"].map(|tag| is_said(Some(own), tag))
                }),
                same_harbour: is_said(
                    owner.of(&mut assets, &line).as_ref(),
                    "allowmodulesinsameharbor",
                ),
            };
            if game.which == Which::Anno1800 {
                for skin in assets.first(&line, skins) {
                    found.skins.entry(skin).or_default().push(line[0]);
                }
            }
            found.all.insert(line[0], rule);
        }
        Ok(found)
    }

    pub fn of(&self, guid: i64) -> Option<&Rule> {
        self.all.get(&guid)
    }

    /// All of it for the asset *guid* with those *files*: an `Owner` or one of its modules. Reads
    /// the .ifo of each file.
    pub fn piece<'a>(
        &'a self,
        guid: i64,
        files: &'a [String],
        spots: &'a Spots,
        game: &Game,
    ) -> Piece<'a> {
        let looks = files.iter().map(|own| (own.as_str(), Ground::read(own, game))).collect();
        Piece { guid, looks, rule: self.of(guid), stands_on: spots.stands.get(&guid) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layouts::{Layout, cities, islands, stamps};
    use crate::modules::Owners;
    use std::collections::HashSet;
    use std::path::Path;
    use std::time::Instant;

    /// residence_tier01 names several; ships have skins too, and no rule.
    #[test]
    #[ignore = "reads Anno 1800: ANNO_GAMES"]
    fn skins_lead_to_their_buildings() {
        const RESIDENCE: i64 = 1010343;
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let own = Rules::read(&game).unwrap();
            if game.which != Which::Anno1800 {
                assert!(own.skins.is_empty());
                continue;
            }
            let named = own.skins.values().flatten().filter(|own| **own == RESIDENCE).count();
            let ruled = own
                .skins
                .values()
                .filter(|all| all.iter().any(|one| own.of(*one).is_some()))
                .count();
            let several = own.skins.values().filter(|own| own.len() > 1).count();
            println!(
                "{} skins, {ruled} with a rule, {several} of several buildings; {named} of one",
                own.skins.len()
            );
            assert!(named > 1 && ruled == own.skins.len());
            assert!([694, 702, 716].iter().all(|skin| own.skins[skin].contains(&RESIDENCE)));
        }
    }

    fn ground(outlines: &[&[[f64; 2]]]) -> Option<Ground> {
        let outlines = outlines.iter().map(|own| (BUILDS, own.to_vec())).collect();
        let markers = Markers { outlines, ..Markers::default() };
        let all = [Which::Anno1800, Which::Anno117].map(|own| Ground::of(&markers, own));
        assert_eq!(all[0], all[1]);
        all[0].clone()
    }

    #[test]
    fn anno_1800_takes_ground_on_no_grid() {
        let of = |outline: &[[f64; 2]], which| {
            let outlines = vec![(BUILDS, outline.to_vec())];
            Ground::of(&Markers { outlines, ..Markers::default() }, which)
        };
        let wharf = [[-3.5, 3.0], [3.5, 3.0], [3.5, -2.911098], [-3.5, -3.0]];
        let own = of(&wharf, Which::Anno1800).unwrap();
        assert_eq!((own.tiles.len(), own.is_on_line, own.is_exact), (42, [false, true], false));
        assert_eq!((own.tiles[0], own.tiles[41]), ([-3.0, -2.5], [3.0, 2.5]));
        assert_eq!(of(&wharf, Which::Anno117), None);
        // The middle of the last tile lies on the line: inside at the higher end, not at the lower.
        let half = [[-2.0, -1.0], [1.5, -1.0], [1.5, 1.5], [-2.0, 1.5]];
        let own = of(&half, Which::Anno1800).unwrap();
        assert_eq!((own.tiles.len(), own.tiles[11]), (12, [1.5, 1.5]));
        assert!(is_in_1800(&half, [1.5, 0.0]) && !is_in_1800(&half, [-2.0, 0.0]));
    }

    #[test]
    fn tiles_are_those_whose_middle_is_inside() {
        // Two along x, one along z.
        let own = ground(&[&[[-1.0, -0.5], [1.0, -0.5], [1.0, 0.5], [-1.0, 0.5]]]).unwrap();
        assert_eq!(own.tiles, [[-0.5, 0.0], [0.5, 0.0]]);
        assert_eq!((own.is_on_line, own.is_exact), ([true, false], true));
        // An angle, and a second outline that covers a part of the first.
        let angle: &[[f64; 2]] =
            &[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
        let own = ground(&[angle, &[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]]).unwrap();
        assert_eq!((own.tiles.len(), own.is_exact), (4, true));
        // Its slanted side goes through the middle of two tiles: they are in it in Anno 1800 alone.
        let outlines = vec![(BUILDS, vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]])];
        let slanted = Markers { outlines, ..Markers::default() };
        let of = |which| Ground::of(&slanted, which).map(|own| (own.tiles.len(), own.is_exact));
        assert_eq!([of(Which::Anno1800), of(Which::Anno117)], [Some((3, false)), Some((1, false))]);
        assert_eq!(ground(&[]), None);
    }

    /// What had tiles keeps them, and what lies on no grid has some now.
    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn all_ground_of_anno_1800_has_tiles() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            if game.which != Which::Anno1800 {
                continue;
            }
            let (mut same, mut other, mut new, mut none) = (0, Vec::new(), Vec::new(), Vec::new());
            for cfg in game.names().filter(|own| own.ends_with(".cfg")) {
                let markers = Markers::read(cfg, &game);
                if markers.of_kind(BUILDS).next().is_none() {
                    continue;
                }
                let sorted = |which| {
                    let own = Ground::of(&markers, which)?;
                    let mut tiles = own.tiles;
                    tiles.sort_by(|one, other| {
                        one[0].total_cmp(&other[0]).then(one[1].total_cmp(&other[1]))
                    });
                    Some((tiles, own.is_on_line))
                };
                match (sorted(Which::Anno117), sorted(Which::Anno1800)) {
                    (Some(old), Some(own)) if old == own => same += 1,
                    (Some(old), own) => other.push((cfg, old.0.len(), own.map(|own| own.0.len()))),
                    (None, Some(own)) => new.push((cfg, own.0.len())),
                    (None, None) => none.push(cfg),
                }
            }
            println!(
                "GROUND {same} as before, {} other, {} new, {} none",
                other.len(),
                new.len(),
                none.len()
            );
            other.iter().for_each(|own| println!("OTHER {own:?}"));
            new.iter().for_each(|own| println!("NEW {own:?}"));
            none.iter()
                .for_each(|own| println!("NONE {own} {:?}", Markers::read(own, &game).outlines));
            assert!(
                other.is_empty()
                    && same > 1000
                    && new.iter().any(|own| own.0.ends_with("/harbor_main_01.cfg"))
            );
        }
    }

    #[test]
    fn four_quarters_lead_back() {
        let own = ground(&[&[[0.0, -0.5], [3.0, -0.5], [3.0, 0.5], [0.0, 0.5]]]).unwrap();
        let once = own.turned(1);
        assert_eq!(once.tiles, [[0.0, 0.5], [0.0, 1.5], [0.0, 2.5]]);
        assert_eq!((once.is_on_line, own.turned(-3)), ([false, true], once.clone()));
        assert_eq!(once.turned(3).tiles, own.tiles);
    }

    /// How the pieces of the farms lie, seen from their buildings.
    #[derive(Debug, Default)]
    struct Told {
        fits: usize,
        off_grid: usize,
        overlaps: usize,
        /// In the same place as one before it: the file of the game has it twice.
        double: usize,
        slanted: usize,
        unread: usize,
    }

    /// Whether *at* is a whole number of *steps*, a hundredth more or less.
    fn is_step(at: f64, steps: f64) -> bool {
        (at / steps - (at / steps).round()).abs() < 0.02
    }

    fn is_quarter(turn: f32) -> bool {
        is_step(f64::from(turn), std::f64::consts::FRAC_PI_2)
    }

    fn tell(all: &[Layout], owners: &Owners, game: &Game) -> Told {
        let mut told = Told::default();
        let mut grounds: HashMap<String, Option<Ground>> = HashMap::new();
        let mut of = |cfg: &str| {
            grounds.entry(cfg.into()).or_insert_with(|| Ground::read(cfg, game)).clone()
        };
        for layout in all {
            let owner = owners.numbered(layout.owner).unwrap();
            let Some(own) = owner.files.first().and_then(|own| of(own)) else {
                told.unread += layout.placed.len();
                continue;
            };
            let first = own.tiles[0];
            let mut taken = own.tiles;
            for (at, one) in layout.placed.iter().enumerate() {
                let ([x, _, z], turn) = layout.beside(one);
                if layout.placed[..at].iter().any(|own| own.place == one.place) {
                    told.double += 1;
                    continue;
                }
                if !is_quarter(turn) {
                    told.slanted += 1;
                    continue;
                }
                let Some(its) = layout.file(owners, one).and_then(&mut of) else {
                    told.unread += 1;
                    continue;
                };
                let quarters = (turn / std::f32::consts::FRAC_PI_2).round() as i32;
                let mut its = its.turned(quarters).tiles;
                for own in &mut its {
                    *own = [own[0] + f64::from(x), own[1] + f64::from(z)];
                }
                let is_on = |axis: usize| is_step(its[0][axis] - first[axis], 1.0);
                let is_over = its.iter().any(|[x, z]| {
                    taken.iter().any(|[a, b]| (x - a).abs() < 0.98 && (z - b).abs() < 0.98)
                });
                told.off_grid += usize::from(!(is_on(0) && is_on(1)));
                told.overlaps += usize::from(is_over);
                told.fits += usize::from(!is_over && is_on(0) && is_on(1));
                taken.extend(its);
            }
        }
        told
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn the_farms_of_the_games_stand_on_one_grid() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let owners = Owners::read(&game).unwrap();
            let all = [stamps, cities, islands].map(|read| read(&game, &owners)).concat();
            // The slanted ones are looked at in `placement`.
            let straight: Vec<_> = all.into_iter().filter(|own| is_quarter(own.turn)).collect();
            let told = tell(&straight, &owners, &game);
            println!("GRID {:?} straight: {} farms, {told:?}", game.which, straight.len());
            assert_eq!((told.off_grid, told.overlaps, told.unread), (0, 0, 0));
        }
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn buildings_and_modules_say_their_ground() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let clock = Instant::now();
            let rules = Rules::read(&game).unwrap();
            println!("RULES {:?}: {} in {:.2?}", game.which, rules.all.len(), clock.elapsed());
            let mut many: HashMap<String, usize> = HashMap::new();
            for own in rules.all.values() {
                *many.entry(format!("on {}", own.grounds.join(";"))).or_default() += 1;
                *many.entry(format!("state {}", own.states.join(";"))).or_default() += 1;
                *many.entry(format!("grids {:?}", own.grids)).or_default() += 1;
                *many.entry(format!("plaza {}", own.plaza)).or_default() += 1;
                *many.entry(format!("blocks {}", own.blocks)).or_default() += 1;
                assert!(!own.grounds.is_empty());
            }
            let mut many: Vec<_> = many.into_iter().collect();
            many.sort_unstable();
            many.iter().for_each(|(what, many)| println!("  {many} {what}"));
            let owners = Owners::read(&game).unwrap();
            let modules = || owners.all.iter().flat_map(|own| &own.modules);
            let files = owners.all.iter().flat_map(|own| &own.files);
            for (what, all) in [
                ("owners", files.collect::<HashSet<_>>()),
                (
                    "modules",
                    modules()
                        .filter(|own| own.folder.is_none())
                        .flat_map(|own| &own.files)
                        .collect(),
                ),
                (
                    "pieces of drawn fields",
                    modules()
                        .filter(|own| own.folder.is_some())
                        .flat_map(|own| &own.files)
                        .collect(),
                ),
            ] {
                let read: Vec<_> = all.iter().map(|own| (own, Ground::read(own, &game))).collect();
                let none = read.iter().filter(|own| own.1.is_none());
                let rough =
                    read.iter().filter(|own| own.1.as_ref().is_some_and(|own| !own.is_exact));
                println!("GROUND {what}: {} files", read.len());
                if what.starts_with("pieces") {
                    println!("  none: {}", none.count());
                } else {
                    none.for_each(|own| println!("  none: {}", own.0));
                }
                println!("  not along the lines: {}", rough.count());
            }
            let spots = Spots::read(&game).unwrap();
            let clock = Instant::now();
            let (mut pieces, mut differ, mut on_spot) = (0, Vec::new(), 0);
            for (guid, files, name) in
                owners.all.iter().map(|own| (own.guid, &own.files, &own.name)).chain(
                    modules()
                        .filter(|own| own.folder.is_none())
                        .map(|own| (own.guid, &own.files, &own.name)),
                )
            {
                let own = rules.piece(guid, files, &spots, &game);
                pieces += 1;
                on_spot += usize::from(own.stands_on.is_some());
                if own.looks.windows(2).any(|two| {
                    let tiles = |own: &Option<Ground>| own.as_ref().map(|own| own.tiles.len());
                    tiles(&two[0].1) != tiles(&two[1].1)
                }) {
                    differ.push(name);
                }
            }
            println!("PIECES {pieces} in {:.2?}, {on_spot} need a spot", clock.elapsed());
            println!("  looks of different size: {differ:?}");
            let unknown = modules().filter(|own| rules.of(own.guid).is_none());
            unknown.for_each(|own| println!("  no rule: {} {}", own.guid, own.name));
        }
    }
}
