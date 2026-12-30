//! Native Win32 ports of the build-menu / production-chain tool UIs (wave 4F).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! 78,572 lines). Every form is created at runtime as real Win32 controls via
//! [`crate::native::NativeForm`] from the generated source tables in
//! [`crate::form_data_extra`] — pure Rust, no AutoIt/.NET/external helper.
//!
//! | Form | AutoIt entry point | Source lines | Port entry point |
//! |---|---|---|---|
//! | F63 | `CREATEBUILDMENUGUI` (+ `BMLOAD`, `BMUPDATE`, `BMUPDATELV`, `BMSCROLL`, `CHECKLISTHIT`, `BMREFRESHLABEL`) | 78249–78561 (`BMUPDATE` 78156–78204, `BMLOAD` 78205–78220, `BMUPDATELV` 78221–78228, `BMSCROLL` 78229–78240, `CHECKLISTHIT` 78241–78248, `BMREFRESHLABEL` 78547–78561) | [`BuildMenuPagerDialog`], [`create_build_menu_gui`] |
//! | F58 | `CREATENEWMENU` (+ `NEWMENUUPDATE`, `NEWPRODCHAINUPDATE`, `NEWMENUBTN_*`) | 75666–76042 (`NEWMENUUPDATE` 75206–75215, `NEWMENUBTN_DELETE` 75267–75279, `NEWMENUBTN_INSERT` 75280–75304, `NEWMENUBTN_MOVE` 75305–75314, `NEWMENUBTN_LOAD` 75315–75340) | [`NewMenuDialog`], [`create_new_menu`] |
//! | F59 | `CREATENEWPRODCHAIN` (+ `PRODCHAINSWITCHMODE`) | 76111–76494 (`PRODCHAINSWITCHMODE` 76043–76110, `NEWPRODCHAINUPDATE` 75216–75266, `GETPRODCHAINMODE` 75341–75353, `NEWPRODCHAIN_LOAD` 75354–75427) | [`NewProdChainDialog`], [`create_new_prod_chain`] |
//!
//! Shared helpers from the same source: `CREATEWINDOW` 67711–67732,
//! `_GUICTRLCREATEBUTTONTIP` 65910–65916, `_GUICTRLCREATELABELTIP`
//! 65917–65922, `TEXTFORID` 44854–44868, `ICONFORID` 44885–44891,
//! `GETFREEGUID` 57401–57410, `COLORCTRL`/`ASSETTYPE` (colors
//! `$COL_BACKCOLOR` 14340007, `$COL_MODCOLOR` 13693136, `$COL_ORGCOLOR`
//! 15790288), `GETTIP` 67202–67211, `MODGETTEMPLATE` 66930–66939,
//! `GUICTRLPUREPNG`, `CONTROLSETIMAGE`, `CREATENEWMENU`/`CREATENEWPRODCHAIN`
//! `DoOnce` first-iteration GUID refresh, `$BTMENUSAVE` export (`WATCHDOG`
//! `AddModToPck` copies + `modtool.tag` + `DirCopy`), `UNHOOKMENU`
//! 75597–75656 with the F09 `QUICKCHOICE` host-menu picker (45681–45827 via
//! `crate::choice::QuickChoice`), the `$BTMENUICON` OS `FileOpenDialog` PNG
//! chooser (F58 75959–75971 / F59 76432–76444, `GetOpenFileNameW`), and the
//! backend `modtool_features::buildmenu` functions (write/validate/delete/
//! unhook/list/pager/tier model).
//!
//! # API
//!
//! Each dialog has a testable non-blocking core with
//! `open(resources, lang, context, options)` (creates the native window and
//! shows it) and `handle_event(UiEvent) -> bool` (returns `true` when the
//! dialog finished). The blocking convenience functions
//! [`create_build_menu_gui`], [`create_new_menu`] and [`create_new_prod_chain`]
//! open the dialog hidden, own it by the parent (`owner: Some(parent)`),
//! centre it over the parent (`owner_offset = ((1600 - w) / 2, (692 - h) / 2)`,
//! the AutoIt `$G_GUI_X + ($G_GUI_W - $GUIW) / 2` formula), disable the parent
//! while the modal loop pumps messages (`WM_CLOSE` on the parent cancels the
//! dialog and is re-posted afterwards), re-enable/foreground the parent, drop
//! the form and return the dialog outcome.
//!
//! * [`BuildMenuPagerDialog`] → [`BuildMenuPagerOutcome`] (selected menu GUID,
//!   loaded entries, last pager button, insert mode).
//! * [`NewMenuDialog`] → [`NewMenuOutcome`] (`Closed`, `Inserted`, `Killed`,
//!   `NoGuid`). `has_changed()` tells the caller to refresh the build menus
//!   (`UPDATEBUILDMENUS`/`UPDATEMENUPREVIEW`) like the AutoIt `$HASCHANGED`
//!   flag; `Inserted`/`Killed` always request a refresh.
//! * [`NewProdChainDialog`] → [`NewProdChainOutcome`] (same conventions).
//! * QuickLoad pickers: [`BuildMenuPickerPlan`] + the `plan_*_picker`
//!   functions describe each F07 picker (filter, captions, 400×300), and
//!   `test_set_picker_result` / `test_set_picker_cancel` on the three dialogs
//!   are one-shot test seams for their click handlers (deviation 21).
//! * Menu-unhook picker: F58/F59 `$BTMENUUNHOOK` opens the F09 `QUICKCHOICE`
//!   dialog ([`UNHOOK_CHOICE_TITLE0`] "Remove from these menus",
//!   [`UNHOOK_CHOICE_NUMSEL`] checked limit, "Choose" subtitle, 400×300,
//!   sorted) listing every host menu that contains the selected custom
//!   menu/chain (deviation 25).  `has_nested_dialog()` is true while it is
//!   open, `choice_dialog()` exposes the live `QuickChoice`, and
//!   `test_set_choice_result` / `test_set_choice_cancel` queue one canned
//!   outcome per nested picker call so tests never open a modal dialog.
//! * Icon chooser: `$BTMENUICON` queues a file request in the non-blocking
//!   core ([`NewMenuDialog::take_file_request`] /
//!   [`NewMenuDialog::apply_icon_file_dialog`] / `choose_icon_from`); the
//!   blocking loop opens `GetOpenFileNameW` with [`ICON_DIALOG_TITLE`] and
//!   [`ICON_DIALOG_FILTER`] (deviation 26).
//!
//! Return conventions of the AutoIt entry points are kept: the dialog closes
//! via its Close button, the window close box, Escape (fixed defect, see
//! below) or Cancel in the nested Yes/No prompt; `$BTINSERT` closes only when
//! the backend write succeeded (`t_all_written`, the AutoIt `FileCopy`
//! return value); `$BTKILL` closes only after a `Yes` answer.
//!
//! # Context (`BuildMenuContext`)
//!
//! The AutoIt functions use process-wide globals (`$GGANNOPATH`, `@ScriptDir`,
//! `$ODICTIONARY`, `$ODICTICONS`, `$G_USEDGUIDS`, `$APPRES`).  The port passes
//! them explicitly in [`BuildMenuContext`]:
//!
//! * `layout` — writable working root ([`BuildMenuLayout`]): `app_dir` receives
//!   `EditorFiles/_lMenuMODs`, `_lProdChainMODs`, `_tAll` and `new_mods`,
//!   `mods_root` receives `_<sorter>0Menus` / `_<sorter>0Chains`.
//! * `assets` — read-only [`AssetFiles`] resolver (working `_tAll` first, then
//!   the shipped `_lMenuMODs`, `_lProdChainMODs`, `_tAll`,
//!   `_lGlobalBuildMenu/all` and `ProductionChain`).
//! * `menu_db` — merged build-menu database for F63 `BMLOAD`.
//! * `names` / `icons` — mutable `$ODICTIONARY` / `$ODICTICONS`; mutated by
//!   rename, GUID re-allocation and icon selection exactly like `DICTREPLACE`.
//! * `modgraphics_dir` — destination root for icon copies
//!   (`<root>/modgraphics/data/modgraphics/icons/<file>`).
//! * optional registered-range GUID allocator (`GuidAllocator`, plus an optional
//!   `LoadedCatalog`): attach it with
//!   [`BuildMenuContext::from_resources_with_options`] /
//!   [`BuildMenuContext::from_resources_with_allocator`] (allocator without a
//!   loaded catalog), [`BuildMenuContext::with_allocator`] (allocator +
//!   catalog), [`BuildMenuContext::with_catalog`] or
//!   [`BuildMenuContext::from_launch_options`] (`--creator` +
//!   `--guid-registry` through `app::guid_allocator_from_options`, propagating
//!   option/registry errors). When configured, `GETFREEGUID` allocates from
//!   the creator's registered range via `product::free_guid_with_extra`,
//!   reserving every numeric `used_guids` entry (including companion IDs)
//!   plus the loaded catalog's existing GUIDs, with a collision guard and
//!   legacy upward-scan fallback. Without an allocator the legacy base
//!   `1400000000` behaviour is unchanged.
//!
//! [`BuildMenuContext::from_resources`] never points `layout` at the shipped
//! `ModTool_5.5/ModTool` tree: the writable working root is
//! `<workspace>/target/tmp/buildmenu-ui` (or the system temp dir when no
//! workspace root is known), while all reads use the shipped `EditorFiles`.
//! The original distribution is only ever read, never modified.
//!
//! # Fixed defects and deliberate deviations
//!
//! 1. **Generated duplicate `$NEW` pairs (F58/F59)**: the form catalog emits
//!    both the `$NEW = 1` and `$NEW = 0` `$IMENUNAME`/`$BTMENUGUID` creation
//!    branches as overlapping controls (`F58-I0013/I0014` and
//!    `F58-I0015/I0016`; `F59-I0013/I0014` and `F59-I0015/I0016`) because the
//!    generator has no `$NEW` condition.  The port keeps the first pair
//!    visible for both branches (so `NativeForm::text/set_text` address the
//!    active controls) and hides the second pair; the initial caption is set
//!    in code (`GT("New menu")` for `$NEW = 1`, `$INAME` for `$NEW = 0`).
//!    Descendant counts stay 1:1 with the generated table.
//! 2. **F63 icon-cache filter**: `BMLOAD`/`LOADMENU` dropped every entry whose
//!    GUID had no generated PNG icon (`ICONFORID(val) = val`).  The recovered
//!    distribution ships no icon cache at all; the port passes a permissive
//!    `IconTable` built from the menu database's building list so no entry is
//!    dropped (same policy as `public_app.rs`).  Pager buttons paint the
//!    shipped BMP fallbacks (`back_uncommon.bmp` for mod-range GUIDs,
//!    `bt_empty_default.bmp` otherwise, `bt_prodchain.bmp`/`bt_buildmenu.bmp`
//!    markers) when no icon file exists.
//! 3. **`PRODCHAINSWITCHMODE` z-order (F59)**: the AutoIt form creates
//!    `$BMPBACK` after the tier buttons; a later-created Win32 sibling sits on
//!    top and covers the buttons (and the lower half of `$BTSAVE`).  The port
//!    sends `$BMPBACK` to the bottom of the z-order after creation.
//! 4. **Unnamed-index / pager edge cases (F63)**: `bm_scroll`/`bm_update`
//!    clamp negative starts and skipped unnamed entries; the port repaints
//!    whenever the start offset changed (or unconditionally after a click) and
//!    never reports a negative start.  Hold-to-accelerate arrow scrolling
//!    (`STARTTIMER`/`DIFFTIMER` in 78347–78367) is replaced by one step per
//!    click (`-1`/`+1`), the first step of the original.
//! 5. **F63 region lists / fonts**: the Africa branch nested the
//!    `BuildingCategory` load inside the `Tier` condition (78485–78499); the
//!    port always loads both lists.  Region button fonts are switched at
//!    runtime by sending `WM_SETFONT` with a newly created 11 pt Bookman Old
//!    Style font (weight 800 for the active region, 200 for the others); the
//!    initial focus rectangle is not blocked by the layer lock
//!    (`@SW_LOCK`/`@SW_UNLOCK` are painted without a visible lock frame).
//! 6. **F63 dynamic tooltips**: the generated F63 table has no tooltip specs,
//!    so `NativeForm::update_tip` cannot add tips at runtime.  The port owns a
//!    real `tooltips_class32` window ([`DynamicTips`]) for the pager tips
//!    (`GETTIP`), `$BMBOTTOMOBJECT` and `$BTMENUICON`.  Tooltip text is
//!    `TEXTFORID + "\r\n" + MODGETTEMPLATE + "\r\n" + GUID + " (Mod|Original)"`.
//!    `GUICtrlSetTip($BTMENUICON, ...)` in F59 is applied through the same
//!    helper because `$BTMENUICON` has no tooltip spec.
//! 7. **F58/F59 `$LNEWMENUS` selection handling**: the legacy loops refreshed
//!    the icon buttons and loaded the selected custom menu only on a double
//!    click (`$IDDBLCLK = 2`) and left `$BTMENUDEL`/`$BTMENUUNHOOK`/
//!    `$BTMENUSAVE`/`$BTMENUKILL` in their creation state after the initial
//!    single click.  The port updates the button enabled states/images on
//!    every selection change (`LVN_ITEMCHANGED`/`NM_CLICK`), keeps the double
//!    click to load the entry into the tiles/tier slots, and refreshes the
//!    states at open (row 0 is selected without loading, like the single
//!    `_GUICtrlListView_ClickItem($LNEWMENUS, 0)` at startup).
//! 8. **F58 tile row overflow**: `$NUMENTRIES = 36` but `Floor(36/8) = 4`
//!    rows of 12 buttons are created (48 buttons).  The port uses the first
//!    36 buttons as the editable slots (matching the 36-slot backend model)
//!    and paints the remaining 12 with `bt_default48.bmp` only; clicking them
//!    is ignored (the legacy code could index past slot 36).
//! 9. **F58 `$BTMENUADD` slot 36**: the legacy loop `If $U < $NUMENTRIES`
//!    refused to use the last free slot 36; the port allows all 36 slots.
//!    `$BTMENUADD` opens the F07 picker over [`MENU_ADD_PICKER_FILTER`]
//!    (deviation 21); [`NewMenuDialog::add_objects`] is the testable result
//!    path.
//! 10. **F58/F59 `$BTSAVE` / `$BTINSERT` validation**: the generated ModOps
//!     part (asset + optional insertion ModOp) is built with the backend
//!     `append_new_menu_xml_part`/`append_new_prodchain_xml_part` in a scratch
//!     layout and validated with `crate::packaging::validate_export_modops`
//!     before the real backend write runs; fatal ModOps errors abort without
//!     touching the mod folder, lint notes are kept in `take_notes()`.  The
//!     backend writes the per-asset wrapper, aggregate, `_tAll` copy and the
//!     11 `texts_*.xml` files.
//! 11. **Default icon path**: the legacy stored the absolute
//!     `<ModTool>/res/icon_item.png` in `$ODICTICONS`, which leaked into
//!     `IconFilename`.  The port copies `icon_item.png` into
//!     `<modgraphics>/data/modgraphics/icons/icon_item.png` and stores that
//!     path, so `IconFilename` is the clean relative
//!     `data/modgraphics/icons/icon_item.png` and the backend copies the icon
//!     into the custom mod folder.
//! 12. **F58/F59 `$BTMENUUNHOOK` host scope**: `$BTMENUUNHOOK` (75926–75940
//!     / 76418–76432) calls `UNHOOKMENU($FNAME, $MOD, $HOSTMENU = 0)`
//!     (75597–75656), which offers the F09 `QUICKCHOICE` picker over the host
//!     menus that reference the custom asset.  The port opens the real
//!     `choice.rs` `QuickChoice` dialog with the source parameters and calls
//!     the backend `unhook_menu(..., Some(menu_guid))` for each checked menu
//!     GUID (deviation 25).  When the asset is not inserted anywhere the
//!     source notice "This submenu is currently not in use" (75652–75654) is
//!     queued.  `$BTINSERT` passes a concrete `$HOSTMENU`, so its `UNHOOKMENU`
//!     call (76014 / 76472) stays the direct host-scoped
//!     `unhook_menu(..., Some(host))` without a picker.
//! 13. **F59 `$BTMENUUNHOOK` list refresh**: the legacy called
//!     `NEWMENU_GETMODS` (menus) instead of `NEWPRODCHAINS_GETMODS`; the port
//!     reloads the production-chain list with `new_prodchains_get_mods`.
//! 14. **`$BTMENUSAVE` export**: selected custom assets are copied from the
//!     aggregate ModOps into a new mod folder under `mods/<sorter><name>` plus
//!     `modtool.tag` (`CustMenu` / `ProdChain`) and copied to
//!     `<app_dir>/new_mods/<sorter><name>` like `DirCopy(..., $GGTARGET, 1)`.
//!     The filtered ModOps XML is validated with `validate_export_modops`
//!     before writing.  This matches the source `$BTMENUSAVE` (F58
//!     75891–75916 / F59 76358–76384), which copies the matching ModOps with
//!     `WATCHDOG("AddModToPck" …)` (source `//ModOp[Asset/Values/Standard/
//!     GUID=…]`, `//ModOp[Item/Building=…]`, `//ModOp[Item/Asset=…]` plus the
//!     F59 trigger `(UnhideAssets|UnlockAssets)/Item/Asset` selectors — ported
//!     in-process by [`modop_matches_export`]), writes `modtool.tag` and
//!     mirrors the folder.  `packaging::package_mod` (`modinfo.json`) and the
//!     `CREATEMOD` dialog are **not in the source** (`CREATEMOD` is only used
//!     by the editors' export paths, not by `$BTMENUSAVE`); a note in
//!     `take_notes()` states this.  The source `FileCopy("assetsplit.txt")` +
//!     `FileDelete` placeholder hack is skipped (no template file ships, so
//!     the copy/delete was a no-op in the original).
//! 15. **`OUTPUTTRIGGERS` (F59 only)**: in the source only
//!     `NEWPRODCHAINWRITEFILE` (76529–76541) calls
//!     `OUTPUTTRIGGERS($APPTEMP & "temp_trigger.xml", $ID, "")` and merges the
//!     fragment after the chain ModOp; `NEWMENUWRITEFILE` (76495–76517) never
//!     calls it, so F58 menu writes add no trigger ModOps.  The F59 form has
//!     none of the trigger radio controls, so `OUTPUTTRIGGERS` takes the
//!     `OUTPUTTRIGGERTRUE` branch with an empty `$CHAINGUID` (and
//!     `$G_PASSIVEGUID` is unset in this editor): one always-true trigger with
//!     a freshly allocated trigger GUID, `ActionUnlockAsset` unhide+unlock of
//!     the chain GUID, the `AdditionalParticipants` footer and the
//!     `TEXTFORID($ID)` comment.  Both F59 writes (`$BTSAVE` and `$BTINSERT`)
//!     render that fragment through the trigger backend
//!     (`triggers::render_trigger_fragment`) with the trigger GUID allocated
//!     by [`BuildMenuContext::next_guid`] (`GETFREEGUID($G_BASEGUID)` in
//!     `OUTPUTTRIGGERHEADER`, 54718), validate the chain + trigger document,
//!     and pass it as `NewProdChainWrite::triggers_xml`; the backend removes
//!     the old chain definition and every trigger ModOp referencing the chain
//!     GUID before appending the new chain and merging the trigger fragment
//!     (`MERGEXML`, 76534–76541).
//! 16. **Dynamic tips / `update_tip`**: F63 `BMUPDATE(QUICK=1)` keeps the
//!     previous marker/tips in the legacy until the final full update; the
//!     port always runs the full update (same visible result after release).
//! 17. **Window close / Escape**: none of the three AutoIt loops handles
//!     `$GUI_EVENT_CLOSE` or Escape (they spin forever).  The port treats the
//!     window close box and Escape like the dialog's Close button (cancels
//!     nested prompts first).
//! 18. **`$BMPBACK`/icon bitmaps**: dynamic icon painting uses the same
//!     `image` crate + `CreateDIBSection` approach as `native.rs`
//!     (`BM_SETIMAGE`/`STM_SETIMAGE`).  Missing modgraphics PNGs fall back to
//!     the shipped BMP placeholders (`bt_default48.bmp`, `bt_empty_default.bmp`,
//!     `icon_item.png` for the large icon button).
//! 19. **F58/F59 `$BSAVE` vs `$BTMENUSAVE`**: `$BTSAVE` writes to the custom
//!     mod store (no prompt), `$BTMENUSAVE` prompts `GT("Mod name")` with
//!     default `<name> Menu` / `<name> ProdChain` and exports the selected
//!     custom assets.  `$IMENUNAME` prompts use the raw `"Menu Name"` literal
//!     like the source (`GETUSERVALUE` CLEAN = 0); the mod-name prompt uses
//!     the translated `GT("Mod name")`.
//! 20. **Modal helpers**: the non-blocking core uses nested
//!     [`crate::dialogs::YesNo`] / `crate::app::Prompt` states so tests can
//!     drive every prompt with synthetic `UiEvent`s; the blocking loop uses a
//!     local message pump that only intercepts the dialog shortcut keys
//!     (Enter/Escape, Yes/No keys) so the prompt edit control stays typable.
//! 21. **QUICKLOAD pickers use the F07 `QUICKFROMDICT` dialog**: the source
//!     `QUICKLOAD` calls at 75290, 75975, 76330, 78439 and 78533 open the large
//!     780×640 browser with category tag tabs, an icon preview pane and
//!     multi-selection (`$MULTI = 1`).  The port replaces them with
//!     `picker_support`'s F07 dialog (`QUICKLOAD` itself is not ported):
//!     captions `("", GUI_TRANSLATE("Choose"))`, 400×300, one selection over
//!     the sorted GUID/name rows, no icon pane/tag tabs.  Filters are read
//!     read-only from the shipped `EditorFiles/*/xml.list` caches (absent or
//!     empty folders contribute no rows; an empty filter returns `None`
//!     without opening a dialog), and the picker is owned by the build-menu
//!     dialog (`$PARENT` is the dialog HWND):
//!     * F63 `$BMBOTTOMOBJECT` (78438–78444) — [`PAGER_OBJECT_PICKER_FILTER`]
//!       (`_tFarmsAll;_tFactoriesAll;_tPublicAll;_lProdChainAll;_lProdChainMODs`)
//!       → [`BuildMenuPagerDialog::set_bottom_object`] (text, icon, tooltip,
//!       `BMREFRESHLABEL`);
//!     * F63 `$BMLOAD` (78532–78537) — [`PAGER_MENU_PICKER_FILTER`]
//!       (`_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown`)
//!       → [`BuildMenuPagerDialog::load_menu_by_guid`] (`BMLOAD` + `BMUPDATE`);
//!     * F58 `$BTMENUADD` (75974–75991) — [`MENU_ADD_PICKER_FILTER`] →
//!       [`NewMenuDialog::add_objects`] into the first free tile; the source
//!       `$MULTI = 1` `;`-separated multi-selection is reduced to one object
//!       per invocation (F07 is single-selection);
//!     * F58 plain tile click / `NEWMENUBTN_INSERT` empty item (75280–75304,
//!       75843–75873) — [`MENU_TILE_PICKER_FILTER`] →
//!       [`NewMenuDialog::insert_object`] at the clicked tile;
//!     * F59 plain tier button click (76305–76335) —
//!       [`PRODCHAIN_TIER_PICKER_FILTER`] →
//!       [`NewProdChainDialog::set_tier_guid`] + `NEWPRODCHAINUPDATE`.
//!
//!     Each picker is planned by a pure function ([`plan_pager_object_picker`],
//!     [`plan_pager_menu_picker`], [`plan_menu_add_picker`],
//!     [`plan_menu_tile_picker`], [`plan_prodchain_tier_picker`] /
//!     [`BuildMenuPickerPlan`]) and run through
//!     `picker_support::pick_from_filter`; cancelling leaves the dialog
//!     unchanged and emits no notice.  [`picker_entries`] /
//!     [`picker_has_entries`] expose the same filter expansion for tests.
//!     One-shot seams [`BuildMenuPagerDialog::test_set_picker_result`] /
//!     [`test_set_picker_cancel`](BuildMenuPagerDialog::test_set_picker_cancel)
//!     (same methods on [`NewMenuDialog`] and [`NewProdChainDialog`]) prime
//!     the next picker click so tests never open a modal dialog.
//! 22. **F35 `CREATEMENUGUI`**: dead legacy form (`caller_count = 0`, no
//!     event loop in the source), superseded by F58/F63; not part of the
//!     F58/F59/F63 source flow (the standalone port of the F35 form lives in
//!     [`crate::menu_ui`]).
//! 23. **`$BTMENUICON` data field**: the DO_ONCE GUID refresh
//!     (`Case $BTMENUGUID`) only rewrote `$BTMENUGUID`; the legacy left the
//!     old GUID in the `$BTMENUICON` button data (`GUICtrlRead` is never used
//!     on it).  The port updates both data fields so the icon button keeps
//!     matching `$CGUID` after the refresh.
//! 24. **Save-As convenience API**: none of the three AutoIt loops uses a
//!     Save-As dialog (save/insert/export write into the fixed `0Menus` /
//!     `0Chains` mod folders, `<mod>` export folders and `new_mods`).  For
//!     callers that need a single validated ModOps file,
//!     [`NewMenuDialog::current_modops_xml`]/[`NewMenuDialog::save_modops_as`]/
//!     [`NewMenuDialog::save_modops_with_dialog`] (and the F59 equivalents)
//!     build the current asset with the backend XML part, run
//!     `validate_export_modops` and write it through the native
//!     `crate::app::save_file_dialog`; these methods are not bound to a new
//!     button.
//! 25. **F58/F59 menu-unhook `QUICKCHOICE`** (deviation 12): `$BTMENUUNHOOK`
//!     runs the `UNHOOKMENU` loop (75597–75656) over the selected rows.  The
//!     host menu GUIDs are the `@GUID` attributes of every aggregate `ModOp`
//!     whose direct child `Item/Building` equals the custom asset GUID
//!     (`//ModOp[Item/Building="MOD"]`, in aggregate order).  The picker is
//!     the real `choice.rs` [`QuickChoice`] (`QUICKCHOICE` 45681–45827) with
//!     `title0` [`UNHOOK_CHOICE_TITLE0`] (source literal "Remove from these
//!     menus", not translated), `title1` `translate(lang, "Choose")`,
//!     `$NUMSEL = 9999`, `$CHECKBOXES = 1`, 400×300, `LVS_SORTASCENDING`, both
//!     columns (`$SINGLE = 0`), owned by the F58/F59 dialog.  Checked GUIDs
//!     are returned `|`-joined; an empty result or cancel removes nothing.
//!     For each selected menu GUID the port calls
//!     `unhook_menu(aggregate, mod_guid, Some(menu_guid))`; each call removes
//!     every matching insertion ModOp of that host menu, while the legacy
//!     `UNHOOKMENU` removed only the first match per selected menu GUID and
//!     stopped (identical for the normal one-insertion-per-menu pair).  Row
//!     text comes from `resources.load_texts(lang)` (`TEXTFORID` of the
//!     shipped `texts_<lang>.xml`), so custom names held only in
//!     [`BuildMenuContext::names`] display as their GUID, like the F07
//!     pickers.  Several selected custom assets are processed in order (the
//!     source `For $T` loop with a nested `QUICKCHOICE` per asset); the
//!     nested dialog is owned by the F58/F59 dialog, disables it while open
//!     and re-enables/foregrounds it on close.  Closing the main window
//!     cancels the picker and closes the main dialog (deviation 17).  Test
//!     seams: `test_set_choice_result` / `test_set_choice_cancel` on
//!     [`NewMenuDialog`] and [`NewProdChainDialog`] queue one canned
//!     `QUICKCHOICE` outcome per nested call; `choice_dialog()` exposes the
//!     live dialog when no seam is primed.
//! 26. **`$BTMENUICON` PNG chooser**: F58 75959–75971 / F59 76432–76444 call
//!     `FileOpenDialog("Choose image", @ScriptDir &
//!     "\modgraphics\data\ui\2kimages\main\3dicons\", "PNG images (*.png)",
//!     $FD_FILEMUSTEXIST, "", $CREATENEWMENU)`, copy the selected file to
//!     `@ScriptDir\modgraphics\data\modgraphics\icons\<file><ext>`, update
//!     `$ODICTICONS`, repaint `$BTMENUICON` (`GUICTRLPUREPNG`) and set its
//!     text to `$CGUID`; `$XMLICONFILENAME` is a dead local in the source.
//!     The port keeps those semantics: clicking `$BTMENUICON` queues a file
//!     request (`take_file_request`), the non-blocking core consumes the
//!     result with `apply_icon_file_dialog` / `choose_icon_from`, and the
//!     blocking driver opens `GetOpenFileNameW` with title
//!     [`ICON_DIALOG_TITLE`], the PNG-only filter [`ICON_DIALOG_FILTER`],
//!     `OFN_FILEMUSTEXIST` and initial folder
//!     [`icon_dialog_initial_dir`] when it exists.  `GETITEMIMAGE` /
//!     `IMPORTIMAGE` (`icon_ui.rs`) is not involved: the source only uses
//!     `FileOpenDialog` + `FileCopy`.
//! 27. **Source-inert / not-in-source items**: `$BTHELPGLOBAL` (F63
//!     78262–78263) is created with `bt_help.bmp` but has no arm in the F63
//!     `Switch $NMSG` (nor any other handler), so the port keeps it inert
//!     (clicking it does nothing).  `CREATEMOD` / `packaging::package_mod`
//!     are not in `$BTMENUSAVE` (deviation 14).  XML search/import/history/
//!     menus are not part of F58/F59/F63 (the dead F35 Koda form is covered
//!     separately by [`crate::menu_ui`]), and none of F58/F59/F63 creates a
//!     context menu (`EXTRA_F58_MENUS` / `EXTRA_F59_MENUS` /
//!     `EXTRA_F63_MENUS` are empty; the source polls the right mouse button
//!     for tile deletion, which the port receives as `UiEvent::ContextMenu`).
//! 28. **`DESATURATEGUI_ON/OFF`**: none of the build-menu dialogs in this
//!     module calls `DESATURATEGUI_ON` in the AutoIt source — `CREATENEWMENU`
//!     (75666–76494), the F59 production-chain dialog, the F63 pager
//!     (`62710`–`62946` / `77900`+ area) and the dead F35 `CREATEMENUGUI`
//!     (62710–62778) have no call site in the `DESATURATEGUI_ON(` scan. The
//!     editor dimming calls at 71946/72433 belong to `FARM_EDITOR` /
//!     `FACTORY7_EDITOR` `$BTEXTRAS` overlays (host editors, outside this
//!     module). No desaturation guard is therefore created by the blocking
//!     helpers here; their plain parent disable/re-enable behaviour is kept.
//!
//! # Remaining gaps / host-owned follow-ups
//!
//! * All five F58/F59/F63 QUICKLOAD pickers are wired to the F07 dialog
//!   (deviation 21); the large `QUICKLOAD` browser itself (icon pane, category
//!   tabs, multi-selection, search box) is not ported, so `$BTMENUADD` adds
//!   one object per click instead of a `;`-separated batch
//!   ([`NewMenuDialog::add_objects`] still accepts a batch).
//! * `$BTMENUUNHOOK`'s host-menu picker lists names from the shipped
//!   `texts_<lang>.xml` only; custom names added to
//!   [`BuildMenuContext::names`] are not merged into `GameTexts`, so those
//!   rows fall back to the menu GUID (deviation 25).
//! * The live host editors' `$BTBUILDMENU` menu chooser (`CHECKBUILDMENU`
//!   67678–67686, `QUICKLOAD("", "_lMenuAll;_lMenuConsumable;_lMenuGoods;
//!   _lMenuResidents;_lMenuTown", 4, 0, $PARENT, 1)`) belongs to the
//!   Farm/Factory/Public editors, not to F58/F59/F63; exposing it in those
//!   hosts is a lead/host-editor follow-up (`menu_ui` notes the same).  The
//!   equivalent picker plan for the build-menu dialogs is
//!   [`plan_pager_menu_picker`] (`$BMLOAD`), ready to reuse in a host.
//!
//! Audited against the source and confirmed **inert / not in source** (not
//! gaps): `$BTHELPGLOBAL` (no handler, 78262–78263);
//! `packaging::package_mod` / `CREATEMOD` in `$BTMENUSAVE` (source only runs
//! the `AddModToPck` copies + `modtool.tag` + `DirCopy`); XML
//! search/import/history/menus (not in F58/F59/F63); context menus (none);
//! F35 `CREATEMENUGUI` (dead form, standalone port in `menu_ui`).

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::buildmenu::{
    AssetFiles, BuildMenuError, BuildMenuLayout, ChainMode, CustomAssetEntry, CustomAssetKind,
    IconTable, InsertMode, MENU_EDITOR_ENTRIES, NameTable, NewMenuPart, NewMenuWrite,
    NewMenuWriteReport, NewProdChainPart, NewProdChainWrite, NewProdChainWriteReport, TierSlots,
    append_new_menu_xml_part, append_new_prodchain_xml_part, arr_to_lv, bm_load, bm_scroll,
    bm_update, delete_custom_asset, get_prodchain_mode, guid_number, insert_new_menu,
    insert_new_prodchain, load_region_menu_categories, menu_in_use, merge_modops_fragment,
    new_menu_btn_delete, new_menu_btn_insert, new_menu_btn_load, new_menu_btn_move,
    new_menu_get_mods, new_menu_write_file, new_prodchain_load, new_prodchain_write_file,
    new_prodchains_get_mods, remove_all_custom_assets, unhook_menu,
};
use modtool_features::triggers::{
    TriggerFragment, TriggerNames, TriggerOutputOptions, render_trigger_fragment,
};
use modtool_mods::Guid;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, CreateFontW, DIB_RGB_COLORS, GetDC,
    GetDeviceCaps, HBITMAP, HFONT, LOGPIXELSY, ReleaseDC,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH, TTM_UPDATETIPTEXTW,
    TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, VK_CONTROL, VK_ESCAPE, VK_J, VK_N, VK_RETURN, VK_Y,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GWL_STYLE, GetWindowLongPtrW, HWND_BOTTOM,
    IsWindow, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, TranslateMessage, WM_CLOSE, WM_KEYDOWN, WM_QUIT, WS_EX_TOPMOST, WS_POPUP,
};

use crate::app::{
    APP_TITLE, LaunchOptions, Prompt, build_prompt, sanitize_file_name, save_file_dialog,
};
use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::dialogs::{YesNo, YesNoOptions, YesNoResult};
use crate::form::{Kind, Lang, translate};
use crate::form_data_extra;
use crate::loader::{AssetIndex, LoadedCatalog, SearchIndex};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box};
use crate::picker_support::{self, PickerEntry};
use crate::product::{GuidAllocator, free_guid_with_extra};
use crate::resources::Resources;
use crate::texts::GameTexts;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// `$COL_BACKCOLOR` (38611).
const COLOR_BACKCOLOR: u32 = 14_340_007;
/// `$COL_MODCOLOR` (38380).
const COLOR_MODCOLOR: u32 = 13_693_136;
/// `$COL_ORGCOLOR` (38381).
const COLOR_ORGCOLOR: u32 = 15_790_288;
/// Main shell size used by the AutoIt centring formulas (`$G_GUI_W`/`$G_GUI_H`).
const SHELL_W: i32 = 1600;
const SHELL_H: i32 = 692;
/// F63 default menu (`CREATEBUILDMENUGUI` line 78330).
pub const DEFAULT_PAGER_MENU: &str = "500945";
/// `BN_CLICKED`.
const BN_CLICKED: u16 = 0;
/// `WM_SETTEXT` / `WM_SETFONT`.
const WM_SETTEXT: u32 = 0x000C;
const WM_SETFONT: u32 = 0x0030;
/// `BM_SETIMAGE` / `STM_SETIMAGE`.
const BM_SETIMAGE: u32 = 0x00F7;
const STM_SETIMAGE: u32 = 0x0172;
/// `LVM_SETCOLUMNWIDTH`.
const LVM_SETCOLUMNWIDTH: u32 = 0x101E;
/// ListView notification codes (`commctrl.h` `NM_*` / `LVN_ITEMCHANGED`).
const NM_CLICK: i32 = -2;
const NM_DBLCLK: i32 = -3;
const LVN_ITEMCHANGED: i32 = -101;
/// Shortcut keys intercepted by the blocking modal pump.
const VK_ESCAPE_U: u32 = VK_ESCAPE as u32;
const KEYS_ESC: [u32; 1] = [VK_ESCAPE_U];
const KEYS_PROMPT: [u32; 2] = [VK_RETURN as u32, VK_ESCAPE_U];
const KEYS_YESNO: [u32; 5] = [
    VK_ESCAPE_U,
    VK_RETURN as u32,
    VK_Y as u32,
    VK_J as u32,
    VK_N as u32,
];

// ---------------------------------------------------------------------------
// Small Win32 / string helpers
// ---------------------------------------------------------------------------

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn set_hwnd_text(hwnd: HWND, text: &str) {
    if hwnd.is_null() {
        return;
    }
    let buffer = wide(text);
    unsafe {
        SendMessageW(hwnd, WM_SETTEXT, 0, buffer.as_ptr() as isize);
    }
}

/// AutoIt `Int()`-like numeric test (`Int($X) > 0`).
fn autoit_positive(value: &str) -> bool {
    guid_number(value) > 0
}

/// `GUICtrlSetData($CTRL, $GUID)` — the control text is the GUID.
fn set_ctrl_guid(form: &NativeForm, var: &str, guid: &str) {
    form.set_text(var, guid);
}

/// Load a BMP/PNG file into a 32-bit top-down DIB section (`native.rs`
/// `load_hbitmap` equivalent, duplicated because that helper is private).
fn load_hbitmap(path: &Path) -> Option<HBITMAP> {
    let decoded = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?
        .to_rgba8();
    let (width, height) = decoded.dimensions();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
        for (index, pixel) in decoded.pixels().enumerate() {
            let [r, g, b, a] = pixel.0;
            dst[index * 4] = b;
            dst[index * 4 + 1] = g;
            dst[index * 4 + 2] = r;
            dst[index * 4 + 3] = a;
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        Some(bitmap)
    }
}

/// Set a bitmap on a real Win32 button/picture control (`BM_SETIMAGE` /
/// `STM_SETIMAGE`).
fn apply_bitmap(hwnd: HWND, kind: Kind, path: &Path) -> bool {
    if hwnd.is_null() {
        return false;
    }
    let Some(bitmap) = load_hbitmap(path) else {
        return false;
    };
    let message = if kind == Kind::Pic {
        STM_SETIMAGE
    } else {
        BM_SETIMAGE
    };
    unsafe {
        SendMessageW(hwnd, message, 0, bitmap as isize);
    }
    true
}

/// `GUICtrlSetImage($CTRL, $APPRES & file)` resolved through `resources`.
fn set_control_image_res(resources: &Resources, hwnd: HWND, kind: Kind, file: &str) -> bool {
    let Some(path) = resources.res_file(file) else {
        return false;
    };
    apply_bitmap(hwnd, kind, &path)
}

/// Create an 11 pt / 10 pt Bookman Old Style `HFONT` (`GUICtrlSetFont`).
fn make_font(pt: f32, weight: u16) -> HFONT {
    let dpi = unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dpi = GetDeviceCaps(screen, LOGPIXELSY as i32);
        ReleaseDC(std::ptr::null_mut(), screen);
        if dpi <= 0 { 96 } else { dpi }
    };
    let height = -(((pt * dpi as f32) / 72.0).round() as i32);
    let face = wide("Bookman Old Style");
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            i32::from(weight),
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            face.as_ptr(),
        )
    }
}

fn set_hwnd_font(hwnd: HWND, font: HFONT) {
    if hwnd.is_null() || font.is_null() {
        return;
    }
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
    }
}

/// `SS_LEFT` / `SS_RIGHT` static text alignment (`GUICtrlSetStyle`).
fn set_label_right(hwnd: HWND, right: bool) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let updated = (style & !0x1F) | if right { 0x2 } else { 0x0 };
        SetWindowLongPtrW(hwnd, GWL_STYLE, updated as isize);
    }
}

fn ctrl_down() -> bool {
    unsafe { GetKeyState(VK_CONTROL as i32) < 0 }
}

/// Owner + centring options (`$G_GUI_X + ($G_GUI_W - $GUIW) / 2`).
fn create_options(parent: Option<HWND>, width: i32, height: i32) -> CreateOptions {
    match parent.filter(|hwnd| !hwnd.is_null()) {
        Some(owner) => CreateOptions {
            position: None,
            owner: Some(owner),
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: Some(((SHELL_W - width) / 2, (SHELL_H - height) / 2)),
        },
        None => CreateOptions {
            position: None,
            owner: None,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        },
    }
}

/// Real `tooltips_class32` window for runtime-created tooltips (the
/// `NativeForm` tooltip only knows controls that had a tooltip spec at
/// creation time).
struct DynamicTips {
    owner: HWND,
    hwnd: HWND,
    texts: HashMap<isize, String>,
}

impl DynamicTips {
    fn new(owner: HWND) -> Self {
        let class = wide("tooltips_class32");
        let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
                0,
                0,
                0,
                0,
                owner,
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            )
        };
        if !hwnd.is_null() {
            unsafe {
                SendMessageW(hwnd, TTM_SETMAXTIPWIDTH, 0, 420);
            }
        }
        Self {
            owner,
            hwnd,
            texts: HashMap::new(),
        }
    }

    /// `GUICtrlSetTip($CTRL, $TEXT)` or `GUICtrlSetTip($CTRL, "")` to clear.
    fn set_tip(&mut self, control: HWND, text: &str) {
        if self.hwnd.is_null() || control.is_null() {
            return;
        }
        let mut buffer = wide(text);
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        // comctl32 expects the pre-WinXP TOOLINFO size (without the trailing
        // `lpReserved` field): 64 bytes on x64 instead of 72. Passing
        // `size_of::<TTTOOLINFOW>()` makes TTM_ADDTOOLW / TTM_UPDATETIPTEXTW
        // fail silently (same rule as native.rs).
        info.cbSize = std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32;
        info.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        info.hwnd = self.owner;
        info.uId = control as usize;
        info.lpszText = buffer.as_mut_ptr();
        let key = control as isize;
        let message = if self.texts.contains_key(&key) {
            TTM_UPDATETIPTEXTW
        } else {
            TTM_ADDTOOLW
        };
        unsafe {
            SendMessageW(self.hwnd, message, 0, &info as *const TTTOOLINFOW as isize);
        }
        self.texts.insert(key, text.to_owned());
    }

    fn tip_text(&self, control: HWND) -> Option<&str> {
        self.texts.get(&(control as isize)).map(String::as_str)
    }
}

impl Drop for DynamicTips {
    fn drop(&mut self) {
        if !self.hwnd.is_null() && unsafe { IsWindow(self.hwnd) } != 0 {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// BuildMenuContext
// ---------------------------------------------------------------------------

/// Minimal empty [`LoadedCatalog`] for registered-range allocation when a
/// [`BuildMenuContext`] has an allocator but no loaded game catalog. The
/// allocator then skips `extra_used` and the creator's exhausted range still
/// falls back to the legacy base; dictionary/catalog collision guards run as
/// usual.
fn empty_loaded_catalog() -> Arc<LoadedCatalog> {
    let document = Document::parse("<AssetList><Assets/></AssetList>")
        .expect("built-in empty AssetList must parse");
    let catalog = modtool_anno::catalog::build_catalog_from_document(&document);
    let index = AssetIndex::build(&document, &catalog);
    let search = SearchIndex::build(&catalog);
    Arc::new(LoadedCatalog {
        path: PathBuf::from("<empty-buildmenu-catalog>"),
        file_bytes: 0,
        document,
        catalog,
        index,
        search,
        template_options: Vec::new(),
        diagnostic_count: 0,
        diagnostics: Vec::new(),
        load_duration: std::time::Duration::ZERO,
        node_count: 0,
        root_name: "AssetList".to_owned(),
    })
}

/// Explicit replacement for the AutoIt build-menu globals (`@ScriptDir`,
/// `$GGANNOPATH`, `$ODICTIONARY`, `$ODICTICONS`, `$G_USEDGUIDS`, `$APPRES`).
#[derive(Clone)]
pub struct BuildMenuContext {
    /// Writable working root (`app_dir` receives `EditorFiles/_lMenuMODs`,
    /// `_lProdChainMODs`, `_tAll`, `new_mods`; `mods_root` receives the custom
    /// mod folders).
    pub layout: BuildMenuLayout,
    /// Read-only asset wrapper resolver (`FILENAMEFROMID`/`FILENAMEWILD`).
    pub assets: AssetFiles,
    /// Merged build-menu database used by F63 `BMLOAD`.
    pub menu_db: PathBuf,
    /// `$ODICTIONARY` (`TEXTFORID` plus names added by the dialogs).
    pub names: NameTable,
    /// `$ODICTICONS` (`GUID -> icon path`; mutated by icon choices/GUID copies).
    pub icons: IconTable,
    /// Writable `@ScriptDir\modgraphics` root for copied icons.
    pub modgraphics_dir: PathBuf,
    /// Optional registered creator-range allocator (`--creator`/`--guid-registry`).
    pub allocator: Option<GuidAllocator>,
    /// Loaded catalog used by [`GuidAllocator::allocate`] when an allocator is set.
    pub catalog: Option<Arc<LoadedCatalog>>,
    /// `$G_USEDGUIDS` (allocated GUIDs; GETFREEGUID skips them).
    pub used_guids: Vec<String>,
}

impl BuildMenuContext {
    /// Build the default context for the discovered resources: writable
    /// working root `<workspace>/target/tmp/buildmenu-ui` (or the system temp
    /// dir), read-only asset resolver over the shipped `EditorFiles` plus the
    /// working `_tAll`, and the sorted `NameTable` for `lang`.
    pub fn from_resources(resources: &Resources, lang: Lang) -> Self {
        let orig_app = resources
            .modtool_dir
            .clone()
            .or_else(|| {
                resources
                    .editor_files
                    .as_ref()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        let work_root = match &resources.workspace_root {
            Some(root) => root.join("target").join("tmp").join("buildmenu-ui"),
            None => std::env::temp_dir().join("modtool-buildmenu-ui"),
        };
        let orig_ef = resources
            .editor_files
            .clone()
            .unwrap_or_else(|| orig_app.join("EditorFiles"));
        let layout = BuildMenuLayout::new(&work_root, work_root.join("mods"));
        let work_ef = layout.editor_files();
        let assets = AssetFiles::new([
            work_ef.join("_tAll"),
            orig_ef.join("_lMenuMODs"),
            orig_ef.join("_lProdChainMODs"),
            orig_ef.join("_tAll"),
            orig_ef.join("_lGlobalBuildMenu").join("all"),
            orig_ef.join("ProductionChain"),
        ])
        .with_prefer_mods(true);
        let menu_db = orig_ef
            .join("_lGlobalBuildMenu")
            .join("000000 BuildMenus.xml");
        let names = resources
            .texts_path(lang)
            .and_then(|path| load_name_table(&path).ok())
            .unwrap_or_default();
        Self {
            layout,
            assets,
            menu_db,
            names,
            icons: IconTable::new(),
            modgraphics_dir: work_root.join("modgraphics"),
            allocator: None,
            catalog: None,
            used_guids: Vec::new(),
        }
    }

    /// Build the default context and attach an optional registered-range GUID
    /// allocator (usually from
    /// [`crate::app::guid_allocator_from_options`]). `catalog` stays `None`
    /// unless [`Self::with_catalog`] or [`Self::with_allocator`] supplies a
    /// loaded catalog; without a catalog the allocator still allocates in the
    /// creator's registered range and skips `used_guids`/dictionary collisions.
    pub fn from_resources_with_options(
        resources: &Resources,
        lang: Lang,
        allocator: Option<GuidAllocator>,
    ) -> Self {
        let mut context = Self::from_resources(resources, lang);
        context.allocator = allocator;
        context
    }

    /// Alias of [`Self::from_resources_with_options`] for callers that prefer
    /// an explicit allocator constructor name.
    pub fn from_resources_with_allocator(
        resources: &Resources,
        lang: Lang,
        allocator: Option<GuidAllocator>,
    ) -> Self {
        Self::from_resources_with_options(resources, lang, allocator)
    }

    /// Build the default context from CLI [`LaunchOptions`]: `--creator` +
    /// `--guid-registry` are validated through
    /// [`crate::app::guid_allocator_from_options`] and any error (missing
    /// paired option, unreadable registry, unknown creator) is propagated as
    /// `Err(String)`. Without either option the context keeps the legacy
    /// `1400000000` allocation base.
    pub fn from_launch_options(
        resources: &Resources,
        lang: Lang,
        options: &LaunchOptions,
    ) -> Result<Self, String> {
        let allocator = crate::app::guid_allocator_from_options(options)?;
        Ok(Self::from_resources_with_options(
            resources, lang, allocator,
        ))
    }

    /// Attach a loaded game catalog used by the registered-range allocator to
    /// skip existing GUIDs (also useful with
    /// [`Self::from_resources_with_options`]).
    pub fn with_catalog(mut self, catalog: Arc<LoadedCatalog>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    /// Attach a registered creator-range GUID allocator (`GETFREEGUID` uses it
    /// before falling back to the legacy base `1400000000`) together with the
    /// loaded catalog whose GUIDs are reserved.
    pub fn with_allocator(mut self, allocator: GuidAllocator, catalog: Arc<LoadedCatalog>) -> Self {
        self.allocator = Some(allocator);
        self.catalog = Some(catalog);
        self
    }

    /// `TEXTFORID` through the context dictionary.
    pub fn text(&self, guid: &str) -> String {
        self.names.text_for_id(guid)
    }

    /// `GETFREEGUID` (57401–57410): next unused mod-range GUID, appended to
    /// `used_guids`.
    ///
    /// With a configured `GuidAllocator`, the next free GUID in the creator's
    /// registered range is requested through
    /// [`free_guid_with_extra`], reserving every numeric `used_guids` entry
    /// (including companion IDs) plus the catalog's existing GUIDs (an empty
    /// catalog is used when none was attached). A candidate that is already
    /// taken/duplicate falls back to the legacy upward scan from
    /// `layout.base_guid_lowest` (`1400000000` by default); the fallback also
    /// skips catalog GUIDs. Without an allocator the legacy scan is unchanged.
    pub fn next_guid(&mut self) -> String {
        let candidate = if let Some(allocator) = self.allocator.as_ref() {
            self.allocate_registered_guid(allocator)
        } else {
            self.scan_legacy_guid(None)
        };
        self.used_guids.push(candidate.clone());
        candidate
    }

    fn allocate_registered_guid(&self, allocator: &GuidAllocator) -> String {
        let extra_used: Vec<u32> = self
            .used_guids
            .iter()
            .filter_map(|guid| guid.trim().parse::<u32>().ok())
            .collect();
        if let Some(loaded) = self.catalog.as_deref() {
            let candidate = free_guid_with_extra(loaded, Some(allocator), &extra_used);
            if !self.guid_is_taken(&candidate, Some(loaded)) {
                return candidate;
            }
            return self.scan_legacy_guid(Some(loaded));
        }
        let empty = empty_loaded_catalog();
        let candidate = free_guid_with_extra(&empty, Some(allocator), &extra_used);
        if !self.guid_is_taken(&candidate, Some(&empty)) {
            return candidate;
        }
        self.scan_legacy_guid(Some(&empty))
    }

    /// True when `guid` is already recorded as used, named/iconed in the
    /// context dictionaries, or present in the attached catalog.
    fn guid_is_taken(&self, guid: &str, loaded: Option<&LoadedCatalog>) -> bool {
        self.used_guids.iter().any(|used| used.as_str() == guid)
            || self.names.is_named(guid)
            || self.icons.contains(guid)
            || loaded.is_some_and(|loaded| {
                loaded
                    .catalog
                    .assets
                    .iter()
                    .any(|asset| asset.guid.trim() == guid)
            })
    }

    /// Legacy `$G_BASEGUID` upward scan (`1400000000`, `1400000001`, …),
    /// skipping `used_guids` and dictionary entries; the allocator fallback
    /// additionally skips catalog GUIDs.
    fn scan_legacy_guid(&self, loaded: Option<&LoadedCatalog>) -> String {
        let mut number = u64::from(self.layout.base_guid_lowest);
        loop {
            let text = number.to_string();
            let used = self.used_guids.contains(&text)
                || self.names.is_named(&text)
                || self.icons.contains(&text)
                || loaded.is_some_and(|loaded| {
                    loaded
                        .catalog
                        .assets
                        .iter()
                        .any(|asset| asset.guid.trim() == text)
                });
            if !used {
                return text;
            }
            number += 1;
        }
    }

    /// Resolve the icon file of `guid` from `$ODICTICONS` (absolute or
    /// relative to the working `app_dir`); `None` when no readable file exists.
    pub fn icon_path_for(&self, guid: &str) -> Option<PathBuf> {
        let raw = self.icons.raw(guid)?.trim();
        if raw.is_empty() {
            return None;
        }
        let path = Path::new(raw);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.layout.app_dir.join(path)
        };
        resolved.is_file().then_some(resolved)
    }

    /// Copy the shipped `res/icon_item.png` into the writable modgraphics icon
    /// folder and return the raw dictionary path stored in `$ODICTICONS`
    /// (clean relative `IconFilename` in generated ModOps).
    pub fn default_icon_path(&self, resources: &Resources) -> String {
        let Some(source) = resources.res_file("icon_item.png") else {
            return String::new();
        };
        let dest = self
            .modgraphics_dir
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_item.png");
        if let Some(parent) = dest.parent()
            && fs::create_dir_all(parent).is_err()
        {
            return String::new();
        }
        if !dest.is_file() && fs::copy(&source, &dest).is_err() {
            return String::new();
        }
        dest.to_string_lossy().into_owned()
    }

    /// Merge the custom-mod language file of `lang` (`0Menus` and `0Chains`
    /// `data/config/gui/texts_<lang>.xml`) into `names`, so custom asset names
    /// saved by earlier sessions resolve through `TEXTFORID` like the legacy
    /// dictionary built from the Temp text cache.
    pub fn refresh_custom_names(&mut self, lang: Lang) {
        let file_name = lang.game_text_file();
        for kind in CustomAssetKind::ALL {
            let path = self.layout.custom_text_dir(kind).join(file_name);
            if !path.is_file() {
                continue;
            }
            if let Ok(pairs) = load_name_pairs(&path) {
                for (guid, text) in pairs {
                    self.names.insert(guid, text);
                }
            }
        }
    }

    /// Make sure an existing custom asset's `IconFilename` has a
    /// `$ODICTICONS` entry (the legacy startup icon cache is not present in
    /// the recovered distribution).
    pub fn register_existing_icon(&mut self, guid: &str) {
        if self
            .icons
            .raw(guid)
            .is_some_and(|raw| !raw.trim().is_empty())
        {
            return;
        }
        let Ok(Some(icon)) = self.assets.icon_filename(guid) else {
            return;
        };
        let icon = icon.trim();
        if icon.is_empty() {
            return;
        }
        let raw = self.modgraphics_dir.join(icon);
        self.icons.insert(guid, raw.to_string_lossy().into_owned());
    }
}

// ---------------------------------------------------------------------------
// QUICKLOAD pickers (F07 QUICKFROMDICT replacement)
// ---------------------------------------------------------------------------

/// F07 picker width used by the F58/F59/F63 QuickLoad pickers (matches the
/// other editor pickers; the source `QUICKLOAD` browser was 780×640).
pub const BUILD_MENU_PICKER_WIDTH: i32 = 400;
/// F07 picker height used by the F58/F59/F63 QuickLoad pickers.
pub const BUILD_MENU_PICKER_HEIGHT: i32 = 300;

/// F63 `$BMBOTTOMOBJECT` filter (AutoIt 78438–78439):
/// `QUICKLOAD("", "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lProdChainAll;_lProdChainMODs", 2, 0, $BUILDMENUGUI)`.
pub const PAGER_OBJECT_PICKER_FILTER: &str =
    "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lProdChainAll;_lProdChainMODs";
/// F63 `$BMLOAD` menu filter (AutoIt 78532–78533):
/// `QUICKLOAD("", "_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown", 4, 0, $PARENT, 1)`.
pub const PAGER_MENU_PICKER_FILTER: &str =
    "_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown";
/// F58 `$BTMENUADD` filter (AutoIt 75974–75975):
/// `QUICKLOAD("", "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs", 1, 0, $PARENT, 1, 1)`.
pub const MENU_ADD_PICKER_FILTER: &str = "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs";
/// F58 plain tile click / `NEWMENUBTN_INSERT` empty item filter (AutoIt
/// 75289–75290):
/// `QUICKLOAD("", "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_lResidents;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs", 1, 0, GETPARENTGUI(), 1, 0)`.
pub const MENU_TILE_PICKER_FILTER: &str = "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_lResidents;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs";
/// F59 tier button filter (AutoIt 76330):
/// `QUICKLOAD("", "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs", 1, 0, GETPARENTGUI(), 1, 0)`.
pub const PRODCHAIN_TIER_PICKER_FILTER: &str = "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs";

/// Pure description of one F58/F59/F63 `QUICKLOAD` picker invocation (fed to
/// the F07 `QUICKFROMDICT` dialog through [`picker_support`]).
///
/// Deviation from the source: the 780×640 `QUICKLOAD` browser (category tag
/// tabs, icon preview pane, multi-selection) is not ported; every call site
/// opens the F07 dialog with captions `("", GUI_TRANSLATE("Choose"))`,
/// 400×300, sorted, one selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildMenuPickerPlan {
    /// `$TITLE0` caption of the F07 dialog (empty, like the other editor
    /// pickers).
    pub title0: String,
    /// `$TITLE1` caption (translated `"Choose"`).
    pub title1: String,
    /// `EditorFiles` list-cache filter expanded by [`picker_support`].
    pub filter: &'static str,
    /// F07 dialog width (400).
    pub width: i32,
    /// F07 dialog height (300).
    pub height: i32,
    /// `LVS_SORTASCENDING` row sort (always true, like
    /// `picker_support::pick_from_filter`).
    pub sort: bool,
}

impl BuildMenuPickerPlan {
    /// Build a plan with captions `("", translate(lang, "Choose"))`, 400×300,
    /// sorted.
    pub fn new(lang: Lang, filter: &'static str) -> Self {
        Self {
            title0: String::new(),
            title1: translate(lang, "Choose"),
            filter,
            width: BUILD_MENU_PICKER_WIDTH,
            height: BUILD_MENU_PICKER_HEIGHT,
            sort: true,
        }
    }
}

/// Picker plan for F63 `$BMBOTTOMOBJECT` (AutoIt 78438–78439).
pub fn plan_pager_object_picker(lang: Lang) -> BuildMenuPickerPlan {
    BuildMenuPickerPlan::new(lang, PAGER_OBJECT_PICKER_FILTER)
}

/// Picker plan for F63 `$BMLOAD` (AutoIt 78532–78533).
pub fn plan_pager_menu_picker(lang: Lang) -> BuildMenuPickerPlan {
    BuildMenuPickerPlan::new(lang, PAGER_MENU_PICKER_FILTER)
}

/// Picker plan for F58 `$BTMENUADD` (AutoIt 75974–75975).
pub fn plan_menu_add_picker(lang: Lang) -> BuildMenuPickerPlan {
    BuildMenuPickerPlan::new(lang, MENU_ADD_PICKER_FILTER)
}

/// Picker plan for a plain F58 tile click / `NEWMENUBTN_INSERT` empty item
/// (AutoIt 75289–75290, 75843–75873).
pub fn plan_menu_tile_picker(lang: Lang) -> BuildMenuPickerPlan {
    BuildMenuPickerPlan::new(lang, MENU_TILE_PICKER_FILTER)
}

/// Picker plan for a plain F59 tier button click (AutoIt 76330).
pub fn plan_prodchain_tier_picker(lang: Lang) -> BuildMenuPickerPlan {
    BuildMenuPickerPlan::new(lang, PRODCHAIN_TIER_PICKER_FILTER)
}

// ---------------------------------------------------------------------------
// UNHOOKMENU QUICKCHOICE picker (F58 75926–75940 / F59 76418–76432)
// ---------------------------------------------------------------------------

/// `QUICKCHOICE` `$TITLE0` of the F58/F59 `$BTMENUUNHOOK` host-menu picker
/// (source `UNHOOKMENU` 75612: literal `"Remove from these menus"`, not
/// passed through `GUI_TRANSLATE`).
pub const UNHOOK_CHOICE_TITLE0: &str = "Remove from these menus";
/// `$NUMSEL` of the unhook picker (75612: `9999` = any number of checked
/// rows; the `QuickChoice` `>= 1000` rule enables `$OK` after a checkbox
/// event).
pub const UNHOOK_CHOICE_NUMSEL: i32 = 9999;
/// `$WIDTH` of the unhook picker (`QUICKCHOICE` default 400).
pub const UNHOOK_CHOICE_WIDTH: i32 = 400;
/// `$HEIGHT` of the unhook picker (`QUICKCHOICE` default 300).
pub const UNHOOK_CHOICE_HEIGHT: i32 = 300;

/// Host menu GUIDs of the insertion ModOps that reference `mod_guid`
/// (`UNHOOKMENU` 75602–75611: `//ModOp[Item/Building="<mod>"]` → `@GUID`
/// attribute, in aggregate order, duplicates kept like the source array).
fn host_menu_guids_for_mod(aggregate: &Path, mod_guid: &str) -> Vec<String> {
    let mod_guid = mod_guid.trim();
    if mod_guid.is_empty() {
        return Vec::new();
    }
    let Ok(bytes) = fs::read(aggregate) else {
        return Vec::new();
    };
    let Ok(doc) = Document::parse_bytes(&bytes) else {
        return Vec::new();
    };
    let mut menus = Vec::new();
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        let references_mod = doc.child_elements(modop).any(|item| {
            doc.name(item) == Some("Item")
                && doc
                    .child_text(item, "Building")
                    .is_some_and(|text| text.trim() == mod_guid)
        });
        if !references_mod {
            continue;
        }
        if let Some(guid) = doc.attr(modop, "GUID") {
            let guid = guid.trim();
            if !guid.is_empty() {
                menus.push(guid.to_owned());
            }
        }
    }
    menus
}

/// Open the F09 `QUICKCHOICE` dialog of `UNHOOKMENU` (75612):
/// `QUICKCHOICE("Remove from these menus", GUI_TRANSLATE("Choose"),
/// $GUIDS_ARR, GETPARENTGUI(), 9999, 1)` — 400×300, sorted, checkbox
/// multi-selection, both columns (`$SINGLE = 0`).  Row captions are
/// `TEXTFORID` from the shipped `texts_<lang>.xml` cache (loaded once into
/// `texts_cache`), like the F07 pickers.
fn open_unhook_choice(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts_cache: &mut Option<GameTexts>,
    choices: &[String],
) -> Result<QuickChoice, String> {
    let texts = texts_cache.get_or_insert_with(|| resources.load_texts(lang).unwrap_or_default());
    let title1 = translate(lang, "Choose");
    QuickChoice::open(
        QuickChoiceParams {
            parent,
            lang,
            title0: UNHOOK_CHOICE_TITLE0,
            title1: &title1,
            choices,
            numsel: UNHOOK_CHOICE_NUMSEL,
            checkboxes: 1,
            width: UNHOOK_CHOICE_WIDTH,
            height: UNHOOK_CHOICE_HEIGHT,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts,
        },
        resources,
    )
}

/// Entries offered by a filter-backed picker: read read-only from the shipped
/// `EditorFiles` list caches (`xml.list`, falling back to loose `*.xml`) and
/// labelled with `TEXTFORID` (cache-name fallback), exactly like
/// `picker_support::pick_from_filter`.
pub fn picker_entries(resources: &Resources, texts: &GameTexts, filter: &str) -> Vec<PickerEntry> {
    let mut entries = picker_support::list_filter_entries(resources, filter);
    picker_support::apply_texts(&mut entries, texts);
    entries
}

/// True when `filter` resolves to at least one entry in
/// `resources.editor_files`. Empty/missing folders yield `false`; the picker
/// then returns `None` without opening a modal dialog.
pub fn picker_has_entries(resources: &Resources, filter: &str) -> bool {
    !picker_support::list_filter_entries(resources, filter).is_empty()
}

/// Run one [`BuildMenuPickerPlan`] through the F07 `QUICKFROMDICT` dialog
/// ([`picker_support::pick_from_filter`]). A primed test seam result or
/// cancel is consumed without opening a dialog; an empty filter returns
/// `None` before the dialog (and before loading `GameTexts`).
fn run_picker_plan(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts_cache: &mut Option<GameTexts>,
    plan: &BuildMenuPickerPlan,
    seam: &mut Option<Option<String>>,
) -> Option<String> {
    if let Some(primed) = seam.take() {
        return primed
            .map(|guid| guid.trim().to_owned())
            .filter(|guid| !guid.is_empty());
    }
    if !picker_has_entries(resources, plan.filter) {
        return None;
    }
    let texts = texts_cache.get_or_insert_with(|| resources.load_texts(lang).unwrap_or_default());
    picker_support::pick_from_filter(
        parent,
        lang,
        resources,
        texts,
        &plan.title0,
        &plan.title1,
        plan.filter,
        plan.width,
        plan.height,
    )
}

/// Parse a `texts_<lang>.xml` / `texts_*.xml` ModOps file into `(GUID, text)`
/// pairs.
fn load_name_pairs(path: &Path) -> Result<Vec<(String, String)>, String> {
    use quick_xml::Reader;
    use quick_xml::events::Event;
    use std::io::BufReader;

    let file =
        fs::File::open(path).map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut guid = String::new();
    let mut text = String::new();
    let mut map: HashMap<String, String> = HashMap::new();
    // Retail `texts_<lang>.xml`: TextExport/Texts/Text; custom mod language
    // files (`ADDGUITEXT`): ModOps/ModOp/Text.
    let is_text_root = |stack: &[Vec<u8>]| {
        stack.len() >= 3
            && stack[2] == b"Text"
            && ((stack[0] == b"TextExport" && stack[1] == b"Texts")
                || (stack[0] == b"ModOps" && stack[1] == b"ModOp"))
    };
    loop {
        buffer.clear();
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) => {
                let name = element.name().as_ref().to_vec();
                stack.push(name);
                if stack.len() == 3 && is_text_root(&stack) {
                    guid.clear();
                    text.clear();
                }
            }
            Ok(Event::End(element)) => {
                if element.name().as_ref() == b"Text" && stack.len() == 3 && is_text_root(&stack) {
                    let key = guid.trim();
                    if !key.is_empty() {
                        map.entry(key.to_owned()).or_insert_with(|| text.clone());
                    }
                }
                stack.pop();
            }
            Ok(Event::Text(value)) => {
                let unescaped = value
                    .unescape()
                    .map(|cow| cow.into_owned())
                    .unwrap_or_default();
                if stack.last().is_some_and(|name| name == b"GUID") {
                    guid.push_str(&unescaped);
                } else if stack.len() == 4 && is_text_root(&stack) && stack[3] == b"Text" {
                    text.push_str(&unescaped);
                }
            }
            Ok(Event::CData(value)) => {
                if stack.len() == 4 && is_text_root(&stack) && stack[3] == b"Text" {
                    text.push_str(&String::from_utf8_lossy(value.as_ref()));
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => {
                return Err(format!("cannot parse {}: {error}", path.display()));
            }
            _ => {}
        }
    }
    Ok(map.into_iter().collect())
}

/// Parse a `texts_<lang>.xml` file into a [`NameTable`] (same lookup as
/// `GameTexts`, but insertable like `$ODICTIONARY`).
fn load_name_table(path: &Path) -> Result<NameTable, String> {
    Ok(NameTable::from_pairs(load_name_pairs(path)?))
}

/// Staging helper: build the backend ModOps part against a throw-away
/// `mods_root`, serialize it and run `validate_export_modops` before any real
/// file is written. Returns the validated XML and the lint notes.
fn staged_modops_xml<F>(layout: &BuildMenuLayout, build: F) -> Result<(String, Vec<String>), String>
where
    F: FnOnce(&BuildMenuLayout, &mut Document) -> Result<usize, BuildMenuError>,
{
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let scratch = std::env::temp_dir().join(format!(
        "modtool-buildmenu-validate-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let scratch_layout = BuildMenuLayout {
        mods_root: scratch.clone(),
        ..layout.clone()
    };
    let mut doc = Document::parse("<ModOps></ModOps>").map_err(|error| error.to_string())?;
    let result = build(&scratch_layout, &mut doc);
    let _ = fs::remove_dir_all(&scratch);
    result.map_err(|error| error.to_string())?;
    let xml = String::from_utf8_lossy(&doc.to_bytes()).into_owned();
    let notes = crate::packaging::validate_export_modops(&xml)?;
    Ok((xml, notes))
}

/// [`staged_modops_xml`] for the save/insert flows that only need the notes.
fn validate_staged_modops<F>(layout: &BuildMenuLayout, build: F) -> Result<Vec<String>, String>
where
    F: FnOnce(&BuildMenuLayout, &mut Document) -> Result<usize, BuildMenuError>,
{
    staged_modops_xml(layout, build).map(|(_, notes)| notes)
}

/// `OUTPUTTRIGGERS($APPTEMP & "temp_trigger.xml", $ID, "")` for the F59
/// production-chain writer (`NEWPRODCHAINWRITEFILE`, 76529–76541).
///
/// The build-menu dialog has none of the trigger radio controls
/// (`$CTRIGGEROBJECT` / `$CTRIGGERUNLOCK` / `$CTRIGGERPOPULATION`), so the
/// AutoIt `OUTPUTTRIGGERS` (54791–54812) falls through to
/// `OUTPUTTRIGGERTRUE($OUTFILE, $ID, "")` (54730–54779): one always-true
/// trigger unlocking and unhiding the chain (`$CHAINGUID` is empty and
/// `$G_PASSIVEGUID` is unset in this editor).  The trigger asset GUID comes
/// from [`BuildMenuContext::next_guid`] — the port of the
/// `GETFREEGUID($G_BASEGUID)` call in `OUTPUTTRIGGERHEADER` (54718) — so the
/// registered creator-range allocator and `used_guids` stay authoritative.
/// The returned bare `<ModOp …>…</ModOp>` fragment matches the bytes
/// `OUTPUTTRIGGER*` wrote to `temp_trigger.xml`; the backend
/// `merge_modops_fragment` (the `MERGEXML` port) appends it to the chain
/// aggregate.
fn prodchain_trigger_fragment(
    context: &mut BuildMenuContext,
    cguid: &str,
) -> Result<String, String> {
    let cguid = cguid.trim();
    let asset =
        Guid::parse(cguid).map_err(|error| format!("invalid chain GUID {cguid:?}: {error}"))?;
    let trigger_text = context.next_guid();
    let trigger_guid = Guid::parse(&trigger_text)
        .map_err(|error| format!("invalid trigger GUID {trigger_text:?}: {error}"))?;
    let options = TriggerOutputOptions::default();
    let mut names = TriggerNames::new();
    let asset_text = context.text(cguid);
    if !asset_text.is_empty() {
        names.insert(asset, asset_text);
    }
    Ok(render_trigger_fragment(
        &TriggerFragment::AlwaysTrue,
        asset,
        trigger_guid,
        &options,
        &names,
    ))
}

/// Create the custom mod `assets.xml` when missing (`CREATEMODROOT` +
/// `_XMLCREATEFILE(..., "ModOps")`, F58 75673–75677 / F59 76121–76124).
fn ensure_custom_assets_file(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
) -> Result<(), String> {
    let path = layout.custom_assets_path(kind);
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::write(&path, "<ModOps></ModOps>\n")
        .map_err(|error| format!("cannot create {}: {error}", path.display()))
}

fn copy_dir_all(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination)
        .map_err(|error| format!("cannot create {}: {error}", destination.display()))?;
    let entries = fs::read_dir(source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_dir_all(&path, &target)?;
        } else {
            fs::copy(&path, &target)
                .map_err(|error| format!("cannot copy {}: {error}", path.display()))?;
        }
    }
    Ok(())
}

/// `FileOpenDialog` title of the `$BTMENUICON` chooser (F58 75959 / F59
/// 76432: literal `"Choose image"`).
pub const ICON_DIALOG_TITLE: &str = "Choose image";
/// `FileOpenDialog` filter of the `$BTMENUICON` chooser (source
/// `"PNG images (*.png)"`; `$FD_FILEMUSTEXIST` is mapped to
/// `OFN_FILEMUSTEXIST`).
pub const ICON_DIALOG_FILTER: &str = "PNG images (*.png)";

/// Initial folder of the `$BTMENUICON` chooser
/// (`@ScriptDir & "\modgraphics\data\ui\2kimages\main\3dicons\"`).
pub fn icon_dialog_initial_dir(modgraphics_dir: &Path) -> PathBuf {
    modgraphics_dir
        .join("data")
        .join("ui")
        .join("2kimages")
        .join("main")
        .join("3dicons")
}

/// Native Open dialog for the `$BTMENUICON` PNG chooser (`FileOpenDialog`,
/// F58 75959 / F59 76432).  Only the blocking driver opens this OS dialog.
fn open_png_dialog(owner: HWND, initial_dir: Option<&Path>) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    };
    let mut file = [0u16; 1024];
    let filter_wide = format!("{ICON_DIALOG_FILTER}\0*.png\0\0");
    let filter: Vec<u16> = filter_wide.encode_utf16().collect();
    let title = wide(ICON_DIALOG_TITLE);
    let extension = wide("png");
    let initial = initial_dir.map(|dir| wide(&dir.to_string_lossy()));
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.lpstrDefExt = extension.as_ptr();
    if let Some(initial) = &initial {
        ofn.lpstrInitialDir = initial.as_ptr();
    }
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
}

/// Modal message pump that only turns the dialog's shortcut keys into
/// [`UiEvent::Key`] and lets every other key reach the focused control
/// (needed so the nested `GETUSERVALUE` edit stays typable).
fn pump_ui(intercept: &[u32]) -> (bool, Vec<UiEvent>) {
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 15, QS_ALLINPUT);
    }
    let mut keys = Vec::new();
    let mut quit = false;
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if message.message == WM_QUIT {
                quit = true;
                break;
            }
            let vk = message.wParam as u32;
            if message.message == WM_KEYDOWN && intercept.contains(&vk) {
                keys.push(UiEvent::Key {
                    vk,
                    ctrl: GetKeyState(VK_CONTROL as i32) < 0,
                    window: message.hwnd as isize,
                });
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let mut events = drain_events();
    events.extend(keys);
    (quit, events)
}

/// Non-blocking dialog core used by the generic blocking modal runner.
trait BlockingDialog: Sized {
    type Output;
    fn dlg_form(&self) -> &NativeForm;
    fn dlg_parent(&self) -> Option<HWND>;
    fn dlg_is_finished(&self) -> bool;
    fn dlg_handle_event(&mut self, event: UiEvent) -> bool;
    fn dlg_outcome(&mut self) -> Self::Output;
    fn dlg_intercept_keys(&self) -> &'static [u32];
    fn dlg_take_notice(&mut self) -> Option<String>;
    /// Perform pending external-dialog work (native file chooser).
    fn dlg_poll_pending(&mut self) {}
}

/// Blocking modal loop shared by [`create_build_menu_gui`],
/// [`create_new_menu`] and [`create_new_prod_chain`]:
///
/// * disables the parent while the dialog is open;
/// * pumps native messages and feeds drained events (with shortcut keys) to
///   the dialog until it finishes;
/// * a `WM_CLOSE` on the parent cancels the dialog and is re-posted after the
///   parent was re-enabled;
/// * drops the dialog (destroying its HWND), re-enables the parent and brings
///   it to the foreground;
/// * shows queued notices as native message boxes (`SHOWINFOMSG`/`MsgBox`).
fn run_modal_dialog<D: BlockingDialog>(mut dialog: D) -> D::Output {
    let parent = dialog.dlg_parent();
    let hwnd = dialog.dlg_form().hwnd;
    let parent_live =
        parent.filter(|handle| !handle.is_null() && unsafe { IsWindow(*handle) } != 0);
    if let Some(handle) = parent_live {
        unsafe {
            EnableWindow(handle, 0);
        }
    }
    // The dialog was created hidden (blocking wrappers pass `show = false`);
    // show and foreground it only after the parent is disabled and only when
    // the dialog did not already finish during startup (e.g. "Export mod
    // first." early exit).
    let mut parent_close = false;
    let mut finished = dialog.dlg_is_finished();
    if !finished {
        dialog.dlg_form().show();
        dialog.dlg_form().foreground();
    }
    loop {
        while let Some(notice) = dialog.dlg_take_notice() {
            message_box(hwnd, &notice, APP_TITLE, 0x40);
        }
        if finished {
            break;
        }
        dialog.dlg_poll_pending();
        let (quit, events) = pump_ui(dialog.dlg_intercept_keys());
        if quit {
            break;
        }
        for event in events {
            if let Some(handle) = parent_live
                && matches!(event, UiEvent::Close { window } if window == handle as isize)
            {
                parent_close = true;
                finished = dialog.dlg_handle_event(UiEvent::Close {
                    window: hwnd as isize,
                });
                break;
            }
            if dialog.dlg_handle_event(event) {
                finished = true;
                break;
            }
            if dialog.dlg_is_finished() {
                finished = true;
                break;
            }
        }
        if !finished && !dialog.dlg_form().is_alive() {
            break;
        }
        finished = finished || dialog.dlg_is_finished();
    }
    let output = dialog.dlg_outcome();
    drop(dialog);
    if let Some(handle) = parent_live {
        unsafe {
            EnableWindow(handle, 1);
            SetForegroundWindow(handle);
            if parent_close {
                PostMessageW(handle, WM_CLOSE, 0, 0);
            }
        }
    }
    output
}

// ---------------------------------------------------------------------------
// F63 — CREATEBUILDMENUGUI (78249–78546)
// ---------------------------------------------------------------------------

/// One of the four region buttons created by `CREATEBUILDMENUGUI`
/// (78296–78307).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionKind {
    /// `$BMMODERATE` — "Old World", region token `Moderate`.
    Moderate,
    /// `$BMCOLONY01` — "New World", region token `Colony01`.
    Colony01,
    /// `$BMARCTIC` — "Arctic", region token `Arctic`.
    Arctic,
    /// `$BMAFRICA` — "Enbesa", region token `Africa`.
    Africa,
}

impl RegionKind {
    /// All four regions in source creation order (`$BMAFRICA`, `$BMARCTIC`,
    /// `$BMCOLONY01`, `$BMMODERATE` are created bottom-up).
    pub const ALL: [RegionKind; 4] = [
        RegionKind::Moderate,
        RegionKind::Colony01,
        RegionKind::Arctic,
        RegionKind::Africa,
    ];

    /// Token used in the construction menu asset (`//RegionMenu/<token>`).
    pub const fn asset_name(self) -> &'static str {
        match self {
            RegionKind::Moderate => "Moderate",
            RegionKind::Colony01 => "Colony01",
            RegionKind::Arctic => "Arctic",
            RegionKind::Africa => "Africa",
        }
    }

    /// AutoIt button variable.
    pub const fn button_var(self) -> &'static str {
        match self {
            RegionKind::Moderate => "$BMMODERATE",
            RegionKind::Colony01 => "$BMCOLONY01",
            RegionKind::Arctic => "$BMARCTIC",
            RegionKind::Africa => "$BMAFRICA",
        }
    }
}

/// Inputs of [`BuildMenuPagerDialog::open`] / [`create_build_menu_gui`].
#[derive(Debug, Clone)]
pub struct BuildMenuPagerOptions {
    /// `$PARENT` (`None` centres on the primary monitor like `$PARENT = 0`).
    pub parent: Option<HWND>,
    /// `GUICtrlRead($IGUID)` — the editor object shown in `$BMBOTTOMOBJECT`.
    pub current_guid: String,
    /// `BMLOAD(...)` menu at startup (the source uses `"500945"`).
    pub initial_menu: String,
}

impl Default for BuildMenuPagerOptions {
    fn default() -> Self {
        Self {
            parent: None,
            current_guid: String::new(),
            initial_menu: DEFAULT_PAGER_MENU.to_owned(),
        }
    }
}

/// Return value of [`BuildMenuPagerDialog`] / [`create_build_menu_gui`]
/// (`$G_LOADEDMENU` + the selected menu state at close).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildMenuPagerOutcome {
    /// `$CURSELMENU` / `$BMMENUGUID` (last loaded menu).
    pub menu_guid: String,
    /// `$G_LOADEDMENU` (entries of the loaded menu after the icon filter).
    pub entries: Vec<String>,
    /// `$BMLASTBUTTON` (0 = no pager button clicked yet).
    pub last_button: usize,
    /// `$IMODE` (0 = before, 1 = after, 2 = replace).
    pub mode: u8,
    /// True when the dialog finished (Close button, close box or Escape).
    pub closed: bool,
}

/// Non-blocking core of `CREATEBUILDMENUGUI` (F63).
pub struct BuildMenuPagerDialog {
    form: NativeForm,
    resources: Resources,
    lang: Lang,
    context: BuildMenuContext,
    names: NameTable,
    assets: AssetFiles,
    menu_db: PathBuf,
    // Permissive icon table for `bm_load` (no icon cache ships with the
    // recovered distribution; all menu entries are kept).
    menu_icons: IconTable,
    base_guid: u32,
    entries: Vec<String>,
    entries_is_array: bool,
    menu_guid: String,
    start: usize,
    mode: u8,
    last_button: usize,
    region: RegionKind,
    bottom_object: String,
    marker_rect: (i32, i32, i32, i32),
    object_rect: (i32, i32, i32, i32),
    label_rect: (i32, i32, i32, i32),
    finished: bool,
    notices: Vec<String>,
    tips: DynamicTips,
    font_bold: HFONT,
    font_normal: HFONT,
    parent: Option<HWND>,
    picker_texts: Option<GameTexts>,
    picker_seam: Option<Option<String>>,
}

impl BuildMenuPagerDialog {
    /// Build the F63 window (`CREATEBUILDMENUGUI` 78251–78326) and run the
    /// startup sequence: pager `BMLOAD("500945")` + `BMUPDATE`, region
    /// category lists, `$BMBOTTOMOBJECT` text/icon, `GUISetState(@SW_SHOW)`.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        context: BuildMenuContext,
        options: BuildMenuPagerOptions,
    ) -> Result<Self, String> {
        Self::open_internal(resources, lang, context, options, true)
    }

    fn open_internal(
        resources: &Resources,
        lang: Lang,
        context: BuildMenuContext,
        options: BuildMenuPagerOptions,
        show_window: bool,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form("F63")
            .ok_or_else(|| "form spec F63 (CREATEBUILDMENUGUI) is missing".to_owned())?;
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            create_options(options.parent, spec.window.width, spec.window.height),
        )?;
        let context_snapshot = context.clone();
        let BuildMenuContext {
            layout,
            assets,
            menu_db,
            names,
            icons: _,
            modgraphics_dir: _,
            allocator: _,
            catalog: _,
            used_guids: _,
        } = context;
        let tips = DynamicTips::new(form.hwnd);
        let font_bold = make_font(11.0, 800);
        let font_normal = make_font(11.0, 200);
        let menu_icons = menu_db_icon_map(&menu_db);
        let initial_menu = if options.initial_menu.trim().is_empty() {
            DEFAULT_PAGER_MENU.to_owned()
        } else {
            options.initial_menu.trim().to_owned()
        };
        let mut dialog = Self {
            form,
            resources: resources.clone(),
            lang,
            context: context_snapshot,
            names,
            assets,
            menu_db,
            menu_icons,
            base_guid: layout.base_guid_lowest,
            entries: Vec::new(),
            entries_is_array: false,
            menu_guid: initial_menu.clone(),
            start: 0,
            mode: 1,
            last_button: 0,
            region: RegionKind::Moderate,
            bottom_object: String::new(),
            marker_rect: (-100, -100, 48, 27),
            object_rect: (-100, -100, 48, 48),
            label_rect: (-100, -100, 48, 48),
            finished: false,
            notices: Vec::new(),
            tips,
            font_bold,
            font_normal,
            parent: options.parent,
            picker_texts: None,
            picker_seam: None,
        };
        // `$BMMENUGUID` hidden label text "500945" is part of the spec;
        // `$BMMENULABEL` is created with `TEXTFORID("500945")` (78275).
        dialog.form.set_text("$BMMENUGUID", &initial_menu);
        let initial_label = dialog.names.text_for_id(&initial_menu);
        dialog.form.set_text("$BMMENULABEL", &initial_label);
        // `GUICTRLSETPNG($BMTOGGLE, bt_menu_next.bmp)` (78327).
        dialog.set_image_var("$BMTOGGLE", "bt_menu_next.bmp");
        // `$BMMENU = BMLOAD("500945")` + `BMUPDATE($BUILDMENUGUI, 0)`.
        dialog.load_menu(&initial_menu);
        dialog.bm_update_page();
        // `BMUPDATELV` for the Moderate tier / building-category lists.
        dialog.fill_region_lists(RegionKind::Moderate, false);
        if let Some(hwnd) = dialog.form.hwnd_by_var("$BMMODERATE") {
            set_hwnd_font(hwnd, dialog.font_bold);
        }
        // `GUICtrlSetData($BMBOTTOMOBJECT, GUICtrlRead($IGUID))` + icon.
        dialog.bottom_object = options.current_guid.trim().to_owned();
        dialog
            .form
            .set_text("$BMBOTTOMOBJECT", &dialog.bottom_object);
        dialog.paint_bottom_object_icon();
        if show_window {
            dialog.form.show();
        }
        Ok(dialog)
    }

    /// The live native form (controls, texts, visibility, rects, ListViews).
    pub fn form(&self) -> &NativeForm {
        &self.form
    }

    /// Snapshot of the build-menu context (dictionary, menu DB, asset resolver).
    pub fn context(&self) -> &BuildMenuContext {
        &self.context
    }

    /// Dialogs parse/save settings for `CURSELMENU` snapshots.
    pub fn outcome(&self) -> BuildMenuPagerOutcome {
        BuildMenuPagerOutcome {
            menu_guid: self.menu_guid.clone(),
            entries: self.entries.clone(),
            last_button: self.last_button,
            mode: self.mode,
            closed: self.finished,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn menu_guid(&self) -> &str {
        &self.menu_guid
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn start(&self) -> usize {
        self.start
    }

    pub fn mode(&self) -> u8 {
        self.mode
    }

    pub fn last_button(&self) -> usize {
        self.last_button
    }

    pub fn region(&self) -> RegionKind {
        self.region
    }

    pub fn bottom_object(&self) -> &str {
        &self.bottom_object
    }

    /// Pending honest notices (message box text in blocking mode).
    pub fn take_notice(&mut self) -> Option<String> {
        if self.notices.is_empty() {
            None
        } else {
            Some(self.notices.remove(0))
        }
    }

    /// Tooltip text currently attached to a pager button (`GETTIP`).
    pub fn pager_tip(&self, slot: usize) -> Option<&str> {
        let hwnd = self.form.hwnd_by_var(&format!("$BMBUTTONS[{slot}]"))?;
        self.tips.tip_text(hwnd)
    }

    /// Tooltip text currently attached to `$BMBOTTOMOBJECT` (`GETTIP`).
    pub fn bottom_object_tip(&self) -> Option<&str> {
        let hwnd = self.form.hwnd_by_var("$BMBOTTOMOBJECT")?;
        self.tips.tip_text(hwnd)
    }

    /// Pure picker plan for `$BMBOTTOMOBJECT` ([`plan_pager_object_picker`]).
    pub fn bottom_object_picker_plan(&self) -> BuildMenuPickerPlan {
        plan_pager_object_picker(self.lang)
    }

    /// Pure picker plan for `$BMLOAD` ([`plan_pager_menu_picker`]).
    pub fn load_menu_picker_plan(&self) -> BuildMenuPickerPlan {
        plan_pager_menu_picker(self.lang)
    }

    /// Test/evidence instrumentation: canned result for the next picker click
    /// (consumed once, like `menu_ui::MenuEditorDialog::test_set_picker_result`).
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam = Some(Some(guid.to_owned()));
    }

    /// Test/evidence instrumentation: prime the next picker click as
    /// cancelled (returns no selection without opening the F07 picker).
    #[doc(hidden)]
    pub fn test_set_picker_cancel(&mut self) {
        self.picker_seam = Some(None);
    }

    fn run_picker(&mut self, plan: &BuildMenuPickerPlan) -> Option<String> {
        run_picker_plan(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &mut self.picker_texts,
            plan,
            &mut self.picker_seam,
        )
    }

    fn image_var(&self, var: &str, file: &str) -> bool {
        let Some(hwnd) = self.form.hwnd_by_var(var) else {
            return false;
        };
        let Some(spec) = self.form.specs.iter().find(|spec| spec.var == var) else {
            return false;
        };
        set_control_image_res(&self.resources, hwnd, spec.kind, file)
    }

    fn set_image_var(&self, var: &str, file: &str) -> bool {
        self.image_var(var, file)
    }

    fn is_mod_guid(&self, guid: &str) -> bool {
        guid_number(guid) >= u64::from(self.base_guid)
    }

    /// `GETTIP($ID)` (67202–67211) for MODE 0.
    fn get_tip(&self, guid: &str) -> String {
        let template = self
            .assets
            .template(guid)
            .ok()
            .flatten()
            .unwrap_or_default();
        let kind = if self.is_mod_guid(guid) {
            "Mod"
        } else {
            "Original"
        };
        format!(
            "{}\r\n{}\r\n{} ({})",
            self.names.text_for_id(guid),
            template,
            guid,
            kind
        )
    }

    /// `BMLOAD($MENUID)` (78205–78220) data + label writes.
    ///
    /// * missing/unreadable database ⇒ not an array (the pager is not
    ///   updated and the labels keep their previous text);
    /// * menu without building entries ⇒ empty array (`$VAL = -1` path: labels
    ///   are not written, the pager is cleared by the next `BMUPDATE`);
    /// * otherwise entries are stored (no icon-cache filter, see module docs)
    ///   and `$BMMENUGUID`/`$BMMENULABEL` are updated.
    fn load_menu(&mut self, menu_id: &str) {
        let menu_id = menu_id.trim().to_owned();
        if !self.menu_db.is_file() {
            self.entries.clear();
            self.entries_is_array = false;
            return;
        }
        let entries = match bm_load(&self.menu_db, &menu_id, &self.menu_icons) {
            Ok(entries) => entries,
            Err(_) => {
                self.entries.clear();
                self.entries_is_array = false;
                return;
            }
        };
        self.entries = entries;
        self.entries_is_array = true;
        if !self.entries.is_empty() {
            self.menu_guid = menu_id.clone();
            self.form.set_text("$BMMENUGUID", &menu_id);
            let label = self.names.text_for_id(&menu_id);
            self.form.set_text("$BMMENULABEL", &label);
        }
    }

    /// `BMLOAD($MENUID)` including the error cases (`BMUPDATE` callers).
    fn load_menu_and_store(&mut self, menu_id: &str) {
        self.load_menu(menu_id);
    }

    /// `BMUPDATE($GUI, $START, 0)` (78156–78204): paint the 18 pager buttons,
    /// their images, tooltips and top markers.
    fn bm_update_page(&mut self) {
        if !self.entries_is_array {
            return;
        }
        let page = match bm_update(&self.entries, self.start, &self.names, &self.assets) {
            Ok(page) => page,
            Err(_) => return,
        };
        // First loop of BMUPDATE clears every button data field.
        for slot in 1..=18 {
            self.form.set_text(&format!("$BMBUTTONS[{slot}]"), "");
        }
        let mut filled = [false; 19];
        for entry in &page.slots {
            let slot = entry.slot;
            if !(1..=18).contains(&slot) {
                continue;
            }
            filled[slot] = true;
            let var = format!("$BMBUTTONS[{slot}]");
            let hwnd = self.form.hwnd_by_var(&var);
            self.form.set_text(&var, &entry.guid);
            // CONTROLSETIMAGE($BMBUTTONS[$T], $PIC, back): the modgraphics PNG
            // cache is absent, so paint the icon when a file exists, else the
            // shipped back bitmap.
            let back = if self.is_mod_guid(&entry.guid) {
                "back_uncommon.bmp"
            } else {
                "bt_empty_default.bmp"
            };
            let painted = self
                .icon_path_for_guid(&entry.guid)
                .zip(hwnd)
                .is_some_and(|(path, control)| apply_bitmap(control, Kind::Button, &path));
            if !painted {
                self.image_var(&var, back);
            }
            if let Some(hwnd) = hwnd {
                self.tips.set_tip(hwnd, &self.get_tip(&entry.guid));
            }
            // Top marker: ProductionChain -> bt_prodchain.bmp,
            // ConstructionCategory -> bt_buildmenu.bmp, else hidden.
            let marker_var = format!("$BMTOPMARKERS[{slot}]");
            match entry.template.as_deref() {
                Some("ProductionChain") => {
                    self.set_image_var(&marker_var, "bt_prodchain.bmp");
                    self.form.set_visible_var(&marker_var, true);
                }
                Some("ConstructionCategory") => {
                    self.set_image_var(&marker_var, "bt_buildmenu.bmp");
                    self.form.set_visible_var(&marker_var, true);
                }
                _ => {
                    self.form.set_visible_var(&marker_var, false);
                }
            }
        }
        for slot in 1..=18 {
            if filled[slot] {
                continue;
            }
            let var = format!("$BMBUTTONS[{slot}]");
            self.image_var(&var, "bt_empty_default.bmp");
            if let Some(hwnd) = self.form.hwnd_by_var(&var) {
                self.tips.set_tip(hwnd, "");
            }
            self.form
                .set_visible_var(&format!("$BMTOPMARKERS[{slot}]"), false);
        }
    }

    fn icon_path_for_guid(&self, guid: &str) -> Option<PathBuf> {
        let raw = self.menu_icons.raw(guid)?.trim();
        if raw.is_empty() {
            return None;
        }
        let path = Path::new(raw);
        if path.is_absolute() {
            path.is_file().then(|| path.to_path_buf())
        } else {
            let resolved = self.menu_db.parent().map(|dir| dir.join(path));
            resolved.filter(|candidate| candidate.is_file())
        }
    }

    /// `BMUPDATELV($LV, $ARR)` (78221–78228): reset, `ARRTOLV` rows (only
    /// GUIDs with display names), column widths 150/100.
    fn update_region_list(&self, list_var: &str, items: &[String]) {
        self.form.listview_clear(list_var);
        for row in arr_to_lv(items, &self.names) {
            self.form.listview_add_row(list_var, &[row.text, row.id]);
        }
        set_listview_column_width(&self.form, list_var, 0, 150);
        set_listview_column_width(&self.form, list_var, 1, 100);
    }

    /// Load the region's tier / building-category lists from the construction
    /// menu (`25000035`, `load_region_menu_categories`) and fill `$BMLIST1` /
    /// `$BMLIST2`.  With `click_first` the first row of `$BMLIST1` is selected
    /// and activated like `_GUICtrlListView_ClickItem($BMLIST1, 0)`.
    fn fill_region_lists(&mut self, region: RegionKind, click_first: bool) {
        let categories =
            load_region_menu_categories(&self.assets, region.asset_name()).unwrap_or_default();
        // Fixed defect: the legacy Africa branch nested the BuildingCategory
        // update under the Tier condition.
        self.update_region_list("$BMLIST1", &categories.tiers);
        self.update_region_list("$BMLIST2", &categories.building_categories);
        self.region = region;
        if click_first && self.form.listview_count("$BMLIST1") > 0 {
            self.form.listview_select("$BMLIST1", 0);
            self.activate_list("$BMLIST1");
        }
    }

    /// Region button click (78332–78341 / 78342–78351 / 78352–78361 /
    /// 78362–78381): reload lists, switch the bold font, click list 1 row 0.
    fn select_region(&mut self, region: RegionKind) {
        for kind in RegionKind::ALL {
            let hwnd = self.form.hwnd_by_var(kind.button_var());
            let font = if kind == region {
                self.font_bold
            } else {
                self.font_normal
            };
            if let Some(hwnd) = hwnd {
                set_hwnd_font(hwnd, font);
            }
        }
        self.fill_region_lists(region, true);
    }

    /// `CHECKLISTHIT($CTRL)` body (78322–78325, loop 78383–78396): load the
    /// selected list row's GUID column into `$BMMENU`, `BMUPDATE($BMSTART)`,
    /// `BMREFRESHLABEL`, then reset `$BMSTART = 0`.
    fn activate_list(&mut self, list_var: &str) {
        let Some(row) = self.form.listview_selected(list_var) else {
            return;
        };
        let menu = self.form.listview_cell(list_var, row, 1);
        self.load_menu_and_store(&menu);
        self.bm_update_page();
        self.refresh_bottom_label_for_last_button();
        self.start = 0;
    }

    /// `$BMLEFTARR`/`$BMRIGHTARR` click (78342–78367): `BMSCROLL` by
    /// -1/+1, then full `BMUPDATE(..., 0)` + `BMREFRESHLABEL`.
    fn scroll_page(&mut self, delta: i32) {
        let total = if self.entries_is_array {
            self.entries.len()
        } else {
            0
        };
        let outcome = bm_scroll(self.start, delta, total);
        self.start = outcome.start;
        // The legacy repaints after releasing the mouse button even when the
        // offset was clamped; always run the final full update.
        self.bm_update_page();
        self.refresh_bottom_label_for_last_button();
    }

    /// `$BMTOGGLE` click (78397–78422): cycle `$IMODE` 1→2→0→1, shift the
    /// bottom marker/object/label (-25 for 0/2, +50 for 1) and switch the
    /// toggle image, then refresh the label.
    fn cycle_mode(&mut self) {
        self.mode = (self.mode + 1) % 3;
        let delta = if self.mode == 1 { 50 } else { -25 };
        self.marker_rect.0 += delta;
        self.object_rect.0 += delta;
        self.label_rect.0 += delta;
        self.apply_bottom_rects();
        let image = match self.mode {
            0 => "bt_menu_prev.bmp",
            1 => "bt_menu_next.bmp",
            _ => "bt_menu_replace.bmp",
        };
        self.set_image_var("$BMTOGGLE", image);
        self.refresh_bottom_label_for_last_button();
    }

    fn apply_bottom_rects(&self) {
        let rects = [
            ("$BMBOTTOMMARKER", self.marker_rect),
            ("$BMBOTTOMOBJECT", self.object_rect),
            ("$BMBOTTOMLABEL", self.label_rect),
        ];
        for (var, (x, y, w, h)) in rects {
            if let Some(hwnd) = self.form.hwnd_by_var(var) {
                self.form.set_rect(hwnd, x, y, w, h);
            }
        }
    }

    /// Pager button `T` click (78368–78410): move the bottom group next to
    /// the button and compute `$BMCURSEL = GUICtrlRead($BMBUTTONS[$T])`.
    fn click_pager_button(&mut self, slot: usize) {
        if !(1..=18).contains(&slot) {
            return;
        }
        self.last_button = slot;
        let dx_base = 42;
        let dy = 56 + 32; // 88
        let dx = match self.mode {
            0 => dx_base - 25,
            1 => dx_base + 25,
            _ => dx_base,
        };
        let index = slot as i32 - 1;
        let label_x = if slot < 8 {
            dx + index * 50 + 60
        } else {
            dx + index * 50 - 240
        };
        self.marker_rect = (dx + index * 50, dy + 50, 48, 27);
        self.object_rect = (dx + index * 50, dy + 50 + 28, 48, 48);
        self.label_rect = (label_x, dy + 50 + 20, 230, 60);
        self.apply_bottom_rects();
        if let Some(hwnd) = self.form.hwnd_by_var("$BMBOTTOMLABEL") {
            set_label_right(hwnd, slot >= 8);
        }
        self.refresh_bottom_label();
    }

    fn refresh_bottom_label_for_last_button(&mut self) {
        if self.last_button > 0 {
            self.refresh_bottom_label();
        } else {
            self.set_bottom_label_text();
        }
    }

    fn refresh_bottom_label(&mut self) {
        self.set_bottom_label_text();
    }

    /// `BMREFRESHLABEL` (78547–78561) with the translated `GT`/`GUI_TRANSLATE`
    /// pieces used by the source.
    fn set_bottom_label_text(&self) {
        let button_guid = if self.last_button > 0 {
            self.form.text(&format!("$BMBUTTONS[{}]", self.last_button))
        } else {
            String::new()
        };
        let text = self.bottom_label_text(&button_guid);
        self.form.set_text("$BMBOTTOMLABEL", &text);
    }

    fn bottom_label_text(&self, button_guid: &str) -> String {
        let lang = self.lang;
        let object = self.names.text_for_id(&self.bottom_object);
        let button = self.names.text_for_id(button_guid);
        let menu = self.names.text_for_id(&self.menu_guid);
        if self.mode != 2 {
            let state = translate(lang, if self.mode == 0 { "before" } else { "after" });
            format!(
                "{} {} {} {}{}{}",
                translate(lang, "Insert"),
                object,
                state,
                button,
                translate(lang, " in menu "),
                menu
            )
        } else {
            format!(
                "{} {}{}{} {} {}",
                translate(lang, "Replace"),
                button,
                translate(lang, " in menu "),
                menu,
                translate(lang, "with"),
                object
            )
        }
    }

    fn paint_bottom_object_icon(&self) {
        let Some(hwnd) = self.form.hwnd_by_var("$BMBOTTOMOBJECT") else {
            return;
        };
        let painted = self
            .icon_path_for_guid(&self.bottom_object)
            .is_some_and(|path| apply_bitmap(hwnd, Kind::Button, &path));
        if !painted {
            set_control_image_res(&self.resources, hwnd, Kind::Button, "bt_empty_default.bmp");
        }
    }

    /// Apply the selected object for `$BMBOTTOMOBJECT` (AutoIt 78438–78444):
    /// `GUICtrlSetData`, icon (`CONTROLSETIMAGE` with `bt_empty_default.bmp`
    /// fallback), tooltip (`GETTIP` port addition) and `BMREFRESHLABEL` label
    /// refresh.
    pub fn set_bottom_object(&mut self, guid: &str) {
        self.bottom_object = guid.trim().to_owned();
        self.form.set_text("$BMBOTTOMOBJECT", &self.bottom_object);
        if let Some(hwnd) = self.form.hwnd_by_var("$BMBOTTOMOBJECT") {
            self.tips.set_tip(hwnd, &self.get_tip(&self.bottom_object));
        }
        self.paint_bottom_object_icon();
        self.refresh_bottom_label_for_last_button();
    }

    /// Apply the selected menu for `$BMLOAD` (AutoIt 78532–78537):
    /// `$BMMENU = BMLOAD($RES); BMUPDATE($BUILDMENUGUI, $BMSTART)`.
    pub fn load_menu_by_guid(&mut self, menu_id: &str) {
        self.load_menu_and_store(menu_id);
        self.bm_update_page();
    }

    /// `$BMBOTTOMOBJECT` click (78438–78444): F07 picker over
    /// [`PAGER_OBJECT_PICKER_FILTER`], then [`Self::set_bottom_object`].
    fn pick_bottom_object(&mut self) {
        let plan = plan_pager_object_picker(self.lang);
        if let Some(guid) = self.run_picker(&plan) {
            self.set_bottom_object(&guid);
        }
    }

    /// `$BMLOAD` click (78532–78537): F07 picker over
    /// [`PAGER_MENU_PICKER_FILTER`], then [`Self::load_menu_by_guid`].
    fn pick_menu_to_load(&mut self) {
        let plan = plan_pager_menu_picker(self.lang);
        if let Some(menu) = self.run_picker(&plan) {
            self.load_menu_by_guid(&menu);
        }
    }

    fn handle_command(&mut self, var: &str) {
        if let Some(slot) = pager_slot_from_var(var) {
            self.click_pager_button(slot);
            return;
        }
        match var {
            "$BMMODERATE" => self.select_region(RegionKind::Moderate),
            "$BMCOLONY01" => self.select_region(RegionKind::Colony01),
            "$BMARCTIC" => self.select_region(RegionKind::Arctic),
            "$BMAFRICA" => self.select_region(RegionKind::Africa),
            "$BMTOGGLE" => self.cycle_mode(),
            "$BMBOTTOMOBJECT" => self.pick_bottom_object(),
            "$BMLOAD" => self.pick_menu_to_load(),
            "$BMCLOSE" => self.finished = true,
            "$BMLEFTARR" => self.scroll_page(-1),
            "$BMRIGHTARR" => self.scroll_page(1),
            _ => {}
        }
    }

    /// Feed one native event. Returns `true` once the dialog finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.finished = true;
            }
            UiEvent::Destroyed { window } if window == hwnd => {
                self.finished = true;
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE_U => {
                self.finished = true;
            }
            UiEvent::Command { window, id, code } if window == hwnd && code == BN_CLICKED => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    self.handle_command(var);
                }
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    let code = code as i32;
                    if (var == "$BMLIST1" || var == "$BMLIST2")
                        && matches!(code, NM_CLICK | NM_DBLCLK | LVN_ITEMCHANGED)
                    {
                        let list_var = var.to_owned();
                        self.activate_list(&list_var);
                    }
                }
            }
            _ => {}
        }
        self.finished
    }

    /// Blocking modal loop; returns the outcome (see [`create_build_menu_gui`]).
    pub fn run(self) -> BuildMenuPagerOutcome {
        run_modal_dialog(self)
    }
}

impl BlockingDialog for BuildMenuPagerDialog {
    type Output = BuildMenuPagerOutcome;

    fn dlg_form(&self) -> &NativeForm {
        &self.form
    }

    fn dlg_parent(&self) -> Option<HWND> {
        self.parent
    }

    fn dlg_is_finished(&self) -> bool {
        self.finished
    }

    fn dlg_handle_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn dlg_outcome(&mut self) -> Self::Output {
        self.outcome()
    }

    fn dlg_intercept_keys(&self) -> &'static [u32] {
        &KEYS_ESC
    }

    fn dlg_take_notice(&mut self) -> Option<String> {
        self.take_notice()
    }
}

/// Blocking `CREATEBUILDMENUGUI` (78249–78546): opens the F63 dialog owned by
/// `options.parent`, runs the modal loop and returns the state at close.
pub fn create_build_menu_gui(
    resources: &Resources,
    lang: Lang,
    context: BuildMenuContext,
    options: BuildMenuPagerOptions,
) -> BuildMenuPagerOutcome {
    match BuildMenuPagerDialog::open_internal(resources, lang, context, options, false) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: CREATEBUILDMENUGUI could not be created: {error}");
            BuildMenuPagerOutcome::default()
        }
    }
}

fn pager_slot_from_var(var: &str) -> Option<usize> {
    let rest = var.strip_prefix("$BMBUTTONS[")?.strip_suffix(']')?;
    let slot: usize = rest.parse().ok()?;
    (1..=18).contains(&slot).then_some(slot)
}

fn set_listview_column_width(form: &NativeForm, var: &str, column: usize, width: i32) {
    let Some(hwnd) = form.hwnd_by_var(var) else {
        return;
    };
    unsafe {
        SendMessageW(hwnd, LVM_SETCOLUMNWIDTH, column, width as isize);
    }
}

/// Permissive icon table for `bm_load`: every `Item/Building` in the merged
/// menu database gets an entry so no menu entry is dropped (no PNG icon cache
/// ships in the recovered distribution).
fn menu_db_icon_map(menu_db: &Path) -> IconTable {
    let Ok(bytes) = fs::read(menu_db) else {
        return IconTable::new();
    };
    let Ok(doc) = Document::parse_bytes(&bytes) else {
        return IconTable::new();
    };
    let mut pairs: Vec<(String, String)> = Vec::new();
    for item in doc.descendants_named(doc.root(), "Item") {
        let Some(building) = doc.child_text(item, "Building") else {
            continue;
        };
        let building = building.trim();
        if !building.is_empty() {
            pairs.push((building.to_owned(), building.to_owned()));
        }
    }
    IconTable::from_pairs(pairs)
}

// ---------------------------------------------------------------------------
// Shared helpers for F58/F59 (custom asset list, icons, export)
// ---------------------------------------------------------------------------

/// `GUICtrlSetImage($VAR, $APPRES & file)` for a named control.
fn set_var_image(form: &NativeForm, resources: &Resources, var: &str, file: &str) -> bool {
    let Some(hwnd) = form.hwnd_by_var(var) else {
        return false;
    };
    let Some(spec) = form.specs.iter().find(|spec| spec.var == var) else {
        return false;
    };
    set_control_image_res(resources, hwnd, spec.kind, file)
}

/// `NEWMENU_GETMODS` / `NEWPRODCHAINS_GETMODS`: reload `$LNEWMENUS` from the
/// custom mod store and return the entries in aggregate order. Rows whose
/// asset is currently inserted into a menu (`entry.used`, i.e. the source's
/// `$UARR <> -1` check) get the `COLORCTRL` row background via
/// [`color_for_guid`] and `listview_set_row_color` (76564–76567 /
/// 76661–76662).
fn reload_custom_mods_list(
    form: &NativeForm,
    layout: &BuildMenuLayout,
    assets: &AssetFiles,
    base_guid: u32,
    kind: CustomAssetKind,
    names: &NameTable,
) -> Vec<CustomAssetEntry> {
    let mods = match kind {
        CustomAssetKind::Menu => new_menu_get_mods(layout, names, Some(&layout.mods_root), false),
        CustomAssetKind::Chain => {
            new_prodchains_get_mods(layout, names, Some(&layout.mods_root), false)
        }
    }
    .unwrap_or_default();
    form.listview_clear("$LNEWMENUS");
    for (row, entry) in mods.entries.iter().enumerate() {
        form.listview_add_row(
            "$LNEWMENUS",
            &[
                entry.name.clone(),
                entry.guid.clone(),
                entry.folder.to_owned(),
            ],
        );
        if entry.used {
            let colour = color_for_guid(assets, base_guid, &entry.guid);
            form.listview_set_row_color("$LNEWMENUS", row, colour);
        }
    }
    mods.entries
}

/// `_GUICtrlListView_GetSelectedIndices($LNEWMENUS, 1)` → GUID column (1).
fn selected_custom_guids(form: &NativeForm) -> Vec<String> {
    form.listview_selected_rows("$LNEWMENUS")
        .into_iter()
        .filter_map(|row| {
            let guid = form.listview_cell("$LNEWMENUS", row, 1);
            (!guid.is_empty()).then_some(guid)
        })
        .collect()
}

/// `ASSETTYPE($ID)` → `COLORCTRL` background color (`$COL_MODCOLOR` for
/// mod-range GUIDs, `$COL_ORGCOLOR` for `_MOD].xml` wrappers of base GUIDs,
/// else `$COL_BACKCOLOR`).
fn color_for_guid(assets: &AssetFiles, base_guid: u32, guid: &str) -> u32 {
    if guid_number(guid) >= u64::from(base_guid) {
        COLOR_MODCOLOR
    } else if assets
        .resolve(guid)
        .and_then(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.ends_with("_MOD].xml"))
        })
        .unwrap_or(false)
    {
        COLOR_ORGCOLOR
    } else {
        COLOR_BACKCOLOR
    }
}

fn modop_matches_export(doc: &Document, modop: NodeId, kind: CustomAssetKind, guid: &str) -> bool {
    for asset in doc.descendants_named(modop, "Asset") {
        if doc
            .find_path(asset, &["Values", "Standard", "GUID"])
            .and_then(|node| doc.text_content(node))
            .is_some_and(|text| text.trim() == guid)
        {
            return true;
        }
    }
    for item in doc.child_elements(modop) {
        if doc.name(item) != Some("Item") {
            continue;
        }
        for child in ["Building", "Asset"] {
            if doc
                .child_text(item, child)
                .is_some_and(|text| text.trim() == guid)
            {
                return true;
            }
        }
    }
    if kind == CustomAssetKind::Chain {
        // Trigger `ActionUnlockAsset/(UnhideAssets|UnlockAssets)/Item/Asset`.
        for asset in doc.descendants_named(modop, "Asset") {
            if doc
                .text_content(asset)
                .is_some_and(|text| text.trim() == guid)
            {
                return true;
            }
        }
    }
    false
}

/// `$BTMENUSAVE` (F58 75891–75916 / F59 76358–76384; the source never calls
/// `CREATEMOD` or `packaging::package_mod`): collect the selected custom
/// assets' ModOps into a new mod folder `mods/<sorter><name>` with
/// `modtool.tag` (`CustMenu` / `ProdChain`) and copy it to
/// `<app_dir>/new_mods/<sorter><name>` (`DirCopy(..., 1)`).
fn export_selected_assets(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    selected: &[String],
    mod_name: &str,
    tag: &str,
) -> Result<Vec<String>, String> {
    let clean = modtool_features::buildmenu::clean_string(mod_name);
    if clean.is_empty() {
        return Err("mod name must not be empty".to_owned());
    }
    let folder_component = format!("{}{}", layout.sorter_prefix, clean);
    let folder_name = crate::packaging::sanitize_mod_folder_name(&folder_component)?;
    let aggregate = layout.custom_assets_path(kind);
    let mut xml = String::from("<ModOps></ModOps>");
    if aggregate.is_file() {
        let bytes = fs::read(&aggregate)
            .map_err(|error| format!("cannot read {}: {error}", aggregate.display()))?;
        let mut doc = Document::parse_bytes(&bytes)
            .map_err(|error| format!("cannot parse {}: {error}", aggregate.display()))?;
        let all_modops: Vec<NodeId> = doc.descendants_named(doc.root(), "ModOp").collect();
        for modop in all_modops {
            let keep = selected
                .iter()
                .any(|guid| modop_matches_export(&doc, modop, kind, guid));
            if !keep {
                doc.remove(modop).map_err(|error| error.to_string())?;
            }
        }
        xml = String::from_utf8_lossy(&doc.to_bytes()).into_owned();
    }
    let mut notes = crate::packaging::validate_export_modops(&xml)?;
    let mod_folder = layout.mods_root.join(&folder_name);
    let assets_path = mod_folder.join(modtool_features::buildmenu::ASSET_RELATIVE_PATH);
    if let Some(parent) = assets_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::write(&assets_path, xml.as_bytes())
        .map_err(|error| format!("cannot write {}: {error}", assets_path.display()))?;
    let tag_path = mod_folder.join("modtool.tag");
    fs::write(&tag_path, format!("[ModTool]\n{tag}\n"))
        .map_err(|error| format!("cannot write {}: {error}", tag_path.display()))?;
    let target = layout.target_dir().join(&folder_name);
    if target.is_dir() {
        let _ = fs::remove_dir_all(&target);
    }
    copy_dir_all(&mod_folder, &target)?;
    notes.push(format!(
        "exported legacy mod folder {} and copied it to {} (assets.xml + modtool.tag only)",
        mod_folder.display(),
        target.display()
    ));
    Ok(notes)
}

// ---------------------------------------------------------------------------
// F58 — CREATENEWMENU (75666–76042)
// ---------------------------------------------------------------------------

/// `NM_RCLICK` ListView notification.
const NM_RCLICK: i32 = -5;

/// Inputs of [`NewMenuDialog::open`] / [`create_new_menu`] (`CREATENEWMENU`
/// parameters + the editor globals read by the function).
#[derive(Debug, Clone)]
pub struct NewMenuOptions {
    /// `$PARENT` (owner of the dialog; `None` centres on the monitor).
    pub parent: Option<HWND>,
    /// `$HOSTMENU` — menu GUID the new/edited submenu is inserted into.
    pub host_menu: String,
    /// `$HOSTITEM` — selected object GUID inside the host menu (`$POSID`).
    pub host_item: String,
    /// `$FORCEGUID` — object loaded into the tiles (`None`/0 loads `$IGUID`).
    pub force_guid: Option<String>,
    /// `$EXCLUSIVE` — exclusive editor mode (caller refreshes only the build
    /// menus, no preview).
    pub exclusive: bool,
    /// `$NEW` — start with an empty 36-tile menu instead of loading.
    pub new: bool,
    /// `GUICtrlRead($IGUID)` — current editor object.
    pub current_guid: String,
    /// `GUICtrlRead($INAME)` — current object name (`$NEW = 0` caption).
    pub current_name: String,
    /// `$CURRENTICON` — icon of the current object.
    pub current_icon: Option<String>,
    /// `$G_MENUBUTTONSTART + $LASTBUTTONPRESSED` (or the `$ME_` variant).
    pub fallback_position: i64,
    /// `$CMENUPOSITION` (`$EXCLUSIVE = 0`) or `$G_ME_MENUMODE` (`= 1`).
    pub insert_mode: InsertMode,
}

impl Default for NewMenuOptions {
    fn default() -> Self {
        Self {
            parent: None,
            host_menu: String::new(),
            host_item: String::new(),
            force_guid: None,
            exclusive: false,
            new: false,
            current_guid: String::new(),
            current_name: String::new(),
            current_icon: None,
            fallback_position: 1,
            insert_mode: InsertMode::Before,
        }
    }
}

/// Return value of [`NewMenuDialog`] / [`create_new_menu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewMenuOutcome {
    /// `$BTCLOSE`, window close box or Escape.
    #[default]
    Closed,
    /// `$BTINSERT` wrote the menu and closed the dialog.
    Inserted,
    /// `$BTMENUKILL` confirmed with Yes: every custom menu folder is deleted.
    Killed,
    /// `$NEW = 0` load failed (`Int($CGUID) <= 0`): "Export mod first.".
    NoGuid,
}

impl NewMenuOutcome {
    /// True when the caller must run `UPDATEBUILDMENUS` /
    /// `UPDATEMENUPREVIEW` (AutoIt `$HASCHANGED` or an insert/kill close).
    pub fn needs_refresh(self, has_changed: bool) -> bool {
        match self {
            NewMenuOutcome::Inserted | NewMenuOutcome::Killed => true,
            NewMenuOutcome::Closed => has_changed,
            NewMenuOutcome::NoGuid => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptAction {
    Rename,
    ExportMod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum YesNoAction {
    KillAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileRequest {
    Icon,
}

/// Non-blocking core of `CREATENEWMENU` (F58).
pub struct NewMenuDialog {
    form: NativeForm,
    resources: Resources,
    lang: Lang,
    context: BuildMenuContext,
    options: NewMenuOptions,
    cguid: String,
    slots: Vec<String>,
    custom_mods: Vec<CustomAssetEntry>,
    has_changed: bool,
    finished: bool,
    outcome: NewMenuOutcome,
    notices: Vec<String>,
    notes: Vec<String>,
    last_write_report: Option<NewMenuWriteReport>,
    prompt: Option<(Prompt, PromptAction)>,
    yesno: Option<(YesNo, YesNoAction)>,
    file_request: Option<FileRequest>,
    /// Nested F09 `QUICKCHOICE` of `$BTMENUUNHOOK` (`UNHOOKMENU` 75612).
    choice: Option<QuickChoice>,
    /// Custom menu GUID whose host-menu selection is in `choice`.
    choice_mod: Option<String>,
    /// Remaining selected custom menus of the active `$BTMENUUNHOOK` click.
    unhook_queue: VecDeque<String>,
    /// Insertion ModOps removed so far by the active `$BTMENUUNHOOK` click.
    unhook_removed: usize,
    /// Cached `TEXTFORID` dictionary for the unhook `QUICKCHOICE`.
    choice_texts: Option<GameTexts>,
    /// Queued canned `QUICKCHOICE` outcomes (one consumed per nested call).
    choice_seam: VecDeque<Option<String>>,
    tips: DynamicTips,
    parent: Option<HWND>,
    /// 48 created tile buttons (`$MENUBTN[1..48]`); the first 36 are the
    /// editable `$NUMENTRIES` slots, the last 12 are painted placeholders.
    tile_hwnds: Vec<HWND>,
    picker_texts: Option<GameTexts>,
    picker_seam: Option<Option<String>>,
}

impl NewMenuDialog {
    /// Build the F58 window (75671–75793) and run the startup sequence.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        context: BuildMenuContext,
        options: NewMenuOptions,
    ) -> Result<Self, String> {
        Self::open_internal(resources, lang, context, options, true)
    }

    fn open_internal(
        resources: &Resources,
        lang: Lang,
        context: BuildMenuContext,
        options: NewMenuOptions,
        show_window: bool,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form("F58")
            .ok_or_else(|| "form spec F58 (CREATENEWMENU) is missing".to_owned())?;
        ensure_custom_assets_file(&context.layout, CustomAssetKind::Menu)?;
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            create_options(options.parent, spec.window.width, spec.window.height),
        )?;
        // The generated table contains both `$NEW` branches (F58-I0013/I0014
        // and F58-I0015/I0016).  Keep the first pair active for both branches
        // and hide the duplicate `$NEW = 0` pair.
        form.set_visible("F58-I0015", false);
        form.set_visible("F58-I0016", false);
        if !options.new {
            form.set_text("$IMENUNAME", &options.current_name);
        }
        let tips = DynamicTips::new(form.hwnd);
        let mut dialog = Self {
            form,
            resources: resources.clone(),
            lang,
            context,
            options: options.clone(),
            cguid: String::new(),
            slots: vec![String::new(); MENU_EDITOR_ENTRIES],
            custom_mods: Vec::new(),
            has_changed: false,
            finished: false,
            outcome: NewMenuOutcome::Closed,
            notices: Vec::new(),
            notes: Vec::new(),
            last_write_report: None,
            prompt: None,
            yesno: None,
            file_request: None,
            choice: None,
            choice_mod: None,
            unhook_queue: VecDeque::new(),
            unhook_removed: 0,
            choice_texts: None,
            choice_seam: VecDeque::new(),
            tips,
            parent: options.parent,
            tile_hwnds: Vec::new(),
            picker_texts: None,
            picker_seam: None,
        };
        dialog.context.refresh_custom_names(lang);
        for index in 0..48 {
            let instance = format!("F58-I{:04}", 25 + index);
            dialog.tile_hwnds.push(
                dialog
                    .form
                    .hwnd_by_instance(&instance)
                    .unwrap_or(std::ptr::null_mut()),
            );
        }
        // Line 18: `$CGUID = String(GETFREEGUID())` + the `$NEW` dictionary
        // entries (75711/75724–75730).
        let mut cguid = dialog.context.next_guid();
        if dialog.options.new {
            let default_icon = dialog.context.default_icon_path(&dialog.resources);
            dialog.context.icons.insert(&cguid, default_icon);
            dialog
                .context
                .names
                .insert(&cguid, translate(lang, "New menu"));
        } else {
            let icon = dialog.options.current_icon.clone().unwrap_or_default();
            dialog.context.icons.insert(&cguid, icon);
            dialog
                .context
                .names
                .insert(&cguid, dialog.options.current_name.clone());
        }
        let force_number = dialog
            .options
            .force_guid
            .as_deref()
            .map(guid_number)
            .unwrap_or(0);
        if !dialog.options.new {
            let rguid = if force_number > 0 {
                dialog.options.force_guid.clone().unwrap_or_default()
            } else {
                dialog.options.current_guid.clone()
            };
            // `GUICtrlSetData($MENUBTN[1], $RGUID)` then NEWMENUBTN_LOAD.
            dialog.slots[0] = rguid.clone();
            let loaded = new_menu_btn_load(&dialog.context.assets, &rguid, &mut dialog.slots)
                .map_err(|error| error.to_string())?;
            cguid = loaded.loaded_guid.unwrap_or_else(|| "0".to_owned());
        }
        if autoit_positive(&cguid) {
            let base_guid = dialog.context.layout.base_guid_lowest;
            dialog.context.register_existing_icon(&cguid);
            if guid_number(&cguid) < u64::from(base_guid) {
                let name = dialog.context.text(&cguid);
                let nguid = dialog.context.next_guid();
                let old_icon = dialog.context.icons.raw(&cguid).map(str::to_owned);
                dialog
                    .context
                    .icons
                    .insert(&nguid, old_icon.unwrap_or_default());
                let old_name = dialog
                    .context
                    .names
                    .get(&cguid)
                    .map(str::to_owned)
                    .unwrap_or(name);
                dialog.context.names.insert(&nguid, old_name);
                cguid = nguid;
            }
            let cg = cguid.clone();
            dialog.cguid = cg.clone();
            let name = dialog.context.text(&cg);
            dialog.form.set_text("$IMENUNAME", &name);
            set_ctrl_guid(&dialog.form, "$BTMENUGUID", &cg);
            dialog.color_guid_button(&cg);
            dialog.paint_icon_button(&cg);
            set_ctrl_guid(&dialog.form, "$BTMENUICON", &cg);
            dialog.paint_side_icons();
            dialog.paint_tiles();
            // 75778–75793: list view + NEWMENU_GETMODS + show + row-0 click.
            dialog.reload_custom_mods();
            if force_number == 0 && dialog.form.listview_count("$LNEWMENUS") > 0 {
                dialog.form.listview_select("$LNEWMENUS", 0);
            }
            dialog.refresh_action_buttons();
            let cg = dialog.cguid.clone();
            let name = dialog.context.text(&cg);
            dialog.form.set_text("$IMENUNAME", &name);
            set_ctrl_guid(&dialog.form, "$BTMENUGUID", &cg);
            dialog.color_guid_button(&cg);
            dialog.paint_icon_button(&cg);
            set_ctrl_guid(&dialog.form, "$BTMENUICON", &cg);
            if show_window {
                dialog.form.show();
            }
            // `$DO_ONCE` (75798–75802): replace the GUID with a fresh free one.
            dialog.run_do_once_guid_case();
        } else {
            dialog.cguid = cguid;
            dialog.finished = true;
            dialog.outcome = NewMenuOutcome::NoGuid;
            let text = translate(lang, "Export mod first.");
            dialog.notice(text);
        }
        Ok(dialog)
    }

    /// The live native form.
    pub fn form(&self) -> &NativeForm {
        &self.form
    }

    pub fn context(&self) -> &BuildMenuContext {
        &self.context
    }

    pub fn outcome(&self) -> NewMenuOutcome {
        self.outcome
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// `$HASCHANGED` (delete/unhook/kill changed the custom mod store).
    pub fn has_changed(&self) -> bool {
        self.has_changed
    }

    /// True when the caller must run `UPDATEBUILDMENUS`/`UPDATEMENUPREVIEW`.
    pub fn needs_refresh(&self) -> bool {
        self.outcome.needs_refresh(self.has_changed)
    }

    /// Current `$CGUID`.
    pub fn cguid(&self) -> &str {
        &self.cguid
    }

    /// The 36 `$MENUBTN` slot GUIDs.
    pub fn slots(&self) -> &[String] {
        &self.slots
    }

    /// Custom menus loaded by the last `NEWMENU_GETMODS`.
    pub fn custom_mods(&self) -> &[CustomAssetEntry] {
        &self.custom_mods
    }

    pub fn names(&self) -> &NameTable {
        &self.context.names
    }

    pub fn icons(&self) -> &IconTable {
        &self.context.icons
    }

    /// Write report of the last successful `$BTSAVE`/`$BTINSERT`.
    pub fn last_write_report(&self) -> Option<&NewMenuWriteReport> {
        self.last_write_report.as_ref()
    }

    /// One queued honest notice (message box text in blocking mode).
    pub fn take_notice(&mut self) -> Option<String> {
        if self.notices.is_empty() {
            None
        } else {
            Some(self.notices.remove(0))
        }
    }

    /// Drain the validation lint notes / deviation notes collected so far.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// The active `GETUSERVALUE` prompt form, if one is open.
    pub fn prompt_form(&self) -> Option<&NativeForm> {
        self.prompt.as_ref().map(|(prompt, _)| &prompt.form)
    }

    /// True while a nested prompt, confirmation or `QUICKCHOICE` dialog is
    /// open.
    pub fn has_nested_dialog(&self) -> bool {
        self.prompt.is_some() || self.yesno.is_some() || self.choice.is_some()
    }

    /// The active `YESNO` confirmation dialog, if one is open.
    pub fn yesno_dialog(&self) -> Option<&YesNo> {
        self.yesno.as_ref().map(|(dialog, _)| dialog)
    }

    /// The active F09 `QUICKCHOICE` dialog of `$BTMENUUNHOOK`
    /// (`UNHOOKMENU` 75612), if one is open.
    pub fn choice_dialog(&self) -> Option<&QuickChoice> {
        self.choice.as_ref()
    }

    /// True when the icon button click requested the native file chooser.
    pub fn take_file_request(&mut self) -> bool {
        self.file_request.take().is_some()
    }

    fn notice(&mut self, text: impl Into<String>) {
        self.notices.push(text.into());
    }

    fn color_guid_button(&self, guid: &str) {
        let color = color_for_guid(
            &self.context.assets,
            self.context.layout.base_guid_lowest,
            guid,
        );
        self.form.set_bk_color_var("$BTMENUGUID", Some(color));
    }

    fn paint_icon_button(&mut self, guid: &str) {
        let Some(hwnd) = self.form.hwnd_by_var("$BTMENUICON") else {
            return;
        };
        let painted = self
            .context
            .icon_path_for(guid)
            .is_some_and(|path| apply_bitmap(hwnd, Kind::Button, &path));
        if !painted {
            set_control_image_res(&self.resources, hwnd, Kind::Button, "icon_item.png");
        }
        let tip = self.context.icons.raw(guid).unwrap_or("").to_owned();
        self.tips.set_tip(hwnd, &tip);
    }

    fn paint_side_icons(&self) {
        set_var_image(&self.form, &self.resources, "$P1", "mb_left.png");
        set_var_image(&self.form, &self.resources, "$P2", "mb_right.png");
    }

    /// `NEWMENUUPDATE($CREATENEWMENUGUI, $MENUBTN)` (75206–75215): paint all
    /// 48 tile buttons (`bt_default48.bmp` for empty slots, icon for filled
    /// slots) and keep the button text equal to the slot GUID.
    fn paint_tiles(&self) {
        let fallback = self.resources.res_file("bt_default48.bmp");
        for (index, hwnd) in self.tile_hwnds.iter().enumerate() {
            if hwnd.is_null() {
                continue;
            }
            let guid = if index < MENU_EDITOR_ENTRIES {
                self.slots[index].as_str()
            } else {
                ""
            };
            set_hwnd_text(*hwnd, guid);
            let painted = !guid.is_empty()
                && self
                    .context
                    .icon_path_for(guid)
                    .is_some_and(|path| apply_bitmap(*hwnd, Kind::Button, &path));
            if !painted && let Some(path) = &fallback {
                apply_bitmap(*hwnd, Kind::Button, path);
            }
        }
    }

    /// `NEWMENU_GETMODS($GGANNOPATH & "\mods")`: refresh `$LNEWMENUS` and the
    /// cached entries.
    pub fn reload_custom_mods(&mut self) {
        self.context.refresh_custom_names(self.lang);
        self.custom_mods = reload_custom_mods_list(
            &self.form,
            &self.context.layout,
            &self.context.assets,
            self.context.layout.base_guid_lowest,
            CustomAssetKind::Menu,
            &self.context.names,
        );
    }

    /// `If $IDDBLCLK = 2` branch (75798–75832): enable/disable and re-image
    /// `$BTMENUDEL`/`$BTMENUUNHOOK`/`$BTMENUSAVE`/`$BTMENUKILL` for the
    /// current selection.
    pub fn refresh_action_buttons(&mut self) {
        let rows = self.form.listview_selected_rows("$LNEWMENUS");
        let has_selection = !rows.is_empty();
        let resources = self.resources.clone();
        self.form.set_enabled_var("$BTMENUDEL", has_selection);
        set_var_image(
            &self.form,
            &resources,
            "$BTMENUDEL",
            if has_selection {
                "bt_delete.bmp"
            } else {
                "bt_delete_d.bmp"
            },
        );
        self.form.set_enabled_var("$BTMENUUNHOOK", has_selection);
        set_var_image(
            &self.form,
            &resources,
            "$BTMENUUNHOOK",
            if has_selection {
                "bt_unhook.bmp"
            } else {
                "bt_unhook_d.bmp"
            },
        );
        self.form.set_enabled_var("$BTMENUKILL", true);
        set_var_image(&self.form, &resources, "$BTMENUKILL", "bt_kill.bmp");
        let in_use = rows
            .first()
            .map(|row| {
                let guid = self.form.listview_cell("$LNEWMENUS", *row, 1);
                menu_in_use(
                    &self
                        .context
                        .layout
                        .custom_assets_path(CustomAssetKind::Menu),
                    &guid,
                )
                .unwrap_or(false)
            })
            .unwrap_or(false);
        self.form
            .set_enabled_var("$BTMENUSAVE", has_selection && in_use);
        set_var_image(
            &self.form,
            &resources,
            "$BTMENUSAVE",
            if has_selection && in_use {
                "bt_save.bmp"
            } else {
                "bt_save_d.bmp"
            },
        );
    }

    /// `$DO_ONCE` (75998–76002 + `Case $BTMENUGUID` 75902–75910): first set
    /// the GUID button to a fresh free GUID (burning it like the source), then
    /// run the GUID-button case which allocates the visible GUID and copies
    /// the name/icon dictionary entries to it.
    fn run_do_once_guid_case(&mut self) {
        let _burned = self.context.next_guid();
        self.handle_guid_button_click();
    }

    /// `Case $BTMENUGUID` (75902–75910).
    fn handle_guid_button_click(&mut self) {
        let sname = self.form.text("$IMENUNAME");
        let oicon = self.context.icons.raw(&self.cguid).map(str::to_owned);
        let new_guid = self.context.next_guid();
        self.cguid = new_guid;
        let cg = self.cguid.clone();
        set_ctrl_guid(&self.form, "$BTMENUGUID", &cg);
        set_ctrl_guid(&self.form, "$BTMENUICON", &cg);
        self.color_guid_button(&cg);
        self.context.icons.insert(&cg, oicon.unwrap_or_default());
        self.context.names.insert(&cg, sname);
    }

    fn tile_slot_for_hwnd(&self, hwnd: HWND) -> Option<usize> {
        let index = self
            .tile_hwnds
            .iter()
            .position(|candidate| *candidate == hwnd)?;
        (index < MENU_EDITOR_ENTRIES).then_some(index + 1)
    }

    fn tile_slot_from_control_id(&self, id: u32) -> Option<usize> {
        let instance = self.form.instance_by_control_id(id)?;
        let number: usize = instance.strip_prefix("F58-I")?.parse().ok()?;
        (25..25 + MENU_EDITOR_ENTRIES)
            .contains(&number)
            .then(|| number - 24)
    }

    /// Pure picker plan for `$BTMENUADD` ([`plan_menu_add_picker`]).
    pub fn menu_add_picker_plan(&self) -> BuildMenuPickerPlan {
        plan_menu_add_picker(self.lang)
    }

    /// Pure picker plan for a plain tile click / `NEWMENUBTN_INSERT` empty
    /// item ([`plan_menu_tile_picker`]).
    pub fn menu_tile_picker_plan(&self) -> BuildMenuPickerPlan {
        plan_menu_tile_picker(self.lang)
    }

    /// Test/evidence instrumentation: canned result for the next picker click
    /// (consumed once, like `menu_ui::MenuEditorDialog::test_set_picker_result`).
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam = Some(Some(guid.to_owned()));
    }

    /// Test/evidence instrumentation: prime the next picker click as
    /// cancelled (returns no selection without opening the F07 picker).
    #[doc(hidden)]
    pub fn test_set_picker_cancel(&mut self) {
        self.picker_seam = Some(None);
    }

    /// Test/evidence instrumentation: queued `QUICKCHOICE` result for the next
    /// `$BTMENUUNHOOK` host-menu picker call (consumed once per nested call,
    /// `|`-joined menu GUIDs; `""` = accepted with nothing checked).
    #[doc(hidden)]
    pub fn test_set_choice_result(&mut self, guids: &str) {
        self.choice_seam.push_back(Some(guids.to_owned()));
    }

    /// Test/evidence instrumentation: queue the next `$BTMENUUNHOOK`
    /// `QUICKCHOICE` as cancelled (consumed once, no dialog opened).
    #[doc(hidden)]
    pub fn test_set_choice_cancel(&mut self) {
        self.choice_seam.push_back(None);
    }

    fn run_picker(&mut self, plan: &BuildMenuPickerPlan) -> Option<String> {
        run_picker_plan(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &mut self.picker_texts,
            plan,
            &mut self.picker_seam,
        )
    }

    /// `$BTMENUADD` click (75974–75991): F07 picker over
    /// [`MENU_ADD_PICKER_FILTER`] and append the chosen object to the first
    /// free tile. Deviation: the source `$MULTI = 1` `;`-separated
    /// multi-selection is reduced to one object per invocation (F07 is a
    /// single-selection picker).
    fn pick_add_objects(&mut self) {
        let plan = plan_menu_add_picker(self.lang);
        if let Some(guid) = self.run_picker(&plan) {
            self.add_objects(&[guid]);
        }
    }

    /// Append picked objects to the first empty `$MENUBTN` slot
    /// (`$BTMENUADD` 75974–75991 result path). Fixed defect: slot 36 is
    /// usable (the legacy `If $U < $NUMENTRIES` refused the last slot).
    pub fn add_objects(&mut self, items: &[String]) -> bool {
        let Some(first_free) = self.slots.iter().position(String::is_empty) else {
            return false;
        };
        let mut cursor = first_free;
        let mut changed = false;
        for item in items {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            if cursor >= MENU_EDITOR_ENTRIES {
                break;
            }
            self.slots[cursor] = item.to_owned();
            cursor += 1;
            changed = true;
        }
        if changed {
            self.paint_tiles();
        }
        changed
    }

    /// Testable result of the `NEWMENUBTN_INSERT` QUICKLOAD picker
    /// (75280–75304): insert `item` at 1-based `pos` and repaint.
    pub fn insert_object(&mut self, pos: usize, item: &str) -> bool {
        let changed = new_menu_btn_insert(&mut self.slots, pos, item.trim());
        if changed {
            self.paint_tiles();
        }
        changed
    }

    /// `NEWMENUBTN_MOVE` (75305–75314): move slot `src` to `dst` and repaint.
    pub fn move_tile(&mut self, src: usize, dst: usize) -> bool {
        let changed = new_menu_btn_move(&mut self.slots, src, dst);
        if changed {
            self.paint_tiles();
        }
        changed
    }

    /// `NEWMENUBTN_DELETE` (75267–75279): remove one tile, shift left, clear
    /// the last slot and repaint.
    pub fn delete_tile(&mut self, slot: usize) -> bool {
        let changed = new_menu_btn_delete(&mut self.slots, slot);
        if changed {
            self.paint_tiles();
        }
        changed
    }

    /// Left click on a tile (75843–75873): Ctrl+click deletes the tile, a
    /// plain click opens the object picker (`NEWMENUBTN_INSERT` with an empty
    /// item, 75280–75304) over [`MENU_TILE_PICKER_FILTER`] and inserts the
    /// chosen object with [`Self::insert_object`] (repainting the tiles).
    pub fn click_tile(&mut self, slot: usize, ctrl: bool) {
        if !(1..=MENU_EDITOR_ENTRIES).contains(&slot) {
            return;
        }
        if ctrl {
            self.delete_tile(slot);
        } else {
            let plan = plan_menu_tile_picker(self.lang);
            if let Some(guid) = self.run_picker(&plan) {
                self.insert_object(slot, &guid);
            }
        }
    }

    /// Right click on a tile (75836–75842): delete/shift and repaint.
    pub fn right_click_tile(&mut self, slot: usize) {
        if (1..=MENU_EDITOR_ENTRIES).contains(&slot) {
            self.delete_tile(slot);
        }
    }

    /// Double-click / programmatic load of the selected `$LNEWMENUS` row
    /// (75826–75831): `NEWMENUBTN_LOAD`, update name/GUID/icon and tiles.
    pub fn load_selected_custom_menu(&mut self) -> bool {
        let Some(row) = self.form.listview_selected("$LNEWMENUS") else {
            return false;
        };
        let guid = self.form.listview_cell("$LNEWMENUS", row, 1);
        if guid.is_empty() {
            return false;
        }
        let loaded =
            new_menu_btn_load(&self.context.assets, &guid, &mut self.slots).unwrap_or_default();
        let cguid = loaded.loaded_guid.unwrap_or_else(|| "0".to_owned());
        self.cguid = cguid.clone();
        if autoit_positive(&cguid) {
            self.context.register_existing_icon(&cguid);
            let name = self.context.text(&cguid);
            self.form.set_text("$IMENUNAME", &name);
            set_ctrl_guid(&self.form, "$BTMENUGUID", &cguid);
            self.color_guid_button(&cguid);
            self.paint_icon_button(&cguid);
            set_ctrl_guid(&self.form, "$BTMENUICON", &cguid);
        }
        self.paint_tiles();
        self.refresh_action_buttons();
        true
    }

    fn open_prompt(&mut self, message: &str, default: &str, action: PromptAction) {
        match build_prompt(&self.resources, self.lang, self.form.hwnd, message, default) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some((prompt, action));
            }
            Err(error) => self.notice(format!("Could not open the input prompt: {error}")),
        }
    }

    fn finish_prompt(&mut self, action: PromptAction, value: Option<String>) {
        let Some(value) = value else {
            return;
        };
        match action {
            PromptAction::Rename => {
                if !value.is_empty() {
                    self.form.set_text("$IMENUNAME", &value);
                    self.context.names.insert(&self.cguid, value);
                }
            }
            PromptAction::ExportMod => {
                let cleaned = modtool_features::buildmenu::clean_string(&value);
                if cleaned.is_empty() {
                    return;
                }
                match self.export_selected_to_mod(&cleaned) {
                    Ok(()) => {
                        let success = translate(self.lang, "Success.");
                        self.notice(success);
                    }
                    Err(error) => self.notice(format!("Export failed: {error}")),
                }
            }
        }
    }

    /// `$BTMENUSAVE` export (75891–75916): copy the selected custom menus
    /// into `mods/<sorter><name>` + `modtool.tag` and mirror it to `new_mods`
    /// (source `AddModToPck` copies + `DirCopy`; no `CREATEMOD`/packaging in
    /// the source path, see deviation 14).
    pub fn export_selected_to_mod(&mut self, mod_name: &str) -> Result<(), String> {
        let selected = selected_custom_guids(&self.form);
        let notes = export_selected_assets(
            &self.context.layout,
            CustomAssetKind::Menu,
            &selected,
            mod_name,
            "CustMenu",
        )?;
        self.notes.extend(notes);
        self.notes.push(
            "the source $BTMENUSAVE (75891–75916) does not call packaging::package_mod or the CREATEMOD dialog; it copies the selected ModOps into assets.xml, writes modtool.tag and mirrors the folder to new_mods"
                .to_owned(),
        );
        Ok(())
    }

    /// `$BTSAVE` ("Save to custom menus", 75986–75993): build + validate the
    /// ModOps part, write the per-asset wrapper/aggregate/texts via
    /// `new_menu_write_file`, reload `$LNEWMENUS`, notice "Success.".
    pub fn save_to_custom(&mut self) -> bool {
        let name = self.form.text("$IMENUNAME");
        let cguid = self.cguid.clone();
        let items = self.slots.clone();
        let insert_mode = self.options.insert_mode;
        let fallback = self.options.fallback_position;
        let icon_raw = self.context.icons.raw(&cguid).map(str::to_owned);
        let part = NewMenuPart {
            id: &cguid,
            name: &name,
            icon_raw: icon_raw.as_deref(),
            insert_menu: None,
            position_id: "",
            fallback_position: fallback,
            insert_mode,
            items: &items,
        };
        let lint = match validate_staged_modops(&self.context.layout, |layout, doc| {
            append_new_menu_xml_part(layout, doc, &part)
        }) {
            Ok(notes) => notes,
            Err(error) => {
                self.notice(format!("Export failed: {error}"));
                return false;
            }
        };
        let write = NewMenuWrite {
            id: &cguid,
            name: &name,
            insert_menu: None,
            position_id: "",
            fallback_position: fallback,
            insert_mode,
            items: &items,
        };
        match new_menu_write_file(&self.context.layout, &write, &self.context.icons) {
            Ok(report) => {
                self.notes.extend(lint);
                self.last_write_report = Some(report);
                self.reload_custom_mods();
                self.refresh_action_buttons();
                let success = translate(self.lang, "Success.");
                self.notice(success);
                true
            }
            Err(error) => {
                self.notice(format!("Export failed: {error}"));
                false
            }
        }
    }

    /// ModOps XML for the current menu asset (no host insertion), built with
    /// the backend `append_new_menu_xml_part` against a scratch layout and
    /// validated with `crate::packaging::validate_export_modops`.
    pub fn current_modops_xml(&self) -> Result<String, String> {
        let name = self.form.text("$IMENUNAME");
        let cguid = self.cguid.clone();
        let items = self.slots.clone();
        let icon_raw = self.context.icons.raw(&cguid).map(str::to_owned);
        let part = NewMenuPart {
            id: &cguid,
            name: &name,
            icon_raw: icon_raw.as_deref(),
            insert_menu: None,
            position_id: "",
            fallback_position: self.options.fallback_position,
            insert_mode: self.options.insert_mode,
            items: &items,
        };
        staged_modops_xml(&self.context.layout, |layout, doc| {
            append_new_menu_xml_part(layout, doc, &part)
        })
        .map(|(xml, _)| xml)
    }

    /// Validate the current menu ModOps XML and write it to `path` (Save-As
    /// export outside the legacy custom mod store).
    pub fn save_modops_as(&mut self, path: &Path) -> Result<(), String> {
        let xml = match self.current_modops_xml() {
            Ok(xml) => xml,
            Err(error) => {
                self.notice(format!("Export failed: {error}"));
                return Err(error);
            }
        };
        let result = (|| -> Result<(), String> {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
            }
            fs::write(path, xml.as_bytes())
                .map_err(|error| format!("cannot write {}: {error}", path.display()))
        })();
        if let Err(error) = &result {
            self.notice(format!("Export failed: {error}"));
        }
        result
    }

    /// Native Save-As export (`crate::app::save_file_dialog`): choose the
    /// target XML file, validate and write the current menu ModOps. Returns
    /// the written path, or `None` when cancelled/failed. (Convenience API
    /// next to the AutoIt loops, which only write into fixed mod folders.)
    pub fn save_modops_with_dialog(&mut self) -> Option<PathBuf> {
        let name = self.form.text("$IMENUNAME");
        let file_name = format!("{} [{}].xml", self.cguid, sanitize_file_name(&name));
        let path = save_file_dialog(self.form.hwnd, &file_name)?;
        self.save_modops_as(&path).ok().map(|_| path)
    }

    /// `$BTINSERT` (76011–76039): unhook the previous host insertion, give a
    /// renamed menu a fresh GUID (76005–76010), validate and write/insert via
    /// `insert_new_menu`, close the dialog when the `_tAll` copy succeeded.
    pub fn insert_current(&mut self) -> bool {
        let sname = self.form.text("$IMENUNAME");
        let mut cguid = self.form.text("$BTMENUGUID");
        if cguid.is_empty() {
            cguid = self.cguid.clone();
        }
        let host = self.options.host_menu.trim().to_owned();
        let host_opt: Option<String> = if host.is_empty() || host == "0" {
            None
        } else {
            Some(host)
        };
        let aggregate = self
            .context
            .layout
            .custom_assets_path(CustomAssetKind::Menu);
        if let Some(host) = &host_opt {
            let _ = unhook_menu(&aggregate, &cguid, Some(host));
        }
        if sname != self.context.names.get(&cguid).unwrap_or("") {
            let oicon = self.context.icons.raw(&cguid).map(str::to_owned);
            let new_guid = self.context.next_guid();
            cguid = new_guid;
            set_ctrl_guid(&self.form, "$BTMENUGUID", &cguid);
            self.color_guid_button(&cguid);
            self.context.icons.insert(&cguid, oicon.unwrap_or_default());
        }
        self.context.names.insert(&cguid, &sname);
        self.cguid = cguid.clone();
        let items = self.slots.clone();
        let position_id = self.options.host_item.clone();
        let fallback = self.options.fallback_position;
        let insert_mode = self.options.insert_mode;
        let icon_raw = self.context.icons.raw(&cguid).map(str::to_owned);
        let part = NewMenuPart {
            id: &cguid,
            name: &sname,
            icon_raw: icon_raw.as_deref(),
            insert_menu: host_opt.as_deref(),
            position_id: &position_id,
            fallback_position: fallback,
            insert_mode,
            items: &items,
        };
        let lint = match validate_staged_modops(&self.context.layout, |layout, doc| {
            append_new_menu_xml_part(layout, doc, &part)
        }) {
            Ok(notes) => notes,
            Err(error) => {
                self.notice(format!("Insert failed: {error}"));
                return false;
            }
        };
        let write = NewMenuWrite {
            id: &cguid,
            name: &sname,
            insert_menu: host_opt.as_deref(),
            position_id: &position_id,
            fallback_position: fallback,
            insert_mode,
            items: &items,
        };
        match insert_new_menu(&self.context.layout, &write, &self.context.icons) {
            Ok(report) => {
                self.notes.extend(lint);
                let copied = report.t_all_written;
                self.last_write_report = Some(report);
                if copied {
                    self.outcome = NewMenuOutcome::Inserted;
                    self.finished = true;
                    true
                } else {
                    self.notice("Insert failed: _tAll wrapper could not be written".to_owned());
                    false
                }
            }
            Err(error) => {
                self.notice(format!("Insert failed: {error}"));
                false
            }
        }
    }

    /// `$BTMENUDEL` (75941–75957): remove the selected custom menus from the
    /// aggregate + language files (`delete_custom_asset`), reload the list.
    pub fn delete_selected(&mut self) -> bool {
        let guids = selected_custom_guids(&self.form);
        if guids.is_empty() {
            return false;
        }
        for guid in &guids {
            let _ = delete_custom_asset(&self.context.layout, CustomAssetKind::Menu, guid);
        }
        self.has_changed = true;
        self.reload_custom_mods();
        self.refresh_action_buttons();
        true
    }

    /// `$BTMENUUNHOOK` (75926–75940): run the `UNHOOKMENU` loop (75597–75656)
    /// over the selected custom menus.  For each selected menu the host-menu
    /// GUIDs come from the aggregate insertion ModOps; the F09 `QUICKCHOICE`
    /// picker ([`UNHOOK_CHOICE_TITLE0`], 9999/checked rows) lets the user
    /// choose which host menus to remove it from, and each checked GUID calls
    /// `unhook_menu(..., Some(menu_guid))`.  Menus that are not inserted queue
    /// "This submenu is currently not in use".  When something was removed the
    /// list is reloaded, `has_changed` is set and "Sub menu unhooked from
    /// menus." is queued.  Returns `true` when an insertion was removed
    /// synchronously (a real `QUICKCHOICE` dialog stays open and returns
    /// `false` until it closes).
    pub fn unhook_selected(&mut self) -> bool {
        if self.choice.is_some() || !self.unhook_queue.is_empty() {
            return false;
        }
        let guids = selected_custom_guids(&self.form);
        if guids.is_empty() {
            return false;
        }
        let aggregate = self
            .context
            .layout
            .custom_assets_path(CustomAssetKind::Menu);
        // Handler guard 75930 / 76420: `_XMLFILEOPEN($FNAME) <> -1`.
        if !aggregate.is_file() {
            return false;
        }
        self.unhook_queue = guids.into_iter().collect();
        self.unhook_removed = 0;
        self.process_unhook_queue();
        let removed = self.unhook_removed;
        self.finish_unhook();
        removed > 0
    }

    /// Apply one `QUICKCHOICE` result (`|`-joined checked menu GUIDs) to the
    /// aggregate (`UNHOOKMENU` 75613–75630): each selected host menu removes
    /// the insertion ModOp(s) of `mod_guid` via the backend host-scoped
    /// `unhook_menu`.
    fn apply_unhook_result(&mut self, mod_guid: &str, result: Option<&str>) {
        let Some(result) = result else {
            return;
        };
        if result.is_empty() {
            return;
        }
        let aggregate = self
            .context
            .layout
            .custom_assets_path(CustomAssetKind::Menu);
        for menu_guid in result.split('|') {
            let menu_guid = menu_guid.trim();
            if menu_guid.is_empty() {
                continue;
            }
            if let Ok(report) = unhook_menu(&aggregate, mod_guid, Some(menu_guid)) {
                self.unhook_removed += report.removed;
            }
        }
    }

    /// Advance the `$BTMENUUNHOOK` loop: for each queued custom menu either
    /// queue "This submenu is currently not in use" (`UNHOOKMENU`
    /// 75652–75654) or open the host-menu `QUICKCHOICE` picker.  A queued test
    /// seam result is consumed without opening the dialog; a real dialog stops
    /// the loop until it finishes.
    fn process_unhook_queue(&mut self) {
        let aggregate = self
            .context
            .layout
            .custom_assets_path(CustomAssetKind::Menu);
        while self.choice.is_none() {
            let Some(mod_guid) = self.unhook_queue.pop_front() else {
                break;
            };
            let hosts = host_menu_guids_for_mod(&aggregate, &mod_guid);
            if hosts.is_empty() {
                let text = translate(self.lang, "This submenu is currently not in use");
                self.notice(text);
                continue;
            }
            if let Some(result) = self.choice_seam.pop_front() {
                self.apply_unhook_result(&mod_guid, result.as_deref());
                continue;
            }
            match open_unhook_choice(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &mut self.choice_texts,
                &hosts,
            ) {
                Ok(choice) => {
                    self.form.enable(false);
                    self.choice = Some(choice);
                    self.choice_mod = Some(mod_guid);
                }
                Err(error) => {
                    self.notice(format!("Could not open the menu selection dialog: {error}"));
                }
            }
        }
    }

    /// End of `$BTMENUUNHOOK` (75936–75940): once the queue and any nested
    /// picker are done, reload the list and queue the source notice when
    /// something was removed.
    fn finish_unhook(&mut self) {
        if self.choice.is_some() || !self.unhook_queue.is_empty() {
            return;
        }
        let removed = std::mem::take(&mut self.unhook_removed);
        if removed > 0 {
            self.reload_custom_mods();
            self.refresh_action_buttons();
            self.has_changed = true;
            let text = translate(self.lang, "Sub menu unhooked from menus.");
            self.notice(text);
        }
    }

    /// Route events to the nested `QUICKCHOICE` dialog until it finishes,
    /// then apply the checked menu GUIDs and continue the queued unhook loop.
    fn handle_choice_event(&mut self, event: UiEvent) {
        let main_close = matches!(
            event,
            UiEvent::Close { window } if window == self.form.hwnd as isize
        );
        let Some(choice) = self.choice.as_mut() else {
            return;
        };
        let finished = choice.handle_event(event);
        if !finished && !main_close {
            return;
        }
        let choice = self.choice.take().expect("choice present");
        let accepted = choice.accepted && !main_close;
        let result = choice.result.clone();
        drop(choice);
        self.form.enable(true);
        self.form.foreground();
        let mod_guid = self.choice_mod.take();
        if main_close {
            self.unhook_queue.clear();
            self.unhook_removed = 0;
            self.finish_closed();
            return;
        }
        if accepted && let Some(mod_guid) = mod_guid {
            self.apply_unhook_result(&mod_guid, result.as_deref());
        }
        self.process_unhook_queue();
        self.finish_unhook();
    }

    fn request_kill_all(&mut self) {
        let text = translate(self.lang, "Really delete ALL custom submenus?");
        let options = YesNoOptions {
            text: &text,
            ..YesNoOptions::default()
        };
        match YesNo::open(self.form.hwnd, self.lang, &self.resources, &options) {
            Ok(dialog) => {
                self.form.enable(false);
                self.yesno = Some((dialog, YesNoAction::KillAll));
            }
            Err(error) => self.notice(format!("Could not open the confirmation dialog: {error}")),
        }
    }

    fn kill_all_confirmed(&mut self) {
        let _ = remove_all_custom_assets(&self.context.layout, CustomAssetKind::Menu);
        self.reload_custom_mods();
        self.refresh_action_buttons();
        self.has_changed = true;
        self.outcome = NewMenuOutcome::Killed;
        self.finished = true;
    }

    fn finish_yesno(&mut self, action: YesNoAction, result: YesNoResult) {
        match action {
            YesNoAction::KillAll => {
                if result.is_yes() {
                    self.kill_all_confirmed();
                }
            }
        }
    }

    fn finish_closed(&mut self) {
        self.outcome = NewMenuOutcome::Closed;
        self.finished = true;
    }

    fn handle_prompt_event(&mut self, event: UiEvent) {
        let Some((prompt, _)) = self.prompt.as_mut() else {
            return;
        };
        prompt.handle_event(event);
        if prompt.done {
            let (prompt, action) = self.prompt.take().expect("prompt present");
            self.form.enable(true);
            self.form.foreground();
            let value = prompt.accepted.then_some(prompt.value);
            self.finish_prompt(action, value);
        }
    }

    fn handle_yesno_event(&mut self, event: UiEvent) {
        let Some((dialog, _)) = self.yesno.as_mut() else {
            return;
        };
        dialog.handle_event(event);
        if dialog.done {
            let (dialog, action) = self.yesno.take().expect("yesno present");
            self.form.enable(true);
            self.form.foreground();
            self.finish_yesno(action, dialog.result);
        }
    }

    fn handle_command(&mut self, var: &str, id: u32) {
        match var {
            "$IMENUNAME" => {
                let default = self.form.text("$IMENUNAME");
                self.open_prompt("Menu Name", &default, PromptAction::Rename);
            }
            "$BTMENUGUID" => self.handle_guid_button_click(),
            "$BTSAVE" => {
                self.save_to_custom();
            }
            "$BTCLOSE" => self.finish_closed(),
            "$BTMENUADD" => self.pick_add_objects(),
            "$BTMENUDEL" => {
                self.delete_selected();
            }
            "$BTMENUUNHOOK" => {
                self.unhook_selected();
            }
            "$BTMENUSAVE" => {
                let default = format!("{} Menu", self.form.text("$IMENUNAME"));
                let message = translate(self.lang, "Mod name");
                self.open_prompt(&message, &default, PromptAction::ExportMod);
            }
            "$BTMENUKILL" => self.request_kill_all(),
            "$BTMENUICON" => {
                self.file_request = Some(FileRequest::Icon);
            }
            "$BTINSERT" => {
                self.insert_current();
            }
            "$LNEWMENUS" => {}
            _ => {
                if let Some(slot) = self.tile_slot_from_control_id(id) {
                    self.click_tile(slot, ctrl_down());
                }
            }
        }
    }

    /// Copy a chosen PNG into `<modgraphics>/data/modgraphics/icons/<file>`,
    /// update `$ODICTICONS`, repaint `$BTMENUICON` (75959–75971 result path
    /// of the icon file chooser).
    pub fn choose_icon_from(&mut self, source: &Path) -> bool {
        let Some(file_name) = source.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        let dest_dir = self
            .context
            .modgraphics_dir
            .join("data")
            .join("modgraphics")
            .join("icons");
        if fs::create_dir_all(&dest_dir).is_err() {
            return false;
        }
        let dest = dest_dir.join(file_name);
        if source != dest.as_path() && fs::copy(source, &dest).is_err() {
            return false;
        }
        if !dest.is_file() {
            return false;
        }
        let raw = dest.to_string_lossy().into_owned();
        let cguid = self.cguid.clone();
        self.context.icons.insert(&cguid, raw);
        self.paint_icon_button(&cguid);
        set_ctrl_guid(&self.form, "$BTMENUICON", &cguid);
        true
    }

    /// Apply the result of the native Open dialog (the blocking driver calls
    /// this with the chosen path; `None` = cancelled).
    pub fn apply_icon_file_dialog(&mut self, path: Option<&Path>) -> bool {
        path.is_some_and(|path| self.choose_icon_from(path))
    }

    /// Feed one native event. Returns `true` once the dialog finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        if self.prompt.is_some() {
            self.handle_prompt_event(event);
            return self.finished;
        }
        if self.yesno.is_some() {
            self.handle_yesno_event(event);
            return self.finished;
        }
        if self.choice.is_some() {
            self.handle_choice_event(event);
            return self.finished;
        }
        match event {
            UiEvent::Close { window } if window == hwnd => self.finish_closed(),
            UiEvent::Destroyed { window } if window == hwnd => {
                self.finished = true;
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE_U => self.finish_closed(),
            UiEvent::Command { window, id, code } if window == hwnd && code == BN_CLICKED => {
                if let Some(var) = self.form.var_by_control_id(id).map(str::to_owned) {
                    self.handle_command(&var, id);
                }
            }
            UiEvent::ContextMenu { window, target } if window == hwnd => {
                if let Some(slot) = self.tile_slot_for_hwnd(target as HWND) {
                    self.right_click_tile(slot);
                }
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if let Some(var) = self.form.var_by_control_id(id)
                    && var == "$LNEWMENUS"
                {
                    let code = code as i32;
                    if code == NM_DBLCLK {
                        self.refresh_action_buttons();
                        self.load_selected_custom_menu();
                    } else if matches!(code, NM_CLICK | NM_RCLICK | LVN_ITEMCHANGED) {
                        self.refresh_action_buttons();
                    }
                }
            }
            _ => {}
        }
        self.finished
    }

    /// Blocking modal loop; returns the outcome.
    pub fn run(self) -> NewMenuOutcome {
        run_modal_dialog(self)
    }
}

impl BlockingDialog for NewMenuDialog {
    type Output = NewMenuOutcome;

    fn dlg_form(&self) -> &NativeForm {
        &self.form
    }

    fn dlg_parent(&self) -> Option<HWND> {
        self.parent
    }

    fn dlg_is_finished(&self) -> bool {
        self.finished
    }

    fn dlg_handle_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn dlg_outcome(&mut self) -> Self::Output {
        self.outcome
    }

    fn dlg_intercept_keys(&self) -> &'static [u32] {
        if self.prompt.is_some() || self.choice.is_some() {
            &KEYS_PROMPT
        } else if self.yesno.is_some() {
            &KEYS_YESNO
        } else {
            &KEYS_ESC
        }
    }

    fn dlg_take_notice(&mut self) -> Option<String> {
        self.take_notice()
    }

    fn dlg_poll_pending(&mut self) {
        if self.take_file_request() {
            let initial = icon_dialog_initial_dir(&self.context.modgraphics_dir);
            let initial = initial.is_dir().then_some(initial);
            let path = open_png_dialog(self.form.hwnd, initial.as_deref());
            self.apply_icon_file_dialog(path.as_deref());
        }
    }
}

/// Blocking `CREATENEWMENU` (75666–76042): opens the F58 dialog owned by
/// `options.parent`, runs the modal loop and returns the outcome.
pub fn create_new_menu(
    resources: &Resources,
    lang: Lang,
    context: BuildMenuContext,
    options: NewMenuOptions,
) -> NewMenuOutcome {
    match NewMenuDialog::open_internal(resources, lang, context, options, false) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: CREATENEWMENU could not be created: {error}");
            NewMenuOutcome::Closed
        }
    }
}

// ---------------------------------------------------------------------------
// F59 — CREATENEWPRODCHAIN (76111–76494)
// ---------------------------------------------------------------------------

/// Inputs of [`NewProdChainDialog::open`] / [`create_new_prod_chain`]
/// (`CREATENEWPRODCHAIN` parameters + the editor globals read by the
/// function).
#[derive(Debug, Clone)]
pub struct NewProdChainOptions {
    /// `$PARENT` (owner of the dialog; `None` centres on the monitor).
    pub parent: Option<HWND>,
    /// `$HOSTMENU` — menu GUID the chain is inserted into.
    pub host_menu: String,
    /// `$HOSTITEM` — selected object GUID (`GETPRODCHAINMODE($HOSTITEM)`).
    pub host_item: String,
    /// `$FORCEGUID` — chain GUID loaded into the tree (`None`/0 loads
    /// `$IGUID`).
    pub force_guid: Option<String>,
    /// `$EXCLUSIVE` — exclusive editor mode.
    pub exclusive: bool,
    /// `$NEW` — start with an empty tree layout instead of loading.
    pub new: bool,
    /// `GUICtrlRead($IGUID)` — current editor object.
    pub current_guid: String,
    /// `GUICtrlRead($INAME)` — current object name (`$NEW = 0` caption).
    pub current_name: String,
    /// `$CURRENTICON` — icon of the current object.
    pub current_icon: Option<String>,
    /// `GUICtrlRead($LBFRESHPRODCHAIN)` — chain shown in the factory editor.
    pub rchain: String,
    /// `$G_MENUBUTTONSTART + $LASTBUTTONPRESSED` (or the `$ME_` variant).
    pub fallback_position: i64,
    /// `$CMENUPOSITION` (`$EXCLUSIVE = 0`) or `$G_ME_MENUMODE` (`= 1`).
    pub insert_mode: InsertMode,
    /// `$APPMODE = $APPMODE_FACTORY` — load from `$RCHAIN` instead of `$RGUID`.
    pub app_mode_factory: bool,
}

impl Default for NewProdChainOptions {
    fn default() -> Self {
        Self {
            parent: None,
            host_menu: String::new(),
            host_item: String::new(),
            force_guid: None,
            exclusive: false,
            new: false,
            current_guid: String::new(),
            current_name: String::new(),
            current_icon: None,
            rchain: String::new(),
            fallback_position: 1,
            insert_mode: InsertMode::Before,
            app_mode_factory: false,
        }
    }
}

/// Return value of [`NewProdChainDialog`] / [`create_new_prod_chain`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewProdChainOutcome {
    /// `$BTCLOSE`, window close box or Escape.
    #[default]
    Closed,
    /// `$BTINSERT` wrote the chain and closed the dialog.
    Inserted,
    /// `$BTMENUKILL` confirmed with Yes.
    Killed,
    /// `$NEW = 0` load failed (`Int($LGUID) <= 0` with `$FORCEGUID > 0`):
    /// "Export mod first.".
    NoGuid,
}

impl NewProdChainOutcome {
    /// True when the caller must run `UPDATEBUILDMENUS` /
    /// `UPDATEMENUPREVIEW`.
    pub fn needs_refresh(self, has_changed: bool) -> bool {
        match self {
            NewProdChainOutcome::Inserted | NewProdChainOutcome::Killed => true,
            NewProdChainOutcome::Closed => has_changed,
            NewProdChainOutcome::NoGuid => false,
        }
    }
}

/// Non-blocking core of `CREATENEWPRODCHAIN` (F59).
pub struct NewProdChainDialog {
    form: NativeForm,
    resources: Resources,
    lang: Lang,
    context: BuildMenuContext,
    options: NewProdChainOptions,
    cguid: String,
    slots: TierSlots,
    custom_mods: Vec<CustomAssetEntry>,
    has_changed: bool,
    finished: bool,
    outcome: NewProdChainOutcome,
    notices: Vec<String>,
    notes: Vec<String>,
    last_write_report: Option<NewProdChainWriteReport>,
    prompt: Option<(Prompt, PromptAction)>,
    yesno: Option<(YesNo, YesNoAction)>,
    file_request: Option<FileRequest>,
    /// Nested F09 `QUICKCHOICE` of `$BTMENUUNHOOK` (`UNHOOKMENU` 75612).
    choice: Option<QuickChoice>,
    /// Custom chain GUID whose host-menu selection is in `choice`.
    choice_mod: Option<String>,
    /// Remaining selected custom chains of the active `$BTMENUUNHOOK` click.
    unhook_queue: VecDeque<String>,
    /// Insertion ModOps removed so far by the active `$BTMENUUNHOOK` click.
    unhook_removed: usize,
    /// Cached `TEXTFORID` dictionary for the unhook `QUICKCHOICE`.
    choice_texts: Option<GameTexts>,
    /// Queued canned `QUICKCHOICE` outcomes (one consumed per nested call).
    choice_seam: VecDeque<Option<String>>,
    tips: DynamicTips,
    parent: Option<HWND>,
    picker_texts: Option<GameTexts>,
    picker_seam: Option<Option<String>>,
}

impl NewProdChainDialog {
    /// Build the F59 window (76116–76214) and run the startup sequence.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        context: BuildMenuContext,
        options: NewProdChainOptions,
    ) -> Result<Self, String> {
        Self::open_internal(resources, lang, context, options, true)
    }

    fn open_internal(
        resources: &Resources,
        lang: Lang,
        context: BuildMenuContext,
        options: NewProdChainOptions,
        show_window: bool,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form("F59")
            .ok_or_else(|| "form spec F59 (CREATENEWPRODCHAIN) is missing".to_owned())?;
        ensure_custom_assets_file(&context.layout, CustomAssetKind::Chain)?;
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            create_options(options.parent, spec.window.width, spec.window.height),
        )?;
        // Keep the first `$NEW` pair active and hide the duplicate pair.
        form.set_visible("F59-I0015", false);
        form.set_visible("F59-I0016", false);
        if !options.new {
            form.set_text("$IMENUNAME", &options.current_name);
        }
        // Fixed defect: the picture is created after the tier buttons and
        // would cover them (and the lower half of `$BTSAVE`); send it to the
        // bottom of the z-order.
        if let Some(hwnd) = form.hwnd_by_var("$BMPBACK") {
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_BOTTOM,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        let tips = DynamicTips::new(form.hwnd);
        let mut dialog = Self {
            form,
            resources: resources.clone(),
            lang,
            context,
            options: options.clone(),
            cguid: String::new(),
            slots: TierSlots::default(),
            custom_mods: Vec::new(),
            has_changed: false,
            finished: false,
            outcome: NewProdChainOutcome::Closed,
            notices: Vec::new(),
            notes: Vec::new(),
            last_write_report: None,
            prompt: None,
            yesno: None,
            file_request: None,
            choice: None,
            choice_mod: None,
            unhook_queue: VecDeque::new(),
            unhook_removed: 0,
            choice_texts: None,
            choice_seam: VecDeque::new(),
            tips,
            parent: options.parent,
            picker_texts: None,
            picker_seam: None,
        };
        dialog.context.refresh_custom_names(lang);
        // Line 76136: `$CGUID = String(GETFREEGUID())` + `$NEW` dictionary
        // entries (76138–76143).
        let mut cguid = dialog.context.next_guid();
        if dialog.options.new {
            let default_icon = dialog.context.default_icon_path(&dialog.resources);
            dialog.context.icons.insert(&cguid, default_icon);
            dialog
                .context
                .names
                .insert(&cguid, translate(lang, "New menu"));
        } else {
            let icon = dialog.options.current_icon.clone().unwrap_or_default();
            dialog.context.icons.insert(&cguid, icon);
            dialog
                .context
                .names
                .insert(&cguid, dialog.options.current_name.clone());
        }
        let force_number = dialog
            .options
            .force_guid
            .as_deref()
            .map(guid_number)
            .unwrap_or(0);
        let mut rguid = dialog.options.current_guid.clone();
        let mut rchain = dialog.options.rchain.clone();
        if force_number > 0 {
            let forced = dialog.options.force_guid.clone().unwrap_or_default();
            rguid = forced.clone();
            rchain = forced;
        }
        let mut mode = get_prodchain_mode(&dialog.context.assets, &dialog.options.host_item)
            .unwrap_or(ChainMode::Binary);
        let base_guid = dialog.context.layout.base_guid_lowest;
        if !dialog.options.new {
            let candidate = if dialog.options.app_mode_factory {
                rchain.clone()
            } else {
                rguid.clone()
            };
            let first = new_prodchain_load(&dialog.context.assets, &candidate)
                .map_err(|error| error.to_string())?;
            let mut loaded_any = false;
            if let Some(loaded_guid) = first.loaded_guid {
                cguid = loaded_guid;
                dialog.slots = first.slots;
                mode = dialog.slots.mode;
                loaded_any = true;
            } else if force_number > 0 {
                dialog.cguid = cguid;
                dialog.finished = true;
                dialog.outcome = NewProdChainOutcome::NoGuid;
                let text = translate(lang, "Export mod first.");
                dialog.notice(text);
                return Ok(dialog);
            } else {
                cguid = rguid.clone();
                let retry = new_prodchain_load(&dialog.context.assets, &cguid)
                    .map_err(|error| error.to_string())?;
                if retry.loaded_guid.is_some() {
                    dialog.slots = retry.slots;
                    mode = dialog.slots.mode;
                    loaded_any = true;
                }
            }
            if dialog.slots.tier0.is_empty() {
                dialog.slots.tier0 = rguid.clone();
            }
            let name = dialog.context.text(&cguid);
            dialog.form.set_text("$IMENUNAME", &name);
            dialog.context.register_existing_icon(&cguid);
            if guid_number(&cguid) < u64::from(base_guid) {
                let nguid = dialog.context.next_guid();
                let old_icon = dialog.context.icons.raw(&cguid).map(str::to_owned);
                dialog
                    .context
                    .icons
                    .insert(&nguid, old_icon.unwrap_or_default());
                let text = dialog.context.text(&cguid);
                dialog.context.names.insert(&nguid, text);
                cguid = nguid;
            }
            let _ = rguid;
            let _ = rchain;
            if loaded_any {
                dialog.apply_chain_mode_ui(mode);
            }
        } else {
            // `PRODCHAINSWITCHMODE($MODE, ...)` with empty slots.
            dialog.slots.switch_mode(mode);
            dialog.apply_chain_mode_ui(mode);
        }
        dialog.cguid = cguid.clone();
        let cg = cguid.clone();
        set_ctrl_guid(&dialog.form, "$BTMENUICON", &cg);
        set_ctrl_guid(&dialog.form, "$BTMENUGUID", &cg);
        dialog.color_guid_button(&cg);
        dialog.new_prodchain_update();
        set_listview_column_width(&dialog.form, "$LNEWMENUS", 0, 200);
        set_listview_column_width(&dialog.form, "$LNEWMENUS", 1, 100);
        dialog.paint_icon_button(&cg);
        dialog.reload_custom_mods();
        if force_number == 0 && dialog.form.listview_count("$LNEWMENUS") > 0 {
            dialog.form.listview_select("$LNEWMENUS", 0);
        }
        dialog.refresh_action_buttons();
        if show_window {
            dialog.form.show();
        }
        // `$DO_ONCE` (76327–76331): replace the GUID with a fresh free one.
        dialog.run_do_once_guid_case();
        Ok(dialog)
    }

    /// The live native form.
    pub fn form(&self) -> &NativeForm {
        &self.form
    }

    pub fn context(&self) -> &BuildMenuContext {
        &self.context
    }

    pub fn outcome(&self) -> NewProdChainOutcome {
        self.outcome
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// `$HASCHANGED`.
    pub fn has_changed(&self) -> bool {
        self.has_changed
    }

    /// True when the caller must run `UPDATEBUILDMENUS`/`UPDATEMENUPREVIEW`.
    pub fn needs_refresh(&self) -> bool {
        self.outcome.needs_refresh(self.has_changed)
    }

    /// Current `$CGUID`.
    pub fn cguid(&self) -> &str {
        &self.cguid
    }

    /// The tier slot model (`$TIER0[1]`, `$TIER1`, `$TIER2`, `$TIER3`).
    pub fn slots(&self) -> &TierSlots {
        &self.slots
    }

    /// Active chain layout (`GETPRODCHAINMODE`/`$MODE`).
    pub fn chain_mode(&self) -> ChainMode {
        self.slots.mode
    }

    /// Custom chains loaded by the last `NEWPRODCHAINS_GETMODS`.
    pub fn custom_mods(&self) -> &[CustomAssetEntry] {
        &self.custom_mods
    }

    pub fn names(&self) -> &NameTable {
        &self.context.names
    }

    pub fn icons(&self) -> &IconTable {
        &self.context.icons
    }

    /// Write report of the last successful `$BTSAVE`/`$BTINSERT`.
    pub fn last_write_report(&self) -> Option<&NewProdChainWriteReport> {
        self.last_write_report.as_ref()
    }

    pub fn take_notice(&mut self) -> Option<String> {
        if self.notices.is_empty() {
            None
        } else {
            Some(self.notices.remove(0))
        }
    }

    /// Drain the validation lint notes / deviation notes collected so far.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    pub fn prompt_form(&self) -> Option<&NativeForm> {
        self.prompt.as_ref().map(|(prompt, _)| &prompt.form)
    }

    pub fn has_nested_dialog(&self) -> bool {
        self.prompt.is_some() || self.yesno.is_some() || self.choice.is_some()
    }

    pub fn yesno_dialog(&self) -> Option<&YesNo> {
        self.yesno.as_ref().map(|(dialog, _)| dialog)
    }

    /// The active F09 `QUICKCHOICE` dialog of `$BTMENUUNHOOK`
    /// (`UNHOOKMENU` 75612), if one is open.
    pub fn choice_dialog(&self) -> Option<&QuickChoice> {
        self.choice.as_ref()
    }

    pub fn take_file_request(&mut self) -> bool {
        self.file_request.take().is_some()
    }

    fn notice(&mut self, text: impl Into<String>) {
        self.notices.push(text.into());
    }

    fn color_guid_button(&self, guid: &str) {
        let color = color_for_guid(
            &self.context.assets,
            self.context.layout.base_guid_lowest,
            guid,
        );
        self.form.set_bk_color_var("$BTMENUGUID", Some(color));
    }

    fn paint_icon_button(&mut self, guid: &str) {
        let Some(hwnd) = self.form.hwnd_by_var("$BTMENUICON") else {
            return;
        };
        let painted = self
            .context
            .icon_path_for(guid)
            .is_some_and(|path| apply_bitmap(hwnd, Kind::Button, &path));
        if !painted {
            set_control_image_res(&self.resources, hwnd, Kind::Button, "icon_item.png");
        }
        let tip = self.context.icons.raw(guid).unwrap_or("").to_owned();
        self.tips.set_tip(hwnd, &tip);
    }

    /// `PRODCHAINSWITCHMODE` (76043–76110) GUI part: hide every tier button,
    /// move/show the active ones and switch `$BMPBACK`.
    fn apply_chain_mode_ui(&self, mode: ChainMode) {
        let form = &self.form;
        for tier in 0..=3 {
            for index in 1..=8 {
                form.set_visible_var(&tier_var(tier, index), false);
            }
        }
        let place = |tier: usize, index: usize, x: i32, y: i32, w: i32, h: i32| {
            let var = tier_var(tier, index);
            if let Some(hwnd) = form.hwnd_by_var(&var) {
                form.set_rect(hwnd, x, y, w, h);
                form.set_visible_var(&var, true);
            }
        };
        let dx = 145;
        let dy = 120;
        place(0, 1, dx + 192, dy + 80, 96, 96);
        match mode {
            ChainMode::Binary => {
                for t in 1..=8 {
                    place(3, t, dx, dy + 32 * (t as i32 - 1), 32, 32);
                }
                for t in 1..=4 {
                    place(2, t, dx + 48, dy + 8 + 64 * (t as i32 - 1), 48, 48);
                }
                for t in 1..=2 {
                    place(1, t, dx + 112, dy + 32 + 128 * (t as i32 - 1), 64, 64);
                }
                set_var_image(form, &self.resources, "$BMPBACK", "back_chain.bmp");
            }
            ChainMode::Ternary => {
                for t in 1..=3 {
                    place(1, t, dx + 112, dy + 24 + 80 * (t as i32 - 1), 48, 48);
                }
                for t in 1..=6 {
                    place(2, t, dx + 40, dy + 12 + 40 * (t as i32 - 1), 32, 32);
                }
                set_var_image(form, &self.resources, "$BMPBACK", "back_chain2.bmp");
            }
        }
    }

    fn paint_tier_slot(&self, tier: usize, index: usize, guid: &str) {
        let var = tier_var(tier, index);
        let Some(hwnd) = self.form.hwnd_by_var(&var) else {
            return;
        };
        // Mirrors `GUICtrlSetData($TIER*, $GUID)`: the slot value is the
        // button data read back by NEWPRODCHAINUPDATE (75216–75266).
        self.form.set_text(&var, guid);
        let painted = !guid.is_empty()
            && self
                .context
                .icon_path_for(guid)
                .is_some_and(|path| apply_bitmap(hwnd, Kind::Button, &path));
        if !painted {
            set_control_image_res(&self.resources, hwnd, Kind::Button, "bt_default48.bmp");
        }
    }

    /// `NEWPRODCHAINUPDATE` (75216–75266): paint the active tier buttons and
    /// `$TIER0[1]` (`bt_default48.bmp` for empty slots, icon for filled).
    fn new_prodchain_update(&self) {
        match self.slots.mode {
            ChainMode::Binary => {
                for t in 1..=8 {
                    self.paint_tier_slot(3, t, &self.slots.tier3[t - 1]);
                }
                for t in 1..=4 {
                    self.paint_tier_slot(2, t, &self.slots.tier2[t - 1]);
                }
                for t in 1..=2 {
                    self.paint_tier_slot(1, t, &self.slots.tier1[t - 1]);
                }
            }
            ChainMode::Ternary => {
                for t in 1..=3 {
                    self.paint_tier_slot(1, t, &self.slots.tier1[t - 1]);
                }
                for t in 1..=6 {
                    self.paint_tier_slot(2, t, &self.slots.tier2[t - 1]);
                }
            }
        }
        self.paint_tier_slot(0, 1, &self.slots.tier0);
    }

    /// Pure picker plan for a plain tier button click
    /// ([`plan_prodchain_tier_picker`]).
    pub fn tier_picker_plan(&self) -> BuildMenuPickerPlan {
        plan_prodchain_tier_picker(self.lang)
    }

    /// Test/evidence instrumentation: canned result for the next picker click
    /// (consumed once, like `menu_ui::MenuEditorDialog::test_set_picker_result`).
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam = Some(Some(guid.to_owned()));
    }

    /// Test/evidence instrumentation: prime the next picker click as
    /// cancelled (returns no selection without opening the F07 picker).
    #[doc(hidden)]
    pub fn test_set_picker_cancel(&mut self) {
        self.picker_seam = Some(None);
    }

    /// Test/evidence instrumentation: queued `QUICKCHOICE` result for the next
    /// `$BTMENUUNHOOK` host-menu picker call (consumed once per nested call,
    /// `|`-joined menu GUIDs; `""` = accepted with nothing checked).
    #[doc(hidden)]
    pub fn test_set_choice_result(&mut self, guids: &str) {
        self.choice_seam.push_back(Some(guids.to_owned()));
    }

    /// Test/evidence instrumentation: queue the next `$BTMENUUNHOOK`
    /// `QUICKCHOICE` as cancelled (consumed once, no dialog opened).
    #[doc(hidden)]
    pub fn test_set_choice_cancel(&mut self) {
        self.choice_seam.push_back(None);
    }

    fn run_picker(&mut self, plan: &BuildMenuPickerPlan) -> Option<String> {
        run_picker_plan(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &mut self.picker_texts,
            plan,
            &mut self.picker_seam,
        )
    }

    /// Apply the selected building for a tier button click (76330–76335):
    /// `GUICtrlSetData($NMSG, $RES)` + `NEWPRODCHAINUPDATE` via
    /// [`Self::set_tier_guid`].
    fn pick_tier_object(&mut self, tier: usize, index: usize) {
        let plan = plan_prodchain_tier_picker(self.lang);
        if let Some(guid) = self.run_picker(&plan) {
            self.set_tier_guid(tier, index, &guid);
        }
    }

    /// Testable result of the tier QUICKLOAD picker (76330–76335): set the
    /// building of tier `tier` (`0..=3`) slot `index` (`1..=8`, tier 0 only
    /// slot 1), update the button data and repaint.
    pub fn set_tier_guid(&mut self, tier: usize, index: usize, guid: &str) -> bool {
        let value = guid.trim().to_owned();
        let ok = match tier {
            0 => {
                if index == 1 {
                    self.slots.tier0 = value;
                    true
                } else {
                    false
                }
            }
            1 if (1..=8).contains(&index) => {
                self.slots.tier1[index - 1] = value;
                true
            }
            2 if (1..=8).contains(&index) => {
                self.slots.tier2[index - 1] = value;
                true
            }
            3 if (1..=8).contains(&index) => {
                self.slots.tier3[index - 1] = value;
                true
            }
            _ => false,
        };
        if ok {
            self.new_prodchain_update();
        }
        ok
    }

    /// Clear a tier slot (`GUICtrlSetData($CURCTRL, "")` + repaint).
    pub fn clear_tier(&mut self, tier: usize, index: usize) -> bool {
        self.set_tier_guid(tier, index, "")
    }

    /// Tier button click (76305–76335): right click or Ctrl+left click clears
    /// the slot; a plain left click opens the F07 picker over
    /// [`PRODCHAIN_TIER_PICKER_FILTER`] (AutoIt 76330) and stores the chosen
    /// building with [`Self::set_tier_guid`] (repainting via
    /// `NEWPRODCHAINUPDATE`).
    pub fn click_tier(&mut self, tier: usize, index: usize, ctrl: bool, right: bool) {
        if tier > 3 || !(1..=8).contains(&index) {
            return;
        }
        if right || ctrl {
            self.clear_tier(tier, index);
        } else {
            self.pick_tier_object(tier, index);
        }
    }

    fn tile_slot_for_hwnd(&self, hwnd: HWND) -> Option<(usize, usize)> {
        tier_for_hwnd(&self.form, hwnd)
    }

    /// `NEWPRODCHAINS_GETMODS()`: refresh `$LNEWMENUS` and the cached entries.
    pub fn reload_custom_mods(&mut self) {
        self.context.refresh_custom_names(self.lang);
        self.custom_mods = reload_custom_mods_list(
            &self.form,
            &self.context.layout,
            &self.context.assets,
            self.context.layout.base_guid_lowest,
            CustomAssetKind::Chain,
            &self.context.names,
        );
    }

    /// Refresh `$BTMENUDEL`/`$BTMENUUNHOOK`/`$BTMENUSAVE`/`$BTMENUKILL`
    /// enabled states and images for the current selection (fixed defect:
    /// the legacy only refreshed them inside the double-click branch).
    pub fn refresh_action_buttons(&mut self) {
        let rows = self.form.listview_selected_rows("$LNEWMENUS");
        let has_selection = !rows.is_empty();
        let resources = self.resources.clone();
        self.form.set_enabled_var("$BTMENUDEL", has_selection);
        set_var_image(
            &self.form,
            &resources,
            "$BTMENUDEL",
            if has_selection {
                "bt_delete.bmp"
            } else {
                "bt_delete_d.bmp"
            },
        );
        self.form.set_enabled_var("$BTMENUUNHOOK", has_selection);
        set_var_image(
            &self.form,
            &resources,
            "$BTMENUUNHOOK",
            if has_selection {
                "bt_unhook.bmp"
            } else {
                "bt_unhook_d.bmp"
            },
        );
        self.form.set_enabled_var("$BTMENUKILL", true);
        set_var_image(&self.form, &resources, "$BTMENUKILL", "bt_kill.bmp");
        let in_use = rows
            .first()
            .map(|row| {
                let guid = self.form.listview_cell("$LNEWMENUS", *row, 1);
                menu_in_use(
                    &self
                        .context
                        .layout
                        .custom_assets_path(CustomAssetKind::Chain),
                    &guid,
                )
                .unwrap_or(false)
            })
            .unwrap_or(false);
        self.form
            .set_enabled_var("$BTMENUSAVE", has_selection && in_use);
        set_var_image(
            &self.form,
            &resources,
            "$BTMENUSAVE",
            if has_selection && in_use {
                "bt_save.bmp"
            } else {
                "bt_save_d.bmp"
            },
        );
    }

    fn run_do_once_guid_case(&mut self) {
        let _burned = self.context.next_guid();
        self.handle_guid_button_click();
    }

    /// `Case $BTMENUGUID` (76312–76319).
    fn handle_guid_button_click(&mut self) {
        let sname = self.form.text("$IMENUNAME");
        let oicon = self.context.icons.raw(&self.cguid).map(str::to_owned);
        let new_guid = self.context.next_guid();
        self.cguid = new_guid;
        let cg = self.cguid.clone();
        set_ctrl_guid(&self.form, "$BTMENUGUID", &cg);
        set_ctrl_guid(&self.form, "$BTMENUICON", &cg);
        self.color_guid_button(&cg);
        self.context.icons.insert(&cg, oicon.unwrap_or_default());
        self.context.names.insert(&cg, sname);
    }

    /// Double-click load of the selected `$LNEWMENUS` row (76247–76256):
    /// `NEWPRODCHAIN_LOAD`, layout switch, name/GUID/icon updates and repaint.
    pub fn load_selected_custom_menu(&mut self) -> bool {
        let Some(row) = self.form.listview_selected("$LNEWMENUS") else {
            return false;
        };
        let guid = self.form.listview_cell("$LNEWMENUS", row, 1);
        if guid.is_empty() {
            return false;
        }
        let outcome = new_prodchain_load(&self.context.assets, &guid).unwrap_or_default();
        self.cguid = outcome
            .loaded_guid
            .clone()
            .unwrap_or_else(|| "0".to_owned());
        if outcome.loaded_guid.is_some() {
            self.slots = outcome.slots;
            self.apply_chain_mode_ui(self.slots.mode);
            let cguid = self.cguid.clone();
            if autoit_positive(&cguid) {
                self.context.register_existing_icon(&cguid);
                let name = self.context.text(&cguid);
                self.form.set_text("$IMENUNAME", &name);
                set_ctrl_guid(&self.form, "$BTMENUGUID", &cguid);
                self.color_guid_button(&cguid);
                self.paint_icon_button(&cguid);
                set_ctrl_guid(&self.form, "$BTMENUICON", &cguid);
                self.new_prodchain_update();
            }
        }
        self.refresh_action_buttons();
        true
    }

    fn open_prompt(&mut self, message: &str, default: &str, action: PromptAction) {
        match build_prompt(&self.resources, self.lang, self.form.hwnd, message, default) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some((prompt, action));
            }
            Err(error) => self.notice(format!("Could not open the input prompt: {error}")),
        }
    }

    fn finish_prompt(&mut self, action: PromptAction, value: Option<String>) {
        let Some(value) = value else {
            return;
        };
        match action {
            PromptAction::Rename => {
                if !value.is_empty() {
                    self.form.set_text("$IMENUNAME", &value);
                    self.context.names.insert(&self.cguid, value);
                }
            }
            PromptAction::ExportMod => {
                let cleaned = modtool_features::buildmenu::clean_string(&value);
                if cleaned.is_empty() {
                    return;
                }
                match self.export_selected_to_mod(&cleaned) {
                    Ok(()) => {
                        let success = translate(self.lang, "Success.");
                        self.notice(success);
                    }
                    Err(error) => self.notice(format!("Export failed: {error}")),
                }
            }
        }
    }

    /// `$BTMENUSAVE` export (76358–76384): copy the selected custom chains
    /// (asset, insertion and trigger reference ModOps) into
    /// `mods/<sorter><name>` + `modtool.tag` (`ProdChain`) and mirror it to
    /// `new_mods` (source `AddModToPck` copies + `DirCopy`; no
    /// `CREATEMOD`/packaging in the source path, see deviation 14).
    pub fn export_selected_to_mod(&mut self, mod_name: &str) -> Result<(), String> {
        let selected = selected_custom_guids(&self.form);
        let notes = export_selected_assets(
            &self.context.layout,
            CustomAssetKind::Chain,
            &selected,
            mod_name,
            "ProdChain",
        )?;
        self.notes.extend(notes);
        self.notes.push(
            "the source $BTMENUSAVE (76358–76384) does not call packaging::package_mod or the CREATEMOD dialog; it copies the selected ModOps into assets.xml, writes modtool.tag and mirrors the folder to new_mods"
                .to_owned(),
        );
        Ok(())
    }

    /// `$BTSAVE` ("Save to custom menus", 76468–76474): build + validate the
    /// chain ModOps part with the `OUTPUTTRIGGERS` fragment, write via
    /// `new_prodchain_write_file`, reload `$LNEWMENUS`, notice "Success.".
    pub fn save_to_custom(&mut self) -> bool {
        let name = self.form.text("$IMENUNAME");
        let cguid = self.cguid.clone();
        let slots = self.slots.clone();
        let insert_mode = self.options.insert_mode;
        let fallback = self.options.fallback_position;
        let icon_raw = self.context.icons.raw(&cguid).map(str::to_owned);
        let part = NewProdChainPart {
            id: &cguid,
            name: &name,
            icon_raw: icon_raw.as_deref(),
            insert_menu: None,
            position_id: "",
            fallback_position: fallback,
            insert_mode,
            slots: &slots,
        };
        // `OUTPUTTRIGGERS($APPTEMP & "temp_trigger.xml", $ID, "")`
        // (76529–76530).
        let trigger_xml = match prodchain_trigger_fragment(&mut self.context, &cguid) {
            Ok(xml) => xml,
            Err(error) => {
                self.notice(format!("Export failed: {error}"));
                return false;
            }
        };
        let lint = match validate_staged_modops(&self.context.layout, |layout, doc| {
            append_new_prodchain_xml_part(layout, doc, &part)?;
            merge_modops_fragment(doc, &trigger_xml)
        }) {
            Ok(notes) => notes,
            Err(error) => {
                self.notice(format!("Export failed: {error}"));
                return false;
            }
        };
        let write = NewProdChainWrite {
            id: &cguid,
            name: &name,
            insert_menu: None,
            position_id: "",
            fallback_position: fallback,
            insert_mode,
            slots: &slots,
            triggers_xml: Some(&trigger_xml),
        };
        match new_prodchain_write_file(&self.context.layout, &write, &self.context.icons) {
            Ok(report) => {
                self.notes.extend(lint);
                self.last_write_report = Some(report);
                self.reload_custom_mods();
                self.refresh_action_buttons();
                let success = translate(self.lang, "Success.");
                self.notice(success);
                true
            }
            Err(error) => {
                self.notice(format!("Export failed: {error}"));
                false
            }
        }
    }

    /// ModOps XML for the current chain asset (no host insertion), built with
    /// the backend `append_new_prodchain_xml_part` against a scratch layout
    /// and validated with `crate::packaging::validate_export_modops`.
    pub fn current_modops_xml(&self) -> Result<String, String> {
        let name = self.form.text("$IMENUNAME");
        let cguid = self.cguid.clone();
        let slots = self.slots.clone();
        let icon_raw = self.context.icons.raw(&cguid).map(str::to_owned);
        let part = NewProdChainPart {
            id: &cguid,
            name: &name,
            icon_raw: icon_raw.as_deref(),
            insert_menu: None,
            position_id: "",
            fallback_position: self.options.fallback_position,
            insert_mode: self.options.insert_mode,
            slots: &slots,
        };
        staged_modops_xml(&self.context.layout, |layout, doc| {
            append_new_prodchain_xml_part(layout, doc, &part)
        })
        .map(|(xml, _)| xml)
    }

    /// Validate the current chain ModOps XML and write it to `path`
    /// (Save-As export outside the legacy custom mod store).
    pub fn save_modops_as(&mut self, path: &Path) -> Result<(), String> {
        let xml = match self.current_modops_xml() {
            Ok(xml) => xml,
            Err(error) => {
                self.notice(format!("Export failed: {error}"));
                return Err(error);
            }
        };
        let result = (|| -> Result<(), String> {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
            }
            fs::write(path, xml.as_bytes())
                .map_err(|error| format!("cannot write {}: {error}", path.display()))
        })();
        if let Err(error) = &result {
            self.notice(format!("Export failed: {error}"));
        }
        result
    }

    /// Native Save-As export (`crate::app::save_file_dialog`): choose the
    /// target XML file, validate and write the current chain ModOps. Returns
    /// the written path, or `None` when cancelled/failed.
    pub fn save_modops_with_dialog(&mut self) -> Option<PathBuf> {
        let name = self.form.text("$IMENUNAME");
        let file_name = format!("{} [{}].xml", self.cguid, sanitize_file_name(&name));
        let path = save_file_dialog(self.form.hwnd, &file_name)?;
        self.save_modops_as(&path).ok().map(|_| path)
    }

    /// `$BTINSERT` (76468–76493): unhook the previous host insertion, give a
    /// renamed chain a fresh GUID (76460–76467), validate and write/insert
    /// with the `OUTPUTTRIGGERS` fragment via `insert_new_prodchain`, close
    /// when the `_tAll` copy succeeded.
    pub fn insert_current(&mut self) -> bool {
        let sname = self.form.text("$IMENUNAME");
        let mut cguid = self.form.text("$BTMENUGUID");
        if cguid.is_empty() {
            cguid = self.cguid.clone();
        }
        let host = self.options.host_menu.trim().to_owned();
        let host_opt: Option<String> = if host.is_empty() || host == "0" {
            None
        } else {
            Some(host)
        };
        let aggregate = self
            .context
            .layout
            .custom_assets_path(CustomAssetKind::Chain);
        if let Some(host) = &host_opt {
            let _ = unhook_menu(&aggregate, &cguid, Some(host));
        }
        if sname != self.context.names.get(&cguid).unwrap_or("") {
            let oicon = self.context.icons.raw(&cguid).map(str::to_owned);
            let new_guid = self.context.next_guid();
            cguid = new_guid;
            set_ctrl_guid(&self.form, "$BTMENUGUID", &cguid);
            self.color_guid_button(&cguid);
            self.context.icons.insert(&cguid, oicon.unwrap_or_default());
        }
        self.context.names.insert(&cguid, &sname);
        self.cguid = cguid.clone();
        let slots = self.slots.clone();
        let position_id = self.options.host_item.clone();
        let fallback = self.options.fallback_position;
        let insert_mode = self.options.insert_mode;
        let icon_raw = self.context.icons.raw(&cguid).map(str::to_owned);
        let part = NewProdChainPart {
            id: &cguid,
            name: &sname,
            icon_raw: icon_raw.as_deref(),
            insert_menu: host_opt.as_deref(),
            position_id: &position_id,
            fallback_position: fallback,
            insert_mode,
            slots: &slots,
        };
        // `OUTPUTTRIGGERS($APPTEMP & "temp_trigger.xml", $ID, "")`
        // (76529–76530).
        let trigger_xml = match prodchain_trigger_fragment(&mut self.context, &cguid) {
            Ok(xml) => xml,
            Err(error) => {
                self.notice(format!("Insert failed: {error}"));
                return false;
            }
        };
        let lint = match validate_staged_modops(&self.context.layout, |layout, doc| {
            append_new_prodchain_xml_part(layout, doc, &part)?;
            merge_modops_fragment(doc, &trigger_xml)
        }) {
            Ok(notes) => notes,
            Err(error) => {
                self.notice(format!("Insert failed: {error}"));
                return false;
            }
        };
        let write = NewProdChainWrite {
            id: &cguid,
            name: &sname,
            insert_menu: host_opt.as_deref(),
            position_id: &position_id,
            fallback_position: fallback,
            insert_mode,
            slots: &slots,
            triggers_xml: Some(&trigger_xml),
        };
        match insert_new_prodchain(&self.context.layout, &write, &self.context.icons) {
            Ok(report) => {
                self.notes.extend(lint);
                let copied = report.t_all_written;
                self.last_write_report = Some(report);
                if copied {
                    self.outcome = NewProdChainOutcome::Inserted;
                    self.finished = true;
                    true
                } else {
                    self.notice("Insert failed: _tAll wrapper could not be written".to_owned());
                    false
                }
            }
            Err(error) => {
                self.notice(format!("Insert failed: {error}"));
                false
            }
        }
    }

    /// `$BTMENUDEL` (76385–76406): remove the selected custom chains from the
    /// aggregate + language files (`delete_custom_asset`), reload the list.
    pub fn delete_selected(&mut self) -> bool {
        let guids = selected_custom_guids(&self.form);
        if guids.is_empty() {
            return false;
        }
        for guid in &guids {
            let _ = delete_custom_asset(&self.context.layout, CustomAssetKind::Chain, guid);
        }
        self.has_changed = true;
        self.reload_custom_mods();
        self.refresh_action_buttons();
        true
    }

    /// `$BTMENUUNHOOK` (76418–76432): run the `UNHOOKMENU` loop (75597–75656)
    /// over the selected custom chains.  For each selected chain the host-menu
    /// GUIDs come from the aggregate insertion ModOps; the F09 `QUICKCHOICE`
    /// picker ([`UNHOOK_CHOICE_TITLE0`], 9999/checked rows) lets the user
    /// choose which host menus to remove it from, and each checked GUID calls
    /// `unhook_menu(..., Some(menu_guid))`.  Chains that are not inserted queue
    /// "This submenu is currently not in use".  When something was removed the
    /// production-chain list is reloaded (fixed defect: the legacy called
    /// `NEWMENU_GETMODS`), `has_changed` is set and "Production chain unhooked
    /// from menus." is queued.  Returns `true` when an insertion was removed
    /// synchronously (a real `QUICKCHOICE` dialog stays open and returns
    /// `false` until it closes).
    pub fn unhook_selected(&mut self) -> bool {
        if self.choice.is_some() || !self.unhook_queue.is_empty() {
            return false;
        }
        let guids = selected_custom_guids(&self.form);
        if guids.is_empty() {
            return false;
        }
        let aggregate = self
            .context
            .layout
            .custom_assets_path(CustomAssetKind::Chain);
        // Handler guard 75930 / 76420: `_XMLFILEOPEN($FNAME) <> -1`.
        if !aggregate.is_file() {
            return false;
        }
        self.unhook_queue = guids.into_iter().collect();
        self.unhook_removed = 0;
        self.process_unhook_queue();
        let removed = self.unhook_removed;
        self.finish_unhook();
        removed > 0
    }

    /// Apply one `QUICKCHOICE` result (`|`-joined checked menu GUIDs) to the
    /// aggregate (`UNHOOKMENU` 75613–75630): each selected host menu removes
    /// the insertion ModOp(s) of `mod_guid` via the backend host-scoped
    /// `unhook_menu`.
    fn apply_unhook_result(&mut self, mod_guid: &str, result: Option<&str>) {
        let Some(result) = result else {
            return;
        };
        if result.is_empty() {
            return;
        }
        let aggregate = self
            .context
            .layout
            .custom_assets_path(CustomAssetKind::Chain);
        for menu_guid in result.split('|') {
            let menu_guid = menu_guid.trim();
            if menu_guid.is_empty() {
                continue;
            }
            if let Ok(report) = unhook_menu(&aggregate, mod_guid, Some(menu_guid)) {
                self.unhook_removed += report.removed;
            }
        }
    }

    /// Advance the `$BTMENUUNHOOK` loop: for each queued custom chain either
    /// queue "This submenu is currently not in use" (`UNHOOKMENU`
    /// 75652–75654) or open the host-menu `QUICKCHOICE` picker.  A queued test
    /// seam result is consumed without opening the dialog; a real dialog stops
    /// the loop until it finishes.
    fn process_unhook_queue(&mut self) {
        let aggregate = self
            .context
            .layout
            .custom_assets_path(CustomAssetKind::Chain);
        while self.choice.is_none() {
            let Some(mod_guid) = self.unhook_queue.pop_front() else {
                break;
            };
            let hosts = host_menu_guids_for_mod(&aggregate, &mod_guid);
            if hosts.is_empty() {
                let text = translate(self.lang, "This submenu is currently not in use");
                self.notice(text);
                continue;
            }
            if let Some(result) = self.choice_seam.pop_front() {
                self.apply_unhook_result(&mod_guid, result.as_deref());
                continue;
            }
            match open_unhook_choice(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &mut self.choice_texts,
                &hosts,
            ) {
                Ok(choice) => {
                    self.form.enable(false);
                    self.choice = Some(choice);
                    self.choice_mod = Some(mod_guid);
                }
                Err(error) => {
                    self.notice(format!("Could not open the menu selection dialog: {error}"));
                }
            }
        }
    }

    /// End of `$BTMENUUNHOOK` (76426–76430): once the queue and any nested
    /// picker are done, reload the list and queue the source notice when
    /// something was removed.
    fn finish_unhook(&mut self) {
        if self.choice.is_some() || !self.unhook_queue.is_empty() {
            return;
        }
        let removed = std::mem::take(&mut self.unhook_removed);
        if removed > 0 {
            self.reload_custom_mods();
            self.refresh_action_buttons();
            self.has_changed = true;
            let text = translate(self.lang, "Production chain unhooked from menus.");
            self.notice(text);
        }
    }

    /// Route events to the nested `QUICKCHOICE` dialog until it finishes,
    /// then apply the checked menu GUIDs and continue the queued unhook loop.
    fn handle_choice_event(&mut self, event: UiEvent) {
        let main_close = matches!(
            event,
            UiEvent::Close { window } if window == self.form.hwnd as isize
        );
        let Some(choice) = self.choice.as_mut() else {
            return;
        };
        let finished = choice.handle_event(event);
        if !finished && !main_close {
            return;
        }
        let choice = self.choice.take().expect("choice present");
        let accepted = choice.accepted && !main_close;
        let result = choice.result.clone();
        drop(choice);
        self.form.enable(true);
        self.form.foreground();
        let mod_guid = self.choice_mod.take();
        if main_close {
            self.unhook_queue.clear();
            self.unhook_removed = 0;
            self.finish_closed();
            return;
        }
        if accepted && let Some(mod_guid) = mod_guid {
            self.apply_unhook_result(&mod_guid, result.as_deref());
        }
        self.process_unhook_queue();
        self.finish_unhook();
    }

    fn request_kill_all(&mut self) {
        let text = translate(self.lang, "Really delete ALL custom production chains?");
        let options = YesNoOptions {
            text: &text,
            ..YesNoOptions::default()
        };
        match YesNo::open(self.form.hwnd, self.lang, &self.resources, &options) {
            Ok(dialog) => {
                self.form.enable(false);
                self.yesno = Some((dialog, YesNoAction::KillAll));
            }
            Err(error) => self.notice(format!("Could not open the confirmation dialog: {error}")),
        }
    }

    fn kill_all_confirmed(&mut self) {
        let _ = remove_all_custom_assets(&self.context.layout, CustomAssetKind::Chain);
        self.reload_custom_mods();
        self.refresh_action_buttons();
        self.has_changed = true;
        self.outcome = NewProdChainOutcome::Killed;
        self.finished = true;
    }

    fn finish_yesno(&mut self, action: YesNoAction, result: YesNoResult) {
        match action {
            YesNoAction::KillAll => {
                if result.is_yes() {
                    self.kill_all_confirmed();
                }
            }
        }
    }

    fn finish_closed(&mut self) {
        self.outcome = NewProdChainOutcome::Closed;
        self.finished = true;
    }

    fn handle_prompt_event(&mut self, event: UiEvent) {
        let Some((prompt, _)) = self.prompt.as_mut() else {
            return;
        };
        prompt.handle_event(event);
        if prompt.done {
            let (prompt, action) = self.prompt.take().expect("prompt present");
            self.form.enable(true);
            self.form.foreground();
            let value = prompt.accepted.then_some(prompt.value);
            self.finish_prompt(action, value);
        }
    }

    fn handle_yesno_event(&mut self, event: UiEvent) {
        let Some((dialog, _)) = self.yesno.as_mut() else {
            return;
        };
        dialog.handle_event(event);
        if dialog.done {
            let (dialog, action) = self.yesno.take().expect("yesno present");
            self.form.enable(true);
            self.form.foreground();
            self.finish_yesno(action, dialog.result);
        }
    }

    fn handle_command(&mut self, var: &str) {
        match var {
            "$IMENUNAME" => {
                let default = self.form.text("$IMENUNAME");
                self.open_prompt("Menu Name", &default, PromptAction::Rename);
            }
            "$BTMENUGUID" => self.handle_guid_button_click(),
            "$BTSAVE" => {
                self.save_to_custom();
            }
            "$BTCLOSE" => self.finish_closed(),
            "$BTMENUDEL" => {
                self.delete_selected();
            }
            "$BTMENUUNHOOK" => {
                self.unhook_selected();
            }
            "$BTMENUSAVE" => {
                let default = format!("{} ProdChain", self.form.text("$IMENUNAME"));
                let message = translate(self.lang, "Mod name");
                self.open_prompt(&message, &default, PromptAction::ExportMod);
            }
            "$BTMENUKILL" => self.request_kill_all(),
            "$BTMENUICON" => {
                self.file_request = Some(FileRequest::Icon);
            }
            "$BTINSERT" => {
                self.insert_current();
            }
            _ => {
                if let Some((tier, index)) = tier_from_var(var) {
                    self.click_tier(tier, index, ctrl_down(), false);
                }
            }
        }
    }

    /// Copy a chosen PNG into the modgraphics icon folder, update
    /// `$ODICTICONS`, repaint `$BTMENUICON` (76432–76444 result path).
    pub fn choose_icon_from(&mut self, source: &Path) -> bool {
        let Some(file_name) = source.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        let dest_dir = self
            .context
            .modgraphics_dir
            .join("data")
            .join("modgraphics")
            .join("icons");
        if fs::create_dir_all(&dest_dir).is_err() {
            return false;
        }
        let dest = dest_dir.join(file_name);
        if source != dest.as_path() && fs::copy(source, &dest).is_err() {
            return false;
        }
        if !dest.is_file() {
            return false;
        }
        let raw = dest.to_string_lossy().into_owned();
        let cguid = self.cguid.clone();
        self.context.icons.insert(&cguid, raw);
        self.paint_icon_button(&cguid);
        set_ctrl_guid(&self.form, "$BTMENUICON", &cguid);
        true
    }

    /// Apply the result of the native Open dialog (`None` = cancelled).
    pub fn apply_icon_file_dialog(&mut self, path: Option<&Path>) -> bool {
        path.is_some_and(|path| self.choose_icon_from(path))
    }

    /// Feed one native event. Returns `true` once the dialog finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        if self.prompt.is_some() {
            self.handle_prompt_event(event);
            return self.finished;
        }
        if self.yesno.is_some() {
            self.handle_yesno_event(event);
            return self.finished;
        }
        if self.choice.is_some() {
            self.handle_choice_event(event);
            return self.finished;
        }
        match event {
            UiEvent::Close { window } if window == hwnd => self.finish_closed(),
            UiEvent::Destroyed { window } if window == hwnd => {
                self.finished = true;
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE_U => self.finish_closed(),
            UiEvent::Command { window, id, code } if window == hwnd && code == BN_CLICKED => {
                if let Some(var) = self.form.var_by_control_id(id).map(str::to_owned) {
                    self.handle_command(&var);
                }
            }
            UiEvent::ContextMenu { window, target } if window == hwnd => {
                if let Some((tier, index)) = self.tile_slot_for_hwnd(target as HWND) {
                    self.click_tier(tier, index, false, true);
                }
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if let Some(var) = self.form.var_by_control_id(id)
                    && var == "$LNEWMENUS"
                {
                    let code = code as i32;
                    if code == NM_DBLCLK {
                        self.refresh_action_buttons();
                        self.load_selected_custom_menu();
                    } else if matches!(code, NM_CLICK | NM_RCLICK | LVN_ITEMCHANGED) {
                        self.refresh_action_buttons();
                    }
                }
            }
            _ => {}
        }
        self.finished
    }

    /// Blocking modal loop; returns the outcome.
    pub fn run(self) -> NewProdChainOutcome {
        run_modal_dialog(self)
    }
}

impl BlockingDialog for NewProdChainDialog {
    type Output = NewProdChainOutcome;

    fn dlg_form(&self) -> &NativeForm {
        &self.form
    }

    fn dlg_parent(&self) -> Option<HWND> {
        self.parent
    }

    fn dlg_is_finished(&self) -> bool {
        self.finished
    }

    fn dlg_handle_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn dlg_outcome(&mut self) -> Self::Output {
        self.outcome
    }

    fn dlg_intercept_keys(&self) -> &'static [u32] {
        if self.prompt.is_some() || self.choice.is_some() {
            &KEYS_PROMPT
        } else if self.yesno.is_some() {
            &KEYS_YESNO
        } else {
            &KEYS_ESC
        }
    }

    fn dlg_take_notice(&mut self) -> Option<String> {
        self.take_notice()
    }

    fn dlg_poll_pending(&mut self) {
        if self.take_file_request() {
            let initial = icon_dialog_initial_dir(&self.context.modgraphics_dir);
            let initial = initial.is_dir().then_some(initial);
            let path = open_png_dialog(self.form.hwnd, initial.as_deref());
            self.apply_icon_file_dialog(path.as_deref());
        }
    }
}

/// Blocking `CREATENEWPRODCHAIN` (76111–76494): opens the F59 dialog owned by
/// `options.parent`, runs the modal loop and returns the outcome.
pub fn create_new_prod_chain(
    resources: &Resources,
    lang: Lang,
    context: BuildMenuContext,
    options: NewProdChainOptions,
) -> NewProdChainOutcome {
    match NewProdChainDialog::open_internal(resources, lang, context, options, false) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: CREATENEWPRODCHAIN could not be created: {error}");
            NewProdChainOutcome::Closed
        }
    }
}

fn tier_var(tier: usize, index: usize) -> String {
    format!("$TIER{tier}[{index}]")
}

fn tier_from_var(var: &str) -> Option<(usize, usize)> {
    let rest = var.strip_prefix("$TIER")?;
    let (tier, index) = rest.split_once('[')?;
    let index = index.strip_suffix(']')?;
    let tier: usize = tier.parse().ok()?;
    let index: usize = index.parse().ok()?;
    (tier <= 3 && (1..=8).contains(&index)).then_some((tier, index))
}

fn tier_for_hwnd(form: &NativeForm, hwnd: HWND) -> Option<(usize, usize)> {
    for tier in 0..=3 {
        for index in 1..=8 {
            if form.hwnd_by_var(&tier_var(tier, index)) == Some(hwnd) {
                return Some((tier, index));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_tips_register_real_tool_windows() {
        let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let class = wide("STATIC");
        let owner = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                200,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            )
        };
        assert!(!owner.is_null(), "owner window created");
        let control = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0x4000_0000, // WS_CHILD
                0,
                0,
                50,
                20,
                owner,
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            )
        };
        assert!(!control.is_null(), "control window created");
        let mut tips = DynamicTips::new(owner);
        assert!(!tips.hwnd.is_null(), "tooltips_class32 created");
        tips.set_tip(control, "Probe tooltip");
        let count = unsafe {
            SendMessageW(
                tips.hwnd,
                windows_sys::Win32::UI::Controls::TTM_GETTOOLCOUNT,
                0,
                0,
            )
        };
        assert_eq!(
            count, 1,
            "TTM_ADDTOOLW registered the tool with cbSize = offset_of!(lpReserved)"
        );
        // Updating an existing tool keeps one entry and stores the new text.
        tips.set_tip(control, "Updated tooltip");
        let count = unsafe {
            SendMessageW(
                tips.hwnd,
                windows_sys::Win32::UI::Controls::TTM_GETTOOLCOUNT,
                0,
                0,
            )
        };
        assert_eq!(count, 1);
        assert_eq!(tips.tip_text(control), Some("Updated tooltip"));
        drop(tips);
        unsafe {
            DestroyWindow(owner);
        }
    }
}

// <<APPEND>>
