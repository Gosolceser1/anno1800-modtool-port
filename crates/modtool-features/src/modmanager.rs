//! AutoIt mod manager / pickup / compatibility backend port.
//!
//! Source file: `_research/autoit/AssetEditor.decoded.au3` (5.5; 5.55 only
//! added a debug-key display to `GETMODTYPE`, no behaviour change). Line
//! ranges refer to that file. Pure Rust data backend: folder scanning,
//! classification, compatibility list, pickup/import copy, enable/disable
//! renames, safe delete and the dead-code `MODCOLLECTFIXMOD` text fixer.
//!
//! | AutoIt function / global | Lines | Rust entry point |
//! |---|---|---|
//! | `GETMODTYPE` | 47871–47920 | [`get_mod_type`], [`ModTypeInfo`], [`ModOrigin`] |
//! | `REFRESHMODMANLISTS` | 64187–64237 | [`refresh_modman_lists`], [`ModManagerLists`], [`ModEntry`] |
//! | `LVSETIMAGE` | 64171–64185 | [`list_icon`], [`ModListIcon`] |
//! | `MODGETGUID` | 64238–64241 | [`mod_get_guid`] |
//! | `MODCHECKCOMPATIBILITY` / `$ODICTCOMPAT` | 44680–44686 / 44367–44371 | [`CompatibilityList`] |
//! | `MODDELETE` | 44687–44723 | [`mod_delete`], [`ModDeleteReport`] |
//! | `MODNAMEGUID` | 66940–66947 | [`mod_name_guid`], [`NameGuid`] |
//! | `SORTER` | 67472–67476 | [`sorter`] |
//! | `MODREADTAG` | 67849–67853 | [`mod_read_tag`], [`read_mod_tag`], [`ModTag`] |
//! | `MODFIND` | 47774–47787 | [`mod_find`] |
//! | `GETANNOMODS` | 60219–60234 | [`get_anno_mods`], [`anno_mods`], [`AnnoModsFilter`] |
//! | `SPLITMOD` | 74315–74377 | [`split_mod`], [`filter_split_mod_xml`], [`SplitModReport`], [`SplitModFilterReport`] (`XMLPATCH` 60209–60218 via `buildmenu::apply_menu_modops`) |
//! | `ISSEPMOD` | 63590–63613 | [`is_sep_mod`] |
//! | `UNDERSCOREMODS` / `_UNDERSCOREMODS` | 47997–48064 | [`underscore_mods`], [`underscore_mods_dir`], [`underscore_rename_target`], [`UnderscoreReport`] |
//! | `PICKUPMODS` | 47788–47791 | [`pickup_mods`] |
//! | `PICKUPMODS_INTERNAL` | 47792–47870 | [`pickup_mods_internal`], [`PickupReport`], [`PickupLayout`] |
//! | `PICKUPMODSCOPYFILES` | 47672–47748 | file-copy branch of [`pickup_mods_internal`], [`pickup_folder`] |
//! | `PICKUPMODSCOPYICONS` | 47749–47773 | icon-only branch of [`pickup_mods_internal`] |
//! | `MODCOLLECTFIXMOD` | 66953–67002 | [`mod_collect_fix_mod`], [`ModFixOutcome`], [`ModFixReport`] |
//! | `CREATEMODMANGUI` data actions | 64454–64892 | [`ModManager::add_mod_from_source`], [`ModManager::set_mod_active`], [`ModManager::rename_mod`], [`ModManager::delete_mod_folder`], [`ModManager::read_description`], [`ModManager::save_description`], [`ModManager::clear_loader_cache`] |
//! | `CREATEMODTAG` | 69447–69461 | `modtool_mods::ModMetadata` (already ported in `modtool-mods`) |
//! | `GETVALUEXML` | 51657–51696 | template/fertility fallback inside [`get_mod_type`] |
//! | `FILENAMEWILD` (tag probe) | 48414–48444 | exact `modtool.tag` check inside [`get_mod_type`] |
//!
//! `GETMODTYPE` also reads Anno Mod Loader `modinfo.json` metadata: a folder
//! without `modtool.tag` stays `Alien` (as in the original, where such folders
//! return an empty content type), but its `modinfo.json` / legacy
//! `modinfo.Json` is parsed into [`ModInfoSummary`] (name/category/ModID/…).
//! `modtool_mods::ModInfo` strict validation is exposed as
//! [`ModInfoSummary::strict_valid`]; it intentionally rejects legacy ModTool
//! files with `Version: "1"` and `null` arrays.
//!
//! # Deliberate deviations (original defects fixed / safety)
//!
//! 1. **`GETMODTYPE` duplicate `yard_` branch.** 47896–47902 checked `yard_`
//!    twice, so the `Trade Route` branch was unreachable; the second check is
//!    now `trade_` (matching `ISSEPMOD`/`COMPOSERFILLLIST`, which use
//!    `trade_`). AutoIt comparisons are case-insensitive; all type/prefix
//!    tests here are ASCII case-insensitive.
//! 2. **`MODNAMEGUID` returned the wrong field.** 66944–66945 assigned
//!    `$RETARR[0] = $ARR[1]` and `$RETARR[1] = StringTrimRight($ARR[1], 4)`
//!    (trimming the GUID twice instead of the name). The port returns
//!    `guid` from the part before ` [` and the display name between ` [` and
//!    `]` with the trailing `.xml` removed.
//! 3. **`MODDELETE` wildcard injection and path scope.** `$DEL_GUID & " *"`
//!    was used as a file pattern, so a GUID containing `*`, `?` or `..` could
//!    match unrelated files. [`mod_delete`] accepts decimal GUIDs only and
//!    walks `EditorFiles` itself without following symlinks/reparse points.
//! 4. **Unsafe directory deletes.** `DirRemove($PATH, 1)` was called on paths
//!    built from list-view text. All mutating APIs validate a single
//!    portable folder name (no separators/`..`/reserved device names), refuse
//!    symlinks/reparse points, and only touch children of caller-supplied
//!    roots.
//! 5. **`MODCOLLECTFIXMOD` never worked.** It moved the file to `.in` and
//!    then read the moved-away original (`_FILEREADTOARRAY($FNAME, ...)`
//!    after `FileMove($FNAME, $FNAME & ".in")`), returning 0; it also left
//!    the `.in` file behind and replaced only the first matching line of the
//!    texts file per key (`ExitLoop`). The port reads the original, keeps the
//!    `.guid` backup, replaces every occurrence, writes atomically and never
//!    leaves `.in` files. The unused `$LOWEST` parameter is dropped.
//! 6. **Active/passive overwrite is explicit.** `BTACTIVATEMOD` deleted the
//!    active target folder without confirmation before moving. The port
//!    refuses an existing destination unless `overwrite` is passed, and even
//!    then guards the removed folder (name validation, no links). The
//!    `BTADDMOD` source copy reports `DestinationExists` instead of silently
//!    merging.
//! 7. **`UNDERSCOREMODS` collision handling.** `DirMove` failures were
//!    ignored mid-loop. Renames are now preflighted per folder; existing
//!    targets are reported in [`UnderscoreReport::conflicts`] and left
//!    untouched (no silent partial overwrite). Hidden/untagged folders are
//!    reported instead of skipped silently. `$MODE = 1` boolean typo in
//!    `UNDERSCOREMODS` (47999/48001) is replaced by the real `modtool_first`
//!    flag.
//! 8. **Tag probe.** `FILENAMEWILD(<mod>\modtool.tag)` appended `*` and fell
//!    back to `EditorFiles\_tAll\modtool.tag*`, which could classify an
//!    unrelated mod as `ModTool`. Only `<mod>\modtool.tag` itself counts.
//! 9. **Pickup safety and robustness.** `PICKUPMODS` concatenated the XML
//!    `GUID` into file names and the first `</Asset>` line was detected by a
//!    line scanner that skipped lines containing both content and `</Asset>`.
//!    The port extracts the first `ModOp` with the tolerant DOM and formats
//!    it in-process (no `BeautifyXML.exe`, no `Temp\import_<guid>.xml`
//!    scratch file), validates the GUID as one safe file name, creates the
//!    destination folders (`_tAll` is absent in the shipped distribution),
//!    and returns the files/`$ODICTPRODCHAINS` entries instead of mutating
//!    process globals. The external `WATCHDOG("add_asset" …)` call is not
//!    spawned; the written wrapper paths are returned for the in-process
//!    `modtool-tools` WatchDog.
//! 10. **Precise GUID comparisons.** `DICTAPPENDITEM`'s substring test is
//!     replaced by whole-token comparisons in
//!     [`ProductionChainEntry`] appends (as in `icons::IconLibrary`).
//! 11. **Compatibility list normalization.** `unsupported.guid` lines and
//!     lookups are trimmed and numeric keys ignore leading zeros
//!     (`024116` = `24116`); blank lines are skipped.
//! 12. **No message boxes / dialogs.** `SHOWINFOMSG`, `YESNO`, `GETUSERVALUE`,
//!     `CURSORWAIT` and `WinGetHandle` are GUI concerns; outcomes are returned
//!     in reports and errors.
//! 13. **`GETANNOMODS` ordering/safety.** `_FILELISTTOARRAY` order is OS
//!     dependent; [`get_anno_mods`] sorts names case-insensitively and skips
//!     symlinks (like the other scanners in this module). Type `1`/`2` probe
//!     `<name>/modtool.tag` case-insensitively; plain file entries have no tag.
//! 14. **`SPLITMOD` in-process splitter.** [`filter_split_mod_xml`] keeps the
//!     legacy line scanner and the three `_XMLGETVALUE` probes, but validates
//!     each candidate as XML before keeping it (invalid candidates are counted
//!     in `unparsed` and never left as stray temp files), keeps a non-self-
//!     closing single-line `<ModOp …>…</ModOp>` intact (the `While` loop was
//!     skipped and only `</ModOp>` written) and closes an unterminated block at
//!     EOF. [`split_mod`] writes the kept `<mod_folder>%04d.xml` files under a
//!     caller-supplied writable `temp_root/splitmods` (never a shipped tree),
//!     rejects traversal in `mod_folder`, returns `ModNotFound` for a missing
//!     `assets.xml` (legacy returned `0`), and applies `$ORGFILE` patches with
//!     [`crate::buildmenu::apply_menu_modops`] instead of the external
//!     `xmltest.exe` (`XMLPATCH`, 60209–60218); patch warnings are reported.
//!
//! # GUI-only / out-of-scope functions left to `crates/modtool-gui`
//!
//! * `CREATEMODMANGUI` widgets and event loop (64454–64892) and
//!   `REFRESHMODMANLISTS` list-view items/images are ported in
//!   `modtool-gui::modman_ui` (`ModManDialog`); the data backend is
//!   [`ModManager`] / [`refresh_modman_lists`].
//! * `CREATEJOINGUI` (63742–64170), `COMPOSERFILLLIST` (63520–63589),
//!   `SHOWPACKAGE` (63626–63647), `COPYMOD` (63648–63697) and
//!   `MODPACKAGESAVE` (63698–63741): composer/package GUI in
//!   `modtool-gui::modman_ui::ComposerDialog`; `PACKMOD`/`UNPACKMOD`
//!   (69462–69527) are covered by the `modtool-mods` compiler.
//! * `MODCOLLECTSCANNER` (67003–67078), `MODCOLLECTGUIDS` (67079–67175):
//!   dead in 5.5 and list-view bound; ported in `modtool-gui::collectguids_ui`
//!   (backend `mod_collect_guids`/`scan_mods` in that GUI module); the fixer
//!   they feed ([`mod_collect_fix_mod`]) is ported here and accepts the GUID
//!   mapping.
//! * `INTEGRATEMOD` (48104–48198), `INTEGRATEGETTARGETFOLDER`
//!   (48199–48225), `SCANALIENFOLDER` (48065–48103), `SEPMODLOAD` and the
//!   other separate-mod loaders: GUI-driven mod integration flows outside
//!   this scope (the `modtool-mods` store covers install).
//! * `UPDATEBUILDMENUS` / `UPDATEMENUPREVIEW` (called by `MODDELETE`),
//!   `INFOBOX`, `GETUSERVALUE`, `YESNO`.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::path::SafeRelativePath;
pub use modtool_tools::common::import_node;
use modtool_tools::pretty::serialize_pretty_bytes;
use thiserror::Error;

use crate::translation::{CleanStringMode, GameTextDictionary, clean_string};

// ---------------------------------------------------------------------------
// Constants and errors
// ---------------------------------------------------------------------------

/// `$G_ASSETXML` relative path (38961): `\data\config\export\main\asset\assets.xml`.
pub const ASSETS_XML_RELATIVE: &str = "data/config/export/main/asset/assets.xml";
/// `modtool.tag` (`[ModTool]` header + content type line).
pub const MODTOOL_TAG_FILE: &str = "modtool.tag";
/// Optional description file edited/read by the mod manager.
pub const MODTOOL_DESC_FILE: &str = "modtool.desc";
/// Marker distinguishing new (`MOD package`) from `Old MOD Package` folders.
pub const PACKAGE_DIR_FILE: &str = "package_dir.txt";
/// Anno Mod Loader metadata file (case-insensitive on Windows; legacy
/// ModTool wrote `modinfo.Json`).
pub const MODINFO_FILE: &str = "modinfo.json";
/// Default `$G_GAME_LANGUAGE` (38955).
pub const DEFAULT_GAME_LANGUAGE: &str = "german";
/// `$ODICTCOMPAT` value (44370): reason returned by `MODCHECKCOMPATIBILITY`.
pub const UNSUPPORTED_REASON: &str = "Unsupported";
/// EditorFiles folder receiving mods whose type matches no switch branch.
pub const UNKNOWN_MOD_FOLDER: &str = "_uUnknownMODs";

/// Structured errors from mod-manager operations.
#[derive(Debug, Error)]
pub enum ModManagerError {
    /// A mod folder name is not a single portable path component.
    #[error("invalid mod folder name: {0:?}")]
    InvalidFolderName(String),
    /// `MODDELETE` only accepts positive decimal GUIDs.
    #[error("invalid GUID: {0:?}")]
    InvalidGuid(String),
    /// The source folder/file does not exist inside the supplied root.
    #[error("mod folder not found: {0}")]
    ModNotFound(PathBuf),
    /// A destination folder already exists and overwrite was not requested.
    #[error("destination mod folder already exists: {0}")]
    DestinationExists(String),
    /// `set_mod_active(true, ..)` was called with a name without `-`.
    #[error("not a passive mod folder (missing '-' prefix): {0:?}")]
    NotPassive(String),
    /// `set_mod_active(false, ..)` was called with a passive `-name`.
    #[error("mod folder is already passive: {0:?}")]
    AlreadyPassive(String),
    /// A symlink or Windows reparse point was encountered where a real
    /// directory/file is required.
    #[error("refusing to follow symlink/reparse point: {0}")]
    Symlink(PathBuf),
    /// A path exists but is not a directory.
    #[error("not a directory: {0}")]
    NotADirectory(PathBuf),
    /// An XML document is missing, unreadable or has no root element.
    #[error("XML document cannot be read or parsed: {0}")]
    UnreadableXml(PathBuf),
    /// I/O failure with the affected path.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path involved.
        path: PathBuf,
        /// OS error.
        source: io::Error,
    },
}

fn io_error(path: &Path, source: io::Error) -> ModManagerError {
    ModManagerError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn is_not_found(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

// ---------------------------------------------------------------------------
// Generic helpers
// ---------------------------------------------------------------------------

/// `SORTER()` (67472–67476): `"_"` while `$G_MODTOOL_FIRST` is non-zero,
/// otherwise the empty string.
pub fn sorter(modtool_first: bool) -> &'static str {
    if modtool_first { "_" } else { "" }
}

/// AutoIt `Int()`-style integer conversion (leading whitespace, optional
/// sign, leading ASCII digits; no digits → `0`).
fn autoit_int(value: &str) -> i64 {
    let trimmed = value.trim_start();
    let mut chars = trimmed.chars().peekable();
    let mut sign = 1i64;
    if let Some(&first) = chars.peek() {
        if first == '-' {
            sign = -1;
            chars.next();
        } else if first == '+' {
            chars.next();
        }
    }
    let digits: String = chars.take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return 0;
    }
    digits
        .parse::<i64>()
        .map(|value| value.saturating_mul(sign))
        .unwrap_or(if sign < 0 { i64::MIN } else { i64::MAX })
}

/// Case-insensitive substring test (AutoIt `StringInStr` default).
fn contains_ci(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

/// ASCII case-insensitive prefix test.
fn starts_with_ci(haystack: &str, prefix: &str) -> bool {
    haystack.len() >= prefix.len()
        && haystack.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn strip_leading(value: &str, character: char) -> &str {
    value.trim_start_matches(character)
}

/// Validate that `name` is a single portable folder/file name: no separators,
/// drive/stream colons, `..`/`.`, wildcards, control characters, trailing dot
/// or space, and no Windows-reserved device name.
pub fn validate_mod_folder_name(name: &str) -> Result<(), ModManagerError> {
    let parsed = SafeRelativePath::parse(name)
        .map_err(|_| ModManagerError::InvalidFolderName(name.to_owned()))?;
    if parsed.components().len() != 1 || parsed.components()[0] != name || name.contains('*') {
        return Err(ModManagerError::InvalidFolderName(name.to_owned()));
    }
    Ok(())
}

/// Validate a decimal GUID (`> 0`) used by `MODDELETE`.
fn validate_guid(guid: &str) -> Result<&str, ModManagerError> {
    let trimmed = guid.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ModManagerError::InvalidGuid(guid.to_owned()));
    }
    if trimmed.bytes().all(|byte| byte == b'0') {
        return Err(ModManagerError::InvalidGuid(guid.to_owned()));
    }
    Ok(trimmed)
}

/// Normalize a GUID key for comparisons and compatibility lookups: trim
/// whitespace and strip leading zeros from purely numeric values.
fn normalize_guid_key(value: &str) -> String {
    let trimmed = value.trim();
    if !trimmed.is_empty() && trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        let stripped = trimmed.trim_start_matches('0');
        if stripped.is_empty() {
            "0".to_owned()
        } else {
            stripped.to_owned()
        }
    } else {
        trimmed.to_owned()
    }
}

fn guids_equal(left: &str, right: &str) -> bool {
    let left = left.trim();
    let right = right.trim();
    if !left.is_empty()
        && !right.is_empty()
        && left.bytes().all(|byte| byte.is_ascii_digit())
        && right.bytes().all(|byte| byte.is_ascii_digit())
    {
        normalize_guid_key(left) == normalize_guid_key(right)
    } else {
        left.eq_ignore_ascii_case(right)
    }
}

fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn sort_names(names: &mut [String]) {
    names.sort_by(|left, right| {
        left.to_lowercase()
            .cmp(&right.to_lowercase())
            .then_with(|| left.cmp(right))
    });
}

/// Immediate directory names of `dir`, sorted case-insensitively, excluding
/// symlinks/reparse points. Missing directories yield an empty list.
fn list_child_dirs(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|kind| kind.is_dir() && !kind.is_symlink())
                .unwrap_or(false)
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| validate_mod_folder_name(name).is_ok())
        .collect();
    sort_names(&mut names);
    names
}

/// Immediate entry names (files and directories, excluding symlinks) sorted
/// case-insensitively; `_FILELISTTOARRAY` order is OS dependent in AutoIt.
fn list_child_entries(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|kind| !kind.is_symlink())
                .unwrap_or(false)
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    sort_names(&mut names);
    names
}

/// Resolve `name` directly under `parent`, falling back to an ASCII
/// case-insensitive match (`modinfo.Json`/`modinfo.json` on non-Windows).
fn find_child_ci(parent: &Path, name: &str) -> Option<PathBuf> {
    let direct = parent.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let entries = fs::read_dir(parent).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
        })
        .map(|entry| entry.path())
        .collect();
    matches.sort();
    matches.into_iter().next()
}

/// `<mod folder>/data/config/export/main/asset/assets.xml`.
pub fn assets_xml_in(mod_folder: &Path) -> PathBuf {
    let mut path = mod_folder.to_path_buf();
    for component in ASSETS_XML_RELATIVE.split('/') {
        path.push(component);
    }
    path
}

// ---------------------------------------------------------------------------
// XML helpers
// ---------------------------------------------------------------------------

fn trimmed_text(doc: &Document, id: NodeId) -> String {
    doc.text_content(id)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

fn elements_including_root<'a>(
    doc: &'a Document,
    name: &'a str,
) -> impl Iterator<Item = NodeId> + 'a {
    let root = doc.root();
    let first = doc
        .root_element()
        .filter(|&element| doc.name(element) == Some(name));
    first.into_iter().chain(doc.descendants_named(root, name))
}

/// Read and tolerantly parse an XML file. `Ok(None)` for missing, empty,
/// unparseable or root-less documents (MSXML `_XMLFILEOPEN(...) = -1`).
fn read_xml_document(path: &Path) -> Result<Option<Document>, ModManagerError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if is_not_found(&error) => return Ok(None),
        Err(error) => return Err(io_error(path, error)),
    };
    if bytes.is_empty() {
        return Ok(None);
    }
    let Ok(doc) = Document::parse_bytes(&bytes) else {
        return Ok(None);
    };
    if doc.root_element().is_none() {
        return Ok(None);
    }
    Ok(Some(doc))
}

/// All `//Standard/GUID` values in document order (`MODGETGUID`).
fn all_standard_guids(doc: &Document) -> Vec<String> {
    let mut guids = Vec::new();
    for standard in elements_including_root(doc, "Standard") {
        for guid in doc.children_named(standard, "GUID") {
            guids.push(trimmed_text(doc, guid));
        }
    }
    guids
}

/// First `//Values/Standard/GUID` value (used by `MODFIND`).
fn first_values_standard_guid(doc: &Document) -> Option<String> {
    for values in elements_including_root(doc, "Values") {
        if let Some(node) = doc.find_path(values, &["Standard", "GUID"]) {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// First `//Asset/Values/Standard/GUID` value (used by `MODDELETE`).
fn first_asset_guid(doc: &Document) -> Option<String> {
    for asset in elements_including_root(doc, "Asset") {
        if let Some(node) = doc.find_path(asset, &["Values", "Standard", "GUID"]) {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// First `ModOp` descendant (XPath `//ModOp[1]` when all ModOps are siblings).
fn first_modop(doc: &Document) -> Option<NodeId> {
    elements_including_root(doc, "ModOp").next()
}

/// `//ModOp[1]/Asset/<path>` text.
fn first_modop_asset_path(doc: &Document, path: &[&str]) -> Option<String> {
    let modop = first_modop(doc)?;
    let asset = doc.child(modop, "Asset")?;
    let target = doc.find_path(asset, path)?;
    Some(trimmed_text(doc, target))
}

// ---------------------------------------------------------------------------
// Compatibility list (MODCHECKCOMPATIBILITY, 44680–44686, 44367–44371)
// ---------------------------------------------------------------------------

/// `$ODICTCOMPAT`: GUIDs listed in `res\unsupported.guid` are incompatible.
///
/// `MODCHECKCOMPATIBILITY($MODGUID, $VERBOSE = 1)` returns `0` and shows
/// `GUI_TRANSLATE("Unsupported")` when the GUID exists in the dictionary,
/// otherwise `1`. [`CompatibilityList::is_compatible`] is the
/// `$VERBOSE = 0` query; [`CompatibilityList::reason`] supplies the message
/// for a verbose GUI notice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompatibilityList {
    unsupported: BTreeSet<String>,
}

impl CompatibilityList {
    /// Empty list (no unsupported GUIDs).
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from GUID strings (trimmed/normalized, duplicates collapsed).
    pub fn from_guids<I, S>(guids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut unsupported = BTreeSet::new();
        for guid in guids {
            let key = normalize_guid_key(guid.as_ref());
            if !key.is_empty() {
                unsupported.insert(key);
            }
        }
        Self { unsupported }
    }

    /// Load `res\unsupported.guid` (one GUID per line; blank lines skipped).
    pub fn load(path: &Path) -> Result<Self, ModManagerError> {
        let bytes = fs::read(path).map_err(|error| io_error(path, error))?;
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if text.starts_with('\u{feff}') {
            text.remove(0);
        }
        let mut list = Self::new();
        for line in text.lines() {
            let key = normalize_guid_key(line);
            if !key.is_empty() {
                list.unsupported.insert(key);
            }
        }
        Ok(list)
    }

    /// Number of unsupported GUIDs.
    pub fn len(&self) -> usize {
        self.unsupported.len()
    }

    /// True when the list is empty.
    pub fn is_empty(&self) -> bool {
        self.unsupported.is_empty()
    }

    /// Normalized unsupported GUIDs in sorted order.
    pub fn guids(&self) -> impl Iterator<Item = &str> {
        self.unsupported.iter().map(String::as_str)
    }

    /// `MODCHECKCOMPATIBILITY($MODGUID, 0)`: `true` when supported.
    pub fn is_compatible(&self, guid: &str) -> bool {
        !self.unsupported.contains(&normalize_guid_key(guid))
    }

    /// GUI text for `MODCHECKCOMPATIBILITY($MODGUID, 1)`:
    /// `Some("Unsupported")` when the GUID is blocked.
    pub fn reason(&self, guid: &str) -> Option<&'static str> {
        if self.is_compatible(guid) {
            None
        } else {
            Some(UNSUPPORTED_REASON)
        }
    }
}

// ---------------------------------------------------------------------------
// SORTER / MODREADTAG / MODNAMEGUID / ISSEPMOD
// ---------------------------------------------------------------------------

/// Parsed `modtool.tag`: line 1 (`[ModTool]`, `Bonus-Mod`,
/// `Created with ModTool`, …), line 2 (content type) and the number of lines
/// as `FileReadToArray` returns them (`UBound($DATAARR)`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModTag {
    /// First line of `modtool.tag`.
    pub first_line: String,
    /// Second line (the content type, e.g. `Product`, `MOD package`,
    /// `BuildMenu`). Empty when the file has a single line.
    pub content_type: String,
    /// Number of lines in the file (`UBound($DATAARR)` in `GETMODTYPE`).
    pub line_count: usize,
}

/// Parse a `modtool.tag` file from bytes (UTF-8 lossy, BOM stripped).
fn parse_mod_tag(bytes: &[u8]) -> ModTag {
    let text = String::from_utf8_lossy(bytes);
    let mut text = text.into_owned();
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    // A trailing newline does not create an extra `FileReadLine` result.
    let effective = if lines.len() > 1 && lines.last().is_some_and(|line| line.is_empty()) {
        &lines[..lines.len() - 1]
    } else {
        &lines[..]
    };
    ModTag {
        first_line: effective.first().copied().unwrap_or("").to_owned(),
        content_type: effective.get(1).copied().unwrap_or("").to_owned(),
        line_count: if effective.len() == 1 && effective[0].is_empty() {
            0
        } else {
            effective.len()
        },
    }
}

fn read_tag_file(path: &Path) -> Option<ModTag> {
    let bytes = fs::read(path).ok()?;
    Some(parse_mod_tag(&bytes))
}

/// Read `<mod_folder>/modtool.tag` when it exists. Returns `None` when the
/// file cannot be read.
pub fn read_mod_tag(mod_folder: &Path) -> Option<ModTag> {
    let path = find_child_ci(mod_folder, MODTOOL_TAG_FILE).filter(|path| path.is_file())?;
    read_tag_file(&path)
}

/// `MODREADTAG($MODFOLDER)` (67849–67853): `FileReadLine(modtool.tag, 2)` or
/// `""` when the file/line does not exist.
pub fn mod_read_tag(mod_folder: &Path) -> String {
    read_mod_tag(mod_folder)
        .map(|tag| tag.content_type)
        .unwrap_or_default()
}

/// Result of `MODNAMEGUID` (66940–66947): `"<GUID> [<Name>].xml"` split into
/// the GUID and the display name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameGuid {
    /// Part before ` [`.
    pub guid: String,
    /// Display name between ` [` and `]` with `.xml` removed (deviation 2).
    pub name: String,
}

/// `MODNAMEGUID($FILENAME)` (66940–66947).
///
/// Returns `None` unless the name contains exactly one ` [` separator.
/// Deviation 2: the original trimmed four characters from the GUID field
/// instead of the name field; the port returns the display name between
/// ` [` and `]` with a trailing `.xml` (case-insensitive) removed and leaves
/// names without `.xml`/`]` intact.
pub fn mod_name_guid(filename: &str) -> Option<NameGuid> {
    let mut parts = filename.splitn(3, " [");
    let guid = parts.next()?;
    let rest = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let mut name = rest;
    if name.len() >= 4 && name.as_bytes()[name.len() - 4..].eq_ignore_ascii_case(b".xml") {
        name = &name[..name.len() - 4];
    }
    if let Some(stripped) = name.strip_suffix(']') {
        name = stripped;
    }
    Some(NameGuid {
        guid: guid.to_owned(),
        name: name.to_owned(),
    })
}

/// `ISSEPMOD($MODFOLDER)` (63590–63613): separate-mod prefix classification.
///
/// Strips leading `_` and returns the display type for the known prefixes, or
/// `None` (AutoIt returned `""`). Prefixes are ASCII case-insensitive.
pub fn is_sep_mod(folder_name: &str) -> Option<&'static str> {
    let stripped = strip_leading(folder_name, '_');
    let table = [
        ("yard_", "Ship yard"),
        ("0fert_", "Fertility"),
        ("trade_", "Trade route"),
        ("lst_", "Effect list"),
        ("pub_", "Global"),
        ("dock_", "Docklands, Trade"),
        ("res_", "Research"),
        ("0pop_", "Population"),
        ("field_", "Farm Field"),
    ];
    table
        .iter()
        .find(|(prefix, _)| starts_with_ci(stripped, prefix))
        .map(|(_, label)| *label)
}

// ---------------------------------------------------------------------------
// GETMODTYPE (47871–47920)
// ---------------------------------------------------------------------------

/// `$RESARR[0]`: origin classification of a mod folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModOrigin {
    /// `modtool.tag` exists (or the folder was declared a `Bonus-Mod`).
    ModTool,
    /// No `modtool.tag` (Anno Mod Loader mods, manual mods, packages).
    Alien,
}

impl ModOrigin {
    /// Label shown in the mod-manager `Origin` column.
    pub const fn as_str(self) -> &'static str {
        match self {
            ModOrigin::ModTool => "ModTool",
            ModOrigin::Alien => "Alien",
        }
    }
}

/// Lenient summary of `modinfo.json` / `modinfo.Json` (Anno Mod Loader).
///
/// The shipped legacy ModTool files contain `"Version": "1"` and `null`
/// arrays, which the strict [`modtool_mods::ModInfo`] model rejects; this
/// summary only needs the fields the mod manager can display. `strict_valid`
/// records whether the file satisfies `modtool_mods::ModInfo` deserialization
/// plus validation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModInfoSummary {
    /// `ModID`.
    pub mod_id: Option<String>,
    /// `Version`.
    pub version: Option<String>,
    /// `ModName.English` (fallback: `German`, then first non-empty value).
    pub name: Option<String>,
    /// `Category.English` (fallback like `name`).
    pub category: Option<String>,
    /// `CreatorName`.
    pub creator: Option<String>,
    /// `Anno` (7 = Anno 1800).
    pub anno: Option<u32>,
    /// Passes `modtool_mods::ModInfo::from_json_str` + `validate`.
    pub strict_valid: bool,
}

fn json_text(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<String> {
    match object.get(key)? {
        serde_json::Value::String(value) if !value.is_empty() => Some(value.clone()),
        serde_json::Value::Number(value) => Some(value.to_string()),
        _ => None,
    }
}

fn json_localized(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<String> {
    let localized = object.get(key)?.as_object()?;
    for language in ["English", "German"] {
        if let Some(serde_json::Value::String(value)) = localized.get(language)
            && !value.is_empty()
        {
            return Some(value.clone());
        }
    }
    localized.values().find_map(|value| match value {
        serde_json::Value::String(text) if !text.is_empty() => Some(text.clone()),
        _ => None,
    })
}

impl ModInfoSummary {
    /// Parse JSON text; `None` when it is not a JSON object.
    pub fn from_json_str(json: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        let object = value.as_object()?;
        let strict_valid = modtool_mods::ModInfo::from_json_str(json)
            .map(|info| info.validate().is_ok())
            .unwrap_or(false);
        Some(Self {
            mod_id: json_text(object, "ModID"),
            version: json_text(object, "Version"),
            name: json_localized(object, "ModName"),
            category: json_localized(object, "Category"),
            creator: json_text(object, "CreatorName"),
            anno: object
                .get("Anno")
                .and_then(|value| value.as_u64())
                .and_then(|value| u32::try_from(value).ok()),
            strict_valid,
        })
    }

    /// Load `modinfo.json` (or legacy `modinfo.Json`) from a mod folder.
    pub fn load_from_folder(mod_folder: &Path) -> Option<Self> {
        let path = find_child_ci(mod_folder, MODINFO_FILE).filter(|path| path.is_file())?;
        let bytes = fs::read(path).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        Self::from_json_str(&text)
    }
}

/// `GETMODTYPE($BASEDIR, $MODNAME, ByRef $RESARR)` result (47871–47920).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModTypeInfo {
    /// `$RESARR[0]`: `"ModTool"` or `"Alien"`.
    pub origin: ModOrigin,
    /// `$RESARR[1]`: content type shown in the mod-manager `Type` column.
    pub content_type: String,
    /// Parsed `modtool.tag`, when the tag exists and is readable.
    pub tag: Option<ModTag>,
    /// Parsed `modinfo.json` / `modinfo.Json`, when present and a JSON object.
    pub modinfo: Option<ModInfoSummary>,
    /// `<mod>/data/config/export/main/asset/assets.xml` exists.
    pub has_assets_xml: bool,
}

/// Mod-manager list icon selected by `LVSETIMAGE` (64171–64185).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModListIcon {
    /// `lv_package.bmp`: content type is `MOD package`.
    Package,
    /// `lv_package_old.bmp`: `Old MOD Package` (old spelling without
    /// `package_dir.txt`).
    OldPackage,
    /// `lv_mod_Bonus.bmp`: `Bonus-Mod`.
    Bonus,
    /// `lv_mod_ALIEN.bmp`: origin is not `ModTool`.
    Alien,
    /// `lv_mod.bmp`: ordinary ModTool mod.
    ModTool,
}

impl ModListIcon {
    /// Bitmap file name under `res/` used by `LVSETIMAGE`.
    pub const fn bitmap(self) -> &'static str {
        match self {
            ModListIcon::Package => "lv_package.bmp",
            ModListIcon::OldPackage => "lv_package_old.bmp",
            ModListIcon::Bonus => "lv_mod_Bonus.bmp",
            ModListIcon::Alien => "lv_mod_ALIEN.bmp",
            ModListIcon::ModTool => "lv_mod.bmp",
        }
    }
}

/// `LVSETIMAGE($NEWITEM, $TYPE)` (64171–64185) data classification.
///
/// AutoIt `=` comparisons are case-insensitive, so `Old MOD Package` from
/// `GETMODTYPE` matches the `Old MOD package` branch.
pub fn list_icon(info: &ModTypeInfo) -> ModListIcon {
    if info.content_type.eq_ignore_ascii_case("MOD package") {
        ModListIcon::Package
    } else if info.content_type.eq_ignore_ascii_case("Old MOD package") {
        ModListIcon::OldPackage
    } else if info.content_type.eq_ignore_ascii_case("Bonus-Mod") {
        ModListIcon::Bonus
    } else if info.origin != ModOrigin::ModTool {
        ModListIcon::Alien
    } else {
        ModListIcon::ModTool
    }
}

fn assets_template(assets_path: &Path) -> String {
    let Ok(Some(doc)) = read_xml_document(assets_path) else {
        return String::new();
    };
    for asset in elements_including_root(&doc, "Asset") {
        if let Some(template) = doc.child(asset, "Template") {
            return trimmed_text(&doc, template);
        }
    }
    String::new()
}

fn assets_has_fertility(assets_path: &Path) -> bool {
    let Ok(Some(doc)) = read_xml_document(assets_path) else {
        return false;
    };
    for allowed in elements_including_root(&doc, "AllowedFertilities") {
        for item in doc.children_named(allowed, "Item") {
            if let Some(fertility) = doc.child(item, "Fertility") {
                return !trimmed_text(&doc, fertility).is_empty();
            }
        }
    }
    false
}

/// `GETMODTYPE($BASEDIR, $MODNAME, ByRef $RESARR)` (47871–47920).
///
/// Reproduces the original decision order:
/// 1. origin is `ModTool` when `modtool.tag` exists, else `Alien`;
/// 2. the tag's line 2 is the content type; a missing/one-line tag returns
///    early with an empty content type (template fallback is only reached
///    when the tag has a second, empty line);
/// 3. `MOD package` without `package_dir.txt` becomes `Old MOD Package`;
/// 4. line 1 `Bonus-Mod` forces origin `ModTool` and content `Bonus-Mod`;
/// 5. `yard_`, `0fert_`, `trade_` (fixed, deviation 1), `lst_`, `pub_`,
///    `0pop_`, `field_` prefixes (after `SORTER()`) override the content type;
/// 6. an empty content type falls back to the first `<Asset><Template>`
///    value of `assets.xml`, then to `Fertility` when
///    `AllowedFertilities/Item/Fertility` is non-empty.
///
/// `modtool_first` selects `SORTER()` (`"_"` or `""`) for step 5.
pub fn get_mod_type(
    base_dir: &Path,
    mod_name: &str,
    modtool_first: bool,
) -> Result<ModTypeInfo, ModManagerError> {
    validate_mod_folder_name(mod_name)?;
    let folder = base_dir.join(mod_name);
    let tag_path = find_child_ci(&folder, MODTOOL_TAG_FILE).filter(|path| path.is_file());
    let tag = tag_path.as_ref().and_then(|path| read_tag_file(path));
    let mut origin = if tag_path.is_some() {
        ModOrigin::ModTool
    } else {
        ModOrigin::Alien
    };
    let mut info = ModTypeInfo {
        origin,
        content_type: String::new(),
        tag: tag.clone(),
        modinfo: ModInfoSummary::load_from_folder(&folder),
        has_assets_xml: assets_xml_in(&folder).is_file(),
    };
    let Some(tag) = tag else {
        return Ok(info);
    };
    if tag.line_count <= 1 {
        return Ok(info);
    }

    let mut content_type = tag.content_type.clone();
    if content_type.eq_ignore_ascii_case("MOD package")
        && !find_child_ci(&folder, PACKAGE_DIR_FILE).is_some_and(|path| path.exists())
    {
        content_type = "Old MOD Package".to_owned();
    }

    let prefix = |suffix: &str| format!("{}{}", sorter(modtool_first), suffix);
    if tag.first_line.eq_ignore_ascii_case("Bonus-Mod") {
        content_type = "Bonus-Mod".to_owned();
        origin = ModOrigin::ModTool;
    } else if starts_with_ci(mod_name, &prefix("yard_")) {
        content_type = "Shipyard".to_owned();
    } else if starts_with_ci(mod_name, &prefix("0fert_")) {
        content_type = "Fertility".to_owned();
    } else if starts_with_ci(mod_name, &prefix("trade_")) {
        // Deviation 1: original repeated `yard_` here, making this branch
        // unreachable; `ISSEPMOD`/`COMPOSERFILLLIST` use `trade_`.
        content_type = "Trade Route".to_owned();
    } else if starts_with_ci(mod_name, &prefix("lst_")) {
        content_type = "Effect List".to_owned();
    } else if starts_with_ci(mod_name, &prefix("pub_")) {
        content_type = "Public".to_owned();
    } else if starts_with_ci(mod_name, &prefix("0pop_")) {
        content_type = "Population".to_owned();
    } else if starts_with_ci(mod_name, &prefix("field_")) {
        content_type = "Farm Field".to_owned();
    } else if content_type.is_empty() {
        let assets_path = assets_xml_in(&folder);
        content_type = assets_template(&assets_path);
        if content_type.is_empty() && assets_has_fertility(&assets_path) {
            content_type = "Fertility".to_owned();
        }
    }

    info.origin = origin;
    info.content_type = content_type;
    Ok(info)
}

// ---------------------------------------------------------------------------
// REFRESHMODMANLISTS (64187–64237)
// ---------------------------------------------------------------------------

/// One row of the mod-manager lists: folder name plus `GETMODTYPE` result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModEntry {
    /// Immediate folder name in the scanned root.
    pub folder_name: String,
    /// Classification of the folder.
    pub info: ModTypeInfo,
}

/// `REFRESHMODMANLISTS($MODE = 0, $ROOT = "")` result. Each list is `Some`
/// exactly when the corresponding mode runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModManagerLists {
    /// Active Anno mods in `<anno>/mods` (folders without leading `.`/`-`);
    /// filled for modes `0` and `1`.
    pub active: Option<Vec<ModEntry>>,
    /// Inactive Anno mods in `<anno>/mods` (`-*` folders); filled for modes
    /// `0` and `2`.
    pub passive: Option<Vec<ModEntry>>,
    /// Source mods in `$ROOT` (all folders); filled for mode `3` with a
    /// non-empty root.
    pub source: Option<Vec<ModEntry>>,
}

fn entries_for(base_dir: &Path, names: Vec<String>, modtool_first: bool) -> Vec<ModEntry> {
    names
        .into_iter()
        .filter_map(|folder_name| {
            let info = get_mod_type(base_dir, &folder_name, modtool_first).ok()?;
            Some(ModEntry { folder_name, info })
        })
        .collect()
}

/// `REFRESHMODMANLISTS($MODE = 0, $ROOT = "")` (64187–64237).
///
/// * `mode 0` — active and passive lists of `<anno_path>/mods`;
/// * `mode 1` — active list only (folders not starting with `.` or `-`);
/// * `mode 2` — passive list only (`-*` folders);
/// * `mode 3` — source list of `root` (all immediate folders) when `root` is
///   non-empty.
///
/// Folder names are sorted case-insensitively (AutoIt's list view sorting);
/// missing directories yield empty lists.
pub fn refresh_modman_lists(
    anno_path: &Path,
    root: Option<&Path>,
    mode: u8,
    modtool_first: bool,
) -> ModManagerLists {
    let mods_dir = anno_path.join("mods");
    let mut lists = ModManagerLists::default();

    if mode == 0 || mode == 1 {
        let names: Vec<String> = list_child_dirs(&mods_dir)
            .into_iter()
            .filter(|name| !name.starts_with('.') && !name.starts_with('-'))
            .collect();
        lists.active = Some(entries_for(&mods_dir, names, modtool_first));
    }
    if mode == 0 || mode == 2 {
        let names: Vec<String> = list_child_dirs(&mods_dir)
            .into_iter()
            .filter(|name| name.starts_with('-'))
            .collect();
        lists.passive = Some(entries_for(&mods_dir, names, modtool_first));
    }
    if mode == 3
        && let Some(root) = root.filter(|root| !root.as_os_str().is_empty())
    {
        let names = list_child_dirs(root);
        lists.source = Some(entries_for(root, names, modtool_first));
    }
    lists
}

// ---------------------------------------------------------------------------
// MODGETGUID / MODFIND (64238–64241, 47774–47787)
// ---------------------------------------------------------------------------

/// `MODGETGUID($MODFOLDER)` (64238–64241):
/// `_XMLGETVALUEFILE(<mod>\data\config\export\main\asset\assets.xml,
/// "//Standard/GUID")`.
///
/// Returns every `Standard/GUID` text in document order. Missing or
/// unparseable files are [`ModManagerError::UnreadableXml`] (AutoIt returned
/// `-1`).
pub fn mod_get_guid(mod_folder: &Path) -> Result<Vec<String>, ModManagerError> {
    let path = assets_xml_in(mod_folder);
    let doc = read_xml_document(&path)?.ok_or(ModManagerError::UnreadableXml(path))?;
    Ok(all_standard_guids(&doc))
}

/// `MODFIND($MODROOT, $ID)` (47774–47787): folder names of `mod_root` whose
/// `assets.xml` first `//Values/Standard/GUID` equals `id` numerically
/// (`Int($ID) = Int($VAL[1])`).
///
/// Unreadable folders are skipped; the result is sorted.
pub fn mod_find(mod_root: &Path, id: &str) -> Vec<String> {
    let wanted = autoit_int(id);
    let mut found = Vec::new();
    for name in list_child_dirs(mod_root) {
        let path = assets_xml_in(&mod_root.join(&name));
        let Ok(Some(doc)) = read_xml_document(&path) else {
            continue;
        };
        if let Some(guid) = first_values_standard_guid(&doc)
            && autoit_int(&guid) == wanted
        {
            found.push(name);
        }
    }
    found
}

// ---------------------------------------------------------------------------
// MODDELETE (44687–44723)
// ---------------------------------------------------------------------------

/// Result of [`mod_delete`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModDeleteReport {
    /// `EditorFiles` `_MOD].xml` wrappers deleted (sorted).
    pub deleted_editor_files: Vec<PathBuf>,
    /// BuildMenu mod folder removed by `$FROMANNO = 1`.
    pub anno_mod_folder: Option<PathBuf>,
    /// True when the caller must refresh build menus (`UPDATEBUILDMENUS` /
    /// `UPDATEMENUPREVIEW` are GUI-side).
    pub build_menu_changed: bool,
}

fn collect_guid_mod_wrappers(
    dir: &Path,
    prefix_lower: &str,
    out: &mut Vec<PathBuf>,
) -> Result<(), ModManagerError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if is_not_found(&error) => return Ok(()),
        Err(error) => return Err(io_error(dir, error)),
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_link_or_reparse(&metadata) {
            // Never follow links out of EditorFiles.
            continue;
        }
        if metadata.is_dir() {
            collect_guid_mod_wrappers(&path, prefix_lower, out)?;
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with(prefix_lower) && name.contains("_mod].xml") {
            out.push(path);
        }
    }
    Ok(())
}

/// `MODDELETE($DEL_GUID, $FROMANNO = 0)` (44687–44723).
///
/// 1. Recursively searches `editor_files_dir` for `<GUID> *` files whose name
///    contains `_MOD].xml` (case-insensitive, like the Windows wildcard and
///    `StringInStr`) and deletes them. Original `<GUID> [Name].xml` wrappers
///    and other GUIDs are untouched.
/// 2. With `from_anno` and an Anno `mods` directory, scans its immediate
///    folders: when `modtool.tag` line 2 contains `BuildMenu` and the first
///    `//Asset/Values/Standard/GUID` of `assets.xml` equals `del_guid`, that
///    mod folder is removed (`DirRemove(..., 1)`) and scanning stops.
///
/// Deviation 3/4: `del_guid` must be a positive decimal number (no wildcard
/// injection), symlinks/reparse points are never followed, and only
/// `EditorFiles` children are deleted.
pub fn mod_delete(
    editor_files_dir: &Path,
    anno_mods_dir: Option<&Path>,
    del_guid: &str,
    from_anno: bool,
) -> Result<ModDeleteReport, ModManagerError> {
    let guid = validate_guid(del_guid)?;
    let mut report = ModDeleteReport::default();
    let prefix_lower = format!("{guid} ").to_ascii_lowercase();
    let mut files = Vec::new();
    collect_guid_mod_wrappers(editor_files_dir, &prefix_lower, &mut files)?;
    for file in files {
        match fs::remove_file(&file) {
            Ok(()) => report.deleted_editor_files.push(file),
            Err(error) if is_not_found(&error) => {}
            Err(error) => return Err(io_error(&file, error)),
        }
    }

    if from_anno && let Some(mods_dir) = anno_mods_dir {
        for name in list_child_dirs(mods_dir) {
            let folder = mods_dir.join(&name);
            let Some(tag) = read_mod_tag(&folder) else {
                continue;
            };
            if !contains_ci(&tag.content_type, "BuildMenu") {
                continue;
            }
            let assets = assets_xml_in(&folder);
            let Ok(Some(doc)) = read_xml_document(&assets) else {
                continue;
            };
            let Some(asset_guid) = first_asset_guid(&doc) else {
                continue;
            };
            if guids_equal(&asset_guid, guid) {
                remove_dir_all_safe(&folder)?;
                report.anno_mod_folder = Some(folder);
                report.build_menu_changed = true;
                break;
            }
        }
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// UNDERSCOREMODS / _UNDERSCOREMODS (47997–48064)
// ---------------------------------------------------------------------------

/// One folder rename planned/applied by `UNDERSCOREMODS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModRename {
    /// Existing folder name.
    pub from: String,
    /// Target folder name.
    pub to: String,
}

/// Result of [`underscore_mods_dir`] / [`underscore_mods`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnderscoreReport {
    /// Renames applied (or planned when `dry_run`).
    pub renamed: Vec<ModRename>,
    /// Folders whose computed target equals their current name.
    pub unchanged: Vec<String>,
    /// Renames skipped because the target folder already exists.
    pub conflicts: Vec<ModRename>,
    /// Renames skipped because the target name failed validation.
    pub rejected: Vec<ModRename>,
    /// Folders starting with `.` (skipped like the original).
    pub hidden: Vec<String>,
    /// Folders without `modtool.tag` (skipped by the original).
    pub without_tag: Vec<String>,
    /// True when no file-system changes were made.
    pub dry_run: bool,
}

impl UnderscoreReport {
    fn merge(&mut self, other: UnderscoreReport) {
        self.renamed.extend(other.renamed);
        self.unchanged.extend(other.unchanged);
        self.conflicts.extend(other.conflicts);
        self.rejected.extend(other.rejected);
        self.hidden.extend(other.hidden);
        self.without_tag.extend(other.without_tag);
    }
}

/// Compute the target folder name of `_UNDERSCOREMODS` for a folder that has
/// a `modtool.tag` (48009–48060).
///
/// * Mode 1 (`modtool_first`): package mods (line 2 contains `MOD package`)
///   get `__` / `-__`; other tagged mods get `_` / `-_`; `Sessions` and
///   `ModTool Logo` mods are left unchanged. Leading `_` (after an optional
///   `-`) is stripped before adding the prefix.
/// * Mode 0: leading `_` (after optional `-`) is stripped; no prefix is
///   added.
///
/// Tag tests use `StringInStr` semantics (case-insensitive substring).
pub fn underscore_rename_target(folder_name: &str, tag: &ModTag, modtool_first: bool) -> String {
    let line = tag.content_type.as_str();
    if modtool_first {
        if contains_ci(line, "MOD package") {
            if let Some(rest) = folder_name.strip_prefix('-') {
                format!("-__{}", strip_leading(rest, '_'))
            } else {
                format!("__{}", strip_leading(folder_name, '_'))
            }
        } else if !contains_ci(line, "Sessions") && !contains_ci(line, "ModTool Logo") {
            if let Some(rest) = folder_name.strip_prefix('-') {
                format!("-_{}", strip_leading(rest, '_'))
            } else {
                format!("_{}", strip_leading(folder_name, '_'))
            }
        } else {
            folder_name.to_owned()
        }
    } else if let Some(rest) = folder_name.strip_prefix('-') {
        format!("-{}", strip_leading(rest, '_'))
    } else {
        strip_leading(folder_name, '_').to_owned()
    }
}

fn remove_dir_all_safe(dir: &Path) -> Result<bool, ModManagerError> {
    let metadata = match fs::symlink_metadata(dir) {
        Ok(metadata) => metadata,
        Err(error) if is_not_found(&error) => return Ok(false),
        Err(error) => return Err(io_error(dir, error)),
    };
    if is_link_or_reparse(&metadata) {
        return Err(ModManagerError::Symlink(dir.to_path_buf()));
    }
    if !metadata.is_dir() {
        return Err(ModManagerError::NotADirectory(dir.to_path_buf()));
    }
    fs::remove_dir_all(dir).map_err(|error| io_error(dir, error))?;
    Ok(true)
}

/// `_UNDERSCOREMODS($SFOLDER, $MODE = 1)` (48003–48064) for one root folder.
///
/// Folders starting with `.` are skipped; folders without `modtool.tag` are
/// skipped; the target from [`underscore_rename_target`] is applied with
/// `DirMove`. Existing targets are reported as conflicts and left alone
/// (deviation 7). With `dry_run` nothing is renamed but the plan is returned.
pub fn underscore_mods_dir(
    dir: &Path,
    modtool_first: bool,
    dry_run: bool,
) -> Result<UnderscoreReport, ModManagerError> {
    let mut report = UnderscoreReport {
        dry_run,
        ..UnderscoreReport::default()
    };
    for name in list_child_dirs(dir) {
        if name.starts_with('.') {
            report.hidden.push(name);
            continue;
        }
        let folder = dir.join(&name);
        let Some(tag) = read_mod_tag(&folder) else {
            report.without_tag.push(name);
            continue;
        };
        let target = underscore_rename_target(&name, &tag, modtool_first);
        if target == name {
            report.unchanged.push(name);
            continue;
        }
        if validate_mod_folder_name(&target).is_err() {
            report.rejected.push(ModRename {
                from: name,
                to: target,
            });
            continue;
        }
        let destination = dir.join(&target);
        if destination.exists() {
            report.conflicts.push(ModRename {
                from: name,
                to: target,
            });
            continue;
        }
        if !dry_run {
            fs::rename(&folder, &destination).map_err(|error| io_error(&folder, error))?;
        }
        report.renamed.push(ModRename {
            from: name,
            to: target,
        });
    }
    Ok(report)
}

/// `UNDERSCOREMODS($MODE = 1)` (47997–48002): runs
/// [`underscore_mods_dir`] on `<anno_path>/mods` and `new_mods_dir`.
pub fn underscore_mods(
    anno_path: &Path,
    new_mods_dir: &Path,
    modtool_first: bool,
    dry_run: bool,
) -> Result<UnderscoreReport, ModManagerError> {
    let mut report = underscore_mods_dir(&anno_path.join("mods"), modtool_first, dry_run)?;
    report.merge(underscore_mods_dir(new_mods_dir, modtool_first, dry_run)?);
    Ok(report)
}

// ---------------------------------------------------------------------------
// PICKUPMODS (47672–47870)
// ---------------------------------------------------------------------------

/// Layout used by [`pickup_mods`]: `@ScriptDir` plus `$GGTARGET`
/// (`new_mods`) and `$G_MODTOOL_FIRST`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickupLayout {
    /// ModTool root (`EditorFiles`, `modgraphics`).
    pub app_dir: PathBuf,
    /// `$GGTARGET`: default `new_mods` root.
    pub new_mods_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` (`SORTER()` = `"_"`).
    pub modtool_first: bool,
}

impl PickupLayout {
    /// Layout rooted at `app_dir` with `new_mods` below it.
    pub fn new(app_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            new_mods_dir: app_dir.join("new_mods"),
            app_dir,
            modtool_first: true,
        }
    }

    /// Override `$GGTARGET`.
    pub fn with_new_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.new_mods_dir = dir.into();
        self
    }

    /// Set `$G_MODTOOL_FIRST`.
    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.modtool_first = modtool_first;
        self
    }

    /// `EditorFiles`.
    pub fn editor_files(&self) -> PathBuf {
        self.app_dir.join("EditorFiles")
    }

    /// `modgraphics`.
    pub fn modgraphics(&self) -> PathBuf {
        self.app_dir.join("modgraphics")
    }
}

/// Entry appended to `$ODICTPRODCHAINS` by `PICKUPMODS_INTERNAL`: the first
/// ModOp asset GUID mapped to the production-chain GUID and building GUIDs
/// (`chain;building;building…`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionChainEntry {
    /// Asset GUID key (`$RGUID`).
    pub guid: String,
    /// `;`-separated chain + building GUIDs.
    pub value: String,
}

/// One mod asset picked up into `EditorFiles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedMod {
    /// Folder name in the scanned mod root.
    pub mod_folder: String,
    /// First ModOp asset GUID (`$RGUID`).
    pub guid: String,
    /// First ModOp asset template (`$VAL`).
    pub template: String,
    /// `GETMODTYPE` content type used for the copy switch.
    pub content_type: String,
    /// Target `EditorFiles` subfolder (`_pProductsMODs`, …); `None` when no
    /// wrapper file was copied (icon-only run or empty display name).
    pub destination_folder: Option<String>,
    /// Wrapper XML files written (`<folder>/…` and `_tAll/…`).
    pub editor_files: Vec<PathBuf>,
    /// `data/modgraphics/icons` was copied into the app `modgraphics` tree.
    pub icons_copied: bool,
    /// `$ICONONLY = 1` run.
    pub icon_only: bool,
}

/// Result of [`pickup_mods`] / [`pickup_mods_internal`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PickupReport {
    /// Mod entries whose `assets.xml` could be read and parsed.
    pub mods_seen: usize,
    /// Mod entries skipped (missing `assets.xml` or folder).
    pub mods_skipped: Vec<String>,
    /// `$ODICTPRODCHAINS` entries appended, in dictionary order.
    pub production_chains: Vec<ProductionChainEntry>,
    /// Successfully picked-up assets.
    pub picked: Vec<PickedMod>,
    /// Informational problems (unreadable XML, unsafe GUID, empty display
    /// name, …) replacing `SHOWINFOMSG`.
    pub warnings: Vec<String>,
}

/// `PICKUPMODSCOPYFILES` / `PICKUPMODSCOPYICONS` destination rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PickupRules {
    folder: &'static str,
    copy_to_t_all: bool,
    copy_icons_on_files: bool,
    copy_icons_on_icon_only: bool,
}

fn pickup_rules(content_type: &str) -> PickupRules {
    let table: [(&str, PickupRules); 8] = [
        (
            "Farm Field",
            PickupRules {
                folder: "_tFarmfieldsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: false,
                copy_icons_on_icon_only: false,
            },
        ),
        (
            "Effect list",
            PickupRules {
                folder: "_lEffects",
                copy_to_t_all: false,
                copy_icons_on_files: false,
                copy_icons_on_icon_only: false,
            },
        ),
        (
            "Public",
            PickupRules {
                folder: "_tPublicMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Vehicle",
            PickupRules {
                folder: "_sShipsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Product",
            PickupRules {
                folder: "_pProductsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Factory",
            PickupRules {
                folder: "_tFactoriesMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Farm",
            PickupRules {
                folder: "_tFarmsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Item",
            PickupRules {
                folder: "_iItemsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
    ];
    table
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(content_type))
        .map(|(_, rules)| *rules)
        .unwrap_or(PickupRules {
            folder: UNKNOWN_MOD_FOLDER,
            copy_to_t_all: true,
            copy_icons_on_files: true,
            copy_icons_on_icon_only: false,
        })
}

/// `PICKUPMODSCOPYFILES`/`PICKUPMODSCOPYICONS` switch table: the `EditorFiles`
/// subfolder for a `GETMODTYPE` content type (`_uUnknownMODs` for the `Else`
/// branch). Branches match case-insensitively.
pub fn pickup_folder(content_type: &str) -> &'static str {
    pickup_rules(content_type).folder
}

/// `//Asset[Template="ProductionChain"]/Values/Standard/GUID` — first match.
fn production_chain_guid(doc: &Document) -> Option<String> {
    for asset in elements_including_root(doc, "Asset") {
        let is_production_chain = doc
            .child(asset, "Template")
            .is_some_and(|template| trimmed_text(doc, template) == "ProductionChain");
        if !is_production_chain {
            continue;
        }
        if let Some(node) = doc.find_path(asset, &["Values", "Standard", "GUID"]) {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// `//ConstructionCategory/BuildingList/Item/Building` — all values in
/// document order.
fn construction_buildings(doc: &Document) -> Vec<String> {
    let mut buildings = Vec::new();
    for category in elements_including_root(doc, "ConstructionCategory") {
        for list in doc.children_named(category, "BuildingList") {
            for item in doc.children_named(list, "Item") {
                for building in doc.children_named(item, "Building") {
                    buildings.push(trimmed_text(doc, building));
                }
            }
        }
    }
    buildings
}

fn append_production_chain(entries: &mut Vec<ProductionChainEntry>, key: &str, item: &str) {
    if let Some(position) = entries.iter().position(|entry| entry.guid == key) {
        if entries[position]
            .value
            .split(';')
            .any(|token| token == item)
        {
            return;
        }
        let mut entry = entries.remove(position);
        entry.value.push(';');
        entry.value.push_str(item);
        entries.push(entry);
    } else {
        entries.push(ProductionChainEntry {
            guid: key.to_owned(),
            value: item.to_owned(),
        });
    }
}

/// Extract the first `ModOp` into a formatted `<ModOps>` document (replaces
/// the line scanner + `BEAUTIFYXML($APPTEMP & "import_" & $RGUID & ".xml")`
/// at 47836–47856).
fn extract_first_modop_document(doc: &Document) -> Option<Vec<u8>> {
    let modop = first_modop(doc)?;
    let mut wrapper = Document::parse("<ModOps></ModOps>").ok()?;
    let root = wrapper.root_element()?;
    let imported = import_node(&mut wrapper, doc, modop).ok()??;
    wrapper.append_child(root, imported).ok()?;
    Some(serialize_pretty_bytes(&wrapper))
}

/// Copy the app-relative `data/modgraphics/icons` folder of a mod into
/// `<app>/modgraphics/data/modgraphics/icons` (`DirCopy(..., 1)`).
fn copy_mod_icons(
    mod_dir: &Path,
    layout: &PickupLayout,
) -> Result<(bool, CopyStats), ModManagerError> {
    let source = mod_dir.join("data").join("modgraphics").join("icons");
    match fs::symlink_metadata(&source) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                return Err(ModManagerError::Symlink(source));
            }
            if !metadata.is_dir() {
                return Ok((false, CopyStats::default()));
            }
        }
        Err(error) if is_not_found(&error) => return Ok((false, CopyStats::default())),
        Err(error) => return Err(io_error(&source, error)),
    }
    let destination = layout
        .modgraphics()
        .join("data")
        .join("modgraphics")
        .join("icons");
    let stats = copy_dir_merge(&source, &destination)?;
    Ok((true, stats))
}

fn write_wrapper_file(path: &Path, bytes: &[u8]) -> Result<(), ModManagerError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    fs::write(path, bytes).map_err(|error| io_error(path, error))
}

/// `PICKUPMODS($MODFOLDER, $VERBOSE = 0)` (47788–47791).
///
/// When `SORTER() = "_"` and `mod_folder` does not start with `_`, the folder
/// name gets a leading `_`; then [`pickup_mods_internal`] runs on
/// `layout.new_mods_dir`.
pub fn pickup_mods(
    layout: &PickupLayout,
    texts: &GameTextDictionary,
    mod_folder: &str,
) -> Result<PickupReport, ModManagerError> {
    let mut folder = mod_folder.to_owned();
    if sorter(layout.modtool_first) == "_" && !folder.starts_with('_') {
        folder.insert(0, '_');
    }
    pickup_mods_internal(layout, texts, &layout.new_mods_dir, Some(&folder), false)
}

/// `PICKUPMODS_INTERNAL($MODROOT, $MODFOLDER = "", $VERBOSE = 0, $STATUS = "",
/// $ICONONLY = 0)` (47792–47870) with `PICKUPMODSCOPYFILES` (47672–47748)
/// and `PICKUPMODSCOPYICONS` (47749–47773).
///
/// * `mod_folder` selects one folder; `None` scans every entry of `mod_root`.
/// * Mods without `assets.xml` are skipped.
/// * Reads the first `ModOp`'s `Asset/Values/Standard/GUID` (`$RGUID`) and
///   `Asset/Template` (`$VAL`), the first `ProductionChain` asset GUID and
///   all `ConstructionCategory/BuildingList/Item/Building` values.
/// * Updates the returned `$ODICTPRODCHAINS` entries.
/// * Unless `icon_only`, extracts the first `ModOp` into a `<ModOps>`
///   document, cleans `TEXTFORID($RGUID)` with `CLEANSTRING(..., 0)` and
///   writes `<RGUID> [<name>_MOD].xml` into the type-specific EditorFiles
///   folder and (except `Effect list`) `_tAll`, plus copies the mod's icon
///   folder for the copy-file branches.
/// * With `icon_only = 1` only the icon folder is copied for the
///   `Public`/`Vehicle`/`Product`/`Factory`/`Farm`/`Item` types.
///
/// Reports warnings instead of `SHOWINFOMSG` and does not invoke
/// `WATCHDOG`/`BEAUTIFYXML` processes (deviation 9).
pub fn pickup_mods_internal(
    layout: &PickupLayout,
    texts: &GameTextDictionary,
    mod_root: &Path,
    mod_folder: Option<&str>,
    icon_only: bool,
) -> Result<PickupReport, ModManagerError> {
    let names: Vec<String> = match mod_folder {
        Some(name) => {
            validate_mod_folder_name(name)?;
            vec![name.to_owned()]
        }
        None => list_child_entries(mod_root),
    };
    let mut report = PickupReport::default();

    for name in names {
        if validate_mod_folder_name(&name).is_err() {
            report.mods_skipped.push(name);
            continue;
        }
        let mod_dir = mod_root.join(&name);
        let assets_path = assets_xml_in(&mod_dir);
        if !assets_path.is_file() {
            report.mods_skipped.push(name);
            continue;
        }
        let doc = match read_xml_document(&assets_path)? {
            Some(doc) => doc,
            None => {
                report
                    .warnings
                    .push(format!("xmlopen: {}", assets_path.display()));
                report.mods_skipped.push(name);
                continue;
            }
        };
        report.mods_seen += 1;

        let Some(guid) = first_modop_asset_path(&doc, &["Values", "Standard", "GUID"]) else {
            continue;
        };
        if guid.is_empty() {
            continue;
        }
        let template = first_modop_asset_path(&doc, &["Template"]);

        if let Some(chain) = production_chain_guid(&doc)
            && !chain.is_empty()
        {
            let mut value = chain;
            for building in construction_buildings(&doc) {
                if autoit_int(&building) > 0 {
                    value.push(';');
                    value.push_str(&building);
                }
            }
            append_production_chain(&mut report.production_chains, &guid, &value);
        }

        let Some(template) = template else {
            continue;
        };
        if validate_mod_folder_name(&guid).is_err() {
            report
                .warnings
                .push(format!("unsafe GUID {guid:?} in mod {name}"));
            continue;
        }
        let info = get_mod_type(mod_root, &name, layout.modtool_first)?;
        let content_type = info.content_type;
        let rules = pickup_rules(&content_type);
        let display_name = clean_string(&texts.text_for_id(&guid), CleanStringMode::Other);
        if display_name.is_empty() {
            report
                .warnings
                .push(format!("empty display name for GUID {guid} in mod {name}"));
            continue;
        }

        let mut picked = PickedMod {
            mod_folder: name.clone(),
            guid: guid.clone(),
            template,
            content_type,
            destination_folder: None,
            editor_files: Vec::new(),
            icons_copied: false,
            icon_only,
        };

        if icon_only {
            if rules.copy_icons_on_icon_only {
                let (copied, _) = copy_mod_icons(&mod_dir, layout)?;
                picked.icons_copied = copied;
            }
            report.picked.push(picked);
            continue;
        }

        let Some(import_bytes) = extract_first_modop_document(&doc) else {
            report
                .warnings
                .push(format!("first ModOp missing in mod {name}"));
            continue;
        };
        let file_name = format!("{guid} [{display_name}_MOD].xml");
        if validate_mod_folder_name(&file_name).is_err() {
            report
                .warnings
                .push(format!("unsafe wrapper name {file_name:?} in mod {name}"));
            continue;
        }
        let editor_files = layout.editor_files();
        let mut destinations = vec![editor_files.join(rules.folder).join(&file_name)];
        if rules.copy_to_t_all {
            destinations.push(editor_files.join("_tAll").join(&file_name));
        }
        for destination in &destinations {
            write_wrapper_file(destination, &import_bytes)?;
            picked.editor_files.push(destination.clone());
        }
        picked.destination_folder = Some(rules.folder.to_owned());
        if rules.copy_icons_on_files {
            let (copied, _) = copy_mod_icons(&mod_dir, layout)?;
            picked.icons_copied = copied;
        }
        report.picked.push(picked);
    }

    Ok(report)
}

// ---------------------------------------------------------------------------
// MODCOLLECTFIXMOD (66953–67002)
// ---------------------------------------------------------------------------

/// Why [`mod_collect_fix_mod`] left a mod untouched (`Return 0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModFixSkip {
    /// Folder name starts with `.` or `-`.
    HiddenOrDisabled,
    /// `modtool.tag` exists (ModTool mods are not "Alien").
    HasModToolTag,
    /// `data/config/gui/texts_<language>.xml` does not exist.
    MissingTexts,
}

/// Result of a successful [`mod_collect_fix_mod`] run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModFixReport {
    /// Rewritten texts file.
    pub texts_file: PathBuf,
    /// Replacements performed in the texts file.
    pub texts_replacements: usize,
    /// Rewritten `assets.xml`, when it exists.
    pub assets_file: Option<PathBuf>,
    /// Replacements performed in `assets.xml`.
    pub assets_replacements: usize,
    /// `.guid` backups created (only backups that did not exist before).
    pub backups_created: Vec<PathBuf>,
}

/// Outcome of [`mod_collect_fix_mod`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModFixOutcome {
    /// Files were rewritten.
    Fixed(ModFixReport),
    /// Mod skipped (original returned `0`).
    Skipped(ModFixSkip),
}

fn replace_bytes(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> (Vec<u8>, usize) {
    if needle.is_empty() {
        return (haystack.to_vec(), 0);
    }
    let mut output = Vec::with_capacity(haystack.len());
    let mut count = 0;
    let mut position = 0;
    while position < haystack.len() {
        if position + needle.len() <= haystack.len()
            && &haystack[position..position + needle.len()] == needle
        {
            output.extend_from_slice(replacement);
            position += needle.len();
            count += 1;
        } else {
            output.push(haystack[position]);
            position += 1;
        }
    }
    (output, count)
}

fn replace_texts_guids(bytes: &[u8], mapping: &[(String, String)]) -> (Vec<u8>, usize) {
    let mut current = bytes.to_vec();
    let mut total = 0;
    for (old, new) in mapping {
        if old.is_empty() || new.is_empty() {
            continue;
        }
        let (next, count) = replace_bytes(
            &current,
            format!(">{old}<").as_bytes(),
            format!(">{new}<").as_bytes(),
        );
        current = next;
        total += count;
    }
    (current, total)
}

fn replace_assets_guids(bytes: &[u8], mapping: &[(String, String)]) -> (Vec<u8>, usize) {
    let mut current = bytes.to_vec();
    let mut total = 0;
    for (old, new) in mapping {
        if old.is_empty() || new.is_empty() {
            continue;
        }
        for (prefix, suffix) in [('>', '<'), ('"', '"'), ('\'', '\'')] {
            let needle = format!("{prefix}{old}{suffix}");
            let replacement = format!("{prefix}{new}{suffix}");
            let (next, count) = replace_bytes(&current, needle.as_bytes(), replacement.as_bytes());
            current = next;
            total += count;
        }
    }
    (current, total)
}

fn backup_suffix_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".guid");
    PathBuf::from(name)
}

fn ensure_guid_backup(
    path: &Path,
    original: &[u8],
    backups_created: &mut Vec<PathBuf>,
) -> Result<(), ModManagerError> {
    let backup = backup_suffix_path(path);
    if backup.exists() {
        return Ok(());
    }
    fs::write(&backup, original).map_err(|error| io_error(&backup, error))?;
    backups_created.push(backup);
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), ModManagerError> {
    if let Ok(metadata) = fs::symlink_metadata(path)
        && is_link_or_reparse(&metadata)
    {
        return Err(ModManagerError::Symlink(path.to_path_buf()));
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let pid = std::process::id();
    let mut temp = path.with_file_name(format!(".{file_name}.tmp-{pid}"));
    let mut attempt = 0u32;
    while temp.exists() {
        attempt += 1;
        temp = path.with_file_name(format!(".{file_name}.tmp-{pid}-{attempt}"));
    }
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(&temp, error));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(path, error));
    }
    Ok(())
}

/// `MODCOLLECTFIXMOD($MODROOT, $MOD, $LOWEST)` (66953–67002), dead code in
/// 5.5, ported as the Alien-mod GUID text fixer.
///
/// * Skips folders starting with `.`/`-` ([`ModFixSkip::HiddenOrDisabled`]),
///   folders with `modtool.tag` ([`ModFixSkip::HasModToolTag`]) and folders
///   without `data/config/gui/texts_<language>.xml`
///   ([`ModFixSkip::MissingTexts`], original read error before any rewrite).
/// * Texts file: replaces every `>{old}<` with `>{new}<`.
/// * `assets.xml` (when present): replaces every `>{old}<`, `"{old}"` and
///   `'{old}'` with the new GUID.
/// * Before the first rewrite of a file copies the original bytes to
///   `<file>.guid` when that backup does not already exist.
/// * Replacements work on raw bytes, so UTF-8 BOMs and Windows-1252
///   characters are preserved; files are replaced atomically and no `.in`
///   scratch files remain.
///
/// Deviation 5: original read the moved-away file and returned 0 for every
/// mod; this implementation performs the intended fix. The unused `$LOWEST`
/// argument is not part of the Rust signature.
pub fn mod_collect_fix_mod(
    mod_root: &Path,
    mod_name: &str,
    problematic_guids: &[(String, String)],
    language: &str,
) -> Result<ModFixOutcome, ModManagerError> {
    validate_mod_folder_name(mod_name)?;
    if mod_name.starts_with('.') || mod_name.starts_with('-') {
        return Ok(ModFixOutcome::Skipped(ModFixSkip::HiddenOrDisabled));
    }
    let folder = mod_root.join(mod_name);
    if find_child_ci(&folder, MODTOOL_TAG_FILE).is_some_and(|path| path.exists()) {
        return Ok(ModFixOutcome::Skipped(ModFixSkip::HasModToolTag));
    }
    validate_mod_folder_name(language)
        .map_err(|_| ModManagerError::InvalidFolderName(language.to_owned()))?;
    let texts_path = folder
        .join("data")
        .join("config")
        .join("gui")
        .join(format!("texts_{language}.xml"));
    let texts_original = match fs::read(&texts_path) {
        Ok(bytes) => bytes,
        Err(error) if is_not_found(&error) => {
            return Ok(ModFixOutcome::Skipped(ModFixSkip::MissingTexts));
        }
        Err(error) => return Err(io_error(&texts_path, error)),
    };
    let mut backups_created = Vec::new();
    ensure_guid_backup(&texts_path, &texts_original, &mut backups_created)?;
    let (texts_fixed, texts_replacements) = replace_texts_guids(&texts_original, problematic_guids);
    write_atomic(&texts_path, &texts_fixed)?;

    let assets_path = assets_xml_in(&folder);
    let mut assets_file = None;
    let mut assets_replacements = 0;
    match fs::read(&assets_path) {
        Ok(assets_original) => {
            ensure_guid_backup(&assets_path, &assets_original, &mut backups_created)?;
            let (assets_fixed, count) = replace_assets_guids(&assets_original, problematic_guids);
            write_atomic(&assets_path, &assets_fixed)?;
            assets_replacements = count;
            assets_file = Some(assets_path);
        }
        Err(error) if is_not_found(&error) => {}
        Err(error) => return Err(io_error(&assets_path, error)),
    }

    Ok(ModFixOutcome::Fixed(ModFixReport {
        texts_file: texts_path,
        texts_replacements,
        assets_file,
        assets_replacements,
        backups_created,
    }))
}

// ---------------------------------------------------------------------------
// Safe directory copy / move helpers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CopyStats {
    files: usize,
    bytes: u64,
}

/// Recursively copy `source` into `destination`, creating directories and
/// overwriting existing files (`DirCopy(source, destination, 1)` merge
/// semantics; files in `destination` that are not in `source` are kept).
/// Symlinks/reparse points are refused.
pub(crate) fn copy_dir_merge(
    source: &Path,
    destination: &Path,
) -> Result<CopyStats, ModManagerError> {
    let metadata = fs::symlink_metadata(source).map_err(|error| io_error(source, error))?;
    if is_link_or_reparse(&metadata) {
        return Err(ModManagerError::Symlink(source.to_path_buf()));
    }
    if !metadata.is_dir() {
        return Err(ModManagerError::NotADirectory(source.to_path_buf()));
    }
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let mut entries: Vec<_> = fs::read_dir(source)
        .map_err(|error| io_error(source, error))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    let mut stats = CopyStats::default();
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| io_error(&path, error))?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(path));
        }
        let target = destination.join(entry.file_name());
        if metadata.is_dir() {
            let nested = copy_dir_merge(&path, &target)?;
            stats.files += nested.files;
            stats.bytes += nested.bytes;
        } else if metadata.is_file() {
            let bytes = fs::copy(&path, &target).map_err(|error| io_error(&target, error))?;
            stats.files += 1;
            stats.bytes += bytes;
        }
    }
    Ok(stats)
}

/// Result of copying a source mod folder into `<anno>/mods`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModCopyOutcome {
    /// Source folder that was copied.
    pub source: PathBuf,
    /// Destination folder in `<anno>/mods` (with `_`/`__` prefix for
    /// ModTool-first mode and `-` for inactive).
    pub destination: PathBuf,
    /// Number of files copied.
    pub files_copied: usize,
    /// Number of bytes copied.
    pub bytes_copied: u64,
}

/// Result of moving/renaming a mod folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModMoveOutcome {
    /// Source folder.
    pub from: PathBuf,
    /// Destination folder.
    pub to: PathBuf,
    /// An existing destination folder was removed first (explicit
    /// `overwrite`).
    pub replaced_existing: bool,
}

// ---------------------------------------------------------------------------
// ModManager: layout + data actions of CREATEMODMANGUI
// ---------------------------------------------------------------------------

/// Paths and switches behind the mod-manager data backend.
///
/// `$APPRES = <app>/res`, `$GGTARGET = <app>/new_mods`,
/// `$GGPACKAGES = <app>/new_mods_packages`,
/// `$APPRES & "BonusMods" = <app>/res/BonusMods`, Anno `mods` =
/// `<anno>/mods`, `$G_MODTOOL_FIRST` and `$G_GAME_LANGUAGE` (default
/// `german`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModManager {
    /// `@ScriptDir`: ModTool root.
    pub app_dir: PathBuf,
    /// `$GGANNOPATH`: game install root (its `mods` subfolder is managed).
    pub anno_dir: PathBuf,
    /// `$GGTARGET`: ModTool `new_mods` folder.
    pub new_mods_dir: PathBuf,
    /// `$GGPACKAGES`: ModTool package folder.
    pub packages_dir: PathBuf,
    /// `$APPRES & "BonusMods"`: bundled bonus mods.
    pub bonus_mods_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` (`SORTER()` = `"_"` when true).
    pub modtool_first: bool,
    /// `$G_GAME_LANGUAGE` (`texts_<language>.xml`).
    pub language: String,
}

impl ModManager {
    /// Manager rooted at ModTool `app_dir` and game `anno_dir`, with the
    /// INILOAD defaults (`new_mods`, `new_mods_packages`, `res/BonusMods`,
    /// `modtool_first = true`, language `german`).
    pub fn new(app_dir: impl Into<PathBuf>, anno_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            new_mods_dir: app_dir.join("new_mods"),
            packages_dir: app_dir.join("new_mods_packages"),
            bonus_mods_dir: app_dir.join("res").join("BonusMods"),
            app_dir,
            anno_dir: anno_dir.into(),
            modtool_first: true,
            language: DEFAULT_GAME_LANGUAGE.to_owned(),
        }
    }

    /// Set `$G_MODTOOL_FIRST`.
    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.modtool_first = modtool_first;
        self
    }

    /// Set `$G_GAME_LANGUAGE`.
    pub fn with_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Override `$GGTARGET`.
    pub fn with_new_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.new_mods_dir = dir.into();
        self
    }

    /// Override `$GGPACKAGES`.
    pub fn with_packages_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.packages_dir = dir.into();
        self
    }

    /// Override the bonus-mods folder.
    pub fn with_bonus_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.bonus_mods_dir = dir.into();
        self
    }

    /// `SORTER()` for this manager.
    pub fn sorter(&self) -> &'static str {
        sorter(self.modtool_first)
    }

    /// `<anno>/mods`.
    pub fn mods_dir(&self) -> PathBuf {
        self.anno_dir.join("mods")
    }

    /// `<app>/EditorFiles`.
    pub fn editor_files_dir(&self) -> PathBuf {
        self.app_dir.join("EditorFiles")
    }

    /// `<app>/modgraphics`.
    pub fn modgraphics_dir(&self) -> PathBuf {
        self.app_dir.join("modgraphics")
    }

    /// `<app>/res`.
    pub fn res_dir(&self) -> PathBuf {
        self.app_dir.join("res")
    }

    /// `<app>/Temp`.
    pub fn temp_dir(&self) -> PathBuf {
        self.app_dir.join("Temp")
    }

    /// Load `res/unsupported.guid` for this installation.
    pub fn compatibility(&self) -> Result<CompatibilityList, ModManagerError> {
        CompatibilityList::load(&self.res_dir().join("unsupported.guid"))
    }

    /// [`get_mod_type`] with this manager's `SORTER()`.
    pub fn get_mod_type(
        &self,
        base_dir: &Path,
        mod_name: &str,
    ) -> Result<ModTypeInfo, ModManagerError> {
        get_mod_type(base_dir, mod_name, self.modtool_first)
    }

    /// [`refresh_modman_lists`] for this manager's Anno folder.
    pub fn lists(&self, mode: u8, source_root: Option<&Path>) -> ModManagerLists {
        refresh_modman_lists(&self.anno_dir, source_root, mode, self.modtool_first)
    }

    /// [`PickupLayout`] for this manager.
    pub fn pickup_layout(&self) -> PickupLayout {
        PickupLayout {
            app_dir: self.app_dir.clone(),
            new_mods_dir: self.new_mods_dir.clone(),
            modtool_first: self.modtool_first,
        }
    }

    /// [`pickup_mods`] using this manager's layout.
    pub fn pickup_mods(
        &self,
        texts: &GameTextDictionary,
        mod_name: &str,
    ) -> Result<PickupReport, ModManagerError> {
        pickup_mods(&self.pickup_layout(), texts, mod_name)
    }

    /// Read `<base_dir>/<folder_name>/modtool.desc` like the mod-manager
    /// description editor (64641–64652): each line followed by CRLF, `None`
    /// when the file is missing. `base_dir` is the source root (`$ROOT`) or
    /// `<anno>/mods`.
    pub fn read_description(
        &self,
        base_dir: &Path,
        folder_name: &str,
    ) -> Result<Option<String>, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let folder = base_dir.join(folder_name);
        let Some(path) = find_child_ci(&folder, MODTOOL_DESC_FILE).filter(|path| path.is_file())
        else {
            return Ok(None);
        };
        let bytes = fs::read(&path).map_err(|error| io_error(&path, error))?;
        let text = String::from_utf8_lossy(&bytes);
        let mut output = String::new();
        for line in text.lines() {
            output.push_str(line);
            output.push_str("\r\n");
        }
        Ok(Some(output))
    }

    /// Save the description edit (`BTSAVEDESCSOURCE`/`PASSIVE`/`ACTIVE`,
    /// 64661–64687) into `<base_dir>/<folder_name>/modtool.desc`.
    pub fn save_description(
        &self,
        base_dir: &Path,
        folder_name: &str,
        text: &str,
    ) -> Result<PathBuf, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let folder = base_dir.join(folder_name);
        let metadata = fs::symlink_metadata(&folder).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(folder.clone())
            } else {
                io_error(&folder, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(folder));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(folder));
        }
        let path = folder.join(MODTOOL_DESC_FILE);
        write_atomic(&path, text.as_bytes())?;
        Ok(path)
    }

    /// [`mod_delete`] with this manager's `EditorFiles` and Anno `mods`.
    pub fn delete_guid(
        &self,
        del_guid: &str,
        from_anno: bool,
    ) -> Result<ModDeleteReport, ModManagerError> {
        mod_delete(
            &self.editor_files_dir(),
            Some(&self.mods_dir()),
            del_guid,
            from_anno,
        )
    }

    /// `BTADDMOD` / `IDDBLCLK 3002` (64787–64844): copy a mod folder from
    /// `source_root` (`$GGPACKAGES`, `$GGTARGET` or `res/BonusMods`) into
    /// `<anno>/mods`.
    ///
    /// Target name: leading `_` stripped; in ModTool-first mode `_` is added
    /// again for ModTool mods and an extra `_` for `MOD package` mods
    /// (`__name`). Inactive copies (`active = false`, `BTADDMOD`) are prefixed
    /// with `-` (`-__name`, `-_name`, `-name`). An existing destination is an
    /// error unless `overwrite` is true, in which case the source files are
    /// merged over it (`DirCopy(..., 1)`).
    pub fn add_mod_from_source(
        &self,
        source_root: &Path,
        folder_name: &str,
        active: bool,
        overwrite: bool,
    ) -> Result<ModCopyOutcome, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let source = source_root.join(folder_name);
        let metadata = fs::symlink_metadata(&source).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(source.clone())
            } else {
                io_error(&source, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(source.clone()));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(source.clone()));
        }
        let mut name = strip_leading(folder_name, '_').to_owned();
        if self.modtool_first {
            name.insert(0, '_');
            if mod_read_tag(&source).eq_ignore_ascii_case("MOD package") {
                name.insert(0, '_');
            }
        }
        let target_name = if active { name } else { format!("-{name}") };
        validate_mod_folder_name(&target_name)?;
        let mods_dir = self.mods_dir();
        let destination = mods_dir.join(&target_name);
        if destination.exists() {
            if !overwrite {
                let name = destination
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                return Err(ModManagerError::DestinationExists(name));
            }
            let existing = fs::symlink_metadata(&destination)
                .map_err(|error| io_error(&destination, error))?;
            if is_link_or_reparse(&existing) {
                return Err(ModManagerError::Symlink(destination));
            }
            if !existing.is_dir() {
                return Err(ModManagerError::NotADirectory(destination));
            }
        }
        let stats = copy_dir_merge(&source, &destination)?;
        Ok(ModCopyOutcome {
            source,
            destination,
            files_copied: stats.files,
            bytes_copied: stats.bytes,
        })
    }

    /// `BTACTIVATEMOD` (64849–64862) / `BTDEACTIVATEMOD` (64863–64876):
    /// toggle a mod folder between active (`name`) and passive (`-name`).
    ///
    /// Activation requires a `-name` source and moves it to `<anno>/mods/name`;
    /// deactivation moves `<anno>/mods/name` to `<anno>/mods/-name`. An
    /// existing destination is an error unless `overwrite` is true, in which
    /// case the existing folder is removed first (the original
    /// `DirRemove(dest, 1)` + `DirMove(..., 1)` behaviour, now explicit).
    pub fn set_mod_active(
        &self,
        folder_name: &str,
        active: bool,
        overwrite: bool,
    ) -> Result<ModMoveOutcome, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let mods_dir = self.mods_dir();
        let source = mods_dir.join(folder_name);
        let metadata = fs::symlink_metadata(&source).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(source.clone())
            } else {
                io_error(&source, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(source));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(source));
        }
        let target_name = if active {
            let Some(rest) = folder_name.strip_prefix('-') else {
                return Err(ModManagerError::NotPassive(folder_name.to_owned()));
            };
            if rest.is_empty() {
                return Err(ModManagerError::InvalidFolderName(folder_name.to_owned()));
            }
            rest.to_owned()
        } else {
            if folder_name.starts_with('-') {
                return Err(ModManagerError::AlreadyPassive(folder_name.to_owned()));
            }
            format!("-{folder_name}")
        };
        validate_mod_folder_name(&target_name)?;
        let destination = mods_dir.join(&target_name);
        let mut replaced_existing = false;
        if destination.exists() {
            if !overwrite {
                return Err(ModManagerError::DestinationExists(target_name));
            }
            remove_dir_all_safe(&destination)?;
            replaced_existing = true;
        }
        fs::rename(&source, &destination).map_err(|error| io_error(&source, error))?;
        Ok(ModMoveOutcome {
            from: source,
            to: destination,
            replaced_existing,
        })
    }

    /// `BTRENAMEMOD` / `PASSIVE` / `ACTIVE` (64690–64721): rename a mod
    /// folder inside `base_dir` (`$ROOT` or `<anno>/mods`).
    ///
    /// Both names are validated; the destination must not already exist
    /// (`DirMove` without overwrite fails in the original). The GUI builds
    /// the passive name by prefixing `-` (64712); pass the exact names here.
    pub fn rename_mod(
        &self,
        base_dir: &Path,
        old_name: &str,
        new_name: &str,
    ) -> Result<ModMoveOutcome, ModManagerError> {
        validate_mod_folder_name(old_name)?;
        validate_mod_folder_name(new_name)?;
        let source = base_dir.join(old_name);
        let metadata = fs::symlink_metadata(&source).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(source.clone())
            } else {
                io_error(&source, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(source));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(source));
        }
        let destination = base_dir.join(new_name);
        if destination.exists() {
            return Err(ModManagerError::DestinationExists(new_name.to_owned()));
        }
        fs::rename(&source, &destination).map_err(|error| io_error(&source, error))?;
        Ok(ModMoveOutcome {
            from: source,
            to: destination,
            replaced_existing: false,
        })
    }

    /// `BTDELETEMOD` / `BTDELETEPASSIVE` / `BTDELETEACTIVE` folder removal
    /// (64745–64758): recursively delete `<base_dir>/<folder_name>`.
    ///
    /// The original called `DirRemove($PATH, 1)` without validation; the port
    /// requires a single safe folder name and refuses symlinks/reparse
    /// points. Use [`ModManager::delete_guid`] first for `MODDELETE` side
    /// effects.
    pub fn delete_mod_folder(
        &self,
        base_dir: &Path,
        folder_name: &str,
    ) -> Result<PathBuf, ModManagerError> {
        validate_mod_folder_name(folder_name)?;
        let path = base_dir.join(folder_name);
        let metadata = fs::symlink_metadata(&path).map_err(|error| {
            if is_not_found(&error) {
                ModManagerError::ModNotFound(path.clone())
            } else {
                io_error(&path, error)
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(path));
        }
        if !metadata.is_dir() {
            return Err(ModManagerError::NotADirectory(path));
        }
        fs::remove_dir_all(&path).map_err(|error| io_error(&path, error))?;
        Ok(path)
    }

    /// `M_DEFDELETELOADCACHE` (64658–64660): remove `<anno>/mods/.cache`
    /// recursively. Returns `true` when something was removed.
    pub fn clear_loader_cache(&self) -> Result<bool, ModManagerError> {
        let path = self.mods_dir().join(".cache");
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if is_not_found(&error) => return Ok(false),
            Err(error) => return Err(io_error(&path, error)),
        };
        if is_link_or_reparse(&metadata) {
            return Err(ModManagerError::Symlink(path));
        }
        if metadata.is_dir() {
            fs::remove_dir_all(&path).map_err(|error| io_error(&path, error))?;
        } else {
            fs::remove_file(&path).map_err(|error| io_error(&path, error))?;
        }
        Ok(true)
    }

    /// [`underscore_mods`] for this manager's Anno `mods` and `new_mods`.
    pub fn underscore(&self, dry_run: bool) -> Result<UnderscoreReport, ModManagerError> {
        underscore_mods(
            &self.anno_dir,
            &self.new_mods_dir,
            self.modtool_first,
            dry_run,
        )
    }

    /// [`mod_collect_fix_mod`] using this manager's `$G_GAME_LANGUAGE`.
    pub fn fix_mod_guids(
        &self,
        mod_root: &Path,
        mod_name: &str,
        problematic_guids: &[(String, String)],
    ) -> Result<ModFixOutcome, ModManagerError> {
        mod_collect_fix_mod(mod_root, mod_name, problematic_guids, &self.language)
    }
}

// ---------------------------------------------------------------------------
// GETANNOMODS (60219–60234)
// ---------------------------------------------------------------------------

/// `$TYPE` switch of `GETANNOMODS($TYPE = 0)` (60219–60234).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnnoModsFilter {
    /// `$TYPE = 0`: every entry (files and folders).
    All,
    /// `$TYPE = 1`: only entries with `<entry>/modtool.tag`.
    WithModToolTag,
    /// `$TYPE = 2`: only entries without `<entry>/modtool.tag`.
    WithoutModToolTag,
}

impl AnnoModsFilter {
    /// AutoIt `$TYPE` integer (`0`, `1`, `2`); `None` for other values.
    pub const fn autoit_type(self) -> i32 {
        match self {
            Self::All => 0,
            Self::WithModToolTag => 1,
            Self::WithoutModToolTag => 2,
        }
    }

    /// Parse the AutoIt `$TYPE` integer; unknown values return `None`.
    pub const fn from_autoit_type(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::All),
            1 => Some(Self::WithModToolTag),
            2 => Some(Self::WithoutModToolTag),
            _ => None,
        }
    }
}

fn anno_mod_has_tag(mods_dir: &Path, name: &str) -> bool {
    find_child_ci(&mods_dir.join(name), MODTOOL_TAG_FILE).is_some_and(|path| path.is_file())
}

/// `GETANNOMODS($TYPE = 0)` (60219–60234): names in `<anno_dir>/mods`
/// (`$GGANNOPATH & "\mods"`) whose first character is neither `.` nor `-`
/// (hidden/disabled mods skipped).
///
/// * `All` (`0`): every remaining entry (`__FILELISTTOARRAY` defaults to
///   files and folders; a plain file entry has no tag path and therefore only
///   appears in `All`/`WithoutModToolTag`);
/// * `WithModToolTag` (`1`): `<name>/modtool.tag` exists (case-insensitive,
///   as on Windows);
/// * `WithoutModToolTag` (`2`): `<name>/modtool.tag` does not exist.
///
/// Deviations: `_FILELISTTOARRAY` order is OS dependent in AutoIt; the port
/// sorts case-insensitively and skips symlinks/reparse entries (safe
/// behavior consistent with the rest of this module). No writes.
pub fn get_anno_mods(anno_dir: &Path, filter: AnnoModsFilter) -> Vec<String> {
    let mods_dir = anno_dir.join("mods");
    let mut names = list_child_entries(&mods_dir);
    names.retain(|name| !name.starts_with('.') && !name.starts_with('-'));
    match filter {
        AnnoModsFilter::All => {}
        AnnoModsFilter::WithModToolTag => {
            names.retain(|name| anno_mod_has_tag(&mods_dir, name));
        }
        AnnoModsFilter::WithoutModToolTag => {
            names.retain(|name| !anno_mod_has_tag(&mods_dir, name));
        }
    }
    names
}

/// Convenience `GETANNOMODS()` (`$TYPE = 0`): every non-hidden entry in
/// `<anno_dir>/mods` (60219–60234).
pub fn anno_mods(anno_dir: &Path) -> Vec<String> {
    get_anno_mods(anno_dir, AnnoModsFilter::All)
}

// ---------------------------------------------------------------------------
// SPLITMOD (74315–74377)
// ---------------------------------------------------------------------------

/// Pure filter step of `SPLITMOD` (`74321–74375`): extracts every `<ModOp>`
/// block from an `assets.xml` text, validates it as a one-ModOp `<ModOps>`
/// document, and keeps it only when one of the three population/construction
/// probes matches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SplitModFilterReport {
    /// Kept single-ModOp documents in source order, each wrapped as
    /// `<ModOps>\n…\n</ModOps>\n` (the text written to the split file).
    pub kept: Vec<String>,
    /// Well-formed candidate ModOps discarded because none of the probes matched.
    pub dropped: usize,
    /// Candidates whose wrapped text could not be parsed as XML (the legacy
    /// `_XMLFILEOPEN` failure branch; no file is kept).
    pub unparsed: usize,
    /// `<!-- … -->` comment blocks skipped by the line scanner.
    pub comment_blocks_skipped: usize,
}

fn split_mod_has_path_and_guid(doc: &Document, node: NodeId, marker: &str) -> bool {
    if doc
        .attr(node, "Path")
        .is_some_and(|path| path.contains(marker))
        && doc.attr(node, "GUID").is_some()
    {
        return true;
    }
    doc.child_elements(node)
        .any(|child| split_mod_has_path_and_guid(doc, child, marker))
}

/// The three `_XMLGETVALUE` probes of `SPLITMOD` (`74338–74340` / `74363–74365`):
///
/// 1. `//*[contains(@Path,'PopulationInputs')]/@GUID`
/// 2. `//Asset[Template='PopulationLevel7']/Values/Standard/GUID`
/// 3. `//*[contains(@Path,'ConstructionCategory')]/@GUID`
fn split_mod_is_relevant(doc: &Document) -> bool {
    let root = doc.root();
    if split_mod_has_path_and_guid(doc, root, "PopulationInputs")
        || split_mod_has_path_and_guid(doc, root, "ConstructionCategory")
    {
        return true;
    }
    doc.descendants_named(root, "Asset").any(|asset| {
        doc.child_text(asset, "Template")
            .is_some_and(|template| template.trim() == "PopulationLevel7")
            && doc
                .find_path(asset, &["Values", "Standard", "GUID"])
                .is_some()
    })
}

/// `SPLITMOD` line scanner + probe filter (74320–74375) over `assets_xml`.
///
/// Faithful to the legacy scanner's rules: lines containing both `<!--` and
/// `-->` are skipped, multi-line comments are skipped through their closing
/// line, a line containing `<ModOp ` and `/>` is a single-line ModOp, and a
/// line containing `<ModOp ` without `/>` starts a block collected through
/// the line containing `</ModOp>`. Each candidate is wrapped in
/// `<ModOps>…</ModOps>` and kept only when one of the three probes matches
/// and the wrapped document parses.
///
/// Fixed legacy defects (documented): a non-self-closing single-line ModOp
/// (`<ModOp …>…</ModOp>` without `/>`) was truncated to a lone `</ModOp>`
/// because the `While` loop was skipped; the port keeps the whole line. An
/// unterminated block at EOF is closed with `</ModOps>` instead of scanning
/// past the array. Invalid candidates (`_XMLFILEOPEN` failure) are counted as
/// `unparsed` and never written as stray temp files.
pub fn filter_split_mod_xml(assets_xml: &str) -> SplitModFilterReport {
    let lines: Vec<&str> = assets_xml.lines().collect();
    let mut report = SplitModFilterReport::default();
    let mut index = 0usize;
    while index < lines.len() {
        let line = lines[index];
        if line.contains("<!--") && line.contains("-->") {
            report.comment_blocks_skipped += 1;
            index += 1;
            continue;
        }
        if line.contains("<!--") && !line.contains("-->") {
            report.comment_blocks_skipped += 1;
            while index < lines.len() && !lines[index].contains("-->") {
                index += 1;
            }
            if index < lines.len() {
                index += 1; // consume the closing comment line
            }
            continue;
        }
        let block: Vec<&str> = if line.contains("<ModOp ") && line.contains("/>") {
            index += 1;
            vec![line]
        } else if line.contains("<ModOp ") {
            let mut block = vec![line];
            index += 1;
            while !block.last().is_some_and(|last| last.contains("</ModOp>")) && index < lines.len()
            {
                block.push(lines[index]);
                index += 1;
            }
            block
        } else {
            index += 1;
            continue;
        };
        let candidate = format!("<ModOps>\n{}\n</ModOps>\n", block.join("\n"));
        let Ok(document) = Document::parse(&candidate) else {
            report.unparsed += 1;
            continue;
        };
        if split_mod_is_relevant(&document) {
            report.kept.push(candidate);
        } else {
            report.dropped += 1;
        }
    }
    report
}

/// Result of [`split_mod`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SplitModReport {
    /// Mod folder name scanned (`$MODROOT`).
    pub mod_folder: String,
    /// `<mods_root>/<mod_folder>/data/config/export/main/asset/assets.xml`.
    pub assets_path: PathBuf,
    /// `<temp_root>/splitmods` directory receiving the kept files.
    pub output_dir: PathBuf,
    /// Kept split files (`<mod_folder>%04d.xml`, sequential from `0000`).
    pub files: Vec<PathBuf>,
    /// Number of kept ModOps (`files.len()`).
    pub kept: usize,
    /// Candidate ModOps discarded because the probes did not match.
    pub dropped: usize,
    /// Candidates that failed to parse (counted, not written).
    pub unparsed: usize,
    /// Comment blocks skipped by the line scanner.
    pub comment_blocks_skipped: usize,
    /// `$ORGFILE` patched in-process via [`crate::buildmenu::apply_menu_modops`],
    /// when supplied (in-process replacement for `XMLPATCH`, 60209–60218).
    pub org_file: Option<PathBuf>,
    /// Patch counters accumulated over the kept ModOps.
    pub ops_applied: usize,
    pub ops_skipped_no_match: usize,
    pub ops_skipped_unsupported: usize,
    pub patch_warnings: Vec<String>,
}

/// `SPLITMOD($MODROOT, $ORGFILE)` (74315–74377) — in-process port.
///
/// Reads `<mods_root>/<mod_folder>/data/config/export/main/asset/assets.xml`
/// (normally `<anno_dir>/mods`), filters the ModOps through
/// [`filter_split_mod_xml`], and writes each kept single-ModOp document to
/// `<temp_root>/splitmods/<mod_folder>%04d.xml` (index starts at `0000`,
/// incrementing only for kept ModOps like `$COUNT += 1`). When `org_file` is
/// supplied each kept ModOp is applied to that document through
/// [`crate::buildmenu::apply_menu_modops`] (the in-process replacement for
/// the external `xmltest.exe` call in `XMLPATCH`, 60209–60218) and the
/// result is written back to `org_file` when at least one operation applied.
///
/// Safety: `mod_folder` must be one portable path component
/// ([`validate_mod_folder_name`]); the output files are always inside
/// `<temp_root>/splitmods` with safe names. Callers pass a writable sandbox
/// `temp_root`/`org_file` (never the shipped `ModTool_5.5` tree); the source
/// `assets.xml` is only read.
///
/// Deviations: a missing `assets.xml` returns [`ModManagerError::ModNotFound`]
/// instead of the legacy silent `Return 0`; candidate files whose XML fails
/// to parse are counted in `unparsed` and never left on disk (legacy left them
/// until overwritten); the write order/validation is done before creating the
/// final file. `$ORGFILE` patch failures/warnings are collected in
/// `patch_warnings` instead of being ignored.
pub fn split_mod(
    mods_root: &Path,
    mod_folder: &str,
    temp_root: &Path,
    org_file: Option<&Path>,
) -> Result<SplitModReport, ModManagerError> {
    validate_mod_folder_name(mod_folder)?;
    let mod_dir = mods_root.join(mod_folder);
    let assets_path = assets_xml_in(&mod_dir);
    if !assets_path.is_file() {
        return Err(ModManagerError::ModNotFound(assets_path));
    }
    let bytes = fs::read(&assets_path).map_err(|error| io_error(&assets_path, error))?;
    let text = String::from_utf8_lossy(&bytes);
    let filtered = filter_split_mod_xml(&text);
    let output_dir = temp_root.join("splitmods");
    fs::create_dir_all(&output_dir).map_err(|error| io_error(&output_dir, error))?;

    let mut report = SplitModReport {
        mod_folder: mod_folder.to_owned(),
        assets_path,
        output_dir: output_dir.clone(),
        kept: filtered.kept.len(),
        dropped: filtered.dropped,
        unparsed: filtered.unparsed,
        comment_blocks_skipped: filtered.comment_blocks_skipped,
        org_file: org_file.map(Path::to_path_buf),
        ..SplitModReport::default()
    };

    for (index, document) in filtered.kept.iter().enumerate() {
        let path = output_dir.join(format!("{mod_folder}{index:04}.xml"));
        fs::write(&path, document.as_bytes()).map_err(|error| io_error(&path, error))?;
        report.files.push(path);
    }

    if let Some(org_path) = org_file {
        let parsed_base = fs::read(org_path).map_err(|error| io_error(org_path, error));
        let base_bytes = match parsed_base {
            Ok(bytes) => bytes,
            Err(error) => {
                report
                    .patch_warnings
                    .push(format!("XMLPATCH base {}: {error}", org_path.display()));
                return Ok(report);
            }
        };
        let base_text = String::from_utf8_lossy(&base_bytes);
        let mut base_doc = match Document::parse(&base_text) {
            Ok(doc) => doc,
            Err(error) => {
                report
                    .patch_warnings
                    .push(format!("XMLPATCH base {}: {error}", org_path.display()));
                return Ok(report);
            }
        };
        let mut any_applied = false;
        for (index, document) in filtered.kept.iter().enumerate() {
            let Ok(patch_doc) = Document::parse(document) else {
                report.patch_warnings.push(format!(
                    "XMLPATCH patch {}: parse failure",
                    report
                        .files
                        .get(index)
                        .map(|path| path.display().to_string())
                        .unwrap_or_default()
                ));
                continue;
            };
            let patch = crate::buildmenu::apply_menu_modops(&mut base_doc, &patch_doc);
            report.ops_applied += patch.ops_applied;
            report.ops_skipped_no_match += patch.ops_skipped_no_match;
            report.ops_skipped_unsupported += patch.ops_skipped_unsupported;
            any_applied |= patch.ops_applied > 0;
            report.patch_warnings.extend(
                patch
                    .warnings
                    .into_iter()
                    .map(|warning| format!("XMLPATCH {}: {warning}", org_path.display())),
            );
        }
        if any_applied {
            fs::write(org_path, base_doc.to_bytes()).map_err(|error| io_error(org_path, error))?;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_match_autoit_semantics() {
        assert_eq!(sorter(true), "_");
        assert_eq!(sorter(false), "");
        assert_eq!(autoit_int(" 42x"), 42);
        assert_eq!(normalize_guid_key(" 024116 "), "24116");
        assert_eq!(normalize_guid_key("0"), "0");
        assert!(contains_ci("BuildMenuList", "buildmenu"));
        assert!(guids_equal("00123", "123"));
        assert!(!guids_equal("123", "1234"));
    }

    #[test]
    fn mod_name_guid_returns_name_without_extension() {
        let parsed = mod_name_guid("1010318 [Baumwollweberei].xml").unwrap();
        assert_eq!(parsed.guid, "1010318");
        assert_eq!(parsed.name, "Baumwollweberei");
        assert_eq!(
            mod_name_guid("7 [NoExtension]").unwrap().name,
            "NoExtension"
        );
        assert!(mod_name_guid("no separator.xml").is_none());
        assert!(mod_name_guid("1 [A [B]].xml").is_none());
    }

    #[test]
    fn tag_parser_counts_lines_like_file_read_to_array() {
        let tag = parse_mod_tag(b"Trigger\r\n");
        assert_eq!(tag.line_count, 1);
        assert_eq!(tag.first_line, "Trigger");
        assert_eq!(tag.content_type, "");
        let tag = parse_mod_tag(b"[ModTool]\r\nProduct\r\n\r\nGUIDs used:\r\n2000000001\r\n");
        assert_eq!(tag.line_count, 5);
        assert_eq!(tag.first_line, "[ModTool]");
        assert_eq!(tag.content_type, "Product");
        let tag = parse_mod_tag(b"Bonus-Mod\nSetting\n");
        assert_eq!(tag.first_line, "Bonus-Mod");
        assert_eq!(tag.content_type, "Setting");
    }
}
