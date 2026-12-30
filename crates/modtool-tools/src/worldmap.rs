//! World-map helpers shared by AssetFix and WatchDog.
//!
//! C# originals:
//!
//! | Function | AssetFix (lines) | WatchDog (lines) |
//! |---|---|---|
//! | `fixWorldMap` | 148-256 | - |
//! | `deleteWorldMap` | 121-146 | - |
//! | `readSplines` | 258-270 | 601-616 |
//! | `countSplines` | 272-285 | - |
//! | `replaceSplines` | 287-364 | 618-698 |
//! | `CalcZ` | 366-369 | - |
//!
//! Paths differ between the tools: AssetFix edits
//! `<AnnoMods>\[Sessions] ModTool\data\graphics\ui\3d_objects\world_map\world_map_01.xml`
//! while WatchDog edits `<AnnoMods>\[Map] 000\data\graphics\ui\3d_objects\world_map\world_map_01.xml`.
//! The original functions take `AnnoMods` as an explicit argument, so the
//! derived helpers [`assetfix_world_map_path`] and [`watchdog_world_map_path`]
//! preserve that behaviour without relying on a working directory. Direct
//! engine APIs can also pass the world-map XML path itself.
//!
//! # Fixes over the C# code
//!
//! * Every null/number/parse crash (`IdCounter`, missing `SplineData`,
//!   `Groups`, `ControlPoints`, `ApproximationPoints`, `x`/`z`, missing
//!   previous sibling) becomes a structured error or a recorded warning.
//! * `deleteWorldMap` now removes the whole `<v>` spline record whose `<Name>`
//!   matches `_guid`/`guid_`; C# removed only the `<Name>` child and left an
//!   unnamed orphan `<v>` (with its Id, points and ApproximationMapping) in
//!   the world map, which corrupted the converted map. The preceding `<k>`
//!   label is still only removed when it is a `<k>` containing the GUID.
//! * `replaceSplines` matches spline names with direct DOM comparisons instead
//!   of concatenating names into an XPath predicate (safe for quotes and `]`).
//! * `splines.txt` is validated up front; malformed lines are reported rather
//!   than throwing `IndexOutOfRangeException` after partially mutating the
//!   document. Writes are atomic, so a failure never leaves a truncated
//!   world-map file.
//! * `countSplines` was unreachable in C# because two identical
//!   `args[1] == "-l"` branches existed (AssetFix 451-462). It is exposed as
//!   `-n` in the new CLI and via [`count_splines`]; `-l` keeps its live
//!   readSplines meaning.
//! * The two spline formats are intentionally preserved:
//!   `readSplines` emits `x|z` lines (consumed by the AutoIt list view), while
//!   `replaceSplines` reads `name;name2;flag` + `x;y;z` lines (written by the
//!   AutoIt save handler, AssetEditor_555:77245/77513-77522). They are
//!   different producers/consumers by design, not a round-trip API.
//! * WatchDog's reversed `ApproximationPoints` loop runs forward whereas
//!   AssetFix's runs backward (WatchDog 678-692 vs AssetFix 347-361). That
//!   inconsistency is preserved through [`SplineVariant`] because the two
//!   tools' outputs are consumed by different workflows; [`SplineVariant`]
//!   makes it explicit and testable.
//! * The C# `fixWorldMap` strips every `<i>` descendant from cloned spline
//!   entries (`xmlNode3.SelectNodes("//i")`, 194-197/204-207/211-214). The
//!   intent is not documented anywhere; the port preserves the exact output
//!   (control points are not copied to cloned splines) rather than inventing
//!   geometry. This is documented as an unresolved legacy behaviour.

use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use serde::Serialize;

use crate::common::{
    ToolsError, all_elements, csharp_inner_text, descendants_named_inclusive, first_element_named,
    first_in_subtree_named, inner_xml_contains, previous_csharp_sibling, read_document,
    read_input_text, split_semicolon,
};
use crate::pretty::save_pretty;

pub const ASSETFIX_WORLD_MAP_RELATIVE: &str =
    "[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.xml";
pub const WATCHDOG_WORLD_MAP_RELATIVE: &str =
    "[Map] 000/data/graphics/ui/3d_objects/world_map/world_map_01.xml";

/// AssetFix's world-map path beneath an explicit `AnnoMods` root (the `mods`
/// folder passed to `AssetFix <AnnoMods> -w/-l/-s/-d`).
pub fn assetfix_world_map_path(anno_mods: &Path) -> PathBuf {
    anno_mods
        .join("[Sessions] ModTool")
        .join("data/graphics/ui/3d_objects/world_map/world_map_01.xml")
}

/// WatchDog's world-map path beneath an explicit `AnnoMods` root.
pub fn watchdog_world_map_path(anno_mods: &Path) -> PathBuf {
    anno_mods
        .join("[Map] 000")
        .join("data/graphics/ui/3d_objects/world_map/world_map_01.xml")
}

/// Which tool's `replaceSplines` ordering to reproduce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SplineVariant {
    /// AssetFix: reversed `ControlPoints` and `ApproximationPoints` both walk
    /// the input lines backwards.
    AssetFix,
    /// WatchDog: reversed `ControlPoints` walks backwards, reversed
    /// `ApproximationPoints` walks forwards (C# inconsistency, preserved).
    WatchDog,
}

// ---------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FixWorldMapReport {
    pub world_map: PathBuf,
    pub new_guid: String,
    pub x_pos: String,
    pub y_pos: String,
    pub previous_id_counter: i64,
    pub new_id_counter: i64,
    /// Matching `<v>` records cloned and appended for the spline connections.
    pub spline_clones_appended: usize,
    /// Matching `<k>` records cloned and appended.
    pub k_clones_appended: usize,
    /// Reverse `XXX_<guid>` / `<guid>_XXX` pairs added for the first match.
    pub reverse_pairs_added: usize,
    /// `<i>` groups cloned and appended.
    pub groups_appended: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeleteWorldMapReport {
    pub world_map: PathBuf,
    pub guid: String,
    /// Spline `<v>` records removed. The C# code removed only the `<Name>`
    /// child, leaving unnamed orphan `<v>` records behind; the port removes
    /// the whole record (bug fix).
    pub splines_removed: usize,
    /// Preceding `<k>` records removed with them.
    pub k_records_removed: usize,
    /// `<i>` groups removed from `//DummyRoot/Groups`.
    pub groups_removed: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReadSplinesReport {
    pub world_map: PathBuf,
    pub xpath: String,
    /// One `(x, z)` pair per selected node, in selection order.
    pub points: Vec<(String, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CountSplinesReport {
    pub world_map: PathBuf,
    pub xpath: String,
    pub count: usize,
    pub points: Vec<(String, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReplaceSplinesReport {
    pub world_map: PathBuf,
    pub source: Option<PathBuf>,
    pub name: String,
    pub name2: String,
    /// Raw flag field from the header; `"1"` triggers the reversed spline.
    pub flag: String,
    pub point_lines: usize,
    /// Forward spline `<Name>_<Name2>` was found and updated.
    pub forward_updated: bool,
    /// Reversed spline `<Name2>_<Name>` was requested (`flag == "1"`) and updated.
    pub reverse_updated: bool,
    /// `<i>` children appended to ControlPoints and ApproximationPoints.
    pub control_points_appended: usize,
    pub approximation_points_appended: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// fixWorldMap / deleteWorldMap (AssetFix)
// ---------------------------------------------------------------------------

/// Port of AssetFix `fixWorldMap(newguid, xpos, ypos)` (lines 148-256),
/// operating on an explicit world-map file.
///
/// For every `<v><Name>` containing the hard-coded source GUID `180023` that is
/// preceded by a `<k>` containing `180023`, the record and its `<k>` are cloned
/// with `180023` replaced by `new_guid`, ids are assigned from `IdCounter + 1`,
/// the first match additionally gets `XXX_<guid>`/`<guid>_XXX` reverse pairs,
/// and matching groups under `//DummyRoot/Groups` are cloned with their first
/// `<Position><x>/<z>` replaced by `x_pos`/`y_pos`. The `XXX` markers are
/// finally replaced with the literal `180023`. The C# quirks are preserved; see
/// the module docs.
pub fn fix_world_map(
    world_map: &Path,
    new_guid: &str,
    x_pos: &str,
    y_pos: &str,
) -> Result<FixWorldMapReport, ToolsError> {
    let mut document = read_document(world_map)?;
    let root = document.root_element().ok_or_else(|| {
        ToolsError::missing_element(world_map.display().to_string(), "root element")
    })?;
    let id_counter_node = first_element_named(&document, "IdCounter").ok_or_else(|| {
        ToolsError::missing_element(world_map.display().to_string(), "//IdCounter")
    })?;
    let previous_id_counter =
        parse_id(&csharp_inner_text(&document, id_counter_node), "IdCounter")?;
    let mut num = previous_id_counter
        .checked_add(1)
        .ok_or_else(|| ToolsError::data(Some(world_map.to_path_buf()), "IdCounter overflow"))?;
    let mut report = FixWorldMapReport {
        world_map: world_map.to_path_buf(),
        new_guid: new_guid.to_owned(),
        x_pos: x_pos.to_owned(),
        y_pos: y_pos.to_owned(),
        previous_id_counter,
        ..FixWorldMapReport::default()
    };

    // ---- SplineData / v / k records --------------------------------------
    match first_element_named(&document, "SplineData") {
        Some(spline_data) => {
            // C#: splineData.SelectNodes("//v/Name") -> all v/Name in the doc.
            let names = all_v_names(&document);
            let mut num2 = 0usize;
            for name_node in names {
                if !csharp_inner_text(&document, name_node).contains("180023") {
                    continue;
                }
                let Some(v_node) = document.parent(name_node) else {
                    continue;
                };
                if document.name(v_node) != Some("v") {
                    continue;
                }
                let Some(previous) = previous_csharp_sibling(&document, v_node) else {
                    report.warnings.push(
                        "spline record has no previous sibling; skipped (C# threw NullReferenceException)"
                            .to_owned(),
                    );
                    continue;
                };
                if document.name(previous) != Some("k") {
                    continue;
                }
                let Some(parent) = document.parent(v_node) else {
                    continue;
                };
                let cloned_v = document.clone_subtree(v_node)?;
                if !inner_xml_contains(&document, previous, "180023") {
                    continue;
                }
                let cloned_k = document.clone_subtree(previous)?;
                // xmlNode4.InnerText = InnerText.Replace("180023", newguid)
                let k_text = csharp_inner_text(&document, previous).replace("180023", new_guid);
                document.set_text_content(cloned_k, &k_text)?;
                // xmlNode3.SelectSingleNode("//Name").InnerText = ...
                let Some(cloned_name) = first_in_subtree_named(&document, cloned_v, "Name") else {
                    report.warnings.push(
                        "cloned spline record has no Name; skipped (C# threw NullReferenceException)"
                            .to_owned(),
                    );
                    continue;
                };
                let name_text = csharp_inner_text(&document, cloned_name).replace("180023", new_guid);
                document.set_text_content(cloned_name, &name_text)?;
                let Some(cloned_id) = first_in_subtree_named(&document, cloned_v, "Id") else {
                    report.warnings.push(
                        "cloned spline record has no Id; skipped (C# threw NullReferenceException)"
                            .to_owned(),
                    );
                    continue;
                };
                document.set_text_content(cloned_id, &num.to_string())?;
                num += 1;

                if num2 == 0 {
                    num2 = 1;
                    let k_one = document.clone_subtree(cloned_k)?;
                    let k_two = document.clone_subtree(cloned_k)?;
                    let v_one = document.clone_subtree(cloned_v)?;
                    let v_two = document.clone_subtree(cloned_v)?;
                    document.set_text_content(k_one, &format!("XXX_{new_guid}"))?;
                    document.append_child(parent, k_one)?;
                    set_first_id_and_name(
                        &mut document,
                        v_one,
                        &mut num,
                        &format!("XXX_{new_guid}"),
                        world_map,
                    )?;
                    remove_all_named(&mut document, v_one, "i")?;
                    document.append_child(parent, v_one)?;
                    document.set_text_content(k_two, &format!("{new_guid}_XXX"))?;
                    document.append_child(parent, k_two)?;
                    set_first_id_and_name(
                        &mut document,
                        v_two,
                        &mut num,
                        &format!("{new_guid}_XXX"),
                        world_map,
                    )?;
                    remove_all_named(&mut document, v_two, "i")?;
                    document.append_child(parent, v_two)?;
                    report.reverse_pairs_added += 2;
                }
                document.append_child(parent, cloned_k)?;
                report.k_clones_appended += 1;
                remove_all_named(&mut document, cloned_v, "i")?;
                document.append_child(parent, cloned_v)?;
                report.spline_clones_appended += 1;
            }

            // C# lines 217-230: replace XXX with 180023 in //k and //v/Name.
            let k_nodes: Vec<NodeId> = all_elements(&document)
                .into_iter()
                .filter(|&node| document.name(node) == Some("k"))
                .collect();
            for k in k_nodes {
                let text = csharp_inner_text(&document, k);
                if text.contains("XXX") {
                    document.set_text_content(k, &text.replace("XXX", "180023"))?;
                }
            }
            for name in all_v_names(&document) {
                let text = csharp_inner_text(&document, name);
                if text.contains("XXX") {
                    document.set_text_content(name, &text.replace("XXX", "180023"))?;
                }
            }
            let _ = spline_data;
        }
        None => report.warnings.push(
            "no //SplineData element; spline records were not cloned (C# threw NullReferenceException)"
                .to_owned(),
        ),
    }

    // ---- Groups -----------------------------------------------------------
    match find_dummy_root_groups(&document, root) {
        Some(groups) => {
            let group_names: Vec<NodeId> = document
                .children_named(groups, "i")
                .flat_map(|group| document.children_named(group, "Name"))
                .collect();
            for item in group_names {
                if !csharp_inner_text(&document, item).contains("180023") {
                    continue;
                }
                let Some(group) = document.parent(item) else {
                    continue;
                };
                let Some(groups_parent) = document.parent(group) else {
                    continue;
                };
                let clone = document.clone_subtree(group)?;
                if let Some(position) = first_in_subtree_named(&document, clone, "Position") {
                    if let Some(x) = document.child(position, "x") {
                        document.set_text_content(x, x_pos)?;
                    } else {
                        report.warnings.push(
                            "cloned group has no Position/x; x coordinate not set (C# threw NullReferenceException)"
                                .to_owned(),
                        );
                    }
                    if let Some(z) = document.child(position, "z") {
                        document.set_text_content(z, y_pos)?;
                    } else {
                        report.warnings.push(
                            "cloned group has no Position/z; z coordinate not set (C# threw NullReferenceException)"
                                .to_owned(),
                        );
                    }
                } else {
                    report.warnings.push(
                        "cloned group has no Position; coordinates not set (C# threw NullReferenceException)"
                            .to_owned(),
                    );
                }
                let names: Vec<NodeId> =
                    descendants_named_inclusive(&document, clone, "Name").collect();
                for name in names {
                    let text = csharp_inner_text(&document, name).replace("180023", new_guid);
                    document.set_text_content(name, &text)?;
                }
                let ids: Vec<NodeId> =
                    descendants_named_inclusive(&document, clone, "Id").collect();
                for id in ids {
                    document.set_text_content(id, &num.to_string())?;
                    num += 1;
                }
                document.append_child(groups_parent, clone)?;
                report.groups_appended += 1;
            }
        }
        None => report.warnings.push(
            "no //DummyRoot/Groups element; groups were not cloned (C# threw NullReferenceException)"
                .to_owned(),
        ),
    }

    let new_id_counter = num - 1;
    document.set_text_content(id_counter_node, &new_id_counter.to_string())?;
    save_pretty(&document, world_map)?;
    report.new_id_counter = new_id_counter;
    Ok(report)
}

fn parse_id(text: &str, context: &str) -> Result<i64, ToolsError> {
    text.trim().parse::<i64>().map_err(|error| {
        ToolsError::data(None, format!("invalid {context} value {text:?}: {error}"))
    })
}

fn set_first_id_and_name(
    document: &mut Document,
    clone: NodeId,
    num: &mut i64,
    new_name: &str,
    world_map: &Path,
) -> Result<(), ToolsError> {
    let context = world_map.display().to_string();
    let id = first_in_subtree_named(document, clone, "Id")
        .ok_or_else(|| ToolsError::missing_element(context.clone(), "cloned record //Id"))?;
    document.set_text_content(id, &num.to_string())?;
    *num += 1;
    let name = first_in_subtree_named(document, clone, "Name")
        .ok_or_else(|| ToolsError::missing_element(context, "cloned record //Name"))?;
    document.set_text_content(name, new_name)?;
    Ok(())
}

/// All `<Name>` elements that are direct children of `<v>` elements anywhere,
/// matching C# `//v/Name`.
fn all_v_names(document: &Document) -> Vec<NodeId> {
    let mut names = Vec::new();
    for element in all_elements(document) {
        if document.name(element) != Some("v") {
            continue;
        }
        for name in document.children_named(element, "Name") {
            names.push(name);
        }
    }
    names
}

fn remove_all_named(
    document: &mut Document,
    base: NodeId,
    name: &str,
) -> Result<usize, ToolsError> {
    let nodes: Vec<NodeId> = document
        .descendants(base)
        .filter(|&node| document.name(node) == Some(name))
        .collect();
    let mut removed = 0;
    for node in nodes {
        if document.parent(node).is_some() {
            document.remove(node)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Find `//DummyRoot/Groups`: first `DummyRoot` anywhere, then its direct
/// `Groups` child. On a detached/attached document root this is the C# XPath
/// used by `fixWorldMap`/`deleteWorldMap`.
fn find_dummy_root_groups(document: &Document, root: NodeId) -> Option<NodeId> {
    let dummy_root = std::iter::once(root)
        .chain(document.descendants(root))
        .find(|&node| document.name(node) == Some("DummyRoot"))?;
    document.child(dummy_root, "Groups")
}

/// Port of AssetFix `deleteWorldMap(newguid)` (lines 121-146).
pub fn delete_world_map(world_map: &Path, guid: &str) -> Result<DeleteWorldMapReport, ToolsError> {
    let mut document = read_document(world_map)?;
    let root = document.root_element().ok_or_else(|| {
        ToolsError::missing_element(world_map.display().to_string(), "root element")
    })?;
    let mut report = DeleteWorldMapReport {
        world_map: world_map.to_path_buf(),
        guid: guid.to_owned(),
        ..DeleteWorldMapReport::default()
    };
    let underscore = format!("_{guid}");
    let guid_underscore = format!("{guid}_");

    if first_element_named(&document, "SplineData").is_some() {
        let names = all_v_names(&document);
        for name_node in names {
            let text = csharp_inner_text(&document, name_node);
            if !(text.contains(&underscore) || text.contains(&guid_underscore)) {
                continue;
            }
            let Some(v_node) = document.parent(name_node) else {
                continue;
            };
            let previous = previous_csharp_sibling(&document, v_node);
            // Fixed: remove the entire `<v>` record, not only its `<Name>`
            // child. C# left an unnamed `<v>` with its Id/points/mapping in
            // place, which corrupted the converted world map. The `<k>`
            // label is removed under the original guard (previous sibling is
            // a `<k>` containing the GUID); the `<v>` itself is removed
            // whenever its `<Name>` matches `_guid`/`guid_`.
            if let Some(v_node) = document.parent(name_node)
                && document.parent(v_node).is_some()
            {
                document.remove(v_node)?;
                report.splines_removed += 1;
            }
            if let Some(previous) = previous
                && document.name(previous) == Some("k")
                && inner_xml_contains(&document, previous, guid)
                && document.parent(previous).is_some()
            {
                document.remove(previous)?;
                report.k_records_removed += 1;
            }
        }
    } else {
        report.warnings.push(
            "no //SplineData element; spline records not inspected (C# threw NullReferenceException)"
                .to_owned(),
        );
    }

    match find_dummy_root_groups(&document, root) {
        Some(groups) => {
            let group_names: Vec<NodeId> = document
                .children_named(groups, "i")
                .flat_map(|group| document.children_named(group, "Name"))
                .collect();
            for name_node in group_names {
                if !csharp_inner_text(&document, name_node).contains(guid) {
                    continue;
                }
                let Some(group) = document.parent(name_node) else {
                    continue;
                };
                if document.parent(group).is_some() {
                    document.remove(group)?;
                    report.groups_removed += 1;
                }
            }
        }
        None => report.warnings.push(
            "no //DummyRoot/Groups element; groups not inspected (C# threw NullReferenceException)"
                .to_owned(),
        ),
    }
    save_pretty(&document, world_map)?;
    Ok(report)
}

// ---------------------------------------------------------------------------
// readSplines / countSplines
// ---------------------------------------------------------------------------

/// Port of `readSplines(strX)` (AssetFix 258-270 / WatchDog 601-616): evaluate
/// the XPath on the world map, take each selected node's direct `x` and `z`
/// children and return `x|z` pairs. The caller decides whether to write
/// `splines.txt` (AssetFix) or also `WD.result` (WatchDog).
pub fn read_splines(world_map: &Path, xpath: &str) -> Result<ReadSplinesReport, ToolsError> {
    let document = read_document(world_map)?;
    let root = document.root_element().ok_or_else(|| {
        ToolsError::missing_element(world_map.display().to_string(), "root element")
    })?;
    let nodes = crate::xpath::select_nodes(&document, root, xpath)?;
    let mut points = Vec::with_capacity(nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        let x = document.child(*node, "x").ok_or_else(|| {
            ToolsError::missing_element(
                format!("selected node #{} in {}", index + 1, world_map.display()),
                "x",
            )
        })?;
        let z = document.child(*node, "z").ok_or_else(|| {
            ToolsError::missing_element(
                format!("selected node #{} in {}", index + 1, world_map.display()),
                "z",
            )
        })?;
        points.push((
            csharp_inner_text(&document, x),
            csharp_inner_text(&document, z),
        ));
    }
    Ok(ReadSplinesReport {
        world_map: world_map.to_path_buf(),
        xpath: xpath.to_owned(),
        points,
        output: None,
    })
}

/// Write the `x|z` lines consumed by the AutoIt world-map list view. The
/// original deletes the old file first and appends with `Environment.NewLine`;
/// this port computes the complete content and writes atomically (empty output
/// still creates an empty file).
pub fn write_read_splines(
    world_map: &Path,
    xpath: &str,
    output: &Path,
) -> Result<ReadSplinesReport, ToolsError> {
    let mut report = read_splines(world_map, xpath)?;
    let mut bytes = Vec::new();
    for (x, z) in &report.points {
        bytes.extend_from_slice(format!("{x}|{z}").as_bytes());
        bytes.extend_from_slice(b"\r\n");
    }
    crate::common::write_atomic(output, &bytes)?;
    report.output = Some(output.to_path_buf());
    Ok(report)
}

/// Port of `countSplines(strX)` (AssetFix 272-285): same selection as
/// `readSplines`, then writes the count followed by the `x|z` rows to
/// `splines_count.txt`. Unreachable in the C# CLI because of the duplicate
/// `-l` branch; exposed as API and as `-n` in [`crate::assetfix`].
pub fn count_splines(
    world_map: &Path,
    xpath: &str,
    output: &Path,
) -> Result<CountSplinesReport, ToolsError> {
    let read = read_splines(world_map, xpath)?;
    let mut bytes = read.points.len().to_string().into_bytes();
    for (x, z) in &read.points {
        bytes.extend_from_slice(format!("{x}|{z}").as_bytes());
        bytes.extend_from_slice(b"\r\n");
    }
    crate::common::write_atomic(output, &bytes)?;
    Ok(CountSplinesReport {
        world_map: read.world_map,
        xpath: read.xpath,
        count: read.points.len(),
        points: read.points,
        output: Some(output.to_path_buf()),
    })
}

// ---------------------------------------------------------------------------
// replaceSplines
// ---------------------------------------------------------------------------

/// One `x;y;z` data row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplinePoint {
    pub x: String,
    pub y: String,
    pub z: String,
}

/// Parse the first line and the `x;y;z` rows of a `splines.txt` string.
/// Mirrors C# `File.ReadAllLines` + `Split(';')`, with explicit validation
/// instead of `IndexOutOfRangeException`.
pub fn parse_splines_text(
    text: &str,
) -> Result<(String, String, String, Vec<SplinePoint>), ToolsError> {
    let lines = crate::common::read_csharp_lines(text);
    let Some(header) = lines.first() else {
        return Err(ToolsError::data(None, "splines.txt is empty"));
    };
    let header_parts = split_semicolon(header);
    if header_parts.len() < 3 {
        return Err(ToolsError::data(
            None,
            format!("splines.txt header must be name;name2;flag, got {header:?}"),
        ));
    }
    let mut points = Vec::with_capacity(lines.len().saturating_sub(1));
    for (index, line) in lines.iter().enumerate().skip(1) {
        let parts = split_semicolon(line);
        if parts.len() < 3 {
            return Err(ToolsError::data(
                None,
                format!("splines.txt line {} must be x;y;z, got {line:?}", index + 1),
            ));
        }
        points.push(SplinePoint {
            x: parts[0].to_owned(),
            y: parts[1].to_owned(),
            z: parts[2].to_owned(),
        });
    }
    Ok((
        header_parts[0].to_owned(),
        header_parts[1].to_owned(),
        header_parts[2].to_owned(),
        points,
    ))
}

/// Replace the points of a spline in an already loaded world-map document.
pub fn replace_splines_in_document(
    document: &mut Document,
    splines_text: &str,
    variant: SplineVariant,
    world_map: &Path,
) -> Result<ReplaceSplinesReport, ToolsError> {
    let (name, name2, flag, points) = parse_splines_text(splines_text)?;
    let mut report = ReplaceSplinesReport {
        world_map: world_map.to_path_buf(),
        source: None,
        name: name.clone(),
        name2: name2.clone(),
        flag: flag.clone(),
        point_lines: points.len(),
        ..ReplaceSplinesReport::default()
    };
    let forward_name = format!("{name}_{name2}");
    let (found, control, approx) =
        update_spline_points(document, &forward_name, &points, false, false, world_map)?;
    report.forward_updated = found;
    report.control_points_appended += control;
    report.approximation_points_appended += approx;
    if flag == "1" {
        let reverse_name = format!("{name2}_{name}");
        let reverse_approx = matches!(variant, SplineVariant::AssetFix);
        let (found, control, approx) = update_spline_points(
            document,
            &reverse_name,
            &points,
            true,
            reverse_approx,
            world_map,
        )?;
        report.reverse_updated = found;
        report.control_points_appended += control;
        report.approximation_points_appended += approx;
    }
    Ok(report)
}

/// Clear and refill `<ControlPoints>` / `<ApproximationPoints>` of a spline.
/// Returns `(spline_found, control_count, approx_count)`. Mirrors C#
/// replacement order.
fn update_spline_points(
    document: &mut Document,
    spline_name: &str,
    points: &[SplinePoint],
    reverse_control: bool,
    reverse_approx: bool,
    world_map: &Path,
) -> Result<(bool, usize, usize), ToolsError> {
    let matches = matching_splines(document, spline_name);
    // C# clears i children of *every* matching spline first.
    for v in &matches {
        for container_name in ["ControlPoints", "ApproximationPoints"] {
            if let Some(container) = document.child(*v, container_name) {
                clear_i_children(document, container)?;
            }
        }
    }
    let Some(first) = matches.first().copied() else {
        if points.is_empty() {
            return Ok((false, 0, 0));
        }
        return Err(ToolsError::missing_element(
            world_map.display().to_string(),
            format!("//SplineData/v[Name='{spline_name}']"),
        ));
    };
    let control = document.child(first, "ControlPoints").ok_or_else(|| {
        ToolsError::missing_element(
            world_map.display().to_string(),
            format!("{spline_name}/ControlPoints"),
        )
    })?;
    let approximation = document
        .child(first, "ApproximationPoints")
        .ok_or_else(|| {
            ToolsError::missing_element(
                world_map.display().to_string(),
                format!("{spline_name}/ApproximationPoints"),
            )
        })?;
    let mut control_count = 0;
    if !points.is_empty() {
        if reverse_control {
            for point in points.iter().rev() {
                append_point(document, control, point)?;
                control_count += 1;
            }
        } else {
            for point in points {
                append_point(document, control, point)?;
                control_count += 1;
            }
        }
    }
    let mut approx_count = 0;
    if !points.is_empty() {
        if reverse_approx {
            for point in points.iter().rev() {
                append_point(document, approximation, point)?;
                approx_count += 1;
            }
        } else {
            for point in points {
                append_point(document, approximation, point)?;
                approx_count += 1;
            }
        }
    }
    Ok((true, control_count, approx_count))
}

fn clear_i_children(document: &mut Document, container: NodeId) -> Result<(), ToolsError> {
    let children: Vec<NodeId> = document.children_named(container, "i").collect();
    for child in children {
        if document.parent(child).is_some() {
            document.remove(child)?;
        }
    }
    Ok(())
}

fn append_point(
    document: &mut Document,
    container: NodeId,
    point: &SplinePoint,
) -> Result<(), ToolsError> {
    let i = document.new_element("i")?;
    for (name, value) in [("x", &point.x), ("y", &point.y), ("z", &point.z)] {
        let child = document.new_element(name)?;
        if !value.is_empty() {
            document.set_text_content(child, value)?;
        }
        document.append_child(i, child)?;
    }
    document.append_child(container, i)?;
    Ok(())
}

/// Find splines matching `//SplineData/v[Name='spline_name']` in document
/// order, without interpolating the name into XPath.
fn matching_splines(document: &Document, spline_name: &str) -> Vec<NodeId> {
    let mut matches = Vec::new();
    for element in all_elements(document) {
        if document.name(element) != Some("SplineData") {
            continue;
        }
        for v in document.children_named(element, "v") {
            let name_matches = document
                .children_named(v, "Name")
                .any(|name| csharp_inner_text(document, name) == spline_name);
            if name_matches {
                matches.push(v);
            }
        }
    }
    matches
}

/// Port of AssetFix `replaceSplines()` (lines 287-364) / WatchDog
/// `replaceSplines()` (618-698), reading `splines_path` and saving the world
/// map atomically. `source` is recorded in the report.
pub fn replace_splines_file(
    world_map: &Path,
    splines_path: &Path,
    variant: SplineVariant,
) -> Result<ReplaceSplinesReport, ToolsError> {
    let splines_text = read_input_text(splines_path)?;
    let mut document = read_document(world_map)?;
    let mut report = replace_splines_in_document(&mut document, &splines_text, variant, world_map)?;
    report.source = Some(splines_path.to_path_buf());
    save_pretty(&document, world_map)?;
    Ok(report)
}

/// Parse an `x;y;z` splines file for callers that already hold the text.
pub fn replace_splines_text(
    world_map: &Path,
    splines_text: &str,
    variant: SplineVariant,
) -> Result<ReplaceSplinesReport, ToolsError> {
    let mut document = read_document(world_map)?;
    let report = replace_splines_in_document(&mut document, splines_text, variant, world_map)?;
    save_pretty(&document, world_map)?;
    Ok(report)
}

/// AssetFix `CalcZ(double picZ)` (lines 366-369): the C# method is a dead
/// debug helper that only prints the result of
/// `250 * sqrt(153 * picZ / 125 + 25.2169) / 153 - 27`. The Rust port exposes
/// the arithmetic; formatting follows Rust's shortest round-trip `Display`
/// (the original used the current-culture `Double.ToString`).
pub fn calc_z(pic_z: f64) -> f64 {
    250.0 * (153.0 * pic_z / 125.0 + 25.2169).sqrt() / 153.0 - 27.0
}

/// Format [`calc_z`] the way the old console output would be used by a caller.
pub fn calc_z_string(pic_z: f64) -> String {
    calc_z(pic_z).to_string()
}
