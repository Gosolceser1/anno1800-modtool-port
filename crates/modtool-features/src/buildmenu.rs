//! AutoIt build-menu / production-chain backend port.
//!
//! This module is a direct port of the build-menu and production-chain
//! functions of the recovered AutoIt source
//! (`_research/autoit/AssetEditor.decoded.au3`, SHA-256 `0D2723C6…EF22F716`).
//! It contains only the backend, data, XML and file behaviour; native Win32
//! control creation, clicks, painting and modal event loops belong to the
//! GUI crate and are documented in the mapping table below instead of being
//! faked here.
//!
//! # What the original code does
//!
//! The original keeps two kinds of build-menu databases:
//!
//! * `EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml` — the merged
//!   collection of all `ConstructionCategory` menu assets.  Each menu is an
//!   `<Asset>` inside a `<ModOp>`.  [`load_menu_from_db`] reads the ordered
//!   `<Building>` GUIDs of one menu and drops entries without an icon, exactly
//!   like `LOADMENU`/`ME_LOADMENU`/`BMLOAD`.
//! * `EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml` — the untouched
//!   snapshot used as the base of `UPDATEBUILDMENUS`; the working copy is
//!   rebuilt from it plus every installed mod's menu ModOps.  At startup
//!   `_STARTUP` (43076) first copies `org/*.*` to `_lGlobalBuildMenu/` so the
//!   working database exists before the first update
//!   ([`refresh_global_build_menu_copy`]).
//!
//! Custom menus and production chains are stored as regular mods under the
//! Anno `mods` directory:
//!
//! * `mods/<sorter>0Menus/data/config/export/main/asset/assets.xml` plus
//!   `mods/<sorter>0Menus/data/config/gui/texts_*.xml` and the copied icons.
//! * `mods/<sorter>0Chains/...` for production chains.
//! * `EditorFiles/_lMenuMODs/<GUID> [<name>_MOD].xml` and
//!   `EditorFiles/_lProdChainMODs/...` are the per-asset wrappers that are
//!   copied to `EditorFiles/_tAll/` (the editor cache input).
//!
//! The `<sorter>` prefix is `_` while `G_MODTOOL_FIRST` is non-zero
//! (default) and empty otherwise ([`BuildMenuLayout::sorter_prefix`]).
//!
//! # Function map
//!
//! Backend functions ported in this module.  Line numbers refer to
//! `_research/autoit/AssetEditor.decoded.au3`.
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `_STARTUP` build-menu copy | 43076 | [`refresh_global_build_menu_copy`] |
//! | `GETPRODCHAIN` | 47548–47589 | [`production_chains_for_building`] |
//! | `MENUSUSING` | 47590–47623 | [`menus_using`] |
//! | `TEXTFORID` | 44854–44868 | [`NameTable::text_for_id`] |
//! | `ICONFORID` | 44885–44891 | [`IconTable::icon_for_id`], [`IconTable::contains`] |
//! | `FILENAMEFROMID`/`FILENAMEWILD` | 48385–48444 | [`AssetFiles::resolve`] |
//! | `GETVALUEXML` | 51657–51685 | `menu_buildings_of_asset` (private), [`production_chains_for_building`] |
//! | `ARRTOLV` | 52107–52122 | [`arr_to_lv`] |
//! | `DELCUSTOMMENU` | 52340–52362 | [`delete_custom_menu`], [`remove_empty_modops`] |
//! | `ISCUSTOMMENU` | 52363–52393 | [`is_custom_menu`] |
//! | `OUTPUTPRODUCTIONCHAIN` | 54442–54473 | [`output_production_chain`] |
//! | `OUTPUTPOOLLISTS` | 54474–54493 | [`output_pool_lists`] |
//! | `XML_OUTPUTPOOLLISTS` | 54494–54501 | dead no-op in the original; documented only |
//! | `FIXBUILDMENUS` | 54502–54532 | [`fix_build_menus`] |
//! | `OUTPUTBUILDMENU` | 54533–54612 | [`output_build_menu`] |
//! | `XMLPATCH` | 60209–60218 | replaced in-process by [`apply_menu_modops`] / [`update_build_menus`] |
//! | `BUILDMENUCOLUMNCORRECT` | 62947–62955 | [`BUILD_MENU_COLUMN_WIDTHS`] (GUI data) |
//! | `MODGETTEMPLATE` | 66930–66939 | [`AssetFiles::template`] |
//! | `LOADMENU` | 66902–66915 | [`load_menu_from_db`] |
//! | `ME_LOADMENU` | 66916–66929 | [`load_menu_from_db`] |
//! | `MENUSHOWSELECTED` | 67176–67198 | [`menu_show_selected`] |
//! | `UPDATEMENUPREVIEWFAST` | 67199–67201 | [`BuildMenuEditor::preview`] |
//! | `UPDATEMENUPREVIEW` | 67215–67414 | [`compose_menu_preview`], [`BuildMenuEditor`] |
//! | `ENABLEBUILDMENU` | 67415–67448 | GUI-only; see below |
//! | `UPDATEDECALOPTION` | 67449–67456 | [`decal_option_enabled`] (predicate only) |
//! | `CREATETEMPMENU` | 67457–67471 | [`update_build_menus`] + [`BuildMenuEditor::load_menu`] |
//! | `CHECKBUILDMENU` | 67523–67689 | [`BuildMenuEditor`], [`BuildMenuList`], [`check_custom_menu_command`] |
//! | `CBUILDMENUMODE` | 67594–67603 | [`BuildMenuEditor::set_insert_enabled`] |
//! | `BTREFRESHMENU` | 67606–67608 | [`update_build_menus`] then reload/preview |
//! | `BTADDBUILDMENU` | 67609–67638 | [`BuildMenuEditor::add_to_list`], [`BuildMenuList::add_row`] |
//! | `BTREMOVEALLBUILDMENU`/`BTREMOVEBUILDMENU` | 67645–67651 | [`BuildMenuList::clear`], [`BuildMenuList::remove_at`] |
//! | `PICMENUMODE`/`CMENUPOSITION` cycling | 67652–67677 | [`BuildMenuEditor::cycle_mode`] |
//! | `SHOWBUILDMENU` | 67784–67799 | GUI-only |
//! | `MERGEXML` | 67477–67503 | [`merge_modops_fragment`] |
//! | `CHECKCUSTOMMENU` | 71764–71795 | [`check_custom_menu_command`] |
//! | `UPDATEBUILDMENUS` | 74393–74476 | [`update_build_menus`], [`apply_menu_modops`] |
//! | `NEWMENUUPDATE` | 75206–75215 | GUI-only (icon repaint) |
//! | `NEWPRODCHAINUPDATE` | 75216–75266 | GUI-only (icon repaint); slot state in [`TierSlots`] |
//! | `NEWMENUBTN_DELETE` | 75267–75279 | [`new_menu_btn_delete`] |
//! | `NEWMENUBTN_INSERT` | 75280–75304 | [`new_menu_btn_insert`] |
//! | `NEWMENUBTN_MOVE` | 75305–75314 | [`new_menu_btn_move`] |
//! | `NEWMENUBTN_LOAD` | 75315–75340 | [`new_menu_btn_load`] |
//! | `GETPRODCHAINMODE` | 75341–75353 | [`get_prodchain_mode`] |
//! | `NEWPRODCHAIN_LOAD` | 75354–75427 | [`new_prodchain_load`] |
//! | `NEWPRODCHAINFILEXMLPART` | 75428–75530 | [`append_new_prodchain_xml_part`] |
//! | `NEWMENUWRITEFILEXMLPART` | 75531–75596 | [`append_new_menu_xml_part`] |
//! | `UNHOOKMENU` | 75597–75656 | [`unhook_menu`] |
//! | `MENUINUSE` | 75657–75665 | [`menu_in_use`] |
//! | `BTMENUKILL` | 75917–75925, 76407–76415 | [`remove_all_custom_assets`] |
//! | `BTMENUDEL` | 75941–75957, 76385–76406 | [`delete_custom_asset`] |
//! | `BTINSERT` | 76011–76039, 76468–76491 | [`insert_new_menu`], [`insert_new_prodchain`] |
//! | `CREATENEWMENU` | 75666–76042 | backend via [`new_menu_btn_delete`], [`new_menu_btn_insert`], [`new_menu_btn_move`], [`new_menu_btn_load`], [`new_menu_write_file`], [`insert_new_menu`], [`delete_custom_asset`], [`unhook_menu`]; dialog loop GUI-only |
//! | `PRODCHAINSWITCHMODE` | 76043–76110 | [`TierSlots::switch_mode`] (layout GUI-only) |
//! | `CREATENEWPRODCHAIN` | 76111–76494 | backend via [`new_prodchain_load`], [`new_prodchain_write_file`], [`insert_new_prodchain`], [`delete_custom_asset`], [`unhook_menu`]; dialog loop GUI-only |
//! | `NEWMENUWRITEFILE` | 76495–76517 | [`new_menu_write_file`] |
//! | `NEWPRODCHAINWRITEFILE` | 76518–76547 | [`new_prodchain_write_file`] |
//! | `NEWMENU_GETMODS` | 76548–76571 | [`new_menu_get_mods`] |
//! | `NEWPRODCHAINS_GETMODS` | 76644–76665 | [`new_prodchains_get_mods`] |
//! | `BMUPDATE` | 78156–78204 | [`bm_update`] |
//! | `BMLOAD` | 78205–78220 | [`bm_load`] |
//! | `BMUPDATELV` | 78221–78228 | [`arr_to_lv`] |
//! | `BMSCROLL` | 78229–78240 | [`bm_scroll`] |
//! | `CHECKLISTHIT` | 78241–78248 | GUI-only (list-view hit test) |
//! | `CREATEBUILDMENUGUI` | 78249–78546 | data via [`load_region_menu_categories`], [`bm_load`]; window GUI-only |
//! | `BMREFRESHLABEL` | 78547–78561 | [`bm_refresh_label_text`] |
//! | `ADDGUITEXT` | 53852–53874 | [`add_gui_text`] |
//! | `REMOVEGUITEXT` | 53838–53851 | [`remove_gui_text`] |
//! | `CLEANSTRING` | 44131–44168 | [`clean_string`] |
//! | `GETFREEGUID` (menu/chain use) | 57401–57410 | allocator callback on [`output_production_chain`] |
//!
//! # GUI-only remainder
//!
//! The following functions are pure GUI mechanics and are intentionally not
//! simulated; the data model they render lives in this module:
//!
//! * `CREATEMENUGUI` (62710–62778), `SHOWBUILDMENU` (67784–67799),
//!   `ENABLEBUILDMENU` (67415–67448), `NEWMENUUPDATE` (75206–75215),
//!   `NEWPRODCHAINUPDATE` (75216–75266), `CHECKLISTHIT` (78241–78248).
//! * `CREATEBUILDMENUGUI` (78249–78546): the 1000×500 window, the 18-button
//!   pager, region buttons, list views and the modal `While 1` event loop.
//!   The pager state is [`bm_update`]/[`bm_scroll`]/[`bm_load`], the region
//!   lists are [`load_region_menu_categories`], and the insert label is
//!   [`bm_refresh_label_text`].
//! * `CREATENEWMENU` (75666–76042) and `CREATENEWPRODCHAIN` (76111–76494):
//!   the modal dialogs (`GUICreate`, 36 tile buttons, file dialogs for the
//!   icon, `GETUSERVALUE` mod-name prompts, `QUICKLOAD`, `WATCHDOG` export,
//!   `SHOWINFOMSG`).  Every data mutation they perform is exposed here:
//!   slot editing ([`new_menu_btn_insert`], [`new_menu_btn_delete`],
//!   [`new_menu_btn_move`], [`new_menu_btn_load`]), saving
//!   ([`new_menu_write_file`], [`new_prodchain_write_file`]), inserting into a
//!   host menu ([`insert_new_menu`], [`insert_new_prodchain`]), deleting
//!   ([`delete_custom_asset`]) and unhooking ([`unhook_menu`]).
//! * `CHECKBUILDMENU` (67523–67689): the mouse/keyboard event router.  The
//!   pure sub-actions are modelled by [`BuildMenuEditor`], [`BuildMenuList`],
//!   [`check_custom_menu_command`] and [`BuildMenuEditor::cycle_mode`].
//! * `CHECKCUSTOMMENU` (71764–71795): the context-menu command is turned into
//!   a [`CustomMenuPlan`] (dialog intent) or a real
//!   [`delete_custom_menu`] call; an actual menu/chain creation is performed
//!   by the GUI plus the writer functions listed above.
//! * `XML_OUTPUTPOOLLISTS` (54494–54501): the original only re-opens the
//!   current XML file twice and writes nothing; it is a dead no-op.
//! * `MENUSHOWSELECTED`, `UPDATEMENUPREVIEW`, `UPDATEMENUPREVIEWFAST`,
//!   `BMREFRESHLABEL` have a pure data part implemented here; their
//!   bitmap/tooltip/state writes are GUI-only.
//!
//! # Deliberate fixes (AutoIt defects not carried over)
//!
//! Per the project rule, known defects of the recovered source are corrected
//! and the deviations are documented instead of reproducing broken output:
//!
//! 1. **`GETPRODCHAIN`/`MENUSUSING`** (47548–47623) scanned raw lines and
//!    relied on `<ProductionChain>`/`<Building>` being on consecutive lines.
//!    The port uses the tolerant DOM: the output building is the first
//!    `<Building>` below `<ProductionChain>`, and menu usage is a real text
//!    comparison.  Broken/unreadable files are skipped rather than producing
//!    phantom matches.
//! 2. **`OUTPUTBUILDMENU`** (54533–54612) overwrote its `$GUID` parameter with
//!    `$CHAINGUID` for original menus, silently reusing the chain GUID for
//!    every following row.  The port resolves the effective GUID per row
//!    (original menu + chain ⇒ chain GUID; otherwise the object GUID) and
//!    never mutates the caller's object.
//! 3. **`UNHOOKMENU`** (75597–75656) deleted at most one ModOp per GUID and
//!    only when the *first* `Item/Building` matched.  The port removes every
//!    matching ModOp (optionally restricted to one host menu) and detects
//!    references through all `Item/Building` children.
//! 4. **`UPDATEBUILDMENUS`** (74393–74476) delegated patching to the external
//!    `xmltest.exe` and to `SPLITMOD`, and only trimmed trailing garbage when
//!    at least two lines followed `</ModOps>`.  The port ships an in-process
//!    menu-focused ModOp patcher ([`apply_menu_modops`]) and always removes
//!    text after the closing tag.  Full `xmltest` XPath/merge semantics are
//!    not claimed (see "Gaps").
//! 5. **`NEWMENUWRITEFILE`/`NEWPRODCHAINWRITEFILE`** (76495–76547) and
//!    `NEWMENU_GETMODS`/`NEWPRODCHAINS_GETMODS` (76548–76665) paired
//!    `//Asset/Template` and `//Asset/Values/Standard/GUID` by list index,
//!    returning nothing when a file contained an asset without one of them.
//!    The port inspects every `<Asset>` individually.
//! 6. **`NEWMENUBTN_LOAD`** (75315–75340) wrote past the end of its button
//!    array when a menu had more entries than `NUMENTRIES`.  The port clamps
//!    to the slot count and reports the truncation.
//! 7. **`NEWPRODCHAINFILEXMLPART`** (75428–75530) emitted `<Tier1>` before
//!    `<Building>` and the chain-length selector ignored the mode in one
//!    branch.  The port emits `<Building>` first, then `<Tier1>`, matching the
//!    real chain assets and templates, and derives tier counts strictly from
//!    [`ChainMode`].
//! 8. **`OUTPUTPRODUCTIONCHAIN`** (54442–54473) chose the replace/add template
//!    *before* allocating a fresh chain GUID when object and chain GUID were
//!    equal, producing a `Replace` ModOp for a brand-new GUID.  The port
//!    allocates first, then selects the template from the final GUID.
//! 9. **`NEWMENUWRITEFILE`/`NEWPRODCHAINWRITEFILE`** built file names with the
//!    unbounded user name and no traversal guard.  The port uses
//!    [`clean_string`], a non-empty fallback and explicit path joins under the
//!    configured layout roots; the icon destination is validated as a safe
//!    relative path.
//! 10. **`NEWMENU_GETMODS`/`NEWPRODCHAINS_GETMODS`** took `//Asset/Template`
//!     and `//Asset/Values/Standard/GUID` as two independent flat lists and
//!     returned nothing when their lengths differed; they also used a raw
//!     `String(Int(id))` comparison.  The port pairs template and GUID on each
//!     `<Asset>`, compares trimmed decimal GUIDs and reads the current
//!     aggregate file each call.
//! 11. **`ADDGUITEXT`** (53852–53874) silently skipped a language file whose
//!     existing document had no `<ModOp>`; the port creates the
//!     `/TextExport/Texts` ModOp when missing.
//! 12. **Menu preview bookkeeping** (`MENUSHOWSELECTED` 67176–67198,
//!     `UPDATEMENUPREVIEW` 67215–67414): the original combined an absolute
//!     and a page-relative `LASTBUTTONPRESSED`, could point the marker past
//!     the 15 visible slots, and dropped the trailing item when inserting on
//!     a partially filled page.  [`BuildMenuEditor`] keeps an absolute
//!     1-based selection and composes the page from the real item list.
//! 13. **`BMSCROLL`** (78229–78240) did not repaint when the offset was
//!     clamped and could compute a negative offset; [`bm_scroll`] clamps to
//!     `0..=total.saturating_sub(BM_BUTTONS - 1)` and reports the new offset.
//! 14. **`UPDATEBUILDMENUS`** returned without a report when the mods root
//!     could not be listed and showed a blocking "This takes a long time"
//!     prompt after 5 seconds (`YESNO`, 74453–74461).  The port records the
//!     problem in [`UpdateBuildMenusReport::warnings`], continues with the
//!     remaining mods and never blocks.  Unreadable individual mods are
//!     likewise skipped with a warning instead of aborting the update.
//! 15. **Formatting**: `BEAUTIFYXML.exe` is not invoked.  XML written by this
//!     module is serialized through the tolerant DOM: untouched nodes keep
//!     their original text, newly generated nodes are compact, and files
//!     created from scratch are single-line `<ModOps>` documents.  This is a
//!     formatting difference only; all files parse as the same XML.
//! 16. **File lookup** (`FILENAMEWILD`/`FILENAMEFROMID`) used the process
//!     working directory and arbitrary `FileFindFirstFile` order.  The port
//!     searches explicit directories from [`BuildMenuLayout`] in sorted order
//!     and prefers `_MOD].xml` wrappers only when configured.
//! 17. **`NEWMENUBTN_INSERT`** (75280–75304) wrote the new item at `POS - 1`
//!     after incrementing `POS`, overwriting the last non-empty tile when the
//!     target slot was empty.  [`new_menu_btn_insert`] inserts *before* an
//!     occupied target tile and appends after the last occupied tile when the
//!     target is empty, keeping `NEWMENUBTN_MOVE`'s drag/drop contract.
//! 18. **`FIXBUILDMENUS`** (54502–54532) aborted the whole run when the first
//!     target mod lacked `assets.xml`, matched raw `GUID="…"` text lines, and
//!     prepended `SORTER()` to folder names that already carried the sorter
//!     prefix when exported by `CREATEMOD` (`$GGTARGET & "\" & SORTER() &
//!     $FARR[$T]`, 54516).  [`fix_build_menus`] reads the folders listed
//!     directly under `new_mods`, parses each mod, skips unreadable mods with
//!     a counter, and collects `<ModOp>` elements whose `GUID` attribute or
//!     embedded asset GUID is a known menu GUID.
//! 19. **`UPDATEBUILDMENUS` filters**: the original handed the entire mod
//!     `assets.xml` to `xmltest`.  The port applies only menu-relevant
//!     operations (a `ConstructionCategory` path, a menu asset GUID, the
//!     `112790` anchor, or a `ConstructionCategory`/`ProductionChain`
//!     template) and population-relevant operations (`PopulationInputs`
//!     paths, `PopulationLevel7` assets, or existing population asset GUIDs),
//!     so unrelated product/trigger operations do not inflate the report.
//! 20. **`BTMENUKILL`** (75917–75925 / 76407–76415) deleted the whole custom
//!     mod folder without checking the path.  [`remove_all_custom_assets`]
//!     deletes exactly `mods/<sorter>0Menus` or `mods/<sorter>0Chains` below
//!     the configured [`BuildMenuLayout::mods_root`] and refuses any other
//!     path; callers must pass the user's confirmation (the `YESNO` prompt is
//!     GUI-only).
//! 21. **Startup build-menu refresh** (`_STARTUP`, 43076):
//!     `FileCopy($APPSOURCE & "_lGlobalBuildMenu\org\*.*",
//!     $APPSOURCE & "_lGlobalBuildMenu\*.*", 1)` was silent about a missing
//!     snapshot. [`refresh_global_build_menu_copy`] copies only regular files
//!     from `org/` (no recursion, bytes preserved, sorted) below the explicit
//!     [`BuildMenuLayout`] root and returns `Ok(None)` when the `org`
//!     directory or its `000000 BuildMenus.xml` is absent. `UPDATEBUILDMENUS`
//!     line 74398 is already covered by [`update_build_menus`]'s full-rebuild
//!     copy of `org/000000 BuildMenus.xml`.
//!
//! # Gaps
//!
//! * **Special menu families**: the source functions in this area do not
//!   special-case farming, factory, consumable or other menu families.  Every
//!   menu is a `ConstructionCategory` asset and every entry is a `Building`
//!   GUID; the `_lMenuConsumable`, `_lMenuGoods`, `_lMenuResidents`,
//!   `_lMenuTown` lists only feed the GUI menu chooser (`QUICKLOAD`, 67679 /
//!   78533).  Any menu ID and any ordered `BuildingList` is handled uniformly
//!   here (including farming/factory menus, which simply contain the relevant
//!   production-chain/building GUIDs).
//! * `xmltest.exe` is a native libxml2 helper.  [`apply_menu_modops`] covers
//!   the operation subset that build-menu updates use (`replace`,
//!   `addNextSibling`, `addPrevSibling`, `add`, `remove`, exact-GUID asset
//!   lookup and the `Item[Building=… or (position()=… and (not(…)))]`
//!   predicate).  `merge`, variables, `Include`, `Condition` and general XPath
//!   are not implemented; those operations are reported as skipped.
//! * Trigger generation is owned by the trigger backend (`OUTPUTTRIGGERS`,
//!   54791–54812, `triggers.rs`).  [`new_prodchain_write_file`] accepts an
//!   optional trigger ModOps fragment and merges it into the aggregate
//!   `<sorter>0Chains` file exactly where `MERGEXML` did.  With `None` no
//!   trigger operations are invented.
//! * The export dialogs' mod-folder creation (`BTMENUSAVE` 75891–75916 /
//!   76358–76384: `WATCHDOG`, `modtool.tag`, `DirCopy`, `GETUSERVALUE` mod
//!   name prompt) is mod-export orchestration outside this module.  The saved
//!   custom-menu/chain data itself is written by [`new_menu_write_file`] /
//!   [`new_prodchain_write_file`].
//! * `SPLITMOD`/`SPLITMODS` (74315–74392) were only used as a fallback when
//!   `XMLPATCH` failed; the in-process patcher applies per-ModOp instead, so
//!   the temporary `Temp/splitmods` files are not produced.
//! * The context menus themselves (`M_BM_*` menu creation and click routing)
//!   and the `IBUILDMENUGUID`/`MENUARR`/list-view selection state are GUI
//!   responsibilities; [`check_custom_menu_command`] consumes the chosen
//!   command plus the selected object and returns either a data change or a
//!   [`CustomMenuPlan`] for the modal dialog.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Component, Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use serde::Serialize;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Constants (AutoIt globals)
// ---------------------------------------------------------------------------

/// `$G_BASEGUIDLOWEST`: first GUID treated as a mod-created object.
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;
/// `$G_BASEGUID`: default base for `GETFREEGUID` (same as the lowest value).
pub const BASE_GUID: u32 = 1_400_000_000;
/// Number of preview buttons in the build-menu editor (`$MENUARR[1..15]`).
pub const BUILD_MENU_BUTTONS: usize = 15;
/// Number of buttons in the stand-alone "Construction Menu" pager (`$BMBUTTONS[0] = 18`).
pub const BM_BUTTONS: usize = 18;
/// Number of tiles in the new-menu/new-chain editors (`$NUMENTRIES = 36`).
pub const MENU_EDITOR_ENTRIES: usize = 36;
/// Default menu shown by `CREATEBUILDMENUGUI` (`$BMMENU = BMLOAD("500945")`).
pub const DEFAULT_BUILD_MENU_ID: &str = "500945";
/// Construction menu asset read by `CREATEBUILDMENUGUI` (`FILENAMEFROMID("25000035")`).
pub const CONSTRUCTION_MENU_ID: &str = "25000035";
/// Anchor GUID used by `NEWMENU*`/`NEWPRODCHAIN*` for new assets (`Type="addnextsibling"`).
pub const NEW_ASSET_ANCHOR_GUID: &str = "112790";
/// Asset wrapper path inside a mod (`$G_ASSETXML`).
pub const ASSET_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";
/// Working merged build-menu database (`$APPSOURCE & "_lGlobalBuildMenu\000000 BuildMenus.xml"`).
pub const BUILD_MENU_RELATIVE_PATH: &str = "_lGlobalBuildMenu/000000 BuildMenus.xml";
/// Original build-menu snapshot copied by `UPDATEBUILDMENUS`.
pub const BUILD_MENU_ORIGINAL_RELATIVE_PATH: &str = "_lGlobalBuildMenu/org/000000 BuildMenus.xml";
/// Population demand database (`$APPSOURCE & "Population\000000 [Demands].xml"`).
pub const DEMANDS_RELATIVE_PATH: &str = "Population/000000 [Demands].xml";
/// `$G_LANGUAGE_TEXTFILES`: language files written by `ADDGUITEXT`/`REMOVEGUITEXT`.
pub const TEXT_FILES: [&str; 11] = [
    "texts_english.xml",
    "texts_german.xml",
    "texts_french.xml",
    "texts_italian.xml",
    "texts_chinese.xml",
    "texts_japanese.xml",
    "texts_korean.xml",
    "texts_polish.xml",
    "texts_russian.xml",
    "texts_spanish.xml",
    "texts_taiwanese.xml",
];
/// Column widths configured by `BUILDMENUCOLUMNCORRECT` (62947–62955) for
/// the `LBUILDMENULIST` list view (`Menu|Pos.|Obj.| | | `).
pub const BUILD_MENU_COLUMN_WIDTHS: [u32; 7] = [120, 62, 132, 84, 70, 0, 80];
/// Folder name suffix of a custom-menu mod (`SORTER() & "0Menus"`).
pub const MENU_MOD_FOLDER: &str = "0Menus";
/// Folder name suffix of a custom-chain mod (`SORTER() & "0Chains"`).
pub const CHAIN_MOD_FOLDER: &str = "0Chains";

/// `N_UPDATE_BUILDMENU` (AutoIt message id signalled by `DELCUSTOMMENU`).
pub const N_UPDATE_BUILDMENU: i64 = -6554;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Structured errors for build-menu and production-chain operations.
#[derive(Debug, Error)]
pub enum BuildMenuError {
    /// A file could not be read or written.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path involved.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// A file could not be parsed as XML (DTD/entity refusal or encoding error).
    #[error("XML error in {path}: {source}")]
    Xml {
        /// Path involved.
        path: PathBuf,
        /// Underlying tolerant-DOM parse error.
        #[source]
        source: XmlError,
    },
    /// A DOM edit failed.
    #[error("XML DOM operation failed: {0}")]
    Dom(#[from] XmlError),
    /// An input value is invalid (empty GUID, unsafe identifier, bad layout, ...).
    #[error("invalid input: {0}")]
    Invalid(String),
    /// A required input file or directory does not exist.
    #[error("missing required input: {0}")]
    Missing(String),
}

fn io_error(path: &Path, source: std::io::Error) -> BuildMenuError {
    BuildMenuError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn xml_error(path: &Path, source: XmlError) -> BuildMenuError {
    BuildMenuError::Xml {
        path: path.to_path_buf(),
        source,
    }
}

// ---------------------------------------------------------------------------
// Layout and configuration
// ---------------------------------------------------------------------------

/// Kind of custom asset stored in the `0Menus` / `0Chains` mods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum CustomAssetKind {
    /// A `ConstructionCategory` build menu (`0Menus`, `_lMenuMODs`).
    Menu,
    /// A `ProductionChain` (`0Chains`, `_lProdChainMODs`).
    Chain,
}

impl CustomAssetKind {
    /// Literal folder suffix (`0Menus` / `0Chains`), also used in list rows.
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Menu => MENU_MOD_FOLDER,
            Self::Chain => CHAIN_MOD_FOLDER,
        }
    }

    /// Folder below `EditorFiles` holding per-asset wrappers (`_lMenuMODs` / `_lProdChainMODs`).
    pub const fn per_asset_folder(self) -> &'static str {
        match self {
            Self::Menu => "_lMenuMODs",
            Self::Chain => "_lProdChainMODs",
        }
    }

    /// Default `MODGETTEMPLATE` filter used by `NEWMENU_GETMODS` / `NEWPRODCHAINS_GETMODS`.
    pub const fn template_filter(self) -> &'static str {
        match self {
            Self::Menu => "ConstructionCategory",
            Self::Chain => "ProductionChain",
        }
    }

    /// The two custom-asset kinds in the order the original checks them
    /// (`0Chains` first in `ISCUSTOMMENU`, `0Menus` first in `DELCUSTOMMENU`).
    pub const ALL: [Self; 2] = [Self::Menu, Self::Chain];
}

/// Explicit filesystem roots and switches used by the build-menu backend.
///
/// The AutoIt code uses process-global paths (`@ScriptDir`, `$GGANNOPATH`,
/// `$GGTARGET`, `$G_MODTOOL_FIRST`) and the current working directory.  The
/// Rust port takes every path from this struct; nothing here consults the
/// current directory or a hard-coded drive.
///
/// `app_dir` is the ModTool directory (`@ScriptDir`: the folder containing
/// `EditorFiles`, `Temp`, `res`, `new_mods`).  `mods_root` is the Anno
/// `mods` directory (`$GGANNOPATH & "\mods"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildMenuLayout {
    /// ModTool root (`@ScriptDir`).
    pub app_dir: PathBuf,
    /// Anno `mods` directory (may be a test directory; never created implicitly
    /// except by functions that write custom menus, which create the needed
    /// subdirectories under it).
    pub mods_root: PathBuf,
    /// `SORTER()`: `"_"` when `$G_MODTOOL_FIRST` is non-zero (default), else `""`.
    pub sorter_prefix: String,
    /// `$G_BASEGUIDLOWEST` (default [`BASE_GUID_LOWEST`]).
    pub base_guid_lowest: u32,
    /// `$G_LANGUAGE_TEXTFILES` (default [`TEXT_FILES`]).
    pub text_files: Vec<String>,
}

impl BuildMenuLayout {
    /// Create a layout with the default sorter (`"_"`), base GUID and text files.
    pub fn new(app_dir: impl Into<PathBuf>, mods_root: impl Into<PathBuf>) -> Self {
        Self {
            app_dir: app_dir.into(),
            mods_root: mods_root.into(),
            sorter_prefix: "_".to_owned(),
            base_guid_lowest: BASE_GUID_LOWEST,
            text_files: TEXT_FILES.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Set the mod-folder prefix: `true` → `"_"` (`G_MODTOOL_FIRST != 0`),
    /// `false` → `""`.
    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.sorter_prefix = (if modtool_first { "_" } else { "" }).to_owned();
        self
    }

    /// Override `$G_BASEGUIDLOWEST`.
    pub fn with_base_guid(mut self, base_guid_lowest: u32) -> Self {
        self.base_guid_lowest = base_guid_lowest;
        self
    }

    /// Override the language text files written by [`add_gui_text`].
    pub fn with_text_files<I, S>(mut self, files: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.text_files = files.into_iter().map(Into::into).collect();
        self
    }

    /// `$APPSOURCE`: `EditorFiles/`.
    pub fn editor_files(&self) -> PathBuf {
        self.app_dir.join("EditorFiles")
    }

    /// `$APPRES`: `res/`.
    pub fn res_dir(&self) -> PathBuf {
        self.app_dir.join("res")
    }

    /// `$APPTEMP`: `Temp/`.
    pub fn temp_dir(&self) -> PathBuf {
        self.app_dir.join("Temp")
    }

    /// `$GGTARGET`: `new_mods/`.
    pub fn target_dir(&self) -> PathBuf {
        self.app_dir.join("new_mods")
    }

    /// `@ScriptDir & "\modgraphics\"`.
    pub fn modgraphics_dir(&self) -> PathBuf {
        self.app_dir.join("modgraphics")
    }

    /// `EditorFiles/_tAll/`.
    pub fn t_all_dir(&self) -> PathBuf {
        self.editor_files().join("_tAll")
    }

    /// `EditorFiles/_lMenuMODs/`.
    pub fn menu_mods_dir(&self) -> PathBuf {
        self.editor_files().join("_lMenuMODs")
    }

    /// `EditorFiles/_lProdChainMODs/`.
    pub fn chain_mods_dir(&self) -> PathBuf {
        self.editor_files().join("_lProdChainMODs")
    }

    /// `EditorFiles/_lGlobalBuildMenu/` (parent of the working database and
    /// the `org/` snapshot).
    pub fn global_build_menu_dir(&self) -> PathBuf {
        self.editor_files().join("_lGlobalBuildMenu")
    }

    /// `EditorFiles/_lGlobalBuildMenu/org/` (untouched cache-builder snapshot).
    pub fn build_menu_org_dir(&self) -> PathBuf {
        self.global_build_menu_dir().join("org")
    }

    /// Working merged build-menu database.
    pub fn build_menu_path(&self) -> PathBuf {
        self.editor_files().join(BUILD_MENU_RELATIVE_PATH)
    }

    /// Untouched original build-menu snapshot.
    pub fn build_menu_original_path(&self) -> PathBuf {
        self.editor_files().join(BUILD_MENU_ORIGINAL_RELATIVE_PATH)
    }

    /// Per-menu files indexed by `_lMenuAll/xml.list` (`EditorFiles/_lGlobalBuildMenu/all/`
    /// in the original distribution; `EditorFiles/_tAll/` in a configured install).
    pub fn build_menu_all_dir(&self) -> PathBuf {
        self.global_build_menu_dir().join("all")
    }

    /// `EditorFiles/_lMenuAll/xml.list` (the AutoIt path spells it `xml.List`;
    /// the shipped file is lower-case and Windows resolves either).
    pub fn menu_summary_list_path(&self) -> PathBuf {
        self.editor_files().join("_lMenuAll").join("xml.list")
    }

    /// `_lProdChainAll/xml.list` — the list of production-chain wrappers.
    pub fn prodchain_summary_list_path(&self) -> PathBuf {
        self.editor_files().join("_lProdChainAll").join("xml.list")
    }

    /// `EditorFiles/ProductionChain/`.
    pub fn production_chain_dir(&self) -> PathBuf {
        self.editor_files().join("ProductionChain")
    }

    /// `EditorFiles/Population/000000 [Demands].xml` (source of the working
    /// population database in `Temp/Population/`).
    pub fn demands_original_path(&self) -> PathBuf {
        self.editor_files().join(DEMANDS_RELATIVE_PATH)
    }

    /// Working population database used by `UPDATEBUILDMENUS`:
    /// `Temp/Population/000000 [Demands].xml`.
    pub fn working_demands_path(&self) -> PathBuf {
        self.temp_dir()
            .join("Population")
            .join("000000 [Demands].xml")
    }

    /// `mods/<sorter><folder>` for a custom-asset kind.
    pub fn custom_mod_dir(&self, kind: CustomAssetKind) -> PathBuf {
        self.mods_root
            .join(format!("{}{}", self.sorter_prefix, kind.folder()))
    }

    /// `mods/<sorter><folder>/data/config/export/main/asset/assets.xml`.
    pub fn custom_assets_path(&self, kind: CustomAssetKind) -> PathBuf {
        self.custom_mod_dir(kind).join(ASSET_RELATIVE_PATH)
    }

    /// `mods/<sorter><folder>/data/config/gui/`.
    pub fn custom_text_dir(&self, kind: CustomAssetKind) -> PathBuf {
        self.custom_mod_dir(kind).join("data/config/gui")
    }

    /// Whether `guid` numeric value is at or above `$G_BASEGUIDLOWEST`
    /// (`Int($ID) >= Int($G_BASEGUIDLOWEST)` in the AutoIt source).
    pub fn is_mod_guid(&self, guid: &str) -> bool {
        guid_number(guid) >= u64::from(self.base_guid_lowest)
    }

    /// Default [`AssetFiles`] for `_tAll` plus the shipped `all/` folder so
    /// real distributions work without copying menu files.
    pub fn default_assets(&self) -> AssetFiles {
        AssetFiles::new([
            self.t_all_dir(),
            self.build_menu_all_dir(),
            self.production_chain_dir(),
        ])
    }
}

// ---------------------------------------------------------------------------
// GUID and text helpers
// ---------------------------------------------------------------------------

/// AutoIt `Int()`-like numeric conversion: leading whitespace is ignored, a
/// decimal prefix is parsed and anything else yields `0`.
pub fn guid_number(raw: &str) -> u64 {
    let trimmed = raw.trim();
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().unwrap_or(0)
}

/// Canonical decimal spelling used for file lookups (`String(Int($ID))` for
/// numeric GUIDs).  Non-numeric identifiers are returned trimmed.
pub fn normalize_guid(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        let number = trimmed.trim_start_matches('0');
        if number.is_empty() {
            "0".to_owned()
        } else {
            number.to_owned()
        }
    } else {
        trimmed.to_owned()
    }
}

/// `TEXTFORID` (44854–44868): dictionary lookup with `&amp;` unescaping.
///
/// Unknown GUIDs are returned unchanged (matching the GUI fallback), except
/// `"0"`/empty which return an empty string.
#[derive(Debug, Clone, Default)]
pub struct NameTable {
    names: HashMap<String, String>,
}

impl NameTable {
    /// Empty dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a dictionary from `(GUID, text)` pairs.
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut table = Self::new();
        for (key, value) in pairs {
            table.insert(key, value);
        }
        table
    }

    /// Add or replace a `GUID -> text` entry.
    pub fn insert(&mut self, guid: impl Into<String>, text: impl Into<String>) {
        self.names.insert(guid.into(), text.into());
    }

    /// Raw dictionary text without `&amp;` unescaping.
    pub fn get(&self, guid: &str) -> Option<&str> {
        self.names.get(guid).map(String::as_str)
    }

    /// `TEXTFORID($ID)`: dictionary text (with `&amp;` → `&`), else the GUID
    /// itself; `"0"` and empty return `""`.
    pub fn text_for_id(&self, guid: &str) -> String {
        if guid.is_empty() {
            return String::new();
        }
        if let Some(text) = self.names.get(guid) {
            return text.replace("&amp;", "&");
        }
        if guid == "0" {
            String::new()
        } else {
            guid.to_owned()
        }
    }

    /// True when both the name and icon dictionary entry exist (used by
    /// [`arr_to_lv`] to reproduce the `TEXTFORID($ID) <> $ID` test).
    pub fn is_named(&self, guid: &str) -> bool {
        self.names.contains_key(guid) && !guid.is_empty() && guid != "0"
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// True when the dictionary is empty.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// `$ODICTICONS`: GUID → icon path (`DICTITEM($ODICTICONS, $ID)`).
///
/// `ICONFORID` (44885–44891) returns the mapped path, or the GUID itself when
/// the dictionary has no entry.  `LOADMENU`/`BMLOAD` use the existence test
/// `ICONFORID($VAL) = $VAL` to drop menu entries without an icon.
#[derive(Debug, Clone, Default)]
pub struct IconTable {
    icons: HashMap<String, String>,
}

impl IconTable {
    /// Empty icon dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from `(GUID, path)` pairs.
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut table = Self::new();
        for (guid, path) in pairs {
            table.insert(guid, path);
        }
        table
    }

    /// Add or replace an icon entry.
    pub fn insert(&mut self, guid: impl Into<String>, path: impl Into<String>) {
        self.icons.insert(guid.into(), path.into());
    }

    /// True when the GUID has an entry (dictionary existence, not file existence).
    pub fn contains(&self, guid: &str) -> bool {
        self.icons.contains_key(guid)
    }

    /// Raw dictionary path, if any (`DICTITEM` returns `""` when missing).
    pub fn raw(&self, guid: &str) -> Option<&str> {
        self.icons.get(guid).map(String::as_str)
    }

    /// `ICONFORID`: mapped path, or the GUID itself when absent.
    pub fn icon_for_id(&self, guid: &str) -> String {
        self.icons
            .get(guid)
            .cloned()
            .unwrap_or_else(|| guid.to_owned())
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.icons.len()
    }

    /// True when the dictionary is empty.
    pub fn is_empty(&self) -> bool {
        self.icons.is_empty()
    }
}

/// `CLEANSTRING($NAME)` (44131–44168) with the default `$LOW = 1`.
///
/// The mapping order matches the AutoIt source: remove `| ? \ „ “ " * ' < = >
/// : ,`; map `/ → -`, `@ → _`, `. → _`; map white space to `_`; lower-case;
/// transliterate umlauts; finally replace every character outside `0-9 a-z`
/// (and the already inserted `_`) with `_`.
///
/// The original loops `For $T = 1 To StringLen($NAME)` but performs the same
/// idempotent replacement on every pass; a single pass is equivalent.
pub fn clean_string(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        let mapped: &str = match ch {
            '|' | '?' | '\\' | '„' | '“' | '"' | '*' | '\'' | '<' | '=' | '>' | ':' | ',' => "",
            '/' => "-",
            '@' => "_",
            '.' => "_",
            ' ' => "_",
            'Ä' => "Ae",
            'Ü' => "Ue",
            'Ö' => "Oe",
            'ä' => "ae",
            'ü' => "ue",
            'ö' => "oe",
            'ß' => "ss",
            'é' => "e",
            other => {
                let lower = other.to_ascii_lowercase();
                if lower.is_ascii_lowercase() || lower.is_ascii_digit() || lower == '_' {
                    out.push(lower);
                } else {
                    out.push('_');
                }
                continue;
            }
        };
        for c in mapped.chars() {
            out.push(c);
        }
    }
    // The final ASCII filter of CLEANSTRING: keep only 0-9, a-z and `_`.
    out.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn validate_token(value: &str, what: &str) -> Result<String, BuildMenuError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(BuildMenuError::Invalid(format!("{what} must not be empty")));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(BuildMenuError::Invalid(format!(
            "{what} contains unsupported characters: {value:?}"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_safe_relative(icon_relative: &str) -> Result<PathBuf, BuildMenuError> {
    let normalized = icon_relative.replace('\\', "/");
    let path = Path::new(&normalized);
    if normalized.is_empty() || path.is_absolute() {
        return Err(BuildMenuError::Invalid(format!(
            "icon path must be a non-empty relative path: {icon_relative:?}"
        )));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => {
                return Err(BuildMenuError::Invalid(format!(
                    "icon path escapes the mod folder: {icon_relative:?}"
                )));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(BuildMenuError::Invalid(format!(
            "icon path is empty after normalization: {icon_relative:?}"
        )));
    }
    Ok(clean)
}

/// Strip `@ScriptDir & "\modgraphics\"` from an icon dictionary entry and
/// normalize separators to `/` for Anno's `IconFilename` (44532 area).
pub fn strip_modgraphics_prefix(layout: &BuildMenuLayout, raw: &str) -> String {
    let normalized = raw.replace('\\', "/");
    let prefix = layout
        .modgraphics_dir()
        .to_string_lossy()
        .replace('\\', "/");
    normalized
        .strip_prefix(&prefix)
        .map(|rest| rest.trim_start_matches('/'))
        .or_else(|| {
            // An icon in the shipped ModTool folder.
            let at = normalized.find("/modgraphics/data/")?;
            Some(&normalized[at + "/modgraphics/".len()..])
        })
        .unwrap_or(&normalized)
        .to_owned()
}

// ---------------------------------------------------------------------------
// FILENAMEFROMID / FILENAMEWILD lookup over explicit directories
// ---------------------------------------------------------------------------

/// Explicit directory-based replacement for `FILENAMEFROMID` (48385–48413)
/// and `FILENAMEWILD` (48414–48444).
///
/// Files are named `<GUID> [<Name>].xml` or `<GUID> [<Name>_MOD].xml`; a plain
/// `<GUID>.xml` is also accepted.  Directories are searched in the order
/// given; within a directory names are sorted deterministically.  When
/// `prefer_mods` is set, a `_MOD].xml` wrapper wins over the original.
#[derive(Debug, Clone, Default)]
pub struct AssetFiles {
    dirs: Vec<PathBuf>,
    prefer_mods: bool,
    /// `<Asset>` text by GUID, used before the folders.
    objects: std::collections::HashMap<String, String>,
}

impl AssetFiles {
    /// Build a resolver over `dirs`.
    pub fn new<I, P>(dirs: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        Self {
            dirs: dirs.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Resolver over a single directory.
    pub fn single(dir: impl Into<PathBuf>) -> Self {
        Self::new([dir])
    }

    /// Add another search directory (appended after existing ones).
    pub fn push_dir(&mut self, dir: impl Into<PathBuf>) {
        self.dirs.push(dir.into());
    }

    /// Toggle `$G_PREFER_MODS`-like preference for `_MOD].xml` wrappers.
    pub fn with_prefer_mods(mut self, prefer_mods: bool) -> Self {
        self.prefer_mods = prefer_mods;
        self
    }

    /// Search directories in order.
    pub fn dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    /// Serve object `guid` from memory (`asset` is its `<Asset>` element), for
    /// callers that already have the game's `assets.xml` loaded.
    pub fn insert_object(&mut self, guid: &str, asset: impl Into<String>) {
        self.objects.insert(normalize_guid(guid), asset.into());
    }

    /// The parsed file (or in-memory object) of `guid`.
    fn document(&self, guid: &str) -> Result<Option<Document>, BuildMenuError> {
        if let Some(asset) = self.objects.get(&normalize_guid(guid)) {
            return parse_text(&format!("<ModOps><ModOp>{asset}</ModOp></ModOps>")).map(Some);
        }
        self.resolve(guid).as_deref().map(parse_document).transpose()
    }

    /// Resolve a GUID to an existing asset wrapper file.
    pub fn resolve(&self, guid: &str) -> Option<PathBuf> {
        let wanted = normalize_guid(guid);
        if wanted.is_empty() {
            return None;
        }
        for dir in &self.dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            let mut names: Vec<String> = entries
                .filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect();
            names.sort();
            let mut candidates: Vec<&String> = names
                .iter()
                .filter(|name| asset_file_matches_guid(name, &wanted))
                .collect();
            if candidates.is_empty() {
                continue;
            }
            if self.prefer_mods
                && let Some(modified) = candidates.iter().find(|name| name.ends_with("_MOD].xml"))
            {
                return Some(dir.join(modified.as_str()));
            }
            // Prefer the original wrapper if a mod one is also present and
            // `prefer_mods` is off (matches FILENAMEFROMID's non-mod branch).
            if let Some(original) = candidates.iter().find(|name| !name.ends_with("_MOD].xml")) {
                return Some(dir.join(original.as_str()));
            }
            candidates.sort();
            return Some(dir.join(candidates[0].as_str()));
        }
        None
    }

    /// `MODGETTEMPLATE` (66930–66939): first `<Template>` below the first
    /// `<Asset>` of the wrapper file.
    pub fn template(&self, guid: &str) -> Result<Option<String>, BuildMenuError> {
        let Some(doc) = self.document(guid)? else {
            return Ok(None);
        };
        let Some(asset) = doc.descendants_named(doc.root(), "Asset").next() else {
            return Ok(None);
        };
        Ok(child_text(&doc, asset, "Template"))
    }

    /// `IconFilename` from the asset matching `guid` (first if unspecified).
    pub fn icon_filename(&self, guid: &str) -> Result<Option<String>, BuildMenuError> {
        let Some(doc) = self.document(guid)? else {
            return Ok(None);
        };
        let asset = find_assets(&doc, guid)
            .into_iter()
            .next()
            .or_else(|| doc.descendants_named(doc.root(), "Asset").next());
        Ok(asset.and_then(|asset| path_text(&doc, asset, &["Values", "Standard", "IconFilename"])))
    }
}

fn asset_file_matches_guid(file_name: &str, wanted: &str) -> bool {
    if file_name == wanted {
        return true;
    }
    if file_name == format!("{wanted}.xml") {
        return true;
    }
    let Some(rest) = file_name.strip_prefix(wanted) else {
        return false;
    };
    rest.starts_with(' ') || rest.starts_with('_') || rest.starts_with('[') || rest.starts_with('.')
}

fn find_file_with_prefix(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(prefix))
        .collect();
    names.sort();
    names.first().map(|name| dir.join(name.as_str()))
}

fn xml_files_in(dir: &Path) -> Result<Vec<PathBuf>, BuildMenuError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(dir).map_err(|source| io_error(dir, source))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort();
    Ok(files)
}

/// First whitespace-delimited token of a chain wrapper file stem
/// (`112709 [Bretter].xml` → `112709`).
pub fn chain_id_from_file(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let token = stem.split_whitespace().next()?;
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}

// ---------------------------------------------------------------------------
// XML / DOM helpers
// ---------------------------------------------------------------------------

fn parse_document(path: &Path) -> Result<Document, BuildMenuError> {
    let bytes = fs::read(path).map_err(|source| io_error(path, source))?;
    Document::parse_bytes(&bytes).map_err(|source| xml_error(path, source))
}

fn parse_text(text: &str) -> Result<Document, BuildMenuError> {
    Document::parse(text).map_err(|source| BuildMenuError::Xml {
        path: PathBuf::from("<memory>"),
        source,
    })
}

fn write_text_file(path: &Path, text: &str) -> Result<(), BuildMenuError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    fs::write(path, text.as_bytes()).map_err(|source| io_error(path, source))
}

fn write_document(path: &Path, doc: &Document) -> Result<(), BuildMenuError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    fs::write(path, doc.to_bytes()).map_err(|source| io_error(path, source))
}

fn element_children(doc: &Document, parent: NodeId) -> Vec<NodeId> {
    doc.children(parent)
        .filter(|child| doc.node_kind(*child) == Some(NodeKind::Element))
        .collect()
}

fn child_elements_named(doc: &Document, parent: NodeId, name: &str) -> Vec<NodeId> {
    doc.children(parent)
        .filter(|child| {
            doc.node_kind(*child) == Some(NodeKind::Element) && doc.name(*child) == Some(name)
        })
        .collect()
}

fn child_element(doc: &Document, parent: NodeId, name: &str) -> Option<NodeId> {
    child_elements_named(doc, parent, name).into_iter().next()
}

fn child_text(doc: &Document, parent: NodeId, name: &str) -> Option<String> {
    child_element(doc, parent, name)
        .and_then(|id| doc.text_content(id))
        .map(|text| text.trim().to_owned())
}

fn path_text(doc: &Document, from: NodeId, path: &[&str]) -> Option<String> {
    doc.find_path(from, path)
        .and_then(|id| doc.text_content(id))
        .map(|text| text.trim().to_owned())
}

fn asset_standard_guid(doc: &Document, asset: NodeId) -> Option<String> {
    path_text(doc, asset, &["Values", "Standard", "GUID"])
}

fn find_assets(doc: &Document, guid: &str) -> Vec<NodeId> {
    let wanted = guid.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    doc.descendants_named(doc.root(), "Asset")
        .filter(|asset| asset_standard_guid(doc, *asset).as_deref() == Some(wanted))
        .collect()
}

fn menu_buildings_of_asset(doc: &Document, asset: NodeId) -> Vec<String> {
    let Some(mut node) = doc.find_path(asset, &["Values", "ConstructionCategory", "BuildingList"])
    else {
        return Vec::new();
    };
    let mut values = Vec::new();
    for item in child_elements_named(doc, node, "Item") {
        if let Some(building) = child_text(doc, item, "Building") {
            values.push(building);
        }
    }
    let _ = &mut node;
    values
}

/// All `<Building>` values of `Asset/Values/ConstructionCategory/BuildingList/Item`
/// in a document (`GETVALUEXML(..., "\Asset\Values\ConstructionCategory\BuildingList\Item\", "Building")`).
fn menu_building_values(doc: &Document) -> Vec<String> {
    let mut values = Vec::new();
    for asset in doc.descendants_named(doc.root(), "Asset") {
        values.extend(menu_buildings_of_asset(doc, asset));
    }
    values
}

fn chain_output_building(doc: &Document) -> Option<String> {
    for chain in doc.descendants_named(doc.root(), "ProductionChain") {
        if let Some(building) = child_text(doc, chain, "Building") {
            return Some(building);
        }
    }
    None
}

fn import_subtree(
    src: &Document,
    src_node: NodeId,
    dst: &mut Document,
) -> Result<NodeId, BuildMenuError> {
    match src.node_kind(src_node) {
        Some(NodeKind::Element) => {
            let name = src
                .name(src_node)
                .ok_or_else(|| BuildMenuError::Invalid("element without a name".to_owned()))?;
            let id = dst.new_element(name)?;
            for attr in src.attrs(src_node) {
                dst.set_attr(id, attr.name(), &attr.value())?;
            }
            for child in src.children(src_node) {
                let imported = import_subtree(src, child, dst)?;
                dst.append_child(id, imported)?;
            }
            Ok(id)
        }
        Some(NodeKind::Text) => Ok(dst.new_text(&src.text_content(src_node).unwrap_or_default())),
        Some(NodeKind::CData) => Ok(dst.new_cdata(&src.text_content(src_node).unwrap_or_default())),
        Some(NodeKind::Comment) => Ok(dst.new_comment(src.comment(src_node).unwrap_or(""))?),
        Some(NodeKind::ProcessingInstruction) => {
            // Lost PI syntax is preserved for parsed nodes only; generated
            // menus never contain processing instructions.
            Ok(dst.new_text(&format!(
                "<?{}?>",
                src.processing_instruction(src_node)
                    .map(|(_, content)| content)
                    .unwrap_or("")
            )))
        }
        _ => Err(BuildMenuError::Invalid(
            "cannot import this XML node kind".to_owned(),
        )),
    }
}

fn document_from_modops() -> Result<Document, BuildMenuError> {
    parse_text("<ModOps></ModOps>")
}

fn root_modops(doc: &Document) -> Result<NodeId, BuildMenuError> {
    let root = doc
        .root_element()
        .ok_or_else(|| BuildMenuError::Invalid("document has no root element".to_owned()))?;
    if doc.name(root) != Some("ModOps") {
        return Err(BuildMenuError::Invalid(format!(
            "expected <ModOps> root, found <{}>",
            doc.name(root).unwrap_or("?")
        )));
    }
    Ok(root)
}

fn append_el(doc: &mut Document, parent: NodeId, name: &str) -> Result<NodeId, BuildMenuError> {
    let node = doc.new_element(name)?;
    doc.append_child(parent, node)?;
    Ok(node)
}

fn append_el_text(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    text: &str,
) -> Result<NodeId, BuildMenuError> {
    let node = append_el(doc, parent, name)?;
    if !text.is_empty() {
        doc.append_text(node, text)?;
    }
    Ok(node)
}

fn append_el_attr(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    attrs: &[(&str, &str)],
) -> Result<NodeId, BuildMenuError> {
    let node = append_el(doc, parent, name)?;
    for (key, value) in attrs {
        doc.set_attr(node, key, value)?;
    }
    Ok(node)
}

// ---------------------------------------------------------------------------
// Menu database loading (LOADMENU / ME_LOADMENU / BMLOAD)
// ---------------------------------------------------------------------------

/// `LOADMENU` (66902–66915), `ME_LOADMENU` (66916–66929) and `BMLOAD`
/// (78205–78220).
///
/// Reads `//Asset[Values/Standard/GUID='<menu_id>']/Values/ConstructionCategory/BuildingList/Item/Building`
/// from the merged menu database and drops every entry for which
/// `ICONFORID(id) = id` (no icon dictionary entry).  A missing file or a
/// missing menu yields an empty list, like the original `$RET[1] = [0]`.
pub fn load_menu_from_db(
    menu_file: &Path,
    menu_id: &str,
    icons: &IconTable,
) -> Result<Vec<String>, BuildMenuError> {
    let menu_id = menu_id.trim();
    if menu_id.is_empty() || !menu_file.exists() {
        return Ok(Vec::new());
    }
    let doc = parse_document(menu_file)?;
    let mut items = Vec::new();
    for asset in find_assets(&doc, menu_id) {
        items.extend(menu_buildings_of_asset(&doc, asset));
    }
    items.retain(|id| icons.contains(id));
    Ok(items)
}

/// `BMLOAD` (78205–78220): same filtering as [`load_menu_from_db`]; the
/// `BMMENUGUID`/`BMMENULABEL` label writes are GUI-only.
pub fn bm_load(
    menu_file: &Path,
    menu_id: &str,
    icons: &IconTable,
) -> Result<Vec<String>, BuildMenuError> {
    load_menu_from_db(menu_file, menu_id, icons)
}

/// Region lists loaded by `CREATEBUILDMENUGUI` from the construction menu
/// asset `25000035` (78332–78340, 78446–78505).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RegionMenuCategories {
    /// `//RegionMenu/<region>/CategoryMode/Tier/Categories/Item/Category`.
    pub tiers: Vec<String>,
    /// `//RegionMenu/<region>/CategoryMode/BuildingCategory/Categories/Item/Category`.
    pub building_categories: Vec<String>,
}

/// Read the tier and building-category lists of one region from the
/// construction menu asset (`CONSTRUCTION_MENU_ID`, resolved with
/// [`AssetFiles`]).  `region` is one of `Moderate`, `Colony01`, `Arctic`,
/// `Africa` (the four buttons created in `CREATEBUILDMENUGUI`).
pub fn load_region_menu_categories(
    assets: &AssetFiles,
    region: &str,
) -> Result<RegionMenuCategories, BuildMenuError> {
    let region = region.trim();
    if region.is_empty() {
        return Err(BuildMenuError::Invalid(
            "region must not be empty".to_owned(),
        ));
    }
    let Some(doc) = assets.document(CONSTRUCTION_MENU_ID)? else {
        return Ok(RegionMenuCategories::default());
    };
    let region_node = doc
        .descendants_named(doc.root(), "RegionMenu")
        .find_map(|node| child_element(&doc, node, region));
    let Some(region_node) = region_node else {
        return Ok(RegionMenuCategories::default());
    };
    let mut categories = RegionMenuCategories::default();
    let category_mode = child_element(&doc, region_node, "CategoryMode");
    let Some(category_mode) = category_mode else {
        return Ok(categories);
    };
    for (section, target) in [
        ("Tier", &mut categories.tiers),
        ("BuildingCategory", &mut categories.building_categories),
    ] {
        let Some(section) = child_element(&doc, category_mode, section) else {
            continue;
        };
        let Some(categories_node) = child_element(&doc, section, "Categories") else {
            continue;
        };
        for item in child_elements_named(&doc, categories_node, "Item") {
            if let Some(category) = child_text(&doc, item, "Category") {
                target.push(category);
            }
        }
    }
    Ok(categories)
}

// ---------------------------------------------------------------------------
// GETPRODCHAIN / MENUSUSING
// ---------------------------------------------------------------------------

/// `GETPRODCHAIN($MGUID, $MENU = "0")` (47548–47589).
///
/// Returns the GUIDs of production chains whose output building
/// (`ProductionChain/Building`) is `building_guid`.
///
/// * `menu_id = None` / `Some("0")` searches every `*.xml` in
///   `EditorFiles/ProductionChain/` (the `FILENAMEWILD` fallback directory of
///   the original).
/// * `menu_id = Some(<menu GUID>)` first reads the menu wrapper through
///   `assets` and tries only the menu's building GUIDs as chain IDs, exactly
///   like the AutoIt branch that builds `$FLIST` from the menu's
///   `BuildingList` and then looks up `ProductionChain\<candidate>`.
///
/// The result is ordered by menu order (restricted case) or sorted file name
/// (full scan).  Unreadable/invalid chain files are skipped; a missing menu
/// wrapper yields an empty list.
pub fn production_chains_for_building(
    layout: &BuildMenuLayout,
    assets: &AssetFiles,
    building_guid: &str,
    menu_id: Option<&str>,
) -> Result<Vec<String>, BuildMenuError> {
    let target = building_guid.trim();
    if target.is_empty() {
        return Ok(Vec::new());
    }
    let chain_dir = layout.production_chain_dir();
    let mut result = Vec::new();
    match menu_id
        .map(str::trim)
        .filter(|menu| !menu.is_empty() && *menu != "0")
    {
        Some(menu) => {
            let Some(doc) = assets.document(menu)? else {
                return Ok(Vec::new());
            };
            for candidate in menu_building_values(&doc) {
                let Some(chain_file) = find_file_with_prefix(&chain_dir, &candidate) else {
                    continue;
                };
                if !chain_file
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
                {
                    continue;
                }
                let Ok(chain_doc) = parse_document(&chain_file) else {
                    continue;
                };
                if chain_output_building(&chain_doc).as_deref() == Some(target) {
                    result.push(candidate);
                }
            }
        }
        None => {
            for file in xml_files_in(&chain_dir)? {
                let Ok(chain_doc) = parse_document(&file) else {
                    continue;
                };
                if chain_output_building(&chain_doc).as_deref() == Some(target)
                    && let Some(id) = chain_id_from_file(&file)
                {
                    result.push(id);
                }
            }
        }
    }
    Ok(result)
}

/// `MENUSUSING($MGUID)` (47590–47623).
///
/// For a production-chain GUID `$MGUID` (or any building/product GUID) this
/// finds the custom menus whose `BuildingList` contains `$MGUID`.  If
/// `$MGUID` is the output building of one or more production chains, those
/// chain GUIDs are used instead (the original `GETPRODCHAIN($MGUID)` step).
///
/// The menu IDs are read from `EditorFiles/_lMenuAll/xml.list`; the wrappers
/// are resolved through `assets` (in the shipped distribution
/// `EditorFiles/_lGlobalBuildMenu/all/` holds them, while a configured
/// install keeps them in `EditorFiles/_tAll/`).  Menu wrappers that are
/// missing or unreadable are skipped.
pub fn menus_using(
    layout: &BuildMenuLayout,
    assets: &AssetFiles,
    mguid: &str,
) -> Result<Vec<String>, BuildMenuError> {
    let mguid = mguid.trim();
    if mguid.is_empty() {
        return Ok(Vec::new());
    }
    let mut candidates = production_chains_for_building(layout, assets, mguid, None)?;
    if candidates.is_empty() {
        candidates.push(mguid.to_owned());
    }
    let list_path = layout.menu_summary_list_path();
    if !list_path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&list_path).map_err(|source| io_error(&list_path, source))?;
    let mut result = Vec::new();
    for line in text.lines() {
        let Some(id) = line.split_whitespace().next() else {
            continue;
        };
        let Ok(Some(doc)) = assets.document(id) else {
            continue;
        };
        let hit = doc
            .descendants_named(doc.root(), "Building")
            .any(|building| {
                doc.text_content(building).is_some_and(|value| {
                    candidates.iter().any(|candidate| value.trim() == candidate)
                })
            });
        if hit {
            result.push(id.to_owned());
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// ARRTOLV / BMUPDATELV (icon/name list filter)
// ---------------------------------------------------------------------------

/// One row produced by `ARRTOLV` / `BMUPDATELV`: display text and GUID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListRow {
    /// `TEXTFORID($ID)`.
    pub text: String,
    /// The GUID column.
    pub id: String,
}

/// Data part of `ARRTOLV` (52107–52122) and `BMUPDATELV` (78221–78228).
///
/// `ARRTOLV` creates a list-view row `TEXTFORID($ID) | $ID` only when
/// `TEXTFORID($ID) <> $ID` (i.e. the GUID has a display name).  The
/// `$BASE` parameter only controlled 1-based array indexing and is not needed
/// for a slice.  `BMUPDATELV` resets the list view, calls `ARRTOLV(..., 1)`
/// and configures columns; the list-view mechanics are GUI-only.
pub fn arr_to_lv(items: &[String], names: &NameTable) -> Vec<ListRow> {
    items
        .iter()
        .filter_map(|id| {
            let text = names.text_for_id(id);
            if text.is_empty() || text == *id {
                None
            } else {
                Some(ListRow {
                    text,
                    id: id.clone(),
                })
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// ISCUSTOMMENU / MENUINUSE / UNHOOKMENU / delete custom assets
// ---------------------------------------------------------------------------

fn has_standard_guid(doc: &Document, guid: &str) -> bool {
    doc.descendants_named(doc.root(), "GUID").any(|node| {
        doc.text_content(node)
            .is_some_and(|value| value.trim() == guid)
            && doc
                .parent(node)
                .and_then(|standard| doc.parent(standard))
                .is_some_and(|values| doc.name(values) == Some("Values"))
    })
}

/// `ISCUSTOMMENU($ID)` (52363–52393): true when `mods/<sorter>0Chains` or
/// `mods/<sorter>0Menus` defines an asset with `Values/Standard/GUID = $ID`.
pub fn is_custom_menu(layout: &BuildMenuLayout, guid: &str) -> Result<bool, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(false);
    }
    for kind in [CustomAssetKind::Chain, CustomAssetKind::Menu] {
        let path = layout.custom_assets_path(kind);
        if !path.exists() {
            continue;
        }
        let doc = parse_document(&path)?;
        if has_standard_guid(&doc, guid) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Remove every `Item` with a matching `<Building>` directly below a `ModOp`
/// whose `Path` contains `ConstructionCategory` and whose `GUID` contains
/// `host_menu` (`//ModOp[contains(@Path,'ConstructionCategory') and
/// contains(@GUID,'<host>')]/Item[Building = '<id>']`).
fn remove_menu_items_for_host(doc: &mut Document, host_menu: &str, building_id: &str) -> usize {
    let mut removals = Vec::new();
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        let path = doc.attr(modop, "Path").unwrap_or_default();
        let guid = doc.attr(modop, "GUID").unwrap_or_default();
        if !path.contains("ConstructionCategory") || !guid.contains(host_menu.trim()) {
            continue;
        }
        for item in child_elements_named(doc, modop, "Item") {
            if child_text(doc, item, "Building").as_deref() == Some(building_id.trim()) {
                removals.push(item);
            }
        }
    }
    let count = removals.len();
    for item in removals {
        let _ = doc.remove(item);
    }
    count
}

/// `DELEMPTYMODOPS` (52325–52339): delete every `<ModOp>` that has no child
/// elements (`_XMLGETVALUE("//ModOp[i]/*") = -1`).  Comments and whitespace do
/// not count as children.
pub fn remove_empty_modops(doc: &mut Document) -> usize {
    let mut removals = Vec::new();
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        let has_element_child = doc
            .children(modop)
            .any(|child| doc.node_kind(child) == Some(NodeKind::Element));
        if !has_element_child {
            removals.push(modop);
        }
    }
    let count = removals.len();
    for modop in removals {
        let _ = doc.remove(modop);
    }
    count
}

/// Report of [`delete_custom_menu`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeleteCustomMenuReport {
    /// `mods/<sorter>0Chains/...assets.xml` existed and was processed
    /// (`$RET = $N_UPDATE_BUILDMENU`).
    pub chains_updated: bool,
    /// `mods/<sorter>0Menus/...assets.xml` existed and was processed.
    pub menus_updated: bool,
    /// Number of `Item[Building=<id>]` nodes removed from host menus.
    pub items_removed: usize,
    /// Number of empty `ModOp` nodes cleaned up afterwards.
    pub empty_modops_removed: usize,
}

/// `DELCUSTOMMENU($ID)` (52340–52362).
///
/// `$HOSTMENU` is the menu GUID currently open in the preview
/// (`IBUILDMENUGUID`) and `$ID` is the object clicked in the preview
/// (`$MENUARR[$LASTBUTTONPRESSED]`).  Both `0Chains` and `0Menus` aggregates
/// are scanned; matching insertion items are deleted and empty ModOps are
/// removed.  The custom menu/chain asset itself and its text entries are
/// kept, so it can be re-inserted from the custom-menus list.
///
/// Like the original, `chains_updated`/`menus_updated` are set whenever the
/// aggregate existed, even if no item matched (the caller then refreshes the
/// build-menu database).
pub fn delete_custom_menu(
    layout: &BuildMenuLayout,
    host_menu: &str,
    building_id: &str,
) -> Result<DeleteCustomMenuReport, BuildMenuError> {
    let mut report = DeleteCustomMenuReport::default();
    for kind in [CustomAssetKind::Chain, CustomAssetKind::Menu] {
        let path = layout.custom_assets_path(kind);
        if !path.exists() {
            continue;
        }
        let mut doc = parse_document(&path)?;
        let removed = remove_menu_items_for_host(&mut doc, host_menu, building_id);
        let empty = remove_empty_modops(&mut doc);
        write_document(&path, &doc)?;
        report.items_removed += removed;
        report.empty_modops_removed += empty;
        match kind {
            CustomAssetKind::Chain => report.chains_updated = true,
            CustomAssetKind::Menu => report.menus_updated = true,
        }
    }
    Ok(report)
}

fn modop_item_buildings(doc: &Document, modop: NodeId) -> Vec<String> {
    let mut values = Vec::new();
    for item in child_elements_named(doc, modop, "Item") {
        if let Some(building) = child_text(doc, item, "Building") {
            values.push(building);
        }
    }
    values
}

fn modop_item_assets(doc: &Document, modop: NodeId) -> Vec<String> {
    let mut values = Vec::new();
    for item in child_elements_named(doc, modop, "Item") {
        if let Some(asset) = child_text(doc, item, "Asset") {
            values.push(asset);
        }
    }
    values
}

/// `MENUINUSE($MENUXML, $MOD)` (75657–75665): true when the menu XML
/// contains a `ModOp` with an `Item/Building` equal to `guid`.
///
/// A missing file yields `false` (the original `_XMLFILEOPEN` failure path).
pub fn menu_in_use(menu_xml: &Path, guid: &str) -> Result<bool, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() || !menu_xml.exists() {
        return Ok(false);
    }
    let doc = parse_document(menu_xml)?;
    Ok(doc.descendants_named(doc.root(), "ModOp").any(|modop| {
        modop_item_buildings(&doc, modop)
            .iter()
            .any(|building| building == guid)
    }))
}

/// Report of [`unhook_menu`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct UnhookReport {
    /// Number of `ModOp` nodes removed.
    pub removed: usize,
    /// True when the file was rewritten.
    pub changed: bool,
}

/// `UNHOOKMENU($MENUXML, $MOD, $HOSTMENU = 0)` (75597–75656).
///
/// Removes the insertion operations that reference `mod_guid`.
///
/// * `host_menu = Some(host)` restricts removal to ModOps whose `GUID`
///   attribute equals `host` (the original `$HOSTMENU` branch).
/// * `host_menu = None` removes every matching insertion (the original
///   interactive `QUICKCHOICE` with all menus selected).
///
/// The original `QUICKCHOICE` dialog and the "This submenu is currently not
/// in use" info box are GUI-only.  The port removes all matching ModOps
/// (fixing the original first-match-only deletion bug) and rewrites the file
/// only when something changed.
pub fn unhook_menu(
    menu_xml: &Path,
    mod_guid: &str,
    host_menu: Option<&str>,
) -> Result<UnhookReport, BuildMenuError> {
    let mod_guid = mod_guid.trim();
    if mod_guid.is_empty() || !menu_xml.exists() {
        return Ok(UnhookReport::default());
    }
    let mut doc = parse_document(menu_xml)?;
    let mut removals = Vec::new();
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        let references_mod = modop_item_buildings(&doc, modop)
            .iter()
            .any(|building| building == mod_guid);
        if !references_mod {
            continue;
        }
        if let Some(host) = host_menu
            && doc.attr(modop, "GUID").as_deref() != Some(host.trim())
        {
            continue;
        }
        removals.push(modop);
    }
    let removed = removals.len();
    for modop in removals {
        doc.remove(modop)?;
    }
    if removed > 0 {
        write_document(menu_xml, &doc)?;
    }
    Ok(UnhookReport {
        removed,
        changed: removed > 0,
    })
}

/// True when a `ModOp` defines the asset `guid`
/// (`//ModOp[Asset/Values/Standard/GUID="<guid>"]`, possibly several Assets).
fn modop_defines_asset(doc: &Document, modop: NodeId, guid: &str) -> bool {
    child_elements_named(doc, modop, "Asset")
        .iter()
        .any(|asset| asset_standard_guid(doc, *asset).as_deref() == Some(guid))
}

/// True when a trigger `ActionUnlockAsset` list references `guid`:
/// `Asset/Values/Trigger/TriggerActions/Item/TriggerAction/Values/ActionUnlockAsset/(UnhideAssets|UnlockAssets)/Item/Asset`.
fn modop_trigger_references(doc: &Document, modop: NodeId, guid: &str) -> bool {
    let Some(values) =
        child_element(doc, modop, "Asset").and_then(|asset| child_element(doc, asset, "Values"))
    else {
        return false;
    };
    let Some(trigger) = child_element(doc, values, "Trigger") else {
        return false;
    };
    let Some(actions) = child_element(doc, trigger, "TriggerActions") else {
        return false;
    };
    for item in child_elements_named(doc, actions, "Item") {
        let Some(action) = child_element(doc, item, "TriggerAction") else {
            continue;
        };
        let Some(action_values) = child_element(doc, action, "Values") else {
            continue;
        };
        let Some(unlock) = child_element(doc, action_values, "ActionUnlockAsset") else {
            continue;
        };
        for list_name in ["UnhideAssets", "UnlockAssets"] {
            let Some(list) = child_element(doc, unlock, list_name) else {
                continue;
            };
            for entry in child_elements_named(doc, list, "Item") {
                if child_text(doc, entry, "Asset").as_deref() == Some(guid) {
                    return true;
                }
            }
        }
    }
    false
}

/// Report of [`delete_custom_asset`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeleteCustomAssetReport {
    /// Number of aggregate ModOps removed (asset definition, menu insertion
    /// and trigger references).
    pub modops_removed: usize,
    /// Number of `data/config/gui/texts_*.xml` files updated by
    /// [`remove_gui_text`].
    pub text_files_updated: usize,
    /// True when the aggregate file was rewritten.
    pub changed: bool,
}

/// Backend of the "Delete menu" / "Delete all" button in the new-menu and
/// new-chain dialogs (`CREATENEWMENU` 75941–75957, `CREATENEWPRODCHAIN`
/// 76385–76406): removes the asset definition, every `Item/Building` and
/// `Item/Asset` insertion and — for chains — trigger Unhide/Unlock references
/// from the aggregate `assets.xml`, then removes the localized text entries
/// from every language file.  The icon file is left in place (as in the
/// original).
pub fn delete_custom_asset(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    guid: &str,
) -> Result<DeleteCustomAssetReport, BuildMenuError> {
    let guid = guid.trim();
    let mut report = DeleteCustomAssetReport::default();
    if guid.is_empty() {
        return Ok(report);
    }
    let path = layout.custom_assets_path(kind);
    if path.exists() {
        let mut doc = parse_document(&path)?;
        let mut removals = Vec::new();
        for modop in doc.descendants_named(doc.root(), "ModOp") {
            let defines = modop_defines_asset(&doc, modop, guid);
            let item_building = modop_item_buildings(&doc, modop)
                .iter()
                .any(|building| building == guid);
            let item_asset = modop_item_assets(&doc, modop)
                .iter()
                .any(|asset| asset == guid);
            let trigger = modop_trigger_references(&doc, modop, guid);
            if defines || item_building || item_asset || trigger {
                removals.push(modop);
            }
        }
        report.modops_removed = removals.len();
        for modop in removals {
            doc.remove(modop)?;
        }
        if report.modops_removed > 0 {
            write_document(&path, &doc)?;
            report.changed = true;
        }
    }
    report.text_files_updated = remove_gui_text(layout, kind, guid)?;
    Ok(report)
}

/// `BTMENUKILL` (75917–75925 for menus, 76407–76415 for chains): delete the
/// whole custom-mod folder `mods/<sorter>0Menus` or `mods/<sorter>0Chains`.
///
/// Returns `true` when the folder existed and was removed.  The original
/// `YESNO` confirmation prompt is GUI-only; callers must ask the user first.
/// Safety: only the directory exactly named `<sorter><folder>` directly below
/// [`BuildMenuLayout::mods_root`] is ever removed.
pub fn remove_all_custom_assets(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
) -> Result<bool, BuildMenuError> {
    let expected_name = format!("{}{}", layout.sorter_prefix, kind.folder());
    let folder = layout.custom_mod_dir(kind);
    let parent_matches = folder.parent() == Some(layout.mods_root.as_path());
    let name_matches = folder.file_name().and_then(|name| name.to_str()) == Some(&expected_name);
    if !parent_matches || !name_matches {
        return Err(BuildMenuError::Invalid(format!(
            "refusing to delete unexpected custom-mod path {} (expected {} below {})",
            folder.display(),
            expected_name,
            layout.mods_root.display()
        )));
    }
    if !folder.exists() {
        return Ok(false);
    }
    fs::remove_dir_all(&folder).map_err(|source| io_error(&folder, source))?;
    Ok(true)
}

// ---------------------------------------------------------------------------
// ADDGUITEXT / REMOVEGUITEXT / CLEANSTRING helpers
// ---------------------------------------------------------------------------

/// `ADDGUITEXT($MODNAME, $GUID, $TEXT, $ROOT)` (53852–53874).
///
/// For every `$G_LANGUAGE_TEXTFILES` entry below
/// `mods/<sorter><folder>/data/config/gui/`, add
/// `<ModOp Type="add" Path="/TextExport/Texts"><Text><GUID>..</GUID><Text>..</Text></Text></ModOp>`
/// (removing an older entry with the same GUID first).  Only GUIDs at or above
/// `$G_BASEGUIDLOWEST` are added, exactly like the original.
///
/// Fixed defect: if an existing language file has no `<ModOp>` child, the port
/// creates the `/TextExport/Texts` ModOp instead of silently dropping the
/// text.  Returns the number of language files touched (0 for base-game GUIDs
/// or an empty GUID).
pub fn add_gui_text(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    guid: &str,
    text: &str,
) -> Result<usize, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() || !layout.is_mod_guid(guid) {
        return Ok(0);
    }
    let mut touched = 0usize;
    for file_name in &layout.text_files {
        let file_name = file_name.trim();
        if file_name.is_empty() {
            continue;
        }
        let path = layout.custom_text_dir(kind).join(file_name);
        let mut doc = if path.exists() {
            parse_document(&path)?
        } else {
            document_from_modops()?
        };
        let root = root_modops(&doc)?;
        let has_modop = doc
            .children(root)
            .any(|child| doc.node_kind(child) == Some(NodeKind::Element));
        if !has_modop {
            let modop = append_el_attr(
                &mut doc,
                root,
                "ModOp",
                &[("Type", "add"), ("Path", "/TextExport/Texts")],
            )?;
            let _ = modop;
        }
        // Remove older Text entries with the same GUID anywhere below ModOps.
        let mut stale = Vec::new();
        for modop in doc.descendants_named(doc.root(), "ModOp") {
            for text_node in child_elements_named(&doc, modop, "Text") {
                if child_text(&doc, text_node, "GUID").as_deref() == Some(guid) {
                    stale.push(text_node);
                }
            }
        }
        for text_node in stale {
            doc.remove(text_node)?;
        }
        let first_modop = doc.children(root).find(|child| {
            doc.node_kind(*child) == Some(NodeKind::Element) && doc.name(*child) == Some("ModOp")
        });
        let Some(first_modop) = first_modop else {
            continue;
        };
        let text_node = append_el(&mut doc, first_modop, "Text")?;
        append_el_text(&mut doc, text_node, "GUID", guid)?;
        append_el_text(&mut doc, text_node, "Text", text)?;
        write_document(&path, &doc)?;
        touched += 1;
    }
    Ok(touched)
}

/// `REMOVEGUITEXT($MODNAME, $GUID, $ROOT)` (53838–53851): remove
/// `//ModOp/Text[GUID=<guid>]` from every existing language file.
/// Returns the number of modified language files.
pub fn remove_gui_text(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    guid: &str,
) -> Result<usize, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(0);
    }
    let mut touched = 0usize;
    for file_name in &layout.text_files {
        let file_name = file_name.trim();
        if file_name.is_empty() {
            continue;
        }
        let path = layout.custom_text_dir(kind).join(file_name);
        if !path.exists() {
            continue;
        }
        let mut doc = parse_document(&path)?;
        let mut stale = Vec::new();
        for modop in doc.descendants_named(doc.root(), "ModOp") {
            for text_node in child_elements_named(&doc, modop, "Text") {
                if child_text(&doc, text_node, "GUID").as_deref() == Some(guid) {
                    stale.push(text_node);
                }
            }
        }
        if stale.is_empty() {
            continue;
        }
        for text_node in stale {
            doc.remove(text_node)?;
        }
        write_document(&path, &doc)?;
        touched += 1;
    }
    Ok(touched)
}

// ---------------------------------------------------------------------------
// Insert mode, build menu list model and OUTPUTBUILDMENU
// ---------------------------------------------------------------------------

/// Insert position used by the build-menu preview and the new-menu/chain
/// dialogs (`_ISCHECKED($CMENUPOSITION)` / `$G_ME_MENUMODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[repr(u8)]
pub enum InsertMode {
    /// `0`: insert before the selected object (`addPrevSibling`).
    Before = 0,
    /// `1`: insert after the selected object (`addNextSibling`).
    After = 1,
    /// `2`: replace the selected object (`Replace`).
    Replace = 2,
}

impl InsertMode {
    /// Parse the numeric flag stored in a build-menu list row.
    pub fn from_flag(flag: i64) -> Self {
        match flag {
            0 => Self::Before,
            1 => Self::After,
            _ => Self::Replace,
        }
    }

    /// Numeric flag (`0`, `1`, `2`).
    pub const fn flag(self) -> u8 {
        self as u8
    }

    /// AutoIt `CMENUPOSITION`/`PICMENUMODE` cycle: before → after → replace → before.
    pub const fn next(self) -> Self {
        match self {
            Self::Before => Self::After,
            Self::After => Self::Replace,
            Self::Replace => Self::Before,
        }
    }

    /// ModOp `Type` used by [`append_new_menu_xml_part`] /
    /// [`append_new_prodchain_xml_part`] (`addPrevSibling`, `addNextSibling`,
    /// `Replace` — the capitalization used by the AutoIt writers).
    pub const fn command(self) -> &'static str {
        match self {
            Self::Before => "addPrevSibling",
            Self::After => "addNextSibling",
            Self::Replace => "Replace",
        }
    }
}

/// English insert-mode labels used in list rows and the pager caption
/// (`GUI_TRANSLATE("before"|"after"|"replace")`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeLabels {
    /// Label for [`InsertMode::Before`].
    pub before: String,
    /// Label for [`InsertMode::After`].
    pub after: String,
    /// Label for [`InsertMode::Replace`].
    pub replace: String,
}

impl Default for ModeLabels {
    fn default() -> Self {
        Self {
            before: "before".to_owned(),
            after: "after".to_owned(),
            replace: "replace".to_owned(),
        }
    }
}

impl ModeLabels {
    /// Label for a mode.
    pub fn label(&self, mode: InsertMode) -> &str {
        match mode {
            InsertMode::Before => &self.before,
            InsertMode::After => &self.after,
            InsertMode::Replace => &self.replace,
        }
    }
}

/// One row of `LBUILDMENULIST` (`Menu|Pos.|Obj.| | | `).
///
/// The AutoIt code appends these seven `|`-separated fields:
/// menu name, position label, object name, menu GUID, position GUID, flag
/// (`_ISCHECKED($CMENUPOSITION)`), emergency position
/// (`LASTBUTTONPRESSED + G_MENUBUTTONSTART`).  `OUTPUTBUILDMENU` reads columns
/// 4–7 (1-based) as menu GUID, position GUID, flag and emergency position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildMenuRow {
    /// Display name of the host menu (`TEXTFORID(menu_id)`).
    pub menu_name: String,
    /// Insert-mode caption (`before`/`after`/`replace`).
    pub position_label: String,
    /// Display name of the selected object (`TEXTFORID(position_id)`).
    pub object_name: String,
    /// Host menu GUID (column 4).
    pub menu_id: String,
    /// Selected object GUID (column 5, `$BMPOS`).
    pub position_id: String,
    /// Insert mode (column 6).
    pub mode: InsertMode,
    /// 1-based absolute index of the selected object in the loaded menu
    /// (column 7, `$LASTBUTTONPRESSED + $G_MENUBUTTONSTART`; the XPath fallback
    /// `position()`).
    pub emergency_position: i64,
}

/// Model of the `LBUILDMENULIST` rows.
///
/// The native list view has `LVS_SORTASCENDING`, so rows are kept sorted by
/// menu name (case-insensitive, then menu GUID) to make `OUTPUTBUILDMENU`
/// order deterministic.  The Windows control's locale collation is a GUI
/// detail; ordinary GUID-derived names sort identically in English.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildMenuList {
    /// Sorted rows.
    pub rows: Vec<BuildMenuRow>,
}

impl BuildMenuList {
    /// Empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// `BTADDBUILDMENU` (67609–67638): add a row, replacing an existing row
    /// for the same host menu (`_GUICTRLLISTVIEW_FINDINTEXT($LBUILDMENULIST,
    /// $MENUGUID)` then delete it).
    pub fn add_row(&mut self, row: BuildMenuRow) {
        self.rows.retain(|existing| existing.menu_id != row.menu_id);
        self.rows.push(row);
        self.sort();
    }

    fn sort(&mut self) {
        self.rows.sort_by(|left, right| {
            left.menu_name
                .to_lowercase()
                .cmp(&right.menu_name.to_lowercase())
                .then_with(|| left.menu_id.cmp(&right.menu_id))
        });
    }

    /// Remove the row for `menu_id` (the `_GUICTRLLISTVIEW_DELETEITEM` step of
    /// `BTADDBUILDMENU`).  Returns true when a row was removed.
    pub fn remove_menu(&mut self, menu_id: &str) -> bool {
        let before = self.rows.len();
        self.rows.retain(|row| row.menu_id != menu_id);
        self.rows.len() != before
    }

    /// `BTREMOVEBUILDMENU` (67648–67651): remove one row by index.
    pub fn remove_at(&mut self, index: usize) -> bool {
        if index < self.rows.len() {
            self.rows.remove(index);
            true
        } else {
            false
        }
    }

    /// `BTREMOVEALLBUILDMENU` (67645–67647).
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// `__LOADPUBLICXML` / `CHECKBUILDMENU` seed rows (60321–60331): one
    /// `replace` row per menu returned by [`menus_using`], with the selected
    /// object already contained in the menu.
    pub fn from_menus_using(
        menus: &[String],
        object_guid: &str,
        names: &NameTable,
        labels: &ModeLabels,
    ) -> Self {
        let mut list = Self::new();
        let object_guid = object_guid.trim();
        if object_guid.is_empty() {
            return list;
        }
        let object_name = names.text_for_id(object_guid);
        for menu in menus {
            let menu = menu.trim();
            if menu.is_empty() {
                continue;
            }
            list.rows.push(BuildMenuRow {
                menu_name: names.text_for_id(menu),
                position_label: labels.label(InsertMode::Replace).to_owned(),
                object_name: object_name.clone(),
                menu_id: menu.to_owned(),
                position_id: object_guid.to_owned(),
                mode: InsertMode::Replace,
                emergency_position: 1,
            });
        }
        list.sort();
        list
    }
}

/// Result of [`output_build_menu`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildMenuOutput {
    /// ModOp XML lines written by `OUTPUTBUILDMENU` (empty when no row emits).
    pub xml: String,
    /// `$MENUSTRING` (`mode;menu;position;cursor` entries joined by `;`, no
    /// trailing separator).
    pub menu_string: String,
    /// Number of rows that emitted at least one ModOp.
    pub rows_written: usize,
}

fn insert_item_path(position_id: &str, emergency_position: i64) -> String {
    let emergency = if emergency_position <= 0 {
        1
    } else {
        emergency_position
    };
    format!(
        "/Values/ConstructionCategory/BuildingList/Item[Building={position_id} or (position()={emergency} and (not(../Item[Building='{position_id}'])))]"
    )
}

fn replace_building_comment() -> &'static str {
    "<!-- replace building: first add object BEFORE building (if building does not exist, place it at the selected position) then add/remove target guid -->"
}

/// `OUTPUTBUILDMENU($OUTFILE, $GUID, $CHAINGUID = "")` (54533–54612).
///
/// Converts the build-menu list rows into `Item` insertion ModOps for the
/// export flow (product/farm/factory/item exports).  Returns the XML text the
/// original writes to `$OUTFILE` plus the `$MENUSTRING` stored in the
/// `ModToolMenu` tag by [`crate`]-external export code.
///
/// Parameters:
/// * `object_guid` — `$GUID`, the object being exported.
/// * `chain_guid` — `$CHAINGUID`, the production chain created during the
///   same export, if any.  For a row whose host menu is an original
///   (`menu_id < $G_BASEGUIDLOWEST`) the chain GUID is inserted instead of the
///   object GUID, as in the original condition.
/// * `cursor_position` — `$LASTBUTTONPRESSED + $G_MENUBUTTONSTART` of the
///   current preview (stored in `$MENUSTRING`; 0 when none).
/// * `layout` — supplies `$G_BASEGUIDLOWEST`.
///
/// Fixed defect: the AutoIt code overwrote `$GUID` with `$CHAINGUID` and kept
/// using the chain GUID for later rows; here the effective GUID is recomputed
/// per row.  `EMERGENCYPOS` is clamped to at least 1 like the original
/// `If $EMERGENCYPOS = 0 Then $EMERGENCYPOS = 1`.
///
/// The dead menu lookup the original performs with `_XMLFILEOPEN`/`_XMLGETVALUE`
/// (lines 54550–54564) has no effect on the output and is omitted.
pub fn output_build_menu(
    list: &BuildMenuList,
    object_guid: &str,
    chain_guid: Option<&str>,
    cursor_position: i64,
    layout: &BuildMenuLayout,
) -> Result<BuildMenuOutput, BuildMenuError> {
    let object_guid = validate_token(object_guid, "object GUID")?;
    let chain_guid = chain_guid
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "0");
    if let Some(chain) = chain_guid {
        validate_token(chain, "chain GUID")?;
    }
    let mut output = BuildMenuOutput::default();
    let mut menu_string = String::new();
    for row in &list.rows {
        let menu_id = validate_token(&row.menu_id, "menu GUID")?;
        let position_id = validate_token(&row.position_id, "position GUID")?;
        let effective = if layout.is_mod_guid(&menu_id) {
            object_guid.as_str()
        } else {
            chain_guid.unwrap_or(object_guid.as_str())
        };
        let emergency = if row.emergency_position <= 0 {
            1
        } else {
            row.emergency_position
        };
        let path = insert_item_path(&position_id, emergency);
        match row.mode {
            InsertMode::Before | InsertMode::After => {
                let op_type = if row.mode == InsertMode::Before {
                    "addPrevSibling"
                } else {
                    "addNextSibling"
                };
                let command = if row.mode == InsertMode::Before {
                    "prev"
                } else {
                    "next"
                };
                output.xml.push_str(&format!(
                    "<ModOp Type=\"{op_type}\" GUID='{menu_id}' Path=\"{path}\">\n<!-- Build Menu -->\n<Item>\n<Building>{effective}</Building>\n</Item>\n</ModOp>\n"
                ));
                menu_string.push_str(&format!(
                    "{command};{menu_id};{position_id};{cursor_position};"
                ));
                output.rows_written += 1;
            }
            InsertMode::Replace => {
                if position_id == effective {
                    continue;
                }
                let replace_path = format!(
                    "/Values/ConstructionCategory/BuildingList/Item[Building='{position_id}']"
                );
                output.xml.push('\n');
                output.xml.push_str(replace_building_comment());
                output.xml.push('\n');
                output.xml.push_str(&format!(
                    "<ModOp Type=\"addPrevSibling\" GUID='{menu_id}' Path=\"{path}\">\n<Item>\n<Building>{effective}</Building>\n</Item>\n</ModOp>\n"
                ));
                output.xml.push_str(&format!(
                    "<ModOp Type=\"addPrevSibling\" GUID='{menu_id}' Path=\"/Values/ConstructionCategory/BuildingList/Item[1]\">\n<Item>\n<Building>{position_id}</Building>\n</Item>\n</ModOp>\n"
                ));
                output.xml.push_str(&format!(
                    "<ModOp Type=\"remove\" GUID='{menu_id}' Path=\"{replace_path}\" />\n\n"
                ));
                menu_string.push_str(&format!(
                    "replace;{menu_id};{position_id};{cursor_position};"
                ));
                output.rows_written += 1;
            }
        }
    }
    output.menu_string = menu_string
        .strip_suffix(';')
        .unwrap_or(&menu_string)
        .to_owned();
    Ok(output)
}

/// `OUTPUTPOOLLISTS($OUTFILE, $GUID)` (54474–54493).
///
/// `rows` are the `LTARGETLIST` rows; the third list-view column
/// (`$NEXTLIST[2]`, modelled as [`PoolListRow::guid`]) is the target GUID.
/// The original returns without writing anything when the list is empty or a
/// row has fewer than two columns (represented here by an empty `guid`).
/// Each non-empty target list emits one `add` ModOp appending all target
/// GUIDs to `/Values/ItemEffectTargetPool/EffectTargetGUIDs` and the object
/// GUID itself to the pool list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PoolListRow {
    /// Column 1 (`$NEXTLIST[1]`, display name).
    pub name: String,
    /// Column 2 (`$NEXTLIST[2]`, target GUID).
    pub guid: String,
}

/// Output of [`output_pool_lists`].
pub fn output_pool_lists(rows: &[PoolListRow], object_guid: &str) -> Option<String> {
    let object_guid = object_guid.trim();
    if rows.is_empty() || object_guid.is_empty() {
        return None;
    }
    if rows.iter().any(|row| row.guid.trim().is_empty()) {
        return None;
    }
    let guids = rows
        .iter()
        .map(|row| row.guid.trim())
        .collect::<Vec<_>>()
        .join(",");
    let mut out = String::new();
    out.push_str(&format!(
        "<ModOp Type=\"add\" GUID='{guids}' Path=\"/Values/ItemEffectTargetPool/EffectTargetGUIDs\">\n"
    ));
    out.push_str("<!-- Pool Lists -->\n");
    out.push_str("<Item>\n");
    out.push_str(&format!("<GUID>{object_guid}</GUID>\n"));
    out.push_str("</Item>\n");
    out.push_str("</ModOp>\n");
    Some(out)
}

// ---------------------------------------------------------------------------
// Menu editor model (MENUSHOWSELECTED / UPDATEMENUPREVIEW / CHECKBUILDMENU data)
// ---------------------------------------------------------------------------

/// `MENUSHOWSELECTED` (67176–67198) viewport computation.
///
/// Returns the 0-based index of the first item shown in the 15-button page.
/// The original already centres a selection beyond the first page (the
/// selected item lands on button 8); it then clamped the page start against
/// the item *count* rather than the last valid page start.  The port clamps to
/// `0..=len - 15` so the page is always full when the menu is large enough.
pub fn menu_show_selected(selected_index: Option<usize>, loaded_len: usize) -> usize {
    let Some(selected) = selected_index else {
        return 0;
    };
    if loaded_len == 0 || selected <= BUILD_MENU_BUTTONS {
        return 0;
    }
    let max_start = loaded_len.saturating_sub(BUILD_MENU_BUTTONS);
    selected
        .saturating_sub(BUILD_MENU_BUTTONS / 2 + 1)
        .min(max_start)
}

/// Kind of entry shown in a preview slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PreviewSlotKind {
    /// Unfilled slot.
    Empty,
    /// A menu item loaded from the menu database.
    MenuItem,
    /// The current object inserted before/after the selected item.
    Inserted,
    /// The current object replacing the selected item.
    Replacement,
}

/// One of the 15 preview buttons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewSlot {
    /// 1-based button index (`$MENUARR[1..15]`).
    pub slot: usize,
    /// GUID shown in the slot (empty for unfilled slots).
    pub guid: String,
    /// What the slot represents.
    pub kind: PreviewSlotKind,
}

/// Pure data result of `UPDATEMENUPREVIEW` (67215–67414).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MenuPreview {
    /// Current menu GUID.
    pub menu_id: String,
    /// 0-based index of the first menu item displayed (clamped).
    pub page_start: usize,
    /// Fifteen slots in display order.
    pub slots: Vec<PreviewSlot>,
    /// Button index (1..=15) of the inserted/replacement object, if visible.
    pub marker_position: Option<usize>,
    /// Button index of the selected menu item after the insertion/replacement.
    pub selected_slot: Option<usize>,
    /// True when the previous-page button is enabled (`G_MENUBUTTONSTART > 0`).
    pub can_page_prev: bool,
    /// True when the next-page button is enabled.
    pub can_page_next: bool,
    /// True when `current_object` is already contained in the loaded menu
    /// (`$ISCONTAINED` in `UPDATEMENUPREVIEW`, 67336–67343).
    pub contains_object: bool,
    /// Number of loaded menu items.
    pub loaded_len: usize,
}

/// Compose the 15-button preview page (`UPDATEMENUPREVIEW` data part).
///
/// `selected_index` is the 1-based absolute index of the selected item in
/// `loaded_menu`; `page_start` is the 0-based first visible item.  When
/// `insert_enabled` is true (`G_MENUMODE < 3`) and an object is selected, the
/// object is inserted before/after or replaces the selected item for display.
/// This is the intended behaviour of lines 67215–67414 with the inconsistent
/// absolute/page-relative bookkeeping fixed; the object is drawn on the page
/// only when its slot lies within 1..=15.
pub fn compose_menu_preview(
    menu_id: &str,
    loaded_menu: &[String],
    page_start: usize,
    selected_index: Option<usize>,
    mode: InsertMode,
    insert_enabled: bool,
    current_object: &str,
) -> MenuPreview {
    let loaded_len = loaded_menu.len();
    let max_start = loaded_len.saturating_sub(BUILD_MENU_BUTTONS);
    let start = page_start.min(max_start);
    let selected = selected_index.filter(|index| *index >= 1 && *index <= loaded_len);
    let mut sequence: Vec<(String, PreviewSlotKind)> = loaded_menu
        .iter()
        .map(|guid| (guid.clone(), PreviewSlotKind::MenuItem))
        .collect();
    let mut marker_position = None;
    let mut selected_slot = selected.map(|index| index - start);
    if insert_enabled && selected.is_some() && !current_object.trim().is_empty() {
        let selected = selected.unwrap_or(0);
        let relative = selected - start;
        if (1..=BUILD_MENU_BUTTONS).contains(&relative) {
            match mode {
                InsertMode::Before => {
                    sequence.insert(
                        selected - 1,
                        (current_object.to_owned(), PreviewSlotKind::Inserted),
                    );
                    marker_position = Some(relative);
                    selected_slot = Some(relative + 1);
                }
                InsertMode::After => {
                    if relative < BUILD_MENU_BUTTONS {
                        let position = selected.min(sequence.len());
                        sequence.insert(
                            position,
                            (current_object.to_owned(), PreviewSlotKind::Inserted),
                        );
                        marker_position = Some(relative + 1);
                    }
                }
                InsertMode::Replace => {
                    if let Some(entry) = sequence.get_mut(selected - 1) {
                        *entry = (current_object.to_owned(), PreviewSlotKind::Replacement);
                        marker_position = Some(relative);
                    }
                }
            }
        }
    }
    let slots = (0..BUILD_MENU_BUTTONS)
        .map(|offset| {
            let index = start + offset;
            let (guid, kind) = sequence
                .get(index)
                .cloned()
                .unwrap_or_else(|| (String::new(), PreviewSlotKind::Empty));
            PreviewSlot {
                slot: offset + 1,
                guid,
                kind,
            }
        })
        .collect();
    let selected_slot = selected_slot.filter(|slot| *slot >= 1 && *slot <= BUILD_MENU_BUTTONS);
    MenuPreview {
        menu_id: menu_id.to_owned(),
        page_start: start,
        slots,
        marker_position,
        selected_slot,
        can_page_prev: start > 0,
        can_page_next: start + BUILD_MENU_BUTTONS < loaded_len,
        contains_object: !current_object.trim().is_empty()
            && loaded_menu.iter().any(|guid| guid == current_object.trim()),
        loaded_len,
    }
}

/// Backend state of the build-menu preview (`CHECKBUILDMENU` /
/// `UPDATEMENUPREVIEW`).
///
/// The editor keeps an absolute 1-based `selected_index` and a 0-based
/// `page_start`.  All methods are pure data operations; the native GUI renders
/// `preview().slots` into the 15 bitmap buttons, displays
/// `preview().marker_position` with `menumarker.bmp`, enables the paging
/// arrows from `can_page_prev`/`can_page_next`, and paints insert-mode icons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildMenuEditor {
    /// GUID of the menu loaded into the preview.
    pub menu_id: String,
    /// Ordered GUIDs loaded from the menu database (already icon-filtered).
    pub loaded_menu: Vec<String>,
    /// 0-based index of the first visible item.
    pub page_start: usize,
    /// 1-based absolute index of the selected item, if any.
    pub selected_index: Option<usize>,
    /// Insert mode (`_ISCHECKED($CMENUPOSITION)`).
    pub mode: InsertMode,
    /// Whether insertion/replacement is active (`CBUILDMENUMODE` checked,
    /// `$G_MENUMODE < 3`).
    pub insert_enabled: bool,
    /// Object that would be inserted (`$IGUID`, `$G_CURCHAIN` or a clicked
    /// menu button; set by the caller).
    pub current_object: String,
}

impl Default for BuildMenuEditor {
    fn default() -> Self {
        Self {
            menu_id: String::new(),
            loaded_menu: Vec::new(),
            page_start: 0,
            selected_index: None,
            mode: InsertMode::After,
            insert_enabled: true,
            current_object: String::new(),
        }
    }
}

impl BuildMenuEditor {
    /// Create an empty editor with the default insert mode (`after`, enabled).
    pub fn new() -> Self {
        Self::default()
    }

    /// `UPDATEMENUPREVIEW(..., $START = 1)`: reset the viewport and centre the
    /// selection beyond the first page.
    pub fn show_selected(&mut self) -> MenuPreview {
        self.page_start = menu_show_selected(self.selected_index, self.loaded_menu.len());
        self.preview()
    }

    /// Load a menu from the merged database (`LOADMENU` + reset selection/page),
    /// as `CHECKBUILDMENU` does when a list row is selected (67529–67539).
    pub fn load_menu(
        &mut self,
        menu_file: &Path,
        menu_id: &str,
        icons: &IconTable,
    ) -> Result<MenuPreview, BuildMenuError> {
        self.menu_id = menu_id.trim().to_owned();
        self.loaded_menu = load_menu_from_db(menu_file, menu_id, icons)?;
        self.selected_index = None;
        self.page_start = 0;
        Ok(self.preview())
    }

    /// Replace the loaded menu items without touching the filesystem (useful
    /// for GUI callers that already loaded the database).
    pub fn set_loaded_menu(&mut self, menu_id: &str, items: Vec<String>) {
        self.menu_id = menu_id.trim().to_owned();
        self.loaded_menu = items;
        self.selected_index = None;
        self.page_start = 0;
    }

    /// Select an item by 1-based absolute index (or clear the selection).
    pub fn select(&mut self, index: Option<usize>) {
        self.selected_index = index.filter(|value| *value >= 1 && *value <= self.loaded_menu.len());
    }

    /// Select the first item with `guid`; returns true when found.
    pub fn select_by_guid(&mut self, guid: &str) -> bool {
        if let Some(position) = self.loaded_menu.iter().position(|item| item == guid.trim()) {
            self.selected_index = Some(position + 1);
            true
        } else {
            false
        }
    }

    /// Select the item shown in a 1-based preview slot of the current page.
    pub fn select_slot(&mut self, slot: usize) -> Option<String> {
        if !(1..=BUILD_MENU_BUTTONS).contains(&slot) {
            return None;
        }
        let index = self.page_start + slot;
        let guid = self.loaded_menu.get(index - 1).cloned()?;
        self.selected_index = Some(index);
        Some(guid)
    }

    /// Item currently shown in a 1-based preview slot (before injection).
    pub fn item_at_slot(&self, slot: usize) -> Option<&str> {
        if !(1..=BUILD_MENU_BUTTONS).contains(&slot) {
            return None;
        }
        self.loaded_menu
            .get(self.page_start + slot - 1)
            .map(String::as_str)
    }

    /// `BTPREVMENU`/`BTNEXTMENU` paging: move the page window by `delta`
    /// items, clamped to the valid page range.  The absolute selection is
    /// preserved, so its button moves consistently with the page.
    pub fn page_by(&mut self, delta: i32) -> MenuPreview {
        let max_start = self.loaded_menu.len().saturating_sub(BUILD_MENU_BUTTONS);
        let next = (self.page_start as i64 + i64::from(delta)).clamp(0, max_start as i64);
        self.page_start = next as usize;
        self.preview()
    }

    /// Cycle the insert mode (`PICMENUMODE`/`CMENUPOSITION`, 67652–67677).
    pub fn cycle_mode(&mut self) -> InsertMode {
        self.mode = self.mode.next();
        self.mode
    }

    /// `CBUILDMENUMODE` toggle (67594–67603): enabled = insert mode 0/1/2,
    /// disabled = `$G_MENUMODE = 3` (preview only, marker hidden).
    pub fn set_insert_enabled(&mut self, enabled: bool) {
        self.insert_enabled = enabled;
    }

    /// Current preview page (pure `UPDATEMENUPREVIEW` result).
    pub fn preview(&self) -> MenuPreview {
        compose_menu_preview(
            &self.menu_id,
            &self.loaded_menu,
            self.page_start,
            self.selected_index,
            self.mode,
            self.insert_enabled,
            &self.current_object,
        )
    }

    /// `BTADDBUILDMENU` (67609–67638) data part: turn the current selection
    /// into a [`BuildMenuRow`] and add it to `list`.
    ///
    /// The row is only added when a menu is loaded, an item is selected, the
    /// item is at or before the selected page position and has a display name
    /// (`TEXTFORID($BMPOS) <> $BMPOS`).  The existing row for the same menu
    /// GUID is replaced.
    pub fn add_to_list(
        &self,
        list: &mut BuildMenuList,
        names: &NameTable,
        labels: &ModeLabels,
    ) -> bool {
        let Some(selected) = self.selected_index else {
            return false;
        };
        let Some(position_id) = self.loaded_menu.get(selected - 1) else {
            return false;
        };
        let position_id = position_id.trim();
        let menu_id = self.menu_id.trim();
        if menu_id.is_empty() || position_id.is_empty() {
            return false;
        }
        let text = names.text_for_id(position_id);
        if text.is_empty() || text == position_id {
            return false;
        }
        list.add_row(BuildMenuRow {
            menu_name: names.text_for_id(menu_id),
            position_label: labels.label(self.mode).to_owned(),
            object_name: text,
            menu_id: menu_id.to_owned(),
            position_id: position_id.to_owned(),
            mode: self.mode,
            emergency_position: selected as i64,
        });
        true
    }
}

/// `UPDATEDECALOPTION` (67449–67456) predicate: the decal checkbox is enabled
/// only when the terrain combo box selection is greater than zero.
pub const fn decal_option_enabled(terrain_selection: i64) -> bool {
    terrain_selection > 0
}

// ---------------------------------------------------------------------------
// Stand-alone construction-menu pager (BMLOAD / BMUPDATE / BMSCROLL)
// ---------------------------------------------------------------------------

/// One button of the 18-button pager in `CREATEBUILDMENUGUI` (`BMUPDATE`,
/// 78156–78204).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BmSlot {
    /// 1-based button index (`$BMBUTTONS[1..18]`).
    pub slot: usize,
    /// 1-based index in the resolved entry list.
    pub entry_index: usize,
    /// GUID shown in the button.
    pub guid: String,
    /// Display name (`TEXTFORID`).
    pub name: String,
    /// Template of the asset (`MODGETTEMPLATE`), used for the top marker:
    /// `ProductionChain` → `bt_prodchain.bmp`, `ConstructionCategory` →
    /// `bt_buildmenu.bmp`.
    pub template: Option<String>,
}

/// Result of `BMUPDATE` (78156–78204).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BmPage {
    /// Requested 0-based start offset (clamped to the valid range).
    pub start: usize,
    /// Up to 18 visible buttons; unfilled buttons are omitted (the GUI paints
    /// `bt_empty_default.bmp` for the remainder).
    pub slots: Vec<BmSlot>,
    /// Number of entries skipped because they had no display name.
    pub skipped_unnamed: usize,
}

/// Clamp a start offset for [`bm_update`].
pub fn bm_clamp_start(start: i64, total_entries: usize) -> usize {
    let max_start = total_entries.saturating_sub(BM_BUTTONS - 1);
    start.clamp(0, max_start as i64) as usize
}

/// `BMUPDATE($GUI, $START, $QUICK = 0)` (78156–78204) data part.
///
/// Shows up to [`BM_BUTTONS`] (18) entries starting at 0-based `start`
/// (`$S`).  Entries without a display name (`TEXTFORID(id) == id`) are
/// skipped and the window advances, exactly like the original loop; the
/// `$QUICK` flag only suppressed tooltip/template sprite updates while
/// scrolling, so template lookup is always populated here.
pub fn bm_update(
    entries: &[String],
    start: usize,
    names: &NameTable,
    assets: &AssetFiles,
) -> Result<BmPage, BuildMenuError> {
    let start = start.min(entries.len());
    let mut page = BmPage {
        start,
        slots: Vec::new(),
        skipped_unnamed: 0,
    };
    let mut cursor = start;
    while page.slots.len() < BM_BUTTONS && cursor < entries.len() {
        let guid = &entries[cursor];
        cursor += 1;
        let name = names.text_for_id(guid);
        if name.is_empty() || name == *guid {
            page.skipped_unnamed += 1;
            continue;
        }
        let template = assets.template(guid)?;
        page.slots.push(BmSlot {
            slot: page.slots.len() + 1,
            entry_index: cursor,
            guid: guid.clone(),
            name,
            template,
        });
    }
    Ok(page)
}

/// Result of [`bm_scroll`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ScrollOutcome {
    /// New 0-based start offset.
    pub start: usize,
    /// True when the offset changed.
    pub changed: bool,
}

/// `BMSCROLL(&$BMSTART, $GUI, $DELTA = 0)` (78229–78240).
///
/// Adds `delta` to the 0-based start offset, clamped to
/// `0..=max(0, total_entries - (BM_BUTTONS - 1))`, and reports the new offset.
/// The original did not repaint when the value was clamped and could produce
/// a negative offset; callers here repaint whenever `changed` is true (or
/// unconditionally).
pub fn bm_scroll(start: usize, delta: i32, total_entries: usize) -> ScrollOutcome {
    let clamped = bm_clamp_start(start as i64 + i64::from(delta), total_entries);
    ScrollOutcome {
        start: clamped,
        changed: clamped != start,
    }
}

/// `BMREFRESHLABEL` (78547–78561) text part: caption under the selected
/// pager button.
///
/// `mode = 0` → `Insert {object} before {button} in menu {menu}`;
/// `mode = 1` → `Insert {object} after {button} in menu {menu}`;
/// `mode = 2` → `Replace {button} in menu {menu} with {object}`.
/// `insert_mode` values outside 0..=2 follow the AutoIt `Else` branch
/// (treated as replace).  `button_guid` is empty when no button was clicked
/// yet (`$BMLASTBUTTON = 0`), in which case `TEXTFORID("")` is empty.
pub fn bm_refresh_label_text(
    insert_mode: u8,
    object_guid: &str,
    button_guid: &str,
    menu_guid: &str,
    names: &NameTable,
) -> String {
    let object = names.text_for_id(object_guid);
    let button = names.text_for_id(button_guid);
    let menu = names.text_for_id(menu_guid);
    match insert_mode {
        0 => format!("Insert {object} before {button} in menu {menu}"),
        1 => format!("Insert {object} after {button} in menu {menu}"),
        _ => format!("Replace {button} in menu {menu} with {object}"),
    }
}

// ---------------------------------------------------------------------------
// 36-tile slot model for the new-menu / new-chain dialogs
// ---------------------------------------------------------------------------

/// Result of [`new_menu_btn_load`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MenuAssetLoad {
    /// GUID returned by `NEWMENUBTN_LOAD`: `Some(guid)` when the loader returns
    /// the GUID, `None` when the file is missing or the icon is missing
    /// (`NEWMENUBTN_LOAD` returns 0 in those cases).
    pub loaded_guid: Option<String>,
    /// True when the asset had a `ConstructionCategory/BuildingList` with at
    /// least one item.
    pub has_building_list: bool,
    /// `Values/Standard/IconFilename`, when present.
    pub icon_filename: Option<String>,
    /// True when the building list exists but `IconFilename` is missing; the
    /// slots are still filled, like the AutoIt code before it returns 0.
    pub missing_icon_filename: bool,
    /// Number of menu entries that did not fit into the slot array (fixed
    /// overflow behaviour).
    pub truncated_items: usize,
}

/// `NEWMENUBTN_DELETE($MENUBTN, $BTN, $NUMENTRIES)` (75267–75279).
///
/// Removes one tile by its 1-based slot index, shifting later tiles left and
/// clearing the last slot.  Returns true when the slot index was valid.
pub fn new_menu_btn_delete(slots: &mut [String], slot: usize) -> bool {
    let count = slots.len();
    if slot == 0 || slot > count {
        return false;
    }
    for index in slot..count {
        slots[index - 1] = slots[index].clone();
    }
    slots[count - 1].clear();
    true
}

/// `NEWMENUBTN_INSERT($MENUBTN, $POS, $NUMENTRIES, $ITEM = "")` (75280–75304).
///
/// Inserts `item` at the first free tile at or before `pos`, or directly at
/// `pos` when that tile is occupied (moving the old tile right), shifting
/// later tiles right and keeping the tile list compact.  The original calls
/// `QUICKLOAD` when `item` is empty; interactive selection is GUI-only, so an
/// empty `item` returns false here.
///
/// Fixed defect: the AutoIt code wrote the new item at `POS - 1` after
/// incrementing `POS`, which overwrote the last non-empty tile when the target
/// slot was empty.  This port keeps the compact-list intent (append after the
/// last occupied tile) while inserting *before* an occupied target tile, as
/// required by the drag/move workflow in `CREATENEWMENU` (75850–75867).
pub fn new_menu_btn_insert(slots: &mut [String], pos: usize, item: &str) -> bool {
    let count = slots.len();
    if count == 0 || item.is_empty() {
        return false;
    }
    let pos = pos.min(count);
    let target = if pos >= 1 && !slots[pos - 1].is_empty() {
        pos
    } else {
        let mut cursor = pos;
        while cursor > 0 && slots[cursor - 1].is_empty() {
            cursor -= 1;
        }
        (cursor + 1).min(count)
    };
    for index in (target..=count).rev() {
        let source = if index >= 2 {
            slots[index - 2].clone()
        } else {
            String::new()
        };
        slots[index - 1] = source;
    }
    slots[target - 1] = item.to_owned();
    true
}

/// `NEWMENUBTN_MOVE($MENUBTN, $POS1, $POS2, $NUMENTRIES)` (75305–75314).
///
/// Moves the tile at 1-based `pos1` to `pos2` by inserting its value and then
/// deleting the now-shifted source tile.  Returns false for invalid indices or
/// an empty source tile (the original would open the object chooser, which is
/// GUI-only).
pub fn new_menu_btn_move(slots: &mut [String], pos1: usize, pos2: usize) -> bool {
    let count = slots.len();
    if pos1 == 0 || pos1 > count || pos2 == 0 || pos2 > count {
        return false;
    }
    let item = slots[pos1 - 1].clone();
    if item.is_empty() {
        return false;
    }
    if !new_menu_btn_insert(slots, pos2, &item) {
        return false;
    }
    let delete_position = if pos1 > pos2 { pos1 + 1 } else { pos1 };
    if delete_position <= count {
        new_menu_btn_delete(slots, delete_position);
    }
    true
}

/// `NEWMENUBTN_LOAD($GUID, $MENUBTN, $NUMENTRIES)` (75315–75340).
///
/// Resolves the asset wrapper for `guid`, fills `slots` with the menu's
/// `BuildingList` entries, clears the remaining tiles and verifies
/// `Values/Standard/IconFilename`.  Slot overflow is clamped (fixed defect)
/// and reported in [`MenuAssetLoad::truncated_items`].
///
/// Behaviour matched to the original:
/// * missing file ⇒ no slot change, `loaded_guid = None`;
/// * file present but no matching asset / no building list ⇒ all slots
///   cleared, `loaded_guid = Some(guid)`;
/// * building list present but `IconFilename` missing ⇒ slots filled,
///   `missing_icon_filename = true`, `loaded_guid = None`.
pub fn new_menu_btn_load(
    assets: &AssetFiles,
    guid: &str,
    slots: &mut [String],
) -> Result<MenuAssetLoad, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(MenuAssetLoad::default());
    }
    let Some(doc) = assets.document(guid)? else {
        return Ok(MenuAssetLoad::default());
    };
    let count = slots.len();
    let asset = find_assets(&doc, guid).into_iter().next();
    let Some(asset) = asset else {
        for slot in slots.iter_mut() {
            slot.clear();
        }
        return Ok(MenuAssetLoad {
            loaded_guid: Some(guid.to_owned()),
            ..MenuAssetLoad::default()
        });
    };
    let has_building_list = doc
        .find_path(asset, &["Values", "ConstructionCategory", "BuildingList"])
        .is_some();
    let items = menu_buildings_of_asset(&doc, asset);
    if !has_building_list || items.is_empty() {
        for slot in slots.iter_mut() {
            slot.clear();
        }
        return Ok(MenuAssetLoad {
            loaded_guid: Some(guid.to_owned()),
            ..MenuAssetLoad::default()
        });
    }
    let mut truncated = 0usize;
    for (index, item) in items.iter().enumerate() {
        if index < count {
            slots[index] = item.clone();
        } else {
            truncated += 1;
        }
    }
    for slot in slots.iter_mut().skip(items.len().min(count)) {
        slot.clear();
    }
    let icon = path_text(&doc, asset, &["Values", "Standard", "IconFilename"]);
    if icon.is_none() {
        return Ok(MenuAssetLoad {
            loaded_guid: None,
            has_building_list: true,
            icon_filename: None,
            missing_icon_filename: true,
            truncated_items: truncated,
        });
    }
    Ok(MenuAssetLoad {
        loaded_guid: Some(guid.to_owned()),
        has_building_list: true,
        icon_filename: icon,
        missing_icon_filename: false,
        truncated_items: truncated,
    })
}

// ---------------------------------------------------------------------------
// Production-chain tier model (GETPRODCHAINMODE / NEWPRODCHAIN_LOAD /
// PRODCHAINSWITCHMODE / NEWPRODCHAINFILEXMLPART)
// ---------------------------------------------------------------------------

/// Production-chain layout selected by the number of `Tier1/Item` children
/// (`$MODE`: 0 = 2×2×2 tree, 1 = 3×2 tree).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[repr(u8)]
pub enum ChainMode {
    /// `$MODE = 0`: one output building, 2 tier-1, 4 tier-2 and 8 tier-3 slots.
    Binary = 0,
    /// `$MODE = 1`: one output building, 3 tier-1 and 6 tier-2 slots, no tier-3.
    Ternary = 1,
}

impl ChainMode {
    /// Number of tier-1 slots: 2 (`Binary`) or 3 (`Ternary`).
    pub const fn tier1_len(self) -> usize {
        match self {
            Self::Binary => 2,
            Self::Ternary => 3,
        }
    }

    /// Number of tier-2 slots: 4 (`Binary`) or 6 (`Ternary`).
    pub const fn tier2_len(self) -> usize {
        match self {
            Self::Binary => 4,
            Self::Ternary => 6,
        }
    }

    /// Number of tier-3 slots: 8 (`Binary`) or 0 (`Ternary`).
    pub const fn tier3_len(self) -> usize {
        match self {
            Self::Binary => 8,
            Self::Ternary => 0,
        }
    }

    /// Select the layout from the number of `Tier1/Item` nodes
    /// (`GETPRODCHAINMODE`: exactly 3 ⇒ `Ternary`, anything else ⇒ `Binary`).
    pub const fn from_tier1_count(count: usize) -> Self {
        if count == 3 {
            Self::Ternary
        } else {
            Self::Binary
        }
    }
}

/// Slot model of the new-production-chain dialog.
///
/// The AutoIt code keeps four 1..8 button arrays (`$TIER0` … `$TIER3`); the
/// XML writer maps them as:
///
/// * `tier0[0]` → `ProductionChain/Building`;
/// * `tier1[x - 1]` → `Tier1/Item[x]/Building`;
/// * `tier2[(y - 1) + (x - 1) * 2]` → `Tier1/Item[x]/Tier2/Item[y]/Building`;
/// * `tier3[(z - 1) + (x - 1) * 4 + (y - 1) * 2]` →
///   `Tier1/Item[x]/Tier2/Item[y]/Tier3/Item[z]/Building` (binary mode only).
///
/// This is the same row-major mapping as `NEWPRODCHAIN_LOAD` (75388–75396,
/// 75416–75420) and `NEWPRODCHAINFILEXMLPART` (75462–75493), with the
/// unused slots always empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TierSlots {
    /// Current chain layout.
    pub mode: ChainMode,
    /// Output building (`Building` directly below `ProductionChain`).
    pub tier0: String,
    /// Up to 3 tier-1 buildings (indices `x - 1`).
    pub tier1: [String; 3],
    /// Up to 6 tier-2 buildings (indices `(y - 1) + (x - 1) * 2`).
    pub tier2: [String; 6],
    /// Up to 8 tier-3 buildings (indices `(z - 1) + (x - 1) * 4 + (y - 1) * 2`).
    pub tier3: [String; 8],
}

impl Default for TierSlots {
    fn default() -> Self {
        Self::new(ChainMode::Binary)
    }
}

impl TierSlots {
    /// Empty slots for `mode`.
    pub fn new(mode: ChainMode) -> Self {
        Self {
            mode,
            tier0: String::new(),
            tier1: std::array::from_fn(|_| String::new()),
            tier2: std::array::from_fn(|_| String::new()),
            tier3: std::array::from_fn(|_| String::new()),
        }
    }

    /// `PRODCHAINSWITCHMODE` (76043–76110) data part: switch layout and clear
    /// every slot (the original cleared all eight buttons of each tier).
    pub fn switch_mode(&mut self, mode: ChainMode) {
        *self = Self::new(mode);
    }

    /// Clear all slot values without changing the mode.
    pub fn clear(&mut self) {
        let mode = self.mode;
        *self = Self::new(mode);
    }

    /// Active tier-1 slots for the current mode.
    pub fn tier1_active(&self) -> &[String] {
        &self.tier1[..self.mode.tier1_len()]
    }

    /// Active tier-2 slots for the current mode.
    pub fn tier2_active(&self) -> &[String] {
        &self.tier2[..self.mode.tier2_len()]
    }

    /// Active tier-3 slots for the current mode (empty in ternary mode).
    pub fn tier3_active(&self) -> &[String] {
        &self.tier3[..self.mode.tier3_len()]
    }

    /// Set the building for tier 1 slot `x` (1-based) if it exists.
    pub fn set_tier1(&mut self, x: usize, guid: &str) -> bool {
        if x >= 1 && x <= self.mode.tier1_len() {
            self.tier1[x - 1] = guid.to_owned();
            true
        } else {
            false
        }
    }

    /// Set the building for tier 2 slot `(x, y)` (1-based) if it exists.
    pub fn set_tier2(&mut self, x: usize, y: usize, guid: &str) -> bool {
        if (1..=self.mode.tier1_len()).contains(&x) && (1..=2).contains(&y) {
            self.tier2[(y - 1) + (x - 1) * 2] = guid.to_owned();
            true
        } else {
            false
        }
    }

    /// Set the building for tier 3 slot `(x, y, z)` (1-based) if it exists.
    pub fn set_tier3(&mut self, x: usize, y: usize, z: usize, guid: &str) -> bool {
        if self.mode == ChainMode::Binary
            && (1..=2).contains(&x)
            && (1..=2).contains(&y)
            && (1..=2).contains(&z)
        {
            self.tier3[(z - 1) + (x - 1) * 4 + (y - 1) * 2] = guid.to_owned();
            true
        } else {
            false
        }
    }
}

/// Result of [`new_prodchain_load`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ChainLoadOutcome {
    /// `None` when the asset wrapper could not be resolved (original returns 0);
    /// otherwise the requested GUID (original `Return $GUID`).
    pub loaded_guid: Option<String>,
    /// Loaded tier slots, cleared for the selected layout before filling.
    pub slots: TierSlots,
}

fn count_tier1_items(doc: &Document, asset: NodeId) -> usize {
    doc.find_path(asset, &["Values", "ProductionChain", "Tier1"])
        .map(|tier1| child_elements_named(doc, tier1, "Item").len())
        .unwrap_or(0)
}

fn raw_prodchain_root(doc: &Document) -> Option<NodeId> {
    doc.descendants_named(doc.root(), "Values")
        .filter_map(|values| child_element(doc, values, "ProductionChain"))
        .next()
}

/// `GETPRODCHAINMODE($GUID)` (75341–75353): `Ternary` when the asset's
/// `Values/ProductionChain/Tier1` has exactly three `Item` children, otherwise
/// `Binary` (including missing files/assets and parse errors).
pub fn get_prodchain_mode(assets: &AssetFiles, guid: &str) -> Result<ChainMode, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(ChainMode::Binary);
    }
    let Ok(Some(doc)) = assets.document(guid) else {
        return Ok(ChainMode::Binary);
    };
    let Some(asset) = find_assets(&doc, guid).into_iter().next() else {
        return Ok(ChainMode::Binary);
    };
    Ok(ChainMode::from_tier1_count(count_tier1_items(&doc, asset)))
}

/// `NEWPRODCHAIN_LOAD` (75354–75427): load a chain asset into [`TierSlots`].
///
/// The layout is detected from the asset (`Tier1/Item` count == 3 ⇒
/// `Ternary`), all slots are cleared before filling, and the tier mapping
/// follows the row-major indices documented on [`TierSlots`].  Missing files
/// return `loaded_guid = None`; missing buildings leave the corresponding slot
/// empty.
pub fn new_prodchain_load(
    assets: &AssetFiles,
    guid: &str,
) -> Result<ChainLoadOutcome, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(ChainLoadOutcome::default());
    }
    let Some(doc) = assets.document(guid)? else {
        return Ok(ChainLoadOutcome::default());
    };
    let asset = find_assets(&doc, guid).into_iter().next();
    let mode = match asset {
        Some(asset) => ChainMode::from_tier1_count(count_tier1_items(&doc, asset)),
        None => {
            let count = raw_prodchain_root(&doc)
                .and_then(|chain| child_element(&doc, chain, "Tier1"))
                .map(|tier1| child_elements_named(&doc, tier1, "Item").len())
                .unwrap_or(0);
            ChainMode::from_tier1_count(count)
        }
    };
    let mut slots = TierSlots::new(mode);
    if let Some(asset) = asset
        && let Some(chain) = doc
            .find_path(asset, &["Values"])
            .and_then(|values| child_element(&doc, values, "ProductionChain"))
    {
        slots.tier0 = child_text(&doc, chain, "Building").unwrap_or_default();
        let tier1_items = child_element(&doc, chain, "Tier1")
            .map(|tier1| child_elements_named(&doc, tier1, "Item"))
            .unwrap_or_default();
        for (x_index, item) in tier1_items.iter().enumerate().take(mode.tier1_len()) {
            slots.tier1[x_index] = child_text(&doc, *item, "Building").unwrap_or_default();
            let tier2_items = child_element(&doc, *item, "Tier2")
                .map(|tier2| child_elements_named(&doc, tier2, "Item"))
                .unwrap_or_default();
            for (y_index, tier2_item) in tier2_items.iter().enumerate().take(2) {
                let flat = y_index + x_index * 2;
                slots.tier2[flat] = child_text(&doc, *tier2_item, "Building").unwrap_or_default();
                if mode == ChainMode::Binary {
                    let tier3_items = child_element(&doc, *tier2_item, "Tier3")
                        .map(|tier3| child_elements_named(&doc, tier3, "Item"))
                        .unwrap_or_default();
                    for (z_index, tier3_item) in tier3_items.iter().enumerate().take(2) {
                        slots.tier3[z_index + x_index * 4 + y_index * 2] =
                            child_text(&doc, *tier3_item, "Building").unwrap_or_default();
                    }
                }
            }
        }
    }
    Ok(ChainLoadOutcome {
        loaded_guid: Some(guid.to_owned()),
        slots,
    })
}

// ---------------------------------------------------------------------------
// Custom-asset list (NEWMENU_GETMODS / NEWPRODCHAINS_GETMODS)
// ---------------------------------------------------------------------------

/// One entry of the "Custom menus" list view in the new-menu and new-chain
/// dialogs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CustomAssetEntry {
    /// `Values/Standard/GUID` of the asset.
    pub guid: String,
    /// `TEXTFORID(guid)` (display name; GUID when no dictionary entry).
    pub name: String,
    /// `"0Menus"` or `"0Chains"` (the third list-view column).
    pub folder: &'static str,
    /// True when a `ModOp[Item/Building=<guid>]` exists, i.e. the custom
    /// asset is currently inserted into a menu (`COLORCTRL` in the original).
    pub used: bool,
}

/// Result of [`get_custom_mods`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CustomModsList {
    /// Custom assets whose template matches the filter, in aggregate file
    /// order.
    pub entries: Vec<CustomAssetEntry>,
    /// `TEXTFORID(guid) | guid | folder` list-view rows.
    pub row_texts: Vec<String>,
}

impl CustomModsList {
    /// Number of matching custom assets (`$COUNT_ONLY` return value).
    pub fn count(&self) -> usize {
        self.entries.len()
    }
}

fn modop_building_guids(doc: &Document) -> HashSet<String> {
    let mut used = HashSet::new();
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        used.extend(modop_item_buildings(doc, modop));
    }
    used
}

fn count_assets_with_template(doc: &Document, template_filter: &str) -> usize {
    doc.descendants_named(doc.root(), "Asset")
        .filter(|asset| {
            child_text(doc, *asset, "Template").as_deref() == Some(template_filter)
                && asset_standard_guid(doc, *asset).is_some()
        })
        .count()
}

fn custom_mod_count(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
) -> Result<usize, BuildMenuError> {
    let path = layout.custom_assets_path(kind);
    if !path.exists() {
        return Ok(0);
    }
    let doc = parse_document(&path)?;
    Ok(count_assets_with_template(&doc, kind.template_filter()))
}

/// `NEWMENU_GETMODS` (76548–76571) / `NEWPRODCHAINS_GETMODS` (76644–76665).
///
/// Reads `mods/<sorter><folder>/data/config/export/main/asset/assets.xml`
/// (or `mod_root` when given), inspects every `<Asset>` individually and
/// returns those whose `<Template>` equals `template_filter`, in document
/// order.  `used` mirrors `//ModOp[Item/Building="<guid>"]` (colouring the
/// list row); `row_texts` mirrors the `TEXTFORID(guid)|guid|folder` rows.
///
/// Fixed defect: the original fetched `//Asset/Values/Standard/GUID` and
/// `//Asset/Template` as two flat lists and returned an empty result when
/// their lengths differed (for example when one asset lacked `<Template>`).
/// The port pairs template and GUID on the same `<Asset>`.
pub fn get_custom_mods(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    template_filter: &str,
    names: &NameTable,
    mod_root: Option<&Path>,
    count_only: bool,
) -> Result<CustomModsList, BuildMenuError> {
    let root = mod_root.unwrap_or(&layout.mods_root);
    let path = root
        .join(format!("{}{}", layout.sorter_prefix, kind.folder()))
        .join(ASSET_RELATIVE_PATH);
    let mut list = CustomModsList::default();
    if !path.exists() {
        return Ok(list);
    }
    let doc = parse_document(&path)?;
    let used = modop_building_guids(&doc);
    for asset in doc.descendants_named(doc.root(), "Asset") {
        if child_text(&doc, asset, "Template").as_deref() != Some(template_filter) {
            continue;
        }
        let Some(guid) = asset_standard_guid(&doc, asset) else {
            continue;
        };
        if guid.is_empty() {
            continue;
        }
        let name = names.text_for_id(&guid);
        let entry = CustomAssetEntry {
            name: name.clone(),
            used: used.contains(&guid),
            folder: kind.folder(),
            guid: guid.clone(),
        };
        if !count_only {
            list.row_texts
                .push(format!("{name}|{guid}|{}", kind.folder()));
        }
        list.entries.push(entry);
    }
    Ok(list)
}

/// `NEWMENU_GETMODS` with its default `"ConstructionCategory"` filter.
pub fn new_menu_get_mods(
    layout: &BuildMenuLayout,
    names: &NameTable,
    mod_root: Option<&Path>,
    count_only: bool,
) -> Result<CustomModsList, BuildMenuError> {
    get_custom_mods(
        layout,
        CustomAssetKind::Menu,
        CustomAssetKind::Menu.template_filter(),
        names,
        mod_root,
        count_only,
    )
}

/// `NEWPRODCHAINS_GETMODS` with its default `"ProductionChain"` filter.
pub fn new_prodchains_get_mods(
    layout: &BuildMenuLayout,
    names: &NameTable,
    mod_root: Option<&Path>,
    count_only: bool,
) -> Result<CustomModsList, BuildMenuError> {
    get_custom_mods(
        layout,
        CustomAssetKind::Chain,
        CustomAssetKind::Chain.template_filter(),
        names,
        mod_root,
        count_only,
    )
}

// ---------------------------------------------------------------------------
// ModOp builders for new menus and production chains
// ---------------------------------------------------------------------------

fn new_asset_modop_attrs<'a>(
    layout: &BuildMenuLayout,
    id: &'a str,
) -> Vec<(&'static str, &'a str)> {
    if layout.is_mod_guid(id) {
        vec![("Type", "addnextsibling"), ("GUID", NEW_ASSET_ANCHOR_GUID)]
    } else {
        vec![("Type", "replace"), ("GUID", id), ("Path", "/")]
    }
}

fn append_insert_menu_modop(
    doc: &mut Document,
    root: NodeId,
    insert_menu: Option<&str>,
    position_id: &str,
    fallback_position: i64,
    insert_mode: InsertMode,
    asset_guid: &str,
) -> Result<(), BuildMenuError> {
    let Some(insert_menu) = insert_menu
        .map(str::trim)
        .filter(|menu| !menu.is_empty() && *menu != "0")
    else {
        return Ok(());
    };
    let insert_menu = validate_token(insert_menu, "insert-menu GUID")?;
    if position_id.trim().is_empty() {
        return Err(BuildMenuError::Invalid(
            "position GUID is required when inserting into a menu".to_owned(),
        ));
    }
    validate_token(position_id, "position GUID")?;
    if fallback_position < 0 {
        return Err(BuildMenuError::Invalid(
            "fallback position must not be negative".to_owned(),
        ));
    }
    let path = insert_item_path(position_id.trim(), fallback_position);
    let modop = append_el_attr(
        doc,
        root,
        "ModOp",
        &[
            ("Type", insert_mode.command()),
            ("GUID", &insert_menu),
            ("Path", &path),
        ],
    )?;
    let item = append_el(doc, modop, "Item")?;
    append_el_text(doc, item, "Building", asset_guid)?;
    Ok(())
}

fn append_text_block(
    doc: &mut Document,
    values: NodeId,
    name: &str,
    line_id: &str,
) -> Result<(), BuildMenuError> {
    let text = append_el(doc, values, "Text")?;
    let loca = append_el(doc, text, "LocaText")?;
    let english = append_el(doc, loca, "English")?;
    append_el_text(doc, english, "Text", name)?;
    append_el_text(doc, english, "Status", "Exported")?;
    append_el_text(doc, english, "ExportCount", "1")?;
    append_el_text(doc, text, "LineID", line_id)?;
    Ok(())
}

/// Input of [`append_new_menu_xml_part`] / [`new_menu_write_file`].
#[derive(Debug, Clone)]
pub struct NewMenuPart<'a> {
    /// Asset GUID (`$ID`).
    pub id: &'a str,
    /// Display name before [`clean_string`] (`$TEXT`).
    pub name: &'a str,
    /// Raw icon dictionary entry (e.g. `<app>/modgraphics/data/modgraphics/icons/x.png`);
    /// the `@ScriptDir\modgraphics\` prefix is stripped for `IconFilename`.
    pub icon_raw: Option<&'a str>,
    /// Host menu GUID (`$INSMENU`); `None`/`"0"` means "save only".
    pub insert_menu: Option<&'a str>,
    /// Selected object GUID (`$POSID`).
    pub position_id: &'a str,
    /// 1-based fallback position (`$FALLBACKPOS`, `G_MENUBUTTONSTART + LASTBUTTONPRESSED`).
    pub fallback_position: i64,
    /// Insert mode (`$CMENUPOSITION` / `$G_ME_MENUMODE`).
    pub insert_mode: InsertMode,
    /// 36 menu tiles (`$ITEMARR`); empty entries are skipped.
    pub items: &'a [String],
}

/// `NEWMENUWRITEFILEXMLPART` (75531–75596).
///
/// Appends the `ConstructionCategory` asset ModOp and, when `insert_menu` is
/// set, the `Item` insertion ModOp to a `<ModOps>` DOM, then adds the
/// localized name through [`add_gui_text`].  Layout of the generated asset
/// (matching the original call order):
///
/// ```xml
/// <ModOp Type="replace" GUID="…" Path="/">            <!-- or addnextsibling 112790 -->
///   <Asset><Template>ConstructionCategory</Template>
///     <Values><Standard><GUID>…</GUID><Name>clean</Name><IconFilename>…</IconFilename></Standard>
///       <ConstructionCategory><BuildingList><Item><Building>…</Building></Item>…</BuildingList></ConstructionCategory>
///       <Text><LocaText><English><Text>original name</Text><Status>Exported</Status><ExportCount>1</ExportCount></English></LocaText><LineID>45755</LineID></Text>
///     </Values></Asset>
/// </ModOp>
/// ```
///
/// `Standard/Name` and the icon filename use the cleaned values; the
/// `LocaText` text and the language-file entry use the original `name`
/// (like `$TEXT` in the AutoIt function).
pub fn append_new_menu_xml_part(
    layout: &BuildMenuLayout,
    doc: &mut Document,
    part: &NewMenuPart<'_>,
) -> Result<usize, BuildMenuError> {
    let id = validate_token(part.id, "menu GUID")?;
    let root = root_modops(doc)?;
    let cleaned = clean_string(part.name);
    let cleaned = if cleaned.is_empty() {
        id.clone()
    } else {
        cleaned
    };
    let icon = part
        .icon_raw
        .map(|raw| strip_modgraphics_prefix(layout, raw))
        .unwrap_or_default();
    let modop = append_el_attr(doc, root, "ModOp", &new_asset_modop_attrs(layout, &id))?;
    let asset = append_el(doc, modop, "Asset")?;
    append_el_text(doc, asset, "Template", "ConstructionCategory")?;
    let values = append_el(doc, asset, "Values")?;
    let standard = append_el(doc, values, "Standard")?;
    append_el_text(doc, standard, "GUID", &id)?;
    append_el_text(doc, standard, "Name", &cleaned)?;
    append_el_text(doc, standard, "IconFilename", &icon)?;
    let category = append_el(doc, values, "ConstructionCategory")?;
    let building_list = append_el(doc, category, "BuildingList")?;
    for item_guid in part.items {
        let item_guid = item_guid.trim();
        if item_guid.is_empty() {
            continue;
        }
        validate_token(item_guid, "menu item GUID")?;
        let item = append_el(doc, building_list, "Item")?;
        append_el_text(doc, item, "Building", item_guid)?;
    }
    append_text_block(doc, values, part.name, "45755")?;
    append_insert_menu_modop(
        doc,
        root,
        part.insert_menu,
        part.position_id,
        part.fallback_position,
        part.insert_mode,
        &id,
    )?;
    add_gui_text(layout, CustomAssetKind::Menu, &id, part.name)
}

/// Input of [`append_new_prodchain_xml_part`] / [`new_prodchain_write_file`].
#[derive(Debug, Clone)]
pub struct NewProdChainPart<'a> {
    /// Asset GUID (`$ID`).
    pub id: &'a str,
    /// Display name before [`clean_string`] (`$TEXT`).
    pub name: &'a str,
    /// Raw icon dictionary entry; the `@ScriptDir\modgraphics\` prefix is stripped.
    pub icon_raw: Option<&'a str>,
    /// Host menu GUID (`$INSMENU`); `None`/`"0"` means "save only".
    pub insert_menu: Option<&'a str>,
    /// Selected object GUID (`$POSID`).
    pub position_id: &'a str,
    /// 1-based fallback position (`$FALLBACKPOS`).
    pub fallback_position: i64,
    /// Insert mode (`$CMENUPOSITION` / `$G_ME_MENUMODE`).
    pub insert_mode: InsertMode,
    /// Tier slots (`$TIER0` … `$TIER3`).
    pub slots: &'a TierSlots,
}

/// `NEWPRODCHAINFILEXMLPART` (75428–75530).
///
/// Appends the `ProductionChain` asset ModOp and optional menu insertion
/// ModOp, then adds the localized text through [`add_gui_text`].  Slot mapping
/// is documented on [`TierSlots`].  Fixed deviations from the AutoIt output:
/// `<Building>` precedes `<Tier1>` (matching real chain assets and
/// `res/chain_*.xml`), and tier containers are emitted only when they have at
/// least one non-empty child (the empty `<Tier1>` container in the original
/// was an artefact of creating it before filling).  `LineID` is `14911`.
pub fn append_new_prodchain_xml_part(
    layout: &BuildMenuLayout,
    doc: &mut Document,
    part: &NewProdChainPart<'_>,
) -> Result<usize, BuildMenuError> {
    let id = validate_token(part.id, "chain GUID")?;
    let root = root_modops(doc)?;
    let cleaned = clean_string(part.name);
    let cleaned = if cleaned.is_empty() {
        id.clone()
    } else {
        cleaned
    };
    let icon = part
        .icon_raw
        .map(|raw| strip_modgraphics_prefix(layout, raw))
        .unwrap_or_default();
    let slots = part.slots;
    let modop = append_el_attr(doc, root, "ModOp", &new_asset_modop_attrs(layout, &id))?;
    let asset = append_el(doc, modop, "Asset")?;
    append_el_text(doc, asset, "Template", "ProductionChain")?;
    let values = append_el(doc, asset, "Values")?;
    let standard = append_el(doc, values, "Standard")?;
    append_el_text(doc, standard, "GUID", &id)?;
    append_el_text(doc, standard, "Name", &cleaned)?;
    append_el_text(doc, standard, "IconFilename", &icon)?;
    let chain = append_el(doc, values, "ProductionChain")?;
    let tier0 = slots.tier0.trim();
    if !tier0.is_empty() {
        validate_token(tier0, "output building GUID")?;
        append_el_text(doc, chain, "Building", tier0)?;
    }
    let mut tier1_node: Option<NodeId> = None;
    for x in 0..slots.mode.tier1_len() {
        let tier1_guid = slots.tier1[x].trim();
        if tier1_guid.is_empty() {
            continue;
        }
        let tier1_node = match tier1_node {
            Some(node) => node,
            None => {
                let node = append_el(doc, chain, "Tier1")?;
                tier1_node = Some(node);
                node
            }
        };
        validate_token(tier1_guid, "tier 1 building GUID")?;
        let item = append_el(doc, tier1_node, "Item")?;
        append_el_text(doc, item, "Building", tier1_guid)?;
        let has_tier2 = (0..2).any(|y| {
            let flat = y + x * 2;
            flat < slots.tier2.len() && !slots.tier2[flat].trim().is_empty()
        });
        if !has_tier2 {
            continue;
        }
        let mut tier2_node: Option<NodeId> = None;
        for y in 0..2 {
            let flat = y + x * 2;
            let Some(tier2_guid) = slots.tier2.get(flat).map(|value| value.trim()) else {
                continue;
            };
            if tier2_guid.is_empty() {
                continue;
            }
            let tier2_node = match tier2_node {
                Some(node) => node,
                None => {
                    let node = append_el(doc, item, "Tier2")?;
                    tier2_node = Some(node);
                    node
                }
            };
            validate_token(tier2_guid, "tier 2 building GUID")?;
            let tier2_item = append_el(doc, tier2_node, "Item")?;
            append_el_text(doc, tier2_item, "Building", tier2_guid)?;
            if slots.mode != ChainMode::Binary {
                continue;
            }
            let has_tier3 = (0..2).any(|z| {
                let flat3 = z + x * 4 + y * 2;
                flat3 < slots.tier3.len() && !slots.tier3[flat3].trim().is_empty()
            });
            if !has_tier3 {
                continue;
            }
            let mut tier3_node: Option<NodeId> = None;
            for z in 0..2 {
                let flat3 = z + x * 4 + y * 2;
                let Some(tier3_guid) = slots.tier3.get(flat3).map(|value| value.trim()) else {
                    continue;
                };
                if tier3_guid.is_empty() {
                    continue;
                }
                let tier3_node = match tier3_node {
                    Some(node) => node,
                    None => {
                        let node = append_el(doc, tier2_item, "Tier3")?;
                        tier3_node = Some(node);
                        node
                    }
                };
                validate_token(tier3_guid, "tier 3 building GUID")?;
                let tier3_item = append_el(doc, tier3_node, "Item")?;
                append_el_text(doc, tier3_item, "Building", tier3_guid)?;
            }
        }
    }
    append_text_block(doc, values, part.name, "14911")?;
    append_insert_menu_modop(
        doc,
        root,
        part.insert_menu,
        part.position_id,
        part.fallback_position,
        part.insert_mode,
        &id,
    )?;
    add_gui_text(layout, CustomAssetKind::Chain, &id, part.name)
}

/// `MERGEXML($PATCHXML, $TARGETXML)` (67477–67503) DOM equivalent: appends the
/// `<ModOp>` children of `fragment_xml` (wrapped or bare) to the end of the
/// target `<ModOps>` document.  The original copied lines up to `</ModOps>`
/// and re-appended the closing tag; the tolerant DOM does the same without
/// line-based fragility.  Returns the number of appended elements.
pub fn merge_modops_fragment(
    target: &mut Document,
    fragment_xml: &str,
) -> Result<usize, BuildMenuError> {
    let fragment_xml = fragment_xml.trim();
    if fragment_xml.is_empty() {
        return Ok(0);
    }
    let wrapped = !fragment_xml.contains("<ModOps");
    let text = if wrapped {
        format!("<ModOps>{fragment_xml}</ModOps>")
    } else {
        fragment_xml.to_owned()
    };
    let fragment = parse_text(&text)?;
    let target_root = root_modops(target)?;
    let Some(fragment_root) = fragment.root_element() else {
        return Ok(0);
    };
    let sources: Vec<NodeId> = if fragment.name(fragment_root) == Some("ModOps") {
        element_children(&fragment, fragment_root)
    } else {
        vec![fragment_root]
    };
    let mut appended = 0usize;
    for source in sources {
        if fragment.node_kind(source) != Some(NodeKind::Element) {
            continue;
        }
        let imported = import_subtree(&fragment, source, target)?;
        target.append_child(target_root, imported)?;
        appended += 1;
    }
    Ok(appended)
}

// ---------------------------------------------------------------------------
// NEWMENUWRITEFILE / NEWPRODCHAINWRITEFILE
// ---------------------------------------------------------------------------

fn resolve_icon_source(layout: &BuildMenuLayout, raw: &str) -> PathBuf {
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        layout.app_dir.join(path)
    }
}

fn sanitize_file_label(label: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for ch in label.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_end_matches('.').to_owned();
    if trimmed.is_empty() {
        sanitize_file_label(fallback, "asset")
    } else {
        trimmed
    }
}

fn copy_icon_to_mod(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    icon_raw: Option<&str>,
) -> Result<(Option<PathBuf>, bool), BuildMenuError> {
    let Some(raw) = icon_raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok((None, false));
    };
    let stripped = strip_modgraphics_prefix(layout, raw);
    let relative = match validate_safe_relative(&stripped) {
        Ok(relative) => relative,
        Err(_) => return Ok((None, false)),
    };
    let source = resolve_icon_source(layout, raw);
    if !source.is_file() {
        return Ok((None, false));
    }
    let destination = layout.custom_mod_dir(kind).join(&relative);
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let copied = fs::copy(&source, &destination).is_ok();
    Ok((Some(destination), copied))
}

/// Report of [`new_menu_write_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NewMenuWriteReport {
    /// Requested GUID.
    pub id: String,
    /// Original display name.
    pub name: String,
    /// Cleaned file-name label (`CLEANSTRING`).
    pub clean_name: String,
    /// `EditorFiles/_lMenuMODs/<GUID> [<clean>_MOD].xml`.
    pub per_asset_file: PathBuf,
    /// `mods/<sorter>0Menus/data/config/export/main/asset/assets.xml`.
    pub aggregate_file: PathBuf,
    /// `EditorFiles/_tAll/<GUID> [<clean>_MOD].xml`.
    pub t_all_file: PathBuf,
    /// Copied icon destination, if an icon source existed.
    pub icon_file: Option<PathBuf>,
    /// True when the icon file was copied.
    pub icon_copied: bool,
    /// True when the per-asset wrapper was copied to `_tAll` (the AutoIt
    /// return value of `FileCopy`).
    pub t_all_written: bool,
    /// Number of language files updated by the final `ADDGUITEXT` call.
    pub language_files: usize,
    /// Number of aggregate ModOps removed for this GUID before re-adding.
    pub stale_modops_removed: usize,
}

/// Input of [`new_menu_write_file`].
#[derive(Debug, Clone)]
pub struct NewMenuWrite<'a> {
    /// Asset GUID (`$ID`).
    pub id: &'a str,
    /// Display name (`$NAME`).
    pub name: &'a str,
    /// Host menu GUID (`$INSMENU`); `None`/`"0"` saves without inserting.
    pub insert_menu: Option<&'a str>,
    /// Selected object GUID (`$POSID`).
    pub position_id: &'a str,
    /// Fallback position (`$FALLBACKPOS`).
    pub fallback_position: i64,
    /// Insert mode (`$CMENUPOSITION` for exclusive=0, `$G_ME_MENUMODE` for 1).
    pub insert_mode: InsertMode,
    /// 36 menu tiles (`$ITEMARR`).
    pub items: &'a [String],
}

/// `NEWMENUWRITEFILE` (76495–76517).
///
/// 1. Writes `EditorFiles/_lMenuMODs/<GUID> [<clean>_MOD].xml` containing the
///    asset ModOp (and insertion ModOp when requested).
/// 2. Removes the old `//ModOp[Asset/Values/Standard/GUID="<GUID>"]` entry from
///    `mods/<sorter>0Menus/.../assets.xml`, appends the new parts and writes
///    the aggregate.
/// 3. Copies the icon into the custom mod folder (when the dictionary entry
///    points at an existing file) and the per-asset wrapper to `_tAll`.
/// 4. `ADDGUITEXT` runs from both XML part calls, so the language files are
///    created/updated in `mods/<sorter>0Menus/data/config/gui/`.
///
/// `BEAUTIFYXML` is not invoked; see the module documentation for the
/// formatting difference.  File names use [`clean_string`] with a non-empty
/// fallback (fix for unbounded names).
pub fn new_menu_write_file(
    layout: &BuildMenuLayout,
    write: &NewMenuWrite<'_>,
    icons: &IconTable,
) -> Result<NewMenuWriteReport, BuildMenuError> {
    let id = validate_token(write.id, "menu GUID")?;
    let clean_name = clean_string(write.name);
    let label = if clean_name.is_empty() {
        id.clone()
    } else {
        clean_name.clone()
    };
    let icon_raw = icons.raw(&id);
    let file_name = format!("{id} [{label}_MOD].xml");
    let per_asset_file = layout.menu_mods_dir().join(&file_name);
    let aggregate_file = layout.custom_assets_path(CustomAssetKind::Menu);
    let t_all_file = layout.t_all_dir().join(&file_name);

    let part = NewMenuPart {
        id: &id,
        name: write.name,
        icon_raw,
        insert_menu: write.insert_menu,
        position_id: write.position_id,
        fallback_position: write.fallback_position,
        insert_mode: write.insert_mode,
        items: write.items,
    };

    // 1. Per-asset wrapper file.
    let mut per_doc = document_from_modops()?;
    append_new_menu_xml_part(layout, &mut per_doc, &part)?;
    write_document(&per_asset_file, &per_doc)?;

    // 2. Aggregate custom-menu mod.
    let mut aggregate_doc = if aggregate_file.exists() {
        parse_document(&aggregate_file)?
    } else {
        document_from_modops()?
    };
    let stale: Vec<NodeId> = aggregate_doc
        .descendants_named(aggregate_doc.root(), "ModOp")
        .filter(|modop| modop_defines_asset(&aggregate_doc, *modop, &id))
        .collect();
    let stale_modops_removed = stale.len();
    for modop in stale {
        aggregate_doc.remove(modop)?;
    }
    let language_files = append_new_menu_xml_part(layout, &mut aggregate_doc, &part)?;
    write_document(&aggregate_file, &aggregate_doc)?;

    // 3. Icon and _tAll wrapper.
    let (icon_file, icon_copied) = copy_icon_to_mod(layout, CustomAssetKind::Menu, icon_raw)?;
    if let Some(parent) = t_all_file.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let t_all_written = fs::copy(&per_asset_file, &t_all_file).is_ok();

    Ok(NewMenuWriteReport {
        id,
        name: write.name.to_owned(),
        clean_name: label,
        per_asset_file,
        aggregate_file,
        t_all_file,
        icon_file,
        icon_copied,
        t_all_written,
        language_files,
        stale_modops_removed,
    })
}

/// `BTINSERT` flow of `CREATENEWMENU` (76011–76039): unhook the previous
/// insertion of `id` from the host menu, then write/insert the menu.
///
/// The dialog re-allocates a GUID when the user changed the name before
/// inserting; that mapping step is GUI-side (and can be done with
/// `GuidRegistry`/the caller's allocator).
pub fn insert_new_menu(
    layout: &BuildMenuLayout,
    write: &NewMenuWrite<'_>,
    icons: &IconTable,
) -> Result<NewMenuWriteReport, BuildMenuError> {
    if let Some(host) = write
        .insert_menu
        .map(str::trim)
        .filter(|host| !host.is_empty() && *host != "0")
    {
        unhook_menu(
            &layout.custom_assets_path(CustomAssetKind::Menu),
            write.id,
            Some(host),
        )?;
    }
    new_menu_write_file(layout, write, icons)
}

/// Report of [`new_prodchain_write_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NewProdChainWriteReport {
    /// Requested GUID.
    pub id: String,
    /// Original display name.
    pub name: String,
    /// Cleaned file-name label.
    pub clean_name: String,
    /// `EditorFiles/_lProdChainMODs/<GUID> [<clean>_MOD].xml`.
    pub per_asset_file: PathBuf,
    /// `mods/<sorter>0Chains/data/config/export/main/asset/assets.xml`.
    pub aggregate_file: PathBuf,
    /// `EditorFiles/_tAll/<GUID> [<clean>_MOD].xml`.
    pub t_all_file: PathBuf,
    /// Copied icon destination, if an icon source existed.
    pub icon_file: Option<PathBuf>,
    /// True when the icon file was copied.
    pub icon_copied: bool,
    /// True when the per-asset wrapper was copied to `_tAll`.
    pub t_all_written: bool,
    /// Number of language files updated.
    pub language_files: usize,
    /// Old asset-defining ModOps removed from the aggregate.
    pub asset_modops_removed: usize,
    /// Old trigger ModOps referencing this chain removed from the aggregate.
    pub trigger_modops_removed: usize,
    /// Trigger ModOps appended from `triggers_xml`.
    pub trigger_modops_merged: usize,
}

/// Input of [`new_prodchain_write_file`].
#[derive(Debug, Clone)]
pub struct NewProdChainWrite<'a> {
    /// Asset GUID (`$ID`).
    pub id: &'a str,
    /// Display name (`$NAME`).
    pub name: &'a str,
    /// Host menu GUID (`$INSMENU`); `None`/`"0"` saves without inserting.
    pub insert_menu: Option<&'a str>,
    /// Selected object GUID (`$POSID`).
    pub position_id: &'a str,
    /// Fallback position (`$FALLBACKPOS`).
    pub fallback_position: i64,
    /// Insert mode.
    pub insert_mode: InsertMode,
    /// Tier slots.
    pub slots: &'a TierSlots,
    /// Optional trigger ModOps fragment produced by the trigger backend
    /// (`OUTPUTTRIGGERS` → `Temp/temp_trigger.xml`).  Merged into the
    /// aggregate `<sorter>0Chains` file, not into the per-asset wrapper,
    /// exactly like `MERGEXML` in the original.
    pub triggers_xml: Option<&'a str>,
}

/// `NEWPRODCHAINWRITEFILE` (76518–76547).
///
/// Mirrors the original steps: per-chain wrapper (asset + insertion), aggregate
/// cleanup of the old asset definition and trigger Unhide/Unlock references,
/// re-append, optional trigger fragment merge into the aggregate, icon copy
/// and `_tAll` wrapper copy.
pub fn new_prodchain_write_file(
    layout: &BuildMenuLayout,
    write: &NewProdChainWrite<'_>,
    icons: &IconTable,
) -> Result<NewProdChainWriteReport, BuildMenuError> {
    let id = validate_token(write.id, "chain GUID")?;
    let clean_name = clean_string(write.name);
    let label = if clean_name.is_empty() {
        id.clone()
    } else {
        clean_name.clone()
    };
    let icon_raw = icons.raw(&id);
    let file_name = format!("{id} [{label}_MOD].xml");
    let per_asset_file = layout.chain_mods_dir().join(&file_name);
    let aggregate_file = layout.custom_assets_path(CustomAssetKind::Chain);
    let t_all_file = layout.t_all_dir().join(&file_name);
    let part = NewProdChainPart {
        id: &id,
        name: write.name,
        icon_raw,
        insert_menu: write.insert_menu,
        position_id: write.position_id,
        fallback_position: write.fallback_position,
        insert_mode: write.insert_mode,
        slots: write.slots,
    };

    // 1. Per-asset wrapper: asset + insertion only.
    let mut per_doc = document_from_modops()?;
    append_new_prodchain_xml_part(layout, &mut per_doc, &part)?;
    write_document(&per_asset_file, &per_doc)?;

    // 2. Aggregate chain mod.
    let mut aggregate_doc = if aggregate_file.exists() {
        parse_document(&aggregate_file)?
    } else {
        document_from_modops()?
    };
    let mut stale_assets = 0usize;
    let mut stale_triggers = 0usize;
    let mut stale = Vec::new();
    for modop in aggregate_doc.descendants_named(aggregate_doc.root(), "ModOp") {
        let defines = modop_defines_asset(&aggregate_doc, modop, &id);
        let trigger = modop_trigger_references(&aggregate_doc, modop, &id);
        if defines || trigger {
            if defines {
                stale_assets += 1;
            }
            if trigger {
                stale_triggers += 1;
            }
            stale.push(modop);
        }
    }
    for modop in stale {
        aggregate_doc.remove(modop)?;
    }
    let language_files = append_new_prodchain_xml_part(layout, &mut aggregate_doc, &part)?;
    let trigger_modops_merged = match write.triggers_xml {
        Some(fragment) if !fragment.trim().is_empty() => {
            merge_modops_fragment(&mut aggregate_doc, fragment)?
        }
        _ => 0,
    };
    write_document(&aggregate_file, &aggregate_doc)?;

    // 3. Icon and _tAll wrapper.
    let (icon_file, icon_copied) = copy_icon_to_mod(layout, CustomAssetKind::Chain, icon_raw)?;
    if let Some(parent) = t_all_file.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let t_all_written = fs::copy(&per_asset_file, &t_all_file).is_ok();

    Ok(NewProdChainWriteReport {
        id,
        name: write.name.to_owned(),
        clean_name: label,
        per_asset_file,
        aggregate_file,
        t_all_file,
        icon_file,
        icon_copied,
        t_all_written,
        language_files,
        asset_modops_removed: stale_assets,
        trigger_modops_removed: stale_triggers,
        trigger_modops_merged,
    })
}

/// `BTINSERT` flow of `CREATENEWPRODCHAIN` (76468–76491): unhook then write.
pub fn insert_new_prodchain(
    layout: &BuildMenuLayout,
    write: &NewProdChainWrite<'_>,
    icons: &IconTable,
) -> Result<NewProdChainWriteReport, BuildMenuError> {
    if let Some(host) = write
        .insert_menu
        .map(str::trim)
        .filter(|host| !host.is_empty() && *host != "0")
    {
        unhook_menu(
            &layout.custom_assets_path(CustomAssetKind::Chain),
            write.id,
            Some(host),
        )?;
    }
    new_prodchain_write_file(layout, write, icons)
}

// ---------------------------------------------------------------------------
// In-process menu ModOp patching (replacement for xmltest.exe + SPLITMOD)
// ---------------------------------------------------------------------------

/// Outcome counters of [`apply_menu_modops`] and of the filtered patch step
/// used by [`update_build_menus`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PatchReport {
    /// ModOps considered (after the optional filter).
    pub ops_seen: usize,
    /// ModOps that changed the base document.
    pub ops_applied: usize,
    /// ModOps whose target node(s) did not exist in the base document.
    pub ops_skipped_no_match: usize,
    /// ModOps using an operation or Path this patcher does not implement.
    pub ops_skipped_unsupported: usize,
    /// Asset-defining operations among the applied ones.
    pub asset_ops_applied: usize,
    /// Path-targeted operations among the applied ones.
    pub path_ops_applied: usize,
    /// Human-readable diagnostics (capped at 64 entries).
    pub warnings: Vec<String>,
}

impl PatchReport {
    fn warn(&mut self, message: impl Into<String>) {
        if self.warnings.len() < 64 {
            self.warnings.push(message.into());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpOutcome {
    Applied,
    NoMatch,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SegmentPredicate {
    None,
    Position(usize),
    BuildingEquals(String),
    /// `Building=X or (position()=N and (not(../Item[Building='X'])))`, the
    /// predicate emitted by `OUTPUTBUILDMENU` and the new-menu writers.
    Fallback {
        position: usize,
        building: String,
    },
}

fn strip_quotes(value: &str) -> &str {
    let value = value.trim();
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        let first = bytes[0];
        let last = bytes[value.len() - 1];
        if (first == b'\'' && last == b'\'') || (first == b'"' && last == b'"') {
            return value[1..value.len() - 1].trim();
        }
    }
    value
}

fn strip_field<'a>(predicate: &'a str, field: &str) -> Option<&'a str> {
    let rest = predicate.trim().strip_prefix(field)?;
    let rest = rest.trim().strip_prefix('=')?;
    Some(strip_quotes(rest))
}

fn parse_predicate(predicate: &str) -> Option<SegmentPredicate> {
    let predicate = predicate.trim();
    if predicate.is_empty() {
        return Some(SegmentPredicate::None);
    }
    if let Some((left, rest)) = predicate.split_once(" or (position()=") {
        let building = strip_field(left, "Building")?.to_owned();
        let (position_part, rest) = rest.split_once(" and (not(")?;
        let position: usize = position_part.trim().parse().ok()?;
        let index = rest.find("Building=")?;
        let value = rest[index + "Building=".len()..]
            .trim()
            .trim_end_matches([']', ')']);
        let value = strip_quotes(value);
        return Some(SegmentPredicate::Fallback {
            position,
            building: if value.is_empty() {
                building
            } else {
                value.to_owned()
            },
        });
    }
    if let Some(value) = strip_field(predicate, "Building") {
        return Some(SegmentPredicate::BuildingEquals(value.to_owned()));
    }
    if let Some(rest) = predicate.strip_prefix("position()=") {
        return rest
            .trim()
            .parse::<usize>()
            .ok()
            .map(SegmentPredicate::Position);
    }
    predicate
        .parse::<usize>()
        .ok()
        .map(SegmentPredicate::Position)
}

fn parse_segment(segment: &str) -> Option<(String, SegmentPredicate)> {
    let segment = segment.trim();
    if segment.is_empty() {
        return None;
    }
    if let Some(open) = segment.find('[') {
        if !segment.ends_with(']') {
            return None;
        }
        let name = segment[..open].trim();
        if name.is_empty() {
            return None;
        }
        let predicate = parse_predicate(&segment[open + 1..segment.len() - 1])?;
        Some((name.to_owned(), predicate))
    } else {
        Some((segment.to_owned(), SegmentPredicate::None))
    }
}

/// Evaluate the XPath subset used by build-menu ModOps.
///
/// Supported: absolute or relative `/A/B/...` steps, exact child names (and
/// `*`), `[N]`, `[position()=N]`, `[Building=X]`, and the generated
/// `[Building=X or (position()=N and (not(../Item[Building='X'])))]`
/// predicate.  Returns `None` for unsupported syntax (including general
/// XPath expressions), `Some(vec![])` when the path is valid but matches
/// nothing.
fn eval_path(doc: &Document, scope: NodeId, path: &str) -> Option<Vec<NodeId>> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Some(vec![scope]);
    }
    let body = trimmed.strip_prefix('/').unwrap_or(trimmed);
    let mut current = vec![scope];
    // Predicates contain `../Item[...]` paths; only split on slashes outside
    // brackets so the fallback predicate stays in one segment.
    let mut segments: Vec<String> = Vec::new();
    let mut segment = String::new();
    let mut bracket_depth = 0i32;
    for ch in body.chars() {
        match ch {
            '[' => {
                bracket_depth += 1;
                segment.push(ch);
            }
            ']' => {
                bracket_depth -= 1;
                segment.push(ch);
            }
            '/' if bracket_depth == 0 => {
                segments.push(std::mem::take(&mut segment));
            }
            _ => segment.push(ch),
        }
    }
    segments.push(segment);
    if bracket_depth != 0 {
        return None;
    }
    for raw_segment in segments {
        let segment = raw_segment.trim();
        if segment.is_empty() {
            return None;
        }
        let (name, predicate) = parse_segment(segment)?;
        let mut next = Vec::new();
        for node in current {
            if doc.node_kind(node) != Some(NodeKind::Element) {
                continue;
            }
            let candidates: Vec<NodeId> = if name == "*" {
                element_children(doc, node)
            } else {
                child_elements_named(doc, node, &name)
            };
            match &predicate {
                SegmentPredicate::None => next.extend(candidates),
                SegmentPredicate::Position(position) => {
                    if *position >= 1 && *position <= candidates.len() {
                        next.push(candidates[*position - 1]);
                    }
                }
                SegmentPredicate::BuildingEquals(value) => {
                    next.extend(candidates.into_iter().filter(|candidate| {
                        child_text(doc, *candidate, "Building").as_deref() == Some(value.as_str())
                    }));
                }
                SegmentPredicate::Fallback { position, building } => {
                    let matching: Vec<NodeId> = candidates
                        .iter()
                        .copied()
                        .filter(|candidate| {
                            child_text(doc, *candidate, "Building").as_deref()
                                == Some(building.as_str())
                        })
                        .collect();
                    if !matching.is_empty() {
                        next.extend(matching);
                    } else if *position >= 1 && *position <= candidates.len() {
                        next.push(candidates[*position - 1]);
                    }
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    Some(current)
}

fn parse_guid_list(raw: &str) -> Vec<String> {
    let mut result = Vec::new();
    for part in raw.split(',') {
        let value = strip_quotes(part.trim());
        if !value.is_empty() && !result.iter().any(|existing| existing == value) {
            result.push(value.to_owned());
        }
    }
    result
}

fn modop_asset_guids(doc: &Document, modop: NodeId) -> Vec<String> {
    child_elements_named(doc, modop, "Asset")
        .into_iter()
        .filter_map(|asset| asset_standard_guid(doc, asset))
        .collect()
}

fn apply_asset_modop(
    base: &mut Document,
    patch: &Document,
    op_type: &str,
    guid_attr: &str,
    asset_elems: &[NodeId],
    report: &mut PatchReport,
) -> OpOutcome {
    match op_type {
        "replace" => {
            let target_guid = if guid_attr.is_empty() {
                asset_elems
                    .first()
                    .and_then(|asset| asset_standard_guid(patch, *asset))
                    .unwrap_or_default()
            } else {
                guid_attr.to_owned()
            };
            let targets = find_assets(base, &target_guid);
            if targets.is_empty() {
                return OpOutcome::NoMatch;
            }
            let mut applied = false;
            for target in targets {
                let Some(parent) = base.parent(target) else {
                    continue;
                };
                let mut anchor = None;
                for (index, asset) in asset_elems.iter().enumerate() {
                    let Ok(imported) = import_subtree(patch, *asset, base) else {
                        continue;
                    };
                    if index == 0 {
                        if base.insert_before(parent, target, imported).is_ok() {
                            anchor = Some(imported);
                        } else {
                            let _ = base.remove(imported);
                        }
                    } else if let Some(previous) = anchor {
                        let _ = base.insert_after(parent, previous, imported);
                    }
                }
                if anchor.is_some() && base.remove(target).is_ok() {
                    applied = true;
                }
            }
            if applied {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "addnextsibling" | "addprevsibling" => {
            if guid_attr.is_empty() {
                report.warn(format!(
                    "ModOp Type={op_type} has no GUID attribute; only asset-anchored sibling adds are supported"
                ));
                return OpOutcome::Unsupported;
            }
            let anchors = find_assets(base, guid_attr);
            if anchors.is_empty() {
                return OpOutcome::NoMatch;
            }
            let mut applied = false;
            for anchor in anchors {
                let Some(parent) = base.parent(anchor) else {
                    continue;
                };
                let mut position = anchor;
                for asset in asset_elems {
                    let Ok(imported) = import_subtree(patch, *asset, base) else {
                        continue;
                    };
                    let result = if op_type == "addnextsibling" {
                        base.insert_after(parent, position, imported)
                    } else {
                        base.insert_before(parent, anchor, imported)
                    };
                    if result.is_ok() {
                        applied = true;
                        if op_type == "addnextsibling" {
                            position = imported;
                        }
                    } else {
                        let _ = base.remove(imported);
                    }
                }
            }
            if applied {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        other => {
            report.warn(format!(
                "asset ModOp Type={other:?} is not supported by the menu patcher"
            ));
            OpOutcome::Unsupported
        }
    }
}

fn replace_targets(
    base: &mut Document,
    patch: &Document,
    targets: &[NodeId],
    content: &[NodeId],
    base_root: NodeId,
) -> bool {
    let mut applied = false;
    for target in targets {
        if *target == base_root {
            continue;
        }
        let Some(parent) = base.parent(*target) else {
            continue;
        };
        if content.is_empty() {
            if base.remove(*target).is_ok() {
                applied = true;
            }
            continue;
        }
        let mut anchor = None;
        for (index, node) in content.iter().enumerate() {
            let Ok(imported) = import_subtree(patch, *node, base) else {
                continue;
            };
            if index == 0 {
                if base.insert_before(parent, *target, imported).is_ok() {
                    anchor = Some(imported);
                } else {
                    let _ = base.remove(imported);
                }
            } else if let Some(previous) = anchor {
                let _ = base.insert_after(parent, previous, imported);
            }
        }
        if anchor.is_some() && base.remove(*target).is_ok() {
            applied = true;
        }
    }
    applied
}

fn apply_path_modop(
    base: &mut Document,
    patch: &Document,
    op_type: &str,
    guid_attr: &str,
    path_attr: Option<&str>,
    content: &[NodeId],
    report: &mut PatchReport,
) -> OpOutcome {
    let Some(base_root) = base.root_element() else {
        return OpOutcome::NoMatch;
    };
    let scope: Vec<NodeId> = if guid_attr.is_empty() {
        vec![base_root]
    } else {
        let mut nodes = Vec::new();
        for guid in parse_guid_list(guid_attr) {
            nodes.extend(find_assets(base, &guid));
        }
        if nodes.is_empty() {
            return OpOutcome::NoMatch;
        }
        nodes
    };
    let path = path_attr.unwrap_or("/");
    match op_type {
        "addnextsibling" | "addprevsibling" => {
            let mut applied = false;
            for scope_node in scope {
                let Some(targets) = eval_path(base, scope_node, path) else {
                    report.warn(format!("unsupported Path {path:?} in ModOp Type={op_type}"));
                    return OpOutcome::Unsupported;
                };
                for target in targets {
                    let Some(parent) = base.parent(target) else {
                        continue;
                    };
                    let mut position = target;
                    for node in content {
                        let Ok(imported) = import_subtree(patch, *node, base) else {
                            continue;
                        };
                        let result = if op_type == "addnextsibling" {
                            base.insert_after(parent, position, imported)
                        } else {
                            base.insert_before(parent, target, imported)
                        };
                        if result.is_ok() {
                            applied = true;
                            if op_type == "addnextsibling" {
                                position = imported;
                            }
                        } else {
                            let _ = base.remove(imported);
                        }
                    }
                }
            }
            if applied {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "add" => {
            let mut applied = false;
            for scope_node in scope {
                let targets = if path_attr.is_none() || path == "/" {
                    vec![scope_node]
                } else {
                    match eval_path(base, scope_node, path) {
                        Some(targets) => targets,
                        None => {
                            report.warn(format!("unsupported Path {path:?} in ModOp Type=add"));
                            return OpOutcome::Unsupported;
                        }
                    }
                };
                for target in targets {
                    if base.node_kind(target) != Some(NodeKind::Element) {
                        continue;
                    }
                    for node in content {
                        let Ok(imported) = import_subtree(patch, *node, base) else {
                            continue;
                        };
                        if base.append_child(target, imported).is_ok() {
                            applied = true;
                        } else {
                            let _ = base.remove(imported);
                        }
                    }
                }
            }
            if applied {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "remove" => {
            let mut targets = Vec::new();
            if path_attr.is_none() || path == "/" {
                targets = scope;
            } else {
                for scope_node in scope {
                    match eval_path(base, scope_node, path) {
                        Some(found) => targets.extend(found),
                        None => {
                            report.warn(format!("unsupported Path {path:?} in ModOp Type=remove"));
                            return OpOutcome::Unsupported;
                        }
                    }
                }
            }
            let mut removed = 0usize;
            for target in targets {
                if target == base_root {
                    continue;
                }
                if base.remove(target).is_ok() {
                    removed += 1;
                }
            }
            if removed > 0 {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "replace" => {
            let mut targets = Vec::new();
            if path_attr.is_none() || path == "/" {
                targets = scope;
            } else {
                for scope_node in scope {
                    match eval_path(base, scope_node, path) {
                        Some(found) => targets.extend(found),
                        None => {
                            report.warn(format!("unsupported Path {path:?} in ModOp Type=replace"));
                            return OpOutcome::Unsupported;
                        }
                    }
                }
            }
            if targets.is_empty() {
                return OpOutcome::NoMatch;
            }
            if replace_targets(base, patch, &targets, content, base_root) {
                OpOutcome::Applied
            } else {
                OpOutcome::NoMatch
            }
        }
        "merge" => {
            report.warn("ModOp Type=merge is not supported by the menu patcher");
            OpOutcome::Unsupported
        }
        other => {
            report.warn(format!("unknown ModOp Type={other:?} ignored"));
            OpOutcome::Unsupported
        }
    }
}

fn apply_modops_filtered<F>(
    base: &mut Document,
    patch: &Document,
    filter: Option<&F>,
) -> PatchReport
where
    F: Fn(&Document, NodeId) -> bool,
{
    let mut report = PatchReport::default();
    let Some(patch_root) = patch.root_element() else {
        report.warn("patch document has no root element");
        return report;
    };
    if patch.name(patch_root) != Some("ModOps") {
        report.warn(format!(
            "patch document root is <{}>, expected <ModOps>",
            patch.name(patch_root).unwrap_or("?")
        ));
        return report;
    }
    let Some(base_root) = base.root_element() else {
        report.warn("base document has no root element");
        return report;
    };
    if base.name(base_root) != Some("ModOps") {
        report.warn(format!(
            "base document root is <{}>, expected <ModOps>",
            base.name(base_root).unwrap_or("?")
        ));
        return report;
    }
    for modop in element_children(patch, patch_root) {
        if patch.name(modop) != Some("ModOp") {
            continue;
        }
        if let Some(filter) = filter
            && !filter(patch, modop)
        {
            continue;
        }
        report.ops_seen += 1;
        let op_type = patch
            .attr(modop, "Type")
            .map(|value| value.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let guid_attr = patch
            .attr(modop, "GUID")
            .map(|value| value.trim().to_owned())
            .unwrap_or_default();
        let path_attr = patch
            .attr(modop, "Path")
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let content = element_children(patch, modop);
        let asset_elems: Vec<NodeId> = content
            .iter()
            .copied()
            .filter(|node| patch.name(*node) == Some("Asset"))
            .collect();
        let (outcome, is_asset_op) = if !asset_elems.is_empty() {
            (
                apply_asset_modop(base, patch, &op_type, &guid_attr, &asset_elems, &mut report),
                true,
            )
        } else {
            (
                apply_path_modop(
                    base,
                    patch,
                    &op_type,
                    &guid_attr,
                    path_attr.as_deref(),
                    &content,
                    &mut report,
                ),
                false,
            )
        };
        match outcome {
            OpOutcome::Applied => {
                report.ops_applied += 1;
                if is_asset_op {
                    report.asset_ops_applied += 1;
                } else {
                    report.path_ops_applied += 1;
                }
            }
            OpOutcome::NoMatch => report.ops_skipped_no_match += 1,
            OpOutcome::Unsupported => report.ops_skipped_unsupported += 1,
        }
    }
    report
}

/// Apply the menu-relevant subset of a `<ModOps>` patch document to a
/// `<ModOps>` base document, in place.
///
/// This is the in-process replacement for `XMLPATCH` (60209–60218, which ran
/// the native `xmltest.exe`) as used by `UPDATEBUILDMENUS`.  Supported
/// operations:
///
/// * asset operations (`Type="replace"` / `addNextSibling` / `addPrevSibling`
///   with an `<Asset>` child): exact-GUID lookup of the target asset,
///   whole-asset replacement or sibling insertion (new assets anchored at
///   `112790` become additional `<Asset>` children of the anchor's `ModOp`,
///   matching the shipped merged `BuildMenus.xml`);
/// * path operations (`addNextSibling`, `addPrevSibling`, `add`, `remove`,
///   `replace`) on an asset identified by `GUID`, or on the document root when
///   `GUID` is absent, using the supported XPath subset described above
///   (exact child names, `[N]`/`[position()=N]`, `[Building=X]` and the
///   generated fallback predicate).
///
/// Every operation is independent; a failure is counted and never aborts the
/// remaining operations.  Unsupported operations (for example `merge`, or a
/// general XPath expression) are reported in [`PatchReport::warnings`].
pub fn apply_menu_modops(base: &mut Document, patch: &Document) -> PatchReport {
    apply_modops_filtered::<fn(&Document, NodeId) -> bool>(base, patch, None)
}

fn modop_has_guid_path(doc: &Document, modop: NodeId, marker: &str) -> bool {
    doc.attr(modop, "GUID").is_some()
        && doc
            .attr(modop, "Path")
            .is_some_and(|path| path.contains(marker))
}

fn modop_has_template(doc: &Document, modop: NodeId, template: &str) -> bool {
    child_elements_named(doc, modop, "Asset")
        .iter()
        .any(|asset| child_text(doc, *asset, "Template").as_deref() == Some(template))
}

fn has_construction_menu_ops(doc: &Document) -> bool {
    doc.descendants_named(doc.root(), "ModOp")
        .any(|modop| modop_has_guid_path(doc, modop, "ConstructionCategory"))
}

fn has_population_ops(doc: &Document) -> bool {
    doc.descendants_named(doc.root(), "ModOp").any(|modop| {
        modop_has_guid_path(doc, modop, "PopulationInputs")
            || modop_has_template(doc, modop, "PopulationLevel7")
    })
}

fn collect_asset_guids(doc: &Document) -> HashSet<String> {
    doc.descendants_named(doc.root(), "Asset")
        .filter_map(|asset| asset_standard_guid(doc, asset))
        .filter(|guid| !guid.is_empty())
        .collect()
}

fn menu_patch_relevant(mod_doc: &Document, modop: NodeId, base_guids: &HashSet<String>) -> bool {
    if modop_has_guid_path(mod_doc, modop, "ConstructionCategory") {
        return true;
    }
    let op_guid_matches = mod_doc
        .attr(modop, "GUID")
        .is_some_and(|value| base_guids.contains(value.trim()));
    if op_guid_matches {
        return true;
    }
    child_elements_named(mod_doc, modop, "Asset")
        .into_iter()
        .any(|asset| {
            matches!(
                child_text(mod_doc, asset, "Template").as_deref(),
                Some("ConstructionCategory" | "ProductionChain")
            ) || asset_standard_guid(mod_doc, asset).is_some_and(|guid| base_guids.contains(&guid))
        })
}

fn population_patch_relevant(
    mod_doc: &Document,
    modop: NodeId,
    base_guids: &HashSet<String>,
) -> bool {
    if modop_has_guid_path(mod_doc, modop, "PopulationInputs") {
        return true;
    }
    if mod_doc
        .attr(modop, "GUID")
        .is_some_and(|value| base_guids.contains(value.trim()))
    {
        return true;
    }
    child_elements_named(mod_doc, modop, "Asset")
        .into_iter()
        .any(|asset| {
            child_text(mod_doc, asset, "Template").as_deref() == Some("PopulationLevel7")
                || asset_standard_guid(mod_doc, asset)
                    .is_some_and(|guid| base_guids.contains(&guid))
        })
}

fn trim_modops_close_bytes(bytes: &[u8]) -> Vec<u8> {
    const CLOSE: &[u8] = b"</ModOps>";
    if let Some(position) = bytes
        .windows(CLOSE.len())
        .position(|window| window == CLOSE)
    {
        let end = position + CLOSE.len();
        let line_end = bytes[end..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|offset| end + offset + 1)
            .unwrap_or(bytes.len());
        return bytes[..line_end].to_vec();
    }
    bytes.to_vec()
}

// ---------------------------------------------------------------------------
// UPDATEBUILDMENUS
// ---------------------------------------------------------------------------

/// Options of [`update_build_menus`] (`UPDATEBUILDMENUS($FOLDER, $ROOTFOLDER,
/// $ONLYPOP)`, 74393–74476).
#[derive(Debug, Clone)]
pub struct UpdateBuildMenusOptions<'a> {
    /// `$FOLDER`: update only this mod folder instead of rebuilding the whole
    /// database from the original snapshot.
    pub folder: Option<&'a str>,
    /// `$ROOTFOLDER`: override the mods root; defaults to [`BuildMenuLayout::mods_root`]
    /// when `use_global_menu` is true and to the target (`new_mods`) folder
    /// otherwise.
    pub root_folder: Option<&'a Path>,
    /// `$ONLYPOP`: skip the build-menu patch phase and only refresh population
    /// data.
    pub only_pop: bool,
    /// `$G_USE_GLOBAL_MENU`: when true, scan the Anno `mods` folder instead of
    /// `new_mods`.
    pub use_global_menu: bool,
    /// `$G_IGNORE_ARR`: mod folder names to skip (case-insensitive).
    pub ignore_mods: &'a [String],
}

impl Default for UpdateBuildMenusOptions<'_> {
    fn default() -> Self {
        Self {
            folder: None,
            root_folder: None,
            only_pop: false,
            use_global_menu: true,
            ignore_mods: &[],
        }
    }
}

/// Report of [`update_build_menus`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct UpdateBuildMenusReport {
    /// Working merged build-menu database that was refreshed.
    pub menu_file: PathBuf,
    /// Working population demands database.
    pub demands_file: PathBuf,
    /// Number of candidate mod folders examined.
    pub mods_scanned: usize,
    /// Number of mod folders whose menu ModOps changed the menu database.
    pub menu_patches_applied: usize,
    /// Number of mod folders whose ModOps changed the population database.
    pub population_patches_applied: usize,
    /// Total menu operations applied.
    pub menu_ops_applied: usize,
    /// Total population operations applied.
    pub population_ops_applied: usize,
    /// Operations whose target node was absent from the base database.
    pub ops_skipped_no_match: usize,
    /// Operations unsupported by the in-process patcher.
    pub ops_skipped_unsupported: usize,
    /// Non-fatal diagnostics (missing/unreadable mods, skipped operations, ...).
    pub warnings: Vec<String>,
}

fn add_warning(warnings: &mut Vec<String>, message: impl Into<String>) {
    if warnings.len() < 128 {
        warnings.push(message.into());
    }
}

fn copy_if_exists(source: &Path, destination: &Path) -> Result<bool, BuildMenuError> {
    if !source.exists() {
        return Ok(false);
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    let bytes = fs::read(source).map_err(|error| io_error(source, error))?;
    fs::write(destination, bytes).map_err(|error| io_error(destination, error))?;
    Ok(true)
}

fn read_text_lossy(path: &Path) -> Result<String, BuildMenuError> {
    let bytes = fs::read(path).map_err(|error| io_error(path, error))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
    })
}

// ---------------------------------------------------------------------------
// Global build-menu refresh (_STARTUP 43076)
// ---------------------------------------------------------------------------

/// Refresh the top-level `EditorFiles/_lGlobalBuildMenu` copies from the
/// `org/` snapshot (`_STARTUP`, 43076:
/// `FileCopy($APPSOURCE & "_lGlobalBuildMenu\org\*.*",
/// $APPSOURCE & "_lGlobalBuildMenu\*.*", 1)`).
///
/// Copies every regular file directly inside
/// `EditorFiles/_lGlobalBuildMenu/org/` into `EditorFiles/_lGlobalBuildMenu/`
/// (overwriting existing files, preserving bytes), in sorted file-name order.
/// Subdirectories are not recursed, matching the `*.*` file wildcard of
/// `FileCopy`. `CreateCache.exe` (`modtool-anno::cache`) writes only
/// `org/000000 BuildMenus.xml`, so this refresh seeds the working top-level
/// `000000 BuildMenus.xml` read by [`load_menu_from_db`], [`bm_load`] and
/// [`output_build_menu`] before the first full [`update_build_menus`] rebuild.
///
/// Only paths below [`BuildMenuLayout::editor_files`] are written; the shipped
/// distribution is never touched unless the caller passes it as `app_dir`.
/// Returns the top-level working database path when
/// `org/000000 BuildMenus.xml` was copied, or `Ok(None)` when the `org`
/// directory or that file is missing (other `org` files are still copied when
/// present, and a missing snapshot creates no destination directory).
pub fn refresh_global_build_menu_copy(
    layout: &BuildMenuLayout,
) -> Result<Option<PathBuf>, BuildMenuError> {
    let source_dir = layout.build_menu_org_dir();
    if !source_dir.is_dir() {
        return Ok(None);
    }
    let entries = fs::read_dir(&source_dir).map_err(|source| io_error(&source_dir, source))?;
    let mut names: Vec<OsString> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name())
        .collect();
    names.sort();
    let destination_dir = layout.global_build_menu_dir();
    let mut created_destination = false;
    let mut refreshed_working = false;
    for name in names {
        if !created_destination {
            fs::create_dir_all(&destination_dir)
                .map_err(|source| io_error(&destination_dir, source))?;
            created_destination = true;
        }
        let source = source_dir.join(&name);
        let destination = destination_dir.join(&name);
        let bytes = fs::read(&source).map_err(|error| io_error(&source, error))?;
        fs::write(&destination, bytes).map_err(|error| io_error(&destination, error))?;
        if name.as_os_str() == OsStr::new("000000 BuildMenus.xml") {
            refreshed_working = true;
        }
    }
    Ok(refreshed_working.then(|| layout.build_menu_path()))
}

/// `UPDATEBUILDMENUS($FOLDER = "", $ROOTFOLDER = "", $ONLYPOP = 0)`
/// (74393–74476).
///
/// Rebuilds the merged build-menu database and the working population
/// database from the original snapshots plus the menu ModOps of every mod:
///
/// 1. With no single folder, copies
///    `EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml` to
///    `EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml` and
///    `EditorFiles/Population/000000 [Demands].xml` to
///    `Temp/Population/000000 [Demands].xml`.
/// 2. Scans `ROOTFOLDER` (default: `<mods_root>` when `use_global_menu`, else
///    the `new_mods` target folder), skipping names starting with `-` or `.`
///    and ignored names.  For each `<mod>/data/config/export/main/asset/assets.xml`:
///    * when it contains `Path` attributes with `ConstructionCategory` and
///      `only_pop` is false, applies its menu-relevant ModOps to the working
///      menu database through [`apply_menu_modops`];
///    * when it contains `PopulationInputs` paths or `PopulationLevel7` assets,
///      applies its ModOps to the working population database.
/// 3. Trims any text after the closing `</ModOps>` of the menu file (the
///    original only trimmed when at least two lines followed).
///
/// The progress dialog and the "This takes a long time" prompt belong to the
/// GUI ([`update_build_menus_with`]); unreadable mods are recorded as warnings.  `SPLITMOD` is no longer needed because
/// the in-process patcher handles each ModOp independently.
pub fn update_build_menus(
    layout: &BuildMenuLayout,
    options: &UpdateBuildMenusOptions<'_>,
) -> Result<UpdateBuildMenusReport, BuildMenuError> {
    update_build_menus_with(layout, options, &mut |_, _, _| true)
}

/// [`update_build_menus`] with a callback before each mod: number, total and
/// folder name (`_PROGRESSSET`, 74424). `false` stops the scan (74463).
pub fn update_build_menus_with(
    layout: &BuildMenuLayout,
    options: &UpdateBuildMenusOptions<'_>,
    on_mod: &mut dyn FnMut(usize, usize, &str) -> bool,
) -> Result<UpdateBuildMenusReport, BuildMenuError> {
    let menu_file = layout.build_menu_path();
    let demands_file = layout.working_demands_path();
    let mut report = UpdateBuildMenusReport {
        menu_file: menu_file.clone(),
        demands_file: demands_file.clone(),
        ..UpdateBuildMenusReport::default()
    };

    let single_folder = options
        .folder
        .map(str::trim)
        .filter(|folder| !folder.is_empty());
    if single_folder.is_none() {
        let original_menu = layout.build_menu_original_path();
        if !original_menu.exists() {
            return Err(BuildMenuError::Missing(format!(
                "original build-menu database {}",
                original_menu.display()
            )));
        }
        copy_if_exists(&original_menu, &menu_file)?;
        let original_demands = layout.demands_original_path();
        if !copy_if_exists(&original_demands, &demands_file)? {
            add_warning(
                &mut report.warnings,
                format!(
                    "original population database {} is missing; population updates skipped",
                    original_demands.display()
                ),
            );
        }
    }

    let root: PathBuf = match options.root_folder {
        Some(root) => root.to_path_buf(),
        None if options.use_global_menu => layout.mods_root.clone(),
        None => layout.target_dir(),
    };
    let mut candidates: Vec<String> = Vec::new();
    if let Some(folder) = single_folder {
        candidates.push(folder.to_owned());
    } else if root.is_dir() {
        match fs::read_dir(&root) {
            Ok(entries) => {
                let mut names: Vec<String> = entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_dir())
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .collect();
                names.sort();
                candidates = names;
            }
            Err(error) => add_warning(
                &mut report.warnings,
                format!("cannot scan mods root {}: {error}", root.display()),
            ),
        }
    } else {
        add_warning(
            &mut report.warnings,
            format!("mods root {} does not exist", root.display()),
        );
    }

    let mut menu_doc: Option<Document> = None;
    let mut population_doc: Option<Document> = None;
    let mut population_modified = false;

    for name in &candidates {
        if !on_mod(report.mods_scanned + 1, candidates.len(), name) {
            break;
        }
        report.mods_scanned += 1;
        if name.starts_with('-') || name.starts_with('.') {
            continue;
        }
        if options
            .ignore_mods
            .iter()
            .any(|ignored| ignored.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let asset_path = root.join(name).join(ASSET_RELATIVE_PATH);
        if !asset_path.exists() {
            add_warning(
                &mut report.warnings,
                format!("mod {name}: missing {}", asset_path.display()),
            );
            continue;
        }
        let mod_doc = match parse_document(&asset_path) {
            Ok(doc) => doc,
            Err(error) => {
                add_warning(
                    &mut report.warnings,
                    format!("mod {name}: cannot read {}: {error}", asset_path.display()),
                );
                continue;
            }
        };

        let menu_relevant = has_construction_menu_ops(&mod_doc);
        if !options.only_pop && menu_relevant {
            if menu_doc.is_none() {
                if menu_file.exists() {
                    menu_doc = Some(parse_document(&menu_file)?);
                } else {
                    return Err(BuildMenuError::Missing(format!(
                        "working build-menu database {}",
                        menu_file.display()
                    )));
                }
            }
            let doc = menu_doc.as_mut().expect("menu document loaded above");
            let base_guids = collect_asset_guids(doc);
            let patch_report = apply_modops_filtered(
                doc,
                &mod_doc,
                Some(&|mod_doc: &Document, modop: NodeId| {
                    menu_patch_relevant(mod_doc, modop, &base_guids)
                }),
            );
            if patch_report.ops_applied > 0 {
                report.menu_patches_applied += 1;
            }
            report.menu_ops_applied += patch_report.ops_applied;
            report.ops_skipped_no_match += patch_report.ops_skipped_no_match;
            report.ops_skipped_unsupported += patch_report.ops_skipped_unsupported;
            for warning in patch_report.warnings {
                add_warning(
                    &mut report.warnings,
                    format!("mod {name} (menu): {warning}"),
                );
            }
        }

        let population_relevant = has_population_ops(&mod_doc);
        if population_relevant && demands_file.exists() {
            if population_doc.is_none() {
                population_doc = Some(parse_document(&demands_file)?);
            }
            let doc = population_doc
                .as_mut()
                .expect("population document loaded above");
            let base_guids = collect_asset_guids(doc);
            let patch_report = apply_modops_filtered(
                doc,
                &mod_doc,
                Some(&|mod_doc: &Document, modop: NodeId| {
                    population_patch_relevant(mod_doc, modop, &base_guids)
                }),
            );
            if patch_report.ops_applied > 0 {
                population_modified = true;
                report.population_patches_applied += 1;
            }
            report.population_ops_applied += patch_report.ops_applied;
            report.ops_skipped_no_match += patch_report.ops_skipped_no_match;
            report.ops_skipped_unsupported += patch_report.ops_skipped_unsupported;
            for warning in patch_report.warnings {
                add_warning(
                    &mut report.warnings,
                    format!("mod {name} (population): {warning}"),
                );
            }
        }
    }

    // Persist/build-menu file: always trim trailing text after </ModOps>.
    if let Some(doc) = menu_doc {
        let trimmed = trim_modops_close_bytes(&doc.to_bytes());
        if let Some(parent) = menu_file.parent() {
            fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
        }
        fs::write(&menu_file, trimmed).map_err(|source| io_error(&menu_file, source))?;
    } else if menu_file.exists() {
        let bytes = fs::read(&menu_file).map_err(|source| io_error(&menu_file, source))?;
        let trimmed = trim_modops_close_bytes(&bytes);
        if trimmed != bytes {
            fs::write(&menu_file, trimmed).map_err(|source| io_error(&menu_file, source))?;
        }
    }
    if let Some(doc) = population_doc
        && population_modified
    {
        write_document(&demands_file, &doc)?;
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// FIXBUILDMENUS
// ---------------------------------------------------------------------------

/// Report of [`fix_build_menus`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FixBuildMenusReport {
    /// Number of menu GUIDs read from `_lMenuAll/xml.list`.
    pub menu_ids: usize,
    /// Target mod folders examined.
    pub mods_scanned: usize,
    /// Target mod folders skipped (missing/unreadable `assets.xml`).
    pub mods_skipped: usize,
    /// Number of `ModOp` elements collected into `bm_fix.xml`.
    pub modops_collected: usize,
    /// Output path written.
    pub output_path: PathBuf,
}

/// `FIXBUILDMENUS` (54502–54532): collect the ModOps of exported target mods
/// (`$GGTARGET`, i.e. `new_mods`) that belong to the known menu GUIDs into
/// `Temp/bm_fix.xml`.
///
/// The original built `GUID="<id>"` strings and copied every line from the
/// matching line through `</ModOp>`; the port parses the mod's `assets.xml`
/// and selects `ModOp` elements whose `GUID` attribute or embedded asset GUID
/// is one of the menu GUIDs.  Unreadable or missing mod `assets.xml` files are
/// skipped and counted instead of aborting the whole fix (fixed defect).
pub fn fix_build_menus(
    layout: &BuildMenuLayout,
    out_path: Option<&Path>,
) -> Result<FixBuildMenusReport, BuildMenuError> {
    let output_path = out_path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| layout.temp_dir().join("bm_fix.xml"));
    let mut report = FixBuildMenusReport {
        output_path: output_path.clone(),
        ..FixBuildMenusReport::default()
    };
    let list_path = layout.menu_summary_list_path();
    if !list_path.exists() {
        return Ok(report);
    }
    let text = read_text_lossy(&list_path)?;
    let menu_ids: HashSet<String> = text
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(normalize_guid)
        .filter(|id| !id.is_empty())
        .collect();
    report.menu_ids = menu_ids.len();

    let target_root = layout.target_dir();
    let mut out_doc = document_from_modops()?;
    let out_root = root_modops(&out_doc)?;
    let mut folders: Vec<PathBuf> = Vec::new();
    if target_root.is_dir()
        && let Ok(entries) = fs::read_dir(&target_root)
    {
        folders = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        folders.sort();
    }
    for folder in folders {
        report.mods_scanned += 1;
        let asset_path = folder.join(ASSET_RELATIVE_PATH);
        if !asset_path.exists() {
            report.mods_skipped += 1;
            continue;
        }
        let Ok(doc) = parse_document(&asset_path) else {
            report.mods_skipped += 1;
            continue;
        };
        for modop in doc.descendants_named(doc.root(), "ModOp") {
            let guid_match = doc
                .attr(modop, "GUID")
                .map(|value| menu_ids.contains(&normalize_guid(&value)))
                .unwrap_or(false);
            let asset_match = modop_asset_guids(&doc, modop)
                .iter()
                .any(|guid| menu_ids.contains(&normalize_guid(guid)));
            if !guid_match && !asset_match {
                continue;
            }
            let imported = import_subtree(&doc, modop, &mut out_doc)?;
            out_doc.append_child(out_root, imported)?;
            report.modops_collected += 1;
        }
    }
    write_document(&output_path, &out_doc)?;
    Ok(report)
}

// ---------------------------------------------------------------------------
// OUTPUTPRODUCTIONCHAIN
// ---------------------------------------------------------------------------

/// One tier-2 building with up to two tier-3 inputs in a factory recipe
/// (`GOODSx[1]`/`GOODSx[4]` plus `GOODSx[2..3]`/`GOODSx[5..6]` in
/// `CREATETIERDATA`, 48597–48732).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tier2Branch {
    /// Tier-2 building GUID.
    pub building: String,
    /// Tier-3 input building GUIDs (at most two are emitted).
    pub tier3: Vec<String>,
}

/// One tier-1 input of the factory output with up to two tier-2 branches
/// (`GOODSx[0]` / `GOODSx[1]` / `GOODSx[4]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tier1Branch {
    /// Tier-1 building GUID.
    pub building: String,
    /// Tier-2 branches (at most two are emitted).
    pub tier2: Vec<Tier2Branch>,
}

/// Recipe data read from the factory editor's tier buttons and rendered into
/// `<Tier1>` by `CREATETIERDATA` (48597–48732).  `OUTPUTPRODUCTIONCHAIN`
/// inserts it at the `@tiers` placeholder of `res/chain_add.xml` /
/// `res/chain_replace.xml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FactoryTierData {
    /// Up to two tier-1 branches (`GOODS1` / `GOODS2`).
    pub branches: Vec<Tier1Branch>,
}

fn safe_comment_text(names: &NameTable, guid: &str) -> String {
    let mut text = names.text_for_id(guid);
    text = text.replace("--", "- -");
    if text.ends_with('-') {
        text.push(' ');
    }
    text
}

/// Render the `<Tier1>` element produced by `CREATETIERDATA($OUTFILE, ...)`
/// (48597–48732) for `tiers`.
///
/// The original wrote the tier XML line by line with `TEXTFORID` comments
/// (`<!-- name -->` before `<Building>` for tier 1/2, after `<Building>` for
/// tier 3); the port builds the same structure in the tolerant DOM and
/// serializes it.  Comment text is sanitized so `--` or a trailing `-` in an
/// asset name cannot produce malformed XML.
pub fn render_tier_data(
    tiers: &FactoryTierData,
    names: &NameTable,
) -> Result<String, BuildMenuError> {
    let mut doc = parse_text("<Tier1></Tier1>")?;
    let root = doc
        .root_element()
        .ok_or_else(|| BuildMenuError::Invalid("internal: missing Tier1 root".to_owned()))?;
    for branch in tiers.branches.iter().take(2) {
        let building = branch.building.trim();
        if building.is_empty() {
            continue;
        }
        let item = append_el(&mut doc, root, "Item")?;
        let comment = doc.new_comment(&safe_comment_text(names, building))?;
        doc.append_child(item, comment)?;
        append_el_text(&mut doc, item, "Building", building)?;
        let tier2_branches: Vec<&Tier2Branch> = branch
            .tier2
            .iter()
            .filter(|tier2| !tier2.building.trim().is_empty())
            .take(2)
            .collect();
        if tier2_branches.is_empty() {
            continue;
        }
        let tier2_node = append_el(&mut doc, item, "Tier2")?;
        for tier2 in tier2_branches {
            let tier2_building = tier2.building.trim();
            let tier2_item = append_el(&mut doc, tier2_node, "Item")?;
            let comment = doc.new_comment(&safe_comment_text(names, tier2_building))?;
            doc.append_child(tier2_item, comment)?;
            append_el_text(&mut doc, tier2_item, "Building", tier2_building)?;
            let tier3_buildings: Vec<&str> = tier2
                .tier3
                .iter()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .take(2)
                .collect();
            if tier3_buildings.is_empty() {
                continue;
            }
            let tier3_node = append_el(&mut doc, tier2_item, "Tier3")?;
            for tier3 in tier3_buildings {
                let tier3_item = append_el(&mut doc, tier3_node, "Item")?;
                append_el_text(&mut doc, tier3_item, "Building", tier3)?;
                let comment = doc.new_comment(&safe_comment_text(names, tier3))?;
                doc.append_child(tier3_item, comment)?;
            }
        }
    }
    Ok(doc.to_string())
}

/// Input of [`output_production_chain`] (`OUTPUTPRODUCTIONCHAIN`, 54442–54473).
#[derive(Debug, Clone)]
pub struct ProductionChainExport<'a> {
    /// `$ICON`: icon filename written to `Standard/IconFilename`.
    pub icon: &'a str,
    /// `$GUID`: product/building GUID used for `ProductionChain/Building` and
    /// the PC wrapper name.
    pub object_guid: &'a str,
    /// `$T_GUID`: chain GUID (allocated by the caller; re-allocated via
    /// `allocate_guid` when it equals `object_guid`).
    pub chain_guid: &'a str,
    /// Tier data from the factory editor (`CREATETIERDATA`).
    pub tiers: &'a FactoryTierData,
}

/// Result of [`output_production_chain`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProductionChainOutcome {
    /// Final chain GUID (may have been re-allocated through `allocate_guid`).
    pub chain_guid: String,
    /// The `<ModOp>` XML text that the original writes to `$OUTFILE`.
    pub modop_xml: String,
    /// `EditorFiles/_tAll/<GUID> [ PC <label>_MOD].xml`.
    pub t_all_file: PathBuf,
    /// Template used: `chain_replace.xml` or `chain_add.xml`.
    pub template: &'static str,
}

fn replace_chain_tokens(
    text: &str,
    export: &ProductionChainExport<'_>,
    chain_guid: &str,
) -> String {
    text.replace("@icon", export.icon)
        .replace("@building", export.object_guid.trim())
        .replace("@guid", chain_guid)
}

fn substitute_chain_tokens(
    doc: &mut Document,
    node: NodeId,
    export: &ProductionChainExport<'_>,
    chain_guid: &str,
    tier_parent: &mut Option<NodeId>,
) -> Result<(), BuildMenuError> {
    if doc.node_kind(node) != Some(NodeKind::Element) {
        return Ok(());
    }
    let attrs: Vec<(String, String)> = doc
        .attrs(node)
        .iter()
        .map(|attr| (attr.name().to_owned(), attr.value().into_owned()))
        .collect();
    for (name, value) in attrs {
        if value.contains('@') {
            let replaced = replace_chain_tokens(&value, export, chain_guid);
            if replaced != value {
                doc.set_attr(node, &name, &replaced)?;
            }
        }
    }
    let children: Vec<NodeId> = doc.children(node).collect();
    for child in children {
        match doc.node_kind(child) {
            Some(NodeKind::Element) => {
                substitute_chain_tokens(doc, child, export, chain_guid, tier_parent)?;
            }
            Some(NodeKind::Text) => {
                let content = doc.text_content(child).unwrap_or_default();
                if content.trim() == "@tiers" {
                    if tier_parent.is_none() {
                        *tier_parent = Some(node);
                    }
                    doc.remove(child)?;
                } else if content.contains('@') {
                    let replaced = replace_chain_tokens(&content, export, chain_guid);
                    if replaced != content {
                        doc.set_text_content(child, &replaced)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// `OUTPUTPRODUCTIONCHAIN($OUTFILE, $ICON, $GUID, $T_GUID)` (54442–54473).
///
/// Expands `res/chain_replace.xml` (final chain GUID below
/// `$G_BASEGUIDLOWEST`) or `res/chain_add.xml` (otherwise), replacing
/// `@icon`, `@building`, `@guid` and the `@tiers` placeholder, writes
/// `EditorFiles/_tAll/<chainGUID> [ PC <name>_MOD].xml`, and returns the
/// `<ModOp>` XML plus the final GUID for the caller's export stream.
///
/// * When `object_guid == chain_guid`, the original allocated a fresh GUID
///   only after choosing the template, which could emit `Replace` for a brand
///   new GUID.  The port calls `allocate_guid` first and selects the template
///   from the **final** GUID (fixed defect).
/// * The AutoIt line scanner is replaced by token substitution over the
///   tolerant DOM and a real `<Tier1>` element built from
///   [`FactoryTierData`]; `@tiers` is placed at the end of
///   `<ProductionChain>` after `<Building>`, matching the template position.
/// * The wrapper label from `TEXTFORID($GUID)` is sanitized for the file
///   system (fixed defect: raw names could contain illegal path characters).
pub fn output_production_chain(
    layout: &BuildMenuLayout,
    export: &ProductionChainExport<'_>,
    names: &NameTable,
    allocate_guid: &mut dyn FnMut() -> Result<String, BuildMenuError>,
) -> Result<ProductionChainOutcome, BuildMenuError> {
    let object_guid = validate_token(export.object_guid, "product GUID")?;
    let mut chain_guid = validate_token(export.chain_guid, "chain GUID")?;
    if chain_guid == object_guid {
        chain_guid = validate_token(&allocate_guid()?, "allocated chain GUID")?;
    }
    let template_name = if guid_number(&chain_guid) < u64::from(layout.base_guid_lowest) {
        "chain_replace.xml"
    } else {
        "chain_add.xml"
    };
    let template_path = layout.res_dir().join(template_name);
    if !template_path.exists() {
        return Err(BuildMenuError::Missing(format!(
            "production chain template {}",
            template_path.display()
        )));
    }
    let template_text = read_text_lossy(&template_path)?;
    // The templates are a single <ModOp> root; parse the tolerant DOM.
    let mut template_doc = parse_text(&template_text)?;
    let template_root = template_doc.root_element().ok_or_else(|| {
        BuildMenuError::Invalid(format!(
            "production chain template {} has no root element",
            template_path.display()
        ))
    })?;
    if template_doc.name(template_root) != Some("ModOp") {
        return Err(BuildMenuError::Invalid(format!(
            "production chain template {} must contain a <ModOp> root, found <{}>",
            template_path.display(),
            template_doc.name(template_root).unwrap_or("?")
        )));
    }
    let mut tier_parent = None;
    substitute_chain_tokens(
        &mut template_doc,
        template_root,
        export,
        &chain_guid,
        &mut tier_parent,
    )?;
    let tier_xml = render_tier_data(export.tiers, names)?;
    let tier_doc = parse_text(&tier_xml)?;
    let tier_root = tier_doc
        .root_element()
        .ok_or_else(|| BuildMenuError::Invalid("internal: Tier1 root missing".to_owned()))?;
    let parent = match tier_parent {
        Some(parent) => parent,
        None => {
            // Templates are expected to contain @tiers; if a custom template
            // lacks it, append the tier tree to the ProductionChain element.
            let fallback = template_doc
                .descendants_named(template_doc.root(), "ProductionChain")
                .next();
            match fallback {
                Some(node) => node,
                None => {
                    return Err(BuildMenuError::Invalid(
                        "production chain template has neither @tiers nor a <ProductionChain> element"
                            .to_owned(),
                    ));
                }
            }
        }
    };
    if template_doc.node_kind(parent) != Some(NodeKind::Element) {
        return Err(BuildMenuError::Invalid(
            "production chain template @tiers parent is not an element".to_owned(),
        ));
    }
    if !export.tiers.branches.is_empty() {
        let imported = import_subtree(&tier_doc, tier_root, &mut template_doc)?;
        template_doc.append_child(parent, imported)?;
    }
    let modop_xml = template_doc.to_string();
    let label_source = names.text_for_id(&object_guid);
    let label = sanitize_file_label(&label_source, &object_guid);
    let file_name = format!("{chain_guid} [ PC {label}_MOD].xml");
    let t_all_file = layout.t_all_dir().join(&file_name);
    let wrapped = format!("<ModOps>\n{modop_xml}\n</ModOps>\n");
    write_text_file(&t_all_file, &wrapped)?;
    Ok(ProductionChainOutcome {
        chain_guid,
        modop_xml,
        t_all_file,
        template: template_name,
    })
}

// ---------------------------------------------------------------------------
// CHECKCUSTOMMENU (context-menu command dispatch)
// ---------------------------------------------------------------------------

/// Context-menu commands handled by `CHECKCUSTOMMENU` (71764–71795).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum CustomMenuCommand {
    /// `M_BM_DELCUSTOMMENU`: delete the clicked custom object from host menus.
    DeleteCustomMenu,
    /// `M_BM_ADDSUBMENU`: open the new-menu dialog for a new submenu that
    /// contains the current editor object.
    AddSubMenu,
    /// `M_BM_ADDPRODCHAIN`: open the new-chain dialog for a new chain that
    /// contains the current editor object.
    AddProdChain,
    /// `M_BM_EDITMENU`: edit the clicked custom object (submenu or chain).
    EditMenu,
    /// `M_BM_SUBMENUS`: open the new-menu dialog with an empty menu (or the
    /// current object when custom menus exist).
    SubMenus,
    /// `M_BM_PRODCHAINS`: open the new-chain dialog with an empty chain (or the
    /// current object when custom chains exist).
    ProdChains,
}

/// Dialog intent produced by [`check_custom_menu_command`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CustomMenuPlan {
    /// Which dialog to open (`CREATENEWMENU` / `CREATENEWPRODCHAIN`).
    pub kind: CustomAssetKind,
    /// `$HOSTMENU`: the menu currently open in the preview (`IBUILDMENUGUID`).
    pub host_menu: String,
    /// `$HOSTITEM`: the clicked preview button (`$MENUARR[$LASTBUTTONPRESSED]`).
    pub host_item: String,
    /// `$FORCEGUID`: object whose `BuildingList`/tier data is loaded into the
    /// dialog; `None` means `0` (load `$IGUID`).
    pub force_guid: Option<String>,
    /// `$NEW`: true → start with an empty object; false → load the object.
    pub new: bool,
    /// `$EXCLUSIVE`: true → use `$G_ME_MENUMODE`/`ME_*` state (exclusive mode).
    pub exclusive: bool,
    /// Template filter for the custom-menus list.
    pub template_filter: &'static str,
    /// `$IGUID`: the current editor object.
    pub current_object: String,
}

/// Outcome of [`check_custom_menu_command`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum CustomMenuOutcome {
    /// `DELCUSTOMMENU` ran; refresh the build menus when either aggregate was
    /// updated (the original returned `$N_UPDATE_BUILDMENU`).
    Deleted(DeleteCustomMenuReport),
    /// Open the new-menu/new-chain dialog described by the plan.
    Plan(CustomMenuPlan),
    /// Nothing to do (unknown template for `EditMenu`, empty selection, ...).
    Nothing,
}

impl CustomMenuOutcome {
    /// True when the caller should refresh the build-menu database and
    /// preview (`CHECKBUILDMENU` 67587–67590 checks
    /// `CHECKCUSTOMMENU($NMSG) = $N_UPDATE_BUILDMENU`).
    pub fn needs_refresh(&self) -> bool {
        matches!(
            self,
            CustomMenuOutcome::Deleted(report) if report.chains_updated || report.menus_updated
        )
    }
}

/// `CHECKCUSTOMMENU($NMSG)` (71764–71795).
///
/// The context-menu click itself belongs to the GUI; this function maps the
/// chosen [`CustomMenuCommand`] to real data changes or a [`CustomMenuPlan`]
/// for the modal dialog:
///
/// * `DeleteCustomMenu` → runs [`delete_custom_menu`] with `host_menu` and
///   `selected_object` (`$MENUARR[$LASTBUTTONPRESSED]`).
/// * `AddSubMenu` / `AddProdChain` → plan with `host_item = selected_object`,
///   `force_guid = Some(current_object)` and `new =` no custom asset of that
///   kind exists yet (the original calls `NEWMENU_GETMODS(..., 1) > 0` to
///   choose `$NEW = 0` or `1`).
/// * `EditMenu` → resolves `MODGETTEMPLATE(selected_object)`: a
///   `ProductionChain` opens the chain dialog, a `ConstructionCategory` opens
///   the menu dialog; both load the clicked object (`force_guid`).
/// * `SubMenus` / `ProdChains` → plan with `force_guid = None` (`$FORCEGUID = 0`)
///   and `new =` no custom asset exists yet.
///
/// An empty `selected_object` yields `Nothing` (the GUI would not have shown
/// a context menu without a clicked button).
pub fn check_custom_menu_command(
    layout: &BuildMenuLayout,
    assets: &AssetFiles,
    command: CustomMenuCommand,
    host_menu: &str,
    selected_object: &str,
    current_object: &str,
) -> Result<CustomMenuOutcome, BuildMenuError> {
    let host_menu = host_menu.trim();
    let selected = selected_object.trim();
    let current = current_object.trim();
    if selected.is_empty()
        && !matches!(
            command,
            CustomMenuCommand::SubMenus | CustomMenuCommand::ProdChains
        )
    {
        return Ok(CustomMenuOutcome::Nothing);
    }
    let plan = |kind: CustomAssetKind,
                force_guid: Option<&str>,
                new: bool,
                exclusive: bool|
     -> CustomMenuOutcome {
        CustomMenuOutcome::Plan(CustomMenuPlan {
            kind,
            host_menu: host_menu.to_owned(),
            host_item: selected.to_owned(),
            force_guid: force_guid.map(str::to_owned),
            new,
            exclusive,
            template_filter: kind.template_filter(),
            current_object: current.to_owned(),
        })
    };
    match command {
        CustomMenuCommand::DeleteCustomMenu => Ok(CustomMenuOutcome::Deleted(delete_custom_menu(
            layout, host_menu, selected,
        )?)),
        CustomMenuCommand::AddSubMenu => {
            let new = custom_mod_count(layout, CustomAssetKind::Menu)? == 0;
            Ok(plan(
                CustomAssetKind::Menu,
                Some(current).filter(|value| !value.is_empty()),
                new,
                false,
            ))
        }
        CustomMenuCommand::AddProdChain => {
            let new = custom_mod_count(layout, CustomAssetKind::Chain)? == 0;
            Ok(plan(
                CustomAssetKind::Chain,
                Some(current).filter(|value| !value.is_empty()),
                new,
                false,
            ))
        }
        CustomMenuCommand::EditMenu => {
            let template = assets.template(selected)?;
            match template.as_deref() {
                Some("ProductionChain") => {
                    Ok(plan(CustomAssetKind::Chain, Some(selected), false, false))
                }
                Some("ConstructionCategory") => {
                    Ok(plan(CustomAssetKind::Menu, Some(selected), false, false))
                }
                _ => Ok(CustomMenuOutcome::Nothing),
            }
        }
        CustomMenuCommand::SubMenus => {
            let new = custom_mod_count(layout, CustomAssetKind::Menu)? == 0;
            Ok(plan(CustomAssetKind::Menu, None, new, false))
        }
        CustomMenuCommand::ProdChains => {
            let new = custom_mod_count(layout, CustomAssetKind::Chain)? == 0;
            Ok(plan(CustomAssetKind::Chain, None, new, false))
        }
    }
}
