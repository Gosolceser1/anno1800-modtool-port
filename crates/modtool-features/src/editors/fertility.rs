//! The fertility editor.

use std::io::{BufRead, BufReader};

use modtool_mods::names_guid;

use super::*;

/// Checkbox state returned by `_ISCHECKED` (44892–44900): 0 unchecked,
/// 1 checked, 2 indeterminate. Only the Africa tab has 3-state boxes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FertilityCheck {
    /// Unchecked (fertility not allowed in the region).
    #[default]
    Unchecked,
    /// Checked (fertility allowed, no irrigation boost).
    Checked,
    /// Indeterminate (Africa tab: allowed and boosted by irrigation; written
    /// as `RequiresIrrigation=1`/`BoostedByIrrigation=1` in the farm-fix).
    Irrigation,
}

impl FertilityCheck {
    /// AutoIt `_ISCHECKED` integer value.
    pub const fn autoit_state(self) -> u8 {
        match self {
            Self::Unchecked => 0,
            Self::Checked => 1,
            Self::Irrigation => 2,
        }
    }

    /// Build from an AutoIt `_ISCHECKED` value.
    pub const fn from_autoit_state(state: u8) -> Self {
        match state {
            1 => Self::Checked,
            2 => Self::Irrigation,
            _ => Self::Unchecked,
        }
    }
}

/// `$CFERTILITIES[10][64]` (58734) restricted to the four region tabs and the
/// rows of `$FERTGUIDS`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FertilityChecks {
    /// `tabs[region]`, region 0 = Moderate (`5000000`), 1 = Colony01
    /// (`5000001`), 2 = Arctic (`160001`), 3 = Africa (`114327`); each has
    /// [`FERTILITY_ROWS`] entries in [`FERTILITY_GUIDS`] order.
    pub tabs: [Vec<FertilityCheck>; 4],
}

impl Default for FertilityChecks {
    fn default() -> Self {
        Self::new()
    }
}

impl FertilityChecks {
    /// All boxes unchecked (the initial state of `FERTUPDATE`).
    pub fn new() -> Self {
        Self {
            tabs: std::array::from_fn(|_| vec![FertilityCheck::Unchecked; FERTILITY_ROWS]),
        }
    }

    /// Read one checkbox (`region` 0..4, `row` 0..30).
    pub fn get(&self, region: usize, row: usize) -> FertilityCheck {
        self.tabs
            .get(region)
            .and_then(|tab| tab.get(row))
            .copied()
            .unwrap_or(FertilityCheck::Unchecked)
    }

    /// Set one checkbox.
    pub fn set(&mut self, region: usize, row: usize, state: FertilityCheck) {
        if let Some(tab) = self.tabs.get_mut(region)
            && let Some(slot) = tab.get_mut(row)
        {
            *slot = state;
        }
    }
}

/// `FERTGETCHECKPOS($ID)` (58140–58148): row index of a fertility GUID in
/// `$FERTGUIDS`, or `None` when it is not one of the editable fertilities.
///
/// Deviation 13: 0-based `Option<usize>` instead of AutoIt's 1-based
/// `Return $T` / `Return 0` sentinel.
pub fn fert_get_check_pos(fertility_guid: &str) -> Option<usize> {
    FERTILITY_GUIDS
        .iter()
        .position(|candidate| *candidate == fertility_guid.trim())
}

/// Fertility GUIDs currently listed in an `AllowedFertilities` element of a
/// region asset or its ModOps wrapper.
fn allowed_fertilities(doc: &Document) -> Vec<String> {
    let mut allowed = Vec::new();
    for container in doc.descendants_named(doc.root(), "AllowedFertilities") {
        for item in doc.children_named(container, "Item") {
            if let Some(value) = doc.child_text(item, "Fertility") {
                let value = value.trim();
                if !value.is_empty() {
                    allowed.push(value.to_owned());
                }
            }
        }
    }
    // A document whose root itself is AllowedFertilities.
    if let Some(root) = doc.root_element()
        && doc.name(root) == Some("AllowedFertilities")
    {
        for item in doc.children_named(root, "Item") {
            if let Some(value) = doc.child_text(item, "Fertility") {
                let value = value.trim();
                if !value.is_empty() {
                    allowed.push(value.to_owned());
                }
            }
        }
    }
    allowed
}

fn farm_fix_requires_irrigation(farm_fix: Option<&Document>, field_guid: &str) -> bool {
    let Some(doc) = farm_fix else {
        return false;
    };
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        let Some(raw) = doc.attr(modop, "GUID") else {
            continue;
        };
        if !names_guid(&raw, field_guid) {
            continue;
        }
        if !doc.attr(modop, "Type").as_deref().is_some_and(|value| {
            modtool_core::modop_type::is_type(value, modtool_core::modop_type::ADD)
        }) {
            continue;
        }
        for value in doc.descendants_named(modop, "RequiresIrrigation") {
            if doc
                .text_content(value)
                .map(|text| text.trim() == "1")
                .unwrap_or(false)
            {
                return true;
            }
        }
        // XPath returns the first matching ModOp with a RequiresIrrigation
        // descendant; if this add has none, other add ModOps are probed.
    }
    false
}

/// `FERTUPDATE(ByRef $CFERTILITIES)` (58149–58197): read the four region
/// fertility-set documents (`5000000`, `5000001`, `160001`, `114327` working
/// copies, or the equivalent `<Asset>` documents from `assets.xml`) and the
/// farm-fix ModOps document into checkbox states.
///
/// Tabs 1–3 mark every listed fertility as [`FertilityCheck::Checked`].
/// Tab 4 (Africa) probes the farm-fix `ModuleIrrigation/RequiresIrrigation`
/// for the row's `$FERTFIELDS` mirror; `"1"` yields
/// [`FertilityCheck::Irrigation`].
///
/// Deviation 13: fertility GUIDs that are not in the table (those of own mods)
/// are skipped before indexing
/// `$FERTFIELDS`; the original probed `$FERTFIELDS[0]` for them.
pub fn fert_update(
    region_docs: &[Document],
    farm_fix: Option<&Document>,
) -> Result<FertilityChecks, EditorError> {
    let mut checks = FertilityChecks::new();
    for region in 0..4 {
        let Some(doc) = region_docs.get(region) else {
            continue;
        };
        for fertility in allowed_fertilities(doc) {
            let Some(row) = fert_get_check_pos(&fertility) else {
                continue;
            };
            let state = if region == 3 {
                let field = FERTILITY_FIELDS[row];
                if !field.is_empty() && farm_fix_requires_irrigation(farm_fix, field) {
                    FertilityCheck::Irrigation
                } else {
                    FertilityCheck::Checked
                }
            } else {
                FertilityCheck::Checked
            };
            checks.set(region, row, state);
        }
    }
    Ok(checks)
}

/// Build the per-field farm-fix ModOps and region strings
/// (`FERTSAVE` 58096–58131, 58041–58093).
fn build_farm_fix(
    checks: &FertilityChecks,
    region_docs: &mut [Document],
    names: &NameMap,
) -> Result<FertilitySaveOutcome, EditorError> {
    let mut region_strings: [String; FERTILITY_ROWS] = std::array::from_fn(|_| String::new());
    let mut irrigation: [bool; FERTILITY_ROWS] = [false; FERTILITY_ROWS];
    let mut patched_regions = 0usize;
    for (region, region_name) in REGION_NAMES.iter().enumerate() {
        let Some(doc) = region_docs.get_mut(region) else {
            // FERTSAVE ContinueLoop when the region file cannot be opened.
            continue;
        };
        patched_regions += 1;
        for row in 0..FERTILITY_ROWS {
            let state = checks.get(region, row);
            let fertility = FERTILITY_GUIDS[row];
            let included = !matches!(state, FertilityCheck::Unchecked);
            if included {
                region_strings[row].push_str(region_name);
                region_strings[row].push(';');
            }
            // Only the Africa tab (AutoIt $TAB = 4, region index 3) has
            // three-state boxes; its indeterminate state means irrigation.
            irrigation[row] = region == 3 && matches!(state, FertilityCheck::Irrigation);
            set_allowed_fertility(doc, fertility, included)?;
        }
    }
    for value in &mut region_strings {
        if value.ends_with(';') {
            value.pop();
        }
    }
    // FERTCREATEFARMFIXMOD (58023) to FERTCLOSEFARMFIXMOD (58031): written line
    // by line and not passed through BEAUTIFYXML.
    let mut farm_fix = String::from("<?xml version=\"1.0\"?>\r\n<ModOps>\r\n");
    for row in 0..FERTILITY_ROWS {
        let field = FERTILITY_FIELDS[row];
        if region_strings[row].is_empty() || field.is_empty() {
            continue;
        }
        let comment = text_for_id_cleaned(names, field, 2).replace(['\r', '\n'], " ");
        let comment = safe_comment(&comment);
        let bit = u8::from(irrigation[row]);
        for line in [
            format!("<!-- {comment} -->"),
            format!(
                "  <ModOp GUID=\"{field}\" Type=\"{}\" Path=\"//AssociatedRegions\">",
                modtool_core::modop_type::REPLACE
            ),
            format!("    <AssociatedRegions>{FARM_FIELD_REGIONS}</AssociatedRegions>"),
            "  </ModOp>".to_owned(),
            format!(
                "  <ModOp GUID=\"{field}\" Type=\"{}\" Path=\"/Values\">",
                modtool_core::modop_type::ADD
            ),
            "    <ModuleIrrigation>".to_owned(),
            "    </ModuleIrrigation>".to_owned(),
            "  </ModOp>".to_owned(),
            format!(
                "  <ModOp GUID=\"{field}\" Type=\"{}\" Path=\"/Values/ModuleIrrigation\">",
                modtool_core::modop_type::REMOVE
            ),
            "  </ModOp>".to_owned(),
            format!(
                "  <ModOp GUID=\"{field}\" Type=\"{}\" Path=\"/Values\">",
                modtool_core::modop_type::ADD
            ),
            "    <ModuleIrrigation>".to_owned(),
            format!("      <BoostedByIrrigation>{bit}</BoostedByIrrigation>"),
            format!("      <RequiresIrrigation>{bit}</RequiresIrrigation>"),
            "    </ModuleIrrigation>".to_owned(),
            "  </ModOp>".to_owned(),
        ] {
            farm_fix.push_str(&line);
            farm_fix.push_str("\r\n");
        }
    }
    farm_fix.push_str("</ModOps>\r\n");
    Ok(FertilitySaveOutcome {
        region_strings,
        irrigation,
        farm_fix,
        patched_regions,
    })
}

/// The original deletes the entry and appends it again (58060-58089), so ticked
/// goods stand at the end in the order of the table.
fn set_allowed_fertility(
    doc: &mut Document,
    fertility: &str,
    present: bool,
) -> Result<(), EditorError> {
    let Some(container) = doc
        .descendants_named(doc.root(), "AllowedFertilities")
        .next()
    else {
        return if present {
            Err(EditorError::MissingAllowedFertilities)
        } else {
            Ok(())
        };
    };
    let matching: Vec<NodeId> = doc
        .children_named(container, "Item")
        .filter(|item| {
            doc.child_text(*item, "Fertility")
                .is_some_and(|value| value.trim() == fertility)
        })
        .collect();
    for item in matching {
        doc.remove(item)?;
    }
    if present {
        let item = doc.new_element("Item")?;
        doc.append_child(container, item)?;
        let value = doc.new_element("Fertility")?;
        doc.set_text_content(value, fertility)?;
        doc.append_child(item, value)?;
    }
    Ok(())
}

/// Result of `FERTSAVE` (58035–58139) without the GUI/packaging steps.
#[derive(Debug, Clone)]
pub struct FertilitySaveOutcome {
    /// `$FERTREGIONSTRING[$T]` (1-based in AutoIt; index `row` here): the
    /// `;`-joined region list for each fertility row.
    pub region_strings: [String; FERTILITY_ROWS],
    /// `$FERTIRRIGATION[$T] <> ""`: whether the row was checked as
    /// irrigation-boosted on the Africa tab.
    pub irrigation: [bool; FERTILITY_ROWS],
    /// Text of `000000 [FarmFix].xml`.
    pub farm_fix: String,
    /// Number of region documents found and patched.
    pub patched_regions: usize,
}

/// `FERTSAVE` (58035–58139), data part: puts the ticks into the four region
/// documents and builds the farm fix. A missing region document is skipped;
/// goods that the window does not know stay.
pub fn fert_save(
    checks: &FertilityChecks,
    region_docs: &mut [Document],
    names: &NameMap,
) -> Result<FertilitySaveOutcome, EditorError> {
    build_farm_fix(checks, region_docs, names)
}

/// `FERTRESTORE` (58198–58201): replace the working `Fertility` directory
/// with the pristine `EditorFiles/Fertility` copy (`DirRemove` + `DirCopy`).
///
/// The lists of the regions come from `game_assets`, the `assets.xml` of the installed game, when
/// it is there. The shipped ones are from May 2022 and replace the whole list of a region: the
/// original takes herbs and orchids from the New World with every fertility mod.
pub fn fert_restore(
    source_dir: &Path,
    work_dir: &Path,
    game_assets: &Path,
) -> Result<(), EditorError> {
    // Validate the source before removing the working copy: the original
    // DirRemove/DirCopy sequence destroyed the working directory even when
    // the pristine source was missing.
    let metadata = fs::metadata(source_dir).map_err(|error| io_error(source_dir, error))?;
    if !metadata.is_dir() {
        return Err(EditorError::Invalid(format!(
            "{} is not a directory",
            source_dir.display()
        )));
    }
    if work_dir.as_os_str().is_empty() || work_dir == source_dir {
        return Err(EditorError::Invalid(
            "fertility working directory must differ from the source directory".to_owned(),
        ));
    }
    if work_dir.exists() {
        fs::remove_dir_all(work_dir).map_err(|error| io_error(work_dir, error))?;
    }
    if let Some(parent) = work_dir.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    copy_dir_recursive(source_dir, work_dir)?;
    let Ok(assets) = fs::File::open(game_assets) else {
        return Ok(());
    };
    let regions = game_fertilities(BufReader::with_capacity(1 << 20, assets))
        .map_err(|error| io_error(game_assets, error))?;
    for entry in fs::read_dir(work_dir).map_err(|error| io_error(work_dir, error))? {
        let path = entry.map_err(|error| io_error(work_dir, error))?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let region = name.split(' ').next().unwrap_or_default();
        let Some((_, allowed)) = regions.iter().find(|(guid, _)| guid == region) else {
            continue;
        };
        let text = fs::read_to_string(&path).map_err(|error| io_error(&path, error))?;
        let mut document = Document::parse(&text)?;
        if allowed_fertilities(&document) == *allowed {
            continue;
        }
        for guid in allowed_fertilities(&document).iter().chain(allowed) {
            set_allowed_fertility(&mut document, guid, allowed.contains(guid))?;
        }
        fs::write(&path, document.to_string()).map_err(|error| io_error(&path, error))?;
    }
    Ok(())
}

/// Number and allowed fertilities of every region in the `assets.xml` of the game. It has nearly
/// 300 MB and is read line by line.
fn game_fertilities(mut assets: impl BufRead) -> std::io::Result<Vec<(String, Vec<String>)>> {
    let mut regions: Vec<(String, Vec<String>)> = Vec::new();
    let (mut line, mut in_region) = (Vec::new(), false);
    while assets.read_until(b'\n', &mut line)? > 0 {
        let text = line.trim_ascii();
        let value = |tag: &[u8]| {
            let value = text.strip_prefix(tag)?.split(|byte| *byte == b'<').next()?;
            Some(String::from_utf8_lossy(value).into_owned())
        };
        if let Some(template) = value(b"<Template>") {
            in_region = template == "Region";
            if in_region {
                regions.push(Default::default());
            }
        } else if in_region && let Some((guid, allowed)) = regions.last_mut() {
            if guid.is_empty() {
                *guid = value(b"<GUID>").unwrap_or_default();
            }
            allowed.extend(value(b"<Fertility>"));
        }
        line.clear();
    }
    regions.retain(|(_, allowed)| !allowed.is_empty());
    Ok(regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_of_the_regions_come_from_the_game() {
        let home = tempfile::tempdir().unwrap();
        let [shipped, work, assets] =
            ["shipped", "work", "assets.xml"].map(|name| home.path().join(name));
        fs::create_dir(&shipped).unwrap();
        let list = |guids: &[&str]| -> String {
            let item = |guid: &&str| format!("<Item>\n<Fertility>{guid}</Fertility>\n</Item>\n");
            let items: String = guids.iter().map(item).collect();
            format!("<AllowedFertilities>\n{items}</AllowedFertilities>\n")
        };
        let file = "5000001 [Neue Welt].xml";
        let old = format!("<ModOps><ModOp>{}</ModOp></ModOps>", list(&["1", "2"]));
        fs::write(shipped.join(file), &old).unwrap();
        let read = || fs::read_to_string(work.join(file)).unwrap();

        fert_restore(&shipped, &work, &assets).unwrap();
        assert_eq!(read(), old, "without the file of the game");

        let game = format!(
            "<Asset>\n<Template>Farm</Template>\n<GUID>9</GUID>\n</Asset>\n<Asset>\n\
             <Template>Region</Template>\n<GUID>5000001</GUID>\n<Asset>\n</Asset>\n{}</Asset>\n",
            list(&["2", "6250", "6251"])
        );
        fs::write(&assets, game).unwrap();
        fert_restore(&shipped, &work, &assets).unwrap();
        let document = Document::parse(&read()).unwrap();
        assert_eq!(allowed_fertilities(&document), ["2", "6250", "6251"]);
    }
}
