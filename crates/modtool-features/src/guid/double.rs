//! "Numbers used by two mods, and changing them."

use modtool_core::asset_xml::NodeKind;
use modtool_core::xml::read_xml_document;

use super::*;

/// Which `Standard` field a GUID value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuidField {
    /// `//Standard/GUID`.
    StandardGuid,
    /// `//Standard/InfoDescription`.
    InfoDescription,
}

impl GuidField {
    pub const fn element_name(self) -> &'static str {
        match self {
            GuidField::StandardGuid => "GUID",
            GuidField::InfoDescription => "InfoDescription",
        }
    }
}

/// One duplicate GUID occurrence (`SCANDOUBLEGUIDS` record).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGuid {
    /// The duplicated GUID value.
    pub guid: u32,
    /// Mod folder containing the duplicate occurrence.
    pub mod_name: String,
    /// Mod folder that contained the first occurrence.
    pub first_mod: String,
    /// Field of the duplicate occurrence.
    pub field: GuidField,
    /// Field of the first occurrence.
    pub first_field: GuidField,
    /// `true` when both occurrences are in the same mod folder.
    pub same_mod: bool,
}

/// Result of [`scan_double_guids`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoubleGuidScan {
    /// Mod folders whose `assets.xml` was parsed.
    pub mods_scanned: usize,
    pub duplicate_guids: Vec<DuplicateGuid>,
    /// Separator folders skipped because of [`is_sep_mod`].
    pub skipped_sep_mods: Vec<String>,
    pub warnings: Vec<String>,
}

/// `ISSEPMOD($MODFOLDER)` (63590-63615): recognizes the special output folders
/// (`_yard_*`, `0fert_*`, `trade_*`, `lst_*`, `pub_*`, `dock_*`, `res_*`,
/// `0pop_*`, `field_*`, ignoring leading underscores) that are not mods.
pub fn is_sep_mod(folder_name: &str) -> Option<&'static str> {
    let stripped = folder_name.trim_start_matches('_');
    if stripped.starts_with("yard_") {
        Some("Ship yard")
    } else if stripped.starts_with("0fert_") {
        Some("Fertility")
    } else if stripped.starts_with("trade_") {
        Some("Trade route")
    } else if stripped.starts_with("lst_") {
        Some("Effect list")
    } else if stripped.starts_with("pub_") {
        Some("Global")
    } else if stripped.starts_with("dock_") {
        Some("Docklands, Trade")
    } else if stripped.starts_with("res_") {
        Some("Research")
    } else if stripped.starts_with("0pop_") {
        Some("Population")
    } else if stripped.starts_with("field_") {
        Some("Farm Field")
    } else {
        None
    }
}

/// Resolve a mod folder under `root` the way `RELEASEUNUSEDGUIDS` intends
/// (47957-47989): either `root/<name>` or, when `$G_MODTOOL_FIRST = 1`,
/// `root/_<name>`. Both spellings are probed so a list that already includes
/// the `_` prefix no longer becomes `__name`.
pub fn resolve_mod_folder(root: &Path, name: &str, prefix: &str) -> Option<PathBuf> {
    let direct = root.join(name);
    if direct.is_dir() {
        return Some(direct);
    }
    if !prefix.is_empty() && !name.starts_with(prefix) {
        let prefixed = root.join(format!("{prefix}{name}"));
        if prefixed.is_dir() {
            return Some(prefixed);
        }
    }
    None
}

/// `SCANDOUBLEGUIDS($FOLDER)` (68018-68053): find GUIDs (in
/// `$G_GUID_MIN..=$G_GUID_MAX`) that appear more than once across the mods in
/// `folder`, looking at `//Standard/GUID` and `//Standard/InfoDescription`.
pub fn scan_double_guids(folder: &Path) -> DoubleGuidScan {
    let mut scan = DoubleGuidScan::default();
    let mods = match list_mod_folders(folder) {
        Ok(mods) => mods,
        Err(message) => {
            scan.warnings.push(message);
            return scan;
        }
    };
    let mut first: BTreeMap<u32, (String, GuidField)> = BTreeMap::new();
    for (name, _root, assets) in mods {
        if let Some(kind) = is_sep_mod(&name) {
            scan.skipped_sep_mods.push(format!("{name} ({kind})"));
            continue;
        }
        if !assets.is_file() {
            continue;
        }
        let doc = match read_xml_document(&assets) {
            Ok(doc) => doc,
            Err(error) => {
                scan.warnings.push(error.to_string());
                continue;
            }
        };
        if !doc.is_well_formed() {
            scan.warnings.push(format!(
                "{}: XML is not well-formed; skipped",
                assets.display()
            ));
            continue;
        }
        scan.mods_scanned += 1;
        for (guid, field, _node) in standard_occurrences(&doc) {
            if let Some((first_mod, first_field)) = first.get(&guid) {
                scan.duplicate_guids.push(DuplicateGuid {
                    guid,
                    mod_name: name.clone(),
                    first_mod: first_mod.clone(),
                    field,
                    first_field: *first_field,
                    same_mod: first_mod == &name,
                });
            } else {
                first.insert(guid, (name.clone(), field));
            }
        }
    }
    scan
}

/// What [`fix_double_guids`] changed for one GUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixScope {
    /// Cross-mod duplicate: the later mod's references to the old GUID were
    /// all replaced by the new GUID (assets XML and localized texts).
    WholeMod,
    /// Same-mod duplicate: only this later occurrence was renumbered; the
    /// first occurrence keeps the GUID.
    LaterOccurrence,
}

/// One GUID rewrite performed by [`fix_double_guids`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidAssignment {
    pub old_guid: u32,
    pub new_guid: u32,
    pub mod_name: String,
    pub fields: Vec<GuidField>,
    pub scope: FixScope,
    /// Number of duplicate occurrences covered by this assignment.
    pub occurrences: usize,
}

/// Result of [`fix_double_guids`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FixReport {
    pub assignments: Vec<GuidAssignment>,
    /// Mod folders whose `assets.xml` was rewritten.
    pub rewritten_assets: Vec<String>,
    /// Localized text files rewritten (paths relative to the mod folder).
    pub rewritten_texts: Vec<String>,
    pub warnings: Vec<String>,
    pub scan: DoubleGuidScan,
}

/// `FIXDOUBLEGUIDS($FOLDER)` (67993-68017) with the defects listed in the
/// module docs fixed.
///
/// New GUIDs are allocated from `registry` (which is updated). `folder` holds
/// one sub-folder per mod, each with `data/config/export/main/asset/assets.xml`
/// and optionally `data/config/gui/texts_*.xml`.
pub fn fix_double_guids(
    folder: &Path,
    registry: &mut GuidRegistry,
) -> Result<FixReport, GuidManagerError> {
    let scan = scan_double_guids(folder);
    let mut report = FixReport {
        scan: scan.clone(),
        warnings: scan.warnings.clone(),
        ..FixReport::default()
    };
    let mods = list_mod_folders(folder).map_err(|_| GuidManagerError::Io {
        path: folder.to_path_buf(),
        source: io::Error::new(io::ErrorKind::NotFound, "mod folder is not readable"),
    })?;

    struct ModDoc {
        name: String,
        root: PathBuf,
        assets_path: PathBuf,
        doc: Document,
        occurrences: Vec<(u32, GuidField, NodeId)>,
    }

    let mut docs: Vec<ModDoc> = Vec::new();
    for (name, root, assets_path) in &mods {
        if is_sep_mod(name).is_some() {
            continue;
        }
        if !assets_path.is_file() {
            continue;
        }
        let doc = match read_xml_document(assets_path) {
            Ok(doc) => doc,
            Err(error) => {
                report.warnings.push(error.to_string());
                continue;
            }
        };
        if !doc.is_well_formed() {
            report.warnings.push(format!(
                "{}: XML is not well-formed; left unchanged",
                assets_path.display()
            ));
            continue;
        }
        let occurrences = standard_occurrences(&doc);
        docs.push(ModDoc {
            name: name.clone(),
            root: root.clone(),
            assets_path: assets_path.clone(),
            doc,
            occurrences,
        });
    }

    // First occurrence per GUID in sorted-mod / document order.
    let mut first: BTreeMap<u32, (String, GuidField)> = BTreeMap::new();
    for doc in &docs {
        for (guid, field, _node) in &doc.occurrences {
            first
                .entry(*guid)
                .or_insert_with(|| (doc.name.clone(), *field));
        }
    }

    let mut changed_assets = vec![false; docs.len()];
    let mut whole_renames: Vec<Vec<(u32, u32)>> = vec![Vec::new(); docs.len()];

    for index in 0..docs.len() {
        let mod_name = docs[index].name.clone();
        let occurrences = docs[index].occurrences.clone();
        let mut by_guid: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (position, (guid, _field, _node)) in occurrences.iter().enumerate() {
            by_guid.entry(*guid).or_default().push(position);
        }
        for (guid, indices) in by_guid {
            let Some((first_mod, _first_field)) = first.get(&guid) else {
                continue;
            };
            let first_mod = first_mod.clone();
            if first_mod != mod_name {
                let new_guid = registry
                    .allocate_for(format!("fix-double-guid:{mod_name}:{guid}"))
                    .map_err(GuidManagerError::Guid)?
                    .value();
                let fields: Vec<GuidField> = indices
                    .iter()
                    .map(|&position| occurrences[position].1)
                    .collect();
                report.assignments.push(GuidAssignment {
                    old_guid: guid,
                    new_guid,
                    mod_name: mod_name.clone(),
                    fields,
                    scope: FixScope::WholeMod,
                    occurrences: indices.len(),
                });
                whole_renames[index].push((guid, new_guid));
            } else if indices.len() > 1 {
                // Keep the first occurrence in this mod; renumber later ones.
                for &position in indices.iter().skip(1) {
                    let (old, field, node) = occurrences[position];
                    let new_guid = registry
                        .allocate_for(format!("fix-double-guid:{mod_name}:{old}:later"))
                        .map_err(GuidManagerError::Guid)?
                        .value();
                    docs[index]
                        .doc
                        .set_text_content(node, &new_guid.to_string())
                        .map_err(|source| GuidManagerError::Xml {
                            path: docs[index].assets_path.clone(),
                            source,
                        })?;
                    report.assignments.push(GuidAssignment {
                        old_guid: old,
                        new_guid,
                        mod_name: mod_name.clone(),
                        fields: vec![field],
                        scope: FixScope::LaterOccurrence,
                        occurrences: 1,
                    });
                    changed_assets[index] = true;
                }
            }
        }
    }

    for (index, module) in docs.iter().enumerate() {
        if changed_assets[index] {
            atomic_write(&module.assets_path, &module.doc.to_bytes()).map_err(|source| {
                GuidManagerError::Io {
                    path: module.assets_path.clone(),
                    source,
                }
            })?;
        }
        let renames = &whole_renames[index];
        if replace_guids_in_file(&module.assets_path, renames)? > 0 || changed_assets[index] {
            report.rewritten_assets.push(module.name.clone());
        }
        for path in gui_texts_files(&module.root.join(GUI_TEXTS_RELATIVE)) {
            if replace_guids_in_file(&path, renames)? > 0 {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                let name = format!("{}/{GUI_TEXTS_RELATIVE}/{file}", module.name);
                report.rewritten_texts.push(name);
            }
        }
    }

    Ok(report)
}

/// GUIDs of one mod for the list of the GUID manager (67818–67835).
pub fn mod_guids(mod_folder: &Path) -> Result<Vec<(u32, GuidField)>, GuidManagerError> {
    let doc = read_xml_document(&mod_folder.join(ASSETS_XML_RELATIVE))?;
    let guids = standard_occurrences(&doc).into_iter();
    Ok(guids.map(|(guid, field, _)| (guid, field)).collect())
}

/// Give an object of a mod another GUID, in `assets.xml` and in all its texts
/// (67947–67965). Returns the number of changed places.
pub fn change_mod_guid(mod_folder: &Path, old: u32, new: u32) -> Result<usize, GuidManagerError> {
    let mut changed = replace_guids_in_file(&mod_folder.join(ASSETS_XML_RELATIVE), &[(old, new)])?;
    for path in gui_texts_files(&mod_folder.join(GUI_TEXTS_RELATIVE)) {
        changed += replace_guids_in_file(&path, &[(old, new)])?;
    }
    Ok(changed)
}

/// `REPLACESTRINGINFILE` (67976) for GUIDs: element text, attribute values and
/// quoted numbers in paths. The rest of the file stays as it is. Returns the
/// number of changed places.
fn replace_guids_in_file(path: &Path, renames: &[(u32, u32)]) -> Result<usize, GuidManagerError> {
    let fail = |source| GuidManagerError::Io {
        path: path.to_path_buf(),
        source,
    };
    if renames.is_empty() {
        return Ok(0);
    }
    let olds: std::collections::HashSet<u32> = renames.iter().map(|&(old, _)| old).collect();
    if let Some(&(_, new)) = renames.iter().find(|(_, new)| olds.contains(new)) {
        return Err(GuidManagerError::RenameChain { guid: new });
    }
    let bytes = fs::read(path).map_err(fail)?;
    let doc = Document::parse_bytes(&bytes).map_err(|source| GuidManagerError::Xml {
        path: path.to_path_buf(),
        source,
    })?;
    let mut elements = Vec::new();
    collect_elements(&doc, doc.root(), &mut elements);
    let mut list_edits: Vec<(NodeId, String, Option<std::ops::Range<usize>>)> = Vec::new();
    let mut places = 0usize;
    for &element in &elements {
        let Some(attribute) = doc
            .attrs(element)
            .iter()
            .find(|attribute| attribute.name() == "GUID")
        else {
            continue;
        };
        let raw = attribute.raw_value();
        if !raw.contains(',') {
            continue;
        }
        let (new_value, replaced) = replace_list_tokens(raw, renames);
        if replaced == 0 {
            continue;
        }
        places += replaced;
        let span = doc.attr_value_source_span(element, "GUID");
        list_edits.push((element, new_value, span));
    }
    let fallback = list_edits.iter().any(|edit| edit.2.is_none());
    if fallback {
        // Missing attribute spans take the Document route; spans that exist
        // keep their exact source edits.
        let spans: Vec<(usize, usize, String)> = list_edits
            .iter()
            .filter_map(|(_, new_value, span)| {
                let span = span.as_ref()?;
                Some((span.start, span.end, new_value.clone()))
            })
            .collect();
        let mut text = apply_source_edits(doc.source(), &spans);
        let global = apply_global_renames(&mut text, renames);
        let encoded = doc.encode_text(&text);
        let mut next = match Document::parse_bytes(&encoded) {
            Ok(next) => next,
            Err(source) => {
                return Err(GuidManagerError::Xml {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        let mut next_elements = Vec::new();
        collect_elements(&next, next.root(), &mut next_elements);
        if next_elements.len() == elements.len() {
            for (element, new_value, span) in &list_edits {
                if span.is_some() {
                    continue;
                }
                let position = elements
                    .iter()
                    .position(|original| original == element)
                    .expect("element comes from the document");
                next.set_attr(next_elements[position], "GUID", new_value)
                    .map_err(|source| GuidManagerError::Xml {
                        path: path.to_path_buf(),
                        source,
                    })?;
            }
            let bytes = next.to_bytes();
            atomic_write(path, &bytes).map_err(fail)?;
            return Ok(places + global);
        }
        // Serialization changed the element order/count: fall back to editing
        // the Document for all list attributes.
        let mut doc = doc;
        for (element, new_value, _) in &list_edits {
            doc.set_attr(*element, "GUID", new_value)
                .map_err(|source| GuidManagerError::Xml {
                    path: path.to_path_buf(),
                    source,
                })?;
        }
        let intermediate = doc.to_bytes();
        let next =
            Document::parse_bytes(&intermediate).map_err(|source| GuidManagerError::Xml {
                path: path.to_path_buf(),
                source,
            })?;
        let mut text = next.source().to_owned();
        let global = apply_global_renames(&mut text, renames);
        if places + global > 0 {
            atomic_write(path, &next.encode_text(&text)).map_err(fail)?;
        }
        return Ok(places + global);
    }
    let spans: Vec<(usize, usize, String)> = list_edits
        .iter()
        .filter_map(|(_, new_value, span)| {
            let span = span.as_ref()?;
            Some((span.start, span.end, new_value.clone()))
        })
        .collect();
    let mut text = apply_source_edits(doc.source(), &spans);
    places += apply_global_renames(&mut text, renames);
    if places > 0 {
        let encoded = doc.encode_text(&text);
        atomic_write(path, &encoded).map_err(fail)?;
    }
    Ok(places)
}

fn collect_elements(document: &Document, node: NodeId, out: &mut Vec<NodeId>) {
    for child in document.children(node) {
        if document.node_kind(child) == Some(NodeKind::Element) {
            out.push(child);
        }
        collect_elements(document, child, out);
    }
}

fn replace_list_tokens(raw: &str, renames: &[(u32, u32)]) -> (String, usize) {
    let mut tokens: Vec<String> = raw.split(',').map(str::to_owned).collect();
    let mut places = 0usize;
    for &(old, new) in renames {
        let old = old.to_string();
        let new = new.to_string();
        for token in &mut tokens {
            if *token == old {
                *token = new.clone();
                places += 1;
            }
        }
    }
    (tokens.join(","), places)
}

fn apply_global_renames(text: &mut String, renames: &[(u32, u32)]) -> usize {
    let mut places = 0usize;
    for (old, new) in renames {
        for (open, close) in [('>', '<'), ('"', '"'), ('\'', '\'')] {
            let old = format!("{open}{old}{close}");
            places += text.matches(&old).count();
            *text = text.replace(&old, &format!("{open}{new}{close}"));
        }
    }
    places
}

fn apply_source_edits(text: &str, edits: &[(usize, usize, String)]) -> String {
    let mut sorted: Vec<&(usize, usize, String)> = edits.iter().collect();
    sorted.sort_by_key(|edit| edit.0);
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for (start, end, replacement) in sorted {
        if *start < last || *end > text.len() || *start > *end {
            continue;
        }
        out.push_str(&text[last..*start]);
        out.push_str(replacement);
        last = *end;
    }
    out.push_str(&text[last..]);
    out
}

/// `GUIDCHECK($CHECKARR)` (56219-56237, dead in 5.5): scan each mod folder in
/// `target_root` for `//Values/Standard/GUID` values contained in `check` and
/// report the matching mods.
pub fn guid_check(target_root: &Path, check: &[u32]) -> GuidCheckReport {
    let mut report = GuidCheckReport::default();
    let wanted: BTreeSet<u32> = check.iter().copied().collect();
    let mods = match list_mod_folders(target_root) {
        Ok(mods) => mods,
        Err(message) => {
            report.warnings.push(message);
            return report;
        }
    };
    for (name, _root, assets) in mods {
        if !assets.is_file() {
            continue;
        }
        let doc = match read_xml_document(&assets) {
            Ok(doc) => doc,
            Err(error) => {
                report.warnings.push(error.to_string());
                continue;
            }
        };
        if !doc.is_well_formed() {
            report.warnings.push(format!(
                "{}: XML is not well-formed; skipped",
                assets.display()
            ));
            continue;
        }
        report.scanned += 1;
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        for guid in values_standard_guids(&doc) {
            if wanted.contains(&guid) && seen.insert(guid) {
                report.matches.push(GuidCheckMatch {
                    guid,
                    mod_name: name.clone(),
                });
            }
        }
    }
    report
}

/// One `GUIDCHECK` match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidCheckMatch {
    pub guid: u32,
    pub mod_name: String,
}

/// Result of [`guid_check`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuidCheckReport {
    pub matches: Vec<GuidCheckMatch>,
    pub scanned: usize,
    pub warnings: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_guids_in_file_refuses_a_new_guid_that_is_also_an_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("assets.xml");
        let original = "<ModOps>\r\n  <ModOp GUID=\"111,222\" Type=\"add\" Path=\"/Values\"/>\r\n</ModOps>\r\n";
        fs::write(&path, original).unwrap();
        let error = replace_guids_in_file(&path, &[(111, 222), (222, 333)]).unwrap_err();
        assert!(
            matches!(error, GuidManagerError::RenameChain { guid: 222 }),
            "unexpected error: {error:?}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}
