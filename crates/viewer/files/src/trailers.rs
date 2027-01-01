//! What a vehicle pulls: the wagon behind the horse, the cage behind the animal handler (`Trailer`
//! of its asset; both games). The parts are .cfg files of their own. Read again in both exes by
//! `checks`, 2026-12-27; Anno 1800: the fields 0x142114700, which file 0x140dd22b0, where
//! 0x140dd2040 with 0x141c16020 and 0x141c15ba0; Anno 117: 0x142894cf0, 0x1437f75b0, 0x1437f7260,
//! 0x1404eb870.
//!
//! There are `TrailerCount` parts, none where nobody says how many (0x1421146d3, 0x142894c98). The
//! last one is of `TrailerEndPartCfgVariations`, those before it of
//! `TrailerMiddlePartCfgVariations`; without a list for the middle all are ends, without one for
//! the end all are middle ones. Each part hangs with the dummy at its front on the dummy at the
//! back of what is before it, in line with it. What is only for a vehicle that drives, how stiff
//! it follows, is not read.
//!
//! Which variation it is the game draws from the number of the vehicle, by `RelativeProbability`.
//! A file alone has no such number: here it is the likeliest, the first of several (ours, and
//! told).
use std::collections::HashMap;

use crate::cfg::{Node, Place, resolved};
use crate::game::{Game, Which};
use crate::inherited::{self, Assets};
use crate::mounts::{Mount, Mounted, dummies};
use crate::program::Program;
use crate::ships::down;

/// The only kind whose parts hang on dummies; a `Train…` has none that stand still behind it.
const COACH: &str = "Coach";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trailer {
    pub count: usize,
    pub kind: String,
    /// The files, each with its weight.
    pub middle: Vec<(String, i64)>,
    pub end: Vec<(String, i64)>,
}

/// The dummies at the back of what is before and at the front of the part.
fn hooks(which: Which) -> [&'static str; 2] {
    match which {
        Which::Anno1800 => ["joint_back", "joint_front"],
        Which::Anno117 => ["vehicle_back", "trailer_front"],
    }
}

/// For each .cfg what the first asset of assets.xml, the *text*, that shows it pulls.
pub fn read(text: &[u8], game: &Game) -> Option<HashMap<String, Trailer>> {
    let usual = inherited::usual(game, &["trailer"])?;
    let defaults = inherited::defaults(game)?;
    let kind = inherited::default(&defaults, "defaultvalues", "trailer")
        .map(|own| own.value("trailertype"));
    let weights = inherited::default(&defaults, "defaultcontainervalues", "trailer");
    let of = |own: &Node| trailer(own, kind.unwrap_or_default(), weights);
    let tags = b"<TrailerEndPartCfgVariations\n<TrailerMiddlePartCfgVariations\n<TrailerCount";
    let mut assets = Assets::read(text, tags)?;
    assets.with_templates(&usual, |own| of(own).count > 0);
    let mut found = HashMap::new();
    for line in assets.with_tag() {
        let own = assets.whole(&line, &["trailer"], &usual).as_ref().map(of);
        let Some(own) =
            own.filter(|own| own.count > 0 && !(own.middle.is_empty() && own.end.is_empty()))
        else {
            continue;
        };
        for file in assets.first(&line, |own| vehicles(own, game)) {
            found.entry(file).or_insert_with(|| own.clone());
        }
    }
    Some(found)
}

/// The files of a vehicle: one of the streets has a tag of its own for it.
fn vehicles(asset: &Node, game: &Game) -> Vec<String> {
    let own = down(asset, &["values", "trafficfeedbackunit"]).map(|own| own.value("cfgpath"));
    let own =
        own.filter(|own| !own.is_empty()).map(|own| resolved("", own)).filter(|own| game.has(own));
    let mut all = inherited::files(asset, game);
    all.extend(own);
    all
}

fn trailer(own: &Node, kind: &str, weights: Option<&Node>) -> Trailer {
    let list = |name: &str| {
        let usual =
            weights.and_then(|own| own.child(name)).map(|own| own.value("relativeprobability"));
        let one = |own: &Node| {
            let file = Some(own.value("cfgvariation")).filter(|own| !own.is_empty())?;
            let weight =
                Some(own.value("relativeprobability")).filter(|own| !own.is_empty()).or(usual);
            Some((resolved("", file), weight?.trim().parse().ok()?))
        };
        let items = own.child(name).into_iter().flat_map(|own| &own.children);
        items.filter(|own| own.name == "item").filter_map(one).collect()
    };
    let said = own.value("trailertype").trim();
    Trailer {
        count: own.value("trailercount").trim().parse().unwrap_or(0),
        kind: if said.is_empty() { kind } else { said }.trim().to_owned(),
        middle: list("trailermiddlepartcfgvariations"),
        end: list("trailerendpartcfgvariations"),
    }
}

impl Trailer {
    /// The files that the part number *at* can be.
    fn choices(&self, at: usize) -> &[(String, i64)] {
        let is_end = self.middle.is_empty() || !self.end.is_empty() && at + 1 == self.count;
        if is_end { &self.end } else { &self.middle }
    }
}

/// The likeliest one, the first of several; None: none can come.
fn likeliest(all: &[(String, i64)]) -> Option<&str> {
    let most = all.iter().map(|own| own.1).max().filter(|own| *own > 0)?;
    all.iter().find(|own| own.1 == most).map(|own| own.0.as_str())
}

/// Anno 1800: hooks on the wrong side change it. The least x that the front of a part has then, and the most that the
/// back has: 0x141c16020, two numbers behind these instructions, read 2026-12-27. None: NOT FOUND.
fn sides(game: &Game) -> Option<[f64; 2]> {
    let program = Program::open(&game.exe()).ok()?;
    let number = |at, form| {
        let (at, code) = program.located(at, form)?;
        let way =
            code.windows(4).position(|own| own[..2] == [0x0F, 0x10] || own[..2] == [0x0F, 0x5D])?
                + 3;
        let step = i32::from_le_bytes(code.get(way..way + 4)?.try_into().ok()?);
        let place = (at + way as u64 + 4).checked_add_signed(step.into())?;
        Some(f64::from(f32::from_le_bytes(program.exactly(place)?)))
    };
    Some([
        number(0x1_41C1_6046, "f3 0f 10 05 ?? ?? ?? ?? 0f 57 d3 f3 0f 5f c2 f3 0f 11 41 0c")?,
        number(0x1_41C1_6067, "f3 0f 5d 05 ?? ?? ?? ?? f3 0f 11 41 04")?,
    ])
}

/// The x of the *back* and of the *front* as they count: on the right *sides* of what they belong to.
fn mended([back, front]: [f64; 2], [least, most]: [f64; 2]) -> [f64; 2] {
    [
        if back >= 0.0 { most.min(-back) } else { back },
        if front <= 0.0 { least.max(-front) } else { front },
    ]
}

/// Where a part stands whose front has the x *front* behind something at *before* whose back is at *back*, x and z each.
/// All look along x. The z of the front never counts (0x141c16031, 0x1437f7451).
fn behind(before: [f64; 2], back: [f64; 2], front: f64) -> [f64; 2] {
    [before[0] + back[0] - front, before[1] + back[1]]
}

/// Puts what the vehicle *cfg* pulls behind it.
pub fn hang(cfg: &str, own: &Trailer, game: &Game, found: &mut Mounted) {
    if !own.kind.eq_ignore_ascii_case(COACH) {
        found.notes.push(format!("{} parts of a {} are not placed", own.count, own.kind));
        return;
    }
    let hooks = hooks(game.which);
    let hook = |cfg: &str, number: usize| {
        let all = dummies(cfg, game);
        let own = all
            .iter()
            .find(|own| own.0.eq_ignore_ascii_case(hooks[number]))
            .map(|own| own.1.position);
        // Without the dummy it is as far off as the vehicle is large: 1, as nothing makes it larger here.
        let side = if number == 0 { -1.0 } else { 1.0 };
        own.map_or([side, 0.0], |own| [own[0], own[2]])
    };
    let (mut before, mut at) = (cfg.to_owned(), [0.0; 2]);
    for number in 0..own.count {
        let choices = own.choices(number);
        let Some(file) = likeliest(choices).filter(|own| game.has(own)) else {
            found.notes.push(format!("no model for part {} behind it", number + 1));
            return;
        };
        let (mut back, mut front) = (hook(&before, 0), hook(file, 1));
        if game.which == Which::Anno1800 && (back[0] >= 0.0 || front[0] <= 0.0) {
            let Some(sides) = sides(game) else {
                found.notes.push(format!(
                    "{file}: hooks on the wrong side, what the game does then is NOT FOUND"
                ));
                return;
            };
            [back[0], front[0]] = mended([back[0], front[0]], sides);
        }
        at = behind(at, back, front[0]);
        if choices.len() > 1 {
            found.told.push(format!("behind it: one of {}, the game draws which", choices.len()));
        }
        let place = Place { position: [at[0], 0.0, at[1]], ..Place::default() };
        let label = format!("part {} that it pulls", number + 1);
        found.all.push(Mount { cfg: file.to_owned(), place, joint: None, label });
        before = file.to_owned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::mounts::Mounts;

    fn node(count: &str, lists: &[(&str, &[&str])]) -> Node {
        let list = |own: &(&str, &[&str])| {
            let item = |own: &&str| format!("<Item><CfgVariation>data/{own}</CfgVariation></Item>");
            let items: String = own.1.iter().map(item).collect();
            format!("<Trailer{0}PartCfgVariations>{items}</Trailer{0}PartCfgVariations>", own.0)
        };
        Node::read(&format!("{count}{}", lists.iter().map(list).collect::<String>()))
    }

    #[test]
    fn the_last_part_is_the_end() {
        let weight = "<RelativeProbability>10</RelativeProbability>";
        let usual = Node::read(&format!(
            "<TrailerMiddlePartCfgVariations>{weight}</TrailerMiddlePartCfgVariations>\
             <TrailerEndPartCfgVariations>{weight}</TrailerEndPartCfgVariations>"
        ));
        let of = |lists: &[(&str, &[&str])]| {
            let own =
                trailer(&node("<TrailerCount>3</TrailerCount>", lists), "Coach", Some(&usual));
            assert_eq!(own.kind, "Coach");
            (0..own.count)
                .map(|at| likeliest(own.choices(at)).map(String::from))
                .collect::<Vec<_>>()
        };
        let file = |own: &str| Some(format!("data/{own}"));
        assert_eq!(
            of(&[("Middle", &["m"]), ("End", &["e", "f"])]),
            [file("m"), file("m"), file("e")]
        );
        assert_eq!(of(&[("End", &["e"])]), [file("e"), file("e"), file("e")]);
        assert_eq!(of(&[("Middle", &["m"])]), [file("m"), file("m"), file("m")]);
        // Nobody says how many: none.
        assert_eq!(trailer(&node("", &[("End", &["e"])]), "Coach", Some(&usual)).count, 0);
        assert_eq!(likeliest(&[("a".into(), 1), ("b".into(), 5), ("c".into(), 5)]), Some("b"));
        assert_eq!(likeliest(&[("a".into(), 0)]), None);
    }

    #[test]
    fn one_behind_the_other() {
        let first = behind([0.0; 2], [-2.0, 0.1], 0.5);
        assert_eq!(first, [-2.5, 0.1]);
        assert_eq!(behind(first, [-1.0, 0.0], 0.5), [-4.0, 0.1]);
    }

    #[test]
    fn hooks_on_the_wrong_side_change_it() {
        let of = |back, front| mended([back, front], [0.1, -0.1]);
        assert_eq!(of(-2.0, 0.5), [-2.0, 0.5]);
        assert_eq!(of(2.0, -0.5), [-2.0, 0.5]);
        assert_eq!(of(0.0, 0.0), [-0.1, 0.1]);
    }

    /// Every vehicle that pulls something, and what is behind it.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn the_wagons_of_the_games() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let all =
                read(&game.bytes(catalogue::sources(game.which).assets).unwrap(), &game).unwrap();
            let begun = std::time::Instant::now();
            let mounts = Mounts::read(&game).unwrap();
            println!("READ {:?}: all that is mounted in {:?}", game.which, begun.elapsed());
            let mut files: Vec<_> = all.iter().collect();
            files.sort_unstable_by_key(|own| own.0);
            let mut none = 0;
            for (file, own) in files {
                let found = mounts.on(file, None, &game);
                let at: Vec<_> = found
                    .all
                    .iter()
                    .map(|own| (own.cfg.rsplit('/').next(), own.place.position))
                    .collect();
                let has = |cfg: &str, hook: usize| {
                    dummies(cfg, &game)
                        .iter()
                        .any(|own| own.0.eq_ignore_ascii_case(hooks(game.which)[hook]))
                };
                let hooked = (has(file, 0), found.all.iter().all(|own| has(&own.cfg, 1)));
                println!(
                    "PULLS {file}: {} {at:?}, dummies {hooked:?}, {:?} {:?}",
                    own.kind, found.told, found.notes
                );
                none += usize::from(found.all.is_empty());
            }
            if game.which == Which::Anno1800 {
                let [least, most] = sides(&game).unwrap();
                println!("SIDES {least} {most}");
                assert!(least > 0.0 && most == -least);
            }
            println!("PULLS {:?}: {} files, {none} show nothing", game.which, all.len());
            assert!(!all.is_empty());
        }
    }
}
