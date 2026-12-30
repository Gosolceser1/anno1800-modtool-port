# Wave 6 / 7 evidence snapshot (Wave 6/6c 16:30 + Wave 7 update 17:45–17:55)

**Refresh:** 2026-12-29 ~17:45–17:55 local (America/Chicago); the live working tree was sampled at 17:50–17:58 while Wave 7b/close-out agents were still editing (`app.rs` 17:46, `building_app.rs` 17:47, `buildmenu_ui.rs`/`quicksave.rs`/`startup.rs` 17:49, `research_app.rs` 17:57, `worldmap_app.rs` 17:43). This file is the structured evidence companion to `crates/modtool-gui/PORT_MATRIX.md` §1/§3/§4, `FORM_COVERAGE.md` Wave 7 block, `PORTING_REPORT.md` §14 and `docs/PORT_GOAL.md` (~17:55; `docs/AGENT_ROSTER.md` ~17:55). **Final Wave 7 close-out (fmt / full GUI suite / workspace tests / clippy / release build / release-native reports / `verification.txt` / `distribution-integrity.txt`) is PENDING**; the last complete close-out is **03:50** (422 GUI tests, release 03:49). The original Wave 6/6c snapshot sections (16:20–16:30) are preserved below as history and superseded by this Wave 7 update where they differ. No source or test file was modified by this docs refresh; scratch files live under `target/tmp/docs-crate/`.

---

## Wave 7 update (2026-12-29 ~17:45–17:55; live tree 17:50–17:58)

**Post-snapshot note (observed 18:15–18:25 via `docs/AGENT_ROSTER.md` ~18:15; outside the snapshot counts above):** after this snapshot agents reported completed: F54 prompt/result picker (`search_ui` 12 tests), QuickLoad Create List + pure WMDRAW renderer (`quickload` 10, `worldmap` 17), BuildMenu QUICKLOAD pickers (`buildmenu_ui` 31), startup CLEANUP/crash recovery/Temp seeds (`startup` 12, `quicksave` 19, `quicksave_form` 4), per-GUID blended icons in Mod Manager/GUID Manager (`modman_ui` 10, `guid_ui` 5), real `DESATURATEGUI` painting (`overlay_ui` 14), cache lookup casing + build-menu copy (`translation` 21, `buildmenu` 41 backend tests). Running at ~18:15: 5-editor Wave 7b (still), WorldMap/Research follow-ups, QuickLoad F11 1,140×640 fidelity pass, GIF decoder + TitlesSplash `wheel.gif`, F44 maintenance actions, startup tail, BuildMenu remaining gaps, Anno Mod Loader 2026 compatibility, docs agents. **Final Wave 7 close-out is still pending**; see `docs/AGENT_ROSTER.md` for the live list.

### Goal status (`docs/PORT_GOAL.md` ~17:55; updated 18:14)

| Goal item | PORT_GOAL marker | Status at this snapshot |
|---|---|---|
| L8 Editor pass 6 | `[~]` (text: done & verified) | Done (Wave 6; `<ModTool>` export block in 5 editors, `INFOBOX` → `HtmlPanel`, `$BTFINDER`/`$BTFINDERCUR` → `finder_ui::global_finder`) |
| L9 ListView per-row icons | `[x]` | Done + extended: file icons (L9, `native_listview_icons` 4) and raw RGBA ImageList APIs (`native_listview_icon_images` 3); blended per-GUID icons in progress |
| L10 Docklands/WorldMap/Research gap pass | `[x]` | Done (22 tests recorded) + extended by Wave 7b (24 tests) |
| L11 `BuildMenuContext` `GuidAllocator` | `[x]` | Done (`buildmenu_ui` 25 snapshot / 31 live) |
| L12 Native in-process model viewer | `[x]` | Done (`model_viewer.rs`, 6 tests) |
| L13 Shared picker helpers | `[x]` | Done (`picker_support.rs`, 6 tests) |
| L14 `PICKER_WIRING_PLAN.md` | `[x]` | Done (12,208 B, 16:11:58; header lags 5/2 vs live 6/3 tests) |
| L15 `catalog_query.rs` | `[x]` | Done (3 tests; wired in Product/Farm-Factory/Item/Public) |
| L16 Trigger target pickers | `[x]` | Done (`trigger_ui.rs`, 8 tests) |
| L17 Non-editor module pass | `[x]` | Done (QuickLoad upgrades/QuickPreview, F59 `OUTPUTTRIGGERS`, effectlist peek, split overlay/help, `html_ui` + 9 tool dialogs, quicksave NativeForm adapter, finder decode, inventory refresh) |
| L18 Original app live trace | `[x]` | Done 17:30: `_research/ORIGINAL_APP_WORKFLOW.md` §1–§11 (106,781 B; 880 lines on disk at 17:35, roster/older summaries cite 799; `docs/PORT_GOAL.md` ~18:14 says 880) + `_research/original-run/restart/` (154 top-level files; 199 recursive); `ModTool_5.5/` PASS 1,566/1,566 |
| L19 Wave 7a editor wiring | `[x]` | Done (5 main editors; editor suites green 12 targets / 46 tests + lib 80; clippy clean; notices down to 24 pattern matches at 17:46–17:58) |
| L20 Wave 7b module pass 2 | `[x]` | Done (Docklands/WorldMap/Research 24 tests; `startup.rs`; QuickPreview; F35 pickers/help; full F53; image APIs/iteminfo; GENICONLIB progress; `createmod_ui` 19; `clonefarmfield_ui` 6; first-run contract parity backend) |
| L21 Wave 7b module pass 3 | `[~]` | Mostly done: blend helpers + RGBA ImageList APIs, 9 planned backend functions ported; in progress: `DESATURATEGUI` painting, F54 prompt/result picker, QuickLoad Create List, startup CLEANUP/crash/seeds, F49 styled HTML, BuildMenu pickers, blended per-GUID icons |
| L22 Wave 7b editor wiring | `[~]` | In progress: 5 main editors (`IMPORTOBJECT`, `$BTPEEK`, `app::run` startup wiring, cross-editor GUID handoff, reset-last-GUID, `DEFSAVE`/`DEFLOAD`, exit cleanup, Product `ASKOVERWRITE` `_aw` fix); Docklands/WorldMap/Research done |

### Completed items — updated summary table (snapshot ~17:45; agent-reported/verified)

| Item | Status | Files | Tests (snapshot, passed) | Notes / deviations |
|---|---|---|---|---|
| L8 Editor pass 6 | done | `app.rs`, `building_app.rs`, `public_app.rs`, `item_app.rs`, `vehicle_app.rs` | lib test `export_modtool_block_inserts_shared_and_editor_fields` in `app.rs`; `public_app` 3, `item_app` 3, `vehicle_app` 5 | `$BTPEEK` left for later (now wired in Wave 7b in progress); editors under active Wave 7b edits |
| L9 ListView icons + RGBA image lists | done / adoption in progress | `native.rs`, `modman_ui.rs`, `guid_ui.rs`, `icons.rs`, `tests/native_listview_icons.rs`, `tests/native_listview_icon_images.rs` | `native_listview_icons` 4, `native_listview_icon_images` 3; `modman_ui` 7 snapshot (live 10), `guid_ui` 3 snapshot (live 5) | File icons painted in manager/composer/guid lists (L9); `listview_add_item_icon_rgba`/`listview_set_item_icon_index` + `blend_icon_rgba`/`blend_icon_over_base_files` landed; blended per-GUID icon adoption **in progress**; BMP transparency only via image alpha (PNG) |
| L10 Docklands/WorldMap/Research gaps | done + Wave 7b | `docklands_app.rs`, `worldmap_app.rs`, `research_app.rs` | Wave 7b 24: `docklands_app` 6 + `docklands_window` 3, `worldmap_app` 6 snapshot (live 7) + `worldmap_window` 1, `research_app` 6 + `research_window` 2 | F8 XML search in Docklands; help via `html_ui`; finder/caches in Research; WorldMap WMDRAW painting ported (17:43); allowed notices: WorldMap 3 (7z load/save, disabled Enbesa) |
| L11 `GuidAllocator` in build menu | done | `buildmenu_ui.rs`, `tests/buildmenu_ui.rs` | `buildmenu_ui` 25 snapshot (live 31 with Wave 7b pickers in progress; + lib 1) | Legacy base `1400000000` unchanged when allocator `None`; F58/F59/F63 use `next_guid()` |
| L12 Model viewer | done | `model_viewer.rs`, `tests/model_viewer.rs` | `model_viewer` 6 | No `ModelView.exe`; 2D preview only; sidecars not written; wired Product/Farm-Factory/Vehicle/Public + QuickLoad F7 |
| L13 Shared picker helpers | done | `picker_support.rs`, `tests/picker_support.rs` | `picker_support` 6 | CP1252/UTF-16 decode; `_lPopulation` 13 entries incl. `114330 [Älteste].xml`; read-only |
| L14 Picker wiring plan | done | `PICKER_WIRING_PLAN.md` | 12,208 B, mtime 16:11:58 | Minor header lag (says `picker_support` 5 / `catalog_query` 2 vs live 6 / 3) |
| L15 `catalog_query` | done, wired | `catalog_query.rs`, `tests/catalog_query.rs` | `catalog_query` 3 | `show_producer`/`show_consumers`/`find_related_items`; refs Product 4, Farm/Factory 6, Item 3, Public 3 |
| L16 Trigger target pickers | done, wired | `trigger_ui.rs`, `tests/trigger_ui.rs`, `trigger_output.rs` | `trigger_ui` 8 | F07 400×300 flattened picker vs 780×640 tabbed QuickLoad; 372 distinct shipped object GUIDs; 13 population rows; refs Product 7, Farm/Factory 4, Item 4, Vehicle 4, Public 4, Research 7 |
| L17 `quickload.rs` upgrades + QuickPreview | done | `quickload.rs`, `itempreview_ui.rs`, tests | `quickload` **9** (7→9; live tree 10 `#[test]` at 17:51) + `itempreview_ui` 5 = 14 | F1–F6 keys, F7 model viewer, `$BTSEARCH` → FILTERXML, sandbox delete, blocking `pick_quickload[_with]`/`pick_import_object[_with]`, QUICKPREVIEW strip; `pick_import_object*` refs all 8 editors; Create List in progress |
| L17 F59 `OUTPUTTRIGGERS` | done | `buildmenu_ui.rs`, tests (no backend change) | `buildmenu_ui` 25 snapshot (live 31) | `AlwaysTrue` fragment via `triggers::render_trigger_fragment`, trigger GUID via `next_guid()`, stale ModOp cleanup/merge; F58 stays trigger-free per source |
| L17 `effectlist_ui` peek helpers | done | `effectlist_ui.rs`, tests | `effectlist_ui` **10** (live 11) | `trace_guid_rows`/`peek_guids_choice`/`peek_list_rows`/`PEEK_TITLE_KEY`/`PEEK_LIST_TITLE_KEY`; `$BTPEEK` wiring in Item/Public/Farm/Factory in progress |
| L17 `split_ui` F38 overlay + help | done | `split_ui.rs`, tests | `split_ui` **7** (+ lib 3) | F38 `ProgressOverlay` for extract/create (phase labels, 0/50/100 deviation) + native `HtmlPanel` help (`#splitter`) |
| L17 `html_ui` + tool dialogs | done; styled HTML in progress | `html_ui.rs`, 9 tool modules, tests | `html_ui` **9** (+ lib 5) + 9 tool suites / **69 tests** | Shared `open_info_box`/`show_info_box`/`dispatch_info_box`/`close_info_box` adopted in `modman_ui`, `createmod_ui`, `emergency_ui`, `collectguids_ui`, `settings_ui`, `fertility_ui`, `ignore_ui`, `guid_ui` + editors; F49 styled HTML view (headings/tables/images/links/anchors/scroll) in progress |
| L17 `quicksave` NativeForm adapter | done | `quicksave.rs`, `quicksave_form.rs`, tests | `quicksave` 16 snapshot (live 19) + `quicksave_form` **4** | `capture_quick_state`/`apply_quick_state`/`save_form_quick`/`load_form_quick`; editors `quicksave::` refs Product 20, Farm/Factory/Item/Vehicle/Public 7 each (Wave 7b in progress); CLEANUP/crash/seeds in progress |
| L17 `finder_ui` decode + inventory refresh | done | `finder_ui.rs`, `_research/function-inventory/*` | `finder_ui` **9**; inventory `--check` OK | CP1252/UTF-16 decode; inventory 17:19: 722 rows, **472 ported / 92 partial / 19 planned / 139 deferred** (live 449 ported / 111 unported); pending refresh after 9 backend ports |
| L17/L20 `startup.rs` | done; wiring/cleanup in progress | `startup.rs`, `tests/startup.rs` | `startup` **8 integration + 2 unit** (live tree 12 + 2 at 17:51) | In-process RDA/DDSTOPNG/legacy split/cache + overlays + INI/welcome; `app::run` wiring in progress (`startup::` 3 refs + `run_startup`, `--skip-startup`); CLEANUP/crash-recovery purge/Temp seeds in progress; progress replayed synchronously, no helper processes |
| L20 `menu_ui` F35 pickers + native F49 help | done | `menu_ui.rs`, tests | `menu_ui` **16** | QuickLoad pickers (`$BTTIER0`, tier-1/2/3, `pc_choose_double` candidates + compatibility, `set_output_object`/`set_tier_object`, Temp caches) + native F49 help panel |
| L20 full F53 `GETUSERVALUE` | done | `dialogs.rs`, tests | `dialogs` **19** (+ lib 7) | `GetUserValueOptions`, `GetUserValueResult::{Single, Multi}`, `get_user_value`: `$VALUES` multi-input, `$COMBO` on 2nd slot, `$CLEAN` only single, `$LASTUSERINPUT`, Esc/Enter, width clamp 272 deviation; `app::build_prompt` remains a single-input subset for seams |
| L20 image APIs + iteminfo icon | done | `native.rs`, `iteminfo_ui.rs`, `tests/native_image_path.rs` | `iteminfo_ui` **5** + `native_image_path` **2** | `set_image_path` (BMP/PNG/JPEG/DDS), `set_image_rgba`/`set_image_rgba_on`, dynamic HBITMAP tracking `inspect::dynamic_image_count`/`image_bitmap_handle`/`image_pixel`; per-GUID icon composited at 48×48 over rarity backdrop |
| L20 GENICONLIB progress + icon blend | done | `modtool-features/src/icons.rs`, `icon_ui.rs` | `icon_ui` **15**, `icons` **14** | F38 overlay (`GenIconOptions`/`GenIconStage`/`GenIconLibraryOutcome`), `blend_icon_rgba`/`blend_icon_over_base_files`; blended per-GUID ListView adoption in progress |
| L20/L21 `createmod_ui` gaps | done | `createmod_ui.rs`, tests | `createmod_ui` **19** | `SHOWINFOMSG` overlays (`Saving...`/`MOD installed.`/`Error installing MOD!`), help panel routing, `ASKOVERWRITE` `MODDELETE` wrapper cleanup on replacement in sandbox, `$COL_SHADE` painted; legacy `modinfo.Json` not written; editor menus/Save wiring still absent (`open_create_mod` 0 refs) |
| L20 `clonefarmfield_ui` PICKUPMODS/overlay | done | `clonefarmfield_ui.rs`, tests | `clonefarmfield_ui` **6** | `PICKUPMODS` via `modmanager::pickup_mods`, `SHOWINFOMSG` overlay, `Desaturation` guard; wired in Farm editor (`clonefarmfield_ui::` 3 refs) |
| First-run file contract parity | backend done; GUI wiring pending | `settings.rs`, cache helpers | `settings` 51→**54** live; `modtool-anno` `create_cache` 19 pass / 1 ignored | `Settings::save` 923 B startup / 924 B exit identical, `no_welcome` 109 B UTF-8, `app_running` 16 B, `_tAll/_done` 6 B, `texts_English.cache`/`texts_German.cache` casing; follow-ups dispatched (translation cache-name case-insensitivity, buildmenu top-level copy, startup docs/tests casing, GUI exit `prepare_exit`/`clear_app_running`) |
| Backend planned functions (9) | done | `modtool-features` `modmanager.rs`, `translation.rs`, `editors.rs`/`editors_objects.rs` | `modtool-features` all targets pass | `GETANNOMODS` (60219–60234), `SPLITMOD` + `XMLPATCH` (74315–74377), `REFRESHTEXTS` (44653–44668), `GETREGION`/`GETREGION_INTERNAL`/`GETREGIONNUM` (47265–47305, 48245–48263), `ZEROPRODUCT` (50370–50393), `XMLOUTPUTUPGRADES` (59354–59357, legacy dead stub), `GETMAXRES` (62962–62970); skipped GUI-only `CHECKEXPEDITION`/`LOADGENERAL` |
| L19 Wave 7a editor wiring (5 main editors) | done | `app.rs`, `building_app.rs`, `public_app.rs`, `item_app.rs`, `vehicle_app.rs` | 12 editor targets / 46 tests + lib 80: `parity` 6, `native_window` 3, `product_model` 7, `guid_alloc` 2, `building_model` 5, `building_parity` 3, `building_window` 4, `item_app` 3, `item_window` 3, `vehicle_app` 5, `vehicle_window` 3, `public_app` 3, `public_window` 1 | All editor suites green, `cargo clippy -p modtool-gui --all-targets -- -D warnings` clean; pickers via `PickerSeam` + `picker_support`, trigger targets via `trigger_ui`, in-process `ModelViewer`, GENICONLIB, `catalog_query`, GETOBJECTREPLACE/PERCENT, sound/effect/ship/expedition arms; notices 134 call sites (~03:20) → 24 pattern matches (17:46–17:58) |
| L18 original app live trace | done 17:30 | `_research/ORIGINAL_APP_WORKFLOW.md`, `_research/original-run/restart/`, `first-run/` | n/a (integrity PASS 1,566/1,566; `r05-source-integrity.txt` 17:30:36) | See "Original-app trace outcome" below |

### Original-app trace outcome (`_research/ORIGINAL_APP_WORKFLOW.md`)

- **Deliverables:** `_research/ORIGINAL_APP_WORKFLOW.md` — 106,781 B, 880 lines on disk at 17:35 (§1–§11; the roster (~18:15)/older summaries cite 799 lines — stale line count, same content; `docs/PORT_GOAL.md` ~18:14 says 880); `_research/original-run/restart/` — 154 top-level files, 199 including `assets/` (27 pristine images) and `state/` (`AssetEditor.ini`, `AssetEditor.ini-final`, `no_welcome`, `app_running`, `mod_beweis_getreide_aw/**`, 14 exported files), `r00`–`r93` screenshots/dumps, `restart-timeline.log`, `r02-sideeffects-after-startup-diff.tsv`; earlier reference evidence `_research/original-run/01-*…31-*` and `first-run/`.
- **Method/safety:** pristine copy `target/tmp/orig-run/ModTool/` (canonical tree SHA-256 `77DE1279…86DD`), PID-scoped input, secondary-monitor placement via `SetWindowPos(SWP_NOSIZE|SWP_NOACTIVATE)`, one flow open at a time, shipped `ModTool_5.5/` never edited.
- **Cold first run (~6 min 4 s; 16:46:28 → 16:52:30):** F16 language selector (DE/EN, invalid path/base GUID, folder picker) → `AssetEditor.ini` 923 B → F05 `bigback4.bmp` splash → `RDAExtract.exe` 33/33 batches (2,879 files) → DDSTOPNG sorting + `texconv.exe` (DDS→PNG) → `AssetSplit.exe` (Extract → Merging → inheritances → Format) → `CreateCache.exe` (`Einwohner`, `Sammlung erstellen... 11426/11426`, `Lese Texte...`) → Product Editor (16:52:28) → first-run F49 `#welcome` → `no_welcome` 109 B. First-run side effects: **1,566 → 88,316 files / 4,018,814,928 B** (+86,751 files, +7,294 dirs, 115 changed, 1 removed, 18 dir mtime changes; top-level: `modgraphics` 78,684, `EditorFiles` 15,291, `Temp` 182, `source_xml` 15, `bin` 5, `AssetEditor.ini`, `no_welcome`). Outputs: `Temp/app_running` 16 B, `source_xml/*.xml` 16 files, `EditorFiles/_tAll` 11,983 + `_done`, `Temp/*.cache`, `bin/collection.xml` 46,114,408 B, `bin/watch.rda`, `bin/fixer.txt`, `bin/cc.txt`, `modgraphics/**`, `fake-anno/mods/ModToolLogo` intro mod.
- **Workflow coverage:** all 9 editors; 11 compiled Tools items (Build Menu compiled out, 65898–65900, observed 11 items; 12th only under `If Not @Compiled`); Help/History/Translator/XML-Search/QuickLoad/QuickChoice/Demand Preview/Clone prompt/Export MOD dialog/duplicate-GUID warning/crash-recovery prompt/World Map unsaved prompt; **edit → clone → export → install**: cloned `Getreide` → `Beweis Getreide` (GUID 1010192→1400000000, BasePrice 20→55), exported `_beweis_getreide_aw` (14 files each in `new_mods` + installed `fake-anno/mods`: `modtool.tag` `[ModTool]\r\nProduct`, `assets.xml` 11,108 B, `icon_beweis_getreide.png` 26,615 B, 13 `texts_<language>.xml` 170 B each); clean exit (`AssetEditor.ini-final` 924 B, `appmode=6`, `Temp/app_running` removed). Restart/continuity caveat: AutoIt3 PID changed mid-run (20672 → 28956 at 17:13:34; cause not established, concurrent desktop activity; subsequent interaction PID-scoped).
- **Visual inventory:** 377 pristine `res/` images (14,339,320 B) hashed (`r00-visual-assets-sha256.csv`), 321 source-image bindings, 27 copied into `restart/assets/`, 73 enhanced dumps (`r06-observed-window-visual-summary.csv`), fonts/styles/geometry/handles.
- **63-form coverage matrix (§8):** 33 opened live, 1 partial (F45), 4 UDF N/A (F01–F04), 25 `No` rows = 23 unreached clickable forms (F06, F07, F08, F10, F13, F15, F17 [no standalone], F19, F20, F21, F22, F23, F25, F26, F30, F34, F35, F46, F48, F58, F59, F61, F62) + F55 (dead in original, zero callers) + F63 (compiled out, unreachable); `docs/PORT_GOAL.md` (~18:14) lists 23 live forms not clicked (incl. dead-within-5.5 F30/F46 and F17 status-only) plus dead F55 and compiled-out F63 — matching the matrix's 25 `No` rows.
- **P0/P1/P2 gap list (§9): P0** (1) wire and prove `startup.rs` end-to-end in production launch + release evidence from pristine copy; (2) first-run modal order/ownership; (3) first-run side-effect contract exactness. **P1** (4) QuickLoad/QuickChoice full browser parity; (5) F49 native styled HTML rendering; (6) export/overwrite flow fidelity (Product `ASKOVERWRITE` `_aw` suffix order bug: original `SAVEPRODUCT` calls `ASKOVERWRITE($MODNAME)` before `CREATEMOD` adds `_aw`, runtime shows duplicate-GUID dialog instead — decide fix vs reproduce); (7) World Map completeness (dynamic flags, route painting, Ctrl+drag, F18 unsaved prompt, session-set UI/7z, full `GETSESSIONNAME`); (8) List per-row/per-GUID icons and image lists; (9) MOD Manager/Composer pipeline; (10) interactive hooks `not_ported`/notices in editors. **P2** (11) overlay/progress visuals (GIF wheel, live progress/fill, desaturation/hue, STATUS/InfoMsg, blocking timing); (12) unreached tools/forms audit (21/25; keep F55 unreachable, F63 compiled out); (13) icon library/crop session/collect GUIDs reachability; (14) fonts/colours/fallback polish; (15) concurrency/clean shutdown.
- **Source/runtime surprises (§7c):** F16 `Sprache wählen` title bug + `$LBTOP`; Ship Editor label vs Vehicle Editor title; title control-id shift (Factory title id 98); Build Menu compiled out; Translator 600×1,038 left-docked with 1,372-row ListView; MOD Manager/Composer Help owner confusion (`GETPARENTGUI()` = active window); F12 labels vs `cc.txt` protocol; `AssetEditor.exe` wrapper exits immediately (real GUI `bin\autoit3.exe AssetEditor.a3x`); RDA log order; IE welcome timing; WatchDog/helper lifecycle (XML-Search started `WatchDog.exe German` persisting after close).
- **Integrity (§11):** `ModTool_5.5/` untouched — all 1,566 rows of `docs/MODTOOL_5.5_SHA256.csv` rehashed: 0 missing, 0 size/hash mismatches, 0 extra; result **PASS** in `_research/original-run/restart/r05-source-integrity.txt` (17:30:36); 1,566 files / 188,029,389 B. Copy processes stopped (0 matching `target\tmp\orig-run\ModTool*`); no stray probe script/process.

### In progress (not claimed as done; `docs/AGENT_ROSTER.md` ~17:55)

- **5 main editors — Wave 7b** (`…FUY`): `IMPORTOBJECT` via `quickload::pick_import_object`, `$BTPEEK` via `effectlist_ui::peek_list_rows`, `app::run` startup wiring (`startup::run_startup`, welcome, `--skip-startup`), cross-editor GUID handoff (`request_load_guid` + template→editor mapping), reset-to-last-GUID, `DEFSAVE`/`DEFLOAD` call sites, exit settings save (`prepare_exit`/`clear_app_running`), Product `ASKOVERWRITE` `_aw` bug fix. Live refs at 17:52: `pick_import_object` Product 5 / Farm-Factory 1 / Item 1 / Vehicle 1 / Public 1 / Docklands 4 / Research 3 / WorldMap 4; `effectlist_ui::peek` Farm-Factory 1 / Item 1 / Public 1; `startup::` 3 + `run_startup` in `app.rs`; `quicksave::` Product 20 / Farm-Factory-Item-Vehicle-Public 7; `itempreview_ui::` Item 3; `clonefarmfield_ui::` Farm-Factory 3; `open_create_mod`/`createmod_ui::` 0; `HISTADDTHIS` 0.
- **WorldMap WMDRAW painting + Research/WorldMap/Docklands follow-ups** (`…5MS`): WorldMap `$WMPIC` route polyline/selection painting landed in `worldmap_app.rs` (17:43; `worldmap_route_points` + `draw_worldmap_routes` + `set_image_rgba`; tests `worldmap_app` 7 at 17:45); Research overlays/colours/icons, cross-editor GUID handoff, inventory refresh still in progress.
- **F54 XML search — prompt + result picker** (`…Yqs`): `search_ui.rs` 2-value combo preset prompt via `dialogs::get_user_value`, result picker via `QuickLoad` over sandbox `_gFilterObjects/xml.list`; live `search_ui` 12 `#[test]` at 17:41.
- **Overlay DESATURATEGUI painting** (`…4SQ`): `overlay_ui.rs` real `DESATURATEGUI_ON/OFF` capture/desaturate/layered overlay + seams/tests; live `overlay_ui` 14 `#[test]` at 17:45.
- **QuickLoad Create List + WMDRAW renderer** (`…OGQ`): `quickload.rs` `$Q_BT_CREATE_LIST` (sandbox `_l<name>/xml.list`) + pure `WMDRAW` renderer in `modtool-features/src/worldmap.rs` (`worldmap` 17 tests at 17:36); live `quickload` 10 `#[test]` at 17:33.
- **BuildMenu editor — remaining QUICKLOAD pickers** (`…6s`): `buildmenu_ui.rs` `$BTMENUADD`/`$BMLOAD` via `picker_support` + apply helpers; live `buildmenu_ui` 31 `#[test]` at 17:49.
- **Per-GUID blended icons in Mod Manager & GUID Manager lists** (`…5PD1`): `IconLibrary` per-GUID icons blended over `icon_empty.bmp` via raw RGBA ImageList APIs; live `modman_ui` 10 `#[test]` / `guid_ui` 5 `#[test]` at 17:50.
- **Startup CLEANUP + crash recovery + Temp seeds** (`…xykr`): `CLEANUP()` in `quicksave.rs`, crash-marker YESNO purge in `startup.rs`, `Cleaning up...`/`Creating cache...` phases, Temp `Population`/`Docklands`/`Research` seeds; live `tests/startup.rs` 12 `#[test]` + 2 unit at 17:49.
- **F49 Help — styled HTML view** (`…5EB`): `html_ui.rs` styled renderer (headings/tables/images/links/anchors/scroll) replacing plain-text extraction.
- **Cache lookup casing + build-menu copy + contract follow-ups**: `translation.rs` case-insensitive `texts_<Lang>.cache` lookup, `buildmenu.rs` top-level `_lGlobalBuildMenu/000000 BuildMenus.xml` copy.
- **Docs rewrite agents** (~17:45–18:00): `docs/IMPLEMENTATION_STATUS.md`, `docs/README.md`, `docs/MODTOOL_RUST_REVIVAL_PLAN.md`, `docs/MODTOOL_REVIVAL_BACKLOG.csv`, `docs/FEATURES_CLI.md`, `docs/MODTOOL_ORIGINAL_BUGS.md`, `docs/AGENT_ROSTER.md`; this refresh (crate status reports).
- **Not yet dispatched / remaining after L22:** warehouse icon grid, `$BTBUILDMENU` 67678–67686 in hosts, `CREATETIERS` deeper tiers/build-menu editing/entry buttons/region conversion, Vehicle shipyard editor/skin search/cloning/session editor/trade-route, `<ModTool>` readback/`SAVELANGUAGES` confirmation in save flows, WorldMap `.7z` session sets/Ctrl+drag layout/session dialog, F61/F62 wiring, F14/`package_mod` save-flow wiring, `HISTADDTHIS` recording, original-report P0/P1/P2 items, final full verification + release + evidence close-out.

### Current editor `not_ported(` snapshot (Select-String at 2026-12-29 17:50:12; re-checked 17:58; moving target)

**24 pattern matches = 19 `.not_ported(...)` call sites + 5 helper definitions** (`fn not_ported` at `app.rs:3262`, `building_app.rs:3025`, `item_app.rs:4150`, `vehicle_app.rs:2639`, `worldmap_app.rs:2767`); **allowed honest notices: 3** (World Map `.7z` load/save + disabled Enbesa); **16 real remaining call sites** (Product 2, Farm/Factory 5, Item 2, Vehicle 7; Public 0, Docklands 0, Research 0). Progression: **134 call sites** at ~03:20 → **92 pattern matches** at 16:29 → **24 pattern matches** at 17:46–17:58.

| Editor | File (size, mtime) | Matches (calls) | Exact remaining strings |
|---|---|---:|---|
| Product (F24) | `app.rs` (205,813 B, 17:46:29) | 3 (2) | `Warehouse icon grid (UPDATEWAREHOUSE icon cache)` (L2328); `Import dialog (QUICKLOAD: {error})` (L3413, format) |
| Farm/Factory (F37/F36) | `building_app.rs` (193,179 B, 17:47:14) | 6 (5) | `Production-chain double-slot editor (PC_CHOOSE_DOUBLE)` (L1324); `Production-chain tier editing (CREATETIERS)` (L2996); `Build menu editing (CHECKBUILDMENU/SETBUILDMENUENTRIES)` (L3007); `Build menu entry buttons (UPDATEMENUPREVIEW)` (L3010); `Region conversion (CONVERTREGION)` (L3019, `$BTCONVERTREGION`) |
| Item (F33) | `item_app.rs` (227,137 B, 17:41:30) | 3 (2) | `Resident booster analysis (ITEMHANDLECALC refresh)` (L3152); `Resident demand information (QUICKCHOICE)` (L3166) |
| Vehicle (F32) | `vehicle_app.rs` (163,910 B, 17:42:39) | 8 (7) | `Shipyard selection editor (LOADSHIPYARDS/SAVESHIPYARDS)` (L1955); `Shipyard selection editor (LISTSHIPYARDMODS/XMLSAVESHIPYARDS)` (L2156, L2243); `Skin search (WatchDog skin list + QUICKLOAD)` (L2219); `Skin cloning (GETUSERVALUES + MODCLONE)` (L2222); `Global trade-route load/save (LOADTRADEROUTE/SAVETRADEROUTE + CREATEMOD)` (L2235–2237); `Session editor / start options (WORLDMAPPER/CREATEGLOBALGUI)` (L2240) |
| Public (F31) | `public_app.rs` (250,224 B, 17:44:37) | 0 (0) | — |
| Docklands (F51) | `docklands_app.rs` (135,300 B, 16:49:15) | 0 (0) | — |
| Research (F52) | `research_app.rs` (171,002 B, 17:57:26 live) | 0 (0) | — |
| World Map (F60) | `worldmap_app.rs` (142,899 B, 17:43:04) | 4 (3) | **allowed:** `Saving a session set (.7z, ZIPPACK)` (L1768); `Add Enbesan session (disabled in source)` (L2463, `$M_BM_ADDAFRICA`); `Loading a session set (.7z, ZIPUNPACK)` (L2516) |

### Test counts and live moving-tree sample

- **Snapshot (~17:45, agent-reported/verified):** GUI lib **80 passed**. Module/target counts listed in the table above: `quickload` 9, `itempreview_ui` 5, `effectlist_ui` 10, `dialogs` 19, `menu_ui` 16, `buildmenu_ui` 25, `icon_ui` 15 + `icons` 14, `createmod_ui` 19, `quicksave_form` 4, `finder_ui` 9, `split_ui` 7, `clonefarmfield_ui` 6, `iteminfo_ui` 5, `native_image_path` 2, `native_listview_icons` 4, `native_listview_icon_images` 3, `html_ui` 9 + 9 tool suites 69 tests, `model_viewer` 6, `startup` 8 + 2 units, `trigger_ui` 8, `picker_support` 6, `catalog_query` 3, Wave 7b 24 (docklands 6/3, worldmap 6/1, research 6/2), Wave 7a 12 targets / 46 tests + lib 80. Backend: `modtool-features` lib 15 + integration 414 + 1 doctest = 430 (buildmenu 38, costs 10, docklands 40, editors 43, editors_objects 30, export 44, guid_manager 13, history 10, icons 14, modmanager 16, research 19, settings 51, translation 20, triggers 49, worldmap 17); with `settings` 54 live → 433. `modtool-mods` 85; `modtool-gameindex` 22 pass / 2 ignored; `modtool-cli` 29 tests / 18 `features` subcommands; `modtool-anno` `create_cache` 19 pass / 1 ignored.
- **Live moving-tree sample (17:51–17:58, NOT re-run; agents mid-edit; counts are `#[test]` functions in `tests/*.rs`):** **65 integration targets / 468 tests; 86 lib tests**. Changes vs snapshot: `buildmenu_ui` 25→31, `modman_ui` 7→10, `guid_ui` 3→5, `overlay_ui` 11→14, `quickload` 9→10, `search_ui` 7→12, `quicksave` 16→19, `startup` 8→12 (+2 unit), `worldmap_app` 6→7, `research_app` 6, `icon_ui` 15, `createmod_ui` 19, `effectlist_ui` 10→11, `settings_ui` 14→15, `ignore_ui` 3→4, `fertility_ui` 3→4, `collectguids_ui` 6→7; unchanged snapshot values: `itempreview_ui` 5, `dialogs` 19, `menu_ui` 16, `quicksave_form` 4, `finder_ui` 9, `split_ui` 7, `clonefarmfield_ui` 6, `iteminfo_ui` 5, `native_image_path` 2, `native_listview_icons` 4, `native_listview_icon_images` 3, `html_ui` 9, `model_viewer` 6, `trigger_ui` 8, `picker_support` 6, `catalog_query` 3, `docklands_app` 6, `public_app` 3, `item_app` 3, `vehicle_app` 5. These reflect in-progress agents (BuildMenu pickers, blended icons, DESATURATEGUI, F54, QuickLoad Create List, startup cleanup, F49 styled HTML) and are **not claimed as passed**. **Final close-out pending.**

### Pending final Wave 7 close-out

1. Finish/integrate the in-progress agents listed above (5-editor Wave 7b, WorldMap/Research follow-ups, F54 prompt/result picker, DESATURATEGUI, QuickLoad Create List, BuildMenu pickers, blended per-GUID icons, startup cleanup/crash/seeds, F49 styled HTML, contract follow-ups, docs).
2. Run and record: `cargo fmt --all -- --check`; full GUI suite with `$env:MODTOOL_OFFSCREEN_UI='1'`; doctests; whole-workspace `cargo test --workspace` + `cargo clippy --workspace --all-targets -- -D warnings`; release build GUI+CLI; regenerate `release-native-report-*.txt` (incl. farm/factory), `verification.txt`, `distribution-integrity.txt`; refresh docs/evidence from the release binary; prove startup from a pristine launch (original-report P0).
3. Remaining original-report P0/P1/P2 follow-ups (`_research/ORIGINAL_APP_WORKFLOW.md` §9): startup production proof; F49 styled HTML; QuickLoad/QuickChoice full browser fidelity; export/overwrite fidelity (`ASKOVERWRITE` `_aw`); World Map Ctrl+drag/dynamic controls/session dialog/7z; per-GUID icons everywhere; warehouse icon grid; Vehicle shipyard/skin/session/trade-route; Farm/Factory `CREATETIERS`/build-menu/region/`PC_CHOOSE_DOUBLE`; F14/`package_mod` save-flow wiring; `<ModTool>` readback/`SAVELANGUAGES`/`HISTADDTHIS`; unreached-form audit; visual/font/colour polish; clean shutdown; 5.55 re-baseline decision.
4. Human in-game validation on Anno 1800 (definition-of-done item 5; human-only).

### Honesty notes for this refresh

- **Time labels:** this refresh is dated 2026-12-29 ~17:45–17:55 -06:00; live samples were taken 17:50–17:58. Source mtimes/sizes cited are real working-tree values at that time.
- **Moving workspace:** test counts in the live sample include in-progress agent edits (`buildmenu_ui` 31, `modman_ui` 10, `guid_ui` 5, `overlay_ui` 14, `quickload` 10, `search_ui` 12, `quicksave` 19, `startup` 12, `worldmap_app` 7) and are **not claimed as passed**; only the snapshot counts (agent-reported/verified ~17:45) and the last recorded full close-out (03:50: 422 GUI tests) are claimed. `docs/PORT_GOAL.md` says `startup.rs` "8 integration + 2 unit tests" and `buildmenu_ui` 25 — the live tree has moved ahead while agents work.
- **Original trace counts:** `_research/ORIGINAL_APP_WORKFLOW.md` has 880 lines on disk (17:35 refresh; 106,781 B) while the roster (~18:15) and older summaries cite 799 lines (`docs/PORT_GOAL.md` ~18:14 says 880); the 63-form matrix has 25 `No` rows = 23 live forms not clicked (incl. dead-within-5.5 F30/F46 and F17 status-only) + F55 dead + F63 compiled out, matching `docs/PORT_GOAL.md`.
- **Docs-only task:** no source/test changes by this refresh; scratch under `target/tmp/docs-crate/`; the Wave 6/6c sections below are preserved history.

---

> **Historical Wave 6/6c snapshot (nominal ~06:30; live re-check 16:20–16:30 -06:00) — preserved below as written; superseded by the Wave 7 update above where they differ.**

**Nominal wave snapshot:** 2026-12-29 ~06:30 -06:00 (America/Chicago), as requested for the
Wave 6/6c documentation blocks.
**Live verification for this doc sync:** the environment clock read 2026-12-29
16:20–16:30 -06:00 while these docs were written; every count marked **live** below was
re-run or re-sampled from the working tree in that window. Source and tests were not
edited by this doc-sync task.

**Goal reference (read-only):** `docs/PORT_GOAL.md`, sections L8–L20:

| Goal item | PORT_GOAL marker | One-line scope |
|---|---|---|
| L8 | `[~]` (text: done & verified) | Editor pass 6: `<ModTool>` block in 5 editor exports, `INFOBOX` → `html_ui::HtmlPanel`, `$BTFINDER`/`$BTFINDERCUR` → `finder_ui::global_finder` |
| L9 | `[x]` | Native ListView per-row image lists/icons (`native.rs`) + `modman_ui`/`guid_ui` adoption |
| L10 | `[x]` | Docklands / World Map / Research gap pass |
| L11 | `[x]` | `BuildMenuContext` registered-creator `GuidAllocator` support |
| L12 | `[x]` | Native in-process model viewer / model chooser (`model_viewer.rs`) |
| L13 | `[x]` | Shared picker helpers + CP1252/UTF-16 `xml.list` decode (`picker_support.rs`) |
| L14 | `[x]` | `PICKER_WIRING_PLAN.md` refreshed |
| L15 | `[x]` | `catalog_query.rs` in-process producer/consumer/related-items queries |
| L16 | `[x]` | `trigger_ui.rs` trigger target pickers + `TriggerTargetKind`/`trigger_target_vars` |
| L17 | `[~]` | Non-editor module pass: F59 `OUTPUTTRIGGERS` **done**; 6 other module tasks **in progress** |
| L18 | `[~]` | Original ModTool runtime observation (`_research/original-run/`, `_research/ORIGINAL_APP_WORKFLOW.md`) — **in progress** (vehicle agent) |
| L19 | `[~]` | Wave 7a editor wiring in 5 main editors — **in progress** (modman agent / editor agents) |
| L20 | `[ ]` | Wave 7b remaining wiring — **not started** |

## Summary table

| Item | Status | Files | Tests / commands (verified) | Deviations / gaps |
|---|---|---|---|---|
| L8 Editor pass 6 | done & verified (PORT_GOAL keeps `[~]`; Wave 7a follow-up dispatched) | `app.rs`, `building_app.rs`, `public_app.rs`, `item_app.rs`, `vehicle_app.rs` | lib test `export_modtool_block_inserts_shared_and_editor_fields` in `app.rs`; live `public_app` 3, `item_app` 3, `vehicle_app` 5; lib 75 live | `$BTPEEK` left for later (depends on L17 effectlist helper); editor files under active L19 edits |
| L9 ListView icons | done | `native.rs`, `tests/native_listview_icons.rs`, `modman_ui.rs`, `guid_ui.rs`, tests | `native_listview_icons` 4, `modman_ui` 7, `guid_ui` 3 — all live passed | 16×16 default; BMP transparency only via image alpha (PNG); only `res/` resource names resolved; opaque BMP backgrounds draw solid |
| L10 Docklands/WorldMap/Research gaps | done | `docklands_app.rs`, `worldmap_app.rs`, `research_app.rs` | recorded 22 passed (`docklands_app` 6, `docklands_window` 3, `worldmap_app` 5, `worldmap_window` 1, `research_app` 5, `research_window` 2); live re-run `docklands_app` 6, `worldmap_app` 5, `research_app` 5 | Docklands `$DEFTOOLS` no-op (no F51 control/menu); F9/`ImportObject` notices; WorldMap `.7z` load/save notices; Research F8 has no catalog loader; help is plain-text `HtmlPanel` |
| L11 `GuidAllocator` in build menu | done | `buildmenu_ui.rs`, `tests/buildmenu_ui.rs` | `buildmenu_ui` 25 live passed (includes 3 allocator tests) | Legacy base `1400000000` unchanged when allocator is `None`; fallback scan also skips catalog GUIDs |
| L12 Model viewer | done | `model_viewer.rs`, `tests/model_viewer.rs` | `model_viewer` 6 live passed | No `ModelView.exe`; 2D preview only (no `.cfg`/`.fc`/`.rdm` 3D geometry/camera); `model.txt`/`model.ok` sidecars not written; `MODGETREGION` caller-supplied; QuickLoad `$Q_TOGGLE_MODEL` notice is L17 in progress |
| L13 Shared picker helpers | done | `picker_support.rs`, `tests/picker_support.rs` | `picker_support` 6 live passed | Read-only helpers; shipped caches only; CP1252/UTF-16 `xml.list`/cache decode fixed; `_lPopulation` 13 entries incl. `114330 [Älteste].xml` |
| L14 Picker wiring plan | done | `PICKER_WIRING_PLAN.md` | 12,208 B, mtime 2026-12-29 16:11:58; sections inspected | Minor header lag: says `picker_support` 5 / `catalog_query` 2 tests while live counts are 6 / 3 |
| L15 `catalog_query` | done | `catalog_query.rs`, `tests/catalog_query.rs` | `catalog_query` 3 live passed (includes new `find_related_items` test) | Not yet referenced by editors (`catalog_query::` 0 refs in `src/` at 16:20 snapshot; wiring is L19/L20) |
| L16 Trigger target pickers | done | `trigger_ui.rs`, `tests/trigger_ui.rs`, `trigger_output.rs` | `trigger_ui` 8 live passed (3 new picker tests) | F07 400×300 flattened picker vs source 780×640 tabbed QuickLoad; objects flattened to one sorted list (372 distinct GUIDs from shipped caches); population 13 entries with Latin-1 fallback |
| L17 F59 `OUTPUTTRIGGERS` | done | `buildmenu_ui.rs`, `tests/buildmenu_ui.rs` (no backend change) | `buildmenu_ui` 25 live passed; new `f59_outputtriggers_generate_merge_and_remove_stale`, helper `assert_chain_trigger_modop` | F58 menu writes stay trigger-free (source `NEWMENUWRITEFILE` never calls `OUTPUTTRIGGERS`); F59 has no trigger radios → `OUTPUTTRIGGERTRUE` always-true only |
| L17 other modules | **in progress** (not claimed) | `quickload.rs`, `effectlist_ui.rs`, `split_ui.rs`, `html_ui.rs` + tool dialogs, `quicksave.rs`, `finder_ui.rs`, `startup.rs` | none claimed here | Owned by separate agents; see “In progress / remaining” |
| L18 Original runtime observation | **in progress** (owned by vehicle agent) | `_research/original-run/`, `_research/ORIGINAL_APP_WORKFLOW.md` | not verified by this task | Do not treat as complete |
| L19 Wave 7a editor wiring | **in progress** (owned by modman agent / editor agents) | 5 main editors | live hint only: `not_ported(` counts moving in editors (see below); no completion claim | Editing concurrently; counts are a moving snapshot |
| L20 Wave 7b remaining | **not started** (`[ ]`) | — | — | See PORT_GOAL L20 scope and next steps |

## Per-item evidence

### L8 — Editor pass 6 (5 main editors, modman agent)

**AutoIt map:** `SAVEMODTOOLDATA` 48733–48851 (`<ModTool>` block in exports);
`INFOBOX` 68268–68274 → F49 `INITHTML` 68345–68422 / `SHOWHTML` 68423–68441;
`GLOBALFINDER` 71287–71504 for `$BTFINDER` / `$BTFINDERCUR`; editor export entry points
Product `CREATEPRODUCTGUI` 57608+, Factory `CREATEFACTORYGUI` 62792+, Farm
`CREATEFARMGUI` 62895+, Public `CREATEPUBLICGUI` 61087+, Item
`CREATEITEMGUI` 61813+, Vehicle `CREATEVEHICLEGUI` 61514+.

**Implemented:**

- Shared helpers in `app.rs`: `modtool_author(resources)` (`$G_MOD_AUTHOR`, default
  `"Pogobuckel"` from `DEFAULT_AUTHOR`, overridden by `Settings::user_name`),
  `base_modtool_data(author, trigger_state)` (`ModToolVersion`, `ModToolAuthor`,
  `ModToolTrigger`), `apply_export_modtool_block(output, LegacyEditor, data, author,
  notes)` (calls `quicksave::apply_modtool_data_to_xml`; errors become notes and leave
  output unchanged).
- `<ModTool>` block in all five main editor exports:
  - Product `app.rs`: `product_lists` (warehouse rows) + `regions` (`region_string`).
  - Farm/Factory `building_app.rs`: `regions` + `effect_lists`; Factory also
    `production_chain` (`model.chain_guid` or `model.guid`).
  - Public `public_app.rs`: `menu_string`, `regions`, `effect_lists`.
  - Item `item_app.rs`: `item_harbour_activity`, `item_origins`, `item_craftable`.
  - Vehicle `vehicle_app.rs`: shared version/author/trigger fields (regions not tracked
    by the ship editor; comment cites 59572).
- `INFOBOX` → in-process `html_ui::HtmlPanel` (F49) with `dispatch_help` / `help_panel()` /
  `open_help(anchor)` routing in the five editors (26–31 help references per editor).
- `$BTFINDER` / `$BTFINDERCUR` → `finder_ui::global_finder` with a chosen GUID loaded
  into the editor (`open_global_finder` in all five; 4 `global_finder` refs each).

**Verification:** new lib test `app::tests::export_modtool_block_inserts_shared_and_editor_fields`
at `app.rs:4353` (live `--lib` 75 passed includes it). Live re-runs during this doc sync:
`public_app` 3, `item_app` 3, `vehicle_app` 5 passed. `app.rs`/`building_app.rs` editor
integration targets were not re-run here (L19 agents are editing active editor files).

**Gaps:** optional `$BTPEEK` skipped (needs effectlist helper, L17 in progress); editors
are under active L19 Wave 7a edits, so `not_ported(` counts and picker wiring are moving.

### L9 — Native ListView per-row icons (`native.rs` + adoption)

**AutoIt map:** `LVSETIMAGE` 64171–64185 (mod manager/composer row bitmaps);
`GUICtrlSetImage($NEWITEM, $APPRES & "lv_mod.bmp")` 67901 (GUID manager mod rows);
`COMPOSERFILLLIST` row images (63520–63589).

**Implemented:**

- `NativeForm` API in `native.rs`: `listview_enable_icons` (line 2516),
  `listview_set_item_icon` (2584), `listview_clear_item_icon` (2672),
  `listview_clear_item_icons` (2689), `listview_item_icon` (2705),
  `listview_has_icons` (2728), `listview_image_list_count` (2737);
  `inspect::icon_listview_count()` test helper.
- Per-control thread-local state keyed by ListView `HWND`; `HIMAGELIST` created with
  `ImageList_Create(size, size, ILC_COLOR32 | ILC_MASK, …)`, attached via
  `LVM_SETIMAGELIST`/`LVSIL_SMALL`; item image written with `LVITEMW { mask: LVIF_IMAGE }`
  via `LVM_SETITEMW` (text/check/selection preserved); `row` is the current display index
  so `LVS_SORTASCENDING` re-sorts carry the icon with the item.
- 16×16 default auto-enable on first `listview_set_item_icon`; size clamped 8..=64;
  same-size `listview_enable_icons` is a no-op, different size recreates the image list
  and resets rows to `iImage = -1`; shared case-insensitive `file -> index` cache per
  ListView; new rows inserted blank while an icon list exists; cleanup on
  `WM_NCDESTROY` subclass, parent `WM_DESTROY`, and `NativeForm::drop`.
- Adoption:
  - `modman_ui.rs`: 16×16 lists on manager `$LSOURCEMOD`/`$LACTIVE`/`$LPASSIVE`
    (`listview_enable_icons` line 1273/2292/2295) and composer
    `$LSOURCEPCK`/`$LPACKAGES`; `apply_row_visuals` (line 482) walks display rows and
    composes background colour (`listview_set_row_color`) + icon
    (`listview_set_item_icon`) using `row_icon` metadata (`lv_mod.bmp`,
    `lv_mod_ALIEN.bmp`, `lv_mod_Bonus.bmp` resolved case-insensitively to shipped
    `lv_mod_bonus.bmp`, `lv_package.bmp`, `lv_package_old.bmp`,
    `lv_package_empty.bmp`); staging `..` row stays blank; language rebuild re-enables
    and repaints.
  - `guid_ui.rs`: 16×16 list on `$LVMODS` (`install_listviews` line 447);
    `paint_mod_icons` (line 454) sets `ModRow::icon` (`lv_mod.bmp`) in display order,
    called from `populate_mods`, `switch_language`, and `refresh_guid_listview`.

**Verification (live):** `native_listview_icons` **4 passed**; `modman_ui` **7 passed**;
`guid_ui` **3 passed**. Note: the first doc-sync run at 16:20 hit a transient
`modman_descriptions_help_and_errors` failure at `tests/modman_ui.rs:887` while the
tool-dialog `HtmlPanel` adoption (L17, another agent) was mid-edit; after the owner's
16:25 fix the retry at 16:29 with `MODTOOL_OFFSCREEN_UI=1` passed 7/7.

**Deviations/gaps:** icon transparency comes from image alpha (PNG); shipped 16×16 BMPs
are opaque and draw their solid background. Only `res/` resource names are resolved by
`listview_set_item_icon` (no absolute/modgraphics path variant yet).

**Runtime note — `MODTOOL_OFFSCREEN_UI=1`:** `native.rs` now has
`offscreen_ui_enabled()` (`MODTOOL_OFFSCREEN_UI` read once per process via `OnceLock`;
truthy when non-empty and not `0`/`false`). When set, forms are positioned at
`OFFSCREEN_X = -32000`, `OFFSCREEN_Y = -32000` and shown with `SW_SHOWNOACTIVATE` so they
never cover the desktop or the original AutoIt ModTool copy under observation; they
remain real visible Win32 windows (`IsWindowVisible`/`is_visible_var` semantics
unchanged). It is a test/evidence switch only (default off, not used in production);
reruns in this doc should be prefixed with `$env:MODTOOL_OFFSCREEN_UI='1'; cargo test ...`.

### L10 — Docklands / World Map / Research gap pass (search agent)

**AutoIt map:** Docklands F51 `CREATEDOCKLANDSGUI` 68916+ (tools `$DEFXMLSEARCH`,
`$DEFTOOLS`; help `INFOBOX` 68268–68274); F8/F54 `FILTERXML` 70818–71286; World Map F60
`WORLDMAPPER` 76844–77468 (`$BTHELPREPLACETRELAWNEY`, `#trelawney`); Research F52
`CREATERESEARCHGUI` 69998+ (`$BTFINDER` → `GLOBALFINDER` 71287–71504,
`$BTFINDERCUR`/`CHECKHISTORY`, F8 `FILTERXML`, help anchors `#research`/`#trigger`).

**Implemented:**

- `docklands_app.rs`: F8 XML search via `search_ui::filter_xml` with sandbox
  `filterxml/filter_all.txt` presets under `<settings-app-root>/filterxml/`;
  `$DEFXMLSEARCH` arm opens it; `OpenAsset` selects a matching trader/trigger row or
  reports an honest notice (no retail catalog loader); `$DEFTOOLS` is a documented no-op
  because F51 has no tools button/menu spec; `INFOBOX` (`#docklands`/`#trigger`) opens
  native `html_ui::HtmlPanel`.
- `worldmap_app.rs`: `$BTHELPREPLACETRELAWNEY` opens the in-process `html_ui::HtmlPanel`
  at `#trelawney`; help panel closes on Esc/close/language switch/editor close.
- `research_app.rs`: `$BTFINDER` uses `finder_ui::global_finder` with a merged catalog
  (Research rows + `EditorFiles` `xml.list` catalog); `$BTFINDERCUR` is a no-op per
  source; `prepare_workspace`/mirroring copies `_lPopulation`, every `_pProducts*` and
  object target lists non-destructively into `<work_root>/EditorFiles`; CP1252 `xml.list`
  lossy decode fixed for legacy names; `INFOBOX` → `HtmlPanel`; F8/F9 behavior documented
  (no catalog loader / import notice).

**Verification:** L10 recorded **22 passed**: `docklands_app` 6, `docklands_window` 3,
`worldmap_app` 5, `worldmap_window` 1, `research_app` 5, `research_window` 2. Live re-runs
during this doc sync: `docklands_app` **6**, `worldmap_app` **5**, `research_app` **5**
passed; the three `*_window` targets were not re-run here. Relevant test names include
`docklands_xml_search_dialog_opens_and_selects_matching_rows`,
`worldmap_help_panel_opens_closes_and_switches_language`,
`research_help_panel_finder_catalog_and_pickers`,
`research_prepare_workspace_mirrors_picker_list_caches`.

**Gaps/deviations (honest):** Docklands `$DEFTOOLS` no-op (no F51 control/menu); F9 and
`ImportObject` report notices; WorldMap `$BTLOADSET`/`$BTSAVESET` `.7z` session-set
load/save notices; Research F8 has no catalog loader (searched GUID reported honestly);
UI help is plain-text `HtmlPanel` (no IE/ActiveX). Editors may still be touched by L19
agents after this snapshot.

### L11 — `BuildMenuContext` `GuidAllocator` support

**AutoIt map:** `GETFREEGUID` 57401–57410 (`$G_USEDGUIDS` scan, dictionary/icon
removal); F58 `CREATENEWMENU` 75666–76042; F59 `CREATENEWPRODCHAIN` 76111–76494;
F63 `CREATEBUILDMENUGUI` 78249–78561; `GETPRODCHAINMODE` 75341–75353.

**Implemented (`buildmenu_ui.rs`):**

- `BuildMenuContext::from_resources_with_options(resources, lang, allocator)` (line 737),
  `from_resources_with_allocator` (749), `from_launch_options` (763),
  `with_catalog` (777), `with_allocator` (785), `next_guid()` (807).
- `next_guid()` uses the configured creator-range allocator via `free_guid_with_extra`,
  reserving every numeric `used_guids` entry (incl. companions), dictionary/icon entries
  and the loaded catalog's GUIDs; a taken/colliding candidate falls back to the legacy
  upward scan from `layout.base_guid_lowest` (`1400000000`); without an allocator the
  legacy behaviour is unchanged.
- Used for F58/F59 new-menu/chain GUIDs, base reload, `DO_ONCE` burn, rename/insert
  re-allocation, and (L17) trigger GUID allocation; F63 keeps its allocator path.

**Verification (live):** `buildmenu_ui` **25 passed** (3 allocator tests:
`allocator_uses_registered_creator_range_and_guards` at line 3296,
`from_launch_options_validates_creator_and_registry` at 3381,
`f58_f59_new_assets_use_registered_range_and_f63_keeps_allocator` at 3440). PORT_GOAL
recorded 24 passed before the L17 `OUTPUTTRIGGERS` test landed.

**Deviations/gaps:** none new; without an allocator the legacy `1400000000` scan is kept
for parity; demo registered range in tests uses Vadim `2000100000–2000100099`.

### L12 — Native in-process model viewer (`model_viewer.rs`)

**AutoIt map (module header):** `MODELVIEWER($ID, $FORCE = 0)` 76610–76643 (native
`ModelViewer` / `open_model_viewer`); `TOGGLEMODELVIEWER` 76607–76609; `SETNEXTMODEL`
76595–76606; `MODGETMODEL` 76572–76586; `FILENAMEFROMID` 48385–48413; `GETMODEL`
72576–72581 (`choose_model`/`ModelChooser`); `$BTMODELVIEW` images 76626–76629
(`bt_modelview.bmp` / `bt_modelview_d.bmp`).

**Implemented (54,592 B):** real resizable native window (760×540 default, min 520×380),
localized title/labels (`Model Viewer`/`Modellbetrachter`), `$MV_PREVIEW`, `$BTCLOSE`,
`$MV_STATUS`, placeholder labels (EN/DE), generic `back_factory.bmp` fallback, preview
resolution order `preview_file` → model/sibling image → `res/` → `back_factory.bmp`;
`ModelViewerLayout`/`viewer_layout`; `resolve_model_file` / `find_preview_file`;
`ModelViewerOptions::{for_model_guid, for_file}` plus builder setters;
`ModelChooser`/`choose_model` over `EditorFiles/_lModels*` (`ModelEntry`,
`load_model_entries`, `model_entries`); `model_viewer_button_image(active)`; constants
source-derived.

**Verification (live):** `model_viewer` **6 passed** — test names:
`pure_layout_preview_and_model_entries`,
`open_viewer_real_win32_form_preview_set_model_and_languages`,
`viewer_wrapper_lookup_generic_fallback_and_placeholder_notices`,
`viewer_close_keys_button_and_parent_centering`,
`model_chooser_lists_selects_accepts_and_cancels`,
`viewer_function_constants_are_source_derived`.

**Deviations/gaps (honest):** no external `ModelView.exe` process; 2D preview only — no
`.cfg`/`.fc`/`.rdm` 3D geometry/material or camera controls; `model.txt`/`model.ok`
sidecars are not written (metadata passed in-process; shipped tree never written);
`MODGETREGION` is caller-supplied; `ModelViewer not installed` branch replaced by an
in-window honest notice; `$BTMODEL`/`GETMODEL` editing stays in the editor; QuickLoad's
`$Q_TOGGLE_MODEL` notice belongs to `quickload.rs` (L17 in progress, not claimed).

### L13 — Shared picker helpers (`picker_support.rs`)

**AutoIt map:** `QUICKLOAD` / `QLGETFILEFILTER` 45828–45846; QuickLoad filter
expansion (`#prefix` / `;` lists), `xml.list`/directory list caches, `QUICKFROMDICT` F07
45421–45601, `GETOBJECTPERCENT` F19 55646–55711, `GETOBJECTREPLACE` F20 55712–55785,
`TEXTFORID` 44854–44868.

**Implemented (17,369 B):** `PickerEntry`; `resolve_folder` (case-insensitive);
`list_cache_entries_in`/`list_cache_entries` (EditorFiles `xml.list` or directory
fallback, GUID de-dupe; read-only); `filter_folders`; `list_filter_entries`; `apply_texts`;
`quick_options`; `pick_entries`/`pick_from_filter`/`pick_guids`; `read_id_cache`/
`pick_from_id_cache`; `pick_object_percent`/`pick_object_replace`. CP1252/UTF-16
`xml.list`/cache decode fix (lossy CP1252 mapping for display names, UTF-16 BOM support).

**Verification (live):** `picker_support` **6 passed** — `lists_shipped_editor_files_caches_read_only`,
`apply_texts_uses_textforid_with_fallback`,
`quick_from_dict_dialog_with_picker_rows_returns_guid_value`,
`reads_shipped_id_caches_without_placeholder_row`,
`empty_picker_inputs_return_none_without_opening_a_dialog`,
`legacy_codepage_and_utf16_xml_lists_are_decoded` (asserts shipped `_lPopulation` has all
13 entries including `114330 [Älteste].xml`).

**Deviations/gaps:** read-only cache helpers (no writes); blocking pickers open real
F07 dialogs; no editor wiring here (L19/L20 in progress). `PICKER_WIRING_PLAN.md` header
still says 5 tests (stale by one).

### L14 — `PICKER_WIRING_PLAN.md` updated

**File:** `crates/modtool-gui/PICKER_WIRING_PLAN.md`, 12,208 B, mtime
2026-12-29 16:11:58. Sections: helper table (`picker_support`), in-process WatchDog query
helpers (`catalog_query`, including `find_related_items` / `RelatedItemsReport` /
`related_item_filename`), notice → helper map by editor (Product, Farm/Factory, Public,
Item, Vehicle, World Map / Research / Docklands), Wave 7 ordering, wiring sketch.
Covers special flows: `IMPORTOBJECT` QuickLoad tag 2 + `load_search_result_guid`,
trigger target pickers, model viewer, effect-list peek, producer/consumer catalog
queries, skin search. **Minor lag:** header says `picker_support` 5 tests and
`catalog_query` 2 tests; live counts are 6 and 3.

### L15 — `catalog_query.rs` in-process queries

**AutoIt map (module header):** `SHOWOBJECTSBYXML` 43780–43793, `SHOWPRODUCER`
43794–43802, `SHOWCOSUMENTS` 43803–43807, `SHOWRELATEDITEMS` 43757–43779,
`$BTSHOWMYITEMS` 52051–52052 (legacy wrote `bin/WD.cmd`, launched external WatchDog and
read `WD.result*`; replaced in-process here).

**Implemented (14,777 B):** `assets_with_descendant_path`,
`assets_with_descendant_value`, `show_producer(loaded, guid, is_abstract)` (FactoryOutputs
or PublicServiceOutputs subtree), `show_consumers(loaded, guid)` (FactoryInputs),
`ITEM_TEMPLATES`, `EFFECT_LIST_TEMPLATE = "ItemEffectTargetPool"`, `RelatedItemsReport
{ effect_lists, direct, indirect }` with `merged_guids()`, `direct_filenames()`,
`indirect_filenames()`, `related_item_filename(guid, texts)` (`GUID [Name].xml` with
`"name"` fallback), `find_related_items(loaded, targets)` (effect lists whose
`EffectTargetGUIDs/Item/GUID` matches, item assets whose
`Values/ItemEffect/EffectTargets/Item/GUID` matches a target directly or via a matched
effect list, WatchDog first-match order).

**Verification (live):** `catalog_query` **3 passed**:
`show_producer_and_consumers_match_watchdog_queries`,
`generic_descendant_queries`,
`find_related_items_matches_watchdog_direct_and_indirect_rules`. PORT_GOAL recorded 2
passed before the related-items test landed.

**Gaps:** not yet wired into any editor (`catalog_query::` 0 refs in `src/` at 16:20
snapshot); wiring belongs to L19/L20.

### L16 — Trigger target pickers (`trigger_ui.rs`)

**AutoIt map:** `CHECKTRIGGERRADIO` 52262–52321 — object targets 52262–52297
(`$BTTRIGGERUNHIDEOBJECT`/`$BTTRIGGERUNLOCKOBJECT`; `$FLTALLBUILDINGS = "_tPublicAll;_bMonument"`
at 39320) and population targets 52298–52321
(`$BTTRIGGERUNHIDEPOPULATION`/`$BTTRIGGERUNLOCKPOPULATION`); `TEXTFORID` 44854–44868;
`$CPARTICIPANTSQUICK`/`UPDATEPARTICIPANT` 48264–48304; `QREFRESHLIST` 46973–47169.

**Implemented:** `TRIGGER_POPULATION_FILTER = "_lPopulation"`;
`TRIGGER_OBJECT_FILTER =
"_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods"`;
`trigger_target_filter(kind)`; `trigger_target_entries(resources, texts, kind)`
(expands filter through `TEXTFORID`; lossy Latin-1 fallback for `_lPopulation` so all
13 shipped population rows load); `trigger_target_label(texts, value)` (`""` for empty/`0`,
name else raw GUID); `pick_trigger_target` (blocking 400×300 F07 `QUICKFROMDICT` via
`picker_support::pick_entries`, returns GUID or `None`); `trigger_output::{TriggerTargetKind,
trigger_target_vars}` (`UnhidePopulation`/`UnlockPopulation`/`UnhideObject`/`UnlockObject`);
`$CPARTICIPANTSQUICK` is `participant_quick_update` (not a list picker).

**Verification (live):** `trigger_ui` **8 passed** — 5 earlier plus 3 new:
`trigger_target_filters_and_labels_match_autoit_source`,
`trigger_target_entries_read_shipped_caches_and_empty_resources_return_none`,
`trigger_target_picker_options_dialog_selects_guid_and_cancels`. Live count of shipped
object entries across the five present folders (`_tFarmsAll` 62, `_tFactoriesAll` 259,
`_tPublicAll` 142, `_bMonument` 33, `_sShipsAll` 1; MOD folders absent) = **372 distinct
GUIDs**, matching the documented flattened list; test asserts >300, de-duplicated, and
population 13 rows.

**Deviations/gaps:** AutoIt opens the 780×640 tabbed QuickLoad (F09) with `$TAG = 1` for
objects / tag 0 for `_lPopulation`; the port uses the 400×300 F07 `QUICKFROMDICT` picker
and one flattened sorted object list (no tag tabs/initial row; empty MOD folders add no
rows); `initial` accepted for call-site symmetry only; F07 has no clear row. The module
keeps its own lossy Latin-1 fallback for `_lPopulation` (central CP1252/UTF-16 decode
also landed in `picker_support.rs`, L13).

### L17 — F59 `OUTPUTTRIGGERS` in `buildmenu_ui.rs` (done)

**AutoIt map:** `NEWPRODCHAINWRITEFILE` 76518–76547 — 76529–76530
`OUTPUTTRIGGERS($APPTEMP & "temp_trigger.xml", $ID, "")`; 76531–76539 delete stale
`/ModOps/ModOp[Asset/Values/Standard/GUID=$ID]` and both
`ActionUnlockAsset/(UnhideAssets|UnlockAssets)/Item/Asset=$ID` trigger ModOps;
76540 `NEWPRODCHAINFILEXMLPART`; 76541 `MERGEXML(temp_trigger.xml, $FNAME)`.
`OUTPUTTRIGGERS` 54791–54812 → `OUTPUTTRIGGERTRUE` 54730–54779 in F59 (no trigger radio
controls in F59: `$CTRIGGEROBJECT`/`$CTRIGGERUNLOCK`/`$CTRIGGERPOPULATION` unchecked;
`$CHAINGUID=""`, `$G_PASSIVEGUID` unset); `OUTPUTTRIGGERHEADER` 54717–54729
(`GETFREEGUID($G_BASEGUID)`), `OUTPUTTRIGGERFOOTER` 54705–54716.
**F58 `NEWMENUWRITEFILE` 76495–76517 has no `OUTPUTTRIGGERS` call** in the source, so
menu writes intentionally remain trigger-free.

**Implemented (owned files only: `buildmenu_ui.rs`, `tests/buildmenu_ui.rs`; no backend
change):**

- `prodchain_trigger_fragment(context, cguid)`: parses the chain GUID, allocates the
  trigger GUID through `BuildMenuContext::next_guid()` (keeps registered-range allocator
  and `used_guids` authoritative), renders `TriggerFragment::AlwaysTrue` with
  `TriggerOutputOptions::default()` and `TriggerNames` from `context.text(cguid)`
  (`TEXTFORID($GUID)` comment) via `triggers::render_trigger_fragment` — producing the
  bare `<ModOp …>…</ModOp>` fragment that AutoIt wrote to `temp_trigger.xml`, including
  `ConditionAlwaysTrue`, `ActionUnlockAsset` `UnhideAssets`/`UnlockAssets` chain entries,
  `AdditionalParticipants` and `<TriggerSetup/>`.
- Both F59 write paths (`save_to_custom` for `$BTSAVE`, `insert_current` for `$BTINSERT`)
  now generate the fragment, validate the combined chain + trigger document
  (`append_new_prodchain_xml_part` + `merge_modops_fragment`), pass
  `triggers_xml: Some(&trigger_xml)`, and no longer push the
  `"OUTPUTTRIGGERS is not ported…"` note.
- Backend `new_prodchain_write_file` already removes stale asset-defining ModOps and
  trigger ModOps referencing the chain GUID, appends the new chain ModOp, merges
  `triggers_xml` via `merge_modops_fragment` (`MERGEXML` port), and reports
  `asset_modops_removed` / `trigger_modops_removed` / `trigger_modops_merged`; existing
  backend test `new_prodchain_write_file_merges_triggers_and_replaces_old_entries` passed
  1/1 in a targeted `modtool-features` check (earlier in this task; backend untouched).
- Module doc deviation 15 rewritten to document the F59-only trigger path.

**Tests (live):** `buildmenu_ui` **25 passed**; new
`f59_outputtriggers_generate_merge_and_remove_stale` plus helper
`assert_chain_trigger_modop`; existing F59 tests updated for merged triggers, stale
cleanup, aggregate-only merge, `used_guids` allocation, notes without the old
`OUTPUTTRIGGERS` message, and sandbox path assertions (no writes to shipped tree).

**Remaining gaps:** none for `OUTPUTTRIGGERS` in the build-menu editor; F59 only emits
the always-true trigger because the form has no trigger radios (matches source).

## In progress / remaining (not claimed as done)

- **L17 in progress (owned by separate agents; do not claim results):**
  - `quickload.rs` F11 upgrades + blocking `pick_quickload` — **in progress (owned by
    history/CLI agent)**.
  - `effectlist_ui.rs` standalone peek helpers — **in progress (owned by public agent)**.
  - `split_ui.rs` F38 `ProgressOverlay` + `HtmlPanel` help — **in progress (owned by item
    agent)**.
  - `html_ui.rs` + tool dialogs (`modman_ui`, `createmod_ui`, `emergency_ui`,
    `collectguids_ui`, `settings_ui`, `fertility_ui`, `ignore_ui`, `guid_ui`) shared
    `open_info_box` + `HtmlPanel` adoption — **in progress (owned by audit/docs agent)**.
    During this doc sync a transient `modman_ui` failure (6/7 at 16:20) came from this
    in-flight edit; after the owner's 16:25 update the retry passed 7/7, but the item as
    a whole remains in progress.
  - `quicksave.rs` `NativeForm` adapter (`capture_quick_state`/`apply_quick_state`/save
    +load helpers) — **in progress (owned by generator agent)**.
  - `finder_ui.rs` CP1252/UTF-16 `xml.list` decode fix + `_research/function-inventory/
    rust_port_matrix.tsv/.md` refresh — **in progress (owned by search agent)**.
  - `startup.rs` orchestration module — **in progress (owned by startup/orchestration
    agent)**; `crates/modtool-gui/src/startup.rs` was **missing** (`0` `startup::` refs)
    at the 16:29 snapshot.
- **L18 original ModTool runtime observation** — **in progress (owned by vehicle
  agent)**: copy of `ModTool_5.5/ModTool` under `target/tmp/orig-run/ModTool/` (original
  tree read-only/hash-identical), end-to-end launch/window/screenshot/side-effect
  observation, `_research/original-run/**` and `_research/ORIGINAL_APP_WORKFLOW.md` +
  prioritized 1:1 gap list. Not verified by this task.
- **L19 Wave 7a editor wiring** — **in progress (owned by modman agent / editor
  agents)** in Product, Farm/Factory, Public, Item, Vehicle: object-id caches,
  producer/consumer (`catalog_query`), GENICONLIB, sound/module/product/effect pickers,
  model viewer, trigger targets, `$CPARTICIPANTSQUICK`, `GETOBJECTREPLACE`/
  `GETOBJECTPERCENT`, cargo/ingredient/expedition, etc. Live snapshot during this sync
  showed handlers being added (`not_ported(` pattern matches / `.not_ported(` call
  sites at 2026-12-29 16:29:03 -06:00): `app.rs` 3/2, `building_app.rs` 10/9,
  `public_app.rs` 21/20, `item_app.rs` 25/24, `vehicle_app.rs` 11/10,
  `docklands_app.rs` 3/2, `research_app.rs` 11/10, `worldmap_app.rs` 8/7; the same
  sample at 16:20 was higher for `app.rs` (7), `building_app.rs` (22) and
  `vehicle_app.rs` (18), proving active edits. These are moving snapshots, not
  completion claims.
- **L20 Wave 7b remaining** — **not started** (`docs/PORT_GOAL.md` `[ ]`): effect-list
  peek wiring (after L17), `$BTSHOWMYITEMS`/`SHOWRELATEDITEMS` wiring with
  `pick_guids`, shared in-process `IMPORTOBJECT` flow, warehouse icon grid, skin
  search/cloning, shipyard editor, tier/build-menu runtime editing, region conversion,
  `DEFSAVE`/`DEFLOAD` quick-save wiring in all editors, `<ModTool>` readback/
  `SAVELANGUAGES` confirmation, startup orchestration wiring, Research/WorldMap/
  Docklands remaining notices, then full verification + docs refresh.
- **Next steps:** finish/integrate L17 module results and L19 editor pass; fold L18
  original-app workflow findings into the gap list and re-prioritize; re-task L20;
  rerun full fmt/tests/clippy/release evidence.

## Verification run during this doc sync

Commands (from `C:\Users\vadim\Desktop\ModTool_5.5`); reruns should prefix
`$env:MODTOOL_OFFSCREEN_UI='1';` so no test windows cover the desktop or the original
ModTool copy under observation.

| Target / command | Result | Notes |
|---|---|---|
| `cargo test -p modtool-gui --lib` | **75 passed, 0 failed** | live; was 71 at the 03:16 close-out |
| `--test native_listview_icons` | **4 passed** | live |
| `--test modman_ui` | **7 passed** | live retry 16:29 with `MODTOOL_OFFSCREEN_UI=1`; first 16:20 run was transient 6/7 during concurrent tool-dialog edit |
| `--test guid_ui` | **3 passed** | live |
| `--test model_viewer` | **6 passed** | live |
| `--test picker_support` | **6 passed** | live |
| `--test catalog_query` | **3 passed** | live |
| `--test trigger_ui` | **8 passed** | live |
| `--test buildmenu_ui` | **25 passed** | live |
| `--test docklands_app` | **6 passed** | live (47.13 s) |
| `--test worldmap_app` | **5 passed** | live |
| `--test research_app` | **5 passed** | live |
| `--test item_app` | **3 passed** | live |
| `--test vehicle_app` | **5 passed** | live |
| `--test public_app` | **3 passed** | live |

Live re-verified integration total: **15 targets, 92 passed, 0 failed**, plus lib **75
passed**. Earlier-recorded, not re-run in this doc sync: `docklands_window` 3,
`worldmap_window` 1, `research_window` 2 (L10 total 22 with the live 16 above);
`app.rs`/`building_app.rs` editor test targets; full GUI suite/doctests; workspace
clippy/fmt/release/distribution integrity (the earlier 03:50 close-out recorded GUI
suite 72 lib + 347 tests + 3 doctests = 422, clippy clean, fmt clean, release build
03:49; those numbers predate Wave 6 and are superseded by the live counts above).
Transient foreign compile error observed at 16:22 (`no method named handle_click found
for mutable reference &mut App` while editor files were being edited) cleared on retry
at 16:24; no source or test file was modified by this docs task.

## Honesty notes

- **Time labels:** the requested wave headings use the nominal `~06:30` marker; actual
  shell clock time during this documentation sync was 16:20–16:30 -06:00 on
  2026-12-29. All counts marked live were run/sampled then; source mtimes cited are real
  working-tree mtimes at that time.
- **Moving workspace:** test tree at 16:29 contained **62 integration target files / 400
  `#[test]` functions**, including in-progress files from L17/L19 (`quicksave_form`,
  `effectlist_ui`, `split_ui`, `html_ui`, `finder_ui`, `settings_ui`, `collectguids_ui`,
  `createmod_ui`, `fertility_ui`, `ignore_ui`, `quicksave`, …). Only the 15 targets in
  the verification table above are claimed as live-verified here; in-progress module
  results are not claimed. `src/startup.rs` did not exist at the snapshot.
- **Source reference counts are snapshots:** `not_ported(` counts, `picker_support::` /
  `model_viewer::` / `catalog_query::` / `trigger_ui::` / `html_ui::` / `finder_ui::` /
  `quicksave::` / `history_ui::` reference counts move while L17/L19 agents edit. The
  only numbers cited are timestamped snapshots.
- **No external helper processes / shipped tree read-only:** new modules run in-process
  (no `ModelView.exe`, no WatchDog, no 7-Zip/`AssetSplit.exe`); tests use temp sandboxes
  and read shipped `EditorFiles`/`res` read-only. Earlier distribution-integrity PASS
  (1,566/1,566 SHA-256, 03:10) was not re-run here.
- **Docs-only task:** no source/test changes were made; `FORM_COVERAGE.md`'s older 03:20
  snapshot and per-form table cells (e.g. F42/F47/F59/F63 “icons not painted” /
  “`OUTPUTTRIGGERS` not generated”, lib 71, `buildmenu_ui` 21) are preserved as history
  and superseded by the dated update block at the top and by this evidence file.
- **Minor doc lags noted:** `PICKER_WIRING_PLAN.md` header says `picker_support` 5 /
  `catalog_query` 2 tests (live 6 / 3); `docs/PORT_GOAL.md` L11/L15 rows still show
  earlier counts 24 / 2 while live `buildmenu_ui` is 25 and `catalog_query` is 3.
