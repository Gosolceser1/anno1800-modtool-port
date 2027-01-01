//! Infer `LoadAfterIds` / `ModDependencies` from the other mods next to an
//! export (Part 17A A.3): the mod loader does not order mods by folder name.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use modtool_core::asset_xml::{Document, NodeKind};

use super::*;

/// Dependencies found in the other mod folders of `new_mods` and the game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct InferredDependencies {
    pub(super) load_after: Vec<String>,
    pub(super) required: Vec<String>,
    pub(super) late_phase: bool,
}

/// What one other mod is needed for.
#[derive(Debug, Clone, Copy, Default)]
struct OtherUse {
    load_after: bool,
    required: bool,
    late_phase: bool,
}

/// Infer the mods this export must load after and depend on.
///
/// Only numbers of new objects (>= 1.4e9) count. `TARGETS` are the GUID
/// attributes and the Path/Condition attributes of the own ModOps: a patch on
/// an object another mod creates needs that object to exist and to be loaded
/// first, so it writes `LoadAfterIds` and `ModDependencies`. `MENTIONS` are
/// numbers in text and other attributes: using such an object only needs the
/// other mod to be there (`ModDependencies`), not to load first. Mods that only
/// patch the same game object do not depend on each other, and a mod never
/// depends on a GUID it defines itself.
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
    let (targets, mentions) = own_references(&document);
    if targets.is_empty() && mentions.is_empty() {
        return InferredDependencies::default();
    }
    let wanted: Vec<Vec<u8>> = targets
        .iter()
        .chain(mentions.iter())
        .map(|number| number.to_string().into_bytes())
        .collect();

    let mut found: BTreeMap<String, OtherUse> = BTreeMap::new();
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
            // Cheap plain-text check before the XML parser: only a mod that
            // names one of the wanted numbers can matter.
            if !wanted.iter().any(|needle| contains_bytes(&bytes, needle)) {
                continue;
            }
            let Ok(other_document) = Document::parse_bytes(&bytes) else {
                continue;
            };
            let new_assets = standard_guids(&other_document);
            let needs_first = targets.iter().any(|guid| new_assets.contains(guid));
            let needs_exist = mentions.iter().any(|guid| new_assets.contains(guid));
            if !needs_first && !needs_exist {
                continue;
            }
            let (id, late_phase) = other_mod_identity(&path, &name);
            if id.is_empty() || id == own_mod_id {
                continue;
            }
            let entry = found.entry(id).or_default();
            entry.load_after |= needs_first;
            entry.required |= needs_first || needs_exist;
            entry.late_phase |= late_phase && needs_first;
        }
    }

    let mut inferred = InferredDependencies::default();
    for (id, used) in found {
        if used.load_after {
            inferred.load_after.push(id.clone());
        }
        if used.required {
            inferred.required.push(id);
        }
        inferred.late_phase |= used.late_phase;
    }
    inferred
}

fn contains_bytes(bytes: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && bytes.windows(needle.len()).any(|window| window == needle)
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

fn own_references(document: &Document) -> (BTreeSet<u32>, BTreeSet<u32>) {
    const NEW_OBJECT_MIN: u32 = 1_400_000_000;
    let mut targets = BTreeSet::new();
    let mut mentions = BTreeSet::new();
    let mut defined = BTreeSet::new();
    for asset in document.descendants_named(document.root(), "Asset") {
        if let Some(guid) = document.find_path(asset, &["Values", "Standard", "GUID"])
            && let Some(text) = document.text_content(guid)
            && let Ok(value) = text.trim().parse::<u32>()
        {
            defined.insert(value);
        }
    }
    for modop in document.descendants_named(document.root(), "ModOp") {
        if let Some(raw) = document.attr(modop, "GUID") {
            for token in raw.split(',') {
                let token = token.trim().trim_matches(['"', '\'']);
                if let Ok(value) = token.parse::<u32>()
                    && value >= NEW_OBJECT_MIN
                {
                    targets.insert(value);
                }
            }
        }
        for name in ["Path", "Condition"] {
            if let Some(raw) = document.attr(modop, name) {
                collect_numbers(&raw, NEW_OBJECT_MIN, &mut targets);
            }
        }
    }
    for node in document.descendants(document.root()) {
        match document.node_kind(node) {
            Some(NodeKind::Element) => {
                let is_modop = document.name(node) == Some("ModOp");
                for attribute in document.attrs(node) {
                    if is_modop && matches!(attribute.name(), "GUID" | "Path" | "Condition") {
                        continue;
                    }
                    collect_numbers(&attribute.value(), NEW_OBJECT_MIN, &mut mentions);
                }
            }
            Some(NodeKind::Text | NodeKind::CData) => {
                if let Some(text) = document.text_content(node) {
                    collect_numbers(&text, NEW_OBJECT_MIN, &mut mentions);
                }
            }
            _ => {}
        }
    }
    for guid in &defined {
        targets.remove(guid);
        mentions.remove(guid);
    }
    (targets, mentions)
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
    let clean = modtool_mods::modinfo::without_jsonc_comments(text);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn write_other(root: &Path, folder: &str, mod_id: &str, assets: &str) {
        let dir = root.join(folder);
        let asset_dir = dir.join("data/config/export/main/asset");
        fs::create_dir_all(&asset_dir).unwrap();
        fs::write(asset_dir.join("assets.xml"), assets).unwrap();
        fs::write(
            dir.join("modinfo.json"),
            format!(
                r#"{{"Anno":7,"Version":"1.0.0","ModID":"{mod_id}","Category":{{"English":"Items"}},"ModName":{{"English":"Other"}}}}"#
            ),
        )
        .unwrap();
    }

    #[test]
    fn copy_of_own_mod_is_not_a_dependency() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("new_mods");
        let assets = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000401</GUID><Name>Own</Name></Standard><Item><Ref>1400000401</Ref></Item></Values></Asset></ModOp></ModOps>"#;
        write_other(&root, "copy-of-own", "copy-of-own-creator", assets);
        let inferred = infer_mod_dependencies(assets, &root, None, "own", "own-creator");
        assert_eq!(inferred, InferredDependencies::default());
    }

    #[test]
    fn shared_target_of_game_object_is_not_a_dependency() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("new_mods");
        let other = r#"<ModOps><ModOp GUID="1010516" Type="replace" Path="/Values/Standard/Name"><Name>B</Name></ModOp></ModOps>"#;
        write_other(&root, "other-mod", "other-mod-creator", other);
        let own = r#"<ModOps><ModOp GUID="1010516" Type="replace" Path="/Values/Standard/Name"><Name>A</Name></ModOp></ModOps>"#;
        let inferred = infer_mod_dependencies(own, &root, None, "own", "own-creator");
        assert_eq!(inferred, InferredDependencies::default());
    }

    #[test]
    fn mention_of_other_new_asset_is_dependency_only() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("new_mods");
        let other = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000480</GUID><Name>Other</Name></Standard></Values></Asset></ModOp></ModOps>"#;
        write_other(&root, "other-mod", "other-mod-creator", other);
        let own = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000401</GUID><Name>Own</Name></Standard><Item><Product>1400000480</Product></Item></Values></Asset></ModOp></ModOps>"#;
        let inferred = infer_mod_dependencies(own, &root, None, "own", "own-creator");
        assert!(inferred.load_after.is_empty(), "{inferred:?}");
        assert_eq!(inferred.required, ["other-mod-creator"]);
    }

    #[test]
    fn mention_of_late_phase_mod_does_not_load_after_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("new_mods");
        let other = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000490</GUID><Name>Late</Name></Standard></Values></Asset></ModOp></ModOps>"#;
        write_other(&root, "late-mod", "late-mod-creator", other);
        fs::write(
            root.join("late-mod/modinfo.json"),
            r#"{"Anno":7,"Version":"1.0.0","ModID":"late-mod-creator","Category":{"English":"Items"},"ModName":{"English":"Late"},"LoadAfterIds":["*"]}"#,
        )
        .unwrap();
        let own = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000401</GUID><Name>Own</Name></Standard><Item><Product>1400000490</Product></Item></Values></Asset></ModOp></ModOps>"#;
        let inferred = infer_mod_dependencies(own, &root, None, "own", "own-creator");
        assert!(inferred.load_after.is_empty(), "{inferred:?}");
        assert_eq!(inferred.required, ["late-mod-creator"]);
        assert!(!inferred.late_phase, "{inferred:?}");
    }

    #[test]
    fn condition_target_of_other_new_asset_loads_after_and_depends() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("new_mods");
        let other = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000491</GUID><Name>Other</Name></Standard></Values></Asset></ModOp></ModOps>"#;
        write_other(&root, "other-mod", "other-mod-creator", other);
        let own = r#"<ModOps><ModOp GUID="114341" Type="replace" Path="/Values/Standard/Name" Condition="1400000491 != 0"><Name>Changed</Name></ModOp></ModOps>"#;
        let inferred = infer_mod_dependencies(own, &root, None, "own", "own-creator");
        assert_eq!(inferred.load_after, ["other-mod-creator"]);
        assert_eq!(inferred.required, ["other-mod-creator"]);
    }

    #[test]
    fn path_target_of_other_new_asset_loads_after_and_depends() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("new_mods");
        let other = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000481</GUID><Name>Other</Name></Standard></Values></Asset></ModOp></ModOps>"#;
        write_other(&root, "other-mod", "other-mod-creator", other);
        let own = r#"<ModOps><ModOp GUID="114341" Type="replace" Path="/Values/Item[Product='1400000481']"><Item><Amount>1</Amount></Item></ModOp></ModOps>"#;
        let inferred = infer_mod_dependencies(own, &root, None, "own", "own-creator");
        assert_eq!(inferred.load_after, ["other-mod-creator"]);
        assert_eq!(inferred.required, ["other-mod-creator"]);
    }
}
