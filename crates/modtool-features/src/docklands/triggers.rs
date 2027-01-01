//! The triggers that unlock a trade contract.

use super::*;

/// Default Docklands unlock trigger state set by `RESTOREDOCKLANDS`
/// population mode, population `15000002`, unhide amount 1 and
/// unlock amount 250. Matches the shipped `DocklandsTrigger.xml` and
/// `EditorFiles/_tTriggers/601470.xml`.
pub fn default_docklands_trigger_state() -> TriggerState {
    TriggerState {
        mode: TriggerMode::Population,
        unhide_object: TriggerTarget::EMPTY,
        unlock_object: TriggerTarget::EMPTY,
        unhide_population: TriggerTarget::with_amount(
            DOCKLANDS_POPULATION_GUID,
            DOCKLANDS_UNHIDE_AMOUNT,
        ),
        unlock_population: TriggerTarget::with_amount(
            DOCKLANDS_POPULATION_GUID,
            DOCKLANDS_UNLOCK_AMOUNT,
        ),
    }
}

/// `_GETDOCKLANDSSOURCEFILE` (69882): the trader source copied by
/// `RESTORETRADERS` and `CBBONUSMODS`.
pub fn source_file_path(config: &DocklandsConfig) -> PathBuf {
    let name = if config.bonus_mod_docklands {
        TRADE_CONTRACT_BONUS_FILE
    } else {
        TRADE_CONTRACT_FILE
    };
    config.source_dir.join(name)
}

/// Find the `ConditionPlayerCounter` element of the first trigger condition.
///
/// The legacy XPath was `//Trigger/TriggerCondition/Values/
/// ConditionPlayerCounter`; `SETTRADETRIGGER` additionally
/// prefixed `Asset/Values`. The port accepts the canonical
/// `TriggerCondition/Values/ConditionPlayerCounter` path and falls back to any
/// descendant for older/modded layouts.
pub(super) fn counter_node(document: &Document, root: NodeId) -> Option<NodeId> {
    for condition in document.descendants_named(root, "TriggerCondition") {
        if let Some(node) = document.find_path(condition, &["Values", "ConditionPlayerCounter"]) {
            return Some(node);
        }
    }
    document
        .descendants_named(root, "ConditionPlayerCounter")
        .next()
}

/// `TRIGGERINFO`/`SETTRADETRIGGER`: read a trigger definition file into a
/// [`TradeTriggerInfo`].
///
/// Missing files are an error here; the controller's save path treats a
/// missing trigger file as the legacy `AlwaysTrue` default with a warning.
pub fn trade_trigger_info_from_file(path: &Path) -> Result<TradeTriggerInfo, DocklandsError> {
    let document = read_xml_file(path)?;
    Ok(TradeTriggerInfo::from_document(&document))
}

/// Parse a trigger-definition file name `<GUID> [ImportTrader_<name>].xml`.
/// Returns the GUID and the display name, or `None` for any other name.
pub(super) fn parse_trigger_filename(name: &str) -> Option<(Guid, String)> {
    if !extension_is_xml(name) {
        return None;
    }
    let stem = &name[..name.len() - 4];
    let (guid_text, rest) = stem.split_once(' ')?;
    let guid = parse_positive_guid_text(guid_text)?;
    let inner = rest.trim().strip_prefix('[')?.strip_suffix(']')?;
    let display = inner.strip_prefix(IMPORT_TRADER_MARKER)?;
    Some((guid, display.to_owned()))
}

/// Build the file name used for a new trigger definition
/// (`SAVENEWTRADETRIGGER` 69335: `<GUID> [ImportTrader_<clean name>].xml`).
pub(super) fn trade_trigger_file_name(guid: Guid, clean_name: &str) -> String {
    format!("{guid} [{IMPORT_TRADER_MARKER}{clean_name}].xml")
}

/// `UPDATETRIGGERLIST` (69840): scan `*ImportTrader*.xml`, parse the
/// name prefix, validate that each file parses, and report duplicates.
pub(super) fn scan_trigger_list(
    directory: &Path,
) -> Result<(Vec<TriggerListRow>, Vec<String>), DocklandsError> {
    let mut rows = Vec::new();
    let mut warnings = Vec::new();
    let mut by_guid: BTreeMap<Guid, Vec<String>> = BTreeMap::new();
    for (name, path) in list_files(directory)? {
        if !is_trigger_xml_name(&name) {
            continue;
        }
        let Some((guid, display_name)) = parse_trigger_filename(&name) else {
            warnings.push(format!(
                "trigger file {name:?} does not match '<GUID> [ImportTrader_<name>].xml'; skipped"
            ));
            continue;
        };
        if let Err(error) = read_xml_file(&path) {
            warnings.push(format!(
                "trigger file {name:?} could not be parsed: {error}"
            ));
        }
        by_guid.entry(guid).or_default().push(name);
        rows.push(TriggerListRow {
            name: display_name,
            guid,
            path,
        });
    }
    for (guid, files) in &by_guid {
        if files.len() > 1 {
            warnings.push(format!(
                "trigger GUID {guid} has multiple definition files: {}",
                files.join(", ")
            ));
        }
    }
    Ok((rows, warnings))
}

/// Resolve a trigger definition file by *exact* GUID.
///
/// Fixes `FILEFULLNAME($dir & $GUID & "*.xml")`: only
/// `<GUID> [ImportTrader_...].xml` files match, the GUID must be the complete
/// file-name prefix token, and multiple matches are reported instead of
/// silently picking the first one.
pub(super) fn trigger_path_for_guid(
    directory: &Path,
    guid: Guid,
) -> Result<PathBuf, DocklandsError> {
    let mut matches = Vec::new();
    for (name, path) in list_files(directory)? {
        if !is_trigger_xml_name(&name) {
            continue;
        }
        if let Some((file_guid, _)) = parse_trigger_filename(&name)
            && file_guid == guid
        {
            matches.push((name, path));
        }
    }
    match matches.len() {
        0 => Err(DocklandsError::TriggerNotFound {
            guid: guid.to_string(),
        }),
        1 => Ok(matches.remove(0).1),
        _ => Err(DocklandsError::DuplicateTrigger {
            guid: guid.to_string(),
            files: matches.into_iter().map(|(name, _)| name).collect(),
        }),
    }
}

/// Locate the `1620000105 *` template copied by `SAVENEWTRADETRIGGER`.
pub(super) fn trigger_template_path(directory: &Path) -> Result<PathBuf, DocklandsError> {
    let prefix = format!("{NEW_TRADE_TRIGGER_TEMPLATE_GUID} ");
    let mut matches: Vec<(String, PathBuf)> = list_files(directory)?
        .into_iter()
        .filter(|(name, _)| name.starts_with(&prefix) && is_trigger_xml_name(name))
        .collect();
    match matches.len() {
        0 => Err(DocklandsError::MissingFile(
            directory.join(format!("{prefix}*{IMPORT_TRADER_MARKER}*.xml")),
        )),
        1 => Ok(matches.remove(0).1),
        _ => {
            // Deterministic choice: the shipped template is
            // `1620000105 [ImportTrader_Trigger_Unlock0].xml`; if several
            // candidates exist, prefer the stable sorted first one.
            matches.sort_by_cached_key(|(name, _)| modtool_core::files::windows_order_key(name));
            Ok(matches.remove(0).1)
        }
    }
}

pub(super) fn docklands_trigger_fragments(
    state: &TriggerState,
) -> Vec<(TriggerFragment, TriggerRole)> {
    match state.mode {
        TriggerMode::AlwaysTrue | TriggerMode::Unset => {
            vec![(TriggerFragment::AlwaysTrue, TriggerRole::Unlock)]
        }
        TriggerMode::Objects => vec![
            (
                TriggerFragment::Object {
                    role: TriggerRole::Unhide,
                    target: state.unhide_object,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Object {
                    role: TriggerRole::Unlock,
                    target: state.unlock_object,
                },
                TriggerRole::Unlock,
            ),
        ],
        TriggerMode::Unlock => vec![
            (
                TriggerFragment::Unlocked {
                    role: TriggerRole::Unhide,
                    target: state.unhide_object,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Unlocked {
                    role: TriggerRole::Unlock,
                    target: state.unlock_object,
                },
                TriggerRole::Unlock,
            ),
        ],
        TriggerMode::Population => vec![
            (
                TriggerFragment::Population {
                    role: TriggerRole::Unhide,
                    target: state.unhide_population,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Population {
                    role: TriggerRole::Unlock,
                    target: state.unlock_population,
                },
                TriggerRole::Unlock,
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_template_first_match_uses_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a", "B1", "b10", "b9", "k", "_u"] {
            let file = format!("{NEW_TRADE_TRIGGER_TEMPLATE_GUID} [ImportTrader_{name}].xml");
            std::fs::write(dir.path().join(&file), b"").unwrap();
        }
        assert_eq!(
            trigger_template_path(dir.path()).unwrap(),
            dir.path().join(format!(
                "{NEW_TRADE_TRIGGER_TEMPLATE_GUID} [ImportTrader_a].xml"
            ))
        );
    }
}
