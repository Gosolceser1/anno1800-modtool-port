//! Infer `LoadAfterIds` / `ModDependencies` from the other mods next to an
//! export (Part 17A A.3): the mod loader does not order mods by folder name.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId, NodeKind};

use super::*;

/// Dependencies found in the other mod folders of `new_mods` and the game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct InferredDependencies {
    pub(super) load_after: Vec<String>,
    pub(super) required: Vec<String>,
    pub(super) late_phase: bool,
}

/// What another mod creates or changes and how its metadata reads.
struct OtherMod {
    id: String,
    new_assets: BTreeSet<u32>,
    targets: BTreeSet<u32>,
}

/// Infer the mods this export must load after and depend on.
pub(super) fn infer_mod_dependencies(
    assets_xml: &str,
    new_mods_dir: &Path,
    game_mods_dir: Option<&Path>,
    own_folder: &str,
    own_mod_id: &str,
) -> InferredDependencies {
    let Ok(document) = Document::parse(assets_xml) else {
        return InferredDependencies::default();
    };
    let own_refs = collect_own_refs(&document);
    if own_refs.is_empty() {
        return InferredDependencies::default();
    }

    let mut found: BTreeMap<String, (bool, bool, bool)> = BTreeMap::new();
    let mut roots: Vec<&Path> = vec![new_mods_dir];
    if let Some(game) = game_mods_dir
        && game != new_mods_dir
    {
        roots.push(game);
    }
    let mut seen_paths: BTreeSet<PathBuf> = BTreeSet::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        let mut folders: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter(modtool_core::files::is_dir)
            .map(|entry| {
                (
                    entry.file_name().to_string_lossy().into_owned(),
                    entry.path(),
                )
            })
            .collect();
        folders.sort_by_cached_key(|(name, _)| modtool_core::files::windows_order_key(name));
        for (name, path) in folders {
            if name.starts_with('.') || name.starts_with('-') {
                continue;
            }
            if name.eq_ignore_ascii_case(own_folder) {
                continue;
            }
            if !seen_paths.insert(path.clone()) {
                continue;
            }
            let assets_path = path.join(ASSETS_XML_RELATIVE_PATH);
            let Ok(bytes) = fs::read(&assets_path) else {
                continue;
            };
            let Ok(other_document) = Document::parse_bytes(&bytes) else {
                continue;
            };
            let (id, late_phase) = other_mod_identity(&path, &name);
            if id.is_empty() || id == own_mod_id {
                continue;
            }
            let other = OtherMod {
                id,
                new_assets: standard_guids(&other_document),
                targets: modop_targets(&other_document),
            };
            let required = own_refs.iter().any(|guid| other.new_assets.contains(guid));
            let load_after = required || own_refs.iter().any(|guid| other.targets.contains(guid));
            if !load_after && !required {
                continue;
            }
            let entry = found.entry(other.id).or_insert((false, false, false));
            entry.0 |= load_after;
            entry.1 |= required;
            entry.2 |= late_phase && load_after;
        }
    }

    let mut inferred = InferredDependencies::default();
    for (id, (load_after, required, late_phase)) in found {
        if load_after {
            inferred.load_after.push(id.clone());
        }
        if required {
            inferred.required.push(id);
        }
        inferred.late_phase |= late_phase;
    }
    inferred
}

/// Merge explicit request lists with the inferred ones: `"*"` first when the
/// mod or a required mod is late phase, explicit order kept, inferred sorted.
pub(super) fn merge_dependencies(
    explicit_load_after: &[String],
    explicit_required: &[String],
    inferred: &InferredDependencies,
) -> (Vec<String>, Vec<String>) {
    let explicit_star = explicit_load_after.iter().any(|id| id.trim() == "*");
    let mut load_after = Vec::new();
    if inferred.late_phase || explicit_star {
        load_after.push("*".to_owned());
    }
    for id in explicit_load_after {
        let trimmed = id.trim();
        if trimmed.is_empty() || trimmed == "*" {
            continue;
        }
        if !load_after.iter().any(|known| known == id) {
            load_after.push(id.clone());
        }
    }
    for id in &inferred.load_after {
        if !load_after.iter().any(|known| known == id) {
            load_after.push(id.clone());
        }
    }
    let mut required = Vec::new();
    for id in explicit_required {
        if id.trim().is_empty() {
            continue;
        }
        if !required.iter().any(|known| known == id) {
            required.push(id.clone());
        }
    }
    for id in &inferred.required {
        if !required.iter().any(|known| known == id) {
            required.push(id.clone());
        }
    }
    (load_after, required)
}

fn collect_own_refs(document: &Document) -> BTreeSet<u32> {
    let mut refs = BTreeSet::new();
    let mut defined_guids: BTreeSet<NodeId> = BTreeSet::new();
    for asset in document.descendants_named(document.root(), "Asset") {
        if let Some(guid) = document.find_path(asset, &["Values", "Standard", "GUID"]) {
            defined_guids.insert(guid);
        }
    }
    for modop in document.descendants_named(document.root(), "ModOp") {
        if let Some(raw) = document.attr(modop, "GUID") {
            for token in raw.split(',') {
                let token = token.trim().trim_matches(['"', '\'']);
                if let Ok(value) = token.parse::<u32>() {
                    refs.insert(value);
                }
            }
        }
    }
    for node in document.descendants(document.root()) {
        match document.node_kind(node) {
            Some(NodeKind::Element) => {
                for attribute in document.attrs(node) {
                    if document.name(node) == Some("ModOp") && attribute.name() == "GUID" {
                        continue;
                    }
                    collect_numbers(&attribute.value(), 1_400_000_000, &mut refs);
                }
            }
            Some(NodeKind::Text | NodeKind::CData) => {
                if document
                    .parent(node)
                    .is_some_and(|parent| defined_guids.contains(&parent))
                {
                    continue;
                }
                if let Some(text) = document.text_content(node) {
                    collect_numbers(&text, 1_400_000_000, &mut refs);
                }
            }
            _ => {}
        }
    }
    refs
}

fn standard_guids(document: &Document) -> BTreeSet<u32> {
    let mut guids = BTreeSet::new();
    for asset in document.descendants_named(document.root(), "Asset") {
        if let Some(guid) = document.find_path(asset, &["Values", "Standard", "GUID"])
            && let Some(text) = document.text_content(guid)
            && let Ok(value) = text.trim().parse::<u32>()
            && value >= 1_400_000_000
        {
            guids.insert(value);
        }
    }
    guids
}

fn modop_targets(document: &Document) -> BTreeSet<u32> {
    let mut targets = BTreeSet::new();
    for modop in document.descendants_named(document.root(), "ModOp") {
        if let Some(raw) = document.attr(modop, "GUID") {
            for token in raw.split(',') {
                let token = token.trim().trim_matches(['"', '\'']);
                if let Ok(value) = token.parse::<u32>() {
                    targets.insert(value);
                }
            }
        }
    }
    targets
}

fn collect_numbers(text: &str, minimum: u32, out: &mut BTreeSet<u32>) {
    let bytes = text.as_bytes();
    let mut start = None;
    for (index, &byte) in bytes.iter().enumerate() {
        if byte.is_ascii_digit() {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(begin) = start.take()
            && let Ok(value) = text[begin..index].parse::<u32>()
            && value >= minimum
        {
            out.insert(value);
        }
    }
    if let Some(begin) = start
        && let Ok(value) = text[begin..].parse::<u32>()
        && value >= minimum
    {
        out.insert(value);
    }
}

/// `ModID` and late-phase flag of another mod folder; a mod without usable
/// metadata is named by its folder (`modinfo.md`: ModID defaults to folder).
fn other_mod_identity(folder: &Path, folder_name: &str) -> (String, bool) {
    let Ok(entries) = fs::read_dir(folder) else {
        return (folder_name.to_owned(), false);
    };
    let mut jsonc: Option<PathBuf> = None;
    let mut json: Option<PathBuf> = None;
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.eq_ignore_ascii_case("modinfo.jsonc") {
            jsonc = Some(entry.path());
        } else if name.eq_ignore_ascii_case("modinfo.json") {
            json = Some(entry.path());
        }
    }
    let Some(path) = jsonc.or(json) else {
        return (folder_name.to_owned(), false);
    };
    let Ok(bytes) = fs::read(&path) else {
        return (folder_name.to_owned(), false);
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let clean = without_remarks(text);
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&clean) else {
        return (folder_name.to_owned(), false);
    };
    let id = value
        .get("ModID")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| folder_name.to_owned());
    let late_phase = value
        .get("LoadAfterIds")
        .and_then(|value| value.as_array())
        .is_some_and(|items| items.iter().any(|item| item.as_str() == Some("*")));
    (id, late_phase)
}

/// JSON text without its remarks (`// ...` and `/* ... */`), string-aware.
fn without_remarks(text: &str) -> String {
    let (mut found, mut rest) = (String::with_capacity(text.len()), text);
    let mut quoted = false;
    while let Some(letter) = rest.chars().next() {
        let remark = match rest {
            _ if quoted => None,
            own if own.starts_with("//") => Some(own.find('\n').unwrap_or(own.len())),
            own if own.starts_with("/*") => Some(own.find("*/").map_or(own.len(), |at| at + 2)),
            _ => None,
        };
        let mut takes = letter.len_utf8();
        if let Some(size) = remark {
            rest = &rest[size..];
            continue;
        }
        if quoted && letter == '\\' {
            takes += rest[takes..].chars().next().map_or(0, char::len_utf8);
        } else if letter == '"' {
            quoted = !quoted;
        }
        found.push_str(&rest[..takes]);
        rest = &rest[takes..];
    }
    found
}
