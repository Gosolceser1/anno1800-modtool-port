//! The storeys of a skyscraper of Anno 1800: its .cfg is only the ground floor; its asset
//! (`FloorStackOwner`, read at 0x142245810) lists the floors above it and their roofs. Read again
//! by `checks`, 2026-12-27; what stacks them is 0x140d58820.
//!
//! There are three sizes of floors. The game begins with the big one and rolls before each floor,
//! the first one too: in 50 of 101 cases it goes on with the next smaller size (0x140d58afc). Of a
//! size it takes the entry with the number of the building's own look (0x140d58f02;
//! where it counts: `Assets::looks`). A floor stands
//! at the height that the dummy `nextFloor` of what is below it gives, in the middle; last the
//! roof of the topmost floor (0x140d58cf0).
//!
//! Ours, and told: the ground floor belongs to several levels, here it is the highest; and all
//! floors are big, the likeliest at each roll.
use std::collections::HashMap;

use crate::cfg::{Node, Place, resolved};
use crate::game::Game;
use crate::inherited::Assets;
use crate::mounts::{Mount, Mounted, dummies};
use crate::ships::down;

const NEXT: &str = "nextFloor";
/// The size with which the stack begins.
const FIRST: &str = "bigfloor";

/// What stands on one ground floor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stack {
    pub count: usize,
    pub floor: String,
    pub roof: String,
}

/// For each ground floor the highest stack that an asset of assets.xml, the *text*, puts on it.
pub fn read(text: &[u8], game: &Game) -> Option<HashMap<String, Stack>> {
    let mut assets = Assets::read(text, b"<FloorCount")?;
    let mut found: HashMap<String, Stack> = HashMap::new();
    for line in assets.with_tag() {
        let looks = assets.looks(&line);
        let own = assets.first(&line, |own| {
            down(own, &["values", "floorstackowner"]).cloned().into_iter().collect()
        });
        let Some(own) = own.first() else { continue };
        let looks = looks.into_iter().flat_map(|own| own.into_iter().enumerate());
        for (number, file) in looks.filter(|own| game.has(&own.1)) {
            let Some(stack) = stack(own, number) else { continue };
            let best = found.entry(file).or_default();
            if stack.count > best.count {
                *best = stack;
            }
        }
    }
    Some(found)
}

fn items(node: &Node) -> impl Iterator<Item = &Node> {
    node.children.iter().filter(|own| own.name == "item")
}

/// None: no floors, or none for the look with that *number*.
fn stack(own: &Node, number: usize) -> Option<Stack> {
    let count = own.value("floorcount").trim().parse().ok().filter(|own| *own > 0)?;
    let floor = items(down(own, &["components", FIRST, "floorvariations"])?).nth(number)?;
    let file = |name: &str| {
        Some(floor.value(name)).filter(|own| !own.is_empty()).map(|own| resolved("", own))
    };
    Some(Stack { count, floor: file("floorcfg")?, roof: file("roofcfg").unwrap_or_default() })
}

/// Puts the *stack* on the ground floor *cfg*.
pub fn pile(cfg: &str, stack: &Stack, game: &Game, found: &mut Mounted) {
    let next = |cfg: &str| {
        let all = dummies(cfg, game);
        all.iter().find(|own| own.0.eq_ignore_ascii_case(NEXT)).map(|own| own.1.position[1])
    };
    let (mut below, mut height) = (cfg.to_owned(), 0.0);
    let floors = (1..=stack.count).map(|number| (format!("floor {number}"), &stack.floor));
    for (label, file) in floors.chain([("roof".to_owned(), &stack.roof)]) {
        let Some(rise) = next(&below).filter(|_| game.has(file)) else {
            found.notes.push(format!("{label}: no model, or no place on what is below it"));
            return;
        };
        height += rise;
        let place = Place { position: [0.0, height, 0.0], ..Place::default() };
        found.all.push(Mount { cfg: file.clone(), place, joint: None, label });
        below = file.clone();
    }
    found.told.push(format!(
        "{} floors, the most it can have; the game draws how large each is, here all are big",
        stack.count
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::game::Which;
    use crate::mounts::Mounts;

    #[test]
    fn each_look_has_its_floors() {
        let item = |own: &str| {
            format!(
                "<Item><FloorCFG>data/{own}.cfg</FloorCFG><RoofCFG>data/{own}_roof.cfg</RoofCFG></Item>"
            )
        };
        let of = |count: &str| {
            let list = format!("{}{}", item("a"), item("b"));
            let text = format!(
                "<FloorCount>{count}</FloorCount><Components><BigFloor><FloorVariations>{list}</FloorVariations></BigFloor></Components>"
            );
            Node::read(&text)
        };
        let own = stack(&of("3"), 1).unwrap();
        assert_eq!(
            own,
            Stack { count: 3, floor: "data/b.cfg".into(), roof: "data/b_roof.cfg".into() }
        );
        assert_eq!((stack(&of("3"), 2), stack(&of("0"), 0), stack(&of(""), 0)), (None, None, None));
    }

    /// Every ground floor, and how high each floor stands.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn the_skyscrapers_of_the_game() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let all = read(&game.bytes(catalogue::sources(game.which).assets).unwrap(), &game).unwrap();
        let mounts = Mounts::read(&game).unwrap();
        let mut files: Vec<_> = all.iter().collect();
        files.sort_unstable_by_key(|own| own.0);
        for (file, stack) in files {
            let found = mounts.on(file, None, &game);
            let at: Vec<_> =
                found.all.iter().map(|own| (&own.label, own.place.position[1])).collect();
            println!("STACK {file}: {} of {}, {at:?} {:?}", stack.count, stack.floor, found.notes);
            assert_eq!(found.all.len(), stack.count + 1, "{file}");
        }
        assert!(!all.is_empty());
    }
}
