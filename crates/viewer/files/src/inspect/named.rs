//! Whether an extracted folder has every file that its .cfg files name, before one works with it in Blender
//! (cmd_blendercheck in app/anno_rda_extract.py). Unlike there, a name counts as missing only when the game ships that
//! file: many are left over from the artists.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use super::Progress;
use super::trees::{Found, files};
use crate::cfg::{Node, resolved};
use crate::game::Game;

const KINDS: [&str; 18] = [
    "bfg", "bmp", "cf7", "cfg", "dds", "fbx", "fc", "ifo", "jpg", "pfx", "png", "prp", "psd",
    "rdm", "rdp", "tga", "tif", "tiff",
];
const SIZES: [&str; 5] = ["", "_0", "_1", "_2", "_3"]; // of a picture, each a file of its own

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    pub cfgs: usize,
    pub props: usize,
    /// How many names of each kind of file.
    pub kinds: BTreeMap<String, usize>,
    /// .cfg files with an .ifo, and with an .fc beside them.
    pub beside: [usize; 2],
    /// The file, and the .cfg that names it.
    pub missing: Vec<(String, String)>,
    /// The game does not ship them either.
    pub absent: Vec<(String, String)>,
    pub unread: Vec<(String, String)>,
    pub is_stopped: bool,
}

impl Named {
    pub fn is_clean(&self) -> bool {
        self.missing.is_empty() && self.unread.is_empty() && !self.is_stopped
    }
}

fn has(all: &BTreeMap<String, Found>, shipped: &str) -> bool {
    if all.contains_key(shipped) {
        return true;
    }
    let Some(stem) = shipped.strip_suffix(".dds") else { return false };
    let stem = SIZES[1..].iter().find_map(|end| stem.strip_suffix(end)).unwrap_or(stem);
    SIZES.iter().any(|end| all.contains_key(&format!("{stem}{end}.dds")))
}

fn names(node: &Node, found: &mut Vec<(String, String)>) {
    let named = node.text.trim();
    let kind = named.rsplit_once('.').map(|own| own.1.to_lowercase());
    if let Some(kind) = kind.filter(|own| KINDS.contains(&own.as_str())) {
        found.push((named.into(), kind));
    }
    node.children.iter().for_each(|own| names(own, found));
}

/// The archives that cannot be read: a name that leads to nothing can lead into them.
fn damaged(game: &Game) -> Vec<(String, String)> {
    game.unread().iter().map(|own| (own.name.clone(), own.told())).collect()
}

/// Look through all .cfg files below *folder*, an extraction of *game*.
pub fn named(
    game: &Game,
    folder: &Path,
    stop: &AtomicBool,
    told: impl Fn(Progress),
) -> Result<Named, String> {
    let all = files(folder)?;
    let cfgs: Vec<(&String, &Found)> = all.iter().filter(|own| own.0.ends_with(".cfg")).collect();
    if cfgs.is_empty() {
        return Err(format!("{} has no .cfg files", folder.display()));
    }
    let props = all.keys().filter(|own| own.ends_with(".prp")).count();
    let mut own = Named { props, unread: damaged(game), ..Named::default() };
    for (done, (cfg, file)) in cfgs.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            own.is_stopped = true;
            break;
        }
        told(Progress { done, all: cfgs.len() });
        let text = match fs::read(&file.path) {
            Ok(own) => String::from_utf8_lossy(&own).into_owned(),
            Err(why) => {
                own.unread.push((cfg.to_string(), why.to_string()));
                continue;
            }
        };
        own.cfgs += 1;
        let mut found = Vec::new();
        names(&Node::read(&text), &mut found);
        for (name, kind) in found {
            *own.kinds.entry(kind).or_default() += 1;
            let target = resolved(cfg, &name);
            if has(&all, &target) {
                continue;
            }
            match game.pick(&target) {
                Some(shipped) if has(&all, &shipped) => {}
                Some(shipped) => own.missing.push((shipped, cfg.to_string())),
                None => own.absent.push((target, cfg.to_string())),
            }
        }
        for (many, kind) in own.beside.iter_mut().zip(["ifo", "fc"]) {
            *many +=
                usize::from(all.contains_key(&format!("{}.{kind}", cfg.trim_end_matches(".cfg"))));
        }
    }
    Ok(own)
}

/// Look through all .cfg and .prp files that the *game* itself ships: names that lead to nothing in it, each once
/// (tools/audits/audit_all_dependencies.py).
pub fn lost(game: &Game, stop: &AtomicBool, told: impl Fn(Progress)) -> Named {
    let is_wanted = |own: &&str| own.ends_with(".cfg") || own.ends_with(".prp");
    let mut all: Vec<&str> = game.names().filter(is_wanted).collect();
    all.sort_unstable();
    let (mut own, mut absent) =
        (Named { unread: damaged(game), ..Named::default() }, BTreeMap::new());
    for (done, &file) in all.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            own.is_stopped = true;
            break;
        }
        if done % 256 == 0 {
            told(Progress { done, all: all.len() });
        }
        let text = match game.bytes(file) {
            Ok(own) => String::from_utf8_lossy(&own).into_owned(),
            Err(why) => {
                own.unread.push((file.into(), why.to_string()));
                continue;
            }
        };
        let count = if file.ends_with(".cfg") { &mut own.cfgs } else { &mut own.props };
        *count += 1;
        let mut found = Vec::new();
        names(&Node::read(&text), &mut found);
        for (name, kind) in found {
            *own.kinds.entry(kind).or_default() += 1;
            let target = resolved(file, &name);
            if game.pick(&target).is_none() {
                absent.entry(target).or_insert_with(|| file.to_owned());
            }
        }
        for (many, kind) in own.beside.iter_mut().zip(["ifo", "fc"]) {
            let beside = file.strip_suffix(".cfg").map(|own| format!("{own}.{kind}"));
            *many += usize::from(beside.is_some_and(|own| game.has(&own)));
        }
    }
    own.absent = absent.into_iter().collect();
    own
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_size_of_a_picture_will_do() {
        let file = |name: &str| {
            (name.to_string(), Found { name: name.into(), size: 0, path: name.into() })
        };
        let all = BTreeMap::from(["a/wall_diff_1.dds", "a/house.rdm"].map(file));
        assert!(has(&all, "a/wall_diff_0.dds") && has(&all, "a/house.rdm"));
        assert!(!has(&all, "a/roof_diff_0.dds") && !has(&all, "a/other.rdm"));
    }

    #[test]
    fn names_are_found_at_every_depth() {
        let text = "<Config><Models><Config><FileName>a/House.RDM</FileName><Name>v1.2</Name></Config></Models>
            <cModelDiffTex>wall.psd</cModelDiffTex></Config>";
        let mut found = Vec::new();
        names(&Node::read(text), &mut found);
        assert_eq!(
            found,
            [("a/House.RDM".into(), "rdm".into()), ("wall.psd".into(), "psd".into())]
        );
    }
}
