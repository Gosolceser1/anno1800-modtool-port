# ModTool 5.5 native GUI — 63-form coverage

## Wave 7 update (2026-12-29 ~17:45; live tree sampled 17:50–17:58 -06:00)

Update block replacing the earlier Wave 6/6c top block (that detail is preserved in
`evidence/wave6-evidence.md` and `PORTING_REPORT.md` §13). The 03:20 snapshot paragraph, the
complete F01–F63 table (rows marked **Wave 7** were refreshed) and the summary statistics below
are preserved as written; this block supersedes their stale counts/cells where noted (e.g. F53
single-input subset, F49 plain-text only, F58/F59/F63 `buildmenu_ui` 21, F42/F47 icons not
painted, F14 overlays/wrapper cleanup, F24/F31/F32/F33/F36/F37 notice lists, lib 71, 134
notices). **Final Wave 7 close-out (fmt / full GUI suite / workspace tests / clippy / release
build / release-native reports / `verification.txt` / `distribution-integrity.txt`) is
PENDING**; the last complete close-out is 03:50 (422 GUI tests, release build 03:49). Companion
documents: `docs/PORT_GOAL.md` (~17:55 snapshot), `docs/AGENT_ROSTER.md` (~17:55),
`evidence/wave6-evidence.md` ("Wave 7 update"), `PORTING_REPORT.md` §14, `PORT_MATRIX.md`
§1/§3/§4, `_research/ORIGINAL_APP_WORKFLOW.md` (original live trace, 17:35).

**Post-snapshot note (observed 18:15–18:25 via `docs/AGENT_ROSTER.md` ~18:15; outside the snapshot counts above):** after this snapshot agents reported completed: F54 prompt/result picker (`search_ui` 12 tests), QuickLoad Create List + pure WMDRAW renderer (`quickload` 10, `worldmap` 17), BuildMenu QUICKLOAD pickers (`buildmenu_ui` 31), startup CLEANUP/crash recovery/Temp seeds (`startup` 12, `quicksave` 19, `quicksave_form` 4), per-GUID blended icons in Mod Manager/GUID Manager (`modman_ui` 10, `guid_ui` 5), real `DESATURATEGUI` painting (`overlay_ui` 14), cache lookup casing + build-menu copy (`translation` 21, `buildmenu` 41 backend tests). Running at ~18:15: 5-editor Wave 7b (still), WorldMap/Research follow-ups, QuickLoad F11 1,140×640 fidelity pass, GIF decoder + TitlesSplash `wheel.gif`, F44 maintenance actions, startup tail, BuildMenu remaining gaps, Anno Mod Loader 2026 compatibility, docs agents. **Final Wave 7 close-out is still pending**; see `docs/AGENT_ROSTER.md` for the live list.

### Coverage and new non-form modules

- **Coverage unchanged: 63/63 forms covered** — 9 native editors, 46 native
  dialogs/tools/overlays/splashes, 4 native helpers (F26, F34, F49, F53), 4 documented non-app
  UDF examples (F01–F04); 0 placeholder/table-only forms. 50-form table unchanged: **1,510
  controls, 5 native `Kind::Group`, 147 skipped (145 ListViewItem + 1 GIF + 1 Obj), 6 menus /
  44 items, inventory_total 1,707** (`form_data_extra.rs` 1,015,243 B at 03:38:28 after the
  03:38 `cargo fmt` pass, SHA-256 `6A901D20…F39973`; pre-format idempotency snapshot 03:08:
  1,018,993 B, SHA-256 `5980F658…BDB4E9`; `form_tables_extra` 7 verifies counts).
- **New non-form native modules (Wave 6/7, live sizes 17:50–17:58):**
  - `startup.rs` (122,330 B, 17:49:20): `plan_startup`/`run_startup` (`_STARTUP` 42903–43082,
    `INILOAD` prologue/tail, `INISAVE`, `welcome_due`, `CACHEINTACT`), in-process
    `extract_rda_sources` (`RDAEXTRACTFILE` + DDSTOPNG via `modtool_formats::dds`),
    `run_legacy_split` + `_tAll/_done` (`MAKEASSETS`), `CacheBuilder::build_full`/
    `CacheMode::CollectionOnly` + `BuildLog` replay, `TitlesSplash`/`WaitSplash`/`ProgressOverlay`
    (F05/F12/F38/F39), `app_running`, `StartupOutcome::cleanup_report`; `tests/startup.rs`
    **8 integration + 2 unit** at snapshot (live tree 12 + 2 at 17:51: CLEANUP/crash-recovery
    purge/Temp seeds in progress). `app.rs::run` → `startup::run_startup` wiring in progress
    (`startup::` 3 refs + `run_startup` call, `startup_due`, `--skip-startup`); honest gaps:
    synchronous phase replay (no helper processes), no game-dir writes, `no_welcome` written by
    caller.
  - `model_viewer.rs` (54,592 B): in-process replacement for `ModelView.exe` — `ModelViewer`
    (`MODELVIEWER` 76610–76643), `ModelChooser`/`choose_model` (`GETMODEL` 72576–72581,
    `_lModels*`), `ModelViewerOptions::{for_model_guid, for_file}`, `model_viewer_button_image`;
    **6 tests** (`model_viewer`); 2D preview only (no 3D `.cfg`/`.fc`/`.rdm` geometry/camera),
    sidecar `model.txt`/`model.ok` writes dropped.
  - `picker_support.rs` (17,369 B): `list_cache_entries_in`/`list_cache_entries`,
    `filter_folders`, `list_filter_entries`, `apply_texts`, `quick_options`,
    `pick_entries`/`pick_from_filter`/`pick_guids`, `read_id_cache`/`pick_from_id_cache`,
    `pick_object_percent`/`pick_object_replace`; CP1252/UTF-16 `xml.list` decode fix (shipped
    `_lPopulation` 13 entries incl. `114330 [Älteste].xml`); **6 tests** (`picker_support`).
  - `catalog_query.rs` (14,777 B): in-process WatchDog replacements — `show_producer`
    (`SHOWPRODUCER` 43794–43802), `show_consumers` (`SHOWCOSUMENTS` 43803–43807),
    `assets_with_descendant_path`/`assets_with_descendant_value`, `find_related_items`/
    `RelatedItemsReport`/`related_item_filename` (`SHOWRELATEDITEMS`/`$BTSHOWMYITEMS`); **3 tests**
    (`catalog_query`); wired in Product/Farm/Factory/Item/Public (`catalog_query::` 4/6/3/3 refs).
  - `trigger_ui.rs` (60,922 B): trigger target pickers (`pick_trigger_target`,
    `trigger_target_filter`/`entries`/`label`, `trigger_output::{TriggerTargetKind,
    trigger_target_vars}`, `participant_quick_update`) + trigger chooser/import helpers;
    **8 tests** (`trigger_ui`).
  - `html_ui.rs` (58,393 B): shared native F49 help panel `open_info_box`/`show_info_box`/
    `dispatch_info_box`/`close_info_box`, adopted in 9 tool suites (`modman_ui`, `createmod_ui`,
    `emergency_ui`, `collectguids_ui`, `settings_ui`, `fertility_ui`, `ignore_ui`, `guid_ui`)
    + editors' `INFOBOX`; **`html_ui` 9 (+ lib 5) + 9 suites / 69 tests**; **styled HTML view in
    progress** (headings/tables/images/links/anchors/scroll).
  - `overlay_ui.rs` (73,641 B, 17:47): real `DESATURATEGUI_ON/OFF` painting (parent capture,
    colour-matrix desaturation, layered overlay, pure `desaturate_rgba` seam) **in progress**;
    `overlay_ui` 11 snapshot (live tree 14).
  - `quicksave.rs` (123,498 B, 17:49) + `quicksave_form.rs`: NativeForm `DEFSAVE`/`DEFLOAD`
    adapter (`capture_quick_controls`/`capture_quick_state`/`apply_quick_state`/
    `save_form_quick`/`load_form_quick`/`ApplyQuickReport`), `cleanup_editor_files` (`CLEANUP`);
    `quicksave` 16 snapshot (live 19) + `quicksave_form` 4; CLEANUP/crash/seeds in progress.
  - `search_ui.rs` (130,820 B, 17:31): F54; 7 (+ lib 6) snapshot (live tree 12); Wave 7b
    Docklands F8; save-preset prompt via full `get_user_value` + QuickLoad result picker in
    progress.
  - `createmod_ui.rs` (106,415 B, 17:31; **19 tests**): `SHOWINFOMSG` overlays, help panel
    routing, `ASKOVERWRITE` `MODDELETE` wrapper cleanup on replacement in sandbox, `$COL_SHADE`
    painted; still not referenced by editor menus/Save (`open_create_mod` 0 refs).
  - `icon_ui.rs` (100,093 B, 17:01; **15 tests**) + `modtool-features::icons` (**14 tests**):
    GENICONLIB F38 progress overlay (`generate_icon_library_with_progress`,
    `GenIconOptions`/`GenIconStage`/`GenIconLibraryOutcome`), `blend_icon_rgba`/
    `blend_icon_over_base_files` (`_GDIBLENDIMAGESGETBITMAP` over `icon_empty.bmp`); blended
    per-GUID ListView icons adoption in progres.
  - **`native.rs` additions (138,473 B, 17:26):** ListView per-row image lists/icons
    (`listview_enable_icons`/`listview_set_item_icon`/`listview_clear_item_icon(s)`/
    `listview_item_icon`/`listview_has_icons`/`listview_image_list_count` + raw RGBA
    `listview_add_item_icon_rgba`/`listview_set_item_icon_index`); path/DDS/RGBA image APIs
    `set_image_path` (BMP/PNG/JPEG/DDS via `icon_ui::decode_image`), `set_image_rgba`/
    `set_image_rgba_on`; dynamic HBITMAP tracking `inspect::dynamic_image_count`,
    `image_bitmap_handle`, `image_pixel`; test-only `offscreen_ui_enabled`/
    `MODTOOL_OFFSCREEN_UI=1` (forms at (-32000,-32000), `SW_SHOWNOACTIVATE`, visibility/layout
    unchanged, default off); tooltip 64-byte `cbSize` fix (`offset_of!(lpReserved)`).
    Tests: `native_listview_icons` 4, `native_listview_icon_images` 3, `native_image_path` 2.
  - `model_viewer.rs`, `picker_support.rs`, `catalog_query.rs`, `trigger_ui.rs`, `startup.rs`
    are all referenced by editors (see wiring snapshot below); `PICKER_WIRING_PLAN.md` maps the
    notice→helper flows (header lags: says 5/2 tests vs live 6/3).

### Test counts (snapshot ~17:45; live tree 17:51–17:58 is a moving target)

- **GUI lib: 80 passed** at last snapshot (86 `#[test]` functions in `src/` live at 17:58;
  moving as agents add unit tests, e.g. `startup.rs` 2, `model_viewer.rs` 2, `app.rs` 6).
- **Wave 6/7 snapshot target counts (agent-reported/verified; passed):** `quickload` 9
  (7→9; live 10), `itempreview_ui` 5, `effectlist_ui` 10 (live 11), `dialogs` 19, `menu_ui` 16,
  `buildmenu_ui` 25 (live 31 with Wave 7b pickers in progress), `icon_ui` 15 + `icons` 14,
  `createmod_ui` 19, `quicksave_form` 4 (with `quicksave` 16 snapshot / live 19), `finder_ui` 9,
  `split_ui` 7, `clonefarmfield_ui` 6, `iteminfo_ui` 5, `native_image_path` 2,
  `native_listview_icons` 4, `native_listview_icon_images` 3, `html_ui` 9 + 9 tool suites = 69
  tests, `model_viewer` 6, `startup` 8 + 2 units (live 12 + 2), `trigger_ui` 8,
  `picker_support` 6, `catalog_query` 3, `docklands_app` 6 + `docklands_window` 3,
  `worldmap_app` 6 (live 7) + `worldmap_window` 1, `research_app` 6 + `research_window` 2
  (**Wave 7b = 24 tests**), `modman_ui` 7 (live 10), `guid_ui` 3 (live 5), `overlay_ui` 11
  (live 14), `search_ui` 7 (+ lib 6; live 12), `settings_ui` 14→15 live, `ignore_ui` 3→4 live,
  `fertility_ui` 3→4 live, `collectguids_ui` 6→7 live.
- **Wave 7a editor suites (5 main editors, agent-reported green; clippy
  `--all-targets -D warnings` clean):** `parity` 6, `native_window` 3, `product_model` 7,
  `guid_alloc` 2, `building_model` 5, `building_parity` 3, `building_window` 4, `item_app` 3,
  `item_window` 3, `vehicle_app` 5, `vehicle_window` 3, `public_app` 3, `public_window` 1
  (**12 targets / 46 tests** + lib 80).
- **Backends (snapshot):** `modtool-features` lib 15 + integration 414 across 15 test files +
  1 doctest = 430 (with `settings` 51; `settings` is 54 live after first-run contract parity
  tests → 433): `buildmenu` 38, `costs` 10, `docklands` 40, `editors` 43, `editors_objects` 30,
  `export` 44, `guid_manager` 13, `history` 10, `icons` 14, `modmanager` 16, `research` 19,
  `settings` 51→54, `translation` 20, `triggers` 49, `worldmap` 17. `modtool-mods` 85;
  `modtool-gameindex` 22 passed / 2 ignored; `modtool-cli` 29 tests / 18 `features`
  subcommands; `modtool-anno` `create_cache` 19 pass / 1 ignored.
- **Live moving-tree sample (17:51–17:58, NOT re-run; agents mid-edit):** 65 integration
  targets / 468 `#[test]` functions; `buildmenu_ui` 31, `modman_ui` 10, `guid_ui` 5,
  `overlay_ui` 14, `quickload` 10, `search_ui` 12, `quicksave` 19, `startup` 12,
  `worldmap_app` 7, `research_app` 6, `icon_ui` 15, `createmod_ui` 19, `settings_ui` 15,
  `ignore_ui` 4, `fertility_ui` 4, `collectguids_ui` 7. In-progress agent results are not
  claimed. **Final full-suite totals pending close-out**; last recorded full run 03:50:
  **422 passed, 0 failed** (lib 72 + 57 targets / 347 tests + 3 doctests).

### Editor wiring and `not_ported(` snapshot (17:46–17:58, moving target)

- **Wave 7a — DONE (5 main editors: Product, Farm, Factory, Item, Vehicle, Public):** pickers
  via shared `PickerSeam` + `picker_support`, trigger targets via `trigger_ui`, in-process
  `ModelViewer`, GENICONLIB, `catalog_query` producer/consumer/related items,
  GETOBJECTREPLACE/GETOBJECTPERCENT, sound/effect/ship/expedition/chooser arms; editor suites
  green (12 targets / 46 tests + lib 80), clippy clean. Notices fell from 134 call sites
  (~03:20) to 24 pattern matches at 17:46–17:58.
- **Wave 7b — DONE for Docklands / World Map / Research (24 tests):** Docklands F8 XML search
  via `search_ui::filter_xml` + sandbox presets, help via `html_ui::HtmlPanel`, GENICONLIB,
  `IMPORTOBJECT` via `quickload::pick_import_object` (4 refs; honest notice without a retail
  catalog loader), `$DEFTOOLS` no-op (no F51 control/menu); Research `picker_support` (5 refs)/
  `trigger_ui` (7), `$BTFINDER` via `finder_ui::global_finder` merged catalog, `$BTFINDERCUR`
  no-op per source, sandbox mirroring of `_lPopulation`/`_pProducts*`/target lists into
  `<work_root>/EditorFiles`, CP1252 `xml.list` fixed, `html_ui` help, GENICONLIB; World Map
  `history_ui`, search, `html_ui` `#trelawney`, import picker (4), GENICONLIB with F38 overlay,
  **WMDRAW route/selection painting ported** (`res/WorldMap.jpg` decoded via
  `icon_ui::decode_image`, `worldmap_route_points` + `draw_worldmap_routes`,
  `set_image_rgba("$WMPIC", …)`; every `WMDRAW(...,1)` site redraws; Ctrl+drag still not
  wired). Notices: Research 0, Docklands 0, World Map 3 allowed call sites.
- **Wave 7b — IN PROGRESS for the 5 main editors (L22):** `IMPORTOBJECT` via
  `quickload::pick_import_object[_preview]` (refs at 17:52: Product 5, Farm/Factory 1, Item 1,
  Vehicle 1, Public 1, Docklands 4, Research 3, World Map 4), `$BTPEEK` via
  `effectlist_ui::peek_list_rows` (Farm/Factory 1, Item 1, Public 1), `app::run` startup wiring
  (`startup::` 3 refs + `run_startup` in `app.rs`; welcome; `--skip-startup`), cross-editor
  GUID handoff (`request_load_guid` + template→editor mapping), reset-to-last-GUID,
  `DEFSAVE`/`DEFLOAD` call sites (`quicksave::` refs: Product 20, Farm/Factory/Item/Vehicle/
  Public 7 each), exit settings (`prepare_exit`/`clear_app_running`), Product `ASKOVERWRITE`
  `_aw` bug fix. Live refs also show `itempreview_ui::` in Item (3), `clonefarmfield_ui::` in
  Farm/Factory (3), `model_viewer::` in Product/Farm-Factory/Vehicle (2) and Public (1),
  `catalog_query::` in Product 4/Farm-Factory 6/Item 3/Public 3, `html_ui::` 1–2 per editor,
  `finder_ui::` 3 in 6 editors + Research. Not yet wired: `open_create_mod`/`createmod_ui::`
  (0 refs in editors), `HISTADDTHIS` recording, trigger refs in Docklands/World Map.
- **`not_ported(` snapshot — `Select-String not_ported(` at 2026-12-29 17:50:12, re-checked
  17:58: 24 total = 19 call sites + 5 helper definitions** (exact remaining strings are listed
  in `PORT_MATRIX.md` §3.1; allowed honest notices: 3 World Map call sites):

  | Editor source (mtime) | `not_ported(` matches | `.not_ported(` call sites | Remaining strings (short) |
  |---|---:|---:|---|
  | `app.rs` (17:46:29) | 3 | 2 | `Warehouse icon grid (UPDATEWAREHOUSE icon cache)`; `Import dialog (QUICKLOAD: {error})` |
  | `building_app.rs` (17:47:14) | 6 | 5 | `Production-chain double-slot editor (PC_CHOOSE_DOUBLE)`; `Production-chain tier editing (CREATETIERS)`; `Build menu editing (CHECKBUILDMENU/SETBUILDMENUENTRIES)`; `Build menu entry buttons (UPDATEMENUPREVIEW)`; `Region conversion (CONVERTREGION)` |
  | `item_app.rs` (17:41:30) | 3 | 2 | `Resident booster analysis (ITEMHANDLECALC refresh)`; `Resident demand information (QUICKCHOICE)` |
  | `vehicle_app.rs` (17:42:39) | 8 | 7 | `Shipyard selection editor (LOADSHIPYARDS/SAVESHIPYARDS)`; `Shipyard selection editor (LISTSHIPYARDMODS/XMLSAVESHIPYARDS)` ×2; `Skin search (WatchDog skin list + QUICKLOAD)`; `Skin cloning (GETUSERVALUES + MODCLONE)`; `Global trade-route load/save (LOADTRADEROUTE/SAVETRADEROUTE + CREATEMOD)`; `Session editor / start options (WORLDMAPPER/CREATEGLOBALGUI)` |
  | `public_app.rs` (17:44:37) | 0 | 0 | — |
  | `docklands_app.rs` (16:49:15) | 0 | 0 | — |
  | `research_app.rs` (17:57:26 live) | 0 | 0 | — |
  | `worldmap_app.rs` (17:43:04) | 4 | 3 | **allowed:** `Saving a session set (.7z, ZIPPACK)`; `Add Enbesan session (disabled in source)`; `Loading a session set (.7z, ZIPUNPACK)` |

  Each non-zero file also has one `fn not_ported` helper definition (`app.rs:3262`,
  `building_app.rs:3025`, `item_app.rs:4150`, `vehicle_app.rs:2639`, `worldmap_app.rs:2767`).

### Per-form gap updates (rows refreshed below are marked "Wave 7")

- **F05/F12/F13/F38/F39/F45 (`overlay_ui`/`infomsg_ui`/`startup`):** `startup.rs` drives the
  title splash/waits/progress phases (observed phase labels) and is wired into `app::run` in
  progress; `split_ui` and GENICONLIB now render F38 `ProgressOverlay`; `clonefarmfield_ui`/
  `createmod_ui` show F17 info overlays; real `DESATURATEGUI_ON/OFF` painting in progress
  (overlay_ui 11 snapshot / 14 live). Still: `wheel.gif` skipped, F45 fill animation not drawn,
  `CURSORWAIT` not modelled, F13 language-switch path not wired, live progress is phase-replayed.
- **F06/F26 (`icon_ui` 15) + F30 (`iteminfo_ui` 5):** GENICONLIB F38 progress overlay, blend
  helpers in `icons.rs` (14); F30 custom per-GUID icon composited over rarity backdrop at 48×48
  via `set_image_rgba` (`icon_painted`/`painted_icon_path`/`icon_error`), CatmullRom resize;
  TGA/GIF not decoded, stock `GetOpenFileNameW`, region line omitted in F30.
- **F07/F08/F09/F15/F18/F19/F20/F21/F22/F23/F62 (shared dialogs/pickers):** `dialogs` 19
  (+ lib 7) with full F53; `pickers` 13; F19/F20 wired via `picker_support::pick_object_percent`/
  `pick_object_replace` and Item callers wired (Wave 7a); F55/F41 `$BTPEEK`/picker seams use
  F07 `QUICKFROMDICT` (flattened list, no QuickLoad tabs); Vehicle skin clone (`GETUSERVALUES`
  + `MODCLONE`) remains an allowed notice; World Map uses a native prompt instead of full F62.
- **F10 (`itempreview_ui` 5 + `quickload` QuickPreview):** QuickPreview strip
  (`QUICKPREVIEW_INTERNAL`/`QUICKLABEL`, `QuickPreview` 360×640 owned by QuickLoad,
  `open_with_preview`, `pick_quickload_preview[_with]`, `pick_import_object_preview[_with]`)
  landed; Item editor preview refs (`itempreview_ui::` 3) wired in Wave 7b; GDI+ blend replaced
  by Rust RGBA blend/resize, fallback icon reported.
- **F11 (`quickload` 9 snapshot / 10 live):** F1–F6 category keys, F7/`$Q_TOGGLE_MODEL` →
  in-process `ModelViewer`, `$BTSEARCH` → `FILTERXML`, `$Q_BT_DELETE_SELECTED` → sandboxed
  `modmanager::mod_delete`, blocking `pick_quickload[_with]`/`pick_import_object[_with]`,
  QuickPreview strip all landed; `pick_import_object*` referenced by all 8 editors; remaining
  approximations: 780×640 43-spec dialog vs observed 1,140×640 tabbed browser, global search
  over Product family only, per-GUID icons, mod caches, `$G_PREFER_MODS` per-dialog, fallback
  icons; Create List (`$Q_BT_CREATE_LIST`) in progress.
- **F14 (`createmod_ui` 19):** overlays, help panel, overwrite `MODDELETE` cleanup, `$COL_SHADE`
  painted; legacy `modinfo.Json` not written; `AUTOINSTALL` needs configured `mods_dir`;
  dialog still not wired into editor menus/Save flows (`open_create_mod` 0 refs in editors).
- **F24/F31/F32/F33/F36/F37 (main editors):** Wave 7a wired pickers/trigger targets/model
  viewer/GENICONLIB/catalog queries; `<ModTool>` block + trigger fragments in exports; per-editor
  remaining notices: Product 2, Farm/Factory 5, Item 2, Vehicle 7, Public 0 (exact strings in
  the table above / `PORT_MATRIX.md` §3.1); Wave 7b in progress (import, peek, startup,
  GUID handoff, quick-save, ASKOVERWRITE fix); export still single validated XML (only
  Research packages via `package_mod`; F14 not wired); `HISTADDTHIS` recording pending.
- **F25 (`clonefarmfield_ui` 6):** `PICKUPMODS` via `modmanager::pickup_mods`, F17 `Success.`
  overlay, `Desaturation` guard, folder/tag/11 texts; wired into Farm editor
  (`clonefarmfield_ui::` 3 refs in `building_app.rs`); `$BTMODULE`/`$IMODULEGUID` update
  caller-side; error notices via `message_box`.
- **F28 (`history_ui` 6 + lib 4):** `$M_HIST_*` opens the panel in 6 editors + World Map;
  `$BTFINDERCUR` now opens `finder_ui::global_finder` (L8/Wave 7a); on-top/row colours;
  editors still do not record `HISTADDTHIS` entries.
- **F35 (`menu_ui` 16):** Wave 7b QuickLoad pickers (`$BTTIER0`, tier-1 `#_pProducts`,
  tier-2/3 `pc_choose_double` candidates + compatibility, `set_output_object`/`set_tier_object`,
  Temp `inputs.cache`/`outputs.cache` index) + native F49 help panel (`show_help_target`/
  `help_panel`, `dispatch_info_box`, missing-help notice, cleanup); no per-row icons; `$BTTBUILDMENU`
  in live hosts pending.
- **F40/F41/F42/F46/F47 (tool dialogs):** `modman_ui` 7 snapshot (live 10), `emergency_ui` 4
  (+ lib 3), `collectguids_ui` 6 snapshot (live 7), `guid_ui` 3 snapshot (live 5): native F49
  help panel adopted in all (part of 9 suites / 69 tests); modman/guid rows now paint file
  icons via native ListView image lists (L9), per-GUID blended icons in progress; legacy
  `pack.7z` honest notice; F41 pickers via quickload seam, `SHOWINFOMSG` stock message box;
  F46 dead/unreachable recreated, synchronous scan.
- **F48 (`effectlist_ui` 10):** standalone peek helpers `trace_guid_rows`/`peek_guids_choice`/
  `peek_list_rows`/`PEEK_TITLE_KEY`/`PEEK_LIST_TITLE_KEY` for Item/`CHECKINGREDIENTS` `$BTPEEK`
  and F48 delegation; `$BTPEEK` wiring in Item/Public/Farm/Factory in progress; caches not
  written (validated `package_mod`), region/rarity fallback "LIST" without catalog.
- **F49 (`html_ui` 9 + lib 5 + 9 suites/69 tests):** native F49 help panel replaces ActiveX/IE;
  shared `open_info_box`/`show_info_box`/`dispatch_info_box`/`close_info_box` adopted in 9 tool
  dialogs and editors' `INFOBOX` (`HtmlPanel`/`help_panel`/`open_help`); **styled HTML view in
  progress**; Website/SHOWVIDEO external URL commands only; German help fallback.
- **F50 (`split_ui` 7):** F38 `ProgressOverlay` for `$BTEXTRACTTEMPLATES`/`$BTCREATESPLITS`
  (exact phase labels, percentages 0/50/100 documented deviation, hooks, always closed) +
  native `HtmlPanel` help (`#splitter`), `dispatch_help`, missing-help notice, `set_language`
  closes panel; no external RDA unpacker (honest error).
- **F51/F52/F60 (Docklands/Research/WorldMap):** Wave 7b DONE (24 tests; 0/0/3 allowed
  notices); Docklands F8 XML search/help/GENICONLIB/import checks; Research finder/caches/help/
  pickers/triggers/GENICONLIB; WorldMap help/search/history/import picker/GENICONLIB + WMDRAW
  route painting; `docklands_app` 6 + window 3, `research_app` 6 + window 2, `worldmap_app` 6
  snapshot (7 live) + window 1; release reports 03:49. Remaining: Research overlays/colours/
  icons + cross-editor GUID handoff (in progress); World Map Ctrl+drag (pump lacks mouse-move/
  drag), 2 static flag slots + 1 expedition slot, per-row/label colours, dynamic menu enable/
  disable, reduced `GETSESSIONNAME`, F61 not wired, allowed 7z notices; Docklands 5.55 delta not
  re-baselined, import uses honest notice without retail catalog loader.
- **F53 (`dialogs.rs` full GETUSERVALUE; `dialogs` 19):** `GetUserValueOptions`/
  `GetUserValueResult::{Single, Multi}`/`get_user_value` — `$VALUES` multi-input, `$COMBO` dropdown
  on 2nd slot, `$CLEAN` only single, `$LASTUSERINPUT`, Esc/Enter, width clamp 272 deviation;
  `app.rs::build_prompt` remains a single-input subset for editor/tool seams; `search_ui`
  preset prompt uses the full F53 (in progress).
- **F54 (`search_ui` 7 + lib 6 snapshot / 12 live):** Docklands F8 wired (Wave 7b); WatchDog
  replaced by in-process DOM XPath subset; save-preset prompt via full `dialogs::get_user_value`
  (VALUES=2, COMBO commands, 71219) + default result picker via `QuickLoad` over sandbox
  `_gFilterObjects/xml.list` (46466–46484) in progress.
- **F55 (`finder_ui` 9):** wired in editors via L8/Wave 7a/7b (`$BTFINDER`/`$BTFINDERCUR`, 3
  refs each in 6 editors + Research); **original live trace: dead in original 5.5 (zero
  callers)** — kept as a bonus, not a required 1:1 replacement (verify it is not exposed as a
  1:1 menu item); `_tAll` absent → template lookups empty; QuickDict region column empty.
- **F56/F57 (`translator_ui` 5, `demand_ui` 11 + `product_demand` 15):** unchanged from 03:20
  plus Wave 7 fix of the `$VEHICLEGUI` poll bug; `$BTTRANS` wired in 5 editors; Ctrl+Shift+T
  pending; demand preview wired in Product; overlays/mouse-release wait omitted.
- **F58/F59/F63 (`buildmenu_ui` 25 snapshot / 31 live):** L11 `GuidAllocator`
  (`BuildMenuContext::next_guid()`, registered creator ranges, legacy `1400000000` unchanged
  when `None`), L17 F59 `OUTPUTTRIGGERS` (`AlwaysTrue` fragment via
  `triggers::render_trigger_fragment`, trigger GUID via `next_guid()`, stale ModOp cleanup/
  merge in backend; `triggers_xml = None` gone), F63 pager/markers/`500945` menu DB, F58 menu
  writes trigger-free per source; Wave 7b `$BTMENUADD`/`$BMLOAD` pickers in progress; per-row
  icons in F63 not painted; hold acceleration not timed; `$BTHELPGLOBAL` inert; `package_mod`/
  CREATEMOD not run; original compiled Tools menu omits Build Menu (dead in compiled original).
- **F61/F62:** unchanged; F61 dead-in-5.5 recreated (not referenced by World Map editor); F62
  partial prompt in World Map.
- **Original-app trace cross-check (`_research/ORIGINAL_APP_WORKFLOW.md`, 17:35):** cold first
  run from pristine copy (F16 → INI 923 B → splash → RDAExtract 33 → texconv → AssetSplit →
  CreateCache → Product Editor → `#welcome` → `no_welcome` 109 B), all 9 editors, 11 compiled
  tools, edit→clone→export→install `_beweis_getreide_aw`, exit; 63-form matrix: 33 opened live,
  1 partial (F45), 4 UDF N/A, 25 `No` rows (23 unreached + F55 dead + F63 compiled out);
  `docs/PORT_GOAL.md` (~18:14) lists 23 live forms not clicked (incl. dead-within-5.5 F30/F46
  and F17 status-only) + dead F55 + compiled-out F63, matching the matrix's 25 `No` rows;
  `ModTool_5.5/` PASS 1,566/1,566. P0/P1/P2 gaps mapped in `PORT_MATRIX.md` §4.2 and
  `PORTING_REPORT.md` §14.

### Historical sections below

- The paragraph starting `**Snapshot:** 2026-12-29 03:20 local` and the "Method" section that
  follows it are the preserved 03:20 snapshot (tests 71 lib / 347 integration / 57 targets /
  3 doctests; generators; evidence). The "Summary statistics", "Test targets and counts
  (snapshot 03:20)", "Evidence on disk", "Reusable support modules" (03:20) and "Honest
  remaining gaps (snapshot 03:20)" sections are likewise historical; where they disagree with
  this block, this block plus `PORT_MATRIX.md` §1/§3/§4 and `evidence/wave6-evidence.md` win.
  Current notices are **24 pattern matches / 19 call sites** (3 allowed), not 134.


> **Historical 03:20 snapshot (preserved; superseded by the Wave 7 update block above).** Test/notice/evidence numbers in this paragraph and in the statistics/gaps sections below describe 03:20 (71 lib + 347 integration / 57 targets + 3 doctests; 134 editor notices); current snapshot numbers are in the Wave 7 update block at the top and in `PORT_MATRIX.md` §1/§3/§4.

**Snapshot:** 2026-12-29 03:20 local (America/Chicago), refreshed in the final consistency pass
while editor wiring pass 4 was still landing. Since the 02:40 snapshot: F25 `clonefarmfield_ui.rs`
(02:40, 4 tests), F61 `cropsession_ui.rs` (02:44, 3 tests) and F10 `itempreview_ui.rs` (02:51,
3 tests) landed, so **no form is a placeholder anymore**; `trigger_ui.rs` + `tests/trigger_ui.rs`
(5 tests), `product_demand.rs` + `tests/product_demand.rs` (15 tests; 15th test landed 03:07:29),
`tests/quicksave.rs` (16 tests), `tests/native_runtime_fg_tips.rs` (2 tests),
`tests/search_ui.rs` (7 tests) and `tests/choice.rs` (4 tests) landed and pass.
Latest recorded runs through 03:09 are green: **71 lib unit tests, 347 integration tests across
57 targets, and 3/3 doctests**. Final consistency checks at 03:08–03:09: two consecutive runs of
the generator produced byte-identical `src/form_data_extra.rs` (SHA-256
`5980F658202CE0AD11ACBC7C05692CD02ABD92D0475A19B870E31DF5A9BDB4E9`, 1,018,993 B, identical to
the tree before the runs; the generator rewrites identical bytes, mtime 03:08:20);
`form_tables_extra` 7, `research_window` 2, `docklands_window` 3 and `product_demand` 15 passed;
lib 71 and doctests 3 passed. Editor wiring pass 4 was still landing through 03:19 (`app.rs`,
`building_app.rs`, `item_app.rs`, `public_app.rs`, `vehicle_app.rs` last written 03:19:02–03;
`research_app.rs` 03:18:35; `worldmap_app.rs` 03:18:41; `docklands_app.rs` 02:17:50): Product
`app.rs` now wires `product_demand::` demand preview/editor, `trigger_ui::`/`trigger_output::`
trigger find/import, and `history_ui::` (`$M_HIST_DEL`/`$M_HIST_SHOW` → `open_history_dialog`;
`$BTFINDERCUR` still notice); six editors reference `history_ui::`, and five editors reference
`quicksave::` only for the reload quick-sandbox clear. F10/F25/F61 still have no editor
references. The 18 editor integration targets / 64 tests passed before the latest 03:06–03:19
edits; after those edits lib/doctests and targeted tests last passed 03:04–03:09 (before the
03:18–03:19 editor touches), while a single post-pass full-suite re-run remains a close-out
step. Evidence files refreshed by other agents now: `tool-ui-evidence.md` 72,413 B at 03:11:26,
`verification.txt` 19,650 B at 03:07:54 (with release-binary editor evidence appended). The
workspace remains under active parallel development — re-check file timestamps and rerun tests
before treating a status as final.

**Goal reference:** `docs/PORT_GOAL.md` — Definition of done items 1–5:
1. all 63 `GUICreate` forms implemented as native `NativeForm` screens (F01–F04 documented as
   non-app UDF helpers), each with parity tests and real Win32 creation evidence;
2. all six main editors plus Docklands, Research, World Map and every dialog/tool (QuickLoad,
   GETUSERVALUE, QUICKCHOICE, common dialogs, pickers, CREATEMOD, mod manager/composer, splitter,
   GUID manager, icon chooser/library, emergency trigger, fertility, global settings, about, ignore
   mods, history, XML search, translator, demand preview, menu/chain/build-menu editors, effect
   list, etc.) working through the Rust engine with full export/packaging;
3. unported AutoIt function areas documented as dead/GUI-only/external (incl. `icons.rs` /
   `modmanager.rs`, now ported);
4. workspace tests/clippy/fmt green, evidence/docs current;
5. remaining human-only step: in-game loading validation.

**Method (read-only verification for this document):**
- `_research/ui-forms/forms.json` — 63 `GUICreate` forms: id, function, kind label, source line.
- `_research/ui-forms/forms_expanded.json` — expanded inventory for the six main editors
  (`summary.instances`, `by_window`): Product 228, Farm 360, Factory 359, Item 571, Vehicle 271,
  Public 319.
- `target/tmp/gui-specs/expansions_raw.json` — expanded rows (`own` + `extra_instances`) for the
  50 remaining app forms; equals `inventory_total` in `crates/modtool-gui/src/form_data_extra.rs`
  (1,707 rows).
- `crates/modtool-gui/src/form_data_extra.rs` — generated 50-form table: 1,510 controls
  (`Kind::Group` for the 5 former skipped Group rows), 147 skipped (`GIF` 1, `Obj` 1,
  `ListViewItem` 145), 6 menus / 44 items, inventory_total 1,707, 0 residual.
- `crates/modtool-gui/src/*.rs` (file sizes, module headers/entry points, placeholder check) and
  `crates/modtool-gui/tests/*.rs` (`#[test]` counts per target; no `#[ignore]` tests).
- Test runs: full `cargo test -p modtool-gui --no-fail-fast` at ~02:29 (all then-existing targets
  passed except the then-in-progress `infomsg_ui` 3/5 and `native_runtime_extras` 3/5, both fixed
  and re-run green). Targeted re-runs through 03:09: `--lib` **71 passed**; `choice` 4,
  `clonefarmfield_ui` 4, `cropsession_ui` 3, `fertility_ui` 3, `infomsg_ui` 5, `itempreview_ui` 3,
  `native_runtime_extras` 5, `native_runtime_fg_tips` 2, `product_demand` 15 (re-run 03:09),
  `quicksave` 16, `search_ui` 7, `tool_ui_workflows` 5, `trigger_output` 6, `trigger_ui` 5,
  `form_tables_extra` 7, `research_window` 2, `docklands_window` 3 (last three re-run 03:09) all
  passed; doctests **3 passed** at 03:04–03:09 after the `product_demand.rs` doc example was fixed
  at 03:02:48. The 18 editor integration targets (64 tests) were re-run green after the
  02:49–02:50 edits: a 02:54 attempt failed at the link stage (`link.exe` LNK1104 on `vehicle_app`,
  concurrent cargo/locked executable), then the retry passed all 18 targets. Editor files were
  touched again at 03:04–03:19 by wiring pass 4, so those 18 targets plus the remaining
  editor/model/table targets need a single post-pass full-suite re-run. Concurrent edits caused
  transient compile errors at 02:36, 02:45 and 02:49 (recovered on retry); these were not test
  failures.
- Generator idempotency check (03:08:20): two consecutive runs of
  `python crates/modtool-gui/tools/gen_form_data_extra.py` exited 0 and produced the same
  SHA-256 `5980F658202CE0AD11ACBC7C05692CD02ABD92D0475A19B870E31DF5A9BDB4E9` / 1,018,993 B as the
  pre-run tree file (byte-identical across runs and to the tree before the run; mtime advanced to
  03:08:20). Output both runs: 50 forms, 1,510 controls, 147 skipped (GIF=1, ListViewItem=145,
  Obj=1), 6 menus / 44 items, inventory_total 1,707.
- `crates/modtool-gui/evidence/` — editor `--dump-report` files (six non-Product debug reports
  regenerated 02:46 post-Group-flip; seven release reports + summary generated 03:04–03:07),
  `tool-ui-evidence.md` (72,413 B, 03:11:26) and `verification.txt` (19,650 B, 03:07:54; release
  section appended).

**Inventory notation:** numbers without a marker are expanded instance totals
(`forms_expanded.json` for editors, `expansions_raw.json`/`form_data_extra.rs` for the 50 extra
forms). `*` marks the seven non-expanded dynamic/UDF forms where the inventory is the source
direct-control call count (`forms.json` `controls_direct_calls`): F01 1, F02 7, F03 1, F04 1,
F11 20 direct + 70 helper call sites (native form: 43 child specs), F34 51 direct + 17 helper call
sites (60 `$FACTORYEXGUI` controls are expanded inside F36/F37 and built as
`form_data_buildings` extras), F53 5 direct + 4 helper call sites (native prompt: 8 controls).

**Test counts:** number of `#[test]` functions in the named target; all integration targets
(57 targets / 347 tests), lib unit tests (71) and doctests (3) passed at their latest recorded
runs through 03:09. The 18 editor integration targets / 64 tests passed after the 02:49–02:50
edits and before the latest 03:06–03:19 pass-4 edits; a single post-pass full-suite re-run is
pending. Shared targets cover every form listed in the form's `Native module(s)` / `Tests` cell;
e.g. `overlay_ui` 11 covers F05/F12/F13/F45.

---

## Complete F01–F63 table

| Form | AutoIt function | Kind (forms.json) | Line | Inventory | Native module(s) | Native status | Tests (passed) | Key honest gaps |
|---|---|---|---:|---:|---|---|---|---|
| F01 | `_GUICTRLCOMBOBOX_ADDDIR` | udf_library | 3869 | 1* | — | UDF example (non-app) | — | AutoIt UDF example window ("no brackets"); not reachable from ModTool UI, excluded from native app. |
| F02 | `__ARRAYDISPLAY_SHARE` | udf_library | 4347 | 7* | — | UDF example (non-app) | — | AutoIt UDF `_ArrayDisplay` debug window; called only from UDF library; non-app. |
| F03 | `_GUICTRLCOMBOBOXEX_ADDDIR` | udf_library | 15162 | 1* | — | UDF example (non-app) | — | AutoIt UDF example window ("combo gui"); non-app. |
| F04 | `_GUICTRLLISTBOX_DIR` | udf_library | 18071 | 1* | — | UDF example (non-app) | — | AutoIt UDF example window ("no brackets"); non-app. |
| F05 | `TITLESPLASH` | splash_progress | 43311 | 2 | `overlay_ui.rs` + `startup.rs` | native dialog/tool | `overlay_ui` 11 snapshot (live 14) | `wheel.gif` skipped (`Kind::GIF` unsupported, no GIF decoder); no GDI+ animation; non-blocking (no sleeps); **Wave 7:** `startup::run_startup` drives the `bigback4/3` title splash and is wired into `app::run` in progress; production first-run proof pending (P0). |
| F06 | `IMPORTIMAGE` | dialog | 43442 | 22 | `icon_ui.rs` | native dialog/tool | `icon_ui` 15 | TGA/GIF not decoded; no Win32 image-list/drag-drop; `GetOpenFileNameW` instead of IFileDialog; wired via `$BTICON` in 5 editors; **Wave 7:** `GENICONLIB` now shows the F38 progress overlay. |
| F07 | `QUICKFROMDICT` | dialog | 45437 | 23 | `pickers.rs` + `picker_support.rs` | native dialog/tool | `pickers` 13; `picker_support` 6 | Mod-row colours painted on `$QPICKLIST2` after sorting via `listview_set_row_color` (tested); object picker injected callback; **Wave 7:** shared blocking picker for `picker_support`/`trigger_ui`/`effectlist_ui` (`$BTPEEK`)/`search_ui`; flattened single list (no QuickLoad tabs) — deviation. |
| F08 | `FILEDLG` | dialog | 45621 | 12 | `pickers.rs` | native dialog/tool | `pickers` 13 | Stock `GetOpenFileNameW`/browse instead of AutoIt picker; `$MUST_EXIST` signature-only. |
| F09 | `QUICKCHOICE` | dialog | 45690 | 15 | `choice.rs` | native dialog/tool | `choice` 4 (+ lib 1) | Mod-range GUID rows painted `$COL_MODCOLOR` via `listview_set_row_color` (tested); **Wave 7:** Wave 7a/7b replaced the former Public/Item/Farm/Factory object-ID/free-area/demand cache notices with pickers; remaining editor notice: Item `Resident demand information (QUICKCHOICE)`; also read-only contents via `effectlist_ui::peek_guids_choice`. |
| F10 | `ITEMPREVIEW_INTERNAL` | dialog_preview | 45918 | 34 | `itempreview_ui.rs` (+ `quickload.rs` QuickPreview) | native dialog/tool | `itempreview_ui` 5 | **Wave 7b:** `QUICKPREVIEW_INTERNAL`/`QUICKLABEL` quick-load preview strip (`QuickPreview` 360×640 owned by QuickLoad at `x-360`; `show_preview` opt-in; `open_with_preview`; `pick_quickload_preview[_with]`/`pick_import_object_preview[_with]`) and Item editor preview refs (`itempreview_ui::` 3) wired; `SETNEXTMODEL`/`_tAll` model viewer via in-process `model_viewer`; GDI+ blend replaced by Rust RGBA blend/resize, fallback icon reported; window height computed at creation (no resize flash). |
| F11 | `QUICKLOAD` | dialog_editor | 46524 | 20* | `quickload.rs` (+ `itempreview_ui.rs` QuickPreview) | native dialog/tool | `quickload` 9 snapshot (live tree 10 `#[test]` at 17:51) | **Wave 7:** F1–F6 category keys, F7/`$Q_TOGGLE_MODEL` → in-process `ModelViewer`, `$BTSEARCH` → `FILTERXML` (`search_ui`), `$Q_BT_DELETE_SELECTED` → sandboxed `modmanager::mod_delete`, QUICKPREVIEW strip, blocking `pick_quickload[_with]`/`pick_import_object[_with]` all landed; `pick_import_object*` referenced by all 8 editors (Wave 7b in progress). Still approximated: 780×640 43-spec dialog vs observed 1,140×640 tabbed choose-object browser, global search over Product family only, per-GUID icons, mod caches absent, `$G_PREFER_MODS` per-dialog, fallback icons; Create List (`$Q_BT_CREATE_LIST`) in progress. |
| F12 | `SHOWWAITSPLASH` | splash_progress | 52890 | 4 | `overlay_ui.rs` + `startup.rs` | native dialog/tool | `overlay_ui` 11 snapshot (live 14) | Non-blocking; no sleep/poll loop; `CURSORWAIT` not modelled; **Wave 7:** `startup.rs` uses F12 wait splash (progress replayed, not polled); language-switch F12/F13 path not wired. |
| F13 | `SHOWWAITSPLASH2` | splash_progress | 52914 | 4 | `overlay_ui.rs` | native dialog/tool | `overlay_ui` 11 snapshot (live 14) | Non-blocking; intentionally not topmost like source; shares F12 labels; not wired into editor language switch/reload. |
| F14 | `CREATEMOD` | dialog | 53103 | 25 | `createmod_ui.rs` (+ `packaging.rs`) | native dialog/tool | `createmod_ui` 19 | **Wave 7b:** `SHOWINFOMSG` overlays (`Saving...`/`MOD installed.`/`Error installing MOD!`), help panel toolbar routing via native F49 `HtmlPanel` (`#savemod`), `ASKOVERWRITE` `MODDELETE` wrapper cleanup on replacement in sandbox, duplicate-row `$COL_SHADE` painted; legacy `modinfo.Json` not written; `AUTOINSTALL` needs configured `mods_dir`; dialog still **not wired into editor menus/Save flows** (`open_create_mod`/`createmod_ui::` 0 refs in editors at 17:52). |
| F15 | `GET2VAL` | dialog | 54411 | 16 | `dialogs.rs` | native dialog/tool | `dialogs` 19 (+ lib 7) | Stay-on-top by ownership; drag subclass only pictures; local key-intercepting modal pump. |
| F16 | `INILOAD` | dialog_settings | 55263 | 29 | `settings_ui.rs` + `settings.rs` (+ `startup.rs`) | native dialog/tool | `settings_ui` 15 live (14 snapshot); `settings` 54 live (51 snapshot) | **Wave 7:** first-run file contract parity in backend (`Settings::save` 923 B startup / 924 B exit identical, `no_welcome` 109 B UTF-8, `texts_English.cache`/`texts_German.cache` casing); `app.rs::run` → `startup::run_startup` wiring in progress (`--skip-startup`; production proof pending P0); registry read via direct advapi32 FFI; in-process RDA/split/cache engines replace helper processes. |
| F17 | `SHOWINFOMSG` | overlay_message | 55457 | 17 | `infomsg_ui.rs` | native dialog/tool | `infomsg_ui` 5 | Non-blocking design (no `Sleep` modal loop); unreachable BIG MesgBox skipped; tooltips basic; **Wave 7:** used by `clonefarmfield_ui` (`Success.` overlay) and `createmod_ui` overlays; editors/tools otherwise still use own notices/`message_box`. |
| F18 | `YESNO` | dialog | 55550 | 20 | `dialogs.rs` | native dialog/tool | `dialogs` 19 (+ lib 7) | Enter/Esc/Y/J/N keyboard mapping added; `$CLOSE` timer via `tick_at`; stay-on-top by ownership; used by tools via seams and editors' confirmations (World Map close confirmation path). |
| F19 | `GETOBJECTPERCENT` | dialog | 55656 | 13 | `pickers.rs` + `editors_objects.rs` + `picker_support.rs` | native dialog/tool | `pickers` 13; `picker_support` 6 | Object picker injected callback (`pick_object_percent` over `pick_from_filter`); parent-disable replaces `DESATURATEGUI`; empty object returns no result; **Wave 7a:** Item editor callers wired (no Item notice remains); F07 flattened picker instead of QuickLoad. |
| F20 | `GETOBJECTREPLACE` | dialog | 55724 | 12 | `pickers.rs` + `editors_objects.rs` + `picker_support.rs` | native dialog/tool | `pickers` 13; `picker_support` 6 | Object picker injected callback (`pick_object_replace` over `pick_from_filter`); parent-disable replaces `DESATURATEGUI`; empty source cancels; **Wave 7a:** Item `$BTREPLACEADD` wired (no Item notice remains). |
| F21 | `GETUSERVALUES` | dialog | 55796 | 10 | `dialogs.rs` | native dialog/tool | `dialogs` 19 (+ lib 7) | Stale-description leak on cancel fixed; local key pump; stay-on-top by ownership; Vehicle skin clone (`GETUSERVALUES + MODCLONE`) still an honest notice. |
| F22 | `STRING_TO_BINARY` | dialog | 55856 | 11 | `pickers.rs` | native dialog/tool | `pickers` 13 | Invalid hex recorded instead of modal; `$RET2` = conversion output. |
| F23 | `GETUSERGUID` | dialog | 55905 | 4 | `dialogs.rs` + `settings.rs` | native dialog/tool | `dialogs` 19 (+ lib 7) | Strict decimal range validation; pops only self-allocated default GUID; stay-on-top approximated; `guid_ui` uses it. |
| F24 | `CREATEPRODUCTGUI` | main_editor | 57608 | 228 | `app.rs` / `form_data.rs` / `product.rs` (+ `product_demand.rs`, `demand_ui.rs`, `picker_support.rs`, `catalog_query.rs`, `model_viewer.rs`, `trigger_ui.rs`) | native editor | `parity` 6, `native_window` 3, `product_model` 7 (+ `guid_alloc` 2), `product_demand` 15 (+ lib 5, doctest), `demand_ui` 11 (+ lib 2) | **Wave 7a wired:** object-ID cache, producer/consumer + related-items queries (`catalog_query::` 4 refs), model viewer (2), trigger targets (7), GENICONLIB, help/finder (`html_ui`/`finder_ui`), demand editor/preview, `SAVEDEMANDDATA` + `OUTPUTTRIGGERS` + `<ModTool>` export. **Wave 7b in progress:** `app::run` startup wiring (`startup::` 3 refs + `run_startup`, `--skip-startup`), `DEFLOAD`/`DEFSAVE` (`quicksave::` 20 refs), `IMPORTOBJECT` picker (5 refs), cross-editor GUID handoff, reset-last-GUID, `ASKOVERWRITE` `_aw` bug fix. **Remaining `not_ported` call sites (2 at 17:50):** `Warehouse icon grid (UPDATEWAREHOUSE icon cache)`, `Import dialog (QUICKLOAD: {error})`. Export still single XML + demand/trigger fragments + `<ModTool>` (no `CREATEMOD`/`package_mod`/`SAVELANGUAGES`/warehouse-list ModOps). |
| F25 | `CLONEFARMFIELD` | dialog | 57956 | 13 | `clonefarmfield_ui.rs` (+ `editors.rs`) | native dialog/tool | `clonefarmfield_ui` 6 | **Wave 7b:** `PICKUPMODS("field_" & name)` via `modmanager::pickup_mods` (report in `CloneFarmFieldResult::pickup`), `SHOWINFOMSG("Success.")` F17 overlay (800 ms green; non-blocking in dialog), `Desaturation` guard, folder reset/tag/11 texts; **wired into Farm editor** (`clonefarmfield_ui::` 3 refs in `building_app.rs`); `$BTMODULE`/`$IMODULEGUID` update caller-side; error notices via `message_box`. |
| F26 | `GUILAYERED` | helper_dialog | 58237 | 9 | `icon_ui.rs` | native helper | `icon_ui` 15 | Generic layered popup helper (icon chooser/loader uses it); drag/TGA/GIF limits inherited from `icon_ui`. |
| F27 | `CREATEIGNOREGUI` | dialog | 58376 | 20 | `ignore_ui.rs` (+ `modmanager.rs`) | native dialog/tool | `ignore_ui` 4 live (3 snapshot) (+ lib 2) | Disabled `-name` rows painted `$COL_RED` via `listview_set_row_color` (tested); **Wave 7:** native F49 help panel (`#ignorelist`) via shared `html_ui::show_info_box`; `UPDATEMENUPREVIEW` caller-side after `run()==true`; sandbox cache under `target/modtool-work`; wired via `$M_IGNOREMODS` in 7 editors. |
| F28 | `CREATEHISTORYGUI` | panel_dialog | 58646 | 21 | `history_ui.rs` (+ `history.rs`) | native dialog/tool | `history_ui` 6 (+ lib 4) | Rows painted via `listview_set_row_color` (origin colours, tested); `$M_HIST_DEL`/`$M_HIST_SHOW` open the panel in Product/Farm-Factory/Item/Vehicle/Public + World Map; **Wave 7a:** `$BTFINDERCUR` opens `finder_ui::global_finder` (no longer a notice); Win32 file dialogs instead of F08; non-modal panel; `$BTHFINDER`/`$G_PREFER_MODS` editor-side; **editors still do not record `HISTADDTHIS` entries** (0 refs at 17:52). |
| F29 | `CREATEFERTILITYGUI` | dialog | 58714 | 25 | `fertility_ui.rs` (+ `editors.rs`) | native dialog/tool | `fertility_ui` 4 live (3 snapshot) (+ lib 3) | All 112 boxes are native `Kind::Checkbox`; 28 Africa boxes carry explicit `BS_AUTO3STATE` style 6; **Wave 7:** native F49 help panel (`#fertilities`); `MODBACKUP`/`MODDELETE` cache cleanup omitted (shipped tree read-only); overlays replaced by message boxes/notices; sandbox work dir; wired via `$BTFERTILITYEDITOR` in Farm/Factory. |
| F30 | `SHOWITEMINFO` | dialog_preview | 60644 | 15 | `iteminfo_ui.rs` | native dialog/tool | `iteminfo_ui` 5 | Dead-in-5.5 dialog recreated; **Wave 7b:** custom per-GUID icon composited over rarity backdrop at 48×48 (`set_image_rgba`, `icon_painted`/`painted_icon_path`/`icon_error`/`composited_icon`, CatmullRom resize; tested by `native_image_path` 2 + `iteminfo_ui` 5); region line omitted. |
| F31 | `CREATEPUBLICGUI` | main_editor | 61087 | 319 | `public_app.rs` / `form_data_public.rs` (+ `editors_objects.rs`, `picker_support`, `trigger_ui`, `catalog_query`, `model_viewer`, `effectlist_ui`) | native editor | `public_app` 3, `public_window` 1 | Core editor/export/self-check wired; **Wave 7a + Wave 7b wired, 0 `not_ported` matches** (pickers/QuickChoice/ship/sound/output/PublicService/picking/next-tier/ingredient/maintenance/effect-list choosers/viewer, `catalog_query` 3, model viewer 1, trigger targets 4, `$BTFINDER`/`$BTFINDERCUR`, GENICONLIB, help, history, build-menu tools, `<ModTool>` + triggers export); Wave 7b in progress: `IMPORTOBJECT` picker, `$BTPEEK` via `effectlist_ui::peek_list_rows`, cross-editor GUID handoff, `$BTSHOWMYITEMS`, `quicksave::` 7 refs; release report 03:49 (43,775 B / 291 children); export single validated XML (packaging not wired). |
| F32 | `CREATEVEHICLEGUI` | main_editor | 61514 | 271 | `vehicle_app.rs` / `vehicle.rs` / `form_data_vehicle.rs` (+ `editors_objects.rs`, `picker_support`, `trigger_ui`, `model_viewer`) | native editor | `vehicle_app` 5, `vehicle_window` 3 (+ `vehicle.rs` lib 3, `guid_alloc` 2) | Core editor incl. native ComboBoxEx; **Wave 7a wired:** fixed-cargo/ingredient/maintenance/expedition attribute choosers, `$BTFINDER`/`$BTFINDERCUR` via `finder_ui` (3), model viewer/chooser (2), trigger targets (4), GENICONLIB, history panel, tools menus; Wave 7b in progress (`IMPORTOBJECT`, `quicksave::` 7 refs). **Remaining `not_ported` call sites (7 at 17:50; 8 matches incl. helper):** `Shipyard selection editor (LOADSHIPYARDS/SAVESHIPYARDS)`; `Shipyard selection editor (LISTSHIPYARDMODS/XMLSAVESHIPYARDS)` ×2; `Skin search (WatchDog skin list + QUICKLOAD)`; `Skin cloning (GETUSERVALUES + MODCLONE)`; `Global trade-route load/save (LOADTRADEROUTE/SAVETRADEROUTE + CREATEMOD)`; `Session editor / start options (WORLDMAPPER/CREATEGLOBALGUI)`; release report 03:49 (37,620 B / 252 children). |
| F33 | `CREATEITEMGUI` | main_editor | 61813 | 571 | `item_app.rs` / `form_data_item.rs` (+ `editors_objects.rs`, `effectlist_ui`, `itempreview_ui`, `picker_support`, `trigger_ui`, `catalog_query`, `model_viewer`) | native editor | `item_app` 3, `item_window` 3 (+ `item_app.rs` lib 5) | Core editor wired; 9 tabs/76 updowns; **Wave 7a wired:** GETOBJECTREPLACE/PERCENT, all former QUICKLOAD product-building choosers, effect/origin/workforce/fertility/extra-goods/ship-assembly/passive-trade/resident-bonus/booster/provided-needs/need dialogs, expedition bonus, action buff, trigger target, `catalog_query` (3), model viewer, help, GENICONLIB, `$BTFINDER`/`$BTFINDERCUR`; Wave 7b in progress: `itempreview_ui::` preview refs 3, `$BTPEEK` via `effectlist_ui::peek_list_rows`, `IMPORTOBJECT`, `quicksave::` 7 refs. **Remaining `not_ported` call sites (2 at 17:50):** `Resident booster analysis (ITEMHANDLECALC refresh)`, `Resident demand information (QUICKCHOICE)`; release report 03:49 (74,879 B / 549 children). |
| F34 | `CREATEINCIDENTINFECTABLEGUI` | helper_dialog | 62641 | 51* | `building_app.rs` / `building.rs` / `form_data_buildings.rs` | native helper | `building_model` 5, `building_parity` 3, `building_window` 4 (+ `building.rs` lib 2) | Shared Farm/Factory "Extras" window (60 expanded controls in F36/F37); no standalone launcher; depends on Farm/Factory editor. |
| F35 | `CREATEMENUGUI` | dialog | 62714 | 106 | `menu_ui.rs` (+ `buildmenu.rs`) | native dialog/tool | `menu_ui` 16 | Dead Koda form turned live Farm/Factory build-menu editor; **Wave 7b:** QuickLoad pickers (`$BTTIER0`, tier-1 `#_pProducts`, tier-2/3 `pc_choose_double` candidates + compatibility; `set_output_object`/`set_tier_object`; Temp `inputs.cache`/`outputs.cache` index) + **native F49 help panel** (`show_help_target`/`help_panel`, `dispatch_info_box`, missing-help notice, cleanup); per-row icons/dimming not painted (source has no row colours; control-wide text colour 16384 via `LVM_SETTEXTCOLOR`); `$MBUILDMENUCONTEXT` absent from F35 inventory; `$BTBUILDMENU` 67678–67686 belongs to live hosts (pending). |
| F36 | `CREATEFACTORYGUI` | main_editor | 62792 | 359 | `building_app.rs` / `building.rs` / `form_data_buildings.rs` (+ `editors.rs`, `picker_support` via seam, `trigger_ui`, `catalog_query`, `model_viewer`, `effectlist_ui`) | native editor | `building_model` 5, `building_parity` 3, `building_window` 4 (+ lib 2) | Core + shared Extras (F34) wired; trigger find/import/output, history panel, tools menus, search/translator/icon chooser, Wave 7a pickers/model viewer/catalog (6)/trigger targets, `<ModTool>` block + trigger fragments in export; Wave 7b in progress (import, `$BTPEEK`, cross-editor GUID handoff, `quicksave::` 7 refs). **Remaining `not_ported` call sites (5 at 17:50; 6 matches incl. helper):** `Production-chain double-slot editor (PC_CHOOSE_DOUBLE)`, `Production-chain tier editing (CREATETIERS)`, `Build menu editing (CHECKBUILDMENU/SETBUILDMENUENTRIES)`, `Build menu entry buttons (UPDATEMENUPREVIEW)`, `Region conversion (CONVERTREGION)`; export single validated XML (no packaging); `building.rs` vs `editors.rs` duplication; debug evidence 22:56, no release report. |
| F37 | `CREATEFARMGUI` | main_editor | 62895 | 360 | `building_app.rs` / `building.rs` / `form_data_buildings.rs` (+ `editors.rs`, `clonefarmfield_ui`, `fertility_ui`, `picker_support` via seam, `trigger_ui`, `catalog_query`, `model_viewer`, `effectlist_ui`) | native editor | `building_model` 5, `building_parity` 3, `building_window` 4 (+ lib 2) | Core + shared Extras (F34) wired; same Wave 7a/7b status and 5 remaining `not_ported` call sites as F36; farm-specific: `$BTCLONEFARMFIELD` wired to F25 `clonefarmfield_ui` (6 tests, `PICKUPMODS` + info overlay + Desaturation guard, 3 refs); fertility editor F29 wired; `<ModTool>` + triggers export; debug evidence 22:56, **no release report**. |
| F38 | `_PROGRESSON` | splash_progress | 63167 | 3 | `infomsg_ui.rs` (+ `split_ui`, `icon_ui`, `startup.rs`) | native dialog/tool | `infomsg_ui` 5 | Non-blocking progress overlay; no polling sleeps; `_PROGRESSOFF` closes; **Wave 7:** rendered by `split_ui` (extract/create), GENICONLIB (`icon_ui` 15) and `startup.rs`; progress percentages are phase-replayed (documented deviations); tools otherwise use own logs/notices. |
| F39 | `_PROGRESSONSTART` | splash_progress | 63194 | 1 | `infomsg_ui.rs` (+ `startup.rs`) | native dialog/tool | `infomsg_ui` 5 | Thin 430×8 strip; shares `ProgressOverlay` API (`ProgressKind::Start`); no polling sleeps; `startup.rs` reproduces the observed strip phase labels (synchronous replay). |
| F40 | `CREATEJOINGUI` | dialog_editor | 63752 | 44 | `modman_ui.rs` (+ `modmanager.rs`, `modtool-mods` compiler) | native dialog/tool | `modman_ui` 7 snapshot (live tree 10) | No 7-Zip/WatchDog: packages composed in-process, `.pack_src` kept; legacy `pack.7z` listed/deletable with honest notice; drag gestures replaced by buttons/double-click; composer `$LPACKAGES` mode-2 rows painted; **Wave 6/7:** row icons painted via native ListView image list (L9), per-GUID blended icons in progress (RGBA ImageList APIs), native F49 help panel (`#modcomposer`); wired via `$M_DEFCOMPOSE` in 7 editors (not Docklands). |
| F41 | `CREATEEMERGENCYGUI` | dialog | 64331 | 30 | `emergency_ui.rs` (+ `triggers.rs`) | native dialog/tool | `emergency_ui` 4 (+ lib 3) | QUICKLOAD pickers via callback seam (tag 1 assets/mods, tag 4 groups) or notice; **Wave 7:** `INFOBOX` opens native F49 `HtmlPanel` (`html_ui::show_info_box`); `SHOWINFOMSG` stock message box; `$ODICTPRODCHAINS` empty by default (options hook); `_tAll` lookup via `export::find_t_all_wrapper`; wired via `$M_DEFEMERGENCY` in 7 editors. |
| F42 | `CREATEMODMANGUI` | dialog_editor | 64460 | 56 | `modman_ui.rs` (+ `modmanager.rs`) | native dialog/tool | `modman_ui` 7 snapshot (live tree 10) | Composer/list rows painted via `listview_set_row_color`; **Wave 6/7:** per-row icons painted via native ListView image lists (`listview_enable_icons`/`listview_set_item_icon`/`listview_set_item_icon_index`, `lv_mod*.bmp`/`lv_package*.bmp`, L9); per-GUID blended icons over `icon_empty.bmp` in progress; native F49 help panel (`#modmanager`); no drag tracking (buttons/double-click cover moves); legacy archive notice; wired via `$M_DEFMODMAN` in 7 editors. |
| F43 | `CREATEGLOBALGUI` | dialog_settings | 65057 | 74 | `settings_ui.rs` (+ `settings.rs`) | native dialog/tool | `settings_ui` 15 live (14 snapshot); `settings` 54 live | QuickLoad/GUID/mod-manager requests are hooks/notices; cargo item icons keep `bt_empty_default.bmp`; registry via advapi32 FFI; **Wave 7:** native F49 help panel (`#startoptions`); maintenance actions execute in backend; desaturation/overlays not wired; wired via `$M_DEFGLOBAL` in editors. |
| F44 | `CREATEABOUTGUI` | dialog_settings | 65482 | 42 | `settings_ui.rs` (+ `settings.rs`) | native dialog/tool | `settings_ui` 15 live (14 snapshot); `settings` 54 live | Saves on close; intro toggle reverts on failure; **Wave 7:** help via native F49 `HtmlPanel` (`#settings`); maintenance/restart delegated to caller; shared settings gaps; wired via `$M_DEFSETTINGS` / `$BTDONATE`. |
| F45 | `DISPLAYWINDOW` | transition_overlay | 65937 | 61 | `overlay_ui.rs` | native dialog/tool | `overlay_ui` 11 snapshot (live 14) (+ lib 2) | `$EMPTYBACK` rect fixed; fill animation not drawn; `$G_FLICKER` screenshot branch no-op; **Wave 7:** real `DESATURATEGUI_ON/OFF` painting in progress (parent capture, colour-matrix desaturation, layered overlay, pure `desaturate_rgba` seam); not wired into editor switching. |
| F46 | `MODCOLLECTGUIDS` | dialog_progress | 67092 | 18 | `collectguids_ui.rs` (+ `guid.rs`) | native dialog/tool | `collectguids_ui` 7 live (6 snapshot) | Dead/unreachable in 5.5, form + workflow reconstructed; **Wave 7:** native F49 help panel (`#fixguids`); scan synchronous (no progress strip/WatchDog); cache purge/`RELOADAPP` honest notices; runs `mod_collect_fix_mod`. |
| F47 | `CREATEGUIDMGR` | dialog | 67859 | 35 | `guid_ui.rs` (+ `guid.rs`) | native dialog/tool | `guid_ui` 3 snapshot (live tree 5) (+ lib 2) | **Wave 6/7:** per-row mod icon (`lv_mod.bmp`) painted via native ListView image list (`$LVMODS`, L9); per-GUID blended icons in progress; native F49 help panel (`#guidmanager`); `$BTFIXMODS` uses native `yes_no`; wired via `$M_DEFGUIDMGR` in 7 editors. |
| F48 | `CREATEEFFECTLISTGUI` | dialog | 68128 | 23 | `effectlist_ui.rs` (+ `editors_objects.rs`) | native dialog/tool | `effectlist_ui` 10 snapshot (live 11) (+ `tool_ui_workflows` 5 cross-module) | **Wave 7b:** standalone peek helpers `trace_guid_rows`, `peek_guids_choice`, `peek_list_rows`, `PEEK_TITLE_KEY`/`PEEK_LIST_TITLE_KEY` for Item `$BTPEEK` (73012–73014)/`CHECKINGREDIENTS` `$BTPEEK` (66897–66899) and F48 peek delegation; wired into Item/Public/Farm/Factory (`effectlist_ui::peek` refs, in progress); `_lEffectsMODs`/`_tAll` cache copies not written (uses validated `package_mod`); region/rarity fallback "LIST" without catalog; wired in Item as `$BTNEWLIST`. |
| F49 | `INITHTML` | panel_helper | 68355 | 24 | `html_ui.rs` (+ `settings.rs` model; 9 tool dialogs + editors) | native helper | `html_ui` 9 (+ lib 5); 9 tool suites / 69 tests | ActiveX/IE replaced by native read-only F49 help panel (plain-text `EDIT` extraction); **Wave 7:** shared `open_info_box`/`show_info_box`/`dispatch_info_box`/`close_info_box` adopted in `modman_ui`, `createmod_ui`, `emergency_ui`, `collectguids_ui`, `settings_ui`, `fertility_ui`, `ignore_ui`, `guid_ui` and editors' `INFOBOX` (`HtmlPanel`/`help_panel`/`open_help`); **styled HTML view in progress** (headings/tables/images/links/anchors/scroll); Website/SHOWVIDEO only external URL commands; German help fallback. |
| F50 | `CREATESPLITASSETSGUI` | dialog | 68583 | 23 | `split_ui.rs` (+ `export.rs`, `modtool-anno`) | native dialog/tool | `split_ui` 7 (+ lib 3) | **Wave 7b:** F38 `ProgressOverlay` rendered for `$BTEXTRACTTEMPLATES`/`$BTCREATESPLITS` (exact phase labels, percentages 0/50/100 documented deviation, hook seams, always closed) + native `HtmlPanel` help (`#splitter`), `dispatch_help`, missing-help notice, `set_language` closes panel; stock message box/MB_YESNO notices; no external RDA unpacker (honest error); wired via `$M_DEFSPLITTER` in 7 editors. |
| F51 | `CREATEDOCKLANDSGUI` | editor_extra | 68916 | 228 | `docklands_app.rs` / `form_data_extra.rs` (+ `docklands.rs`, `search_ui`, `html_ui`, `icon_ui`, `quickload`) | native editor | `docklands_window` 3, `docklands_app` 6 | Editor complete (228 = 216 controls incl. native Group + 12 ListViewItem rows); release report 03:49 (37,134 B; 219 children); **Wave 7b DONE (0 `not_ported` matches):** F8 XML search via `search_ui::filter_xml` + sandbox `filterxml` presets, `INFOBOX` → native `HtmlPanel`, GENICONLIB, `IMPORTOBJECT` via `quickload::pick_import_object` (4 refs; selects matching trader/trigger row or honest notice — no retail catalog loader), `$DEFTOOLS` documented no-op (no F51 control/menu); QuickLoad/QuickChoice, prompts, export package + `modtool.tag`; 5.55 delta not re-baselined. |
| F52 | `CREATERESEARCHGUI` | editor_extra | 69998 | 105 | `research_app.rs` / `form_data_extra.rs` (+ `research.rs`, `costs.rs`, `picker_support`, `trigger_ui`, `finder_ui`, `html_ui`, `icon_ui`) | native editor | `research_window` 2, `research_app` 6 | Editor complete (93 controls incl. 2 native Groups + 12 ListViewItem rows); release report 03:49 (24,688 B; 94 children); **Wave 7b DONE (0 `not_ported` matches):** pickers via `picker_support` (5 refs)/`trigger_ui` (7), `$BTFINDER` via `finder_ui::global_finder` merged catalog, `$BTFINDERCUR` no-op per source, sandbox mirroring of `_lPopulation`/`_pProducts*`/target lists into `<work_root>/EditorFiles`, CP1252 `xml.list` fixed, `INFOBOX` → native `HtmlPanel`, GENICONLIB; cost panel + `package_mod` export; overlays/colours/icons + cross-editor GUID handoff in progress; F8 has no catalog loader. |
| F53 | `GETUSERVALUE` | dialog | 70596 | 5* | `dialogs.rs` (`get_user_value`/`GetUserValue`) + `app.rs::build_prompt` (single-input subset) | native helper | `dialogs` 19 (+ lib 7) | **Wave 7:** full F53 in `dialogs.rs` — `GetUserValueOptions`/`GetUserValueResult::{Single, Multi}`, `$VALUES` multi-input, `$COMBO` dropdown on 2nd slot, `$CLEAN` only single, `$LASTUSERINPUT`, Esc/Enter, width clamp 272 deviation; `app.rs::build_prompt` remains a single-input subset for editor/tool seams; callers include `search_ui` preset prompt (in progress), `menu_ui`, `clonefarmfield_ui`, `collectguids_ui`, `buildmenu_ui`, `modman_ui`, `createmod_ui`, `effectlist_ui`, editor clone prompts. |
| F54 | `FILTERXML` | dialog_tool | 70832 | 41 (+2 native ComboBoxEx) | `search_ui.rs` | native dialog/tool | `search_ui` 7 (+ lib 6) snapshot, live tree 12 `#[test]` at 17:41 (+ `tool_ui_workflows` 5) | WatchDog.exe replaced by in-process DOM XPath subset; presets, QuickFromDict result picker, ComboBoxEx display-order mapping, off-screen filter selector kept 1:1; `$DB` dynamic foreground colour via `set_fg_color_var` + runtime tooltips via `ensure_tip`; wired as `$DEFXMLSEARCH`/F8 in 7 editors + Docklands (Wave 7b); **Wave 7b in progress:** save-preset prompt via full `dialogs::get_user_value` (VALUES=2, COMBO commands, 71219) + default result picker via `QuickLoad` over sandbox `_gFilterObjects/xml.list` (46466–46484). |
| F55 | `GLOBALFINDER` | dialog_tool | 71297 | 19 | `finder_ui.rs` | native dialog/tool | `finder_ui` 9 | Shipped `_tAll` cache absent → template lookups empty (`has_templates` flag); QuickDict region column empty; lightweight catalog (no full catalog load); **Wave 7:** wired in editors via L8/Wave 7a/7b (`$BTFINDER`/`$BTFINDERCUR`, 3 refs in Product/Farm/Factory/Item/Vehicle/Public/Research); **original live trace: dead in original 5.5 (zero callers)** — kept as a bonus, not a required 1:1 replacement; verify it is not exposed as a 1:1 menu item. |
| F56 | `GUITRANSLATOR` | panel_dialog | 74612 | 16 | `translator_ui.rs` (+ `translation.rs`) | native dialog/tool | `translator_ui` 5 (+ `tool_ui_workflows` 5) | GDI+ dimming/cursor effects and progress splash not ported; `SETLANG` is a hook; parent-control click exposed as API (fixed `$VEHICLEGUI` poll bug); wired as `$BTTRANS` in Product/Item/Vehicle/Public/Research; Ctrl+Shift+T hotkey pending. |
| F57 | `CREATEDEMANDPREVIEW` | dialog_preview | 75019 | 61 | `demand_ui.rs` (+ `product_demand.rs` helper) | native dialog/tool | `demand_ui` 11 (+ lib 2); `product_demand` 15 (+ lib 5, doctest) | 480×428 panel with 48 Basics/Luxury buttons, `DemandsDatabase`/`DemandSummary`/`residents_max`, icon composites, safe `Temp/Population` copy; Product editor wiring landed at 03:06:34 (`$DEFPOPULATION` → non-modal demand preview via `open_demand_preview`, `$PRODPOP_*` consumer picker/delete/reset/rate handlers, `render_demand_rows` paints row colours); visual-only overlays/mouse-release busy wait omitted; no dedicated editor-level demand evidence report yet. |
| F58 | `CREATENEWMENU` | dialog_tool | 75671 | 83 | `buildmenu_ui.rs` (+ `buildmenu.rs`) | native dialog/tool | `buildmenu_ui` 25 snapshot (live tree 31 with Wave 7b pickers in progress) (+ lib 1) | **L11:** `BuildMenuContext` registered-creator `GuidAllocator` (`from_resources_with_options`/`from_launch_options`/`next_guid()`, legacy unchanged when `None`); `$LNEWMENUS` used-entry rows painted via `listview_set_row_color`; **Wave 7b in progress:** `$BTMENUADD`/`$BMLOAD` QuickLoad pickers via `picker_support`; F58 menu writes stay trigger-free per source; `package_mod`/CREATEMOD not run; custom BMP icon fallbacks; wired via tools menus in Farm/Factory/Public/WorldMap (Item refs). |
| F59 | `CREATENEWPRODCHAIN` | dialog_tool | 76116 | 63 | `buildmenu_ui.rs` (+ `buildmenu.rs`) | native dialog/tool | `buildmenu_ui` 25 snapshot (live tree 31) (+ lib 1) | **L17:** `OUTPUTTRIGGERS` generated (`NEWPRODCHAINWRITEFILE` 76518–76545, `triggers::render_trigger_fragment` `AlwaysTrue` fragment, trigger GUID via `context.next_guid()`, `ActionUnlockAsset` unhide+unlock, stale ModOp cleanup/merge in backend) — the `triggers_xml = None` note is gone; `GuidAllocator` (L11); tier/`$BMLOAD` pickers in progress; BMP fallbacks; `$BMPBACK` z-order fixed; wired via tools menus. |
| F60 | `WORLDMAPPER` | editor_extra | 76877 | 64 | `worldmap_app.rs` / `form_data_extra.rs` (+ `worldmap.rs`, `pickers`, `history_ui`, `search_ui`, `html_ui`, `icon_ui`) | native editor | `worldmap_window` 1, `worldmap_app` 7 live (6 snapshot) | Release report 03:49 (11,911 B / 50 children); **Wave 7b DONE**; **WMDRAW painting ported** (`res/WorldMap.jpg` decoded to RGBA via `icon_ui::decode_image`, `worldmap_route_points` + `draw_worldmap_routes`, `set_image_rgba("$WMPIC", …)`; every `WMDRAW(...,1)` site redraws base map + flags; empty `$WMLIST` shows base map); **3 allowed `not_ported` call sites (4 matches incl. helper):** `Saving a session set (.7z, ZIPPACK)`, `Add Enbesan session (disabled in source)`, `Loading a session set (.7z, ZIPUNPACK)`; remaining gaps: Ctrl+drag route editing not wired (pump lacks mouse-move/drag events; waypoint editing via buttons + `test_add_route_point`), 2 static flag slots + 1 expedition slot instead of runtime-created controls, dynamic menu enable/disable + per-row/label colours, reduced `GETSESSIONNAME` prompt, `CROPSESSIONSHOT` not wired, no trigger refs. |
| F61 | `CROPSESSIONSHOT` | dialog_tool | 77910 | 21 | `cropsession_ui.rs` (+ `worldmap.rs` geometry) | native dialog/tool | `cropsession_ui` 3 | Dead-in-5.5 tool recreated; no `Anno1800.exe` check/`WinActivate`; desktop crop via GDI `BitBlt`; GDI+ preview blending/`CONTROLSETIMAGE` back image replaced by plain RGBA resize; `mapshot.bmp` only if `temp_dir` configured; writes only under configured writable app root, refuses shipped tree; not referenced by World Map editor. |
| F62 | `GETSESSIONNAME` | dialog | 78019 | 28 | `pickers.rs` (+ `worldmap.rs`) | native dialog/tool | `pickers` 13 | `$WMFLAGS` represented by `existing_names` slice; preview via `Resources`; synthetic names for anonymous controls; region-scoped lookup; never overwrites shipped `res/Sessions`; World Map uses native name prompt (not yet the F62 dialog). |
| F63 | `CREATEBUILDMENUGUI` | dialog_tool | 78260 | 62 | `buildmenu_ui.rs` (+ `buildmenu.rs`) | native dialog/tool | `buildmenu_ui` 25 snapshot (live tree 31) (+ lib 1) | Pager + markers + region fonts + real `500945` menu DB; allocator path kept (L11); `$LNEWMENUS` used rows painted via `listview_set_row_color`; per-row icons not painted; hold acceleration not timed; `$BTHELPGLOBAL` inert (as source); Wave 7b QUICKLOAD pickers in progress; `package_mod`/CREATEMOD not run; wired via tools menu in Farm/Factory/Public/WorldMap; original compiled tools menu omits Build Menu (dead in compiled original). |

---

> **Historical 03:20 snapshot below** — superseded by the Wave 7 update block at the top; current test counts are 80 lib snapshot (86 live tree at 17:58), Wave 7a 12 targets / 46 tests, Wave 7b 24 tests, and full-suite totals are pending close-out. The tables are preserved for the per-target 03:20 inventory.

## Summary statistics

### Forms by native status

| Status | Forms | Count | Inventory (mixed basis, see note) | Notes |
|---|---|---:|---:|---|
| native editor | F24 F31 F32 F33 F36 F37 F51 F52 F60 | 9 | 2,505 | all six main editors + Docklands + Research + World Map |
| native dialog/tool | F05–F09, F10–F23, F25, F27–F30, F35, F38–F48, F50, F54–F59, F61–F63 | 46 | 1,297 | all dialogs/tools/overlays/splashes incl. F10 item preview, F25 clone-farm-field, F61 crop-session shot (F49 is the helper row) |
| native helper | F26, F34, F49, F53 | 4 | 89 | GUILAYERED, shared Farm/Factory Extras (51* direct), INITHTML, GETUSERVALUE prompt |
| UDF example (non-app) | F01, F02, F03, F04 | 4 | 10 | AutoIt UDF example windows (documented non-app) |
| not native yet (placeholder) | — | 0 | 0 | none at snapshot: F10 landed 02:51 (`itempreview_ui.rs` 57,283 B 02:57:30, `itempreview_ui` 3 passed 02:56); F25/F61 landed 02:40/02:44 |
| **Total** | **F01–F63** | **63** | **3,901** | **63/63 covered: 59 native forms + 4 non-app UDF examples; no placeholder modules remain** |

Inventory basis note: **3,815** rows are full expanded instance totals on the 56 expanded forms
(six editors in `forms_expanded.json` = 2,108; 50 extra forms in `expansions_raw.json` =
`form_data_extra.rs` inventory_total = 1,707). The remaining **86** are direct-control call counts
for the seven non-expanded forms (F01–F04 = 10; F11 = 20 direct + 70 helper call sites; F34 = 51
direct + 17 helper call sites, also expanded as 60 shared `$FACTORYEXGUI` controls inside F36/F37;
F53 = 5 direct + 4 helper call sites). F34's 60 shared Extras controls are counted inside F36/F37
and again as 51 direct here, so category sums are not disjoint physical-control counts.

Extra form table status (`src/form_data_extra.rs`, 50 forms): **1,510 controls**, **147 skipped**
(`GIF` 1 [F05-I0001], `Obj` 1 [F49-I0010], `ListViewItem` 145), **6 menus / 44 items**,
inventory_total 1,707, reconciliation residual 0. All 5 `Group` rows are emitted as native
`Kind::Group` controls (F51-I0012, F52-I0035/F52-I0070, F54-I0015/F54-I0023); test
`form_tables_extra` 7 passed (re-run 03:09; generator byte-identical across two runs, see Method).

### Test targets and counts (snapshot 03:20)

- **Library unit tests:** `cargo test -p modtool-gui --lib` — **71 passed** (includes
  `quicksave` 3, `product_demand` 5, `search_ui` 6, `dialogs` 7, `html_ui` 5, `history_ui` 4,
  `item_app` 5, `pretty_xml` 9, `building` 2, `buildmenu_ui` 1, `choice`/`loader` 1 each,
  `demand_ui` 2, `emergency_ui` 3, `fertility_ui` 3, `form` 2, `guid_ui` 2, `ignore_ui` 2,
  `overlay_ui` 2, `split_ui` 3, `vehicle` 3). **Doctests:** 3 total — **3 passed** at 03:04–03:09
  (the `product_demand.rs:53` doc example was fixed at 03:02:48).
- **Integration targets: 57 targets, 347 `#[test]` functions** (no `#[ignore]`); all passed at
  their latest recorded runs through 03:09 (`product_demand` gained its 15th test at 03:07:29;
  re-run 15/15 at 03:09). The 18 editor integration targets (64 tests) were re-run green after
  the 02:49–02:50 editor edits: a 02:54 attempt failed at the `link.exe` stage with LNK1104 on
  `vehicle_app` due to concurrent cargo/locked executable (not a test assertion), and the retry
  passed all 18 targets. Editor files were touched again at 03:04–03:19 by wiring pass 4; a
  single post-pass full-suite re-run remains a close-out step.

| Target | Tests | Target | Tests | Target | Tests |
|---|---:|---|---:|---|---:|
| `building_model` | 5 | `building_parity` | 3 | `building_window` | 4 |
| `buildmenu_ui` | 21 | `choice` | 4 | `clonefarmfield_ui` | 4 |
| `collectguids_ui` | 6 | `createmod_ui` | 15 | `cropsession_ui` | 3 |
| `demand_ui` | 11 | `dialogs` | 14 | `docklands_app` | 5 |
| `docklands_window` | 3 | `effectlist_ui` | 5 | `emergency_ui` | 4 |
| `fertility_ui` | 3 | `finder_ui` | 8 | `form_tables_extra` | 7 |
| `guid_alloc` | 2 | `guid_ui` | 3 | `history_ui` | 6 |
| `html_ui` | 8 | `icon_ui` | 13 | `ignore_ui` | 3 |
| `infomsg_ui` | 5 | `item_app` | 3 | `item_window` | 3 |
| `iteminfo_ui` | 3 | `itempreview_ui` | 3 | `menu_ui` | 9 |
| `modman_ui` | 7 | `native_runtime_extras` | 5 | `native_runtime_fg_tips` | 2 |
| `native_window` | 3 | `overlay_ui` | 11 | `packaging` | 5 |
| `parity` | 6 | `pickers` | 13 | `product_demand` | 15 |
| `product_model` | 7 | `public_app` | 3 | `public_window` | 1 |
| `quickload` | 3 | `quicksave` | 16 | `research_app` | 3 |
| `research_window` | 2 | `search_ui` | 7 | `settings_ui` | 14 |
| `split_ui` | 4 | `tool_ui_workflows` | 5 | `translator_ui` | 5 |
| `trigger_output` | 6 | `trigger_ui` | 5 | `vehicle_app` | 5 |
| `vehicle_window` | 3 | `worldmap_app` | 4 | `worldmap_window` | 1 |

- **Total test functions at snapshot:** 347 integration + 71 lib unit + 3 doctests = **421
  passed** at latest recorded runs (03:09).
- **New/changed since 02:40, all re-run green through 03:09:** `clonefarmfield_ui` 4,
  `cropsession_ui` 3, `itempreview_ui` 3, `trigger_ui` 5 (re-run 03:01/03:06),
  `product_demand` 15 (re-run 03:09), `quicksave` 16, `choice` 4, `search_ui` 7 (re-run 03:02),
  `native_runtime_fg_tips` 2, `infomsg_ui` 5, `trigger_output` 6, `tool_ui_workflows` 5,
  `native_runtime_extras` 5, `fertility_ui` 3, `form_tables_extra` 7, `research_window` 2,
  `docklands_window` 3 (consistency run 03:09); lib 71; doctests 3; the 18 editor integration
  targets / 64 tests re-ran green after the 02:49–02:50 edits (before the 03:06–03:19 pass-4
  edits).

### Evidence on disk (`crates/modtool-gui/evidence/`)

- `tool-ui-evidence.md` **exists** — 72,413 B, doc sync 03:11:26: full refresh after the last
  form modules and helper targets landed; summary of **36 GUI tool/runtime targets / 269 passed**
  (22 baseline 183 + 14 additional 86), lib 71, doctests 3/3, engine `modtool-features` 414,
  `modtool-mods` 85. Records `product_demand` 15 integration + 5 lib, doctest fixed,
  F10/F25/F61 landed, `trigger_ui` 5, row-colour helper adoption resolved via
  `listview_set_row_color`/`set_topmost`/`set_fg_color_var`/`ensure_tip` (per-row ListView
  icons/image lists remain unported), and `FORM_COVERAGE.md` at the 03:05 snapshot (57 targets /
  346 tests; now 57 / 347 here). It flags the debug `modtool-cli` integration tests/`doctor`
  stack-overflow after concurrent 03:02–03:04 CLI edits (last green debug run 27 at 02:54),
  while `verification.txt` 03:07 records the **release** CLI smoke (`target\release\modtool.exe
  doctor --json` exit 0, 16 feature flags) passing — CLI owner still working on the debug issue.
  Its detailed per-module rows keep original notes where not refreshed.
- `verification.txt` — 19,650 B, refreshed by another agent at 03:07:54: preserves the base 22:08
  section, wave-2/3 editor block and 02:53 wave-4/5 block; appends
  `=== release build + release-binary editor evidence (2026-12-29 03:07 -06:00) ===`: release
  build exit 0 (built 03:04:11, 0 warnings), 7 release editor reports match debug counterparts
  line-for-line after normalizing only `load_ms`, `release-native-report-summary.txt` added,
  release CLI smoke (`doctor --json`, `features --help`) exit 0 with 16 feature flags; current
  test results ~03:06: doctests 3 passed, lib 71 passed, targeted 10 targets / 64 passed (incl.
  `product_demand` 15, `trigger_ui` 5, `itempreview_ui` 3, `clonefarmfield_ui` 4,
  `cropsession_ui` 3, `infomsg_ui` 5, `quicksave` 16, `trigger_output` 6,
  `native_runtime_extras` 5, `native_runtime_fg_tips` 2). Earlier in-body sections still carry
  the superseded 02:53 in-progress notes (F10 placeholder, `trigger_ui` compile failure,
  `product_demand` no integration target) and the old 02:40 `FORM_COVERAGE.md` reference; they
  are preserved history.
- Editor reports: six non-Product debug reports regenerated 02:46 post-Group-flip —
  `native-report-item.txt` (74,880 B), `native-report-vehicle.txt` (37,621 B),
  `native-report-public.txt` (43,776 B), `native-report-docklands.txt` (37,123 B, 219 children /
  216 controls / 12 skipped / 1 native Group), `native-report-research.txt` (24,688 B, 94
  children / 93 controls / 12 skipped), `native-report-worldmap.txt` (11,911 B). Seven release
  reports generated 03:04 (`release-native-report-{product,item,vehicle,public,docklands,research,
  worldmap}.txt`) match their debug counterparts line-for-line (normalized `load_ms`), with
  `release-native-report-summary.txt` (03:05). Product debug reports (`native-report.txt`
  29,446 B from 22:07, `-de`, `-manual-guid`, `-switch`) and farm/factory reports
  (`native-report-farm*.txt`, `native-report-factory*.txt`, 22:56) predate the latest waves and
  should be regenerated with the final debug binary. Building interaction/export/UIA logs,
  `uia-controls.tsv`, `uia-summary.txt` remain on disk.

---

> **Historical 03:20 table** — Wave 6/7 modules (`startup.rs`, `model_viewer.rs`, `picker_support.rs`, `catalog_query.rs`, `trigger_ui.rs`, `html_ui.rs` shared help, `overlay_ui.rs` DESATURATEGUI, `quicksave_form`, `search_ui`, `createmod_ui` gaps, `icon_ui`/`icons` blend helpers, `native.rs` ListView RGBA image + path/DDS image APIs) are described in the Wave 7 update block at the top and in `PORT_MATRIX.md` §1.1.

## Reusable support modules (not forms)

| Module | Role | Tests / pass counts | Status at snapshot |
|---|---|---|---|
| `native.rs` / `form.rs` | Win32 runtime + form-spec/style layer; explicit `BS_AUTO3STATE` checkbox styles, tri-state `set_check_state`/`check_state`, ListView per-row background colours via NM_CUSTOMDRAW, `set_topmost`/`is_topmost`, dynamic control foreground colour (`set_fg_color_var`/WM_CTLCOLOR*), runtime tooltip registration (`ensure_tip`/`update_tip`), `pump_messages` key forwarding to Edit/ComboBox, ComboBoxEx32 `CBEM_*` fix | `native_runtime_extras` 5 passed; `native_runtime_fg_tips` 2 passed (dynamic FG colour + runtime tooltips; fixed 02:52); lib `form` 2 passed; `native_window` 3 (editor window, green 03:02 after 02:49–02:50 edits) | Passing (`native.rs` 102,225 B 02:48:19); older tool modules use local/basic tooltip text until wired to `ensure_tip` |
| `quicksave.rs` | `<ModTool>` SAVEMODTOOLDATA/LOADMODTOOLDATA, DEFSAVE/DEFLOAD `.quick` files + ListView sidecars, SAVELANGUAGES, ADDTHISTEXT | `quicksave` 16 passed; lib `quicksave` 3 passed | Implemented (86,884 B 02:40:45). `quicksave::` is referenced by Product/Farm-Factory/Item/Public/Vehicle (`app.rs`/`building_app.rs`/`item_app.rs`/`public_app.rs`/`vehicle_app.rs`, 2 refs each) **only** for the `BTRELOAD` quick-sandbox clear (`QuickSaveWorkspace::new` + `clear_quick_files`); full `<ModTool>` SAVEMODTOOLDATA/LOADMODTOOLDATA, `.quick` save/load and SAVELANGUAGES/ADDTHISTEXT wiring in editor load/save/switch paths remains pending; Research/WorldMap/Docklands have no references |
| `trigger_output.rs` | OUTPUTTRIGGERS / MODCREATETRIGGER / IMPORTTRIGGERS / FINDTRIGGERS backend | `trigger_output` 6 passed | Implemented (55,970 B 02:28:01); referenced by 6 editors (Product, Farm/Factory, Item, Public, Vehicle, Research; 9–18 refs) with `trigger_ui` for trigger find/import and trigger state/UI sync. Editor `OUTPUTTRIGGERS` export remains pending (`item_app`/`vehicle_app` exports still note trigger XML output not written; F59 `triggers_xml = None`); Docklands/World Map have no references |
| `trigger_ui.rs` | Wave 5C trigger picker/import UI helpers over `trigger_output` + F09 `QuickChoice` + F08 `FileDlgDialog` (FINDTRIGGERS chooser, `$BTFINDTRIGGER`/`$BTIMPORTTRIGGER` flows, `HANDLETRIGGERRADIO` sync) | `trigger_ui` 5 passed (tests 57,447 B 02:58:35; passed 03:01/03:06) | Implemented (51,005 B 02:58:41) and tests green; wired into Product, Farm/Factory, Item, Public, Vehicle and Research (`trigger_ui::` 4 refs each, including `resolve_triggers_with_picker`, `trigger_import_candidates`, `pick_trigger_import`); Product `$BTFINDTRIGGER`/`$BTIMPORTTRIGGER` wired. Docklands/World Map have no references; gaps: 460×220 widened chooser, formatted row labels, cancel returns `None`, import lists trigger definitions/cache rows in `QuickChoice` instead of QuickLoad catalog, FILEDLG only immediate folder, synthetic cache import outcomes, role titles inferred, `message_box` error reporting |
| `product_demand.rs` | `PopulationDemandEditor` for Product `$PRODPOP*`/`$DEFPOPULATION` demand panel (needs files, values, consumer add/delete/reset, category rules, demand data plan, preview glue) | `product_demand` 15 passed (tests 113,304 B 03:07:29; re-run 03:09); lib `product_demand` 5 passed; doctest fixed at 03:02:48 (3/3 doctests pass 03:04–03:09) | Implemented (107,642 B 03:02:48), tests/doctest green; wired into Product `app.rs` 03:13:17 (`$DEFPOPULATION` → non-modal demand preview, `$PRODPOP_*` consumer picker/delete/reset/rate handlers, `render_demand_rows` paints row colours via `listview_set_row_color`); visual overlays/mouse-release wait omitted, no dedicated editor-level demand evidence report yet |
| `tool_ui_workflows.rs` (test suite) | Cross-module workflows across F48 effect list, F54 filter, F56 translator, shared dialogs/pickers, YESNO composition | `tool_ui_workflows` 5 passed | Passing |
| `packaging.rs` | Packaging helpers used by CREATEMOD and tools | `packaging` 5 passed | Passing |
| `guid_alloc.rs` | GUID allocation helpers | `guid_alloc` 2 passed | Passing |
| `tools/gen_form_data_extra.py` → `form_data_extra.rs` | Generates the 50-form extra table (1,510 controls, 147 skipped, 6 menus / 44 items, inventory_total 1,707) | `form_tables_extra` 7 passed (re-run 03:09) | Verified byte-identical across two consecutive runs at 03:08:20 and to the pre-run tree file: 1,018,993 B, SHA-256 `5980F658202CE0AD11ACBC7C05692CD02ABD92D0475A19B870E31DF5A9BDB4E9`; generator rewrites identical bytes (mtime 03:08:20) |

Editor model/engine helpers `product.rs`, `vehicle.rs`, `building.rs`, `pretty_xml.rs`,
`loader.rs`, `texts.rs`, `resources.rs` are covered through the editor targets in the matrix and
the 71 `--lib` unit tests (see breakdown above).

---

> **Historical 03:20 snapshot — superseded by the Wave 7 update block at the top and `PORT_MATRIX.md` §3/§4.2.** In particular: editor notices are **24 `not_ported(` pattern matches (19 call sites, 3 allowed WorldMap)** at 17:50–17:58, not 134; F10/F25/F48/QuickPreview are now wired/in progress; F49 native help is adopted in 9 tool suites (69 tests) + editors with styled HTML in progress; trigger target pickers, in-process model viewer, catalog queries, QuickLoad/F53/F59/F38 progress/F14 overlays/F50 help/`<ModTool>` export/trigger fragments are implemented (see Wave 7 block); `HISTADDTHIS` recording and F14/package_mod save-flow wiring remain pending.

## Honest remaining gaps (snapshot 03:20)

1. **No placeholder forms remain, but the last three modules are not wired into editors:**
   F10 `itempreview_ui.rs` (57,283 B, 02:57:30; `tests/itempreview_ui.rs` 23,677 B, 02:54:44;
   `itempreview_ui` 3 passed 02:56, re-verified in the 03:06 targeted run), F25
   `clonefarmfield_ui.rs` (36,607 B, 02:57:41; 4 passed) and F61 `cropsession_ui.rs` (40,572 B,
   02:57:40; 3 passed) are real native modules. None is referenced by an editor (`app.rs`,
   `building_app.rs`, `worldmap_app.rs`, etc. contain no `itempreview_ui::`,
   `clonefarmfield_ui::` or `cropsession_ui::` calls at snapshot). F10's quick-load preview
   strip/model viewer and F25's Farm-editor control updates/PICKUPMODS cache import are
   caller-side; F61 was dead in 5.5 and has no `Anno1800.exe` guard/`WinActivate`.
2. **Definition of done #1:** all 63 forms are covered by native modules (59) or documented
   non-app UDF examples (F01–F04); no placeholder files remain. Remaining close-out work is a
   post-pass full-suite run, final debug report regeneration (Product/farm/factory), final
   release rebuild, and in-game validation.
3. **Definition of done #2 — editor integration wiring still partial:**
   - Tool-menu items wired across all editors: MOD composer/manager (`$M_DEFMODMAN`/
     `$M_DEFCOMPOSE`), fertility (`$M_DEFFERTILITY`), global settings (`$M_DEFGLOBAL`), world
     map (`$M_DEFWORLDMAPPER`), GUID manager (`$M_DEFGUIDMGR`), emergency
     (`$M_DEFEMERGENCY`), ignore mods (`$M_IGNOREMODS`), splitter (`$M_DEFSPLITTER`), icon
     library (`$M_DEFICONLIB`), about (`$M_DEFSETTINGS`).
   - Product `app.rs` (edited through 03:19:02, 148,495 B, still changing) routes `$BTDONATE` →
     About, `$BTTRANS` → Translator, `$DEFXMLSEARCH` → F54, `$BTICON` → icon chooser; pass 4
     added `$DEFPOPULATION`/`$PRODPOP_*` → demand preview/editor (`product_demand.rs` +
     `demand_ui.rs`), `$BTFINDTRIGGER`/`$BTIMPORTTRIGGER` → trigger find/import
     (`trigger_ui.rs`/`trigger_output.rs`), and `$M_HIST_DEL`/`$M_HIST_SHOW` → history panel
     (`history_ui.rs`). Remaining honest `not_ported(...)` notices in Product `app.rs`
     (10 call sites at 03:19): object-ID chooser cache, `$BTFINDER`, `$BTFINDERCUR`,
     producer/consumer list (2), warehouse icon grid, `GENICONLIB` when app dir is missing, help
     viewer (`INFOBOX`) (2), QUICKLOAD import-dialog error path. Other editors still carry
     notices (call sites at 03:19: building 25, item 28, public 24, vehicle 21, research 14,
     docklands 3, worldmap 9) and need the same audit; wiring pass 4 was still touching editor
     files at 03:19.
   - **QUICKLOAD picker wiring in editors/tools** is partial: `menu_ui`/`buildmenu_ui`/
     `emergency_ui`/`modman_ui`/etc. expose picker request seams or honest notices for some
     tiles/objects; Farm/Factory/Product have QUICKCHOICE/QUICKLOAD wired for several fields, but
     not every AutoIt call site is connected yet.
   - **Demand editing:** `product_demand.rs` (`PopulationDemandEditor`, 107,642 B 03:02:48;
     15 integration tests + 5 lib tests passing at 03:09; doctest fixed at 03:02:48, 3/3
     doctests pass 03:04–03:09) and `demand_ui.rs` (F57 panel, 11 tests) are wired into Product
     `app.rs` (pass 4, edited through 03:19:02): `$DEFPOPULATION` → non-modal demand
     preview, `$PRODPOP_*` consumer picker/delete/reset/rate handlers, `render_demand_rows` paints
     row colours via `listview_set_row_color`. Visual overlays/mouse-release wait stay omitted;
     no dedicated editor-level demand evidence report yet.
   - **Quick-save/persistence:** `quicksave.rs` (86,884 B; `<ModTool>` SAVEMODTOOLDATA/
     LOADMODTOOLDATA, `DEFSAVE`/`DEFLOAD` `.quick` files + ListView sidecars, `SAVELANGUAGES`,
     `ADDTHISTEXT`; 16 integration + 3 lib tests) is implemented. Product/Farm-Factory/Item/
     Public/Vehicle reference `quicksave::` only for the `BTRELOAD` quick-sandbox clear
     (`QuickSaveWorkspace::new` + `clear_quick_files`, 2 refs each; helpers touched 03:06);
     full save/load/switch/export wiring remains pending (Research/WorldMap/Docklands have no
     references).
   - **Trigger output/import/finder:** `trigger_output.rs` (55,970 B; 6 tests) and
     `trigger_ui.rs` (51,005 B 02:58:41; `trigger_ui` 5 tests passing at 03:01/03:06) are wired
     into Product, Farm/Factory, Item, Public, Vehicle and Research (`trigger_ui::` 4 refs each,
     including `resolve_triggers_with_picker`/`trigger_import_candidates`/`pick_trigger_import`;
     `trigger_output::` 9–18 refs); Product `$BTFINDTRIGGER`/`$BTIMPORTTRIGGER` are wired.
     Editor `OUTPUTTRIGGERS` export remains pending (`item_app`/`vehicle_app` exports still note
     trigger XML output not written; F59 `triggers_xml = None`); Docklands/World Map have no
     trigger_ui/trigger_output references.
   - **History panel:** `history_ui.rs` (6 tests + lib 4) is referenced at 03:19 by
     Product/Farm-Factory/Item/Public/Vehicle (`history_ui::` 4 refs each) and World Map
     (3 refs); Product `$M_HIST_DEL`/`$M_HIST_SHOW` calls `open_history_dialog()`. Product
     `$BTFINDERCUR` still shows the history notice; `$BTHFINDER`/`$G_PREFER_MODS` remain
     editor-side.
4. **Definition of done #3/#4 — docs, backends, verification:**
   - Backends are ported and tested, incl. `icons.rs` (10 tests) and `modmanager.rs` (13 tests);
     `PORT_MATRIX.md` body still describes many tool forms as "not started/table only" (only its
     top update log is current); `docs/IMPLEMENTATION_STATUS.md` is stale for the latest waves;
     clippy/fmt/full-workspace/release evidence for the newest wave is tracked by the lead
     (concurrent agents occasionally cause transient compile errors and link contention).
   - `evidence/tool-ui-evidence.md` (72,413 B, 03:11:26) and `evidence/verification.txt`
     (19,650 B, 03:07:54) were refreshed by other agents: `tool-ui-evidence` reports 36 GUI
     tool/runtime targets / 269 passed, lib 71, doctests 3/3, and flags an in-flight debug
     `modtool-cli` stack-overflow/regression after 03:02–03:04 CLI edits (last green debug 27 at
     02:54) while `verification.txt` 03:07 records the release CLI smoke passing;
     `verification.txt` appends the 03:04 release build and release-binary editor reports
     matching debug reports line-for-line (normalized `load_ms`). Both still describe
     `FORM_COVERAGE.md` as the 03:05 snapshot (57 targets / 346 tests); this 03:20 refresh is
     current (57 / 347, `product_demand` 15). `tool-ui-evidence` also notes the row-colour
     helper-adoption resolution (see item 5).
   - Six non-Product debug editor reports were regenerated 02:46 post-Group-flip; seven release
     reports (incl. Product) + `release-native-report-summary.txt` were generated 03:04–03:05
     and match debug reports line-for-line after normalizing `load_ms`. Product debug reports
     (`native-report.txt` etc.) and farm/factory reports still predate the latest waves and
     should be regenerated with the final debug binary.
   - **Test health at snapshot:** all recorded tests are green — lib 71 passed; 57 integration
     targets / 347 tests passed at latest recorded runs (`product_demand` 15 at 03:09;
     `form_tables_extra` 7, `research_window` 2, `docklands_window` 3 at 03:09; the 18 editor
     targets / 64 tests green at ~03:02 before the 03:06–03:19 pass-4 edits); doctests 3/3 passed
     at 03:04–03:09. Remaining close-out work: a single post-pass full-suite run (editor files
     were still being touched at 03:19), clippy/fmt/release close-out, final debug report
     regeneration, and the CLI debug regression noted in `tool-ui-evidence` (outside GUI).
5. **Runtime / fidelity limits (honest approximations):**
   - **ActiveX/IE:** F49 `INITHTML` renders shipped help HTML as plain text in a real read-only
     `EDIT` (no IE/WebView, no HTML/CSS rendering); `Website`/`SHOWVIDEO` only `ShellExecuteW`
     URL commands when explicitly invoked.
   - **GIF/animation:** F05 `wheel.gif` is skipped (`Kind::GIF` unsupported; `image` crate build
     has no GIF decoder); F45 fill animation and `DESATURATEGUI` hue/sat effect are not drawn
     (parent still disabled/re-enabled); splash/wait/progress are non-blocking with no `Sleep`
     simulation.
   - **ListView per-row colours/icons:** the helper-adoption pass (02:42–02:54) now paints rows
     via `native.rs::listview_set_row_color` in `choice` (`$QPICKLIST2` mod-range GUIDs),
     `pickers` (`$QPICKLIST2` mod rows), `history_ui` (`$LHHISTORYLIST`), `ignore_ui`
     (`$LIGNORELIST`), `modman_ui` composer (`$LPACKAGES`), `buildmenu_ui` (`$LNEWMENUS`) and
     Product `$PRODPOP_LRESIDENTSLIST` (`app.rs`) — covered by tests. Per-row ListView image
     lists/icons (`LVSETIMAGE`, `lv_mod.bmp`, `row_icon` metadata in modman/guid/etc.),
     `iteminfo_ui` PNG icon and `menu_ui` per-row dimming/icons remain unsupported/unpainted.
   - **Packaging/external tools:** no AutoIt/.NET/7-Zip/`WatchDog.exe`/`AssetFix.exe`/
     `CreateCache.exe`/`AssetSplit.exe`/`ModelView.exe` processes; composition/XML patching run
     in-process; legacy `.7z` archives are listed/deletable with honest notices; F29
     `MODBACKUP`/`MODDELETE` cache cleanup, F14 legacy `modinfo.Json` and F59 `OUTPUTTRIGGERS`
     are omitted.
   - **Dialogs/overlays & runtime extras:** dynamic control foreground colour
     (`set_fg_color_var`, WM_CTLCOLOR*) and runtime tooltip registration (`ensure_tip`/
     `update_tip`) are now implemented and both `native_runtime_fg_tips` tests pass; older tool
     modules keep placeholder/local tooltip text until wired. GDI+ dimming/cursor effects,
     `CURSORWAIT`, drag subclass outside pictures and modal key interception (local pumps
     because `native::pump_messages` still intercepts key events) remain approximations;
     stay-on-top uses ownership or `set_topmost`.
   - **Dead/unreachable AutoIt forms:** F30 `SHOWITEMINFO`, F35 `CREATEMENUGUI`, F46
     `MODCOLLECTGUIDS` and F61 `CROPSESSIONSHOT` (zero callers in 5.5) are recreated honestly
     as native windows/workflows; F30's custom PNG icon is not painted by the `res/`-only bitmap
     runtime; F55 template lookups are empty because the shipped `_tAll` cache is absent.
   - **F29 fertility (fixed):** all 112 boxes are now native `Kind::Checkbox`; the 28 Africa
     boxes carry explicit `style_value = 6` (`BS_AUTO3STATE`) instead of the earlier
     `Kind::Button` workaround; `native_runtime_extras` covers explicit checkbox styles.
   - **Fresh modules F10/F25/F61 (deviations):** F10 replaces GDI+ icon blending with Rust RGBA
     blending/resizing (fallback icon reported, quick-load strip/model viewer not wired); F25
     disables the parent instead of `DESATURATEGUI`, skips PICKUPMODS cache import and per-row
     colour 16384; F61 uses a GDI desktop `BitBlt` and plain RGBA resize, has no Anno 1800
     process check/`WinActivate`, writes `mapshot.bmp` only when `temp_dir` is set, and writes
     only under a writable app root (refuses the shipped tree).
   - **F60 world map:** route polyline/marker drawing (WMDRAW) and Ctrl+drag waypoint mouse
     editing are not painted/wired (draw-plan data in reports; waypoint editing via buttons);
     only 2 static flag slots + 1 expedition slot exist because `NativeForm` has no runtime
     control-creation API; full `GETSESSIONNAME` and session-set 7-Zip packaging are not ported.
   - **F53 GETUSERVALUE:** only the single-input prompt subset (`app::build_prompt`) is ported;
     the combo/multi-value branch is not.
6. **Definition of done #5:** in-game loading validation on the user's machine is still pending
   (human-only step).

---

## How to reproduce

Run from `C:\Users\vadim\Desktop\ModTool_5.5` (PowerShell):

```powershell
# Wave 7 snapshot: `$env:MODTOOL_OFFSCREEN_UI='1'` parks test forms off-screen (test/evidence only).
# Last recorded full run 03:50: 57 integration targets / 347 tests + lib 72 + 3 doctests = 422 passed;
# live tree 17:58 (not re-run): 65 targets / 468 #[test] + 86 lib #[test] — agents mid-edit; final close-out pending.
cargo test -p modtool-gui

# Library unit tests only (80 passed at last Wave 7 snapshot; 86 #[test] functions in src live at 17:58; moving)
cargo test -p modtool-gui --lib

# Doctests (3 at snapshot: 3 passed at 03:04–03:09 after the product_demand.rs:53 fix)
cargo test -p modtool-gui --doc

# Individual targets (fast; examples used for this snapshot)
cargo test -p modtool-gui --test form_tables_extra      # 7
cargo test -p modtool-gui --test parity --test native_window --test product_model
cargo test -p modtool-gui --test building_parity --test building_window --test building_model
cargo test -p modtool-gui --test item_app --test item_window --test vehicle_app --test vehicle_window
cargo test -p modtool-gui --test public_app --test public_window
cargo test -p modtool-gui --test docklands_window --test docklands_app --test research_window --test research_app
cargo test -p modtool-gui --test worldmap_window --test worldmap_app
cargo test -p modtool-gui --test clonefarmfield_ui --test cropsession_ui --test itempreview_ui  # 4 + 3 + 3
cargo test -p modtool-gui --test choice --test quickload --test dialogs --test pickers
cargo test -p modtool-gui --test infomsg_ui --test native_runtime_extras --test native_runtime_fg_tips
cargo test -p modtool-gui --test quicksave --test trigger_output --test trigger_ui --test tool_ui_workflows
cargo test -p modtool-gui --test product_demand --test demand_ui  # 15 + 11
cargo test -p modtool-gui --test form_tables_extra --test research_window --test docklands_window  # 7 + 2 + 3

# Regenerate the 50-form table (verified idempotent 03:08:20: 2 runs byte-identical, SHA-256 5980F658…, 1,018,993 B; writes src/form_data_extra.rs)
python crates/modtool-gui/tools/gen_form_data_extra.py

# Other generators (base form tables / translation dictionary)
python crates/modtool-gui/tools/gen_form_data.py
python crates/modtool-gui/tools/gen_translations.py
```

If `cargo` fails with an error in a file outside `crates/modtool-gui/FORM_COVERAGE.md`'s scope
while parallel agents are editing, wait ~10 s and rerun; transient compile errors observed at
snapshot (02:36, 02:45, 02:49) and a link contention failure (`link.exe` LNK1104 on `vehicle_app`
at 02:54) came from concurrently edited modules/processes, not from test failures.
