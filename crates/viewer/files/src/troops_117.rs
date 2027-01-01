//! The troops of Anno 117: a `LandUnit` has no .cfg of its own, only a kind of soldier and how
//! many of them stand how (`Unit/Actor/CompositeUnitActor`, read at 0x142aab0f0). So a troop is a
//! choice on the file of its soldier, as a ship is one on its hull.
//!
//! How they stand while the troop rests, 0x1435ac700, read again 2026-12-28: in rows of
//! `ElementsPerRowDefault`, one row behind the other; a row fills from its middle to both sides,
//! 0, -1, +1, -2 ..., with an even number per row half a step beside it. From edge to edge there
//! are `DistanceSpotToSpotInRowBtB` and `DistanceRowToRowBtB`, so each step is that and twice the
//! `RadiusElementCollision` of the soldier (0x14359800b, 0x143598032). `Jaggedness` moves each a
//! little (0x1435ae5d0). It looks along +x: the grid is turned by a quarter (0x1435ac84a).
//!
//! Ours, and told: the opened object is the first soldier, so all others stand around it. NOT
//! FOUND yet, and told: at which place the leader with a model of its own stands, the banner, and
//! how the wagon of a chariot hangs on its horses (`DetachedElement/Visual/Trailer`).
//! The game goes to a second grid after 80 soldiers; no troop has so many.
use std::collections::HashMap;

use crate::cfg::{Node, Place, resolved};
use crate::game::Game;
use crate::inherited::{self, Assets};
use crate::mounts::{Mount, Mounted};
use crate::program::Program;
use crate::ships::{self, down, merged};

const ACTOR: [&str; 2] = ["unit", "actor"];
const KIND: &str = "compositeunitactor";
const MODELS: [&str; 3] = ["baseelement", "visual", "models"];
const WAGON: [&str; 3] = ["detachedelement", "visual", "trailer"];
const RADIUS: [&str; 2] = ["detachedelement", "gameplay"];

/// Where 0x1435ae5d0 takes the rest of its number twice and divides both.
const SCATTER: (u64, &str) = (
    0x1_435A_E65B,
    "69 c2 ?? ?? ?? ?? 2b c8 8b c1 c4 e1 fa 2a c0 c5 7a 5e 05 ?? ?? ?? ?? b8 1f 85 eb 51 41 f7 e0 \
     c4 c1 78 28 c0 c1 ea 05 6b c2 ?? 44 2b c0 41 8b c0 c4 e1 f2 2a c8 c5 f2 5e 0d ?? ?? ?? ??",
);

/// The numbers of the scatter.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scatter {
    /// So many angles there are, and what each is divided by; the same for how far.
    angles: (u32, f64),
    steps: (u32, f64),
}

impl Scatter {
    fn read(game: &Game) -> Option<Self> {
        let program = Program::open(&game.exe()).ok()?;
        let (at, code) = program.located(SCATTER.0, SCATTER.1)?;
        let behind = |end: usize| {
            let way = i32::from_le_bytes(code.get(end - 4..end)?.try_into().ok()?);
            let place = (at + end as u64).checked_add_signed(way.into())?;
            Some(f64::from(f32::from_le_bytes(program.exactly(place)?)))
        };
        let angles = u32::from_le_bytes(code.get(2..6)?.try_into().ok()?);
        Some(Self {
            angles: (angles, behind(23)?),
            steps: (u32::from(*code.get(41)?), behind(61)?),
        })
    }

    /// From 0 to 1 to the side and back, for the one in that *row* and *column*.
    fn of(self, row: u32, column: u32) -> [f64; 2] {
        let own = (column << 16).wrapping_add(row);
        let own = own.wrapping_add(!(own << 15));
        let own = ((own >> 10) ^ own).wrapping_mul(9);
        let own = (own >> 6) ^ own;
        let own = own.wrapping_add(!(own << 11));
        let own = (own >> 16) ^ own;
        let far = f64::from(own % self.steps.0) / self.steps.1;
        let angle = f64::from(own % self.angles.0) / self.angles.1;
        [far * angle.cos(), far * angle.sin()]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Uneven {
    /// Every second column stands before the others.
    Columns,
    Scattered,
    #[default]
    No,
}

/// One kind of troop.
#[derive(Clone, Debug, Default, PartialEq)]
struct Troop {
    name: String,
    count: u32,
    per_row: u32,
    /// From one to the next in a row, and from row to row.
    steps: [f64; 2],
    jagged: f64,
    uneven: Uneven,
    /// The files of its soldiers and how often each is taken.
    models: Vec<(String, f64)>,
    has_leader: bool,
    has_banner: bool,
}

/// All troops, by their GUID, and which are made of the soldiers of a .cfg.
#[derive(Default)]
pub struct Troops {
    all: HashMap<i64, Troop>,
    /// For each file the soldier it belongs to, then its troops, in the order of assets.xml.
    of: HashMap<String, Vec<i64>>,
    soldiers: HashMap<i64, String>,
    /// The soldiers that pull something, by their file, and what.
    wagons: HashMap<String, String>,
    scatter: Option<Scatter>,
}

fn name(asset: &Node) -> Vec<String> {
    let own = down(asset, &["values", "standard"]).map(|own| own.value("name").to_owned());
    own.into_iter().filter(|own| !own.is_empty()).collect()
}

fn troop(actor: &Node, radius: f64) -> Option<Troop> {
    let whole = |name: &str| actor.value(name).trim().parse::<u32>().ok().filter(|own| *own > 0);
    // What nobody says is 0 for these; the other defaults stand in properties.xml.
    let number = |name: &str| actor.value(name).trim().parse::<f64>().unwrap_or(0.0);
    let uneven = match actor.value("jaggednesstype") {
        "OffsetAlternatingColumns" => Uneven::Columns,
        "OffsetRandomly" => Uneven::Scattered,
        _ => Uneven::No,
    };
    Some(Troop {
        count: whole("elements")?,
        per_row: whole("elementsperrowdefault")?,
        steps: ["distancespottospotinrowbtb", "distancerowtorowbtb"]
            .map(|own| number(own) + 2.0 * radius),
        jagged: number("jaggedness"),
        uneven,
        has_banner: down(actor, &["bannerconfig"])
            .is_some_and(|own| !own.value("bannercfg").is_empty()),
        ..Troop::default()
    })
}

impl Troop {
    /// Where each stands: x is ahead.
    fn places(&self, scatter: Option<Scatter>) -> Option<Vec<[f64; 3]>> {
        let half = if self.per_row.is_multiple_of(2) { 0.5 } else { 0.0 };
        let one = |number: u32| {
            let (row, column) = (number / self.per_row, number % self.per_row);
            let side = if column.is_multiple_of(2) { 1 } else { -1 };
            let step = i64::from(column.div_ceil(2)) * side;
            let across = (step as f64 + half) * self.steps[0];
            // The column counted from the side; its half is cut towards 0.
            let slot = i64::from(column + 1) * side / 2 + i64::from(self.per_row / 2);
            let [aside, ahead] = match self.uneven {
                Uneven::No => [0.0; 2],
                Uneven::Columns if (slot - 1) & 1 == 0 => [0.0, -1.0],
                Uneven::Columns => [0.0, 1.0],
                Uneven::Scattered => scatter?.of(row, slot as u32),
            };
            let back = -f64::from(row) * self.steps[1];
            Some([back + ahead * self.jagged, 0.0, -(across + aside * self.jagged)])
        };
        (0..self.count).map(one).collect()
    }
}

impl Troops {
    /// From assets.xml, the *text*.
    pub fn read(text: &[u8], game: &Game) -> Option<Self> {
        let actors = inherited::usual(game, &ACTOR)?;
        let usual = inherited::usual(game, &[KIND])?;
        let rest = inherited::defaults(game)?;
        let rest = inherited::default(&rest, "defaultvalues", KIND);
        let soldiers = inherited::usual(game, &RADIUS)?;
        let none = HashMap::new();
        let mut assets = Assets::read(text, b"<CompositeUnitActor")?;
        let mut found = Self { scatter: Scatter::read(game), ..Self::default() };
        for line in assets.with_tag() {
            let Some(actor) = assets.whole(&line, &ACTOR, &actors) else { continue };
            let Some(own) = down(&actor, &["values", KIND]) else { continue };
            let Ok(soldier) = own.value("elementasset").trim().parse::<i64>() else { continue };
            let base = merged(rest, usual.get(actor.value("template")));
            let Some(own) = merged(base.as_ref(), Some(own)) else { continue };
            let of = assets.line(soldier);
            let radius = assets.whole(&of, &RADIUS, &soldiers);
            let radius =
                radius.and_then(|own| own.value("radiuselementcollision").trim().parse().ok());
            let Some(mut troop) = radius.and_then(|radius| troop(&own, radius)) else { continue };
            let visual = assets.whole(&of, &MODELS[..2], &none);
            troop.has_leader = visual.as_ref().is_some_and(|own| ships::is_on(own, "hasleader"));
            let wagon =
                assets.whole(&of, &WAGON, &none).filter(|own| ships::is_on(own, "hastrailer"));
            troop.models = models(visual.as_ref().and_then(|own| own.child(MODELS[2])), game);
            let name_of = |own: Vec<String>, guid: i64| {
                own.into_iter().next().unwrap_or_else(|| guid.to_string())
            };
            troop.name = name_of(assets.first(&line, name), line[0]);
            found.soldiers.insert(soldier, name_of(assets.first(&of, name), soldier));
            for (file, _) in &troop.models {
                if let Some(own) = &wagon {
                    found.wagons.insert(file.clone(), resolved("", own.value("modelpath")));
                }
                let all = found.of.entry(file.clone()).or_insert_with(|| vec![soldier]);
                // Many differ only in what they cost or do: the first of those is enough to choose.
                let alike =
                    |own: &Troop| Troop { name: troop.name.clone(), ..own.clone() } == troop;
                if !all.iter().filter_map(|own| found.all.get(own)).any(alike) {
                    all.push(line[0]);
                }
            }
            found.all.insert(line[0], troop);
        }
        Some(found)
    }

    /// The soldier of the file *cfg* and the troops made of them; nothing for another file.
    pub fn of(&self, cfg: &str) -> &[i64] {
        self.of.get(cfg).map_or(&[], Vec::as_slice)
    }

    /// What assets.xml calls a soldier or troop.
    pub fn name(&self, guid: i64) -> Option<&str> {
        self.all
            .get(&guid)
            .map(|own| &own.name)
            .or_else(|| self.soldiers.get(&guid))
            .map(String::as_str)
    }

    /// Puts the others of the troop *guid* around the soldier *cfg*; None: it stands alone.
    pub fn line_up(&self, cfg: &str, guid: Option<i64>, found: &mut Mounted) {
        if let Some(own) = self.wagons.get(cfg) {
            found.notes.push(format!("{own}, which it pulls: how it hangs there is not known"));
        }
        let Some(guid) = guid else { return };
        let Some(troop) = self.all.get(&guid).filter(|_| self.of(cfg).contains(&guid)) else {
            return;
        };
        let places = troop.places(self.scatter).unwrap_or_default();
        let Some((first, others)) = places.split_first() else {
            return found
                .notes
                .push(format!("{}: how it stands is NOT FOUND in the program", troop.name));
        };
        for (number, own) in others.iter().enumerate() {
            let label = format!("soldier {} of {}", number + 2, troop.name);
            let Some(file) = ships::always(&troop.models, &format!("{label} {cfg}")) else {
                return found.notes.push(format!("{}: its soldiers have no model", troop.name));
            };
            let place =
                Place { position: [0, 1, 2].map(|way| own[way] - first[way]), ..Place::default() };
            found.all.push(Mount { cfg: file.into(), place, joint: None, label });
        }
        found.told.push(format!("{}: {} stand around the opened one", troop.name, others.len()));
        if troop.has_leader {
            found.notes.push(format!("{}: its leader, at which place is not known", troop.name));
        }
        if troop.has_banner {
            found.notes.push(format!("{}: its banner, where it floats is not known", troop.name));
        }
    }
}

fn models(list: Option<&Node>, game: &Game) -> Vec<(String, f64)> {
    let items = list.into_iter().flat_map(|own| &own.children).filter(|own| own.name == "item");
    let all = items.map(|own| (resolved("", own.value("modelpath")), own.value("relativeweight")));
    let all = all.filter(|own| game.has(&own.0));
    // One that says no weight has 0 (0x14299508a): it is never drawn.
    all.filter_map(|(file, weight)| Some((file, weight.parse().ok().filter(|own| *own > 0.0)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::game::Which;
    use crate::mounts::Mounts;

    fn of(count: u32, per_row: u32) -> Troop {
        Troop { count, per_row, steps: [1.0, 2.0], ..Troop::default() }
    }

    #[test]
    fn a_row_fills_from_its_middle() {
        let across =
            |own: Troop| Vec::from_iter(own.places(None).unwrap().iter().map(|own| -own[2]));
        assert_eq!(across(of(5, 5)), [0.0, -1.0, 1.0, -2.0, 2.0]);
        assert_eq!(across(of(4, 4)), [0.5, -0.5, 1.5, -1.5]);
        let ahead: Vec<_> = of(5, 2).places(None).unwrap().iter().map(|own| own[0]).collect();
        assert_eq!(ahead, [0.0, 0.0, -2.0, -2.0, -4.0]);
    }

    /// What the program itself gave for the row 0 and the column 5.
    #[test]
    fn the_scatter_is_that_of_the_game() {
        let own = Scatter { angles: (628, 628.318_542), steps: (100, 100.0) }.of(0, 5);
        let near = |own: f64, is: f64| assert!((own * 0.12 - is).abs() < 1e-7, "{own} {is}");
        near(own[0], 0.022_306_241_1);
        near(own[1], 0.004_719_274_57);
    }

    /// Every troop, how it stands and what is missing.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn the_troops_of_the_game() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno117).unwrap();
        let text = game.bytes(catalogue::sources(game.which).assets).unwrap();
        let begun = std::time::Instant::now();
        let troops = Troops::read(&text, &game).unwrap();
        println!("TOOK {:?}, {:?}", begun.elapsed(), troops.scatter);
        assert_eq!(troops.scatter.map(|own| (own.angles.0, own.steps.0)), Some((628, 100)));
        let mounts = Mounts::read(&game).unwrap();
        let legion = troops.all.values().find(|own| own.name.contains("Legionary")).unwrap();
        assert_eq!((legion.count, legion.per_row), (44, 11));
        let mut all: Vec<_> = troops
            .all
            .iter()
            .filter(|own| troops.of.values().any(|of| of.contains(own.0)))
            .collect();
        all.sort_unstable_by_key(|own| own.0);
        for (guid, troop) in all {
            println!("TROOP {guid} {troop:?}");
            assert!(troop.count <= 80, "a second grid");
            let Some((file, _)) = troop.models.first() else { continue };
            let found = mounts.on(file, Some(*guid), &game);
            println!("  {} parts, {:?} {:?}", found.all.len(), found.told, found.notes);
            assert_eq!(found.all.len() + 1, troop.count as usize, "{file}");
            assert!(mounts.on(file, None, &game).all.is_empty(), "{file}: alone it is one");
            assert!(mounts.choices(file).contains(guid) && mounts.name(*guid) == Some(&troop.name));
        }
        let mut files: Vec<_> = troops.of.iter().collect();
        files.sort_unstable();
        for (file, own) in files {
            println!(
                "OF {file}: {:?}",
                own.iter().map(|own| troops.name(*own)).collect::<Vec<_>>()
            );
        }
    }
}
