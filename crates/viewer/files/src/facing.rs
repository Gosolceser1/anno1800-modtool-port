//! What the files of the games say of the side to which an object looks. No file calls it a front.
//!
//! What goes somewhere by itself, ships, wagons, people and animals: templates.xml says it, its
//! template has one of `properties`. In both games such a thing goes along +x of its own space,
//! each proven in its own exe. Anno 1800: the angle of the way is atan2(z1 - z0, x1 - x0)
//! (0x141c17392), it is kept in the object at +0x4c (0x140c19583), and 0x14106d9e0 makes the turn
//! about +y from half of it, with the lean of a walker as the only other angle. Anno 117: the
//! angle is kept at +0xa8 (0x143383d6e) and 0x143762fc0 makes the turn from half of it (0.5 at
//! 0x146323af0), the two other angles are 0. Neither adds a quarter. Not surveyed: whether a
//! shipped model is drawn along another axis than its template says.
//!
//! Anno 1800: its computer player lets the main building of a zoo, a museum and a garden look at the
//! middle of the city (0x141b90ce0). It turns it by no quarter when that lies at -x, by one at -z, by
//! two at +x and by three at +z, and further by what BuildingRotationOffset says of the building (read
//! at 0x14225fb50, a number since 0x1418c81af). So what has no entry there looks to -x. Anno 117 has
//! the same list, and it is empty (0x14294fe50, 0x143eed39e).
//!
//! Anno 117: who comes out of a building does so at one of its marks called feedback_door, any of
//! them (0x143d52593): `people::doors`.
use std::collections::{HashMap, HashSet};

use crate::cfg::Node;
use crate::game::Which;
use crate::plans::memmem;

const TURNS: [&[u8]; 2] = [b"<BuildingRotationOffset>", b"</BuildingRotationOffset>"];

/// What a template has whose objects move. The two games call the first one differently.
fn properties(which: Which) -> [&'static str; 3] {
    match which {
        Which::Anno1800 => ["walking", "trafficfeedbackunit", "animalbase"],
        Which::Anno117 => ["movement", "trafficfeedbackunit", "animalbase"],
    }
}

/// By the .cfg.
#[derive(Debug, Default)]
pub struct Facing {
    moves: HashSet<String>,
    turned: HashMap<String, u8>,
}

impl Facing {
    /// *own*: of each asset its GUID, its template and its .cfg files.
    pub fn read<'a>(
        which: Which,
        templates: &Node,
        assets: &[u8],
        own: impl Iterator<Item = (i64, &'a str, &'a [String])>,
    ) -> Self {
        let mut moving = HashSet::new();
        moves(templates, &properties(which), &mut moving);
        let quarters = match which {
            Which::Anno1800 => quarters(assets),
            Which::Anno117 => HashMap::new(),
        };
        let mut found = Self::default();
        for (guid, template, files) in own {
            if moving.contains(template) {
                found.moves.extend(files.iter().cloned());
            }
            if let Some(&turned) = quarters.get(&guid) {
                found.turned.extend(files.iter().map(|own| (own.clone(), turned)));
            }
        }
        found
    }

    /// Whether what this .cfg shows goes somewhere by itself: along +x then.
    pub fn moves(&self, cfg: &str) -> bool {
        self.moves.contains(&cfg.to_lowercase())
    }

    /// Anno 1800: by how many quarters its game turns the building with this .cfg to let it look
    /// to -x. None: it says nothing of it.
    pub fn turned(&self, cfg: &str) -> Option<u8> {
        self.turned.get(&cfg.to_lowercase()).copied()
    }
}

/// The names of the templates that have one of the *wanted* properties.
fn moves(node: &Node, wanted: &[&str], found: &mut HashSet<String>) {
    for one in &node.children {
        let own = one.child("properties").filter(|_| one.name == "template");
        if own.is_some_and(|own| own.children.iter().any(|own| wanted.contains(&own.name.as_str())))
        {
            found.insert(one.value("name").to_owned());
        }
        moves(one, wanted, found);
    }
}

/// What assets.xml says of buildings by their GUIDs: `_270` is three quarters.
fn quarters(assets: &[u8]) -> HashMap<i64, u8> {
    let list = memmem(assets, TURNS[0]).and_then(|at| {
        let rest = &assets[at..];
        Some(&rest[..memmem(rest, TURNS[1])? + TURNS[1].len()])
    });
    let node = Node::read(&String::from_utf8_lossy(list.unwrap_or_default()));
    let items = node.children.iter().flat_map(|own| &own.children);
    let quarter = |own: &Node| {
        let degrees: u32 = own.value("offset").strip_prefix('_')?.parse().ok()?;
        Some((own.value("building").parse().ok()?, (degrees / 90 % 4) as u8))
    };
    items.filter_map(quarter).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATES: &str = "<Groups><Group><Name>Units</Name>\
        <Template><Name>TradeShip</Name><Properties><Standard /><Walking /></Properties></Template>\
        <Template><Name>NavalUnit</Name><Properties><Movement /><Object /></Properties></Template>\
        <Template><Name>Herd</Name><Properties><AnimalBase /></Properties></Template>\
        <Group><Template><Name>House</Name><Properties><Object /></Properties></Template></Group>\
        </Group></Groups>";
    const ASSETS: &[u8] = b"<A><BuildingRotationOffset><Item><Building>7</Building>\
        <Offset>_270</Offset></Item><Item><Building>8</Building><Offset>_180</Offset></Item>\
        <Item><Building>9</Building></Item></BuildingRotationOffset></A>";

    fn read(which: Which) -> Facing {
        let files =
            ["ship", "boat", "cow", "museum", "garden"].map(|own| vec![format!("{own}.cfg")]);
        let templates = ["TradeShip", "NavalUnit", "Herd", "House", "House"];
        let own = [1, 2, 3, 8, 7].into_iter().zip(templates).zip(&files);
        let own = own.map(|((guid, template), files)| (guid, template, files.as_slice()));
        Facing::read(which, &Node::read(TEMPLATES), ASSETS, own)
    }

    #[test]
    fn each_game_has_its_own_word_for_what_moves() {
        let moving = |which| {
            let own = read(which);
            ["ship.cfg", "boat.cfg", "Cow.cfg", "museum.cfg"].map(|cfg| own.moves(cfg))
        };
        assert_eq!(moving(Which::Anno1800), [true, false, true, false]);
        assert_eq!(moving(Which::Anno117), [false, true, true, false]);
    }

    #[test]
    fn only_anno_1800_is_asked_for_the_turns_of_its_buildings() {
        let own = read(Which::Anno1800);
        let turned = ["museum.cfg", "garden.cfg", "ship.cfg"].map(|cfg| own.turned(cfg));
        assert_eq!(turned, [Some(2), Some(3), None]);
        assert_eq!(read(Which::Anno117).turned("museum.cfg"), None);
        assert!(quarters(b"<A></A>").is_empty());
    }
}
