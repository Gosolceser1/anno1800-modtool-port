//! AutoIt Farm and Factory editor load/save/zeroing/fertility/tier/ingredient/
//! incident/boost backend — direct Rust port.
//!
//! # Authoritative source
//!
//! All line references are to `_research/autoit/AssetEditor.decoded.au3`
//! (SHA-256 `0D2723C6…EF22F716`); the 5.55 delta (`_research/autoit/5.55.delta.diff`)
//! only adds two unrelated global variables (`$BTMOVEUP`, `$BTMOVEDOWN`) and
//! reworks Docklands trader rows — no Farm/Factory function changed in 5.55.
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `ZEROFARM` | 48472–48517 | [`FarmModel::zero`] |
//! | `ZEROINGREDIENTS` | 48518–48531 | [`FactoryModel::zero_ingredients`] / [`FarmModel::zero_ingredients`] |
//! | `GETOUTPUT` | 48532–48561 | [`get_output`] |
//! | `RECURSETIERS` | 48562–48596 | [`recurse_tiers`] |
//! | `CREATETIERDATA` | 48597–48732 | [`create_tier_data`] |
//! | `CREATETIERS` | 49040–49199 | [`create_tiers`] |
//! | `FIXMAINFACTORY` | 49303–49319 | [`fix_main_factory`] |
//! | `ZEROINCIDENTINFECTABLE` | 50571–50591 | [`IncidentFactors::zero`] |
//! | `ZEROFACTORY` | 50592–50633 | [`FactoryModel::zero`] |
//! | `XMLREADINCIDENTINFECTABLE` | 50721–50799 | [`IncidentFactors::load`] |
//! | `LOADFACTORYXML` | 50800–50838 | [`FactoryModel::load`] / [`load_factory_xml`] |
//! | `LOADFACTORYXML_INTERNAL` | 50839–51047 | [`FactoryModel::load`] / [`FactoryModel::load_with_lookups`] |
//! | `HANDLEFARMAREARADIO` | 51048–51097 | [`handle_farm_area_radio`] |
//! | `XMLGETCOSTSFARMSFACTORIES` (helper) | 51196–51256 | [`load_costs`] / [`FarmModel::load`] / [`FactoryModel::load`] |
//! | `LOADFARMXML` | 51257–51290 | [`FarmModel::load`] / [`load_farm_xml`] |
//! | `LOADFARMXML_INTERNAL` | 51291–51628 | [`FarmModel::load`] / [`FarmModel::load_with_lookups`] |
//! | `REFRESHTABRESIDENTS` | 53034–53042 | [`refresh_tab_residents`] |
//! | `SAVEFACTORY7` | 53413–53730 | [`FactoryModel::apply`] + [`prod_boost_modop`] |
//! | `XML_MAKESAVEINCIDENTINFECTABLE` | 53780–53837 | [`IncidentFactors::apply`] |
//! | `SAVEFARM` | 54004–54365 | [`FarmModel::apply`] + [`prod_boost_modop`] + [`farm_field_module_modops`] |
//! | `CLONEFARMFIELD` | 57950–58022 | [`clone_farm_field_wrapper`] / [`farm_field_list_entries`] |
//! | `FERTCREATEFARMFIXMOD` | 58023–58030 | [`fert_create_farm_fix_mod`] |
//! | `FERTCLOSEFARMFIXMOD` | 58031–58034 | [`fert_close_farm_fix_mod`] |
//! | `FERTSAVE` | 58035–58139 | [`fert_save`] |
//! | `FERTGETCHECKPOS` | 58140–58148 | [`fert_get_check_pos`] |
//! | `FERTUPDATE` | 58149–58197 | [`fert_update`] |
//! | `FERTRESTORE` | 58198–58201 | [`fert_restore`] |
//! | `XMLOUTPUTTERRAINTYPE` | 59358–59388 | [`xml_output_terrain_type`] (used by both models' `apply`) |
//! | `FFILLFERTILITY` | 62779–62787 | [`ff_fill_fertility`] |
//! | `UPDATEFERTILITY` | 62956–62961 | [`update_fertility`] |
//! | `ISPRODBOOSTENABLED` | 66052–66058 | [`is_prod_boost_enabled`] |
//! | `CHECKSLOTOPTIONS` | 66747–66753 | [`check_slot_options`] |
//! | `PC_CHOOSE_DOUBLE` | 72273–72297 | [`pc_choose_double`] |
//! | `GETREGION` / `GETREGION_INTERNAL` | 47265–47273 / 47290–47305 | [`get_region`], [`filename_wild`], [`RegionDictionary::get_region_internal`], [`get_region_internal`] |
//! | `GETREGIONNUM` (+ caller default menu GUIDs) | 48245–48263 / 67239–67249 | [`get_region_num`], [`default_build_menu_guid_for_region`] |
//! | `$ODICTREGIONS` / `regions.cache` / `UPDATEREGIONSDICT` / `DICTTOFILE` | 44356–44365, 44826–44832, 56310–56315, 61407 | [`RegionDictionary`] |
//! | `ZEROPRODUCT` | 50370–50393 | [`zero_product_defaults`], [`ProductZeroDefaults`] |
//! | `XMLOUTPUTUPGRADES` | 59354–59357 | [`xml_output_upgrades`], [`WarehouseUpgradeOutput`] |
//! | `GETMAXRES` / `$FRESIDENTS` | 62962–62970 / 39102 | [`get_max_res`], [`get_max_res_for_population`], [`get_max_res_xml`], [`RESIDENT_POPULATION_FILES`] |
//!
//! Helpers ported because the listed functions call them: `CLEANSTRING`
//! (44131–44182), `TEXTFORID` (44854–44868), `GETREGIONSTRING` / `SETREGIONSTRING`
//! (48226–48244 / 47650–47671), `GETPARTICIPANTNUMFORNAME` (50083–50092),
//! `GETOBJECTREGION` (63106–63123), `MODCHECKCOMPATIBILITY` (44680–44686),
//! `GETFREEGUID`/base-GUID rules (57401–57410), `GETMODELID` external lookup
//! replaced by raw `model_filename`, and the `ARRPARTICIPANTS`,
//! `QMININGAREAS*`, fertility and material tables.
//!
//! # Architecture: typed model + surgical DOM patches
//!
//! The AutoIt editors copied an asset into a temporary `assets.xml`, deleted
//! whole sections (`Costs`, `Maintenance`, `IncidentInfectable`, `Heated`,
//! `ModuleOwner`, `FactoryOutputs`, …) and rebuilt them from GUI controls. That
//! loses unknown children, inheritance metadata (`<VectorElement>`), comments
//! and element order. This port keeps a typed model ([`FarmModel`],
//! [`FactoryModel`]) and applies **only semantic differences** to the existing
//! DOM (`modtool_core::asset_xml::Document`):
//!
//! * `load` → `apply` with no edits changes nothing and serializes
//!   byte-identically (verified on all real retail Farm/Factory assets).
//! * setting a field writes/creates only that field; clearing it removes only
//!   that field.
//! * list entries preserve unknown children (`VectorElement`,
//!   `ShutdownThreshold`, comments) when edited; untouched entries are not
//!   rewritten; clearing an entry removes the entry.
//! * missing containers are created lazily when a value actually has to be
//!   written (the original failed on missing `Cost`/`FactoryBase` parents).
//!
//! No GUI controls are created here. The native Win32 Farm/Factory forms bind
//! these models directly (`modtool-gui::building_app`); file/ModOps packaging
//! (`CREATEMOD`, `SAVEMODTOOLDATA`, `OUTPUTBUILDMENU`, `OUTPUTTRIGGERS`,
//! `OUTPUTPOOLLISTS`, `PACKMOD`, language files, install) is handled by
//! `buildmenu`/`triggers`/`modtool-mods` and the `modtool-gui` export flow
//! (`createmod_ui`/`packaging`), and is only referenced here through pure
//! helper fragments where the AutoIt save wrote extra ModOps
//! ([`prod_boost_modop`], [`farm_field_module_modops`]).
//!
//! # Deliberate deviations (original defects fixed, not copied)
//!
//! 1. **Costs and maintenance are not rebuilt from six/2 slots.** The original
//!    dropped Ingredient-only/`VectorElement` placeholder cost items
//!    (150/173 retail assets have six cost items, most of them inherited) and
//!    recomputed `InactiveAmount` / inserted defaults on every save. Here all
//!    items stay in the model and are diff-patched; `VectorElement`,
//!    `ShutdownThreshold`, comments and extra children survive edits.
//!    When the list length changes, items are aligned by identity
//!    (`Ingredient`, or `Amount` for amount-only inherited entries; `Product`
//!    for maintenance/inputs/outputs) via LCS, so removing a first slot removes
//!    only that DOM item and every surviving item keeps its own metadata.
//!    Clearing a cost/maintenance slot removes that entry (the original
//!    dropped all placeholders on every save). `set_maintenance` applies the
//!    `InactiveAmount = Int(Amount / 2)` rule; direct field edits are not
//!    silently rewritten.
//! 2. **Factory inputs are loaded when `Product`+`StorageAmount` exist without
//!    `Amount`** (9 retail items, e.g. 1010304 input `1591`); the original
//!    required all three and silently dropped the input on the next save.
//!    Factory outputs are no longer limited to the first item.
//! 3. **`Standard/Name` is not replaced by the localized text lookup.** The
//!    original loaded `TEXTFORID(GUID)` into the name field and wrote it back,
//!    turning `agriculture_01 (Grain Farm)` into `Grain Farm` on first save.
//!    [`FarmModel::name`] is the raw XML value; [`text_for_id`] /
//!    `display_name` provide the localized display text separately.
//! 4. **Region default.** The original turned a missing/empty
//!    `AssociatedRegions` into `Arctic` for every building. The port only
//!    falls back to `Arctic` when the asset template contains `Arctic`.
//! 5. **Terrain/decal.** The original always rewrote `Blocking` from an
//!    (uninitialised) decal checkbox, zeroing `GroundDecalAsset`/
//!    `GroundDecalInvisible`/`GroundDecalAssetExtra`/`HasBuildingBaseTiles`
//!    on every save. [`FarmModel::show_decals_offshore`] /
//!    [`FactoryModel::show_decals_offshore`] are derived on load
//!    (`terrain != Terrain`, matching the public loader 60333–60350); the
//!    decal branch runs only when terrain, decal choice or region changed.
//!    `HasBuildingBaseTiles` is preserved on solid ground instead of being
//!    forced to `0` (retail assets such as 101331 rely on it).
//!    [`xml_output_terrain_type`] exposes the computed targets.
//! 6. **`InfluenceCostType` default `None` is not invented.** The original
//!    wrote `<InfluenceCostType>None</InfluenceCostType>` for every asset
//!    lacking it; the port leaves it absent unless a real value is set.
//! 7. **`Industrializable`/`Heated`/`IsMainFactory`/`CycleTime`/`ModuleBuildRadius`/
//!    `CutTree` use semantic defaults**: an absent `BoostedByIndustrialization` means
//!    *enabled* (as the original loader treats it), absent `RequiresHeat`
//!    inside an existing `<Heated>` means *heated*, absent `IsMainFactory`
//!    means `0`, absent `CycleTime` means `30`, absent `ModuleBuildRadius`
//!    means `0` and absent `CutTree` means disabled. They are only written
//!    when the model value actually differs, so unchanged saves do not add
//!    default elements.
//! 8. **`HardFarmsConfig` is saved.** The original loaded it into an
//!    off-screen control (`$IHARDCONFIG`, 51318–51321) and never wrote it
//!    back; the port persists changes. `Set`/`AdditionalModule`/`ModuleGUID`/
//!    `FertilizerModuleData` are removed on clear instead of being recreated
//!    empty. Free-area fields (`MaxWorkerAmount`, `NeededAreaPercent`,
//!    `InfluenceRadius`, `WorkerPause`, `WorkerUnit`, `FreeAreaType`) are also
//!    removed when cleared; the original wrote only non-empty controls and
//!    left stale values behind.
//! 9. **Switching ModuleOwner/FreeArea mode only removes the abandoned section
//!    on an actual mode change**; an untouched mode keeps unknown siblings.
//!    `CutTree=1` is written when ticked (original only ever wrote `0`).
//!    `Motorizable` matching is case-insensitive (`Tractor`/`Silo` are the
//!    real spellings) and works on the RAW text.
//! 10. **Incident factors preserve unknown fields and containers**
//!     (`DensityFactor`, `FactoryHappinessFactor`, `HappinessThreshold`,
//!     `Infectable`, `Explosion/ExplosionCoreDamage`, …). Only the 19 fields
//!     the dialog edits are diff-patched; empty containers are not invented.
//! 11. **Factory `Slot` selection is preserved when `WorkArea` is not in the
//!     combo table** (original blanked `SlotType`/`WorkArea`), and snap/
//!     logistic children are only rewritten when the selection changed.
//! 12. **`LogisticNode`**: clearing the railway removes only `PathLayers`
//!     instead of deleting the whole node (which dropped `TransporterAsset`,
//!     `OilPumpsNeeded`, …).
//! 13. **Fertility**: `FERTGETCHECKPOS` returns `Option<usize>` (0-based) and
//!     unknown fertility GUIDs are skipped before indexing `FERTFIELDS` (the
//!     original probed `FERTFIELDS[0]` for unknown GUIDs such as 6250/6251);
//!     `UPDATEFERTILITY(0)` (the "no fertility" row) returns `None` instead of
//!     setting the GUID to the list-length value `28`; region fertility sets
//!     are patched in place (order and comments preserved instead of
//!     delete/re-append); empty `FertilizerModuleData` etc. are not created;
//!     farm-fix comment text is sanitised (`--` → `- -`, trailing `-` → `- `)
//!     instead of writing malformed XML comments; `FERTRESTORE` validates the
//!     source before deleting the working copy; a missing FarmFix document is
//!     treated as "not irrigation" exactly like the original.
//! 14. **`GETOUTPUT`/`FIXMAINFACTORY`/`PC_CHOOSE_DOUBLE` match GUID tokens
//!     exactly** instead of `StringInStr` substrings, and `PC_CHOOSE_DOUBLE`
//!     checks compatibility per candidate instead of on the joined list.
//! 15. **`REFRESHTABRESIDENTS`** guards the float division; returns `None`
//!     when the original would leave the control untouched, and rounds with
//!     `f64::round` (half away from zero).
//! 16. **`FarmModel::apply` / `FactoryModel::apply` do not rewrite
//!     `Asset/Template`, `Standard/GUID`, `IconFilename` or `SoundEmitter`
//!     unless set.** `template`/`guid` are read-only identity; a caller
//!     building a brand-new wrapper writes `<Template>` itself (the original
//!     `_XMLREPLACE(…, "Template", $THISTEMPLATE)` is a packaging step). The
//!     original always wrote a derived icon path and copied the sound section
//!     from the external wrapper cache; the port exposes
//!     [`mod_icon_filename`] and [`copy_sound_emitter`] for those operations.
//! 17. **`CLEANSTRING` `.xml` removal is dead in the original** (`.` is
//!     replaced by `_` at 44146, before `StringReplace($NAME, ".xml", "")` at
//!     44150/44170). Both [`clean_string`] and
//!     [`crate::translation::clean_string`] keep that source order for parity,
//!     so `Icon.xml` becomes `icon_xml` (`$LOW = 1`) or `Icon_xml`
//!     (`$LOW = 2`), never `icon`/`Icon`.
//! 18. **`ISPRODBOOSTENABLED` uses the parsed DOM** instead of a line
//!     substring scan, so a commented-out `<Factory>GUID</Factory>` no longer
//!     counts as enabled.
//! 19. **`GETREGION` lookup key (fixed legacy miss).** `GETREGION($FILE)`
//!     resolves a wrapper with `FILENAMEWILD` and then passed the resolved
//!     *file path* to `GETREGION_INTERNAL`, while `$ODICTREGIONS` is keyed by
//!     asset GUID (44356–44365, 44826–44832, 56310–56315) — so the lookup
//!     always missed. [`get_region`] resolves the wrapper like
//!     `FILENAMEWILD` (subset: direct pattern, `_tAll` stem fallback, empty-file
//!     fallback, `$G_PREFER_MODS` `_MOD].xml` preference; sorted directory
//!     order) and tries dictionary keys in order: resolved path, GUID parsed
//!     from the wrapper name (`<GUID> […]`), leading integer of `$FILE`, then
//!     `$FILE` itself. `RegionDictionary::from_cache_text` keeps the first
//!     duplicate key (AutoIt `Dictionary.Add` errors on duplicates) and
//!     `to_cache_text` emits sorted keys.
//! 20. **`GETREGIONNUM` dead appends.** The legacy `$REGION = 1..4`
//!     assignments overwrite earlier values after dead
//!     `If StringLen($REGION) Then $REGION &= ";"` lines (mixing number and
//!     string), so it returns the highest checked region index only
//!     (`1` Moderate, `2` Colony01, `3` Arctic, `4` Africa, `0` none).
//!     [`get_region_num`] keeps that observable behavior and drops the dead
//!     semicolon appends; [`default_build_menu_guid_for_region`] ports the
//!     caller's switch (67240–67249).
//! 21. **`ZEROPRODUCT` is data-only.** [`ProductZeroDefaults`] lists the
//!     exact cleared controls (fields, checkbox states, six expedition
//!     slots, ten demand values, empty demand resident list); the native
//!     Product form must apply these values itself (GUI hook, not in this
//!     crate).
//! 22. **`XMLOUTPUTUPGRADES` is a dead stub in 5.5/5.55** (59354–59357:
//!     reads `$IWAREHOUSEUPGRADEGUID`, returns when `Int($UGUID) = 0`, then
//!     ends without writing anything; called from `SAVEPUBLIC`, 60987).
//!     [`xml_output_upgrades`] reports that branch faithfully with an empty
//!     `modops` list and does not invent upgrade ModOps.
//! 23. **`GETMAXRES`** returns `i64` (`0` when the temp Population file,
//!     `//ModOp/ResidentMax` or a numeric value is missing; the legacy
//!     returned the string or `0`); [`get_max_res`] rejects traversal in the
//!     population file name and is read-only.
//!
//! # Deferred / dead / GUI-only (documented, not silently dropped)
//!
//! * Dead 5.5-only functions, not ported: `_READINCIDENTINFECTABLE`
//!   (50634–50712, superseded by `XMLREADINCIDENTINFECTABLE`),
//!   `FAC_ADDINGREDIENT` (53043–53055), `FAC_SETINGREDIENT` (53056–53063),
//!   `SAVEPRJINCIDENTINFECTABLE` (53365–53405),
//!   `LOADPRJINCIDENTINFECTABLE` (53739–53779).
//! * Pure widget/layout creators: `CREATEFARMGUI`, `CREATEFACTORYGUI`,
//!   `CREATEFERTILITYGUI`, `CREATEINCIDENTINFECTABLEGUI`, `FARM_EDITOR`,
//!   `FACTORY7_EDITOR`, `FARMCREATE*`, `CLONEFARMFIELD`'s modal dialog and
//!   `FERT*` button handlers. Their data/state logic is in this module; the
//!   native forms live in `modtool-gui` (`building_app.rs`, `fertility_ui.rs`,
//!   `clonefarmfield_ui.rs`, `dialogs.rs`). The GUI apps and F14
//!   `createmod_ui`/`packaging` wire the export/install steps below.
//! * External file/packaging steps called inside `LOAD*`/`SAVE*`:
//!   `FILENAMEFROMID`, `SETNEXTMODEL`, `LOADMODTOOLDATA` (author/version
//!   metadata), `LOADGENERAL`, `FINDTRIGGERS`, `ADDUSEDGUID`, `GETFREEGUID`,
//!   `ADDTEXT`/`ADDTHISTEXT`, `MENUSUSING`/`GETPRODCHAIN` (fed in through
//!   [`EditorLookups`], implemented in `buildmenu`), `GETEFFECTLISTS` (fed in
//!   through [`EditorLookups`]), `OUTPUTBUILDMENU`, `OUTPUTTRIGGERS`,
//!   `OUTPUTPOOLLISTS`, `OUTPUTPRODUCTIONCHAIN`, `XGETMODELSTRING`,
//!   `BEAUTIFYXML` (formatting is not preserved
//!   requirement; DOM serialization keeps untouched lexical form),
//!   `PERFORMSAVECHECKS`, `CREATEMOD`, `SAVEMODTOOLDATA`, `SAVELANGUAGES`,
//!   `PICKUPMODS`, `SCANOBJECTIO`, `AUTOINSTALL`, `UPDATEREGIONSDICT`,
//!   `PACKMOD`, `CREATEMODTAG`, `ASKOVERWRITE`, `GETUSERVALUE`,
//!   `SHOWINFOMSG`/`HIDEINFOMSG`, `ANNOUNCESUCCESS` (kept outside this
//!   backend; ported by the GUI export flow and the `export`/`packaging`/
//!   `translation`/`triggers` backends).
//! * `COPYSECTIONXML` is replaced by the typed equivalents
//!   [`copy_sound_emitter`] and [`farm_field_asset_insert_modop`]; the old
//!   `_tAll`/`_tFarmsMODs` directory scans remain outside this module.
//! * `SAVEFARM`'s custom farm-field insert (`COPYSECTIONXML(FIELDGUID,
//!   "\Asset\", …)`, 54322–54330) needs the external `_tAll` wrapper cache;
//!   [`farm_field_asset_insert_modop`] produces the same
//!   `addNextSibling GUID=502338` fragment from a supplied wrapper document.
//! * `FarmModel`/`FactoryModel` do not model `WarehouseTransporterAsset`,
//!   `SoundEmitter`, `Verification`, `Skin`, … they are preserved untouched
//!   in the DOM. The AutoIt Farm/Factory loaders never read a warehouse field;
//!   warehouse/public assets belong to `editors_objects`.
//! * `CREATETIERS`'s tier-icon refresh, `FERT*` badge images, `CLONEFARMFIELD`
//!   list-dialog and the `FERTUPDATE`-driven checkbox controls are GUI work.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use modtool_core::path::SafeRelativePath;
use modtool_mods::clone::{CloneError, CloneOptions, clone_modops_bytes};
use modtool_mods::guid::Guid;
use serde::Serialize;
use thiserror::Error;

use crate::translation::{GuiTranslations, gui_translate};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from the Farm/Factory editor backend.
#[derive(Debug, Error)]
pub enum EditorError {
    /// DOM parse/serialize/edit failure.
    #[error(transparent)]
    Xml(#[from] XmlError),
    /// File system failure.
    #[error("i/o error on {path}: {source}")]
    Io {
        /// Path being read/written.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },
    /// The document contains no `<Asset>` element.
    #[error("no <Asset> element in document")]
    MissingAsset,
    /// The asset has no `Values/Standard/GUID`.
    #[error("asset is missing Values/Standard/GUID")]
    MissingGuid,
    /// A required wrapper element is not present.
    #[error("expected <{expected}> element, found <{found}>")]
    UnexpectedRoot {
        /// Expected element name.
        expected: &'static str,
        /// Found element name.
        found: String,
    },
    /// `CLONEFARMFIELD`/MODCLONE failure.
    #[error(transparent)]
    Clone(#[from] CloneError),
    /// A GUID argument is not a canonical decimal GUID.
    #[error("invalid GUID {0:?}")]
    InvalidGuid(String),
    /// A fertility region file has no `AllowedFertilities`.
    #[error("region document has no AllowedFertilities element")]
    MissingAllowedFertilities,
    /// Invalid argument for a helper.
    #[error("invalid argument: {0}")]
    Invalid(String),
}

fn io_error(path: &Path, source: std::io::Error) -> EditorError {
    EditorError::Io {
        path: path.to_path_buf(),
        source,
    }
}

// ---------------------------------------------------------------------------
// Shared constants and tables (all from the AutoIt source)
// ---------------------------------------------------------------------------

/// Lowest custom MOD GUID (`$G_BASEGUIDLOWEST`, 38958).
pub const BASE_GUID_LOWEST: u64 = 1_400_000_000;

/// `$ARRPARTICIPANTS` (39254): participant archetype names by combo index.
pub const PARTICIPANT_ARCHETYPES: [&str; 12] = [
    "Resident_tier01_atWork",
    "Resident_tier02_atWork",
    "Resident_tier03_atWork",
    "Resident_tier04_atWork",
    "Resident_tier05_atWork",
    "SA_Resident_tier01_atWork",
    "SA_Resident_tier02_atWork",
    "Arctic_Resident_tier01_atWork",
    "Arctic_Resident_tier02_atWork",
    "Africa_Resident_tier01",
    "Africa_Resident_tier02",
    "Africa_Resident_tier03",
];

/// `$QMININGAREASID` (39095): work-area GUID by `CBWORKAREAS` combo index.
pub const WORK_AREA_IDS: [&str; 14] = [
    "", "100418", "1010542", "1010543", "1010545", "1010546", "1010547", "1010549", "116031",
    "120271", "120273", "120274", "1354", "1309",
];

/// `$QMININGAREASTEXT` (39096): work-area label by combo index.
pub const WORK_AREA_LABELS: [&str; 14] = [
    "none",
    "clay",
    "coal",
    "iron",
    "zinc",
    "copper",
    "cement",
    "gold_ore",
    "gold_ore_arctic",
    "water_pump",
    "paper_mill",
    "clay_harvester",
    "SAGas",
    "Bauxite",
];

/// `$QMININGAREASTAGS` (39097): `Slot/SlotType` value by combo index.
pub const WORK_AREA_TAGS: [&str; 14] = [
    "", "Clay", "Coal", "Iron", "Tin", "Copper", "Cement", "GoldOre", "GoldOre", "River", "River",
    "River", "SAGas", "Bauxite",
];

/// `$MATERIALAFRICA` (51203): default cost ingredients for Africa.
pub const MATERIAL_AFRICA: [&str; 6] = [
    "1010017", "114356", "114402", "1010207", "1010218", "1010196",
];

/// `$MATERIALARCTIC` (51204).
pub const MATERIAL_ARCTIC: [&str; 6] = [
    "1010017", "1010196", "1010205", "1010218", "1010207", "1010202",
];

/// `$MATERIALCOLONY01` (51205).
pub const MATERIAL_COLONY01: [&str; 6] = [
    "1010017", "1010196", "1010205", "1010218", "1010207", "1010202",
];

/// `$MATERIALMODERATE` (51206): default for every non-Africa region.
pub const MATERIAL_MODERATE: [&str; 6] = [
    "1010017", "1010196", "1010205", "1010218", "1010207", "1010202",
];

/// Region IDs checked by `GETREGIONSTRING` (48226–48244) in output order.
pub const REGION_NAMES: [&str; 4] = ["Moderate", "Colony01", "Arctic", "Africa"];

/// Fertility-set asset GUIDs for the four region tabs (`$RID`, 58036).
pub const FERTILITY_REGION_RIDS: [&str; 4] = ["5000000", "5000001", "160001", "114327"];

/// Farm-field GUID per fertility row (`$FERTFIELDS`, 58037; index 0 = tab 1).
/// Empty entries are fertilities that have no editable farm field.
pub const FERTILITY_FIELDS: [&str; 28] = [
    "1010273", "100656", "1010270", "1010272", "1010334", "1010338", "1010337", "1010336",
    "1010335", "1010559", "", "", "", "1010274", "114490", "114492", "114494", "114495", "114496",
    "114488", "", "", "100657", "", "101282", "101253", "101280", "",
];

/// Fertility GUID per row (`$FERTGUIDS`, 58038; index 0 corresponds to AutoIt
/// index 1).
pub const FERTILITY_GUIDS: [&str; 28] = [
    "1010569", "1010570", "1010571", "1010572", "1010573", "1010574", "1010575", "1010576",
    "1010577", "1010581", "112858", "112859", "112860", "114236", "114343", "114345", "114347",
    "114348", "114349", "114352", "115264", "118727", "120013", "120018", "120038", "120039",
    "120040", "120017",
];

/// Rows of the fertility matrix (AutoIt `For $T = 1 To 28`, 58063 / 58144).
pub const FERTILITY_ROWS: usize = 28;

/// `FIXMAINFACTORY` unconditionally auto-checks when the output is not in the
/// output index; these output GUIDs are excluded from `GETOUTPUT` for the main
/// factory relation (48545).
const OUTPUT_SPECIAL_CASES: [&str; 4] = ["124737", "124738", "124739", "2000006000"];

/// Coal-mine / participant special cases in `GETOUTPUT` (48554–48558).
const COAL_MINE_A: &str = "1010304";
const COAL_MINE_B: &str = "1010298";

/// Participant table used inside `GETOUTPUT` for the coal-mine swap.
const PARTICIPANTS_COAL_SWAP_LOW: usize = 2;
const PARTICIPANTS_COAL_SWAP_HIGH: usize = 5;

/// `$LOADEDTEMPLATE` default for `SAVEFARM` (54051).
pub const DEFAULT_FARM_TEMPLATE: &str = "FarmBuilding";
/// `$LOADEDTEMPLATE` default for `SAVEFACTORY7` (53441).
pub const DEFAULT_FACTORY_TEMPLATE: &str = "FactoryBuilding7";

/// `SAVEFARM` default cycle time (48505 / 54157).
pub const DEFAULT_CYCLE_TIME: &str = "30";
/// `SAVEFARM` default `HardFarmsConfig` control value (48506).
pub const DEFAULT_HARD_FARMS_CONFIG: &str = "0";
/// `SAVEFARM`/`SAVEFACTORY7` `MissingHeatInfolayer` when heated (53657 / 54284).
pub const MISSING_HEAT_INFOLAYER: &str = "116919";
/// `SAVEFARM` field region list (54302).
pub const FARM_FIELD_REGIONS: &str = "Moderate;Colony01;Africa;Arctic";
/// `SAVEFARM` field-clone anchor GUID (54324).
pub const FARM_FIELD_CLONE_ANCHOR: &str = "502338";
/// `SAVEFACTORY7` production-boost ModOp anchor GUID (53664).
pub const PROD_BOOST_GUID: &str = "25000087";
/// `ISPRODBOOSTENABLED` file directory / name (66053).
pub const WORKFORCE_MENU_FILE: &str = "25000087 [WorkforceMenu].xml";

// ---------------------------------------------------------------------------
// Small helpers shared by all models
// ---------------------------------------------------------------------------

/// Map of `TEXTFORID`-style ID → display text (built from game texts files or
/// `READMODLANGTEXT`).
pub type NameMap = BTreeMap<String, String>;

/// `GETPRODCHAIN($GUID, $MENU)` resolver: menu GUID → first production-chain
/// GUID (see [`EditorLookups::production_chain_for_menu`]).
pub type ProductionChainResolver<'a> = &'a dyn Fn(&str) -> Option<String>;

/// One `(field name, target value)` pair of an incident factor group.
type FactorField<'a> = (&'a str, Option<&'a str>);

/// AutoIt `Int()` semantics: leading optional sign + digits, else `0`.
///
/// Used where the original passed a text field to `Int()` (participant
/// thresholds, tier depth guard, `GETMODELID` IDs, region/fertility lists).
pub fn autoit_int(value: &str) -> i64 {
    let trimmed = value.trim_start();
    let mut chars = trimmed.chars().peekable();
    let mut sign = 1i64;
    match chars.peek() {
        Some('-') => {
            sign = -1;
            chars.next();
        }
        Some('+') => {
            chars.next();
        }
        _ => {}
    }
    let mut digits = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            chars.next();
        } else {
            break;
        }
    }
    if digits.is_empty() {
        return 0;
    }
    match digits.parse::<i64>() {
        Ok(number) => number.saturating_mul(sign),
        Err(_) if sign > 0 => i64::MAX,
        Err(_) => i64::MIN,
    }
}

/// `CLEANSTRING($NAME, $LOW = 1)` (44131–44182).
///
/// `low = 0`: strip/replace characters only; `low = 1`: additionally space →
/// `_`, umlaut/`é` transliteration, lower-case and ASCII sanitisation;
/// `low = 2`: umlaut/`é` transliteration without lower-casing. The original
/// replaces `.` with `_` before trying to remove `.xml`, so that removal never
/// matches and a `.xml` suffix survives as `_xml` in every mode (`Icon.xml`
/// → `icon_xml` for `low = 1`, `Icon_xml` for `low = 2`/`0`); the port keeps
/// the same order.
pub fn clean_string(name: &str, low: u8) -> String {
    let mut value = name.to_owned();
    for ch in [
        '|', '?', '\\', '„', '“', '"', '*', '\'', '<', '=', '>', ':', ',',
    ] {
        value = value.replace(ch, "");
    }
    value = value
        .chars()
        .map(|ch| match ch {
            '/' => '-',
            '@' | '.' => '_',
            _ => ch,
        })
        .collect();
    if low == 1 {
        value = value.replace(' ', "_");
        value = value.replace(".xml", "");
        for (from, to) in [
            ("Ä", "Ae"),
            ("Ü", "Ue"),
            ("Ö", "Oe"),
            ("ä", "ae"),
            ("ü", "ue"),
            ("ö", "oe"),
            ("ß", "ss"),
            ("é", "e"),
        ] {
            value = value.replace(from, to);
        }
        value = value.to_lowercase();
        value = value
            .chars()
            .map(|ch| {
                let code = ch as u32;
                if !(48..=57).contains(&code)
                    && !(65..=90).contains(&code)
                    && !(97..=122).contains(&code)
                {
                    '_'
                } else {
                    ch
                }
            })
            .collect();
    } else if low == 2 {
        value = value.replace(".xml", "");
        for (from, to) in [
            ("Ä", "Ae"),
            ("Ü", "Ue"),
            ("Ö", "Oe"),
            ("ä", "ae"),
            ("ü", "ue"),
            ("ö", "oe"),
            ("ß", "ss"),
            ("é", "e"),
        ] {
            value = value.replace(from, to);
        }
    }
    value
}

/// `TEXTFORID($ITEMID, $CLEAN = 0)` (44854–44868) for a borrowed name map.
///
/// Unknown IDs are returned as-is (except `"0"` → `""`) and `&amp;` in mapped
/// text is decoded once, exactly like the original.
pub fn text_for_id(names: &NameMap, id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    if let Some(text) = names.get(id) {
        return text.replace("&amp;", "&");
    }
    if id == "0" {
        return String::new();
    }
    id.to_owned()
}

/// `CLEANSTRING`-ed ID for `TEXTFORID($ID, $CLEAN)` callers: comments in
/// `FERT*` use `$CLEAN = 2`, `FARMCREATE*`/`SAVEFARM` icon names use `$CLEAN = 1`.
pub fn text_for_id_cleaned(names: &NameMap, id: &str, low: u8) -> String {
    let text = text_for_id(names, id);
    clean_string(&text, low)
}

/// Icon path written by `SAVEFARM`/`SAVEFACTORY7` (`"data/modgraphics/icons/icon_" & $CLEANNAME & ".png"`,
/// 53514 / 54097) where `$CLEANNAME = StringLower(CLEANSTRING($ONAME))`.
pub fn mod_icon_filename(display_name: &str) -> String {
    format!(
        "data/modgraphics/icons/icon_{}.png",
        clean_string(display_name, 1)
    )
}

/// Build a [`NameMap`] from a `texts_*.xml` document (`<Text><GUID>…</GUID><Text>…</Text></Text>`).
pub fn name_map_from_texts_doc(doc: &Document) -> NameMap {
    let mut names = NameMap::new();
    for node in doc.descendants_named(doc.root(), "Text") {
        let Some(guid) = doc.child_text(node, "GUID") else {
            continue;
        };
        let Some(text) = doc.child_text(node, "Text") else {
            continue;
        };
        names.insert(guid.trim().to_owned(), text.into_owned());
    }
    names
}

/// Parse an `xml.List` file (e.g. `_lFertilityAll/xml.list`,
/// `_tFarmfieldsAll/xml.list`) the way `_FILEREADTOARRAY` + `String(Int(…))`
/// does: one leading integer per line, normalised through `Int()`.
pub fn parse_list_ids(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        let first = line.chars().next().unwrap_or(' ');
        if !first.is_ascii_digit() {
            continue;
        }
        ids.push(autoit_int(line).to_string());
    }
    ids
}

// -- XML helpers ------------------------------------------------------------

pub(crate) fn path_text(doc: &Document, from: NodeId, path: &[&str]) -> Option<String> {
    doc.find_path(from, path)
        .and_then(|node| doc.text_content(node))
        .map(|text| text.trim().to_owned())
}

pub(crate) fn path_node(doc: &Document, from: NodeId, path: &[&str]) -> Option<NodeId> {
    doc.find_path(from, path)
}

fn ensure_child(doc: &mut Document, parent: NodeId, name: &str) -> Result<NodeId, EditorError> {
    if let Some(existing) = doc.child(parent, name) {
        return Ok(existing);
    }
    let node = doc.new_element(name)?;
    doc.append_child(parent, node)?;
    Ok(node)
}

pub(crate) fn ensure_path(
    doc: &mut Document,
    from: NodeId,
    path: &[&str],
) -> Result<NodeId, EditorError> {
    let mut current = from;
    for name in path {
        current = ensure_child(doc, current, name)?;
    }
    Ok(current)
}

pub(crate) fn remove_children_named(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
) -> Result<bool, EditorError> {
    let nodes: Vec<NodeId> = doc.children_named(parent, name).collect();
    let had = !nodes.is_empty();
    for node in nodes {
        doc.remove(node)?;
    }
    Ok(had)
}

pub(crate) fn set_child_text(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<bool, EditorError> {
    if let Some(existing) = doc.child(parent, name) {
        let current = doc.text_content(existing).unwrap_or_default();
        if current.trim() == value {
            return Ok(false);
        }
        doc.set_text_content(existing, value)?;
        Ok(true)
    } else {
        let node = ensure_child(doc, parent, name)?;
        doc.set_text_content(node, value)?;
        Ok(true)
    }
}

/// Insert or update a known child in canonical order relative to `order`,
/// preserving unknown siblings and their order.
fn set_child_text_ordered(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
    order: &[&str],
) -> Result<bool, EditorError> {
    if let Some(existing) = doc.child(parent, name) {
        let current = doc.text_content(existing).unwrap_or_default();
        if current.trim() == value {
            return Ok(false);
        }
        doc.set_text_content(existing, value)?;
        return Ok(true);
    }
    let node = doc.new_element(name)?;
    doc.set_text_content(node, value)?;
    let position = order.iter().position(|entry| *entry == name);
    let anchor = position.and_then(|index| {
        doc.child_elements(parent).find(|child| {
            doc.name(*child)
                .and_then(|child_name| {
                    order[index + 1..]
                        .iter()
                        .position(|entry| *entry == child_name)
                })
                .is_some()
        })
    });
    match anchor {
        Some(reference) => doc.insert_before(parent, reference, node)?,
        None => doc.append_child(parent, node)?,
    }
    Ok(true)
}

/// Set a path leaf to `value`; `None` removes the leaf if present.
///
/// Parents are created lazily only when a value is written.
fn set_path_value(
    doc: &mut Document,
    from: NodeId,
    path: &[&str],
    value: Option<&str>,
) -> Result<bool, EditorError> {
    if path.is_empty() {
        return Err(EditorError::Invalid("empty path".to_owned()));
    }
    match value {
        Some(value) => {
            let parent = ensure_path(doc, from, &path[..path.len() - 1])?;
            set_child_text(doc, parent, path[path.len() - 1], value)
        }
        None => {
            let Some(parent) = path_node(doc, from, &path[..path.len() - 1]) else {
                return Ok(false);
            };
            remove_children_named(doc, parent, path[path.len() - 1])
        }
    }
}

/// Directory copy used by `FERTRESTORE` (`DirCopy(..., 1)`).
fn copy_dir_recursive(source: &Path, destination: &Path) -> Result<(), EditorError> {
    let metadata = fs::metadata(source).map_err(|error| io_error(source, error))?;
    if !metadata.is_dir() {
        return Err(EditorError::Invalid(format!(
            "{} is not a directory",
            source.display()
        )));
    }
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let entries = fs::read_dir(source).map_err(|error| io_error(source, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error(source, error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| io_error(&entry.path(), error))?;
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), &target).map_err(|error| io_error(&entry.path(), error))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Shared typed value types
// ---------------------------------------------------------------------------

/// The four region checkboxes (`GETREGIONSTRING` 48226–48244,
/// `SETREGIONSTRING` 47650–47671). Order of serialization is Moderate,
/// Colony01, Arctic, Africa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct RegionSet {
    /// `$CMODERATE`
    pub moderate: bool,
    /// `$CCOLONY01`
    pub colony01: bool,
    /// `$CARCTIC`
    pub arctic: bool,
    /// `$CAFRICA`
    pub africa: bool,
}

impl RegionSet {
    /// Empty selection.
    pub const fn new() -> Self {
        Self {
            moderate: false,
            colony01: false,
            arctic: false,
            africa: false,
        }
    }

    /// `SETREGIONSTRING($LINE)` (47650–47671): substring checks, so a value
    /// like `Moderate;Colony01` sets both boxes.
    pub fn from_region_string(value: &str) -> Self {
        Self {
            moderate: value.contains("Moderate"),
            colony01: value.contains("Colony01"),
            arctic: value.contains("Arctic"),
            africa: value.contains("Africa"),
        }
    }

    /// `GETREGIONSTRING()` (48226–48244).
    pub fn to_region_string(self) -> String {
        let mut value = String::new();
        for (checked, name) in [
            (self.moderate, "Moderate"),
            (self.colony01, "Colony01"),
            (self.arctic, "Arctic"),
            (self.africa, "Africa"),
        ] {
            if checked {
                if !value.is_empty() {
                    value.push(';');
                }
                value.push_str(name);
            }
        }
        value
    }

    /// Whether no region is ticked.
    pub fn is_empty(self) -> bool {
        !(self.moderate || self.colony01 || self.arctic || self.africa)
    }

    /// `GETOUTPUT` region filter (48548): a candidate matches when its
    /// `AssociatedRegions` string contains the name of any ticked region.
    pub fn matches_object_region(self, object_region: &str) -> bool {
        (self.moderate && object_region.contains("Moderate"))
            || (self.colony01 && object_region.contains("Colony01"))
            || (self.arctic && object_region.contains("Arctic"))
            || (self.africa && object_region.contains("Africa"))
    }
}

/// `Building/TerrainType` (50926–50935, 51353–51365) and the `CBTERRAINTYPE`
/// combo order (71802–71805, 72304–72307).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainType {
    /// `Terrain` (index 0, "Solid ground").
    #[default]
    Terrain,
    /// `Coast` (index 1, "Coast only").
    Coast,
    /// `Water_Excluding_Coast` (index 2, "Water only").
    WaterExcludingCoast,
    /// `Water_Including_Coast` (index 3, "Water and coast").
    WaterIncludingCoast,
}

impl TerrainType {
    /// Parse `Building/TerrainType`; unknown/missing values are `Terrain`
    /// (the loader's `Else` branch).
    pub fn from_xml(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("Coast") => Self::Coast,
            Some("Water_Excluding_Coast") => Self::WaterExcludingCoast,
            Some("Water_Including_Coast") => Self::WaterIncludingCoast,
            _ => Self::Terrain,
        }
    }

    /// Text written to `Building/TerrainType` by `XMLOUTPUTTERRAINTYPE`
    /// (59362–59370).
    pub const fn as_xml(self) -> &'static str {
        match self {
            Self::Terrain => "Terrain",
            Self::Coast => "Coast",
            Self::WaterExcludingCoast => "Water_Excluding_Coast",
            Self::WaterIncludingCoast => "Water_Including_Coast",
        }
    }

    /// `CBTERRAINTYPE` combo index (0..=3).
    pub const fn combo_index(self) -> usize {
        match self {
            Self::Terrain => 0,
            Self::Coast => 1,
            Self::WaterExcludingCoast => 2,
            Self::WaterIncludingCoast => 3,
        }
    }

    /// `CBTERRAINTYPE` combo index → terrain.
    pub const fn from_combo_index(index: usize) -> Self {
        match index {
            1 => Self::Coast,
            2 => Self::WaterExcludingCoast,
            3 => Self::WaterIncludingCoast,
            _ => Self::Terrain,
        }
    }
}

/// Target values produced by `XMLOUTPUTTERRAINTYPE` (59358–59388).
///
/// `None` means the original did not write that field in this branch (or the
/// port deliberately preserves it — `HasBuildingBaseTiles` on solid ground,
/// see module docs deviation 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TerrainOutput {
    /// `Building/TerrainType`.
    pub terrain_type: &'static str,
    /// `Blocking/GroundDecalAsset`.
    pub ground_decal_asset: &'static str,
    /// `Blocking/GroundDecalInvisible`.
    pub ground_decal_invisible: &'static str,
    /// `Blocking/GroundDecalAssetExtra`: `0` in the else branch; untouched in
    /// the decal branch (as in the original).
    pub ground_decal_asset_extra: Option<&'static str>,
    /// `Blocking/HasBuildingBaseTiles`: `1` in the decal branch; untouched on
    /// solid ground (deviation 5).
    pub has_building_base_tiles: Option<&'static str>,
}

/// `XMLOUTPUTTERRAINTYPE($OUTFILE)` (59358–59388) data result for a terrain
/// choice, the `Show decals offshore` box and the region selection.
///
/// * coast / water + decals on: Arctic regions use `114826`/`113478`, other
///   regions `100446`/`102459`, and `HasBuildingBaseTiles=1`;
/// * otherwise the three `GroundDecal*` fields are zeroed. Unlike the
///   original, `HasBuildingBaseTiles` is left alone on solid ground
///   (deviation 5) so real assets such as 101331 keep their footprint flag.
pub fn xml_output_terrain_type(
    terrain: TerrainType,
    show_decals_offshore: bool,
    region: RegionSet,
) -> TerrainOutput {
    if show_decals_offshore && terrain != TerrainType::Terrain {
        let (decal, invisible) = if region.arctic {
            ("114826", "113478")
        } else {
            ("100446", "102459")
        };
        TerrainOutput {
            terrain_type: terrain.as_xml(),
            ground_decal_asset: decal,
            ground_decal_invisible: invisible,
            ground_decal_asset_extra: None,
            has_building_base_tiles: Some("1"),
        }
    } else {
        TerrainOutput {
            terrain_type: terrain.as_xml(),
            ground_decal_asset: "0",
            ground_decal_invisible: "0",
            ground_decal_asset_extra: Some("0"),
            has_building_base_tiles: None,
        }
    }
}

/// Chain lookup selection: region checkboxes plus `CBPARTICIPANTS` combo
/// index (used by `GETOUTPUT` 48548–48558).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ChainSelection {
    /// `$CMODERATE` … `$CAFRICA`.
    pub regions: RegionSet,
    /// `_GUICTRLCOMBOBOX_GETCURSEL($CBPARTICIPANTS)`.
    pub participants: usize,
}

/// One `<Item>` of `Values/Cost/Costs` (`XMLGETCOSTSFARMSFACTORIES`,
/// 51219–51238). Only the two fields the editor edits are typed; unknown
/// children (notably `<VectorElement>` inheritance metadata) stay in the DOM.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CostItem {
    /// `Item/Ingredient` (absent for inherited/placeholder entries).
    pub ingredient: Option<String>,
    /// `Item/Amount` (absent for inherited/placeholder entries).
    pub amount: Option<String>,
}

impl CostItem {
    /// Construct an explicit ingredient/amount cost entry.
    pub fn new(ingredient: impl Into<String>, amount: impl Into<String>) -> Self {
        Self {
            ingredient: Some(ingredient.into()),
            amount: Some(amount.into()),
        }
    }
}

/// One `<Item>` of `Values/Maintenance/Maintenances`
/// (`XMLGETCOSTSFARMSFACTORIES`, 51246–51254).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MaintenanceItem {
    /// `Item/Product`.
    pub product: Option<String>,
    /// `Item/Amount`.
    pub amount: Option<String>,
    /// `Item/InactiveAmount` (the editor recomputes `Int(Amount / 2)` on an
    /// amount edit: 53628 / 54255).
    pub inactive_amount: Option<String>,
    /// `Item/ShutdownThreshold` — not edited by the original dialog but kept
    /// in the model and preserved in the DOM (`Model` / `ShutdownThreshold`
    /// appears on 17 real retail items).
    pub shutdown_threshold: Option<String>,
}

impl MaintenanceItem {
    /// Construct an explicit maintenance entry and derive `InactiveAmount`
    /// as `Int(Amount / 2)` (the AutoIt save rule).
    pub fn new(product: impl Into<String>, amount: impl Into<String>) -> Self {
        let amount = amount.into();
        let inactive = inactive_amount_for(&amount);
        Self {
            product: Some(product.into()),
            amount: Some(amount),
            inactive_amount: Some(inactive),
            shutdown_threshold: None,
        }
    }
}

/// `Int($AMOUNT / 2)` as written to `InactiveAmount` (53628–53629). A missing
/// or non-numeric amount yields `0`, like AutoIt's `Int()` on an empty string.
pub fn inactive_amount_for(amount: &str) -> String {
    (autoit_int(amount) / 2).to_string()
}

/// One `<Item>` of `FactoryBase/FactoryInputs` or `FactoryOutputs`
/// (50839–51047, 53578–53612).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FactoryItem {
    /// `Item/Product`.
    pub product: Option<String>,
    /// `Item/Amount`.
    pub amount: Option<String>,
    /// `Item/StorageAmount`.
    pub storage_amount: Option<String>,
}

impl FactoryItem {
    /// Construct an item with product, amount and storage amount.
    pub fn new(
        product: impl Into<String>,
        amount: impl Into<String>,
        storage: impl Into<String>,
    ) -> Self {
        Self {
            product: Some(product.into()),
            amount: Some(amount.into()),
            storage_amount: Some(storage.into()),
        }
    }
}

/// Incident factor groups read by `XMLREADINCIDENTINFECTABLE` (50721–50799)
/// and written by `XML_MAKESAVEINCIDENTINFECTABLE` (53780–53837).
///
/// All 19 fields the dialog edits are `Option<String>` so "absent" and
/// "cleared" are distinguishable and only changed fields are patched. Unknown
/// siblings inside every group (`DensityFactor`,
/// `FactoryHappinessFactor`, `HappinessThreshold`, `HappinessMin/Max`, …) are
/// preserved untouched in the DOM.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IncidentFactors {
    /// `Fire/*` (50723–50742 / 53806–53816).
    pub fire: FireFactors,
    /// `Riot/*` (50743–50762 / 53817–53827).
    pub riot: RiotFactors,
    /// `Explosion/*` (50763–50782 / 53795–53805).
    pub explosion: ExplosionFactors,
    /// `Illness/*` (50783–50798 / 53828–53836).
    pub illness: IllnessFactors,
}

/// Fire infection factors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FireFactors {
    /// `Fire/BaseChance` (`$IFIREBASECHANCE`).
    pub base_chance: Option<String>,
    /// `Fire/DensityDistance` (`$IFIREDENSITYDISTANCE`).
    pub density_distance: Option<String>,
    /// `Fire/FactoryProductivityFactor` (`$IFIREFACTORYPRODUCTIVITYFACTOR`).
    pub factory_productivity_factor: Option<String>,
    /// `Fire/FactoryUndertimeFactor` (`$IFIREFACTORYUNDERTIMEFACTOR`).
    pub factory_undertime_factor: Option<String>,
    /// `Fire/FactoryOvertimeFactor` (`$IFIREFACTORYOVERTIMEFACTOR`).
    pub factory_overtime_factor: Option<String>,
}

/// Riot infection factors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RiotFactors {
    /// `Riot/BaseChance` (`$IRIOTBASECHANCE`).
    pub base_chance: Option<String>,
    /// `Riot/ResidenceHappinessFactor` (`$IRIOTRESIDENCEHAPPINESSFACTOR`).
    pub residence_happiness_factor: Option<String>,
    /// `Riot/FactoryProductivityFactor` (`$IRIOTFACTORYPRODUCTIVITYFACTOR`).
    pub factory_productivity_factor: Option<String>,
    /// `Riot/FactoryUndertimeFactor` (`$IRIOTFACTORYUNDERTIMEFACTOR`).
    pub factory_undertime_factor: Option<String>,
    /// `Riot/FactoryOvertimeFactor` (`$IRIOTFACTORYOVERTIMEFACTOR`).
    pub factory_overtime_factor: Option<String>,
}

/// Explosion infection factors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExplosionFactors {
    /// `Explosion/BaseChance` (`$IEXPLOSIONBASECHANCE`).
    pub base_chance: Option<String>,
    /// `Explosion/SatisfactionThreshold` (`$IEXPLOSIONSATISFACTIONTHRESHOLD`).
    pub satisfaction_threshold: Option<String>,
    /// `Explosion/FactoryProductivityFactor` (`$IEXPLOSIONFACTORYPRODUCTIVITYFACTOR`).
    pub factory_productivity_factor: Option<String>,
    /// `Explosion/FactoryUndertimeFactor` (`$IEXPLOSIONFACTORYUNDERTIMEFACTOR`).
    pub factory_undertime_factor: Option<String>,
    /// `Explosion/FactoryOvertimeFactor` (`$IEXPLOSIONFACTORYOVERTIMEFACTOR`).
    pub factory_overtime_factor: Option<String>,
}

/// Illness infection factors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IllnessFactors {
    /// `Illness/ResidenceSatisfactionFactor` (`$IILLNESSRESIDENCESATISFACTIONFACTOR`).
    pub residence_satisfaction_factor: Option<String>,
    /// `Illness/HappinessMin` (`$IILLNESSHAPPINESSMIN`).
    pub happiness_min: Option<String>,
    /// `Illness/HappinessMax` (`$IILLNESSHAPPINESSMAX`).
    pub happiness_max: Option<String>,
    /// `Illness/SatisfactionThreshold` (`$IILLNESSSATISFACTIONTHRESHOLD`).
    pub satisfaction_threshold: Option<String>,
}

impl IncidentFactors {
    /// `ZEROINCIDENTINFECTABLE` (50571–50591): all 19 controls cleared.
    pub fn zero() -> Self {
        Self::default()
    }

    /// `XMLREADINCIDENTINFECTABLE` (50721–50799): read the 19 factor fields
    /// below `Values/IncidentInfectable/IncidentInfectionChanceFactors`.
    pub fn load(doc: &Document, asset: NodeId) -> Self {
        let factors = [
            "Values",
            "IncidentInfectable",
            "IncidentInfectionChanceFactors",
        ];
        let read = |group: &[&str], field: &str| -> Option<String> {
            let mut path: Vec<&str> = factors.to_vec();
            path.extend_from_slice(group);
            path.push(field);
            path_text(doc, asset, &path).filter(|value| !value.is_empty())
        };
        Self {
            fire: FireFactors {
                base_chance: read(&["Fire"], "BaseChance"),
                density_distance: read(&["Fire"], "DensityDistance"),
                factory_productivity_factor: read(&["Fire"], "FactoryProductivityFactor"),
                factory_undertime_factor: read(&["Fire"], "FactoryUndertimeFactor"),
                factory_overtime_factor: read(&["Fire"], "FactoryOvertimeFactor"),
            },
            riot: RiotFactors {
                base_chance: read(&["Riot"], "BaseChance"),
                residence_happiness_factor: read(&["Riot"], "ResidenceHappinessFactor"),
                factory_productivity_factor: read(&["Riot"], "FactoryProductivityFactor"),
                factory_undertime_factor: read(&["Riot"], "FactoryUndertimeFactor"),
                factory_overtime_factor: read(&["Riot"], "FactoryOvertimeFactor"),
            },
            explosion: ExplosionFactors {
                base_chance: read(&["Explosion"], "BaseChance"),
                satisfaction_threshold: read(&["Explosion"], "SatisfactionThreshold"),
                factory_productivity_factor: read(&["Explosion"], "FactoryProductivityFactor"),
                factory_undertime_factor: read(&["Explosion"], "FactoryUndertimeFactor"),
                factory_overtime_factor: read(&["Explosion"], "FactoryOvertimeFactor"),
            },
            illness: IllnessFactors {
                residence_satisfaction_factor: read(&["Illness"], "ResidenceSatisfactionFactor"),
                happiness_min: read(&["Illness"], "HappinessMin"),
                happiness_max: read(&["Illness"], "HappinessMax"),
                satisfaction_threshold: read(&["Illness"], "SatisfactionThreshold"),
            },
        }
    }

    /// Whether every field is absent (used to avoid creating empty containers).
    pub fn is_empty(&self) -> bool {
        let fire = &self.fire;
        let riot = &self.riot;
        let explosion = &self.explosion;
        let illness = &self.illness;
        fire.base_chance.is_none()
            && fire.density_distance.is_none()
            && fire.factory_productivity_factor.is_none()
            && fire.factory_undertime_factor.is_none()
            && fire.factory_overtime_factor.is_none()
            && riot.base_chance.is_none()
            && riot.residence_happiness_factor.is_none()
            && riot.factory_productivity_factor.is_none()
            && riot.factory_undertime_factor.is_none()
            && riot.factory_overtime_factor.is_none()
            && explosion.base_chance.is_none()
            && explosion.satisfaction_threshold.is_none()
            && explosion.factory_productivity_factor.is_none()
            && explosion.factory_undertime_factor.is_none()
            && explosion.factory_overtime_factor.is_none()
            && illness.residence_satisfaction_factor.is_none()
            && illness.happiness_min.is_none()
            && illness.happiness_max.is_none()
            && illness.satisfaction_threshold.is_none()
    }

    /// `XML_MAKESAVEINCIDENTINFECTABLE` (53780–53837): diff-patch the 19
    /// fields. Returns the number of DOM edits.
    ///
    /// The original deleted every `//IncidentInfectable` node and rebuilt it
    /// with four factor containers and only non-empty values. The port keeps
    /// the existing node, its unknown fields (`Infectable`, `Explosion`,
    /// `DensityFactor`, …) and only writes/removes changed fields; empty
    /// containers are never created.
    pub fn apply(&self, doc: &mut Document, asset: NodeId) -> Result<usize, EditorError> {
        let mut changed = 0usize;
        let fire_order = [
            "BaseChance",
            "DensityDistance",
            "FactoryProductivityFactor",
            "FactoryOvertimeFactor",
            "FactoryUndertimeFactor",
        ];
        let riot_order = [
            "BaseChance",
            "ResidenceHappinessFactor",
            "FactoryProductivityFactor",
            "FactoryOvertimeFactor",
            "FactoryUndertimeFactor",
        ];
        let explosion_order = [
            "BaseChance",
            "SatisfactionThreshold",
            "FactoryProductivityFactor",
            "FactoryOvertimeFactor",
            "FactoryUndertimeFactor",
        ];
        let illness_order = [
            "ResidenceSatisfactionFactor",
            "HappinessMin",
            "HappinessMax",
            "SatisfactionThreshold",
        ];

        let groups: [(&str, &[&str], Vec<FactorField<'_>>); 4] = [
            (
                "Fire",
                &fire_order,
                vec![
                    ("BaseChance", self.fire.base_chance.as_deref()),
                    ("DensityDistance", self.fire.density_distance.as_deref()),
                    (
                        "FactoryProductivityFactor",
                        self.fire.factory_productivity_factor.as_deref(),
                    ),
                    (
                        "FactoryUndertimeFactor",
                        self.fire.factory_undertime_factor.as_deref(),
                    ),
                    (
                        "FactoryOvertimeFactor",
                        self.fire.factory_overtime_factor.as_deref(),
                    ),
                ],
            ),
            (
                "Riot",
                &riot_order,
                vec![
                    ("BaseChance", self.riot.base_chance.as_deref()),
                    (
                        "ResidenceHappinessFactor",
                        self.riot.residence_happiness_factor.as_deref(),
                    ),
                    (
                        "FactoryProductivityFactor",
                        self.riot.factory_productivity_factor.as_deref(),
                    ),
                    (
                        "FactoryUndertimeFactor",
                        self.riot.factory_undertime_factor.as_deref(),
                    ),
                    (
                        "FactoryOvertimeFactor",
                        self.riot.factory_overtime_factor.as_deref(),
                    ),
                ],
            ),
            (
                "Explosion",
                &explosion_order,
                vec![
                    ("BaseChance", self.explosion.base_chance.as_deref()),
                    (
                        "SatisfactionThreshold",
                        self.explosion.satisfaction_threshold.as_deref(),
                    ),
                    (
                        "FactoryProductivityFactor",
                        self.explosion.factory_productivity_factor.as_deref(),
                    ),
                    (
                        "FactoryUndertimeFactor",
                        self.explosion.factory_undertime_factor.as_deref(),
                    ),
                    (
                        "FactoryOvertimeFactor",
                        self.explosion.factory_overtime_factor.as_deref(),
                    ),
                ],
            ),
            (
                "Illness",
                &illness_order,
                vec![
                    (
                        "ResidenceSatisfactionFactor",
                        self.illness.residence_satisfaction_factor.as_deref(),
                    ),
                    ("HappinessMin", self.illness.happiness_min.as_deref()),
                    ("HappinessMax", self.illness.happiness_max.as_deref()),
                    (
                        "SatisfactionThreshold",
                        self.illness.satisfaction_threshold.as_deref(),
                    ),
                ],
            ),
        ];

        for (group, order, fields) in groups {
            let parent_path = [
                "Values",
                "IncidentInfectable",
                "IncidentInfectionChanceFactors",
            ];
            let group_node = if fields.iter().all(|(_, value)| value.is_none()) {
                path_node(
                    doc,
                    asset,
                    &[parent_path[0], parent_path[1], parent_path[2], group],
                )
            } else {
                let parent = ensure_path(doc, asset, &parent_path)?;
                Some(ensure_child(doc, parent, group)?)
            };
            let Some(group_node) = group_node else {
                continue;
            };
            for (field, value) in fields {
                let current = doc
                    .child(group_node, field)
                    .and_then(|node| doc.text_content(node))
                    .map(|text| text.trim().to_owned());
                match value {
                    Some(value) if current.as_deref() != Some(value) => {
                        set_child_text_ordered(doc, group_node, field, value, order)?;
                        changed += 1;
                    }
                    None if current.is_some() => {
                        if remove_children_named(doc, group_node, field)? {
                            changed += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(changed)
    }
}

/// `ModuleOwner` fields saved/loaded by `LOADFARMXML_INTERNAL` /
/// `SAVEFARM` (51318–51600, 54159–54212).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleOwnerSettings {
    /// `FertilizerModuleData/Module` (`$IOBJFERTIGUID` / `$BTOBJFERTI`).
    pub fertilizer_module: Option<String>,
    /// `AdditionalModule` (`$IBOOSTERGUID` / `$BTBOOSTER`).
    pub additional_module: Option<String>,
    /// `ConstructionOptions/Item/ModuleGUID` (`$IMODULEGUID` / `$BTMODULE`).
    pub module_guid: Option<String>,
    /// `ModuleLimits/Main/Limit` (`$INUMMODULES`).
    pub module_limit: Option<String>,
    /// `ModuleBuildRadius` (`$IFRADIUS`); semantic default `"0"`.
    pub module_build_radius: String,
    /// `HardFarmsConfig` (`$IHARDCONFIG`); loaded by the original, not saved
    /// there — the port persists changes (deviation 8).
    pub hard_farms_config: Option<String>,
    /// `EnableIrrigationFertilizer == "1"` and `IrrigationLevelsWorking`
    /// without `NoWater` (`$CIRRIGATION`, 51502–51524).
    pub irrigation: bool,
    /// `EnableIrrigationFertilizer == "1"` and non-empty
    /// `IrrigationLevelsBoosting` (`$CIRRIGATIONPROFIT`).
    pub irrigation_profit: bool,
}

impl Default for ModuleOwnerSettings {
    fn default() -> Self {
        Self {
            fertilizer_module: None,
            additional_module: None,
            module_guid: None,
            module_limit: None,
            module_build_radius: "0".to_owned(),
            hard_farms_config: None,
            irrigation: false,
            irrigation_profit: false,
        }
    }
}

/// `FreeAreaProductivity` fields loaded/saved by `LOADFARMXML_INTERNAL` /
/// `SAVEFARM` (51437–51478, 54215–54245).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FreeAreaSettings {
    /// `MaxWorkerAmount` (`$IMAXWORKERS`).
    pub max_worker_amount: Option<String>,
    /// `NeededAreaPercent` (`$IAREA`).
    pub needed_area_percent: Option<String>,
    /// `InfluenceRadius` (`$IRADIUS`).
    pub influence_radius: Option<String>,
    /// `WorkerPause` (`$IWORKERPAUSE`).
    pub worker_pause: Option<String>,
    /// `WorkerUnit` (`$IWORKERUNIT`).
    pub worker_unit: Option<String>,
    /// `FreeAreaType` (`$BTFREEAREATYPE`).
    pub free_area_type: Option<String>,
    /// `CutTree` (`$CCUTTREE`): `"0"` is off; other/missing values are off in
    /// the original save unless ticked (51526–51534, 54242–54244).
    pub cut_tree: bool,
}

/// `HANDLEFARMAREARADIO` (51048–51097): which control group the farm editor
/// shows for the clicked radio button. All widget visibility is owned by the
/// Win32 form; this data-only view lets it bind the same booleans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FarmAreaControls {
    /// `$CHASRANGE` group is shown: Area, Radius, Max workers, Cut tree,
    /// Free area type.
    pub range: bool,
    /// `$CHASMODULES` group is shown: Num modules, Module, Booster, Obj.
    /// fertilizer, Module build radius.
    pub modules: bool,
    /// `BLONEFARMFIELD` is shown only in module mode.
    pub clone_field_button: bool,
    /// `BTEDITFIELDS` is hidden in both branches of the original handler.
    pub edit_fields_button: bool,
}

/// Which farm area radio mode is active (`$CHASMODULES` vs `$CHASRANGE`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FarmAreaMode {
    /// `$CHASRANGE` (FreeAreaProductivity).
    #[default]
    Range,
    /// `$CHASMODULES` (ModuleOwner).
    Modules,
}

/// `HANDLEFARMAREARADIO($NMSG)` (51048–51097): data equivalent of the
/// visibility updates. `Range` shows the free-area fields; `Modules` shows
/// module/booster/fertilizer fields and the clone-field button.
pub fn handle_farm_area_radio(mode: FarmAreaMode) -> FarmAreaControls {
    match mode {
        FarmAreaMode::Range => FarmAreaControls {
            range: true,
            modules: false,
            clone_field_button: false,
            edit_fields_button: false,
        },
        FarmAreaMode::Modules => FarmAreaControls {
            range: false,
            modules: true,
            clone_field_button: true,
            edit_fields_button: false,
        },
    }
}

/// One row of the build-menu list view (`LBUILDMENULIST`) as filled by
/// `LOADFARMXML_INTERNAL` (51601–51614) / `LOADFACTORYXML_INTERNAL`
/// (51014–51033). Column layout: menu name | position | object name | menu
/// GUID | object/chain GUID | position flag | default position.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildMenuRow {
    /// `TEXTFORID($ARR[$T])` — menu display name.
    pub menu_name: String,
    /// Position label; the loader always writes `GUI_TRANSLATE("replace")`.
    pub position: String,
    /// `TEXTFORID($CHAIN)` — object display name.
    pub object_name: String,
    /// Menu GUID (`$ARR[$T]`).
    pub menu_guid: String,
    /// Chain GUID (`$CHAIN`; farm: building GUID; factory: production chain).
    pub chain_guid: String,
    /// Position flag; always `2` for the `replace` rows loaded here.
    pub position_flag: u8,
    /// Default position; always `1` in the loader rows.
    pub default_position: u8,
}

impl BuildMenuRow {
    /// The pipe-joined list-view row text the AutoIt `GUICtrlCreateListViewItem`
    /// receives: `menu|replace|object|menu_guid|chain_guid|2|1`.
    pub fn list_view_text(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.menu_name,
            self.position,
            self.object_name,
            self.menu_guid,
            self.chain_guid,
            self.position_flag,
            self.default_position
        )
    }
}

/// Production-index dictionaries (`$ODICTINPUTS` / `$ODICTOUTPUTS`, built by
/// `DOREFRESH` 44448–44650 and used by `GETOUTPUT`, `RECURSETIERS`,
/// `CREATETIERS`, `FIXMAINFACTORY`, `PC_CHOOSE_DOUBLE`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FactoryIndex {
    /// `$ODICTOUTPUTS`: output product GUID → producing building GUIDs (in
    /// insertion order, as stored in the cache value `"a;b;c"`).
    pub outputs: BTreeMap<String, Vec<String>>,
    /// `$ODICTINPUTS`: building GUID → input product GUIDs.
    pub inputs: BTreeMap<String, Vec<String>>,
    /// `GETOBJECTREGION` (63106–63123) results: building GUID → region
    /// string; missing values are treated as `"xxx"` by [`get_output`].
    pub regions: BTreeMap<String, String>,
}

impl FactoryIndex {
    /// Empty index.
    pub fn new() -> Self {
        Self::default()
    }

    fn push_output(&mut self, product: &str, factory: &str) {
        if product.is_empty() || factory.is_empty() {
            return;
        }
        let entry = self.outputs.entry(product.to_owned()).or_default();
        if !entry.iter().any(|existing| existing == factory) {
            entry.push(factory.to_owned());
        }
    }

    /// `DOREFRESH` cache loading (44448–44477): `inputs.cache` and
    /// `outputs.cache` lines of the form `KEY->VALUE`; `VALUE` is `;`-joined.
    pub fn from_cache_text(inputs_cache: &str, outputs_cache: &str) -> Self {
        let mut index = Self::new();
        for line in inputs_cache.lines() {
            if let Some((key, value)) = line.split_once("->") {
                let key = key.trim();
                let value = value.trim();
                if key.is_empty() || value.is_empty() {
                    continue;
                }
                let inputs: Vec<String> = value
                    .split(';')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .map(str::to_owned)
                    .collect();
                index.inputs.insert(key.to_owned(), inputs);
            }
        }
        for line in outputs_cache.lines() {
            if let Some((product, value)) = line.split_once("->") {
                let product = product.trim();
                for factory in value
                    .split(';')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                {
                    index.push_output(product, factory);
                }
            }
        }
        index
    }

    /// Scan a document for `<Asset>` elements like `DOREFRESH` (44600–44650):
    /// fills inputs/outputs for non-`_BuildPermit` templates and region
    /// strings via `GETOBJECTREGION`. Also usable to build a complete index
    /// from the live `assets.xml`.
    pub fn insert_assets_from_document(&mut self, doc: &Document) {
        for asset in doc.descendants_named(doc.root(), "Asset") {
            let Some(guid) = path_text(doc, asset, &["Values", "Standard", "GUID"]) else {
                continue;
            };
            if guid.is_empty() {
                continue;
            }
            let template = path_text(doc, asset, &["Template"]).unwrap_or_default();
            let region = path_text(doc, asset, &["Values", "Building", "AssociatedRegions"])
                .unwrap_or_default();
            let region = if region.is_empty() && template.contains("Arctic") {
                "Arctic".to_owned()
            } else {
                region
            };
            if !region.is_empty() {
                self.regions.insert(guid.clone(), region);
            }
            if template.contains("_BuildPermit") {
                continue;
            }
            if let Some(base) = doc.find_path(asset, &["Values", "FactoryBase"]) {
                if let Some(inputs) = doc.child(base, "FactoryInputs") {
                    let mut products = Vec::new();
                    for item in doc.children_named(inputs, "Item") {
                        if let Some(product) = doc
                            .child_text(item, "Product")
                            .map(|text| text.trim().to_owned())
                            .filter(|text| !text.is_empty())
                        {
                            products.push(product);
                        }
                    }
                    if !products.is_empty() {
                        self.inputs.insert(guid.clone(), products);
                    }
                }
                if let Some(outputs) = doc.child(base, "FactoryOutputs")
                    && let Some(item) = doc.child(outputs, "Item")
                    && let Some(product) = doc
                        .child_text(item, "Product")
                        .map(|text| text.trim().to_owned())
                        .filter(|text| !text.is_empty())
                {
                    self.push_output(&product, &guid);
                }
            }
        }
    }

    /// Convenience: build an index from a parsed `assets.xml` document.
    pub fn from_document(doc: &Document) -> Self {
        let mut index = Self::new();
        index.insert_assets_from_document(doc);
        index
    }
}

/// One tier item of `RECURSETIERS` (48562–48596): building GUID plus its
/// nested inputs (present only when the building has entries in
/// `$ODICTINPUTS`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TierItem {
    /// `<Building>` GUID (the producing building returned by `GETOUTPUT`).
    pub building: String,
    /// Nested `Tier{depth+1}` items, when `$ODICTINPUTS` has an entry.
    pub children: Option<TierLevel>,
}

/// One `<TierN>` level emitted by `RECURSETIERS`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TierLevel {
    /// Tier depth (2 or 3 in `CREATETIERS`; rendered as `<Tier{depth}>`).
    pub depth: usize,
    /// Items in emission order.
    pub items: Vec<TierItem>,
}

/// Result of `RECURSETIERS`: the produced level (absent for depth > 3) and
/// whether the depth guard set `$FLCHAINOVERFLOW`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RecurseTiersOutcome {
    /// `None` when `tier_depth > 3` (the original sets `$FLCHAINOVERFLOW = 1`
    /// and writes nothing).
    pub level: Option<TierLevel>,
    /// `$FLCHAINOVERFLOW`.
    pub overflow: bool,
}

/// Tier-3 building list under a tier-2 branch (`GOODSx[2]`/`GOODSx[3]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tier2Branch {
    /// Tier-2 building GUID.
    pub building: String,
    /// Tier-3 building GUIDs (at most two are emitted).
    pub tier3: Vec<String>,
    /// Whether the original emitted `<Tier3>` even with no non-empty
    /// building (e.g. `$ODICTINPUTS.Exists` but no resolvable producer).
    pub tier3_emitted: bool,
}

/// One tier-1 branch (`GOODS1` / `GOODS2`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tier1Branch {
    /// Tier-1 building GUID.
    pub building: String,
    /// Tier-2 branches (at most two are emitted).
    pub tier2: Vec<Tier2Branch>,
    /// Whether the original emitted `<Tier2>` (set by `CREATETIERS` when
    /// `$ODICTINPUTS.Exists`; `CREATETIERDATA` derives it from non-empty
    /// `GOODSx[1]`/`GOODSx[4]`).
    pub tier2_emitted: bool,
}

/// The `<Tier1>` recipe produced by `CREATETIERDATA` (48597–48732) and
/// `CREATETIERS` (49040–49199).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TierRecipe {
    /// Up to two tier-1 branches.
    pub branches: Vec<Tier1Branch>,
}

impl TierRecipe {
    /// Convert to the `buildmenu` type used by `OUTPUTPRODUCTIONCHAIN`.
    pub fn to_build_menu_tiers(&self) -> crate::buildmenu::FactoryTierData {
        crate::buildmenu::FactoryTierData {
            branches: self
                .branches
                .iter()
                .map(|branch| crate::buildmenu::Tier1Branch {
                    building: branch.building.clone(),
                    tier2: branch
                        .tier2
                        .iter()
                        .map(|tier2| crate::buildmenu::Tier2Branch {
                            building: tier2.building.clone(),
                            tier3: tier2.tier3.clone(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

/// External data the AutoIt loaders pull from caches rather than the asset
/// XML. Passed to [`FarmModel::load_with_lookups`] /
/// [`FactoryModel::load_with_lookups`]; the raw [`FarmModel::load`] leaves
/// these fields empty.
#[derive(Default)]
pub struct EditorLookups<'a> {
    /// `TEXTFORID` dictionary for the `display_name` field.
    pub names: Option<&'a NameMap>,
    /// `MENUSUSING($GUID)` (47590–47623) result: menu GUIDs listing this
    /// asset. Implemented in `buildmenu`; the `MENUSUSING` scan itself is not
    /// duplicated here.
    pub menus_using: &'a [String],
    /// `GETPRODCHAIN($GUID, $MENU)` (47548–47589) for factory build-menu rows:
    /// menu GUID → first production-chain GUID.
    pub production_chain_for_menu: Option<ProductionChainResolver<'a>>,
    /// `GETEFFECTLISTS($GUID)`; the original populates `LTARGETLIST` only.
    pub effects: &'a [String],
    /// Production index used by `CREATETIERS` on factory load.
    pub factory_index: Option<&'a FactoryIndex>,
    /// Region/participant selection used by `CREATETIERS`/`GETOUTPUT`.
    pub chain_selection: Option<&'a ChainSelection>,
    /// Parsed `WorkforceMenu` document used by `ISPRODBOOSTENABLED`
    /// (66052–66058).
    pub workforce_menu: Option<&'a Document>,
}

impl<'a> EditorLookups<'a> {
    /// Empty lookups (raw XML load only).
    pub fn empty() -> Self {
        Self {
            names: None,
            menus_using: &[],
            production_chain_for_menu: None,
            effects: &[],
            factory_index: None,
            chain_selection: None,
            workforce_menu: None,
        }
    }
}

/// `GETPARTICIPANTNUMFORNAME($NAME)` (50083–50092): first archetype containing
/// `name` (substring match, as in the original).
pub fn participant_num_for_name(name: &str) -> Option<usize> {
    PARTICIPANT_ARCHETYPES
        .iter()
        .position(|archetype| archetype.contains(name))
}

/// `$ARRPARTICIPANTS[$INDEX]` (53549 / 54133) for a combo index.
pub fn participant_archetype(index: usize) -> Option<&'static str> {
    PARTICIPANT_ARCHETYPES.get(index).copied()
}

/// `CHECKSLOTOPTIONS` (66747–66753): the work-area combo is enabled only for
/// templates containing `SlotFactoryBuilding7`.
pub fn check_slot_options(template: &str) -> bool {
    template.contains("SlotFactoryBuilding7")
}

/// `CBWORKAREAS` combo index for a `Slot/WorkArea` GUID (50993–50904), or
/// `None` when the GUID is not in `$QMININGAREASID`.
pub fn work_area_index(work_area: &str) -> Option<usize> {
    WORK_AREA_IDS
        .iter()
        .position(|candidate| !candidate.is_empty() && *candidate == work_area)
}

/// `XML_MAKESAVEINCIDENTINFECTABLE` as a standalone helper, kept for callers
/// that only want the incident patch. Equivalent to
/// [`IncidentFactors::apply`].
pub fn xml_make_save_incident_infectable(
    factors: &IncidentFactors,
    doc: &mut Document,
    asset: NodeId,
) -> Result<usize, EditorError> {
    factors.apply(doc, asset)
}

// ---------------------------------------------------------------------------
// Shared load helpers
// ---------------------------------------------------------------------------

/// First `<Asset>` element in the document (the original `//Asset/...` XPaths
/// resolve to the first asset of a per-asset wrapper file).
pub fn first_asset(doc: &Document) -> Option<NodeId> {
    if let Some(root) = doc.root_element()
        && doc.name(root) == Some("Asset")
    {
        return Some(root);
    }
    doc.descendants_named(doc.root(), "Asset").next()
}

/// Find an `<Asset>` whose `Values/Standard/GUID` equals `guid` (for a full
/// `assets.xml` or a wrapper document).
pub fn find_asset_by_guid(doc: &Document, guid: &str) -> Option<NodeId> {
    doc.descendants_named(doc.root(), "Asset").find(|asset| {
        path_text(doc, *asset, &["Values", "Standard", "GUID"]).as_deref() == Some(guid)
    })
}

fn require_asset_context(doc: &Document, asset: NodeId) -> Result<(String, String), EditorError> {
    if doc.node_kind(asset) != Some(modtool_core::asset_xml::NodeKind::Element) {
        return Err(EditorError::MissingAsset);
    }
    let guid = path_text(doc, asset, &["Values", "Standard", "GUID"])
        .filter(|value| !value.is_empty())
        .ok_or(EditorError::MissingGuid)?;
    let template = path_text(doc, asset, &["Template"]).unwrap_or_default();
    Ok((guid, template))
}

fn load_cost_items(doc: &Document, asset: NodeId) -> Vec<CostItem> {
    let Some(costs) = path_node(doc, asset, &["Values", "Cost", "Costs"]) else {
        return Vec::new();
    };
    doc.children_named(costs, "Item")
        .map(|item| CostItem {
            ingredient: doc
                .child_text(item, "Ingredient")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
            amount: doc
                .child_text(item, "Amount")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
        })
        .collect()
}

fn load_maintenance_items(doc: &Document, asset: NodeId) -> Vec<MaintenanceItem> {
    let Some(maintenances) = path_node(doc, asset, &["Values", "Maintenance", "Maintenances"])
    else {
        return Vec::new();
    };
    doc.children_named(maintenances, "Item")
        .map(|item| MaintenanceItem {
            product: doc
                .child_text(item, "Product")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
            amount: doc
                .child_text(item, "Amount")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
            inactive_amount: doc
                .child_text(item, "InactiveAmount")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
            shutdown_threshold: doc
                .child_text(item, "ShutdownThreshold")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
        })
        .collect()
}

fn load_factory_items(doc: &Document, asset: NodeId, section: &str) -> Vec<FactoryItem> {
    let Some(container) = path_node(doc, asset, &["Values", "FactoryBase", section]) else {
        return Vec::new();
    };
    doc.children_named(container, "Item")
        .map(|item| FactoryItem {
            product: doc
                .child_text(item, "Product")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
            amount: doc
                .child_text(item, "Amount")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
            storage_amount: doc
                .child_text(item, "StorageAmount")
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
        })
        .collect()
}

fn load_regions(doc: &Document, asset: NodeId, template: &str) -> RegionSet {
    match path_text(doc, asset, &["Values", "Building", "AssociatedRegions"]) {
        Some(value) if !value.is_empty() => RegionSet::from_region_string(&value),
        _ => {
            // Original default was unconditionally Arctic (SETREGIONSTRING
            // "Arctic" in both loaders). The port only infers Arctic for
            // Arctic templates; see module docs deviation 4.
            if template.contains("Arctic") {
                RegionSet {
                    arctic: true,
                    ..RegionSet::new()
                }
            } else {
                RegionSet::new()
            }
        }
    }
}

fn load_terrain(doc: &Document, asset: NodeId) -> TerrainType {
    TerrainType::from_xml(path_text(doc, asset, &["Values", "Building", "TerrainType"]).as_deref())
}

fn load_influence_cost(doc: &Document, asset: NodeId) -> (Option<String>, Option<String>) {
    (
        path_text(doc, asset, &["Values", "Cost", "InfluenceCostType"]).filter(|v| !v.is_empty()),
        path_text(doc, asset, &["Values", "Cost", "InfluenceCostPoints"]).filter(|v| !v.is_empty()),
    )
}

fn load_participant(doc: &Document, asset: NodeId) -> Option<String> {
    path_text(
        doc,
        asset,
        &["Values", "Selection", "ParticipantMessageArcheType"],
    )
    .filter(|value| !value.is_empty())
}

fn load_needed_fertility(doc: &Document, asset: NodeId) -> Option<String> {
    path_text(doc, asset, &["Values", "Factory7", "NeededFertility"])
        .filter(|value| !value.is_empty() && value != "0")
}

fn load_model_filename(doc: &Document, asset: NodeId) -> Option<String> {
    let variations = path_node(doc, asset, &["Values", "Object", "Variations"])?;
    let item = doc.child(variations, "Item")?;
    doc.child_text(item, "Filename")
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

fn is_one(value: &str) -> bool {
    value
        .trim()
        .parse::<f64>()
        .map(|number| number == 1.0)
        .unwrap_or(false)
}

fn load_industrializable(doc: &Document, asset: NodeId) -> (bool, bool) {
    let mandatory = path_text(
        doc,
        asset,
        &["Values", "Industrializable", "MandatoryIndustrialization"],
    )
    .map(|value| is_one(&value))
    .unwrap_or(false);
    let boosted = match path_text(
        doc,
        asset,
        &["Values", "Industrializable", "BoostedByIndustrialization"],
    ) {
        // 51366–51374: checked unless the value is a non-empty "0".
        Some(value) if !value.is_empty() => value != "0",
        _ => true,
    };
    (mandatory, boosted)
}

fn load_requires_heat(doc: &Document, asset: NodeId) -> bool {
    if path_node(doc, asset, &["Values", "Heated"]).is_none() {
        return false;
    }
    match path_text(doc, asset, &["Values", "Heated", "RequiresHeat"]) {
        Some(value) => value != "0",
        None => true,
    }
}

fn load_railway(doc: &Document, asset: NodeId) -> bool {
    path_text(doc, asset, &["Values", "LogisticNode", "PathLayers"])
        .map(|value| value.contains("Railway"))
        .unwrap_or(false)
}

// -- Shared apply helpers ----------------------------------------------------

/// Diff-patch `Standard/Name`, `IconFilename`, `InfoDescription`, `ID`.
/// Returns the number of changed values.
fn apply_standard_fields(
    doc: &mut Document,
    asset: NodeId,
    name: &Option<String>,
    icon_filename: &Option<String>,
    info_description: &Option<String>,
    object_id: &Option<String>,
) -> Result<usize, EditorError> {
    let mut changed = 0usize;
    // Name / IconFilename / InfoDescription: present vs absent is meaningful
    // (loader preserves empty elements as Some("")).
    for (field, value) in [
        ("Name", name),
        ("IconFilename", icon_filename),
        ("InfoDescription", info_description),
    ] {
        let current = path_text(doc, asset, &["Values", "Standard", field]);
        match value {
            Some(value) if current.as_deref() != Some(value.as_str()) => {
                let standard = ensure_path(doc, asset, &["Values", "Standard"])?;
                set_child_text(doc, standard, field, value)?;
                changed += 1;
            }
            None if current.is_some() => {
                if let Some(standard) = path_node(doc, asset, &["Values", "Standard"])
                    && remove_children_named(doc, standard, field)?
                {
                    changed += 1;
                }
            }
            _ => {}
        }
    }
    // Standard/ID: empty or "-" means "delete" (54100–54105 / 53518–53523).
    let target_id = object_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "-");
    let current_id =
        path_text(doc, asset, &["Values", "Standard", "ID"]).filter(|value| !value.is_empty());
    match (target_id, current_id.as_deref()) {
        (Some(target), current) if current != Some(target) => {
            let standard = ensure_path(doc, asset, &["Values", "Standard"])?;
            set_child_text(doc, standard, "ID", target)?;
            changed += 1;
        }
        (None, Some(_)) => {
            if let Some(standard) = path_node(doc, asset, &["Values", "Standard"])
                && remove_children_named(doc, standard, "ID")?
            {
                changed += 1;
            }
        }
        _ => {}
    }
    Ok(changed)
}

fn apply_regions(
    doc: &mut Document,
    asset: NodeId,
    template: &str,
    regions: RegionSet,
) -> Result<usize, EditorError> {
    let current = load_regions(doc, asset, template);
    if current == regions {
        return Ok(0);
    }
    let building = ensure_path(doc, asset, &["Values", "Building"])?;
    set_child_text(
        doc,
        building,
        "AssociatedRegions",
        &regions.to_region_string(),
    )?;
    Ok(1)
}

/// `XMLOUTPUTTERRAINTYPE` (59358–59388), diff-based.
///
/// Returns the number of changed block entries. `current_terrain` /
/// `current_show_decals` are the values loaded before edits; `region` is the
/// target region selection. See module docs deviation 5.
#[allow(clippy::too_many_arguments)]
fn apply_terrain_and_decal(
    doc: &mut Document,
    asset: NodeId,
    terrain: TerrainType,
    show_decals_offshore: bool,
    region: RegionSet,
    loaded_terrain: TerrainType,
    loaded_show_decals: bool,
    loaded_region: RegionSet,
) -> Result<usize, EditorError> {
    let mut changed = 0usize;
    let current_terrain_text = path_text(doc, asset, &["Values", "Building", "TerrainType"]);
    let current_terrain = TerrainType::from_xml(current_terrain_text.as_deref());
    if current_terrain != terrain {
        let building = ensure_path(doc, asset, &["Values", "Building"])?;
        set_child_text(doc, building, "TerrainType", terrain.as_xml())?;
        changed += 1;
    }
    let region_changed = loaded_region != region;
    let decals_changed = loaded_terrain != terrain || loaded_show_decals != show_decals_offshore;
    let force_decal = decals_changed
        || (region_changed && show_decals_offshore && terrain != TerrainType::Terrain);
    if !force_decal {
        return Ok(changed);
    }
    let blocking = ensure_path(doc, asset, &["Values", "Blocking"])?;
    let output = xml_output_terrain_type(terrain, show_decals_offshore, region);
    changed += usize::from(set_child_text(
        doc,
        blocking,
        "GroundDecalAsset",
        output.ground_decal_asset,
    )?);
    changed += usize::from(set_child_text(
        doc,
        blocking,
        "GroundDecalInvisible",
        output.ground_decal_invisible,
    )?);
    if let Some(extra) = output.ground_decal_asset_extra {
        changed += usize::from(set_child_text(
            doc,
            blocking,
            "GroundDecalAssetExtra",
            extra,
        )?);
    }
    if let Some(base_tiles) = output.has_building_base_tiles {
        changed += usize::from(set_child_text(
            doc,
            blocking,
            "HasBuildingBaseTiles",
            base_tiles,
        )?);
    }
    Ok(changed)
}

fn patch_list_fields(
    doc: &mut Document,
    item: NodeId,
    fields: &[(&str, Option<&str>)],
    order: &[&str],
) -> Result<usize, EditorError> {
    let mut changed = 0usize;
    for (name, value) in fields {
        let current = doc
            .child(item, name)
            .map(|node| doc.text_content(node).unwrap_or_default().trim().to_owned());
        match value {
            Some(value) if current.as_deref() != Some(*value) => {
                set_child_text_ordered(doc, item, name, value, order)?;
                changed += 1;
            }
            None if current.is_some() => {
                if remove_children_named(doc, item, name)? {
                    changed += 1;
                }
            }
            _ => {}
        }
    }
    Ok(changed)
}

fn create_item_with_fields(
    doc: &mut Document,
    parent: NodeId,
    order: &[&str],
    fields: &[(&str, Option<&str>)],
) -> Result<(), EditorError> {
    let item = doc.new_element("Item")?;
    doc.append_child(parent, item)?;
    for (name, value) in fields {
        if let Some(value) = value {
            set_child_text_ordered(doc, item, name, value, order)?;
        }
    }
    Ok(())
}

fn cost_item_current(doc: &Document, item: NodeId) -> CostItem {
    CostItem {
        ingredient: doc
            .child_text(item, "Ingredient")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
        amount: doc
            .child_text(item, "Amount")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
    }
}

/// LCS alignment of current DOM items to model items (longest common
/// subsequence of equal value tuples). This lets a removed/inserted list entry
/// keep the unknown children (`VectorElement`, comments, `ShutdownThreshold`)
/// of every surviving item attached to the right entry instead of shifting
/// metadata between indices.
fn lcs_matches<T: PartialEq>(current: &[T], target: &[T]) -> Vec<(usize, usize)> {
    let n = current.len();
    let m = target.len();
    let mut table = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i][j] = if current[i] == target[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut matches = Vec::new();
    let mut i = 0;
    let mut j = 0;
    while i < n && j < m {
        if current[i] == target[j] {
            matches.push((i, j));
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    matches
}

/// Diff and reorder a list of `<Item>` elements: matched items are patched in
/// place (unknown children preserved), unmatched current items are removed,
/// unmatched target items are created before the next surviving item.
#[allow(clippy::too_many_arguments)]
fn apply_item_sequence<T: PartialEq>(
    doc: &mut Document,
    parent: NodeId,
    current_nodes: &[NodeId],
    current: &[T],
    target: &[T],
    key: impl Fn(&T) -> String,
    mut patch: impl FnMut(&mut Document, NodeId, &T) -> Result<usize, EditorError>,
    mut create: impl FnMut(
        &mut Document,
        NodeId,
        &T,
        Option<NodeId>,
    ) -> Result<Option<NodeId>, EditorError>,
) -> Result<usize, EditorError> {
    // Equal-length lists are edited field-by-field in place (preserving
    // unknown metadata on every item even when all of its values changed).
    // When items were added or removed, align by stable identity (Ingredient
    // / Product) so surviving items keep their own children.
    let matches = if current.len() == target.len() {
        (0..current.len()).map(|index| (index, index)).collect()
    } else {
        let current_keys: Vec<String> = current.iter().map(&key).collect();
        let target_keys: Vec<String> = target.iter().map(&key).collect();
        lcs_matches(&current_keys, &target_keys)
    };
    let mut matched_current = vec![false; current_nodes.len()];
    for (current_index, _) in &matches {
        matched_current[*current_index] = true;
    }
    let mut changed = 0usize;
    for (index, node) in current_nodes.iter().enumerate() {
        if !matched_current[index] {
            doc.remove(*node)?;
            changed += 1;
        }
    }
    for (current_index, target_index) in &matches {
        changed += patch(doc, current_nodes[*current_index], &target[*target_index])?;
    }
    for (target_index, entry) in target.iter().enumerate() {
        if matches
            .iter()
            .any(|(_, matched_target)| *matched_target == target_index)
        {
            continue;
        }
        let reference = matches
            .iter()
            .find(|(_, matched_target)| *matched_target > target_index)
            .map(|(current_index, _)| current_nodes[*current_index]);
        if create(doc, parent, entry, reference)?.is_some() {
            changed += 1;
        }
    }
    Ok(changed)
}

/// Diff-patch `Values/Cost/Costs` while preserving unknown children
/// (`VectorElement`), comments and untouched items.
fn apply_costs(
    doc: &mut Document,
    asset: NodeId,
    costs: &[CostItem],
) -> Result<usize, EditorError> {
    let order = ["Ingredient", "Amount"];
    let current_items: Vec<NodeId> = match path_node(doc, asset, &["Values", "Cost", "Costs"]) {
        Some(costs_node) => doc.children_named(costs_node, "Item").collect(),
        None => Vec::new(),
    };
    let current: Vec<CostItem> = current_items
        .iter()
        .map(|item| cost_item_current(doc, *item))
        .collect();
    let target: Vec<CostItem> = costs
        .iter()
        .map(|item| CostItem {
            ingredient: item
                .ingredient
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            amount: item
                .amount
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
        })
        .collect();
    if current == target {
        return Ok(0);
    }
    let mut changed = 0usize;
    if target.is_empty() {
        for item in &current_items {
            doc.remove(*item)?;
            changed += 1;
        }
        return Ok(changed);
    }
    let parent = {
        let cost = ensure_path(doc, asset, &["Values", "Cost"])?;
        ensure_child(doc, cost, "Costs")?
    };
    changed += apply_item_sequence(
        doc,
        parent,
        &current_items,
        &current,
        &target,
        |entry: &CostItem| {
            entry
                .ingredient
                .clone()
                .or_else(|| entry.amount.clone())
                .unwrap_or_default()
        },
        |doc, item, entry| {
            patch_list_fields(
                doc,
                item,
                &[
                    ("Ingredient", entry.ingredient.as_deref()),
                    ("Amount", entry.amount.as_deref()),
                ],
                &order,
            )
        },
        |doc, parent, entry, reference| {
            if entry.ingredient.is_none() && entry.amount.is_none() {
                // Never materialise an entirely empty GUI slot.
                return Ok(None);
            }
            let item = doc.new_element("Item")?;
            match reference {
                Some(reference) => doc.insert_before(parent, reference, item)?,
                None => doc.append_child(parent, item)?,
            }
            if let Some(ingredient) = entry.ingredient.as_deref() {
                set_child_text_ordered(doc, item, "Ingredient", ingredient, &order)?;
            }
            if let Some(amount) = entry.amount.as_deref() {
                set_child_text_ordered(doc, item, "Amount", amount, &order)?;
            }
            Ok(Some(item))
        },
    )?;
    Ok(changed)
}

fn maintenance_item_current(doc: &Document, item: NodeId) -> MaintenanceItem {
    MaintenanceItem {
        product: doc
            .child_text(item, "Product")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
        amount: doc
            .child_text(item, "Amount")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
        inactive_amount: doc
            .child_text(item, "InactiveAmount")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
        shutdown_threshold: doc
            .child_text(item, "ShutdownThreshold")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
    }
}

fn apply_maintenance(
    doc: &mut Document,
    asset: NodeId,
    maintenance: &[MaintenanceItem],
) -> Result<usize, EditorError> {
    let order = ["Product", "Amount", "InactiveAmount", "ShutdownThreshold"];
    let target: Vec<MaintenanceItem> = maintenance
        .iter()
        .filter(|item| {
            item.product
                .as_deref()
                .map(|product| !product.trim().is_empty())
                .unwrap_or(false)
        })
        .map(|item| MaintenanceItem {
            product: item
                .product
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            amount: item
                .amount
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            inactive_amount: item
                .inactive_amount
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            shutdown_threshold: item
                .shutdown_threshold
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
        })
        .collect();
    let current_items: Vec<NodeId> =
        match path_node(doc, asset, &["Values", "Maintenance", "Maintenances"]) {
            Some(node) => doc.children_named(node, "Item").collect(),
            None => Vec::new(),
        };
    let current: Vec<MaintenanceItem> = current_items
        .iter()
        .map(|item| maintenance_item_current(doc, *item))
        .collect();
    if current == target {
        return Ok(0);
    }
    let mut changed = 0usize;
    if target.is_empty() {
        for item in &current_items {
            doc.remove(*item)?;
            changed += 1;
        }
        return Ok(changed);
    }
    let parent = {
        let maintenance_node = ensure_path(doc, asset, &["Values", "Maintenance"])?;
        ensure_child(doc, maintenance_node, "Maintenances")?
    };
    changed += apply_item_sequence(
        doc,
        parent,
        &current_items,
        &current,
        &target,
        |entry: &MaintenanceItem| {
            entry
                .product
                .clone()
                .or_else(|| entry.amount.clone())
                .unwrap_or_default()
        },
        |doc, item, entry| {
            patch_list_fields(
                doc,
                item,
                &[
                    ("Product", entry.product.as_deref()),
                    ("Amount", entry.amount.as_deref()),
                    ("InactiveAmount", entry.inactive_amount.as_deref()),
                    ("ShutdownThreshold", entry.shutdown_threshold.as_deref()),
                ],
                &order,
            )
        },
        |doc, parent, entry, reference| {
            let item = doc.new_element("Item")?;
            match reference {
                Some(reference) => doc.insert_before(parent, reference, item)?,
                None => doc.append_child(parent, item)?,
            }
            for (field, value) in [
                ("Product", entry.product.as_deref()),
                ("Amount", entry.amount.as_deref()),
                ("InactiveAmount", entry.inactive_amount.as_deref()),
                ("ShutdownThreshold", entry.shutdown_threshold.as_deref()),
            ] {
                if let Some(value) = value {
                    set_child_text_ordered(doc, item, field, value, &order)?;
                }
            }
            Ok(Some(item))
        },
    )?;
    Ok(changed)
}

fn factory_item_current(doc: &Document, item: NodeId) -> FactoryItem {
    FactoryItem {
        product: doc
            .child_text(item, "Product")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
        amount: doc
            .child_text(item, "Amount")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
        storage_amount: doc
            .child_text(item, "StorageAmount")
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
    }
}

fn apply_factory_items(
    doc: &mut Document,
    asset: NodeId,
    section: &str,
    items: &[FactoryItem],
) -> Result<usize, EditorError> {
    let order = ["Product", "Amount", "StorageAmount"];
    let target: Vec<FactoryItem> = items
        .iter()
        .filter(|item| {
            item.product
                .as_deref()
                .map(|product| !product.trim().is_empty())
                .unwrap_or(false)
        })
        .map(|item| FactoryItem {
            product: item
                .product
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            amount: item
                .amount
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            storage_amount: item
                .storage_amount
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
        })
        .collect();
    let current_items: Vec<NodeId> =
        match path_node(doc, asset, &["Values", "FactoryBase", section]) {
            Some(node) => doc.children_named(node, "Item").collect(),
            None => Vec::new(),
        };
    let current: Vec<FactoryItem> = current_items
        .iter()
        .map(|item| factory_item_current(doc, *item))
        .collect();
    if current == target {
        return Ok(0);
    }
    let mut changed = 0usize;
    if target.is_empty() {
        for item in &current_items {
            doc.remove(*item)?;
            changed += 1;
        }
        return Ok(changed);
    }
    let parent = {
        let factory_base = ensure_path(doc, asset, &["Values", "FactoryBase"])?;
        ensure_child(doc, factory_base, section)?
    };
    changed += apply_item_sequence(
        doc,
        parent,
        &current_items,
        &current,
        &target,
        |entry: &FactoryItem| entry.product.clone().unwrap_or_default(),
        |doc, item, entry| {
            patch_list_fields(
                doc,
                item,
                &[
                    ("Product", entry.product.as_deref()),
                    ("Amount", entry.amount.as_deref()),
                    ("StorageAmount", entry.storage_amount.as_deref()),
                ],
                &order,
            )
        },
        |doc, parent, entry, reference| {
            let item = doc.new_element("Item")?;
            match reference {
                Some(reference) => doc.insert_before(parent, reference, item)?,
                None => doc.append_child(parent, item)?,
            }
            for (field, value) in [
                ("Product", entry.product.as_deref()),
                ("Amount", entry.amount.as_deref()),
                ("StorageAmount", entry.storage_amount.as_deref()),
            ] {
                if let Some(value) = value {
                    set_child_text_ordered(doc, item, field, value, &order)?;
                }
            }
            Ok(Some(item))
        },
    )?;
    Ok(changed)
}

fn apply_influence_cost(
    doc: &mut Document,
    asset: NodeId,
    influence_type: &Option<String>,
    influence_points: &Option<String>,
) -> Result<usize, EditorError> {
    let mut changed = 0usize;
    let influence_type = influence_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let influence_points = influence_points
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    for (field, target) in [
        ("InfluenceCostType", influence_type),
        ("InfluenceCostPoints", influence_points),
    ] {
        let current = path_text(doc, asset, &["Values", "Cost", field]).filter(|v| !v.is_empty());
        match (target, current.as_deref()) {
            (Some(value), current) if current != Some(value) => {
                let cost = ensure_path(doc, asset, &["Values", "Cost"])?;
                set_child_text(doc, cost, field, value)?;
                changed += 1;
            }
            (None, Some(_)) => {
                if let Some(cost) = path_node(doc, asset, &["Values", "Cost"])
                    && remove_children_named(doc, cost, field)?
                {
                    changed += 1;
                }
            }
            _ => {}
        }
    }
    Ok(changed)
}

fn apply_participant(
    doc: &mut Document,
    asset: NodeId,
    participant: &Option<String>,
) -> Result<usize, EditorError> {
    let target = participant
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let current = path_text(
        doc,
        asset,
        &["Values", "Selection", "ParticipantMessageArcheType"],
    )
    .filter(|value| !value.is_empty());
    match (target, current.as_deref()) {
        (Some(value), current) if current != Some(value) => {
            let selection = ensure_path(doc, asset, &["Values", "Selection"])?;
            set_child_text(doc, selection, "ParticipantMessageArcheType", value)?;
            Ok(1)
        }
        (None, Some(_)) => {
            if let Some(selection) = path_node(doc, asset, &["Values", "Selection"]) {
                Ok(usize::from(remove_children_named(
                    doc,
                    selection,
                    "ParticipantMessageArcheType",
                )?))
            } else {
                Ok(0)
            }
        }
        _ => Ok(0),
    }
}

fn apply_needed_fertility(
    doc: &mut Document,
    asset: NodeId,
    fertility: &Option<String>,
) -> Result<usize, EditorError> {
    let target = fertility
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "0");
    let current = path_text(doc, asset, &["Values", "Factory7", "NeededFertility"])
        .filter(|value| !value.is_empty() && value != "0");
    match (target, current.as_deref()) {
        (Some(value), current) if current != Some(value) => {
            let factory7 = ensure_path(doc, asset, &["Values", "Factory7"])?;
            set_child_text(doc, factory7, "NeededFertility", value)?;
            Ok(1)
        }
        (None, Some(_)) => {
            if let Some(factory7) = path_node(doc, asset, &["Values", "Factory7"]) {
                Ok(usize::from(remove_children_named(
                    doc,
                    factory7,
                    "NeededFertility",
                )?))
            } else {
                Ok(0)
            }
        }
        _ => Ok(0),
    }
}

fn apply_model_filename(
    doc: &mut Document,
    asset: NodeId,
    model_filename: &Option<String>,
) -> Result<usize, EditorError> {
    // Original: only when $MODEL <> "" (54216–54312); clearing leaves the old
    // variations in place. See module docs deviation 16.
    let Some(target) = model_filename
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(0);
    };
    if load_model_filename(doc, asset).as_deref() == Some(target) {
        return Ok(0);
    }
    let object = ensure_path(doc, asset, &["Values", "Object"])?;
    let variations = ensure_child(doc, object, "Variations")?;
    if let Some(existing) = doc.child(variations, "Item") {
        set_child_text(doc, existing, "Filename", target)?;
    } else {
        create_item_with_fields(
            doc,
            variations,
            &["Filename"],
            &[("Filename", Some(target))],
        )?;
    }
    Ok(1)
}

fn apply_industrializable(
    doc: &mut Document,
    asset: NodeId,
    mandatory: bool,
    boosted: bool,
) -> Result<usize, EditorError> {
    let (current_mandatory, current_boosted) = load_industrializable(doc, asset);
    if current_mandatory == mandatory && current_boosted == boosted {
        return Ok(0);
    }
    let section = ensure_path(doc, asset, &["Values", "Industrializable"])?;
    let mut changed = 0usize;
    if current_mandatory != mandatory {
        set_child_text(
            doc,
            section,
            "MandatoryIndustrialization",
            if mandatory { "1" } else { "0" },
        )?;
        changed += 1;
    }
    if current_boosted != boosted {
        set_child_text(
            doc,
            section,
            "BoostedByIndustrialization",
            if boosted { "1" } else { "0" },
        )?;
        changed += 1;
    }
    Ok(changed)
}

fn apply_heated(
    doc: &mut Document,
    asset: NodeId,
    requires_heat: bool,
) -> Result<usize, EditorError> {
    let current = load_requires_heat(doc, asset);
    if current == requires_heat {
        return Ok(0);
    }
    let heated = ensure_path(doc, asset, &["Values", "Heated"])?;
    let mut changed = 0usize;
    if requires_heat {
        changed += usize::from(set_child_text(doc, heated, "RequiresHeat", "1")?);
        let current_icon = path_text(doc, asset, &["Values", "Heated", "MissingHeatInfolayer"]);
        if current_icon.as_deref() != Some(MISSING_HEAT_INFOLAYER) {
            set_child_text(doc, heated, "MissingHeatInfolayer", MISSING_HEAT_INFOLAYER)?;
            changed += 1;
        }
    } else {
        changed += usize::from(set_child_text(doc, heated, "RequiresHeat", "0")?);
        if remove_children_named(doc, heated, "MissingHeatInfolayer")? {
            changed += 1;
        }
    }
    Ok(changed)
}

fn apply_railway(doc: &mut Document, asset: NodeId, railway: bool) -> Result<usize, EditorError> {
    let current = load_railway(doc, asset);
    match (railway, current) {
        (true, false) => {
            let logistic = ensure_path(doc, asset, &["Values", "LogisticNode"])?;
            set_child_text(doc, logistic, "PathLayers", "Street;Railway")?;
            Ok(1)
        }
        (false, true) => {
            if let Some(logistic) = path_node(doc, asset, &["Values", "LogisticNode"]) {
                Ok(usize::from(remove_children_named(
                    doc,
                    logistic,
                    "PathLayers",
                )?))
            } else {
                Ok(0)
            }
        }
        _ => Ok(0),
    }
}

/// Resolve the ingredient the GUI slot shows for `cost` (`XMLGETCOSTSFARMSFACTORIES`
/// 51219–51238): only entries with an `Amount` fill a slot; an explicit
/// `Ingredient` wins, otherwise the default material table is used. Africa is
/// detected by the original's exact `AssociatedRegions = "Africa"` comparison,
/// so a multi-region entry containing Africa keeps the Moderate defaults.
fn resolve_cost_ingredient(cost: &CostItem, region: RegionSet, index: usize) -> Option<String> {
    cost.amount.as_ref()?;
    if let Some(ingredient) = &cost.ingredient {
        return Some(ingredient.clone());
    }
    let table = if region.to_region_string() == "Africa" {
        &MATERIAL_AFRICA
    } else {
        &MATERIAL_MODERATE
    };
    table.get(index).map(|value| (*value).to_owned())
}

fn apply_is_main_factory(
    doc: &mut Document,
    asset: NodeId,
    target: bool,
) -> Result<usize, EditorError> {
    let current = path_text(doc, asset, &["Values", "FactoryBase", "IsMainFactory"])
        .map(|value| is_one(&value))
        .unwrap_or(false);
    if current == target {
        return Ok(0);
    }
    let factory_base = ensure_path(doc, asset, &["Values", "FactoryBase"])?;
    set_child_text(
        doc,
        factory_base,
        "IsMainFactory",
        if target { "1" } else { "0" },
    )?;
    Ok(1)
}

fn normalize_cycle_time(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        DEFAULT_CYCLE_TIME.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn apply_cycle_time(doc: &mut Document, asset: NodeId, target: &str) -> Result<usize, EditorError> {
    let target = normalize_cycle_time(target);
    let current = match path_text(doc, asset, &["Values", "FactoryBase", "CycleTime"]) {
        Some(value) if !value.is_empty() => value,
        _ => DEFAULT_CYCLE_TIME.to_owned(),
    };
    if current == target {
        return Ok(0);
    }
    let factory_base = ensure_path(doc, asset, &["Values", "FactoryBase"])?;
    set_child_text(doc, factory_base, "CycleTime", &target)?;
    Ok(1)
}

/// `ISPRODBOOSTENABLED` (66052–66058) on an already parsed `WorkforceMenu`
/// document: `true` when a `<Factory>` child equals `guid`.
///
/// The original read the file line by line and searched for
/// `<Factory>{guid}</Factory>`; the DOM comparison is equivalent for the
/// well-formed file (and ignores comments/formatting).
pub fn is_prod_boost_enabled_doc(workforce_menu: &Document, guid: &str) -> bool {
    workforce_menu
        .descendants_named(workforce_menu.root(), "Factory")
        .any(|node| {
            workforce_menu
                .text_content(node)
                .map(|text| text.trim() == guid)
                .unwrap_or(false)
        })
}

/// `ISPRODBOOSTENABLED` (66052–66058) from the raw `WorkforceMenu` XML text.
pub fn is_prod_boost_enabled(workforce_menu_xml: &str, guid: &str) -> Result<bool, EditorError> {
    let doc = Document::parse(workforce_menu_xml)?;
    Ok(is_prod_boost_enabled_doc(&doc, guid))
}

/// `ISPRODBOOSTENABLED` reading the shipped `EditorFiles/WorkforceMenu/
/// 25000087 [WorkforceMenu].xml`-style file.
pub fn is_prod_boost_enabled_file(path: &Path, guid: &str) -> Result<bool, EditorError> {
    let bytes = fs::read(path).map_err(|error| io_error(path, error))?;
    let doc = Document::parse_bytes(&bytes)?;
    Ok(is_prod_boost_enabled_doc(&doc, guid))
}

/// Build the extra `ModOp` `SAVEFARM`/`SAVEFACTORY7` append when "add to
/// productivity increase" is ticked (53662–53668 / 54289–54295):
///
/// ```xml
/// <ModOp Type="Add" GUID="25000087" Path="/Values/WorkforceMenu/BoostableFactories">
///   <Item><Factory>GUID</Factory></Item>
/// </ModOp>
/// ```
pub fn prod_boost_modop(guid: &str) -> Result<Document, EditorError> {
    let xml = format!(
        "<ModOps><ModOp Type=\"Add\" GUID=\"{PROD_BOOST_GUID}\" Path=\"/Values/WorkforceMenu/BoostableFactories\"><Item><Factory>{}</Factory></Item></ModOp></ModOps>",
        xml_escape_text(guid.trim())
    );
    Ok(Document::parse(&xml)?)
}

fn xml_escape_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn safe_comment(value: &str) -> String {
    let mut text = value.replace("--", "- -");
    if text.ends_with('-') {
        text.push(' ');
    }
    text
}

// ---------------------------------------------------------------------------
// Farm model
// ---------------------------------------------------------------------------

/// Typed Farm editor model (`LOADFARMXML_INTERNAL` 51291–51628,
/// `ZEROFARM` 48472–48517, `SAVEFARM` 54004–54365).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FarmModel {
    /// `Values/Standard/GUID` (read-only identity; `SAVEFARM` writes the same
    /// value, the port never rewrites it).
    pub guid: String,
    /// `Asset/Template` (`$LOADEDTEMPLATE`; defaults to `FarmBuilding`).
    pub template: String,
    /// Raw `Values/Standard/Name` (deviation 3: the localized name is
    /// [`FarmModel::display_name`], never written back automatically).
    pub name: Option<String>,
    /// Raw `Values/Standard/IconFilename`.
    pub icon_filename: Option<String>,
    /// Raw `Values/Standard/InfoDescription` (text GUID).
    pub info_description: Option<String>,
    /// Raw `Values/Standard/ID`; empty/`-` is absent.
    pub object_id: Option<String>,
    /// `Values/Building/AssociatedRegions` checkboxes.
    pub regions: RegionSet,
    /// `Values/Building/TerrainType`.
    pub terrain: TerrainType,
    /// `$CADDDECAL` (derived on load as `terrain != Terrain`; deviation 5).
    pub show_decals_offshore: bool,
    /// `Values/Cost/Costs/Item` list (all items, including inherited
    /// placeholders; deviation 1).
    pub costs: Vec<CostItem>,
    /// `Values/Maintenance/Maintenances/Item` list (all items).
    pub maintenance: Vec<MaintenanceItem>,
    /// `Values/Cost/InfluenceCostType` (`$BTCHOOSEINFLUENCECOSTTYPE`).
    pub influence_cost_type: Option<String>,
    /// `Values/Cost/InfluenceCostPoints` (`$IINFLUENCECOSTPOINTS`).
    pub influence_cost_points: Option<String>,
    /// `Values/Selection/ParticipantMessageArcheType` (`$CBPARTICIPANTS`).
    pub participant_archetype: Option<String>,
    /// `Values/FactoryBase/FactoryOutputs/Item` list (`$IOUTPUTGUID` etc.).
    pub factory_outputs: Vec<FactoryItem>,
    /// `Values/FactoryBase/CycleTime` (`$ICYCLETIME`; semantic default `"30"`).
    pub cycle_time: String,
    /// `Values/FactoryBase/IsMainFactory` (`$MAINFACTORYCHECK`).
    pub is_main_factory: bool,
    /// `Values/Factory7/NeededFertility` (`$IFERTILITYGUID` / `$CBFERTILITY`).
    pub needed_fertility: Option<String>,
    /// `Values/Object/Variations/Item/Filename` (first item). The original
    /// resolved the model GUID through the `_tAll` cache (`GETMODELID`); the
    /// port keeps the cfg filename and resolves externally.
    pub model_filename: Option<String>,
    /// `Values/Industrializable/MandatoryIndustrialization` (`$CELECTRICITY`).
    pub mandatory_industrialization: bool,
    /// `Values/Industrializable/BoostedByIndustrialization`
    /// (`$CELECTRICITYPROFIT`; absent means `true`, like the original).
    pub boosted_by_industrialization: bool,
    /// `Values/Heated/RequiresHeat` (`$CHEAT`; absent `Heated` means false).
    pub requires_heat: bool,
    /// `$CHASMODULES` / `$CHASRANGE` (derived from `ModuleGUID` presence).
    pub area_mode: FarmAreaMode,
    /// `Values/ModuleOwner/*` (used in [`FarmAreaMode::Modules`]).
    pub module: ModuleOwnerSettings,
    /// `Values/FreeAreaProductivity/*` (used in [`FarmAreaMode::Range`]).
    pub free_area: FreeAreaSettings,
    /// `Values/Motorizable/MotorizableType` (`$IBOOSTERTYPE`).
    pub motorizable_type: Option<String>,
    /// `Values/IncidentInfectable/*` factors (`XMLREADINCIDENTINFECTABLE`).
    pub incident: IncidentFactors,
    /// `$CADDTOPRODUCTIVITYINCREASE` (`ISPRODBOOSTENABLED`, external file).
    pub production_boost: bool,
    /// `$ISOUNDGUID`; `LOADFARMXML_INTERNAL` sets it to the asset's own GUID
    /// (51306). SoundEmitter XML is copied externally by
    /// [`copy_sound_emitter`].
    pub sound_guid: Option<String>,
    /// `TEXTFORID($GUID)` (external name lookup).
    pub display_name: Option<String>,
    /// `MENUSUSING($GUID)` rows (`$LBUILDMENULIST`).
    pub build_menu: Vec<BuildMenuRow>,
    /// `GETEFFECTLISTS($GUID)` (`$LTARGETLIST`).
    pub effects: Vec<String>,
}

impl FarmModel {
    /// `ZEROFARM` (48472–48517): the clean editor state.
    pub fn zero() -> Self {
        Self {
            guid: String::new(),
            template: DEFAULT_FARM_TEMPLATE.to_owned(),
            name: None,
            icon_filename: None,
            info_description: None,
            object_id: None,
            regions: RegionSet::new(),
            terrain: TerrainType::Terrain,
            show_decals_offshore: false,
            costs: Vec::new(),
            maintenance: Vec::new(),
            influence_cost_type: None,
            influence_cost_points: None,
            participant_archetype: None,
            factory_outputs: Vec::new(),
            cycle_time: DEFAULT_CYCLE_TIME.to_owned(),
            is_main_factory: false,
            needed_fertility: None,
            model_filename: None,
            mandatory_industrialization: false,
            boosted_by_industrialization: false,
            requires_heat: false,
            area_mode: FarmAreaMode::Range,
            module: ModuleOwnerSettings::default(),
            free_area: FreeAreaSettings::default(),
            motorizable_type: None,
            incident: IncidentFactors::zero(),
            production_boost: false,
            sound_guid: None,
            display_name: None,
            build_menu: Vec::new(),
            effects: Vec::new(),
        }
    }

    /// `ZEROINGREDIENTS($START = 0, $END = 5)` (48518–48531) for a farm.
    pub fn zero_ingredients(&mut self, start: usize, end: usize) {
        zero_ingredients_common(
            &mut self.costs,
            &mut self.influence_cost_type,
            &mut self.influence_cost_points,
            start,
            end,
        );
    }

    /// `LOADFARMXML_INTERNAL` / `LOADFARMXML` (51257–51628) from the asset
    /// subtree of a parsed document, without external caches.
    pub fn load(doc: &Document, asset: NodeId) -> Result<Self, EditorError> {
        Self::load_with_lookups(doc, asset, &EditorLookups::empty())
    }

    /// Full `LOADFARMXML_INTERNAL` including the external lookups the original
    /// read from caches (`MENUSUSING`, `GETEFFECTLISTS`, `TEXTFORID`,
    /// `ISPRODBOOSTENABLED`).
    pub fn load_with_lookups(
        doc: &Document,
        asset: NodeId,
        lookups: &EditorLookups<'_>,
    ) -> Result<Self, EditorError> {
        let (guid, template) = require_asset_context(doc, asset)?;
        let empty_names = NameMap::new();
        let names = lookups.names.unwrap_or(&empty_names);
        let (influence_cost_type, influence_cost_points) = load_influence_cost(doc, asset);
        let (mandatory_industrialization, boosted_by_industrialization) =
            load_industrializable(doc, asset);
        let terrain = load_terrain(doc, asset);
        let module_guid = path_text(
            doc,
            asset,
            &[
                "Values",
                "ModuleOwner",
                "ConstructionOptions",
                "Item",
                "ModuleGUID",
            ],
        )
        .filter(|value| !value.is_empty());
        let area_mode = if module_guid.is_some() {
            FarmAreaMode::Modules
        } else {
            FarmAreaMode::Range
        };
        let fertilization_enabled = path_text(
            doc,
            asset,
            &["Values", "ModuleOwner", "EnableIrrigationFertilizer"],
        )
        .map(|value| value == "1")
        .unwrap_or(false);
        let (irrigation, irrigation_profit) = if fertilization_enabled {
            match path_text(
                doc,
                asset,
                &["Values", "ModuleOwner", "IrrigationLevelsWorking"],
            ) {
                Some(working) => {
                    let working_checked = !working.contains("NoWater");
                    let boosting_checked = path_text(
                        doc,
                        asset,
                        &["Values", "ModuleOwner", "IrrigationLevelsBoosting"],
                    )
                    .map(|value| !value.is_empty())
                    .unwrap_or(false);
                    (working_checked, boosting_checked)
                }
                None => (false, false),
            }
        } else {
            (false, false)
        };
        let cut_tree = match path_text(doc, asset, &["Values", "FreeAreaProductivity", "CutTree"]) {
            Some(value) => value != "0",
            None => false,
        };
        let module = ModuleOwnerSettings {
            fertilizer_module: path_text(
                doc,
                asset,
                &["Values", "ModuleOwner", "FertilizerModuleData", "Module"],
            )
            .filter(|value| !value.is_empty()),
            additional_module: path_text(
                doc,
                asset,
                &["Values", "ModuleOwner", "AdditionalModule"],
            )
            .filter(|value| !value.is_empty()),
            module_guid,
            module_limit: path_text(
                doc,
                asset,
                &["Values", "ModuleOwner", "ModuleLimits", "Main", "Limit"],
            )
            .filter(|value| !value.is_empty()),
            module_build_radius: path_text(
                doc,
                asset,
                &["Values", "ModuleOwner", "ModuleBuildRadius"],
            )
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "0".to_owned()),
            hard_farms_config: path_text(doc, asset, &["Values", "ModuleOwner", "HardFarmsConfig"]),
            irrigation,
            irrigation_profit,
        };
        let free_area = FreeAreaSettings {
            max_worker_amount: path_text(
                doc,
                asset,
                &["Values", "FreeAreaProductivity", "MaxWorkerAmount"],
            )
            .filter(|value| !value.is_empty()),
            needed_area_percent: path_text(
                doc,
                asset,
                &["Values", "FreeAreaProductivity", "NeededAreaPercent"],
            )
            .filter(|value| !value.is_empty()),
            influence_radius: path_text(
                doc,
                asset,
                &["Values", "FreeAreaProductivity", "InfluenceRadius"],
            )
            .filter(|value| !value.is_empty()),
            worker_pause: path_text(
                doc,
                asset,
                &["Values", "FreeAreaProductivity", "WorkerPause"],
            )
            .filter(|value| !value.is_empty()),
            worker_unit: path_text(
                doc,
                asset,
                &["Values", "FreeAreaProductivity", "WorkerUnit"],
            )
            .filter(|value| !value.is_empty()),
            free_area_type: path_text(
                doc,
                asset,
                &["Values", "FreeAreaProductivity", "FreeAreaType"],
            )
            .filter(|value| !value.is_empty() && value != "-"),
            cut_tree,
        };
        let build_menu = farm_build_menu_rows(&guid, lookups.menus_using, names);
        let production_boost = lookups
            .workforce_menu
            .map(|menu| is_prod_boost_enabled_doc(menu, &guid))
            .unwrap_or(false);
        Ok(Self {
            guid: guid.clone(),
            template,
            name: path_text(doc, asset, &["Values", "Standard", "Name"]),
            icon_filename: path_text(doc, asset, &["Values", "Standard", "IconFilename"]),
            info_description: path_text(doc, asset, &["Values", "Standard", "InfoDescription"]),
            object_id: path_text(doc, asset, &["Values", "Standard", "ID"])
                .filter(|value| !value.is_empty()),
            regions: load_regions(
                doc,
                asset,
                &path_text(doc, asset, &["Template"]).unwrap_or_default(),
            ),
            terrain,
            show_decals_offshore: terrain != TerrainType::Terrain,
            costs: load_cost_items(doc, asset),
            maintenance: load_maintenance_items(doc, asset),
            influence_cost_type,
            influence_cost_points,
            participant_archetype: load_participant(doc, asset),
            factory_outputs: load_factory_items(doc, asset, "FactoryOutputs"),
            cycle_time: path_text(doc, asset, &["Values", "FactoryBase", "CycleTime"])
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| DEFAULT_CYCLE_TIME.to_owned()),
            is_main_factory: path_text(doc, asset, &["Values", "FactoryBase", "IsMainFactory"])
                .map(|value| is_one(&value))
                .unwrap_or(false),
            needed_fertility: load_needed_fertility(doc, asset),
            model_filename: load_model_filename(doc, asset),
            mandatory_industrialization,
            boosted_by_industrialization,
            requires_heat: load_requires_heat(doc, asset),
            area_mode,
            module,
            free_area,
            motorizable_type: path_text(doc, asset, &["Values", "Motorizable", "MotorizableType"])
                .filter(|value| !value.is_empty()),
            incident: IncidentFactors::load(doc, asset),
            production_boost,
            sound_guid: Some(guid.clone()),
            display_name: lookups.names.map(|_| text_for_id(names, &guid)),
            build_menu,
            effects: lookups.effects.to_vec(),
        })
    }

    /// Change the area radio and keep the decal auto-check rule consistent
    /// (`HANDLEFARMAREARADIO` data state on the model).
    pub fn set_area_mode(&mut self, mode: FarmAreaMode) {
        self.area_mode = mode;
    }

    /// Set the terrain like `CBTERRAINTYPE` + `__LOADPUBLICXML`/decal rule:
    /// choosing water/coast auto-ticks `Show decals offshore`.
    pub fn set_terrain_type(&mut self, terrain: TerrainType) {
        self.terrain = terrain;
        self.show_decals_offshore = terrain != TerrainType::Terrain;
    }

    /// Display ingredient for a cost slot, applying the original default
    /// material rule for entries with `Amount` but no `Ingredient`
    /// (`XMLGETCOSTSFARMSFACTORIES` 51226–51235; Africa uses
    /// [`MATERIAL_AFRICA`], everything else [`MATERIAL_MODERATE`]).
    pub fn cost_display_ingredient(&self, index: usize) -> Option<String> {
        self.costs
            .get(index)
            .and_then(|cost| resolve_cost_ingredient(cost, self.regions, index))
    }

    /// Edit one cost slot. `None`/empty fields clear that child; clearing both
    /// removes the entry (unlike the original, which deleted all placeholders
    /// and rebuilt from six slots — deviation 1). Entries beyond the GUI's six
    /// slots stay untouched unless indexed here.
    pub fn set_cost(&mut self, index: usize, ingredient: Option<String>, amount: Option<String>) {
        let ingredient = ingredient
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let amount = amount
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if ingredient.is_none() && amount.is_none() {
            if index < self.costs.len() {
                self.costs.remove(index);
            }
            return;
        }
        while self.costs.len() <= index {
            self.costs.push(CostItem::default());
        }
        self.costs[index] = CostItem { ingredient, amount };
    }

    /// Append a cost entry.
    pub fn push_cost(&mut self, item: CostItem) {
        self.costs.push(item);
    }

    /// Edit a maintenance slot. Changing the amount recomputes
    /// `InactiveAmount = Int(Amount / 2)` like the AutoIt save
    /// (53628–53629 / 54255–54256); `ShutdownThreshold` and unknown children
    /// are preserved.
    pub fn set_maintenance(
        &mut self,
        index: usize,
        product: Option<String>,
        amount: Option<String>,
    ) {
        let product = product
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let amount = amount
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if product.is_none() && amount.is_none() {
            if index < self.maintenance.len() {
                self.maintenance.remove(index);
            }
            return;
        }
        while self.maintenance.len() <= index {
            self.maintenance.push(MaintenanceItem::default());
        }
        let entry = &mut self.maintenance[index];
        entry.product = product;
        if let Some(amount) = amount {
            entry.inactive_amount = Some(inactive_amount_for(&amount));
            entry.amount = Some(amount);
        } else {
            entry.amount = None;
            entry.inactive_amount = None;
        }
    }

    /// `SAVEFARM` (54004–54365) asset-DOM part: diff-patch the model into the
    /// asset subtree. Returns the number of DOM edits (0 when nothing changed).
    ///
    /// Packaging and extra ModOps are separate helpers: [`prod_boost_modop`],
    /// [`farm_field_module_modops`], [`copy_sound_emitter`],
    /// [`mod_icon_filename`].
    pub fn apply(&self, doc: &mut Document, asset: NodeId) -> Result<usize, EditorError> {
        let (_guid, template) = require_asset_context(doc, asset)?;
        let loaded_regions = load_regions(doc, asset, &template);
        let loaded_terrain = load_terrain(doc, asset);
        let loaded_show_decals = loaded_terrain != TerrainType::Terrain;
        let mut changed = 0usize;
        changed += apply_standard_fields(
            doc,
            asset,
            &self.name,
            &self.icon_filename,
            &self.info_description,
            &self.object_id,
        )?;
        changed += apply_regions(doc, asset, &template, self.regions)?;
        changed += apply_terrain_and_decal(
            doc,
            asset,
            self.terrain,
            self.show_decals_offshore,
            self.regions,
            loaded_terrain,
            loaded_show_decals,
            loaded_regions,
        )?;
        changed += apply_costs(doc, asset, &self.costs)?;
        changed += apply_influence_cost(
            doc,
            asset,
            &self.influence_cost_type,
            &self.influence_cost_points,
        )?;
        changed += apply_model_filename(doc, asset, &self.model_filename)?;
        changed += apply_participant(doc, asset, &self.participant_archetype)?;
        changed += apply_needed_fertility(doc, asset, &self.needed_fertility)?;
        changed += apply_is_main_factory(doc, asset, self.is_main_factory)?;
        changed += apply_factory_items(doc, asset, "FactoryOutputs", &self.factory_outputs)?;
        changed += apply_cycle_time(doc, asset, &self.cycle_time)?;
        changed += self.apply_area(doc, asset, self.regions)?;
        changed += apply_maintenance(doc, asset, &self.maintenance)?;
        changed += apply_industrializable(
            doc,
            asset,
            self.mandatory_industrialization,
            self.boosted_by_industrialization,
        )?;
        changed += apply_heated(doc, asset, self.requires_heat)?;
        changed += self.incident.apply(doc, asset)?;
        Ok(changed)
    }

    fn apply_area(
        &self,
        doc: &mut Document,
        asset: NodeId,
        regions: RegionSet,
    ) -> Result<usize, EditorError> {
        let current_mode = match path_text(
            doc,
            asset,
            &[
                "Values",
                "ModuleOwner",
                "ConstructionOptions",
                "Item",
                "ModuleGUID",
            ],
        )
        .filter(|value| !value.is_empty())
        {
            Some(_) => FarmAreaMode::Modules,
            None => FarmAreaMode::Range,
        };
        let mut changed = 0usize;
        match self.area_mode {
            FarmAreaMode::Modules => {
                // Deviation 9: only remove the abandoned range section when
                // the mode actually changed.
                if current_mode == FarmAreaMode::Range
                    && let Some(free_area) =
                        path_node(doc, asset, &["Values", "FreeAreaProductivity"])
                {
                    doc.remove(free_area)?;
                    changed += 1;
                }
                let owner = ensure_path(doc, asset, &["Values", "ModuleOwner"])?;
                // FertilizerModuleData/Module
                let target = self
                    .module
                    .fertilizer_module
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let current = path_text(
                    doc,
                    asset,
                    &["Values", "ModuleOwner", "FertilizerModuleData", "Module"],
                )
                .filter(|value| !value.is_empty());
                match (target, current.as_deref()) {
                    (Some(value), current) if current != Some(value) => {
                        let data = ensure_child(doc, owner, "FertilizerModuleData")?;
                        set_child_text(doc, data, "Module", value)?;
                        changed += 1;
                    }
                    (None, Some(_)) => {
                        if remove_children_named(doc, owner, "FertilizerModuleData")? {
                            changed += 1;
                        }
                    }
                    _ => {}
                }
                // AdditionalModule
                let target = self
                    .module
                    .additional_module
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let current = path_text(doc, asset, &["Values", "ModuleOwner", "AdditionalModule"])
                    .filter(|value| !value.is_empty());
                match (target, current.as_deref()) {
                    (Some(value), current) if current != Some(value) => {
                        set_child_text(doc, owner, "AdditionalModule", value)?;
                        changed += 1;
                    }
                    (None, Some(_)) => {
                        if remove_children_named(doc, owner, "AdditionalModule")? {
                            changed += 1;
                        }
                    }
                    _ => {}
                }
                // ModuleGUID (ConstructionOptions/Item/ModuleGUID)
                let target = self
                    .module
                    .module_guid
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let current = path_text(
                    doc,
                    asset,
                    &[
                        "Values",
                        "ModuleOwner",
                        "ConstructionOptions",
                        "Item",
                        "ModuleGUID",
                    ],
                )
                .filter(|value| !value.is_empty());
                match (target, current.as_deref()) {
                    (Some(value), current) if current != Some(value) => {
                        let options = ensure_child(doc, owner, "ConstructionOptions")?;
                        let item = match doc.child(options, "Item") {
                            Some(item) => item,
                            None => {
                                let item = doc.new_element("Item")?;
                                doc.append_child(options, item)?;
                                item
                            }
                        };
                        set_child_text(doc, item, "ModuleGUID", value)?;
                        changed += 1;
                    }
                    (None, Some(_)) => {
                        if remove_children_named(doc, owner, "ConstructionOptions")? {
                            changed += 1;
                        }
                    }
                    _ => {}
                }
                // ModuleLimits/Main/Limit
                let target = self
                    .module
                    .module_limit
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let current = path_text(
                    doc,
                    asset,
                    &["Values", "ModuleOwner", "ModuleLimits", "Main", "Limit"],
                )
                .filter(|value| !value.is_empty());
                match (target, current.as_deref()) {
                    (Some(value), current) if current != Some(value) => {
                        let limits = ensure_child(doc, owner, "ModuleLimits")?;
                        let main = ensure_child(doc, limits, "Main")?;
                        set_child_text(doc, main, "Limit", value)?;
                        changed += 1;
                    }
                    (None, Some(_)) => {
                        if let Some(main) = path_node(
                            doc,
                            asset,
                            &["Values", "ModuleOwner", "ModuleLimits", "Main"],
                        ) && remove_children_named(doc, main, "Limit")?
                        {
                            changed += 1;
                        }
                    }
                    _ => {}
                }
                // ModuleBuildRadius: Int(FRADIUS)=0 => "0"
                let target = {
                    let raw = self.module.module_build_radius.trim();
                    if raw.is_empty() || autoit_int(raw) == 0 {
                        "0".to_owned()
                    } else {
                        raw.to_owned()
                    }
                };
                let current =
                    path_text(doc, asset, &["Values", "ModuleOwner", "ModuleBuildRadius"])
                        .filter(|value| !value.is_empty())
                        .unwrap_or_else(|| "0".to_owned());
                if current != target {
                    set_child_text(doc, owner, "ModuleBuildRadius", &target)?;
                    changed += 1;
                }
                // HardFarmsConfig (deviation 8: original never saved it)
                let target = self
                    .module
                    .hard_farms_config
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let current = path_text(doc, asset, &["Values", "ModuleOwner", "HardFarmsConfig"])
                    .filter(|value| !value.is_empty());
                match (target, current.as_deref()) {
                    (Some(value), current) if current != Some(value) => {
                        set_child_text(doc, owner, "HardFarmsConfig", value)?;
                        changed += 1;
                    }
                    (None, Some(_)) => {
                        if remove_children_named(doc, owner, "HardFarmsConfig")? {
                            changed += 1;
                        }
                    }
                    _ => {}
                }
                // EnableIrrigationFertilizer + configured levels (54186–54205).
                let target_enabled =
                    regions.africa && (self.module.irrigation || self.module.irrigation_profit);
                let current_enabled = path_text(
                    doc,
                    asset,
                    &["Values", "ModuleOwner", "EnableIrrigationFertilizer"],
                )
                .map(|value| value == "1")
                .unwrap_or(false);
                if current_enabled != target_enabled {
                    set_child_text(
                        doc,
                        owner,
                        "EnableIrrigationFertilizer",
                        if target_enabled { "1" } else { "0" },
                    )?;
                    changed += 1;
                }
                if target_enabled {
                    let working = self.module.irrigation;
                    let profit = self.module.irrigation_profit;
                    let full = "LowWater;MediumWater;HighWater;FullWater";
                    let with_none = "NoWater;LowWater;MediumWater;HighWater;FullWater";
                    if working && !profit {
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "IrrigationLevelsWorking",
                            full,
                        )?);
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "AmountNonIrrigatedModulesRequiredForInfolayer",
                            "4",
                        )?);
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "MissingIrrigationInfolayerIcon",
                            "125036",
                        )?);
                    } else if profit && !working {
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "IrrigationLevelsWorking",
                            with_none,
                        )?);
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "IrrigationLevelsBoosting",
                            full,
                        )?);
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "MaxProductivityBoostForBoostedModules",
                            "100",
                        )?);
                    } else if working && profit {
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "IrrigationLevelsWorking",
                            full,
                        )?);
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "AmountNonIrrigatedModulesRequiredForInfolayer",
                            "4",
                        )?);
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "MissingIrrigationInfolayerIcon",
                            "125036",
                        )?);
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "IrrigationLevelsBoosting",
                            full,
                        )?);
                        changed += usize::from(set_child_text(
                            doc,
                            owner,
                            "MaxProductivityBoostForBoostedModules",
                            "100",
                        )?);
                    }
                }
                // Motorizable: original deletes and recreates only when the
                // value contains tractor/silo (case-insensitive).
                let target = self
                    .motorizable_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| {
                        let lower = value.to_lowercase();
                        !value.is_empty() && (lower.contains("tractor") || lower.contains("silo"))
                    });
                let current = path_text(doc, asset, &["Values", "Motorizable", "MotorizableType"])
                    .filter(|value| !value.is_empty());
                match (target, current.as_deref()) {
                    (Some(value), current) if current != Some(value) => {
                        let motorizable = ensure_path(doc, asset, &["Values", "Motorizable"])?;
                        set_child_text(doc, motorizable, "MotorizableType", value)?;
                        changed += 1;
                    }
                    (None, Some(_)) => {
                        if let Some(motorizable) = path_node(doc, asset, &["Values", "Motorizable"])
                            && remove_children_named(doc, motorizable, "MotorizableType")?
                        {
                            changed += 1;
                        }
                    }
                    _ => {}
                }
            }
            FarmAreaMode::Range => {
                if current_mode != FarmAreaMode::Range
                    && let Some(owner) = path_node(doc, asset, &["Values", "ModuleOwner"])
                {
                    doc.remove(owner)?;
                    changed += 1;
                }
                let has_free_area_fields = self.free_area.max_worker_amount.is_some()
                    || self.free_area.needed_area_percent.is_some()
                    || self.free_area.influence_radius.is_some()
                    || self.free_area.worker_pause.is_some()
                    || self.free_area.worker_unit.is_some()
                    || self.free_area.free_area_type.is_some()
                    || self.free_area.cut_tree;
                let current_free_area =
                    path_node(doc, asset, &["Values", "FreeAreaProductivity"]).is_some();
                if !(current_free_area
                    || has_free_area_fields
                    || current_mode != FarmAreaMode::Range)
                {
                    return Ok(changed);
                }
                let owner = ensure_path(doc, asset, &["Values", "FreeAreaProductivity"])?;
                let fields: [(&str, &Option<String>, bool); 5] = [
                    ("MaxWorkerAmount", &self.free_area.max_worker_amount, false),
                    (
                        "NeededAreaPercent",
                        &self.free_area.needed_area_percent,
                        false,
                    ),
                    ("InfluenceRadius", &self.free_area.influence_radius, false),
                    ("WorkerPause", &self.free_area.worker_pause, false),
                    ("WorkerUnit", &self.free_area.worker_unit, false),
                ];
                for (field, value, _) in fields {
                    let target = value
                        .as_deref()
                        .map(str::trim)
                        .filter(|value| !value.is_empty());
                    let current = path_text(doc, asset, &["Values", "FreeAreaProductivity", field])
                        .filter(|value| !value.is_empty());
                    match (target, current.as_deref()) {
                        (Some(value), current) if current != Some(value) => {
                            set_child_text(doc, owner, field, value)?;
                            changed += 1;
                        }
                        (None, Some(_)) => {
                            if remove_children_named(doc, owner, field)? {
                                changed += 1;
                            }
                        }
                        _ => {}
                    }
                }
                let target = self
                    .free_area
                    .free_area_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty() && *value != "-");
                let current = path_text(
                    doc,
                    asset,
                    &["Values", "FreeAreaProductivity", "FreeAreaType"],
                )
                .filter(|value| !value.is_empty() && value != "-");
                match (target, current.as_deref()) {
                    (Some(value), current) if current != Some(value) => {
                        set_child_text(doc, owner, "FreeAreaType", value)?;
                        changed += 1;
                    }
                    (None, Some(_)) => {
                        if remove_children_named(doc, owner, "FreeAreaType")? {
                            changed += 1;
                        }
                    }
                    _ => {}
                }
                let current_cut_tree =
                    match path_text(doc, asset, &["Values", "FreeAreaProductivity", "CutTree"]) {
                        Some(value) => value != "0",
                        None => false,
                    };
                if current_cut_tree != self.free_area.cut_tree {
                    set_child_text(
                        doc,
                        owner,
                        "CutTree",
                        if self.free_area.cut_tree { "1" } else { "0" },
                    )?;
                    changed += 1;
                }
            }
        }
        Ok(changed)
    }

    /// `FIXMAINFACTORY(GUICtrlRead($IOUTPUTGUID), GUID)` suggestion for the
    /// main-factory checkbox. See [`fix_main_factory`].
    pub fn suggested_main_factory(
        &self,
        index: &FactoryIndex,
        handle_main_factory: bool,
    ) -> Option<bool> {
        let output = self
            .factory_outputs
            .first()
            .and_then(|item| item.product.as_deref())
            .unwrap_or("");
        fix_main_factory(output, &self.guid, index, handle_main_factory)
    }
}

fn zero_ingredients_common(
    costs: &mut Vec<CostItem>,
    influence_cost_type: &mut Option<String>,
    influence_cost_points: &mut Option<String>,
    start: usize,
    end: usize,
) {
    // `ZEROINGREDIENTS($START = 0, $END = 5)` (48518–48531) also resets the
    // influence cost controls to "None"/empty.
    *influence_cost_type = None;
    *influence_cost_points = None;
    if start > end {
        return;
    }
    // Every real call site uses the default full range 0..=5. Clearing all
    // six GUI ingredient slots means "no cost items"; an empty entry left in
    // `costs` would create an `<Item/>` on save, so the list is cleared
    // instead of filled with empty placeholders.
    if start == 0 && end >= 5 {
        costs.clear();
        return;
    }
    let mut index = 0usize;
    costs.retain(|_| {
        let keep = index < start || index > end;
        index += 1;
        keep
    });
}

/// `MENUSUSING` rows for a farm (`LOADFARMXML_INTERNAL` 51601–51614):
/// every menu row points at the building GUID itself (`$CHAIN = GUICtrlRead($IGUID)`).
pub fn farm_build_menu_rows(
    guid: &str,
    menus_using: &[String],
    names: &NameMap,
) -> Vec<BuildMenuRow> {
    menus_using
        .iter()
        .map(|menu_guid| BuildMenuRow {
            menu_name: text_for_id(names, menu_guid),
            position: "replace".to_owned(),
            object_name: text_for_id(names, guid),
            menu_guid: menu_guid.clone(),
            chain_guid: guid.to_owned(),
            position_flag: 2,
            default_position: 1,
        })
        .collect()
}

/// `MENUSUSING` rows for a factory (`LOADFACTORYXML_INTERNAL` 51014–51033):
/// every row follows the first production chain of that menu when
/// `$ODICTPRODCHAINS` has one, otherwise the building GUID itself. Returns
/// the rows and the last `$CGUID` assigned by the loop (the original
/// re-assigns `$CGUID = $CHAIN` per row; when no row exists the caller's
/// `ModToolProductionChain` value is kept — see
/// [`FactoryModel::production_chain_guid`]).
pub fn factory_build_menu_rows(
    guid: &str,
    menus_using: &[String],
    names: &NameMap,
    production_chain_for_menu: Option<ProductionChainResolver<'_>>,
) -> (Vec<BuildMenuRow>, Option<String>) {
    let mut rows = Vec::with_capacity(menus_using.len());
    let mut chain_guid = None;
    for menu_guid in menus_using {
        let chain = production_chain_for_menu
            .and_then(|resolve| resolve(menu_guid))
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| guid.to_owned());
        chain_guid = Some(chain.clone());
        rows.push(BuildMenuRow {
            menu_name: text_for_id(names, menu_guid),
            position: "replace".to_owned(),
            object_name: text_for_id(names, &chain),
            menu_guid: menu_guid.clone(),
            chain_guid: chain,
            position_flag: 2,
            default_position: 1,
        });
    }
    (rows, chain_guid)
}

// ---------------------------------------------------------------------------
// FIXMAINFACTORY / GETOUTPUT / tiers
// ---------------------------------------------------------------------------

/// `FIXMAINFACTORY($FGUID, $FACGUID)` (49303–49319) as a pure suggestion.
///
/// * `None` when `$G_HANDLEMAINFAC = "0"` (the checkbox is not auto-managed).
/// * `Some(true)` when `$ODICTOUTPUTS` has no entry for the output product
///   (novel output → this factory is the main one) or when the output's
///   producer list contains `factory_guid`.
/// * `Some(false)` when the output is already produced by other factories.
///
/// Deviation 14: exact GUID-token membership instead of `StringInStr`
/// substring matching (which could match `101030` inside `1010304`).
pub fn fix_main_factory(
    output_guid: &str,
    factory_guid: &str,
    index: &FactoryIndex,
    handle_main_factory: bool,
) -> Option<bool> {
    if !handle_main_factory {
        return None;
    }
    Some(match index.outputs.get(output_guid) {
        Some(factories) => factories.iter().any(|factory| factory == factory_guid),
        None => true,
    })
}

/// `GETOUTPUT($INP)` (48532–48561): resolve an input/product GUID to the
/// producing building GUID for the selected region and participant combo.
///
/// `$ODICTOUTPUTS` maps product GUID → `;`-joined producing building GUIDs.
/// The original starts with the first candidate, walks the candidates looking
/// for one whose `AssociatedRegions` matches a ticked region (skipping
/// `124737`/`124738`/`124739`/`2000006000`), then applies the coal-mine
/// participant swap (`1010304` below 2 participants → `1010298`; `1010298`
/// for 2..5 participants → `1010304`). Returns `None` when the input has no
/// entry at all (`$ODICTOUTPUTS.Exists` false ⇒ `Return` without a value).
pub fn get_output(index: &FactoryIndex, input: &str, selection: &ChainSelection) -> Option<String> {
    let candidates = index.outputs.get(input)?;
    let mut chosen = candidates.first()?.clone();
    for candidate in candidates {
        if OUTPUT_SPECIAL_CASES.contains(&candidate.as_str()) {
            continue;
        }
        let region = index
            .regions
            .get(candidate)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
            .unwrap_or("xxx");
        if selection.regions.matches_object_region(region) {
            chosen = candidate.clone();
            break;
        }
    }
    let result = if chosen == COAL_MINE_A && selection.participants < PARTICIPANTS_COAL_SWAP_LOW {
        COAL_MINE_B.to_owned()
    } else if chosen == COAL_MINE_B
        && selection.participants >= PARTICIPANTS_COAL_SWAP_LOW
        && selection.participants < PARTICIPANTS_COAL_SWAP_HIGH
    {
        COAL_MINE_A.to_owned()
    } else {
        chosen
    };
    Some(result)
}

/// `RECURSETIERS($INP, ByRef $TIERDATA, $TIERDEPTH, $LOCKED = 0)`
/// (48562–48596).
///
/// `inputs` is the `;`-separated input-product list of a factory
/// (`$ODICTINPUTS.Item($building)`). For up to two inputs, the producing
/// building is resolved with [`get_output`]; `Int($DICTOUT) > 0` is required
/// (`autoit_int`). When `$ODICTINPUTS` has an entry for that building, the
/// call recurses to `tier_depth + 1`. Depths above 3 emit nothing and set
/// `overflow` (`$FLCHAINOVERFLOW = 1`). The `$LOCKED` parameter is dead in
/// the original body and therefore has no Rust counterpart.
pub fn recurse_tiers(
    index: &FactoryIndex,
    inputs: &str,
    tier_depth: usize,
    selection: &ChainSelection,
) -> RecurseTiersOutcome {
    if tier_depth > 3 {
        return RecurseTiersOutcome {
            level: None,
            overflow: true,
        };
    }
    let mut items = Vec::new();
    let mut overflow = false;
    for input in inputs.split(';').take(2) {
        let Some(building) = get_output(index, input.trim(), selection) else {
            continue;
        };
        if autoit_int(&building) <= 0 {
            continue;
        }
        let (children, child_overflow) = match index.inputs.get(&building) {
            Some(child_inputs) => {
                let joined = child_inputs.join(";");
                let child = recurse_tiers(index, &joined, tier_depth + 1, selection);
                (child.level, child.overflow)
            }
            None => (None, false),
        };
        overflow |= child_overflow;
        items.push(TierItem { building, children });
    }
    RecurseTiersOutcome {
        level: Some(TierLevel {
            depth: tier_depth,
            items,
        }),
        overflow,
    }
}

/// Render one `RECURSETIERS` level as the original line-oriented XML
/// (`<TierN>`, `<Item>`, `<Building>`, `<!-- TEXTFORID -->`, nested levels).
pub fn render_tier_level(level: &TierLevel, names: &NameMap) -> String {
    let mut out = String::new();
    out.push_str(&format!("<Tier{}>\n", level.depth));
    for item in &level.items {
        out.push_str("<Item>\n");
        out.push_str(&format!(
            "<Building>{}</Building>\n",
            xml_escape_text(&item.building)
        ));
        out.push_str(&format!(
            "<!-- {} -->\n",
            safe_comment(&text_for_id(names, &item.building))
        ));
        if let Some(children) = &item.children {
            out.push_str(&render_tier_level(children, names));
        }
        out.push_str("</Item>\n");
    }
    out.push_str(&format!("</Tier{}>\n", level.depth));
    out
}

/// Result of `CREATETIERS` (49040–49199).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TierBuildOutcome {
    /// Tier recipe rendered by [`create_tier_data`] / `OUTPUTPRODUCTIONCHAIN`.
    pub recipe: TierRecipe,
    /// `$FLCHAINOVERFLOW`.
    pub overflow: bool,
}

/// `CREATETIERS` (49040–49199) data part: build the tier tree for the two
/// factory input product GUIDs (`$IINPUTGUID1`, `$IINPUTGUID2`) from the
/// production index. The tier-icon refresh in the original is GUI-only.
///
/// `Tier1` is emitted only when at least one input exists in `$ODICTOUTPUTS`;
/// each branch normally resolves its producer with [`get_output`]. The
/// original would emit an empty `<Building>` if `GETOUTPUT` returned nothing;
/// the port skips such a branch (deviation 14).
pub fn create_tiers(
    index: &FactoryIndex,
    input_guid_1: &str,
    input_guid_2: &str,
    selection: &ChainSelection,
) -> TierBuildOutcome {
    let mut branches = Vec::new();
    let mut overflow = false;
    if index.outputs.contains_key(input_guid_1) || index.outputs.contains_key(input_guid_2) {
        for input in [input_guid_1, input_guid_2] {
            if !index.outputs.contains_key(input) {
                continue;
            }
            let Some(building) = get_output(index, input, selection) else {
                continue;
            };
            let mut tier2 = Vec::new();
            let mut tier2_emitted = false;
            if let Some(child_inputs) = index.inputs.get(&building) {
                let joined = child_inputs.join(";");
                let child = recurse_tiers(index, &joined, 2, selection);
                overflow |= child.overflow;
                if let Some(level) = child.level {
                    tier2_emitted = true;
                    for item in level.items {
                        let mut tier3 = Vec::new();
                        let mut tier3_emitted = false;
                        if let Some(children) = item.children {
                            tier3_emitted = true;
                            tier3 = children
                                .items
                                .into_iter()
                                .map(|child| child.building)
                                .collect();
                        }
                        tier2.push(Tier2Branch {
                            building: item.building,
                            tier3,
                            tier3_emitted,
                        });
                    }
                }
            }
            branches.push(Tier1Branch {
                building,
                tier2,
                tier2_emitted,
            });
        }
    }
    TierBuildOutcome {
        recipe: TierRecipe { branches },
        overflow,
    }
}

/// `CREATETIERDATA($OUTFILE = "", $LOCKED = 0)` (48597–48732).
///
/// Renders the tier recipe into the `<Tier1>` XML string. The original wrote
/// it line by line with `@LF`, with `TEXTFORID` comments before `<Building>`
/// for tiers 1/2 and after it for tier 3; this port keeps that layout.
/// Comments are sanitised (`--` → `- -`, trailing `-` → `- `) so a vendor
/// name cannot make the XML malformed (the original wrote them raw).
/// `$OUTFILE` (write to an open file handle) is the caller's concern; `$LOCKED`
/// is dead in the original.
pub fn create_tier_data(recipe: &TierRecipe, names: &NameMap) -> String {
    let mut out = String::new();
    let branches: Vec<&Tier1Branch> = recipe
        .branches
        .iter()
        .filter(|branch| !branch.building.trim().is_empty())
        .take(2)
        .collect();
    if branches.is_empty() {
        return out;
    }
    out.push_str("<Tier1>\n");
    for branch in branches {
        let building = branch.building.trim();
        out.push_str("<Item>\n");
        out.push_str(&format!(
            "<!-- {} -->\n",
            safe_comment(&text_for_id(names, building))
        ));
        out.push_str(&format!(
            "<Building>{}</Building>\n",
            xml_escape_text(building)
        ));
        let tier2_branches: Vec<&Tier2Branch> = branch
            .tier2
            .iter()
            .filter(|tier2| !tier2.building.trim().is_empty())
            .take(2)
            .collect();
        if branch.tier2_emitted || !tier2_branches.is_empty() {
            out.push_str("<Tier2>\n");
            for tier2 in tier2_branches {
                let building2 = tier2.building.trim();
                out.push_str("<Item>\n");
                out.push_str(&format!(
                    "<!-- {} -->\n",
                    safe_comment(&text_for_id(names, building2))
                ));
                out.push_str(&format!(
                    "<Building>{}</Building>\n",
                    xml_escape_text(building2)
                ));
                let tier3: Vec<&str> = tier2
                    .tier3
                    .iter()
                    .map(|value| value.trim())
                    .filter(|value| !value.is_empty())
                    .take(2)
                    .collect();
                if tier2.tier3_emitted || !tier3.is_empty() {
                    out.push_str("<Tier3>\n");
                    for building3 in tier3 {
                        out.push_str("<Item>\n");
                        out.push_str(&format!(
                            "<Building>{}</Building>\n",
                            xml_escape_text(building3)
                        ));
                        out.push_str(&format!(
                            "<!-- {} -->\n",
                            safe_comment(&text_for_id(names, building3))
                        ));
                        out.push_str("</Item>\n");
                    }
                    out.push_str("</Tier3>\n");
                }
                out.push_str("</Item>\n");
            }
            out.push_str("</Tier2>\n");
        }
        out.push_str("</Item>\n");
    }
    out.push_str("</Tier1>\n");
    out
}

// ---------------------------------------------------------------------------
// Factory model
// ---------------------------------------------------------------------------

/// Typed Factory/SlotFactory editor model (`LOADFACTORYXML_INTERNAL`
/// 50839–51047, `ZEROFACTORY` 50592–50633, `SAVEFACTORY7` 53413–53730).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FactoryModel {
    /// `Values/Standard/GUID` (read-only identity).
    pub guid: String,
    /// `Asset/Template` (default `FactoryBuilding7`).
    pub template: String,
    /// Raw `Values/Standard/Name` (deviation 3).
    pub name: Option<String>,
    /// Raw `Values/Standard/IconFilename`.
    pub icon_filename: Option<String>,
    /// Raw `Values/Standard/InfoDescription`; if absent the original
    /// allocated a free text GUID and displayed it (`ADDTEXT`). The caller
    /// allocates and sets it; the port never invents a GUID.
    pub info_description: Option<String>,
    /// Raw `Values/Standard/ID`; empty/`-` is absent.
    pub object_id: Option<String>,
    /// `Values/Building/AssociatedRegions`.
    pub regions: RegionSet,
    /// `Values/Building/TerrainType`.
    pub terrain: TerrainType,
    /// `$CADDDECAL` (derived on load as `terrain != Terrain`; deviation 5).
    pub show_decals_offshore: bool,
    /// `Values/Cost/Costs/Item` (all entries; deviation 1).
    pub costs: Vec<CostItem>,
    /// `Values/Maintenance/Maintenances/Item` (all entries).
    pub maintenance: Vec<MaintenanceItem>,
    /// `Values/Cost/InfluenceCostType`.
    pub influence_cost_type: Option<String>,
    /// `Values/Cost/InfluenceCostPoints`.
    pub influence_cost_points: Option<String>,
    /// `Values/Selection/ParticipantMessageArcheType`.
    pub participant_archetype: Option<String>,
    /// `Values/Slot/WorkArea` (`$CBWORKAREAS`, loaded for every factory;
    /// applied only for `SlotFactoryBuilding7*` templates — `CHECKSLOTOPTIONS`).
    pub work_area: Option<String>,
    /// `Values/FactoryBase/FactoryOutputs/Item` (all items; the original
    /// loaded only the first — deviation 2).
    pub outputs: Vec<FactoryItem>,
    /// `Values/FactoryBase/FactoryInputs/Item` (all items; the original
    /// stopped at the first item missing any of Product/Amount/StorageAmount
    /// — deviation 2).
    pub inputs: Vec<FactoryItem>,
    /// `Values/FactoryBase/CycleTime` (semantic default `"30"`).
    pub cycle_time: String,
    /// `Values/FactoryBase/IsMainFactory`.
    pub is_main_factory: bool,
    /// `Values/Factory7/NeededFertility`.
    pub needed_fertility: Option<String>,
    /// `Values/Object/Variations/Item/Filename` (cfg path).
    pub model_filename: Option<String>,
    /// `Values/Industrializable/MandatoryIndustrialization`.
    pub mandatory_industrialization: bool,
    /// `Values/Industrializable/BoostedByIndustrialization` (absent = true).
    pub boosted_by_industrialization: bool,
    /// `Values/Heated/RequiresHeat`.
    pub requires_heat: bool,
    /// `Values/LogisticNode/PathLayers` contains `Railway`.
    pub railway: bool,
    /// `Values/IncidentInfectable/*` factors.
    pub incident: IncidentFactors,
    /// `$CADDTOPRODUCTIVITYINCREASE` (`ISPRODBOOSTENABLED`).
    pub production_boost: bool,
    /// `Asset/ModTool/ModToolProductionChain` (`$CGUID` initial value,
    /// 50850–50853). Not written into the asset by `SAVEFACTORY7`; used for
    /// `OUTPUTPRODUCTIONCHAIN`.
    pub mod_tool_production_chain: Option<String>,
    /// Final `$CGUID` after the `LBUILDMENULIST` pass (last row's chain, else
    /// `ModToolProductionChain`, else `None` → caller allocates a free GUID,
    /// 51034–51036).
    pub production_chain_guid: Option<String>,
    /// `$ISOUNDGUID`; defaults to the asset GUID (50863–50864).
    pub sound_guid: Option<String>,
    /// `TEXTFORID($GUID)` (external).
    pub display_name: Option<String>,
    /// `MENUSUSING($GUID)` rows.
    pub build_menu: Vec<BuildMenuRow>,
    /// `CREATETIERS()` result computed from the loaded inputs and the
    /// production index (empty unless lookups supplied).
    pub tiers: TierRecipe,
    /// `GETEFFECTLISTS($GUID)`.
    pub effects: Vec<String>,
}

impl FactoryModel {
    /// `ZEROFACTORY` (50592–50633).
    pub fn zero() -> Self {
        Self {
            guid: String::new(),
            template: DEFAULT_FACTORY_TEMPLATE.to_owned(),
            name: None,
            icon_filename: None,
            info_description: None,
            object_id: None,
            regions: RegionSet::new(),
            terrain: TerrainType::Terrain,
            show_decals_offshore: false,
            costs: Vec::new(),
            maintenance: Vec::new(),
            influence_cost_type: None,
            influence_cost_points: None,
            participant_archetype: None,
            work_area: None,
            outputs: Vec::new(),
            inputs: Vec::new(),
            cycle_time: DEFAULT_CYCLE_TIME.to_owned(),
            is_main_factory: false,
            needed_fertility: None,
            model_filename: None,
            mandatory_industrialization: false,
            boosted_by_industrialization: false,
            requires_heat: false,
            railway: false,
            incident: IncidentFactors::zero(),
            production_boost: false,
            mod_tool_production_chain: None,
            production_chain_guid: None,
            sound_guid: None,
            display_name: None,
            build_menu: Vec::new(),
            tiers: TierRecipe::default(),
            effects: Vec::new(),
        }
    }

    /// `ZEROINGREDIENTS($START = 0, $END = 5)` (48518–48531) for a factory.
    pub fn zero_ingredients(&mut self, start: usize, end: usize) {
        zero_ingredients_common(
            &mut self.costs,
            &mut self.influence_cost_type,
            &mut self.influence_cost_points,
            start,
            end,
        );
    }

    /// `LOADFACTORYXML_INTERNAL` / `LOADFACTORYXML` (50800–51047) from the
    /// asset subtree, without external caches.
    pub fn load(doc: &Document, asset: NodeId) -> Result<Self, EditorError> {
        Self::load_with_lookups(doc, asset, &EditorLookups::empty())
    }

    /// Full `LOADFACTORYXML_INTERNAL` including external lookups
    /// (`MENUSUSING`, `GETPRODCHAIN`, `CREATETIERS` index, `TEXTFORID`,
    /// `ISPRODBOOSTENABLED`, `GETEFFECTLISTS`).
    pub fn load_with_lookups(
        doc: &Document,
        asset: NodeId,
        lookups: &EditorLookups<'_>,
    ) -> Result<Self, EditorError> {
        let (guid, template) = require_asset_context(doc, asset)?;
        let empty_names = NameMap::new();
        let names = lookups.names.unwrap_or(&empty_names);
        let (influence_cost_type, influence_cost_points) = load_influence_cost(doc, asset);
        let (mandatory_industrialization, boosted_by_industrialization) =
            load_industrializable(doc, asset);
        let terrain = load_terrain(doc, asset);
        let outputs = load_factory_items(doc, asset, "FactoryOutputs");
        let inputs = load_factory_items(doc, asset, "FactoryInputs");
        let work_area = path_text(doc, asset, &["Values", "Slot", "WorkArea"])
            .filter(|value| !value.is_empty());
        let mod_tool_production_chain =
            path_text(doc, asset, &["ModTool", "ModToolProductionChain"])
                .filter(|value| !value.is_empty());
        let (build_menu, chain_from_rows) = factory_build_menu_rows(
            &guid,
            lookups.menus_using,
            names,
            lookups.production_chain_for_menu,
        );
        let production_chain_guid = chain_from_rows.or_else(|| mod_tool_production_chain.clone());
        let tiers = match (lookups.factory_index, lookups.chain_selection) {
            (Some(index), Some(selection)) => {
                let input1 = inputs
                    .first()
                    .and_then(|item| item.product.clone())
                    .unwrap_or_default();
                let input2 = inputs
                    .get(1)
                    .and_then(|item| item.product.clone())
                    .unwrap_or_default();
                create_tiers(index, &input1, &input2, selection).recipe
            }
            _ => TierRecipe::default(),
        };
        let production_boost = lookups
            .workforce_menu
            .map(|menu| is_prod_boost_enabled_doc(menu, &guid))
            .unwrap_or(false);
        Ok(Self {
            guid: guid.clone(),
            template,
            name: path_text(doc, asset, &["Values", "Standard", "Name"]),
            icon_filename: path_text(doc, asset, &["Values", "Standard", "IconFilename"]),
            info_description: path_text(doc, asset, &["Values", "Standard", "InfoDescription"]),
            object_id: path_text(doc, asset, &["Values", "Standard", "ID"])
                .filter(|value| !value.is_empty()),
            regions: load_regions(
                doc,
                asset,
                &path_text(doc, asset, &["Template"]).unwrap_or_default(),
            ),
            terrain,
            show_decals_offshore: terrain != TerrainType::Terrain,
            costs: load_cost_items(doc, asset),
            maintenance: load_maintenance_items(doc, asset),
            influence_cost_type,
            influence_cost_points,
            participant_archetype: load_participant(doc, asset),
            work_area,
            outputs,
            inputs,
            cycle_time: path_text(doc, asset, &["Values", "FactoryBase", "CycleTime"])
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| DEFAULT_CYCLE_TIME.to_owned()),
            is_main_factory: path_text(doc, asset, &["Values", "FactoryBase", "IsMainFactory"])
                .map(|value| is_one(&value))
                .unwrap_or(false),
            needed_fertility: load_needed_fertility(doc, asset),
            model_filename: load_model_filename(doc, asset),
            mandatory_industrialization,
            boosted_by_industrialization,
            requires_heat: load_requires_heat(doc, asset),
            railway: load_railway(doc, asset),
            incident: IncidentFactors::load(doc, asset),
            production_boost,
            mod_tool_production_chain,
            production_chain_guid,
            sound_guid: Some(guid.clone()),
            display_name: lookups.names.map(|_| text_for_id(names, &guid)),
            build_menu,
            tiers,
            effects: lookups.effects.to_vec(),
        })
    }

    /// `CBWORKAREAS` combo index for [`FactoryModel::work_area`].
    pub fn work_area_combo_index(&self) -> Option<usize> {
        self.work_area.as_deref().and_then(work_area_index)
    }

    /// Whether `CHECKSLOTOPTIONS` enables the work-area combo for this
    /// template.
    pub fn work_area_enabled(&self) -> bool {
        check_slot_options(&self.template)
    }

    /// Display ingredient for a cost slot (same rule as
    /// [`FarmModel::cost_display_ingredient`]).
    pub fn cost_display_ingredient(&self, index: usize) -> Option<String> {
        self.costs
            .get(index)
            .and_then(|cost| resolve_cost_ingredient(cost, self.regions, index))
    }

    /// Edit one cost slot (see [`FarmModel::set_cost`]).
    pub fn set_cost(&mut self, index: usize, ingredient: Option<String>, amount: Option<String>) {
        let ingredient = ingredient
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let amount = amount
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if ingredient.is_none() && amount.is_none() {
            if index < self.costs.len() {
                self.costs.remove(index);
            }
            return;
        }
        while self.costs.len() <= index {
            self.costs.push(CostItem::default());
        }
        self.costs[index] = CostItem { ingredient, amount };
    }

    /// Edit a maintenance slot (see [`FarmModel::set_maintenance`]).
    pub fn set_maintenance(
        &mut self,
        index: usize,
        product: Option<String>,
        amount: Option<String>,
    ) {
        let product = product
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let amount = amount
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if product.is_none() && amount.is_none() {
            if index < self.maintenance.len() {
                self.maintenance.remove(index);
            }
            return;
        }
        while self.maintenance.len() <= index {
            self.maintenance.push(MaintenanceItem::default());
        }
        let entry = &mut self.maintenance[index];
        entry.product = product;
        if let Some(amount) = amount {
            entry.inactive_amount = Some(inactive_amount_for(&amount));
            entry.amount = Some(amount);
        } else {
            entry.amount = None;
            entry.inactive_amount = None;
        }
    }

    /// Set the terrain; choosing water/coast auto-ticks the decal checkbox
    /// (same rule as [`FarmModel::set_terrain_type`]).
    pub fn set_terrain_type(&mut self, terrain: TerrainType) {
        self.terrain = terrain;
        self.show_decals_offshore = terrain != TerrainType::Terrain;
    }

    /// `FIXMAINFACTORY(GUICtrlRead($IOUTPUTGUID), GUID)` suggestion.
    pub fn suggested_main_factory(
        &self,
        index: &FactoryIndex,
        handle_main_factory: bool,
    ) -> Option<bool> {
        let output = self
            .outputs
            .first()
            .and_then(|item| item.product.as_deref())
            .unwrap_or("");
        fix_main_factory(output, &self.guid, index, handle_main_factory)
    }

    /// `SAVEFACTORY7` (53413–53730) asset-DOM part. Returns the number of DOM
    /// edits (0 when nothing changed).
    pub fn apply(&self, doc: &mut Document, asset: NodeId) -> Result<usize, EditorError> {
        let (_guid, template) = require_asset_context(doc, asset)?;
        let loaded_regions = load_regions(doc, asset, &template);
        let loaded_terrain = load_terrain(doc, asset);
        let loaded_show_decals = loaded_terrain != TerrainType::Terrain;
        let mut changed = 0usize;
        changed += apply_standard_fields(
            doc,
            asset,
            &self.name,
            &self.icon_filename,
            &self.info_description,
            &self.object_id,
        )?;
        changed += apply_regions(doc, asset, &template, self.regions)?;
        changed += apply_terrain_and_decal(
            doc,
            asset,
            self.terrain,
            self.show_decals_offshore,
            self.regions,
            loaded_terrain,
            loaded_show_decals,
            loaded_regions,
        )?;
        changed += apply_costs(doc, asset, &self.costs)?;
        changed += apply_influence_cost(
            doc,
            asset,
            &self.influence_cost_type,
            &self.influence_cost_points,
        )?;
        changed += apply_model_filename(doc, asset, &self.model_filename)?;
        changed += apply_participant(doc, asset, &self.participant_archetype)?;
        changed += self.apply_slot(doc, asset, &template)?;
        changed += apply_needed_fertility(doc, asset, &self.needed_fertility)?;
        changed += apply_is_main_factory(doc, asset, self.is_main_factory)?;
        changed += apply_factory_items(doc, asset, "FactoryOutputs", &self.outputs)?;
        changed += apply_cycle_time(doc, asset, &self.cycle_time)?;
        changed += apply_factory_items(doc, asset, "FactoryInputs", &self.inputs)?;
        changed += apply_railway(doc, asset, self.railway)?;
        changed += apply_maintenance(doc, asset, &self.maintenance)?;
        changed += apply_industrializable(
            doc,
            asset,
            self.mandatory_industrialization,
            self.boosted_by_industrialization,
        )?;
        changed += apply_heated(doc, asset, self.requires_heat)?;
        changed += self.incident.apply(doc, asset)?;
        Ok(changed)
    }

    fn apply_slot(
        &self,
        doc: &mut Document,
        asset: NodeId,
        template: &str,
    ) -> Result<usize, EditorError> {
        // CHECKSLOTOPTIONS: only SlotFactoryBuilding7* templates write Slot.
        if !check_slot_options(template) {
            return Ok(0);
        }
        let current = [
            path_text(doc, asset, &["Values", "Slot", "SlotType"]).filter(|v| !v.is_empty()),
            path_text(doc, asset, &["Values", "Slot", "WorkArea"]).filter(|v| !v.is_empty()),
            path_text(doc, asset, &["Values", "Slot", "WorkAreaPathSnapDummy"])
                .filter(|v| !v.is_empty()),
            path_text(doc, asset, &["Values", "Slot", "WorkAreaSupportsLogistic"])
                .filter(|v| !v.is_empty()),
            path_text(doc, asset, &["Values", "Slot", "SnapsToSlot"]).filter(|v| !v.is_empty()),
        ];
        let target_work_area = self
            .work_area
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let index = match target_work_area {
            Some(work_area) => match work_area_index(work_area) {
                Some(index) => index,
                // Deviation 11: unknown WorkArea is preserved, not blanked.
                None => return Ok(0),
            },
            None => {
                if current[0].is_none()
                    && current[1].is_none()
                    && current[2].is_none()
                    && current[3].is_none()
                    && current[4].is_none()
                {
                    return Ok(0);
                }
                0
            }
        };
        let (want_tag, want_id): (Option<&str>, Option<&str>) = match index {
            0 | 9 => (None, None),
            other => (
                Some(WORK_AREA_TAGS[other]).filter(|value| !value.is_empty()),
                Some(WORK_AREA_IDS[other]).filter(|value| !value.is_empty()),
            ),
        };
        let (want_snap, want_logistic, want_snaps): (Option<&str>, Option<bool>, Option<bool>) =
            match index {
                9 => (Some("slot_station"), None, Some(true)),
                10 | 11 => (Some("slot_main"), Some(true), None),
                _ => (None, None, None),
            };
        let mut changed = 0usize;
        changed += patch_optional_text(doc, asset, &["Values", "Slot", "SlotType"], want_tag)?;
        changed += patch_optional_text(doc, asset, &["Values", "Slot", "WorkArea"], want_id)?;
        changed += patch_optional_text(
            doc,
            asset,
            &["Values", "Slot", "WorkAreaPathSnapDummy"],
            want_snap,
        )?;
        changed += patch_optional_bool(
            doc,
            asset,
            &["Values", "Slot", "WorkAreaSupportsLogistic"],
            want_logistic,
        )?;
        changed += patch_optional_bool(doc, asset, &["Values", "Slot", "SnapsToSlot"], want_snaps)?;
        Ok(changed)
    }
}

fn patch_optional_text(
    doc: &mut Document,
    asset: NodeId,
    path: &[&str],
    target: Option<&str>,
) -> Result<usize, EditorError> {
    let current = path_text(doc, asset, path).filter(|value| !value.is_empty());
    match (target, current.as_deref()) {
        (Some(value), current) if current != Some(value) => {
            set_path_value(doc, asset, path, Some(value))?;
            Ok(1)
        }
        (None, Some(_)) => {
            set_path_value(doc, asset, path, None)?;
            Ok(1)
        }
        _ => Ok(0),
    }
}

fn patch_optional_bool(
    doc: &mut Document,
    asset: NodeId,
    path: &[&str],
    target: Option<bool>,
) -> Result<usize, EditorError> {
    let current = path_text(doc, asset, path);
    let current_bool = current.as_deref().map(|value| value == "1");
    match target {
        Some(value) => {
            if current_bool == Some(value) {
                return Ok(0);
            }
            set_path_value(doc, asset, path, Some(if value { "1" } else { "0" }))?;
            Ok(1)
        }
        None => {
            if current.is_some() {
                set_path_value(doc, asset, path, None)?;
                Ok(1)
            } else {
                Ok(0)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Misc pure handlers: REFRESHTABRESIDENTS / PC_CHOOSE_DOUBLE / load wrappers
// ---------------------------------------------------------------------------

/// `REFRESHTABRESIDENTS` (53034–53042).
///
/// `$SUPPLY = GUICtrlRead($ISUPPLYAMOUNT)`, `$MAX = GUICtrlRead($IBASE)`,
/// `$GOODS = list-view item count`. When both parsed values are `> 0`, the
/// result list is `Round(100 * (GOODS * SUPPLY) / MAX)`; otherwise the
/// original leaves the control untouched (`None` here). The division is
/// guarded (no NaN/infinite/zero-division); `f64::round` rounds half away
/// from zero (deviation 15).
pub fn refresh_tab_residents(goods: i64, supply_amount: &str, base: &str) -> Option<i64> {
    let supply = autoit_int(supply_amount);
    let max = autoit_int(base);
    if supply > 0 && max > 0 {
        let percentage = (100.0 * (goods as f64) * (supply as f64) / (max as f64)).round();
        Some(percentage as i64)
    } else {
        None
    }
}

/// Result of the data part of `PC_CHOOSE_DOUBLE` (72273–72297).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PcChooseDouble {
    /// Candidate building GUIDs from the first `$ODICTOUTPUTS` value (producer
    /// list) that contains the clicked tier GUID and at least one compatible
    /// candidate, filtered by compatibility.
    pub candidates: Vec<String>,
    /// Lines the original wrote to `_tChooseOriginal/xml.List` and
    /// `_tChooseMODs/xml.List`: `"<guid> [<TEXTFORID>].xml"`.
    pub list_entries: Vec<String>,
    /// `$SPLIT[0] > 1`: the original opens the `#_tChoose` QuickLoad dialog
    /// when there is more than one candidate.
    pub needs_choice: bool,
}

/// `PC_CHOOSE_DOUBLE($NMSG)` data part (72273–72297): clicking a tier icon
/// resolves the clicked GUID (`$TID = GUICtrlRead($NMSG)`) against the
/// producer lists in `$ODICTOUTPUTS` and returns the candidate buildings.
///
/// Deviation 14: the original iterated `$ODICTOUTPUTS.Items` (producer lists),
/// used `StringInStr` substring matching and called `MODCHECKCOMPATIBILITY`
/// on the whole `;`-joined value; the port iterates producer lists in
/// deterministic key order, matches GUID tokens exactly and checks
/// compatibility per candidate. The QuickLoad dialog and icon/tooltip
/// updates are GUI-only.
pub fn pc_choose_double(
    index: &FactoryIndex,
    tier_guid: &str,
    compatible: impl Fn(&str) -> bool,
    names: &NameMap,
) -> PcChooseDouble {
    let tier_guid = tier_guid.trim();
    if tier_guid.is_empty() {
        return PcChooseDouble::default();
    }
    for producers in index.outputs.values() {
        let contains = producers.iter().any(|candidate| candidate == tier_guid);
        if !contains {
            continue;
        }
        let candidates: Vec<String> = producers
            .iter()
            .filter(|candidate| compatible(candidate))
            .cloned()
            .collect();
        if candidates.is_empty() {
            continue;
        }
        let list_entries = candidates
            .iter()
            .map(|guid| format!("{} [{}].xml", guid, text_for_id(names, guid)))
            .collect::<Vec<_>>();
        return PcChooseDouble {
            needs_choice: candidates.len() > 1,
            candidates,
            list_entries,
        };
    }
    PcChooseDouble::default()
}

/// `LOADFARMXML` (51257–51290) convenience: parse a per-asset wrapper XML
/// string (e.g. a split `<ModOps><ModOp><Asset>…` file) and load the first
/// `<Asset>`. File copy / ModTool metadata / GUI activation are external.
pub fn load_farm_xml(xml: &str) -> Result<FarmModel, EditorError> {
    let doc = Document::parse(xml)?;
    let asset = first_asset(&doc).ok_or(EditorError::MissingAsset)?;
    FarmModel::load(&doc, asset)
}

/// `LOADFACTORYXML` (50800–50838) convenience; see [`load_farm_xml`].
pub fn load_factory_xml(xml: &str) -> Result<FactoryModel, EditorError> {
    let doc = Document::parse(xml)?;
    let asset = first_asset(&doc).ok_or(EditorError::MissingAsset)?;
    FactoryModel::load(&doc, asset)
}

// ---------------------------------------------------------------------------
// Fertility editor
// ---------------------------------------------------------------------------

/// Checkbox state returned by `_ISCHECKED` (44871–44878): 0 unchecked,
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
/// 28 rows of `$FERTGUIDS`.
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

    /// Read one checkbox (`region` 0..4, `row` 0..28).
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

    /// Set by fertility GUID (returns `false` for unknown GUIDs).
    pub fn set_by_guid(
        &mut self,
        region: usize,
        fertility_guid: &str,
        state: FertilityCheck,
    ) -> bool {
        match fert_get_check_pos(fertility_guid) {
            Some(row) => {
                self.set(region, row, state);
                true
            }
            None => false,
        }
    }
}

/// `FERTGETCHECKPOS($ID)` (58140–58148): row index of a fertility GUID in
/// `$FERTGUIDS`, or `None` when it is not one of the 28 editable fertilities.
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
        if doc.attr(modop, "GUID").as_deref() != Some(field_guid) {
            continue;
        }
        if doc.attr(modop, "Type").as_deref() != Some("add") {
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
/// Deviation 13: fertility GUIDs that are not in the 28-row table (retail
/// region 5000001 also lists 6250/6251) are skipped before indexing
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

/// `FERTCREATEFARMFIXMOD` (58023–58030): create the empty
/// `000000 [FarmFix].xml` ModOps document.
pub fn fert_create_farm_fix_mod() -> Result<Document, EditorError> {
    Ok(Document::parse(
        "<?xml version=\"1.0\"?>\n<ModOps>\n</ModOps>",
    )?)
}

/// `FERTCLOSEFARMFIXMOD` (58031–58034): serialize the farm-fix document with
/// its closing `</ModOps>`. (The original appended the closing tag to an open
/// file handle; the DOM already owns the tag.)
pub fn fert_close_farm_fix_mod(doc: &Document) -> String {
    doc.to_string()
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
    // The original wrote the farm-fix file line by line; generate exactly
    // that layout, then parse it so it is a real DOM document.
    let mut xml = String::from("<?xml version=\"1.0\"?>\n<ModOps>\n");
    for row in 0..FERTILITY_ROWS {
        if region_strings[row].is_empty() || FERTILITY_FIELDS[row].is_empty() {
            continue;
        }
        let field = FERTILITY_FIELDS[row];
        let comment = text_for_id_cleaned(names, field, 2).replace(['\r', '\n'], " ");
        let bit = if irrigation[row] { "1" } else { "0" };
        xml.push_str(&format!("  <!-- {} -->\n", safe_comment(&comment)));
        xml.push_str(&format!(
            "  <ModOp GUID=\"{}\" Type=\"replace\" Path=\"//AssociatedRegions\">\n    <AssociatedRegions>{FARM_FIELD_REGIONS}</AssociatedRegions>\n  </ModOp>\n",
            xml_escape_text(field)
        ));
        xml.push_str(&format!(
            "  <ModOp GUID=\"{}\" Type=\"add\" Path=\"/Values\">\n    <ModuleIrrigation>\n    </ModuleIrrigation>\n  </ModOp>\n",
            xml_escape_text(field)
        ));
        xml.push_str(&format!(
            "  <ModOp GUID=\"{}\" Type=\"remove\" Path=\"/Values/ModuleIrrigation\">\n  </ModOp>\n",
            xml_escape_text(field)
        ));
        xml.push_str(&format!(
            "  <ModOp GUID=\"{}\" Type=\"add\" Path=\"/Values\">\n    <ModuleIrrigation>\n      <BoostedByIrrigation>{bit}</BoostedByIrrigation>\n      <RequiresIrrigation>{bit}</RequiresIrrigation>\n    </ModuleIrrigation>\n  </ModOp>\n",
            xml_escape_text(field)
        ));
    }
    xml.push_str("</ModOps>\n");
    let farm_fix = Document::parse(&xml)?;
    Ok(FertilitySaveOutcome {
        region_strings,
        irrigation,
        farm_fix,
        patched_regions,
    })
}

fn set_allowed_fertility(
    doc: &mut Document,
    fertility: &str,
    present: bool,
) -> Result<bool, EditorError> {
    let Some(container) = doc
        .descendants_named(doc.root(), "AllowedFertilities")
        .next()
    else {
        if present {
            return Err(EditorError::MissingAllowedFertilities);
        }
        return Ok(false);
    };
    let matching: Vec<NodeId> = doc
        .children_named(container, "Item")
        .filter(|item| {
            doc.child_text(*item, "Fertility")
                .map(|value| value.trim() == fertility)
                .unwrap_or(false)
        })
        .collect();
    if present {
        if !matching.is_empty() {
            return Ok(false);
        }
        let item = doc.new_element("Item")?;
        doc.append_child(container, item)?;
        let value = doc.new_element("Fertility")?;
        doc.set_text_content(value, fertility)?;
        doc.append_child(item, value)?;
        Ok(true)
    } else {
        if matching.is_empty() {
            return Ok(false);
        }
        for item in matching {
            doc.remove(item)?;
        }
        Ok(true)
    }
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
    /// Complete `000000 [FarmFix].xml` document built from the states.
    pub farm_fix: Document,
    /// Number of region documents found and patched.
    pub patched_regions: usize,
}

/// `FERTSAVE(ByRef $CFERTILITIES)` (58035–58139) data part.
///
/// Diffs the four region fertility-set documents in place
/// (`AllowedFertilities/Item/Fertility`, preserving order, comments and
/// unknown fertilities such as 6250/6251 — deviation 13) and builds the
/// farm-fix ModOps document (`Moderate;Colony01;Africa;Arctic` region
/// replacement plus `ModuleIrrigation` add/remove/add per field, 58096–58131).
///
/// Not performed here (GUI/packaging, as in the original): `GETUSERVALUE` mod
/// name, `CLEANSTRING`/`0fert_` prefix, `ASKOVERWRITE`, `PACKMOD`,
/// `CREATEMODTAG`, `ASKAUTOINSTALL`, `SHOWINFOMSG`, `CURSORWAIT`. The caller
/// writes the patched region docs and
/// [`fert_close_farm_fix_mod`]`(&outcome.farm_fix)` into the pack directory.
///
/// Deviation 13: absent region documents skip that tab exactly like the
/// original `ContinueLoop`; unknown fertility GUIDs are ignored; existing
/// allowed entries are never delete/re-appended, so an unchanged selection
/// leaves the region documents byte-identical.
pub fn fert_save(
    checks: &FertilityChecks,
    region_docs: &mut [Document],
    names: &NameMap,
) -> Result<FertilitySaveOutcome, EditorError> {
    build_farm_fix(checks, region_docs, names)
}

/// `FERTRESTORE` (58198–58201): replace the working `Fertility` directory
/// with the pristine `EditorFiles/Fertility` copy (`DirRemove` + `DirCopy`).
pub fn fert_restore(source_dir: &Path, work_dir: &Path) -> Result<(), EditorError> {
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
    copy_dir_recursive(source_dir, work_dir)
}

/// One entry of `FFILLFERTILITY`'s combo: the "no fertility" row plus the
/// `$FERTGUIDS`-independent list from `_lFertilityAll/xml.List`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FertilityChoice {
    /// `None` for the initial "no fertility" row.
    pub guid: Option<String>,
    /// `TEXTFORID` label.
    pub label: String,
}

/// `FFILLFERTILITY($CBFERTILITY)` (62779–62787): build the combo entries.
///
/// The original cleared the combo, added `$ODICTTRANS.Item("no_fertility")`
/// and appended `TEXTFORID(String(Int(line)))` for each line of
/// `EditorFiles/_lFertilityAll/xml.List` (case-insensitive path on Windows;
/// the shipped file is `xml.list`). Missing list files yield only the
/// "no fertility" row.
pub fn ff_fill_fertility(list_text: &str, names: &NameMap) -> Vec<FertilityChoice> {
    let mut choices = vec![FertilityChoice {
        guid: None,
        label: text_for_id(names, "no_fertility"),
    }];
    for id in parse_list_ids(list_text) {
        choices.push(FertilityChoice {
            label: text_for_id(names, &id),
            guid: Some(id),
        });
    }
    choices
}

/// `UPDATEFERTILITY` (62956–62961): combo selection index → `$IFERTILITYGUID`.
///
/// `list_text` is the content of `_lFertilityAll/xml.List`. Index 0 is the
/// "no fertility" row and yields `None`; index `i > 0` yields the `i`-th
/// listed GUID. Deviation 13: the original fed index 0 to the 1-based
/// `_FILEREADTOARRAY` result and returned the list length (`28`) as a GUID.
pub fn update_fertility(list_text: &str, selection: usize) -> Option<String> {
    if selection == 0 {
        return None;
    }
    parse_list_ids(list_text).get(selection - 1).cloned()
}

// ---------------------------------------------------------------------------
// Cross-document subtree copy, sound emitter
// ---------------------------------------------------------------------------

fn copy_node_between(
    dst: &mut Document,
    src: &Document,
    node: NodeId,
    dst_parent: NodeId,
) -> Result<Option<NodeId>, EditorError> {
    use modtool_core::asset_xml::NodeKind;
    match src.node_kind(node) {
        Some(NodeKind::Element) => {
            let name = src.name(node).unwrap_or("").to_owned();
            let new = dst.new_element(&name)?;
            for attr in src.attrs(node) {
                dst.set_attr(new, attr.name(), &attr.value())?;
            }
            dst.append_child(dst_parent, new)?;
            for child in src.children(node) {
                copy_node_between(dst, src, child, new)?;
            }
            Ok(Some(new))
        }
        Some(NodeKind::Text) => {
            let text = src.text_content(node).unwrap_or_default();
            let child = dst.append_text(dst_parent, &text)?;
            Ok(Some(child))
        }
        Some(NodeKind::CData) => {
            let text = src.text_content(node).unwrap_or_default();
            let child = dst.new_cdata(&text);
            dst.append_child(dst_parent, child)?;
            Ok(Some(child))
        }
        Some(NodeKind::Comment) => {
            let text = src.comment(node).unwrap_or("");
            let child = dst.new_comment(text)?;
            dst.append_child(dst_parent, child)?;
            Ok(Some(child))
        }
        // Declarations, processing instructions, recovered raw markup are
        // not part of a copied section.
        _ => Ok(None),
    }
}

/// `COPYSECTIONXML($ID, "\Asset\Values\SoundEmitter\", tmp, "<Maintenance>")`
/// (54296–54300 / 53669–53673): replace the target asset's `SoundEmitter`
/// subtree with the `Values/SoundEmitter` section of the selected asset
/// (`$ISOUNDGUID`). `source_asset_doc` is the per-asset wrapper/document of
/// the selected sound asset; its first `<Asset>` is used. When the selected
/// asset has no `SoundEmitter`, the target section is removed (the original
/// deletes it before copying). The copy is placed before `<Maintenance>` when
/// present, otherwise appended to `<Values>`, matching the original
/// "before tag" insertion point.
///
/// Returns the number of DOM edits (0 or 1).
pub fn copy_sound_emitter(
    doc: &mut Document,
    asset: NodeId,
    source_asset_doc: &Document,
) -> Result<usize, EditorError> {
    let source_asset = first_asset(source_asset_doc).ok_or(EditorError::MissingAsset)?;
    let source_sound = path_node(source_asset_doc, source_asset, &["Values", "SoundEmitter"]);
    let target_sound = path_node(doc, asset, &["Values", "SoundEmitter"]);
    let Some(source_sound) = source_sound else {
        if let Some(target_sound) = target_sound {
            doc.remove(target_sound)?;
            return Ok(1);
        }
        return Ok(0);
    };
    if let Some(target_sound) = target_sound {
        doc.remove(target_sound)?;
    }
    let new_sound = doc.new_element("SoundEmitter")?;
    for attr in source_asset_doc.attrs(source_sound) {
        doc.set_attr(new_sound, attr.name(), &attr.value())?;
    }
    for child in source_asset_doc.children(source_sound) {
        copy_node_between(doc, source_asset_doc, child, new_sound)?;
    }
    let values = ensure_path(doc, asset, &["Values"])?;
    if let Some(maintenance) = doc.child(values, "Maintenance") {
        doc.insert_before(values, maintenance, new_sound)?;
    } else {
        doc.append_child(values, new_sound)?;
    }
    Ok(1)
}

/// `XMLREADINCIDENTINFECTABLE` (50721–50799) as a standalone helper.
pub fn xml_read_incident_infectable(doc: &Document, asset: NodeId) -> IncidentFactors {
    IncidentFactors::load(doc, asset)
}

// ---------------------------------------------------------------------------
// Farm field cloning / module ModOps
// ---------------------------------------------------------------------------

/// One row of `CLONEFARMFIELD`'s `LFARMFIELDLIST` (57962–57977):
/// `TEXTFORID(id) | id` from `_tFarmfieldsAll/xml.List`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FarmFieldListEntry {
    /// Numeric farm-field GUID (`String(Int(line))`).
    pub id: String,
    /// `TEXTFORID($ID)`.
    pub name: String,
    /// Pipe-joined list-view row (`name|id`).
    pub list_view_text: String,
}

/// Parse `EditorFiles/_tFarmfieldsAll/xml.List` into the clone dialog's list
/// rows (57971–57977). The original also displayed the list in a modal GUI;
/// this is the data part.
pub fn farm_field_list_entries(list_text: &str, names: &NameMap) -> Vec<FarmFieldListEntry> {
    parse_list_ids(list_text)
        .into_iter()
        .map(|id| {
            let name = text_for_id(names, &id);
            FarmFieldListEntry {
                list_view_text: format!("{}|{}", name, id),
                name,
                id,
            }
        })
        .collect()
}

/// Mod folder name for a cloned farm field: `"field_" & CLEANSTRING($NAME)`
/// (57997–58001).
pub fn farm_field_clone_folder(user_name: &str) -> String {
    format!("field_{}", clean_string(user_name, 1))
}

/// Result of the `CLONEFARMFIELD` asset transform (the original's
/// `MODCLONE` + `_XMLREPLACE` patches, 57994–58018).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FarmFieldClone {
    /// New cloned per-asset wrapper XML (same encoding as the source).
    pub xml: Vec<u8>,
    /// GUID of the source farm field.
    pub old_guid: String,
    /// Newly allocated GUID written to `Standard/GUID`.
    pub new_guid: String,
    /// `field_<cleaned user name>` mod folder name.
    pub mod_folder: String,
    /// User-entered farm-field display name (not written into the asset XML;
    /// the original used it for the language files / dictionary).
    pub display_name: String,
}

/// `CLONEFARMFIELD($PARENT)` (57950–58022) data part: clone the selected
/// farm-field wrapper with `MODCLONE` (delegated to
/// [`modtool_mods::clone::clone_modops_bytes`], which implements 57907–57949:
/// new GUID, `addnextsibling`/130248 operation, `Locked/DefaultLockedState=0`,
/// `Standard/ID` removal, `Standard/GUID` rewrite, everything else
/// preserved), then apply the two editor-specific patches:
///
/// * `//Values/Building/AssociatedRegions` = `Moderate;Colony01;Africa;Arctic`;
/// * unless the current region string is exactly `Africa`,
///   `//Values/ModuleIrrigation/RequiresIrrigation` = `0`
///   (the original's `_XMLREPLACE` creates the node when `ModuleIrrigation`
///   is empty, as in retail 1010273).
///
/// The original dialog (`GETUSERVALUE`, list view), `PICKUPMODS`, icon/label
/// updates and success message are GUI/packaging. `new_guid` is allocated by
/// the caller (`GETFREEGUID`). An empty `user_name` or an invalid GUID is an
/// error; the original silently returned from the dialog on an empty name.
pub fn clone_farm_field_wrapper(
    source_wrapper: &[u8],
    new_guid: &str,
    user_name: &str,
    current_regions: RegionSet,
) -> Result<FarmFieldClone, EditorError> {
    let user_name = user_name.trim();
    if user_name.is_empty() {
        return Err(EditorError::Invalid(
            "farm field name must not be empty".to_owned(),
        ));
    }
    let guid =
        Guid::parse(new_guid.trim()).map_err(|_| EditorError::InvalidGuid(new_guid.to_owned()))?;
    let clone = clone_modops_bytes(source_wrapper, guid, &CloneOptions::default())?;
    let mut cloned_doc = Document::parse_bytes(&clone.xml)?;
    let asset = first_asset(&cloned_doc).ok_or(EditorError::MissingAsset)?;
    let building = ensure_path(&mut cloned_doc, asset, &["Values", "Building"])?;
    set_child_text(
        &mut cloned_doc,
        building,
        "AssociatedRegions",
        FARM_FIELD_REGIONS,
    )?;
    if current_regions.to_region_string() != "Africa" {
        let irrigation = ensure_path(&mut cloned_doc, asset, &["Values", "ModuleIrrigation"])?;
        set_child_text(&mut cloned_doc, irrigation, "RequiresIrrigation", "0")?;
    }
    Ok(FarmFieldClone {
        xml: cloned_doc.to_bytes(),
        old_guid: clone.old_guid.to_string(),
        new_guid: clone.new_guid.to_string(),
        mod_folder: farm_field_clone_folder(user_name),
        display_name: user_name.to_owned(),
    })
}

/// `SAVEFARM`'s farm-field module ModOps (54301–54331).
///
/// When the farm uses modules and `$IMODULEGUID` is a base-game field
/// (`< 1400000000`) the original appends, after the main asset ModOp:
///
/// * a `replace` ModOp on `/Values/Building/AssociatedRegions` setting
///   `Moderate;Colony01;Africa;Arctic`;
/// * unless `GETREGIONSTRING()` is exactly `Africa`, an empty
///   `add /Values <ModuleIrrigation/>` followed by a
///   `remove /Values/ModuleIrrigation` operation.
///
/// Returns `None` when modules are off, the GUID is empty (the original
/// emitted a ModOp with an empty GUID — fixed), or the GUID is a custom field
/// (`>= 1400000000`); for a custom field use
/// [`farm_field_asset_insert_modop`] with the cached wrapper document.
pub fn farm_field_module_modops(
    field_guid: &str,
    regions: RegionSet,
    has_modules: bool,
) -> Result<Option<Document>, EditorError> {
    if !has_modules {
        return Ok(None);
    }
    let field = field_guid.trim();
    if field.is_empty() {
        return Ok(None);
    }
    if autoit_int(field) >= BASE_GUID_LOWEST as i64 {
        return Ok(None);
    }
    let mut xml = String::from("<ModOps>\n");
    xml.push_str(&format!(
        "  <ModOp Type=\"replace\" GUID=\"{field}\" Path=\"/Values/Building/AssociatedRegions\">\n    <AssociatedRegions>{FARM_FIELD_REGIONS}</AssociatedRegions>\n  </ModOp>\n"
    ));
    if regions.to_region_string() != "Africa" {
        xml.push_str(&format!(
            "  <ModOp Type=\"add\" GUID=\"{field}\" Path=\"/Values\">\n    <ModuleIrrigation>\n    </ModuleIrrigation>\n  </ModOp>\n"
        ));
        xml.push_str(&format!(
            "  <ModOp Type=\"remove\" GUID=\"{field}\" Path=\"/Values/ModuleIrrigation\">\n  </ModOp>\n"
        ));
    }
    xml.push_str("</ModOps>\n");
    Ok(Some(Document::parse(&xml)?))
}

/// `SAVEFARM`'s custom farm-field insert (54322–54330):
/// `_XMLCREATECHILDWATTR("//ModOps", "ModOp", ["Type","GUID"], ["addNextSibling","502338"])`,
/// `COPYSECTIONXML($FIELDGUID, "\Asset\", tmp, "insert_here")`, then remove
/// the placeholder. Net result: a `ModOp Type="addNextSibling"
/// GUID="502338"` containing the field's `<Asset>` section. `source_wrapper`
/// is the cached per-asset wrapper document of the custom farm field.
pub fn farm_field_asset_insert_modop(source_wrapper: &Document) -> Result<Document, EditorError> {
    let source_asset = first_asset(source_wrapper).ok_or(EditorError::MissingAsset)?;
    let mut out = Document::parse(&format!(
        "<ModOps><ModOp Type=\"addNextSibling\" GUID=\"{FARM_FIELD_CLONE_ANCHOR}\"></ModOp></ModOps>"
    ))?;
    let root = out.root_element().ok_or(EditorError::MissingAsset)?;
    let modop = out.child(root, "ModOp").ok_or(EditorError::MissingAsset)?;
    copy_node_between(&mut out, source_wrapper, source_asset, modop)?;
    Ok(out)
}

// ---------------------------------------------------------------------------
// Shared region / product helpers: $ODICTREGIONS (GETREGION*),
// ZEROPRODUCT, XMLOUTPUTUPGRADES, GETMAXRES
// ---------------------------------------------------------------------------

/// `$ODICTREGIONS` (44356–44365, 44826–44832, 56310–56315): asset GUID →
/// `;`-joined region string (`AssociatedRegions` / `AssociatedRegion`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RegionDictionary {
    entries: BTreeMap<String, String>,
}

impl RegionDictionary {
    /// Empty dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// `regions.cache` loader (44356–44365): `GUID->REGIONS` lines.
    ///
    /// First entry for a key wins: the legacy `Dictionary.Add` errors on a
    /// duplicate key and the loop ignores the error. Lines without `->` are
    /// skipped; keys/values are trimmed.
    pub fn from_cache_text(text: &str) -> Self {
        let mut dictionary = Self::new();
        for line in text.lines() {
            let Some((key, value)) = line.split_once("->") else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            if key.is_empty() {
                continue;
            }
            dictionary
                .entries
                .entry(key.to_owned())
                .or_insert_with(|| value.to_owned());
        }
        dictionary
    }

    /// `DICTTOFILE($ODICTREGIONS, $REGIONSCACHE)` (61407): `GUID->REGIONS`
    /// lines. Keys are emitted in sorted order for determinism (AutoIt's
    /// `Scripting.Dictionary` order is unspecified).
    pub fn to_cache_text(&self) -> String {
        let mut out = String::new();
        for (key, value) in &self.entries {
            out.push_str(key);
            out.push_str("->");
            out.push_str(value);
            out.push('\n');
        }
        out
    }

    /// `DICTREPLACE($ODICTREGIONS, $ID, $REGIONS)` (44826–44832) and
    /// `UPDATEREGIONSDICT` (56310–56315): when `Int(id) > 0`, insert/replace
    /// the region string and return `true`; otherwise remove any existing
    /// entry (and never add a `0`/non-numeric key), returning `false`.
    pub fn set(&mut self, id: &str, regions: &str) -> bool {
        let key = id.trim();
        if key.is_empty() {
            return false;
        }
        if autoit_int(key) > 0 {
            self.entries
                .insert(key.to_owned(), regions.trim().to_owned());
            true
        } else {
            self.entries.remove(key);
            false
        }
    }

    /// Remove an entry (`$ODICTREGIONS.Remove`); returns the old value.
    pub fn remove(&mut self, id: &str) -> Option<String> {
        self.entries.remove(id.trim())
    }

    /// Raw dictionary value for `id` (`$ODICTREGIONS.Item`).
    pub fn get(&self, id: &str) -> Option<&str> {
        self.entries.get(id.trim()).map(String::as_str)
    }

    /// `$ODICTREGIONS.Exists($ID)`.
    pub fn contains(&self, id: &str) -> bool {
        self.entries.contains_key(id.trim())
    }

    /// Number of region entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no region entries exist.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entries in sorted key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// `GETREGION_INTERNAL($ID, $TRANSLATE = 1)` (47290–47305): raw value,
    /// or `;`-split parts translated with `GUI_TRANSLATE` and joined with
    /// `", "` when `translate` is true. Unknown ids return `""`.
    pub fn get_region_internal(
        &self,
        id: &str,
        translate: bool,
        gui: Option<&GuiTranslations>,
    ) -> String {
        let Some(raw) = self.get(id) else {
            return String::new();
        };
        if !translate {
            return raw.to_owned();
        }
        raw.split(';')
            .map(|part| gui_translate(gui, part))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Free-function form of [`RegionDictionary::get_region_internal`]
/// (`GETREGION_INTERNAL`, 47290–47305).
pub fn get_region_internal(
    regions: &RegionDictionary,
    id: &str,
    translate: bool,
    gui: Option<&GuiTranslations>,
) -> String {
    regions.get_region_internal(id, translate, gui)
}

fn wildcard_matches(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(prefix))
        })
        .collect();
    paths.sort();
    paths
}

fn choose_non_mod_wrapper(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    if let Some(original) = candidates.iter().find(|path| {
        path.file_name()
            .is_some_and(|name| !name.to_string_lossy().contains("_MOD].xml"))
    }) {
        return Some(original.clone());
    }
    candidates.into_iter().next()
}

/// `FILENAMEWILD($FNAME)` subset (48414–48444) used by [`get_region`]:
///
/// 1. search the input path's own directory for names starting with the input
///    file name (`$FNAME & "*"`), preferring a non-`_MOD].xml` wrapper;
/// 2. if none matches, repeat in `t_all_dir` with the input's file stem
///    (`@ScriptDir & "\EditorFiles\_tAll\" & $FILE & "*"`);
/// 3. when the selected file is missing or zero bytes, fall back to
///    `<t_all_dir>/<same file name>`;
/// 4. when `prefer_mods` is true (`$G_PREFER_MODS > 0`), prefer the
///    `…_MOD].xml` sibling when it exists.
///
/// Deviations: directory order is sorted (AutoIt used `FileFindFirstFile`
/// order); symlinks are listed as plain files (read-only resolution).
pub fn filename_wild(file: &str, t_all_dir: &Path, prefer_mods: bool) -> Option<PathBuf> {
    let raw = file.trim();
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    let raw_name = path.file_name()?.to_string_lossy().into_owned();
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut selected = choose_non_mod_wrapper(wildcard_matches(&parent, &raw_name));
    if selected.is_none() {
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw_name.clone());
        selected = choose_non_mod_wrapper(wildcard_matches(t_all_dir, &stem));
    }
    let mut result = selected?;
    let usable = fs::metadata(&result)
        .map(|metadata| metadata.is_file() && metadata.len() > 0)
        .unwrap_or(false);
    if !usable && let Some(name) = result.file_name() {
        let fallback = t_all_dir.join(name);
        if fallback.is_file() {
            result = fallback;
        }
    }
    if prefer_mods
        && let Some(name) = result.file_name().and_then(|name| name.to_str())
        && let Some(mod_name) = name
            .strip_suffix("].xml")
            .map(|stem| format!("{stem}_MOD].xml"))
    {
        let candidate = result.with_file_name(mod_name);
        if candidate.is_file() {
            result = candidate;
        }
    }
    Some(result)
}

/// `GETREGION($FILE, $TRANSLATE = 0)` (47265–47273) with the fixed lookup.
///
/// The numeric branch (`Int($FILE) > 0`) resolves `<t_all_dir>/<FILE>` via
/// [`filename_wild`]; any other value resolves `$FILE` itself. The legacy
/// passed the resolved wrapper path to `GETREGION_INTERNAL` even though
/// `$ODICTREGIONS` is keyed by asset GUID, so the lookup always missed. The
/// port tries the resolved path, the GUID parsed from the wrapper file name
/// (`<GUID> […]`), the leading integer of `$FILE` (numeric branch), and
/// `$FILE` itself; the first dictionary hit is formatted like
/// `GETREGION_INTERNAL` (`translate` = `$TRANSLATE`, default `0` in the
/// source; callers such as 72294 pass `1`).
pub fn get_region(
    regions: &RegionDictionary,
    file: &str,
    translate: bool,
    gui: Option<&GuiTranslations>,
    t_all_dir: &Path,
    prefer_mods: bool,
) -> String {
    let raw = file.trim();
    if raw.is_empty() {
        return String::new();
    }
    let numeric = autoit_int(raw) > 0;
    let resolved = if numeric {
        let pattern = t_all_dir.join(raw);
        filename_wild(&pattern.to_string_lossy(), t_all_dir, prefer_mods)
    } else {
        filename_wild(raw, t_all_dir, prefer_mods)
    };
    let mut candidates: Vec<String> = Vec::new();
    let mut push_unique = |value: String| {
        if !value.is_empty() && !candidates.iter().any(|existing| existing == &value) {
            candidates.push(value);
        }
    };
    if let Some(path) = &resolved {
        push_unique(path.to_string_lossy().into_owned());
        if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            let guid: String = name.chars().take_while(char::is_ascii_digit).collect();
            push_unique(guid);
        }
    }
    if numeric {
        let digits: String = raw
            .trim_start()
            .trim_start_matches(['+', '-'])
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        push_unique(digits);
    }
    push_unique(raw.to_owned());
    for key in candidates {
        if regions.contains(&key) {
            return regions.get_region_internal(&key, translate, gui);
        }
    }
    String::new()
}

/// `GETREGIONNUM()` (48245–48263): highest checked region index — `1`
/// Moderate, `2` Colony01, `3` Arctic, `4` Africa, `0` none.
///
/// The legacy assigned `$REGION = 1..4` (overwriting earlier values) after
/// dead `If StringLen($REGION) Then $REGION &= ";"` lines (mixing a numeric
/// and string value), so it never returned a `;`-joined list; the port keeps
/// only the observable highest-index result and drops the dead appends.
pub const fn get_region_num(regions: RegionSet) -> u8 {
    if regions.africa {
        4
    } else if regions.arctic {
        3
    } else if regions.colony01 {
        2
    } else if regions.moderate {
        1
    } else {
        0
    }
}

/// Default build-menu GUID chosen from `GETREGIONNUM()` at 67239–67249:
/// `1` → `"25000189"`, `2` → `"25000193"`, `3` → `"112790"`,
/// `4` → `"114553"`; `0` (no region checked) leaves `$CURRENTMENU` unchanged
/// (`None`).
pub const fn default_build_menu_guid_for_region(regions: RegionSet) -> Option<&'static str> {
    match get_region_num(regions) {
        1 => Some("25000189"),
        2 => Some("25000193"),
        3 => Some("112790"),
        4 => Some("114553"),
        _ => None,
    }
}

/// Number of expedition slots in the Product editor (`$BTEXP1..6`,
/// `$IEXPGUID1..6`, `$IEXP1..6`; 50371–50388).
pub const PRODUCT_EXPEDITION_SLOTS: usize = 6;
/// Number of `$PRODPOPVALUES` demand rows (`$PRODPOPVALUES[0..9]`;
/// 50389–50391).
pub const PRODUCT_PRODPOP_VALUES: usize = 10;

/// Pure field/control values reset by `ZEROPRODUCT()` (50370–50393), called
/// from `LOADPRODUCTXML` (50409) before loading a product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProductZeroDefaults {
    /// `$IDESC` (50374).
    pub description: String,
    /// `$INAME` (50375).
    pub name: String,
    /// `UPDATEGUIDLABEL("")` (50376).
    pub guid_label: String,
    /// `$ISTORAGELEVEL` (50377).
    pub storage_level: String,
    /// `$BTOBJID` (50378).
    pub object_id: String,
    /// `$CLOGRAIL` unchecked (50379).
    pub rail: bool,
    /// `$CLOGSTREET` unchecked (50380).
    pub street: bool,
    /// `$CLOGSTRATEGIC` unchecked (50381).
    pub strategic: bool,
    /// `$CISABSTRACT` unchecked (50382).
    pub abstract_good: bool,
    /// `$IEXPBASEMORALE` (50383).
    pub expedition_base_morale: String,
    /// `$BTEXP1..$BTEXP6` (50384–50388).
    pub expedition_buttons: [String; PRODUCT_EXPEDITION_SLOTS],
    /// `$IEXPGUID1..$IEXPGUID6` (50384–50388).
    pub expedition_guids: [String; PRODUCT_EXPEDITION_SLOTS],
    /// `$IEXP1..$IEXP6` (50384–50388).
    pub expedition_amounts: [String; PRODUCT_EXPEDITION_SLOTS],
    /// `$PRODPOPVALUES[0..9]` (50389–50391).
    pub demand_values: [String; PRODUCT_PRODPOP_VALUES],
    /// `$PRODPOP_LRESIDENTSLIST` rows after `_GUICTRLLISTVIEW_RESETCONTENT`
    /// (50392).
    pub demand_resident_rows: Vec<String>,
}

impl Default for ProductZeroDefaults {
    fn default() -> Self {
        Self {
            description: String::new(),
            name: String::new(),
            guid_label: String::new(),
            storage_level: String::new(),
            object_id: String::new(),
            rail: false,
            street: false,
            strategic: false,
            abstract_good: false,
            expedition_base_morale: String::new(),
            expedition_buttons: std::array::from_fn(|_| String::new()),
            expedition_guids: std::array::from_fn(|_| String::new()),
            expedition_amounts: std::array::from_fn(|_| String::new()),
            demand_values: std::array::from_fn(|_| String::new()),
            demand_resident_rows: Vec::new(),
        }
    }
}

/// `ZEROPRODUCT()` (50370–50393): pure reset values for the Product editor
/// controls (see [`ProductZeroDefaults`]). The native form must apply them to
/// the corresponding controls (`$IDESC`, `$INAME`, `UPDATEGUIDLABEL("")`,
/// `$ISTORAGELEVEL`, `$BTOBJID`, `$CLOGRAIL`, `$CLOGSTREET`,
/// `$CLOGSTRATEGIC`, `$CISABSTRACT`, `$IEXPBASEMORALE`, `$BTEXP1..6`,
/// `$IEXPGUID1..6`, `$IEXP1..6`, `$PRODPOPVALUES[0..9]` and the
/// `$PRODPOP_LRESIDENTSLIST` reset).
pub fn zero_product_defaults() -> ProductZeroDefaults {
    ProductZeroDefaults::default()
}

/// Result of `XMLOUTPUTUPGRADES($OUTFILE)` (59354–59357) for a non-zero
/// `$IWAREHOUSEUPGRADEGUID`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WarehouseUpgradeOutput {
    /// `$IWAREHOUSEUPGRADEGUID` read value (trimmed).
    pub guid: String,
    /// ModOps produced by the legacy function. Always empty: the recovered 5.5
    /// and 5.55 bodies contain only the zero-guard `Return`.
    pub modops: Vec<String>,
}

/// `XMLOUTPUTUPGRADES($OUTFILE)` (59354–59357): the legacy body reads
/// `$IWAREHOUSEUPGRADEGUID` into `$UGUID` and returns when `Int($UGUID) = 0`;
/// it contains no further statements (called from `SAVEPUBLIC`, 60987), so no
/// upgrade ModOps are ever written in 5.5 or 5.55. `None` when the GUID is
/// empty/non-numeric (`Int = 0`); otherwise `Some` with an empty `modops`
/// list. Callers writing the final ModOps file need no extra fragment.
pub fn xml_output_upgrades(warehouse_upgrade_guid: &str) -> Option<WarehouseUpgradeOutput> {
    let guid = warehouse_upgrade_guid.trim();
    if autoit_int(guid) == 0 {
        return None;
    }
    Some(WarehouseUpgradeOutput {
        guid: guid.to_owned(),
        modops: Vec::new(),
    })
}

/// `$FRESIDENTS` (39102): population file names below `<Temp>/Population/`
/// used by `GETMAXRES($POPNUM)`; index 0 = Farmer … 12 = Grand Hotel (trailing
/// empty slots of the 32-element AutoIt array omitted).
pub const RESIDENT_POPULATION_FILES: [&str; 13] = [
    "1010343 [Bauernhaus].xml",
    "1010344 [Arbeiterhaus].xml",
    "1010345 [Handwerkerhaus].xml",
    "1010346 [Ingenieurshaus].xml",
    "1010347 [Investorenhaus].xml",
    "114445 [Gelehrtenhaus].xml",
    "101254 [Jornalero-Haus].xml",
    "101255 [Obrero-Haus].xml",
    "112091 [Entdecker-Behausung].xml",
    "112652 [Techniker-Behausung].xml",
    "114436 [Hirtenhaus].xml",
    "114437 [Aeltestenhaus].xml",
    "601445 [Grand Hotel].xml",
];

fn first_resident_max(doc: &Document, modop: NodeId) -> Option<String> {
    doc.child(modop, "ResidentMax")
        .and_then(|node| doc.text_content(node))
        .map(|text| text.trim().to_owned())
}

/// `GETMAXRES($POPNUM)` XML part (62962–62970): text of the first
/// `//ModOp/ResidentMax` element parsed with AutoIt `Int()` semantics
/// (`0` when the document is invalid, the node is absent or the text is not
/// numeric — the legacy returned `0` when `_XMLGETVALUEFILE` did not return an
/// array, otherwise the raw string).
pub fn get_max_res_xml(xml: &str) -> i64 {
    let Ok(document) = Document::parse(xml) else {
        return 0;
    };
    let root = document.root();
    if document.name(root) == Some("ModOp")
        && let Some(text) = first_resident_max(&document, root)
    {
        return autoit_int(&text);
    }
    for modop in document.descendants_named(root, "ModOp") {
        if let Some(text) = first_resident_max(&document, modop) {
            return autoit_int(&text);
        }
    }
    0
}

/// `GETMAXRES($POPNUM)` file part (62962–62970): reads
/// `<population_dir>/<population_file>` (normally `<Temp>/Population/<file>`,
/// `$APPTEMP & "Population\" & $FRESIDENTS[$POPNUM]`) and returns
/// [`get_max_res_xml`]. Missing files, unreadable files and names that are
/// not one portable path component (traversal rejected) return `0`. Read-only.
pub fn get_max_res(population_dir: &Path, population_file: &str) -> i64 {
    let file = population_file.trim();
    if file.is_empty() {
        return 0;
    }
    let Ok(relative) = SafeRelativePath::parse(file) else {
        return 0;
    };
    if relative.components().len() != 1 {
        return 0;
    }
    let path = population_dir.join(file);
    let Ok(bytes) = fs::read(&path) else {
        return 0;
    };
    get_max_res_xml(&String::from_utf8_lossy(&bytes))
}

/// `GETMAXRES($POPNUM)` (62962–62970) with `$FRESIDENTS[$POPNUM]` (39102);
/// out-of-range indices return `0`.
pub fn get_max_res_for_population(population_dir: &Path, population_index: usize) -> i64 {
    RESIDENT_POPULATION_FILES
        .get(population_index)
        .map_or(0, |file| get_max_res(population_dir, file))
}
