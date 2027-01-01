//! What the mods over a game change in its objects, by name: many mods bring no file of their own and only change what
//! the game's assets say. The lists are read by `patch/ops.rs`, which keeps the number of each asset it touches.
//! OURS: the games themselves tell nobody.
use std::collections::HashSet;

use crate::catalogue::sources;
use crate::cfg::{Node, resolved};
use crate::game::Game;
use crate::inherited::{Assets, files};

/// An asset that a mod changes or brings.
#[derive(Clone, Debug, PartialEq)]
pub struct Touched {
    pub guid: i64,
    /// As assets.xml calls it; the game's own name for it is in the catalogue.
    pub name: String,
    pub template: String,
    pub is_new: bool,
    /// The .cfg files that it names and that are there: its own, else those of the asset it is made after.
    pub files: Vec<String>,
    /// The mod that touched it first.
    pub whose: String,
}

/// The game's map editor shows these where nothing else stands for an object: they are the last that one wants to see.
const STANDS_IN: &str = "/placeholder/";

/// Every .cfg that an asset names anywhere: an animal's stands in its herd (`AnimalCFG`), that of somebody who walks in his
/// `CfgPath`.
fn named(asset: &Node, found: &mut Vec<String>) {
    for own in asset.children.iter().filter(|own| own.name != "asset") {
        if own.text.trim().to_lowercase().ends_with(".cfg") {
            found.push(resolved("", own.text.trim()));
        }
        named(own, found);
    }
}

/// The assets that the mods of *game* change, in the order of their changes, each once.
pub fn touched(game: &Game) -> Result<Vec<Touched>, String> {
    let name = sources(game.which).assets;
    let Some(own) = game.changed().find(|own| own.name().eq_ignore_ascii_case(name)) else {
        return Ok(Vec::new());
    };
    let told = own.told()?;
    if told.iter().all(|own| own.1.touched.is_empty()) {
        return Ok(Vec::new());
    }
    let text = own.bytes()?;
    let mut assets = Assets::read(&text, b"").ok_or_else(|| format!("{name}: not readable"))?;
    let (mut found, mut known) = (Vec::new(), HashSet::new());
    for (whose, told) in told {
        for own in &told.touched {
            let Ok(guid) = own.number.parse::<i64>() else { continue };
            if !known.insert(guid) {
                continue;
            }
            let line = assets.line(guid);
            // One that a later change took away again.
            let Some(node) = assets.node(guid) else { continue };
            let says = |path: &[&str]| {
                let own = path.iter().try_fold(node, |own, name| own.child(name));
                own.map_or_else(String::new, |own| own.text.clone())
            };
            let (name, template) = (says(&["values", "standard", "name"]), says(&["template"]));
            let mut files = assets.first(&line, |own| files(own, game));
            files.extend(assets.first(&line, |own| {
                let mut all = Vec::new();
                named(own, &mut all);
                all
            }));
            let mut known = HashSet::new();
            files.retain(|own| known.insert(own.clone()));
            files.retain(|own| game.pick(own).is_some());
            files.sort_by_key(|own| own.contains(STANDS_IN));
            let whose = whose.clone();
            found.push(Touched { guid, name, template, is_new: own.is_new, files, whose });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    #[ignore = "needs Anno 117 (ANNO_GAME) and mods that only change its settings (ANNO_MODS)"]
    fn a_mod_without_files_says_what_it_changes() {
        let game = std::env::var("ANNO_GAME").unwrap();
        for own in std::env::var("ANNO_MODS").unwrap().split(';') {
            let game = Game::open_with(Path::new(&game), &[own.into()]).unwrap();
            let all = touched(&game).unwrap();
            println!("{}: {} assets", game.mods()[0].title(), all.len());
            for own in &all {
                let first = own.files.first().map_or("no .cfg", |own| own);
                let new = if own.is_new { "NEW " } else { "" };
                let many = own.files.len();
                println!("  {new}{} {} [{}] {many}: {first}", own.guid, own.name, own.template);
            }
            assert!(!all.is_empty());
        }
    }
}
