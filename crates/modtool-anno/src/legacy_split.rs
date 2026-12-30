//! Direct Rust port of the original `AssetSplit.exe` (`BaseAssetFixer`).
//!
//! The authoritative source is the ILSpy 11 output
//! `_research/extracted/ilspy/AssetSplit/AssetSplit.decompiled.cs` (line
//! numbers below refer to that file; the user-supplied
//! `BaseAssetFixer/Program.cs` contains the same code). Intended legacy
//! selection/output semantics are preserved, while original C# defects are
//! fixed rather than reproduced; every deliberate change is listed below.
//!
//! # Pipeline (C# `Main`, lines 227-475)
//!
//! 1. Parse options: `<source> <out> <lang> [-c] [-f] [-t] [-y] [-u[:file]]
//!    [-g:GUID] [-m]` ([`parse_legacy_args`], [`LegacySplitOptions::from_legacy_args`]).
//! 2. Prepare the output root. `-y` maps to [`OverwritePolicy::ReplaceOutputRoot`]
//!    (legacy deletes the whole folder); the default is
//!    [`OverwritePolicy::FailIfNotEmpty`].
//! 3. Extract assets (`extract_assets`, lines 627-722): walk `//Assets/Asset`
//!    in document order and select when `<Template>` contains any template
//!    list entry as a substring, or when `<BaseAssetGUID>` is non-empty.
//!    `-g:GUID` selects a single asset by `Values/Standard/GUID` and, with
//!    `-f`, recursively extracts its base chain. Assets with a base GUID go
//!    to `<out>/BaseAssetGUID/`.
//! 4. Merge fixlist templates (`Main` lines 355-409 + `FixFile` lines
//!    477-581 + `findAllNodes` lines 792-823): assets whose direct
//!    `<Template>` is one of the 67 [`FIXLIST`] templates are rebuilt from
//!    the template `<Properties>`, filled from `properties.xml`
//!    `DefaultValues`, then scalar values are copied from the extracted file.
//! 5. `-f` dependency fixing (`Main` lines 410-443): every file in
//!    `BaseAssetGUID/` is merged onto the matching top-level
//!    `<BaseGUID> [*.xml` base file and written to the top level. Files
//!    containing `PaMSy` are skipped, as in C#. Missing base chains needed by
//!    `-f` are extracted first, and the fix pass repeats to a fixpoint (C#
//!    only recursed in `-g` mode and made a single directory-order pass).
//! 6. Format top-level files (`formatXML` lines 830-957): strip every
//!    `<VectorElement>`, optionally insert localized comments (`-c`), and
//!    fill `Cost/Costs/Item[1..6]` with the hard-coded `<Ingredient>` GUIDs.
//! 7. `-m` modtool mode: special templates are copied into sibling folders
//!    during extraction (`xmlSaveToFolders` lines 724-790) and every formatted
//!    top-level `<ModOp>` is accumulated into a `collection.xml`.
//! 8. `-t`: move formatted top-level files into `<out>/<Template>/`.
//!
//! `src_folder` in C# is a single folder or the current directory after RDA
//! extraction; [`LocalSource`] instead names the four input XML files
//! explicitly. The file-based `rdaExtract` step is intentionally not run
//! here: [`plan_local_source`] reports which files are missing and
//! [`RDA_EXTRACT_FILTER`] is the exact filter string the legacy program used,
//! so a CLI can prepare the files with `extract-latest` and call this module
//! again. The legacy post-run shuffling of CWD files into `..\source_xml`
//! (lines 446-472) and the `fixer.txt` progress side channel are not part of
//! this module.
//!
//! # Original C# defects fixed in this port
//!
//! Project rule: original AssetSplit bugs are not carried into the Rust port.
//! Each fix below has a dedicated English test.
//!
//! * **`findAllNodes` duplicated/incorrect paths** (C# lines 792-823): the C#
//!   recursion re-selected all same-name siblings on every call, so a group of
//!   N same-name elements emitted every child path N times (and `FixFile`
//!   repeated replacements). [`find_all_nodes`] walks each node once and emits
//!   each legitimate indexed path (`Name`, `Name[2]`, ...) exactly once.
//! * **`FixFile` indexed-sibling gap** (lines 498-536): for a missing path such
//!   as `Item[3]/Value`, C# created one `Item` and selected `Item[last()]`, so
//!   values for later siblings were silently lost when an earlier sibling had
//!   no text leaves. [`fix_file`] now materializes siblings up to the requested
//!   ordinal before replacing the leaf.
//! * **`FixFile` took the ModOp GUID from the wrong `Standard`** (lines
//!   575-579): C# used the document-wide first `//Standard/GUID`, so a nested
//!   `Standard` before the asset's own `Values/Standard` could rewrite the
//!   wrapper GUID incorrectly. [`fix_file`] now reads the direct
//!   `Asset/Values/Standard/GUID` path.
//! * **Asset fields read from nested descendants** (lines 686-689): C#
//!   `xmlGetValue(clone, "//Template")`, `//BaseAssetGUID` and
//!   `//Values/Standard/GUID|Name` could pick a same-named element nested
//!   inside another property. Extraction, selection and
//!   [`scan_template_selection`] now read the direct asset child paths. On the
//!   live 2026 data this reclassifies 93 `BaseAssetGUID` definitions that
//!   contain nested `Template` elements (e.g. `CharacterNotification`) from a
//!   bogus template name to no template; selection counts and output files are
//!   unchanged.
//! * **`-m` silently ignored `-u:file`** (lines 253-269): an explicit custom
//!   template list is now honored in modtool mode too. The default remains the
//!   bundled `..\res\used_templates.txt` for both modes.
//! * **`-c` comment hyphen runs** (lines 879-884): C# replaced `--` once, so a
//!   run such as `---` still left `--`; `CreateComment` then threw (and the
//!   stale `newChild` could be inserted elsewhere). The sanitizer now collapses
//!   hyphen runs until none remain, so the comment is emitted legally.
//! * **Normal-mode `-f` silently failed for unselected bases** (lines 410-443
//!   and 690-718): C# only recursed into `BaseAssetGUID` chains in the `-g`
//!   branch, and its single pass depended on directory order. This port now
//!   extracts any missing base chain needed by a `BaseAssetGUID` file before
//!   the merge/fix stages (counted in
//!   [`LegacySplitSummary::dependency_bases_extracted`]) and runs the `-f` pass
//!   to a fixpoint, so chains resolve regardless of filename order.
//! * **Silent missing dependencies**: unresolved base assets/base files, a
//!   missing `-g` GUID, and a missing `BaseAssetGUID` on a derived file now
//!   produce summary warnings instead of silently producing no output. The
//!   explicit `PaMSy` skip remains a documented compatibility exception.
//!
//! # Safety fixes and other deliberate deviations
//!
//! * Paths are validated with [`modtool_core::path::SafeRelativePath`];
//!   generated names sanitize the GUID as well as the display name. `-m`
//!   writes outside `<out>` only beneath an explicit
//!   [`ModToolTargets::sibling_root`], and `collection.xml` goes to an
//!   explicit [`ModToolTargets::collection_path`] instead of the working
//!   directory.
//! * The output root and all input files are validated and parsed before an
//!   existing output root is deleted (C# deletes first). The output root may
//!   not be a filesystem root, the working directory (or an ancestor), or an
//!   ancestor of a source XML file.
//! * `-none` really disables localization. In C# `modtool_language` is always
//!   `"texts_" + lang + ".xml"`, so the `!= "none"` checks were always true
//!   and `none` tried to load `texts_none.xml`. Use [`Language::None`].
//! * A missing explicit `-u:file` is an error; legacy silently created the
//!   file with the 131 built-in entries. [`TemplateList::Builtin`] exposes
//!   that fallback list explicitly.
//! * `-g` base recursion tracks visited GUIDs, so a `BaseAssetGUID` cycle is
//!   reported instead of overflowing the stack.
//! * `-g:GUID` is a literal text comparison against
//!   `Values/Standard/GUID`. C# concatenated the raw argument into an XPath
//!   predicate, which numerically compared digit strings and threw on
//!   non-numeric input.
//! * Missing directories (`Templates`, `Properties`), missing
//!   `assets.xml` roots, malformed documents and missing fixlist paths are
//!   handled without panics. C# dereferenced several of those (`InnerText`
//!   on a missing node); this port records a warning and continues wherever
//!   continuing is well-defined.
//! * Directory order is deterministic. C# `FileList` returned OS directory
//!   order for the merge step, `-f`, `formatXML` and `collection.xml`; this
//!   port processes top-level files and `BaseAssetGUID` files in sorted
//!   filename order. Sorted order keeps output deterministic; the `-f`
//!   fixpoint below makes dependency chain resolution independent of it.
//! * The `-f` `PaMSy` skip tests the output file name instead of the full
//!   path, so a directory literally named `PaMSy` does not silently disable
//!   dependency fixing.
//! * Non-modtool extraction reads the bundled `res/used_templates.txt`
//!   (139 lines) by default. C# looked for `used_templates.txt` in the
//!   working directory and, when absent, wrote the 131-entry built-in array
//!   there. Both lists are available explicitly ([`TemplateList::Bundled`]
//!   and [`TemplateList::Builtin`]); this port never writes into the CWD. An
//!   explicit `-u:file` is honored in `-m` mode as well (C# silently ignored
//!   it there); the default remains the bundled res list in both modes.
//! * `-h` / too-few-arguments return [`LegacySplitError::Help`] with a usage
//!   line; the banner and long help text are left to the CLI layer.
//! * `-t` refuses a template name that is not one safe path component
//!   (traversal, reserved names, separators) instead of creating or moving to
//!   an attacker-selected directory. A missing/empty template leaves the file
//!   in `<out>` with a warning (C# crashed or moved the file onto itself).
//! * C# `translate` used `Dictionary.Add` and crashed on duplicate text GUIDs;
//!   this port lets the last value win. Direct text values of the wrong shape
//!   are skipped instead of throwing.
//! * The serializer below reproduces `.NET Framework XmlDocument.Save(string)`
//!   output (`CRLF`, two-space indentation, no XML declaration, `<X />`
//!   empty elements, attribute canonicalization; verified against .NET 4.x).
//!   `ImportNode` makes imported empty elements self-closing in C# (verified
//!   for source `<X></X>` and clone-then-import, i.e. extraction and template
//!   property imports), which matches this writer. One visible difference
//!   remains: C# renders an element that was non-empty at load and becomes
//!   empty by child removal as an explicit open/close pair on two indented
//!   lines (e.g. a vector-only container after `formatXML` removing its
//!   `<VectorElement>`), and keeps an untouched wrapper `<Values>`/`<ModOps>`
//!   explicit; this writer always emits `<X />`. The documents are
//!   semantically identical; 438,109 of the 438,115 empty tags in the live
//!   2026 assets.xml are self-closing.
//! * Hyphen runs in comments are collapsed until no `--` remains, so a run
//!   such as `---` produces a legal comment instead of the C# single-pass
//!   result that made `CreateComment` throw (and could then re-insert the
//!   previous comment node elsewhere). Comment construction is still guarded:
//!   if content is somehow not a legal XML comment it is skipped, never
//!   allowed to move a stale comment.
//! * A comment that would be inserted after the root element (only possible if
//!   the root name were in the property-name set) is skipped: this serializer
//!   writes the root subtree only, so such a comment would be invisible in the
//!   file despite being counted. Real roots are `ModOps`, which never matches.
//! * Processing instructions / raw recovered markup inside an asset subtree
//!   are not imported by [`fix_file`] or wrapper construction; C# kept them.
//!   Audited: the live assets, templates and properties XML contain zero
//!   processing instructions, comments and CDATA sections; comments and CDATA
//!   are imported/preserved when present. A newline in a display name is
//!   sanitized to `_` exactly like C# `Path.GetInvalidFileNameChars`.
//! * Name truncation counts Unicode scalar values rather than UTF-16 code
//!   units (C# `Substring(0, 64)` can split a surrogate pair). For the ASCII
//!   and Latin game names this is identical; comment truncation at 128 is
//!   exact because comment text is restricted to U+0020..U+00FF first.
//!
//! # Preserved legacy compatibility semantics (audited, not defects)
//!
//! * Template selection keeps the legacy `Template.Contains(value)` substring
//!   test plus the `BaseAssetGUID` shortcut, and an empty list selects nothing.
//!   This is AssetSplit's intended selection contract (and the basis of the
//!   real-data evidence: 11,684 matches with the bundled list); switching to
//!   exact matching would change which assets the tool extracts.
//! * The 67-template fixlist, `DefaultValues` filling, scalar-only `FixFile`
//!   replacement (attributes are not copied; audited: the live assets,
//!   templates and properties XML contain zero attributes and no mixed-content
//!   leaves), `Item/VectorElement` removal, `Cost/Costs/Item[1..6]` Ingredient
//!   tables and the `-c` property-name/translation heuristics are deliberate
//!   legacy behavior.
//! * `-f` still skips files containing `PaMSy` (an explicit C# exception for
//!   system profile/template chains).
//! * `BaseAssetGUID/` files are raw scratch extractions: not merged, not
//!   formatted, not moved by `-t`, not included in `collection.xml`.
//! * Modtool sibling-folder copies are written from the extraction document
//!   before merge/format (the C# `xmlSaveToFolders` order), so they retain the
//!   raw form; `collection.xml` holds the formatted ModOps.
//! * `-m` writes only to the explicit `sibling_root` / `collection_path`; the
//!   legacy CWD shuffling into `..\source_xml` and the `fixer.txt` progress
//!   file remain out of scope.
//!
//! # Real examples
//!
//! `AssetSplit "<Anno dir>" out english -c -f -t` is
//! [`LegacySplitOptions::from_legacy_args`] + [`run_legacy_split`].
//! `-m -f` is the same call with `Some(ModToolTargets { sibling_root,
//! collection_path })`; legacy used `sibling_root = parent(out)` and
//! `collection_path = cwd/collection.xml`, which the caller must now pass
//! explicitly.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::SafeRelativePath;
use serde::Serialize;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Legacy constants (Program.cs lines 140-167, 832-833, 724-790)
// ---------------------------------------------------------------------------

/// The 67 templates rebuilt from `templates.xml` + `properties.xml` (C#
/// `fixlist`, lines 140-149).
pub const FIXLIST: [&str; 67] = [
    "Guildhouse",
    "SlotFactoryBuilding7",
    "WarShip",
    "TradeShip",
    "CultureBuilding",
    "FactoryBuilding7",
    "StreetBuilding",
    "HarborWarehouse7",
    "Warehouse",
    "HarborLandingStage7",
    "OilPumpBuilding",
    "HarborOffice",
    "FarmBuilding",
    "QuestItem",
    "PublicServiceBuilding",
    "PowerplantBuilding",
    "HarborWarehouseStrategic",
    "HarborDepot",
    "FreeAreaBuilding",
    "HeavyFreeAreaBuilding",
    "Product",
    "HeavyFactoryBuilding",
    "PublicServiceBuildingWithBus",
    "Market",
    "CityInstitutionBuilding",
    "Shipyard",
    "HarborBuildingAttacker",
    "RepairCrane",
    "CultureBuildingColony",
    "BuildPermitBuilding",
    "BuildPermitModules",
    "ItemSpecialAction",
    "GuildhouseItem",
    "TownhallItem",
    "CultureItem",
    "ShipSpecialist",
    "DivingBellShip",
    "VehicleItem",
    "HarborOfficeItem",
    "FactoryBuilding7_Arctic",
    "FreeAreaBuilding_Arctic",
    "FarmBuilding_Arctic",
    "Monument_with_Shipyard",
    "AirShip",
    "HeavyFreeAreaBuilding_Arctic",
    "Heater_Arctic",
    "SlotFactoryBuilding7_Arctic",
    "TradeShipPermit",
    "ResearchCenter",
    "BuffFactoryModule",
    "CityInstitutionBuilding_Africa",
    "WorkAreaRiverBuilding",
    "ItemSet",
    "FactoryBuilding7_BuildPermit",
    "HarborLandingStage7_BuildPermit",
    "DocklandModuleRepair",
    "DocklandModule",
    "HarborOrnament",
    "Restaurant",
    "TowerRestaurant",
    "Multifactory",
    "FreeAreaRecipeBuilding",
    "FreeAreaBuilding_BuildPermit",
    "FarmBuilding_BuildPermit",
    "Hacienda",
    "VisitorPier",
    "VisitorPierColony",
];

/// The 131 fallback templates compiled into AssetSplit (C# `templates_used`,
/// lines 151-167). Only used when the legacy program had to create a missing
/// `used_templates.txt`; exposed here as [`TemplateList::Builtin`].
pub const TEMPLATES_USED: [&str; 131] = [
    "Skin",
    "Slot",
    "Street",
    "Projectile",
    "WorkAreaSlot",
    "HarborWarehouseSlot7",
    "FeatureUnlock",
    "River",
    "Guildhouse",
    "SlotFactoryBuilding7",
    "WorkArea",
    "WarShip",
    "TradeShip",
    "ExplodingProjectile",
    "CultureBuilding",
    "FactoryBuilding7",
    "StreetBuilding",
    "HarborWarehouse7",
    "Warehouse",
    "QuestLighthouse",
    "HarborLandingStage7",
    "OilPumpBuilding",
    "HarborOffice",
    "AssetPool",
    "FarmBuilding",
    "Farmfield",
    "QuestItem",
    "Tree",
    "PublicServiceBuilding",
    "PowerplantBuilding",
    "HarborWarehouseStrategic",
    "HarborDepot",
    "FreeAreaBuilding",
    "HeavyFreeAreaBuilding",
    "Product",
    "HeavyFactoryBuilding",
    "ResidenceBuilding",
    "PublicServiceBuildingWithBus",
    "Market",
    "Monument",
    "CityInstitutionBuilding",
    "Shipyard",
    "HarborBuildingAttacker",
    "RepairCrane",
    "Fertility",
    "ResidenceBuilding7_Colony",
    "OrnamentalBuilding",
    "OrnamentalModule",
    "WorkforceConnector",
    "CultureBuildingColony",
    "BuildPermitBuilding",
    "BuildPermitModules",
    "ItemSpecialAction",
    "GuildhouseItem",
    "TownhallItem",
    "VehicleBuff",
    "GuildhouseBuff",
    "TownhallBuff",
    "CultureItem",
    "ShipSpecialist",
    "DivingBellShip",
    "ResidenceBuilding7_Arctic",
    "RewardItemPool",
    "VehicleItem",
    "HarborOfficeItem",
    "PopulationLevel7",
    "FactoryBuilding7_Arctic",
    "FreeAreaBuilding_Arctic",
    "FarmBuilding_Arctic",
    "Monument_with_Shipyard",
    "ProductionChain",
    "ConstructionCategory",
    "RewardPool",
    "AirShip",
    "ResidenceBuilding7_BuildPermit",
    "IrrigationPropagationSource",
    "HeavyFreeAreaBuilding_Arctic",
    "Heater_Arctic",
    "SlotFactoryBuilding7_Arctic",
    "Portrait",
    "WorkAreaRiverSlot",
    "TradeShipPermit",
    "ResearchCenter",
    "BuffFactoryModule",
    "ProgressLevel",
    "CityInstitutionBuilding_Africa",
    "ProductStorageList",
    "WorkAreaRiverBuilding",
    "ProgressBalancing",
    "ItemSet",
    "HarbourOfficeBuff",
    "FactoryBuilding7_BuildPermit",
    "Godlike",
    "ItemEffectTargetPool",
    "HarborLandingStage7_BuildPermit",
    "TradeContractFeature",
    "DocklandModuleRepair",
    "DocklandModule",
    "HarborOrnament",
    "Recipe",
    "Restaurant",
    "TowerRestaurant",
    "Multifactory",
    "FreeAreaRecipeBuilding",
    "Target",
    "FreeAreaBuilding_BuildPermit",
    "FarmBuilding_BuildPermit",
    "Hacienda",
    "AdditionalModule",
    "RecipeFarm",
    "BuffFactoryCulture",
    "IrrigationPropagationSourceNoSlot",
    "Palace",
    "PalaceModule",
    "ConstructionMenu",
    "WorkforceMenu",
    "CultureBuff",
    "PalaceMinistry",
    "ResidenceBuilding-Unique",
    "ProductList",
    "Busstop",
    "ResidenceBuilding7_Hotel",
    "DocklandPierModule",
    "DocklandItemModule",
    "DocklandStorageModule",
    "DocklandMain",
    "Profile_3rdParty_ItemCrafter",
    "VisitorPier",
    "VisitorPierColony",
    "Trigger",
    "FeatureUnlock",
];

/// The bundled `ModTool/res/used_templates.txt`, embedded so the default list
/// does not depend on a working directory. Modtool mode read this same file
/// as `..\res\used_templates.txt` (C# lines 253-274).
pub const BUNDLED_USED_TEMPLATES: &str =
    include_str!("../../../ModTool_5.5/ModTool/res/used_templates.txt");

/// Exact RDA extraction filter passed by C# `Main` line 311. A CLI that uses
/// `extract-latest` instead of `rdaExtract` should use this string so the
/// files land next to each other.
pub const RDA_EXTRACT_FILTER: &str = "data/config/export/main/asset/properties.xml;data/config/export/main/asset/templates.xml;data/config/export/main/asset/assets.xml;data/config/gui/texts_";

/// `<Ingredient>` GUIDs for `Cost/Costs/Item[1..6]` when
/// `Building/AssociatedRegions` contains `Africa` (C# `formatXML` `array`,
/// line 832).
pub const COST_GUIDS_AFRICA: [&str; 6] = [
    "1010017", "114356", "114402", "1010207", "1010218", "1010196",
];

/// `<Ingredient>` GUIDs for `Cost/Costs/Item[1..6]` otherwise (C# `array2`,
/// line 833).
pub const COST_GUIDS_DEFAULT: [&str; 6] = [
    "1010017", "1010196", "1010205", "1010218", "1010207", "1010202",
];

/// Folder holding extracted `BaseAssetGUID` assets (C# hard-coded name).
pub const BASE_ASSET_FOLDER: &str = "BaseAssetGUID";

/// Legacy usage line. C# emitted longer `ShortHelp`/`LongHelp` texts and
/// exited 1; this port returns [`LegacySplitError::Help`] with this summary.
pub const LEGACY_USAGE: &str =
    "AssetSplit <source> <out> <lang> [-c] [-f] [-t] [-y] [-u:file] [-g:GUID] [-m]";

// ---------------------------------------------------------------------------
// Public option and report types
// ---------------------------------------------------------------------------

/// Language selection. C# built `texts_<lang>.xml` from the third positional
/// argument; `none` was meant to disable localization but never matched
/// (see the module docs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Language {
    /// No texts file: display names come from `<Name>` and `-c` inserts no
    /// comments. Replaces the broken legacy `-none` path.
    None,
    /// `texts_<name>.xml` inside the source folder, e.g. `Named("english")`.
    Named(String),
    /// Explicit texts XML path.
    File(PathBuf),
}

impl Language {
    /// Legacy `<lang>` token: `"none"` disables language handling; anything
    /// else becomes `texts_<lang>.xml`.
    pub fn from_legacy(arg: &str) -> Self {
        if arg == "none" {
            Self::None
        } else {
            Self::Named(arg.to_owned())
        }
    }

    /// Texts file for this language beneath `root`, if the language is active.
    pub fn texts_path(&self, root: &Path) -> Option<PathBuf> {
        match self {
            Self::None => None,
            Self::Named(name) => Some(root.join(format!("texts_{name}.xml"))),
            Self::File(path) => Some(path.clone()),
        }
    }
}

/// Explicit local inputs consumed by the legacy pipeline. The legacy program
/// expected `assets.xml`, `templates.xml`, `properties.xml` and
/// `texts_<lang>.xml` in one `src_folder`; the live retail extraction keeps
/// them in different archives, so callers may name each file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSource {
    pub assets: PathBuf,
    pub templates: PathBuf,
    pub properties: PathBuf,
    /// `None` when localization is disabled (`-none`).
    pub texts: Option<PathBuf>,
}

impl LocalSource {
    /// Paths that the legacy program would use inside one folder (without
    /// checking that they exist).
    pub fn from_folder(root: &Path, language: &Language) -> Self {
        Self {
            assets: root.join("assets.xml"),
            templates: root.join("templates.xml"),
            properties: root.join("properties.xml"),
            texts: language.texts_path(root),
        }
    }
}

/// Result of inspecting a legacy `<source>` folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourcePlan {
    /// Local XML files are present; the pipeline can run.
    Ready(LocalSource),
    /// The folder exists but local XML files are missing. An Anno install
    /// needs the RDA extraction step (C# `rdaExtract`) before this module can
    /// run; `filter` is the legacy filter string to pass to `extract-latest`.
    NeedsRdaExtract {
        root: PathBuf,
        missing: Vec<String>,
        filter: &'static str,
    },
}

/// Template list for normal extraction (C# `-u[:file]`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TemplateList {
    /// Bundled `ModTool/res/used_templates.txt` (139 lines, including the
    /// literal `[eof]` line shipped in that file; it is harmless as a
    /// substring). This is the default.
    #[default]
    Bundled,
    /// The 131-entry `templates_used` array compiled into AssetSplit.
    Builtin,
    /// Lines read from an explicit file (`-u:file`). Blank lines and
    /// whitespace are preserved; a blank line therefore matches every asset,
    /// exactly like C# `string.Contains("")`.
    File(PathBuf),
    /// Caller-provided lines.
    Lines(Vec<String>),
}

impl TemplateList {
    /// Resolve the list to its lines (C# `File.ReadAllLines` semantics).
    pub fn load(&self) -> Result<Vec<String>, LegacySplitError> {
        match self {
            Self::Bundled => Ok(bundled_used_templates()),
            Self::Builtin => Ok(builtin_used_templates()),
            Self::File(path) => {
                if !path.is_file() {
                    return Err(LegacySplitError::MissingTemplateList(path.clone()));
                }
                let text = fs::read_to_string(path).map_err(|source| LegacySplitError::Io {
                    path: path.clone(),
                    source,
                })?;
                Ok(split_csharp_lines(&text))
            }
            Self::Lines(lines) => Ok(lines.clone()),
        }
    }
}

/// How an existing output root is handled (`-y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverwritePolicy {
    /// Fail when the output folder contains any entry (legacy default).
    #[default]
    FailIfNotEmpty,
    /// Delete a non-empty output folder before writing (legacy `-y`).
    ReplaceOutputRoot,
}

/// Explicit locations for `-m` modtool mode. Legacy used `modtool_out\..` for
/// the sibling folders and the current directory for `collection.xml`; both
/// must be supplied here so nothing is written outside `<out>` implicitly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModToolTargets {
    /// Root for `RewardPool/`, `_lEffects/`, `_lResidents/org/`, ... (legacy:
    /// the parent of `<out>`).
    pub sibling_root: PathBuf,
    /// Destination of the accumulated `collection.xml` (legacy:
    /// `<cwd>/collection.xml`).
    pub collection_path: PathBuf,
}

/// Parsed legacy command line (`Main` lines 227-274).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyArgs {
    pub source_root: PathBuf,
    pub out_dir: PathBuf,
    pub language: Language,
    /// `-c`: insert translated comments in `formatXML`.
    pub comments: bool,
    /// `-f`: write complete assets and fix `BaseAssetGUID` dependencies.
    pub fix: bool,
    /// `-t`: move formatted files into `<out>/<Template>/`.
    pub template_folders: bool,
    /// `-y`: replace a non-empty output folder.
    pub overwrite: bool,
    /// `-u:file`, or the default bundled list.
    pub templates: TemplateList,
    /// `-g:GUID`; an empty `-g:` is treated as absent, like C#.
    pub guid_only: Option<String>,
    /// `-m`.
    pub modtool: bool,
}

/// Everything [`run_legacy_split`] needs.
#[derive(Debug, Clone)]
pub struct LegacySplitOptions {
    /// Explicit local XML inputs (see [`LocalSource`]).
    pub source: LocalSource,
    /// Output folder (`<out>`). Must not be a filesystem root, the current
    /// directory (or an ancestor), or an ancestor of a source XML file.
    pub out_dir: PathBuf,
    /// Template list for normal extraction (`-u[:file]` / default).
    pub templates: TemplateList,
    /// `-c`.
    pub comments: bool,
    /// `-f`.
    pub fix: bool,
    /// `-t`.
    pub template_folders: bool,
    /// `-y`.
    pub overwrite: OverwritePolicy,
    /// `-g:GUID`. `Some("")` behaves like `None` (C# checks `Length > 0`).
    pub guid_only: Option<String>,
    /// `-m`; `None` disables modtool mode.
    pub modtool: Option<ModToolTargets>,
}

impl LegacySplitOptions {
    /// Options with defaults for everything except the two required paths.
    pub fn new(source: LocalSource, out_dir: impl Into<PathBuf>) -> Self {
        Self {
            source,
            out_dir: out_dir.into(),
            templates: TemplateList::Bundled,
            comments: false,
            fix: false,
            template_folders: false,
            overwrite: OverwritePolicy::FailIfNotEmpty,
            guid_only: None,
            modtool: None,
        }
    }

    /// Parse `AssetSplit <source> <out> <lang> ...` and resolve a local
    /// source folder. When the source is an Anno install that still needs RDA
    /// extraction, returns [`LegacySplitError::RdaExtractionRequired`] with
    /// the legacy filter; extract the files, then call again with the folder
    /// (or build [`LegacySplitOptions`] directly from a [`LocalSource`]).
    pub fn from_legacy_args(
        args: &[String],
        modtool_targets: Option<ModToolTargets>,
    ) -> Result<Self, LegacySplitError> {
        let parsed = parse_legacy_args(args)?;
        let source = match plan_local_source(&parsed.source_root, &parsed.language) {
            SourcePlan::Ready(source) => source,
            SourcePlan::NeedsRdaExtract {
                root,
                missing,
                filter,
            } => {
                return Err(LegacySplitError::RdaExtractionRequired {
                    root,
                    missing,
                    filter,
                });
            }
        };
        parsed.into_options(source, modtool_targets)
    }

    /// Run the full pipeline on the configured local source files.
    pub fn run(&self) -> Result<LegacySplitSummary, LegacySplitError> {
        run_legacy_split(self)
    }
}

impl LegacyArgs {
    /// Build runnable options once local source files are available.
    ///
    /// `-m` requires `modtool_targets`; legacy's implicit `..` / CWD targets
    /// are deliberately not inferred here.
    pub fn into_options(
        self,
        source: LocalSource,
        modtool_targets: Option<ModToolTargets>,
    ) -> Result<LegacySplitOptions, LegacySplitError> {
        let modtool = if self.modtool {
            Some(modtool_targets.ok_or(LegacySplitError::ModToolTargetsRequired)?)
        } else {
            None
        };
        Ok(LegacySplitOptions {
            source,
            out_dir: self.out_dir,
            templates: self.templates,
            comments: self.comments,
            fix: self.fix,
            template_folders: self.template_folders,
            overwrite: if self.overwrite {
                OverwritePolicy::ReplaceOutputRoot
            } else {
                OverwritePolicy::FailIfNotEmpty
            },
            guid_only: self.guid_only,
            modtool,
        })
    }

    /// Inspect `source_root` for the XML files the pipeline needs.
    pub fn plan_source(&self) -> SourcePlan {
        plan_local_source(&self.source_root, &self.language)
    }
}

/// Report returned by [`run_legacy_split`] / [`run_legacy_split_with_document`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LegacySplitSummary {
    /// `//Assets/Asset` definitions visited in normal mode. `-g` does not
    /// iterate definitions, so this stays 0 there.
    pub assets_scanned: usize,
    /// Assets selected by the template list (normal mode) or located by the
    /// recursive `-g` lookup (each located asset in the base chain counts).
    pub assets_matched: usize,
    /// Whether an existing non-empty output root was deleted (`-y`).
    pub output_root_replaced: bool,
    /// Files written to `<out>/` during extraction (not `-f` outputs).
    pub extracted_top_level: usize,
    /// Files written to `<out>/BaseAssetGUID/`.
    pub extracted_base_asset: usize,
    /// Base-chain assets extracted only because `-f` needed them while
    /// completing dependencies. C# extracted such bases only in `-g` mode and
    /// silently left derived assets unfixed when the base was not selected.
    pub dependency_bases_extracted: usize,
    /// Fixlist assets rebuilt from templates, properties and scalar values.
    pub merged_template_assets: usize,
    /// Derived assets written to `<out>/` by `-f` dependency fixing.
    pub fixed_dependencies: usize,
    /// Top-level files processed by `formatXML` (before `-t` moves).
    pub formatted_files: usize,
    /// Comments inserted by `-c`.
    pub comments_inserted: usize,
    /// `<VectorElement>` nodes removed by `formatXML`.
    pub vector_elements_removed: usize,
    /// `<Ingredient>` nodes appended by `formatXML`.
    pub ingredients_added: usize,
    /// Files moved into `<out>/<Template>/` by `-t`.
    pub template_folder_moves: usize,
    /// Files written to modtool sibling folders during extraction.
    pub sibling_folder_writes: usize,
    /// `<ModOp>` nodes imported into `collection.xml`.
    pub collection_modops: usize,
    /// Non-fatal conditions encountered while processing malformed or
    /// incomplete input (the legacy program crashed or silently skipped).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Result of [`scan_template_selection`]: the normal-mode selection logic
/// without writing anything. Useful as a CLI preview and for real-data tests.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TemplateSelectionReport {
    pub assets_scanned: usize,
    pub matched: usize,
    pub matched_with_base_asset_guid: usize,
    pub matched_without_guid: usize,
    /// Matched assets keyed by the direct `<Template>` child text used for
    /// selection, or the empty string when the asset has no direct Template
    /// (including BaseAssetGUID-only assets). C# used `//Template`, which could
    /// pick a nested Template; the port uses the direct child path.
    pub per_template: BTreeMap<String, usize>,
}

/// Detailed result of one [`fix_file`] call (C# `FixFile`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FixFileReport {
    /// Unique paths emitted by [`find_all_nodes`]. C#'s duplicate-sibling
    /// entries are fixed; each legitimate indexed path appears once.
    pub paths: usize,
    /// Paths skipped because they were empty, contained `BaseAssetGUID`, or
    /// could not be resolved in the base/fix documents.
    pub paths_skipped: usize,
    /// Paths whose missing base chain was created. Indexed gaps are
    /// materialized up to the requested ordinal (C# created only one sibling
    /// and selected `[last()]`, losing values when an earlier sibling had no
    /// text leaves).
    pub paths_created: usize,
    /// Successful leaf replacements.
    pub replacements: usize,
    /// `<VectorElement>` children of any `<Item>` removed from the base.
    pub vector_elements_removed: usize,
    /// Whether the `<ModOp>` `GUID` attribute was rewritten from
    /// `Standard/GUID`.
    pub guid_attribute_updated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Detailed result of one [`format_document`] call (C# `formatXML`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FormatReport {
    pub vector_elements_removed: usize,
    pub comments_inserted: usize,
    pub ingredients_added: usize,
    /// Text of `//Asset/Template` (used by `-t`); `None` when missing.
    pub template: Option<String>,
}

/// Errors from the legacy pipeline.
#[derive(Debug, Error)]
pub enum LegacySplitError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("XML error: {0}")]
    Xml(#[from] XmlError),
    #[error("cannot parse {path}: {source}")]
    XmlFile {
        path: PathBuf,
        #[source]
        source: XmlError,
    },
    #[error("invalid legacy arguments: {0}")]
    Args(String),
    #[error("{0}")]
    Help(&'static str),
    #[error("source XML file is missing: {0}")]
    MissingSource(PathBuf),
    #[error("source assets XML has no root element: {0}")]
    MissingRoot(PathBuf),
    #[error("template list file is missing: {0}")]
    MissingTemplateList(PathBuf),
    #[error(
        "output folder is not empty: {0}; pass -y / OverwritePolicy::ReplaceOutputRoot to replace it"
    )]
    OutputNotEmpty(PathBuf),
    #[error("refusing unsafe output root: {0}")]
    UnsafeOutputRoot(String),
    #[error("unsafe output path: {0}")]
    UnsafePath(String),
    #[error("unsafe template folder name: {0:?}")]
    UnsafeTemplateFolder(String),
    #[error(
        "modtool mode (-m) requires explicit ModToolTargets (sibling_root and collection_path)"
    )]
    ModToolTargetsRequired,
    #[error(
        "RDA extraction required: local source XMLs are missing in {root}: {missing:?}; extract with filter {filter:?}"
    )]
    RdaExtractionRequired {
        root: PathBuf,
        missing: Vec<String>,
        filter: &'static str,
    },
}

// ---------------------------------------------------------------------------
// CLI parsing and source planning
// ---------------------------------------------------------------------------

/// Parse the legacy command line. The first three arguments are always
/// `source`, `out`, `lang` (C# indexes `args[0..2]` literally); flags are
/// matched against every argument with `args.Contains` semantics, exactly like
/// C#, so the documented trailing positions and all AutoIt call sites work.
/// Unknown flags are ignored.
///
/// `-h` (alone) and fewer than three arguments return
/// [`LegacySplitError::Help`], mirroring C#'s help-and-exit-1 paths.
pub fn parse_legacy_args(args: &[String]) -> Result<LegacyArgs, LegacySplitError> {
    if args.len() == 1 && args[0] == "-h" {
        return Err(LegacySplitError::Help(LEGACY_USAGE));
    }
    if args.len() < 3 {
        return Err(LegacySplitError::Help(LEGACY_USAGE));
    }
    let flags = args;
    let has = |flag: &str| flags.iter().any(|arg| arg == flag);
    // C# uses `First(param => param.Contains("-g:"))` and removes the first
    // three characters. Only the documented `-g:VALUE` spelling is accepted
    // here; the same applies to `-u:FILE`.
    let guid_only = flags
        .iter()
        .find_map(|arg| arg.strip_prefix("-g:"))
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let modtool = has("-m");
    // C# Main lines 253-269 forced `-m` to `..\res\used_templates.txt` and
    // silently ignored `-u:file`. Fixed: an explicit custom list is honored in
    // both modes; the default is the bundled resource (same file as modtool's
    // `..\res\used_templates.txt`).
    let templates = match flags.iter().find_map(|arg| arg.strip_prefix("-u:")) {
        Some(path) => TemplateList::File(PathBuf::from(path)),
        None => TemplateList::Bundled,
    };
    Ok(LegacyArgs {
        source_root: PathBuf::from(&args[0]),
        out_dir: PathBuf::from(&args[1]),
        language: Language::from_legacy(&args[2]),
        comments: has("-c"),
        fix: has("-f"),
        template_folders: has("-t"),
        overwrite: has("-y"),
        templates,
        guid_only,
        modtool,
    })
}

/// Lines of the bundled `used_templates.txt` (default list).
pub fn bundled_used_templates() -> Vec<String> {
    split_csharp_lines(BUNDLED_USED_TEMPLATES)
}

/// `File.ReadAllLines` semantics: strips a UTF-8 BOM, splits on CRLF, LF or
/// lone CR, and does not add an empty line for a trailing newline.
fn split_csharp_lines(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\r' => {
                if characters.peek() == Some(&'\n') {
                    characters.next();
                }
                lines.push(std::mem::take(&mut current));
            }
            '\n' => lines.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// The 131-entry `templates_used` fallback array.
pub fn builtin_used_templates() -> Vec<String> {
    TEMPLATES_USED.iter().map(|s| (*s).to_owned()).collect()
}

/// Inspect a legacy `<source>` folder. Mirrors the C# distinction between a
/// local folder (`src_folder = <source>\`) and a game folder that needed RDA
/// extraction (`src_folder = .\`), but reports the missing local files instead
/// of extracting.
pub fn plan_local_source(root: &Path, language: &Language) -> SourcePlan {
    let source = LocalSource::from_folder(root, language);
    if !root.is_dir() {
        return SourcePlan::Ready(source);
    }
    let mut missing = Vec::new();
    if !source.assets.is_file() {
        missing.push("assets.xml".to_owned());
    }
    if !source.templates.is_file() {
        missing.push("templates.xml".to_owned());
    }
    if !source.properties.is_file() {
        missing.push("properties.xml".to_owned());
    }
    if let Some(texts) = &source.texts
        && !texts.is_file()
    {
        missing.push(
            texts
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| texts.display().to_string()),
        );
    }
    if missing.is_empty() {
        SourcePlan::Ready(source)
    } else {
        SourcePlan::NeedsRdaExtract {
            root: root.to_path_buf(),
            missing,
            filter: RDA_EXTRACT_FILTER,
        }
    }
}

// ---------------------------------------------------------------------------
// Public pipeline entry points
// ---------------------------------------------------------------------------

/// Run the full legacy pipeline, reading `options.source.assets` from disk.
pub fn run_legacy_split(
    options: &LegacySplitOptions,
) -> Result<LegacySplitSummary, LegacySplitError> {
    if !options.source.assets.is_file() {
        return Err(LegacySplitError::MissingSource(
            options.source.assets.clone(),
        ));
    }
    let bytes = fs::read(&options.source.assets).map_err(|source| LegacySplitError::Io {
        path: options.source.assets.clone(),
        source,
    })?;
    let assets = Document::parse_bytes(&bytes).map_err(|source| LegacySplitError::XmlFile {
        path: options.source.assets.clone(),
        source,
    })?;
    if assets.root_element().is_none() {
        return Err(LegacySplitError::MissingRoot(options.source.assets.clone()));
    }
    run_pipeline(options, &assets)
}

/// Same pipeline with an already-parsed `assets.xml` document. This is what a
/// long-lived CLI/cache can use to avoid re-parsing the 289 MB retail file,
/// and it lets tests exercise selection and extraction from one parse.
/// `options.source.assets` is still used for the output-root overlap check and
/// diagnostics, but is not re-read.
pub fn run_legacy_split_with_document(
    options: &LegacySplitOptions,
    assets: &Document,
) -> Result<LegacySplitSummary, LegacySplitError> {
    if assets.root_element().is_none() {
        return Err(LegacySplitError::MissingRoot(options.source.assets.clone()));
    }
    run_pipeline(options, assets)
}

fn run_pipeline(
    options: &LegacySplitOptions,
    assets: &Document,
) -> Result<LegacySplitSummary, LegacySplitError> {
    // ---- validate and parse every input before touching the output root ----
    for required in [&options.source.templates, &options.source.properties] {
        if !required.is_file() {
            return Err(LegacySplitError::MissingSource(required.clone()));
        }
    }
    if let Some(texts) = &options.source.texts
        && !texts.is_file()
    {
        return Err(LegacySplitError::MissingSource(texts.clone()));
    }
    let templates = options.templates.load()?;
    let templates_doc = load_document(&options.source.templates)?;
    let properties_doc = load_document(&options.source.properties)?;
    let translator = match &options.source.texts {
        Some(path) => read_translator(&load_document(path)?),
        None => HashMap::new(),
    };
    let property_names = read_property_names(&properties_doc);

    let out = validate_output_root(&options.out_dir, &options.source)?;
    let targets = match &options.modtool {
        Some(targets) => Some(validate_modtool_targets(targets)?),
        None => None,
    };
    let replaced = prepare_output_root(&out, options.overwrite)?;
    let (sibling_root, collection_path) = match targets {
        Some((sibling, collection)) => (Some(sibling), Some(collection)),
        None => (None, None),
    };

    let mut pipeline = Pipeline {
        options,
        out: &out,
        templates: &templates,
        translator: &translator,
        templates_doc: &templates_doc,
        properties_doc: &properties_doc,
        property_names: &property_names,
        sibling_root,
        collection_path,
        summary: LegacySplitSummary {
            output_root_replaced: replaced,
            ..LegacySplitSummary::default()
        },
        top_level: BTreeSet::new(),
        base_level: BTreeSet::new(),
    };
    pipeline.run(assets)?;
    Ok(pipeline.summary)
}

/// Support state for one run. Mirrors the C# static fields (`modtool_out`,
/// `modtool_templates_list`, `translator`, `prop_result`, `assets`) plus the
/// output file lists that C# re-read from disk with `FileList`.
struct Pipeline<'a> {
    options: &'a LegacySplitOptions,
    out: &'a Path,
    templates: &'a [String],
    translator: &'a HashMap<String, String>,
    templates_doc: &'a Document,
    properties_doc: &'a Document,
    property_names: &'a HashSet<String>,
    sibling_root: Option<PathBuf>,
    collection_path: Option<PathBuf>,
    summary: LegacySplitSummary,
    /// Top-level `*.xml` files (sorted; C# re-listed the directory).
    top_level: BTreeSet<String>,
    /// Files in `<out>/BaseAssetGUID/` (sorted).
    base_level: BTreeSet<String>,
}

impl Pipeline<'_> {
    fn warn(&mut self, message: impl Into<String>) {
        self.summary.warnings.push(message.into());
    }

    fn run(&mut self, assets: &Document) -> Result<(), LegacySplitError> {
        self.extract(assets)?;
        if self.options.fix {
            self.ensure_fix_bases(assets)?;
        }
        self.merge_templates()?;
        if self.options.fix {
            self.fix_dependencies()?;
        }
        self.format_top_level()?;
        Ok(())
    }

    // -- extract_assets + xmlSaveToFolders --------------------------------

    fn extract(&mut self, assets: &Document) -> Result<(), LegacySplitError> {
        let _root = assets
            .root_element()
            .ok_or_else(|| LegacySplitError::MissingRoot(self.options.source.assets.clone()))?;
        // C# creates this folder unconditionally, even for -g (line 632).
        let base_dir = self.out.join(BASE_ASSET_FOLDER);
        fs::create_dir_all(&base_dir).map_err(|source| LegacySplitError::Io {
            path: base_dir,
            source,
        })?;

        let guid_only = self
            .options
            .guid_only
            .as_deref()
            .filter(|guid| !guid.is_empty());
        if let Some(guid) = guid_only {
            let mut visited = HashSet::new();
            self.extract_guid_only(assets, guid, &mut visited)?;
            return Ok(());
        }

        for asset in asset_definitions(assets) {
            self.summary.assets_scanned += 1;
            let template = self.asset_text(assets, asset, &["Template"]);
            let base_guid = self.asset_text(assets, asset, &["BaseAssetGUID"]);
            let guid = self.asset_text(assets, asset, &["Values", "Standard", "GUID"]);
            if !selects_asset(&template, &base_guid, self.templates) {
                continue;
            }
            self.summary.assets_matched += 1;
            let mut name = self.asset_text(assets, asset, &["Values", "Standard", "Name"]);
            if name.is_empty() {
                name = guid.clone();
            }
            if guid.is_empty() {
                self.warn(format!(
                    "asset with template {template:?} matched but has no Values/Standard/GUID; skipped (C# wrote nothing)"
                ));
                continue;
            }
            let file_name = make_file_name(&guid, &name, Some(self.translator));
            let wrapper = build_asset_wrapper(assets, asset, &guid)?;
            let bytes = serialize_legacy_document(&wrapper).into_bytes();
            if !base_guid.is_empty() {
                self.save_base_wrapper(&file_name, &bytes)?;
            } else {
                // xmlSaveToFolders is called for top-level saves in normal
                // mode only (extract_assets lines 714-715).
                self.save_top_level_wrapper(&file_name, &bytes, &template, true)?;
            }
        }
        Ok(())
    }

    /// C# `extract_assets(xmlSourceFile, guidonly)` recursion (lines 633-668).
    /// `-g` ignores the template list and never calls `xmlSaveToFolders`.
    fn extract_guid_only(
        &mut self,
        assets: &Document,
        guid: &str,
        visited: &mut HashSet<String>,
    ) -> Result<(), LegacySplitError> {
        let Some(asset) = find_asset_by_guid(assets, guid) else {
            self.warn(format!(
                "GUID {guid:?} not found in assets.xml; nothing extracted"
            ));
            return Ok(());
        };
        if !visited.insert(guid.to_owned()) {
            self.warn(format!(
                "BaseAssetGUID cycle detected at GUID {guid}; stopping recursion"
            ));
            return Ok(());
        }
        self.summary.assets_matched += 1;
        let template = self.asset_text(assets, asset, &["Template"]);
        let base_guid = self.asset_text(assets, asset, &["BaseAssetGUID"]);
        let mut name = self.asset_text(assets, asset, &["Values", "Standard", "Name"]);
        let asset_guid = self.asset_text(assets, asset, &["Values", "Standard", "GUID"]);
        if name.is_empty() {
            name = asset_guid.clone();
        }
        if asset_guid.is_empty() {
            self.warn(format!(
                "GUID lookup {guid:?} matched an asset without Values/Standard/GUID; skipped"
            ));
            return Ok(());
        }
        let file_name = make_file_name(&asset_guid, &name, Some(self.translator));
        let wrapper = build_asset_wrapper(assets, asset, &asset_guid)?;
        let bytes = serialize_legacy_document(&wrapper).into_bytes();
        if !base_guid.is_empty() {
            self.save_base_wrapper(&file_name, &bytes)?;
            if self.options.fix {
                self.extract_guid_only(assets, &base_guid, visited)?;
            }
        } else {
            self.save_top_level_wrapper(&file_name, &bytes, &template, false)?;
        }
        Ok(())
    }

    fn asset_text(&self, assets: &Document, asset: NodeId, path: &[&str]) -> String {
        // C# read these fields with `xmlGetValue(clone, "//...")`, so a
        // same-named element nested inside another property could win over the
        // asset's own child. Fixed: read the direct asset child path.
        direct_asset_text(assets, asset, path)
    }

    fn save_top_level_wrapper(
        &mut self,
        file_name: &str,
        bytes: &[u8],
        template: &str,
        allow_sibling_copies: bool,
    ) -> Result<(), LegacySplitError> {
        if !self.top_level.insert(file_name.to_owned()) {
            self.warn(format!(
                "duplicate output file name {file_name:?}; the later asset overwrote the earlier one"
            ));
        }
        write_relative_file(self.out, file_name, bytes)?;
        self.summary.extracted_top_level += 1;
        if allow_sibling_copies && let Some(sibling_root) = self.sibling_root.clone() {
            for folder in modtool_folders_for_template(template) {
                let relative = format!("{folder}/{file_name}");
                write_relative_file(&sibling_root, &relative, bytes)?;
                self.summary.sibling_folder_writes += 1;
            }
        }
        Ok(())
    }

    fn save_base_wrapper(&mut self, file_name: &str, bytes: &[u8]) -> Result<(), LegacySplitError> {
        let relative = format!("{BASE_ASSET_FOLDER}/{file_name}");
        if !self.base_level.insert(file_name.to_owned()) {
            self.warn(format!(
                "duplicate BaseAssetGUID output file name {file_name:?}; the later asset overwrote the earlier one"
            ));
        }
        write_relative_file(self.out, &relative, bytes)?;
        self.summary.extracted_base_asset += 1;
        Ok(())
    }

    // -- Main lines 350-409: template + properties merge -------------------

    fn merge_templates(&mut self) -> Result<(), LegacySplitError> {
        // C# `FileList(modtool_out)` at line 343: top-level *.xml only, so
        // BaseAssetGUID files are not rebuilt here.
        let file_names: Vec<String> = self.top_level.iter().cloned().collect();
        for file_name in file_names {
            let path = self.out.join(&file_name);
            let document = load_document(&path)?;
            let Some(root) = document.root_element() else {
                self.warn(format!(
                    "{file_name}: has no root element; template merge skipped"
                ));
                continue;
            };
            // C# lines 367-368 dereference both nodes without checks.
            let template = find_path_from_root(&document, root, &["Asset", "Template"])
                .map(|node| csharp_inner_text(&document, node));
            let guid =
                find_path_from_root(&document, root, &["Asset", "Values", "Standard", "GUID"])
                    .map(|node| csharp_inner_text(&document, node));
            let (Some(template), Some(guid)) = (template, guid) else {
                self.warn(format!(
                    "{file_name}: missing //Asset/Template or //Asset/Values/Standard/GUID; template merge skipped"
                ));
                continue;
            };
            // C# `fixlist.Contains(innerText)` is an exact comparison.
            if !FIXLIST.contains(&template.as_str()) {
                continue;
            }

            let mut base = build_merge_base(&guid, &template)?;
            let values = find_path_anywhere(&base, &["Asset", "Values"]).ok_or_else(|| {
                XmlError::InvalidOperation("merge base has no Asset/Values".to_owned())
            })?;

            // C#: XElement properties = //Template[Name='...']/Properties;
            // Values.Add(properties.Nodes()).
            match find_template_properties(self.templates_doc, &template) {
                Some(properties) => {
                    import_children(&mut base, self.templates_doc, properties, values)?;
                }
                None => {
                    self.warn(format!(
                        "{file_name}: template {template:?} not found in templates.xml (missing Properties); rebuilding from defaults and asset values only"
                    ));
                }
            }

            // C# lines 385-407: fill missing children of every top-level
            // Values property from properties.xml DefaultValues/<Name>.
            self.fill_property_defaults(&mut base, values)?;

            let report = fix_file(&mut base, &document)?;
            for warning in report.warnings {
                self.warn(format!("{file_name}: {warning}"));
            }
            save_legacy_document(&base, &path)?;
            self.summary.merged_template_assets += 1;
        }
        Ok(())
    }

    /// C# lines 385-407. Iterates the template properties that now sit under
    /// `Values`; the C# loop ran on `Values.ChildNodes` after an XDocument
    /// round-trip, so only element children were seen.
    fn fill_property_defaults(&self, base: &mut Document, values: NodeId) -> Result<(), XmlError> {
        let properties = self.properties_doc;
        let property_children: Vec<NodeId> = base.child_elements(values).collect();
        for property in property_children {
            let Some(property_name) = base.name(property).map(str::to_owned) else {
                continue;
            };
            // C# `//DefaultValues/<property name>`: first DefaultValues child
            // of that name anywhere in properties.xml.
            let Some(defaults) =
                find_path_anywhere(properties, &["DefaultValues", property_name.as_str()])
            else {
                continue;
            };
            // C# checks each default child against the *original* children of
            // the property element; defaults added earlier in this loop do not
            // suppress later same-named defaults.
            let existing_names: HashSet<String> = base
                .child_elements(property)
                .filter_map(|child| base.name(child).map(str::to_owned))
                .collect();
            let default_children: Vec<NodeId> = properties.child_elements(defaults).collect();
            for default_child in default_children {
                let Some(default_name) = properties.name(default_child) else {
                    continue;
                };
                if existing_names.contains(default_name) {
                    continue;
                }
                if let Some(cloned) = import_node(base, properties, default_child)? {
                    base.append_child(property, cloned)?;
                }
            }
        }
        Ok(())
    }

    // -- Main lines 410-443: -f dependency fixing ---------------------------

    /// Deliberate fix for C#'s `-f` handling. C# recursed into `BaseAssetGUID`
    /// chains only in the `-g` branch (lines 658-661); in normal mode a derived
    /// asset whose base template was not selected by the template list was
    /// silently left unfixed. Before the merge stage, materialize every missing
    /// base chain needed by a `BaseAssetGUID/` file (files that `-f` skips for
    /// `PaMSy` are also skipped here).
    fn ensure_fix_bases(&mut self, assets: &Document) -> Result<(), LegacySplitError> {
        let derived_files: Vec<String> = self.base_level.iter().cloned().collect();
        for file_name in derived_files {
            if file_name.contains("PaMSy") {
                continue;
            }
            let path = self.out.join(BASE_ASSET_FOLDER).join(&file_name);
            let document = load_document(&path)?;
            let Some(root) = document.root_element() else {
                self.warn(format!(
                    "{file_name}: raw BaseAssetGUID file has no root element; cannot complete its base chain"
                ));
                continue;
            };
            let Some(base_guid) = find_path_from_root(&document, root, &["Asset", "BaseAssetGUID"])
                .map(|node| csharp_inner_text(&document, node))
            else {
                self.warn(format!(
                    "{file_name}: no Asset/BaseAssetGUID element; cannot complete its base chain"
                ));
                continue;
            };
            if base_guid.is_empty() {
                continue;
            }
            let mut visited = HashSet::new();
            self.ensure_dependency(assets, &base_guid, &mut visited)?;
        }
        Ok(())
    }

    /// Make `guid` available as a top-level base file for `-f`, extracting it
    /// (and any missing base chain beneath it) only when not already present.
    ///
    /// * A base with no `BaseAssetGUID` is extracted to the top level and
    ///   counted in `dependency_bases_extracted`; the merge stage then rebuilds
    ///   it if its template is in the fixlist.
    /// * A base that is itself derived has its own base ensured first and its
    ///   raw extraction placed in `BaseAssetGUID/` (if selected normally it is
    ///   already there); the `-f` fixpoint later materializes its top-level
    ///   fixed copy.
    fn ensure_dependency(
        &mut self,
        assets: &Document,
        guid: &str,
        visited: &mut HashSet<String>,
    ) -> Result<bool, LegacySplitError> {
        let prefix = format!("{guid} [");
        if self
            .top_level
            .iter()
            .any(|name| name.starts_with(&prefix) && name.to_ascii_lowercase().ends_with(".xml"))
        {
            return Ok(true);
        }
        if !visited.insert(guid.to_owned()) {
            self.warn(format!(
                "BaseAssetGUID cycle detected while completing -f bases at GUID {guid}"
            ));
            return Ok(false);
        }
        let Some(asset) = find_asset_by_guid(assets, guid) else {
            self.warn(format!(
                "base asset GUID {guid} (needed by -f) was not found in assets.xml"
            ));
            return Ok(false);
        };
        let template = self.asset_text(assets, asset, &["Template"]);
        let base_guid = self.asset_text(assets, asset, &["BaseAssetGUID"]);
        let asset_guid = self.asset_text(assets, asset, &["Values", "Standard", "GUID"]);
        if asset_guid.is_empty() {
            self.warn(format!(
                "base asset GUID {guid} has no Values/Standard/GUID; cannot extract it for -f"
            ));
            return Ok(false);
        }
        let mut name = self.asset_text(assets, asset, &["Values", "Standard", "Name"]);
        if name.is_empty() {
            name = asset_guid.clone();
        }
        let file_name = make_file_name(&asset_guid, &name, Some(self.translator));
        let wrapper = build_asset_wrapper(assets, asset, &asset_guid)?;
        let bytes = serialize_legacy_document(&wrapper).into_bytes();
        if base_guid.is_empty() {
            // Leaf base missing from the normal selection: a top-level file is
            // needed for the merge/fix stages. It was not selected by the
            // template list, so no sibling-folder copies apply.
            self.save_top_level_wrapper(&file_name, &bytes, &template, false)?;
            self.summary.dependency_bases_extracted += 1;
            Ok(true)
        } else {
            if !self.ensure_dependency(assets, &base_guid, visited)? {
                return Ok(false);
            }
            if !self.base_level.contains(&file_name) {
                self.save_base_wrapper(&file_name, &bytes)?;
                self.summary.dependency_bases_extracted += 1;
            }
            Ok(true)
        }
    }

    fn fix_dependencies(&mut self) -> Result<(), LegacySplitError> {
        let mut pending: Vec<(String, String)> = Vec::new();
        let base_files: Vec<String> = self.base_level.iter().cloned().collect();
        for file_name in base_files {
            // C# `if (text3.Contains("PaMSy")) continue;` (line 418). The
            // check is on the full BaseAssetGUID path; the filename contains
            // the GUID and display name.
            if file_name.contains("PaMSy") {
                continue;
            }
            let derived_path = self.out.join(BASE_ASSET_FOLDER).join(&file_name);
            let derived = load_document(&derived_path)?;
            let Some(root) = derived.root_element() else {
                self.warn(format!(
                    "{file_name}: raw BaseAssetGUID file has no root element; not fixed"
                ));
                continue;
            };
            let Some(base_guid) = find_path_from_root(&derived, root, &["Asset", "BaseAssetGUID"])
                .map(|node| csharp_inner_text(&derived, node))
            else {
                self.warn(format!(
                    "{file_name}: no Asset/BaseAssetGUID element; not fixed"
                ));
                continue;
            };
            if base_guid.is_empty() {
                self.warn(format!("{file_name}: BaseAssetGUID is empty; not fixed"));
                continue;
            }
            pending.push((file_name, base_guid));
        }

        // Deliberate fix for C#'s single pass: C# listed `BaseAssetGUID` files
        // in directory order and could only fix a derived asset when its base
        // top-level file had already been written. Repeat until no further
        // base becomes available so multi-hop chains resolve regardless of
        // filename order. A cycle or truly missing base ends the loop with
        // warnings instead of silently dropping the derived asset.
        loop {
            let mut progress = false;
            let mut remaining: Vec<(String, String)> = Vec::new();
            for (file_name, base_guid) in pending.drain(..) {
                // C# `Directory.GetFiles(modtool_out, baseGuid + " [*.xml")`
                // matches top-level files whose names start with "<GUID> [".
                let prefix = format!("{base_guid} [");
                let Some(base_file) = self
                    .top_level
                    .iter()
                    .find(|name| {
                        name.starts_with(&prefix) && name.to_ascii_lowercase().ends_with(".xml")
                    })
                    .cloned()
                else {
                    remaining.push((file_name, base_guid));
                    continue;
                };
                let derived_path = self.out.join(BASE_ASSET_FOLDER).join(&file_name);
                let derived = load_document(&derived_path)?;
                let base_path = self.out.join(&base_file);
                let mut base = load_document(&base_path)?;
                let report = fix_file(&mut base, &derived)?;
                for warning in report.warnings {
                    self.warn(format!("{file_name}: {warning}"));
                }
                // C# target: modtool_out\\<BaseAssetGUID filename>, i.e. the
                // derived asset lands at the top level under its own name.
                save_legacy_document(&base, &self.out.join(&file_name))?;
                self.top_level.insert(file_name);
                self.summary.fixed_dependencies += 1;
                progress = true;
            }
            if remaining.is_empty() {
                break;
            }
            if !progress {
                for (file_name, base_guid) in remaining {
                    self.warn(format!(
                        "{file_name}: base file for GUID {base_guid} was not produced in the output; dependency not fixed"
                    ));
                }
                break;
            }
            pending = remaining;
        }
        Ok(())
    }

    // -- formatXML (+ -m collection, -t move) --------------------------------

    fn format_top_level(&mut self) -> Result<(), LegacySplitError> {
        let mut collection: Option<Document> = match self.options.modtool {
            Some(_) => Some(Document::parse("<ModOps></ModOps>")?),
            None => None,
        };
        // C# `array = FileList(modtool_out)` after -f: every top-level xml
        // file, including the fixed derived ones, but not BaseAssetGUID files.
        let file_names: Vec<String> = self.top_level.iter().cloned().collect();
        for file_name in file_names {
            let path = self.out.join(&file_name);
            let mut document = load_document(&path)?;
            let report = format_document(
                &mut document,
                self.options.comments,
                self.property_names,
                self.translator,
            )?;
            let template = report.template.clone();
            self.summary.comments_inserted += report.comments_inserted;
            self.summary.vector_elements_removed += report.vector_elements_removed;
            self.summary.ingredients_added += report.ingredients_added;
            save_legacy_document(&document, &path)?;
            self.summary.formatted_files += 1;

            // C# lines 942-948: append the formatted //ModOp to collection.
            if let Some(collection_doc) = collection.as_mut() {
                match find_path_anywhere(&document, &["ModOp"]) {
                    Some(modop) => {
                        if let Some(cloned) = import_node(collection_doc, &document, modop)? {
                            let root = collection_doc.root_element().ok_or_else(|| {
                                XmlError::InvalidOperation(
                                    "collection document has no ModOps root".to_owned(),
                                )
                            })?;
                            collection_doc.append_child(root, cloned)?;
                            self.summary.collection_modops += 1;
                        }
                    }
                    None => {
                        self.warn(format!("{file_name}: no //ModOp to add to collection.xml"));
                    }
                }
            }

            // C# lines 949-953: after saving and collecting, move into the
            // template folder.
            if self.options.template_folders {
                self.move_to_template_folder(&file_name, template.as_deref())?;
            }
        }
        if let Some(collection_doc) = collection
            && let Some(collection_path) = self.collection_path.clone()
        {
            if let Some(parent) = collection_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|source| LegacySplitError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            save_legacy_document(&collection_doc, &collection_path)?;
        }
        Ok(())
    }

    fn move_to_template_folder(
        &mut self,
        file_name: &str,
        template: Option<&str>,
    ) -> Result<(), LegacySplitError> {
        let Some(template) = template else {
            self.warn(format!(
                "{file_name}: //Asset/Template is missing; -t left the file in the output folder"
            ));
            return Ok(());
        };
        if template.is_empty() {
            // C# would create `<out>` and try File.Move onto itself (crash).
            self.warn(format!(
                "{file_name}: //Asset/Template is empty; -t left the file in the output folder"
            ));
            return Ok(());
        }
        let safe = SafeRelativePath::parse(template)
            .map_err(|_| LegacySplitError::UnsafeTemplateFolder(template.to_owned()))?;
        if safe.components().len() != 1 {
            // C# concatenated the template into a path, allowing separators.
            return Err(LegacySplitError::UnsafeTemplateFolder(template.to_owned()));
        }
        let directory = self.out.join(safe.as_path());
        fs::create_dir_all(&directory).map_err(|source| LegacySplitError::Io {
            path: directory.clone(),
            source,
        })?;
        let source_path = self.out.join(file_name);
        let target = directory.join(file_name);
        if target.exists() {
            // File.Move throws when the destination exists.
            return Err(LegacySplitError::Io {
                path: target,
                source: std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "template folder target already exists",
                ),
            });
        }
        fs::rename(&source_path, &target).map_err(|source| LegacySplitError::Io {
            path: target,
            source,
        })?;
        self.summary.template_folder_moves += 1;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Template / property / text loading (ReadDictionary, ReadProperties)
// ---------------------------------------------------------------------------

fn load_document(path: &Path) -> Result<Document, LegacySplitError> {
    let bytes = fs::read(path).map_err(|source| LegacySplitError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Document::parse_bytes(&bytes).map_err(|source| LegacySplitError::XmlFile {
        path: path.to_path_buf(),
        source,
    })
}

/// Port of `ReadDictionary` (lines 583-594): `//Texts/Text/GUID` ->
/// `//Texts/Text/Text`. `InnerText` is the C# DOM value (insignificant
/// whitespace stripped). Missing or malformed entries are skipped instead of
/// throwing; duplicate GUIDs keep the last value (C# `Dictionary.Add` threw).
pub fn read_translator(texts: &Document) -> HashMap<String, String> {
    let mut translator = HashMap::new();
    for element in element_ids(texts) {
        if texts.name(element) != Some("Text") {
            continue;
        }
        let is_texts_entry =
            texts.parent(element).and_then(|parent| texts.name(parent)) == Some("Texts");
        if !is_texts_entry {
            continue;
        }
        let (Some(guid_node), Some(text_node)) =
            (texts.child(element, "GUID"), texts.child(element, "Text"))
        else {
            continue;
        };
        let guid = csharp_inner_text(texts, guid_node);
        let value = csharp_inner_text(texts, text_node);
        translator.insert(guid, value);
    }
    translator
}

/// Port of `ReadProperties` (lines 959-976): every element whose `InnerText`
/// equals `"0"` contributes its element name. Only membership is used later
/// (C# `List<string>.Contains`).
pub fn read_property_names(properties: &Document) -> HashSet<String> {
    let mut names = HashSet::new();
    for element in element_ids(properties) {
        if csharp_inner_text(properties, element) == "0"
            && let Some(name) = properties.name(element)
        {
            names.insert(name.to_owned());
        }
    }
    names
}

// ---------------------------------------------------------------------------
// extract_assets selection and naming
// ---------------------------------------------------------------------------

/// C# selection condition (lines 690-695):
/// `foreach value in templates_used: if (!Template.Contains(value) &&
/// BaseAssetGUID.Length <= 0) continue; ... break;`. Because the loop has to
/// run at least once, an empty template list selects nothing even when
/// `BaseAssetGUID` is present.
fn selects_asset(template: &str, base_guid: &str, templates: &[String]) -> bool {
    !templates.is_empty()
        && (!base_guid.is_empty()
            || templates
                .iter()
                .any(|value| template.contains(value.as_str())))
}

/// Port of `makeFileName` (lines 1009-1026): localized display name, 64-char
/// truncation, Windows `Path.GetInvalidFileNameChars()` -> `_`, and
/// `<GUID> [<name>].xml`. **Safety fix:** the GUID part is sanitized too
/// (C# concatenated it raw, allowing path traversal) and no separator can
/// survive into the result.
pub fn make_file_name(
    guid: &str,
    name: &str,
    translator: Option<&HashMap<String, String>>,
) -> String {
    let mut display_name = name.to_owned();
    if let Some(translated) = translator
        .and_then(|translator| translator.get(guid))
        .filter(|translated| !translated.is_empty())
    {
        display_name = translated.clone();
    }
    let truncated: String = display_name.chars().take(64).collect();
    let clean_name: String = truncated
        .chars()
        .map(|c| if is_invalid_filename_char(c) { '_' } else { c })
        .collect();
    let clean_guid: String = guid
        .chars()
        .map(|c| if is_invalid_filename_char(c) { '_' } else { c })
        .collect();
    format!("{clean_guid} [{clean_name}].xml")
}

/// Windows `Path.GetInvalidFileNameChars()` (the original is a Windows-only
/// .NET Framework program): C0 controls plus `" < > | : * ? \ /`.
fn is_invalid_filename_char(c: char) -> bool {
    c < '\u{20}' || matches!(c, '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/')
}

/// Port of the `-c` comment sanitizer in `formatXML` (lines 869-884).
///
/// Order matters and follows C# exactly:
/// 1. each invalid filename char -> `_`;
/// 2. characters outside U+0020..U+00FF are removed;
/// 3. `<`, `>`, `!` are removed (the first two were already `_` on Windows);
/// 4. hyphen runs are collapsed until no `--` remains (C# did one non-overlapping
///    pass, so `---` still contained `--` and `CreateComment` threw);
/// 5. wrap in spaces, truncate to 128 characters + `...` when longer.
pub fn sanitize_comment_text(raw: &str) -> String {
    let mut text: String = raw
        .chars()
        .map(|c| if is_invalid_filename_char(c) { '_' } else { c })
        .collect();
    text.retain(|c| (' '..='\u{ff}').contains(&c));
    text.retain(|c| !matches!(c, '<' | '>' | '!'));
    // Fixed C# defect: `Replace("--", "-")` once can leave `--` behind for a
    // run of three or more hyphens, which makes the comment illegal. Collapse
    // until none remain so the intended comment is still emitted.
    while text.contains("--") {
        text = text.replace("--", "-");
    }
    // After the range filter every character is one UTF-16 code unit, so the
    // C# `Length` checks are exact here.
    if text.chars().count() <= 128 {
        format!(" {text} ")
    } else {
        let prefix: String = text.chars().take(128).collect();
        format!(" {prefix}... ")
    }
}

/// Modtool sibling folders for a template, in C# save order (`xmlSaveToFolders`
/// lines 724-790). Paths use `/` and are relative to
/// [`ModToolTargets::sibling_root`]. Empty for ordinary templates.
pub fn modtool_folders_for_template(template: &str) -> Vec<&'static str> {
    if template == "RewardPool" {
        vec!["RewardPool"]
    } else if template == "ProductionChain" {
        vec!["ProductionChain"]
    } else if template == "RewardItemPool" {
        vec!["RewardItemPool"]
    } else if template == "ItemEffectTargetPool" {
        // C# folder name is `_lEffects`, not the template name.
        vec!["_lEffects"]
    } else if template == "PopulationLevel7" {
        vec!["PopulationLevel7", "PopulationLevel7/org"]
    } else if template.contains("ResidenceBuilding") {
        vec!["_lResidents", "_lResidents/org"]
    } else if template == "Region" {
        vec!["_lRegion", "_lRegion/org"]
    } else if template == "Trigger" {
        vec!["Trigger"]
    } else if template == "FeatureUnlock" {
        vec!["FeatureUnlock"]
    } else {
        Vec::new()
    }
}

/// Normal-mode selection report without writing files. Uses the exact
/// [`selects_asset`] condition as extraction.
pub fn scan_template_selection(assets: &Document, templates: &[String]) -> TemplateSelectionReport {
    let mut report = TemplateSelectionReport::default();
    for asset in asset_definitions(assets) {
        report.assets_scanned += 1;
        // Direct asset children only; C#'s `//Template`/`//BaseAssetGUID`/
        // `//Values/Standard/GUID` could pick nested descendants. Fixed.
        let template = direct_asset_text(assets, asset, &["Template"]);
        let base_guid = direct_asset_text(assets, asset, &["BaseAssetGUID"]);
        let guid = direct_asset_text(assets, asset, &["Values", "Standard", "GUID"]);
        if selects_asset(&template, &base_guid, templates) {
            report.matched += 1;
            if !base_guid.is_empty() {
                report.matched_with_base_asset_guid += 1;
            }
            if guid.is_empty() {
                report.matched_without_guid += 1;
            }
            *report.per_template.entry(template).or_insert(0) += 1;
        }
    }
    report
}

// ---------------------------------------------------------------------------
// FixFile / findAllNodes (lines 477-581, 792-823)
// ---------------------------------------------------------------------------

/// Paths of all leaf text nodes of the asset, using sibling positions
/// (`Name`, `Name[2]`, ...) and `/` separators (port of `findAllNodes`, lines
/// 792-823).
///
/// Original C# defect fixed: the C# recursion re-selected *all* same-name
/// siblings on every call, so a group of N same-name elements emitted every
/// child path N times (and [`fix_file`] repeated replacements). This walker
/// visits each node once and emits each legitimate indexed path exactly once;
/// the same `Name`/`Name[2]` indexing is retained, so a sibling group whose
/// earlier member has no text leaves still emits the correct indexed paths for
/// its later members. Whitespace-only text nodes are ignored because the C#
/// DOM stripped them on load.
pub fn find_all_nodes(document: &Document, asset: NodeId) -> Vec<String> {
    let mut paths = Vec::new();
    collect_all_nodes(document, asset, "", &mut paths);
    paths
}

fn collect_all_nodes(document: &Document, node: NodeId, prefix: &str, paths: &mut Vec<String>) {
    let Some(name) = document.name(node) else {
        return;
    };
    let Some(parent) = document.parent(node) else {
        return;
    };
    // Position among same-name element siblings (1-based), as C# computed by
    // counting `ParentNode.SelectNodes(node.Name)`. Walking one node at a time
    // (instead of C#'s re-selection loop) keeps every path unique.
    let position = document
        .children(parent)
        .filter(|&child| document.name(child) == Some(name))
        .position(|child| child == node)
        .map(|index| index + 1)
        .unwrap_or(1);
    let path = if position > 1 {
        format!("{prefix}{name}[{position}]")
    } else {
        format!("{prefix}{name}")
    };
    let child_prefix = format!("{path}/");
    let mut emitted_for_this_node = false;
    for child in document.children(node) {
        match document.node_kind(child) {
            Some(NodeKind::Text) => {
                let text = document.text_content(child).unwrap_or_default();
                // An element with several direct text nodes still contributes
                // one path (C# emitted the same path once per text node).
                if !is_insignificant_whitespace(&text) && !emitted_for_this_node {
                    paths.push(path.clone());
                    emitted_for_this_node = true;
                }
            }
            Some(NodeKind::Element) => {
                collect_all_nodes(document, child, &child_prefix, paths);
            }
            // C# only treats `#text` specially; comments, CDATA and PIs never
            // yield leaf paths.
            _ => {}
        }
    }
}

/// Port of `FixFile` (lines 477-581), without the final save.
///
/// `base` is the document to modify (the rebuilt template asset or the base
/// asset); `fix` is the extracted/derived asset whose scalar leaf text values
/// are copied. The steps are:
/// 1. unique [`find_all_nodes`] paths on the first `//Asset` of `fix`;
/// 2. for each path (skipping empty and anything containing `BaseAssetGUID`)
///    create the missing base chain (materializing indexed siblings up to the
///    requested ordinal), then replace the leaf with a fresh element holding
///    the fix document's `InnerText` (attributes are not copied, same as C#;
///    audited: the live inputs contain no attributes or mixed-content leaves);
/// 3. remove every `<VectorElement>` child of every `<Item>`;
/// 4. set `<ModOp GUID>` to the base's direct `Asset/Values/Standard/GUID`
///    (C# used the global first `//Standard/GUID`, which a nested `Standard`
///    could shadow).
///
/// Missing paths and malformed selections are skipped with warnings instead
/// of throwing, following C#'s `try/catch` regions.
pub fn fix_file(base: &mut Document, fix: &Document) -> Result<FixFileReport, XmlError> {
    let mut report = FixFileReport::default();
    let Some(fix_root) = fix.root_element() else {
        report
            .warnings
            .push("fix document has no root element; nothing merged".to_owned());
        return Ok(report);
    };
    if base.root_element().is_none() {
        report
            .warnings
            .push("base document has no root element; nothing merged".to_owned());
        return Ok(report);
    }
    // C#: documentElement2.SelectSingleNode("//Asset").
    let Some(fix_asset) = find_path_from_root(fix, fix_root, &["Asset"]) else {
        report
            .warnings
            .push("fix document has no //Asset; nothing merged".to_owned());
        return Ok(report);
    };
    // C#: documentElement2.SelectSingleNode("//ModOps/ModOp") and the same on
    // the base document.
    let Some(fix_modop) = find_path_anywhere(fix, &["ModOps", "ModOp"]) else {
        report
            .warnings
            .push("fix document has no //ModOps/ModOp; nothing merged".to_owned());
        return Ok(report);
    };
    let Some(base_modop) = find_path_anywhere(base, &["ModOps", "ModOp"]) else {
        report
            .warnings
            .push("base document has no //ModOps/ModOp; nothing merged".to_owned());
        return Ok(report);
    };

    let paths = find_all_nodes(fix, fix_asset);
    report.paths = paths.len();
    for path in &paths {
        // C# line 491: skip empty paths and anything containing BaseAssetGUID
        // (the derived asset's base reference must not be copied).
        if path.is_empty() || path.contains("BaseAssetGUID") {
            report.paths_skipped += 1;
            continue;
        }
        let segments = parse_path_segments(path);
        if segments.len() < 2 {
            report.paths_skipped += 1;
            continue;
        }
        let Some(fix_leaf) = eval_relative(fix, fix_modop, &segments) else {
            report.paths_skipped += 1;
            continue;
        };
        // The C# code reads xmlNode3.Name / InnerText, so a non-element would
        // fail and be swallowed; skip those here.
        if fix.node_kind(fix_leaf) != Some(NodeKind::Element) {
            report.paths_skipped += 1;
            continue;
        }

        // C# lines 496-537: if the base lacks the full path, create the
        // missing chain. Fixed: indexed segments (`Item[3]`) materialize
        // siblings up to the requested ordinal instead of only one element;
        // C# selected `[last()]` and could lose values behind an earlier
        // sibling that had no text leaves.
        if eval_relative(base, base_modop, &segments).is_none() {
            match ensure_relative_path(base, base_modop, &segments)? {
                Some(_) => report.paths_created += 1,
                None => {
                    // An out-of-range/invalid predicate (e.g. `[0]`, which the
                    // port never emits) cannot be materialized; skip cleanly.
                    report.paths_skipped += 1;
                    continue;
                }
            }
        }

        // C# lines 540-568: walk to the parent, replace the first direct
        // child with the leaf's name (ReplaceChild throws when it is absent;
        // caught and ignored).
        let leaf_name = fix.name(fix_leaf).unwrap_or_default().to_owned();
        let parent_segments = &segments[..segments.len() - 1];
        let Some(parent) = eval_relative(base, base_modop, parent_segments) else {
            report.paths_skipped += 1;
            continue;
        };
        let Some(old_child) = base.children_named(parent, &leaf_name).next() else {
            report.paths_skipped += 1;
            continue;
        };
        let new_child = base.new_element(&leaf_name)?;
        let value = csharp_inner_text(fix, fix_leaf);
        base.set_text_content(new_child, &value)?;
        base.insert_before(parent, old_child, new_child)?;
        base.remove(old_child)?;
        report.replacements += 1;
    }

    // C# lines 570-574: foreach (item in //Item/VectorElement) remove item.
    // Collect first so detached-nested cases behave like the C# snapshot.
    let items: Vec<NodeId> = element_ids(base)
        .filter(|&node| base.name(node) == Some("Item"))
        .collect();
    for item in items {
        let vectors: Vec<NodeId> = base.children_named(item, "VectorElement").collect();
        for vector in vectors {
            base.remove(vector)?;
            report.vector_elements_removed += 1;
        }
    }

    // C# lines 575-579: ModOp GUID := //Standard/GUID (first in document).
    // Fixed: read the direct Asset/Values/Standard/GUID path so a nested
    // Standard element cannot shadow the asset's own Standard.
    match follow_direct(base, base_modop, &["Asset", "Values", "Standard", "GUID"]) {
        Some(guid_node) => {
            let guid = csharp_inner_text(base, guid_node);
            base.set_attr(base_modop, "GUID", &guid)?;
            report.guid_attribute_updated = true;
        }
        None => report.warnings.push(
            "base document has no Asset/Values/Standard/GUID; ModOp GUID attribute left unchanged"
                .to_owned(),
        ),
    }
    Ok(report)
}

/// `<GUID>` descendants first, then a direct-child path, relative to `from`.
#[derive(Debug, Clone)]
struct PathSegment {
    name: String,
    /// `[n]` (1-based) or `None` for the first child.
    index: Option<usize>,
}

fn parse_path_segments(path: &str) -> Vec<PathSegment> {
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .map(|segment| {
            if let (Some(open), Some(close)) = (segment.find('['), segment.rfind(']'))
                && close > open
            {
                let name = &segment[..open];
                let index = segment[open + 1..close].trim().parse::<usize>().ok();
                if !name.is_empty() {
                    return PathSegment {
                        name: name.to_owned(),
                        index,
                    };
                }
            }
            PathSegment {
                name: segment.to_owned(),
                index: None,
            }
        })
        .collect()
}

fn find_child_segment(
    document: &Document,
    parent: NodeId,
    segment: &PathSegment,
) -> Option<NodeId> {
    let mut matches = document.children_named(parent, &segment.name);
    match segment.index {
        Some(index) if index >= 1 => matches.nth(index - 1),
        Some(_) => None,
        None => matches.next(),
    }
}

/// Evaluate a `findAllNodes` path relative to `from` (`SelectSingleNode`).
fn eval_relative(document: &Document, from: NodeId, segments: &[PathSegment]) -> Option<NodeId> {
    let mut current = from;
    for segment in segments {
        current = find_child_segment(document, current, segment)?;
    }
    Some(current)
}

/// C# lines 498-536: create missing path segments.
///
/// Fixed C# defect: for an indexed segment `Name[n]` the C# code created a
/// single element and selected `Name[last()]`, so a missing `Item[3]` became
/// the second (or only) Item and the following parent lookup failed. This
/// implementation creates siblings until the requested ordinal exists and
/// selects that exact sibling. `None` keeps the original "first missing child"
/// behavior. Returns `Ok(None)` for an invalid ordinal such as `[0]`.
fn ensure_relative_path(
    document: &mut Document,
    from: NodeId,
    segments: &[PathSegment],
) -> Result<Option<NodeId>, XmlError> {
    let mut current = from;
    for segment in segments {
        if let Some(existing) = find_child_segment(document, current, segment) {
            current = existing;
            continue;
        }
        match segment.index {
            Some(position) if position >= 1 => {
                let mut existing = document.children_named(current, &segment.name).count();
                while existing < position {
                    let created = document.new_element(&segment.name)?;
                    document.append_child(current, created)?;
                    existing += 1;
                }
                let Some(selected) = document
                    .children_named(current, &segment.name)
                    .nth(position - 1)
                else {
                    return Ok(None);
                };
                current = selected;
            }
            Some(_) => return Ok(None),
            None => {
                let created = document.new_element(&segment.name)?;
                document.append_child(current, created)?;
                current = created;
            }
        }
    }
    Ok(Some(current))
}

// ---------------------------------------------------------------------------
// formatXML (lines 830-957)
// ---------------------------------------------------------------------------

/// Port of the per-file part of `formatXML` (lines 854-941), without the save.
///
/// 1. remove every `<VectorElement>` anywhere in the document;
/// 2. with `comments`, insert a sanitized translated comment after every
///    element whose name is in `property_names`, that has no child markup, and
///    whose `InnerText` is a translated GUID longer than 3 UTF-16 units;
/// 3. for `Cost/Costs/Item[1..6]`, drop a direct `VectorElement` child and
///    append `<Ingredient>` with the Africa/default GUID unless one already
///    exists.
///
/// The returned [`FormatReport::template`] is the `//Asset/Template` text that
/// C# reads before the ingredient loop (used for `-t`); `None` when missing
/// instead of crashing.
pub fn format_document(
    document: &mut Document,
    comments: bool,
    property_names: &HashSet<String>,
    translator: &HashMap<String, String>,
) -> Result<FormatReport, XmlError> {
    let mut report = FormatReport::default();

    // C# lines 855-858: remove all //VectorElement nodes.
    let vectors: Vec<NodeId> = element_ids(document)
        .filter(|&node| document.name(node) == Some("VectorElement"))
        .collect();
    for vector in vectors {
        if document.parent(vector).is_some() {
            document.remove(vector)?;
            report.vector_elements_removed += 1;
        }
    }

    // C# lines 859-905: localized comments.
    if comments {
        // Snapshot like SelectNodes("//*"); inserting comments does not add
        // elements, so element order is unchanged.
        let elements: Vec<NodeId> = element_ids(document).collect();
        for element in elements {
            let Some(name) = document.name(element) else {
                continue;
            };
            if !property_names.contains(name) {
                continue;
            }
            // C# `item2.InnerXml.Contains("<")`: any child markup (element,
            // comment, PI or CDATA) disqualifies the element.
            if has_child_markup(document, element) {
                continue;
            }
            let inner_text = csharp_inner_text(document, element);
            let Some(translation) = translator.get(&inner_text) else {
                continue;
            };
            // C# `if (text2.Length <= 3) continue;` on UTF-16 length.
            if translation.encode_utf16().count() <= 3 {
                continue;
            }
            let comment_text = sanitize_comment_text(translation);
            let Ok(comment) = document.new_comment(&comment_text) else {
                // C# caught CreateComment exceptions (but could insert a
                // stale previous comment node); skip cleanly. sanitize
                // collapses every hyphen run, so this guard is defensive only.
                continue;
            };
            let Some(parent) = document.parent(element) else {
                continue;
            };
            // The legacy serializer writes the root element subtree only; a
            // C# comment inserted after the root node would end up at document
            // level and be dropped by our writer. Nothing in the property-name
            // set matches the `ModOps` root in real data, but skip it so a
            // reported inserted comment can never be invisible in the file.
            if document.node_kind(parent) == Some(NodeKind::Document) {
                continue;
            }
            document.insert_after(parent, element, comment)?;
            report.comments_inserted += 1;
        }
    }

    // C# line 907: //Asset/Template read before the ingredient loop.
    report.template = find_path_anywhere(document, &["Asset", "Template"])
        .map(|node| csharp_inner_text(document, node));

    // C# lines 906-940: Ingredient fix.
    let regions = find_path_anywhere(document, &["Building", "AssociatedRegions"])
        .map(|node| csharp_inner_text(document, node))
        .unwrap_or_default();
    let ingredients = if regions.contains("Africa") {
        &COST_GUIDS_AFRICA
    } else {
        &COST_GUIDS_DEFAULT
    };
    for position in 1..=6usize {
        let Some(item) = find_cost_item(document, position) else {
            continue;
        };
        // C# removes a direct VectorElement child here too; the global pass
        // normally already removed it.
        let direct_vector = document.children_named(item, "VectorElement").next();
        if let Some(vector) = direct_vector {
            document.remove(vector)?;
            report.vector_elements_removed += 1;
        }
        if document.children_named(item, "Ingredient").next().is_none() {
            let ingredient = document.new_element("Ingredient")?;
            document.set_text_content(ingredient, ingredients[position - 1])?;
            document.append_child(item, ingredient)?;
            report.ingredients_added += 1;
        }
    }
    Ok(report)
}

/// C# `//Cost/Costs/Item[k]` first match in document order.
fn find_cost_item(document: &Document, position: usize) -> Option<NodeId> {
    if position == 0 {
        return None;
    }
    for cost in element_ids(document) {
        if document.name(cost) != Some("Cost") {
            continue;
        }
        for costs in document.children_named(cost, "Costs") {
            if let Some(item) = document.children_named(costs, "Item").nth(position - 1) {
                return Some(item);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Shared DOM helpers
// ---------------------------------------------------------------------------

fn is_insignificant_whitespace(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}

/// All elements in document order, including the root element.
fn element_ids(document: &Document) -> impl Iterator<Item = NodeId> + '_ {
    document
        .root_element()
        .into_iter()
        .flat_map(move |root| std::iter::once(root).chain(document.descendants(root)))
        .filter(move |&node| document.node_kind(node) == Some(NodeKind::Element))
}

/// C# `//Assets/Asset` in document order: `<Asset>` definitions whose parent
/// is `<Assets>`.
fn asset_definitions(document: &Document) -> impl Iterator<Item = NodeId> + '_ {
    element_ids(document).filter(move |&node| {
        document.name(node) == Some("Asset")
            && document
                .parent(node)
                .and_then(|parent| document.name(parent))
                == Some("Assets")
    })
}

/// Evaluate `//first/second/...` relative to a subtree root (the subtree root
/// itself may match `first`). Mirrors XPath absolute paths on a detached node
/// (used by `xmlGetValue(clone, "//...")` in C#).
fn find_path_from_root(document: &Document, root: NodeId, segments: &[&str]) -> Option<NodeId> {
    let (&first, rest) = segments.split_first()?;
    for candidate in std::iter::once(root).chain(document.descendants(root)) {
        if document.node_kind(candidate) != Some(NodeKind::Element)
            || document.name(candidate) != Some(first)
        {
            continue;
        }
        if rest.is_empty() {
            return Some(candidate);
        }
        if let Some(found) = follow_direct(document, candidate, rest) {
            return Some(found);
        }
    }
    None
}

/// Evaluate `//first/second/...` over the whole document.
fn find_path_anywhere(document: &Document, segments: &[&str]) -> Option<NodeId> {
    let root = document.root_element()?;
    find_path_from_root(document, root, segments)
}

fn follow_direct(document: &Document, mut node: NodeId, segments: &[&str]) -> Option<NodeId> {
    for segment in segments {
        node = document.child(node, segment)?;
    }
    Some(node)
}

/// Text of a direct asset child path such as `Template`, `BaseAssetGUID`,
/// `Values/Standard/GUID` or `Values/Standard/Name`.
///
/// C# read these with `xmlGetValue(clone, "//...")`, which searched every
/// descendant of the asset and could pick a same-named element nested inside
/// another property. The direct path is the intended asset field (fixed).
fn direct_asset_text(document: &Document, asset: NodeId, path: &[&str]) -> String {
    follow_direct(document, asset, path)
        .map(|node| csharp_inner_text(document, node))
        .unwrap_or_default()
}

/// C# `//Template[Name='x']/Properties`: first matching Template that has a
/// direct Properties child (XPath skips a matching Template without one).
fn find_template_properties(document: &Document, template: &str) -> Option<NodeId> {
    for candidate in element_ids(document) {
        if document.name(candidate) != Some("Template") {
            continue;
        }
        let Some(name) = document.child(candidate, "Name") else {
            continue;
        };
        if csharp_inner_text(document, name) != template {
            continue;
        }
        if let Some(properties) = document.child(candidate, "Properties") {
            return Some(properties);
        }
    }
    None
}

/// C# `//Asset[Values/Standard/GUID=<guid>]`: first `<Asset>` (anywhere) with
/// a direct `Values/Standard/GUID` string value equal to `guid`.
///
/// The legacy code concatenated the raw argument into an XPath predicate; for
/// numeric GUIDs it was a numeric comparison and for non-numeric input it
/// threw. This port compares text literally (documented deviation).
fn find_asset_by_guid(document: &Document, guid: &str) -> Option<NodeId> {
    for asset in element_ids(document) {
        if document.name(asset) != Some("Asset") {
            continue;
        }
        for values in document.children_named(asset, "Values") {
            for standard in document.children_named(values, "Standard") {
                for guid_node in document.children_named(standard, "GUID") {
                    if csharp_inner_text(document, guid_node) == guid {
                        return Some(asset);
                    }
                }
            }
        }
    }
    None
}

/// C# `InnerText` as produced by an `XmlDocument` loaded with the default
/// `PreserveWhitespace = false`: concatenates text/CDATA descendants while
/// ignoring whitespace-only text nodes (which the C# DOM removed on load).
/// `&`/`<` entities are decoded; comments and PIs are excluded.
fn csharp_inner_text(document: &Document, node: NodeId) -> String {
    let mut text = String::new();
    match document.node_kind(node) {
        Some(NodeKind::Text) | Some(NodeKind::CData) => {
            text.push_str(&document.text_content(node).unwrap_or_default());
        }
        Some(NodeKind::Element) => {
            for descendant in document.descendants(node) {
                match document.node_kind(descendant) {
                    Some(NodeKind::Text) => {
                        let value = document.text_content(descendant).unwrap_or_default();
                        if !is_insignificant_whitespace(&value) {
                            text.push_str(&value);
                        }
                    }
                    Some(NodeKind::CData) => {
                        text.push_str(&document.text_content(descendant).unwrap_or_default());
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    text
}

/// C# `InnerXml.Contains("<")`: true when the element has any direct child
/// other than character data (element, comment, PI, CDATA, recovered markup).
fn has_child_markup(document: &Document, node: NodeId) -> bool {
    document
        .children(node)
        .any(|child| document.node_kind(child) != Some(NodeKind::Text))
}

/// Import a subtree between tolerant DOM documents (there is no cross-document
/// clone in the core DOM). Whitespace-only text is skipped because the C#
/// DOM stripped it; elements, significant text, CDATA and comments are
/// preserved with all attributes. Processing instructions and tolerant
/// recovery nodes are skipped (documented deviation).
pub fn import_node(
    target: &mut Document,
    source: &Document,
    node: NodeId,
) -> Result<Option<NodeId>, XmlError> {
    match source.node_kind(node) {
        Some(NodeKind::Element) => {
            let Some(name) = source.name(node) else {
                return Ok(None);
            };
            let created = target.new_element(name)?;
            for attribute in source.attrs(node) {
                target.set_attr(created, attribute.name(), &attribute.value())?;
            }
            for child in source.children(node) {
                if let Some(cloned) = import_node(target, source, child)? {
                    target.append_child(created, cloned)?;
                }
            }
            Ok(Some(created))
        }
        Some(NodeKind::Text) => {
            let text = source.text_content(node).unwrap_or_default();
            if is_insignificant_whitespace(&text) {
                return Ok(None);
            }
            Ok(Some(target.new_text(&text)))
        }
        Some(NodeKind::CData) => Ok(Some(
            target.new_cdata(&source.text_content(node).unwrap_or_default()),
        )),
        Some(NodeKind::Comment) => {
            let content = source.comment(node).unwrap_or("");
            Ok(target.new_comment(content).ok())
        }
        _ => Ok(None),
    }
}

/// Import all children of `source_parent` into `target_parent`.
fn import_children(
    target: &mut Document,
    source: &Document,
    source_parent: NodeId,
    target_parent: NodeId,
) -> Result<(), XmlError> {
    for child in source.children(source_parent) {
        if let Some(cloned) = import_node(target, source, child)? {
            target.append_child(target_parent, cloned)?;
        }
    }
    Ok(())
}

/// Build the extraction wrapper (C# `extract_assets` lines 650-656 / 704-708):
/// `<ModOps><ModOp GUID='…' Type='Replace' Path ='/'><Asset>…</Asset></ModOp></ModOps>`.
fn build_asset_wrapper(source: &Document, asset: NodeId, guid: &str) -> Result<Document, XmlError> {
    let mut wrapper = Document::parse("<ModOps><ModOp></ModOp></ModOps>")?;
    let root = wrapper
        .root_element()
        .ok_or_else(|| XmlError::InvalidOperation("wrapper root missing".to_owned()))?;
    let modop = wrapper
        .child(root, "ModOp")
        .ok_or_else(|| XmlError::InvalidOperation("wrapper ModOp missing".to_owned()))?;
    // Attribute order matches the C# wrapper string: GUID, Type, Path.
    wrapper.set_attr(modop, "GUID", guid)?;
    wrapper.set_attr(modop, "Type", "Replace")?;
    wrapper.set_attr(modop, "Path", "/")?;
    let cloned = import_node(&mut wrapper, source, asset)?;
    if let Some(asset_node) = cloned {
        wrapper.append_child(modop, asset_node)?;
    }
    Ok(wrapper)
}

/// Build the merge base used by C# lines 373-384:
/// `<ModOps><ModOp GUID='…' Type='Replace' Path ='/'><Asset><Template>…
/// </Template><Values></Values></Asset></ModOp></ModOps>`.
fn build_merge_base(guid: &str, template: &str) -> Result<Document, XmlError> {
    let mut document = Document::parse("<ModOps><ModOp></ModOp></ModOps>")?;
    let root = document
        .root_element()
        .ok_or_else(|| XmlError::InvalidOperation("merge base root missing".to_owned()))?;
    let modop = document
        .child(root, "ModOp")
        .ok_or_else(|| XmlError::InvalidOperation("merge base ModOp missing".to_owned()))?;
    document.set_attr(modop, "GUID", guid)?;
    document.set_attr(modop, "Type", "Replace")?;
    document.set_attr(modop, "Path", "/")?;
    let asset = document.new_element("Asset")?;
    let template_node = document.new_element("Template")?;
    document.set_text_content(template_node, template)?;
    let values = document.new_element("Values")?;
    document.append_child(asset, template_node)?;
    document.append_child(asset, values)?;
    document.append_child(modop, asset)?;
    Ok(document)
}

// ---------------------------------------------------------------------------
// Legacy serializer (approximates .NET Framework XmlDocument.Save(string))
// ---------------------------------------------------------------------------

/// Serialize a document the way the legacy `XmlDocument.Save(path)` calls did
/// on Windows: UTF-8 bytes without an XML declaration, CRLF line endings,
/// two-space indentation, canonical double-quoted attributes, `<X />` for
/// empty elements and inline serialization for mixed content. See the module
/// docs for the one intentional formatting difference (explicit empty tags).
pub fn serialize_legacy_document(document: &Document) -> String {
    let Some(root) = document.root_element() else {
        return String::new();
    };
    let mut output = String::new();
    write_legacy_element(document, root, 0, false, &mut output);
    output
}

const CRLF: &str = "\r\n";

fn write_legacy_element(
    document: &Document,
    id: NodeId,
    depth: usize,
    inline: bool,
    output: &mut String,
) {
    let Some(name) = document.name(id) else {
        return;
    };
    output.push('<');
    output.push_str(name);
    for attribute in document.attrs(id) {
        output.push(' ');
        output.push_str(attribute.name());
        output.push_str("=\"");
        push_escaped_attribute(output, &attribute.value());
        output.push('"');
    }
    let children: Vec<NodeId> = document
        .children(id)
        .filter(|&child| is_serializable_child(document, child))
        .collect();
    if children.is_empty() {
        // Always self-closing. C# kept `<X></X>` as two indented lines when
        // the element had been explicit-empty in the source; see module docs.
        output.push_str(" />");
        return;
    }
    // .NET's indented writer disables formatting inside mixed content, and
    // the no-format state propagates to descendants (verified with .NET 4.x).
    let mixed = inline
        || children.iter().any(|&child| {
            matches!(
                document.node_kind(child),
                Some(NodeKind::Text) | Some(NodeKind::CData)
            )
        });
    output.push('>');
    for child in &children {
        match document.node_kind(*child) {
            Some(NodeKind::Element) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                write_legacy_element(document, *child, depth + 1, mixed, output);
            }
            Some(NodeKind::Text) => {
                let text = document.text_content(*child).unwrap_or_default();
                push_escaped_text(output, &text);
            }
            Some(NodeKind::CData) => {
                let content = document.text_content(*child).unwrap_or_default();
                output.push_str("<![CDATA[");
                // A CDATA section cannot contain "]]>"; valid sources have
                // separate sections, so this is only a defensive split.
                let mut rest = content.as_ref();
                while let Some(position) = rest.find("]]>") {
                    output.push_str(&rest[..position + 2]);
                    output.push_str("]]><![CDATA[>");
                    rest = &rest[position + 3..];
                }
                output.push_str(rest);
                output.push_str("]]>");
            }
            Some(NodeKind::Comment) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                output.push_str("<!--");
                output.push_str(document.comment(*child).unwrap_or(""));
                output.push_str("-->");
            }
            Some(NodeKind::ProcessingInstruction) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                if let Some((target, data)) = document.processing_instruction(*child) {
                    output.push_str("<?");
                    output.push_str(target);
                    if !data.is_empty() {
                        output.push(' ');
                        output.push_str(data);
                    }
                    output.push_str("?>");
                }
            }
            Some(NodeKind::StrayEndTag) | Some(NodeKind::RawMarkup) => {
                if !mixed {
                    output.push_str(CRLF);
                    push_indent(output, depth + 1);
                }
                output.push_str(document.raw_markup(*child).unwrap_or(""));
            }
            _ => {}
        }
    }
    if !mixed {
        output.push_str(CRLF);
        push_indent(output, depth);
    }
    output.push_str("</");
    output.push_str(name);
    output.push('>');
}

/// Nodes that produce output; whitespace-only text and XML declarations are
/// dropped exactly like `XmlDocument`'s default load + `Save` on Windows.
fn is_serializable_child(document: &Document, node: NodeId) -> bool {
    match document.node_kind(node) {
        Some(NodeKind::Text) => {
            let text = document.text_content(node).unwrap_or_default();
            !is_insignificant_whitespace(&text)
        }
        Some(NodeKind::Declaration) => false,
        Some(
            NodeKind::Element
            | NodeKind::CData
            | NodeKind::Comment
            | NodeKind::ProcessingInstruction
            | NodeKind::StrayEndTag
            | NodeKind::RawMarkup,
        ) => true,
        _ => false,
    }
}

fn push_indent(output: &mut String, depth: usize) {
    for _ in 0..depth {
        output.push_str("  ");
    }
}

/// Text escaping observed from .NET `XmlTextWriter`: `&`, `<`, `>`; quotes and
/// CR/LF stay literal in element text.
fn push_escaped_text(output: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            other => output.push(other),
        }
    }
}

/// Attribute escaping observed from .NET `XmlTextWriter`: `&`, `<`, `>`, `"`,
/// CR and LF (`&#xD;` / `&#xA;`); a tab and single quotes stay literal.
fn push_escaped_attribute(output: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\r' => output.push_str("&#xD;"),
            '\n' => output.push_str("&#xA;"),
            other => output.push(other),
        }
    }
}

// ---------------------------------------------------------------------------
// Output-root and path safety
// ---------------------------------------------------------------------------

/// Validate the output root and return its lexically normalized absolute
/// path. Rejects:
/// * empty paths and filesystem roots;
/// * the current working directory or any of its ancestors;
/// * an output root that exists as a non-directory;
/// * an output root that contains (or is) a source XML file, resolved both
///   lexically and through canonicalization when the paths exist.
///
/// This is the explicit guard the legacy program lacked before an optional
/// recursive delete (`-y`).
pub fn validate_output_root(
    out_dir: &Path,
    source: &LocalSource,
) -> Result<PathBuf, LegacySplitError> {
    let out = absolute_lexical(out_dir)
        .ok_or_else(|| LegacySplitError::UnsafeOutputRoot(format!("invalid path {out_dir:?}")))?;
    if is_filesystem_root(&out) {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "{} is a filesystem root",
            out.display()
        )));
    }
    if let Ok(cwd) = std::env::current_dir()
        && let Some(cwd) = absolute_lexical(&cwd)
        && cwd.starts_with(&out)
    {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "{} is the current working directory or one of its ancestors",
            out.display()
        )));
    }
    if out.exists() && !out.is_dir() {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "{} exists and is not a directory",
            out.display()
        )));
    }
    let mut sources: Vec<&Path> = vec![
        source.assets.as_path(),
        source.templates.as_path(),
        source.properties.as_path(),
    ];
    if let Some(texts) = &source.texts {
        sources.push(texts.as_path());
    }
    for source_path in &sources {
        if let Some(source_abs) = absolute_lexical(source_path)
            && source_abs.starts_with(&out)
        {
            return Err(LegacySplitError::UnsafeOutputRoot(format!(
                "{} contains source file {}",
                out.display(),
                source_abs.display()
            )));
        }
    }
    if let Ok(out_canonical) = fs::canonicalize(&out) {
        for source_path in &sources {
            if let Ok(source_canonical) = fs::canonicalize(source_path)
                && source_canonical.starts_with(&out_canonical)
            {
                return Err(LegacySplitError::UnsafeOutputRoot(format!(
                    "{} (resolved {}) contains source file {}",
                    out.display(),
                    out_canonical.display(),
                    source_canonical.display()
                )));
            }
        }
    }
    Ok(out)
}

/// Make a path absolute and resolve `.` / `..` without touching the
/// filesystem (symlinks are checked separately in [`validate_output_root`]).
fn absolute_lexical(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let absolute = std::path::absolute(path).ok()?;
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    Some(normalized)
}

fn is_filesystem_root(path: &Path) -> bool {
    path.parent().is_none()
}

/// Create or replace the output root according to the overwrite policy.
/// Returns whether an existing non-empty folder was deleted.
fn prepare_output_root(out: &Path, policy: OverwritePolicy) -> Result<bool, LegacySplitError> {
    let mut replaced = false;
    if out.exists() {
        if !out.is_dir() {
            return Err(LegacySplitError::UnsafeOutputRoot(format!(
                "{} exists and is not a directory",
                out.display()
            )));
        }
        let mut entries = fs::read_dir(out).map_err(|source| LegacySplitError::Io {
            path: out.to_path_buf(),
            source,
        })?;
        if entries.next().is_some() {
            match policy {
                OverwritePolicy::FailIfNotEmpty => {
                    return Err(LegacySplitError::OutputNotEmpty(out.to_path_buf()));
                }
                OverwritePolicy::ReplaceOutputRoot => {
                    fs::remove_dir_all(out).map_err(|source| LegacySplitError::Io {
                        path: out.to_path_buf(),
                        source,
                    })?;
                    replaced = true;
                }
            }
        }
    }
    fs::create_dir_all(out).map_err(|source| LegacySplitError::Io {
        path: out.to_path_buf(),
        source,
    })?;
    Ok(replaced)
}

/// Validate explicit modtool targets and return them lexically absolute.
fn validate_modtool_targets(
    targets: &ModToolTargets,
) -> Result<(PathBuf, PathBuf), LegacySplitError> {
    let sibling = absolute_lexical(&targets.sibling_root).ok_or_else(|| {
        LegacySplitError::UnsafeOutputRoot(format!(
            "invalid modtool sibling root {:?}",
            targets.sibling_root
        ))
    })?;
    if is_filesystem_root(&sibling) {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "modtool sibling root {} is a filesystem root",
            sibling.display()
        )));
    }
    if sibling.exists() && !sibling.is_dir() {
        return Err(LegacySplitError::UnsafeOutputRoot(format!(
            "modtool sibling root {} exists and is not a directory",
            sibling.display()
        )));
    }
    let collection = absolute_lexical(&targets.collection_path).ok_or_else(|| {
        LegacySplitError::UnsafePath(format!(
            "invalid collection.xml path {:?}",
            targets.collection_path
        ))
    })?;
    if is_filesystem_root(&collection) || collection.file_name().is_none() {
        return Err(LegacySplitError::UnsafePath(format!(
            "collection.xml path {} does not name a file",
            collection.display()
        )));
    }
    if collection.exists() && collection.is_dir() {
        return Err(LegacySplitError::UnsafePath(format!(
            "collection.xml path {} is a directory",
            collection.display()
        )));
    }
    Ok((sibling, collection))
}

/// Write `bytes` to `root/relative`, validating `relative` as a safe relative
/// path and creating parent directories (C# `Directory.CreateDirectory`).
fn write_relative_file(root: &Path, relative: &str, bytes: &[u8]) -> Result<(), LegacySplitError> {
    let safe = SafeRelativePath::parse(relative)
        .map_err(|_| LegacySplitError::UnsafePath(relative.to_owned()))?;
    let target = root.join(safe.as_path());
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|source| LegacySplitError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(&target, bytes).map_err(|source| LegacySplitError::Io {
        path: target,
        source,
    })
}

fn save_legacy_document(document: &Document, path: &Path) -> Result<(), LegacySplitError> {
    let xml = serialize_legacy_document(document);
    fs::write(path, xml.as_bytes()).map_err(|source| LegacySplitError::Io {
        path: path.to_path_buf(),
        source,
    })
}
