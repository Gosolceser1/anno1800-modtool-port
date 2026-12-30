//! Startup orchestration: the AutoIt `_STARTUP` / `INILOAD` sequence.
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! SHA-256 `0D2723C6…EF22F716`) plus the observed original run in
//! `_research/original-run/` (`01-*`, `02-*`, `05-*`, `08-*`, `10-*`, `11-*`,
//! `startup-progress.log`, and `restart/restart-timeline.log` +
//! `restart/r91-crash-recovery-prompt-controls.txt`). Everything here is pure
//! Rust: no helper process is spawned, no `std::process::Command` is used, and
//! nothing is written below the read-only `ModTool_5.5/` distribution or below
//! the Anno 1800 game folder.
//!
//! # AutoIt line map
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `_STARTUP` | 42903–43082 | [`run_startup`] (orchestration), [`plan_startup`] (decisions) |
//! | `INILOAD` prologue (INI parse, `new_mods` dirs, F16 trigger, splash choice) | 55108–55257 | [`plan_startup`] + `modtool_features::settings::Settings::load` |
//! | `INILOAD` first-run dialog F16 (`Sprache wählen`, German/English, path, user, base GUID, Start/Ende, texture quality) | 55258–55388 | [`crate::settings_ui::open_ini_load`] via [`run_startup`] |
//! | `INILOAD` tail (`TITLESPLASH("bigback4.bmp")` + `RDAEXTRACTFILE` when `source_xml\assets.xml` is missing, else `TITLESPLASH("bigback3.bmp")`) | 55389–55397 | [`plan_startup`] (`needs_extraction`, `splash_background`) + [`TitlesSplash`] |
//! | `INISAVE` | 55055–55107 | `modtool_features::settings::Settings::save` (`INISAVE` at 43058) |
//! | `SHOWFIRSTRUN` / `$G_FIRST_RUN` check | 54998–55007 / 43055–43064 | [`StartupOutcome::welcome_due`] (the editor shows `#welcome` via `settings_ui::welcome_if_due`) |
//! | `CACHEINTACT` version + cache-file test | 43323–43329 | [`plan_startup`] (`first_run_due`, `missing_cache_files`, `cache_intact`) |
//! | `TITLESPLASH` (F05, 748×590 layered popup) | 43308–43322 | [`TitlesSplash::open`] / [`TitlesSplash::extract_splash`] / [`TitlesSplash::default_splash`] |
//! | `MAKEASSETS` (`AssetSplit.exe <game> ..\EditorFiles\_tAll <lang> -m -f` + `_tAll\_done`) | 43808–43861 | [`run_startup`] → `modtool_anno::legacy_split::run_legacy_split` |
//! | `RDAEXTRACTFILE` (`RDAExtract.exe` filter, `Moving files...`, `DDSTOPNG`) | 43862–43923 (+ `DDSTOPNG` 74838–74874) | [`extract_rda_sources`] (`discover_latest` + `RdaArchive`/`RdaReader`, [`rda_extract_filter`], [`rda_filter_matches`], in-process `modtool_formats::dds` PNG conversion), [`plan_startup::extraction_available`](StartupPlan::extraction_available) |
//! | `SHOWWAITSPLASH` / `HIDEWAITSPLASH` (F12, `wait2`) | 52886–52935 | [`WaitSplash::open`] (`WaitSplashKind::ShowWaitSplash`, screen `"wait2"`) |
//! | `_PROGRESSON` (F38 460×87), `_PROGRESSONSTART` (F39 430×8), `_PROGRESSSETSTART`, `_PROGRESSSET`, `_PROGRESSOFF` | 63160–63245 | [`ProgressOverlay`] (kinds [`ProgressKind::Main`] / [`ProgressKind::Start`]) |
//! | `CREATELANGUAGE` (`Reading text objects...`), `CREATEDICTIONARIES` (`Getting ready...`) | 44220–44264 / 44283–44503 | `BuildLog::status` replay + [`StartupPhaseKind::GettingReady`] |
//! | `CLEANUP` (`EditorFiles\*_MOD].xml`, `Temp\*.quick`, `Temp\*.cache` for empty filter) / `_FILEDELETE` | 43318–43322 / 65750–65811 | [`crate::quicksave::cleanup_editor_files`] called at 42994, recorded in [`StartupOutcome::cleanup_report`] |
//! | `_STARTUP` crash recovery (`YESNO` + `DirRemove(Temp, 1)` / `DirCreate(Temp)`) | 42958–42963 | [`run_startup`] (`crash_marker_found`, `crash_prompt_shown`, `crash_purged`; seam [`StartupOptions::crash_prompt_answer`], `dialogs::yes_no`) |
//! | `_STARTUP` Temp seeds (`Population`, `Docklands`, `Research` + `modgraphics` merges) | 42964–42985 | `seed_temp_standard_data` → `modtool_features::docklands::DocklandsController::restore_docklands` / `restore_traders` / `restore_triggers` (69915–69927 / 69889–69896 / 69897–69908) + `modtool_features::research::restore_research` (69928–69942), recorded in [`StartupOutcome::seeds_copied`] |
//! | `_STARTUP` full-cache labels + `res\cache\*.*` seed | 42990–43024 | [`PHASE_CLEANING_UP`] / [`PHASE_CREATING_CACHE`] phases ([`StartupPhaseKind::CleaningUp`] / [`StartupPhaseKind::CreatingCache`]), `copy_res_cache_seed` (42995), recorded in [`StartupOutcome::res_cache_files_copied`] |
//! | `CACHEINTACT` intact fast path (`CreateCache -c`, no `CLEANUP`) | 43034–43042 | [`run_startup`] (`CacheMode::CollectionOnly`, no cleanup/build phases) |
//! | `GETUSEDGUIDSFROMCACHE` / `GETUSEDGUIDS` / `ADDUSEDGUID` | 57416–57458 | [`get_used_guids_from_cache`] / [`get_used_guids_from_cache_with`] (`GuidCache` + `load_used_guids` + Docklands texts) → [`StartupOutcome::used_guids`] |
//! | `INSTALLINTRO` / `UNINSTALLINTRO` | 74484–74494 (called 43048–43052) | `run_startup` via `modtool_features::settings::apply_intro_setting` (`settings.intro`, [`StartupOptions::intro_target_dir`]) → [`StartupOutcome::intro_installed`] / [`StartupOutcome::intro_skipped`] |
//! | `INITVALIDASSETS` | 44265–44282 | [`init_valid_assets`] / [`init_valid_assets_from_roots`] → [`ValidAssetsReport`] ([`StartupOutcome::valid_assets`]) |
//! | `CACHEFILES(1)` startup / `CACHEFILES()` exit (`valid.cache`, `history.cache`, `ignore.cache`, seven `res/cache` ID lists, `modProdChains.cache`, `guids.cache` at exit) + `DICTTOFILE` | 61324–61445, 43032, 61317, 43178–43184 | [`cache_files_at_startup`], [`cache_files_at_exit`], [`write_temp_valid_cache`], [`write_temp_history_cache`], [`write_temp_ignore_cache`], [`write_temp_used_guids_cache`], [`CacheFilesReport`] |
//! | `ISPRESSED(12)` / `ISPRESSED(10)` startup key modifiers | 42951–42957, 72267–72272, 20480–20484 | [`StartupHotkeys`], [`StartupHotkeyReport`], seam [`StartupOptions::startup_hotkeys`] |
//! | `LOADGLOBALIMAGES` | 43345–43352 | [`load_global_images`] → [`GlobalImagesReport`] (bitmap file resolution; GDI handles stay with the controls) |
//! | `_STARTUP` session names (`$GSESSIONNAMES`, `res\sessions\names.txt`) | 43066–43071 | [`load_session_names`] → [`StartupOutcome::session_names`] |
//! | `_STARTUP` global mod copies (`0Global`, `0GlobalStart`, `0Chains`, `0Menus`) | 43072–43075 | [`copy_global_mods`] → [`StartupOutcome::global_mods`] |
//! | `_STARTUP` `_lGlobalBuildMenu\org\*.*` restore | 43076 | [`restore_global_build_menu_org`] → [`StartupOutcome::global_build_menu`] |
//!
//! # Sequence implemented by [`run_startup`]
//!
//! 1. Refuse a writable `app_dir` inside the shipped `ModTool_5.5/` tree, then
//!    compute [`plan_startup`].
//! 2. `INILOAD` prologue (55109–55257): create `<app_dir>/new_mods` and
//!    `<app_dir>/new_mods_packages`; load `AssetEditor.ini` (missing file =
//!    defaults: German UI, `C:\Games\Anno 1800`, `1400000000`).
//! 3. F16 `open_ini_load` when `AssetEditor.ini` is missing or `Ctrl` is held
//!    (`!ini_exists || ctrl_held`, 55258). A cancelled dialog (`Closed`/`Exit`)
//!    returns [`StartupOutcome::cancelled`] without opening the splash or
//!    writing the INI. `auto_close_ini_ms`, `initial_setup` and
//!    `ini_load_result` are test/evidence seams; production leaves them empty.
//! 4. Title splash (F05): `bigback4.bmp` when `source_xml/assets.xml` is
//!    missing, `bigback3.bmp` otherwise (55390–55395). Kept open until the
//!    last phase completes and closed on every exit path (including errors).
//! 5. `RDAEXTRACTFILE` (43862–43923) when `source_xml/assets.xml` is missing:
//!    `extract_rda_sources` resolves the live winners with
//!    `modtool_formats::game::discover_latest`, filters them with
//!    [`rda_filter_matches`] + [`rda_extract_filter`], writes them below
//!    `<app_dir>/modgraphics/` (read with `RdaArchive::open` +
//!    `RdaReader::read_entry`, one reader per archive), moves the `.xml` files
//!    from `modgraphics/data/config/export/main/asset/` and
//!    `modgraphics/data/config/gui/` into a freshly recreated
//!    `<app_dir>/source_xml/` (checksum sidecars stay in `modgraphics`, like
//!    the observed run), and runs the in-process `DDSTOPNG` (74838–74874):
//!    `_1.._4.dds` mip siblings are deleted, every remaining `data/ui/**/*.dds`
//!    is decoded with `modtool_formats::dds::decode_dds_png` to `.png`
//!    (`*_0.png` renamed to `*.png`) and the `.dds` source is removed. The F38
//!    overlay is driven live: `"Templates, properties, assets..."` /
//!    `"Extracting from dataNN.rda"`, `"Models and icons..."` /
//!    `"Extracting from RDAs... (done/total)"` per archive step, `"Moving
//!    files..."` (25/50/75/100 %), and `"Creating Icons..."` / `"Sorting
//!    files..."` + `"Converting icons to PNG..."` when UI textures exist.
//!    When the game folder has no `maindata/data0.rda`, startup stops with
//!    `needs_extraction: true`, `extraction_attempted: false` and an explicit
//!    warning; a corrupt archive propagates as an `Err`.
//! 6. `MAKEASSETS` when `EditorFiles/_tAll/_done` is missing (42944):
//!    F38 overlay with `"Extracting XML data..."` / `"Reading assets.xml..."`
//!    then the exact observed `MAKEASSETS` phase labels; the in-process
//!    `AssetSplit -m -f` port (`run_legacy_split`: extract → template/property
//!    merge → `-f` base-asset inheritances → format) writes `EditorFiles/_tAll`
//!    and the sibling folders, then `_tAll/_done` (`"done\r\n"`, 6 bytes like
//!    the observed file). It consumes `source_xml/` directly instead of
//!    letting AssetSplit re-extract the boot XMLs from the game folder.
//! 7. `_STARTUP` key modifiers (42951–42957): `ISPRESSED(12)` is
//!    `GetAsyncKeyState(0x12)` = `VK_MENU`/Alt → `FileDelete(Temp\*.quick)`;
//!    `ISPRESSED(10)` is `GetAsyncKeyState(0x10)` = `VK_SHIFT` →
//!    `DirRemove(Temp, 1)` + `DirCreate(Temp)` (forces a full cache rebuild).
//!    Non-headless runs poll `GetAsyncKeyState` at this point; headless runs
//!    poll nothing and use [`StartupOptions::startup_hotkeys`] when supplied
//!    ([`StartupOutcome::hotkeys`]). Shift's purge removes a stale
//!    `Temp/app_running` before the crash check, like the source order.
//! 8. Crash recovery (42958–42963): when `Temp/app_running` exists the
//!    `YESNO("", GUI_TRANSLATE("ModTool has crashed... Purging cache now."))`
//!    prompt is shown through `dialogs::yes_no` unless the
//!    [`StartupOptions::crash_prompt_answer`] seam answers it; YES purges and
//!    recreates `<app_dir>/Temp` and forces a full cache rebuild
//!    ([`StartupOutcome::crash_purged`]). A `headless` run shows no window: the
//!    seam is honored, otherwise the answer defaults to No with an explicit
//!    warning. Then the standard `Temp` seeds run only for missing directories
//!    (42964–42985): `Population` (`EditorFiles\Population`), `Docklands`
//!    (`RESTOREDOCKLANDS` + `RESTORETRADERS(-1)` + `RESTORETRIGGERS(-1)` via
//!    `DocklandsController`) and `Research` (`RESTORERESEARCH` file copies via
//!    `research::restore_research`, then
//!    `Temp\Docklands\data\modgraphics` → `modgraphics\data\modgraphics` and
//!    `Temp\Research\data\modgraphics` → `modgraphics`). Seed source: explicit
//!    [`StartupOptions::seed_source_dir`] seam, else `<app_dir>/EditorFiles`
//!    when it carries seed sources, else the read-only shipped
//!    `modtool_dir/EditorFiles`; missing sources leave the created directory
//!    empty and produce honest warnings ([`StartupOutcome::seeds_copied`]).
//!    `Temp/app_running` is written afterwards (42987–42989, 16 bytes
//!    `"app is running\r\n"`).
//! 9. Cache step (42990–43042):
//!    * Caches not intact (`!cache_intact`, or `_tAll` was rebuilt, or a
//!      hotkey/crash purge emptied `Temp`): F12 wait splash `wait2` + F39 8 px
//!      bar; `"Cleaning up..."` (42993) → `CLEANUP()` via
//!      `quicksave::cleanup_editor_files(&app_dir, "")` (42994, recorded in
//!      [`StartupOutcome::cleanup_report`]) → `res\cache\*.*` copied into `Temp`
//!      (42995, recorded in [`StartupOutcome::res_cache_files_copied`]) →
//!      `"Creating cache..."` (42996); `CacheBuilder::build_full()` +
//!      `CacheBuild::write()` write the eleven `Temp/*.cache` files,
//!      `bin/collection.xml`, the global build-menu file and mod outputs. The
//!      backend's in-memory `BuildLog::status` updates (`Reading text
//!      objects...` / `Creating collection...` with `done/total`, the
//!      `cc.txt` protocol) are replayed to the wait splash labels and the F39
//!      bar, followed by `"Getting ready..."` (44503).
//!    * Caches intact: `CreateCache.exe -c` fast path → `CacheMode::CollectionOnly`
//!      refreshes `bin/collection.xml` and the build menu only (no cache file
//!      is rewritten, no `CLEANUP`, no cache phases).
//! 10. `CACHEFILES(1)` (43032, `$QUIET = 1`) via [`cache_files_at_startup`]:
//!     writes the `Temp` cache files not owned by `CacheBuilder`
//!     (`valid.cache` empty because `INITVALIDASSETS` runs later at 43054;
//!     `history.cache`, `ignore.cache`, `freeAreaTypes.cache`, the six
//!     `*_ids.cache` lists and `modProdChains.cache`), recorded in
//!     [`StartupOutcome::startup_cache_files`]. Then `GETUSEDGUIDSFROMCACHE`
//!     (43044): merge `<app_dir>/Temp/guids.cache` (written by the cache step),
//!     the 19 `GETUSEDGUIDS` reservations and the
//!     `Temp/Docklands/data/config/gui/texts_<ui>.xml` GUIDs into
//!     [`StartupOutcome::used_guids`] (fallback to the seeded list when the
//!     cache is missing or empty, like `GETUSEDGUIDS(0)`).
//! 11. `INSTALLINTRO`/`UNINSTALLINTRO` (43048–43052): target is
//!     [`StartupOptions::intro_target_dir`] when set (sandbox/tests), else the
//!     resolved configured game folder (`game_dir`, with an existing `mods`
//!     folder). `settings.intro` selects install (copy `res/ModToolLogo` from
//!     the sandbox, else the read-only shipped `res`) or uninstall; a refused
//!     or failed step reports `intro_skipped` + a warning.
//! 12. `INITVALIDASSETS` (43054): [`init_valid_assets_from_roots`] builds the
//!     `$ODICTVALIDASSETS` dictionary (`GUID -> TEXTFORID`) from the sandbox
//!     plus read-only shipped `EditorFiles\**\xml.list` and
//!     `EditorFiles\_tAll\*_MOD].xml`.
//! 13. `INISAVE` (43058), `welcome_due` re-read (43059–43064).
//! 14. `LOADGLOBALIMAGES` (43065), `$GSESSIONNAMES` (43066–43071), global
//!     mod-folder copies (43072–43075) and the `_lGlobalBuildMenu\org` restore
//!     (43076). Title splash closed, all guards ensure no startup window
//!     survives the return.
//!
//! On exit (not part of `run_startup`), `app.rs` must call
//! [`cache_files_at_exit`] when `ExitPlan::write_caches` (`$G_USECACHE = "1"`)
//! is true, mirroring `EXITAPP` 61316 INISAVE → 61317 `CACHEFILES()` → 61318
//! delete `Temp/app_running` (see the `CACHEFILES` section below).
//!
//! # `INITVALIDASSETS` and QuickLoad / global finder
//!
//! `INITVALIDASSETS` fills `$ODICTVALIDASSETS` with every GUID listed in a
//! recursive `EditorFiles\**\xml.list` (`FILERECURSETOARRAY` 74832–74836,
//! line `String(Int(line))`) plus every `EditorFiles\_tAll\*_MOD].xml`
//! filename GUID (`__FILELISTTOARRAY` 44669–44679), each mapped to
//! `TEXTFORID(guid)` (44854–44868), de-duplicated in first-seen order.
//! [`init_valid_assets_from_roots`] is the pure port: the sandbox
//! `<app_dir>/EditorFiles` is scanned first and the read-only shipped
//! `EditorFiles` fills in the standard lists the sandbox does not carry (the
//! port's `MAKEASSETS` only rebuilds `_tAll`/sibling folders). The result is
//! exposed as [`ValidAssetsReport`] on [`StartupOutcome::valid_assets`]; the
//! in-memory consumer is `finder_ui::FinderCatalog` (`FINDASSET` 70669–70710
//! over the dictionary, `GLOBALFINDER` 71287–71504, `MODGETTEMPLATE`
//! 66930–66939) and the `QuickLoad` filter lists read the same `xml.list`
//! folders (`picker_support::list_cache_entries_in`). `CACHEFILES`'s
//! `Temp/valid.cache` (`61349–61354`, `GUID->Name` lines) is written by
//! [`write_temp_valid_cache`]: the startup `CACHEFILES(1)` at 43032 creates it
//! empty (0 bytes, because `INITVALIDASSETS` runs later at 43054; observed in
//! `restart/r02-sideeffects-after-startup-diff.tsv`), and
//! [`cache_files_at_exit`] writes the populated dictionary at `EXITAPP` 61317
//! (observed exit 0 → 205827 bytes).
//!
//! # `CACHEFILES` outputs (startup 43032, exit 61317)
//!
//! `CACHEFILES($QUIET = 0)` (61324–61445) writes up to nineteen files under
//! `@ScriptDir\Temp`. The port splits them by owner:
//!
//! | Files | Written by |
//! |---|---|
//! | `texts_<CapitalizedLang>.cache`, `texts_original.cache`, `regions.cache`, `skins.cache`, `icons.cache`, `guids.cache`, `inputs.cache`, `outputs.cache`, `rarity.cache`, `models.cache`, `modelsCFG.cache` (eleven) | `modtool-anno::cache::CacheBuilder::write` (`CreateCache.exe` `saveCache`); **not** duplicated by the startup helper |
//! | `valid.cache`, `history.cache`, `ignore.cache`, `freeAreaTypes.cache`, `product_ids.cache`, `farm_ids.cache`, `factory_ids.cache`, `item_ids.cache`, `ship_ids.cache`, `public_ids.cache`, `modProdChains.cache` (eleven) | [`cache_files_at_startup`] (`CACHEFILES(1)`, 43032, quiet) and [`cache_files_at_exit`] (`CACHEFILES()`, 61317) |
//! | `guids.cache` at exit | [`cache_files_at_exit`] rewrites it from `Temp/guids.cache` + reserved `GETUSEDGUIDS` + Docklands texts via [`get_used_guids_from_cache_with`] (`$G_USEDGUIDS`, 61401–61405) |
//!
//! Startup details (`cache_files_at_startup`):
//! * `valid.cache` is created/truncated to 0 bytes: `$ODICTVALIDASSETS` is
//!   still uninitialized at 43032 (`INITVALIDASSETS` is 43054).
//! * `history.cache` is reloaded from `Temp/history.cache` (the
//!   `CREATEDICTIONARIES` 44441–44447 step) and re-serialized as
//!   `$G_HISTORY_CURRENT` + 640 slots: a fresh file is `"0\r\n"` + 640 blank
//!   lines = 1283 bytes like the observed startup file.
//! * `ignore.cache` is reloaded from `Temp/ignore.cache` (44432–44439) and
//!   re-serialized CRLF (fresh: 0 bytes); `modProdChains.cache` is reloaded
//!   from `Temp/modProdChains.cache` (44504–44515) as `KEY->VALUE` lines
//!   (fresh: 0 bytes).
//! * `freeAreaTypes.cache` keeps/re-serializes the `Temp` copy (or the
//!   `res/cache/freeAreaTypes.cache` fallback); the six `*_ids.cache` lists
//!   come from `<app_dir>/res/cache` (source 44479–44484) with the read-only
//!   shipped `res/cache` fallback (observed Temp sizes 64/1985/58/46/637/113/
//!   76 bytes match the bundled files).
//! * `guids.cache` is **preserved** (not blanked like the legacy 43032 call
//!   with its uninitialized `$G_USEDGUIDS`), so `GETUSEDGUIDSFROMCACHE` at
//!   43044 consumes `CacheBuilder`'s cache; the exit helper rewrites it.
//! * All eleven `CacheBuilder` files above are left untouched and listed in
//!   [`CacheFilesReport::preserved_cachebuilder_files`].
//!
//! Exit details (`cache_files_at_exit`, for `app.rs` `EXITAPP` 61317):
//! * Gate on `ExitPlan::write_caches` (`$G_USECACHE = "1"`), after
//!   `prepare_exit` saved the INI:
//!   ```ignore
//!   if plan.write_caches {
//!       let report = crate::startup::cache_files_at_exit(app_dir, resources);
//!       for warning in &report.warnings {
//!           eprintln!("warning: {warning}");
//!       }
//!   }
//!   ```
//! * `valid.cache` is rebuilt from the current `EditorFiles` state
//!   (`init_valid_assets_from_sandbox_and_shipped` with
//!   `source_xml/texts_<game-language>.xml`); `guids.cache` is rewritten from
//!   `Temp/guids.cache` + the 19 reserved IDs + Docklands texts;
//!   `history.cache`/`ignore.cache`/`modProdChains.cache` are re-serialized
//!   from their current `Temp` contents (live editor history is owned by
//!   `history_ui`; callers with a live [`History`] can refresh it with
//!   [`write_temp_history_cache`]); the seven ID caches are rewritten.
//! * The other ten `CacheBuilder` files are not rewritten: the original
//!   re-serialized the same in-memory dictionaries at exit (sizes unchanged
//!   in `restart/r04-exit-sideeffects-diff.tsv`); the port has no separate
//!   `CREATELANGUAGE`/`CREATEDICTIONARIES` dictionary layer.
//! * The `$QUIET = 0` `SHOWINFOMSG("", "Writing cache...")` overlay is GUI
//!   state and not shown by the helper.
//! * `CACHEFILES` also terminates a running `ModelView.exe` helper
//!   (61325–61329; the port spawns no helper processes) and refreshes the
//!   in-memory `$G_MODSACTIVE`/`$G_MODSMODTOOL` folder-name arrays from
//!   `<game>\mods` and `new_mods` (61430–61442). Those arrays have no file
//!   output; editor mod lists are owned by the editors/mod manager.
//!
//! # Exact phase labels (observed + AutoIt)
//!
//! `_research/original-run/startup-progress.log` observed, in order:
//!
//! 1. `Merging templates and properties...`
//! 2. `Completing inheritances...` with detail `117422 [Old Nate].xml`
//! 3. `Formatting XML data...`
//! 4. `Reading text objects...` with `47800/58682`
//! 5. `Creating collection...` with `11426/11426`
//! 6. `Getting ready...`
//!
//! The full-cache branch additionally sets the wait splash / F39 bar texts
//! `"Cleaning up..."` (42993) and `"Creating cache..."` (42996) before
//! `CreateCache.exe`; the restart timeline observed `"Säubere Datenbank..."`
//! (`Cleaning up...`) right before `CreateCache.exe` started (16:51:52) and
//! `"Erzeuge Cache..."` (`Creating cache...`) passed too quickly to capture.
//! On the full-cache path the recorded order is therefore `Cleaning up...` →
//! `Creating cache...` → `Reading text objects...` → ... → `Getting ready...`.
//! Because the standard `Temp` seeds exist before `CreateCache` runs, the
//! backend's `addExternalMods(Temp)` scans `Temp/Docklands`, `Temp/Population`
//! and `Temp/Research` as external mod folders and reports their folder names
//! (`ModTool: ` / `Docklands`, `Population`, `Research`) between `Reading text
//! objects...` and `Creating collection...`; the original run showed the same
//! status with `Population` translated by `GT` to `Einwohner` (16:51:59). The
//! intact-cache fast path (43034–43042) does not call `CLEANUP` and records no
//! cache phases.
//!
//! `MAKEASSETS` 43812–43857 also defines `Extracting XML data...` /
//! `Reading assets.xml...` as the first phase (it ran before the monitor
//! started). The exported strings are [`PHASE_EXTRACT_XML`],
//! [`PHASE_FORMAT_XML`], [`PHASE_MERGE_TEMPLATES`],
//! [`PHASE_COMPLETE_INHERITANCES`], [`PHASE_CLEANING_UP`],
//! [`PHASE_CREATING_CACHE`], [`PHASE_READ_TEXTS`], [`PHASE_CREATE_COLLECTION`]
//! and [`PHASE_GETTING_READY`]; every update is recorded in
//! [`StartupOutcome::progress_phases`] and forwarded to
//! `StartupOptions::progress_hook`.
//!
//! `05-startup-waitsplash-controls.txt` shows the F38 overlay during RDA
//! extraction with `Models and icons...` / `Extracting from RDAs... (11/33)`;
//! `RDAEXTRACTFILE` defines `Templates, properties, assets...` and
//! `Moving files...` as its other labels ([`PHASE_RDA_EXTRACT`],
//! [`PHASE_RDA_MODELS`], [`PHASE_RDA_MOVING`]).
//!
//! # Honest gaps / deviations (nothing below is faked)
//!
//! 1. **RDA extraction deviations (in-process port of `RDAEXTRACTFILE`).**
//!    `extract_rda_sources` uses `discover_latest` (the full 38-archive load
//!    order including the four language archives, later wins, tombstones
//!    honored) instead of `RDAExtract.exe`'s descending `data0..dataN`
//!    "extract only if the file does not exist yet" loop. For the `data*.rda`
//!    stack both select the last archive containing a path; `discover_latest`
//!    additionally applies language-archive overrides. Progress counts archive
//!    steps actually scanned (`data*.rda` plus any language archive with a
//!    selected winner) so `(n/m)` reflects real work; the legacy `watch.rda`
//!    side channel and temporary `bin/RDA_unpacked` folder are not created.
//!    `DDSTOPNG` converts with the in-process `modtool_formats::dds` decoder
//!    (mip 0) instead of `texconv.exe`; a file that fails to decode is left in
//!    place and reported in `RdaExtractionReport::dds_warnings`. Re-running
//!    extraction overwrites `modgraphics` entries with the current winners
//!    (legacy `RDAFile.Extract` skipped files that already existed). The
//!    original AssetSplit invocation passed the game folder as source and
//!    therefore re-extracted the boot XMLs a second time; this port feeds the
//!    `source_xml/` produced by the first extraction directly to
//!    `run_legacy_split`.
//! 2. **Synchronous backend callbacks.** `run_legacy_split` and
//!    `CacheBuilder::build` have no progress callback. The overlay is opened
//!    with the first phase, the backend runs synchronously, and the remaining
//!    `MAKEASSETS` stages / `BuildLog::status` updates are replayed in order
//!    afterwards. The recorded phases, labels, counts and order are exact;
//!    live per-asset `fixer.txt` ticks (`117422 [Old Nate].xml`) and live
//!    `cc.txt` ticks are not streamed while the work runs. The RDA extraction
//!    phases, in contrast, are emitted live from the archive loop, file moves
//!    and icon conversion.
//! 3. **Language for AssetSplit / CreateCache.** The original passed
//!    `$G_LANG_NAMES[$G_LANG]` (UI language, capitalised). The port passes the
//!    lower-case effective *game* language (`settings.effective_game_language`,
//!    e.g. `english`) as the builder input, which matches
//!    `source_xml/texts_<lang>.xml` on case-sensitive APIs and is identical to
//!    the UI language after F16. `CacheBuilder::write` maps that input through
//!    `editor_cache_file_names` to the original `$G_LANG_NAMES` spelling, so
//!    the output files are `Temp/texts_English.cache` / `Temp/texts_German.cache`
//!    etc. exactly like the observed original run.
//! 4. **Read-only input overlay.** If the writable `app_dir` has no
//!    `res/templateGroups.xml` + `res/unsupported.guid`, the cache layout
//!    reads those (and a missing `res/used_templates.txt` / `bin/include_texts.txt`)
//!    from the shipped read-only `ModTool_5.5/ModTool` tree via [`Resources`].
//!    Only `<app_dir>` is ever written.
//! 5. **Game-directory writes / startup tail.** `_STARTUP` 42939–42942
//!    creates `<game>/mods`; the port only warns `"Mod folder not found..."`
//!    when it is absent. `GETUSEDGUIDSFROMCACHE` (43044),
//!    `INSTALLINTRO`/`UNINSTALLINTRO` (74484–74494, called 43048–43052),
//!    `INITVALIDASSETS` (43054), `LOADGLOBALIMAGES` bitmap resolution (43065;
//!    the GDI `HBITMAP` handles stay with the controls that display them),
//!    session names (43066–43071), the global mod-folder copies
//!    (43072–43075) and the `_lGlobalBuildMenu\org` restore (43076) are
//!    implemented above. Deviations: the intro step writes below the
//!    configured `game_dir` (`$GGANNOPATH`) or the explicit
//!    [`StartupOptions::intro_target_dir`] override (tests use a temporary
//!    game folder; the shipped `ModTool_5.5/` tree is always refused), only
//!    when `<game_dir>/mods` already exists in the default mode, and its
//!    source falls back to the read-only shipped `res/ModToolLogo` when the
//!    sandbox `res/ModToolLogo` is absent. `GETUSEDGUIDSFROMCACHE`
//!    keeps the 19 reserved GETUSEDGUIDS IDs and Docklands texts GUIDs even
//!    on a cache hit (`modtool_features::guid::load_used_guids` fixed the
//!    legacy full-list replacement). Global mod copies record absent source
//!    folders in [`GlobalModsReport::missing`] instead of warning (AutoIt's
//!    ignored `DirCopy` returns; fresh game folders have none of them).
//!    `_STARTUP` hotkeys (42951–42957) are implemented as
//!    [`StartupHotkeys`]/[`StartupHotkeyReport`]; `CACHEFILES(1)` (43032) and
//!    `CACHEFILES()` (61317) are implemented as [`cache_files_at_startup`] /
//!    [`cache_files_at_exit`] (see the `CACHEFILES` section above).
//!    Remaining `_STARTUP` tail gaps: `UNDERSCOREMODS`/`RELEASEUNUSEDGUIDS`/
//!    `CREATETEMPMENU` (43077–43079; F44 maintenance agent) and `Welcome`
//!    handling (the caller shows `#welcome`). The `app.rs` `EXITAPP` hook
//!    does not call [`cache_files_at_exit`] yet (`StartupExitGuard` only runs
//!    `finish_startup_session`/`prepare_exit`); the call is documented in the
//!    `CACHEFILES` section for the app.rs owner. Runtime dictionary additions
//!    that the original kept only in memory (`$ODICTPRODCHAINS`/`$ODICTICONS`
//!    updates from mod loading, `ADDUSEDGUID` from editors, live
//!    `$G_HISTORY`/`$G_IGNORE_ARR`) are not centrally tracked by the exit
//!    helper: it re-serializes the current `Temp` caches (and rebuilds
//!    `valid.cache`/`guids.cache` from `EditorFiles`/`Temp/guids.cache`), and
//!    [`write_temp_history_cache`] is available for callers holding live
//!    [`History`]. `CacheBuilder`-owned caches (texts/icons/inputs/outputs/
//!    regions/rarity/models/skins) are not re-emitted from memory at exit;
//!    the original rewrote identical content (observed exit sizes unchanged).
//! 6. **Temp seeds (`Population`/`Docklands`/`Research`, 42964–42985).** The
//!    port calls the existing backends (`DocklandsController::restore_docklands`
//!    / `restore_traders` / `restore_triggers` and
//!    `research::restore_research(force = false)`), selecting the source with
//!    `settings.docklands_bonus` / `settings.research_bonus` (`$G_BONUS_MOD_*`)
//!    from an `EditorFiles`-shaped root (`$G_APPDIR`, 38900). Silent AutoIt
//!    copy failures (`DirCopy`/`FileCopy` return values were ignored) become
//!    [`StartupOutcome::warnings`]. Like the source, each seed directory is
//!    created before copying, so a missing source leaves an empty seed
//!    directory that later runs treat as already present. The trigger
//!    `UPDATETRIGGERLIST` rescan through the backend also parses the copied
//!    trigger definitions and reports parse warnings (the original only listed
//!    file names). `RESTOREDOCKLANDS`'s trigger control state
//!    (`$ITRIGGER*` controls) is UI state and not persisted by startup.
//! 7. **Crash recovery prompt (42958–42963).** `YESNO("", GUI_TRANSLATE(
//!    "ModTool has crashed... Purging cache now."))` is shown through
//!    `dialogs::yes_no` (`mode = 1`) unless the
//!    [`StartupOptions::crash_prompt_answer`] seam answers it. `headless` runs
//!    never open a window (seam honored, otherwise default No + warning), so
//!    the headless test suite does not exercise the interactive modal. YES
//!    purges only the guarded writable sandbox's `<app_dir>/Temp` (a
//!    link/reparse `Temp` is refused with a warning) and forces a full cache
//!    rebuild even when `plan.cache_intact` was computed before the purge.
//! 8. **Full-cache `CLEANUP` / `res\cache` seed (42993–42996).** Like the
//!    synchronous cache build, `Cleaning up...` / `CLEANUP()` / the
//!    `res\cache\*.*` copy / `Creating cache...` run synchronously while the
//!    wait splash and F39 bar already exist, and their labels are recorded in
//!    order. `res\cache` is read from `<app_dir>/res/cache` when present, else
//!    from the read-only shipped `res/cache` (the original always read
//!    `@ScriptDir\res\cache`); the destination is always `<app_dir>/Temp`.
//!    `CLEANUP`'s exact `_FILEDELETE` filter semantics and link/refusal rules
//!    are documented in `quicksave::cleanup_editor_files`.
//! 9. **First-run welcome page.** `no_welcome` is written by `SHOWFIRSTRUN`
//!    when an editor opens (`if $G_FIRST_RUN`, e.g. 71505). Startup reports
//!    [`StartupOutcome::welcome_due`]; the caller shows the `#welcome` help
//!    page (e.g. `settings_ui::welcome_if_due` + `html_ui`).
//! 10. **Cache-intact path on an empty/absent `_tAll`.** If the caches are
//!     intact but `EditorFiles/_tAll` is missing, the collection-only refresh
//!     is skipped with a warning instead of failing startup.
//! 11. **Legacy defect fixed:** rebuilding `EditorFiles/_tAll`, re-extracting
//!     `source_xml/` or purging `Temp` after crash recovery forces a full
//!     cache rebuild (`!plan.cache_intact || extraction_ran || assets_built ||
//!     crash_purged`); the original `CACHEINTACT` only looked at `no_welcome` +
//!     five `Temp` cache files and could take the `-c` fast path over stale
//!     caches after `MAKEASSETS`/`RDAEXTRACTFILE` (the purge is evaluated
//!     before `CACHEINTACT` in the source, so that part matches the source).
//! 12. **RDA filter negation fixed:** the legacy `ExtractToRoot` test
//!     `FileName.Contains("!term")` tested the `!` itself; [`rda_filter_matches`]
//!     treats `!term` as "path must not contain `term`".

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::cache::{
    CacheBuilder, CacheLayout, CacheMode, CacheOptions, DiagnosticLevel, StatusUpdate,
    editor_cache_file_names,
};
use modtool_anno::legacy_split::{
    LegacySplitOptions, LegacySplitSummary, LocalSource, ModToolTargets, OverwritePolicy,
    TemplateList, run_legacy_split,
};
use modtool_core::asset_xml::Document;
use modtool_core::path::SafeRelativePath;
use modtool_features::docklands::{DocklandsConfig, DocklandsController};
use modtool_features::export::sorter_prefix;
use modtool_features::guid::{CACHE_FILE_NAME, GuidCache, UsedGuidsSource, load_used_guids};
use modtool_features::history::History;
use modtool_features::research::{ResearchLayout, restore_research};
use modtool_features::settings::{
    APP_VERSION, AppPaths, DEFAULT_BASE_GUID, FirstRunSetup, INTRO_MOD_NAME, Settings,
    TextureQuality, app_running_marker_present, apply_intro_setting, first_run_due_with_version,
    mark_app_running,
};
use modtool_features::translation::{GameLanguage, Language};
use modtool_formats::dds::decode_dds_png;
use modtool_formats::game::{archive_load_order, archive_rank, discover_latest};
use modtool_formats::rda::RdaArchive;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;

use crate::app::LaunchOptions;
use crate::dialogs::{YesNoOptions, yes_no};
use crate::form::{Lang, translate};
use crate::infomsg_ui::{ProgressKind, ProgressOptions, ProgressOverlay};
use crate::overlay_ui::{
    TITLE_DEFAULT_BACKGROUND, TITLE_EXTRACT_BACKGROUND, TitlesSplash, WaitSplash, WaitSplashKind,
    WaitSplashOptions,
};
use crate::quicksave::{
    CleanupReport, QuickSaveWorkspace, cleanup_editor_files, clear_quick_files,
};
use crate::resources::Resources;
use crate::settings_ui::{
    IniLoadOptions, IniLoadOutcome, IniLoadResult, open_ini_load, settings_app_root,
};
use crate::texts::GameTexts;

pub use modtool_features::settings::{IntroAction, IntroOutcome};
pub use modtool_features::worldmap::DEFAULT_SESSION_NAME;

// ---------------------------------------------------------------------------
// Constants: exact AutoIt / observed phase labels and cache file names
// ---------------------------------------------------------------------------

/// `RDAEXTRACTFILE` 43877: `$TEXT1` of the RDA extraction overlay.
pub const PHASE_RDA_EXTRACT: &str = "Templates, properties, assets...";
/// `RDAEXTRACTFILE` 43879: `$TEXT3` — `"Models and icons..."`.
pub const PHASE_RDA_MODELS: &str = "Models and icons...";
/// `RDAEXTRACTFILE` 43911: `"Moving files..."` after extraction.
pub const PHASE_RDA_MOVING: &str = "Moving files...";
/// `DDSTOPNG` 74842/74855: `"Creating Icons..."` with `"Sorting files..."` /
/// `"Converting icons to PNG..."`.
pub const PHASE_CREATING_ICONS: &str = "Creating Icons...";
/// `DDSTOPNG` 74842 (`_1.._4.dds` mip cleanup).
pub const PHASE_SORTING_FILES: &str = "Sorting files...";
/// `DDSTOPNG` 74855 (DDS → PNG conversion).
pub const PHASE_CONVERTING_ICONS: &str = "Converting icons to PNG...";
/// `MAKEASSETS` 43812: first F38 phase (`fixer.txt` `"Extracting..."`).
pub const PHASE_EXTRACT_XML: &str = "Extracting XML data...";
/// `MAKEASSETS` 43813: `fixer.txt` `"Formatting..."` phase (observed 3rd).
pub const PHASE_FORMAT_XML: &str = "Formatting XML data...";
/// `MAKEASSETS` 43814: `fixer.txt` `"Merging..."` phase (observed 1st).
pub const PHASE_MERGE_TEMPLATES: &str = "Merging templates and properties...";
/// `MAKEASSETS` 43815: `fixer.txt` `.xml` detail phase (observed 2nd).
pub const PHASE_COMPLETE_INHERITANCES: &str = "Completing inheritances...";
/// `CreateCache.exe` `statusOut` (observed `47800/58682` on the wait splash).
pub const PHASE_READ_TEXTS: &str = "Reading text objects...";
/// `CreateCache.exe` `statusOut` (observed `11426/11426`).
pub const PHASE_CREATE_COLLECTION: &str = "Creating collection...";
/// `CREATEDICTIONARIES` 44503 (observed last status before the main window).
pub const PHASE_GETTING_READY: &str = "Getting ready...";
/// `_STARTUP` 42993: full-cache branch status on the wait splash.
pub const PHASE_CLEANING_UP: &str = "Cleaning up...";
/// `_STARTUP` 42996: `"Creating cache..."` before `CreateCache.exe` starts.
pub const PHASE_CREATING_CACHE: &str = "Creating cache...";
/// `_STARTUP` 42959: `YESNO` text of the crash-recovery prompt.
pub const CRASH_PROMPT_TEXT: &str = "ModTool has crashed... Purging cache now.";
/// `_STARTUP` 42964–42968: `Temp\Population` seed name.
pub const SEED_POPULATION: &str = "Population";
/// `_STARTUP` 42969–42975: `Temp\Docklands` seed name.
pub const SEED_DOCKLANDS: &str = "Docklands";
/// `_STARTUP` 42976–42985: `Temp\Research` seed name.
pub const SEED_RESEARCH: &str = "Research";

/// `EditorFiles` subdirectories that carry seed sources, used to decide
/// whether `<app_dir>/EditorFiles` can serve as the seed source root.
const SEED_SOURCE_DIRS: [&str; 6] = [
    "Population",
    "TradeContractFeature",
    "Godlike",
    "GodlikeBonus",
    "ProgressBalancing",
    "ResearchFeature",
];

/// `INILOAD` 55390: the splash background while `source_xml\assets.xml` is missing.
pub const SPLASH_EXTRACT_BACKGROUND: &str = TITLE_EXTRACT_BACKGROUND;
/// `INILOAD` 55394: the default splash background.
pub const SPLASH_DEFAULT_BACKGROUND: &str = TITLE_DEFAULT_BACKGROUND;

/// `CACHEINTACT` 43325: the five `Temp` cache files whose absence forces a full
/// cache build, in source order.
pub const CACHE_INTACT_FILES: [&str; 5] = [
    "guids.cache",
    "icons.cache",
    "inputs.cache",
    "regions.cache",
    "outputs.cache",
];

/// Marker written by `MAKEASSETS` 43860 (`EditorFiles\_tAll\_done`).
pub const T_ALL_DONE_MARKER: &str = "_done";
/// `FileWriteLine(..., "done")` → 6 bytes on Windows, matching the observed file.
pub const T_ALL_DONE_CONTENT: &[u8] = b"done\r\n";

/// `RDAEXTRACTFILE` 43888–43899: the RDA filter terms for the boot XML files,
/// before the texture-quality-dependent model/icon terms are appended.
pub const RDA_BOOT_FILTER: &str = concat!(
    "data/config/gui/texts;",
    "data/config/export/main/asset/assets.xml;",
    "data/config/export/main/asset/templates.xml;",
    "data/config/export/main/asset/properties.xml;",
);

/// `GETUSEDGUIDSFROMCACHE` 57418: `$APPTEMP & "guids.cache"` file name.
pub const USED_GUIDS_CACHE_FILE: &str = CACHE_FILE_NAME;
/// `CACHEFILES` 61349–61354: `Temp\valid.cache` (`$ODICTVALIDASSETS`
/// `GUID->TEXTFORID(GUID)` lines).
pub const VALID_CACHE_FILE: &str = "valid.cache";
/// `CACHEFILES` 61355–61360: `Temp\history.cache` (`$G_HISTORY_CURRENT` +
/// `$G_HISTORY_MAX` = 640 slots).
pub const HISTORY_CACHE_FILE: &str = "history.cache";
/// `CACHEFILES` 61361–61365: `Temp\ignore.cache` (`$G_IGNORE_ARR[1..]`).
pub const IGNORE_CACHE_FILE: &str = "ignore.cache";
/// `CACHEFILES` 61366–61400: the seven ID / free-area lists written to
/// `Temp` in source order (`$ARRFREEAREATYPES`, product, farm, factory, item,
/// ship, public).
pub const FAMILY_ID_CACHE_FILES: [&str; 7] = [
    "freeAreaTypes.cache",
    "product_ids.cache",
    "farm_ids.cache",
    "factory_ids.cache",
    "item_ids.cache",
    "ship_ids.cache",
    "public_ids.cache",
];
/// `CACHEFILES` 61406: `Temp\modProdChains.cache` (`$ODICTPRODCHAINS`).
pub const MOD_PROD_CHAINS_CACHE_FILE: &str = "modProdChains.cache";
/// `GETUSEDGUIDS` 57449–57458: `Temp\Docklands` texts folder relative to
/// `Temp` (`<Temp>\Docklands\data\config\gui\texts_<lang>.xml`).
pub const DOCKLANDS_TEXTS_RELATIVE: &str = "data/config/gui";
/// `GETUSEDGUIDS` 57429–57448: number of hard-coded reserved GUIDs
/// (`ADDUSEDGUID` calls, `LEGACY_RESERVED_GUIDS`).
pub const RESERVED_USED_GUID_COUNT: usize = 19;
/// `LOADGLOBALIMAGES` 43345–43352: the six `res` bitmaps scaled to 32×32
/// (`$ICO_1_CUSTOM_MENUS`, `$ICO_2_CUSTOM_MENUS`, `$ICO_FLAG0..3`).
pub const GLOBAL_IMAGE_FILES: [&str; 6] = [
    "bt_newmenu_cm.png",
    "bt_newmenu_cp.png",
    "flag_moderate.bmp",
    "flag_colony01.bmp",
    "flag_arctic.bmp",
    "flag_africa.bmp",
];
/// `_STARTUP` 43072–43075: global mod folders copied from `<game>\mods` into
/// `<app_dir>\new_mods` (prefixed with `SORTER()`).
pub const GLOBAL_MOD_COPY_NAMES: [&str; 4] = ["0Global", "0GlobalStart", "0Chains", "0Menus"];
/// `_STARTUP` 43076: `EditorFiles\_lGlobalBuildMenu\org`.
pub const GLOBAL_BUILD_MENU_ORG_DIR: &str = "_lGlobalBuildMenu";

// ---------------------------------------------------------------------------
// Public data types
// ---------------------------------------------------------------------------

/// Options of [`plan_startup`] and [`run_startup`].
///
/// `app_dir` is the writable `@ScriptDir` equivalent (the original writes
/// `AssetEditor.ini`, `Temp`, `EditorFiles`, `source_xml` beside
/// `AssetEditor.exe`). `None` resolves to
/// [`settings_ui::settings_app_root`] (`<workspace>/target/tmp/settings-app`,
/// `MODTOOL_APP_ROOT`, or the temp-dir fallback) — never `ModTool_5.5/`.
pub struct StartupOptions<'a> {
    /// Owner window (used when the explicit `parent` argument of
    /// [`run_startup`] is null).
    pub parent: HWND,
    /// Resource discovery (F16/F05/F12/F38/F39 bitmaps; read-only `res/`
    /// fallback for the cache layout).
    pub resources: &'a Resources,
    /// Writable app root; `None` = [`settings_app_root`].
    pub app_dir: Option<PathBuf>,
    /// UI language hint for the F16 dialog before a language is chosen.
    pub lang: Lang,
    /// `ISPRESSED(11)` (`Ctrl` held, 55258): force the F16 dialog even when
    /// `AssetEditor.ini` exists.
    pub ctrl_held: bool,
    /// Optional game-folder override (default: `gamepath` from
    /// `AssetEditor.ini`, or `C:\Games\Anno 1800`).
    pub game_dir: Option<PathBuf>,
    /// Optional texture-quality override (`$G_TEXTURE_QUALITY`); an F16
    /// `Started` outcome supplies this when `None`.
    pub texture_quality: Option<TextureQuality>,
    /// Test/evidence seam forwarded to [`IniLoadOptions::setup`] (fresh
    /// defaults for F16).
    pub initial_setup: Option<FirstRunSetup>,
    /// Test/evidence seam forwarded to [`IniLoadOptions::auto_close_ms`]:
    /// closes F16 after the given milliseconds (`IniLoadOutcome::Closed`).
    pub auto_close_ini_ms: Option<u64>,
    /// Test/evidence seam for the `_STARTUP` 42951–42957 key modifiers
    /// (`ISPRESSED(12)` = `0x12` `VK_MENU`/Alt, `ISPRESSED(10)` = `0x10`
    /// `VK_SHIFT`): `Some` supplies the key state in every mode. `None` polls
    /// `GetAsyncKeyState` in a non-headless run at the 42951 point and treats
    /// both keys as released in a `headless` run (no real keyboard polling in
    /// tests/offscreen runs).
    pub startup_hotkeys: Option<StartupHotkeys>,
    /// Suppress the F05 title splash (progress overlays stay enabled).
    pub skip_splash: bool,
    /// Test/evidence seam: create no startup windows at all (title splash,
    /// F38, F12, F39); phases and backend steps still run and record.
    pub headless: bool,
    /// Test/evidence seam: use this pre-resolved `INILOAD` result instead of
    /// opening F16 (production leaves this `None`).
    pub ini_load_result: Option<IniLoadResult>,
    /// Test/evidence seam for the crash-recovery `YESNO` (42958–42963):
    /// `Some(true)` = `$ANSYES` (purge and recreate `Temp`), `Some(false)` =
    /// `$ANSNO`/cancel (keep `Temp`). Only consulted when `Temp/app_running`
    /// exists. `None` shows `dialogs::yes_no` in a non-headless run; a
    /// `headless` run shows no window and defaults to No with a warning.
    pub crash_prompt_answer: Option<bool>,
    /// Test/evidence seam: `EditorFiles`-shaped source root for the standard
    /// `Temp` seeds (`Population`, `TradeContractFeature`,
    /// `Godlike`/`GodlikeBonus`, `ProgressBalancing`, `ResearchFeature`).
    /// `None` resolves to `<app_dir>/EditorFiles` when it carries seed sources,
    /// else the read-only shipped `modtool_dir/EditorFiles`.
    pub seed_source_dir: Option<PathBuf>,
    /// Override game root for `INSTALLINTRO`/`UNINSTALLINTRO` (`_STARTUP`
    /// 43048–43052, 74484–74494): tests/sandbox callers point this at a
    /// temporary game folder. `None` (default) uses the resolved configured
    /// `game_dir` (`options.game_dir` or `settings.game_path` from F16 /
    /// `AssetEditor.ini`) and requires `<game_dir>/mods` to exist (the port
    /// never creates folders inside the game directory). `settings.intro`
    /// selects install (copy `res/ModToolLogo` from the sandbox, else the
    /// read-only shipped `res`) or uninstall; only
    /// `<target>/mods/ModToolLogo`, `<target>/mods/_ModToolLogo` and
    /// `<target>/data/ui/video/intro_vid.bik` are touched. A target inside
    /// the read-only shipped `ModTool_5.5/` tree is refused with a warning.
    pub intro_target_dir: Option<PathBuf>,
    /// Observer invoked for every phase update (in addition to
    /// [`StartupOutcome::progress_phases`]).
    pub progress_hook: Option<&'a dyn Fn(&StartupPhase)>,
}

impl<'a> StartupOptions<'a> {
    /// Defaults: English form hint, sandbox app dir, no Ctrl override, splash
    /// and progress overlays enabled, no seams.
    pub fn new(parent: HWND, resources: &'a Resources) -> Self {
        Self {
            parent,
            resources,
            app_dir: None,
            lang: Lang::default(),
            ctrl_held: false,
            game_dir: None,
            texture_quality: None,
            initial_setup: None,
            auto_close_ini_ms: None,
            startup_hotkeys: None,
            skip_splash: false,
            headless: false,
            ini_load_result: None,
            crash_prompt_answer: None,
            seed_source_dir: None,
            intro_target_dir: None,
            progress_hook: None,
        }
    }

    /// Set an explicit writable app root.
    pub fn with_app_dir(mut self, app_dir: impl Into<PathBuf>) -> Self {
        self.app_dir = Some(app_dir.into());
        self
    }

    /// Set the explicit sandbox game root that receives intro-mod writes.
    pub fn with_intro_target_dir(mut self, target: impl Into<PathBuf>) -> Self {
        self.intro_target_dir = Some(target.into());
        self
    }

    /// Resolve the writable app root: explicit `app_dir`, else the shared
    /// sandbox root ([`settings_app_root`]).
    pub fn resolve_app_dir(&self) -> PathBuf {
        self.app_dir
            .clone()
            .unwrap_or_else(|| settings_app_root(self.resources))
    }
}

/// Startup decisions computed by [`plan_startup`] without writing anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupPlan {
    /// Resolved writable app root (`@ScriptDir` equivalent).
    pub app_dir: PathBuf,
    /// `<app_dir>/AssetEditor.ini` exists (55126).
    pub ini_exists: bool,
    /// `no_welcome` is missing or its version differs from [`APP_VERSION`]
    /// (`CACHEINTACT` 43323–43325 and `$G_FIRST_RUN` 43059–43064).
    pub first_run_due: bool,
    /// F16 is due: `!ini_exists || ctrl_held` (`should_show_setup`, 55258).
    pub show_ini_load: bool,
    /// F05 title splash is due (never when `headless`/`skip_splash`).
    pub show_splash: bool,
    /// `bigback4.bmp` while `source_xml/assets.xml` is missing, else
    /// `bigback3.bmp` (55390–55395).
    pub splash_background: &'static str,
    /// `<app_dir>/source_xml/assets.xml` exists (55390).
    pub source_xml_present: bool,
    /// `RDAEXTRACTFILE` is due: `source_xml/assets.xml` is missing.
    pub needs_extraction: bool,
    /// `<game_dir>/maindata/data0.rda` exists (`RDAEXTRACTFILE` 43868–43876).
    pub extraction_available: bool,
    /// `<app_dir>/EditorFiles/_tAll/_done` exists (42944).
    pub t_all_done: bool,
    /// `MAKEASSETS` is due: `!t_all_done` (42944–42948).
    pub needs_asset_build: bool,
    /// Which of [`CACHE_INTACT_FILES`] are missing under `<app_dir>/Temp`.
    pub missing_cache_files: Vec<&'static str>,
    /// `!missing_cache_files.is_empty()`.
    pub caches_missing: bool,
    /// `CACHEINTACT` (43323–43329): `!first_run_due && !caches_missing`.
    pub cache_intact: bool,
    /// Game folder used for extraction availability and mod scanning.
    pub game_dir: PathBuf,
    /// Non-fatal settings load warnings collected while planning.
    pub warnings: Vec<String>,
}

/// Kind of one startup progress phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StartupPhaseKind {
    /// `RDAEXTRACTFILE` (43877–43922): `Templates, properties, assets...`,
    /// `Models and icons...` / `Extracting from RDAs... (n/m)`, `Moving
    /// files...`.
    ExtractRda,
    /// `DDSTOPNG` 74838–74874: `Creating Icons...` / `Sorting files...` and
    /// `Creating Icons...` / `Converting icons to PNG...`.
    DdsToPng,
    /// `MAKEASSETS` 43812: `Extracting XML data...`.
    ExtractXml,
    /// `MAKEASSETS` 43814: `Merging templates and properties...`.
    MergeTemplates,
    /// `MAKEASSETS` 43815: `Completing inheritances...`.
    CompleteInheritances,
    /// `MAKEASSETS` 43813: `Formatting XML data...`.
    FormatXml,
    /// `_STARTUP` 42993: `Cleaning up...` before `CLEANUP()` (42994) and the
    /// `res\cache\*.*` seed copy (42995).
    CleaningUp,
    /// `_STARTUP` 42996: `Creating cache...` before `CreateCache.exe`.
    CreatingCache,
    /// `CreateCache.exe` status (observed; `CREATELANGUAGE` 44247).
    ReadTextObjects,
    /// `CreateCache.exe` status `CreateCollection`.
    CreateCollection,
    /// `CreateCache.exe` status for an external mod folder (`addExternalMods`).
    ModProgress,
    /// `CREATEDICTIONARIES` 44503: `Getting ready...`.
    GettingReady,
}

impl StartupPhaseKind {
    /// Short stable name used by [`startup_report_lines`].
    pub const fn label(self) -> &'static str {
        match self {
            StartupPhaseKind::ExtractRda => "rda-extract",
            StartupPhaseKind::DdsToPng => "dds-to-png",
            StartupPhaseKind::ExtractXml => "extract-xml",
            StartupPhaseKind::MergeTemplates => "merge-templates",
            StartupPhaseKind::CompleteInheritances => "complete-inheritances",
            StartupPhaseKind::FormatXml => "format-xml",
            StartupPhaseKind::CleaningUp => "cleaning-up",
            StartupPhaseKind::CreatingCache => "creating-cache",
            StartupPhaseKind::ReadTextObjects => "read-text-objects",
            StartupPhaseKind::CreateCollection => "create-collection",
            StartupPhaseKind::ModProgress => "mod-progress",
            StartupPhaseKind::GettingReady => "getting-ready",
        }
    }
}

/// One progress update sent to the F38 overlay, the F12 wait splash and/or the
/// F39 bar (and recorded in [`StartupOutcome::progress_phases`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupPhase {
    /// Phase family / source stage.
    pub kind: StartupPhaseKind,
    /// Primary text: F38 `$PROGMAINTEXT` or wait-splash `$ISTATUS`.
    pub main_text: String,
    /// Secondary text: F38 `$PROGSUBTEXT` or wait-splash `$ISTATUS_L`.
    pub sub_text: String,
    /// Wait-splash `$ISTATUS_R` (`done/total`), empty for F38 phases.
    pub right_text: String,
    /// Progress percentage 0..=100 when the backend reported one.
    pub percent: Option<i32>,
}

impl StartupPhase {
    /// Construct a phase record.
    pub fn new(
        kind: StartupPhaseKind,
        main_text: &str,
        sub_text: &str,
        right_text: &str,
        percent: Option<i32>,
    ) -> Self {
        Self {
            kind,
            main_text: main_text.to_owned(),
            sub_text: sub_text.to_owned(),
            right_text: right_text.to_owned(),
            percent,
        }
    }
}

/// Native startup window handles, recorded so tests/evidence can confirm that
/// every window was destroyed before [`run_startup`] returned (`IsWindow == 0`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupWindows {
    /// F05 title splash handle (`TITLESPLASH`, 43308).
    pub title_splash: Option<isize>,
    /// F12 wait splash handle (`SHOWWAITSPLASH("wait2")`, 42991/43035).
    pub wait_splash: Option<isize>,
    /// F38/F39 progress overlays in creation order.
    pub progress: Vec<ProgressWindowRecord>,
}

/// One F38/F39 progress window (`_PROGRESSON` / `_PROGRESSONSTART`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressWindowRecord {
    /// [`ProgressKind::Main`] (F38, RDA/MAKEASSETS) or
    /// [`ProgressKind::Start`] (F39, cache step).
    pub kind: ProgressKind,
    /// Window handle at creation time.
    pub hwnd: isize,
}

/// Report of the in-process `RDAEXTRACTFILE` (43862–43923) step run by
/// [`extract_rda_sources`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RdaExtractionReport {
    /// Game folder that was scanned (`<game_dir>/maindata`).
    pub game_dir: PathBuf,
    /// `<game_dir>/maindata`.
    pub maindata: PathBuf,
    /// Exact filter string (`rda_extract_filter(texture_quality)`).
    pub filter: String,
    /// Winning live entries selected by [`rda_filter_matches`].
    pub matched_entries: usize,
    /// Files written below `<app_dir>/modgraphics/`.
    pub extracted_files: usize,
    /// Total bytes written below `<app_dir>/modgraphics/`.
    pub extracted_bytes: u64,
    /// Archives that were opened and read, in processing order (descending
    /// load order).
    pub archives: Vec<String>,
    /// Archive steps counted in the progress phases (`data*.rda` archives plus
    /// any non-data archive with selected winners).
    pub archives_scanned: usize,
    /// `.xml` files moved from `modgraphics/data/config/export/main/asset/`
    /// and `modgraphics/data/config/gui/` into `<app_dir>/source_xml/`
    /// (sorted file names; includes `assets.xml`, `templates.xml`,
    /// `properties.xml`, `texts_*.xml`).
    pub moved_xml_files: Vec<String>,
    /// UI `.dds` files converted to `.png` by the in-process `DDSTOPNG` step.
    pub dds_converted: usize,
    /// UI `.dds` files that failed to decode/write (left in place).
    pub dds_failures: usize,
    /// Honest warnings from `DDSTOPNG`.
    pub dds_warnings: Vec<String>,
}

/// Source of one [`ValidAsset`] entry (`INITVALIDASSETS` 44265–44282).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValidAssetSource {
    /// Recursive `EditorFiles\**\xml.list` line (`FILERECURSETOARRAY`).
    XmlList,
    /// `EditorFiles\_tAll\*_MOD].xml` filename (`__FILELISTTOARRAY`).
    ModWrapper,
}

/// One `$ODICTVALIDASSETS` dictionary entry (`GUID -> TEXTFORID(GUID)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidAsset {
    /// Canonical decimal GUID (`String(Int(line))`, leading zeros dropped).
    pub guid: String,
    /// `TEXTFORID(guid)` through [`GameTexts::text_for_id`] (falls back to
    /// the GUID itself when no text exists).
    pub name: String,
    /// `<Asset><Template>` read from the matching `_tAll\*_MOD].xml` wrapper
    /// (`MODGETTEMPLATE` equivalent) for mod-wrapper entries; `None` when the
    /// GUID came from an `xml.list` or the wrapper could not be parsed.
    pub template: Option<String>,
    /// Where the GUID was found.
    pub source: ValidAssetSource,
}

/// Result of [`init_valid_assets`] / [`init_valid_assets_from_roots`]
/// (`INITVALIDASSETS` 44265–44282).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidAssetsReport {
    /// `EditorFiles` roots scanned in priority order.
    pub roots: Vec<PathBuf>,
    /// Recursive `xml.list` files read (filename matched case-insensitively).
    pub xml_list_files: usize,
    /// Lines with a leading decimal GUID across all `xml.list` files
    /// (including duplicates and later-root entries).
    pub xml_list_entries: usize,
    /// `_tAll\*_MOD].xml` files seen (including duplicate GUIDs).
    pub t_all_mod_files: usize,
    /// Dictionary size (`count` of `$ODICTVALIDASSETS`).
    pub count: usize,
    /// Dictionary entries in first-seen order.
    pub assets: Vec<ValidAsset>,
    /// Template histogram for resolved `_tAll\*_MOD].xml` wrappers.
    pub templates: BTreeMap<String, usize>,
    /// Non-fatal warnings (unreadable lists, skipped link/reparse entries).
    pub warnings: Vec<String>,
}

impl ValidAssetsReport {
    /// `$ODICTVALIDASSETS.Exists(guid)`.
    pub fn contains(&self, guid: &str) -> bool {
        self.assets.iter().any(|asset| asset.guid == guid)
    }

    /// `$ODICTVALIDASSETS.Item(guid)`.
    pub fn text_for(&self, guid: &str) -> Option<&str> {
        self.assets
            .iter()
            .find(|asset| asset.guid == guid)
            .map(|asset| asset.name.as_str())
    }

    /// `CACHEFILES` 61349–61354 `Temp/valid.cache` text (`GUID->Name` lines,
    /// CRLF like `FileWriteLine`, dictionary order).
    pub fn valid_cache_text(&self) -> String {
        render_valid_cache(self)
    }
}

/// Result of [`get_used_guids_from_cache`] /
/// [`get_used_guids_from_cache_with`] (`GETUSEDGUIDSFROMCACHE` 57416–57428 +
/// `GETUSEDGUIDS` 57429–57458).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsedGuidsCacheReport {
    /// `<app_dir>/Temp/guids.cache`.
    pub cache_path: PathBuf,
    /// The cache path is a readable regular file (even when empty).
    pub cache_present: bool,
    /// The cache contributed at least one valid GUID (`UsedGuidsSource::Cache`);
    /// `false` means the `GETUSEDGUIDS(0)` seeded fallback was used.
    pub used_cache: bool,
    /// Valid unique GUIDs loaded from `guids.cache`.
    pub cache_entries: usize,
    /// Invalid/duplicate cache lines skipped by `GuidCache::parse`.
    pub skipped_cache_lines: usize,
    /// Hard-coded `GETUSEDGUIDS` reservations (19).
    pub reserved_guids: usize,
    /// `Temp/Docklands/data/config/gui/texts_<ui>.xml` when present.
    pub docklands_texts: Option<PathBuf>,
    /// GUIDs `>= base GUID` added from the Docklands texts file.
    pub docklands_guids: usize,
    /// Every used GUID (cache + reserved + Docklands), ascending.
    pub used_guids: Vec<u32>,
    /// Non-fatal warnings (link/reparse refusal, skipped cache lines).
    pub warnings: Vec<String>,
}

impl UsedGuidsCacheReport {
    /// True when the `GETUSEDGUIDS(0)` fallback list was used (no usable
    /// `guids.cache`).
    pub fn fallback(&self) -> bool {
        !self.used_cache
    }
}

/// Result of [`load_global_images`] (`LOADGLOBALIMAGES` 43345–43352: bitmap
/// file resolution only; creating the 32×32 `HBITMAP` handles belongs to the
/// controls that display the context-menu/region icons).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalImagesReport {
    /// Resolved `(file name, path)` pairs in `GLOBAL_IMAGE_FILES` order.
    pub resolved: Vec<(String, PathBuf)>,
    /// Bitmap files not found in the sandbox or shipped `res` directory.
    pub missing: Vec<String>,
}

impl GlobalImagesReport {
    /// Resolved path for one of the six bitmap names.
    pub fn path_of(&self, name: &str) -> Option<&Path> {
        self.resolved
            .iter()
            .find(|(file, _)| file == name)
            .map(|(_, path)| path.as_path())
    }

    /// Number of resolved bitmap files.
    pub fn len(&self) -> usize {
        self.resolved.len()
    }

    /// True when no bitmap file could be resolved.
    pub fn is_empty(&self) -> bool {
        self.resolved.is_empty()
    }
}

/// Result of [`load_session_names`] (`_STARTUP` 43066–43071: `$GSESSIONNAMES`
/// = `"Pogobuckel's Paradise"` + non-empty lines of `res\sessions\names.txt`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionNamesReport {
    /// Default name first, then the non-empty `names.txt` lines in file order.
    pub names: Vec<String>,
    /// Resolved `names.txt` path (`None` when only the default is available).
    pub source: Option<PathBuf>,
    /// Number of non-empty lines appended after the default name.
    pub lines_added: usize,
    /// Non-fatal warnings (missing file, skipped link/reparse entries).
    pub warnings: Vec<String>,
}

/// Result of [`copy_global_mods`] (`_STARTUP` 43072–43075:
/// `DirCopy($GGANNOPATH & "\mods\" & SORTER() & name, $GGTARGET & "\" &
/// SORTER() & name, 1)` for `0Global`, `0GlobalStart`, `0Chains`, `0Menus`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalModsReport {
    /// `SORTER()` prefix (`"_"` when `$G_MODTOOL_FIRST`, else empty).
    pub sorter_prefix: String,
    /// `$GGTARGET` = `<app_dir>/new_mods`.
    pub target_dir: PathBuf,
    /// Global mod folders copied (with sorter prefix, in source order).
    pub copied: Vec<String>,
    /// Global mod folders absent under `<game_dir>/mods` (AutoIt no-op).
    pub missing: Vec<String>,
    /// Files copied across all folders.
    pub files_copied: usize,
    /// Non-fatal warnings (link/reparse refusal, copy errors).
    pub warnings: Vec<String>,
}

/// Result of [`restore_global_build_menu_org`] (`_STARTUP` 43076:
/// `FileCopy($APPSOURCE & "_lGlobalBuildMenu\org\*.*",
/// $APPSOURCE & "_lGlobalBuildMenu\*.*", 1)`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalBuildMenuReport {
    /// `<app_dir>/EditorFiles/_lGlobalBuildMenu/org`.
    pub source_dir: PathBuf,
    /// Direct regular files copied into `_lGlobalBuildMenu` (sorted names).
    pub copied: Vec<String>,
    /// Non-fatal warnings (link/reparse refusal, copy errors).
    pub warnings: Vec<String>,
}

/// Result of [`cache_files_at_startup`] / [`cache_files_at_exit`]
/// (`CACHEFILES(1)` 43032 / `CACHEFILES()` 61317).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CacheFilesReport {
    /// Files written below `<app_dir>/Temp`, in `CACHEFILES` source order.
    pub files_written: Vec<PathBuf>,
    /// `CacheBuilder`-owned `Temp` cache files intentionally preserved (the
    /// eleven `saveCache` outputs; the exit helper rewrites `guids.cache`, so
    /// it lists the remaining ten).
    pub preserved_cachebuilder_files: Vec<String>,
    /// True when `app_dir` is inside the read-only shipped `ModTool_5.5` tree
    /// and nothing was written.
    pub refused: bool,
    /// Non-fatal warnings (missing sources, skipped links, unreadable cache).
    pub warnings: Vec<String>,
}

/// `_STARTUP` 42951–42957 startup key state (`ISPRESSED(12)` = `0x12`
/// `VK_MENU`/Alt; `ISPRESSED(10)` = `0x10` `VK_SHIFT`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartupHotkeys {
    /// `ISPRESSED(12)` (Alt held): `FileDelete($APPTEMP & "*.quick")`.
    pub alt_clear_quick: bool,
    /// `ISPRESSED(10)` (Shift held): `DirRemove(Temp, 1)` + `DirCreate(Temp)`.
    pub shift_purge_temp: bool,
}

/// What the `_STARTUP` 42951–42957 key modifiers did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupHotkeyReport {
    /// `ISPRESSED(12)` (Alt) was down (or supplied by the seam).
    pub alt_pressed: bool,
    /// `ISPRESSED(10)` (Shift) was down (or supplied by the seam).
    pub shift_pressed: bool,
    /// Direct `Temp\*.quick` files deleted by the Alt action.
    pub quick_files_deleted: usize,
    /// `Temp` was purged and recreated by the Shift action.
    pub temp_purged: bool,
    /// Non-fatal warnings (refused link/reparse Temp, failed clear/purge).
    pub warnings: Vec<String>,
}

/// Result of [`run_startup`].
#[derive(Debug)]
pub struct StartupOutcome {
    /// Resolved writable app root.
    pub app_dir: PathBuf,
    /// Decisions made before running.
    pub plan: StartupPlan,
    /// Effective configuration (from F16 `Started`/`Skipped`, or the existing
    /// `AssetEditor.ini`, with defaults when the file is missing).
    pub settings: Settings,
    /// UI form language adopted from `settings.language` (German only for
    /// `Language::German`, English otherwise).
    pub lang: Lang,
    /// Configured game language (`settings.game_language`, e.g. `english`).
    pub game_language: GameLanguage,
    /// Texture quality that was/would be used for `RDAEXTRACTFILE`.
    pub texture_quality: TextureQuality,
    /// F16 dialog actually ran (or was supplied through `ini_load_result`).
    pub ini_load_ran: bool,
    /// F16 was closed (`Closed`/`Exit`): no splash, progress, INI save or
    /// backend step ran.
    pub cancelled: bool,
    /// F05 title splash was created and shown.
    pub splash_shown: bool,
    /// Every progress update in order (exact labels in `main_text`).
    pub progress_phases: Vec<StartupPhase>,
    /// `MAKEASSETS` ran and wrote `EditorFiles/_tAll/_done`.
    pub assets_built: bool,
    /// `run_legacy_split` summary when `assets_built`.
    pub asset_summary: Option<LegacySplitSummary>,
    /// Full cache build (`CreateCache <lang> <path>`) ran and wrote the caches.
    pub caches_built: bool,
    /// `bin/collection.xml` was written in this run (full build or
    /// collection-only refresh).
    pub collection_refreshed: bool,
    /// Cache files written by the full build (`Temp/*.cache`).
    pub cache_files_written: Vec<PathBuf>,
    /// `bin/collection.xml` path when written.
    pub collection_path: Option<PathBuf>,
    /// Raw RDA extraction is still required (`source_xml/assets.xml` is
    /// missing and was not produced; `false` once extraction succeeded).
    pub needs_extraction: bool,
    /// `RDAEXTRACTFILE` was attempted (game data present and extraction
    /// started). `false` when no extraction was due or when the game data was
    /// not reachable.
    pub extraction_attempted: bool,
    /// `RDAEXTRACTFILE` completed and wrote `source_xml/`.
    pub extraction_ran: bool,
    /// Details of the RDA extraction when `extraction_attempted`.
    pub extraction_report: Option<RdaExtractionReport>,
    /// `$G_FIRST_RUN` / no_welcome due: the editor should show `#welcome`
    /// (the marker is written by `SHOWFIRSTRUN` when the editor opens).
    pub welcome_due: bool,
    /// `Temp/app_running` existed from a previous run before the new marker
    /// was written (42958).
    pub crash_marker_found: bool,
    /// The crash-recovery `YESNO` dialog was actually shown (never in
    /// `headless` mode or with the `crash_prompt_answer` seam).
    pub crash_prompt_shown: bool,
    /// YES (`$ANSYES`) was answered and `<app_dir>/Temp` was purged and
    /// recreated (42959–42961).
    pub crash_purged: bool,
    /// Report of `CLEANUP()` at 42994 (`cleanup_editor_files(app_dir, "")`);
    /// `None` when the cache was intact (43034–43042) or cleanup was not
    /// reached.
    pub cleanup_report: Option<CleanupReport>,
    /// Number of `res/cache/*.*` files copied into `Temp` before the cache
    /// build (42995).
    pub res_cache_files_copied: usize,
    /// Standard `Temp` seed directories freshly populated in this run
    /// (`Population`, `Docklands`, `Research`; 42964–42985).
    pub seeds_copied: Vec<String>,
    /// Source `EditorFiles` root used for the standard `Temp` seeds (`None`
    /// when no seed source was available).
    pub seed_source_dir: Option<PathBuf>,
    /// `_STARTUP` 42951–42957 key modifiers (`Alt` → delete `Temp\*.quick`,
    /// `Shift` → purge and recreate `Temp`).
    pub hotkeys: StartupHotkeyReport,
    /// `CACHEFILES(1)` (43032) report: `Temp` runtime cache files written
    /// after the cache step and before `GETUSEDGUIDSFROMCACHE`.
    pub startup_cache_files: Option<CacheFilesReport>,
    /// `GETUSEDGUIDSFROMCACHE` (43044): every used GUID (cache + reserved +
    /// Docklands texts), ascending. Empty on early-return/cancelled runs.
    pub used_guids: Vec<u32>,
    /// Detailed report of `GETUSEDGUIDSFROMCACHE` when the step ran.
    pub used_guids_report: Option<UsedGuidsCacheReport>,
    /// `INITVALIDASSETS` (43054): `$ODICTVALIDASSETS` dictionary
    /// (`GUID -> TEXTFORID(GUID)`) built from `EditorFiles\**\xml.list` and
    /// `EditorFiles\_tAll\*_MOD].xml`.
    pub valid_assets: ValidAssetsReport,
    /// The intro step (`INSTALLINTRO`, 74484–74489) installed the mod in the
    /// configured [`StartupOptions::intro_target_dir`] during this run.
    pub intro_installed: bool,
    /// The intro step did not run: no `intro_target_dir` seam configured
    /// (default), target refused, or the settings helper returned an error.
    pub intro_skipped: bool,
    /// `INSTALLINTRO`/`UNINSTALLINTRO` outcome when the step ran.
    pub intro_outcome: Option<IntroOutcome>,
    /// `LOADGLOBALIMAGES` (43065): resolved `res` bitmap paths (GDI handles
    /// are created by the controls that use them).
    pub global_images: GlobalImagesReport,
    /// `$GSESSIONNAMES` (43066–43071): default name + non-empty
    /// `res\sessions\names.txt` lines.
    pub session_names: Vec<String>,
    /// Resolved `names.txt` path (`None` when only the default name is
    /// available).
    pub session_names_source: Option<PathBuf>,
    /// `DirCopy` of `<game>\mods\<sorter>0Global*`, `0Chains`, `0Menus` into
    /// `<app_dir>\new_mods` (43072–43075).
    pub global_mods: GlobalModsReport,
    /// `_lGlobalBuildMenu\org\*.*` restore into `_lGlobalBuildMenu` (43076).
    pub global_build_menu: GlobalBuildMenuReport,
    /// `INISAVE` (43058) succeeded.
    pub settings_saved: bool,
    /// Non-fatal warnings (honest gaps, backend diagnostics, missing inputs).
    pub warnings: Vec<String>,
    /// Handles of windows created during startup (all destroyed on return).
    pub windows: StartupWindows,
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/// `RDAEXTRACTFILE` 43888–43899: build the exact `RDAExtract.exe` filter for
/// the selected texture quality.
///
/// Quality 0–4 (`Best`..`Bad`) also extracts model files (`graphics+.rdm`,
/// `.bfg`, `.prp`, `.fc`, `.cfg`, `.ifo`) and the quality-specific DDS
/// (`graphics+_<q>.dds`); `NoTextures` (999, `>= 5`) extracts only `.cfg` /
/// `.ifo`. All qualities extract the boot XMLs and the four `ui/2kimages`
/// icon groups.
pub fn rda_extract_filter(texture_quality: TextureQuality) -> String {
    let mut filter = String::from(RDA_BOOT_FILTER);
    let quality = texture_quality.index();
    if quality < 5 {
        filter.push_str(&format!("graphics+_{quality}.dds;"));
        filter.push_str(
            "graphics+.rdm;graphics+.bfg;graphics+.prp;graphics+.fc;graphics+.cfg;graphics+.ifo;",
        );
    } else {
        filter.push_str("graphics+.cfg;graphics+.ifo;");
    }
    filter.push_str(
        "ui/2kimages/main+3rd+.dds;ui/2kimages/main+ai_+.dds;\
         ui/2kimages/main+ico+.dds;ui/2kimages/main+item_+.dds",
    );
    filter
}

/// Match an archive path against an `RDAExtract.exe` filter
/// (`;`-separated OR clauses of `+`-separated AND substring terms, 43888–43899
/// / ModTool `RDAFile.ExtractToRoot`).
///
/// A term starting with `!` is a negation ("path must not contain the rest").
/// The legacy implementation tested `Contains("!term")` including the `!`
/// (so negations never matched); the port fixes that defect.
pub fn rda_filter_matches(path: &str, filter: &str) -> bool {
    filter.split(';').any(|clause| {
        clause
            .split('+')
            .filter(|term| !term.is_empty())
            .all(|term| match term.strip_prefix('!') {
                Some(negated) => !path.contains(negated),
                None => path.contains(term),
            })
    })
}

// ---------------------------------------------------------------------------
// Startup tail helpers: INITVALIDASSETS, GETUSEDGUIDSFROMCACHE, intro,
// LOADGLOBALIMAGES, session names, global mod copies, build-menu org restore
// ---------------------------------------------------------------------------

/// `String(Int($LINE))` / `String(Int($FILENAME))`: leading decimal digits of
/// a line or filename, canonical without leading zeros (`1010017 [Name].xml`
/// → `"1010017"`). Lines without a leading digit are skipped (the legacy
/// `Int()` mapped them to `"0"`).
fn parse_valid_asset_guid(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u64>().ok().map(|value| value.to_string())
}

/// Decode a legacy text list (`xml.list`, `names.txt`): UTF-16 LE/BE with BOM
/// directly, otherwise UTF-8 (BOM stripped) or lossy UTF-8. Only leading ASCII
/// digits are used for GUIDs, so legacy code-page display names degrade
/// gracefully instead of dropping the whole list.
fn decode_legacy_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Case-insensitive child lookup (`sessions` vs shipped `Sessions` on
/// case-sensitive filesystems).
fn resolve_child_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if fs::symlink_metadata(&direct).is_ok() {
        return Some(direct);
    }
    let entries = fs::read_dir(dir).ok()?;
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    entries
        .into_iter()
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(name)
        })
        .map(|entry| entry.path())
}

fn is_regular_non_link_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && !is_link_or_reparse(&metadata))
}

/// Recursive `FILERECURSETOARRAY($APPSOURCE, "xml.list")` (74832–74836):
/// collect `xml.list` files below `dir`, skipping link/reparse entries.
fn collect_xml_lists_checked(dir: &Path, out: &mut Vec<PathBuf>, warnings: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            warnings.push(format!(
                "INITVALIDASSETS: cannot list {}: {error}",
                dir.display()
            ));
            return;
        }
    };
    let mut children: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    children.sort();
    for path in children {
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                warnings.push(format!(
                    "INITVALIDASSETS: cannot read {}: {error}",
                    path.display()
                ));
                continue;
            }
        };
        if is_link_or_reparse(&metadata) {
            warnings.push(format!(
                "INITVALIDASSETS: skipping link/reparse entry {}",
                path.display()
            ));
            continue;
        }
        if metadata.is_dir() {
            collect_xml_lists_checked(&path, out, warnings);
        } else if metadata.is_file()
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("xml.list"))
        {
            out.push(path);
        }
    }
}

/// Read `<Asset><Template>` from a `_tAll\*_MOD].xml` wrapper (`MODGETTEMPLATE`
/// 66930–66939); parse failures yield `None` (INITVALIDASSETS itself never
/// read the wrappers).
fn read_wrapper_template(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let document = Document::parse_bytes(&bytes).ok()?;
    let root = document.root();
    let first_asset = document
        .root_element()
        .filter(|&node| document.name(node) == Some("Asset"))
        .into_iter()
        .chain(document.descendants_named(root, "Asset"))
        .next()?;
    let template = document.child(first_asset, "Template")?;
    let text = document.text_content(template)?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// `INITVALIDASSETS` (44265–44282) over one `EditorFiles` root: every
/// recursive `xml.list` line GUID plus every `_tAll\*_MOD].xml` filename GUID,
/// de-duplicated in first-seen order and mapped to `TEXTFORID(guid)`.
pub fn init_valid_assets(editor_files: &Path, texts: &GameTexts) -> ValidAssetsReport {
    init_valid_assets_from_roots(&[editor_files], texts)
}

/// [`init_valid_assets`] over several `EditorFiles` roots in priority order
/// (startup passes the sandbox `<app_dir>/EditorFiles` first and the read-only
/// shipped `EditorFiles` second; the first occurrence of a GUID wins like
/// `If Not $ODICTVALIDASSETS.Exists($GUID)`). Files are visited in sorted
/// path order for deterministic output; link/reparse entries are skipped with
/// a warning instead of followed.
pub fn init_valid_assets_from_roots(roots: &[&Path], texts: &GameTexts) -> ValidAssetsReport {
    let mut report = ValidAssetsReport {
        roots: roots.iter().map(|root| root.to_path_buf()).collect(),
        ..ValidAssetsReport::default()
    };
    let mut seen: HashSet<String> = HashSet::new();
    for root in roots {
        let root_metadata = match fs::symlink_metadata(root) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if is_link_or_reparse(&root_metadata) {
            report.warnings.push(format!(
                "INITVALIDASSETS: skipping link/reparse root {}",
                root.display()
            ));
            continue;
        }
        if !root_metadata.is_dir() {
            continue;
        }
        let mut xml_lists = Vec::new();
        collect_xml_lists_checked(root, &mut xml_lists, &mut report.warnings);
        xml_lists.sort();
        for list in xml_lists {
            report.xml_list_files += 1;
            let bytes = match fs::read(&list) {
                Ok(bytes) => bytes,
                Err(error) => {
                    report.warnings.push(format!(
                        "INITVALIDASSETS: cannot read {}: {error}",
                        list.display()
                    ));
                    continue;
                }
            };
            let content = decode_legacy_text(&bytes);
            for line in content.lines() {
                let Some(guid) = parse_valid_asset_guid(line) else {
                    continue;
                };
                report.xml_list_entries += 1;
                if !seen.insert(guid.clone()) {
                    continue;
                }
                report.assets.push(ValidAsset {
                    name: texts.text_for_id(&guid),
                    guid,
                    template: None,
                    source: ValidAssetSource::XmlList,
                });
            }
        }

        // `__FILELISTTOARRAY($APPSOURCE & "_tAll", "*_MOD].xml")` (44277).
        let t_all = root.join("_tAll");
        let t_all_metadata = match fs::symlink_metadata(&t_all) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if is_link_or_reparse(&t_all_metadata) {
            report.warnings.push(format!(
                "INITVALIDASSETS: skipping link/reparse entry {}",
                t_all.display()
            ));
            continue;
        }
        if !t_all_metadata.is_dir() {
            continue;
        }
        let entries = match fs::read_dir(&t_all) {
            Ok(entries) => entries,
            Err(error) => {
                report.warnings.push(format!(
                    "INITVALIDASSETS: cannot list {}: {error}",
                    t_all.display()
                ));
                continue;
            }
        };
        let mut mod_files: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.to_ascii_lowercase()
                    .ends_with("_mod].xml")
                    .then(|| (name, entry.path()))
            })
            .collect();
        mod_files.sort();
        for (name, path) in mod_files {
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    report.warnings.push(format!(
                        "INITVALIDASSETS: cannot read {}: {error}",
                        path.display()
                    ));
                    continue;
                }
            };
            if is_link_or_reparse(&metadata) {
                report.warnings.push(format!(
                    "INITVALIDASSETS: skipping link/reparse entry {}",
                    path.display()
                ));
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            report.t_all_mod_files += 1;
            let Some(guid) = parse_valid_asset_guid(&name) else {
                continue;
            };
            if !seen.insert(guid.clone()) {
                continue;
            }
            let template = read_wrapper_template(&path);
            if let Some(template) = &template {
                *report.templates.entry(template.clone()).or_insert(0) += 1;
            }
            report.assets.push(ValidAsset {
                name: texts.text_for_id(&guid),
                guid,
                template,
                source: ValidAssetSource::ModWrapper,
            });
        }
    }
    report.count = report.assets.len();
    report
}

/// `CACHEFILES` 61349–61354 `Temp/valid.cache` rendering: one
/// `GUID->TEXTFORID(GUID)` line per dictionary entry with CRLF line endings
/// (`FileWriteLine`). The startup path exposes this format but never writes
/// `Temp/valid.cache` (the original `CACHEFILES(1)` at 43032 runs before
/// `INITVALIDASSETS` fills the dictionary).
pub fn render_valid_cache(report: &ValidAssetsReport) -> String {
    let mut out = String::new();
    for asset in &report.assets {
        out.push_str(&asset.guid);
        out.push_str("->");
        out.push_str(&asset.name);
        out.push_str("\r\n");
    }
    out
}

/// Resolve `<app_dir>/EditorFiles` (sandbox) + read-only shipped `EditorFiles`
/// for [`init_valid_assets_from_roots`].
fn init_valid_assets_for_startup(
    options: &StartupOptions<'_>,
    app_dir: &Path,
    texts: &GameTexts,
) -> ValidAssetsReport {
    init_valid_assets_from_sandbox_and_shipped(options.resources, app_dir, texts)
}

/// [`init_valid_assets_for_startup`] over explicit resources; also used by
/// [`cache_files_at_exit`] (`CACHEFILES` 61349–61354) to rebuild
/// `$ODICTVALIDASSETS` from the current `EditorFiles` state.
fn init_valid_assets_from_sandbox_and_shipped(
    resources: &Resources,
    app_dir: &Path,
    texts: &GameTexts,
) -> ValidAssetsReport {
    let mut roots: Vec<PathBuf> = Vec::new();
    let sandbox = app_dir.join("EditorFiles");
    if sandbox.is_dir() {
        roots.push(sandbox);
    }
    let shipped = resources.editor_files.clone().or_else(|| {
        resources
            .modtool_dir
            .as_ref()
            .map(|dir| dir.join("EditorFiles"))
    });
    if let Some(shipped) = shipped
        && shipped.is_dir()
        && !roots.iter().any(|root| root == &shipped)
    {
        roots.push(shipped);
    }
    let refs: Vec<&Path> = roots.iter().map(PathBuf::as_path).collect();
    init_valid_assets_from_roots(&refs, texts)
}

/// `GETUSEDGUIDSFROMCACHE` (57416–57428) with the default UI texts file
/// (`texts_english.xml`, `$G_LANGUAGE_TEXTFILES[$G_LANG]`) and base GUID
/// (`1400000000`, `$G_BASEGUID`). Reads `<app_dir>/Temp/guids.cache` and
/// `<app_dir>/Temp/Docklands/data/config/gui/texts_english.xml`.
pub fn get_used_guids_from_cache(app_dir: &Path) -> UsedGuidsCacheReport {
    get_used_guids_from_cache_with(app_dir, "texts_english.xml", DEFAULT_BASE_GUID)
}

/// [`get_used_guids_from_cache`] with the UI language texts file name and the
/// configured base GUID (`settings.base_guid`).
///
/// The backend is `modtool_features::guid::load_used_guids`: it always merges
/// the 19 reserved `GETUSEDGUIDS` GUIDs and the Docklands texts GUIDs
/// (`>= base_guid`) with the valid GUIDs of `Temp/guids.cache`, falling back
/// to the seeded list when the cache is absent or has no valid GUIDs (the
/// legacy `GETUSEDGUIDS(0)` fallback). A link/reparse `guids.cache` or
/// Docklands texts file is refused with a warning. Invalid/duplicate cache
/// lines are counted and warned about rather than trusted like the source did.
pub fn get_used_guids_from_cache_with(
    app_dir: &Path,
    ui_texts_file: &str,
    base_guid: u32,
) -> UsedGuidsCacheReport {
    let temp_dir = app_dir.join("Temp");
    let cache_path = temp_dir.join(USED_GUIDS_CACHE_FILE);
    let docklands_candidate = temp_dir
        .join(SEED_DOCKLANDS)
        .join(DOCKLANDS_TEXTS_RELATIVE)
        .join(ui_texts_file);
    let mut warnings = Vec::new();
    let mut cache_present = false;
    let mut cache_readable = false;
    match fs::symlink_metadata(&cache_path) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                warnings.push(format!(
                    "GETUSEDGUIDSFROMCACHE: refusing to read link/reparse point {}",
                    cache_path.display()
                ));
            } else if !metadata.is_file() {
                warnings.push(format!(
                    "GETUSEDGUIDSFROMCACHE: {} is not a regular file",
                    cache_path.display()
                ));
            } else {
                cache_present = true;
                cache_readable = true;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => warnings.push(format!(
            "GETUSEDGUIDSFROMCACHE: cannot read {}: {error}",
            cache_path.display()
        )),
    }
    let mut docklands_texts = None;
    match fs::symlink_metadata(&docklands_candidate) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                warnings.push(format!(
                    "GETUSEDGUIDSFROMCACHE: refusing to read link/reparse point {}",
                    docklands_candidate.display()
                ));
            } else if metadata.is_file() {
                docklands_texts = Some(docklands_candidate);
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => warnings.push(format!(
            "GETUSEDGUIDSFROMCACHE: cannot read {}: {error}",
            docklands_candidate.display()
        )),
    }
    // `GuidCache::load` only checks `is_file`; the empty path is never a file,
    // so a refused link/reparse/non-regular cache yields the seeded fallback.
    let report = load_used_guids(
        if cache_readable {
            cache_path.as_path()
        } else {
            Path::new("")
        },
        docklands_texts.as_deref(),
        base_guid,
    );
    let used_cache = report.source == UsedGuidsSource::Cache;
    if cache_present && !used_cache && report.skipped_cache_lines > 0 {
        warnings.push(format!(
            "GETUSEDGUIDSFROMCACHE: {} contained no valid GUIDs ({} invalid/duplicate line(s)); using GETUSEDGUIDS(0) fallback",
            cache_path.display(),
            report.skipped_cache_lines
        ));
    } else if report.skipped_cache_lines > 0 {
        warnings.push(format!(
            "GETUSEDGUIDSFROMCACHE: skipped {} invalid/duplicate line(s) in {}",
            report.skipped_cache_lines,
            cache_path.display()
        ));
    }
    let used_guids: Vec<u32> = report.registry.guids().map(|guid| guid.value()).collect();
    UsedGuidsCacheReport {
        cache_path,
        cache_present,
        used_cache,
        cache_entries: report.cache_entries,
        skipped_cache_lines: report.skipped_cache_lines,
        reserved_guids: report.reserved,
        docklands_texts,
        docklands_guids: report.docklands_guids,
        used_guids,
        warnings,
    }
}

// ---------------------------------------------------------------------------
// CACHEFILES: startup 43032 (`CACHEFILES(1)`) and exit 61317 (`CACHEFILES()`)
// ---------------------------------------------------------------------------

/// `CACHEFILES` 61349–61354: write `<app_dir>/Temp/valid.cache` as
/// `GUID->TEXTFORID(GUID)` CRLF lines (`$ODICTVALIDASSETS`).
///
/// Creates `<app_dir>/Temp` (and missing parent directories) when absent.
/// Refuses an `app_dir` inside the read-only shipped `ModTool_5.5/` layout
/// and link/reparse `Temp` / target files. Idempotent: the file is truncated
/// and rewritten on every call; an empty report creates a 0-byte file (the
/// observed startup state before `INITVALIDASSETS` runs at 43054).
pub fn write_temp_valid_cache(
    app_dir: &Path,
    report: &ValidAssetsReport,
) -> Result<PathBuf, String> {
    write_temp_cache_bytes(
        app_dir,
        VALID_CACHE_FILE,
        report.valid_cache_text().as_bytes(),
    )
}

/// `CACHEFILES` 61355–61360: write `<app_dir>/Temp/history.cache` (first line
/// `$G_HISTORY_CURRENT`, then exactly [`History::capacity()`] slots; a fresh
/// `History::new()` with current `0` is `"0\r\n"` + 640 blank CRLF lines =
/// 1283 bytes like the observed startup file).
pub fn write_temp_history_cache(
    app_dir: &Path,
    history: &History,
    current: usize,
) -> Result<PathBuf, String> {
    write_temp_cache_bytes(
        app_dir,
        HISTORY_CACHE_FILE,
        history.to_cache(current).as_bytes(),
    )
}

/// `CACHEFILES` 61361–61365: write `<app_dir>/Temp/ignore.cache` (one mod
/// folder name per CRLF line; an empty slice creates a 0-byte file).
pub fn write_temp_ignore_cache(app_dir: &Path, names: &[String]) -> Result<PathBuf, String> {
    let mut text = String::new();
    for name in names {
        text.push_str(name.trim());
        text.push_str("\r\n");
    }
    write_temp_cache_bytes(app_dir, IGNORE_CACHE_FILE, text.as_bytes())
}

/// `CACHEFILES` 61401–61405: write `<app_dir>/Temp/guids.cache` from used
/// GUIDs (`$G_USEDGUIDS`): one decimal GUID per CRLF line, ascending, no count
/// header (the same format as `CacheBuilder`/`GuidCache::to_text`).
pub fn write_temp_used_guids_cache(app_dir: &Path, guids: &[u32]) -> Result<PathBuf, String> {
    let mut cache = GuidCache::new();
    for guid in guids {
        cache.insert(*guid);
    }
    write_temp_cache_bytes(app_dir, USED_GUIDS_CACHE_FILE, cache.to_text().as_bytes())
}

/// `CACHEFILES(1)` (43032, `$QUIET = 1`, quiet startup call): write the
/// `CACHEFILES` `Temp` outputs that `CacheBuilder`/`saveCache` does not
/// produce.
///
/// At 43032 `$ODICTVALIDASSETS` is still `0` (`INITVALIDASSETS` runs at
/// 43054), so `valid.cache` is created/truncated to 0 bytes like the observed
/// original run. `history.cache`, `ignore.cache` and `modProdChains.cache`
/// are reloaded/re-serialized in `CREATEDICTIONARIES` order (fresh:
/// 1283/0/0 bytes); the seven [`FAMILY_ID_CACHE_FILES`] are written from the
/// sandbox `Temp`/`res/cache` or the read-only shipped `res/cache` fallback.
///
/// `CacheBuilder` already writes the eleven `saveCache` cache files
/// (`texts_<Lang>.cache`, `texts_original.cache`, `regions.cache`,
/// `skins.cache`, `icons.cache`, `guids.cache`, `inputs.cache`,
/// `outputs.cache`, `rarity.cache`, `models.cache`, `modelsCFG.cache`); they
/// are preserved here and listed in
/// [`CacheFilesReport::preserved_cachebuilder_files`]. In particular the
/// legacy 43032 call blanked `guids.cache` with the uninitialized
/// `$G_USEDGUIDS` array; the port keeps `CacheBuilder`'s `guids.cache` so
/// `GETUSEDGUIDSFROMCACHE` (43044) can consume it.
pub fn cache_files_at_startup(app_dir: &Path, resources: &Resources) -> CacheFilesReport {
    run_cache_files(app_dir, resources, false)
}

/// `CACHEFILES()` (61317, `EXITAPP`, `$QUIET = 0`): exit-time cache write for
/// the `app.rs` exit hook (`EXITAPP` 61316 INISAVE → 61317 `If $G_USECACHE =
/// "1" Then CACHEFILES()` → 61318 delete `Temp/app_running`).
///
/// The caller gates on `ExitPlan::write_caches` (`settings.use_cache`,
/// `$G_USECACHE`) and should invoke this after `prepare_exit` saved the INI
/// (so the exit settings/UI language are available) when `plan.write_caches`
/// is true. No `"Writing cache..."` info box is shown (`SHOWINFOMSG` is GUI
/// state and `exit` is headless-friendly).
///
/// Writes the same runtime `Temp` files as [`cache_files_at_startup`] and
/// additionally:
/// * rebuilds `valid.cache` from the current `EditorFiles` state
///   ([`init_valid_assets_from_sandbox_and_shipped`], UI texts from
///   `source_xml/texts_<lang>.xml`) — observed exit 0 → 205827 bytes;
/// * rewrites `guids.cache` from `Temp/guids.cache` + the 19 reserved
///   `GETUSEDGUIDS` IDs + `Temp/Docklands/data/config/gui/texts_<ui>.xml`
///   ([`get_used_guids_from_cache_with`]) — the exit `$G_USEDGUIDS` list;
/// * re-serializes `history.cache`, `ignore.cache` and `modProdChains.cache`
///   from their current `Temp` contents (live editor history/ignore state is
///   owned by `history_ui`/`ignore_ui`; `ignore_ui` already writes
///   `ignore.cache` on OK, and callers holding live [`History`] can refresh it
///   with [`write_temp_history_cache`]).
///
/// `CacheBuilder`'s remaining ten cache files (`texts_<Lang>.cache`,
/// `texts_original.cache`, `regions.cache`, `skins.cache`, `icons.cache`,
/// `inputs.cache`, `outputs.cache`, `rarity.cache`, `models.cache`,
/// `modelsCFG.cache`) are not rewritten; the original re-serialized the same
/// in-memory dictionaries at exit and their sizes/content stayed unchanged in
/// the observed run (the port has no separate `CREATELANGUAGE`/
/// `CREATEDICTIONARIES` dictionary layer to re-emit).
pub fn cache_files_at_exit(app_dir: &Path, resources: &Resources) -> CacheFilesReport {
    run_cache_files(app_dir, resources, true)
}

fn run_cache_files(app_dir: &Path, resources: &Resources, exit: bool) -> CacheFilesReport {
    let mut report = CacheFilesReport::default();
    if app_dir_in_shipped_tree(app_dir, Some(resources)) {
        report.refused = true;
        report.warnings.push(format!(
            "CACHEFILES: refusing to write Temp cache files inside the read-only shipped ModTool_5.5 tree ({})",
            app_dir.display()
        ));
        return report;
    }
    if let Err(error) = ensure_temp_cache_dir(app_dir) {
        report.warnings.push(format!("CACHEFILES: {error}"));
        return report;
    }
    let settings = Settings::load(app_dir)
        .map(|load| load.settings)
        .unwrap_or_default();
    let language = settings
        .effective_game_language(app_dir)
        .as_str()
        .to_owned();
    report.preserved_cachebuilder_files = editor_cache_file_names(&language)
        .into_iter()
        .filter(|name| !(exit && name == USED_GUIDS_CACHE_FILE))
        .collect();

    // 61349–61354: valid.cache.
    if exit {
        let texts = load_exit_texts(app_dir, &settings, &mut report.warnings);
        let valid = init_valid_assets_from_sandbox_and_shipped(resources, app_dir, &texts);
        for warning in &valid.warnings {
            report.warnings.push(format!("CACHEFILES: {warning}"));
        }
        match write_temp_valid_cache(app_dir, &valid) {
            Ok(path) => report.files_written.push(path),
            Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
        }
    } else {
        // 43032 runs before INITVALIDASSETS (43054): an empty dictionary
        // creates/truncates valid.cache to 0 bytes (observed after startup).
        match write_temp_valid_cache(app_dir, &ValidAssetsReport::default()) {
            Ok(path) => report.files_written.push(path),
            Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
        }
    }

    // 61355–61360: history.cache (CREATEDICTIONARIES 44441–44447 loaded the
    // existing cache into $G_HISTORY/$G_HISTORY_CURRENT before CACHEFILES).
    match read_temp_cache_text(app_dir, HISTORY_CACHE_FILE) {
        Ok(existing) => {
            let (history, current) = match existing.as_deref() {
                Some(text) => {
                    let (history, current, skipped) = History::from_cache(text);
                    if skipped > 0 {
                        report.warnings.push(format!(
                            "CACHEFILES: history.cache: skipped {skipped} invalid or duplicate history line(s)"
                        ));
                    }
                    (history, current)
                }
                None => (History::new(), 0),
            };
            match write_temp_history_cache(app_dir, &history, current) {
                Ok(path) => report.files_written.push(path),
                Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
            }
        }
        Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
    }

    // 61361–61365: ignore.cache (CREATEDICTIONARIES 44432–44439 loaded it into
    // $G_IGNORE_ARR before CACHEFILES).
    match read_temp_cache_text(app_dir, IGNORE_CACHE_FILE) {
        Ok(existing) => {
            let names = existing
                .as_deref()
                .map(parse_ignore_cache_lines)
                .unwrap_or_default();
            match write_temp_ignore_cache(app_dir, &names) {
                Ok(path) => report.files_written.push(path),
                Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
            }
        }
        Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
    }

    // 61366–61400: freeAreaTypes.cache + the six res/cache ID lists.
    for (index, name) in FAMILY_ID_CACHE_FILES.iter().enumerate() {
        write_id_cache(app_dir, resources, name, index == 0, &mut report);
    }

    // 61401–61405: guids.cache (exit only; startup preserves CacheBuilder's).
    if exit {
        let used = get_used_guids_from_cache_with(
            app_dir,
            settings.language.text_file_name(),
            settings.base_guid,
        );
        for warning in &used.warnings {
            report.warnings.push(format!("CACHEFILES: {warning}"));
        }
        match write_temp_used_guids_cache(app_dir, &used.used_guids) {
            Ok(path) => report.files_written.push(path),
            Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
        }
    }

    // 61406: modProdChains.cache (dictionary loaded by CREATEDICTIONARIES
    // 44504–44515; preserved in order and re-serialized as KEY->VALUE).
    match read_temp_cache_text(app_dir, MOD_PROD_CHAINS_CACHE_FILE) {
        Ok(existing) => {
            let entries = existing
                .as_deref()
                .map(parse_arrow_dict_lines)
                .unwrap_or_default();
            let text = render_arrow_dict(&entries);
            match write_temp_cache_bytes(app_dir, MOD_PROD_CHAINS_CACHE_FILE, text.as_bytes()) {
                Ok(path) => report.files_written.push(path),
                Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
            }
        }
        Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
    }

    report
}

fn load_exit_texts(app_dir: &Path, settings: &Settings, warnings: &mut Vec<String>) -> GameTexts {
    let game_language = settings.effective_game_language(app_dir);
    let path = AppPaths::new(app_dir).texts_xml(&game_language);
    match GameTexts::load(&path) {
        Ok(texts) => texts,
        Err(error) => {
            warnings.push(format!(
                "CACHEFILES: cannot load UI texts {}: {error}; valid.cache names fall back to GUIDs",
                path.display()
            ));
            GameTexts::default()
        }
    }
}

fn write_id_cache(
    app_dir: &Path,
    resources: &Resources,
    name: &str,
    prefer_temp: bool,
    report: &mut CacheFilesReport,
) {
    let mut source_text: Option<String> = None;
    if prefer_temp {
        // freeAreaTypes.cache: CREATEDICTIONARIES 44478 loads it from Temp.
        match read_temp_cache_text(app_dir, name) {
            Ok(Some(text)) => source_text = Some(text),
            Ok(None) => {}
            Err(error) => {
                report.warnings.push(format!("CACHEFILES: {error}"));
                return;
            }
        }
    }
    if source_text.is_none() {
        if let Some(path) = find_res_cache_file(app_dir, resources, name) {
            match fs::read(&path) {
                Ok(bytes) => source_text = Some(decode_legacy_text(&bytes)),
                Err(error) => report.warnings.push(format!(
                    "CACHEFILES: cannot read {}: {error}",
                    path.display()
                )),
            }
        }
    }
    if source_text.is_none() && !prefer_temp {
        // Keep an existing Temp list when neither sandbox nor shipped res/cache
        // carries the bundled list.
        match read_temp_cache_text(app_dir, name) {
            Ok(Some(text)) => source_text = Some(text),
            Ok(None) => {}
            Err(error) => {
                report.warnings.push(format!("CACHEFILES: {error}"));
                return;
            }
        }
    }
    let bytes = match source_text {
        Some(text) => render_cache_lines(&text).into_bytes(),
        None => {
            report.warnings.push(format!(
                "CACHEFILES: no source lines for Temp/{name} (res/cache/{name} not found); created empty file"
            ));
            Vec::new()
        }
    };
    match write_temp_cache_bytes(app_dir, name, &bytes) {
        Ok(path) => report.files_written.push(path),
        Err(error) => report.warnings.push(format!("CACHEFILES: {error}")),
    }
}

fn find_res_cache_file(app_dir: &Path, resources: &Resources, name: &str) -> Option<PathBuf> {
    let sandbox = app_dir.join("res").join("cache").join(name);
    if is_regular_non_link_file(&sandbox) {
        return Some(sandbox);
    }
    let shipped = resources.res_dir.as_ref()?.join("cache").join(name);
    is_regular_non_link_file(&shipped).then_some(shipped)
}

fn read_temp_cache_text(app_dir: &Path, file_name: &str) -> Result<Option<String>, String> {
    let path = app_dir.join("Temp").join(file_name);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    if is_link_or_reparse(&metadata) {
        return Err(format!(
            "refusing to read link/reparse point {}",
            path.display()
        ));
    }
    if !metadata.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    let bytes =
        fs::read(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Ok(Some(decode_legacy_text(&bytes)))
}

fn parse_ignore_cache_lines(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        let line = if index == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        let name = line.trim_end_matches('\r').trim();
        if name.is_empty() {
            continue;
        }
        if names
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(name))
        {
            continue;
        }
        names.push(name.to_owned());
    }
    names
}

fn parse_arrow_dict_lines(text: &str) -> Vec<(String, String)> {
    let mut entries: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once("->") else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() {
            continue;
        }
        if let Some(existing) = entries.iter_mut().find(|(existing, _)| existing == key) {
            existing.1 = value.to_owned();
        } else {
            entries.push((key.to_owned(), value.to_owned()));
        }
    }
    entries
}

fn render_arrow_dict(entries: &[(String, String)]) -> String {
    let mut out = String::new();
    for (key, value) in entries {
        out.push_str(key);
        out.push_str("->");
        out.push_str(value);
        out.push_str("\r\n");
    }
    out
}

fn render_cache_lines(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        out.push_str(line.trim_end_matches('\r'));
        out.push_str("\r\n");
    }
    out
}

fn app_dir_in_shipped_tree(app_dir: &Path, resources: Option<&Resources>) -> bool {
    if let Some(resources) = resources
        && path_is_readonly_shipped(app_dir, resources)
    {
        return true;
    }
    let absolute = std::path::absolute(app_dir).unwrap_or_else(|_| app_dir.to_path_buf());
    for ancestor in absolute.ancestors() {
        let named_distribution = ancestor
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("ModTool_5.5"));
        if named_distribution && ancestor.join("ModTool").join("res").is_dir() {
            return true;
        }
    }
    false
}

fn ensure_temp_cache_dir(app_dir: &Path) -> Result<PathBuf, String> {
    match fs::symlink_metadata(app_dir) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                return Err(format!(
                    "refusing to use link/reparse app dir {}",
                    app_dir.display()
                ));
            }
            if !metadata.is_dir() {
                return Err(format!("app dir is not a directory: {}", app_dir.display()));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot read {}: {error}", app_dir.display())),
    }
    let temp = app_dir.join("Temp");
    match fs::symlink_metadata(&temp) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                return Err(format!(
                    "refusing to use link/reparse Temp dir {}",
                    temp.display()
                ));
            }
            if !metadata.is_dir() {
                return Err(format!("Temp path is not a directory: {}", temp.display()));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(&temp)
                .map_err(|error| format!("cannot create {}: {error}", temp.display()))?;
        }
        Err(error) => return Err(format!("cannot read {}: {error}", temp.display())),
    }
    Ok(temp)
}

fn write_temp_cache_bytes(
    app_dir: &Path,
    file_name: &str,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    if app_dir_in_shipped_tree(app_dir, None) {
        return Err(format!(
            "refusing to write CACHEFILES output inside the read-only shipped ModTool_5.5 tree: {}",
            app_dir.join("Temp").join(file_name).display()
        ));
    }
    if file_name.is_empty() || file_name.contains('/') || file_name.contains('\\') {
        return Err(format!("invalid cache file name {file_name:?}"));
    }
    let temp = ensure_temp_cache_dir(app_dir)?;
    let path = temp.join(file_name);
    match fs::symlink_metadata(&path) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                return Err(format!(
                    "refusing to write through link/reparse point {}",
                    path.display()
                ));
            }
            if !metadata.is_file() {
                return Err(format!("{} is not a regular file", path.display()));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    }
    fs::write(&path, bytes).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(path)
}

/// `INSTALLINTRO` (74484–74489) / `UNINSTALLINTRO` (74490–74494) as called
/// from `_STARTUP` 43048–43052. Returns `(installed, skipped, outcome)`.
///
/// Target: [`StartupOptions::intro_target_dir`] when set (tests / sandbox
/// callers), else the resolved configured game folder (`game_dir`, i.e.
/// `options.game_dir` or `settings.game_path` from F16/`AssetEditor.ini`) —
/// the same `$GGANNOPATH` the source writes to. In default mode the game
/// folder must already carry its `mods` directory (the port does not create
/// `<game>/mods`, 42939–42942); an explicit seam target may create it via
/// `settings::install_intro`. `settings.intro` (`$G_INTRO`) selects install
/// (source `res/ModToolLogo` from the sandbox, else the read-only shipped
/// `res`) or uninstall. A target inside the read-only shipped `ModTool_5.5/`
/// tree is refused with a warning.
fn run_intro_step(
    options: &StartupOptions<'_>,
    settings: &Settings,
    app_dir: &Path,
    game_dir: &Path,
    warnings: &mut Vec<String>,
) -> (bool, bool, Option<IntroOutcome>) {
    let explicit_target = options.intro_target_dir.is_some();
    let target = options.intro_target_dir.as_deref().unwrap_or(game_dir);
    if path_is_readonly_shipped(target, options.resources) {
        warnings.push(format!(
            "startup: INSTALLINTRO/UNINSTALLINTRO skipped: {} is inside the read-only shipped ModTool tree.",
            target.display()
        ));
        return (false, true, None);
    }
    if !explicit_target && !target.join("mods").is_dir() {
        warnings.push(format!(
            "startup: INSTALLINTRO/UNINSTALLINTRO skipped: mods folder not found at {} (the port does not create folders inside the game directory).",
            target.join("mods").display()
        ));
        return (false, true, None);
    }
    let source_root = if !settings.intro {
        // UNINSTALLINTRO only needs the target (and removes the game video).
        app_dir.to_path_buf()
    } else {
        let sandbox_logo = app_dir.join("res").join(INTRO_MOD_NAME);
        if sandbox_logo.is_dir() {
            app_dir.to_path_buf()
        } else if let Some(res_dir) = options.resources.res_dir.as_deref()
            && res_dir.join(INTRO_MOD_NAME).is_dir()
            && res_dir
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("res"))
        {
            res_dir
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| app_dir.to_path_buf())
        } else {
            warnings.push(format!(
                "startup: INSTALLINTRO/UNINSTALLINTRO skipped: intro source res/ModToolLogo not found under {} or the read-only shipped res dir.",
                sandbox_logo.display()
            ));
            return (false, true, None);
        }
    };
    match apply_intro_setting(settings, &source_root, target) {
        Ok(outcome) => {
            let installed = outcome.action == IntroAction::Install;
            (installed, false, Some(outcome))
        }
        Err(error) => {
            warnings.push(format!(
                "startup: INSTALLINTRO/UNINSTALLINTRO failed: {error}"
            ));
            (false, true, None)
        }
    }
}

/// `LOADGLOBALIMAGES` (43345–43352): resolve the six `res` bitmap files used
/// for the build-menu context icons (`bt_newmenu_cm.png`, `bt_newmenu_cp.png`)
/// and session region flags (`flag_*.bmp`). Each file is looked up in
/// `app_res` first, then `shipped_res`; only regular non-link files count.
/// The actual 32×32 GDI `HBITMAP` creation stays with the native menu controls.
pub fn load_global_images(app_res: &Path, shipped_res: Option<&Path>) -> GlobalImagesReport {
    let mut report = GlobalImagesReport::default();
    for name in GLOBAL_IMAGE_FILES {
        let sandbox = app_res.join(name);
        let shipped = shipped_res.map(|dir| dir.join(name));
        let found = std::iter::once(sandbox)
            .chain(shipped)
            .find(|path| is_regular_non_link_file(path));
        match found {
            Some(path) => report.resolved.push((name.to_owned(), path)),
            None => report.missing.push(name.to_owned()),
        }
    }
    report
}

/// `_STARTUP` 43066–43071: `$GSESSIONNAMES[0] = _ARRAYADD($GSESSIONNAMES,
/// "Pogobuckel's Paradise")` followed by every non-empty line of
/// `$APPRES & "sessions\names.txt"`. Looks in `app_res` first, then
/// `shipped_res` (case-insensitive `sessions`/`names.txt` lookup because the
/// shipped folder is `Sessions`); a missing file leaves only the default name
/// and reports an honest warning.
pub fn load_session_names(app_res: &Path, shipped_res: Option<&Path>) -> SessionNamesReport {
    let mut report = SessionNamesReport {
        names: vec![DEFAULT_SESSION_NAME.to_owned()],
        ..SessionNamesReport::default()
    };
    let mut res_dirs = vec![app_res.to_path_buf()];
    if let Some(shipped) = shipped_res
        && shipped != app_res
    {
        res_dirs.push(shipped.to_path_buf());
    }
    let mut found: Option<PathBuf> = None;
    for res_dir in &res_dirs {
        let Some(sessions) = resolve_child_ci(res_dir, "sessions") else {
            continue;
        };
        let Ok(metadata) = fs::symlink_metadata(&sessions) else {
            continue;
        };
        if is_link_or_reparse(&metadata) {
            report.warnings.push(format!(
                "sessions folder is a link/reparse point: {}",
                sessions.display()
            ));
            continue;
        }
        if !metadata.is_dir() {
            continue;
        }
        let Some(names_file) = resolve_child_ci(&sessions, "names.txt") else {
            continue;
        };
        let Ok(metadata) = fs::symlink_metadata(&names_file) else {
            continue;
        };
        if is_link_or_reparse(&metadata) {
            report.warnings.push(format!(
                "sessions/names.txt is a link/reparse point: {}",
                names_file.display()
            ));
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        found = Some(names_file);
        break;
    }
    let Some(path) = found else {
        report.warnings.push(format!(
            "sessions/names.txt not found under {} or the read-only shipped res dir; only the default session name is available.",
            app_res.display()
        ));
        return report;
    };
    match fs::read(&path) {
        Ok(bytes) => {
            let text = decode_legacy_text(&bytes);
            for (index, raw) in text.lines().enumerate() {
                let line = raw.strip_suffix('\r').unwrap_or(raw);
                let line = if index == 0 {
                    line.trim_start_matches('\u{feff}')
                } else {
                    line
                };
                if !line.is_empty() {
                    report.names.push(line.to_owned());
                    report.lines_added += 1;
                }
            }
            report.source = Some(path);
        }
        Err(error) => report
            .warnings
            .push(format!("cannot read {}: {error}", path.display())),
    }
    report
}

/// `_STARTUP` 43072–43075: `DirCopy($GGANNOPATH & "\mods\" & SORTER() &
/// name, $GGTARGET & "\" & SORTER() & name, 1)` for `0Global`, `0GlobalStart`,
/// `0Chains`, `0Menus`. Reads `<game_dir>/mods` read-only and writes only
/// below `<app_dir>/new_mods` (`$GGTARGET`, 55114). Absent source folders are
/// recorded in [`GlobalModsReport::missing`] without a warning (fresh Anno
/// installs have none of these mods and AutoIt ignored `DirCopy`'s return);
/// copy errors and link/reparse entries are warnings.
pub fn copy_global_mods(game_dir: &Path, app_dir: &Path, modtool_first: bool) -> GlobalModsReport {
    let prefix = sorter_prefix(modtool_first);
    let target_dir = app_dir.join("new_mods");
    let mods_dir = game_dir.join("mods");
    let mut report = GlobalModsReport {
        sorter_prefix: prefix.to_owned(),
        target_dir: target_dir.clone(),
        ..GlobalModsReport::default()
    };
    for name in GLOBAL_MOD_COPY_NAMES {
        let folder = format!("{prefix}{name}");
        let source = mods_dir.join(&folder);
        let destination = target_dir.join(&folder);
        let metadata = match fs::symlink_metadata(&source) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                report.missing.push(folder);
                continue;
            }
            Err(error) => {
                report
                    .warnings
                    .push(format!("cannot read {}: {error}", source.display()));
                continue;
            }
        };
        if is_link_or_reparse(&metadata) {
            report.warnings.push(format!(
                "refusing to copy from link/reparse point {}",
                source.display()
            ));
            continue;
        }
        if !metadata.is_dir() {
            report.warnings.push(format!(
                "global mod source is not a directory: {}",
                source.display()
            ));
            continue;
        }
        let copy = copy_dir_contents(&source, &destination);
        let success = copy.warnings.is_empty();
        report.files_copied += copy.files_copied;
        for warning in copy.warnings {
            report.warnings.push(format!("{folder}: {warning}"));
        }
        if success {
            report.copied.push(folder);
        }
    }
    report
}

/// `_STARTUP` 43076: `FileCopy($APPSOURCE & "_lGlobalBuildMenu\org\*.*",
/// $APPSOURCE & "_lGlobalBuildMenu\*.*", 1)`. Copies direct regular files of
/// `<app_dir>/EditorFiles/_lGlobalBuildMenu/org` into
/// `<app_dir>/EditorFiles/_lGlobalBuildMenu` (overwriting, like `FileCopy`
/// flag 1), skipping link/reparse entries with warnings. A missing `org`
/// directory is a no-op like the ignored `FileCopy` return in the source.
pub fn restore_global_build_menu_org(app_dir: &Path) -> GlobalBuildMenuReport {
    let base = app_dir.join("EditorFiles").join(GLOBAL_BUILD_MENU_ORG_DIR);
    let source_dir = base.join("org");
    let mut report = GlobalBuildMenuReport {
        source_dir: source_dir.clone(),
        ..GlobalBuildMenuReport::default()
    };
    let metadata = match fs::symlink_metadata(&source_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return report,
        Err(error) => {
            report
                .warnings
                .push(format!("cannot read {}: {error}", source_dir.display()));
            return report;
        }
    };
    if is_link_or_reparse(&metadata) {
        report.warnings.push(format!(
            "refusing to copy from link/reparse point {}",
            source_dir.display()
        ));
        return report;
    }
    if !metadata.is_dir() {
        report
            .warnings
            .push(format!("{} is not a directory", source_dir.display()));
        return report;
    }
    let entries = match fs::read_dir(&source_dir) {
        Ok(entries) => entries,
        Err(error) => {
            report
                .warnings
                .push(format!("cannot list {}: {error}", source_dir.display()));
            return report;
        }
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for from in paths {
        let metadata = match fs::symlink_metadata(&from) {
            Ok(metadata) => metadata,
            Err(error) => {
                report
                    .warnings
                    .push(format!("cannot read {}: {error}", from.display()));
                continue;
            }
        };
        if is_link_or_reparse(&metadata) {
            report
                .warnings
                .push(format!("skipping link/reparse entry {}", from.display()));
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let Some(name) = from.file_name().map(|name| name.to_owned()) else {
            continue;
        };
        let to = base.join(&name);
        if let Ok(destination_metadata) = fs::symlink_metadata(&to)
            && is_link_or_reparse(&destination_metadata)
        {
            report.warnings.push(format!(
                "refusing to overwrite link/reparse point {}",
                to.display()
            ));
            continue;
        }
        match fs::copy(&from, &to) {
            Ok(_) => report.copied.push(name.to_string_lossy().into_owned()),
            Err(error) => report.warnings.push(format!(
                "cannot copy {} -> {}: {error}",
                from.display(),
                to.display()
            )),
        }
    }
    report
}

/// Map a configured game `Language` to the two-language form runtime
/// ([`Lang`]): German only for [`Language::German`], English otherwise.
pub fn ui_lang(language: &Language) -> Lang {
    match language {
        Language::German => Lang::German,
        _ => Lang::English,
    }
}

/// Copy the adopted UI language from a [`StartupOutcome`] into the
/// [`LaunchOptions`] passed to `app::run`.
///
/// The remaining startup state (`outcome.settings.window_x`/`window_y`,
/// `outcome.welcome_due`, `outcome.game_language`) is available on `outcome`
/// for the caller's own wiring.
pub fn apply_startup_language(options: &mut LaunchOptions, outcome: &StartupOutcome) {
    options.lang = outcome.lang;
}

/// Human-readable multi-line report of a startup run (tests, logs, evidence).
pub fn startup_report_lines(outcome: &StartupOutcome) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!("startup: app_dir={}", outcome.app_dir.display()));
    lines.push(format!(
        "plan: ini_exists={} first_run_due={} show_ini_load={} show_splash={} source_xml_present={} needs_extraction={} extraction_available={} t_all_done={} needs_asset_build={} caches_missing={} cache_intact={} game_dir={}",
        outcome.plan.ini_exists,
        outcome.plan.first_run_due,
        outcome.plan.show_ini_load,
        outcome.plan.show_splash,
        outcome.plan.source_xml_present,
        outcome.plan.needs_extraction,
        outcome.plan.extraction_available,
        outcome.plan.t_all_done,
        outcome.plan.needs_asset_build,
        outcome.plan.caches_missing,
        outcome.plan.cache_intact,
        outcome.plan.game_dir.display(),
    ));
    lines.push(format!(
        "result: cancelled={} ini_load_ran={} splash_shown={} assets_built={} caches_built={} collection_refreshed={} needs_extraction={} extraction_attempted={} extraction_ran={} welcome_due={} settings_saved={}",
        outcome.cancelled,
        outcome.ini_load_ran,
        outcome.splash_shown,
        outcome.assets_built,
        outcome.caches_built,
        outcome.collection_refreshed,
        outcome.needs_extraction,
        outcome.extraction_attempted,
        outcome.extraction_ran,
        outcome.welcome_due,
        outcome.settings_saved,
    ));
    lines.push(format!(
        "language: ui={:?} game={} texture_quality={:?}",
        outcome.lang,
        outcome.game_language.as_str(),
        outcome.texture_quality
    ));
    lines.push(format!(
        "crash: marker_found={} prompt_shown={} purged={}",
        outcome.crash_marker_found, outcome.crash_prompt_shown, outcome.crash_purged,
    ));
    lines.push(format!(
        "cleanup: {}",
        outcome
            .cleanup_report
            .as_ref()
            .map(|report| format!(
                "mod_wrappers_deleted={} quick_files_deleted={} cache_files_deleted={}",
                report.mod_wrappers_deleted, report.quick_files_deleted, report.cache_files_deleted
            ))
            .unwrap_or_else(|| "skipped".to_owned()),
    ));
    lines.push(format!(
        "res_cache: files_copied={}",
        outcome.res_cache_files_copied,
    ));
    lines.push(format!(
        "seeds: copied={} source={}",
        if outcome.seeds_copied.is_empty() {
            "-".to_owned()
        } else {
            outcome.seeds_copied.join(",")
        },
        outcome
            .seed_source_dir
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "-".to_owned()),
    ));
    lines.push(format!(
        "hotkeys: alt={} shift={} quick_deleted={} temp_purged={}",
        outcome.hotkeys.alt_pressed,
        outcome.hotkeys.shift_pressed,
        outcome.hotkeys.quick_files_deleted,
        outcome.hotkeys.temp_purged,
    ));
    if let Some(caches) = &outcome.startup_cache_files {
        lines.push(format!(
            "cache_files_startup: files={} preserved={} refused={}",
            caches.files_written.len(),
            caches.preserved_cachebuilder_files.len(),
            caches.refused,
        ));
    }
    lines.push(format!(
        "used_guids: {}",
        outcome
            .used_guids_report
            .as_ref()
            .map(|report| format!(
                "source={} cache_present={} cache_entries={} reserved={} docklands={} skipped_lines={} total={}",
                if report.used_cache { "cache" } else { "seeded" },
                report.cache_present,
                report.cache_entries,
                report.reserved_guids,
                report.docklands_guids,
                report.skipped_cache_lines,
                report.used_guids.len(),
            ))
            .unwrap_or_else(|| "skipped".to_owned()),
    ));
    lines.push(format!(
        "valid_assets: count={} xml_lists={} xml_list_entries={} mod_wrappers={} templates={} roots={}",
        outcome.valid_assets.count,
        outcome.valid_assets.xml_list_files,
        outcome.valid_assets.xml_list_entries,
        outcome.valid_assets.t_all_mod_files,
        outcome.valid_assets.templates.len(),
        outcome.valid_assets.roots.len(),
    ));
    lines.push(format!(
        "intro: installed={} skipped={} outcome={}",
        outcome.intro_installed,
        outcome.intro_skipped,
        outcome
            .intro_outcome
            .as_ref()
            .map(|intro| format!(
                "{} copied={} removed={} video_removed={}",
                match intro.action {
                    IntroAction::Install => "install",
                    IntroAction::Uninstall => "uninstall",
                },
                intro.copied,
                intro.removed.len(),
                intro.video_removed,
            ))
            .unwrap_or_else(|| "none".to_owned()),
    ));
    lines.push(format!(
        "global_images: resolved={}/{} missing={}",
        outcome.global_images.resolved.len(),
        GLOBAL_IMAGE_FILES.len(),
        if outcome.global_images.missing.is_empty() {
            "-".to_owned()
        } else {
            outcome.global_images.missing.join(",")
        },
    ));
    lines.push(format!(
        "session_names: count={} source={}",
        outcome.session_names.len(),
        outcome
            .session_names_source
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "-".to_owned()),
    ));
    lines.push(format!(
        "global_mods: copied={} missing={} files={}",
        if outcome.global_mods.copied.is_empty() {
            "-".to_owned()
        } else {
            outcome.global_mods.copied.join(",")
        },
        if outcome.global_mods.missing.is_empty() {
            "-".to_owned()
        } else {
            outcome.global_mods.missing.join(",")
        },
        outcome.global_mods.files_copied,
    ));
    lines.push(format!(
        "global_build_menu: files_copied={}",
        outcome.global_build_menu.copied.len(),
    ));
    lines.push(format!(
        "windows: title_splash={:?} wait_splash={:?} progress={}",
        outcome.windows.title_splash,
        outcome.windows.wait_splash,
        outcome
            .windows
            .progress
            .iter()
            .map(|record| format!("{:?}@{:#x}", record.kind, record.hwnd))
            .collect::<Vec<_>>()
            .join(","),
    ));
    if let Some(extraction) = &outcome.extraction_report {
        lines.push(format!(
            "rda_extraction: matched={} extracted_files={} extracted_bytes={} archives_scanned={} archives={} moved_xml={} dds_converted={} dds_failures={}",
            extraction.matched_entries,
            extraction.extracted_files,
            extraction.extracted_bytes,
            extraction.archives_scanned,
            extraction.archives.join(","),
            extraction.moved_xml_files.join(","),
            extraction.dds_converted,
            extraction.dds_failures,
        ));
    }
    if let Some(summary) = &outcome.asset_summary {
        lines.push(format!(
            "makeassets: matched={} extracted_top_level={} extracted_base_asset={} merged_template_assets={} fixed_dependencies={} formatted_files={} sibling_folder_writes={} collection_modops={}",
            summary.assets_matched,
            summary.extracted_top_level,
            summary.extracted_base_asset,
            summary.merged_template_assets,
            summary.fixed_dependencies,
            summary.formatted_files,
            summary.sibling_folder_writes,
            summary.collection_modops,
        ));
    }
    if !outcome.cache_files_written.is_empty() {
        lines.push(format!(
            "cache_files: {} ({})",
            outcome.cache_files_written.len(),
            outcome
                .cache_files_written
                .iter()
                .map(|path| path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string()))
                .collect::<Vec<_>>()
                .join(", "),
        ));
    }
    if let Some(collection) = &outcome.collection_path {
        lines.push(format!("collection: {}", collection.display()));
    }
    for phase in &outcome.progress_phases {
        lines.push(format!(
            "phase: [{}] {} | {} | {} | {}",
            phase.kind.label(),
            phase.main_text,
            phase.sub_text,
            phase.right_text,
            phase
                .percent
                .map(|percent| format!("{percent}%"))
                .unwrap_or_else(|| "-".to_owned()),
        ));
    }
    for warning in &outcome.warnings {
        lines.push(format!("warning: {warning}"));
    }
    lines
}

/// Startup decisions (pure, read-only). See [`StartupPlan`].
pub fn plan_startup(options: &StartupOptions<'_>) -> StartupPlan {
    let app_dir = options.resolve_app_dir();
    let paths = AppPaths::new(&app_dir);
    let mut warnings = Vec::new();
    let settings = match Settings::load(&app_dir) {
        Ok(load) => {
            warnings.extend(load.report.warnings.iter().cloned());
            load.settings
        }
        Err(error) => {
            warnings.push(format!(
                "settings: cannot read {}: {error}",
                paths.config_file().display()
            ));
            Settings::default()
        }
    };
    let ini_exists = paths.config_file().is_file();
    let first_run_flag = first_run_due_with_version(&app_dir, APP_VERSION);
    let show_ini_load = !ini_exists || options.ctrl_held;
    let source_xml_present = paths.assets_xml().is_file();
    let needs_extraction = !source_xml_present;
    let game_dir = options
        .game_dir
        .clone()
        .unwrap_or_else(|| settings.game_path.clone());
    let extraction_available = game_dir.join("maindata").join("data0.rda").is_file();
    let t_all_done = paths
        .editor_files_all_dir()
        .join(T_ALL_DONE_MARKER)
        .is_file();
    let needs_asset_build = !t_all_done;
    let mut missing_cache_files = Vec::new();
    for name in CACHE_INTACT_FILES {
        if !paths.temp_dir().join(name).is_file() {
            missing_cache_files.push(name);
        }
    }
    let caches_missing = !missing_cache_files.is_empty();
    let cache_intact = !first_run_flag && !caches_missing;
    let show_splash = !options.headless && !options.skip_splash;
    let splash_background = if needs_extraction {
        SPLASH_EXTRACT_BACKGROUND
    } else {
        SPLASH_DEFAULT_BACKGROUND
    };
    StartupPlan {
        app_dir,
        ini_exists,
        first_run_due: first_run_flag,
        show_ini_load,
        show_splash,
        splash_background,
        source_xml_present,
        needs_extraction,
        extraction_available,
        t_all_done,
        needs_asset_build,
        missing_cache_files,
        caches_missing,
        cache_intact,
        game_dir,
        warnings,
    }
}

// ---------------------------------------------------------------------------
// Window guards (every startup window is destroyed on every exit path)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct SplashGuard {
    splash: Option<TitlesSplash>,
}

impl SplashGuard {
    fn hwnd(&self) -> Option<HWND> {
        self.splash
            .as_ref()
            .map(TitlesSplash::hwnd)
            .filter(|hwnd| !hwnd.is_null())
    }

    fn close(&mut self) {
        if let Some(splash) = self.splash.take() {
            splash.close();
        }
    }
}

impl Drop for SplashGuard {
    fn drop(&mut self) {
        self.close();
    }
}

#[derive(Default)]
struct WaitSplashGuard {
    splash: Option<WaitSplash>,
}

impl WaitSplashGuard {
    fn hwnd(&self) -> Option<HWND> {
        self.splash
            .as_ref()
            .map(WaitSplash::hwnd)
            .filter(|hwnd| !hwnd.is_null())
    }

    fn set_status(&self, status: &str) {
        if let Some(splash) = &self.splash {
            splash.set_status(status);
        }
    }

    fn set_left(&self, left: &str) {
        if let Some(splash) = &self.splash {
            splash.set_left(left);
        }
    }

    fn set_right(&self, right: &str) {
        if let Some(splash) = &self.splash {
            splash.set_right(right);
        }
    }

    fn set_texts(&self, status: &str, left: &str, right: &str) {
        self.set_left(left);
        self.set_status(status);
        self.set_right(right);
    }

    fn close(&mut self) {
        if let Some(splash) = self.splash.take() {
            splash.close();
        }
    }
}

impl Drop for WaitSplashGuard {
    fn drop(&mut self) {
        self.close();
    }
}

#[derive(Default)]
struct ProgressGuard {
    overlay: Option<ProgressOverlay>,
}

impl ProgressGuard {
    fn set_texts(&mut self, main_text: &str, sub_text: &str) {
        if let Some(overlay) = self.overlay.as_mut() {
            overlay.set_texts(Some(main_text), Some(sub_text));
        }
    }

    fn set_progress_start(&mut self, percent: i32) {
        if let Some(overlay) = self.overlay.as_mut() {
            overlay.set_progress_start(percent);
        }
    }

    fn close(&mut self) {
        if let Some(mut overlay) = self.overlay.take() {
            overlay.close();
        }
    }
}

impl Drop for ProgressGuard {
    fn drop(&mut self) {
        self.close();
    }
}

// ---------------------------------------------------------------------------
// Run
// ---------------------------------------------------------------------------

/// Run the startup orchestration. See the module documentation for the AutoIt
/// line map, the exact phase labels and the documented remaining gaps.
///
/// `parent` is the owner window (when null, `options.parent` is used).
pub fn run_startup(parent: HWND, options: &StartupOptions<'_>) -> Result<StartupOutcome, String> {
    let parent = if parent.is_null() {
        options.parent
    } else {
        parent
    };
    let app_dir = options.resolve_app_dir();
    guard_writable_app_dir(&app_dir, options.resources)?;
    let plan = plan_startup(options);
    let paths = AppPaths::new(&app_dir);
    paths.ensure_working_dirs().map_err(|error| {
        format!(
            "startup: cannot create working directories under {}: {error}",
            app_dir.display()
        )
    })?;
    fs::create_dir_all(paths.temp_dir()).map_err(|error| {
        format!(
            "startup: cannot create {}: {error}",
            paths.temp_dir().display()
        )
    })?;

    // `INILOAD` prologue (55109–55257) + Settings::load.
    let load = Settings::load(&app_dir)
        .map_err(|error| format!("startup: cannot load AssetEditor.ini: {error}"))?;
    let mut warnings = plan.warnings.clone();
    for warning in &load.report.warnings {
        if !warnings.contains(warning) {
            warnings.push(warning.clone());
        }
    }
    let mut settings = load.settings.clone();
    let mut texture_quality = options.texture_quality.unwrap_or(TextureQuality::Good);
    let mut welcome_due = first_run_due_with_version(&app_dir, APP_VERSION);
    let mut ini_load_ran = false;
    let mut cancelled = false;

    // F16 `open_ini_load` (55258–55388).
    if plan.show_ini_load || options.ini_load_result.is_some() {
        let (ini_outcome, notices) = if let Some(pre_resolved) = &options.ini_load_result {
            ini_load_ran = !matches!(pre_resolved.outcome, IniLoadOutcome::Skipped { .. });
            (pre_resolved.outcome.clone(), pre_resolved.notices.clone())
        } else {
            ini_load_ran = true;
            let result = open_ini_load(IniLoadOptions {
                parent,
                lang: options.lang,
                resources: options.resources,
                app_dir: app_dir.clone(),
                ctrl_held: options.ctrl_held,
                settings: Some(load.settings.clone()),
                setup: options.initial_setup.clone(),
                auto_close_ms: options.auto_close_ini_ms,
            })
            .map_err(|error| format!("startup: INILOAD dialog failed: {error}"))?;
            (result.outcome, result.notices)
        };
        warnings.extend(notices);
        match &ini_outcome {
            IniLoadOutcome::Started {
                settings: chosen,
                texture_quality: chosen_quality,
                welcome_due: due,
                ..
            } => {
                settings = chosen.clone();
                texture_quality = options.texture_quality.unwrap_or(*chosen_quality);
                welcome_due = *due;
            }
            IniLoadOutcome::Skipped {
                settings: chosen,
                welcome_due: due,
            } => {
                settings = chosen.clone();
                welcome_due = *due;
            }
            IniLoadOutcome::Exit | IniLoadOutcome::Closed => {
                cancelled = true;
            }
        }
    }

    // F16 may have chosen another game folder (`gamepath`); use it for the mods
    // check, RDA extraction and cache layout from here on.
    let mut plan = plan;
    let game_dir = options
        .game_dir
        .clone()
        .unwrap_or_else(|| settings.game_path.clone());
    if game_dir != plan.game_dir {
        plan.game_dir = game_dir.clone();
        plan.extraction_available = game_dir.join("maindata").join("data0.rda").is_file();
    }

    let mut outcome = StartupOutcome {
        app_dir: app_dir.clone(),
        plan: plan.clone(),
        settings: settings.clone(),
        lang: ui_lang(&settings.language),
        game_language: settings.game_language.clone(),
        texture_quality,
        ini_load_ran,
        cancelled,
        splash_shown: false,
        progress_phases: Vec::new(),
        assets_built: false,
        asset_summary: None,
        caches_built: false,
        collection_refreshed: false,
        cache_files_written: Vec::new(),
        collection_path: None,
        needs_extraction: plan.needs_extraction,
        extraction_attempted: false,
        extraction_ran: false,
        extraction_report: None,
        welcome_due,
        crash_marker_found: false,
        crash_prompt_shown: false,
        crash_purged: false,
        cleanup_report: None,
        res_cache_files_copied: 0,
        seeds_copied: Vec::new(),
        seed_source_dir: None,
        hotkeys: StartupHotkeyReport::default(),
        startup_cache_files: None,
        used_guids: Vec::new(),
        used_guids_report: None,
        valid_assets: ValidAssetsReport::default(),
        intro_installed: false,
        intro_skipped: true,
        intro_outcome: None,
        global_images: GlobalImagesReport::default(),
        session_names: Vec::new(),
        session_names_source: None,
        global_mods: GlobalModsReport::default(),
        global_build_menu: GlobalBuildMenuReport::default(),
        settings_saved: false,
        warnings: Vec::new(),
        windows: StartupWindows::default(),
    };
    if cancelled {
        sync_outcome(
            &mut outcome,
            &settings,
            texture_quality,
            welcome_due,
            warnings,
        );
        return Ok(outcome);
    }

    let ui_language = ui_lang(&settings.language);

    // F05 title splash (55390–55395): bigback4 when assets.xml is missing.
    let mut splash_guard = SplashGuard::default();
    if plan.show_splash {
        let splash = if plan.needs_extraction {
            TitlesSplash::extract_splash(options.resources)
        } else {
            TitlesSplash::default_splash(options.resources)
        };
        match splash {
            Ok(splash) => {
                outcome.windows.title_splash = Some(splash.hwnd() as isize);
                outcome.splash_shown = true;
                splash_guard.splash = Some(splash);
            }
            Err(error) => {
                warnings.push(format!("startup: title splash (F05) unavailable: {error}"))
            }
        }
    }
    let splash_parent = splash_guard.hwnd();
    let owner_parent = splash_parent.or_else(|| live_hwnd(parent));

    // 42939–42942: game mods folder check (no write into the game folder).
    if !game_dir.join("mods").is_dir() {
        warnings.push(format!(
            "Mod folder not found at {} (make sure modLoader is installed); the port does not create folders inside the game directory.",
            game_dir.join("mods").display()
        ));
    }

    // INILOAD 55390–55392 / RDAEXTRACTFILE 43862–43923.
    if plan.needs_extraction {
        if !plan.extraction_available {
            warnings.push(rda_unavailable_notice(&game_dir));
            outcome.needs_extraction = true;
            outcome.extraction_attempted = false;
            sync_outcome(
                &mut outcome,
                &settings,
                texture_quality,
                welcome_due,
                warnings,
            );
            return Ok(outcome);
        }
        let latest = latest_data_rda_name(&game_dir).unwrap_or_else(|| "data0.rda".to_owned());
        let mut rda_progress = if options.headless {
            ProgressGuard::default()
        } else {
            open_progress_main(
                options,
                owner_parent,
                PHASE_RDA_EXTRACT,
                &format!("Extracting from {latest}"),
                &mut outcome.windows,
                &mut warnings,
            )
        };
        outcome.extraction_attempted = true;
        let mut rda_phases: Vec<StartupPhase> = Vec::new();
        let extraction = {
            let mut callback = |phase: &StartupPhase| {
                if let Some(overlay) = rda_progress.overlay.as_mut() {
                    overlay.set_progress(
                        phase.percent.unwrap_or(0),
                        &phase.main_text,
                        &phase.sub_text,
                    );
                }
                emit_phase(&mut rda_phases, options.progress_hook, phase.clone());
            };
            extract_rda_sources(&game_dir, &app_dir, texture_quality, &mut callback)
        };
        let report = extraction.map_err(|error| format!("startup: {error}"))?;
        rda_progress.close();
        outcome.progress_phases.extend(rda_phases);
        for warning in &report.dds_warnings {
            warnings.push(format!("startup: {warning}"));
        }
        outcome.extraction_ran = true;
        outcome.extraction_report = Some(report);
        outcome.needs_extraction = !paths.assets_xml().is_file();
        if outcome.needs_extraction {
            warnings.push(format!(
                "RDAEXTRACTFILE finished but {} was not produced by the filter; MAKEASSETS cannot run.",
                paths.assets_xml().display()
            ));
            sync_outcome(
                &mut outcome,
                &settings,
                texture_quality,
                welcome_due,
                warnings,
            );
            return Ok(outcome);
        }
    }

    let effective_game_language = settings.effective_game_language(&app_dir);
    let cache_language = effective_game_language.as_str().to_owned();
    let game_texts_path = paths.texts_xml(&effective_game_language);

    // MAKEASSETS (43808–43861) when EditorFiles\_tAll\_done is missing (42944).
    // Re-extracting source XMLs or rebuilding `_tAll` forces a full cache
    // rebuild (legacy `CACHEINTACT` could keep stale caches).
    let mut need_cache_build = !plan.cache_intact || outcome.extraction_ran;
    if plan.needs_asset_build {
        let mut missing = Vec::new();
        for (label, path) in [
            ("source_xml/assets.xml", paths.assets_xml()),
            ("source_xml/templates.xml", paths.templates_xml()),
            ("source_xml/properties.xml", paths.properties_xml()),
        ] {
            if !path.is_file() {
                missing.push(label.to_owned());
            }
        }
        if !game_texts_path.is_file() {
            missing.push(format!(
                "source_xml/{}",
                game_texts_path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "texts_<lang>.xml".to_owned())
            ));
        }
        if !missing.is_empty() {
            warnings.push(format!(
                "MAKEASSETS skipped: missing source_xml inputs ({}); RDA extraction is required.",
                missing.join(", ")
            ));
            outcome.needs_extraction = true;
            sync_outcome(
                &mut outcome,
                &settings,
                texture_quality,
                welcome_due,
                warnings,
            );
            return Ok(outcome);
        }

        let mut progress = if options.headless {
            ProgressGuard::default()
        } else {
            open_progress_main(
                options,
                owner_parent,
                PHASE_EXTRACT_XML,
                "Reading assets.xml...",
                &mut outcome.windows,
                &mut warnings,
            )
        };
        emit_phase(
            &mut outcome.progress_phases,
            options.progress_hook,
            StartupPhase::new(
                StartupPhaseKind::ExtractXml,
                PHASE_EXTRACT_XML,
                "Reading assets.xml...",
                "",
                None,
            ),
        );

        let split_options = LegacySplitOptions {
            source: LocalSource {
                assets: paths.assets_xml(),
                templates: paths.templates_xml(),
                properties: paths.properties_xml(),
                texts: Some(game_texts_path.clone()),
            },
            out_dir: paths.editor_files_all_dir(),
            templates: legacy_template_list(&app_dir),
            comments: false,
            fix: true,
            template_folders: false,
            overwrite: OverwritePolicy::ReplaceOutputRoot,
            guid_only: None,
            modtool: Some(ModToolTargets {
                sibling_root: paths.editor_files_dir(),
                collection_path: paths.root().join("bin").join("collection.xml"),
            }),
        };
        let summary = run_legacy_split(&split_options)
            .map_err(|error| format!("startup: MAKEASSETS (AssetSplit -m -f) failed: {error}"))?;
        for warning in &summary.warnings {
            warnings.push(format!("AssetSplit: {warning}"));
        }

        // The backend has no per-stage callback: report the remaining stages
        // (which it performed in this order) right after it returns.
        progress.set_texts(PHASE_MERGE_TEMPLATES, "");
        emit_phase(
            &mut outcome.progress_phases,
            options.progress_hook,
            StartupPhase::new(
                StartupPhaseKind::MergeTemplates,
                PHASE_MERGE_TEMPLATES,
                "",
                "",
                None,
            ),
        );
        progress.set_texts(PHASE_COMPLETE_INHERITANCES, "");
        emit_phase(
            &mut outcome.progress_phases,
            options.progress_hook,
            StartupPhase::new(
                StartupPhaseKind::CompleteInheritances,
                PHASE_COMPLETE_INHERITANCES,
                "",
                "",
                None,
            ),
        );
        progress.set_texts(PHASE_FORMAT_XML, "");
        emit_phase(
            &mut outcome.progress_phases,
            options.progress_hook,
            StartupPhase::new(StartupPhaseKind::FormatXml, PHASE_FORMAT_XML, "", "", None),
        );

        fs::write(
            paths.editor_files_all_dir().join(T_ALL_DONE_MARKER),
            T_ALL_DONE_CONTENT,
        )
        .map_err(|error| format!("startup: cannot write EditorFiles/_tAll/_done: {error}"))?;
        outcome.assets_built = true;
        outcome.asset_summary = Some(summary);
        need_cache_build = true;
        progress.close();
    }

    // 42951–42957 startup key modifiers (`ISPRESSED(12)` = 0x12 VK_MENU/Alt,
    // `ISPRESSED(10)` = 0x10 VK_SHIFT; `$PARENT = 0`, so no foreground check).
    let hotkey_state = match options.startup_hotkeys {
        Some(state) => state,
        None if options.headless => StartupHotkeys::default(),
        None => StartupHotkeys {
            alt_clear_quick: unsafe { GetAsyncKeyState(VK_MENU as i32) < 0 },
            shift_purge_temp: unsafe { GetAsyncKeyState(VK_SHIFT as i32) < 0 },
        },
    };
    outcome.hotkeys.alt_pressed = hotkey_state.alt_clear_quick;
    outcome.hotkeys.shift_pressed = hotkey_state.shift_purge_temp;
    if hotkey_state.alt_clear_quick {
        // 42951–42953: FileDelete($APPTEMP & "*.quick").
        let workspace = QuickSaveWorkspace::new(&app_dir);
        match clear_quick_files(&workspace) {
            Ok(deleted) => outcome.hotkeys.quick_files_deleted = deleted,
            Err(error) => {
                let warning = format!(
                    "startup: startup hotkey Alt (0x12 VK_MENU) could not clear Temp\\*.quick: {error}"
                );
                outcome.hotkeys.warnings.push(warning.clone());
                warnings.push(warning);
            }
        }
    }
    if hotkey_state.shift_purge_temp {
        // 42954–42957: DirRemove(@ScriptDir & "\Temp", 1) + DirCreate(...).
        match purge_temp_dir(&paths.temp_dir()) {
            Ok(()) => {
                outcome.hotkeys.temp_purged = true;
                // Purging Temp invalidates CACHEINTACT (evaluated at 42990).
                need_cache_build = true;
            }
            Err(error) => {
                let warning = format!(
                    "startup: startup hotkey Shift (0x10 VK_SHIFT) could not purge {}: {error}",
                    paths.temp_dir().display()
                );
                outcome.hotkeys.warnings.push(warning.clone());
                warnings.push(warning);
            }
        }
    }

    // 42958–42963 crash recovery: `If FileExists($G_APP_RUNNING) Then YESNO(...)`
    // + YES -> `DirRemove(Temp, 1)` + `DirCreate(Temp)`.
    if app_running_marker_present(&app_dir) {
        outcome.crash_marker_found = true;
        let answer = if let Some(answer) = options.crash_prompt_answer {
            answer
        } else if options.headless {
            warnings.push(
                "Temp/app_running exists from a previous run; crash prompt skipped in headless mode (default No: cache kept)."
                    .to_owned(),
            );
            false
        } else {
            outcome.crash_prompt_shown = true;
            let prompt = translate(ui_language, CRASH_PROMPT_TEXT);
            let answer_parent = splash_parent
                .or_else(|| live_hwnd(parent))
                .unwrap_or(std::ptr::null_mut());
            yes_no(
                answer_parent,
                ui_language,
                options.resources,
                &YesNoOptions {
                    text: &prompt,
                    mode: 1,
                    ..YesNoOptions::default()
                },
            )
            .is_yes()
        };
        if answer {
            match purge_temp_dir(&paths.temp_dir()) {
                Ok(()) => {
                    outcome.crash_purged = true;
                    // `CACHEINTACT()` runs after the purge in the source, so an
                    // emptied Temp can never take the `CreateCache -c` fast path.
                    need_cache_build = true;
                }
                Err(error) => warnings.push(format!(
                    "startup: crash recovery could not purge {}: {error}",
                    paths.temp_dir().display()
                )),
            }
        }
    }

    // 42964–42985: standard Temp seeds (`Population`, `Docklands`, `Research`),
    // created only when the corresponding Temp directory is missing.
    let seed_source = resolve_seed_source_dir(options, &app_dir);
    outcome.seed_source_dir = seed_source.clone();
    outcome.seeds_copied = seed_temp_standard_data(
        &app_dir,
        seed_source.as_deref(),
        &settings,
        &paths,
        &mut warnings,
    );

    // 42987–42989: write `Temp/app_running` ("app is running").
    if let Err(error) = mark_app_running(&app_dir) {
        warnings.push(format!(
            "startup: cannot write {}: {error}",
            paths.running_marker().display()
        ));
    }

    // Cache step (42990–43042).
    let layout = startup_cache_layout(&app_dir, options.resources, &game_dir);
    let texts_path = layout
        .source_xml_dir
        .join(format!("texts_{cache_language}.xml"));
    if need_cache_build {
        if !texts_path.is_file() || !layout.editor_files_dir.join("_tAll").is_dir() {
            warnings.push(format!(
                "cache build skipped: missing {} or EditorFiles/_tAll; RDA extraction / MAKEASSETS is required.",
                texts_path.display()
            ));
            if !texts_path.is_file() {
                outcome.needs_extraction = true;
            }
            sync_outcome(
                &mut outcome,
                &settings,
                texture_quality,
                welcome_due,
                warnings,
            );
            return Ok(outcome);
        }

        let mut wait_guard = WaitSplashGuard::default();
        if !options.headless {
            match WaitSplash::open(
                WaitSplashOptions {
                    kind: WaitSplashKind::ShowWaitSplash,
                    screen: "wait2",
                    lang: ui_language,
                    parent: splash_parent,
                    position: None,
                },
                options.resources,
            ) {
                Ok(splash) => {
                    outcome.windows.wait_splash = Some(splash.hwnd() as isize);
                    wait_guard.splash = Some(splash);
                }
                Err(error) => {
                    warnings.push(format!("startup: wait splash (F12) unavailable: {error}"));
                }
            }
        }
        let mut bar_guard = ProgressGuard::default();
        if !options.headless {
            let bar_parent = wait_guard.hwnd().or(owner_parent);
            match ProgressOverlay::open(
                &ProgressOptions {
                    kind: ProgressKind::Start,
                    main_text: String::new(),
                    sub_text: String::new(),
                    parent: bar_parent,
                    position: None,
                    editor_origin: None,
                },
                options.resources,
            ) {
                Ok(overlay) => {
                    outcome.windows.progress.push(ProgressWindowRecord {
                        kind: ProgressKind::Start,
                        hwnd: overlay.hwnd() as isize,
                    });
                    bar_guard.overlay = Some(overlay);
                }
                Err(error) => {
                    warnings.push(format!(
                        "startup: progress overlay (F39) unavailable: {error}"
                    ));
                }
            }
        }
        // 42993: GUICtrlSetData($ISTATUS, GUI_TRANSLATE("Cleaning up...")).
        wait_guard.set_texts(PHASE_CLEANING_UP, "", "");
        bar_guard.set_texts(PHASE_CLEANING_UP, "");
        emit_phase(
            &mut outcome.progress_phases,
            options.progress_hook,
            StartupPhase::new(
                StartupPhaseKind::CleaningUp,
                PHASE_CLEANING_UP,
                "",
                "",
                None,
            ),
        );
        // 42994: CLEANUP() -> EditorFiles\*_MOD].xml, Temp\*.quick,
        // Temp\*.cache (empty filter).
        let cleanup = cleanup_editor_files(&app_dir, "");
        for warning in &cleanup.warnings {
            warnings.push(format!("startup: {warning}"));
        }
        outcome.cleanup_report = Some(cleanup);
        // 42995: FileCopy($APPRES & "cache\*.*", $APPTEMP & "*.*", 1).
        outcome.res_cache_files_copied =
            copy_res_cache_seed(&app_dir, options.resources, &mut warnings);
        // 42996: GUICtrlSetData($ISTATUS, GUI_TRANSLATE("Creating cache...")).
        wait_guard.set_texts(PHASE_CREATING_CACHE, "", "");
        bar_guard.set_texts(PHASE_CREATING_CACHE, "");
        emit_phase(
            &mut outcome.progress_phases,
            options.progress_hook,
            StartupPhase::new(
                StartupPhaseKind::CreatingCache,
                PHASE_CREATING_CACHE,
                "",
                "",
                None,
            ),
        );

        let builder = CacheBuilder::new(layout.clone())
            .language(&cache_language)
            .options(CacheOptions::default());
        let build = builder
            .build()
            .map_err(|error| format!("startup: CreateCache build failed: {error}"))?;
        replay_cache_status(
            &build.log.status,
            &mut wait_guard,
            &mut bar_guard,
            &mut outcome.progress_phases,
            options.progress_hook,
        );
        let report = build
            .write()
            .map_err(|error| format!("startup: CreateCache write failed: {error}"))?;
        outcome.caches_built = true;
        outcome.collection_refreshed = report.collection.is_some();
        outcome.cache_files_written = report.cache_files.clone();
        outcome.collection_path = report.collection.clone();
        for diagnostic in &build.log.diagnostics {
            if diagnostic.level == DiagnosticLevel::Warning {
                warnings.push(format!("cache: {}", diagnostic.message));
            }
        }

        wait_guard.set_left("");
        wait_guard.set_status(PHASE_GETTING_READY);
        wait_guard.set_right("");
        bar_guard.set_progress_start(100);
        emit_phase(
            &mut outcome.progress_phases,
            options.progress_hook,
            StartupPhase::new(
                StartupPhaseKind::GettingReady,
                PHASE_GETTING_READY,
                "",
                "",
                Some(100),
            ),
        );
        bar_guard.close();
        wait_guard.close();
    } else if layout.editor_files_dir.join("_tAll").is_dir() {
        // 43035–43042 fast path: `CreateCache.exe -c` (collection only; no
        // cache files are rewritten).
        let builder = CacheBuilder::new(layout.clone())
            .language(&cache_language)
            .mode(CacheMode::CollectionOnly);
        match builder.build() {
            Ok(build) => match build.write() {
                Ok(report) => {
                    outcome.collection_refreshed = report.collection.is_some();
                    outcome.collection_path = report.collection;
                }
                Err(error) => {
                    warnings.push(format!("cache: collection-only refresh failed: {error}"));
                }
            },
            Err(error) => {
                warnings.push(format!("cache: collection-only refresh failed: {error}"));
            }
        }
    } else {
        warnings.push(
            "cache: caches are intact but EditorFiles/_tAll is missing; skipped the collection.xml refresh"
                .to_owned(),
        );
    }

    // 43032: CACHEFILES(1) — quiet (`$QUIET = 1`) runtime cache files in Temp:
    // valid.cache (empty: INITVALIDASSETS runs at 43054), history.cache,
    // ignore.cache, the seven res/cache ID lists and modProdChains.cache.
    // CacheBuilder-owned files (including guids.cache) are preserved, not
    // rewritten. Runs before GETUSEDGUIDSFROMCACHE like the source.
    let startup_cache_files = cache_files_at_startup(&app_dir, options.resources);
    for warning in &startup_cache_files.warnings {
        warnings.push(format!("startup: {warning}"));
    }
    outcome.startup_cache_files = Some(startup_cache_files);

    // 43044: GETUSEDGUIDSFROMCACHE() — used-GUID safety set from
    // Temp/guids.cache (or GETUSEDGUIDS(0) fallback) + reserved IDs +
    // Temp/Docklands texts.
    let used_report = get_used_guids_from_cache_with(
        &app_dir,
        settings.language.text_file_name(),
        settings.base_guid,
    );
    for warning in &used_report.warnings {
        warnings.push(format!("startup: {warning}"));
    }
    outcome.used_guids = used_report.used_guids.clone();
    outcome.used_guids_report = Some(used_report);

    // 43048–43052: INSTALLINTRO() / UNINSTALLINTRO() (settings.intro,
    // intro_target_dir seam or the configured sandbox game folder).
    let (intro_installed, intro_skipped, intro_outcome) =
        run_intro_step(options, &settings, &app_dir, &game_dir, &mut warnings);
    outcome.intro_installed = intro_installed;
    outcome.intro_skipped = intro_skipped;
    outcome.intro_outcome = intro_outcome;

    // 43054: INITVALIDASSETS() — $ODICTVALIDASSETS from
    // EditorFiles\**\xml.list + EditorFiles\_tAll\*_MOD].xml.
    let texts = match GameTexts::load(&game_texts_path) {
        Ok(texts) => texts,
        Err(error) => {
            warnings.push(format!(
                "INITVALIDASSETS: cannot load UI texts {}: {error}; names fall back to GUIDs",
                game_texts_path.display()
            ));
            GameTexts::default()
        }
    };
    let valid_assets = init_valid_assets_for_startup(options, &app_dir, &texts);
    for warning in &valid_assets.warnings {
        warnings.push(format!("startup: {warning}"));
    }
    outcome.valid_assets = valid_assets;

    // INISAVE (43058) + `$G_FIRST_RUN` check (43059–43064).
    match settings.save(&app_dir) {
        Ok(_save) => outcome.settings_saved = true,
        Err(error) => warnings.push(format!("INISAVE failed: {error}")),
    }
    welcome_due = first_run_due_with_version(&app_dir, APP_VERSION);

    // 43065: LOADGLOBALIMAGES() — resolve the six `res` bitmaps (GDI handles
    // are created by the native menu controls that display them).
    let shipped_res = options.resources.res_dir.as_deref();
    let global_images = load_global_images(&app_dir.join("res"), shipped_res);
    for name in &global_images.missing {
        warnings.push(format!(
            "startup: LOADGLOBALIMAGES: {name} not found under {} or the read-only shipped res dir",
            app_dir.join("res").display()
        ));
    }
    outcome.global_images = global_images;

    // 43066–43071: $GSESSIONNAMES = "Pogobuckel's Paradise" + non-empty
    // res\sessions\names.txt lines.
    let session_names = load_session_names(&app_dir.join("res"), shipped_res);
    for warning in &session_names.warnings {
        warnings.push(format!("startup: {warning}"));
    }
    outcome.session_names = session_names.names;
    outcome.session_names_source = session_names.source;

    // 43072–43075: DirCopy global mods from <game>\mods into <app_dir>\new_mods.
    let global_mods = copy_global_mods(&game_dir, &app_dir, settings.modtool_first);
    for warning in &global_mods.warnings {
        warnings.push(format!("startup: global mod copy: {warning}"));
    }
    outcome.global_mods = global_mods;

    // 43076: FileCopy(EditorFiles\_lGlobalBuildMenu\org\*.*, ...).
    let global_build_menu = restore_global_build_menu_org(&app_dir);
    for warning in &global_build_menu.warnings {
        warnings.push(format!("startup: {warning}"));
    }
    outcome.global_build_menu = global_build_menu;

    splash_guard.close();
    sync_outcome(
        &mut outcome,
        &settings,
        texture_quality,
        welcome_due,
        warnings,
    );
    Ok(outcome)
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn sync_outcome(
    outcome: &mut StartupOutcome,
    settings: &Settings,
    texture_quality: TextureQuality,
    welcome_due: bool,
    warnings: Vec<String>,
) {
    outcome.settings = settings.clone();
    outcome.lang = ui_lang(&settings.language);
    outcome.game_language = settings.game_language.clone();
    outcome.texture_quality = texture_quality;
    outcome.welcome_due = welcome_due;
    outcome.warnings = warnings;
}

fn emit_phase(
    phases: &mut Vec<StartupPhase>,
    hook: Option<&dyn Fn(&StartupPhase)>,
    phase: StartupPhase,
) {
    if let Some(callback) = hook {
        callback(&phase);
    }
    phases.push(phase);
}

/// True when `path` lies inside the read-only shipped `ModTool_5.5/` tree
/// (the discovered `modtool_dir` or `<workspace>/ModTool_5.5`).
fn path_is_readonly_shipped(path: &Path, resources: &Resources) -> bool {
    if let Some(shipped) = &resources.modtool_dir
        && path_is_within(path, shipped)
    {
        return true;
    }
    if let Some(workspace) = &resources.workspace_root
        && path_is_within(path, &workspace.join("ModTool_5.5"))
    {
        return true;
    }
    false
}

/// Refuse any `app_dir` inside the shipped distribution tree.
fn guard_writable_app_dir(app_dir: &Path, resources: &Resources) -> Result<(), String> {
    if let Some(shipped) = &resources.modtool_dir
        && path_is_within(app_dir, shipped)
    {
        return Err(format!(
            "startup: refusing to use the read-only shipped tree {} as writable app_dir (resolved {})",
            shipped.display(),
            app_dir.display()
        ));
    }
    if let Some(workspace) = &resources.workspace_root {
        let distribution = workspace.join("ModTool_5.5");
        if path_is_within(app_dir, &distribution) {
            return Err(format!(
                "startup: refusing to use the read-only shipped tree {} as writable app_dir (resolved {})",
                distribution.display(),
                app_dir.display()
            ));
        }
    }
    Ok(())
}

fn path_is_within(path: &Path, base: &Path) -> bool {
    let absolute_path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let absolute_base = std::path::absolute(base).unwrap_or_else(|_| base.to_path_buf());
    absolute_path.starts_with(&absolute_base)
}

fn live_hwnd(hwnd: HWND) -> Option<HWND> {
    if !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 {
        Some(hwnd)
    } else {
        None
    }
}

fn legacy_template_list(app_dir: &Path) -> TemplateList {
    let sandbox = app_dir.join("res").join("used_templates.txt");
    if sandbox.is_file() {
        TemplateList::File(sandbox)
    } else {
        // Embedded shipped `res/used_templates.txt` (C# used
        // `..\res\used_templates.txt`; the port never writes into the shipped
        // tree and does not need to seed a sandbox copy).
        TemplateList::Bundled
    }
}

/// Cache layout rooted at the writable `app_dir`, with read-only fallbacks to
/// the shipped `res/` and `bin/include_texts.txt` for files the sandbox does
/// not carry (writes still go only below `app_dir`).
fn startup_cache_layout(app_dir: &Path, resources: &Resources, game_dir: &Path) -> CacheLayout {
    let mut layout = CacheLayout::from_app_root(app_dir);
    let sandbox_res_ready = layout.res_dir.join("templateGroups.xml").is_file()
        && layout.res_dir.join("unsupported.guid").is_file();
    if !sandbox_res_ready
        && let Some(res_dir) = &resources.res_dir
        && res_dir.join("templateGroups.xml").is_file()
        && res_dir.join("unsupported.guid").is_file()
    {
        layout.res_dir = res_dir.clone();
    }
    let used_templates_ready = layout
        .used_templates_path
        .as_ref()
        .is_some_and(|path| path.is_file());
    if !used_templates_ready && let Some(res_dir) = &resources.res_dir {
        let candidate = res_dir.join("used_templates.txt");
        if candidate.is_file() {
            layout.used_templates_path = Some(candidate);
        }
    }
    let include_texts_ready = layout
        .include_texts_path
        .as_ref()
        .is_some_and(|path| path.is_file());
    if !include_texts_ready && let Some(modtool_dir) = &resources.modtool_dir {
        let candidate = modtool_dir.join("bin").join("include_texts.txt");
        if candidate.is_file() {
            layout.include_texts_path = Some(candidate);
        }
    }
    if game_dir.join("mods").is_dir() {
        layout = layout.with_anno_dir(game_dir);
    }
    layout
}

fn open_progress_main(
    options: &StartupOptions<'_>,
    parent: Option<HWND>,
    main_text: &str,
    sub_text: &str,
    windows: &mut StartupWindows,
    warnings: &mut Vec<String>,
) -> ProgressGuard {
    let mut guard = ProgressGuard::default();
    let parent = parent.and_then(live_hwnd);
    let progress_options = ProgressOptions {
        kind: ProgressKind::Main,
        main_text: main_text.to_owned(),
        sub_text: sub_text.to_owned(),
        parent,
        position: None,
        editor_origin: None,
    };
    match ProgressOverlay::open(&progress_options, options.resources) {
        Ok(overlay) => {
            windows.progress.push(ProgressWindowRecord {
                kind: ProgressKind::Main,
                hwnd: overlay.hwnd() as isize,
            });
            guard.overlay = Some(overlay);
        }
        Err(error) => warnings.push(format!(
            "startup: progress overlay (F38) unavailable: {error}"
        )),
    }
    guard
}

fn replay_cache_status(
    statuses: &[StatusUpdate],
    wait: &mut WaitSplashGuard,
    bar: &mut ProgressGuard,
    phases: &mut Vec<StartupPhase>,
    hook: Option<&dyn Fn(&StartupPhase)>,
) {
    for update in statuses {
        if update.message == "OK" {
            continue;
        }
        let right = format!("{}/{}", update.current, update.total);
        let percent = (update.total > 0)
            .then(|| ((update.current.min(update.total) * 100) / update.total) as i32);
        let kind = match update.message.as_str() {
            PHASE_READ_TEXTS => StartupPhaseKind::ReadTextObjects,
            PHASE_CREATE_COLLECTION => StartupPhaseKind::CreateCollection,
            PHASE_GETTING_READY => StartupPhaseKind::GettingReady,
            _ => StartupPhaseKind::ModProgress,
        };
        wait.set_left(&update.owner);
        wait.set_status(&update.message);
        wait.set_right(&right);
        bar.set_progress_start(percent.unwrap_or(100));
        let phase = StartupPhase {
            kind,
            main_text: update.message.clone(),
            sub_text: update.owner.clone(),
            right_text: right,
            percent,
        };
        emit_phase(phases, hook, phase);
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

/// `DirRemove($APPTEMP, 1)` + `DirCreate($APPTEMP)` (42960–42961), limited to
/// `<app_dir>/Temp` and refusing link/reparse points.
fn purge_temp_dir(temp_dir: &Path) -> Result<(), String> {
    match fs::symlink_metadata(temp_dir) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                return Err(format!(
                    "refusing to purge link/reparse point {}",
                    temp_dir.display()
                ));
            }
            if !metadata.is_dir() {
                return Err(format!("{} is not a directory", temp_dir.display()));
            }
            fs::remove_dir_all(temp_dir)
                .map_err(|error| format!("cannot remove {}: {error}", temp_dir.display()))?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!("cannot read {}: {error}", temp_dir.display()));
        }
    }
    fs::create_dir_all(temp_dir)
        .map_err(|error| format!("cannot create {}: {error}", temp_dir.display()))
}

/// Resolve the `EditorFiles`-shaped source root for the standard `Temp` seeds
/// (`$G_APPDIR`, 38900). The explicit [`StartupOptions::seed_source_dir`] seam
/// wins; otherwise `<app_dir>/EditorFiles` when it carries any seed source
/// directory, else the read-only shipped `modtool_dir/EditorFiles`.
fn resolve_seed_source_dir(options: &StartupOptions<'_>, app_dir: &Path) -> Option<PathBuf> {
    if let Some(explicit) = &options.seed_source_dir {
        return Some(explicit.clone());
    }
    let sandbox = app_dir.join("EditorFiles");
    if SEED_SOURCE_DIRS
        .iter()
        .any(|name| sandbox.join(name).is_dir())
    {
        return Some(sandbox);
    }
    if let Some(modtool_dir) = &options.resources.modtool_dir {
        let shipped = modtool_dir.join("EditorFiles");
        if SEED_SOURCE_DIRS
            .iter()
            .any(|name| shipped.join(name).is_dir())
        {
            return Some(shipped);
        }
    }
    None
}

#[derive(Default)]
struct CopyTreeReport {
    files_copied: usize,
    warnings: Vec<String>,
}

/// `DirCopy(source, destination, 1)`: merge a directory tree into `destination`
/// (creating it, overwriting files), never following links/reparse points.
fn copy_dir_contents(source: &Path, destination: &Path) -> CopyTreeReport {
    let mut report = CopyTreeReport::default();
    copy_dir_contents_inner(source, destination, &mut report);
    report
}

fn copy_dir_contents_inner(source: &Path, destination: &Path, report: &mut CopyTreeReport) {
    let metadata = match fs::symlink_metadata(source) {
        Ok(metadata) => metadata,
        Err(error) => {
            report
                .warnings
                .push(format!("cannot read {}: {error}", source.display()));
            return;
        }
    };
    if is_link_or_reparse(&metadata) {
        report.warnings.push(format!(
            "refusing to copy through link/reparse point {}",
            source.display()
        ));
        return;
    }
    if !metadata.is_dir() {
        report.warnings.push(format!(
            "copy source is not a directory: {}",
            source.display()
        ));
        return;
    }
    match fs::symlink_metadata(destination) {
        Ok(destination_metadata) => {
            if is_link_or_reparse(&destination_metadata) {
                report.warnings.push(format!(
                    "refusing to copy into link/reparse point {}",
                    destination.display()
                ));
                return;
            }
            if !destination_metadata.is_dir() {
                report.warnings.push(format!(
                    "copy destination is not a directory: {}",
                    destination.display()
                ));
                return;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if let Err(error) = fs::create_dir_all(destination) {
                report
                    .warnings
                    .push(format!("cannot create {}: {error}", destination.display()));
                return;
            }
        }
        Err(error) => {
            report
                .warnings
                .push(format!("cannot read {}: {error}", destination.display()));
            return;
        }
    }
    let mut entries: Vec<_> = match fs::read_dir(source) {
        Ok(entries) => entries.filter_map(Result::ok).collect(),
        Err(error) => {
            report
                .warnings
                .push(format!("cannot list {}: {error}", source.display()));
            return;
        }
    };
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let from = entry.path();
        let to = destination.join(entry.file_name());
        let metadata = match fs::symlink_metadata(&from) {
            Ok(metadata) => metadata,
            Err(error) => {
                report
                    .warnings
                    .push(format!("cannot read {}: {error}", from.display()));
                continue;
            }
        };
        if is_link_or_reparse(&metadata) {
            report
                .warnings
                .push(format!("skipping link/reparse entry {}", from.display()));
            continue;
        }
        if metadata.is_dir() {
            copy_dir_contents_inner(&from, &to, report);
        } else if metadata.is_file() {
            if let Some(parent) = to.parent()
                && let Err(error) = fs::create_dir_all(parent)
            {
                report
                    .warnings
                    .push(format!("cannot create {}: {error}", parent.display()));
                continue;
            }
            match fs::copy(&from, &to) {
                Ok(_) => report.files_copied += 1,
                Err(error) => report.warnings.push(format!(
                    "cannot copy {} -> {}: {error}",
                    from.display(),
                    to.display()
                )),
            }
        }
    }
}

/// Standard `Temp` seeds (`_STARTUP` 42964–42985): `Population`, `Docklands`
/// (`RESTOREDOCKLANDS` + `RESTORETRADERS(-1)` + `RESTORETRIGGERS(-1)`) and
/// `Research` (`RESTORERESEARCH` file copies + `modgraphics` merges).
///
/// Each seed runs only when `<app_dir>/Temp/<name>` does not exist. Like the
/// source, the directory is created before copying; missing sources leave an
/// empty directory and are reported in `warnings` (never fabricated).
fn seed_temp_standard_data(
    app_dir: &Path,
    seed_source: Option<&Path>,
    settings: &Settings,
    paths: &AppPaths,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let temp_dir = paths.temp_dir();
    let mut seeded = Vec::new();

    // 42964–42968: Population.
    let population_dest = temp_dir.join(SEED_POPULATION);
    if !population_dest.exists() {
        if let Err(error) = fs::create_dir_all(&population_dest) {
            warnings.push(format!(
                "seed Population: cannot create {}: {error}",
                population_dest.display()
            ));
        } else {
            match seed_source {
                Some(source) => {
                    let source_dir = source.join(SEED_POPULATION);
                    if source_dir.is_dir() {
                        let copy = copy_dir_contents(&source_dir, &population_dest);
                        for warning in &copy.warnings {
                            warnings.push(format!("seed Population: {warning}"));
                        }
                        if copy.files_copied > 0 {
                            seeded.push(SEED_POPULATION.to_owned());
                        } else if copy.warnings.is_empty() {
                            warnings.push(format!(
                                "seed Population: source directory {} is empty",
                                source_dir.display()
                            ));
                        }
                    } else {
                        warnings.push(format!(
                            "seed Population: source directory not found: {}",
                            source_dir.display()
                        ));
                    }
                }
                None => warnings.push(format!(
                    "seed Population: no EditorFiles seed source available; {} left empty",
                    population_dest.display()
                )),
            }
        }
    }

    // 42969–42975: Docklands = RESTOREDOCKLANDS(), RESTORETRADERS(-1),
    // RESTORETRIGGERS(-1).
    let docklands_dest = temp_dir.join(SEED_DOCKLANDS);
    if !docklands_dest.exists() {
        if let Err(error) = fs::create_dir_all(&docklands_dest) {
            warnings.push(format!(
                "seed Docklands: cannot create {}: {error}",
                docklands_dest.display()
            ));
        } else {
            match seed_source {
                Some(source) => {
                    let trade_dir = source.join("TradeContractFeature");
                    if !trade_dir.is_dir() {
                        warnings.push(format!(
                            "seed Docklands: source directory not found: {} (RESTOREDOCKLANDS/RESTORETRADERS/RESTORETRIGGERS copied nothing)",
                            trade_dir.display()
                        ));
                    } else {
                        let config = DocklandsConfig::new(app_dir)
                            .with_source_dir(&trade_dir)
                            .with_workspace_dir(&docklands_dest)
                            .with_editor_files_dir(source)
                            .with_bonus_mod_docklands(settings.docklands_bonus)
                            .with_game_language(settings.game_language.clone());
                        let mut controller = DocklandsController::new(config);
                        let mut populated = false;
                        match controller.restore_docklands() {
                            Ok(outcome) => populated |= !outcome.files.is_empty(),
                            Err(error) => warnings
                                .push(format!("seed Docklands: RESTOREDOCKLANDS failed: {error}")),
                        }
                        match controller.restore_traders() {
                            Ok(outcome) => populated |= !outcome.files.is_empty(),
                            Err(error) => warnings.push(format!(
                                "seed Docklands: RESTORETRADERS(-1) failed: {error}"
                            )),
                        }
                        match controller.restore_triggers() {
                            Ok(outcome) => populated |= !outcome.files.is_empty(),
                            Err(error) => warnings.push(format!(
                                "seed Docklands: RESTORETRIGGERS(-1) failed: {error}"
                            )),
                        }
                        for warning in &controller.state().warnings {
                            warnings.push(format!("seed Docklands: {warning}"));
                        }
                        if populated {
                            seeded.push(SEED_DOCKLANDS.to_owned());
                        }
                    }
                }
                None => warnings.push(format!(
                    "seed Docklands: no EditorFiles seed source available; {} left empty",
                    docklands_dest.display()
                )),
            }
        }
    }

    // 42976–42985: Research = RESTORERESEARCH file copies + modgraphics merges.
    let research_dest = temp_dir.join(SEED_RESEARCH);
    if !research_dest.exists() {
        if let Err(error) = fs::create_dir_all(&research_dest) {
            warnings.push(format!(
                "seed Research: cannot create {}: {error}",
                research_dest.display()
            ));
        } else {
            match seed_source {
                Some(source) => {
                    let layout =
                        ResearchLayout::new(app_dir, &research_dest).with_editor_files(source);
                    let mut populated = false;
                    match restore_research(&layout, settings.research_bonus, false) {
                        Ok(report) => {
                            populated |= !report.copied_files.is_empty();
                            for warning in &report.warnings {
                                warnings.push(format!("seed Research: {warning}"));
                            }
                        }
                        Err(error) => {
                            warnings.push(format!("seed Research: RESTORERESEARCH failed: {error}"))
                        }
                    }
                    // 42983: Temp\Docklands\data\modgraphics -> modgraphics\data\modgraphics.
                    let docklands_modgraphics = docklands_dest.join("data").join("modgraphics");
                    if docklands_modgraphics.is_dir() {
                        let target = paths.modgraphics_dir().join("data").join("modgraphics");
                        let copy = copy_dir_contents(&docklands_modgraphics, &target);
                        for warning in &copy.warnings {
                            warnings
                                .push(format!("seed Research: Docklands modgraphics: {warning}"));
                        }
                        populated |= copy.files_copied > 0;
                    }
                    // 42984: Temp\Research\data\modgraphics -> modgraphics.
                    let research_modgraphics = research_dest.join("data").join("modgraphics");
                    if research_modgraphics.is_dir() {
                        let copy =
                            copy_dir_contents(&research_modgraphics, &paths.modgraphics_dir());
                        for warning in &copy.warnings {
                            warnings
                                .push(format!("seed Research: Research modgraphics: {warning}"));
                        }
                        populated |= copy.files_copied > 0;
                    }
                    if populated {
                        seeded.push(SEED_RESEARCH.to_owned());
                    }
                }
                None => warnings.push(format!(
                    "seed Research: no EditorFiles seed source available; {} left empty",
                    research_dest.display()
                )),
            }
        }
    }

    seeded
}

/// 42995: `FileCopy($APPRES & "cache\*.*", $APPTEMP & "*.*", 1)`.
///
/// Uses `<app_dir>/res/cache` when present, else the read-only shipped
/// `resources.res_dir/cache`; only direct regular files are copied, links are
/// skipped, existing files are overwritten. Returns the number of copied files.
fn copy_res_cache_seed(app_dir: &Path, resources: &Resources, warnings: &mut Vec<String>) -> usize {
    let sandbox_res = app_dir.join("res");
    let sandbox_cache = sandbox_res.join("cache");
    let cache_dir = if sandbox_cache.is_dir() {
        sandbox_cache
    } else if let Some(res_dir) = &resources.res_dir {
        let shipped_cache = res_dir.join("cache");
        if shipped_cache.is_dir() {
            shipped_cache
        } else {
            warnings.push(format!(
                "cache: res/cache not found under {} or {}; no standard cache files copied.",
                sandbox_res.display(),
                res_dir.display()
            ));
            return 0;
        }
    } else {
        warnings.push(
            "cache: res/cache not found (no res_dir discovered); no standard cache files copied."
                .to_owned(),
        );
        return 0;
    };
    let metadata = match fs::symlink_metadata(&cache_dir) {
        Ok(metadata) => metadata,
        Err(error) => {
            warnings.push(format!(
                "cache: cannot read {}: {error}",
                cache_dir.display()
            ));
            return 0;
        }
    };
    if is_link_or_reparse(&metadata) {
        warnings.push(format!(
            "cache: refusing to copy from link/reparse point {}",
            cache_dir.display()
        ));
        return 0;
    }
    if !metadata.is_dir() {
        warnings.push(format!("cache: {} is not a directory", cache_dir.display()));
        return 0;
    }
    let temp_dir = app_dir.join("Temp");
    let mut entries: Vec<_> = match fs::read_dir(&cache_dir) {
        Ok(entries) => entries.filter_map(Result::ok).collect(),
        Err(error) => {
            warnings.push(format!(
                "cache: cannot list {}: {error}",
                cache_dir.display()
            ));
            return 0;
        }
    };
    entries.sort_by_key(|entry| entry.file_name());
    let mut copied = 0usize;
    for entry in entries {
        let from = entry.path();
        let to = temp_dir.join(entry.file_name());
        let metadata = match fs::symlink_metadata(&from) {
            Ok(metadata) => metadata,
            Err(error) => {
                warnings.push(format!("cache: cannot read {}: {error}", from.display()));
                continue;
            }
        };
        if is_link_or_reparse(&metadata) {
            warnings.push(format!(
                "cache: skipping link/reparse entry {}",
                from.display()
            ));
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        if let Ok(destination_metadata) = fs::symlink_metadata(&to)
            && is_link_or_reparse(&destination_metadata)
        {
            warnings.push(format!(
                "cache: refusing to overwrite link/reparse point {}",
                to.display()
            ));
            continue;
        }
        match fs::copy(&from, &to) {
            Ok(_) => copied += 1,
            Err(error) => warnings.push(format!(
                "cache: cannot copy {} -> {}: {error}",
                from.display(),
                to.display()
            )),
        }
    }
    if copied == 0 && warnings.is_empty() {
        warnings.push(format!(
            "cache: no standard cache files found in {}",
            cache_dir.display()
        ));
    }
    copied
}

fn rda_unavailable_notice(game_dir: &Path) -> String {
    format!(
        "RDA extraction required: source_xml/assets.xml is missing and {}/data0.rda was not found (RDAEXTRACTFILE 43862–43923); raw assets and caches cannot be built without the Anno 1800 game data.",
        game_dir.join("maindata").display()
    )
}

fn latest_data_rda_name(game_dir: &Path) -> Option<String> {
    let maindata = game_dir.join("maindata");
    let mut best: Option<(u32, String)> = None;
    for entry in fs::read_dir(&maindata).ok()?.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some((0, number)) = archive_rank(&name) else {
            continue;
        };
        if best.as_ref().is_none_or(|(current, _)| number > *current) {
            best = Some((number, name));
        }
    }
    best.map(|(_, name)| name)
}

/// In-process `RDAEXTRACTFILE` (43862–43923): extract the winning live entries
/// of the game's `maindata` archive stack that match [`rda_extract_filter`]
/// into `<app_dir>/modgraphics/`, move the `.xml` boot files into a freshly
/// recreated `<app_dir>/source_xml/`, and convert UI `.dds` textures to `.png`
/// (in-process `DDSTOPNG` 74838–74874).
///
/// * `game_dir` must contain `maindata/data0.rda`; the archive stack is
///   resolved with `modtool_formats::game::discover_latest` (full load order,
///   later wins, tombstones honored).
/// * Reads are grouped per archive (`RdaArchive::open` + `RdaReader`) and
///   every output path is validated with `SafeRelativePath` below
///   `app_dir/modgraphics`; nothing is written outside the writable `app_dir`.
/// * `on_progress` receives the exact AutoIt/observed phase labels:
///   [`PHASE_RDA_EXTRACT`] (`Templates, properties, assets...` /
///   `Extracting from dataNN.rda`), [`PHASE_RDA_MODELS`] (`Models and icons...`
///   / `Extracting from RDAs... (n/m)`), [`PHASE_RDA_MOVING`] (`Moving files...`
///   at 25/50/75/100 %), and — when UI `.dds` files exist — `Creating Icons...`
///   / `Sorting files...` + `Converting icons to PNG...`.
pub fn extract_rda_sources(
    game_dir: &Path,
    app_dir: &Path,
    texture_quality: TextureQuality,
    on_progress: &mut dyn FnMut(&StartupPhase),
) -> Result<RdaExtractionReport, String> {
    let maindata = game_dir.join("maindata");
    if !maindata.join("data0.rda").is_file() {
        return Err(format!(
            "RDAEXTRACTFILE: {} not found",
            maindata.join("data0.rda").display()
        ));
    }
    let filter = rda_extract_filter(texture_quality);
    let load_order = archive_load_order(&maindata).map_err(|error| {
        format!(
            "RDAEXTRACTFILE: cannot list RDA archives in {}: {error}",
            maindata.display()
        )
    })?;
    let archives_by_name: BTreeMap<String, PathBuf> = load_order
        .iter()
        .filter_map(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| (name.to_ascii_lowercase(), path.clone()))
        })
        .collect();
    let latest_data = latest_data_rda_name(game_dir).unwrap_or_else(|| "data0.rda".to_owned());
    on_progress(&StartupPhase::new(
        StartupPhaseKind::ExtractRda,
        PHASE_RDA_EXTRACT,
        &format!("Extracting from {latest_data}"),
        "",
        None,
    ));

    let latest = discover_latest(&maindata).map_err(|error| {
        format!(
            "RDAEXTRACTFILE: cannot resolve the archive stack in {}: {error}",
            maindata.display()
        )
    })?;
    let mut selected: Vec<(&modtool_formats::game::LatestEntry, SafeRelativePath)> = Vec::new();
    for entry in &latest {
        if !rda_filter_matches(&entry.path, &filter) {
            continue;
        }
        let safe = SafeRelativePath::parse(&entry.path).map_err(|error| {
            format!(
                "RDAEXTRACTFILE: refusing unsafe archive path {:?}: {error}",
                entry.path
            )
        })?;
        selected.push((entry, safe));
    }
    let mut by_archive: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, (entry, _)) in selected.iter().enumerate() {
        by_archive
            .entry(entry.archive.to_ascii_lowercase())
            .or_default()
            .push(index);
    }

    // Progress steps: every data*.rda archive plus any non-data archive with a
    // selected winner, processed in descending load order (RDAExtract.exe
    // walks the stack from the highest dataN down to data0).
    let mut steps: Vec<String> = Vec::new();
    for path in &load_order {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let is_data = archive_rank(name).is_some_and(|(group, _)| group == 0);
        if is_data || by_archive.contains_key(&lower) {
            steps.push(name.to_owned());
        }
    }
    steps.reverse();
    let total_steps = steps.len().max(1);

    let modgraphics = app_dir.join("modgraphics");
    fs::create_dir_all(&modgraphics).map_err(|error| {
        format!(
            "RDAEXTRACTFILE: cannot create {}: {error}",
            modgraphics.display()
        )
    })?;
    let mut report = RdaExtractionReport {
        game_dir: game_dir.to_path_buf(),
        maindata: maindata.clone(),
        filter,
        matched_entries: selected.len(),
        ..RdaExtractionReport::default()
    };
    let mut step_done = 0usize;
    for archive_name in &steps {
        let lower = archive_name.to_ascii_lowercase();
        if let Some(indices) = by_archive.get(&lower) {
            let archive_path = archives_by_name.get(&lower).cloned().ok_or_else(|| {
                format!("RDAEXTRACTFILE: archive {archive_name} is missing from the load order")
            })?;
            let archive = RdaArchive::open(&archive_path).map_err(|error| {
                format!(
                    "RDAEXTRACTFILE: cannot open {}: {error}",
                    archive_path.display()
                )
            })?;
            let mut reader = archive.reader().map_err(|error| {
                format!(
                    "RDAEXTRACTFILE: cannot read {}: {error}",
                    archive_path.display()
                )
            })?;
            for index in indices {
                let (entry, safe) = &selected[*index];
                let bytes = reader.read_entry(entry.entry_index).map_err(|error| {
                    format!(
                        "RDAEXTRACTFILE: cannot read {:?} from {}: {error}",
                        entry.path,
                        archive_path.display()
                    )
                })?;
                let target = modgraphics.join(safe.as_path());
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|error| {
                        format!(
                            "RDAEXTRACTFILE: cannot create {}: {error}",
                            parent.display()
                        )
                    })?;
                }
                fs::write(&target, &bytes).map_err(|error| {
                    format!("RDAEXTRACTFILE: cannot write {}: {error}", target.display())
                })?;
                report.extracted_files += 1;
                report.extracted_bytes += bytes.len() as u64;
            }
            report.archives.push(archive_name.clone());
        }
        step_done += 1;
        let percent = ((step_done.min(total_steps) * 100) / total_steps) as i32;
        on_progress(&StartupPhase::new(
            StartupPhaseKind::ExtractRda,
            PHASE_RDA_MODELS,
            &format!("Extracting from RDAs... ({step_done}/{total_steps})"),
            "",
            Some(percent),
        ));
    }
    report.archives_scanned = steps.len();

    // Moving files... (43911–43920): recreate source_xml and move the XMLs out
    // of modgraphics\data\config\export\main\asset and modgraphics\data\config\gui.
    let source_xml = app_dir.join("source_xml");
    if source_xml.exists() {
        fs::remove_dir_all(&source_xml).map_err(|error| {
            format!(
                "RDAEXTRACTFILE: cannot clear {}: {error}",
                source_xml.display()
            )
        })?;
    }
    fs::create_dir_all(&source_xml).map_err(|error| {
        format!(
            "RDAEXTRACTFILE: cannot create {}: {error}",
            source_xml.display()
        )
    })?;
    on_progress(&StartupPhase::new(
        StartupPhaseKind::ExtractRda,
        PHASE_RDA_MOVING,
        "",
        "",
        None,
    ));
    let asset_dir = modgraphics
        .join("data")
        .join("config")
        .join("export")
        .join("main")
        .join("asset");
    let mut moved = move_xml_files(&asset_dir, &source_xml)?;
    on_progress(&StartupPhase::new(
        StartupPhaseKind::ExtractRda,
        PHASE_RDA_MOVING,
        "",
        "",
        Some(25),
    ));
    let gui_dir = modgraphics.join("data").join("config").join("gui");
    moved.extend(move_xml_files(&gui_dir, &source_xml)?);
    on_progress(&StartupPhase::new(
        StartupPhaseKind::ExtractRda,
        PHASE_RDA_MOVING,
        "",
        "",
        Some(50),
    ));
    on_progress(&StartupPhase::new(
        StartupPhaseKind::ExtractRda,
        PHASE_RDA_MOVING,
        "",
        "",
        Some(75),
    ));
    on_progress(&StartupPhase::new(
        StartupPhaseKind::ExtractRda,
        PHASE_RDA_MOVING,
        "",
        "",
        Some(100),
    ));
    moved.sort();
    report.moved_xml_files = moved;

    // DDSTOPNG (74838–74874): convert modgraphics\data\ui\**\*.dds to PNG in
    // process (no texconv.exe).
    let dds = run_ddstopng(&modgraphics.join("data").join("ui"), on_progress)?;
    report.dds_converted = dds.converted;
    report.dds_failures = dds.failures;
    report.dds_warnings = dds.warnings;
    Ok(report)
}

fn move_xml_files(from: &Path, to: &Path) -> Result<Vec<String>, String> {
    if !from.is_dir() {
        return Ok(Vec::new());
    }
    let mut files: Vec<PathBuf> = fs::read_dir(from)
        .map_err(|error| format!("RDAEXTRACTFILE: cannot list {}: {error}", from.display()))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort();
    let mut moved = Vec::with_capacity(files.len());
    for path in files {
        let Some(name) = path.file_name().map(|name| name.to_owned()) else {
            continue;
        };
        let target = to.join(&name);
        fs::rename(&path, &target).map_err(|error| {
            format!(
                "RDAEXTRACTFILE: cannot move {} to {}: {error}",
                path.display(),
                target.display()
            )
        })?;
        moved.push(name.to_string_lossy().into_owned());
    }
    Ok(moved)
}

#[derive(Debug, Default, PartialEq, Eq)]
struct DdsReport {
    converted: usize,
    failures: usize,
    warnings: Vec<String>,
}

fn collect_files_with_extension(
    dir: &Path,
    extension: &str,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = fs::read_dir(&current)
            .map_err(|error| format!("DDSTOPNG: cannot list {}: {error}", current.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|value| value.eq_ignore_ascii_case(extension))
            {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(())
}

fn run_ddstopng(
    ui_dir: &Path,
    on_progress: &mut dyn FnMut(&StartupPhase),
) -> Result<DdsReport, String> {
    let mut dds_files = Vec::new();
    collect_files_with_extension(ui_dir, "dds", &mut dds_files)?;
    if dds_files.is_empty() {
        return Ok(DdsReport::default());
    }
    let total = dds_files.len();
    on_progress(&StartupPhase::new(
        StartupPhaseKind::DdsToPng,
        PHASE_CREATING_ICONS,
        PHASE_SORTING_FILES,
        "",
        Some(0),
    ));
    for (index, path) in dds_files.iter().enumerate() {
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
            && let Some(base) = stem.strip_suffix("_0")
        {
            for level in 1..=4 {
                let sibling = path.with_file_name(format!("{base}_{level}.dds"));
                if sibling.is_file() {
                    let _ = fs::remove_file(&sibling);
                }
            }
        }
        let done = index + 1;
        if done % 50 == 0 || done == total {
            let percent = ((done * 100) / total) as i32;
            on_progress(&StartupPhase::new(
                StartupPhaseKind::DdsToPng,
                PHASE_CREATING_ICONS,
                PHASE_SORTING_FILES,
                "",
                Some(percent),
            ));
        }
    }

    let mut remaining = Vec::new();
    collect_files_with_extension(ui_dir, "dds", &mut remaining)?;
    let total = remaining.len();
    on_progress(&StartupPhase::new(
        StartupPhaseKind::DdsToPng,
        PHASE_CREATING_ICONS,
        PHASE_CONVERTING_ICONS,
        "",
        Some(0),
    ));
    let mut report = DdsReport::default();
    if total == 0 {
        on_progress(&StartupPhase::new(
            StartupPhaseKind::DdsToPng,
            PHASE_CREATING_ICONS,
            PHASE_CONVERTING_ICONS,
            "",
            Some(100),
        ));
        return Ok(report);
    }
    for (index, path) in remaining.iter().enumerate() {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned();
        let parent = path.parent().unwrap_or(ui_dir);
        match fs::read(path) {
            Ok(bytes) => match decode_dds_png(&bytes, 0) {
                Ok(png) => {
                    let png_name = match stem.strip_suffix("_0") {
                        Some(base) => format!("{base}.png"),
                        None => format!("{stem}.png"),
                    };
                    let target = parent.join(png_name);
                    match fs::write(&target, &png) {
                        Ok(()) => {
                            let _ = fs::remove_file(path);
                            report.converted += 1;
                        }
                        Err(error) => {
                            report.failures += 1;
                            report.warnings.push(format!(
                                "DDSTOPNG: cannot write {}: {error}",
                                target.display()
                            ));
                        }
                    }
                }
                Err(error) => {
                    report.failures += 1;
                    report.warnings.push(format!(
                        "DDSTOPNG: cannot decode {}: {error}",
                        path.display()
                    ));
                }
            },
            Err(error) => {
                report.failures += 1;
                report
                    .warnings
                    .push(format!("DDSTOPNG: cannot read {}: {error}", path.display()));
            }
        }
        let done = index + 1;
        if done % 50 == 0 || done == total {
            let percent = ((done * 100) / total) as i32;
            on_progress(&StartupPhase::new(
                StartupPhaseKind::DdsToPng,
                PHASE_CREATING_ICONS,
                PHASE_CONVERTING_ICONS,
                "",
                Some(percent),
            ));
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rda_filter_terms_match_observed_autoit() {
        let good = rda_extract_filter(TextureQuality::Good);
        assert!(good.starts_with(RDA_BOOT_FILTER));
        assert!(good.contains("graphics+_2.dds;"));
        assert!(good.contains(
            "graphics+.rdm;graphics+.bfg;graphics+.prp;graphics+.fc;graphics+.cfg;graphics+.ifo;"
        ));
        assert!(good.ends_with(
            "ui/2kimages/main+3rd+.dds;ui/2kimages/main+ai_+.dds;ui/2kimages/main+ico+.dds;ui/2kimages/main+item_+.dds"
        ));

        let none = rda_extract_filter(TextureQuality::NoTextures);
        assert!(!none.contains("graphics+_"));
        assert!(!none.contains(".rdm"));
        assert!(none.contains("graphics+.cfg;graphics+.ifo;"));

        let filter = rda_extract_filter(TextureQuality::Bad);
        assert!(rda_filter_matches(
            "data/config/gui/texts_english.xml",
            &filter
        ));
        assert!(rda_filter_matches(
            "data/config/export/main/asset/assets.xml",
            &filter
        ));
        assert!(rda_filter_matches(
            "data/config/export/main/asset/assets.xml.checksum",
            &filter
        ));
        assert!(rda_filter_matches(
            "data/graphics/models/ship_4.dds",
            &filter
        ));
        assert!(rda_filter_matches(
            "data/ui/2kimages/main/3dicons/icon_3rd.dds",
            &filter
        ));
        assert!(!rda_filter_matches(
            "data/graphics/models/ship_2.dds",
            &filter
        ));
        assert!(rda_filter_matches(
            "data/graphics/x.cfg",
            &rda_extract_filter(TextureQuality::NoTextures)
        ));

        // Negation fix: `!term` excludes matches (the legacy code tested
        // for the literal "!term" and never excluded anything).
        let custom = "graphics+!.dds;data/config/gui/texts";
        assert!(!rda_filter_matches("data/graphics/x.dds", custom));
        assert!(rda_filter_matches("data/graphics/x.rdm", custom));
        assert!(rda_filter_matches(
            "data/config/gui/texts_german.xml",
            custom
        ));
    }

    #[test]
    fn ui_lang_maps_only_german_to_german() {
        assert_eq!(ui_lang(&Language::German), Lang::German);
        assert_eq!(ui_lang(&Language::English), Lang::English);
        assert_eq!(ui_lang(&Language::French), Lang::English);
    }
}
