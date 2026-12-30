//! AutoIt icon library, object-scan and DDS→PNG icon backend port.
//!
//! Source file: `_research/autoit/AssetEditor.decoded.au3` (5.5; the 5.55
//! delta does not touch any function in this module). Line ranges below refer
//! to that file. Pure Rust: no `texconv.exe`, no AutoIt, no Win32 image lists.
//!
//! | AutoIt function / global | Lines | Rust entry point |
//! |---|---|---|
//! | `SCANOBJECTIO` | 44783–44853 | [`scan_object_io`], [`IconScanLayout`], [`IconScanReport`] |
//! | `ADDICON` | 60678–60687 | [`IconLibrary::add_icon`], [`IconLibrary::remove_icon`] |
//! | `ICONFORID` | 44885–44891 | [`IconLibrary::icon_for_id`], [`IconLibrary::icon_path`] |
//! | `GENICONLIB` | 43150–43177 | [`generate_icon_library`], [`generate_icon_library_with_progress`], [`IconLibraryProgressFn`], [`IconCategory`], [`IconLibraryReport`] |
//! | `MODGETTEMPLATE` / `FILEFULLNAME` | 66930–66939 / 69726–69732 | [`mod_get_template`], [`AssetLookups`] |
//! | `ICONCOPY` | 74711–74724 | [`icon_copy`], [`IconCopyMode`], [`IconCopyReport`] |
//! | `TOPNG` | 74725–74746 | [`topng`], [`PngConversion`] (pure-Rust DDS decode) |
//! | `_GDIBLENDIMAGESGETBITMAP` (resize back/icon, draw front over back) | 43666–43681 | [`blend_icon_rgba`], [`blend_icon_over_base_files`] (pure-Rust RGBA blend; GUI wrapper in `native.rs`/`icon_ui.rs`) |
//! | `_GDIBLENDIMAGES` / `ADDTOIMAGELIST` / `_CREATEIMAGELIST` | 43695–43699 / 43185–43200 / 43201–43254 | blend helper here; Win32 image-list plumbing in `crates/modtool-gui/src/native.rs` (`listview_enable_icon_images`, `listview_add_item_icon_rgba`, `listview_set_item_icon_index`) |
//! | `$__TEMPLATES_*` arrays | 38229–38234 | [`TEMPLATES_PRODUCTS`], [`TEMPLATES_FARMS`], [`TEMPLATES_FACTORIES`], [`TEMPLATES_ITEMS`], [`TEMPLATES_VEHICLES`], [`TEMPLATES_PUBLIC`], [`icon_category`] |
//! | `DICTREPLACE` / `DICTAPPENDITEM` | 38189–38212 | [`IconLibrary::replace_region`], [`IconLibrary::replace_inputs`], [`IconLibrary::append_output`], [`IconLibrary::add_free_area_type`] |
//! | cache bootstrap (`$ODICTREGIONS`, `$ODICTINPUTS`, `$ODICTOUTPUTS`, `$ODICTICONS`, `$ARRFREEAREATYPES`, 44356–44515) | 44356–44515 | [`IconLibrary::load_modtool_caches`] |
//!
//! `TEXTFORID` and `GT`/`GUI_TRANSLATE` used by `GENICONLIB` are reused from
//! [`crate::translation`] through [`AssetLookups`] (the trait
//! [`IconLibraryLookups`] allows any other provider).
//!
//! # Data model
//!
//! * [`IconLibrary`] is the non-GUI state behind the AutoIt globals
//!   `$ODICTICONS`, `$ODICTREGIONS`, `$ODICTINPUTS`, `$ODICTOUTPUTS` and
//!   `$ARRFREEAREATYPES`: an insertion-ordered GUID→icon-path dictionary plus
//!   the region, factory input, factory output and free-area-type dictionaries
//!   filled by `SCANOBJECTIO` and the caches.
//! * [`scan_object_io`] reads `<EditorFiles>/<folder>/xml.list` (or lists the
//!   folder when the list is missing), falls back to
//!   `<EditorFiles>/_tAll/<entry>` for missing or empty files and fills the
//!   dictionaries exactly like the original. Note that `SCANOBJECTIO`
//!   registers the extracted `IconFilename` only for a
//!   `ModTool/ModToolProductionChain` GUID (44815–44818); an asset's own icon
//!   mapping comes from `icons.cache` / `DOREFRESH` (44559+).
//! * [`generate_icon_library_with_progress`] copies icons into
//!   `<out>/<translated category>/<GUID> [<name>].png` and reports `(processed,
//!   total)` progress at the source cadence (initial `0`, every 100 dictionary
//!   keys, final `total`); [`generate_icon_library`] is the same run with a
//!   no-op callback.
//! * [`icon_copy`] / [`topng`] replace the `texconv.exe` icon conversion with
//!   [`modtool_formats::dds::decode_dds_png`].
//!
//! # Deliberate deviations (original defects fixed / safety)
//!
//! 1. **No external process.** `TOPNG` ran `bin\texconv.exe -y -ft png -o
//!    <dir> <file>` and then renamed the produced `*.PNG` files; the port
//!    decodes the DDS in-process with `decode_dds_png(bytes, 0)` and writes the
//!    final lower-case `.png` directly. The `_0.PNG`→`.png` (`$RENAME = 1`)
//!    versus lowercase-only (`$RENAME = 0`) naming rules of `TOPNG` are
//!    preserved ([`PngConversion::destination`]); the intermediate `.pang`
//!    two-step rename and the global `*.PNG` directory sweep are not needed.
//!    Wildcard patterns (`icon_chocolate*.dds`) are resolved by this module
//!    (sorted, files only) instead of by `texconv`.
//! 2. **Empty template misclassification.** `$__TEMPLATES_*` arrays are 64
//!    slots with trailing `""` entries; `_ARRAYSEARCH` therefore matched an
//!    empty template and `GENICONLIB` copied such icons into `Products`
//!    (the first `If` branch). The Rust template lists contain only real
//!    names, so missing/empty templates are skipped and reported.
//! 3. **`xml.list` path traversal.** `SCANOBJECTIO` concatenated each line of
//!    `xml.list` onto the folder path. Entries are now validated as single
//!    portable file names ([`modtool_core::SafeRelativePath`]); a line such as
//!    `..\..\secret.xml` is rejected and counted in
//!    [`IconScanReport::rejected_entries`].
//! 4. **`IconFilename` traversal.** `$APPGFX & $ICON[1]` is built from a
//!    validated relative path under `modgraphics`; absolute paths, `..`
//!    segments, drive letters and reserved names never escape the icon root
//!    (such icons are treated as missing, which also removes a stale
//!    production-chain mapping, see 5).
//! 5. **Production-chain `ADDICON` without an icon.** The original removed an
//!    existing mapping and then failed `FileExists(0)`; the port keeps that
//!    remove-then-add behaviour ([`IconLibrary::add_icon`] returns `false`
//!    when the file does not exist).
//! 6. **Trailing-whitespace keys.** GUID/template/region/icon values read from
//!    XML are trimmed; `_XMLGETVALUE` returned raw text nodes, so indented
//!    `<GUID>\n  123\n</GUID>` produced keys with whitespace. Normal assets
//!    are unaffected.
//! 7. **Case-insensitive paths.** The Windows-only code mixed `_tFactoriesMods`
//!    and `_tFactoriesMODs` and `xml.List`/`xml.list`; the port resolves folder
//!    and `xml.list` names case-insensitively on every platform.
//! 8. **GENICONLIB file names.** Display names and GUIDs are sanitised to a
//!    single safe path component (Windows-forbidden characters replaced with
//!    `_`); the original used `TEXTFORID` verbatim, so a name containing `/`
//!    or `:` could fail `FileCopy` or create sub-paths. Names that were legal
//!    before are unchanged. DDS icon sources are converted to PNG instead of
//!    copying DDS bytes into a `.png` file. Category directories are created
//!    explicitly (the original relied on `FileCopy` flag `8`).
//! 9. **`DICTAPPENDITEM` substring test.** `StringInStr($DICT.Item($KEY),
//!    $ITEM)` suppressed or duplicated GUIDs whose digits are substrings of
//!    another GUID; [`IconLibrary::append_output`] compares whole
//!    `;`-delimited tokens.
//! 10. **Tolerant XML + case-insensitive template search.** Documents are
//!     parsed with the tolerant DOM; `_ARRAYSEARCH` used AutoIt's
//!     case-insensitive default, so template classification is ASCII
//!     case-insensitive as well. XPath expressions are evaluated by small
//!     direct DOM walkers (see the private helpers); `//Standard[1]/GUID` is
//!     the first `Standard` that has a `GUID` child and the factory input
//!     query collects the same document-order values.
//! 11. **Templated icon source lookup in `GENICONLIB`.** `MODGETTEMPLATE`
//!     scans `_tAll` sorted for `<id> *.xml` (original `FileFindFirstFile`
//!     order is file-system dependent); a missing Template element and an
//!     empty one both skip the icon.
//! 12. **No message boxes; progress via callback.** `$VERBOSE` and `MsgBox` in
//!     `ADDICON` (`$VB`) are GUI concerns; the data functions return reports
//!     instead. `GENICONLIB`'s `_PROGRESSSET` percentages (43156, 43175) are
//!     exposed as `(processed, total)` through
//!     [`generate_icon_library_with_progress`]'s callback; the F38 window
//!     itself is owned by `crates/modtool-gui/src/icon_ui.rs`. The callback
//!     fires at the source cadence: `(0, total)` before the first key, then
//!     `(count, total)` at the start of every 100th dictionary key
//!     (`$COUNT = 100, 200, …`; `$COUNT += 1` happens before the skip checks,
//!     so skipped keys still count), and finally `(total, total)` for
//!     `_PROGRESSSET(100)`. An empty dictionary emits only the final `(0, 0)`.
//!     Percent values are integers (the GUI computes `processed * 100 /
//!     total`), while AutoIt passed a floating-point percentage.
//! 13. **Pure-Rust icon blend (`_GDIBLENDIMAGESGETBITMAP`, 43666–43681).**
//!     Because `modtool-features` has no `image` dependency, the blend lives
//!     on raw RGBA8 buffers here: [`blend_icon_rgba`] resizes base and icon to
//!     `out_width×out_height` with a channel-wise Catmull-Rom bicubic kernel
//!     (the GDI+ `$GDIP_INTERPOLATIONMODE_HIGHQUALITYBICUBIC` default the
//!     source's `_GDIPLUS_IMAGERESIZE` uses) and composites the icon over the
//!     base with straight-alpha SourceOver (opaque result whenever the base is
//!     opaque, like `res/icon_empty.bmp`). [`blend_icon_over_base_files`]
//!     reads the base/icon files: DDS is decoded through
//!     [`modtool_formats::dds::decode_dds_rgba`], BMP is decoded locally
//!     (BI_RGB 8/24/32-bit, bottom-up or top-down) and PNG through a local
//!     pure-Rust decoder (8-bit non-interlaced colour types 0/2/3/4/6 with
//!     `PLTE`/`tRNS`). Unsupported PNG variants (16-bit, interlaced, other
//!     bit depths), compressed BMP and missing/undecodable files return
//!     [`IconLibraryError::Image`] / [`IconLibraryError::Io`] /
//!     [`IconLibraryError::Dds`]; callers fall back to the base/empty icon.
//!     Sizes above 8192 px or mismatched buffer lengths are rejected (`None`).
//!
//! # GUI-only functions left to `crates/modtool-gui`
//!
//! * `ADDTOIMAGELIST` (43185–43200), `_CREATEIMAGELIST` (43201–43254) and
//!   `CREATEIMAGELIST` (43256–43271): Win32 image-list/thread state
//!   (`$G_LVICONLIST`, `$ODICTICONLIST`, `$TTHREAD`, GDI+ blending). The data
//!   operations they call (`ADDICON`, `ICONFORID`, `$ODICTICONS`) are exposed
//!   by [`IconLibrary`]; [`blend_icon_over_base_files`] produces the
//!   `icon_empty.bmp` + per-GUID icon RGBA blend, and
//!   `crates/modtool-gui/src/native.rs` provides the Win32 image-list
//!   plumbing (`listview_enable_icon_images`, `listview_add_item_icon_rgba`,
//!   `listview_set_item_icon_rgba`, `listview_set_item_icon_index`). GUI
//!   consumers wired to these calls include `quickload.rs` (`UPDATELVICONS`
//!   `$QPICKLIST1` rows at the legacy 32×32 size), `modman_ui.rs` and
//!   `guid_ui.rs` (MOD Manager/Composer and GUID Manager rows via a shared
//!   `GuidIconPainter` at the lists' 16×16 size) and `icon_ui.rs`; other
//!   picker lists (Item/Product pickers, warehouse grid, icon chooser) are
//!   separate GUI consumers.
//! * `ICONCHOOSERDRAW` (58268–58296), `ICUPDATEARR` (58297–58302),
//!   `ICONCHOOSERLOOP` (58303–58344) and `CREATEICONCHOOSERGUI`
//!   (58345–58450): icon-chooser dialog, button grid and folder browsing.
//! * `IMPORTOBJECT` (49386+), `IMPORTIMAGE` (43415+) preview/bitmap helpers,
//!   the `_PROGRESSON`/`_PROGRESSSET`/`_PROGRESSOFF` F38 overlay (the callback
//!   from [`generate_icon_library_with_progress`] is driven by
//!   `crates/modtool-gui/src/icon_ui.rs`) and `SHOWINFOMSG` feedback.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use modtool_anno::progress::parallel;
use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::path::SafeRelativePath;
use modtool_formats::dds::{DdsError, decode_dds_png};
use thiserror::Error;

use crate::modmanager::CompatibilityList;
use crate::translation::{GameTextDictionary, GuiTranslations};

// ---------------------------------------------------------------------------
// Template category tables (38229–38234)
// ---------------------------------------------------------------------------

/// `$__TEMPLATES_PRODUCTS` (38229), trailing empty slot omitted.
pub const TEMPLATES_PRODUCTS: &[&str] = &["Product"];

/// `$__TEMPLATES_FARMS` (38230), trailing empty slots omitted.
pub const TEMPLATES_FARMS: &[&str] = &[
    "FarmBuilding",
    "FreeAreaBuilding",
    "HeavyFreeAreaBuilding",
    "FreeAreaRecipeBuilding",
    "FarmBuilding_Arctic",
    "HeavyFreeAreaBuilding_Arctic",
    "FreeAreaBuilding_Arctic",
];

/// `$__TEMPLATES_FACTORIES` (38231), trailing empty slots omitted.
pub const TEMPLATES_FACTORIES: &[&str] = &[
    "FactoryBuilding7",
    "FactoryBuilding7_Arctic",
    "HeavyFactoryBuilding",
    "SlotFactoryBuilding7",
    "SlotFactoryBuilding7_Arctic",
    "FactoryBuilding7_BuildPermit",
    "PostBoxBuildingWithDepot",
];

/// `$__TEMPLATES_ITEMS` (38232), trailing empty slots omitted.
pub const TEMPLATES_ITEMS: &[&str] = &[
    "GuildhouseItem",
    "HarborOfficeItem",
    "ShipSpecialist",
    "TownhallItem",
    "VehicleItem",
    "CultureItem",
    "QuestItem",
    "ItemSpecialAction",
    "CultureBuff",
    "GuildhouseBuff",
    "VehicleBuff",
    "TownhallBuff",
    "HarbourOfficeBuff",
];

/// `$__TEMPLATES_VEHICLES` (38233), trailing empty slots omitted.
pub const TEMPLATES_VEHICLES: &[&str] = &[
    "AirShip",
    "DivingBellShip",
    "TradeShip",
    "TradeShipPermit",
    "WarShip",
    "EventTradeShip",
];

/// `$__TEMPLATES_PUBLIC` (38234), trailing empty slots omitted.
pub const TEMPLATES_PUBLIC: &[&str] = &[
    "PowerplantBuilding",
    "PublicServiceBuilding",
    "PublicServiceBuildingWithBus",
    "CityInstitutionBuilding",
    "CityInstitutionBuilding_Africa",
    "CultureBuilding",
    "HarborDepot",
    "HarborWarehouseStrategic",
    "HarborLandingStage7",
    "HarborLandingStage7_BuildPermit",
    "DocklandStorageModule",
    "HarborWarehouse7",
    "Warehouse",
    "HarborOffice",
    "Guildhouse",
    "Heater_Arctic",
    "Market",
    "Shipyard",
    "Monument_with_Shipyard",
    "ResearchCenter",
    "Docklands",
    "WorkforceConnector",
    "IrrigationPropagationSource",
];

/// Folder categories used by `GENICONLIB` (43161–43173), in branch order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconCategory {
    /// `$__TEMPLATES_PRODUCTS` → `GT("Products")`.
    Products,
    /// `$__TEMPLATES_FARMS` → `GT("Farms")`.
    Farms,
    /// `$__TEMPLATES_FACTORIES` → `GT("Factories")`.
    Factories,
    /// `$__TEMPLATES_ITEMS` → `GT("Items")`.
    Items,
    /// `$__TEMPLATES_VEHICLES` → `GT("Vehicles")`.
    Vehicles,
    /// `$__TEMPLATES_PUBLIC` → `GT("Public")`.
    Public,
}

impl IconCategory {
    /// All categories in `GENICONLIB` branch order.
    pub const ALL: [IconCategory; 6] = [
        IconCategory::Products,
        IconCategory::Farms,
        IconCategory::Factories,
        IconCategory::Items,
        IconCategory::Vehicles,
        IconCategory::Public,
    ];

    /// English translation key passed to `GT` (43162–43172).
    pub const fn translation_key(self) -> &'static str {
        match self {
            IconCategory::Products => "Products",
            IconCategory::Farms => "Farms",
            IconCategory::Factories => "Factories",
            IconCategory::Items => "Items",
            IconCategory::Vehicles => "Vehicles",
            IconCategory::Public => "Public",
        }
    }

    /// Templates belonging to this category (`$__TEMPLATES_*` array).
    pub const fn templates(self) -> &'static [&'static str] {
        match self {
            IconCategory::Products => TEMPLATES_PRODUCTS,
            IconCategory::Farms => TEMPLATES_FARMS,
            IconCategory::Factories => TEMPLATES_FACTORIES,
            IconCategory::Items => TEMPLATES_ITEMS,
            IconCategory::Vehicles => TEMPLATES_VEHICLES,
            IconCategory::Public => TEMPLATES_PUBLIC,
        }
    }
}

/// Case-insensitive `_ARRAYSEARCH($__TEMPLATES_*, $TEMPLATE)` in `GENICONLIB`
/// branch order (43161–43173).
///
/// The AutoIt default of `_ArraySearch` is case-insensitive; an empty
/// template is not classified (deviation 2).
pub fn icon_category(template: &str) -> Option<IconCategory> {
    if template.is_empty() {
        return None;
    }
    IconCategory::ALL.into_iter().find(|category| {
        category
            .templates()
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(template))
    })
}

// ---------------------------------------------------------------------------
// Errors and small helpers
// ---------------------------------------------------------------------------

/// Errors from the icon library backend.
#[derive(Debug, Error)]
pub enum IconLibraryError {
    /// A folder name, list entry or path component is not a safe single name.
    #[error("invalid icon/scan path component: {0:?}")]
    InvalidName(String),
    /// I/O failure with the affected path.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path involved.
        path: PathBuf,
        /// OS error.
        source: io::Error,
    },
    /// DDS decoding failed while replacing `texconv`.
    #[error("cannot decode DDS {path}: {source}")]
    Dds {
        /// DDS file that failed.
        path: PathBuf,
        /// Decoder error.
        source: DdsError,
    },
    /// A BMP/PNG icon blend input could not be decoded (or output dimensions
    /// were invalid for `_GDIBLENDIMAGESGETBITMAP`).
    #[error("cannot decode image {path}: {message}")]
    Image {
        /// Image file that failed (or the base file for invalid blend sizes).
        path: PathBuf,
        /// Decoder/blend error message.
        message: String,
    },
}

fn io_error(path: &Path, source: io::Error) -> IconLibraryError {
    IconLibraryError::Io {
        path: path.to_path_buf(),
        source,
    }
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

/// Replace every ASCII case-insensitive occurrence (AutoIt `StringReplace`
/// default is case-insensitive). Non-ASCII bytes are preserved.
fn replace_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_owned();
    }
    let lower_haystack = haystack.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut result = String::with_capacity(haystack.len());
    let mut start = 0;
    while let Some(position) = lower_haystack[start..].find(&lower_needle) {
        let absolute = start + position;
        result.push_str(&haystack[start..absolute]);
        result.push_str(replacement);
        start = absolute + needle.len();
    }
    result.push_str(&haystack[start..]);
    result
}

/// AutoIt `Int()`-style integer conversion: leading whitespace, optional sign
/// and leading ASCII digits (no digits → `0`).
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

fn is_windows_reserved_stem(stem: &str) -> bool {
    let upper = stem.trim_end_matches([' ', '.']).to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit()
            && upper.as_bytes()[3] != b'0')
}

/// Make a single path component safe for Windows and POSIX file systems.
///
/// Windows-forbidden characters (`< > : " / \ | ? *`) and control characters
/// become `_`, trailing dots/spaces are trimmed, `.`/`..` and reserved device
/// names are prefixed with `_`, and an empty result becomes `_`. Ordinary
/// names (including German umlauts, spaces, brackets and parentheses) are
/// returned unchanged.
pub fn sanitize_component(raw: &str) -> String {
    let mut cleaned: String = raw
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\'
                )
            {
                '_'
            } else {
                character
            }
        })
        .collect();
    while cleaned.ends_with(' ') || cleaned.ends_with('.') {
        cleaned.pop();
    }
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return "_".to_owned();
    }
    let stem = cleaned.split('.').next().unwrap_or("").trim_end();
    if is_windows_reserved_stem(stem) {
        cleaned.insert(0, '_');
    }
    cleaned
}

/// Validate that `name` is a single portable file name (no separators, drive
/// letters, `..`, wildcards, control characters, trailing dot/space or Windows
/// reserved device names).
fn validate_file_component(name: &str) -> Result<(), IconLibraryError> {
    let parsed = SafeRelativePath::parse(name)
        .map_err(|_| IconLibraryError::InvalidName(name.to_owned()))?;
    if parsed.components().len() != 1 || parsed.components()[0] != name {
        return Err(IconLibraryError::InvalidName(name.to_owned()));
    }
    if name.contains('*') {
        return Err(IconLibraryError::InvalidName(name.to_owned()));
    }
    Ok(())
}

/// Resolve `name` directly under `parent`; if it does not exist, look for an
/// ASCII case-insensitive match (source code mixes `xml.List`/`xml.list` and
/// `_tFactoriesMods`/`_tFactoriesMODs`, which only worked on Windows).
fn resolve_child_ci(parent: &Path, name: &str) -> Option<PathBuf> {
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

// ---------------------------------------------------------------------------
// Ordered dictionary (Scripting.Dictionary semantics)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct OrderedMap<V> {
    entries: Vec<(String, V)>,
    index: HashMap<String, usize>,
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<V> OrderedMap<V> {
    fn len(&self) -> usize {
        self.entries.len()
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn get(&self, key: &str) -> Option<&V> {
        self.index
            .get(key)
            .map(|&position| &self.entries[position].1)
    }

    fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    /// `DICTREPLACE`: remove an existing key (`Remove`) and append (`Add`).
    fn replace(&mut self, key: &str, value: V) {
        if let Some(position) = self.index.remove(key) {
            self.entries.remove(position);
            for (offset, entry) in self.entries.iter().enumerate().skip(position) {
                self.index.insert(entry.0.clone(), offset);
            }
        }
        let position = self.entries.len();
        self.entries.push((key.to_owned(), value));
        self.index.insert(key.to_owned(), position);
    }

    /// `DICTADD`: insert only when the key is absent.
    fn insert_if_absent(&mut self, key: &str, value: V) -> bool {
        if self.index.contains_key(key) {
            return false;
        }
        self.replace(key, value);
        true
    }

    fn remove(&mut self, key: &str) -> Option<V> {
        let position = self.index.remove(key)?;
        let (_, value) = self.entries.remove(position);
        for (offset, entry) in self.entries.iter().enumerate().skip(position) {
            self.index.insert(entry.0.clone(), offset);
        }
        Some(value)
    }

    fn iter(&self) -> impl Iterator<Item = (&str, &V)> {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value))
    }
}

// ---------------------------------------------------------------------------
// IconLibrary (ADDICON, ICONFORID, SCANOBJECTIO state)
// ---------------------------------------------------------------------------

/// Outcome of an internal `ADDICON` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IconAddOutcome {
    /// Mapping present after the call (new or replaced).
    Added,
    /// Existing mapping removed because the icon file does not exist.
    Removed,
    /// No mapping existed and none was added.
    Unchanged,
}

/// Non-GUI icon state: `$ODICTICONS`, `$ODICTREGIONS`, `$ODICTINPUTS`,
/// `$ODICTOUTPUTS` and `$ARRFREEAREATYPES`.
///
/// All dictionaries preserve insertion order with `Scripting.Dictionary`
/// semantics (`DICTREPLACE` moves a replaced key to the end; `ADDICON`
/// removes then adds). Iteration order is deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconLibrary {
    // Shared, so that every window can hold a copy.
    icons: Arc<OrderedMap<PathBuf>>,
    regions: Arc<OrderedMap<String>>,
    inputs: Arc<OrderedMap<String>>,
    outputs: Arc<OrderedMap<String>>,
    rarities: Arc<OrderedMap<String>>,
    free_area_types: Vec<String>,
}

impl Default for IconLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl IconLibrary {
    /// Empty library with the initial `$ARRFREEAREATYPES = ["1", "-"]`
    /// (38884) before the cache bootstrap.
    pub fn new() -> Self {
        Self {
            icons: Arc::default(),
            regions: Arc::default(),
            inputs: Arc::default(),
            outputs: Arc::default(),
            rarities: Arc::default(),
            free_area_types: vec!["1".to_owned(), "-".to_owned()],
        }
    }

    // -- ADDICON -----------------------------------------------------------

    /// `ADDICON($ID, $ICON, $FORCE = 1, $VB = 0)` (60678–60687).
    ///
    /// Always removes an existing `$ID` entry first. The icon is added only
    /// when `icon` exists (`FileExists`); `$FORCE` was unused in the source
    /// and `$VB` only controlled a `MsgBox`. Returns `true` when the mapping
    /// is present after the call.
    pub fn add_icon(&mut self, id: &str, icon: &Path) -> bool {
        self.add_icon_option(id, Some(icon)) == IconAddOutcome::Added
    }

    fn add_icon_option(&mut self, id: &str, icon: Option<&Path>) -> IconAddOutcome {
        let icons = Arc::make_mut(&mut self.icons);
        let had_entry = icons.remove(id).is_some();
        let exists = icon
            .filter(|path| !path.as_os_str().is_empty())
            .is_some_and(Path::exists);
        if exists {
            let path = icon.expect("checked above").to_path_buf();
            icons.replace(id, path);
            IconAddOutcome::Added
        } else if had_entry {
            IconAddOutcome::Removed
        } else {
            IconAddOutcome::Unchanged
        }
    }

    /// Direct `$ODICTICONS.Remove($ID)`.
    pub fn remove_icon(&mut self, id: &str) -> Option<PathBuf> {
        Arc::make_mut(&mut self.icons).remove(id)
    }

    // -- ICONFORID ---------------------------------------------------------

    /// `ICONFORID($ITEMID)` (44885–44891): strip all whitespace from the id,
    /// return the mapped icon path, or the stripped id itself when absent.
    pub fn icon_for_id(&self, item_id: &str) -> String {
        let stripped: String = item_id
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        match self.icons.get(&stripped) {
            Some(path) => path.to_string_lossy().into_owned(),
            None => stripped,
        }
    }

    /// Raw dictionary lookup (`$ODICTICONS.Exists` / `DICTITEM`), without
    /// whitespace stripping.
    pub fn icon_path(&self, id: &str) -> Option<&Path> {
        self.icons.get(id).map(PathBuf::as_path)
    }

    /// `$ODICTICONS.Exists($ID)`.
    pub fn contains_icon(&self, id: &str) -> bool {
        self.icons.contains_key(id)
    }

    /// Number of icon dictionary entries.
    pub fn icons_len(&self) -> usize {
        self.icons.len()
    }

    /// True when the icon dictionary is empty.
    pub fn icons_is_empty(&self) -> bool {
        self.icons.is_empty()
    }

    /// Icon entries in dictionary order (insertion order, replaced keys moved
    /// to the end).
    pub fn icons(&self) -> impl Iterator<Item = (&str, &Path)> {
        self.icons.iter().map(|(key, path)| (key, path.as_path()))
    }

    // -- region / input / output dictionaries ------------------------------

    /// `DICTREPLACE($ODICTREGIONS, $ID, $REGION)`.
    pub fn replace_region(&mut self, guid: &str, region: &str) {
        Arc::make_mut(&mut self.regions).replace(guid, region.to_owned());
    }

    /// `DICTITEM($ODICTREGIONS, $GUID)`.
    pub fn region(&self, guid: &str) -> Option<&str> {
        self.regions.get(guid).map(String::as_str)
    }

    /// Region entries in dictionary order.
    pub fn regions(&self) -> impl Iterator<Item = (&str, &str)> {
        self.regions
            .iter()
            .map(|(key, value)| (key, value.as_str()))
    }

    /// `DICTREPLACE($ODICTINPUTS, $ID, $INPUTS)` — e.g. `"1010017;000000"`.
    pub fn replace_inputs(&mut self, guid: &str, inputs: &str) {
        Arc::make_mut(&mut self.inputs).replace(guid, inputs.to_owned());
    }

    /// `DICTITEM($ODICTINPUTS, $GUID)`.
    pub fn inputs(&self, guid: &str) -> Option<&str> {
        self.inputs.get(guid).map(String::as_str)
    }

    /// Input entries in dictionary order.
    pub fn inputs_iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.inputs.iter().map(|(key, value)| (key, value.as_str()))
    }

    /// `DICTAPPENDITEM($ODICTOUTPUTS, $PRODUCT, $PRODUCER)` (38200–38213).
    ///
    /// Appends `producer` to the `;`-separated producer list of `product`
    /// unless the exact token is already present; appending moves the key to
    /// the end like `Remove` + `Add`. Fix: whole-token comparison instead of
    /// `StringInStr` (deviation 9).
    pub fn append_output(&mut self, product: &str, producer: &str) {
        let outputs = Arc::make_mut(&mut self.outputs);
        if let Some(existing) = outputs.get(product).cloned() {
            if existing.split(';').any(|token| token == producer) {
                return;
            }
            let combined = format!("{existing};{producer}");
            outputs.replace(product, combined);
        } else {
            outputs.replace(product, producer.to_owned());
        }
    }

    /// Forget what a building makes and needs, before its new version is read:
    /// `DICTDELETEITEM($ODICTOUTPUTS, $GUID)` (38211, whole GUIDs only) and
    /// `DICTREMOVE($ODICTINPUTS, $GUID)` (53679).
    pub fn remove_producer(&mut self, guid: &str) {
        let made: Vec<(String, String)> = self
            .outputs_iter()
            .filter(|(_, producers)| producers.split(';').any(|producer| producer == guid))
            .map(|(product, producers)| {
                let rest: Vec<&str> = producers
                    .split(';')
                    .filter(|entry| *entry != guid)
                    .collect();
                (product.to_owned(), rest.join(";"))
            })
            .collect();
        let outputs = Arc::make_mut(&mut self.outputs);
        for (product, rest) in made {
            if rest.is_empty() {
                outputs.remove(&product);
            } else {
                outputs.replace(&product, rest);
            }
        }
        Arc::make_mut(&mut self.inputs).remove(guid);
    }

    /// `DICTITEM($ODICTOUTPUTS, $PRODUCT)`.
    pub fn outputs(&self, product: &str) -> Option<&str> {
        self.outputs.get(product).map(String::as_str)
    }

    /// Output entries in dictionary order.
    pub fn outputs_iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.outputs
            .iter()
            .map(|(key, value)| (key, value.as_str()))
    }

    /// Rarity of an item (`$ODICTRARITYGUID`).
    pub fn rarity(&self, guid: &str) -> Option<&str> {
        self.rarities.get(guid).map(String::as_str)
    }

    /// `DICTREPLACE($ODICTRARITYGUID, $GUID, $RARITY)`.
    pub fn replace_rarity(&mut self, guid: &str, rarity: &str) {
        Arc::make_mut(&mut self.rarities).replace(guid, rarity.to_owned());
    }

    // -- free area types ---------------------------------------------------

    /// `$ARRFREEAREATYPES` values (index 0 count/sentinel excluded).
    pub fn free_area_types(&self) -> &[String] {
        &self.free_area_types
    }

    /// `_ARRAYSEARCH($ARRFREEAREATYPES, $VALUE, 1)` + `_ARRAYADD`: append the
    /// value when no case-insensitive entry exists. Returns `true` when it was
    /// appended.
    pub fn add_free_area_type(&mut self, value: &str) -> bool {
        if self
            .free_area_types
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(value))
        {
            return false;
        }
        self.free_area_types.push(value.to_owned());
        true
    }

    /// Replace the free-area-type list (used by the cache bootstrap and
    /// tests).
    pub fn set_free_area_types(&mut self, values: Vec<String>) {
        self.free_area_types = values;
    }

    // -- cache bootstrap ---------------------------------------------------

    /// Startup cache bootstrap (44356–44515):
    ///
    /// * `Temp\regions.cache` → region dictionary (`DICTADD`, first wins);
    /// * `Temp\inputs.cache` / `Temp\outputs.cache` → input/output
    ///   dictionaries, filtering out unsupported GUIDs with
    ///   `MODCHECKCOMPATIBILITY(..., 0)`; lines without `->` (the human
    ///   readable "X needs Y" lines written by `CACHEFILES`) are skipped;
    /// * `Temp\freeAreaTypes.cache` → free-area-type list when readable and
    ///   non-empty;
    /// * `Temp\icons.cache` → `ADDICON` for every `guid->path` line whose key
    ///   is a positive number (the original only checked the first two
    ///   characters with `Int(StringLeft($LINE, 2)) > 0`);
    /// * the three hard-coded chocolate placeholder icons (44499–44501) for
    ///   `2000006000`, `2000006010` and `2000006004`.
    ///
    /// Missing cache files are not errors: the original looped over an empty
    /// array. The program's windows share one copy; the files are read again
    /// only when they changed.
    pub fn load_modtool_caches(app_dir: &Path, compatibility: &CompatibilityList) -> Self {
        let temp = app_dir.join("Temp");
        let stamps = cache_stamps(&temp);
        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = shared.as_ref()
            && known.app_dir == app_dir
            && known.stamps == stamps
            && known.compatibility == *compatibility
        {
            return known.library.clone();
        }
        let library = Self::read_modtool_caches(app_dir, compatibility);
        *shared = Some(SharedCaches {
            app_dir: app_dir.to_path_buf(),
            stamps,
            compatibility: compatibility.clone(),
            library: library.clone(),
        });
        library
    }

    /// Change the dictionaries of the running program and the cache files
    /// (`CACHEFILES` 61324 writes them when the program ends).
    pub fn change_modtool_caches(
        app_dir: &Path,
        compatibility: &CompatibilityList,
        change: impl FnOnce(&mut Self),
    ) -> io::Result<()> {
        let mut library = Self::load_modtool_caches(app_dir, compatibility);
        let old = library.clone();
        change(&mut library);
        let temp = app_dir.join("Temp");
        fs::create_dir_all(&temp)?;
        let write = |name: &str, lines: String| fs::write(temp.join(name), lines);
        if library.regions != old.regions {
            write("regions.cache", cache_text(library.regions()))?;
        }
        if library.inputs != old.inputs {
            write("inputs.cache", cache_text(library.inputs_iter()))?;
        }
        if library.outputs != old.outputs {
            write("outputs.cache", cache_text(library.outputs_iter()))?;
        }
        if library.rarities != old.rarities {
            let rarities = library.rarities.iter();
            write(
                "rarity.cache",
                cache_text(rarities.map(|(id, rarity)| (id, rarity.as_str()))),
            )?;
        }
        if library.free_area_types != old.free_area_types {
            let lines = library.free_area_types.iter();
            write(
                "freeAreaTypes.cache",
                lines.map(|line| format!("{line}\r\n")).collect(),
            )?;
        }
        if library.icons != old.icons {
            let icons = library.icons();
            let icons: Vec<_> = icons
                .map(|(id, path)| (id, path.to_string_lossy()))
                .collect();
            write(
                "icons.cache",
                cache_text(icons.iter().map(|(id, path)| (*id, path.as_ref()))),
            )?;
        }
        *SHARED.lock().unwrap_or_else(PoisonError::into_inner) = Some(SharedCaches {
            app_dir: app_dir.to_path_buf(),
            stamps: cache_stamps(&temp),
            compatibility: compatibility.clone(),
            library,
        });
        Ok(())
    }

    fn read_modtool_caches(app_dir: &Path, compatibility: &CompatibilityList) -> Self {
        let temp = app_dir.join("Temp");
        let compatible = |key: &str, values: &str| {
            compatibility.is_compatible(key)
                && values
                    .split(';')
                    .all(|token| compatibility.is_compatible(token))
        };
        let read = |name: &str, accept: &dyn Fn(&str, &str) -> bool| {
            let mut map = OrderedMap::default();
            for line in read_cache_lines(&temp.join(name)) {
                if let Some((key, value)) = split_arrow(&line)
                    && accept(key, value)
                {
                    map.insert_if_absent(key, value.to_owned());
                }
            }
            Arc::new(map)
        };
        let mut library = Self {
            icons: Arc::default(),
            regions: read("regions.cache", &|_, _| true),
            inputs: read("inputs.cache", &compatible),
            outputs: read("outputs.cache", &compatible),
            // 44517-44528
            rarities: read("rarity.cache", &|key, rarity| {
                autoit_int(key) > 0 && !rarity.is_empty()
            }),
            free_area_types: read_cache_lines(&temp.join("freeAreaTypes.cache")),
        };
        if library.free_area_types.is_empty() {
            library.free_area_types = Self::new().free_area_types;
        }

        // ADDICON (60678) looks at every picture; thousands of them.
        let graphics = |name: &str| app_dir.join("modgraphics").join("data").join(name);
        let chocolate = graphics("ui/2kimages/main/3dicons/icon_chocolate.png");
        let mut entries: Vec<(String, PathBuf)> = read_cache_lines(&temp.join("icons.cache"))
            .iter()
            .filter_map(|line| split_arrow(line))
            .filter(|(key, _)| autoit_int(key) > 0)
            .map(|(key, value)| (key.to_owned(), PathBuf::from(value)))
            .collect();
        // 44499-44501
        entries.push(("2000006000".to_owned(), chocolate.clone()));
        entries.push(("2000006010".to_owned(), chocolate));
        entries.push((
            "2000006004".to_owned(),
            graphics("modgraphics/icons/icon_chocolate.png"),
        ));
        let files: Vec<&PathBuf> = {
            let mut files: Vec<&PathBuf> = entries.iter().map(|(_, file)| file).collect();
            files.sort();
            files.dedup();
            files
        };
        let exists = parallel(&files, |_| {}, |file| file.exists());
        let known: HashSet<&PathBuf> = files
            .into_iter()
            .zip(exists)
            .filter_map(|(file, exists)| exists.then_some(file))
            .collect();
        let mut icons = OrderedMap::default();
        for (id, file) in &entries {
            icons.remove(id);
            if known.contains(file) {
                icons.replace(id, file.clone());
            }
        }
        library.icons = Arc::new(icons);
        library
    }
}

/// The dictionaries as last read from or written to the cache files.
struct SharedCaches {
    app_dir: PathBuf,
    stamps: Vec<Option<(u64, SystemTime)>>,
    compatibility: CompatibilityList,
    library: IconLibrary,
}

static SHARED: Mutex<Option<SharedCaches>> = Mutex::new(None);

/// Size and time of the cache files below `temp`.
fn cache_stamps(temp: &Path) -> Vec<Option<(u64, SystemTime)>> {
    [
        "regions.cache",
        "inputs.cache",
        "outputs.cache",
        "freeAreaTypes.cache",
        "icons.cache",
        "rarity.cache",
    ]
    .iter()
    .map(|name| {
        let data = fs::metadata(temp.join(name)).ok()?;
        Some((data.len(), data.modified().ok()?))
    })
    .collect()
}

/// `DICTTOFILE` (43178)
fn cache_text<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    entries
        .map(|(key, value)| format!("{key}->{value}\r\n"))
        .collect()
}

fn read_cache_lines(path: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut text = text.into_owned();
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn split_arrow(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once("->")?;
    Some((key.trim(), value.trim()))
}

// ---------------------------------------------------------------------------
// SCANOBJECTIO (44783–44853)
// ---------------------------------------------------------------------------

/// Paths used by [`scan_object_io`]:
/// `$G_APPDIR = <app>\EditorFiles` (38900) and
/// `$APPGFX = <app>\modgraphics\` (38548).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconScanLayout {
    /// `$G_APPDIR`: `<app>/EditorFiles`.
    pub editor_files: PathBuf,
    /// `$APPGFX`: `<app>/modgraphics`.
    pub modgraphics: PathBuf,
}

impl IconScanLayout {
    /// Layout rooted at the ModTool directory (`@ScriptDir`).
    pub fn from_app_dir(app_dir: &Path) -> Self {
        Self {
            editor_files: app_dir.join("EditorFiles"),
            modgraphics: app_dir.join("modgraphics"),
        }
    }
}

/// Where `SCANOBJECTIO` obtained its entry list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanListSource {
    /// `<EditorFiles>/<folder>/xml.list` was read.
    XmlList(PathBuf),
    /// No `xml.list`: `_FILELISTTOARRAY(folder, "*", $FLTA_FILES)`.
    Directory,
}

/// Result of [`scan_object_io`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IconScanReport {
    /// Folder name passed to `SCANOBJECTIO`.
    pub folder: String,
    /// Entry list source; `None` when the folder does not exist.
    pub source: Option<ScanListSource>,
    /// Number of entries in `xml.list` / the directory listing.
    pub entries: usize,
    /// Entries whose XML opened and contained a template and numeric GUID.
    pub scanned: usize,
    /// `xml.list` lines rejected as unsafe file names (deviation 3).
    pub rejected_entries: usize,
    /// Entries skipped because neither the folder file nor the `_tAll`
    /// fallback could be opened as XML.
    pub xml_open_failures: usize,
    /// Entries skipped because `//ModOp[1]/Asset/Template` was missing.
    pub skipped_without_template: usize,
    /// Entries skipped because `Int($ID) = 0`.
    pub skipped_without_guid: usize,
    /// Production-chain icon mappings added (`ADDICON`).
    pub production_chain_icons: usize,
    /// Region dictionary updates.
    pub regions_updated: usize,
    /// Input dictionary updates.
    pub inputs_updated: usize,
    /// Output dictionary updates.
    pub outputs_updated: usize,
    /// Free-area types appended.
    pub free_area_types_added: usize,
}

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

fn first_modop(doc: &Document) -> Option<NodeId> {
    elements_including_root(doc, "ModOp").next()
}

fn query_modop_asset_path(doc: &Document, path: &[&str]) -> Option<String> {
    let modop = first_modop(doc)?;
    let asset = doc.child(modop, "Asset")?;
    let target = doc.find_path(asset, path)?;
    Some(trimmed_text(doc, target))
}

fn query_icon_filename(doc: &Document) -> Option<String> {
    for modop in elements_including_root(doc, "ModOp") {
        let Some(asset) = doc.child(modop, "Asset") else {
            continue;
        };
        let Some(node) = doc.find_path(asset, &["Values", "Standard", "IconFilename"]) else {
            continue;
        };
        return Some(trimmed_text(doc, node));
    }
    None
}

fn query_first_standard_guid(doc: &Document) -> Option<String> {
    for standard in elements_including_root(doc, "Standard") {
        if let Some(guid) = doc.child(standard, "GUID") {
            return Some(trimmed_text(doc, guid));
        }
    }
    None
}

fn query_production_chain(doc: &Document) -> Option<String> {
    for modtool in elements_including_root(doc, "ModTool") {
        if let Some(chain) = doc.child(modtool, "ModToolProductionChain") {
            return Some(trimmed_text(doc, chain));
        }
    }
    None
}

fn query_free_area_type(doc: &Document) -> Option<String> {
    for node in elements_including_root(doc, "FreeAreaType") {
        let parent_is_productivity = doc
            .parent(node)
            .and_then(|parent| doc.name(parent))
            .is_some_and(|name| name == "FreeAreaProductivity");
        if parent_is_productivity {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// `//Values[1]/<inner>/<leaf>`: first `Values` element that has the direct
/// child path `inner/leaf`.
fn query_values_path(doc: &Document, path: &[&str]) -> Option<String> {
    for values in elements_including_root(doc, "Values") {
        if let Some(node) = doc.find_path(values, path) {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// `//FactoryBase/FactoryInputs/Item/Product` — all matching values in
/// document order.
fn query_factory_inputs(doc: &Document) -> Vec<String> {
    let mut values = Vec::new();
    for base in elements_including_root(doc, "FactoryBase") {
        for inputs in doc.children_named(base, "FactoryInputs") {
            for item in doc.children_named(inputs, "Item") {
                for product in doc.children_named(item, "Product") {
                    values.push(trimmed_text(doc, product));
                }
            }
        }
    }
    values
}

/// `//FactoryBase/FactoryOutputs/Item[1]/Product` — first matching value.
fn query_factory_output(doc: &Document) -> Option<String> {
    for base in elements_including_root(doc, "FactoryBase") {
        for outputs in doc.children_named(base, "FactoryOutputs") {
            let Some(item) = doc.child(outputs, "Item") else {
                continue;
            };
            if let Some(product) = doc.child(item, "Product") {
                return Some(trimmed_text(doc, product));
            }
        }
    }
    None
}

/// Parse a file into a tolerant DOM; `None` when unreadable, empty, not
/// parseable or without a root element (MSXML `_XMLFILEOPEN(...) = -1`).
fn parse_xml_file(path: &Path) -> Option<Document> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() == 0 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let doc = Document::parse_bytes(&bytes).ok()?;
    doc.root_element()?;
    Some(doc)
}

/// `SCANOBJECTIO($FOLDER_NAME, $VERBOSE = 0)` (44783–44853).
///
/// * Reads `<editor_files>/<folder>/xml.list` when present, else lists the
///   files of `<editor_files>/<folder>` (sorted).
/// * For each entry uses the file in the folder when it exists and is
///   non-empty, otherwise `<editor_files>/_tAll/<entry>`.
/// * Extracts `ModOp/Asset/Values/Standard/IconFilename` (prefixed with
///   `modgraphics`), `ModOp[1]/Asset/Template`, `Standard[1]/GUID`,
///   `ModTool/ModToolProductionChain` (adds the production-chain GUID with the
///   same icon), `FreeAreaProductivity/FreeAreaType`,
///   `Values[1]/Building/AssociatedRegions`, `Values[1]/Product/AssociatedRegion`,
///   `FactoryBase/FactoryInputs/Item/Product` (one input → `X;000000`, two →
///   `X;Y`, only when all inputs pass compatibility) and
///   `FactoryBase/FactoryOutputs/Item[1]/Product` (producer appended to the
///   product's output list, skipping IDs `124739`, `124737`, `124738` and
///   unsupported GUIDs).
/// * `folder_name` must be a single safe path component
///   ([`IconLibraryError::InvalidName`]); missing folders return an empty
///   report.
pub fn scan_object_io(
    library: &mut IconLibrary,
    layout: &IconScanLayout,
    folder_name: &str,
    compatibility: &CompatibilityList,
) -> Result<IconScanReport, IconLibraryError> {
    validate_file_component(folder_name)?;
    let mut report = IconScanReport {
        folder: folder_name.to_owned(),
        ..IconScanReport::default()
    };

    let Some(folder_dir) = resolve_child_ci(&layout.editor_files, folder_name) else {
        return Ok(report);
    };
    if !folder_dir.is_dir() {
        return Ok(report);
    }

    let entries: Vec<String> =
        match resolve_child_ci(&folder_dir, "xml.list").filter(|path| path.is_file()) {
            Some(list_path) => {
                report.source = Some(ScanListSource::XmlList(list_path.clone()));
                let bytes = fs::read(&list_path).map_err(|source| io_error(&list_path, source))?;
                let text = String::from_utf8_lossy(&bytes);
                let mut text = text.into_owned();
                if text.starts_with('\u{feff}') {
                    text.remove(0);
                }
                text.lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect()
            }
            None => {
                report.source = Some(ScanListSource::Directory);
                let mut names: Vec<String> = fs::read_dir(&folder_dir)
                    .map_err(|source| io_error(&folder_dir, source))?
                    .filter_map(Result::ok)
                    .filter(|entry| {
                        entry
                            .file_type()
                            .map(|kind| kind.is_file())
                            .unwrap_or(false)
                    })
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                names
            }
        };
    report.entries = entries.len();

    let fallback_dir = resolve_child_ci(&layout.editor_files, "_tAll")
        .unwrap_or_else(|| layout.editor_files.join("_tAll"));

    for entry in entries {
        if validate_file_component(&entry).is_err() {
            report.rejected_entries += 1;
            continue;
        }
        let direct = folder_dir.join(&entry);
        let fallback = fallback_dir.join(&entry);
        let fname = if direct.is_file() && fs::metadata(&direct).map(|m| m.len()).unwrap_or(0) > 0 {
            direct
        } else {
            fallback
        };
        match parse_xml_file(&fname) {
            Some(doc) => scan_object(
                library,
                &layout.modgraphics,
                &doc,
                compatibility,
                &mut report,
            ),
            None => report.xml_open_failures += 1,
        }
    }

    Ok(report)
}

/// A saved object (53677-53726, 56207-56214): its new picture, region, inputs
/// and outputs replace the old ones. `file` is its file in `EditorFiles`.
pub fn object_saved(
    library: &mut IconLibrary,
    modgraphics: &Path,
    file: &Path,
    compatibility: &CompatibilityList,
) {
    let Some(doc) = parse_xml_file(file) else {
        return;
    };
    let guid = query_first_standard_guid(&doc).unwrap_or_default();
    if autoit_int(&guid) == 0 {
        return;
    }
    library.remove_producer(&guid);
    let template = query_modop_asset_path(&doc, &["Template"]).unwrap_or_default();
    if icon_category(&template) == Some(IconCategory::Items) {
        let rarity = query_values_path(&doc, &["Item", "Rarity"]);
        let rarity = rarity.filter(|rarity| !rarity.is_empty());
        library.replace_rarity(&guid, rarity.as_deref().unwrap_or("Common"));
    }
    scan_object(
        library,
        modgraphics,
        &doc,
        compatibility,
        &mut IconScanReport::default(),
    );
    // ADDTOIMAGELIST (43185)
    if let Some(icon) = query_icon_filename(&doc)
        .and_then(|raw| SafeRelativePath::parse(&raw).ok())
        .map(|relative| modgraphics.join(relative.as_path()))
    {
        library.add_icon(&guid, &icon);
    }
}

/// One object of [`scan_object_io`].
fn scan_object(
    library: &mut IconLibrary,
    modgraphics: &Path,
    doc: &Document,
    compatibility: &CompatibilityList,
    report: &mut IconScanReport,
) {
    let icon_path: Option<PathBuf> = query_icon_filename(doc).and_then(|raw| {
        let relative = SafeRelativePath::parse(&raw).ok()?;
        Some(modgraphics.join(relative.as_path()))
    });

    if query_modop_asset_path(doc, &["Template"]).is_none() {
        report.skipped_without_template += 1;
        return;
    }

    let id = query_first_standard_guid(doc).unwrap_or_default();
    if autoit_int(&id) == 0 {
        report.skipped_without_guid += 1;
        return;
    }
    report.scanned += 1;

    if let Some(chain) = query_production_chain(doc)
        && autoit_int(&chain) > 0
        && library.add_icon_option(&chain, icon_path.as_deref()) == IconAddOutcome::Added
    {
        report.production_chain_icons += 1;
    }

    if let Some(free_area_type) = query_free_area_type(doc)
        && library.add_free_area_type(&free_area_type)
    {
        report.free_area_types_added += 1;
    }

    if let Some(regions) = query_values_path(doc, &["Building", "AssociatedRegions"]) {
        library.replace_region(&id, &regions);
        report.regions_updated += 1;
    }
    if let Some(region) = query_values_path(doc, &["Product", "AssociatedRegion"]) {
        library.replace_region(&id, &region);
        report.regions_updated += 1;
    }

    let products = query_factory_inputs(doc);
    let inputs = if products.len() == 1 && compatibility.is_compatible(&products[0]) {
        Some(format!("{};000000", products[0]))
    } else if products.len() >= 2
        && compatibility.is_compatible(&products[0])
        && compatibility.is_compatible(&products[1])
    {
        Some(format!("{};{}", products[0], products[1]))
    } else {
        None
    };
    if let Some(inputs) = inputs {
        library.replace_inputs(&id, &inputs);
        report.inputs_updated += 1;
    }

    if let Some(product) = query_factory_output(doc) {
        let numeric_id = autoit_int(&id);
        let excluded = [124739, 124737, 124738].contains(&numeric_id);
        if !excluded && compatibility.is_compatible(&id) && !product.is_empty() {
            library.append_output(&product, &id);
            report.outputs_updated += 1;
        }
    }
}

// ---------------------------------------------------------------------------
// MODGETTEMPLATE (66930–66939)
// ---------------------------------------------------------------------------

/// `MODGETTEMPLATE($ID)` (66930–66939):
/// `FILEFULLNAME($GGALLASSETS & $ID & " *.xml")` then
/// `_XMLGETVALUEFILE($XFILE, "//Asset/Template")`.
///
/// Finds the first sorted `<id> *.xml` file in `t_all_dir`
/// (`EditorFiles/_tAll`), parses it and returns the text of the first
/// `<Template>` directly under the first `<Asset>`. Returns `None` when no
/// wrapper file exists or the document has no such element; `Some("")` when
/// the element exists but is empty.
pub fn mod_get_template(t_all_dir: &Path, id: &str) -> Option<String> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    let entries = fs::read_dir(t_all_dir).ok()?;
    let prefix = format!("{id} ");
    let mut candidates: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|kind| kind.is_file())
                .unwrap_or(false)
        })
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .filter(|name| name.starts_with(&prefix) && name.to_ascii_lowercase().ends_with(".xml"))
        .collect();
    candidates.sort();
    let first = candidates.first()?;
    let doc = parse_xml_file(&t_all_dir.join(first))?;
    let asset = elements_including_root(&doc, "Asset").next()?;
    let template = doc.child(asset, "Template")?;
    Some(trimmed_text(&doc, template))
}

// ---------------------------------------------------------------------------
// GENICONLIB (43150–43177)
// ---------------------------------------------------------------------------

/// Data providers used by [`generate_icon_library`].
pub trait IconLibraryLookups {
    /// `TEXTFORID($GUID)`.
    fn text_for_id(&self, guid: &str) -> String;
    /// `MODGETTEMPLATE($GUID)`.
    fn template_for_id(&self, guid: &str) -> Option<String>;
    /// `GT($TEXT)` / `GUI_TRANSLATE($TEXT)`.
    fn translate(&self, text: &str) -> String {
        text.to_owned()
    }
}

/// [`IconLibraryLookups`] backed by the shipped translation dictionary, GUI
/// translation file and `EditorFiles/_tAll` wrappers.
#[derive(Debug, Clone, Copy)]
pub struct AssetLookups<'a> {
    /// `$ODICTIONARY` (`TEXTFORID`).
    pub texts: &'a GameTextDictionary,
    /// `$ODICTTRANS` (`GT`); `None` behaves like `GT` before `CREATEGUITRANS`.
    pub translations: Option<&'a GuiTranslations>,
    /// `$GGALLASSETS` (`EditorFiles/_tAll`).
    pub t_all_dir: &'a Path,
}

impl IconLibraryLookups for AssetLookups<'_> {
    fn text_for_id(&self, guid: &str) -> String {
        self.texts.text_for_id(guid)
    }

    fn template_for_id(&self, guid: &str) -> Option<String> {
        mod_get_template(self.t_all_dir, guid)
    }

    fn translate(&self, text: &str) -> String {
        match self.translations {
            Some(translations) => translations.gt(text),
            None => text.to_owned(),
        }
    }
}

/// One icon written by [`generate_icon_library`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedIcon {
    /// GUID dictionary key.
    pub guid: String,
    /// Template returned by `MODGETTEMPLATE`.
    pub template: String,
    /// Category folder selected by the template arrays.
    pub category: IconCategory,
    /// Source icon path from the dictionary.
    pub source: PathBuf,
    /// Destination PNG path inside the output folder.
    pub destination: PathBuf,
    /// Source was a DDS decoded in-process.
    pub converted_dds: bool,
    /// Bytes written.
    pub bytes: u64,
}

/// Result of [`generate_icon_library`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IconLibraryReport {
    /// Icons written, in icon dictionary order.
    pub copied: Vec<GeneratedIcon>,
    /// Keys whose `TEXTFORID($KEY)` equalled `$KEY` (skipped by 43159).
    pub skipped_no_text: Vec<String>,
    /// Keys without a template (`MODGETTEMPLATE` missing/empty; deviation 2).
    pub skipped_no_template: Vec<String>,
    /// Keys whose template is in none of the six arrays.
    pub skipped_unclassified: Vec<(String, String)>,
    /// Keys whose source icon does not exist.
    pub skipped_missing_source: Vec<(String, PathBuf)>,
    /// Keys that failed to convert/write: `(guid, message)`.
    pub failed: Vec<(String, String)>,
}

/// Progress callback of [`generate_icon_library_with_progress`]:
/// `(processed, total)` where `total` is the `$ODICTICONS` entry count and
/// `processed` is `$COUNT` before incrementing (43154–43157).
///
/// Sequence (43156, 43175):
/// * non-empty library: `(0, total)`, then `(count, total)` whenever
///   `count % 100 == 0` (every 100 dictionary keys, including keys skipped
///   later), then `(total, total)`;
/// * empty library: only the final `(0, 0)`.
pub type IconLibraryProgressFn<'a> = &'a mut dyn FnMut(usize, usize);

/// `GENICONLIB($ICONDIR = @ScriptDir & "\icons")` (43150–43177) without
/// progress reporting: calls [`generate_icon_library_with_progress`] with a
/// no-op callback.
///
/// For every `($KEY, $ICON)` in dictionary order:
/// 1. skip when `TEXTFORID($KEY) = $KEY`;
/// 2. look up `MODGETTEMPLATE($KEY)` and classify it through the six
///    `$__TEMPLATES_*` arrays;
/// 3. write `<out_dir>/<GT(category)>/<KEY> [<TEXTFORID>].png`.
///
/// Path components are sanitised (deviation 8); category directories are
/// created; a `.dds` source is decoded to PNG instead of being copied raw.
/// The returned [`IconLibraryReport`] carries per-key outcomes.
pub fn generate_icon_library<L: IconLibraryLookups + ?Sized>(
    library: &IconLibrary,
    out_dir: &Path,
    lookups: &L,
) -> Result<IconLibraryReport, IconLibraryError> {
    generate_icon_library_with_progress(library, out_dir, lookups, &mut |_, _| {})
}

/// `GENICONLIB($ICONDIR = @ScriptDir & "\icons")` (43150–43177) with the
/// source's `_PROGRESSSET` cadence reported through `on_progress`.
///
/// `fs::create_dir_all(out_dir)` corresponds to `DirCreate($ICONDIR)`
/// (43153); a failure returns `Err` before any progress callback. After the
/// output folder exists, `on_progress` receives `(0, total)` once (the source
/// `_PROGRESSSET(100 * $COUNT / $ODICTICONS.Count)` at `$COUNT = 0`), then
/// `(count, total)` before processing each 100th dictionary key (`$COUNT =
/// 100, 200, …`, 43156), and finally `(total, total)` for `_PROGRESSSET(100)`
/// (43175). An empty dictionary emits only the final `(0, 0)`. Errors during
/// the loop are collected in [`IconLibraryReport`] (per-key failures/skips)
/// like the legacy; the final `(total, total)` callback is still emitted
/// before returning `Ok`.
pub fn generate_icon_library_with_progress<L: IconLibraryLookups + ?Sized>(
    library: &IconLibrary,
    out_dir: &Path,
    lookups: &L,
    on_progress: IconLibraryProgressFn<'_>,
) -> Result<IconLibraryReport, IconLibraryError> {
    fs::create_dir_all(out_dir).map_err(|source| io_error(out_dir, source))?;
    let mut report = IconLibraryReport::default();
    let total = library.icons_len();
    // 43156 at `$COUNT = 0` (skipped for an empty dictionary, which only
    // reaches `_PROGRESSSET(100)` at 43175).
    if total > 0 {
        on_progress(0, total);
    }

    for (index, (key, source)) in library.icons().enumerate() {
        // 43156–43157: `If Mod($COUNT, 100) = 0 Then _PROGRESSSET(...)` runs
        // before `$COUNT += 1` and before the skip checks, so every
        // dictionary key counts toward the cadence.
        if index > 0 && index % 100 == 0 {
            on_progress(index, total);
        }
        let name = lookups.text_for_id(key);
        if name == key {
            report.skipped_no_text.push(key.to_owned());
            continue;
        }
        let template = match lookups.template_for_id(key) {
            Some(template) if !template.is_empty() => template,
            _ => {
                report.skipped_no_template.push(key.to_owned());
                continue;
            }
        };
        let Some(category) = icon_category(&template) else {
            report.skipped_unclassified.push((key.to_owned(), template));
            continue;
        };
        if !source.is_file() {
            report
                .skipped_missing_source
                .push((key.to_owned(), source.to_path_buf()));
            continue;
        }
        let bytes = match fs::read(source) {
            Ok(bytes) => bytes,
            Err(error) => {
                report
                    .failed
                    .push((key.to_owned(), io_error(source, error).to_string()));
                continue;
            }
        };
        let is_dds = source
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("dds"));
        let (bytes, converted_dds) = if is_dds {
            match decode_dds_png(&bytes, 0) {
                Ok(png) => (png, true),
                Err(error) => {
                    report.failed.push((
                        key.to_owned(),
                        IconLibraryError::Dds {
                            path: source.to_path_buf(),
                            source: error,
                        }
                        .to_string(),
                    ));
                    continue;
                }
            }
        } else {
            (bytes, false)
        };

        let folder = sanitize_component(&lookups.translate(category.translation_key()));
        let file_name = format!(
            "{} [{}].png",
            sanitize_component(key),
            sanitize_component(&name)
        );
        let destination = out_dir.join(&folder).join(&file_name);
        if let Some(parent) = destination.parent()
            && let Err(error) = fs::create_dir_all(parent)
        {
            report
                .failed
                .push((key.to_owned(), io_error(parent, error).to_string()));
            continue;
        }
        if let Err(error) = fs::write(&destination, &bytes) {
            report
                .failed
                .push((key.to_owned(), io_error(&destination, error).to_string()));
            continue;
        }
        report.copied.push(GeneratedIcon {
            guid: key.to_owned(),
            template,
            category,
            source: source.to_path_buf(),
            destination,
            converted_dds,
            bytes: bytes.len() as u64,
        });
    }

    // 43175: `_PROGRESSSET(100)` (also for an empty dictionary).
    on_progress(total, total);
    Ok(report)
}

// ---------------------------------------------------------------------------
// ICONCOPY (74711–74724) / TOPNG (74725–74746)
// ---------------------------------------------------------------------------

/// `FileCopy` flags passed as `$MODE` to `ICONCOPY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconCopyMode {
    /// Flag `1`: overwrite an existing destination file.
    pub overwrite: bool,
    /// Flag `8`: create missing destination directories.
    pub create_dirs: bool,
}

impl IconCopyMode {
    /// AutoIt `FileCopy(..., 9)` = overwrite + create destination directory
    /// (used by `INTEGRATEMOD`, 48147/48181).
    pub const OVERWRITE_CREATE: Self = Self {
        overwrite: true,
        create_dirs: true,
    };
    /// AutoIt `FileCopy(..., 1)` = overwrite only.
    pub const OVERWRITE: Self = Self {
        overwrite: true,
        create_dirs: false,
    };
    /// AutoIt `FileCopy(..., 0)` = neither.
    pub const NONE: Self = Self {
        overwrite: false,
        create_dirs: false,
    };

    /// Decode the AutoIt bit mask (`1` overwrite, `8` create directories).
    pub const fn from_autoit_flags(flags: u32) -> Self {
        Self {
            overwrite: flags & 1 != 0,
            create_dirs: flags & 8 != 0,
        }
    }
}

/// One DDS file converted by [`topng`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngConversion {
    /// DDS source that was decoded.
    pub source: PathBuf,
    /// PNG file written next to the source.
    pub destination: PathBuf,
    /// PNG bytes written.
    pub bytes: u64,
}

/// Result of [`icon_copy`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconCopyReport {
    /// `FileCopy` succeeded.
    pub copied: bool,
    /// Source PNG path after `.dds` → `.png` substitution.
    pub source: PathBuf,
    /// Target PNG path after `.dds` → `.png` substitution.
    pub target: PathBuf,
    /// Conversions performed by `TOPNG` before the copy.
    pub conversions: Vec<PngConversion>,
    /// Bytes copied when `copied` is true.
    pub bytes: u64,
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern = pattern.to_ascii_lowercase();
    let text = text.to_ascii_lowercase();
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_text = 0usize;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            star_text = t;
            p += 1;
        } else if let Some(star_position) = star {
            p = star_position + 1;
            star_text += 1;
            t = star_text;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

/// Resolve `$FILE` for `TOPNG`: an exact file, or a file name containing `*`
/// / `?` wildcards (e.g. `icon_chocolate*.dds`). Matches are sorted; only
/// existing files are returned.
fn resolve_dds_inputs(path: &Path) -> Vec<PathBuf> {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return Vec::new();
    };
    if !file_name.contains('*') && !file_name.contains('?') {
        return if path.is_file() {
            vec![path.to_path_buf()]
        } else {
            Vec::new()
        };
    }
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut matches: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_type()
                .map(|kind| kind.is_file())
                .unwrap_or(false)
        })
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            if wildcard_match(file_name, &name) {
                Some(entry.path())
            } else {
                None
            }
        })
        .collect();
    matches.sort();
    matches
}

/// `TOPNG($FILE, $RENAME = 0)` (74725–74746) with pure-Rust DDS decoding
/// (deviation 1).
///
/// `$FILE` may be an exact `.dds` path or a wildcard pattern as passed by
/// `ICONCOPY` (`StringReplace($SOURCEICON, ".png", "*.dds")`). Each matching
/// file is decoded at mip level 0 with
/// [`modtool_formats::dds::decode_dds_png`] and written next to the source:
///
/// * `rename = true` — mip-0 naming as `TOPNG`: a trailing `_0` is removed
///   from the stem (`icon_chocolate_0.dds` → `icon_chocolate.png`), matching
///   the original `StringReplace($SRC, "_0.PNG", ".png")` copy.
/// * `rename = false` — the stem is kept (`icon_chocolate_0.dds` →
///   `icon_chocolate_0.png`), matching the original lowercase-extension
///   rename.
///
/// The final name is always lower-case `.png`; an existing destination is
/// overwritten (`FileCopy`/`FileMove` used overwrite `1`).
pub fn topng(file: &Path, rename: bool) -> Result<Vec<PngConversion>, IconLibraryError> {
    let mut conversions = Vec::new();
    for source in resolve_dds_inputs(file) {
        let bytes = fs::read(&source).map_err(|error| io_error(&source, error))?;
        let png = decode_dds_png(&bytes, 0).map_err(|error| IconLibraryError::Dds {
            path: source.clone(),
            source: error,
        })?;
        let stem = source
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let out_stem = if rename {
            let lowered = stem.to_ascii_lowercase();
            if lowered.ends_with("_0") && stem.len() >= 2 {
                stem[..stem.len() - 2].to_owned()
            } else {
                stem
            }
        } else {
            stem
        };
        let destination = source.with_file_name(format!("{out_stem}.png"));
        fs::write(&destination, &png).map_err(|error| io_error(&destination, error))?;
        conversions.push(PngConversion {
            source,
            destination,
            bytes: png.len() as u64,
        });
    }
    Ok(conversions)
}

/// `ICONCOPY(ByRef $SOURCEICON, ByRef $TARGETICON, $MODE)` (74711–74724).
///
/// * If `source_icon` does not exist, `StringReplace($SOURCEICON, ".png",
///   "*.dds")` is converted with `TOPNG`; `$RENAME` is `0` when the source
///   path contains `_0.png` (so the `_0` suffix is kept) and `1` otherwise
///   (so `_0` is stripped and the base `.png` exists).
/// * Else if `source_icon` contains `.dds`, it is converted with
///   `TOPNG($SOURCEICON, 0)`.
/// * Finally `FileCopy(StringReplace($SOURCEICON, ".dds", ".png"),
///   StringReplace($TARGETICON, ".dds", ".png"), $MODE)` is performed with
///   the supplied [`IconCopyMode`].
///
/// `.png`/`.dds`/`_0.png` tests and replacements are ASCII case-insensitive
/// like AutoIt's `StringInStr`/`StringReplace` defaults. Missing sources
/// yield `copied = false` (like `FileCopy` returning `0`), not an error;
/// decoding or I/O failures are returned as errors.
pub fn icon_copy(
    source_icon: &Path,
    target_icon: &Path,
    mode: IconCopyMode,
) -> Result<IconCopyReport, IconLibraryError> {
    let source_text = source_icon.to_string_lossy().into_owned();
    let target_text = target_icon.to_string_lossy().into_owned();
    let mut conversions = Vec::new();

    if !source_icon.exists() {
        let dds_try = replace_ci(&source_text, ".png", "*.dds");
        let rename = !contains_ci(&source_text, "_0.png");
        conversions = topng(Path::new(&dds_try), rename)?;
    } else if contains_ci(&source_text, ".dds") {
        conversions = topng(source_icon, false)?;
    }

    let source_png = PathBuf::from(replace_ci(&source_text, ".dds", ".png"));
    let target_png = PathBuf::from(replace_ci(&target_text, ".dds", ".png"));
    let mut report = IconCopyReport {
        copied: false,
        source: source_png.clone(),
        target: target_png.clone(),
        conversions,
        bytes: 0,
    };
    if !source_png.is_file() {
        return Ok(report);
    }
    if target_png.exists() && !mode.overwrite {
        return Ok(report);
    }
    if let Some(parent) = target_png.parent()
        && !parent.as_os_str().is_empty()
    {
        if mode.create_dirs {
            fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
        } else if !parent.exists() {
            return Ok(report);
        }
    }
    let bytes = fs::read(&source_png).map_err(|error| io_error(&source_png, error))?;
    if let Err(error) = fs::write(&target_png, &bytes) {
        return Err(io_error(&target_png, error));
    }
    report.copied = true;
    report.bytes = bytes.len() as u64;
    Ok(report)
}

/// Validate a relative icon path under `modgraphics` the way `ICONCOPY`
/// callers build it (`StringReplace($ICON[1], "/", "\")`): reject absolute
/// paths and `..` so derived icons can never point outside the icon root.
///
/// Returns the normalized relative path or `None`.
pub fn safe_icon_relative(icon_filename: &str) -> Option<PathBuf> {
    let relative = SafeRelativePath::parse(icon_filename).ok()?;
    let mut path = PathBuf::new();
    for component in relative.components() {
        if Path::new(component).components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return None;
        }
        path.push(component);
    }
    Some(path)
}

// ---------------------------------------------------------------------------
// Icon blend helpers (`_GDIBLENDIMAGESGETBITMAP` 43666–43681)
// ---------------------------------------------------------------------------

/// Maximum accepted image dimension for the pure-Rust blend/decoders
/// (mirrors the `8192` guard of the GUI bitmap loaders).
pub const MAX_BLEND_DIMENSION: u32 = 8192;

/// GDI+ high-quality-bicubic weight (`$GDIP_INTERPOLATIONMODE_HIGHQUALITYBICUBIC`
/// default of `_GDIPLUS_IMAGERESIZE`, 43669/43672) using the Catmull-Rom
/// cubic kernel (`a = -0.5`).
fn cubic_kernel(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

/// Resize a straight-alpha RGBA8 buffer with the Catmull-Rom bicubic kernel
/// (channel-wise; solid colours stay exact).
fn resize_rgba_catmull(
    image: &[u8],
    width: u32,
    height: u32,
    out_width: u32,
    out_height: u32,
) -> Vec<u8> {
    if width == out_width && height == out_height {
        return image.to_vec();
    }
    let scale_x = width as f32 / out_width as f32;
    let scale_y = height as f32 / out_height as f32;
    let mut x_weights: Vec<[(usize, f32); 4]> = Vec::with_capacity(out_width as usize);
    for x in 0..out_width {
        let source = (x as f32 + 0.5) * scale_x - 0.5;
        let base = source.floor() as i32;
        let mut taps = [(0usize, 0.0f32); 4];
        for (tap, entry) in taps.iter_mut().enumerate() {
            let index = base - 1 + tap as i32;
            let clamped = index.clamp(0, width as i32 - 1) as usize;
            *entry = (clamped, cubic_kernel(source - index as f32));
        }
        x_weights.push(taps);
    }
    let mut out = vec![0u8; out_width as usize * out_height as usize * 4];
    for y in 0..out_height {
        let source_y = (y as f32 + 0.5) * scale_y - 0.5;
        let base_y = source_y.floor() as i32;
        let mut y_taps = [(0usize, 0.0f32); 4];
        for (tap, entry) in y_taps.iter_mut().enumerate() {
            let index = base_y - 1 + tap as i32;
            let clamped = index.clamp(0, height as i32 - 1) as usize;
            *entry = (clamped, cubic_kernel(source_y - index as f32));
        }
        for (x, x_taps) in x_weights.iter().enumerate() {
            let mut accum = [0.0f32; 4];
            for &(sy, wy) in &y_taps {
                let row_offset = sy * width as usize * 4;
                for &(sx, wx) in x_taps {
                    let weight = wx * wy;
                    if weight == 0.0 {
                        continue;
                    }
                    let offset = row_offset + sx * 4;
                    for (channel, sum) in accum.iter_mut().enumerate() {
                        *sum += f32::from(image[offset + channel]) * weight;
                    }
                }
            }
            let dst = (y as usize * out_width as usize + x) * 4;
            for (channel, value) in accum.iter().enumerate() {
                out[dst + channel] = value.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn blend_pixel_over(base: [u8; 4], icon: [u8; 4]) -> [u8; 4] {
    let sa = u32::from(icon[3]);
    if sa == 0 {
        return base;
    }
    if sa == 255 {
        return [icon[0], icon[1], icon[2], 255];
    }
    let da = u32::from(base[3]);
    let out_a = sa + (da * (255 - sa) + 127) / 255;
    let mix = |source: u8, backdrop: u8| -> u8 {
        let value =
            (u32::from(source) * sa + u32::from(backdrop) * da * (255 - sa) / 255 + out_a / 2)
                / out_a.max(1);
        value.min(255) as u8
    };
    [
        mix(icon[0], base[0]),
        mix(icon[1], base[1]),
        mix(icon[2], base[2]),
        out_a.min(255) as u8,
    ]
}

/// Pure-Rust port of `_GDIBLENDIMAGESGETBITMAP($G_BACK, $G_FRONT, $SX, $SY)`
/// (43666–43681): resize both the base (e.g. `res/icon_empty.bmp`) and the
/// icon to `out_width×out_height`, draw the icon over the base with
/// straight-alpha SourceOver and return the resulting RGBA8 buffer
/// (row-major, `out_width * out_height * 4` bytes).
///
/// Buffers must be `width * height * 4` bytes; zero or `> 8192` dimensions
/// and length mismatches return `None`. An opaque base yields an opaque
/// result (the normal `icon_empty.bmp` / ImageList case) with alpha 255.
#[allow(clippy::too_many_arguments)]
pub fn blend_icon_rgba(
    base: &[u8],
    base_width: u32,
    base_height: u32,
    icon: &[u8],
    icon_width: u32,
    icon_height: u32,
    out_width: u32,
    out_height: u32,
) -> Option<Vec<u8>> {
    for dimension in [
        base_width,
        base_height,
        icon_width,
        icon_height,
        out_width,
        out_height,
    ] {
        if dimension == 0 || dimension > MAX_BLEND_DIMENSION {
            return None;
        }
    }
    let expected = |width: u32, height: u32| -> Option<usize> {
        (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)
    };
    if base.len() != expected(base_width, base_height)?
        || icon.len() != expected(icon_width, icon_height)?
    {
        return None;
    }
    let resized_base = resize_rgba_catmull(base, base_width, base_height, out_width, out_height);
    let resized_icon = resize_rgba_catmull(icon, icon_width, icon_height, out_width, out_height);
    let mut out = vec![0u8; expected(out_width, out_height)?];
    for pixel in 0..(out_width as usize * out_height as usize) {
        let offset = pixel * 4;
        let blended = blend_pixel_over(
            [
                resized_base[offset],
                resized_base[offset + 1],
                resized_base[offset + 2],
                resized_base[offset + 3],
            ],
            [
                resized_icon[offset],
                resized_icon[offset + 1],
                resized_icon[offset + 2],
                resized_icon[offset + 3],
            ],
        );
        out[offset..offset + 4].copy_from_slice(&blended);
    }
    Some(out)
}

struct DeflateBits<'a> {
    data: &'a [u8],
    byte: usize,
    bit: u32,
}

impl<'a> DeflateBits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte: 0,
            bit: 0,
        }
    }

    fn read_bit(&mut self) -> Result<u32, String> {
        let Some(byte) = self.data.get(self.byte) else {
            return Err("unexpected end of deflate stream".to_owned());
        };
        let value = u32::from((byte >> self.bit) & 1);
        self.bit += 1;
        if self.bit == 8 {
            self.bit = 0;
            self.byte += 1;
        }
        Ok(value)
    }

    fn read_bits(&mut self, count: u32) -> Result<u32, String> {
        let mut value = 0u32;
        for index in 0..count {
            value |= self.read_bit()? << index;
        }
        Ok(value)
    }

    fn align_byte(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.byte += 1;
        }
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        let Some(byte) = self.data.get(self.byte).copied() else {
            return Err("unexpected end of deflate stream".to_owned());
        };
        self.byte += 1;
        Ok(byte)
    }

    fn read_u16_le(&mut self) -> Result<u16, String> {
        let low = self.read_u8()?;
        let high = self.read_u8()?;
        Ok(u16::from_le_bytes([low, high]))
    }
}

struct InflateTree {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

fn build_inflate_tree(lengths: &[u8]) -> Result<InflateTree, String> {
    let mut counts = [0u16; 16];
    for &length in lengths {
        if length > 15 {
            return Err("invalid deflate code length".to_owned());
        }
        if length > 0 {
            counts[length as usize] += 1;
        }
    }
    let mut left: i32 = 1;
    for &count in counts.iter().skip(1) {
        left <<= 1;
        left -= i32::from(count);
        if left < 0 {
            return Err("oversubscribed deflate Huffman tree".to_owned());
        }
    }
    let mut offsets = [0u16; 16];
    let mut total = 0u16;
    for length in 1..=15 {
        offsets[length] = total;
        total += counts[length];
    }
    let mut symbols = vec![0u16; total as usize];
    for (symbol, &length) in lengths.iter().enumerate() {
        if length > 0 {
            let slot = offsets[length as usize] as usize;
            symbols[slot] = symbol as u16;
            offsets[length as usize] += 1;
        }
    }
    Ok(InflateTree { counts, symbols })
}

fn decode_inflate_symbol(reader: &mut DeflateBits, tree: &InflateTree) -> Result<u16, String> {
    let mut code = 0i32;
    let mut first = 0i32;
    let mut index = 0i32;
    for length in 1..=15 {
        code |= reader.read_bit()? as i32;
        let count = i32::from(tree.counts[length]);
        if code - first < count {
            let position = (index + (code - first)) as usize;
            return tree
                .symbols
                .get(position)
                .copied()
                .ok_or_else(|| "invalid deflate Huffman symbol".to_owned());
        }
        index += count;
        first = (first + count) << 1;
        code <<= 1;
    }
    Err("invalid deflate Huffman code".to_owned())
}

const INFLATE_LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const INFLATE_LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const INFLATE_DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const INFLATE_DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn inflate_huffman_block(
    reader: &mut DeflateBits,
    literal: &InflateTree,
    distance: &InflateTree,
    out: &mut Vec<u8>,
    max_output: usize,
) -> Result<(), String> {
    loop {
        let symbol = decode_inflate_symbol(reader, literal)?;
        match symbol {
            0..=255 => {
                if out.len() >= max_output {
                    return Err("inflated PNG data exceeds expected size".to_owned());
                }
                out.push(symbol as u8);
            }
            256 => return Ok(()),
            257..=285 => {
                let index = (symbol - 257) as usize;
                let length = usize::from(INFLATE_LENGTH_BASE[index])
                    + reader.read_bits(u32::from(INFLATE_LENGTH_EXTRA[index]))? as usize;
                let distance_symbol = decode_inflate_symbol(reader, distance)? as usize;
                if distance_symbol >= INFLATE_DIST_BASE.len() {
                    return Err("invalid deflate distance symbol".to_owned());
                }
                let back = usize::from(INFLATE_DIST_BASE[distance_symbol])
                    + reader.read_bits(u32::from(INFLATE_DIST_EXTRA[distance_symbol]))? as usize;
                if back == 0 || back > out.len() {
                    return Err("invalid deflate back-reference".to_owned());
                }
                if out.len() + length > max_output {
                    return Err("inflated PNG data exceeds expected size".to_owned());
                }
                for _ in 0..length {
                    let byte = out[out.len() - back];
                    out.push(byte);
                }
            }
            _ => return Err("invalid deflate literal/length symbol".to_owned()),
        }
    }
}

fn inflate_zlib(data: &[u8], max_output: usize) -> Result<Vec<u8>, String> {
    if data.len() < 6 {
        return Err("truncated zlib stream".to_owned());
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0F != 8 {
        return Err("unsupported zlib compression method".to_owned());
    }
    if (u16::from(cmf) * 256 + u16::from(flg)) % 31 != 0 {
        return Err("invalid zlib header".to_owned());
    }
    if flg & 0x20 != 0 {
        return Err("zlib preset dictionary not supported".to_owned());
    }
    let mut reader = DeflateBits::new(&data[2..data.len() - 4]);
    let mut out = Vec::new();
    loop {
        let final_block = reader.read_bit()?;
        let block_type = reader.read_bits(2)?;
        match block_type {
            0 => {
                reader.align_byte();
                let length = usize::from(reader.read_u16_le()?);
                let complement = reader.read_u16_le()?;
                if complement != !(length as u16) {
                    return Err("stored deflate block length mismatch".to_owned());
                }
                if out.len() + length > max_output {
                    return Err("inflated PNG data exceeds expected size".to_owned());
                }
                for _ in 0..length {
                    out.push(reader.read_u8()?);
                }
            }
            1 => {
                let mut literal_lengths = vec![0u8; 288];
                for (symbol, length) in literal_lengths.iter_mut().enumerate() {
                    *length = match symbol {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let literal = build_inflate_tree(&literal_lengths)?;
                let distance = build_inflate_tree(&[5u8; 32])?;
                inflate_huffman_block(&mut reader, &literal, &distance, &mut out, max_output)?;
            }
            2 => {
                let literal_count = reader.read_bits(5)? as usize + 257;
                let distance_count = reader.read_bits(5)? as usize + 1;
                let code_length_count = reader.read_bits(4)? as usize + 4;
                if literal_count > 286 || distance_count > 30 {
                    return Err("invalid dynamic deflate header".to_owned());
                }
                const CODE_LENGTH_ORDER: [usize; 19] = [
                    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                ];
                let mut code_lengths = [0u8; 19];
                for &index in CODE_LENGTH_ORDER.iter().take(code_length_count) {
                    code_lengths[index] = reader.read_bits(3)? as u8;
                }
                let code_tree = build_inflate_tree(&code_lengths)?;
                let total = literal_count + distance_count;
                let mut lengths = Vec::with_capacity(total);
                while lengths.len() < total {
                    let symbol = decode_inflate_symbol(&mut reader, &code_tree)?;
                    match symbol {
                        0..=15 => lengths.push(symbol as u8),
                        16 => {
                            let previous = *lengths.last().ok_or_else(|| {
                                "deflate repeat with no previous length".to_owned()
                            })?;
                            let repeat = reader.read_bits(2)? as usize + 3;
                            for _ in 0..repeat {
                                lengths.push(previous);
                            }
                        }
                        17 => {
                            let repeat = reader.read_bits(3)? as usize + 3;
                            lengths.extend(std::iter::repeat_n(0u8, repeat));
                        }
                        18 => {
                            let repeat = reader.read_bits(7)? as usize + 11;
                            lengths.extend(std::iter::repeat_n(0u8, repeat));
                        }
                        _ => return Err("invalid deflate code-length symbol".to_owned()),
                    }
                    if lengths.len() > total {
                        return Err("deflate code lengths overrun".to_owned());
                    }
                }
                let literal = build_inflate_tree(&lengths[..literal_count])?;
                let distance = build_inflate_tree(&lengths[literal_count..])?;
                inflate_huffman_block(&mut reader, &literal, &distance, &mut out, max_output)?;
            }
            _ => return Err("reserved deflate block type".to_owned()),
        }
        if final_block != 0 {
            break;
        }
    }
    Ok(out)
}

fn png_paeth(left: u8, up: u8, up_left: u8) -> u8 {
    let a = i32::from(left);
    let b = i32::from(up);
    let c = i32::from(up_left);
    let estimate = a + b - c;
    let distance_a = (estimate - a).abs();
    let distance_b = (estimate - b).abs();
    let distance_c = (estimate - c).abs();
    if distance_a <= distance_b && distance_a <= distance_c {
        left
    } else if distance_b <= distance_c {
        up
    } else {
        up_left
    }
}

/// Minimal pure-Rust PNG decoder for the blend helper: 8-bit, non-interlaced,
/// colour types 0 (gray), 2 (RGB), 3 (palette + `PLTE`/`tRNS`), 4 (gray+alpha)
/// and 6 (RGBA), all five scanline filters, dynamic/fixed/stored DEFLATE.
fn decode_png_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !bytes.starts_with(SIGNATURE) {
        return Err("missing PNG signature".to_owned());
    }
    let mut offset = SIGNATURE.len();
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut transparency: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    let mut saw_ihdr = false;
    let mut saw_iend = false;
    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes(
            bytes[offset..offset + 4]
                .try_into()
                .map_err(|_| "truncated PNG chunk length".to_owned())?,
        ) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(length)
            .ok_or_else(|| "PNG chunk length overflow".to_owned())?;
        if data_end + 4 > bytes.len() {
            return Err("truncated PNG chunk".to_owned());
        }
        let data = &bytes[data_start..data_end];
        match kind {
            b"IHDR" => {
                if data.len() != 13 {
                    return Err("invalid PNG IHDR length".to_owned());
                }
                width = u32::from_be_bytes(data[0..4].try_into().unwrap());
                height = u32::from_be_bytes(data[4..8].try_into().unwrap());
                bit_depth = data[8];
                color_type = data[9];
                if data[10] != 0 || data[11] != 0 {
                    return Err("unsupported PNG compression/filter method".to_owned());
                }
                interlace = data[12];
                saw_ihdr = true;
            }
            b"PLTE" => {
                if data.len() % 3 != 0 {
                    return Err("invalid PNG palette length".to_owned());
                }
                palette = data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|entry| [entry[0], entry[1], entry[2]])
                    .collect();
            }
            b"tRNS" => transparency = data.to_vec(),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => {
                saw_iend = true;
                break;
            }
            _ => {}
        }
        offset = data_end + 4;
    }
    if !saw_ihdr || !saw_iend {
        return Err("PNG missing IHDR or IEND".to_owned());
    }
    if width == 0 || height == 0 || width > MAX_BLEND_DIMENSION || height > MAX_BLEND_DIMENSION {
        return Err("PNG dimensions out of range".to_owned());
    }
    if bit_depth != 8 {
        return Err(format!(
            "unsupported PNG bit depth {bit_depth} (only 8-bit)"
        ));
    }
    if interlace != 0 {
        return Err("interlaced PNG not supported".to_owned());
    }
    let channels: usize = match color_type {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        other => return Err(format!("unsupported PNG color type {other}")),
    };
    if color_type == 3 && palette.is_empty() {
        return Err("palette PNG without PLTE chunk".to_owned());
    }
    let row_bytes = width as usize * channels;
    let filtered_size = (row_bytes + 1) * height as usize;
    let raw = inflate_zlib(&idat, filtered_size)?;
    if raw.len() != filtered_size {
        return Err(format!(
            "PNG inflated size mismatch (expected {filtered_size}, got {})",
            raw.len()
        ));
    }
    let mut pixels = vec![0u8; row_bytes * height as usize];
    let mut previous = vec![0u8; row_bytes];
    for y in 0..height as usize {
        let row_start = y * (row_bytes + 1);
        let filter = raw[row_start];
        let row_in = &raw[row_start + 1..row_start + 1 + row_bytes];
        let mut current = vec![0u8; row_bytes];
        for x in 0..row_bytes {
            let left = if x >= channels {
                current[x - channels]
            } else {
                0
            };
            let up = previous[x];
            let up_left = if x >= channels {
                previous[x - channels]
            } else {
                0
            };
            let value = row_in[x];
            current[x] = match filter {
                0 => value,
                1 => value.wrapping_add(left),
                2 => value.wrapping_add(up),
                3 => value.wrapping_add(((u16::from(left) + u16::from(up)) / 2) as u8),
                4 => value.wrapping_add(png_paeth(left, up, up_left)),
                other => return Err(format!("invalid PNG filter {other}")),
            };
        }
        pixels[y * row_bytes..(y + 1) * row_bytes].copy_from_slice(&current);
        previous = current;
    }
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    let transparent_gray =
        (transparency.len() >= 2).then(|| u16::from_be_bytes([transparency[0], transparency[1]]));
    let transparent_rgb = (transparency.len() >= 6).then(|| {
        (
            u16::from_be_bytes([transparency[0], transparency[1]]),
            u16::from_be_bytes([transparency[2], transparency[3]]),
            u16::from_be_bytes([transparency[4], transparency[5]]),
        )
    });
    for y in 0..height as usize {
        let row = &pixels[y * row_bytes..(y + 1) * row_bytes];
        for x in 0..width as usize {
            let pixel = &row[x * channels..(x + 1) * channels];
            let (r, g, b, a) = match color_type {
                0 => {
                    let gray = pixel[0];
                    let alpha = if transparent_gray == Some(u16::from(gray)) {
                        0
                    } else {
                        255
                    };
                    (gray, gray, gray, alpha)
                }
                2 => {
                    let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
                    let alpha =
                        if transparent_rgb == Some((u16::from(r), u16::from(g), u16::from(b))) {
                            0
                        } else {
                            255
                        };
                    (r, g, b, alpha)
                }
                3 => {
                    let index = pixel[0] as usize;
                    let color = *palette
                        .get(index)
                        .ok_or_else(|| "PNG palette index out of range".to_owned())?;
                    let alpha = transparency.get(index).copied().unwrap_or(255);
                    (color[0], color[1], color[2], alpha)
                }
                4 => (pixel[0], pixel[0], pixel[0], pixel[1]),
                6 => (pixel[0], pixel[1], pixel[2], pixel[3]),
                _ => unreachable!(),
            };
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }
    Ok((width, height, rgba))
}

/// Minimal pure-Rust BMP decoder: uncompressed `BI_RGB` 8-bit palette,
/// 24-bit BGR and 32-bit BGRA, bottom-up or top-down.
fn decode_bmp_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if bytes.len() < 54 || &bytes[0..2] != b"BM" {
        return Err("not a BMP file".to_owned());
    }
    let pixel_offset = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let header_size = u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
    if header_size < 40 || 14 + header_size > bytes.len() {
        return Err("unsupported BMP header".to_owned());
    }
    let width = i32::from_le_bytes(bytes[18..22].try_into().unwrap());
    let height_raw = i32::from_le_bytes(bytes[22..26].try_into().unwrap());
    let bpp = u16::from_le_bytes(bytes[28..30].try_into().unwrap());
    let compression = u32::from_le_bytes(bytes[30..34].try_into().unwrap());
    if width <= 0 || height_raw == 0 {
        return Err("invalid BMP dimensions".to_owned());
    }
    let width = width as u32;
    let height = height_raw.unsigned_abs();
    if width > MAX_BLEND_DIMENSION || height > MAX_BLEND_DIMENSION {
        return Err("BMP dimensions out of range".to_owned());
    }
    if compression != 0 {
        return Err(format!(
            "unsupported BMP compression {compression} (BI_RGB only)"
        ));
    }
    if !matches!(bpp, 8 | 24 | 32) {
        return Err(format!("unsupported BMP bit depth {bpp}"));
    }
    let mut palette: Vec<[u8; 3]> = Vec::new();
    if bpp == 8 {
        let palette_offset = 14 + header_size;
        if palette_offset > bytes.len() {
            return Err("BMP palette out of range".to_owned());
        }
        let mut index = palette_offset;
        while index + 4 <= bytes.len() && palette.len() < 256 {
            palette.push([bytes[index + 2], bytes[index + 1], bytes[index]]);
            index += 4;
        }
        if palette.is_empty() {
            return Err("8-bit BMP without palette".to_owned());
        }
    }
    let stride = (width as usize * bpp as usize).div_ceil(32) * 4;
    let needed = stride
        .checked_mul(height as usize)
        .ok_or_else(|| "BMP size overflow".to_owned())?;
    if pixel_offset
        .checked_add(needed)
        .is_none_or(|end| end > bytes.len())
    {
        return Err("truncated BMP pixel data".to_owned());
    }
    let top_down = height_raw < 0;
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height as usize {
        let source_row = if top_down { y } else { height as usize - 1 - y };
        let row =
            &bytes[pixel_offset + source_row * stride..pixel_offset + source_row * stride + stride];
        for x in 0..width as usize {
            let (r, g, b, a) = match bpp {
                8 => {
                    let color = *palette
                        .get(row[x] as usize)
                        .ok_or_else(|| "BMP palette index out of range".to_owned())?;
                    (color[0], color[1], color[2], 255)
                }
                24 => {
                    let pixel = &row[x * 3..x * 3 + 3];
                    (pixel[2], pixel[1], pixel[0], 255)
                }
                32 => {
                    let pixel = &row[x * 4..x * 4 + 4];
                    (pixel[2], pixel[1], pixel[0], pixel[3])
                }
                _ => unreachable!(),
            };
            let dst = (y * width as usize + x) * 4;
            rgba[dst..dst + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    Ok((width, height, rgba))
}

fn decode_image_file(path: &Path) -> Result<(u32, u32, Vec<u8>), IconLibraryError> {
    let bytes = fs::read(path).map_err(|error| io_error(path, error))?;
    if bytes.starts_with(b"DDS ") {
        let image = modtool_formats::dds::decode_dds_rgba(&bytes, 0).map_err(|source| {
            IconLibraryError::Dds {
                path: path.to_path_buf(),
                source,
            }
        })?;
        let (width, height) = image.dimensions();
        return Ok((width, height, image.into_raw()));
    }
    if bytes.starts_with(b"BM") {
        return decode_bmp_rgba(&bytes).map_err(|message| IconLibraryError::Image {
            path: path.to_path_buf(),
            message,
        });
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return decode_png_rgba(&bytes).map_err(|message| IconLibraryError::Image {
            path: path.to_path_buf(),
            message,
        });
    }
    Err(IconLibraryError::Image {
        path: path.to_path_buf(),
        message: "unsupported image format (expected BMP, PNG or DDS)".to_owned(),
    })
}

/// File-level convenience for `_GDIBLENDIMAGESGETBITMAP(base, icon, width,
/// height)` (43666–43681): decode the base (BMP/PNG/DDS, e.g.
/// `res/icon_empty.bmp`) and icon (BMP/PNG/DDS, e.g. the path from
/// [`IconLibrary::icon_path`] / `ICONS` cache), resize both to `width×height`
/// and alpha-blend the icon over the base, returning RGBA8 bytes.
///
/// Errors: missing files → [`IconLibraryError::Io`]; DDS decode failures →
/// [`IconLibraryError::Dds`]; BMP/PNG/unsupported/decoder errors or invalid
/// dimensions → [`IconLibraryError::Image`].
pub fn blend_icon_over_base_files(
    base_path: &Path,
    icon_path: &Path,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, IconLibraryError> {
    if width == 0 || height == 0 || width > MAX_BLEND_DIMENSION || height > MAX_BLEND_DIMENSION {
        return Err(IconLibraryError::Image {
            path: base_path.to_path_buf(),
            message: format!("invalid output size {width}x{height}"),
        });
    }
    let (base_w, base_h, base) = decode_image_file(base_path)?;
    let (icon_w, icon_h, icon) = decode_image_file(icon_path)?;
    blend_icon_rgba(&base, base_w, base_h, &icon, icon_w, icon_h, width, height).ok_or_else(|| {
        IconLibraryError::Image {
            path: icon_path.to_path_buf(),
            message: format!(
                "cannot blend {}x{} base and {}x{} icon into {width}x{height}",
                base_w, base_h, icon_w, icon_h
            ),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoit_int_matches_leading_number_parsing() {
        assert_eq!(autoit_int("123"), 123);
        assert_eq!(autoit_int("  -45abc"), -45);
        assert_eq!(autoit_int("+7"), 7);
        assert_eq!(autoit_int("abc"), 0);
        assert_eq!(autoit_int(""), 0);
        assert_eq!(autoit_int("0"), 0);
    }

    #[test]
    fn template_arrays_contain_source_values_and_classify_case_insensitively() {
        assert_eq!(icon_category("Product"), Some(IconCategory::Products));
        assert_eq!(icon_category("product"), Some(IconCategory::Products));
        assert_eq!(
            icon_category("FarmBuilding_Arctic"),
            Some(IconCategory::Farms)
        );
        assert_eq!(
            icon_category("FactoryBuilding7_BuildPermit"),
            Some(IconCategory::Factories)
        );
        assert_eq!(icon_category("GuildhouseItem"), Some(IconCategory::Items));
        assert_eq!(icon_category("TradeShip"), Some(IconCategory::Vehicles));
        assert_eq!(
            icon_category("PublicServiceBuilding"),
            Some(IconCategory::Public)
        );
        assert_eq!(icon_category("Farmfield"), None);
        assert_eq!(icon_category("ProductionChain"), None);
        assert_eq!(icon_category(""), None);
        for template in TEMPLATES_PRODUCTS {
            assert_eq!(icon_category(template), Some(IconCategory::Products));
        }
    }

    #[test]
    fn formatting_helpers_are_case_insensitive_like_autoit() {
        assert_eq!(replace_ci("a.PNG_b.png", ".png", "*.dds"), "a*.dds_b*.dds");
        assert!(contains_ci("Icon_0.PNG", "_0.png"));
        assert!(!contains_ci("Icon_1.PNG", "_0.png"));
        let upper = replace_ci("C:/Path/Icon.DDS", ".dds", ".png");
        assert_eq!(upper, "C:/Path/Icon.png");
    }
}
