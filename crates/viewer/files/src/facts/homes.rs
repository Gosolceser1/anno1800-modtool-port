//! Who lives in which house, as assets.xml has it: each house names its .cfg files and the population that lives in it.
//! The twin of `of` in app/people_names.py, without the tiers.
use super::entry::Entry;
use super::has;
use crate::cfg::resolved;
use crate::game::Which;

/// A file of a house.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Home {
    /// Lower case, with "/".
    pub cfg: String,
    /// The name of the population.
    pub lives: String,
    /// The name of the house, "" without one.
    pub house: String,
}

/// The field that names the population, and its tag: each game's own (`HOMES` in app/asset_facts_*.py).
fn field(which: Which) -> (&'static str, &'static [u8]) {
    match which {
        Which::Anno1800 => ("residence7/populationlevel7", b"<PopulationLevel7>"),
        Which::Anno117 => ("residence7/populationlevel", b"<PopulationLevel>"),
    }
}

/// Those of an *entry* whose own *text* names a population: one for every file in it.
pub(super) fn of(entry: &Entry, text: &[u8]) -> Vec<Home> {
    let (path, tag) = field(entry.which());
    if !has(text, tag) {
        return Vec::new();
    }
    let lives = entry.name_of(&entry.value(path));
    if lives.is_empty() {
        return Vec::new();
    }
    let house = entry.name();
    let home = |cfg| Home { cfg, lives: lives.clone(), house: house.clone() };
    files(&String::from_utf8_lossy(text)).into_iter().map(home).collect()
}

/// Every .cfg between two tags.
fn files(text: &str) -> Vec<String> {
    let texts = text.split('>').skip(1).filter_map(|own| own.split_once('<'));
    let files =
        texts.map(|own| own.0.trim()).filter(|own| own.to_ascii_lowercase().ends_with(".cfg"));
    files.map(|own| resolved("", own)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_of_an_entry_is_found() {
        let text = "<Filename>data\\A\\b.cfg</Filename><Name>x</Name><F> data/c.CFG </F>";
        assert_eq!(files(text), ["data/a/b.cfg", "data/c.cfg"]);
    }

    /// Reads the installed games.
    #[test]
    #[ignore]
    fn of_the_games() {
        for name in ["Anno 1800", "Anno 117 - Pax Romana"] {
            let folder =
                std::path::Path::new("C:/Program Files (x86)/Steam/steamapps/common").join(name);
            let book =
                crate::facts::Book::read(&crate::game::Game::open(&folder).unwrap()).unwrap();
            let all = book.homes();
            let lives: std::collections::BTreeSet<_> = all.iter().map(|own| &own.lives).collect();
            println!("{name}: {} rows, {lives:?}, first {:?}", all.len(), all.first());
            assert!(!all.is_empty());
        }
    }
}
