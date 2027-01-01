//! How the games vary what is built for a building: which of its looks a field has and how it is
//! turned, by the tile that it lies on. Both games, each by its own exe.
//!
//! **Anno 1800.** While a player pulls an area of fields the game asks 0x140b33930 for each tile (from 0x140b2d7a5,
//! the loop over the area), with the tile x, z of the map:
//!   look = hash(x + (z << 16) + `starts[0]`) % number of looks (0x140b339aa, 0x140b33b01),
//!   angle = angle before + (hash(x + (z << 16) + `starts[1]`) & 3) * 90 degrees
//!           * `BuildModeRandomRotation` / 90, to the nearest quarter (0x140b33a13 to 0x140b33adf),
//! where `hash` is that of the tiles of a quay (`quay_1800::mixed`). The look only when nothing in
//! `InfluencedByNeighbors` is named (0x140b3399d) and `BuildModeStartVariation` is -1 (0x140b339a6);
//! the angle only when `BuildModeRandomRotation` is not 0 (0x140b33a07). Read 2026-12-29. Used for
//! "Lay out its modules"; found again by the two numbers in `STARTS`.
//!
//! What goes by those beside it instead: `joined_1800`.
//!
//! **Anno 117.** 0x1435088c0 is asked for each piece of an area that is pulled (at 0x1435031b8; for
//! one piece laid by a click it is not: 0x1435031a1), with the whole numbers of its own place. Only
//! if `VariationControl` is `ByPlayer` (0x143508994) and `BuildModeStartVariation` is -1:
//!   look = hash(x + (z << 16) + `starts[0]`) % number of looks (0x1435089aa, 0x143508a9e),
//!   turn = turn before - q quarters, with h = hash(x + (z << 16) + `starts[1]`) (0x1435089f8):
//!   q = h & 3 for a `BuildModeRandomRotation` of 90, (h & 1) * 2 for 180, else 0 (0x143508a2e to
//!   0x143508a7c: each quarter goes two eighths back in a table).
//! `hash` is the same there (0x1435089b1 to 0x1435089d9). Read 2026-12-29. That the number of looks
//! is that of the asset's list is taken from the notes (job 138), not read.
//!
//! Ours: where the tile lies on a map is not known, so x and z are those of the scene.
use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::joined_1800::Joined;
use crate::program::Program;
use crate::quay_1800::mixed;
use crate::ships::is_on;

/// Take where the numbers of a tile begin: for its look, and for its turn. Their places in it: `AT`.
const STARTS_1800: [(u64, &str); 2] = [
    (0x1_40B3_39AA, "8d 95 ?? ?? ?? ?? c1 e1 10 03 d1 8b c2 c1 e0 0f f7 d0"),
    (0x1_40B3_3A13, "8d 8d ?? ?? ?? ?? 66 0f 6e ca 03 ce"),
];
const STARTS_117: [(u64, &str); 2] = [
    (0x1_4350_89A2, "41 c1 e6 10 45 8d 04 2e 41 8d 88 ?? ?? ?? ?? 8b c1 c1 e0 0f f7 d0"),
    (0x1_4350_89F0, "85 d2 0f 84 ?? ?? ?? ?? 41 8d 88 ?? ?? ?? ?? 8b c1 c1 e0 0f f7 d0"),
];
/// Anno 1800, Anno 117.
const AT: [usize; 2] = [2, 11];

/// What `Building` and `BuildingModule` of an asset say of how it is built; with the template and
/// properties.xml.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Built {
    /// Anno 117: `VariationControl` is `ByPlayer`.
    pub by_player: bool,
    /// Anno 1800: `AllowChangeVariation`: the player may take the next look.
    pub changes: bool,
    /// `BuildModeStartVariation`: the look that it begins with; None (-1): none is said.
    pub starts: Option<usize>,
    /// `BuildModeRandomRotation`, in degrees: 90 turns it to any quarter, 180 half round or not.
    pub turns: i32,
    /// Anno 1800: `BuildModeStartDirectionOffset`, in degrees.
    pub starts_turned: i32,
    /// `SnapRadius`: so many tiles from the mouse the game looks for a free place for it. Read by
    /// Anno 1800 at 0x14207b430 into +0x2c, by Anno 117 at 0x142a78f5a into +0x44 of `Building`;
    /// `desk/town.rs` puts the building in hand beside what is in its way by it. Found again by the
    /// name of the tag.
    pub snap_radius: i32,
    /// `PlazaSize`: above 0 many are laid in one go.
    pub plaza: u32,
    /// Anno 1800: `InfluencedByNeighbors`: by which of these beside it look and turn go (`joins`).
    pub influenced: Vec<i64>,
    /// Anno 1800: how they go by those.
    pub joined: Joined,
    /// Anno 1800: the list of `GuidVariationLists` that it is in, itself among them: the next look is the next
    /// of these.
    pub instead: Vec<i64>,
}

impl Built {
    pub(crate) fn of(
        which: Which,
        building: Option<&Node>,
        module: Option<&Node>,
        lists: &[Vec<i64>],
        guid: i64,
    ) -> Self {
        let number = |own: Option<&Node>, name: &str| -> Option<i32> {
            own?.value(name).trim().parse().ok()
        };
        let own = Self {
            starts: number(building, "buildmodestartvariation").and_then(|own| own.try_into().ok()),
            turns: number(building, "buildmoderandomrotation").unwrap_or(0),
            snap_radius: number(building, "snapradius").unwrap_or(0),
            plaza: number(module, "plazasize").and_then(|own| own.try_into().ok()).unwrap_or(0),
            ..Self::default()
        };
        if which == Which::Anno117 {
            let control = building.map(|own| own.value("variationcontrol").trim());
            let by_player = control.is_some_and(|own| own.eq_ignore_ascii_case("byplayer"));
            return Self { by_player, ..own };
        }
        let influenced = building.and_then(|own| own.child("influencedbyneighbors"));
        Self {
            changes: building.is_some_and(|own| is_on(own, "allowchangevariation")),
            starts_turned: number(building, "buildmodestartdirectionoffset").unwrap_or(0),
            influenced: crate::modules::numbers(influenced, "building"),
            joined: building.map(Joined::of).unwrap_or_default(),
            instead: lists.iter().find(|own| own.contains(&guid)).cloned().unwrap_or_default(),
            ..own
        }
    }

    /// Anno 1800: what a piece with that *look*, turned by so many *quarters* of `Direction`, becomes
    /// between those that touch it. *sides*: bits 0 to 3 for +X, +Z, -X and -Z of the map, where one
    /// of `influenced` touches it. *draw*(n) gives a number from 0 to n - 1. None: it stays as it is.
    pub fn joins(
        &self,
        sides: u8,
        look: usize,
        quarters: u8,
        is_square: bool,
        draw: impl FnMut(u32) -> u32,
    ) -> Option<(usize, u8)> {
        if self.influenced.is_empty() {
            return None;
        }
        self.joined.joins(sides, look, quarters, is_square, draw)
    }
}

/// The rule, with the numbers that stand only in the program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldLooks {
    which: Which,
    starts: [u32; 2],
}

impl FieldLooks {
    /// None: NOT FOUND in the program.
    pub fn read(game: &Game) -> Option<Self> {
        let (starts, at) = match game.which {
            Which::Anno1800 => (STARTS_1800, AT[0]),
            Which::Anno117 => (STARTS_117, AT[1]),
        };
        let program = Program::open(&game.exe()).ok()?;
        let start = |(address, pattern): (u64, &str)| {
            let code = program.located(address, pattern)?.1;
            Some(u32::from_le_bytes(code.get(at..at + 4)?.try_into().ok()?))
        };
        Some(Self { which: game.which, starts: [start(starts[0])?, start(starts[1])?] })
    }

    /// Which of *looks* what is *built* on that tile has. None: the game goes by another rule there.
    pub fn look(&self, built: &Built, tile: (i32, i32), looks: usize) -> Option<usize> {
        let is_free = self.is_by_tile(built);
        let looks = u32::try_from(looks).ok().filter(|own| *own > 0 && is_free)?;
        Some((mixed(tile, self.starts[0]) % looks) as usize)
    }

    fn is_by_tile(&self, built: &Built) -> bool {
        let is_free = match self.which {
            Which::Anno1800 => built.influenced.is_empty(),
            Which::Anno117 => built.by_player,
        };
        is_free && built.starts.is_none()
    }

    /// How many quarters of `Direction` it is turned there beyond the way that the player holds it,
    /// 0 to 3.
    pub fn quarters(&self, built: &Built, tile: (i32, i32)) -> u8 {
        let own = mixed(tile, self.starts[1]);
        if self.which == Which::Anno117 {
            let back = match built.turns {
                90 => own & 3,
                180 => (own & 1) * 2,
                _ => 0,
            };
            return if self.is_by_tile(built) { ((4 - back) & 3) as u8 } else { 0 };
        }
        let own = f64::from(own & 3) * f64::from(built.turns) / 90.0;
        (own + 0.5).floor().rem_euclid(4.0) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::Owners;

    const OWN: FieldLooks = FieldLooks { which: Which::Anno1800, starts: [0xB0BF, 0x1617E] };
    const OTHER: FieldLooks = FieldLooks { which: Which::Anno117, ..OWN };

    #[test]
    fn anno_117_turns_the_other_way_round() {
        let of = |turns| Built { turns, by_player: true, ..Built::default() };
        let tiles = || (-9..9).flat_map(|x| (-9..9).map(move |z| (x, z)));
        for tile in tiles() {
            let [own, other] = [&OWN, &OTHER].map(|own| own.quarters(&of(90), tile));
            assert_eq!((own + other) % 4, 0);
            assert_eq!(OWN.look(&of(0), tile, 3), OTHER.look(&of(0), tile, 3));
            assert_eq!([0, 270].map(|own| OTHER.quarters(&of(own), tile)), [0, 0]);
        }
        let mut half: Vec<_> = tiles().map(|own| OTHER.quarters(&of(180), own)).collect();
        half.sort_unstable();
        half.dedup();
        assert_eq!(half, [0, 2]);
        // Not chosen by the player: no look by the tile, and no turn.
        let own = Built { turns: 90, ..Built::default() };
        assert_eq!(OTHER.look(&own, (0, 0), 3), None);
        assert!(tiles().all(|tile| OTHER.quarters(&own, tile) == 0));
    }

    #[test]
    fn a_field_looks_by_its_tile() {
        let field = Built { turns: 180, ..Built::default() };
        let looks = [(0, 0), (1, 0), (0, 1), (12, 18)].map(|own| OWN.look(&field, own, 7));
        assert_eq!(looks, [Some(1), Some(6), Some(0), Some(2)]);
        assert_eq!(OWN.look(&field, (0, 0), 0), None);
        let first = Built { starts: Some(0), ..Built::default() };
        let beside = Built { influenced: vec![7], ..Built::default() };
        assert_eq!([&first, &beside].map(|own| OWN.look(own, (0, 0), 7)), [None, None]);
        let all = |turns: i32| {
            let built = Built { turns, ..Built::default() };
            let mut found: Vec<_> = (-9..9)
                .flat_map(|x| (-9..9).map(move |z| (x, z)))
                .map(|own| OWN.quarters(&built, own))
                .collect();
            found.sort_unstable();
            found.dedup();
            found
        };
        assert_eq!([all(0), all(90), all(180)], [vec![0], vec![0, 1, 2, 3], vec![0, 2]]);
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn the_games_say_how_modules_are_built() {
        for game in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(game.as_ref()).unwrap();
            let owners = Owners::read(&game).unwrap();
            let mut all: Vec<_> = owners.all.iter().flat_map(|own| &own.modules).collect();
            all.sort_unstable_by_key(|own| own.guid);
            all.dedup_by_key(|own| own.guid);
            for own in &all {
                println!(
                    "BUILT {} {:?}: {} looks, {:?}",
                    own.guid,
                    own.name,
                    own.looks.len(),
                    own.built
                );
            }
            if game.which == Which::Anno117 {
                assert_eq!(FieldLooks::read(&game), Some(OTHER));
                let pasture = all.iter().find(|own| own.guid == 2787).unwrap();
                assert_eq!((pasture.looks.len(), pasture.built.turns), (3, 180));
                assert_eq!(pasture.built.snap_radius, 2); // properties.xml says it
                assert!(OTHER.look(&pasture.built, (0, 0), 3).is_some());
                let varies = |own: &&&crate::modules::Module| {
                    own.looks.len() > 1 && OTHER.is_by_tile(&own.built)
                };
                println!("SUM 117: {} of {}", all.iter().filter(varies).count(), all.len());
                continue;
            }
            assert_eq!(FieldLooks::read(&game), Some(OWN));
            // The asset of the grain field says 90 itself; for potatoes the template says 180. That no look is the
            // first stands in properties.xml.
            for (guid, turns) in [(1010270, 90), (1010273, 180)] {
                let field = all.iter().find(|own| own.guid == guid).unwrap();
                assert_eq!(
                    (field.built.turns, field.built.plaza, field.built.starts),
                    (turns, 20, None)
                );
                assert_eq!(field.built.snap_radius, 2); // properties.xml says it
            }
            let wing = all.iter().find(|own| own.guid == 249950).unwrap();
            assert_eq!(wing.built.instead, [249950, 269086, 269083, 269549, 269084, 269085]);
            // The pathway of the hacienda: straight, a corner, three ways, a crossing and an end.
            let of = |guid| &all.iter().find(|own| own.guid == guid).unwrap().built;
            let path = |sides| of(25224).joins(sides, 0, 0, true, |_| 0);
            let found = [1, 2, 3, 5, 7, 10, 12, 15].map(path);
            let wanted = [(4, 2), (4, 3), (1, 2), (0, 0), (2, 2), (0, 1), (1, 0), (3, 0)];
            assert_eq!(found, wanted.map(|own| (own != (0, 0)).then_some(own)));
            assert_eq!(path(0), None);
            // The pier keeps its turn, and tells the sides from itself.
            let pier = |sides, quarters| of(601460).joins(sides, 0, quarters, true, |_| 0);
            assert_eq!([pier(9, 0), pier(8, 0), pier(12, 0)], [1, 2, 3].map(|own| Some((own, 0))));
            assert_eq!([pier(3, 1), pier(1, 1), pier(9, 1)], [1, 2, 3].map(|own| Some((own, 1))));
            assert_eq!([pier(1, 0), pier(3, 0)], [None; 2]);
            let joined = all.iter().filter(|own| !own.built.influenced.is_empty());
            println!("JOINED {:?}", joined.map(|own| own.guid).collect::<Vec<_>>());
            let has_rule = |own: &&&crate::modules::Module| {
                own.looks.len() > 1 && OWN.look(&own.built, (0, 0), own.looks.len()).is_some()
            };
            println!(
                "SUM {} modules, {} with looks by the tile",
                all.len(),
                all.iter().filter(has_rule).count()
            );
        }
    }
}
