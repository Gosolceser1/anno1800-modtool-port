//! Who and what stands on a building of Anno 117: the catapults of a harbour, the archers of a tower. Its asset lists
//! them (`Unit/Actor/SingleUnitActor/PreConfiguredElements`), each with the dummy of the .ifo that it stands on.
//!
//! `HidesElementsWhenOutOfCombat`: they are only there in a fight, as at the towers and gates of walls; `AlwaysHide`:
//! one of them never is. What of it an asset does not say stands in its template. The game reads all of it at
//! 0x14282abd0 and 0x14282a790 (2026-12-27); INFERRED from the names: what it does with the two switches.
use std::collections::HashMap;

use crate::cfg::{Node, resolved};
use crate::game::Game;
use crate::inherited::{self, Assets};
use crate::ships::{down, is_on};

const ACTOR: [&str; 4] = ["unit", "actor", "values", "singleunitactor"];

/// Those on one building.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crew {
    /// The number of each, and the dummy that it stands on.
    pub all: Vec<(i64, String)>,
    /// They are only there while there is a fight.
    pub hides: bool,
}

/// For each .cfg those of the first asset of assets.xml, the *text*, that shows it.
pub fn read(text: &[u8], game: &Game) -> Option<HashMap<String, Crew>> {
    let usual = inherited::usual(game, &ACTOR)?;
    let mut assets = Assets::read(text, b"<PreConfiguredElements")?;
    assets.with_templates(&usual, |own| !crew(own).all.is_empty());
    let mut found = HashMap::new();
    for line in assets.with_tag() {
        let actor = assets.whole(&line, &ACTOR, &usual);
        let Some(crew) = actor.as_ref().map(crew).filter(|own| !own.all.is_empty()) else {
            continue;
        };
        // The gate of a wall says itself which file they stand on. Else the first is the building; others are its
        // ruins and its smoke.
        let mut shown = assets.first(&line, stood_on);
        shown.extend(assets.first(&line, |own| inherited::files(own, game)));
        if let Some(file) = shown.into_iter().next() {
            found.entry(file).or_insert(crew);
        }
    }
    Some(found)
}

/// The files of the gate of a wall that units stand on; its own .cfg is an empty one.
fn stood_on(asset: &Node) -> Vec<String> {
    let list = down(asset, &["values", "meshgraphstyle", "additionalconfigs"]);
    let items = list.into_iter().flat_map(|own| &own.children);
    let files =
        items.filter(|own| is_on(own, "useforunitplacement")).map(|own| own.value("configfile"));
    files.filter(|own| !own.is_empty()).map(|own| resolved("", own)).collect()
}

/// The gate in a wall of Anno 117: for each .cfg of such an asset the file of the gate (`MeshGraphStyle/
/// AdditionalConfigs`, items read at 0x14b1b26f0). The game puts it at `Position` between the two ends of its piece of
/// wall (0x14248d570); it is in the middle in all of them, so here it stands in the middle of the object.
pub fn gates(text: &[u8], game: &Game) -> Option<HashMap<String, String>> {
    let mut assets = Assets::read(text, b"<AdditionalConfigs")?;
    let gate = |own: &Node| {
        let list = down(own, &["values", "meshgraphstyle", "additionalconfigs"]);
        let files =
            list.into_iter().flat_map(|own| &own.children).map(|own| own.value("configfile"));
        files.filter(|own| !own.is_empty()).map(|own| resolved("", own)).collect::<Vec<_>>()
    };
    let mut found = HashMap::new();
    for line in assets.with_tag() {
        let Some(gate) = assets.first(&line, gate).into_iter().next() else { continue };
        for file in assets.first(&line, |own| inherited::files(own, game)) {
            found.entry(file).or_insert_with(|| gate.clone());
        }
    }
    Some(found)
}

fn crew(actor: &Node) -> Crew {
    let list = actor.child("preconfiguredelements").into_iter().flat_map(|own| &own.children);
    let shown = list.filter(|own| own.name == "item" && !is_on(own, "alwayshide"));
    let one =
        |own: &Node| Some((own.value("elementasset").parse().ok()?, own.value("dummyname").into()));
    Crew {
        all: shown.filter_map(one).collect(),
        hides: is_on(actor, "hideselementswhenoutofcombat"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::game::Which;
    use crate::mounts::Mounts;

    #[test]
    fn who_is_always_hidden_is_not_there() {
        let item = |id: i64, more: &str| {
            format!(
                "<Item><ElementAsset>{id}</ElementAsset><DummyName>element0{id}</DummyName>{more}</Item>"
            )
        };
        let list = [
            item(1, "<AlwaysHide>1</AlwaysHide>"),
            item(2, ""),
            item(3, "<AlwaysHide>0</AlwaysHide>"),
        ];
        let text = format!("<PreConfiguredElements>{}</PreConfiguredElements>", list.concat());
        let own = crew(&Node::read(&text));
        assert_eq!(own.all, [(2, "element02".to_owned()), (3, "element03".to_owned())]);
        assert!(!own.hides);
        let text = format!("{text}<HidesElementsWhenOutOfCombat>1</HidesElementsWhenOutOfCombat>");
        assert!(crew(&Node::read(&text)).hides);
    }

    #[test]
    fn a_gate_says_on_which_file_its_archers_stand() {
        let item = |file: &str, on: u8| {
            format!(
                "<Item><ConfigFile>data/{file}.cfg</ConfigFile><UseForUnitPlacement>{on}</UseForUnitPlacement></Item>"
            )
        };
        let text = [item("door", 0), item("gate", 1)].concat();
        let text = format!(
            "<Asset><Values><MeshGraphStyle><AdditionalConfigs>{text}</AdditionalConfigs></MeshGraphStyle></Values></Asset>"
        );
        let node = Node::read(&text);
        assert_eq!(stood_on(node.child("asset").unwrap_or(&node)), ["data/gate.cfg"]);
    }

    /// Each piece of wall with a gate, and all that is shown on it.
    #[test]
    #[ignore = "needs the installed game"]
    fn walls_have_their_gates() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno117).unwrap();
        let gates =
            gates(&game.bytes(catalogue::sources(game.which).assets).unwrap(), &game).unwrap();
        let mounts = Mounts::read(&game).unwrap();
        let mut files: Vec<_> = gates.iter().collect();
        files.sort_unstable();
        for (file, gate) in files {
            let models =
                crate::cfg::Node::read(&String::from_utf8_lossy(&game.bytes(file).unwrap()));
            let mut own = Vec::new();
            crate::parts::gather(&models, "model", &mut own);
            let found = mounts.on(file, None, &game);
            let shown: Vec<_> =
                found.all.iter().filter_map(|own| own.cfg.rsplit('/').next()).collect();
            println!(
                "GATE {file}: {} models of its own, {gate}, {shown:?}, {:?} {:?}",
                own.len(),
                found.told,
                found.notes
            );
            assert!(game.has(gate), "{gate}");
        }
        assert!(!gates.is_empty());
    }

    /// Each building with such a list, and what of it is shown.
    #[test]
    #[ignore = "needs the installed game"]
    fn harbours_have_their_catapults() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno117).unwrap();
        let text = game.bytes(catalogue::sources(game.which).assets).unwrap();
        let mounts = Mounts::read(&game).unwrap();
        let crews = read(&text, &game).unwrap();
        let mut files: Vec<_> = crews.iter().collect();
        files.sort_unstable_by_key(|own| own.0);
        for (file, crew) in files {
            let found = mounts.on(file, None, &game);
            let shown: Vec<_> =
                found.all.iter().filter_map(|own| own.cfg.rsplit('/').next()).collect();
            println!(
                "CREW {file}: {} listed, {:?}, {shown:?}, {:?}",
                crew.all.len(),
                found.told,
                found.notes
            );
            assert_eq!(shown.len(), crew.all.len(), "{file}");
            assert_eq!(
                (found.notes.len(), found.told.len()),
                (0, usize::from(crew.hides)),
                "{file}"
            );
            found.all.iter().for_each(|own| assert!(game.has(&own.cfg), "{}", own.cfg));
        }
        let harbour = "data/base/graphics/roman/buildings/harbor/kontor_01/kontor_01.cfg";
        let gun = "data/base/graphics/roman/units/army/onager/onager.cfg";
        assert!(mounts.on(harbour, None, &game).all.iter().any(|own| own.cfg == gun));
        // The ships have theirs as modules; what is missing on one is told.
        let mut hulls: Vec<_> =
            game.names().filter(|own| !mounts.ships.of(own).is_empty()).collect();
        hulls.sort_unstable();
        for hull in hulls {
            for &ship in mounts.ships.of(hull) {
                let found = mounts.on(hull, Some(ship), &game);
                let is_gun = |own: &&crate::mounts::Mount| {
                    ["scorpion", "catapult", "onager", "ballista"].iter().any(|word| {
                        own.cfg.rsplit('/').next().is_some_and(|own| own.contains(word))
                    })
                };
                let guns = found.all.iter().filter(is_gun).count();
                println!(
                    "SHIP {ship} on {hull}: {} parts, {guns} guns, {:?}",
                    found.all.len(),
                    found.notes
                );
            }
        }
    }
}
