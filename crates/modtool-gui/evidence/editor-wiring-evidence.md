# Editor wiring evidence — native tool/dialog UIs in the 9 editor apps

> **Wave 7/8 refresh banner (2026-12-29 ~19:12 -06:00; live tree sampled 19:00–19:12).** Everything below the horizontal rule *"Historical snapshot (03:10:13 …)"* is the **Wave 2 / Wave 7a-early snapshot** (03:10:13 source read; pass-5 and 03:22 post-snapshot notes at the end) and is **superseded** by the current-state tables immediately below. Later **Wave 7a** (5 main editors), **Wave 7b** (Docklands / World Map / Research), **Wave 7c/8** wiring, cross-editor GUID handoff, F14/F53/F49/F11/F59/F44 fixes, P0/P1 defect fixes and docs updates changed nearly every number below: editor notices went from 134 call sites (03:20) to **24 pattern matches = 19 call sites + 5 helper definitions**; startup, quick-save, cross-editor handoff, model viewer, catalog queries, F14 `CREATEMOD`, history recording, exit cleanup, GIF wheel, styled F49 HTML and QuickLoad/QuickChoice fidelity are now wired or landed in the live tree. The historical content is kept as an audit trail only.
>
> Do **not** cite the historical §0–§6 tables for current status; use the tables below and `PICKER_WIRING_PLAN.md`, `PORTING_REPORT.md` §14, `PORT_MATRIX.md` §1/§3, `FORM_COVERAGE.md` Wave 7 block and `docs/PORT_GOAL.md` (~19:00 snapshot).

## Current state (live tree at 2026-12-29 ~19:12 -06:00; NOT a final verification run)

**Snapshot:** live working tree sampled 19:00–19:05 -06:00 while Wave 7c/8 agents were still editing the five main editor files (`app.rs`, `building_app.rs`, `item_app.rs`, `vehicle_app.rs`, `public_app.rs` were written again at 19:10:23–19:10:31; their notice line numbers shifted repeatedly between 18:57 and 19:11 — `app.rs` +33 lines, the others +1–11). Counts below are **test-function (`#[test]`) counts and `Select-String` reference samples**, not test-run results. The last recorded full run remains the **03:50 close-out**: 72 lib + 57 integration targets / 347 tests + 3 doctests = **422 passed**, fmt/clippy clean, release build 03:49. **Final Wave 7 close-out is PENDING**; `evidence/verification.txt` (03:50, 25,226 B), `evidence/release-native-report-*.txt` (03:49) and `evidence/distribution-integrity.txt` (03:10) all predate Wave 6/7/8.

### Verified facts (live 19:00–19:05 -06:00)

| Fact | Live value | Evidence |
|---|---|---|
| Editor `not_ported(` snapshot (19:05:04; same counts at 19:00 and 19:03) | **24 pattern matches = 19 `.not_ported(...)` call sites + 5 helper definitions** — Product 3 (2), Farm/Factory 6 (5), Item 3 (2), Vehicle 8 (7), Public 0, Docklands 0, Research 0, World Map 4 (3, **allowed**) → **16 real remaining call sites + 3 allowed** | `Select-String not_ported(` on the 8 editor sources; helper defs at `app.rs:3850`, `building_app.rs:3105`, `item_app.rs:4226`, `vehicle_app.rs:2706`, `worldmap_app.rs:2784` |
| Cross-editor GUID handoff | `app::request_load_guid` (`app.rs:759`) → process-global `PENDING_LOAD_GUID`; `app::take_pending_load_guid` (`app.rs:770`) consumed in `app::run` (`options.guid = take_pending_load_guid()`, `app.rs:1597`); `cross_editor_kind_for_guid` (`app.rs:954`) + `template_for_guid`/`template_editor_kind` map a GUID template (catalog or `_tAll` fallback) to one of the five main editors; **used by all 8 editors** (refs `request_load_guid`: Product 4, Farm/Factory 1, Item 1, Vehicle 1, Public 1, Docklands 4, Research 5, World Map 4; `cross_editor_kind_for_guid`: Product 2, other 7 editors 1 each, Research 2) | grep refs 19:03; `docklands_app.rs:1560–1635` handoff path; used from Finder, related-items results and `IMPORTOBJECT` (`LOADOBJECT`) |
| `search_ui` (F54) | **12** integration tests (+ lib 6) — full 2-value combo preset prompt via `dialogs::get_user_value` + QuickLoad `#_gFilter` result picker over sandbox `_gFilterObjects/xml.list` with preview; wired F8 in 7 editors + Docklands | `tests/search_ui.rs` 12; `src/search_ui.rs` lib 6 |
| `startup` | **18** integration tests (+ 2 lib unit) — `plan_startup`/`run_startup`, RDA/DDSTOPNG/legacy split/cache orchestration, `run_intro_step`/`apply_intro_setting` (INSTALLINTRO), `init_valid_assets`, `get_used_guids_from_cache`, `load_global_images`, `load_session_names`, `copy_global_mods`, `restore_global_build_menu_org`; wired in `app::run` (`startup::` 7 refs, `run_startup` 5, `startup_due`/`--skip-startup`) | `tests/startup.rs` 18; `src/startup.rs` 2 |
| `settings` / `settings_ui` | `modtool-features::settings` **57** tests; GUI `settings_ui` **20** tests (F16/F43/F44 + `AboutOutcome`/`restart_requested`/`needs_restart`, `UNDERSCOREMODS` via `execute_underscore_mods`, `RELEASEUNUSEDGUIDS` via `execute_release_unused_guids` + `<n> GUIDs released.` + atomic `Temp/guids.cache`, `CREATETEMPMENU` via `create_temp_menu`, shipped-tree guard `path_in_shipped_distribution`/`SettingsError::ShippedTree`) | `tests/settings.rs` 57 (18:38); `tests/settings_ui.rs` 20 (18:46) |
| World Map / Research / Docklands | **29 tests** total: `worldmap_app` 8 + `worldmap_window` 1 = 9; `research_app` 8 + `research_window` 2 = 10; `docklands_app` 7 + `docklands_window` 3 = 10 | `tests/*.rs` live 19:05 |
| `buildmenu_ui` / `menu_ui` | `buildmenu_ui` **33** tests (+ lib 1): F58/F59 unhook through real F09 `QuickChoice` (`Remove from these menus`, 400×300, sorted, checkboxes, `unhook_menu` per selected menu GUID, `This submenu is currently not in use`), PNG-only icon dialog filter + `apply_icon_file_dialog`, `$BTHELPGLOBAL` confirmed inert, packaging confirmed not in source, all five F58/F59/F63 QUICKLOAD pickers wired to F07 flattened dialog (one object per click); `menu_ui` 16 tests | `tests/buildmenu_ui.rs` 33 (18:25); `tests/menu_ui.rs` 16 |
| Anno Mod Loader 2026 compatibility | **DONE** — `modtool-mods` **96** tests (82 integration + 13 src + 1 doctest), CLI **30** tests (4 unit + 10 `tests/cli.rs` + 16 `tests/features.rs`). `modinfo.rs`/`check.rs` updated 18:32: `Development { Dependencies, DeployPath, Bundle }` + deprecated aliases `OptionalDependencies`/`out`/`bundle` (parse-merged, canonical serialization, default `${annoMods}/${modName}`, `expand_deploy_path`); 24 `ANNO_1800_DLC_IDS` (117-only excluded) with lenient `DlcDependant::Invalid` + `modinfo_dlc_invalid` warning; `GuidRanges` `creator_key` matching, special-purpose rows, registered sub-safe-range owners allowed, `GuidRegistryMode::{Live, Snapshot}`, bundled snapshot synced to live `master/1800/guids.md` (`EE8409FE…291A4F`, Simon-SAH row added), declaration validation (`guid_declaration`); 2026 check rules/warnings (`modinfo_non_utf8`, `path_format`, `xml_syntax`, `xml_comment`, `modop_type`, `include_file`/`include_path`/`file_read`, `modops_warning`, `modinfo_unknown_field`, `complete`/`skipped`); CLI `mods check [--guid-registry/--no-guidranges] [--warnings-as-errors] [--json]` + JSON `summary`; docs `_research/guid-ranges/1800-guids.md`, `_research/validation/modinfo_guidranges.md` (27,074 B, 18:47) | `tests/modinfo.rs` 15, `tests/check.rs` 8, `tests/guid_registry.rs` 6; `modinfo.rs`/`check.rs` mtime 18:32; `tests/cli.rs` 10; `docs/PORT_GOAL.md` Wave 7c/8 update (~19:00) |
| CLEANSTRING parity | **Fixed / verified** — `.`→`_` runs before the dead `.replace(".xml", "")` in both `translation::clean_string` and `editors::clean_string` (AutoIt `CLEANSTRING` 44131–44182); `Icon.xml` → `icon_xml` (`$LOW = 1`) / `Icon_xml` (`$LOW = 2`), never `icon`/`Icon`; `translation` **22** tests, `editors` **44** tests; tests `text_cleanup_and_clean_string_helpers` (`tests/translation.rs:1356`) and `clean_string_modes_keep_xml_and_match_autoit_order` (`tests/translation.rs:1415`); `editors.rs` deviation 17 documents parity | `src/translation.rs:119–127,786–900`; `src/editors.rs:185–190`; `tests/translation.rs` 22 (18:31) |
| F14 `CREATEMOD` in editor exports | **Wired in 5 main editors** (live 19:11; Wave 7b/P0 in progress): `createmod_ui::open_create_mod` in `$DEFEXPORT` — refs `open_create_mod` Product 3, Farm/Factory 2, Item 3, Vehicle 2, Public 2 (`createmod_ui::` 13/7/8/7/7); `CreateModRequest` built from live model (`build_create_mod_request` + `test_last_create_request`); `--auto-save` keeps raw ModOps XML; Research/Docklands package via `package_mod`; World Map validated XML export. Product `ASKOVERWRITE` `_aw` suffix defect fixed in the dialog (checks final suffixed folder, `MODGETGUID` → `MODDELETE` wrapper cleanup before replace) | `app.rs:4451`; `building_app.rs:3561`; `item_app.rs:4821`; `vehicle_app.rs:3044`; `public_app.rs:5135`; module headers |
| History recording / quick-save / exit | Persistent `modtool_features::history::History` + `history.add` on load in Product (2 refs), Farm/Factory 2, Item 2, Vehicle 2, Public 2, World Map 1; Research has no history per source (`CHECKHISTORY` returns immediately for `$RESEARCHGUI`, `research_app.rs:2165`), Docklands none. `$BTFINDERCUR` opens `history_ui::open_history` in the main editors. `quicksave::` refs Product 20, others 7 (DEFSAVE/DEFLOAD adapter; gap: `DEFLOAD` restores form controls only, typed model not refreshed). Exit: `StartupExitGuard` → `finish_startup_session`: `prepare_exit` 3 + `clear_app_running` 3 (`app.rs:1245–1247`), `welcome_if_due` Product 3 / Farm-Factory-Item-Public 1 | grep refs 19:03; `app.rs` header 25–48 |
| QuickLoad / Choice fidelity | **Landed in live tree; follow-up in progress**: `quickload` **15** (+ lib 3), `choice` **5**; per-row 32×32 blended icons, row colours, fourth column, 128×128 `$SELICON` + tooltip, columns 192/84/100/100 (Region hidden for Items), `$APPMODE`, tag decode, delete/kill active vs dimmed, `$Q_BT_CREATE_LIST` sandbox list, blocking pickers, preview strip. Follow-up (PORT_GOAL ~19:00): 1140×640 single-window preview layout, tag memory, `_gFilterObjects/xml.list` global search files | `tests/quickload.rs` 15 (18:50); `tests/choice.rs` 5 (18:46); `quickload.rs` header 141+ |
| F49 styled HTML help | **Landed in live tree; follow-up in progress**: `html_ui` **15** (+ lib 7); `HtmlPanel` parses/renders styled HTML (`parse_html`, headings, bold/italic/underline/strike, colours/backgrounds, lists, bordered tables, images via `image` crate, anchors, links via `HtmlCommand`, scrollbars/wheel/keys, double-buffered paint, honest fallback text). Documented subset limits: no JS/external CSS/CSS layout engine/ActiveX/VML, no `colspan`/`rowspan`, GIF not decoded in HTML (PNG/JPEG/BMP/DDS), floats/vspace-hspace approximated; content text kept in read-only EDIT for `WM_GETTEXT`/evidence | `tests/html_ui.rs` 15 (18:47); `src/html_ui.rs` 230,927 B (18:53:38), header 40–130 |
| GIF wheel (`F05 wheel.gif`) | **Landed in live tree; agent listed in progress ~18:58**: `gif.rs` **10** tests (pure-Rust GIF87a/89a: LZW, interlacing, GCE disposal, NETSCAPE loop); `overlay_ui` **18** tests; `TitlesSplash::open` decodes shipped `res/wheel.gif` (151×137, 9 frames, 20 ms, endless loop) and creates dynamic `$HGIF01` `STATIC` at (298,425) + `SetTimer`/`TimerProc` playback; generated F05 table still carries the historical `SkippedInstance` row (runtime builds dynamically); missing/corrupt GIF → honest `gif_error`/`gif_skipped` | `tests/gif.rs` 10 (18:45); `tests/overlay_ui.rs` 18 (18:43); `overlay_ui.rs` header 40–66 |
| `DESATURATEGUI` adoption | **In progress**: `overlay_ui::Desaturation`/`ModalDesaturation` adopted in tool dialogs (`dialogs.rs` 14 refs, `pickers.rs` 5, `split_ui.rs` 7, `collectguids_ui.rs` 6, `effectlist_ui`/`modman_ui`/`overlay_ui` 4 each, `clonefarmfield_ui`/`createmod_ui`/`fertility_ui`/`guid_ui`/`ignore_ui`/`search_ui`/`translator_ui` 3 each); **not yet in the editor apps** (`desaturat*` 0 refs in `app.rs`/`*_app.rs`); `menu_ui`/`buildmenu_ui` keep plain parent-disable (documented) | grep `ModalDesaturation`/`Desaturation::on` 19:02 |
| Full GUI live tree / close-out | **66 integration targets / 518 `#[test]` functions; 94 lib `#[test]`** at 19:11:56 (moving: 511 at 19:00, 512 at 19:03, 515 at 19:05, 518 at 19:11:56); dialogs 20, quickload 15, choice 5, gif 10, html_ui 15, overlay_ui 18, startup 18, settings_ui 20, buildmenu_ui 33, search_ui 12, effectlist_ui 10, picker_support 6, trigger_ui 8, catalog_query 3, model_viewer 6, finder_ui 9, pickers 13. Backends: features lib 15 + buildmenu 41, costs 10, docklands 40, editors 44, editors_objects 30, export 44, guid_manager 13, history 10, icons 14, modmanager 16, research 19, settings 57, translation 22, triggers 49, worldmap 17 (+ 1 doctest); mods 96; CLI 30 | live counts 19:03–19:05; **last recorded full run 03:50 = 422 passed**; final close-out pending |

### A. Per-editor picker / special-flow wiring (live refs 19:03–19:05; moving target)

| Editor | `pick_import_object` | `$BTPEEK` (`peek_list_rows`) | trigger targets (`pick_trigger_target`) | model viewer (`choose_model` / `open_model_viewer`) | `catalog_query` (`show_producer` / `show_consumers` / `find_related_items`) | `picker_support::` | other shared wiring |
|---|---:|---:|---:|---|---|---|---|
| Product (`app.rs`) | 5 | 0 | 4 | 2 / 2 | 4 (3 / 3 / 0) | 10 | `trigger_ui::` 7, `html_ui::` 1, `finder_ui::` 3, `history_ui::` 4, `search_ui::` 5, `quicksave::` 20, `open_create_mod` 3, `createmod_ui::` 13, `startup::` 7, `run_startup` 5, `prepare_exit` 3, `clear_app_running` 3, `welcome_if_due` 3, `history.add` 2, `request_load_guid` 4 |
| Farm/Factory (`building_app.rs`) | 3 | 2 | 4 | 2 / 3 | 6 (3 / 0 / 3) | via `PickerSeam` | `trigger_ui::` 4, `clonefarmfield_ui::` 3, `html_ui::` 2, `finder_ui::` 3, `history_ui::` 5, `search_ui::` 5, `quicksave::` 7, `open_create_mod` 2, `createmod_ui::` 7, `welcome_if_due` 1, `history.add` 2, `request_load_guid` 1 |
| Item (`item_app.rs`) | 3 | 2 | 4 | 0 / 0 (no model) | 3 (0 / 0 / 3) | via `PickerSeam` | `trigger_ui::` 4, `itempreview_ui::` 3, `html_ui::` 1, `finder_ui::` 3, `history_ui::` 5, `search_ui::` 5, `quicksave::` 7, `open_create_mod` 3, `createmod_ui::` 8, `welcome_if_due` 1, `history.add` 2, `request_load_guid` 1 |
| Vehicle (`vehicle_app.rs`) | 2 | 0 | 4 | 3 / 3 | 0 | via `PickerSeam` | `trigger_ui::` 4, `html_ui::` 1, `finder_ui::` 3, `history_ui::` 5, `search_ui::` 5, `quicksave::` 7, `open_create_mod` 2, `createmod_ui::` 7, `history.add` 2, `request_load_guid` 1 |
| Public (`public_app.rs`) | 2 | 2 | 4 | 2 / 2 | 3 (0 / 0 / 3) | via `PickerSeam` | `trigger_ui::` 4, `html_ui::` 1, `finder_ui::` 3, `history_ui::` 5, `search_ui::` 5, `quicksave::` 7, `open_create_mod` 2, `createmod_ui::` 7, `welcome_if_due` 1, `history.add` 2, `request_load_guid` 1, `$BTBUILDMENU` host prompt at `public_app.rs:3831` |
| Docklands (`docklands_app.rs`) | 4 | 0 | 0 | 0 | 0 | 0 | `search_ui::` 5, `html_ui::` 1, `request_load_guid` 4, `cross_editor_kind_for_guid` 1 |
| Research (`research_app.rs`) | 3 | 0 | 5 | 0 | 0 | 5 | `trigger_ui::` 7, `finder_ui::` 3, `html_ui::` 1, `search_ui::` 5, `request_load_guid` 5, `cross_editor_kind_for_guid` 2 |
| World Map (`worldmap_app.rs`) | 4 | 0 | 0 | 0 | 0 | 0 | `history_ui::` 3, `search_ui::` 5, `html_ui::` 2, `history.add` 1, `request_load_guid` 4, `cross_editor_kind_for_guid` 1; `WMDRAW` painting (`compose_worldmap_picture`/`redraw_map_picture`) |

### B. Per-editor tests, notices and remaining gaps (live 19:03–19:05)

| Editor (source: size, mtime) | Editor tests (live `#[test]` counts) | `not_ported(` matches (calls) | Remaining notices / notes (line numbers = 19:11:56 sample; moving) |
|---|---|---:|---|
| Product (F24) — `app.rs` 249,159 B, 19:10:23 | `parity` 6, `native_window` 3, `product_model` 7, `guid_alloc` 2 (+ `app.rs` lib 8) | 3 (2) + helper L3850 | L2901 `Warehouse icon grid (UPDATEWAREHOUSE icon cache)`; L3998 `Import dialog (QUICKLOAD: {error})`. Wired: Wave 7a pickers/catalog producer+consumer/model viewer/trigger targets/GENICONLIB/help/finder, demand editor+preview, `SAVEDEMANDDATA` + `OUTPUTTRIGGERS` + `<ModTool>` export, F14 export dialog, startup/welcome/exit, `history.add`, DEFSAVE/DEFLOAD (`DEFLOAD` control-only gap) |
| Farm / Factory (F37/F36) — `building_app.rs` 202,255 B, 19:10:23 | `building_model` 5, `building_parity` 3, `building_window` 4 (+ `building_app.rs` lib 4, `building.rs` lib 2) | 6 (5) + helper L3105 | L1385 `Production-chain double-slot editor (PC_CHOOSE_DOUBLE)`; L3076 `Production-chain tier editing (CREATETIERS)`; L3087 `Build menu editing (CHECKBUILDMENU/SETBUILDMENUENTRIES)` (covers `$BTBUILDMENU`); L3090 `Build menu entry buttons (UPDATEMENUPREVIEW)`; L3099 `Region conversion (CONVERTREGION)`. Wired: Wave 7a pickers/trigger targets/model viewer/catalog (producer + related)/`$BTSHOWMYITEMS`, `$BTPEEK` (CHECKINGREDIENTS), clone field F25, F14 export dialog, startup/welcome, `history.add`, DEFSAVE/DEFLOAD. **One failing `building_app` lib test reported in `docs/PORT_GOAL.md` (~19:00) — in progress** |
| Item (F33) — `item_app.rs` 233,108 B, 19:10:31 | `item_app` 3, `item_window` 3 (+ `item_app.rs` lib 5) | 3 (2) + helper L4226 | L3228 `Resident booster analysis (ITEMHANDLECALC refresh)`; L3242 `Resident demand information (QUICKCHOICE)`. Wired: effect list F48 + `$BTPEEK`, QuickPreview strip (`itempreview_ui::` 3), Wave 7a pickers/related items (`find_related_items`), trigger targets, F14 export, `finder_ui`/`history_ui`/`search_ui`, startup/welcome, `history.add`, DEFSAVE/DEFLOAD |
| Vehicle (F32) — `vehicle_app.rs` 171,613 B, 19:10:23 | `vehicle_app` 5, `vehicle_window` 3 (+ `vehicle.rs` lib 3, `guid_alloc` 2) | 8 (7) + helper L2706 | L2015 `Shipyard selection editor (LOADSHIPYARDS/SAVESHIPYARDS)`; L2216 `Shipyard selection editor (LISTSHIPYARDMODS/XMLSAVESHIPYARDS)`; L2286 `Skin search (WatchDog skin list + QUICKLOAD)`; L2289 `Skin cloning (GETUSERVALUES + MODCLONE)`; L2302–2304 `Global trade-route load/save (LOADTRADEROUTE/SAVETRADEROUTE + CREATEMOD)`; L2307 `Session editor / start options (WORLDMAPPER/CREATEGLOBALGUI)`; L2310 `Shipyard selection editor (LISTSHIPYARDMODS/XMLSAVESHIPYARDS)`. Wired: ComboBoxEx, GUID range, self-check, Wave 7a pickers/model viewer/trigger targets/finder, F14 export, `history.add`, DEFSAVE/DEFLOAD (no `welcome_if_due` ref in `vehicle_app.rs` at 19:03; startup/welcome wiring is in `app.rs`/other editors) |
| Public (F31) — `public_app.rs` 257,399 B, 19:10:23 | `public_app` 3, `public_window` 1 | 0 (0) | none. Wired: Wave 7a pickers/related items/effect peek/model viewer/trigger targets, `$BTBUILDMENU` host prompt + build-menu preview (`public_app.rs:3831`), F14 export, startup/welcome, `history.add`, DEFSAVE/DEFLOAD |
| Docklands (F51) — `docklands_app.rs` 136,325 B, 18:02:28 | `docklands_app` 7, `docklands_window` 3 | 0 (0) | none. Wired: Wave 7b F8 XML search (`search_ui::filter_xml` + sandbox presets), `html_ui` help, GENICONLIB, import picker → trader/trigger row or cross-editor handoff / honest notice (no retail catalog loader), `$DEFTOOLS` documented no-op, export package + `modtool.tag` |
| Research (F52) — `research_app.rs` 184,997 B, 18:12:19 | `research_app` 8, `research_window` 2 | 0 (0) | none. Wired: Wave 7b pickers (`picker_support::` 5), trigger targets (5), `finder_ui` merged catalog, `$BTFINDERCUR`/`$M_HIST_*` no-op per source, sandbox cache mirroring, `html_ui` help, GENICONLIB; Wave 7c `SHOWINFOMSG`/F17 toasts, `AUTOINSTALL`/`Install MOD?`, `GODLIKE_COLORS` row colours, blended `$PICICON`/`$COST_INGREDIENTS` icons via `set_image_rgba`, `_tAll` restore mirror; `package_mod` export; cross-editor handoff |
| World Map (F60) — `worldmap_app.rs` 143,740 B, 18:35:15 | `worldmap_app` 8, `worldmap_window` 1 | 4 (3) + helper L2784 (all 3 **allowed**) | L1773 `Saving a session set (.7z, ZIPPACK)`; L2480 `Add Enbesan session (disabled in source)` (`$M_BM_ADDAFRICA`); L2533 `Loading a session set (.7z, ZIPUNPACK)`. Wired: `WMDRAW` painting (`compose_worldmap_picture`/`redraw_map_picture`; `res/WorldMap.jpg` RGBA via `set_image_rgba`, route polyline `0x80FFFFFF` width 2 + selected-node `0xFF80FF80` 4×4 ellipse, erase + mapped flags, `$WMLIST` notify), history panel + `history.add`, `search_ui`, `html_ui` `#trelawney`, import picker + cross-editor handoff, GENICONLIB overlay, validated XML export. Gaps: Ctrl+drag route editing not wired (pump lacks mouse-move/drag events), 2 static flag slots + 1 expedition slot, reduced `GETSESSIONNAME` prompt, `CROPSESSIONSHOT` not wired |

**Per-editor test total (the 19 editor-focused targets):** Product 18 + Farm/Factory 12 + Item 6 + Vehicle 8 + Public 4 + Docklands 10 + Research 10 + World Map 9 = **77 integration tests across 19 target files** (live tree 19:11:56; other live targets: `quickload` 15, `dialogs` 20, `effectlist_ui` 10, `html_ui` 15, `overlay_ui` 18, `gif` 10, `startup` 18, `settings_ui` 20, `buildmenu_ui` 33, `menu_ui` 16, `search_ui` 12, `finder_ui` 9, `picker_support` 6, `trigger_ui` 8, `catalog_query` 3, `model_viewer` 6, `icon_ui` 15, `modman_ui` 10, `guid_ui` 5, `createmod_ui` 19, `quicksave` 19, `quicksave_form` 4, `native_listview_icons` 4, `native_listview_icon_images` 3, `native_image_path` 2, `iteminfo_ui` 5, `itempreview_ui` 5, `clonefarmfield_ui` 6, `split_ui` 7, `emergency_ui` 4, `fertility_ui` 4, `ignore_ui` 4, `collectguids_ui` 7, `history_ui` 6, `pickers` 13, `choice` 5, `form_tables_extra` 7, `packaging` 5, `product_demand` 15, `demand_ui` 11, `building_*` 12, `parity` 6, `native_window` 3, `product_model` 7, `guid_alloc` 2; **66 targets / 518 `#[test]` / 94 lib** at 19:11:56).

### C. Other verified current facts

- **`diagnostics` / docs:** `docs/PORT_GOAL.md` (~19:00 snapshot, mtime 18:58) carries a "Wave 7c/8 update" block: mod loader 2026 DONE, WorldMap/Research/Docklands DONE (29 tests), F44 maintenance DONE, startup tail DONE, F49 styled HTML DONE, QuickLoad/Choice fidelity DONE, CLEANSTRING parity fixed, BuildMenu remaining gaps DONE; inventory refreshed 18:11 to **722 rows — 493 ported / 82 partial / 9 planned / 138 deferred** (`live_unported` 91, `live_ported` 469; `_research/function-inventory/port_matrix_summary.json`, 18:11). In-progress at ~19:00: 5-main-editor Wave 7b + defect-register P0/P1 (F14, exit, history, `open_about`/restart, `_aw` fix, failing `building_app` test), GIF wheel, DESATURATEGUI adoption in modal dialogs, QuickLoad follow-up (1140×640 preview layout, tag memory, global search files), F49 CSS/`colspan` follow-up, startup `CACHEFILES`/`valid.cache`, native modal/input audit, emergency F41 default picker, F61 crop session, visual audit, CLI read-only subcommands, docs sweep. Not yet started: warehouse icon grid, `$BTBUILDMENU` host chooser in live hosts (Public is wired, Farm/Factory still notices), `CREATETIERS`/build-menu editing/entry buttons/region conversion, Vehicle shipyard/skin/session/trade-route, `<ModTool>` readback/`SAVELANGUAGES` confirmation, WorldMap 7z/Ctrl+drag layout/session dialog, legacy `pack.7z`, 23 live forms not clicked, final close-out, human in-game validation.
- **Evidence pending:** `evidence/verification.txt` (03:50, 25,226 B), `evidence/release-native-report-*.txt` + summary (03:49), `evidence/distribution-integrity.txt` (03:10) still describe the 03:50 close-out and predate Wave 6/7/8; regenerate at final close-out (fmt, full GUI suite with `MODTOOL_OFFSCREEN_UI=1`, workspace tests/clippy, release GUI+CLI, release-native reports incl. farm/factory, verification.txt, distribution-integrity.txt).

---

## Historical snapshot (03:10:13 -06:00; Wave 2 / Wave 7a-early — superseded; kept for audit trail)

Snapshot taken **2026-12-29 03:10:13 -06:00** (source state read 03:04–03:10; stability re-check at 03:10:13 showed no editor file changed after 03:06:34 -06:00).
Scope: how the native tool/dialog UIs are wired into the editor apps, based on reading the current source only (grep/parse of the 8 editor modules plus `lib.rs`/`main.rs`). No build or test was run by this task; test counts are quoted from `evidence/verification.txt` / `evidence/tool-ui-evidence.md` as they stood when read (~03:10–03:12).

> **Historical post-pass-5 note (03:22; superseded by the Wave 7/8 refresh above):** The tables below are the 03:10:13 snapshot (post-pass-3); pass-5 wiring landed 03:18:35–03:21:32 — see 'Post-snapshot notes' at the end for the 03:22 state (history panel wired in 6 editors, OUTPUTTRIGGERS export appending in 5 editors, Product SAVEDEMANDDATA fragment, Docklands mods_root sandbox, not_ported 134).

> **Active landing during this snapshot.** Pass-3 wiring landed in six editors while this file was being written:
> - First reads (02:55:05–03:02:07) saw `app.rs` 2,845 lines / 117,166 B (02:50:10), `building_app.rs` 2,553 / 103,018 (02:55:37), `public_app.rs` 4,886 / 202,537 (02:55:37), `item_app.rs` 4,200 / 176,799 (02:55:37), `vehicle_app.rs` 2,825 / 123,382 (02:50:10), `research_app.rs` 3,223 / 136,926 (02:50:10); `worldmap_app.rs` 3,053 / 126,187 (02:55:37) and `docklands_app.rs` 2,958 / 123,132 (02:17:50) were already stable. At that time `not_ported` totalled 150 calls and `trigger_output`/`trigger_ui`/`quicksave`/`product_demand`/`history_ui` had 0 editor references.
> - At **03:04:00–03:06:34** `research_app.rs` (03:04:00) and `app.rs`, `building_app.rs`, `public_app.rs`, `item_app.rs`, `vehicle_app.rs` (03:06:08 / 03:06:34) were updated: trigger find/import moved onto `trigger_output` + `trigger_ui` in six editors, Product demand moved onto `product_demand` in `app.rs`, and `$BTRELOAD` adopted `quicksave` workspace cleanup in five editors.
> - Everything in the tables below describes the **post-pass-3 state** (verified 03:10:13). `worldmap_app.rs` and `docklands_app.rs` did not change during the snapshot. `itempreview_ui.rs` landed at 02:57:30 (now 57,283 B / 1,526 lines, still 0 editor references); `product_demand.rs` was last touched 03:02:48.
> - **Post-snapshot touch (03:13:17–03:13:18):** `app.rs` (+144 B), `public_app.rs` (+8 B), `vehicle_app.rs` (−17 B) and `research_app.rs` (+8 B) were edited by another agent after the 03:10:13 snapshot. Re-checked at 03:17:50: `not_ported` totals are unchanged (141; same 11/26/25/29/22/10/15/3 split), module references are unchanged, and `$BTFINDTRIGGER`/`$BTIMPORTTRIGGER`/`$DEFPOPULATION`/`$M_HIST_*` arms are unchanged — only line numbers in those four files shifted by +1–2 lines. Line citations below remain those of the 03:10:13 snapshot.

## 0. Files observed at snapshot

| File | Lines | Bytes | Last write (-06:00) | Role |
|---|---:|---:|---|---|
| `crates/modtool-gui/src/app.rs` | 3,513 | 142,113 | 03:06:34 | Product editor (F01) + shared `run`, `LaunchOptions`, `EditorKind` |
| `crates/modtool-gui/src/building_app.rs` | 2,847 | 114,258 | 03:06:34 | Farm / Factory editor |
| `crates/modtool-gui/src/public_app.rs` | 5,124 | 211,600 | 03:06:34 | Public Services editor |
| `crates/modtool-gui/src/item_app.rs` | 4,434 | 185,743 | 03:06:34 | Item editor |
| `crates/modtool-gui/src/vehicle_app.rs` | 3,108 | 134,074 | 03:06:34 | Vehicle editor |
| `crates/modtool-gui/src/worldmap_app.rs` | 3,053 | 126,187 | 02:55:37 | World Map / Session editor (F60) |
| `crates/modtool-gui/src/research_app.rs` | 3,377 | 142,596 | 03:04:00 | Research editor (F52) |
| `crates/modtool-gui/src/docklands_app.rs` | 2,958 | 123,132 | 02:17:50 | Docklands editor (F51, `menus: 0`) |
| `crates/modtool-gui/src/lib.rs` | 95 | 3,165 | 02:45:36 | Module list / re-exports |
| `crates/modtool-gui/src/main.rs` | 148 | 7,587 | 00:27:46 | CLI argument parsing |

Tool/runtime modules relevant to wiring (state at snapshot):

| Module | Bytes | Last write | Editor references at snapshot |
|---|---:|---|---|
| `trigger_output.rs` | 55,970 | 02:28:01 | app 15, building 18, public 15, item 15, vehicle 15, research 9; worldmap/docklands 0 |
| `trigger_ui.rs` | 51,005 | 02:58:41 | app 4, building 4, public 4, item 4, vehicle 4, research 4; worldmap/docklands 0 |
| `quicksave.rs` | 86,884 | 02:40:45 | app/building/public/item/vehicle: only `clear_quick_files` (via local `clear_quick_sandbox`); no `save_quick`/`load_quick`/`parse_modtool_data`/`write_modtool_data_file`/`save_languages` calls in any editor |
| `product_demand.rs` | 107,642 | 03:02:48 | `app.rs` only (`PopulationDemandEditor`, `DemandRow`, `open_preview`, `save_demand_values`, …) |
| `history_ui.rs` | 61,919 | 02:43:13 | 0 |
| `finder_ui.rs` | 38,992 | 02:01:26 | 0 |
| `clonefarmfield_ui.rs` | 36,607 | 02:57:41 | 0 |
| `itempreview_ui.rs` | 57,283 | 02:57:30 | 0 |
| `cropsession_ui.rs` | 40,572 | 02:57:40 | 0 |
| `overlay_ui.rs` | 45,850 | 02:47:31 | 0 |
| `buildmenu_ui.rs` | — | — | building 18, public 18, worldmap 18, item 3; `BuildMenuContext::with_allocator` has 0 callers anywhere |
| `effectlist_ui.rs` | — | — | item 2 only (`effect_list_dialog`) |
| `pickers.rs` / `dialogs.rs` | — | — | 0 editor references; helpers such as `pickers::{get_object_percent, get_object_replace, quick_from_dict}`, `dialogs::get_user_values` are defined and unused |

Other evidence docs were being updated concurrently by other tasks (`verification.txt` 19,650 B @ 03:07:54; `tool-ui-evidence.md` 72,413 B @ 03:11:26; release reports appeared 03:04:29+). This task only created this file.

---

## 1. Per-editor wiring

### 1.0 Shared shell (`lib.rs` / `main.rs` / `app::run`)

- `main.rs::parse_editor`: `product|prod` → `Product`, `farm` → `Farm`, `factory|fact` → `Factory`, `item|items` → `Item`, `vehicle|ship|ships` → `Vehicle`, `public|publics` → `Public`, `docklands|dock` → `Docklands`, `research` → `Research`, `worldmap|world-map|session` → `WorldMap`. `--help` text is stale: it still lists only "product (default), farm, factory, item, ship/vehicle, public" and says "F1-F6 switch at runtime" (actual `handle_key` in 7 editors has F1–F10; see below).
- `main.rs::parse_args` also fills `LaunchOptions::{creator, guid_registry, auto_save, dump_report, exit_after_bind, …}`. `app::guid_allocator_from_options` requires `--creator` and `--guid-registry` together and is called by Product (`app.rs:227`), building, public, item, vehicle (line 506) and worldmap run functions; research and docklands never read `creator`/`guid_registry`.
- `app.rs::request_editor(editor)` sets `next_editor = Some(editor)` and `quit = true` (verified in `app.rs`; other editors use the same pattern for sidebar/F-key switches). `lib.rs` declares all editor and tool modules (`pub mod app, building_app, public_app, item_app, vehicle_app, worldmap_app, research_app, docklands_app, trigger_output, trigger_ui, quicksave, product_demand, history_ui, …`) and re-exports `app::{APP_TITLE, DEFAULT_PRODUCT_GUID, EditorKind, LaunchOptions, run}`.
- There is **no overlay/splash startup wiring**: `overlay_ui` has 0 references in `app.rs`, `lib.rs` or `main.rs`, and `app::run` does not call `overlay_ui::*`.

### 1.1 Tool-menu items (`$M_*` in `handle_menu_command`)

Seven editors have a Tools menu; **Docklands has no `handle_menu_command` and no `$M_*` arms** (F51 report: `menus: 0`; its `$DEFTOOLS` and `$DEFDOCKLANDS` arms are empty `{}`).

| Menu var | Product (`app.rs`) | Farm/Factory (`building_app.rs`) | Public (`public_app.rs`) | Item (`item_app.rs`) | Vehicle (`vehicle_app.rs`) | WorldMap (`worldmap_app.rs`) | Research (`research_app.rs`) | Docklands |
|---|---|---|---|---|---|---|---|---|
| `$M_DEFGLOBAL` | `settings_ui::open_global_settings` (via `open_global_settings_dialog`) | same | same | same | same | same | same | — |
| `$M_DEFSETTINGS` | `settings_ui::open_about` (via `open_about_dialog`) | same | same | same | same | same | same | — |
| `$M_DEFWORLDMAPPER` | `request_editor(WorldMap)` | same | same | same | same | **`{}` no-op** (already active) | same | — |
| `$M_DEFICONLIB` | `icon_ui::select_and_generate_icon_library` (not_ported fallback if no `modtool_dir`) | same | same | same | same | same | same | — |
| `$M_DEFSPLITTER` | `split_ui::open_split_assets` | same | same | same | same | same | same | — |
| `$M_DEFEMERGENCY` | `emergency_ui::open_emergency` | same | same | same | same | same | same | — |
| `$M_DEFMODMAN` | `modman_ui::mod_manager` (loop can switch to composer) | same | same | same | same | same | same | — |
| `$M_DEFCOMPOSE` | `modman_ui::mod_composer` (loop can switch to manager) | same | same | same | same | same | same | — |
| `$M_DEFGUIDMGR` | `guid_ui::create_guid_manager` | same | same | same | same | same | same | — |
| `$M_DEFFERTILITY` | `fertility_ui::create_fertility_gui` | same | same | same | same | same | same | — |
| `$M_IGNOREMODS` | `ignore_ui::create_ignore_gui` | same | same | same | same | same | same | — |
| `$M_DEFBUILDMENU` | — | `buildmenu_ui::create_build_menu_gui` (pager) | same | `create_build_menu_gui` (pager only) | — | same | — | — |
| `$M_BM_ADDSUBMENU` | — | `buildmenu_ui::create_new_menu` | same | — | — | `create_new_menu` | — | — |
| `$M_BM_ADDPRODCHAIN` | — | `buildmenu_ui::create_new_prod_chain` | same | — | — | `create_new_prod_chain` | — | — |
| `$M_BM_EDITMENU` | — | template dispatch (`ProductionChain` → `create_new_prod_chain`, otherwise `create_new_menu`) | same | — | — | same helpers | — | — |
| `$M_BM_SUBMENUS` | — | `create_new_menu` (`new: !has_custom`) | same | — | — | same | — | — |
| `$M_BM_PRODCHAINS` | — | `create_new_prod_chain` (`new: !has_custom`) | same | — | — | same | — | — |
| `$M_BM_DELCUSTOMMENU` | — | `modtool_features::buildmenu::delete_custom_menu` + refresh | same | — | — | same | — | — |
| `$M_HIST_DEL` / `$M_HIST_SHOW` | `not_ported("History/finder (CHECKHISTORY)")` | same | same | same | same | same | same | — |
| `$M_BM_ADDMODERATE` / `$M_BM_ADDCOLONY` / `$M_BM_ADDARCTIC` / `$M_BM_DELETE` / `$M_BM_RENAME` | — | — | — | — | — | wired to session actions (`begin_add_session`, `delete_selected_session_interactive`, `begin_rename_selected`) | — | — |
| `$M_BM_ADDAFRICA` | — | — | — | — | — | `not_ported("Add Enbesan session (disabled in source)")` | — | — |
| `$YARDMENULEFT/RIGHT/REMOVE/RESET` | — | — | `handle_yard_menu` (move/remove/reset, Shipyard templates only) | — | — | — | — | — |
| `$YARDMENUADD` | — | — | `not_ported("Ship selection (QUICKLOAD #_sShips)")` | — | — | — | — | — |
| `$IDADDLOADED` / `$IDDEL` | — | — | — | — | `not_ported("Shipyard selection editor (LOADSHIPYARDS/SAVESHIPYARDS)")` | — | — | — |

Notes:
- `buildmenu_ui::BuildMenuContext::with_allocator` (registered creator-range GUID allocation) is **never called**. `building_app.rs`, `public_app.rs` and `worldmap_app.rs` build the context with `BuildMenuContext::from_resources(&self.resources, self.lang)` inside `build_menu_writable_context()` — `allocator: None`, `catalog: None`. So `--creator`/`--guid-registry` reaches the editors' own clone/new-GUID code but **not** the build-menu dialogs (`GETFREEGUID` there always uses the fallback). The three build-menu files refresh their rows after `create_new_menu` / `create_new_prod_chain` outcomes (`after_new_menu` / `after_new_prod_chain` / `refresh_after_build_menu_change`).
- `item_app.rs` wires only the `$M_DEFBUILDMENU` pager; it has no `$M_BM_*` arms (matches its form's menu set).

### 1.2 Tool buttons, sidebar switches and keyboard (`handle_command` / `handle_click` / `handle_key`)

| Control / shortcut | Product | Building | Public | Item | Vehicle | WorldMap | Research | Docklands |
|---|---|---|---|---|---|---|---|---|
| `$DEFTOOLS` | dispatch to `handle_menu_command` | same | same | same | same | same | same | **`{}` empty** |
| Sidebar `$DEFPRODUCT`..`$DEFRESEARCH` | switch editor (`$DEFPRODUCT` self no-op) | same (`$DEFFARM`/`$DEFFACTORY` only if other kind) | same | same | same | same + `$DEFWORLDMAPPER` `{}` | same (`$DEFRESEARCH` `{}`) | same (`$DEFDOCKLANDS` `{}`) |
| `$DEFXMLSEARCH` / **F8** | `search_ui::filter_xml` | same | same | same | same | same | same | **not_ported** ("XML-Search (FILTERXML)") |
| `$DEFIMPORT` | `open_import_dialog` → `QuickLoad("*", mode 2, QuickAction::ImportObject)` | not_ported | not_ported | not_ported | not_ported | not_ported | not_ported | **no arm** |
| **F9 / Ctrl+O** | same as `$DEFIMPORT` (opens QUICKLOAD) | not_ported | not_ported | not_ported | not_ported | not_ported | not_ported | not_ported |
| `$DEFEXPORT` | `export_product()` | `export()` | `export()` | `export()` | `export()` | — (`$BTSAVE` instead) | — (`$BTEXPORTRESEARCH`) | `start_export()` |
| **F10 / Ctrl+S** | export | export | export | export | export | export | `open_export_prompt()` (and `VK_RETURN` → `save_selected_rows(false)`) | `start_export()` |
| `$BTRELOAD` | `reload_current()` (drops quick sandbox first) | `reload()` (same cleanup) | `reload()` (cleanup) | `reload()` (cleanup) | `reload()` (cleanup) | no arm | no arm | no arm |
| `$BTSWITCHLANG` / **F7** | `switch_language()` | same | same | same | same | F7 only in key handler (no `$BTSWITCHLANG` arm) | `switch_language()` | `switch_language()` |
| `$BTTRANS` | `translator_ui::gui_translator` | no arm | `gui_translator` | `gui_translator` | `gui_translator` | no arm | `gui_translator` | no arm |
| `$BTDONATE` | `open_about_dialog()` (`settings_ui::open_about`) | no arm | same | same | same | no arm | same | no arm |
| `$BTICON` | `icon_ui::get_item_image` | same | same | same | same | no arm | no arm | no arm |
| `$BTNEWLIST` | — | — | — | `effectlist_ui::effect_list_dialog` | — | — | — | — |
| `$BTFINDTRIGGER` | `find_triggers()` → `trigger_ui::resolve_triggers_with_picker` + `trigger_output::{EditorTriggerSource, TriggerCacheStore, load_asset_pools}` | same | same | same | same | no arm | same (`EditorTriggerSource::Research`) | local `find_dock_trigger()` (FINDTRIGGERS 601470 cache scan) |
| `$BTIMPORTTRIGGER` | `import_trigger()` → `trigger_ui::{trigger_import_candidates, pick_trigger_import, TriggerImportPickOptions}` | same | same | same | same | no arm | same | `open_quickload(IMPORT_TRIGGER_FILTER, 2, 0, DockAction::ImportTrigger)` |
| `$BTTRIGGERBIND` | `toggle_trigger_bind()` | `toggle_trigger_bind()` | sets bind state/image | `toggle_trigger_bind()` | `toggle_trigger_bind()` | no arm | **`{}` inert** (source comment: inert for Research) | `toggle_trigger_bind()` |
| `$BTTRIGGERUNHIDE/UNLOCK {POPULATION,OBJECT}` (4) | `open_trigger_picker(which, filter)` → QUICKLOAD | **not_ported** ("Trigger target chooser (QUICKLOAD)") | not_ported | not_ported | not_ported | no arm | `open_trigger_picker(TriggerPick)` → `QuickChoice` (cache-missing fallback not_ported) | `open_trigger_picker(pop, unlock)` → QUICKLOAD |
| `$BTFINDER` | not_ported ("Global finder (GLOBALFINDER)") | no arm | not_ported ("External editor (BTFINDER)") | not_ported ("Global finder/history (GLOBALFINDER)") | not_ported ("Global finder (GLOBALFINDER)") | no arm | not_ported ("Global finder (GLOBALFINDER)") | no arm |
| `$BTFINDERCUR` / `$M_HIST_*` | not_ported (history) | menu not_ported | not_ported | no `$BTFINDERCUR` arm | not_ported | menu not_ported | not_ported | no arm |
| `$BTOBJID` | `open_choice(ObjectId)` → `choice::QuickChoice` over read-only `res/cache/product_ids.cache` (empty-cache fallback not_ported) | `open_object_id_choice()` (QuickChoice; fallback not_ported) | not_ported ("Object ID chooser (QUICKCHOICE)") | no arm | no arm | no arm | no arm | no arm |
| `$BTFREEAREATYPE` | — | `open_free_area_type_choice()` (QuickChoice; fallback not_ported) | — | — | — | — | — | — |
| `$BTFERTILITYEDITOR` / `$BTSHOWIGNORE` | — | `open_fertility_dialog()` / `open_ignore_mods_dialog()` | `$BTSHOWIGNORE` wired | — | — | — | — | — |
| `$BTHELP*` anchors | 2 anchors (`#producteditor`, `#trigger`) | 4 (`#farmeditor`/`#factoryeditor`, `#trigger`, `#targets`, `#buildmenu`); `$BTONLINEHELPBUILDMENU` not_ported | 5 (`#publiceditor`, `#trigger`, `#targets`, `#buildmenu`, `#Region`); `$BTONLINEHELPBUILDMENU` → `open_url(ONLINE_BUILD_MENU_URL)` | 8 anchors (`#itemeditor`, `#trigger`, `#targetlist`, `#originlist`, `#changeinput`, `#addGoods`, `#harbouractivity`, `#booster`) | 2 (`#shipeditor`, `#trigger`) | 1 (`#trelawney`) | 2 (`#research`, `#trigger`) | 2 (`#docklands`, `#trigger`) |
| `$PRODPOP_*` / `$DEFPOPULATION` | **wired** (`product_demand`): `$DEFPOPULATION` → `open_demand_preview()`, `$PRODPOP_BTADDCONSUMER` → QUICKLOAD `_lPopulation` (`QuickAction::DemandConsumer`), `$PRODPOP_BTDELCONSUMER`/`RESETCONSUMER`, rate buttons → `apply_demand_rate_button`, `$PRODPOP_BTHELP` → help `#demands`; `export_product()` calls `save_demand_values(true)` first | — | — | — | — | — | — | — |
| `$BTGETFRESHGUID` | `open_clone_prompt()` (prompt → `QuickAction::ImportObject`) | same | same | same | same | no arm | no arm | no arm |
| `$BTMINIMIZE` / `$DEFCANCEL` | `$DEFCANCEL` → `quit = true` | `$DEFCANCEL` → `quit = true`, `$BTMINIMIZE` | same | `$DEFCANCEL`, `$BTMINIMIZE` | same | `$BTMINIMIZE` | `$DEFCANCEL` → `close_research()`, `$BTMINIMIZE` | `$DEFCANCEL`/`$BTCLOSE` → `close_action()`, `$BTMINIMIZE` |
| F1–F6 editor switches | F1 self no-op, F2–F6 switch | F1 Product … F6 Public | F1 Product … F6 Public | F1 Product … F3 Factory, F4 self, F5 Vehicle, F6 Public | F1 Product … F4 Item, F5 self, F6 Public | F1 Product … F6 Public | F1 Product … F6 Public | F1 Product … F6 Public |

Keyboard details:
- Product `handle_key`: F1 no-op, F2 Farm, F3 Factory, F4 Item, F5 Vehicle, F6 Public, F7 language, F8 `open_xml_search_dialog()`, F9/Ctrl+O `open_import_dialog()`, F10/Ctrl+S `export_product()`.
- Building/Public/Item/Vehicle/WorldMap/Research: F1–F6 switch, F7 language, F8 `open_xml_search_dialog()`, F9/Ctrl+O `not_ported("Import object (IMPORTOBJECT/QUICKLOAD)")`, F10/Ctrl+S export (`export()`; Research `open_export_prompt()`, plus `VK_RETURN` → `save_selected_rows(false)`).
- Docklands `handle_key`: F1–F6 switch editor, F7 language, F8 not_ported (FILTERXML), F9/Ctrl+O not_ported import, F10/Ctrl+S `start_export()`.

### 1.3 Per-editor detail

#### Product — `app.rs` (F01)
- Menu handler `handle_menu_command`: 13 vars / 12 arm patterns = 11 tools items + `$M_HIST_DEL`/`$M_HIST_SHOW` not_ported. No `$M_DEFBUILDMENU`/`$M_BM_*` arms.
- Dialog helpers (all local `open_*_dialog` methods): `open_global_settings_dialog` → `settings_ui::open_global_settings` (app_dir = `settings_app_root`, game_dir from `Settings::load(app_dir)`); `open_about_dialog` → `settings_ui::open_about`; `open_splitter_dialog` → `split_ui::open_split_assets`; `open_emergency_dialog` → `emergency_ui::open_emergency`; `open_mod_tools_dialog(start_manager)` → `modman_ui::{mod_manager, mod_composer}` loop; `open_guid_manager_dialog` → `guid_ui::create_guid_manager`; `open_fertility_dialog` → `fertility_ui::create_fertility_gui`; `open_ignore_mods_dialog` → `ignore_ui::create_ignore_gui`; `open_icon_library_dialog` → `icon_ui::select_and_generate_icon_library`; `open_xml_search_dialog` → `search_ui::filter_xml`; `open_translator_dialog` → `translator_ui::gui_translator` (reloads texts when `outcome.changed`); `open_icon_chooser_dialog` → `icon_ui::get_item_image`.
- Choice/prompt helpers: `open_choice(ChoiceAction::{ObjectId, StorageLevel})` via `choice::QuickChoice`; `open_quickload` → `quickload::QuickLoad`; `open_prompt` (prompt form); `open_import_dialog` (QuickLoad `*`, mode 2).
- Pass-3 additions: `find_triggers()`, `import_trigger()`, `trigger_current`, `trigger_source` (`EditorTriggerSource::Product`), `trigger_pool_scope`, `trigger_asset_pools`, `apply_output_trigger_state`, `trigger_output_state_from_ui`, `trigger_state_from_output`; demand methods `refresh_demand_panel`, `reload_demand_rows`, `render_demand_rows`, `render_demand_values`, `update_demand_preview`, `open_demand_preview`, `open_demand_consumer_picker`, `add_demand_consumers`, `delete_demand_consumer`, `reset_demand_consumer`, `apply_demand_rate_button`, `save_demand_values`; `reload_current()` calls `clear_quick_sandbox(resources)` (new `quicksave::QuickSaveWorkspace::new(settings_app_root/quicksave)` + `quicksave::clear_quick_files`).
- Trigger target pickers (`$BTTRIGGERUNHIDE/UNLOCK*`) still use local QUICKLOAD (`open_trigger_picker` → `open_quickload(filter, 0, 0, QuickAction::TriggerTarget(which))`).

#### Farm / Factory — `building_app.rs`
- `handle_menu_command`: 20 vars / 19 patterns = 11 tools + 7 build-menu items wired + 2 history not_ported.
- `handle_click`: 91 unique vars matched earlier; tool-relevant wiring: sidebar switches, `$DEFTOOLS`, `$DEFXMLSEARCH`→`search_ui::filter_xml`, `$DEFIMPORT` not_ported, `$BTEXTRAS`/`$BTCLOSEEX` extras window, `$BTGETFRESHGUID`, `$BTSWITCHLANG`, `$BTRELOAD`, `$BTHELP*` (4 anchors), `$BTONLINEHELPBUILDMENU` not_ported, `$BTICON`, `$BTOBJID`, `$BTFREEAREATYPE`, `$BTFERTILITYEDITOR`→`open_fertility_dialog()`, `$BTSHOWIGNORE`→`open_ignore_mods_dialog()`, trigger group (`$BTIMPORTTRIGGER`/`$BTFINDTRIGGER`/`$BTTRIGGERBIND` wired; 4 target buttons not_ported), and not_ported groups for model modeler/chooser, sound, booster/module, clone farm field, target group, ingredient/maintenance/output pickers, tier editing, build-menu entry buttons, region conversion, show my items, reset last GUID, participant quick edit. No `$BTTRANS`/`$BTDONATE`/`$BTNEWLIST` arms.
- Build-menu helpers: `open_build_menu_pager` → `buildmenu_ui::create_build_menu_gui`; `open_build_menu_add_submenu`/`open_build_menu_custom_submenus` → `create_new_menu`; `open_build_menu_add_prod_chain`/`open_build_menu_custom_prod_chains` → `create_new_prod_chain`; `open_build_menu_edit_menu` → template-based dispatch; `open_build_menu_delete_custom` → `modtool_features::buildmenu::delete_custom_menu`. `build_menu_writable_context()` → `BuildMenuContext::from_resources` (no allocator).
- Pass-3 additions: `find_triggers`, `import_trigger`, `trigger_current`, `trigger_source` (`Farm`/`Factory`), `apply_output_trigger_state`; sync uses `trigger_output::{trigger_ui_snapshot, trigger_control_var}` (`HANDLETRIGGERRADIO` radio sync); `$CPARTICIPANTSQUICK` quick-edit still not_ported; `reload()` calls `clear_quick_sandbox`.
- `open_icon_chooser_dialog` present; no translator helper.

#### Public Services — `public_app.rs`
- `handle_menu_command`: 25 unique vars / 20 patterns = 11 tools + 7 build-menu items wired + 5 yard-menu vars (`$YARDMENULEFT/RIGHT/ADD/REMOVE/RESET` → `handle_yard_menu`) + 2 history not_ported. `handle_yard_menu` does nothing unless the current template contains `"Shipyard"`; `$YARDMENUADD` not_ported, other four act on the yard vehicle list.
- `handle_click`: sidebar, `$DEFTOOLS`, `$DEFXMLSEARCH`→search, `$DEFIMPORT` not_ported, `$BTHELP*` + `$BTONLINEHELPBUILDMENU`→`open_url`, `$BTDONATE`, `$BTTRANS`, `$BTGETFRESHGUID`, `$BTICON`, `$BTSWITCHLANG`, `$BTRELOAD`, trigger group (`$BTIMPORTTRIGGER`/`$BTFINDTRIGGER` now wired to `trigger_ui`/`trigger_output`; `$BTTRIGGERBIND` sets state/image; 4 target buttons not_ported), `$BTBUILDMENU` (prompt HostMenuGuid), `$BTCHOOSEINFLUENCECOSTTYPE` (prompt), `$BTSHOWIGNORE`→`open_ignore_mods_dialog()`, plus not_ported: `$BTFINDER` ("External editor (BTFINDER)"), `$BTFINDERCUR`, `$BTOBJID`, `$BTSHOWMYITEMS`, `$BTMODEL`, `$BTMODELVIEW`, `$BTSOUND`, `$BTOUTPUT`, `$BTOUTPUTPOWER`, `$BTADDTARGETGROUP`, `$BTPEEK`, and ~12 QUICKLOAD pickers (ships, picking asset, next tier, ingredients, maintenance, effect list, etc.).
- Helpers present: settings, about, splitter, emergency, modman, guid, fertility, ignore, icon library, XML search, translator, icon chooser. `open_build_menu_*` helpers same as building.
- Pass-3: `find_triggers`, `import_trigger`, `trigger_source` (`EditorTriggerSource::Public`), `apply_output_trigger_state`; `reload()` calls `clear_quick_sandbox`.

#### Item — `item_app.rs`
- `handle_menu_command`: 14 vars / 13 patterns = 11 tools + `$M_DEFBUILDMENU` (pager) wired + 2 history not_ported.
- `handle_click`: sidebar, `$DEFTOOLS`, `$DEFXMLSEARCH`→search, `$DEFIMPORT` not_ported, `$BTDONATE`, `$BTTRANS`, `$BTGETFRESHGUID`, `$BTICON`, `$BTSWITCHLANG`, `$BTRELOAD`, `$BTNEWLIST` → `open_new_effect_list_dialog()` → `effectlist_ui::effect_list_dialog` (mods root `settings_app_root/mod-tools/new_mods`; new GUID pushed to `editor.model.item_effect.targets` + `refresh_lists()`), `$BTREMOVEMODE`→`toggle_remove_mode()`, `$BTCALC`→`handle_calc()`, trigger group (`$BTTRIGGERBIND`/`$BTFINDTRIGGER`/`$BTIMPORTTRIGGER` wired; 4 target buttons not_ported), `$BTFINDER` not_ported, plus the largest set of not_ported pickers: 19 QUICKLOAD/QUICKCHOICE calls (effect target, origin, workforce, fertility, replace input, change input, extra goods, ship assembly, passive trade, crafting cost, resident bonus, booster, provided needs, need product/building, resident demand info, expedition, action buff, property preview) and `$BTPEEK` / `$BTSHOWMYITEMS`.
- Helpers present: settings, about, splitter, emergency, modman, guid, fertility, ignore, icon library, XML search, translator, icon chooser, new effect list.
- Pass-3: `find_triggers`, `import_trigger`, `trigger_source` (`EditorTriggerSource::Item`), `apply_output_trigger_state`; `reload()` calls `clear_quick_sandbox`.

#### Vehicle — `vehicle_app.rs`
- `handle_menu_command`: 15 vars / 13 patterns = 11 tools + 2 history + `$IDADDLOADED`/`$IDDEL` not_ported (shipyard selection).
- `handle_click`: sidebar, `$DEFTOOLS`, `$DEFXMLSEARCH`→search, `$DEFIMPORT` not_ported, `$BTDONATE`, `$BTTRANS`, `$BTGETFRESHGUID`, `$BTICON`, `$BTSWITCHLANG`, `$BTRELOAD`, trigger group (`$BTIMPORTTRIGGER`/`$BTFINDTRIGGER`/`$BTTRIGGERBIND` wired; 4 target buttons not_ported), `$BTFINDER`/`$BTFINDERCUR` not_ported, and not_ported model viewer/chooser, fixed-cargo chooser, skin search/cloning, global trade-route load/save, session editor/start options, shipyard buttons, ingredient/maintenance chooser, expedition attribute chooser, import object.
- Helpers present: settings, about, splitter, emergency, modman, guid, fertility, ignore, icon library, XML search, translator, icon chooser. Uses `app::guid_allocator_from_options` (line 506).
- Pass-3: `find_triggers`, `import_trigger`, `trigger_source` (`EditorTriggerSource::Vehicle`), `apply_output_trigger_state`; `reload()` calls `clear_quick_sandbox`.

#### World Map / Session — `worldmap_app.rs` (F60, unchanged during snapshot)
- `handle_menu_command`: 28 vars / 26 patterns = 5 session-menu actions (`$M_BM_ADDMODERATE/ADDCOLONY/ADDARCTIC/DELETE/RENAME`), `$M_BM_ADDAFRICA` not_ported, `$M_DEFWORLDMAPPER` `{}`, `$M_DEFPRODUCT | $DEFPRODUCT`→Product, 11 shared tools, 7 build-menu items, 2 history not_ported.
- `handle_click`: `$BTSAVE` → `save_route_internal(false)`, `$BTSAVEQUIET` → `save_route_internal(true)`, `$BTSAVESET` → `save_set_action()` (writes `world_map_01.fc`, then **always** `not_ported("Saving a session set (.7z, ZIPPACK)")`), `$BTLOADSET` not_ported (`ZIPUNPACK`), `$BTHELPREPLACETRELAWNEY` → help, `$BTFLAGSTOGGLE`/`$WMSHOWALL`/`$WMAUTOBACK` → `toggle_flag_action`, sidebar switches (incl. `$DEFWORLDMAPPER` `{}`), `$DEFTOOLS` dispatch, `$DEFXMLSEARCH`→search, `$DEFIMPORT` not_ported, `$BTMINIMIZE`; flag/expedition slots and `$WMPIC` hit-testing. No `$BTICON`/`$BTTRANS`/`$BTDONATE`/`$BTRELOAD` arms. No trigger buttons/pickers.
- Helpers: settings, about, splitter, emergency, modman, guid, fertility, ignore, icon library, XML search (no translator, no icon chooser, no effect list). `buildmenu_ui` pager/`create_new_menu`/`create_new_prod_chain` wired; `modtool_features::buildmenu::delete_custom_menu` wired.
- No `trigger_output`/`trigger_ui`/`quicksave`/`product_demand` references.

#### Research — `research_app.rs` (F52, updated 03:04:00)
- `handle_menu_command`: 13 vars / 12 patterns = 11 tools + 2 history not_ported. No build-menu items.
- `handle_click`: `$BTSAVEGODLIKEAUTO` toggle, `$BTSAVEGODLIKE`→`save_selected_rows(false)`, `$BTHELPRESEARCH`/`$BTHELPTRIGGER`, `$BTRESEARCHPOPULATION`/`$BTCRAFTINGPOPULATION`→`open_population_picker` (`choice::QuickChoice`; 2 cache-missing fallbacks not_ported), `$BTRESTORERESEARCH`, `$BTLOADRESEARCH`→`open_load_package_choice` (QuickChoice), `$BTCLOSERESEARCH`, `$BTSAVERESEARCH`→`save_research_action`, `$BTEXPORTRESEARCH`→`open_export_prompt`, `$COST_BT_SAVE`/`$COST_BT_RESTORE`, trigger group (`$BTTRIGGERUNHIDE/UNLOCK*` → `open_trigger_picker(TriggerPick)` via QuickChoice with 2 cache-missing fallbacks; `$BTTRIGGERBIND` inert `{}`; `$BTFINDTRIGGER`/`$BTIMPORTTRIGGER` now wired to `find_triggers`/`import_trigger`), sidebar switches (`$DEFPRODUCT..$DEFRESEARCH`, `$DEFRESEARCH` `{}`, `$DEFDOCKLANDS`→Docklands, `$DEFTOOLS` dispatch, `$DEFXMLSEARCH`→search, `$DEFIMPORT` not_ported), `$BTSWITCHLANG`, `$BTMINIMIZE`, `$DEFCANCEL`→`close_research()`, `$BTTRANS`, `$BTFINDER`/`$BTFINDERCUR` not_ported, `$BTDONATE`.
- Helpers: settings, about, splitter, emergency, modman, guid, fertility, ignore, icon library, XML search, translator (no icon chooser, no effect list). No build-menu helper.
- Pass-3: `find_triggers` (uses `trigger_output::EditorTriggerSource::Research.find_target_guid(None)`), `import_trigger`, `trigger_current`, `apply_output_trigger_state`, `trigger_asset_pools`. No `quicksave` usage (no `$BTRELOAD`).

#### Docklands — `docklands_app.rs` (F51, unchanged since 02:17:50)
- No `handle_menu_command`, no `$M_*` vars (F51 report: `menus: 0`, `secondary_windows: 1`). No `crate::<tool module>::` calls at all (only `native::inspect`). Its own doc comment calls the sidebar/keyboard handling "per convention", not part of F51.
- `handle_click` (39 arm patterns): `$BTHELPDOCKLANDS`/`$BTHELPTRIGGER` → `open_help`; `$COST_BT_SAVE`/`$COST_BT_RESTORE`; `$BTTRADEUPDATE`/`$BTTRIGGERUPDATE`; `$BTADDNEWTRADER` → `open_prompt` (`DockAction::AddTrader`); `$BTDELETETRADER`; `$BTTRIGGERSAVEAS` → `open_prompt` (`NewTrigger`); `$BTTRIGGERSAVE`; `$BTTRIGGERREMOVE`; `$BTTRIGGERRESTORE`; `$BTTRIGGERRESTOREALL`; `$BTTRADERRESTORE`; `$BTTRADERLOAD` → `start_import_mod` (uses `QuickChoice::open` once at line 2150); `$BTTRADERSAVE` → `save_all_action`; `$BTEXPORT` → `start_export` (and `open_prompt` `DockAction::ExportMod`); `$BTCLOSE` → `close_action`; `$ICONTEXTTEXT` → `open_quickload("_pProductsAll;_pProductsMODs", …)`; goods/cost slot buttons (`$GOODS[...]`, `$COST_INGREDIENTS[...]`) → `open_quickload("#_pProducts"/"_pProductsAll", …)`; `$BTFINDTRIGGER` → local `find_dock_trigger()`; `$BTIMPORTTRIGGER` → `open_quickload(IMPORT_TRIGGER_FILTER, 2, 0, DockAction::ImportTrigger)`; `$BTTRIGGERBIND` → `toggle_trigger_bind()`; `$BTTRIGGERUNHIDE/UNLOCK*` (4) → `open_trigger_picker(pop, unlock)` → `open_quickload` (`_lPopulation` or `OBJECT_TRIGGER_FILTER`); sidebar `$BTSWITCHLANG`, `$DEFEXPORT`, `$DEFCANCEL`, `$DEFPRODUCT..$DEFRESEARCH` (editor switches; `$DEFDOCKLANDS` `{}`, `$DEFRESEARCH`→Research), `$BTMINIMIZE`, **`$DEFTOOLS` `{}`**.
- Pickers: 7 `open_quickload` call sites (5 direct in handlers/context menu + 2 inside `open_trigger_picker`), 1 direct `QuickChoice::open`, 3 `open_prompt` call sites, plus `crate::quickload::QuickLoad` imported. These are the only native dialog pickers besides the local QuickChoice (research/trader?) flows.
- Keyboard: F1–F6 switch editor, F7 language, F8 not_ported (FILTERXML), F9/Ctrl+O not_ported (IMPORTOBJECT/QUICKLOAD), F10/Ctrl+S `start_export()`.
- Sandbox: see §2 (Docklands `mods_root` default is a notable exception).

---

## 2. Sandbox paths used by the wiring, and the read-only guarantee

### `settings_app_root` (shared by 7 editors)
`settings_ui::settings_app_root(resources)` (`settings_ui.rs:582`):
1. env `MODTOOL_APP_ROOT` (`modtool_features::settings::APP_ROOT_ENV`) if non-empty,
2. else `<workspace_root>/target/tmp/settings-app`,
3. else `%TEMP%/modtool-settings-app`.

`app.rs`, `building_app.rs`, `public_app.rs`, `item_app.rs`, `vehicle_app.rs`, `worldmap_app.rs`, `research_app.rs` all define `tool_sandbox_root() = settings_app_root(&self.resources)`. Under it:

| Path | Used by | Purpose |
|---|---|---|
| `mod-tools/anno/mods` | emergency dialog; fertility `game_mods_dir` | Emergency cleanup / auto-install target |
| `mod-tools/new_mods` | modman manager/composer (`ModManager::new(root, anno)`), effect list (`item_app` `open_new_effect_list_dialog`), fertility `new_mods_dir`, guid manager `new_mods_dir` | Writable mod output (seeded once from shipped `res/BonusMods` via `seed_sandbox_bonus_mods`) |
| `mod-tools/Temp/guids.cache` | `guid_manager_options` | GUID manager cache |
| `mod-tools/Temp/Fertility` | `fertility_options` | Fertility work dir |
| `split-app/` (`bin/assetsplit.txt`, `bin/assetsplit.Backup`, `bin/used_templates.txt` copied from read-only shipped `modtool_dir/bin`; `source_xml/assets.xml` or read-only source) | `open_splitter_dialog` → `split_ui::open_split_assets` | Asset splitter workspace |
| `filterxml/filter_all.txt`, `filterxml/filter_all.Backup` | `open_xml_search_dialog` → `search_ui::filter_xml` | XML search presets/backup |
| `translator/` | `open_translator_dialog` → `translator_ui::gui_translator` | Translation editor workspace |
| `modgraphics/` | `open_icon_chooser_dialog` → `icon_ui::get_item_image` | Icon chooser workspace |
| `trigger-work/EditorFiles` | pass-3 `trigger_editor_files(resources)` in app/building/public/item/vehicle/research: seeded with the small read-only caches (`Trigger/`, `_tTriggers/`, `_lAssets/`, `_lAssets_Items/`) from shipped `EditorFiles` | Working copy for `FINDTRIGGERS`/`IMPORTTRIGGERS`; cache writes (`SAVETRIGGERS`) land here, not in `ModTool_5.5/` |
| `quicksave/` | pass-3 `clear_quick_sandbox(resources)` in app/building/public/item/vehicle (`$BTRELOAD` / `reload_current`): `QuickSaveWorkspace::new(settings_app_root/quicksave)` + `clear_quick_files` | Only quick-file cleanup is wired; `save_quick`/`load_quick` are not called by any editor |
| `settings_app_root` itself (`Settings::load`, `GlobalSettingsOptions::new`, `AboutOptions::new`) | global settings / about dialogs | `AssetEditor.ini` read/write location |
| `<workspace>/target/tmp/buildmenu-ui` (or `%TEMP%/modtool-buildmenu-ui`, `mods/` under it) | `buildmenu_ui::BuildMenuContext::from_resources` in building/public/worldmap | Writable build-menu working copy; reads from shipped `EditorFiles` read-only |

Other modules invoked by the wiring with their own sandboxes:
- `ignore_ui::IgnoreModsOptions::sandbox`: `target/modtool-work/ModTool` (app dir; `Temp/ignore.cache`) and game dir `MODTOOL_GAME_DIR` or `target/worldmap-game`, mods dir `<game_dir>/mods`.
- `icon_ui::select_and_generate_icon_library`: reads `IconLibrary::load_modtool_caches(&modtool_dir, ...)` from the shipped `modtool_dir`; editors pass no destination path (the helper/dialog chooses its output location; not traced further here).

### Editor-specific roots
- **World Map**: `app.rs` read-only side = `resources.modtool_dir` (shipped `ModTool_5.5/ModTool`) with fallback `<workspace>/ModTool_5.5/ModTool`; writable `game_dir` = `MODTOOL_GAME_DIR` env or `<workspace>/target/worldmap-game` (fallback relative `target/worldmap-game`); `WorldMapLayout::new(game_dir, app_dir)`. Tool dialogs use `settings_app_root`.
- **Research**: `work_root` = `opts.modtool_dir` if explicitly provided, else `<workspace>/target/tmp/research-app` (or `%TEMP%/modtool-research/target/tmp/research-app`); `ResearchLayout::from_app_root(work_root)`. Tool dialogs use `settings_app_root`.
- **Docklands**: `workspace_dir` = `MODTOOL_DOCKLANDS_WORKSPACE` env or `<workspace>/target/tmp/docklands_workspace` (fallback `%TEMP%/modtool_docklands_workspace`); source = shipped `EditorFiles/TradeContractFeature` read-only; `editor_files_dir = workspace_dir/EditorFiles`; `graphics_dir = workspace_dir/modgraphics`. **Exception:** `mods_root` = `opts.auto_save` if given, else `resources.modtool_dir.join("new_mods")` (or shipped `EditorFiles` parent's `new_mods`), i.e. by default the shipped `ModTool_5.5/ModTool/new_mods` when the app is launched normally (`--modtool-dir`/`MODTOOL_DIR` not overridden). Docklands save/export (`$BTTRADERSAVE`, `$BTEXPORT`, `$COST_BT_SAVE`, `$BTTRIGGERSAVE`) writes under `mods_root` (`_0Global`, `_dock_docklands`). This is the one editor whose default output root does **not** sit under a `target/tmp` sandbox; the Docklands integration tests pass `auto_save: Some(override_root)` / a sandboxed `modtool_dir`, so they do not exercise the default path. Flagged for the lead.
- **Read-only guarantee**: the other seven editors and the shared helpers never write into `ModTool_5.5/`: all mutable outputs go to `settings_app_root`, `target/tmp/...`, `target/worldmap-game` / `MODTOOL_GAME_DIR`, or `target/modtool-work`; the shipped tree is only read (`modtool_dir`, `editor_files`, `res`), and `seed_sandbox_bonus_mods` copies from it. The Product export flow writes only through the user's Save-As dialog (`save_file_dialog`). Caveat: the Docklands `mods_root` default above is the only code path observed that can target shipped `ModTool_5.5/ModTool/new_mods`.

---

## 3. Remaining `not_ported` inventory (post-pass-3, snapshot 03:10:13)

Counts are `.not_ported(...)` call sites per editor (the `fn not_ported` definitions are excluded). Some calls are conditional fallbacks (missing cache / missing shipped files / QuickLoad errors) rather than always-on stubs; those are marked **[fallback]**.

**Total: 141 calls** (was 150 before the 03:04–03:06 pass-3 landing): app 11, building 26, public 25, item 29, vehicle 22, worldmap 10, research 15, docklands 3.

| Category | Product (`app`) | Building | Public | Item | Vehicle | WorldMap | Research | Docklands | Total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| history / finder (`CHECKHISTORY`, `GLOBALFINDER`, `CREATEHISTORYGUI`, external editor) | 3 | 1 | 3 | 2 | 3 | 1 | 3 | 0 | **16** |
| trigger (target chooser / radio quick edit / cache-missing picker fallbacks) | 0 | 2 | 1 | 1 | 1 | 0 | 2 | 0 | **7** |
| model chooser / viewer (`GETMODEL`, `MODELVIEWER`) | 0 | 2 | 2 | 0 | 2 | 0 | 0 | 0 | **6** |
| help viewer (`INFOBOX` / online help) | 2 | 3 | 2 | 2 | 2 | 2 | 2 | 0 | **15** |
| import object (`IMPORTOBJECT/QUICKLOAD`) | 0 | 3 | 3 | 3 | 3 | 3 | 3 | 2 | **20** |
| QUICKLOAD / QUICKCHOICE pickers | 2 | 7 | 12 | 19 | 4 | 0 | 0 | 0 | **44** |
| icon library (`GENICONLIB`) | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 0 | **7** |
| other / editor-specific | 3 | 7 | 1 | 1 | 6 | 3 | 4 | 1 | **26** |
| **Total** | **11** | **26** | **25** | **29** | **22** | **10** | **15** | **3** | **141** |

### 3.1 Product — `app.rs` (11)
- 834 `Object ID chooser cache (res/cache/product_ids.cache)` [fallback in `open_choice` when cache empty]
- 1433 `Global finder (GLOBALFINDER)` (`$BTFINDER`)
- 1434 `History list (CREATEHISTORYGUI)` (`$BTFINDERCUR`)
- 1454, 1455 `Producer/consumer list (SHOWPRODUCER/SHOWCOSUMENTS)` (`$BTFINDPRODUCER`, `$BTFINDCONSUMER`)
- 1500 `Warehouse icon grid (UPDATEWAREHOUSE icon cache)` (`$MENUARR[...]`)
- 1509 `Create icon library (GENICONLIB)` [fallback when `resources.modtool_dir` is `None`]
- 2232 `History/finder (CHECKHISTORY)` (`$M_HIST_DEL` / `$M_HIST_SHOW`)
- 2269, 2299 `Help viewer (INFOBOX)` [fallbacks in `open_help` when no `modtool_dir` / no `html/<lang>/modtool.htm`]
- 2348 `Import dialog (QUICKLOAD: {error})` [fallback when the prompt/QuickLoad cannot open]

Ported helpers awaiting wiring here: `history_ui::open_history` / `finder_ui::global_finder` (0 editor refs); `product_demand` is now wired (removed 3 calls: demand preview, demand editor, PRODPOP buttons), `trigger_output`/`trigger_ui` are now wired for find/import (removed `$BTIMPORTTRIGGER`), `quicksave` workspace cleanup is wired on reload. Producer/consumer list and warehouse icon grid have no dedicated ported helper found in `lib.rs`.

### 3.2 Farm / Factory — `building_app.rs` (26)
- 868 `Object ID chooser cache (res/cache/*_ids.cache)` **[fallback]**
- 889 `Free-area type chooser cache (res/cache/freeAreaTypes.cache)` **[fallback]**
- 970, 972 `Import object (IMPORTOBJECT/QUICKLOAD)` (F9, Ctrl+O)
- 1005 `Create icon library (GENICONLIB)` **[fallback]**
- 1778 `History/finder (CHECKHISTORY)` (`$M_HIST_DEL`/`$M_HIST_SHOW`)
- 1927 `Online help (INFOBOX URL)` (`$BTONLINEHELPBUILDMENU`; public opens the URL instead)
- 1950 `Import object (IMPORTOBJECT/QUICKLOAD)` (`$DEFIMPORT`)
- 2003 `Participant quick edit (HANDLETRIGGERRADIO)` (`$CPARTICIPANTSQUICK`; radio sync itself now uses `trigger_output::{trigger_ui_snapshot, trigger_control_var}`)
- 2023 `Model chooser (GETMODEL)` (`$BTMODEL`)
- 2024 `3D model viewer (MODELVIEWER)` (`$BTMODELVIEW`)
- 2026 `Reset to last object GUID ($G_LASTGUID)` (`$BTMODELDEF | $BTSOUNDDEF`)
- 2028 `Sound-set chooser (QUICKLOAD #_tFarms;#_tFactories)` (`$BTSOUND`)
- 2030 `Module/booster chooser (QUICKLOAD)` (`$BTBOOSTER | $BTOBJFERTI | $BTMODULE`)
- 2032 `Farm field cloning (CLONEFARMFIELD)` (`$BTCLONEFARMFIELD`) — **ported helper `clonefarmfield_ui::open_clone_farm_field` exists (0 editor refs)**
- 2034 `Add target group (QUICKLOAD #_lEffects)` (`$BTADDTARGETGROUP`)
- 2038 `Ingredient/maintenance product chooser (QUICKLOAD #_pProducts)`
- 2040 `Output product chooser (QUICKLOAD #_pProducts)` (`$BTTIER0`)
- 2042 `Production-chain tier editing (CREATETIERS)`
- 2053 `Build menu editing (CHECKBUILDMENU/SETBUILDMENUENTRIES)`
- 2056 `Build menu entry buttons (UPDATEMENUPREVIEW)`
- 2064 `Trigger target chooser (QUICKLOAD)` (`$BTTRIGGERUNHIDE/UNLOCK*`, 4 buttons)
- 2065 `Region conversion (CONVERTREGION)`
- 2066 `Show my items (SHOWMYITEMS)`
- 2087, 2113 `Help viewer (INFOBOX)` **[fallbacks]**

### 3.3 Public — `public_app.rs` (25)
- 2243, 2245 `Import object (IMPORTOBJECT/QUICKLOAD)` (F9, Ctrl+O); 3079 `$DEFIMPORT`
- 2454 `Create icon library (GENICONLIB)` **[fallback]**
- 2951 `History/finder (CHECKHISTORY)` (`$M_HIST_DEL`/`$M_HIST_SHOW`)
- 2989 `Ship selection (QUICKLOAD #_sShips)` (`$YARDMENUADD`)
- 3082 `External editor (BTFINDER)` (`$BTFINDER`)
- 3083 `History/finder (CHECKHISTORY)` (`$BTFINDERCUR`)
- 3087 `Object ID chooser (QUICKCHOICE)` (`$BTOBJID`)
- 3088 `Show my items (SHOWMYITEMS)`
- 3089 `Model chooser (GETMODEL)`; 3090 `3D model viewer (MODELVIEWER)`
- 3092 `Sound-set chooser (QUICKLOAD #_tFarms;#_tFactories)`
- 3094 `Output product chooser (QUICKLOAD #_pProducts)`; 3096 `PublicService output chooser (QUICKLOAD #_pProducts)`
- 3099 `Picking asset chooser (QUICKLOAD _tPublicWarehouse;_tPublicMODs)`; 3103 `Next tier chooser (QUICKLOAD _tPublicWarehouse;_tPublicMODs)`
- 3113 `Ingredient product chooser (QUICKLOAD #_pProducts)`; 3116 `Maintenance product chooser (QUICKLOAD #_pProducts)`
- 3118 `Effect-list chooser (QUICKLOAD #_lEffects)`; 3146 `Effect-list content viewer (TRACELISTFROMLV/QUICKCHOICE)` (`$BTPEEK`)
- 3216 `Trigger target chooser (QUICKLOAD)` (4 target buttons)
- 3724 `Ship selection (QUICKLOAD #_sShips)` (second site)
- 3849, 3866 `Help viewer (INFOBOX)` **[fallbacks]**

### 3.4 Item — `item_app.rs` (29)
- 2140, 2143 `Import object (IMPORTOBJECT/QUICKLOAD)` (F9, Ctrl+O); 2660 `$DEFIMPORT`
- 2320 `Create icon library (GENICONLIB)` **[fallback]**
- 2568 `History/finder (CHECKHISTORY)` (`$M_HIST_DEL`/`$M_HIST_SHOW`)
- 2663 `Global finder/history (GLOBALFINDER)` (`$BTFINDER`)
- 2664 `Show related items (SHOWRELATEDITEMS/WatchDog)` (`$BTSHOWMYITEMS`)
- 2670 `List contents (QUICKCHOICE)` (`$BTPEEK`); 2671 `Effect target chooser (QUICKLOAD)` (`$BTADDTARGETGROUP`)
- 2688 `Origin list chooser (QUICKLOAD _sResearch;traders;RewardItemPool;RewardPool)`
- 2718 `Workforce list chooser (QUICKLOAD _lWorkforce)`; 2721 `Fertility list chooser (QUICKLOAD _lFertility)`
- 2723 `Replace input chooser (GETOBJECTREPLACE)`; 2732 `Change input product chooser (QUICKLOAD #_pProduct)`
- 2743 `Extra goods chooser (QUICKLOAD #_pProducts)`; 2757 `Ship assembly option chooser (QUICKLOAD #_sShips)`
- 2771 `Passive trade product chooser (QUICKLOAD #_pProducts)`
- 2773 `Crafting cost chooser (GETOBJECTPERCENT)` — **ported helpers `pickers::get_object_percent` / `pickers::get_object_replace` exist (0 editor refs)**
- 2782 `Resident bonus chooser (QUICKLOAD _pProductsBasics;Luxury;MODs)`
- 2793 `Booster chooser (QUICKLOAD + Population cache)`
- 2796 `Provided needs chooser (QUICKLOAD #_pProducts)`; 2806 `Need product/building chooser (QUICKLOAD #_pProducts)`
- 2811 `Resident demand information (QUICKCHOICE)`
- 2814 `Expedition bonus chooser (QUICKLOAD #_lExpedition)`; 2816 `Action buff chooser (QUICKLOAD #_tBuff)`; 2817 `Property preview (PROPSPREVIEW)` (`$BTACTIONBUFFPEEK`)
- 2825 `Trigger target chooser (QUICKLOAD)` (4 target buttons)
- 3425, 3451 `Help viewer (INFOBOX)` **[fallbacks]**

`$BTNEWLIST` → `effectlist_ui::effect_list_dialog` is wired (the trigger-import not_ported call was removed by pass 3).

### 3.5 Vehicle — `vehicle_app.rs` (22)
- 1186, 1189 `Import object (IMPORTOBJECT/QUICKLOAD)` (F9, Ctrl+O); 1956 `$DEFIMPORT`
- 1367 `Create icon library (GENICONLIB)` **[fallback]**
- 1711 `History/finder (CHECKHISTORY)` (`$M_HIST_DEL`/`$M_HIST_SHOW`)
- 1724 `Shipyard selection editor (LOADSHIPYARDS/SAVESHIPYARDS)` (`$IDADDLOADED`/`$IDDEL`)
- 1925, 2014 `Shipyard selection editor (LISTSHIPYARDMODS/XMLSAVESHIPYARDS)` (shipyard up/down/restore/type buttons)
- 1939 `Global finder (GLOBALFINDER)` (`$BTFINDER`); 1940 `History/finder (CHECKHISTORY)` (`$BTFINDERCUR`)
- 1974 `3D model viewer (MODELVIEWER; external ModelView.exe is not used)`; 1976 `Model chooser (GETMODEL)`
- 1979 `Fixed-cargo product chooser (QUICKLOAD #_pProducts)`
- 1990 `Skin search (WatchDog skin list + QUICKLOAD)`; 1993 `Skin cloning (GETUSERVALUES + MODCLONE)` (`dialogs::get_user_values` exists, 0 editor refs)
- 2006 `Global trade-route load/save (LOADTRADEROUTE/SAVETRADEROUTE + CREATEMOD)`
- 2011 `Session editor / start options (WORLDMAPPER/CREATEGLOBALGUI)`
- 2024 `Ingredient/maintenance product chooser (QUICKLOAD #_pProducts)`
- 2028 `Expedition attribute chooser (SETEXPEDITION/QUICKLOAD #_lExpeditionAll)`
- 2053 `Trigger target chooser (QUICKLOAD)` (4 target buttons)
- 2188, 2214 `Help viewer (INFOBOX)` **[fallbacks]**

Pass 3 removed the "Trigger cache editing (FINDTRIGGERS/IMPORTTRIGGERS)" call (find/import/bind now wired).

### 3.6 World Map — `worldmap_app.rs` (10, unchanged)
- 1582 `Saving a session set (.7z, ZIPPACK)` (always reached after `.fc` save in `save_set_action`)
- 1787 `Create icon library (GENICONLIB)` **[fallback]**
- 2192 `Add Enbesan session (disabled in source)` (`$M_BM_ADDAFRICA`; disabled in original)
- 2197 `History/finder (CHECKHISTORY)` (`$M_HIST_DEL`/`$M_HIST_SHOW`)
- 2245 `Loading a session set (.7z, ZIPUNPACK)` (`$BTLOADSET`)
- 2294 `Import object (IMPORTOBJECT/QUICKLOAD)` (`$DEFIMPORT`); 2332, 2335 same (F9, Ctrl+O)
- 2491, 2517 `Help viewer (INFOBOX)` **[fallbacks]**

No ported helper for .7z packing/unpacking in `lib.rs`; history/finder helpers exist but are unwired.

### 3.7 Research — `research_app.rs` (15)
- 1183, 1187 `Import object (IMPORTOBJECT/QUICKLOAD)` (F9, Ctrl+O); 1885 `$DEFIMPORT`
- 1364 `Create icon library (GENICONLIB)` **[fallback]**
- 1605 `History/finder (CHECKHISTORY)` (`$M_HIST_DEL`/`$M_HIST_SHOW`)
- 1890 `Global finder (GLOBALFINDER)` (`$BTFINDER`); 1891 `History/finder (CHECKHISTORY)` (`$BTFINDERCUR`)
- 1913, 1939 `Help viewer (INFOBOX)` **[fallbacks]**
- 2213, 2222 `Population/workforce picker (EditorFiles list cache missing)` **[fallbacks]** in the implemented QuickChoice pickers
- 2239, 2244 `Ingredient product chooser (EditorFiles _pProducts cache missing)` **[fallbacks]**
- 2261, 2275 `Trigger target chooser (EditorFiles list cache missing)` **[fallbacks]** in `open_trigger_picker`

Pass 3 removed the two trigger find/import stubs ("Import original trigger …", "Find original trigger …"); find/import now use `trigger_output` + `trigger_ui`.

### 3.8 Docklands — `docklands_app.rs` (3, unchanged)
- 1220 `XML-Search (FILTERXML)` (F8) — **ported `search_ui::filter_xml` exists and is wired in all other 7 editors; Docklands has no `open_xml_search_dialog`/sandbox helper**
- 1221 `Import object (IMPORTOBJECT/QUICKLOAD)` (F9); 1224 same (Ctrl+O)

### 3.9 Which ported helpers exist but are not wired (or only partly wired)
- `history_ui::open_history` (F28, 6 tests passing per `verification.txt`) and `finder_ui::global_finder` — **0 editor references**; 16 history/finder `not_ported` calls remain, all `$M_HIST_DEL`/`$M_HIST_SHOW` and `$BTFINDER*` markers.
- `trigger_output` / `trigger_ui` — **now wired** for `$BTFINDTRIGGER` + `$BTIMPORTTRIGGER` in app/building/public/item/vehicle/research (pass 3, 03:04–03:06; `tests/trigger_ui.rs` modified 02:56:33 and `src/trigger_ui.rs` 02:58:41; `verification.txt` 03:07:54 revision records `trigger_ui` 5 passed and `trigger_output` 6 passed). Still **not** wired: `trigger_output::output_triggers` / `create_mod_trigger` / `append_output_triggers` (0 editor references — export flows still do not emit trigger XML); trigger **target** choosers remain `not_ported` in building/public/item/vehicle (7 target/radio `not_ported` calls total) while app/docklands use QUICKLOAD and research uses QuickChoice.
- `product_demand.rs` — **now wired in `app.rs`** (03:06:08–03:06:34): `$DEFPOPULATION` preview, `$PRODPOP_*` add/delete/reset/rate buttons, consumer picker via QUICKLOAD `_lPopulation`, `save_demand_values` on every change and at the start of `export_product()`. `verification.txt` 03:07:54 records `product_demand` 15 integration tests + 5 lib units passing. No other editor references it (not expected).
- `quicksave.rs` — **only partly wired**: `clear_quick_sandbox` → `quicksave::{QuickSaveWorkspace::new(settings_app_root/quicksave), clear_quick_files}` is called from `reload_current`/`reload` (`$BTRELOAD`) in app/building/public/item/vehicle. `save_quick`, `load_quick`, `<ModTool>` block (`parse_modtool_data`, `write_modtool_data_file`, `apply_modtool_data_to_xml`, `modtool_block_xml`), `save_languages`, `restore_editor_state` have **0 editor references**.
- `clonefarmfield_ui::open_clone_farm_field` — 0 editor references; building `$BTCLONEFARMFIELD` still `not_ported` (line 2032).
- `itempreview_ui` (F10) — landed 02:57:30, **0 editor references**; no `$ITEMPREVIEW`/preview handler in any editor.
- `cropsession_ui::open_crop_session` (F61 `CROPSESSIONSHOT`) — 0 editor references; no `$CROPSESSION*` handler in worldmap.
- `overlay_ui` (F45/F05/F12/F13) — 0 references anywhere in editor/shared shell; no startup splash/overlay wiring.
- `pickers.rs` / `dialogs.rs` helpers — 0 editor references (`get_object_percent`, `get_object_replace`, `get_user_values`, `file_dlg`, …); item `$BTCRAFTING` / `$BTREPLACEADD` and vehicle `$BTCLONESKIN` still `not_ported`.
- `effectlist_ui::effect_list_dialog` — wired only for `$BTNEWLIST` in `item_app.rs`; `$BTPEEK`/effect-list content viewer and `$BTADDTARGETGROUP` remain `not_ported`.
- `buildmenu_ui::BuildMenuContext::with_allocator` — 0 callers; `--creator`/`--guid-registry` allocator is not passed to build-menu context (see §1.1).
- `search_ui::filter_xml` — wired in 7 editors; Docklands F8 still `not_ported`.

---

## 4. Tests covering the wiring

### 4.1 Test targets present in `crates/modtool-gui/tests/` (snapshot)
Editor / shell / editor-adjacent targets:
- Product / shared: `native_window.rs`, `parity.rs`, `product_model.rs`, `quickload.rs`, `packaging.rs`, `form_tables_extra.rs`, `guid_alloc.rs`, `native_runtime_extras.rs`, `native_runtime_fg_tips.rs`
- Farm / Factory: `building_model.rs`, `building_parity.rs`, `building_window.rs`
- Item: `item_app.rs`, `item_window.rs`, `itempreview_ui.rs` (target touched 03:11:53)
- Vehicle: `vehicle_app.rs`, `vehicle_window.rs`
- Public: `public_app.rs`, `public_window.rs`
- Research: `research_app.rs`, `research_window.rs`
- WorldMap: `worldmap_app.rs`, `worldmap_window.rs`
- Docklands: `docklands_app.rs`, `docklands_window.rs`
- Tool/dialog targets: 33 targets listed in `verification.txt` / `tool-ui-evidence.md` (see 4.3) plus `product_demand.rs`, `quicksave.rs`, `trigger_output.rs`, `trigger_ui.rs`, `overlay_ui.rs`, `history_ui.rs`, `clonefarmfield_ui.rs`, `cropsession_ui.rs`, `finder_ui.rs`, `settings_ui.rs`, etc.

What the editor targets exercise (names read from the files):
- `docklands_app.rs`: initialises controls without loading; keyboard and sidebar request editors (`docklands_keyboard_and_sidebar_request_editors`); auto-save export without prompts; bind/edit/save/export roundtrip; import without mods / empty trigger cache notices.
- `item_app.rs`: initialise without loading; real retail bind/edit/export/clone; default GUID.
- `public_app.rs`: initialise without catalog; bind profiles/export; clone/export full asset.
- `research_app.rs`: bind real editor data, edit and language switch; save/export/import/restore roundtrip; dump report form/bound state.
- `vehicle_app.rs`, `vehicle_window.rs`, `item_window.rs`, `public_window.rs`, `research_window.rs`, `docklands_window.rs`, `worldmap_window.rs`, `worldmap_app.rs`, `building_window.rs`, `building_model.rs`, `building_parity.rs`, `native_window.rs`, `parity.rs`, `product_model.rs`, `guid_alloc.rs` (launch options `--creator`/`--guid-registry` pair validation).
- **Blocking modal menu/button invocations (`mod_manager`, `mod_composer`, `settings_ui::open_global_settings`, `open_about`, `open_emergency`, `open_split_assets`, `create_guid_manager`, `create_fertility_gui`, `create_ignore_gui`, `select_and_generate_icon_library`, `filter_xml`, `gui_translator`, `get_item_image`, `effect_list_dialog`, `create_build_menu_gui`/`create_new_menu`/`create_new_prod_chain`, `trigger_ui::resolve_triggers_with_picker`/`pick_trigger_import`, `product_demand::open_preview`, `history_ui::open_history`, `finder_ui::global_finder`, `clonefarmfield_ui::open_clone_farm_field`, `open_crop_session`, `overlay_ui`) are not automated by the editor app tests** — those tests drive initialise/edit/export/roundtrip paths and keyboard/sidebar switches; the individual tool/dialog modules are covered by their own integration targets (see 4.2). No test target named `editor_wiring` exists.

### 4.2 Pass counts recorded in the evidence docs
- `verification.txt` (read at 03:10; mtime 03:07:54, updated by another task during this snapshot):
  - `cargo test -p modtool-gui --doc`: 3 passed.
  - `cargo test -p modtool-gui --lib`: **71 passed** (03:06 run; earlier 02:49 snapshot was 70).
  - Targeted 10-target integration run: **64 passed** — `itempreview_ui` 3, `clonefarmfield_ui` 4, `cropsession_ui` 3, `infomsg_ui` 5, **`trigger_ui` 5 (now compiles and passes; supersedes the 02:52 in-progress compile-failure note)**, **`product_demand` 15**, `quicksave` 16, `trigger_output` 6, `native_runtime_extras` 5, `native_runtime_fg_tips` 2.
  - Earlier section (02:43/02:52 snapshots) still present: 33 tool/runtime targets, 244 passed (22 baseline = 182 + 11 additional = 62), lib 70; engine `modtool-features` 414, `modtool-mods` 85, `modtool-cli` 25; release reports generated 03:04:29+ (`release-native-report-*.txt`, summary file added).
- `tool-ui-evidence.md` (72,413 B @ 03:11:26 when listed, not read in full after that update): per-module AutoIt line maps and the 22-target baseline; the 03:07:54 `verification.txt` section supersedes its earlier `trigger_ui`/`product_demand`/`itempreview_ui` in-progress notes.
- **Not recorded in either doc at this snapshot**: per-target pass counts for the editor-app targets `docklands_app`, `item_app`, `public_app`, `research_app`, `vehicle_app`, `worldmap_app`, `docklands_window`, `item_window`, `public_window`, `research_window`, `vehicle_window`, `worldmap_window`, `building_model`, `building_parity`, `building_window`, `form_tables_extra`, `packaging`, `guid_alloc` (the base block in `verification.txt` from 22:08 only lists lib 11 / `native_window` 3 / `parity` 6 / `product_model` 7 / `quickload` 3). This task did not re-run them.
- Note: `tests/item_app.rs` and `tests/itempreview_ui.rs` were modified at 03:11:49–03:11:53, i.e. after the source snapshot; any pass counts for those targets in older docs may be stale.

---

## 5. Gap list for the lead's next wiring pass

1. **Quick-save / save-export completion (`quicksave.rs`)**: `$DEFSAVE`/`$DEFLOAD` are not literal control vars in any generated `form_data*.rs`; no editor has a quick-save/load flow calling `quicksave::{save_quick, load_quick}`. `$BTRELOAD` now calls only `clear_quick_sandbox` (`clear_quick_files`). Still unwired everywhere: `<ModTool>` block (`parse_modtool_data`/`write_modtool_data_file`/`apply_modtool_data_to_xml`/`modtool_block_xml`), `SAVELANGUAGES` confirmation/export (`save_languages`, `render_language_modops`), `restore_editor_state`. Export tails still print notes: Product `export_product()` (line ~2830) "Not ported yet: mod folder creation (CREATEMOD), modtool.tag, language file export (SAVELANGUAGES), trigger generation, warehouse-list ModOps"; Public (~4336) SAVELANGUAGES/SAVEMODTOOLDATA/MAKEJSON/auto-install; Item (~3819) SAVELANGUAGES + MOD packaging; Vehicle notes "Trigger XML output (OUTPUTTRIGGERS) is not ported" / SAVELANGUAGES / SAVESKINS / PICKUPMODS.
2. **`OUTPUTTRIGGERS` in export flows**: `trigger_output::{output_triggers, append_output_triggers, create_mod_trigger, create_mod_trigger_for_editor}` have 0 editor references. Trigger **find/import** is now wired in 6 editors, and vehicle export still reports `OUTPUTTRIGGERS` as not ported; Product export notes "trigger generation" not ported.
3. **Trigger target pickers / participant quick edit**: building/public/item/vehicle leave `$BTTRIGGERUNHIDE/UNLOCK*` as `not_ported("Trigger target chooser (QUICKLOAD)")`; building `$CPARTICIPANTSQUICK` is `not_ported("Participant quick edit (HANDLETRIGGERRADIO)")` even though `trigger_output::{trigger_control_var, trigger_ui_snapshot}` are now imported for radio sync. App/docklands use QUICKLOAD, research uses QuickChoice — no single unified `trigger_ui` target picker wiring yet.
4. **Product demand**: mostly closed in `app.rs` (preview/editor/rate/add/delete/reset/save wired; `export_product()` calls `save_demand_values(true)`). Residual to verify: whether the demand data plan (`product_demand::build_demand_data_plan` / `DemandDataPlan`) is actually emitted into the exported XML/dedicated files (only `save_demand_values` call at export start and the export notes were inspected here; `SAVEDEMANDVALUES`/`REFRESHDEMAND` are not literal form vars). `$DEFPOPULATION` help anchor `#demands` wired.
5. **History panel / finder**: `$M_HIST_DEL`/`$M_HIST_SHOW` (`not_ported("History/finder (CHECKHISTORY)")`) in all 7 menu editors; `$BTFINDERCUR` in app/public/vehicle/research; `$BTFINDER` in app/item/vehicle/research (and public "External editor"); `history_ui::open_history` and `finder_ui::global_finder` have 0 editor references. Also item/buildings/etc. have no history panel integration even though `history_ui` tests pass (6) and `history_ui` is 61,919 B.
6. **Remaining QUICKLOAD/QUICKCHOICE pickers (44 calls)**: heaviest in Item (19: origin/workforce/fertility/replace/change input/extra goods/ship assembly/passive trade/crafting cost/resident bonus/booster/provided needs/need product/expedition/action buff/property preview/etc.) and Public (12: ships, picking asset, next tier, 3× product choosers, maintenance, effect list, effect-list content viewer). `pickers::{get_object_percent, get_object_replace}`, `dialogs::get_user_values`, `pickers::quick_from_dict` exist but have 0 editor refs. `$BTOBJID` is wired in app/building via `choice::QuickChoice` but `not_ported` in public. `$BTPEEK` (item/public) and `$BTADDTARGETGROUP` (building/public/item) remain `not_ported`. `$BTSHOWMYITEMS` in building/public; `$BTSHOWMYITEMS` wording in item ("Show related items … WatchDog").
7. **Model viewer / chooser**: `$BTMODEL`/`$BTMODELVIEW` (`GETMODEL`/`MODELVIEWER`) remain `not_ported` in building (2), public (2), vehicle (2); no model-viewer module exists in `lib.rs`. `clonefarmfield_ui::open_clone_farm_field` exists (0 refs) and `$BTCLONEFARMFIELD` is still `not_ported` in building; `itempreview_ui` (F10, landed 02:57:30) and `cropsession_ui` (F61) have 0 editor refs.
8. **Overlay/splash startup**: `overlay_ui` (F45/F05/F12/F13; 11 tests passing) has 0 references in `app.rs`/`lib.rs`/`main.rs`; `app::run` has no splash/overlay startup or shutdown calls.
9. **CLI/editor `--creator` GuidAllocator → build-menu context**: `buildmenu_ui::BuildMenuContext::with_allocator` has 0 callers; `build_menu_writable_context()` in building/public/worldmap uses `BuildMenuContext::from_resources` (allocator `None`, catalog `None`). Editors' own clone paths do receive the allocator via `app::guid_allocator_from_options` (Product, building, public, item, vehicle, worldmap; research/docklands do not parse `--creator`/`--guid-registry` at all).
10. **Docklands**: no tool-menu wiring at all (`$DEFTOOLS => {}`, no `handle_menu_command`); F8 XML search is `not_ported` despite `search_ui::filter_xml` being wired in all other 7 editors (needs `open_xml_search_dialog` + `filterxml` sandbox helper); F9/Ctrl+O import not wired (`$DEFIMPORT` absent); `$DEFDOCKLANDS => {}`; **`mods_root` defaults to shipped `ModTool_5.5/ModTool/new_mods`** unless `--auto-save`/`--modtool-dir`/`MODTOOL_DIR` overrides it — should be routed to a `target/tmp/...` sandbox like the other editors.
11. **Other smaller gaps**: building `$BTONLINEHELPBUILDMENU` not_ported while public opens `ONLINE_BUILD_MENU_URL`; worldmap `$BTSAVESET` always stops at `not_ported("Saving a session set (.7z, ZIPPACK)")` and `$BTLOADSET` is `not_ported("…ZIPUNPACK")`; worldmap `$M_BM_ADDAFRICA` intentionally not_ported (disabled in source); research/vehicle/docklands 7z/trade-route/shipyard/skin/session-editor features have no ported helpers found; worldmap `$M_DEFWORLDMAPPER` is an empty no-op (already active, fine).

---

## 6. Stale / inconsistent handlers found

- **`$BTFINDTRIGGER` mapping is inconsistent across editors (pre-pass-3 and still):** after pass 3, app/building/public/item/vehicle/research all call a local `find_triggers()` built on `trigger_ui::resolve_triggers_with_picker` + `trigger_output`; Research uses `EditorTriggerSource::Research.find_target_guid(None)` and building uses `Farm`/`Factory`; Docklands still uses its own local `find_dock_trigger()` (cache scan for `601470`) and `open_quickload` for import, not `trigger_output`/`trigger_ui`. Before pass 3, public mapped `$BTFINDTRIGGER` to `reload_trigger_cache()` (only reloaded the cache) while others were `not_ported` — that inconsistency was resolved by the pass-3 edit, but Docklands remains outside the shared flow.
- **Trigger target buttons:** `$BTTRIGGERUNHIDE/UNLOCK*` are still `not_ported("Trigger target chooser (QUICKLOAD)")` in building/public/item/vehicle, while app and Docklands open QUICKLOAD directly and Research uses QuickChoice (`open_trigger_picker`), with cache-missing fallbacks reported as `not_ported`. Inconsistent coverage across editors for the same four F-key/trigger buttons.
- **`$DEFTOOLS` and `$DEFDOCKLANDS` in Docklands** are empty arms `{}` kept "per convention"; F51 has no menus, so `$DEFTOOLS` does nothing (and no tool dialog helpers exist in `docklands_app.rs`).
- **Building vs Public online build-menu help:** `$BTONLINEHELPBUILDMENU` is `not_ported("Online help (INFOBOX URL)")` in building, but `open_url(ONLINE_BUILD_MENU_URL)` in public (same button, different behavior).
- **`$BTFINDER` semantics differ:** app "Global finder (GLOBALFINDER)", public "External editor (BTFINDER)", item "Global finder/history (GLOBALFINDER)", vehicle/research "Global finder (GLOBALFINDER)", all `not_ported`; `$BTFINDERCUR` is "History list (CREATEHISTORYGUI)" in app vs "History/finder (CHECKHISTORY)" in public/vehicle/research.
- **Worldmap `$M_DEFWORLDMAPPER` is an empty `{}` arm** while all other editors call `request_editor(EditorKind::WorldMap)` (intentional: already active). `$M_DEFPRODUCT | $DEFPRODUCT` is handled in `handle_menu_command` as well as `handle_click`.
- **Worldmap `$BTSAVESET`** always reports `not_ported` for ZIP PACK after writing `world_map_01.fc`; the button is wired but the feature is only half done.
- **`Build menu editing (CHECKBUILDMENU/SETBUILDMENUENTRIES)` and `Build menu entry buttons (UPDATEMENUPREVIEW)`** remain `not_ported` in building/vehicle/... even though the `$M_DEFBUILDMENU`/`$M_BM_*` menu dialogs are wired (building lines 2053/2056; 2056 counts `UPDATEMENUPREVIEW` entry buttons).
- **Product form vs build-menu tools:** Product (`app.rs`) has no `$M_DEFBUILDMENU` handler; `$M_DEFBUILDMENU` only appears in building/public/item/worldmap/menu_ui. Research has no build-menu handlers either. Item has only the pager, no `$M_BM_*` custom-menu actions, while building/public/worldmap have all seven.
- **`HANDLETRIGGERRADIO` hybrid:** building imports `trigger_output::{trigger_ui_snapshot, trigger_control_var}` and syncs radio controls, but `$CPARTICIPANTSQUICK` is still `not_ported("Participant quick edit (HANDLETRIGGERRADIO)")` — partial adoption.
- **Evidence-doc drift (outside this task):** `verification.txt` / `tool-ui-evidence.md` earlier sections (02:43–02:52) still contain the superseded statements that `trigger_ui` fails to compile, `product_demand` has no integration target / is unwired, and `itempreview_ui.rs` is a 1-line placeholder; the 03:07:54 `verification.txt` addendum supersedes the first two (`trigger_ui` 5 passed, `product_demand` 15 passed, `itempreview_ui` 3 passed), and `tests/itempreview_ui.rs`/`tests/item_app.rs` were touched again at 03:11:49–03:11:53. Source at 03:10:13 shows `itempreview_ui.rs` is 57,283 B with 0 editor refs.
- **`main.rs --help` text is stale** (lists only product/farm/factory/item/ship/public; claims F1–F6 switching; actual parse supports all nine editors and editors handle F1–F10).
- **`$DEFSAVE`/`$DEFLOAD`/`$SAVELANGUAGES`/`$OUTPUTTRIGGERS` are not literal control variables in the generated `form_data*.rs`** (only `$DEFPOPULATION` and `$BTRELOAD`/`$BTFINDTRIGGER`/etc. exist); the gap items named after them are AutoIt routine names/notes, not missing switch arms on existing controls. `$BTRELOAD` exists in the Product/Building/Item/Public/Vehicle forms but not worldmap/research/docklands.

---

## Post-snapshot notes (appended 2026-12-29 03:22 -06:00)

The sections above remain the 03:10:13 snapshot (not rewritten). These notes record what changed or was verified afterward, read from source at 03:21–03:22:02 -06:00.

### 1. Docklands default `mods_root` anomaly — **RESOLVED**
- `docklands_app.rs` (126,586 B, mtime 03:20:03): `default_config` now uses `opts.auto_save.clone().unwrap_or_else(|| workspace_dir.join("new_mods"))` in **both** branches (lines 3062–3065 and 3077–3080). It no longer joins `modtool_dir` with `"new_mods"`, so default Docklands exports/saves land in `workspace_dir/new_mods` = `<workspace>/target/tmp/docklands_workspace/new_mods` (or `$MODTOOL_DOCKLANDS_WORKSPACE/new_mods`, `%TEMP%/modtool_docklands_workspace/new_mods` fallback) and **no longer touch `ModTool_5.5/ModTool/new_mods`**.
- A deviation comment was added at the `.with_mods_root` call ("Deviation: the legacy default `@ScriptDir\new_mods` would write into the read-only shipped distribution; exports default to the writable sandbox (`--auto-save`/`--modtool-dir` still override)"), and the module/default-config doc comments (lines 37 and 3039) now say the writable sandbox. Minor wording note: the comments say `<workspace>/new_mods`, while the code path is `workspace_dir/new_mods` (`<workspace>/target/tmp/docklands_workspace/new_mods` by default); behaviour is sandboxed either way.
- `--auto-save` still overrides `mods_root`. Note: in the current code `--modtool-dir` no longer changes `mods_root` (it only selects the read-only source/`EditorFiles`); the previous `modtool.join("new_mods")` path is gone from both branches.
- Lead reports `docklands_window` 3 passed; `tests/docklands_window.rs` was unchanged at snapshot (11,223 B, 02:17:14).
- This supersedes the Docklands exception in §2, §5 item 10 and the matching §6 bullet; the 03:10:13 text is kept as history.

### 2. `main.rs --help` stale text — **in progress, not yet changed at 03:22:02**
- `main.rs` is still 7,587 B with mtime 00:27:46. Lines 109–110 still read `--editor <name>  product (default), farm, factory, item, ship/vehicle or public;` and `F1-F6 switch at runtime`. Another agent is updating it; re-check the file/help output at close-out.

### 3. Editor wiring pass 5 — **landed in source 03:18:35–03:20:03 (read at 03:22:02)**
- **History panel wired via `history_ui::open_history` in 6 editors:** `app.rs` (lines 2234–2253), `building_app.rs` (1778–1797), `public_app.rs` (2951–2970), `item_app.rs` (2568–2587), `vehicle_app.rs` (1711–1730), `worldmap_app.rs` (2197–2221), each building `history_ui::HistoryOptions` and calling `history_ui::open_history`. `$M_HIST_DEL`/`$M_HIST_SHOW` are no longer `not_ported` in those six.
  - **New inconsistency (research):** `research_app.rs` line 1608 now has `"$M_HIST_DEL" | "$M_HIST_SHOW" => {}` — a silent no-op arm (no `history_ui` reference anywhere in `research_app.rs`, 0 refs). Research's menu notice disappeared without wiring the panel; flagged for the lead.
  - Remaining history/finder `not_ported` calls: **9** (was 16) — app 2 (`$BTFINDER`, `$BTFINDERCUR`; new lines 1435/1436), public 2 (3115/3116), item 1 (2696), vehicle 2 (1972/1973), research 2 (1893/1894), building 0, worldmap 0.
- **Product export `SAVEDEMANDDATA` fragment landed (`app.rs` ~2841–2850):** after the SAVEPRODUCT field writes, `self.demand.as_ref()` → `demand.demand_data_plan()` → `plan.to_fragment_xml()` is appended to `output` when non-empty; `product_demand` references in `app.rs` rose 3 → 5. This closes the "residual to verify" in §5 item 4 at source level; the lead should still re-run export tests.
- **Optional `OUTPUTTRIGGERS` export appending landed in 5 editors:** `trigger_output::should_output_triggers(asset, BASE_GUID_LOWEST)` + `trigger_output::append_output_triggers(...)` appear in the export flows of `app.rs` (line 3655), `building_app.rs` (2953), `public_app.rs` (5315), `item_app.rs` (4513), `vehicle_app.rs` (3242). Worldmap and research exports have no trigger append (0 `output_triggers` references). Export-tail notes that still say trigger XML/generation is not ported (e.g. `app.rs` old line 2830, `vehicle_app.rs` old lines 166–168) may now be stale — verify.
- **`not_ported` totals dropped 141 → 134** at 03:22:02: app 10, building 25, public 24, item 28, vehicle 21, worldmap 9, research 14, docklands 3. Line numbers in the snapshot tables shifted accordingly (only the counts changed; e.g. app history notice −1, vehicle history −1, research menu history −1 became `{}`). The §3 category table and line lists remain the 03:10:13 snapshot and are superseded by these pass-5 numbers.
- `tests/public_app.rs` was modified at 03:21:32 (size 44,142 B); `verification.txt` / `tool-ui-evidence.md` were not re-read after pass 5. Pass 5 may still be in flight; the lead will re-verify counts/tests.

### 4. Remaining known items at 03:22:02 (unchanged unless noted)
- `$BTCLONEFARMFIELD` is still `not_ported("Farm field cloning (CLONEFARMFIELD)")` in `building_app.rs`; `clonefarmfield_ui` has no editor references (lib.rs only).
- Docklands F8 XML search is still `not_ported("XML-Search (FILTERXML)")` at `docklands_app.rs:1220` (plus F9/Ctrl+O import at 1221/1224); Docklands remains at 3 notices, no `open_xml_search_dialog` helper, `$DEFTOOLS => {}`.
- `itempreview_ui`, `cropsession_ui` and `overlay_ui` still have no editor-host wiring (each appears only in `lib.rs`; `overlay_ui` is also mentioned once in `clonefarmfield_ui.rs`). Overlay/splash startup wiring is still absent.
- Build-menu `GuidAllocator` is still not passed: `with_allocator` appears only once in the whole source tree (`buildmenu_ui.rs`, its definition; 0 callers). `build_menu_writable_context()` still uses `BuildMenuContext::from_resources` with no allocator.
- Still unwired from §3/§5 (pass 5 did not touch them): full quick-save/load (`quicksave::{save_quick, load_quick}`, `<ModTool>` block, `SAVELANGUAGES` confirmation/export; only `clear_quick_files` on reload), trigger target buttons in building/public/item/vehicle (QuickLoad/QuickChoice), building `$CPARTICIPANTSQUICK` (`HANDLETRIGGERRADIO` notice), building online build-menu help notice, worldmap `.7z` `ZIPPACK`/`ZIPUNPACK` notices, vehicle shipyard/skin/trade-route/session-editor notices, item's 19 picker notices, `GETMODEL`/`MODELVIEWER` notices, Docklands no tool-menu wiring, and the read-only/sandbox caveat only for the now-resolved Docklands default.
- No files other than this `editor-wiring-evidence.md` were modified by this task; `verification.txt` and `tool-ui-evidence.md` belong to other agents/lead and were not touched.
