//! Two files inside of a map (.a7m) as the XML that the Blender add-on imports (io_annocfg: "Anno Island" takes
//! rd3d.xml, "Anno Island Gamedata" gamedata.xml). Python had a program of others for it, FileDBReader.exe.
//!
//! Every tag and value of the file is written, in its order; an entry of a list is called `None`. The file does not say
//! what kind a value is. `KINDS` names those that the add-on reads, by the tag around them; a value of a kind stands as
//! numbers with a comma for the decimals, as in the examples of the add-on. All others stand as their bytes in hex.
//! Both games: the same tags stand in the maps of both, with the same sizes (looked at 2026-12-29; test below).
use std::fmt::Write as _;

use crate::filedb::{self, Entry, Held};

/// Of these files in a map there is an XML.
pub const FILES: [&str; 2] = ["gamedata.data", "rd3d.data"];
const UNNAMED: &str = "None";
const DEEPEST: usize = 64;
/// A value that is a file of its own, beside its `ByteCount`.
const INNER: &str = "Data";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Text,
    Bool,
    Float,
    Short,
    Whole,
    Long,
}

/// The tag around it ("" for an entry of a list), its name, and what it is.
const KINDS: [(&str, &str, Kind); 47] = [
    ("Terrain", "GridWidth", Kind::Whole),
    ("Terrain", "GridHeight", Kind::Whole),
    ("Terrain", "UnitScale", Kind::Float),
    ("Terrain", "MinMeshLevel", Kind::Whole),
    ("CoarseHeightMap", "width", Kind::Whole),
    ("CoarseHeightMap", "height", Kind::Whole),
    ("CoarseHeightMap", "map", Kind::Short),
    ("FileNames", "", Kind::Text),
    // A prop of the ground.
    ("", "Index", Kind::Whole),
    ("", "Position", Kind::Float),
    ("", "Rotation", Kind::Float),
    ("", "Scale", Kind::Float),
    ("", "Color", Kind::Float),
    ("", "AdaptTerrainHeight", Kind::Bool),
    // An object.
    ("", "ByteCount", Kind::Whole),
    ("", "guid", Kind::Whole),
    ("", "ID", Kind::Long),
    ("", "ObjectFolderID", Kind::Whole),
    ("", "Variation", Kind::Whole),
    ("", "Direction", Kind::Float),
    ("", "OwnerProfile", Kind::Whole),
    ("ParticipantID", "id", Kind::Short),
    ("ObjectWasVisible", "", Kind::Bool),
    ("Flags", "flags", Kind::Whole),
    ("Mesh", "Orientation", Kind::Float),
    ("Mesh", "Scale", Kind::Float),
    ("SequenceData", "CurrentSequenceID", Kind::Whole),
    ("SequenceData", "IdleSequenceID", Kind::Whole),
    ("SequenceData", "CurrentSequenceStartTime", Kind::Long),
    ("SequenceData", "Dirty", Kind::Bool),
    ("Path", "TangentScale", Kind::Float),
    ("Path", "Minimum", Kind::Float),
    ("Path", "Maximum", Kind::Float),
    ("", "p", Kind::Float),
    ("", "i", Kind::Float),
    ("", "o", Kind::Float),
    // The part of the file that says how it is written, and how large the ground is.
    ("TerrainManager", "WorldSize", Kind::Whole),
    ("HeightMap", "Width", Kind::Whole),
    ("HeightMap", "Height", Kind::Whole),
    ("Water", "x", Kind::Whole),
    ("Water", "y", Kind::Whole),
    ("RiverGrid", "x", Kind::Whole),
    ("RiverGrid", "y", Kind::Whole),
    ("EnvironmentGRid", "x", Kind::Whole),
    ("EnvironmentGRid", "y", Kind::Whole),
    ("AreaIDs", "x", Kind::Whole),
    ("AreaIDs", "y", Kind::Whole),
];

/// *each* of the numbers of so many bytes, with a space between; false: they do not come out even.
fn numbers<const SIZE: usize>(
    bytes: &[u8],
    to: &mut String,
    each: impl Fn([u8; SIZE], &mut String),
) -> bool {
    let (all, rest) = bytes.as_chunks::<SIZE>();
    if rest.is_empty() {
        for (at, own) in all.iter().enumerate() {
            if at > 0 {
                to.push(' ');
            }
            each(*own, to);
        }
    }
    rest.is_empty()
}

fn float(own: f32, to: &mut String) {
    let from = to.len();
    let _ = write!(to, "{own}");
    if let Some(dot) = to[from..].find('.') {
        to.replace_range(from + dot..=from + dot, ",");
    }
}

fn escaped(text: &str, to: &mut String) {
    for own in text.chars() {
        match own {
            '&' => to.push_str("&amp;"),
            '<' => to.push_str("&lt;"),
            '>' => to.push_str("&gt;"),
            // A letter that no XML may have.
            '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            own => to.push(own),
        }
    }
}

/// The bytes as that *kind*; false: they are none of it, and nothing was written.
fn typed(kind: Kind, bytes: &[u8], to: &mut String) -> bool {
    match kind {
        Kind::Text => {
            let (letters, rest) = bytes.as_chunks::<2>();
            let letters = letters.iter().map(|own| u16::from_le_bytes(*own));
            let text: Result<String, _> = char::decode_utf16(letters).collect();
            match text {
                Ok(text) if rest.is_empty() => {
                    escaped(&text, to);
                    true
                }
                _ => false,
            }
        }
        Kind::Bool => match bytes {
            [own @ (0 | 1)] => {
                to.push_str(if *own == 1 { "True" } else { "False" });
                true
            }
            _ => false,
        },
        Kind::Float => numbers(bytes, to, |own, to| float(f32::from_le_bytes(own), to)),
        Kind::Short => numbers(bytes, to, |own, to| {
            let _ = write!(to, "{}", i16::from_le_bytes(own));
        }),
        Kind::Whole => numbers(bytes, to, |own, to| {
            let _ = write!(to, "{}", i32::from_le_bytes(own));
        }),
        Kind::Long => numbers(bytes, to, |own, to| {
            let _ = write!(to, "{}", i64::from_le_bytes(own));
        }),
    }
}

fn hex(bytes: &[u8], to: &mut String) {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    to.reserve(2 * bytes.len());
    for own in bytes {
        to.push(char::from(DIGITS[usize::from(own >> 4)]));
        to.push(char::from(DIGITS[usize::from(own & 15)]));
    }
}

/// *own* as XML may call it; one or two tags of the maps have a space ("Delayed Construction").
fn named(own: &str) -> String {
    let fits = |own: char| own.is_ascii_alphanumeric() || "_-.".contains(own);
    let mut to: String = own.chars().map(|own| if fits(own) { own } else { '_' }).collect();
    if !to.starts_with(|own: char| own.is_ascii_alphabetic() || own == '_') {
        to.insert(0, '_');
    }
    to
}

fn written(nodes: &[Entry], around: &str, depth: usize, to: &mut String) -> Result<(), String> {
    if depth > DEEPEST {
        return Err("tags too deep in each other".into());
    }
    for own in nodes {
        let name = if own.name.is_empty() { UNNAMED } else { &own.name };
        let tag = named(name);
        let space = |to: &mut String| to.extend(std::iter::repeat_n(' ', 2 * depth));
        space(to);
        let _ = write!(to, "<{tag}");
        if tag != name {
            to.push_str(" name=\"");
            escaped(&name.replace('"', "'"), to);
            to.push('"');
        }
        if matches!(&own.held, Held::Bytes([])) || own.held == Held::Nodes(Vec::new()) {
            to.push_str(" />\n");
            continue;
        }
        to.push('>');
        match &own.held {
            Held::Nodes(all) => {
                to.push('\n');
                written(all, &own.name, depth + 1, to)?;
                space(to);
            }
            Held::Bytes(bytes) => {
                let inner = (name == INNER && around.is_empty()).then(|| filedb::read(bytes));
                if let Some(inner) = inner.flatten().filter(|own| !own.is_empty()) {
                    to.push('\n');
                    space(to);
                    to.push_str("  <Content>\n");
                    written(&inner, "Content", depth + 2, to)?;
                    space(to);
                    to.push_str("  </Content>\n");
                    space(to);
                } else {
                    let kind = KINDS.iter().find(|one| (one.0, one.1) == (around, &*own.name));
                    if !kind.is_some_and(|kind| typed(kind.2, bytes, to)) {
                        hex(bytes, to);
                    }
                }
            }
        }
        let _ = writeln!(to, "</{tag}>");
    }
    Ok(())
}

/// The XML of one of the `FILES`. Err: why there is none.
pub fn xml(data: &[u8]) -> Result<String, String> {
    let nodes = filedb::read(data).ok_or("no FileDB file")?;
    let mut to = String::with_capacity(5 * data.len() / 2);
    to.push_str("<Content>\n");
    written(&nodes, "Content", 1, &mut to)?;
    to.push_str("</Content>\n");
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive;
    use crate::cfg::Node;
    use crate::extract::islands::islands_with_xml;
    use crate::extract::{Choice, Order};
    use crate::game::Game;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    fn held(name: &str, own: Held<'static>) -> Entry<'static> {
        Entry { name: name.into(), held: own }
    }

    #[test]
    fn values_stand_as_the_add_on_reads_them() {
        let bytes = |own: Vec<u8>| Held::Bytes(own.leak());
        let floats = |own: &[f32]| bytes(own.iter().flat_map(|own| own.to_le_bytes()).collect());
        let text = "a&b".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let prop = vec![
            held("Index", bytes(vec![2, 0, 0, 0])),
            held("Position", floats(&[1.5, -0.25, 3.0])),
            held("AdaptTerrainHeight", bytes(vec![1])),
            held("Other", bytes(vec![1, 0xab])),
            held("Scale", bytes(vec![1])), // no float
        ];
        let all = [
            held("FileNames", Held::Nodes(vec![held("", bytes(text))])),
            held("Instances", Held::Nodes(vec![held("", Held::Nodes(prop))])),
            held("Empty", Held::Nodes(Vec::new())),
        ];
        let mut own = String::new();
        written(&all, "PropGrid", 0, &mut own).unwrap();
        let own: String = own.lines().map(str::trim).collect();
        let props = "<None><Index>2</Index><Position>1,5 -0,25 3</Position>\
            <AdaptTerrainHeight>True</AdaptTerrainHeight><Other>01AB</Other><Scale>01</Scale></None>";
        let is = format!(
            "<FileNames><None>a&amp;b</None></FileNames><Instances>{props}</Instances><Empty />"
        );
        assert_eq!(own, is);
        let mut own = String::new();
        written(&[held("a b", Held::Nodes(Vec::new()))], "", 0, &mut own).unwrap();
        assert_eq!(own, "<a_b name=\"a b\" />\n");
    }

    /// Of every map of both games: the ground has as many heights as it says, every prop names a
    /// file that is there, and every object has a number and a place.
    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn the_maps_of_both_games_have_what_blender_reads() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let maps: Vec<_> = game.names().filter(|own| own.ends_with(".a7m")).collect();
            // [grounds, props, objects]
            let (mut found, mut without, mut largest) = ([0_usize; 3], Vec::new(), 0);
            for map in &maps {
                let bytes = game.bytes(map).unwrap();
                let members = archive::members(&bytes).unwrap();
                let mut read = 0;
                for (name, data) in members {
                    if !FILES.contains(&&*name) {
                        continue;
                    }
                    read += 1;
                    let data = data.unwrap();
                    let own = match xml(&data) {
                        Ok(own) => own,
                        Err(why) => panic!("{map}/{name}: {why}"),
                    };
                    largest = largest.max(own.len());
                    let tree = Node::read(&own);
                    let tree = &tree.children[0];
                    if name == "rd3d.data" {
                        check_ground(tree, &mut found, map);
                    } else {
                        check_objects(tree, &mut found, map);
                    }
                }
                if read < 2 {
                    without.push(*map);
                }
            }
            println!("{:?}: {} maps, without both files {without:?}", game.which, maps.len());
            println!("  [grounds, props, objects] {found:?}, the largest XML {} MB", largest >> 20);
            assert!(found.iter().all(|own| *own > 0));
        }
    }

    /// Beside the files of a map stands the XML of two of them. ANNO_WRITES: a folder for it, of the
    /// maps in the folders ANNO_MAPS, with `;` between.
    #[test]
    #[ignore = "needs the games: ANNO_GAMES, ANNO_WRITES, ANNO_MAPS"]
    fn it_stands_beside_the_files_of_a_map() {
        let Ok(to) = std::env::var("ANNO_WRITES") else { return };
        let maps = std::env::var("ANNO_MAPS").unwrap();
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let folders = maps.split(';').map(String::from).collect();
            let choice = Choice { folders, ..Choice::default() };
            let to = Path::new(&to).join(format!("{:?}", game.which));
            let order = Order { to, choice, ..Order::default() };
            let began = std::time::Instant::now();
            let own = islands_with_xml(&game, &order, &AtomicBool::new(false), |_| ()).unwrap();
            println!("{:?}: {own:?} in {:?}", game.which, began.elapsed());
            assert!(own.failed.is_empty() && own.xml == 2 * own.maps);
        }
    }

    fn floats(own: &Node, name: &str) -> usize {
        let all = own.value(name).split(' ').map(|own| own.replace(',', ".").parse::<f32>());
        all.map(Result::unwrap).collect::<Vec<f32>>().len()
    }

    fn check_ground(tree: &Node, found: &mut [usize; 3], map: &str) {
        if let Some(own) = tree.child("terrain") {
            let heights = own.child("coarseheightmap").unwrap();
            let size = |name: &str| heights.value(name).parse::<usize>().unwrap();
            let all: Vec<i16> =
                heights.value("map").split(' ').map(|own| own.parse().unwrap()).collect();
            assert_eq!(all.len(), size("width") * size("height"), "{map}");
            assert_eq!(floats(own, "unitscale"), 1);
            found[0] += 1;
        }
        let Some(props) = tree.child("propgrid") else { return };
        let names = props.child("filenames").map_or(&[][..], |own| &own.children);
        assert!(names.iter().all(|own| own.text.starts_with("data/")), "{map}");
        for own in props.child("instances").map_or(&[][..], |own| &own.children) {
            let index: usize = own.value("index").parse().unwrap();
            assert!(index < names.len(), "{map}");
            let sizes = ["position", "rotation", "scale"].map(|name| floats(own, name));
            assert_eq!(sizes, [3, 4, 3], "{map}");
            found[1] += 1;
        }
    }

    fn check_objects(tree: &Node, found: &mut [usize; 3], map: &str) {
        let manager = tree.child("gamesessionmanager").and_then(|own| own.child("areamanagerdata"));
        for area in manager.map_or(&[][..], |own| &own.children) {
            let path = ["data", "content", "areaobjectmanager", "gameobject", "objects"];
            let own = path.iter().try_fold(area, |own, name| own.child(name));
            for own in own.map_or(&[][..], |own| &own.children) {
                assert!(own.value("guid").parse::<i32>().is_ok(), "{map}");
                assert!(own.value("id").parse::<i64>().is_ok(), "{map}");
                assert_eq!(floats(own, "position"), 3, "{map}");
                found[2] += 1;
            }
        }
    }
}
