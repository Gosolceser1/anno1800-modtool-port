//! The files that an object needs: its .cfg, those that it hangs into itself, and the models, pictures, props and
//! effects that they name.
//!
//! The twin of `_collect_dependencies` in app/anno_rda_extract.py, with two differences: a name counts also when it is
//! relative to the .cfg, and Anno 117 gets the copy of a .cfg that it loads in place of the named one.
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use crate::cfg::{Node, resolved};
use crate::game::Game;
use crate::nodes::rocks::{Rock, rocks};

const PICTURES: [&str; 7] = ["bmp", "jpg", "png", "psd", "tga", "tif", "tiff"];
const OTHERS: [&str; 10] = ["bfg", "cf7", "cfg", "dds", "fbx", "fc", "ifo", "pfx", "prp", "rdm"];
const EFFECT: &str = "rdp";
/// Files with the name of the .cfg that belong to it without being named.
const BESIDE: [&str; 5] = ["ifo", "fc", "cf7", "bfg", "prp"];

/// Which of the sizes of a picture, that the game ships as files of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pictures {
    #[default]
    Full,
    Medium,
    Small,
    Every,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Needs {
    /// In lower case.
    pub files: BTreeSet<String>,
    pub cfgs: usize,
    /// What could not be read, and why: files that only it names are not among the others.
    pub unread: Vec<(String, String)>,
}

fn ending(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, kind)| kind)
}

/// A .cfg or a .prp: it can name others.
pub(super) fn names_others(name: &str) -> bool {
    matches!(ending(name), "cfg" | "prp")
}

/// The files of a picture that *found* is one size of.
fn sizes(game: &Game, found: String, which: Pictures) -> Vec<String> {
    let Some(stem) = found.strip_suffix(".dds") else { return vec![found] };
    let stem = ["_0", "_1", "_2"].iter().find_map(|end| stem.strip_suffix(end)).unwrap_or(stem);
    let order: &[&str] = match which {
        Pictures::Full => return vec![found],
        Pictures::Medium => &["_1", "_0", "", "_2"],
        Pictures::Small => &["_2", "_1", "_0", ""],
        Pictures::Every => &["", "_0", "_1", "_2", "_3"],
    };
    let mut own = order.iter().map(|end| format!("{stem}{end}.dds")).filter(|name| game.has(name));
    if which == Pictures::Every {
        let all: Vec<String> = own.collect();
        return if all.is_empty() { vec![found] } else { all };
    }
    vec![own.next().unwrap_or(found)]
}

/// Whether the ending of *name* is one of these.
fn is_one(name: &str, endings: &[&str]) -> bool {
    let own = ending(name);
    endings.iter().any(|one| own.eq_ignore_ascii_case(one))
}

/// The files that the elements of a .cfg or .prp name, each once. The texts are those that `Node::read` gives them;
/// only, no tree is made of the many that name no file: the list of a game asks up to 19,000 files.
fn named(text: &str) -> HashSet<&str> {
    let mut found = HashSet::new();
    let mut rest = text;
    // The text of an element is the first that stands in it, before what it holds.
    let mut is_open = true;
    while let Some(start) = rest.find('<') {
        let (before, tag) = rest.split_at(start);
        let before = before.trim();
        if is_open && !before.is_empty() {
            is_open = false;
            if is_one(before, &PICTURES) || is_one(before, &OTHERS) || is_one(before, &[EFFECT]) {
                found.insert(before);
            }
        }
        if let Some(comment) = tag.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let Some(end) = tag.find('>') else { break };
        let inside = &tag[1..end];
        rest = &tag[end + 1..];
        if !inside.starts_with(['?', '!']) {
            // The group of a material, `<Normal [ModelCommon]>`, is its text.
            is_open = !inside.starts_with('/') && !inside.ends_with('/') && !inside.contains(" [");
        }
    }
    found
}

/// What single files name.
pub(super) struct Search<'a> {
    game: &'a Game,
    pictures: Pictures,
    /// What a rock takes from its effect, read when the first one is there. None: that is not asked for.
    rocks: Option<&'a OnceLock<Vec<Rock>>>,
    found: Needs,
}

impl<'a> Search<'a> {
    pub(super) fn new(
        game: &'a Game,
        pictures: Pictures,
        rocks: Option<&'a OnceLock<Vec<Rock>>>,
    ) -> Self {
        Self { game, pictures, rocks, found: Needs::default() }
    }

    fn names(&mut self, file: &str, text: &str) {
        for named in named(text) {
            let found = self.game.pick(&resolved(file, named));
            let which = if is_one(named, &PICTURES) { self.pictures } else { Pictures::Full };
            let found = found.into_iter().flat_map(|own| sizes(self.game, own, which));
            self.found.files.extend(found);
        }
    }

    /// A rock that leaves a texture out gets that of its effect.
    fn rock(&mut self, root: &Node) {
        fn gather<'a>(own: &'a Node, all: &mut HashMap<&'a str, &'a str>) {
            all.insert(&own.name, own.text.trim());
            own.children.iter().for_each(|one| gather(one, all));
        }
        let Some(rocks) = self.rocks else { return };
        let mut all = HashMap::new();
        gather(root, &mut all);
        let value = |name: &str| all.get(name.to_lowercase().as_str()).copied().unwrap_or("");
        if !value("type").eq_ignore_ascii_case("terrain") {
            return;
        }
        // Why it is not found is said where the shader is handed to Blender.
        let rocks = rocks.get_or_init(|| self::rocks(self.game).unwrap_or_default()).iter();
        let named = rocks.flat_map(|own| own.default_textures(value));
        let found = named.filter_map(|name| self.game.pick(name));
        self.found.files.extend(found.flat_map(|own| sizes(self.game, own, self.pictures)));
    }

    /// What *file*, a .cfg or .prp with those *bytes*, names itself and what belongs to it by its name.
    pub(super) fn of(mut self, file: &str, bytes: &[u8]) -> Needs {
        let text = String::from_utf8_lossy(bytes);
        if !text.trim_start_matches('\u{feff}').trim_start().starts_with('<') {
            self.found.unread.push((file.into(), "it is no text".into()));
            return self.found;
        }
        self.names(file, &text);
        if self.rocks.is_some() && file.ends_with(".prp") {
            self.rock(&Node::read(&text));
        }
        let Some(stem) = file.strip_suffix(".cfg") else { return self.found };
        self.found.cfgs += 1;
        let loaded = self.game.loaded_cfg(file);
        if loaded != file {
            self.found.files.insert(loaded);
        }
        let twin = match stem.split_once('/') {
            Some(("data", rest)) => Some(format!("shared/{rest}")),
            Some(("shared", rest)) => Some(format!("data/{rest}")),
            _ => None,
        };
        for stem in [Some(stem.to_string()), twin].into_iter().flatten() {
            let beside = BESIDE.map(|kind| format!("{stem}.{kind}"));
            self.found.files.extend(beside.into_iter().filter(|own| self.game.has(own)));
        }
        self.found
    }
}

/// What the *roots* need, each a .cfg or a folder with some.
pub fn needs(game: &Game, roots: &[impl AsRef<str>], pictures: Pictures) -> Needs {
    let (mut all, mut left) = (Needs::default(), Vec::new());
    let takes = |all: &mut Needs, left: &mut Vec<String>, file: String| {
        if all.files.insert(file.clone()) && names_others(&file) {
            left.push(file);
        }
    };
    for root in roots {
        let root = root.as_ref().replace('\\', "/").to_lowercase();
        let root = root.trim_matches('/');
        if root.ends_with(".cfg") {
            game.pick(root).into_iter().for_each(|file| takes(&mut all, &mut left, file));
        } else {
            let below = format!("{root}/");
            let is_own = |name: &&str| name.starts_with(&below) && name.ends_with(".cfg");
            game.names().filter(is_own).for_each(|name| takes(&mut all, &mut left, name.into()));
        }
    }
    let rocks = OnceLock::new();
    // Those that were found last are read together: what is packed together is unpacked once.
    while !left.is_empty() {
        let names = |file: &str, bytes: &[u8]| {
            Search::new(game, pictures, Some(&rocks)).of(&file.to_lowercase(), bytes)
        };
        for (file, own) in game.each_named(std::mem::take(&mut left).iter(), names) {
            match own {
                Ok(own) => {
                    all.cfgs += own.cfgs;
                    all.unread.extend(own.unread);
                    own.files.into_iter().for_each(|file| takes(&mut all, &mut left, file));
                }
                Err(why) => all.unread.push((file, why)),
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same by the tree of all elements.
    fn by_tree<'a>(own: &'a Node, found: &mut HashSet<&'a str>) {
        let kind = ending(own.text.trim()).to_lowercase();
        let kinds = PICTURES.iter().chain(&OTHERS).chain([&EFFECT]);
        if kinds.into_iter().any(|own| *own == kind) {
            found.insert(own.text.trim());
        }
        own.children.iter().for_each(|one| by_tree(one, found));
    }

    #[test]
    fn a_text_names_what_its_elements_say() {
        let text = "<A><F> a/x.CFG </F><F>a/x.CFG</F><!-- <F>no.dds</F> --><N [M]>no.dds</N>\
            <T>x.psd<B/>no.dds</T><T><B>1</B>no.dds</T><E><!-- y -->y.rdp</E><W>word</W></A>";
        assert_eq!(named(text), HashSet::from(["a/x.CFG", "x.psd", "y.rdp"]));
        let tree = Node::read(text);
        let mut own = HashSet::new();
        by_tree(&tree, &mut own);
        assert_eq!(named(text), own);
    }

    /// ANNO_GAMES: folders, `;` between them.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn every_file_names_what_its_tree_does() {
        for path in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(path.as_ref()).unwrap();
            let all: Vec<String> =
                game.names().filter(|own| names_others(own)).map(str::to_string).collect();
            let found = game.each_named(all.iter(), |_, bytes| {
                let text = String::from_utf8_lossy(bytes);
                let (tree, mut own) = (Node::read(&text), HashSet::new());
                by_tree(&tree, &mut own);
                (named(&text) == own, own.len())
            });
            let is_bad = |own: &&(String, Result<(bool, usize), String>)| {
                own.1.as_ref().is_ok_and(|own| !own.0)
            };
            let bad: Vec<_> = found.iter().filter(is_bad).collect();
            let names: usize = found.iter().filter_map(|own| Some(own.1.as_ref().ok()?.1)).sum();
            let unread = found.iter().filter(|own| own.1.is_err()).count();
            println!(
                "SAID {path}: {} files, {names} names, {unread} not read, {} not alike {:?}",
                found.len(),
                bad.len(),
                bad.first()
            );
            assert!(bad.is_empty() && names > 0);
        }
    }

    /// ANNO_MODS as in `patch::changed`: what the .cfg files of each mod name that neither it nor the game has.
    #[test]
    #[ignore = "needs the games, and mods in ANNO_MODS"]
    fn what_a_mod_names_is_there() {
        for own in std::env::var("ANNO_MODS").unwrap().split(';').map(std::path::PathBuf::from) {
            for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
                let Ok(game) = Game::open_with(folder.as_ref(), std::slice::from_ref(&own)) else {
                    continue;
                };
                let is_own = |name: &&str| ending(name) == "cfg" && game.is_modded(name);
                let cfgs: Vec<String> = game.names().filter(is_own).map(String::from).collect();
                if cfgs.is_empty() {
                    continue;
                }
                let (mut all, mut lost) = (HashSet::new(), HashMap::<String, usize>::new());
                for cfg in &cfgs {
                    let text = game.bytes(cfg).unwrap();
                    let text = String::from_utf8_lossy(&text);
                    for one in named(&text).into_iter().map(|own| resolved(cfg, own)) {
                        if game.pick(&one).is_none() {
                            *lost.entry(one.clone()).or_default() += 1;
                        }
                        all.insert(one);
                    }
                }
                let file = own.file_name().unwrap_or_default().display();
                let which = game.which;
                println!("{file} over {which:?}: {} .cfg name {} files", cfgs.len(), all.len());
                let mut lost: Vec<_> = lost.into_iter().collect();
                lost.sort_unstable();
                println!("  {} of them are not there", lost.len());
                lost.iter().for_each(|(name, many)| println!("  - {name} ({many}x)"));
            }
        }
    }
}
