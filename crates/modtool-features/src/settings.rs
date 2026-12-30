//! AutoIt settings, `AssetEditor.ini`, first-run, registry, About/help and
//! global start-options backend.
//!
//! This module is a direct port of the `settings-ini-firstrun` area of
//! `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5, SHA-256
//! `0D2723C6…EF22F716`). The 5.55 delta changes only `$G_VERSION`
//! (`"24.10.2022"` → `"12.11.2022"`, `5.55.delta.diff` line 38452), so the
//! functions themselves are identical in both releases. The module contains
//! the complete non-GUI behaviour: configuration schema and encoding,
//! first-run/welcome state, registry-based game-path discovery, user/base
//! GUID handling, auto-install confirmation, intro-mod maintenance, the
//! local help/anchor model, global start-options state and XML, and the
//! About maintenance actions. Window creation, controls, dialogs and the
//! message loops stay in the GUI crate; see "GUI-only remainder" below.
//!
//! # Source map
//!
//! Line numbers refer to `_research/autoit/AssetEditor.decoded.au3`.
//!
//! | AutoIt function | Lines | Rust API |
//! |---|---|---|
//! | `SHOWFIRSTRUN` | 54998–55007 | [`show_first_run`], [`write_welcome_marker`], [`first_run_due`], [`WelcomeMarker`] |
//! | `LANGVALID` | 55008–55054 | [`validate_base_guid_input`], [`lang_valid_first_run`], [`lang_valid_settings`], [`FirstRunValidation`] |
//! | `INISAVE` | 55055–55107 | [`Settings::render_ini`], [`Settings::save`], [`Settings::save_file`] |
//! | `INILOAD` | 55108–55397 | [`Settings::load`], [`Settings::parse`], [`AppPaths`], [`FirstRunSetup`], [`resolve_game_path`] |
//! | `GETUSERGUID` | 55898–55943 | [`UserGuidPrompt`], [`validate_user_guid_input`], [`next_free_guid`] |
//! | `ASKAUTOINSTALL` | 58842–58849 | [`ask_auto_install`], [`resolve_auto_install`], [`AutoInstallDecision`] |
//! | `EXITAPP` | 61313–61323 | [`prepare_exit`], [`ExitPlan`], [`mark_app_running`] |
//! | `SELECTANNOPATH` | 64903–64914 | [`apply_selected_anno_path`], [`is_valid_game_folder`], [`AnnoPathSelection`] |
//! | `UPDATEGLOBALLV` | 64923–64935 | [`update_global_lv`], [`CargoEditor`], [`GlobalSwitchState::update_list_cargo`] |
//! | `RESETGLOBAL` | 64936–64956 | [`reset_global`], [`GlobalSwitchState::reset`], [`GlobalSwitchState::default`] |
//! | `UPDATEGLOBAL` | 64957–65027 | [`update_global`], [`load_global_start`], [`max_good_transfer_amount`] |
//! | `UPDATEMAINTENANCE` | 65028–65043 | [`update_maintenance`], [`TAllAssets::ship_maintenance`] |
//! | `CREATEGLOBALGUI` | 65044–65471 | [`GlobalSwitchState::to_modops_xml`], [`GlobalSwitchState::write_mod`], [`GLOBAL_FUND_FIELDS`], [`GLOBAL_REGION_TOGGLES`], [`FleetKind`] |
//! | `CREATEABOUTGUI` | 65472–65743 | [`AboutInfo`], [`AboutToggle`], [`ABOUT_ACTIONS`], [`Settings::select_user`], [`Settings::adjust_base_guid`], [`execute_maintenance`], [`execute_underscore_mods`], [`execute_release_unused_guids`] |
//! | F44 maintenance buttons | 65624–65731 | `$BTREEXTRACT` → [`MaintenanceAction::ReextractData`]; `$BTPURGECACHE` → [`MaintenanceAction::ClearCache`]; `$BTPURGECACHE2` → [`MaintenanceAction::ClearCacheAndModels`]; `$BTRELEASEGUIDS` → [`execute_release_unused_guids`]; `$CMODTOOLFIRST` → [`execute_underscore_mods`]. `CREATEABOUTGUI` has no `FIXMODTAGS`/`FIXBUILDMENUS`/`RESTOREGLOBALMENUS`/`CREATETEMPMENU`/`CLEANUP` buttons (`FIXMODTAGS` 43360 and `FIXBUILDMENUS` 54502 have no call site; `CLEANUP` 43318 runs from `_STARTUP` 42994). |
//! | `RELEASEUNUSEDGUIDS` / `RELEASEUNUSEDGUIDS_XMLGET` | 47921–47996 | [`execute_release_unused_guids`], [`ReleaseUnusedGuidsOutcome`] (uses `crate::guid::release_unused_guids` + `Temp\guids.cache`) |
//! | `UNDERSCOREMODS` / `_UNDERSCOREMODS` | 47997–48064 | [`execute_underscore_mods`], [`UnderscoreModsOutcome`] (uses `crate::modmanager::underscore_mods`) |
//! | `CREATETEMPMENU` / `UPDATEBUILDMENUS` / `UPDATEMENUPREVIEW` | 67457–67471 / 74393–74476 / 67215–67414 | [`create_temp_menu`], [`TempMenuOutcome`] (uses `crate::buildmenu::update_build_menus` + [`BuildMenuEditor`]) |
//! | `RELOADAPP` | 65744–65749 | [`prepare_restart`], [`RestartPlan`] |
//! | `INFOBOX` | 68268–68274 | [`HelpViewer::inbox`], [`resolve_help_file`] |
//! | `HIDEHTML`, `CHECKHTML`, `SHOWVIDEO`, `INITHTML`, `SHOWHTML`, `CHECKERROR` | 68275–68443 | [`HelpViewer`], [`HelpAnchor`], [`HelpControl`], [`HelpCommand`], [`HelpTarget`], [`check_error`] |
//! | `INSTALLINTRO`, `UNINSTALLINTRO` | 74484–74494 | [`install_intro`], [`uninstall_intro`], [`set_intro`], [`apply_intro_setting`] |
//! | `_STARTUP` config steps | 42903–43082 | [`mark_app_running`], [`apply_intro_setting`], [`first_run_due`], [`should_show_setup`] |
//! | `CACHEINTACT` version test | 43323–43329 | [`first_run_due_with_version`], [`APP_VERSION`] |
//! | `GETFREEGUID` (helper) | 57401–57410 | [`next_free_guid`] |
//! | `FILENAMEFROMID` (helper) | 48385–48413 | [`TAllAssets::find_asset_file`] |
//! | `BEAUTIFYXML` / `BeautifyXML.exe` | 44109–44130 | [`GlobalSwitchState::to_modops_xml`] reproduces the final `.NET XmlDocument.Save` bytes (probed against .NET Framework: `<?xml version="1.0"?>`, CRLF, two-space indent, no BOM, `<X />` for empty elements) |
//!
//! Global defaults come from the top-level declarations at 38377–38499 /
//! 38541–38601, the `_STARTUP` `$G_LF_*` block at 43025–43030, and the
//! `INILOAD` prologue at 55109–55134. The effective defaults are documented
//! on every [`Settings`] field.
//!
//! # AssetEditor.ini schema, encoding and observed first-run contract
//!
//! `INISAVE` rewrites the whole file in a fixed order. [`Settings::render_ini`]
//! emits the 44 legacy keys in the original order. The two keys this port
//! made round-trip (`deepscan`, `intro`) are appended only when they differ
//! from the original effective default (`true`/`1`), followed by preserved
//! unknown lines and the `<users>` block. A default/first-run configuration
//! therefore has the exact original 47-line shape: no BOM, CRLF after every
//! line including `</users>`, and 923 bytes for the observed first-run values
//! (`_research/original-run/restart/state/AssetEditor.ini`: defaults plus the
//! sandbox `gamepath`, `screenX=2587`, `screenY=27`). The exit snapshot
//! (`AssetEditor.ini-final`, 924 bytes) differs only in
//! `lang_gui=0`/`lang=english`/`appmode=6`/`screenX=2633`/`screenY=73`/
//! `autoinstallmodels=1` and round-trips byte-for-byte. `Settings::save`
//! writes whatever values the [`Settings`] struct holds; propagating editor
//! session changes (`appmode`, coordinates, language, last_* selections) and
//! calling save on exit is the caller's job, so a port session that never
//! updates `app_mode` keeps `appmode=1` instead of the observed exit value
//! `appmode=6`.
//!
//! AutoIt writes ANSI (`FileOpen(..., 2)`), which on the historical German
//! target is Windows-1252. The port reads UTF-8 with/without BOM, UTF-8, or
//! Windows-1252 (in that order); the detected encoding is remembered and
//! preserved on save. A value that cannot be represented in Windows-1252
//! (for example a Cyrillic user name) upgrades the file to UTF-8 instead of
//! losing data. ASCII files are detected as UTF-8, which is byte-identical
//! for ASCII. Writes are staged to a temporary sibling and renamed, so a
//! crash or full disk cannot truncate the existing configuration.
//!
//! # First-run marker and crash marker contract
//!
//! `SHOWFIRSTRUN` (54998–55007) writes `no_welcome` as three CRLF-terminated
//! lines in **UTF-8 without BOM**: `$G_VERSION` (`24.10.2022`), the German
//! hint and the English hint. For [`APP_VERSION`] that is exactly 109 bytes
//! (`ö` in `Lösch` is `C3 B6`), matching the observed
//! `restart/state/no_welcome`. [`write_welcome_marker`] / [`show_first_run`]
//! reproduce those bytes. `Temp\app_running` ([`mark_app_running`]) is the
//! exact 16-byte ASCII text `app is running\r\n` (observed 16 B), and
//! `EditorFiles\_tAll\_done` is written by the startup orchestrator as the
//! 6-byte `done\r\n` (observed 6 B; see `modtool-gui::startup`).
//!
//! Scalar keys are matched **exactly**, case-insensitively, after trimming
//! key/value whitespace (the old parser used `StringInStr`, so any line
//! *containing* a key matched and order decided which key won). Values keep
//! everything after the first `=`. Unknown keys, comments (`#`/`;`) and bare
//! lines are preserved verbatim after the known keys. Malformed known values
//! fall back to the effective default and are reported in
//! [`SettingsLoadReport::warnings`].
//!
//! The `<users>` block maps `user=base_guid`. It is parsed until
//! `</users>` or EOF. Entries are split at the **last** `=` so user names may
//! contain `=`; names are deduplicated case-insensitively (last GUID wins,
//! first spelling/position kept). Empty names, non-numeric GUIDs and GUIDs
//! outside `1400000000..=2100000000` are not dropped: they are preserved
//! verbatim in [`Settings::extra_user_lines`] and reported. The current
//! user's mapping is always kept equal to the scalar `base_guid`
//! ([`Settings::normalize_users`]).
//!
//! `use_cache` is now loaded and `deepscan`/`intro` are persisted only when
//! non-default; see the deviations below.
//!
//! # First-run flow
//!
//! * [`Settings::load`] reports `existed == false` when `AssetEditor.ini` is
//!   missing. [`should_show_setup`] reproduces `$FILE = -1 Or ISPRESSED(11)`
//!   (Ctrl held forces the dialog even with a config, 55258).
//! * [`FirstRunSetup`] holds the language/path/user/base-GUID/texture-quality
//!   dialog state. The registry is read through the injectable
//!   [`RegistryLookup`] trait; the crate has no `windows-sys` dependency. A
//!   fresh setup resolves `MODTOOL_GAME_PATH` → registry `InstallDir` →
//!   `C:\Games\Anno 1800`; an existing config keeps its `gamepath` when the
//!   dialog is forced with Ctrl.
//! * [`FirstRunSetup::apply`] produces the [`FirstRunStarted`] result whose
//!   [`FirstRunStarted::settings`] the "Start" button saves (55333–55351);
//!   [`FirstRunStarted::texture_quality`] is the `-c` value for the RDA
//!   extraction that follows and is not persisted, exactly like
//!   `$G_TEXTURE_QUALITY` (38285, 55336–55348).
//! * The welcome screen is a separate version marker: [`first_run_due`]
//!   compares the first line of `no_welcome` with [`APP_VERSION`] and
//!   [`show_first_run`] writes the marker and resolves `#welcome`.
//! * [`Settings::window_origin`] reproduces `INILOAD` 55252–55257: when
//!   either `screenX` or `screenY` is `-1`, the 1600×692 main window is
//!   centred on the supplied desktop size.
//!
//! # Global start options
//!
//! [`GlobalSwitchState`] models the controls of `CREATEGLOBALGUI`
//! (65044–65471). [`reset_global`]/[`GlobalSwitchState::default`] are
//! `RESETGLOBAL`; [`update_global`]/[`load_global_start`] are the read side
//! of `UPDATEGLOBAL`; [`update_global_lv`] is `UPDATEGLOBALLV`;
//! [`update_maintenance`] is `UPDATEMAINTENANCE`; and
//! [`GlobalSwitchState::write_mod`] is the `$BTSAVE` branch: it writes
//! `mods/<sorter>0GlobalStart/modtool.tag` (`[ModTool]` / `StartOptions`) and
//! a `<ModOps>` `assets.xml` whose formatting matches the original
//! `MSXML + BeautifyXML.exe` result. The maximum cargo slot comes from the
//! sibling `0Global` mod (`Normal/MaxGoodTransferAmount`, default 50).
//!
//! # Deliberate deviations (original defects fixed)
//!
//! 1. **`use_cache` was never read** (saved at 55067, used at 61317 via a
//!    hard-coded `"1"`). It is now loaded as a boolean and
//!    [`prepare_exit`] only requests cache writing when enabled.
//! 2. **`deepscan` was read-only** (55172–55173, no `INISAVE` line). It is
//!    now saved, but only when `false`: the default (`true`) is omitted so
//!    the rewritten file stays byte-identical to the original 44-key
//!    `INISAVE` output.
//! 3. **`G_INTRO` was not persisted** (38487, 65677–65684, no INI key), so
//!    every launch reinstalled the intro. A new `intro` key stores it (also
//!    only when `false`, i.e. non-default), and
//!    [`set_intro`]/[`apply_intro_setting`] keep the flag and the game files
//!    in sync.
//! 4. **`<users>` parsing** split on *every* `=` (`StringSplit`, 55237), so
//!    a user name containing `=` was silently dropped; duplicate spellings
//!    differed by case in `Scripting.Dictionary` and were written twice.
//!    Entries are now split at the last `=` and deduplicated
//!    case-insensitively. Malformed entries are preserved, not dropped.
//! 5. **User mapping drift.** `INILOAD` pre-added the default user
//!    `Pogobuckel → 1400000000` (55128), so a first run with another name
//!    wrote a ghost user and omitted the real one; the About dialog only
//!    added a mapping when the user did not exist (65737), so editing an
//!    existing user's base GUID left its mapping stale. The current user's
//!    mapping is now always reconciled with `base_guid`, and first-run apply
//!    replaces the synthetic default mapping.
//! 6. **INILOAD key matching** used case-insensitive substring tests in a
//!    fixed order; a key such as `not_lang=` or a value containing a key
//!    name could overwrite another setting. Matching is exact.
//! 7. **INILOAD language fallback mutated the persisted language** when the
//!    text file was missing (55202–55204), losing the user's choice if the
//!    file appeared later (e.g. after extraction). `game_language` now keeps
//!    the configured value; [`Settings::effective_game_language`] resolves
//!    the fallback at use time (English, matching `translation.rs`, never
//!    German as the old code did).
//! 8. **INILOAD trailing-line assignment** (55248–55249) was unreachable
//!    dead code (after EOF, `FileReadLine` errors again). It is not ported;
//!    a bare trailing line is preserved as an unknown line and never
//!    overwrites `gamepath`.
//! 9. **Malformed values**: out-of-range `lang_gui` could index past the
//!    language tables, non-numeric values relied on AutoIt `Int()` coercion,
//!    and `base_guid` was never validated on load. Invalid values now fall
//!    back to documented defaults with a warning. Booleans additionally
//!    accept `true/false/yes/no/on/off`.
//! 10. **`LANGVALID` accepted non-decimal 10-character strings** such as
//!     `14000abc00` because `Int()` stops at the first non-digit. Base GUID
//!     input must now be exactly 10 ASCII digits within
//!     `1400000000..=2100000000` after the legacy 10-character truncation.
//!     Leading/trailing whitespace is trimmed before truncation (AutoIt
//!     counted it and could truncate a valid GUID).
//! 11. **`SELECTANNOPATH` / first-run path**: the registry result was used
//!     even when empty and replaced a configured `gamepath` when Ctrl forced
//!     the dialog (55274). Empty registry values are rejected, and an
//!     existing configuration keeps its own path.
//! 12. **`GETUSERGUID` leaked reservations**: the default GUID from
//!     `GETFREEGUID` was added to `$G_USEDGUIDS` immediately; Cancel popped
//!     the last array element (not necessarily that GUID), while a manually
//!     typed GUID was never added. [`UserGuidPrompt`] computes the free
//!     default without reserving it and reports the accepted GUID so the
//!     caller reserves exactly the accepted value.
//! 13. **`ASKAUTOINSTALL` had a stuck install flag**: with auto-install off,
//!     a NO answer left `$GINSTALLFLAG` untouched (so a previously checked
//!     "Save & Install" installed anyway). [`AutoInstallDecision`] is an
//!     explicit decision; declining yields `install = false`, `install_flag = 0`.
//! 14. **`EXITAPP`/`RELOADAPP` cache and cleanup**: `EXITAPP` compared a
//!     hard-coded string and `RELOADAPP` skipped `CACHEFILES` entirely and
//!     launched the old `AssetEditor.exe` without waiting (65744–65749).
//!     Both plans now request cache writing when `use_cache` is enabled;
//!     restarting is the caller's job — `app::run` rebuilds the engine
//!     in-process via `AboutOutcome`/`apply_about_outcome` — never a spawn
//!     of the legacy executable.
//! 15. **`CREATEABOUTGUI` GUID spinner** capped increment at
//!     `HIGHEST - 1000` (65655), so `2100000000` or values above
//!     `2099999000` could jump *down*. [`Settings::adjust_base_guid`] clamps
//!     to `2100000000`/`1400000000`.
//! 16. **Intro copy/removal** ignored missing source directories and only
//!     checked whether the destination `assets.xml` existed (74484–74494),
//!     so a partially copied or stale intro mod was never repaired.
//!     [`install_intro`] validates the source, repairs unless both the mod
//!     assets and `intro_vid.bik` are present, and never follows symlinks.
//! 17. **Global start options** (65044–65471): empty `<Ships/>` was not
//!     distinguished from an absent fleet (`_XMLGETVALUE` returned -1), so
//!     clearing a fleet and saving restored the defaults on the next open;
//!     cargo amounts were raw strings that could become non-numeric XML;
//!     duplicate cargo GUIDs were merged by mutating the split array; and
//!     `$BTRESET` left the 8 cargo edit buttons stale. The typed port
//!     overrides a fleet whenever its ModOp exists (even with zero ships),
//!     validates/sanitises cargo, merges duplicates deterministically
//!     (first-seen order, summed amounts), and exposes the cargo editor so
//!     the GUI can clear it on reset.
//! 18. **`UPDATEMAINTENANCE` / `FILENAMEFROMID`** relied on unspecified
//!     wildcard order and only ever added the first `<Maintenance>` value.
//!     [`TAllAssets`] uses a deterministic sorted lookup (preferring plain
//!     files, `_MOD].xml` only when requested) and reads the first value of
//!     the first `ShipMaintenance`, matching the `$VAL[1]` access.
//! 19. **`UPDATEGLOBAL` fleet merging** combined XPath positional indexes
//!     across all matching ModOps. Multiple matching ModOps are now
//!     concatenated in document order.
//! 20. **Help**: `BTHELPGLOBAL` (65059) was created but never handled; the
//!     port exposes [`GLOBAL_HELP_ANCHOR`] (`#startoptions`, which exists in
//!     the shipped help HTML) for it. `SHOWFIRSTRUN` used the current
//!     language's HTML without the German fallback that `INFOBOX` used;
//!     both now resolve through [`resolve_help_file`]. The shipped
//!     `html/Ger` directory is found even on case-sensitive filesystems.
//! 21. **`G_FIRST_RUN`/`no_welcome` errors** were ignored by `SHOWFIRSTRUN`.
//!     The marker write is now atomic and reported.
//! 22. **Unknown and malformed configuration content** is preserved instead
//!     of being discarded by the next full rewrite: unknown scalar keys,
//!     comments, bare lines and malformed `<users>` lines round-trip in
//!     [`Settings::extra_lines`] / [`Settings::extra_user_lines`].
//! 23. **`UNDERSCOREMODS` orchestration** (47997–48002): previously only the
//!     toggle flag was ported. [`execute_underscore_mods`] now runs the
//!     mod-manager backend over `<game>\mods` and `<app>\new_mods` (the two
//!     roots the source scans) and returns the full [`UnderscoreReport`]
//!     (renamed, unchanged, conflicts, rejected, hidden, without tag).
//!     `DirMove` failures that the source silently ignored are reported as
//!     conflicts/rejections/errors, and paths inside the read-only shipped
//!     distribution are refused with [`SettingsError::ShippedTree`].
//! 24. **`RELEASEUNUSEDGUIDS` orchestration** (47921–47996):
//!     [`execute_release_unused_guids`] builds the "before" registry from
//!     `Temp\guids.cache` plus the legacy reservations and Docklands texts
//!     (`GETUSEDGUIDSFROMCACHE` / `GETUSEDGUIDS`), rescans the three source
//!     sets through `crate::guid::release_unused_guids` and persists the
//!     rebuilt used-GUID list atomically to `<app>\Temp\guids.cache`
//!     immediately (the source only updated the in-memory `$G_USEDGUIDS` and
//!     waited for `CACHEFILES` at exit). The reported count is the number of
//!     GUIDs actually released, not `max(0, $BEFORE - $AFTER)` which could
//!     report 0 while GUIDs were released and new ones discovered in the
//!     same rescan. The function never edits ModOps files or deletes mods:
//!     the AutoIt function has no such side effect.
//! 25. **`CREATETEMPMENU` orchestration** (67457–67471):
//!     [`create_temp_menu`] refreshes the working build-menu and population
//!     databases (`UPDATEBUILDMENUS` via `crate::buildmenu::update_build_menus`)
//!     and, when a `menu_id` is given, loads that menu into the 15-slot
//!     preview (`UPDATEMENUPREVIEW` data part via [`BuildMenuEditor`]).
//!     Painting the preview buttons and the progress / "This takes a long
//!     time" prompt stay in the GUI layer.
//!
//! # GUI-only remainder (not in this module)
//!
//! * Windows/dialogs and their message loops: the first-run language/setup
//!   dialog (`INILOAD` 55258–55388), `CREATEGLOBALGUI` (65044–65471),
//!   `CREATEABOUTGUI` (65472–65743), `INITHTML` (68345–68422) and the
//!   `INFOBOX` window. The metadata they need (labels, defaults, switch
//!   states, actions, anchors, window sizes) is exposed here.
//! * Embedded Internet Explorer (`$OIE`, `Shell.Explorer`, `_IENavigate`,
//!   `_IEAction`, `CHECKERROR`) is not ported. [`HelpViewer`] resolves the
//!   local HTML file (with the German fallback), fragments and file URLs,
//!   and models the toolbar commands so the GUI can use a WebView or the
//!   system browser. `SHOWVIDEO($WEBURL)` becomes [`HelpCommand::OpenUrl`];
//!   no network or shell call is made here.
//! * `BTHELP*` buttons, colour/state changes, list views, file pickers and
//!   YES/NO prompts: the caller passes a confirmation closure to
//!   [`ask_auto_install`], calls [`execute_maintenance`] only after its own
//!   confirmation, and performs the dialog for `ChooseEditor`.
//! * The actual `CACHEFILES` cache writer, `KILLWATCHDOG`, GDI+/cursor
//!   shutdown, `HIDEHISTORY`, and process exit remain in the GUI/cache
//!   layers. [`ExitPlan::write_caches`] and [`RestartPlan::write_caches`] say
//!   whether cache writing is required; the restart itself is handled by
//!   `modtool-gui`: `app::run` consumes the F44 `AboutOutcome` via
//!   `apply_about_outcome` and rebuilds the engine in-process (no re-exec of
//!   the legacy executable).
//! * Startup crash recovery (`_STARTUP` 42958–42963: "ModTool has crashed...
//!   Purging cache now." and the `Temp` purge prompt) remains in the startup
//!   orchestrator; it can use [`app_running_marker_present`] and
//!   [`mark_app_running`], and [`clear_app_running`] is called by exit and
//!   restart plans.
//! * `RELEASEUNUSEDGUIDS` / `UNDERSCOREMODS` / `CREATETEMPMENU` orchestration
//!   lives here ([`execute_release_unused_guids`], [`execute_underscore_mods`],
//!   [`create_temp_menu`]); the GUI wires the F44 buttons in
//!   `modtool-gui::settings_ui`, and `AboutAction::ReleaseUnusedGuids` keeps
//!   `AboutExecution::Delegated` because the rescan itself is implemented by
//!   `crate::guid`.
//! * `$GINTRO`/`INSTALLINTRO` process start hook (43048–43052) is exposed as
//!   [`apply_intro_setting`]; the startup orchestrator calls it.
//!
//! # Known gaps / limits
//!
//! * Registry access is injectable ([`RegistryLookup`]); this crate does not
//!   link `windows-sys`. Without a supplied reader [`NoRegistry`] is used and
//!   discovery falls back to environment/default.
//! * The old debug flag (`g_debug`) only affects helper window visibility and
//!   a `debug.txt` log in AutoIt; the flag is persisted here, logging is left
//!   to the caller.
//! * `$G_PREFER_MODS` is a transient global (38301), not an INI key;
//!   [`TAllAssets::with_prefer_mods`] exposes the `FILENAMEFROMID` choice.
//! * `$G_TEXTURE_QUALITY` (38285) is deliberately not persisted because the
//!   original never stored it; it only affects the one-off RDA extraction.
//! * `xmllint_options` is legacy/unused (no call site in the source); it is
//!   read and written verbatim for compatibility.
//! * `warning_ignore` is read/written and has no other user in the 5.5
//!   source; `G_DEBUG` is declared twice (38499, 42901); effective defaults
//!   are taken from the `INILOAD` prologue and `_STARTUP`.
//! * The shipped German help HTML has no `targetlist` bookmark although
//!   `INFOBOX("#targetlist")` is called at 73020. [`HelpAnchor::TargetList`]
//!   is preserved as the literal tag for parity; the test suite documents
//!   the missing bookmark instead of pretending it exists.
//! * [`AboutToggle::set`] still changes only the persisted flag; callers
//!   invoke [`execute_underscore_mods`] for the `$CMODTOOLFIRST` side effect
//!   (the F44 dialog does this in `modtool-gui::settings_ui`).
//! * `CREATETEMPMENU`'s GUI preview painting, its progress overlay and the
//!   "This takes a long time... Disable problem mods from scanning?" prompt
//!   (74393–74476) are not part of [`create_temp_menu`].
//! * A single cargo amount requiring more than [`GLOBAL_MAX_CARGO_CHUNKS`]
//!   `MAXSLOT` chunks is skipped with a warning. This is a safety bound added
//!   on top of the original unbounded split loop; real item stacks are far
//!   below it.

use std::fmt;
use std::fs;
use std::io::{self, Write as IoWrite};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_mods::guid::GuidRegistry;
use thiserror::Error;

use crate::buildmenu::{
    BuildMenuEditor, BuildMenuLayout, IconTable, MenuPreview, UpdateBuildMenusOptions,
    UpdateBuildMenusReport, update_build_menus,
};
use crate::guid::{
    CACHE_FILE_NAME as GUID_CACHE_FILE_NAME, GuidCache, ReleaseRoots, load_used_guids,
    release_unused_guids,
};
use crate::modmanager::{UnderscoreReport, underscore_mods};
use crate::translation::{
    GameLanguage, Language, html_home_path, resolve_game_language_fallback, sort_prefix,
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// `$G_VERSION` (38452) in ModTool 5.5.
pub const APP_VERSION: &str = "24.10.2022";

/// `$G_VERSION` in the 5.55 delta (`5.55.delta.diff` line 38452). Exposed for
/// migration/evidence; [`APP_VERSION`] is the 5.5 source of truth.
pub const APP_VERSION_5_55: &str = "12.11.2022";

/// `$G_BASEGUIDLOWEST` (38958) and `$G_GUID_MIN` (38600).
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;
/// `$G_BASEGUIDHIGHEST` (38959) and `$G_GUID_MAX` (38601).
pub const BASE_GUID_HIGHEST: u32 = 2_100_000_000;
/// Lowest GUID accepted by `GETUSERGUID` / `LANGVALID` (38600).
pub const GUID_MIN: u32 = 1_400_000_000;
/// Highest GUID accepted by `GETUSERGUID` / `LANGVALID` (38601).
pub const GUID_MAX: u32 = 2_100_000_000;
/// `$G_BASEGUID` default (38957, INILOAD 55122).
pub const DEFAULT_BASE_GUID: u32 = 1_400_000_000;
/// `$G_MOD_AUTHOR` default (38960).
pub const DEFAULT_USER_NAME: &str = "Pogobuckel";
/// `$GGANNOPATH` fallback (38956, INILOAD 55118).
pub const DEFAULT_GAME_PATH: &str = r"C:\Games\Anno 1800";
/// `$G_EDITOR` default (38872).
pub const DEFAULT_EDITOR: &str = "notepad.exe";
/// `$G_LVFONT` default (38671).
pub const DEFAULT_LIST_FONT: &str = "Bookman Old Style";
/// `$G_GAME_LANGUAGE` default (38955, INILOAD 55121).
pub const DEFAULT_GAME_LANGUAGE: &str = "german";
/// `$G_LATEST_DATAFILE` default (INILOAD 55124).
pub const DEFAULT_LATEST_DATAFILE: &str = "data22.rda";
/// `$G_XMLLINT` effective default (INILOAD 55133; legacy read/write only).
pub const DEFAULT_XMLLINT_OPTIONS: &str = "--format --encode ISO-8859-1";
/// `$G_LF_PRODUCT` effective default (`_STARTUP` 43027).
pub const DEFAULT_LAST_PRODUCT: &str = "1010192";
/// `$G_LF_FARM` effective default (`_STARTUP` 43028).
pub const DEFAULT_LAST_FARM: &str = "1010330";
/// `$G_LF_FACTORY` effective default (`_STARTUP` 43029).
pub const DEFAULT_LAST_FACTORY: &str = "1010324";
/// `$G_LF_ITEM` effective default (`_STARTUP` 43030).
pub const DEFAULT_LAST_ITEM: &str = "192450";
/// `$G_LF_VEHICLE` effective default (`_STARTUP` 43026).
pub const DEFAULT_LAST_VEHICLE: &str = "112084";
/// `$G_LF_PUBLIC` effective default (`_STARTUP` 43025).
pub const DEFAULT_LAST_PUBLIC: &str = "1010362";
/// `$G_GUI_W` (INILOAD 55252).
pub const MAIN_WINDOW_WIDTH: i32 = 1600;
/// `$G_GUI_H` (INILOAD 55253).
pub const MAIN_WINDOW_HEIGHT: i32 = 692;
/// First-run dialog size (INILOAD 55259–55260).
pub const FIRST_RUN_WINDOW_WIDTH: i32 = 940;
/// First-run dialog height (INILOAD 55259–55260).
pub const FIRST_RUN_WINDOW_HEIGHT: i32 = 348;
/// `CREATEGLOBALGUI` window width (65048).
pub const GLOBAL_WINDOW_WIDTH: i32 = 640;
/// `CREATEGLOBALGUI` window height (65049).
pub const GLOBAL_WINDOW_HEIGHT: i32 = 460;
/// `CREATEABOUTGUI` window width (65476).
pub const ABOUT_WINDOW_WIDTH: i32 = 720;
/// `CREATEABOUTGUI` window height (65477).
pub const ABOUT_WINDOW_HEIGHT: i32 = 750;
/// `INITHTML` effective window width (68346–68349: 800×470 is overwritten).
pub const HELP_WINDOW_WIDTH: i32 = 640;
/// `INITHTML` effective window height.
pub const HELP_WINDOW_HEIGHT: i32 = 590;

/// Registry key `RegRead` uses on first run (55274).
pub const ANNO_REGISTRY_KEY: &str = r"HKEY_LOCAL_MACHINE\Software\WOW6432Node\Ubisoft\Anno 1800";
/// Registry value read from [`ANNO_REGISTRY_KEY`] (55274).
pub const ANNO_REGISTRY_VALUE: &str = "InstallDir";
/// New env override for the game folder (checked before the registry).
pub const GAME_PATH_ENV: &str = "MODTOOL_GAME_PATH";
/// New env override for the application root (checked before the exe dir).
pub const APP_ROOT_ENV: &str = "MODTOOL_APP_ROOT";
/// `$WEBURL` (38450), used by `SHOWVIDEO($WEBURL)` (65733) and
/// `$IDBUTTON_VIDEOS` (68334).
pub const WEBSITE_URL: &str = "https://annomodtool.wixsite.com/main";
/// `$G_ONLINE_BUILDMENU` (38332); recorded for the build-menu help action.
pub const ONLINE_BUILD_MENU_HELP_URL: &str =
    "https://annomodtool.wixsite.com/main/kopie-von-baumen%C3%BC-probleme";
/// Config file name inside the application root (55056, 55126).
pub const CONFIG_FILE_NAME: &str = "AssetEditor.ini";
/// Version/first-run marker file (39552).
pub const WELCOME_MARKER_FILE: &str = "no_welcome";
/// "Clear cache + models" flag consumed by `_STARTUP` (42997–43002, 65729).
pub const MODELS_FLAG_FILE: &str = "models";
/// Crash marker inside `Temp` (39553, 42958, 42987, 61318, 65746).
pub const APP_RUNNING_FILE: &str = "app_running";
/// Content written to `Temp\app_running` (42988): 16 ASCII bytes (`app is
/// running\r\n`), matching the observed `restart/state/app_running` (16 B).
pub const APP_RUNNING_CONTENT: &str = "app is running\r\n";
/// Content written to the `models` flag (65729).
pub const MODELS_FLAG_CONTENT: &str = "models\r\n";
/// Line 2 of `no_welcome` (55002).
pub const WELCOME_HINT_GERMAN: &str = "Lösch mich, um die Willkommen-Seite wieder zu zeigen.";
/// Line 3 of `no_welcome` (55003).
pub const WELCOME_HINT_ENGLISH: &str = "Delete me to show welcome screen again.";
/// Intro mod directory name in the game `mods` folder (74485–74492).
pub const INTRO_MOD_NAME: &str = "ModToolLogo";
/// Temporarily disabled intro mod prefix (`_ModToolLogo`).
pub const INTRO_DISABLED_MOD_NAME: &str = "_ModToolLogo";
/// `$G_ASSETXML` (38961), without the leading separator.
pub const ASSET_XML_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";
/// Intro video path relative to the mod root / game root.
pub const INTRO_VIDEO_RELATIVE_PATH: &str = "data/ui/video/intro_vid.bik";
/// Global start-options mod name (65052, 65349).
pub const GLOBAL_START_MOD_NAME: &str = "0GlobalStart";
/// Global settings mod name whose `MaxGoodTransferAmount` limits cargo
/// (65054–65056).
pub const GLOBAL_SETTINGS_MOD_NAME: &str = "0Global";
/// `modtool.tag` content written for `0GlobalStart` (65351–65354).
pub const GLOBAL_START_TAG: &str = "[ModTool]\r\nStartOptions\r\n";
/// Number of cargo slots in `CREATEGLOBALGUI` (65153–65163).
pub const GLOBAL_CARGO_SLOTS: usize = 8;
/// Safety cap on the number of `MAXSLOT` chunks one cargo amount may be
/// split into (65013–65017). The original loop had no bound, so a malicious
/// `Amount` could allocate unbounded memory; larger amounts are skipped with
/// a warning by [`update_global`].
pub const GLOBAL_MAX_CARGO_CHUNKS: u32 = 1024;
/// Default `MAXSLOT` when `0Global` is absent or reports zero (65053, 65056).
pub const GLOBAL_DEFAULT_MAX_SLOT: u32 = 50;
/// `CREATEGLOBALGUI` easy starting funds default (65087).
pub const GLOBAL_FUNDS_EASY_DEFAULT: u32 = 75_000;
/// `CREATEGLOBALGUI` medium starting funds default (65098).
pub const GLOBAL_FUNDS_MEDIUM_DEFAULT: u32 = 50_000;
/// `CREATEGLOBALGUI` hard starting funds default (65109).
pub const GLOBAL_FUNDS_HARD_DEFAULT: u32 = 25_000;
/// Cargo GUIDs of the default flagship row (64947, 64951, 64955).
pub const GLOBAL_DEFAULT_CARGO: [(&str, u32); 3] =
    [("1010196", 50), ("1010218", 10), ("1010221", 10)];
/// `GT("Install MOD?")` prompt text (58845).
pub const AUTO_INSTALL_QUESTION: &str = "Install MOD?";

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from settings, first-run, help, intro and maintenance operations.
///
/// The AutoIt code used `FileOpen` error codes and message boxes; the Rust
/// port returns structured errors so callers can decide how to present them.
#[derive(Debug, Error)]
pub enum SettingsError {
    /// Filesystem operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path involved in the failed operation.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: io::Error,
    },
    /// Text cannot be encoded in the requested legacy encoding.
    #[error("character {character:?} cannot be encoded as {encoding}")]
    Encode {
        /// Encoding that was requested.
        encoding: TextEncoding,
        /// First character that cannot be represented.
        character: char,
    },
    /// A base GUID value is outside the supported range.
    #[error("base GUID {0} is outside 1400000000..=2100000000")]
    BaseGuidOutOfRange(u32),
    /// A base GUID input string is not a valid 10-digit GUID in range.
    #[error("invalid base GUID input {0:?}")]
    InvalidBaseGuid(String),
    /// The first-run dialog cannot start with the current input.
    #[error("cannot start: {0}")]
    FirstRunInvalid(String),
    /// The intro mod source tree is missing or incomplete.
    #[error("intro mod source is missing or incomplete: {0}")]
    IntroSourceMissing(PathBuf),
    /// Destructive operations refuse to recurse through a symlink/reparse
    /// point; this is returned for filesystem entries that change type while
    /// being processed.
    #[error("filesystem entry changed or is an unsupported link: {0}")]
    UnsafeEntry(PathBuf),
    /// An operation refused to write inside the read-only shipped
    /// `ModTool_5.5/` distribution tree.
    #[error("refusing to modify the read-only shipped ModTool_5.5 tree: {0}")]
    ShippedTree(PathBuf),
    /// A GUID-manager backend operation failed.
    #[error("GUID manager error: {0}")]
    Guid(#[from] crate::guid::GuidManagerError),
    /// A mod-manager backend operation failed.
    #[error("mod manager error: {0}")]
    ModManager(#[from] crate::modmanager::ModManagerError),
    /// A build-menu backend operation failed.
    #[error("build-menu error: {0}")]
    BuildMenu(#[from] crate::buildmenu::BuildMenuError),
}

fn io_error(path: &Path, source: io::Error) -> SettingsError {
    SettingsError::Io {
        path: path.to_path_buf(),
        source,
    }
}

// ---------------------------------------------------------------------------
// Text encoding: UTF-8 / UTF-8 BOM / Windows-1252 (legacy "ANSI")
// ---------------------------------------------------------------------------

/// Encoding of a configuration or marker file.
///
/// AutoIt wrote text files in the system ANSI code page, which for the
/// original German/Windows target is Windows-1252. The port accepts modern
/// UTF-8 files as well and remembers which encoding it read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextEncoding {
    /// UTF-8 without BOM.
    Utf8,
    /// UTF-8 with a leading `EF BB BF` byte-order mark.
    Utf8Bom,
    /// Legacy Windows-1252 ("ANSI"), the encoding AutoIt's `FileWriteLine`
    /// produced on the original target.
    #[default]
    Windows1252,
}

impl TextEncoding {
    /// Human-readable name for diagnostics.
    pub const fn name(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf8Bom => "UTF-8 (BOM)",
            TextEncoding::Windows1252 => "Windows-1252",
        }
    }
}

impl fmt::Display for TextEncoding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Windows-1252 mapping for bytes `0x80..=0x9F`. `None` entries are the five
/// undefined bytes, which decode to the same C1 control code point so that a
/// byte-exact round trip remains possible.
const CP1252_80_9F: [Option<char>; 32] = [
    Some('\u{20AC}'), // 0x80 €
    None,             // 0x81 undefined
    Some('\u{201A}'), // 0x82 ‚
    Some('\u{0192}'), // 0x83 ƒ
    Some('\u{201E}'), // 0x84 „
    Some('\u{2026}'), // 0x85 …
    Some('\u{2020}'), // 0x86 †
    Some('\u{2021}'), // 0x87 ‡
    Some('\u{02C6}'), // 0x88 ˆ
    Some('\u{2030}'), // 0x89 ‰
    Some('\u{0160}'), // 0x8A Š
    Some('\u{2039}'), // 0x8B ‹
    Some('\u{0152}'), // 0x8C Œ
    None,             // 0x8D undefined
    Some('\u{017D}'), // 0x8E Ž
    None,             // 0x8F undefined
    None,             // 0x90 undefined
    Some('\u{2018}'), // 0x91 ‘
    Some('\u{2019}'), // 0x92 ’
    Some('\u{201C}'), // 0x93 “
    Some('\u{201D}'), // 0x94 ”
    Some('\u{2022}'), // 0x95 •
    Some('\u{2013}'), // 0x96 –
    Some('\u{2014}'), // 0x97 —
    Some('\u{02DC}'), // 0x98 ˜
    Some('\u{2122}'), // 0x99 ™
    Some('\u{0161}'), // 0x9A š
    Some('\u{203A}'), // 0x9B ›
    Some('\u{0153}'), // 0x9C œ
    None,             // 0x9D undefined
    Some('\u{017E}'), // 0x9E ž
    Some('\u{0178}'), // 0x9F Ÿ
];

/// Decode one Windows-1252 byte. Undefined bytes map to their C1 code point.
fn cp1252_decode(byte: u8) -> char {
    match byte {
        0x80..=0x9F => CP1252_80_9F[usize::from(byte - 0x80)].unwrap_or(char::from(byte)),
        other => char::from(other),
    }
}

/// Encode one character as Windows-1252, or `None` if it is not representable.
fn cp1252_encode(character: char) -> Option<u8> {
    let code = u32::from(character);
    if code <= 0x7F {
        return Some(code as u8);
    }
    if (0xA0..=0xFF).contains(&code) {
        return Some(code as u8);
    }
    // Undefined CP1252 bytes round-trip as their C1 control code points.
    if matches!(code, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D) {
        return Some(code as u8);
    }
    let index = CP1252_80_9F
        .iter()
        .position(|entry| *entry == Some(character))?;
    Some(0x80 + index as u8)
}

/// Decode text bytes as UTF-8 with BOM, UTF-8, or Windows-1252.
///
/// Detection order: a valid UTF-8 BOM file, any valid UTF-8, otherwise
/// Windows-1252. A CP1252 file containing only ASCII is (correctly)
/// indistinguishable from UTF-8; both encode to identical bytes.
pub fn decode_text(bytes: &[u8]) -> (String, TextEncoding) {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF])
        && let Ok(text) = std::str::from_utf8(rest)
    {
        return (text.to_owned(), TextEncoding::Utf8Bom);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), TextEncoding::Utf8),
        Err(_) => (
            bytes.iter().map(|&byte| cp1252_decode(byte)).collect(),
            TextEncoding::Windows1252,
        ),
    }
}

/// Encode text in the requested encoding.
///
/// [`TextEncoding::Windows1252`] fails with [`SettingsError::Encode`] for
/// characters outside the code page. [`Settings::save_file`] uses that
/// failure to upgrade the file to UTF-8 instead of corrupting data.
pub fn encode_text(text: &str, encoding: TextEncoding) -> Result<Vec<u8>, SettingsError> {
    match encoding {
        TextEncoding::Utf8 => Ok(text.as_bytes().to_vec()),
        TextEncoding::Utf8Bom => {
            let mut bytes = Vec::with_capacity(text.len() + 3);
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            bytes.extend_from_slice(text.as_bytes());
            Ok(bytes)
        }
        TextEncoding::Windows1252 => {
            let mut bytes = Vec::with_capacity(text.len());
            for character in text.chars() {
                match cp1252_encode(character) {
                    Some(byte) => bytes.push(byte),
                    None => {
                        return Err(SettingsError::Encode {
                            encoding,
                            character,
                        });
                    }
                }
            }
            Ok(bytes)
        }
    }
}

/// Best-effort decoding of a legacy one-line value (used for `no_welcome`
/// version checks). UTF-16 byte-order marks are accepted because users may
/// have edited the marker in Notepad; everything else follows
/// [`decode_text`].
pub fn decode_marker_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    decode_text(bytes).0
}

// ---------------------------------------------------------------------------
// Atomic file helpers
// ---------------------------------------------------------------------------

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), SettingsError> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("modtool");
    let temp = parent.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| -> io::Result<()> {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|source| io_error(path, source))
}

/// Remove a path without following symlinks: a symlink is removed itself,
/// directories are removed recursively, files are deleted. Returns `true`
/// when something existed and was removed.
fn remove_tree(path: &Path) -> Result<bool, SettingsError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(source) => return Err(io_error(path, source)),
    };
    let file_type = metadata.file_type();
    if file_type.is_symlink() {
        // Remove the link, never the target. On Windows a directory symlink
        // may require remove_dir; try the file operation first.
        if fs::remove_file(path).is_err() {
            fs::remove_dir(path).map_err(|source| io_error(path, source))?;
        }
        return Ok(true);
    }
    if file_type.is_dir() {
        fs::remove_dir_all(path).map_err(|source| io_error(path, source))?;
    } else {
        fs::remove_file(path).map_err(|source| io_error(path, source))?;
    }
    Ok(true)
}

/// Copy a directory tree without following symlinks. Existing files are
/// overwritten; files only present in the destination are left alone,
/// matching `DirCopy(..., 1)`.
fn copy_tree(source: &Path, destination: &Path) -> Result<(), SettingsError> {
    let metadata = fs::symlink_metadata(source).map_err(|error| io_error(source, error))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(SettingsError::UnsafeEntry(source.to_path_buf()));
    }
    if let Ok(existing) = fs::symlink_metadata(destination)
        && existing.file_type().is_symlink()
    {
        return Err(SettingsError::UnsafeEntry(destination.to_path_buf()));
    }
    fs::create_dir_all(destination).map_err(|error| io_error(destination, error))?;
    let mut entries: Vec<_> = fs::read_dir(source)
        .map_err(|error| io_error(source, error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| io_error(source, error))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let from = entry.path();
        let to = destination.join(entry.file_name());
        let metadata = fs::symlink_metadata(&from).map_err(|error| io_error(&from, error))?;
        if metadata.file_type().is_symlink() {
            return Err(SettingsError::UnsafeEntry(from));
        }
        if let Ok(existing) = fs::symlink_metadata(&to)
            && existing.file_type().is_symlink()
        {
            return Err(SettingsError::UnsafeEntry(to));
        }
        if metadata.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|error| io_error(&to, error))?;
        }
    }
    Ok(())
}

/// Format a GUID as its canonical 10-digit decimal string.
fn guid_text(guid: u32) -> String {
    guid.to_string()
}

// ---------------------------------------------------------------------------
// Application paths (the `INILOAD` prologue and `_STARTUP` directory map)
// ---------------------------------------------------------------------------

/// Resolve the application root (`@ScriptDir`) portably.
///
/// Order: `MODTOOL_APP_ROOT` environment override, then the directory of the
/// running executable. The AutoIt code used `@ScriptDir` and broke whenever
/// the working directory differed; the Rust port never depends on the
/// process working directory.
pub fn discover_app_root(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(raw) = env(APP_ROOT_ENV) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

/// The ModTool directory layout relative to the application root.
///
/// Mirrors `@ScriptDir` paths from `_STARTUP` (38542–38551), `INILOAD`
/// (55109–55117) and the first-run/welcome helpers (39552–39553, 55056).
/// None of these accessors touch the filesystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    /// Layout rooted at `root` (the directory that contains
    /// `AssetEditor.ini`, `bin`, `res`, ...).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Layout rooted at the directory containing `exe`.
    pub fn from_exe(exe: &Path) -> Option<Self> {
        exe.parent().map(|parent| Self {
            root: parent.to_path_buf(),
        })
    }

    /// The application root (`@ScriptDir`).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `<app>\AssetEditor.ini` (55056, 55126).
    pub fn config_file(&self) -> PathBuf {
        self.root.join(CONFIG_FILE_NAME)
    }

    /// `<app>\no_welcome` (39552).
    pub fn no_welcome(&self) -> PathBuf {
        self.root.join(WELCOME_MARKER_FILE)
    }

    /// `<app>\models` (42997, 65729).
    pub fn models_flag(&self) -> PathBuf {
        self.root.join(MODELS_FLAG_FILE)
    }

    /// `<app>\Temp` (`$APPTEMP`, 38544).
    pub fn temp_dir(&self) -> PathBuf {
        self.root.join("Temp")
    }

    /// `<app>\Temp\app_running` (`$G_APP_RUNNING`, 39553).
    pub fn running_marker(&self) -> PathBuf {
        self.temp_dir().join(APP_RUNNING_FILE)
    }

    /// `<app>\res` (`$APPRES`, 38543).
    pub fn res_dir(&self) -> PathBuf {
        self.root.join("res")
    }

    /// `<app>\res\ModToolLogo` (`$APPRES & "ModToolLogo"`, 74487).
    pub fn intro_source_dir(&self) -> PathBuf {
        self.res_dir().join(INTRO_MOD_NAME)
    }

    /// `<app>\source_xml` (`$GG...` parents, 55109–55112).
    pub fn source_xml_dir(&self) -> PathBuf {
        self.root.join("source_xml")
    }

    /// `<app>\source_xml\assets.xml` (`$GGASSETS`, 55109).
    pub fn assets_xml(&self) -> PathBuf {
        self.source_xml_dir().join("assets.xml")
    }

    /// `<app>\source_xml\texts_<game language>.xml`.
    ///
    /// Fixes the dead `$GGTEXTS` substitution at 55110/55144/55147, which
    /// rewrote `texts_german.xml` with the *UI* language display name and was
    /// never read anywhere else in the source.
    pub fn texts_xml(&self, game_language: &GameLanguage) -> PathBuf {
        self.source_xml_dir().join(game_language.text_file_name())
    }

    /// `<app>\source_xml\templates.xml` (`$GGTEMPLATES`, 55111).
    pub fn templates_xml(&self) -> PathBuf {
        self.source_xml_dir().join("templates.xml")
    }

    /// `<app>\source_xml\properties.xml` (`$GGPROPERTIES`, 55112).
    pub fn properties_xml(&self) -> PathBuf {
        self.source_xml_dir().join("properties.xml")
    }

    /// `<app>\_ASSETS_` (`$GGOUTPUT`, 55113).
    pub fn output_dir(&self) -> PathBuf {
        self.root.join("_ASSETS_")
    }

    /// `<app>\new_mods` (`$GGTARGET`, 55114).
    pub fn new_mods_dir(&self) -> PathBuf {
        self.root.join("new_mods")
    }

    /// `<app>\new_mods_packages` (`$GGPACKAGES`, 55116).
    pub fn new_mods_packages_dir(&self) -> PathBuf {
        self.root.join("new_mods_packages")
    }

    /// `<app>\EditorFiles` (`$APPSOURCE`, 38547).
    pub fn editor_files_dir(&self) -> PathBuf {
        self.root.join("EditorFiles")
    }

    /// `<app>\EditorFiles\_tAll` (`$GGALLASSETS`, 38551).
    pub fn editor_files_all_dir(&self) -> PathBuf {
        self.editor_files_dir().join("_tAll")
    }

    /// `<app>\modgraphics` (`$APPGFX`, 38548).
    pub fn modgraphics_dir(&self) -> PathBuf {
        self.root.join("modgraphics")
    }

    /// `<app>\local` (GUI translation files).
    pub fn local_dir(&self) -> PathBuf {
        self.root.join("local")
    }

    /// `<app>\html` (local help).
    pub fn html_dir(&self) -> PathBuf {
        self.root.join("html")
    }

    /// Create `new_mods` and `new_mods_packages` as `INILOAD` does
    /// (55115, 55117). Existing directories are left untouched.
    pub fn ensure_working_dirs(&self) -> Result<(), SettingsError> {
        for directory in [self.new_mods_dir(), self.new_mods_packages_dir()] {
            fs::create_dir_all(&directory).map_err(|error| io_error(&directory, error))?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Environment / registry discovery (portable; the GUI supplies Win32 registry)
// ---------------------------------------------------------------------------

/// Injectable registry reader.
///
/// `modtool-features` does not depend on `windows-sys`; the GUI (which
/// already links `windows-sys`) supplies a reader backed by
/// `RegOpenKeyExW`/`RegQueryValueExW`, or the CLI can use [`NoRegistry`].
/// Closures `Fn(&str, &str) -> Option<String>` implement this trait
/// automatically: `key` is the full key path (for example
/// [`ANNO_REGISTRY_KEY`]) and `value_name` is [`ANNO_REGISTRY_VALUE`].
pub trait RegistryLookup {
    /// Read a `REG_SZ` value, returning `None` when the key/value is missing
    /// or unreadable.
    fn read_string(&self, key: &str, value_name: &str) -> Option<String>;
}

impl<F> RegistryLookup for F
where
    F: Fn(&str, &str) -> Option<String>,
{
    fn read_string(&self, key: &str, value_name: &str) -> Option<String> {
        self(key, value_name)
    }
}

/// Portable no-op registry reader: every lookup misses, so discovery falls
/// back to the environment or [`DEFAULT_GAME_PATH`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRegistry;

impl RegistryLookup for NoRegistry {
    fn read_string(&self, _key: &str, _value_name: &str) -> Option<String> {
        None
    }
}

/// Where a resolved game path came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GamePathSource {
    /// `MODTOOL_GAME_PATH` environment override (new in the Rust port).
    Environment,
    /// Registry `HKLM\Software\WOW6432Node\Ubisoft\Anno 1800\InstallDir`
    /// (55274).
    Registry,
    /// Built-in fallback `C:\Games\Anno 1800` (38956, 55118).
    Default,
}

/// Result of [`resolve_game_path`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePathResolution {
    /// Resolved game folder.
    pub path: PathBuf,
    /// How the path was chosen.
    pub source: GamePathSource,
    /// Raw value before separator normalisation, when not the default.
    pub raw: Option<String>,
}

/// Normalise a Windows game path: trim, `/` → `\`.
fn normalize_windows_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed.replace('/', "\\")))
}

/// Read `InstallDir` from the Anno 1800 registry key.
///
/// The old code did `StringReplace(RegRead(...), "/", "\")` unconditionally;
/// a missing value became an empty `gamepath` (55274). Here a missing or
/// empty value returns `None`, so the caller keeps its fallback.
pub fn registry_install_dir(lookup: &dyn RegistryLookup) -> Option<PathBuf> {
    let raw = lookup.read_string(ANNO_REGISTRY_KEY, ANNO_REGISTRY_VALUE)?;
    normalize_windows_path(&raw)
}

/// Resolve the first-run default game folder.
///
/// Priority: [`GAME_PATH_ENV`] (an explicit override added by the Rust port)
/// → registry `InstallDir` → [`DEFAULT_GAME_PATH`]. An existing config's
/// `gamepath` always wins over this helper.
pub fn resolve_game_path(
    lookup: &dyn RegistryLookup,
    env: &dyn Fn(&str) -> Option<String>,
) -> GamePathResolution {
    if let Some(raw) = env(GAME_PATH_ENV)
        && let Some(path) = normalize_windows_path(&raw)
    {
        return GamePathResolution {
            path,
            source: GamePathSource::Environment,
            raw: Some(raw.trim().to_owned()),
        };
    }
    if let Some(raw) = lookup.read_string(ANNO_REGISTRY_KEY, ANNO_REGISTRY_VALUE)
        && let Some(path) = normalize_windows_path(&raw)
    {
        return GamePathResolution {
            path,
            source: GamePathSource::Registry,
            raw: Some(raw.trim().to_owned()),
        };
    }
    GamePathResolution {
        path: PathBuf::from(DEFAULT_GAME_PATH),
        source: GamePathSource::Default,
        raw: None,
    }
}

// ---------------------------------------------------------------------------
// Small enums and value types
// ---------------------------------------------------------------------------

/// `$APPMODE_*` editor mode (39146–39151), persisted as `appmode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum AppMode {
    /// Product editor (`$APPMODE_PRODUCT`, 1).
    #[default]
    Product = 1,
    /// Farm editor (`$APPMODE_FARM`, 2).
    Farm = 2,
    /// Factory editor (`$APPMODE_FACTORY`, 3).
    Factory = 3,
    /// Item editor (`$APPMODE_ITEM`, 4).
    Item = 4,
    /// Ship/vehicle editor (`$APPMODE_VEHICLE`, 5).
    Vehicle = 5,
    /// Public-buildings editor (`$APPMODE_PUBLIC`, 6).
    Public = 6,
}

impl AppMode {
    /// All modes in their numeric order.
    pub const ALL: [AppMode; 6] = [
        AppMode::Product,
        AppMode::Farm,
        AppMode::Factory,
        AppMode::Item,
        AppMode::Vehicle,
        AppMode::Public,
    ];

    /// Numeric `$APPMODE` value.
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// Map a numeric `appmode` value; `None` for anything outside 1–6.
    pub const fn from_index(index: i64) -> Option<Self> {
        match index {
            1 => Some(AppMode::Product),
            2 => Some(AppMode::Farm),
            3 => Some(AppMode::Factory),
            4 => Some(AppMode::Item),
            5 => Some(AppMode::Vehicle),
            6 => Some(AppMode::Public),
            _ => None,
        }
    }
}

/// Texture-quality radio choice of the first-run dialog (55292–55309,
/// 55336–55348). The numeric value is the `-c` argument passed to
/// `RDAEXTRACTFILE` (`graphics+_<q>.dds`, 43892); `NoTextures` is 999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum TextureQuality {
    /// "Am besten" (~20.2 GB, ~5:00 min), index 0.
    Best = 0,
    /// "Sehr gut" (~7.5 GB, ~4:00 min), index 1.
    VeryGood = 1,
    /// "Gut" (~4.2 GB, ~3:30 min), index 2 (default, `$G_TEXTURE_QUALITY`, 38285).
    #[default]
    Good = 2,
    /// "Mäßig" (~3.2 GB, ~3:00 min), index 3.
    Average = 3,
    /// "Schlecht" (~3.0 GB, ~2:45 min), index 4.
    Bad = 4,
    /// "Keine Texturen" (~1.8 GB, ~2:30 min), index 999.
    NoTextures = 999,
}

impl TextureQuality {
    /// All radio choices in UI order.
    pub const ALL: [TextureQuality; 6] = [
        TextureQuality::Best,
        TextureQuality::VeryGood,
        TextureQuality::Good,
        TextureQuality::Average,
        TextureQuality::Bad,
        TextureQuality::NoTextures,
    ];

    /// Numeric value used for the extraction filter.
    pub const fn index(self) -> u32 {
        self as u32
    }

    /// Map a numeric texture-quality value.
    pub const fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(TextureQuality::Best),
            1 => Some(TextureQuality::VeryGood),
            2 => Some(TextureQuality::Good),
            3 => Some(TextureQuality::Average),
            4 => Some(TextureQuality::Bad),
            999 => Some(TextureQuality::NoTextures),
            _ => None,
        }
    }
}

/// One `user=base_guid` mapping from the `<users>` block (55101–55105,
/// 55233–55243) or the About user combo (65514–65522).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserBaseGuid {
    /// Author/user name (`$ODICTUSERS` key).
    pub name: String,
    /// Base GUID assigned to that user (`$ODICTUSERS` item).
    pub base_guid: u32,
}

impl UserBaseGuid {
    /// Create a user mapping.
    pub fn new(name: impl Into<String>, base_guid: u32) -> Self {
        Self {
            name: name.into(),
            base_guid,
        }
    }
}

// ---------------------------------------------------------------------------
// Settings model (AssetEditor.ini)
// ---------------------------------------------------------------------------

/// The complete `AssetEditor.ini` configuration and effective AutoIt global
/// defaults.
///
/// Every field documents its AutoIt key, global variable and effective
/// default. The struct is plain data so GUI code can bind controls directly;
/// methods that maintain invariants are [`Settings::normalize_users`],
/// [`Settings::set_base_guid`], [`Settings::update_current_user`],
/// [`Settings::adjust_base_guid`], [`Settings::try_set_base_guid_input`] and
/// [`Settings::select_user`]. [`Settings::save`] normalises before writing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Encoding used when saving; updated by [`Settings::load`] and by an
    /// automatic Windows-1252 → UTF-8 upgrade. Not an INI key.
    pub encoding: TextEncoding,
    /// `lang_gui` — `$G_LANG` (55120, 55202, default 1 = German).
    pub language: Language,
    /// `lang` — `$G_GAME_LANGUAGE` (55121, default `german`). This is the
    /// configured value; use [`Settings::effective_game_language`] for the
    /// existing-file fallback.
    pub game_language: GameLanguage,
    /// `gamepath` — `$GGANNOPATH` (default `C:\Games\Anno 1800`).
    pub game_path: PathBuf,
    /// `editor` — `$G_EDITOR` (38872, default `notepad.exe`).
    pub editor: String,
    /// `appmode` — `$APPMODE` (39153, default 1 = Product).
    pub app_mode: AppMode,
    /// `screenX` — `$G_GUI_X` (39563, default -1 = centre).
    pub window_x: i32,
    /// `screenY` — `$G_GUI_Y` (39564, default -1 = centre).
    pub window_y: i32,
    /// `base_guid` — `$G_BASEGUID` (38957, default 1400000000).
    pub base_guid: u32,
    /// `switch_effect` — `$G_FLICKER` (38417, default 0).
    pub switch_effect: bool,
    /// `scan_anno_mod_folder` — `$G_SCANANNOMODFOLDER` (38868, default 1).
    pub scan_anno_mod_folder: bool,
    /// `use_cache` — `$G_USECACHE` (39282, default 1). Was saved but never
    /// loaded; now honoured by [`prepare_exit`] and [`prepare_restart`].
    pub use_cache: bool,
    /// `use_global_menu` — `$G_USE_GLOBAL_MENU` (38478, default 1).
    pub use_global_menu: bool,
    /// `item_preview` — `$G_ITEM_PREVIEW` (38467, default 1).
    pub item_preview: bool,
    /// `backup_mods` — `$G_BACKUPMODS` (38479, default 0).
    pub backup_mods: bool,
    /// `autoinstall` — `$G_AUTOINSTALL` (38377, default 1).
    pub auto_install: bool,
    /// `autoinstallmodels` — `$G_AUTOINSTALLMODELS` (38378, default 0).
    pub auto_install_models: bool,
    /// `desaturate_value` — `$G_DESATURATE_VALUE` (38341, default 0).
    pub desaturate_value: i32,
    /// `manual_guid` — `$G_MANUAL_GUID` (38399, default 0).
    pub manual_guid: bool,
    /// `list_font` — `$G_LVFONT` (38671, default `Bookman Old Style`).
    pub list_font: String,
    /// `docklands_autosave` — `$G_DOCKLANDS_AUTOSAVE` (38570, default 0).
    pub docklands_autosave: bool,
    /// `research_autosave` — `$G_RESEARCH_AUTOSAVE` (38571, default 0).
    pub research_autosave: bool,
    /// `docklands_bonus` — `$G_BONUS_MOD_DOCKLANDS` (38568, default 1).
    pub docklands_bonus: bool,
    /// `use_f_keys` — `$G_USE_F_KEYS` (38303, default 0).
    pub use_f_keys: bool,
    /// `research_bonus` — `$G_BONUS_MOD_RESEARCH` (38567, default 1).
    pub research_bonus: bool,
    /// `user_name` — `$G_MOD_AUTHOR` (38960, default `Pogobuckel`).
    pub user_name: String,
    /// `latest_datafile` — `$G_LATEST_DATAFILE` (INILOAD 55124, default
    /// `data22.rda`).
    pub latest_data_file: String,
    /// `hide_unsupported` — `$G_HIDE_UNSUPPORTED` (effective default 1 from
    /// INILOAD 55129; the top-level declaration is 0 at 38522).
    pub hide_unsupported: bool,
    /// `animation` — `$G_ANIMATION` (38566, default 1).
    pub animation: bool,
    /// `resettriggers` — `$G_CREATE_RESET_TRIGGER` (38492, default 0).
    pub create_reset_triggers: bool,
    /// `pck_overwrite` — `$G_OVERWRITE_PCK` (38565, default 0).
    pub pck_overwrite: bool,
    /// `pck_create_info` — `$G_PACKAGE_CREATE_INFO` (39697, default 1).
    pub pck_create_info: bool,
    /// `modtool_first` — `$G_MODTOOL_FIRST` (38564, default 1).
    pub modtool_first: bool,
    /// `listview` — `$G_QLOAD_STYLE` (38523, default 1; valid 0–4).
    pub listview_style: i32,
    /// `g_autoShipCargo` — `$G_AUTOSHIPCARGO` (39616, default 1).
    pub auto_ship_cargo: bool,
    /// `g_debug` — `$G_DEBUG` (38499/42901, default 0).
    pub debug: bool,
    /// `warning_ignore` — `$ONCE_IGNORE` (38331, default 0).
    pub warning_ignore: bool,
    /// `last_product` — `$G_LF_PRODUCT` (`_STARTUP` 43027, default 1010192).
    pub last_product: String,
    /// `last_farm` — `$G_LF_FARM` (`_STARTUP` 43028, default 1010330).
    pub last_farm: String,
    /// `last_factory` — `$G_LF_FACTORY` (`_STARTUP` 43029, default 1010324).
    pub last_factory: String,
    /// `last_item` — `$G_LF_ITEM` (`_STARTUP` 43030, default 192450).
    pub last_item: String,
    /// `last_vehicle` — `$G_LF_VEHICLE` (`_STARTUP` 43026, default 112084).
    pub last_vehicle: String,
    /// `last_public` — `$G_LF_PUBLIC` (`_STARTUP` 43025, default 1010362).
    pub last_public: String,
    /// `auto_isMainFactory` — `$G_HANDLEMAINFAC` (38491, default 1).
    pub auto_handle_main_factory: bool,
    /// `xmllint_options` — `$G_XMLLINT` (INILOAD 55133, default
    /// `--format --encode ISO-8859-1`). Legacy, unused by the application.
    pub xmllint_options: String,
    /// `deepscan` — `$G_DEEPSCAN` (38407/55131, default 1). Previously read
    /// but never saved; now written only when `false` (non-default) so a
    /// default file keeps the original 44-key `INISAVE` shape.
    pub deep_scan: bool,
    /// `intro` — `$G_INTRO` (38487, default 1). New key; the original never
    /// persisted it. Written only when `false` (non-default).
    pub intro: bool,
    /// `<users>` block — `$ODICTUSERS` user → base GUID mappings. The
    /// current user is always present after normalisation.
    pub users: Vec<UserBaseGuid>,
    /// Unknown scalar keys, comments and bare lines preserved verbatim and
    /// written back after the known keys.
    pub extra_lines: Vec<String>,
    /// Malformed `<users>` lines preserved verbatim and written back inside
    /// the block after the valid entries.
    pub extra_user_lines: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let base_guid = DEFAULT_BASE_GUID;
        let user_name = DEFAULT_USER_NAME.to_owned();
        Self {
            encoding: TextEncoding::Windows1252,
            language: Language::German,
            game_language: Language::German.game_language(),
            game_path: PathBuf::from(DEFAULT_GAME_PATH),
            editor: DEFAULT_EDITOR.to_owned(),
            app_mode: AppMode::Product,
            window_x: -1,
            window_y: -1,
            base_guid,
            switch_effect: false,
            scan_anno_mod_folder: true,
            use_cache: true,
            use_global_menu: true,
            item_preview: true,
            backup_mods: false,
            auto_install: true,
            auto_install_models: false,
            desaturate_value: 0,
            manual_guid: false,
            list_font: DEFAULT_LIST_FONT.to_owned(),
            docklands_autosave: false,
            research_autosave: false,
            docklands_bonus: true,
            use_f_keys: false,
            research_bonus: true,
            user_name: user_name.clone(),
            latest_data_file: DEFAULT_LATEST_DATAFILE.to_owned(),
            hide_unsupported: true,
            animation: true,
            create_reset_triggers: false,
            pck_overwrite: false,
            pck_create_info: true,
            modtool_first: true,
            listview_style: 1,
            auto_ship_cargo: true,
            debug: false,
            warning_ignore: false,
            last_product: DEFAULT_LAST_PRODUCT.to_owned(),
            last_farm: DEFAULT_LAST_FARM.to_owned(),
            last_factory: DEFAULT_LAST_FACTORY.to_owned(),
            last_item: DEFAULT_LAST_ITEM.to_owned(),
            last_vehicle: DEFAULT_LAST_VEHICLE.to_owned(),
            last_public: DEFAULT_LAST_PUBLIC.to_owned(),
            auto_handle_main_factory: true,
            xmllint_options: DEFAULT_XMLLINT_OPTIONS.to_owned(),
            deep_scan: true,
            intro: true,
            users: vec![UserBaseGuid::new(user_name, base_guid)],
            extra_lines: Vec::new(),
            extra_user_lines: Vec::new(),
        }
    }
}

impl Settings {
    /// `SORTER()` (67472–67476): `"_"` when `modtool_first` is enabled,
    /// otherwise empty.
    pub fn sort_prefix(&self) -> &'static str {
        sort_prefix(self.modtool_first)
    }

    /// `texts_<game language>.xml` exists?
    pub fn has_game_texts(&self, app_dir: &Path) -> bool {
        AppPaths::new(app_dir)
            .texts_xml(&self.game_language)
            .is_file()
    }

    /// Effective game language with the INILOAD fallback applied.
    ///
    /// The configured [`Settings::game_language`] is never overwritten. If
    /// `source_xml\texts_<lang>.xml` is missing, this returns English (the
    /// fallback chosen by the translation backend; the old code fell back to
    /// German). See [`crate::translation::resolve_game_language_fallback`].
    pub fn effective_game_language(&self, app_dir: &Path) -> GameLanguage {
        self.effective_game_language_from(&AppPaths::new(app_dir).source_xml_dir())
    }

    /// [`Settings::effective_game_language`] with an explicit game-texts
    /// directory.
    pub fn effective_game_language_from(&self, game_texts_dir: &Path) -> GameLanguage {
        resolve_game_language_fallback(&self.game_language, game_texts_dir)
    }

    /// The current user's base GUID as the 10-digit string used by the GUI
    /// fields and INI file.
    pub fn base_guid_text(&self) -> String {
        guid_text(self.base_guid)
    }

    /// Resolve the main-window origin for a desktop size (`INILOAD`
    /// 55252–55257).
    ///
    /// If either stored coordinate is exactly `-1`, both are centred on the
    /// desktop for the 1600×692 window (`$G_GUI_W`/`$G_GUI_H`); otherwise
    /// the stored `screenX`/`screenY` are returned unchanged. AutoIt used
    /// floating-point division and passed the result to `WinMove`; integer
    /// division matches the truncated pixel position.
    pub fn window_origin(&self, desktop_width: i32, desktop_height: i32) -> (i32, i32) {
        if self.window_x == -1 || self.window_y == -1 {
            (
                (desktop_width - MAIN_WINDOW_WIDTH) / 2,
                (desktop_height - MAIN_WINDOW_HEIGHT) / 2,
            )
        } else {
            (self.window_x, self.window_y)
        }
    }

    /// Reconcile the current user's `<users>` mapping with `base_guid`.
    ///
    /// If a mapping exists case-insensitively, its position and case are
    /// kept, its GUID becomes `base_guid`, and `user_name` adopts that
    /// spelling so `user_name`/`<users>` round-trip identically. If no
    /// mapping exists, one is appended.
    pub fn normalize_users(&mut self) {
        let canonical = normalize_user_list(&mut self.users, &self.user_name, self.base_guid);
        self.user_name = canonical;
    }

    /// The `<users>` mapping that [`Settings::render_ini`] will write: a
    /// clone with the current user reconciled, without mutating `self`.
    pub fn effective_users(&self) -> Vec<UserBaseGuid> {
        let mut users = self.users.clone();
        normalize_user_list(&mut users, &self.user_name, self.base_guid);
        users
    }

    /// `render_ini` and `normalize_users` share this view.
    fn effective_user_state(&self) -> (Vec<UserBaseGuid>, String) {
        let mut users = self.users.clone();
        let canonical = normalize_user_list(&mut users, &self.user_name, self.base_guid);
        (users, canonical)
    }

    /// Serialise the configuration exactly as `INISAVE` orders it.
    ///
    /// Legacy keys 1–44 keep their original order. `deepscan` and `intro`
    /// follow **only when non-default (`false`)**; preserved unknown lines
    /// come next; the `<users>` block is last. Lines end with CRLF (including
    /// the final `</users>\r\n`) and no BOM is added by this function. The
    /// current user mapping is reconciled in the rendered output even if
    /// `self` was edited directly.
    pub fn render_ini(&self) -> String {
        let (users, user_name) = self.effective_user_state();
        let mut out = String::new();
        push_kv(&mut out, "lang_gui", self.language.index());
        push_kv(&mut out, "lang", self.game_language.as_str());
        push_kv(&mut out, "gamepath", self.game_path.display());
        push_kv(&mut out, "editor", &self.editor);
        push_kv(&mut out, "appmode", self.app_mode.index());
        push_kv(&mut out, "screenX", self.window_x);
        push_kv(&mut out, "screenY", self.window_y);
        push_kv(&mut out, "base_guid", self.base_guid);
        push_kv(&mut out, "switch_effect", bool_digit(self.switch_effect));
        push_kv(
            &mut out,
            "scan_anno_mod_folder",
            bool_digit(self.scan_anno_mod_folder),
        );
        push_kv(&mut out, "use_cache", bool_digit(self.use_cache));
        push_kv(
            &mut out,
            "use_global_menu",
            bool_digit(self.use_global_menu),
        );
        push_kv(&mut out, "item_preview", bool_digit(self.item_preview));
        push_kv(&mut out, "backup_mods", bool_digit(self.backup_mods));
        push_kv(&mut out, "autoinstall", bool_digit(self.auto_install));
        push_kv(
            &mut out,
            "autoinstallmodels",
            bool_digit(self.auto_install_models),
        );
        push_kv(&mut out, "desaturate_value", self.desaturate_value);
        push_kv(&mut out, "manual_guid", bool_digit(self.manual_guid));
        push_kv(&mut out, "list_font", &self.list_font);
        push_kv(
            &mut out,
            "docklands_autosave",
            bool_digit(self.docklands_autosave),
        );
        push_kv(
            &mut out,
            "research_autosave",
            bool_digit(self.research_autosave),
        );
        push_kv(
            &mut out,
            "docklands_bonus",
            bool_digit(self.docklands_bonus),
        );
        push_kv(&mut out, "use_f_keys", bool_digit(self.use_f_keys));
        push_kv(&mut out, "research_bonus", bool_digit(self.research_bonus));
        push_kv(&mut out, "user_name", &user_name);
        push_kv(&mut out, "latest_datafile", &self.latest_data_file);
        push_kv(
            &mut out,
            "hide_unsupported",
            bool_digit(self.hide_unsupported),
        );
        push_kv(&mut out, "animation", bool_digit(self.animation));
        push_kv(
            &mut out,
            "resettriggers",
            bool_digit(self.create_reset_triggers),
        );
        push_kv(&mut out, "pck_overwrite", bool_digit(self.pck_overwrite));
        push_kv(
            &mut out,
            "pck_create_info",
            bool_digit(self.pck_create_info),
        );
        push_kv(&mut out, "modtool_first", bool_digit(self.modtool_first));
        push_kv(&mut out, "listview", self.listview_style);
        push_kv(
            &mut out,
            "g_autoShipCargo",
            bool_digit(self.auto_ship_cargo),
        );
        push_kv(&mut out, "g_debug", bool_digit(self.debug));
        push_kv(&mut out, "warning_ignore", bool_digit(self.warning_ignore));
        push_kv(&mut out, "last_product", &self.last_product);
        push_kv(&mut out, "last_farm", &self.last_farm);
        push_kv(&mut out, "last_factory", &self.last_factory);
        push_kv(&mut out, "last_item", &self.last_item);
        push_kv(&mut out, "last_vehicle", &self.last_vehicle);
        push_kv(&mut out, "last_public", &self.last_public);
        push_kv(
            &mut out,
            "auto_isMainFactory",
            bool_digit(self.auto_handle_main_factory),
        );
        push_kv(&mut out, "xmllint_options", &self.xmllint_options);
        // Keys added by the Rust port (see module docs): originally either
        // read-only or not persisted at all. Only non-default values are
        // emitted so a default/first-run file stays byte-identical to the
        // original 44-key INISAVE output (923-byte evidence shape).
        if !self.deep_scan {
            push_kv(&mut out, "deepscan", bool_digit(self.deep_scan));
        }
        if !self.intro {
            push_kv(&mut out, "intro", bool_digit(self.intro));
        }
        for line in &self.extra_lines {
            out.push_str(line);
            out.push_str("\r\n");
        }
        out.push_str("<users>\r\n");
        for user in &users {
            out.push_str(&user.name);
            out.push('=');
            out.push_str(&guid_text(user.base_guid));
            out.push_str("\r\n");
        }
        for line in &self.extra_user_lines {
            out.push_str(line);
            out.push_str("\r\n");
        }
        out.push_str("</users>\r\n");
        out
    }

    /// Save the configuration atomically as `<app_dir>\AssetEditor.ini`.
    ///
    /// On success the file is encoded with `self.encoding`; if the current
    /// encoding is Windows-1252 and the content is not representable, UTF-8
    /// is written instead and the preference is upgraded.
    pub fn save(&mut self, app_dir: &Path) -> Result<SaveOutcome, SettingsError> {
        let path = AppPaths::new(app_dir).config_file();
        self.save_file(&path)
    }

    /// Save the configuration atomically to an explicit path.
    pub fn save_file(&mut self, path: &Path) -> Result<SaveOutcome, SettingsError> {
        self.normalize_users();
        let text = self.render_ini();
        let requested = self.encoding;
        let (bytes, used) = match encode_text(&text, requested) {
            Ok(bytes) => (bytes, requested),
            Err(SettingsError::Encode { .. }) if requested == TextEncoding::Windows1252 => {
                let bytes = encode_text(&text, TextEncoding::Utf8)?;
                (bytes, TextEncoding::Utf8)
            }
            Err(other) => return Err(other),
        };
        atomic_write(path, &bytes)?;
        self.encoding = used;
        Ok(SaveOutcome {
            path: path.to_path_buf(),
            encoding: used,
            upgraded_encoding: used != requested,
            bytes: bytes.len(),
        })
    }

    /// Load `<app_dir>\AssetEditor.ini`, returning effective defaults when
    /// the file is missing.
    ///
    /// A missing file is not an error: the report has `existed == false`,
    /// which is the signal for the first-run dialog. Malformed values fall
    /// back to defaults and are listed in the report warnings. The configured
    /// game language is never rewritten here.
    pub fn load(app_dir: &Path) -> Result<SettingsLoad, SettingsError> {
        let paths = AppPaths::new(app_dir);
        let path = paths.config_file();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let settings = Settings::default();
                let game_texts_missing = !paths.texts_xml(&settings.game_language).is_file();
                return Ok(SettingsLoad {
                    report: SettingsLoadReport {
                        path,
                        existed: false,
                        encoding: settings.encoding,
                        bytes: 0,
                        keys_loaded: 0,
                        unknown_keys: 0,
                        users_loaded: 0,
                        legacy_lang_gui_de: false,
                        game_texts_missing,
                        warnings: Vec::new(),
                    },
                    settings,
                });
            }
            Err(source) => return Err(io_error(&path, source)),
        };
        let (text, encoding) = decode_text(&bytes);
        let mut parse = Settings::parse(&text);
        parse.settings.encoding = encoding;
        let game_texts_missing = !paths.texts_xml(&parse.settings.game_language).is_file();
        let mut warnings = parse.warnings;
        if game_texts_missing && paths.source_xml_dir().is_dir() {
            warnings.push(format!(
                "game text file {} is missing; effective game language falls back to English \
                 while the configured lang={} is preserved",
                paths.texts_xml(&parse.settings.game_language).display(),
                parse.settings.game_language.as_str()
            ));
        }
        Ok(SettingsLoad {
            settings: parse.settings,
            report: SettingsLoadReport {
                path,
                existed: true,
                encoding,
                bytes: bytes.len(),
                keys_loaded: parse.keys_loaded,
                unknown_keys: parse.unknown_keys,
                users_loaded: parse.users_loaded,
                legacy_lang_gui_de: parse.legacy_lang_gui_de,
                game_texts_missing,
                warnings,
            },
        })
    }

    /// Parse INI text without touching the filesystem.
    ///
    /// Missing keys keep their defaults, malformed known values keep the
    /// default and produce a warning, unknown lines are preserved in
    /// [`Settings::extra_lines`], and malformed `<users>` lines are preserved
    /// in [`Settings::extra_user_lines`].
    pub fn parse(text: &str) -> SettingsParse {
        parse_ini(text)
    }

    /// Select a user in the About dialog combo (`$IUSER` event,
    /// 65645–65652).
    ///
    /// * Known user (case-insensitive): becomes the current user and its
    ///   stored base GUID replaces `base_guid`.
    /// * Unknown user: is added with the current `base_guid`; the current
    ///   base GUID is kept.
    /// * Empty name: no change (`selected = false`).
    pub fn select_user(&mut self, name: &str) -> UserSelection {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return UserSelection {
                selected: false,
                added: false,
                user_name: self.user_name.clone(),
                base_guid: self.base_guid,
            };
        }
        if let Some(entry) = self
            .users
            .iter()
            .find(|user| user.name.eq_ignore_ascii_case(trimmed))
            .cloned()
        {
            self.user_name = entry.name.clone();
            self.base_guid = entry.base_guid;
            return UserSelection {
                selected: true,
                added: false,
                user_name: entry.name,
                base_guid: entry.base_guid,
            };
        }
        self.users
            .push(UserBaseGuid::new(trimmed.to_owned(), self.base_guid));
        self.user_name = trimmed.to_owned();
        UserSelection {
            selected: true,
            added: true,
            user_name: self.user_name.clone(),
            base_guid: self.base_guid,
        }
    }

    /// Set `base_guid` within the supported range and reconcile the current
    /// user's mapping.
    pub fn set_base_guid(&mut self, base_guid: u32) -> Result<(), SettingsError> {
        if !(BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&base_guid) {
            return Err(SettingsError::BaseGuidOutOfRange(base_guid));
        }
        self.base_guid = base_guid;
        self.normalize_users();
        Ok(())
    }

    /// `$BTSETTINGSCLOSE` (65734–65737): commit the user field and the base
    /// GUID field, adding the user if it is new and updating the mapping of
    /// an existing user (the original only added when absent, leaving stale
    /// mappings).
    pub fn update_current_user(
        &mut self,
        user_name: &str,
        base_guid: u32,
    ) -> Result<(), SettingsError> {
        if !(BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&base_guid) {
            return Err(SettingsError::BaseGuidOutOfRange(base_guid));
        }
        let trimmed = user_name.trim();
        self.user_name = if trimmed.is_empty() {
            DEFAULT_USER_NAME.to_owned()
        } else {
            trimmed.to_owned()
        };
        self.base_guid = base_guid;
        self.normalize_users();
        Ok(())
    }

    /// `$BTBASEGUIDINC`/`$BTBASEGUIDDEC` (65653–65660): move by `steps`
    /// thousand-GUID steps, clamping to `1400000000..=2100000000`.
    ///
    /// The original increment capped at `HIGHEST - 1000` and could move
    /// *down* from values above it; the port clamps to `HIGHEST`.
    pub fn adjust_base_guid(&mut self, steps: i32) -> u32 {
        let current = if (BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&self.base_guid) {
            i64::from(self.base_guid)
        } else {
            i64::from(DEFAULT_BASE_GUID)
        };
        let target = (current + i64::from(steps) * 1000)
            .clamp(i64::from(BASE_GUID_LOWEST), i64::from(BASE_GUID_HIGHEST));
        self.base_guid = target as u32;
        self.normalize_users();
        self.base_guid
    }

    /// Apply the About dialog's base GUID input (`LANGVALID($BTNEWBASEGUID)`,
    /// 55037–55053). Sets the validated value and reconciles users only when
    /// the input is valid; invalid input leaves settings untouched so the
    /// disabled Close button cannot commit it.
    pub fn try_set_base_guid_input(&mut self, input: &str) -> BaseGuidValidation {
        let validation = validate_base_guid_input(input);
        if let Some(value) = validation.value {
            self.base_guid = value;
            self.normalize_users();
        }
        validation
    }

    /// `$BTCHOOSEEDITOR` (65620–65623): accept the chosen editor only when
    /// the file exists.
    pub fn set_editor_if_exists(&mut self, path: &Path) -> bool {
        if path.is_file() {
            self.editor = path.to_string_lossy().into_owned();
            true
        } else {
            false
        }
    }

    /// `_PATHSPLIT` label text `$PSFILE & $PSEXT` shown in the About dialog
    /// (65541–65543): the executable's file name, or the whole string if it
    /// has no file-name component.
    pub fn editor_display_name(&self) -> String {
        editor_display_name(&self.editor)
    }
}

/// File-name label used by the About dialog (`_PATHSPLIT`).
pub fn editor_display_name(editor: &str) -> String {
    Path::new(editor)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| editor.to_owned())
}

/// Result of [`Settings::select_user`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSelection {
    /// Whether a user is selected (false for an empty name).
    pub selected: bool,
    /// Whether a new mapping was added.
    pub added: bool,
    /// Current user name after the selection.
    pub user_name: String,
    /// Current base GUID after the selection.
    pub base_guid: u32,
}

/// Outcome of [`Settings::save`] / [`Settings::save_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOutcome {
    /// File that was written.
    pub path: PathBuf,
    /// Encoding actually used.
    pub encoding: TextEncoding,
    /// True when a Windows-1252 file had to be upgraded to UTF-8.
    pub upgraded_encoding: bool,
    /// Number of bytes written.
    pub bytes: usize,
}

/// Result of [`Settings::parse`].
#[derive(Debug, Clone)]
pub struct SettingsParse {
    /// Parsed values with defaults applied.
    pub settings: Settings,
    /// Non-fatal problems found while parsing.
    pub warnings: Vec<String>,
    /// Number of recognised `key=value` lines (including duplicates and
    /// values that fell back to defaults).
    pub keys_loaded: usize,
    /// Number of valid `<users>` entry lines (including duplicates).
    pub users_loaded: usize,
    /// Number of unknown `key=value` lines preserved in
    /// [`Settings::extra_lines`].
    pub unknown_keys: usize,
    /// Whether the legacy `lang_gui=DE` spelling was seen.
    pub legacy_lang_gui_de: bool,
    /// Whether the `<users>` block reached EOF without `</users>`.
    pub unterminated_users_block: bool,
}

/// Result of [`Settings::load`].
#[derive(Debug, Clone)]
pub struct SettingsLoad {
    /// Effective configuration (defaults for a missing file).
    pub settings: Settings,
    /// Metadata about the file and parsing.
    pub report: SettingsLoadReport,
}

/// Metadata from [`Settings::load`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsLoadReport {
    /// Config file that was (or would have been) read.
    pub path: PathBuf,
    /// Whether the file existed.
    pub existed: bool,
    /// Detected encoding.
    pub encoding: TextEncoding,
    /// File size in bytes.
    pub bytes: usize,
    /// Recognised `key=value` lines.
    pub keys_loaded: usize,
    /// Unknown `key=value` lines preserved.
    pub unknown_keys: usize,
    /// Valid `<users>` entry lines.
    pub users_loaded: usize,
    /// Legacy `lang_gui=DE` was used.
    pub legacy_lang_gui_de: bool,
    /// `source_xml\texts_<configured language>.xml` is missing. The
    /// configured language is still preserved; see
    /// [`Settings::effective_game_language`].
    pub game_texts_missing: bool,
    /// Non-fatal problems (malformed values, missing game text file, ...).
    pub warnings: Vec<String>,
}

impl SettingsLoadReport {
    /// `INILOAD` 55258: the first-run dialog is shown when the config file is
    /// missing or Ctrl is held while starting.
    pub fn needs_setup(&self, ctrl_held: bool) -> bool {
        should_show_setup(self.existed, ctrl_held)
    }
}

/// Parse helper: `"1"`/`"0"` plus common textual booleans.
fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn bool_digit(value: bool) -> u8 {
    u8::from(value)
}

fn parse_i32(value: &str) -> Option<i32> {
    value
        .parse::<i64>()
        .ok()
        .and_then(|number| i32::try_from(number).ok())
}

/// Validate a persisted base GUID / user-mapping GUID: 10 ASCII digits in
/// `1400000000..=2100000000`.
fn parse_guid_value(value: &str) -> Option<u32> {
    let trimmed = value.trim();
    if trimmed.len() != 10 || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number: u64 = trimmed.parse().ok()?;
    if (u64::from(BASE_GUID_LOWEST)..=u64::from(BASE_GUID_HIGHEST)).contains(&number) {
        Some(number as u32)
    } else {
        None
    }
}

fn invalid_value(
    warnings: &mut Vec<String>,
    line_no: usize,
    key: &str,
    value: &str,
    expected: &str,
) {
    warnings.push(format!(
        "line {line_no}: invalid value {value:?} for {key:?} ({expected}); keeping the default"
    ));
}

fn push_kv(out: &mut String, key: &str, value: impl fmt::Display) {
    out.push_str(key);
    out.push('=');
    use std::fmt::Write as _;
    let _ = write!(out, "{value}");
    out.push_str("\r\n");
}

/// Find or add the mapping for `user_name`, set its GUID to `base_guid`, and
/// return the canonical spelling to store in `user_name`.
fn normalize_user_list(users: &mut Vec<UserBaseGuid>, user_name: &str, base_guid: u32) -> String {
    let wanted = if user_name.trim().is_empty() {
        DEFAULT_USER_NAME
    } else {
        user_name
    };
    if let Some(entry) = users
        .iter_mut()
        .find(|user| user.name.eq_ignore_ascii_case(wanted))
    {
        entry.base_guid = base_guid;
        entry.name.clone()
    } else {
        users.push(UserBaseGuid::new(wanted, base_guid));
        wanted.to_owned()
    }
}

fn apply_bool(
    field: &mut bool,
    value: &str,
    warnings: &mut Vec<String>,
    line_no: usize,
    key: &str,
) {
    match parse_bool(value) {
        Some(parsed) => *field = parsed,
        None => invalid_value(warnings, line_no, key, value, "expected 0/1 or true/false"),
    }
}

fn apply_i32(field: &mut i32, value: &str, warnings: &mut Vec<String>, line_no: usize, key: &str) {
    match parse_i32(value) {
        Some(parsed) => *field = parsed,
        None => invalid_value(warnings, line_no, key, value, "expected a 32-bit integer"),
    }
}

fn apply_non_empty_string(
    field: &mut String,
    value: &str,
    warnings: &mut Vec<String>,
    line_no: usize,
    key: &str,
) {
    if value.is_empty() {
        warnings.push(format!(
            "line {line_no}: empty value for {key:?}; keeping the default {:?}",
            field
        ));
    } else {
        *field = value.to_owned();
    }
}

fn upsert_user(users: &mut Vec<UserBaseGuid>, name: &str, base_guid: u32) {
    if let Some(entry) = users
        .iter_mut()
        .find(|user| user.name.eq_ignore_ascii_case(name))
    {
        entry.base_guid = base_guid;
    } else {
        users.push(UserBaseGuid::new(name, base_guid));
    }
}

/// The `INILOAD` parser (55135–55251) with exact keys, lossless preservation
/// and defaults for malformed values.
fn parse_ini(text: &str) -> SettingsParse {
    let mut settings = Settings::default();
    // The default user mapping is synthetic until the file is read; only
    // explicit `<users>` entries and the current user are kept below.
    settings.users.clear();
    let mut warnings: Vec<String> = Vec::new();
    let mut extras: Vec<String> = Vec::new();
    let mut extra_user_lines: Vec<String> = Vec::new();
    let mut users: Vec<UserBaseGuid> = Vec::new();
    let mut in_users = false;
    let mut keys_loaded = 0usize;
    let mut users_loaded = 0usize;
    let mut unknown_keys = 0usize;
    let mut legacy_lang_gui_de = false;

    for (index, raw_line) in text.split('\n').enumerate() {
        let line_no = index + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();

        if in_users {
            if trimmed.eq_ignore_ascii_case("</users>") {
                in_users = false;
                continue;
            }
            if trimmed.is_empty() {
                continue;
            }
            // Split at the LAST '=' so user names may contain '='. The old
            // StringSplit(line, "=") + count==2 check dropped such users.
            if let Some((name_part, value_part)) = trimmed.rsplit_once('=') {
                let name = name_part.trim();
                let value = value_part.trim();
                if !name.is_empty()
                    && let Some(base_guid) = parse_guid_value(value)
                {
                    upsert_user(&mut users, name, base_guid);
                    users_loaded += 1;
                    continue;
                }
            }
            warnings.push(format!(
                "line {line_no}: malformed <users> entry {trimmed:?}; preserved verbatim"
            ));
            extra_user_lines.push(line.to_owned());
            continue;
        }

        if trimmed.eq_ignore_ascii_case("<users>") {
            in_users = true;
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') || trimmed.starts_with(';') {
            extras.push(line.to_owned());
            continue;
        }
        let Some((raw_key, raw_value)) = line.split_once('=') else {
            // Bare lines are not interpreted (the old trailing-line
            // `$GGANNOPATH = $LINE` after EOF was unreachable dead code);
            // preserve them so nothing is lost.
            extras.push(line.to_owned());
            continue;
        };
        let key = raw_key.trim();
        let value = raw_value.trim();
        let lower = key.to_ascii_lowercase();
        let mut recognized = true;
        match lower.as_str() {
            "lang_gui" => {
                if value.eq_ignore_ascii_case("DE") {
                    // Legacy spelling from 55140: any case matched because
                    // AutoIt StringInStr is case-insensitive by default.
                    settings.language = Language::German;
                    legacy_lang_gui_de = true;
                } else {
                    match value.parse::<i64>() {
                        Ok(index) => {
                            match usize::try_from(index).ok().and_then(Language::from_index) {
                                Some(language) => settings.language = language,
                                None => invalid_value(
                                    &mut warnings,
                                    line_no,
                                    key,
                                    value,
                                    "expected 0..=10 or DE",
                                ),
                            }
                        }
                        Err(_) => invalid_value(
                            &mut warnings,
                            line_no,
                            key,
                            value,
                            "expected 0..=10 or DE",
                        ),
                    }
                }
            }
            "lang" => match GameLanguage::new(value) {
                Ok(language) => settings.game_language = language,
                Err(_) => warnings.push(format!(
                    "line {line_no}: invalid game language {value:?}; keeping {:?}",
                    settings.game_language.as_str()
                )),
            },
            "gamepath" => {
                if value.is_empty() {
                    warnings.push(format!(
                        "line {line_no}: empty gamepath; keeping {:?}",
                        settings.game_path.display()
                    ));
                } else {
                    settings.game_path = PathBuf::from(value);
                }
            }
            "editor" => {
                apply_non_empty_string(&mut settings.editor, value, &mut warnings, line_no, key)
            }
            "appmode" => match value.parse::<i64>().ok().and_then(AppMode::from_index) {
                Some(mode) => settings.app_mode = mode,
                None => invalid_value(&mut warnings, line_no, key, value, "expected 1..=6"),
            },
            "screenx" => apply_i32(&mut settings.window_x, value, &mut warnings, line_no, key),
            "screeny" => apply_i32(&mut settings.window_y, value, &mut warnings, line_no, key),
            "base_guid" => match parse_guid_value(value) {
                Some(base_guid) => settings.base_guid = base_guid,
                None => invalid_value(
                    &mut warnings,
                    line_no,
                    key,
                    value,
                    "expected a 10-digit GUID in 1400000000..=2100000000",
                ),
            },
            "switch_effect" => apply_bool(
                &mut settings.switch_effect,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "scan_anno_mod_folder" => apply_bool(
                &mut settings.scan_anno_mod_folder,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "use_cache" => apply_bool(&mut settings.use_cache, value, &mut warnings, line_no, key),
            "use_global_menu" => apply_bool(
                &mut settings.use_global_menu,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "item_preview" => apply_bool(
                &mut settings.item_preview,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "backup_mods" => apply_bool(
                &mut settings.backup_mods,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "autoinstall" => apply_bool(
                &mut settings.auto_install,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "autoinstallmodels" => apply_bool(
                &mut settings.auto_install_models,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "desaturate_value" => apply_i32(
                &mut settings.desaturate_value,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "manual_guid" => apply_bool(
                &mut settings.manual_guid,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "list_font" => {
                apply_non_empty_string(&mut settings.list_font, value, &mut warnings, line_no, key)
            }
            "docklands_autosave" => apply_bool(
                &mut settings.docklands_autosave,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "research_autosave" => apply_bool(
                &mut settings.research_autosave,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "docklands_bonus" => apply_bool(
                &mut settings.docklands_bonus,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "use_f_keys" => {
                apply_bool(&mut settings.use_f_keys, value, &mut warnings, line_no, key)
            }
            "research_bonus" => apply_bool(
                &mut settings.research_bonus,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "user_name" => {
                apply_non_empty_string(&mut settings.user_name, value, &mut warnings, line_no, key)
            }
            "latest_datafile" => apply_non_empty_string(
                &mut settings.latest_data_file,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "hide_unsupported" => apply_bool(
                &mut settings.hide_unsupported,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "animation" => apply_bool(&mut settings.animation, value, &mut warnings, line_no, key),
            "resettriggers" => apply_bool(
                &mut settings.create_reset_triggers,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "pck_overwrite" => apply_bool(
                &mut settings.pck_overwrite,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "pck_create_info" => apply_bool(
                &mut settings.pck_create_info,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "modtool_first" => apply_bool(
                &mut settings.modtool_first,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "listview" => match parse_i32(value) {
                Some(style) if (0..=4).contains(&style) => settings.listview_style = style,
                _ => invalid_value(&mut warnings, line_no, key, value, "expected 0..=4"),
            },
            "g_autoshipcargo" => apply_bool(
                &mut settings.auto_ship_cargo,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "g_debug" => apply_bool(&mut settings.debug, value, &mut warnings, line_no, key),
            "warning_ignore" => apply_bool(
                &mut settings.warning_ignore,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "last_product" => settings.last_product = value.to_owned(),
            "last_farm" => settings.last_farm = value.to_owned(),
            "last_factory" => settings.last_factory = value.to_owned(),
            "last_item" => settings.last_item = value.to_owned(),
            "last_vehicle" => settings.last_vehicle = value.to_owned(),
            "last_public" => settings.last_public = value.to_owned(),
            "auto_ismainfactory" => apply_bool(
                &mut settings.auto_handle_main_factory,
                value,
                &mut warnings,
                line_no,
                key,
            ),
            "xmllint_options" => settings.xmllint_options = value.to_owned(),
            "deepscan" => apply_bool(&mut settings.deep_scan, value, &mut warnings, line_no, key),
            "intro" => apply_bool(&mut settings.intro, value, &mut warnings, line_no, key),
            _ => {
                recognized = false;
                unknown_keys += 1;
                extras.push(line.to_owned());
            }
        }
        if recognized {
            keys_loaded += 1;
        }
    }

    if in_users {
        warnings.push(
            "<users> block reached end of file without </users>; parsed entries were kept"
                .to_owned(),
        );
    }

    settings.users = users;
    settings.extra_lines = extras;
    settings.extra_user_lines = extra_user_lines;
    settings.normalize_users();

    SettingsParse {
        settings,
        warnings,
        keys_loaded,
        users_loaded,
        unknown_keys,
        legacy_lang_gui_de,
        unterminated_users_block: in_users,
    }
}

// ---------------------------------------------------------------------------
// First-run setup, path and base-GUID validation (LANGVALID, SELECTANNOPATH)
// ---------------------------------------------------------------------------

/// Why a base-GUID input string was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BaseGuidInputError {
    /// The input was empty after trimming.
    Empty,
    /// The (possibly truncated) input contained a non-digit character.
    NotDecimal,
    /// The numeric value was outside `1400000000..=2100000000`.
    OutOfRange,
}

impl fmt::Display for BaseGuidInputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            BaseGuidInputError::Empty => "empty",
            BaseGuidInputError::NotDecimal => "not a decimal number",
            BaseGuidInputError::OutOfRange => "outside 1400000000..=2100000000",
        })
    }
}

/// Result of validating a base-GUID text field (`LANGVALID`, 55013–55030).
///
/// `LANGVALID` truncates inputs longer than 10 characters to the first 10 and
/// writes the truncated value back to the control. That legacy behaviour is
/// preserved (`truncated == true`). Unlike AutoIt's `Int()`, every character
/// of the 10-character value must be an ASCII digit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseGuidValidation {
    /// Original input as supplied.
    pub raw: String,
    /// Input after trimming and 10-character truncation; write this back to
    /// the edit control.
    pub normalized: String,
    /// Whether characters were dropped by the 10-character truncation.
    pub truncated: bool,
    /// Parsed GUID when valid.
    pub value: Option<u32>,
    /// Whether the field is valid (green / buttons enabled).
    pub valid: bool,
    /// Why the field is invalid.
    pub error: Option<BaseGuidInputError>,
}

/// Validate a base-GUID input field.
///
/// Legacy 10-character truncation is applied after trimming surrounding
/// whitespace. The normalized value must then be exactly 10 ASCII digits and
/// fall within [`BASE_GUID_LOWEST`]`..=`[`BASE_GUID_HIGHEST`].
pub fn validate_base_guid_input(input: &str) -> BaseGuidValidation {
    let trimmed = input.trim();
    let normalized: String = trimmed.chars().take(10).collect();
    let truncated = trimmed.chars().count() > 10;
    let (value, error) = if normalized.is_empty() {
        (None, Some(BaseGuidInputError::Empty))
    } else if !normalized.bytes().all(|byte| byte.is_ascii_digit()) {
        (None, Some(BaseGuidInputError::NotDecimal))
    } else {
        match normalized.parse::<u64>() {
            Ok(number)
                if (u64::from(BASE_GUID_LOWEST)..=u64::from(BASE_GUID_HIGHEST))
                    .contains(&number) =>
            {
                (Some(number as u32), None)
            }
            _ => (None, Some(BaseGuidInputError::OutOfRange)),
        }
    };
    BaseGuidValidation {
        raw: input.to_owned(),
        normalized,
        truncated,
        value,
        valid: value.is_some(),
        error,
    }
}

/// Whether `path` is an Anno 1800 game folder (`maindata\data0.rda` exists;
/// `LANGVALID` 55013, `SELECTANNOPATH` 64906).
pub fn is_valid_game_folder(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    path.join("maindata").join("data0.rda").is_file()
}

/// Validation state of the first-run dialog controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunValidation {
    /// `maindata\data0.rda` exists in the candidate folder (path field green).
    pub game_folder_ok: bool,
    /// Base-GUID field validation.
    pub base_guid: BaseGuidValidation,
    /// `Start` button enabled: both checks passed (55031–55036).
    pub can_start: bool,
}

/// `LANGVALID` with `$CTRL = 0` (55008–55036): validate the first-run dialog.
pub fn lang_valid_first_run(game_path: &Path, base_guid_input: &str) -> FirstRunValidation {
    let base_guid = validate_base_guid_input(base_guid_input);
    let game_folder_ok = is_valid_game_folder(game_path);
    FirstRunValidation {
        game_folder_ok,
        can_start: game_folder_ok && base_guid.valid,
        base_guid,
    }
}

/// `LANGVALID($CTRL)` with the About-dialog base-GUID field (55037–55053).
///
/// The GUI enables its Close/Set-User buttons when [`BaseGuidValidation::valid`]
/// is true; the normalized value should be written back when truncated.
pub fn lang_valid_settings(base_guid_input: &str) -> BaseGuidValidation {
    validate_base_guid_input(base_guid_input)
}

/// `INILOAD` 55258: show the first-run setup dialog when the config file was
/// missing (`$FILE = -1`) or Ctrl was held at startup (`ISPRESSED(11)`).
pub fn should_show_setup(config_existed: bool, ctrl_held: bool) -> bool {
    !config_existed || ctrl_held
}

/// Return value of `SELECTANNOPATH` (64903–64914): `1`, `0`, `-1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnnoPathSelection {
    /// Folder contains `maindata\data0.rda`; `$GGANNOPATH` was updated (1).
    Accepted,
    /// A non-empty folder without `data0.rda` was chosen; path unchanged (0).
    InvalidFolder,
    /// The folder dialog was cancelled / returned an empty path (-1).
    Cancelled,
}

impl AnnoPathSelection {
    /// The numeric AutoIt return value (1, 0, -1).
    pub const fn legacy_code(self) -> i32 {
        match self {
            AnnoPathSelection::Accepted => 1,
            AnnoPathSelection::InvalidFolder => 0,
            AnnoPathSelection::Cancelled => -1,
        }
    }
}

/// `SELECTANNOPATH` without the folder dialog: the GUI supplies the chosen
/// folder, and this updates `settings.game_path` only when it is valid.
pub fn apply_selected_anno_path(
    settings: &mut Settings,
    selected: Option<&Path>,
) -> AnnoPathSelection {
    let Some(path) = selected else {
        return AnnoPathSelection::Cancelled;
    };
    if path.as_os_str().is_empty() {
        return AnnoPathSelection::Cancelled;
    }
    if is_valid_game_folder(path) {
        settings.game_path = path.to_path_buf();
        AnnoPathSelection::Accepted
    } else {
        AnnoPathSelection::InvalidFolder
    }
}

/// State of the first-run language/setup dialog (`INILOAD` 55258–55388).
///
/// The GUI renders the controls; this type holds the values, validates them
/// and applies the "Start" action. The language buttons set both the UI
/// language and the matching game language, exactly like `$BTGER`/`$BTENG`
/// (55352–55386); other languages can be selected programmatically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunSetup {
    /// Selected GUI language (`$G_LANG`); default German.
    pub language: Language,
    /// Selected game language (`$G_GAME_LANGUAGE`); default German.
    pub game_language: GameLanguage,
    /// Folder shown in the path field (`$GGANNOPATH`).
    pub game_path: PathBuf,
    /// User name field (`$IUSER`), default `Pogobuckel` (55279).
    pub user_name: String,
    /// Base GUID field (`$IBASE_LANG`), default `1400000000` (55281).
    pub base_guid_input: String,
    /// Texture-quality radio choice, default `Good` (55309).
    pub texture_quality: TextureQuality,
    /// True for a truly fresh setup: applying replaces the synthetic default
    /// `<users>` entry instead of keeping it as a ghost user.
    pub replace_users_on_apply: bool,
}

impl FirstRunSetup {
    /// Fresh setup defaults (no config file): game folder from
    /// [`resolve_game_path`], German UI/game language, `Pogobuckel`,
    /// `1400000000`, texture quality `Good`.
    pub fn fresh(lookup: &dyn RegistryLookup, env: &dyn Fn(&str) -> Option<String>) -> Self {
        let resolution = resolve_game_path(lookup, env);
        Self {
            language: Language::German,
            game_language: Language::German.game_language(),
            game_path: resolution.path,
            user_name: DEFAULT_USER_NAME.to_owned(),
            base_guid_input: guid_text(DEFAULT_BASE_GUID),
            texture_quality: TextureQuality::Good,
            replace_users_on_apply: true,
        }
    }

    /// Setup initialized from an existing configuration (Ctrl-forced dialog,
    /// or `INILOAD` after parsing the INI). Keeps the configured game path,
    /// user and base GUID instead of overwriting them with the registry or
    /// hard-coded defaults (fixes 55279/55281/55274).
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            language: settings.language,
            game_language: settings.game_language.clone(),
            game_path: settings.game_path.clone(),
            user_name: settings.user_name.clone(),
            base_guid_input: settings.base_guid_text(),
            texture_quality: TextureQuality::Good,
            replace_users_on_apply: false,
        }
    }

    /// Choose fresh defaults or existing settings based on a prior
    /// [`Settings::load`] result.
    pub fn from_load(
        load: &SettingsLoad,
        lookup: &dyn RegistryLookup,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        if load.report.existed {
            Self::from_settings(&load.settings)
        } else {
            Self::fresh(lookup, env)
        }
    }

    /// Validate the path and base-GUID fields (`LANGVALID`, first-run branch).
    pub fn validate(&self) -> FirstRunValidation {
        lang_valid_first_run(&self.game_path, &self.base_guid_input)
    }

    /// Language button handler (55352–55386): sets the UI language and the
    /// matching game language.
    pub fn set_ui_language(&mut self, language: Language) {
        self.language = language;
        self.game_language = language.game_language();
    }

    /// Path picker handler (55322–55332): `None`/empty cancels, a valid
    /// folder is accepted and stored, an invalid folder is reported without
    /// changing the current path.
    pub fn select_anno_path(&mut self, selected: Option<&Path>) -> AnnoPathSelection {
        let Some(path) = selected else {
            return AnnoPathSelection::Cancelled;
        };
        if path.as_os_str().is_empty() {
            return AnnoPathSelection::Cancelled;
        }
        if is_valid_game_folder(path) {
            self.game_path = path.to_path_buf();
            AnnoPathSelection::Accepted
        } else {
            AnnoPathSelection::InvalidFolder
        }
    }

    /// "Start" button (55333–55351): validate and produce the configuration
    /// to save.
    ///
    /// The returned [`FirstRunStarted::settings`] is normalized and has the
    /// entered user mapped to the validated base GUID; the caller performs
    /// [`Settings::save`]. [`FirstRunStarted::texture_quality`] is the value
    /// for the following RDA extraction and is not stored in the INI.
    pub fn apply(&self, base: Settings) -> Result<FirstRunStarted, SettingsError> {
        let validation = self.validate();
        if !validation.game_folder_ok {
            return Err(SettingsError::FirstRunInvalid(format!(
                "game folder {} does not contain maindata/data0.rda",
                self.game_path.display()
            )));
        }
        let base_guid = validation.base_guid.value.ok_or_else(|| {
            SettingsError::FirstRunInvalid(format!(
                "base GUID input {:?} is invalid: {}",
                self.base_guid_input,
                validation
                    .base_guid
                    .error
                    .map_or_else(|| "unknown error".to_owned(), |error| error.to_string())
            ))
        })?;
        let mut settings = base;
        if self.replace_users_on_apply {
            settings.users.clear();
        }
        settings.language = self.language;
        settings.game_language = self.game_language.clone();
        settings.game_path = self.game_path.clone();
        let trimmed_name = self.user_name.trim();
        settings.user_name = if trimmed_name.is_empty() {
            DEFAULT_USER_NAME.to_owned()
        } else {
            trimmed_name.to_owned()
        };
        settings.base_guid = base_guid;
        settings.normalize_users();
        Ok(FirstRunStarted {
            settings,
            texture_quality: self.texture_quality,
        })
    }
}

/// Output of [`FirstRunSetup::apply`] ("Start" button).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunStarted {
    /// Configuration to save with [`Settings::save`].
    pub settings: Settings,
    /// Texture quality for the subsequent RDA extraction (`$G_TEXTURE_QUALITY`);
    /// not persisted.
    pub texture_quality: TextureQuality,
}

// ---------------------------------------------------------------------------
// Welcome marker / SHOWFIRSTRUN
// ---------------------------------------------------------------------------

/// Parsed `no_welcome` marker (55000–55004, 43059–43064, 43323–43329).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WelcomeMarker {
    /// First line: `$G_VERSION` that last showed the welcome screen.
    pub version: String,
    /// Remaining lines (the localized "delete me" hints).
    pub hints: Vec<String>,
}

/// Read `<app>\no_welcome`; `None` when missing or unreadable.
pub fn read_welcome_marker(app_dir: &Path) -> Option<WelcomeMarker> {
    let path = AppPaths::new(app_dir).no_welcome();
    let bytes = fs::read(path).ok()?;
    let text = decode_marker_text(&bytes);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
        .collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    let version = lines.first().cloned().unwrap_or_default();
    let hints = if lines.len() > 1 {
        lines.split_off(1)
    } else {
        Vec::new()
    };
    Some(WelcomeMarker { version, hints })
}

/// `$G_FIRST_RUN` decision for the current [`APP_VERSION`]
/// (`_STARTUP` 43059–43064, `CACHEINTACT` 43323–43329): true when
/// `no_welcome` is missing, unreadable, or its first line differs from the
/// version.
pub fn first_run_due(app_dir: &Path) -> bool {
    first_run_due_with_version(app_dir, APP_VERSION)
}

/// [`first_run_due`] for an explicit version (e.g. [`APP_VERSION_5_55`]).
pub fn first_run_due_with_version(app_dir: &Path, version: &str) -> bool {
    read_welcome_marker(app_dir).is_none_or(|marker| marker.version != version)
}

/// Write `<app>\no_welcome` exactly like `SHOWFIRSTRUN` (55000–55004): the
/// version line followed by the German and English "delete me" hints, CRLF
/// terminated, **UTF-8 without BOM**.
///
/// The observed original marker (`restart/state/no_welcome`) is 109 bytes for
/// [`APP_VERSION`]: `24.10.2022\r\n` + `Lösch mich, um die Willkommen-Seite
/// wieder zu zeigen.\r\n` (`ö` = `C3 B6`) + `Delete me to show welcome screen
/// again.\r\n`, no byte-order mark. The write is atomic.
/// [`read_welcome_marker`] also accepts CP1252/UTF-16 markers edited by other
/// tools.
pub fn write_welcome_marker(app_dir: &Path, version: &str) -> Result<PathBuf, SettingsError> {
    let path = AppPaths::new(app_dir).no_welcome();
    let text = format!("{version}\r\n{WELCOME_HINT_GERMAN}\r\n{WELCOME_HINT_ENGLISH}\r\n");
    atomic_write(&path, text.as_bytes())?;
    Ok(path)
}

/// Outcome of [`show_first_run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRunOutcome {
    /// Marker that was written (`no_welcome`).
    pub marker_path: PathBuf,
    /// Welcome help target (`modtool.htm#welcome`), to be shown exclusively
    /// by the GUI/WebView.
    pub target: HelpTarget,
    /// Version written to the marker.
    pub version: String,
}

/// `SHOWFIRSTRUN` (54998–55007): write `no_welcome` and request the
/// `#welcome` help page.
///
/// The embedded IE navigation is replaced by returning a [`HelpTarget`]; the
/// caller displays it and treats `$G_FIRST_RUN` as cleared
/// ([`first_run_due`] becomes false). The help file falls back to German if
/// the current language's HTML is missing.
pub fn show_first_run(
    app_dir: &Path,
    language: Language,
) -> Result<FirstRunOutcome, SettingsError> {
    let marker_path = write_welcome_marker(app_dir, APP_VERSION)?;
    let target = help_target(app_dir, language, HelpAnchor::Welcome);
    Ok(FirstRunOutcome {
        marker_path,
        target,
        version: APP_VERSION.to_owned(),
    })
}

// ---------------------------------------------------------------------------
// GETUSERGUID backend
// ---------------------------------------------------------------------------

/// Why a user-entered GUID was rejected (`GETUSERGUID`, 55926–55937).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UserGuidInputError {
    /// No input (or whitespace only).
    Empty,
    /// The input contains non-digit characters.
    NotDecimal,
    /// The decimal value is outside [`GUID_MIN`]`..=`[`GUID_MAX`].
    OutOfRange,
}

impl fmt::Display for UserGuidInputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            UserGuidInputError::Empty => "empty",
            UserGuidInputError::NotDecimal => "not a decimal number",
            UserGuidInputError::OutOfRange => "outside 1400000000..=2100000000",
        })
    }
}

/// Validate a GUID typed into the `GETUSERGUID` dialog.
///
/// The dialog accepted anything `Number()` could convert and only checked
/// the numeric range, so `"1400000000.5"` or `"1.4e9"` could pass; the port
/// requires decimal digits and a value in [`GUID_MIN`]`..=`[`GUID_MAX`].
pub fn validate_user_guid_input(input: &str) -> Result<u32, UserGuidInputError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(UserGuidInputError::Empty);
    }
    if !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(UserGuidInputError::NotDecimal);
    }
    match trimmed.parse::<u64>() {
        Ok(number) if (u64::from(GUID_MIN)..=u64::from(GUID_MAX)).contains(&number) => {
            Ok(number as u32)
        }
        _ => Err(UserGuidInputError::OutOfRange),
    }
}

/// `GETFREEGUID` (57401–57410): first unused GUID from `base` upward.
///
/// The search starts at `max(base, GUID_MIN)` so the default offered to the
/// user is always acceptable, and stops at [`GUID_MAX`] (the original had no
/// upper bound and could offer a value the dialog then rejected).
pub fn next_free_guid(base: u32, is_used: impl Fn(u32) -> bool) -> Option<u32> {
    let mut candidate = base.max(GUID_MIN);
    loop {
        if candidate > GUID_MAX {
            return None;
        }
        if !is_used(candidate) {
            return Some(candidate);
        }
        candidate = candidate.checked_add(1)?;
    }
}

/// Result of [`UserGuidPrompt::submit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserGuidSubmit {
    /// The dialog accepts the value and closes with this GUID.
    Accepted(u32),
    /// The dialog stays open and shows the "invalid" hint (55933–55935).
    Invalid(UserGuidInputError),
}

/// Result of [`UserGuidPrompt::cancel`].
///
/// The prompt never reserves the auto-allocated default, so nothing needs to
/// be popped; if a caller pre-reserved [`Self::released_candidate`] it must
/// release it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserGuidCancel {
    /// The auto-allocated default that was shown and is not accepted.
    pub released_candidate: Option<u32>,
}

/// Backend state of the `GETUSERGUID` input dialog (55898–55943).
///
/// * Opening with an empty default input allocates the first free GUID from
///   `base` (`GETFREEGUID($G_BASEGUID)`, 55915) as the initial value, without
///   mutating the caller's used-GUID registry.
/// * Opening with a non-empty default (`$DEF`) shows that value and does not
///   allocate anything.
/// * `submit` validates the input; invalid input keeps the dialog open and
///   increments [`Self::invalid_attempts`] (the GUI shows "invalid" for
///   750 ms).
/// * `cancel` reports the unused auto candidate; the caller reserves only
///   the GUID returned by an accepted `submit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserGuidPrompt {
    base_guid: u32,
    auto_candidate: Option<u32>,
    input: String,
    accepted: Option<u32>,
    cancelled: bool,
    invalid_attempts: usize,
}

impl UserGuidPrompt {
    /// Open the dialog.
    ///
    /// `is_used` must reflect the current used-GUID set (the same predicate
    /// that `GETFREEGUID` uses). `default_input` mirrors `$DEF`: `None` or
    /// `Some("")` triggers auto-allocation; a non-empty value is shown as-is.
    pub fn open(
        base_guid: u32,
        is_used: impl Fn(u32) -> bool,
        default_input: Option<&str>,
    ) -> Self {
        let explicit = default_input.filter(|value| !value.is_empty());
        let auto_candidate = match explicit {
            Some(_) => None,
            None => next_free_guid(base_guid, is_used),
        };
        let input = match explicit {
            Some(value) => value.to_owned(),
            None => auto_candidate.map(guid_text).unwrap_or_default(),
        };
        Self {
            base_guid,
            auto_candidate,
            input,
            accepted: None,
            cancelled: false,
            invalid_attempts: 0,
        }
    }

    /// `$G_BASEGUID` the dialog was opened with.
    pub fn base_guid(&self) -> u32 {
        self.base_guid
    }

    /// The free GUID allocated for the default input (`GETFREEGUID` result).
    pub fn auto_candidate(&self) -> Option<u32> {
        self.auto_candidate
    }

    /// Current text of the input field.
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Update the input field (ignored after accept/cancel).
    pub fn set_input(&mut self, input: impl Into<String>) {
        if self.is_open() {
            self.input = input.into();
        }
    }

    /// Whether the dialog is still waiting for input.
    pub fn is_open(&self) -> bool {
        self.accepted.is_none() && !self.cancelled
    }

    /// Number of rejected `submit` attempts (for "invalid" hint tests).
    pub fn invalid_attempts(&self) -> usize {
        self.invalid_attempts
    }

    /// GUID returned when the dialog was accepted.
    pub fn accepted_guid(&self) -> Option<u32> {
        self.accepted
    }

    /// OK button (`$_OK`): validate and accept.
    pub fn submit(&mut self) -> UserGuidSubmit {
        if let Some(accepted) = self.accepted {
            return UserGuidSubmit::Accepted(accepted);
        }
        if self.cancelled {
            return UserGuidSubmit::Invalid(UserGuidInputError::Empty);
        }
        match validate_user_guid_input(&self.input) {
            Ok(guid) => {
                self.accepted = Some(guid);
                self.input = guid_text(guid);
                UserGuidSubmit::Accepted(guid)
            }
            Err(error) => {
                self.invalid_attempts += 1;
                UserGuidSubmit::Invalid(error)
            }
        }
    }

    /// Cancel / secondary click (55923–55925). The auto-allocated default is
    /// not reserved by this API; the caller only reserves an accepted GUID.
    pub fn cancel(&mut self) -> UserGuidCancel {
        self.cancelled = true;
        UserGuidCancel {
            released_candidate: self.auto_candidate,
        }
    }
}

// ---------------------------------------------------------------------------
// ASKAUTOINSTALL
// ---------------------------------------------------------------------------

/// Explicit result of [`ask_auto_install`] / [`resolve_auto_install`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoInstallDecision {
    /// Whether the completed mod should be installed (`$GINSTALLFLAG > 0`).
    pub install: bool,
    /// Whether the user was asked ("Install MOD?").
    pub prompted: bool,
    /// `$GINSTALLFLAG` value to use: 1 when installing, 0 when not.
    pub install_flag: u32,
}

/// Two-phase form of `ASKAUTOINSTALL` (58842–58849): decide from settings and
/// an optional user answer.
///
/// * `auto_install == true`: installs without asking; `answer` is ignored.
/// * `auto_install == false`: `Some(true)` installs, `Some(false)`/`None`
///   declines. Declining returns `install_flag == 0`, fixing the original
///   which left a previously checked "Save & Install" flag set.
pub fn resolve_auto_install(settings: &Settings, answer: Option<bool>) -> AutoInstallDecision {
    if settings.auto_install {
        AutoInstallDecision {
            install: true,
            prompted: false,
            install_flag: 1,
        }
    } else {
        match answer {
            Some(true) => AutoInstallDecision {
                install: true,
                prompted: true,
                install_flag: 1,
            },
            Some(false) | None => AutoInstallDecision {
                install: false,
                prompted: true,
                install_flag: 0,
            },
        }
    }
}

/// `ASKAUTOINSTALL` without the message box: when auto-install is disabled,
/// `confirm` is called with [`AUTO_INSTALL_QUESTION`] (the caller should
/// translate it and show its YES/NO dialog). The returned decision tells the
/// caller whether to install the mod from `new_mods` (for example through
/// `modtool-mods`' transactional store with `backup_mods` as the collision
/// policy).
pub fn ask_auto_install<F>(settings: &Settings, confirm: F) -> AutoInstallDecision
where
    F: FnOnce(&str) -> bool,
{
    if settings.auto_install {
        return resolve_auto_install(settings, None);
    }
    let answer = confirm(AUTO_INSTALL_QUESTION);
    resolve_auto_install(settings, Some(answer))
}

// ---------------------------------------------------------------------------
// app_running marker, EXITAPP and RELOADAPP
// ---------------------------------------------------------------------------

/// Write `<app>\Temp\app_running` (`_STARTUP` 42987–42989).
pub fn mark_app_running(app_dir: &Path) -> Result<PathBuf, SettingsError> {
    let path = AppPaths::new(app_dir).running_marker();
    atomic_write(&path, APP_RUNNING_CONTENT.as_bytes())?;
    Ok(path)
}

/// Whether the crash marker from a previous run exists (42958).
pub fn app_running_marker_present(app_dir: &Path) -> bool {
    AppPaths::new(app_dir).running_marker().is_file()
}

/// Delete `<app>\Temp\app_running` (61318, 65746); returns whether it existed.
pub fn clear_app_running(app_dir: &Path) -> Result<bool, SettingsError> {
    let path = AppPaths::new(app_dir).running_marker();
    match fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(io_error(&path, source)),
    }
}

/// Plan returned by [`prepare_exit`] (`EXITAPP`, 61313–61323).
///
/// After this call the configuration is saved and the crash marker removed.
/// The GUI/cache layers must still: perform the cache write when
/// [`Self::write_caches`] is true (`CACHEFILES`, 61317), hide history,
/// destroy the cursor, close the library handle, stop the watchdog and shut
/// GDI+ down, then exit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitPlan {
    /// Configuration file written by [`Settings::save`].
    pub settings_path: PathBuf,
    /// Whether `CACHEFILES` should run (`$G_USECACHE = "1"`, 61317).
    pub write_caches: bool,
    /// Whether `Temp\app_running` existed and was removed.
    pub running_marker_removed: bool,
    /// True whenever the caller still has to perform GUI/process cleanup.
    pub gui_cleanup_required: bool,
}

/// `EXITAPP` backend: save the INI, request cache writing when `use_cache` is
/// enabled, and remove the `app_running` marker.
pub fn prepare_exit(settings: &mut Settings, app_dir: &Path) -> Result<ExitPlan, SettingsError> {
    let saved = settings.save(app_dir)?;
    let write_caches = settings.use_cache;
    let running_marker_removed = clear_app_running(app_dir)?;
    Ok(ExitPlan {
        settings_path: saved.path,
        write_caches,
        running_marker_removed,
        gui_cleanup_required: true,
    })
}

/// Plan returned by [`prepare_restart`] (`RELOADAPP`, 65744–65749).
///
/// The original saved the INI, deleted `app_running`, launched the old
/// `AssetEditor.exe` and exited without waiting or writing caches. The port
/// returns the saved path and cache request; the caller performs the restart
/// (`modtool-gui::app::run` consumes the F44 `AboutOutcome` through
/// `settings_ui::take_restart_request` / `apply_about_outcome` and rebuilds
/// the engine in-process) and never launches the legacy executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartPlan {
    /// Configuration file written by [`Settings::save`].
    pub settings_path: PathBuf,
    /// Whether cache files should be written before restarting. The original
    /// skipped this; the fix keeps `use_cache` semantics consistent.
    pub write_caches: bool,
    /// Whether `Temp\app_running` existed and was removed.
    pub running_marker_removed: bool,
}

/// `RELOADAPP` backend: save the INI, request cache writing when enabled and
/// remove the crash marker. The caller performs the restart (in-process
/// rebuild in `modtool-gui::app::run`).
pub fn prepare_restart(
    settings: &mut Settings,
    app_dir: &Path,
) -> Result<RestartPlan, SettingsError> {
    let saved = settings.save(app_dir)?;
    let write_caches = settings.use_cache;
    let running_marker_removed = clear_app_running(app_dir)?;
    Ok(RestartPlan {
        settings_path: saved.path,
        write_caches,
        running_marker_removed,
    })
}

// ---------------------------------------------------------------------------
// Local help: anchors, targets, window state and navigation (INITHTML /
// SHOWHTML / INFOBOX / CHECKHTML)
// ---------------------------------------------------------------------------

/// Help bookmarks used by `INFOBOX` (`#settings`, `#buildmenu`, ...),
/// `SHOWFIRSTRUN` (`#welcome`) and the help toolbar (`#title`, `#content`).
///
/// The values are the literal `name="..."` anchors of the shipped
/// `html/Ger/modtool.htm`. `#startoptions` exists in the HTML but the
/// original never wired `$BTHELPGLOBAL` to it; it is exposed here as
/// [`GLOBAL_HELP_ANCHOR`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HelpAnchor {
    /// `#welcome` — `SHOWFIRSTRUN` (55005).
    Welcome,
    /// `#settings` — `CREATEABOUTGUI` help button (65662).
    Settings,
    /// `#startoptions` — help for `CREATEGLOBALGUI` (button created at
    /// 65059 but never handled; fixed here).
    StartOptions,
    /// `#content` — `$IDBUTTON_CONTENT` (68282).
    Content,
    /// `#title` — `$IDBUTTON_HOME` (68286).
    Title,
    /// `#trigger` — trigger help (52259).
    Trigger,
    /// `#savemod` — save dialog help (53217).
    SaveMod,
    /// `#ignorelist` — ignore list help (58419).
    IgnoreList,
    /// `#fertilities` — fertility help (58777).
    Fertilities,
    /// `#modcomposer` — mod composer help (63972).
    ModComposer,
    /// `#emergency_trigger` — emergency trigger help (64445).
    EmergencyTrigger,
    /// `#modmanager` — mod manager help (64689).
    ModManager,
    /// `#fixguids` — duplicate GUID fixer help (67131).
    FixGuids,
    /// `#buildmenu` — build menu help (67643).
    BuildMenu,
    /// `#guidmanager` — GUID manager help (67932).
    GuidManager,
    /// `#splitter` — asset splitter help (68663).
    Splitter,
    /// `#docklands` — docklands help (69152, 68326).
    Docklands,
    /// `#research` — research help (70169, 68330).
    Research,
    /// `#demands` — demand help (71672).
    Demands,
    /// `#producteditor` — product help (71703, 68302).
    ProductEditor,
    /// `#targets` — target help (71894, 72441, 74120).
    Targets,
    /// `#farmeditor` — farm help (71898, 68306).
    FarmEditor,
    /// `#Region` — region help (71907, 72447; capital R in the HTML).
    Region,
    /// `#factoryeditor` — factory help (72443, 68310).
    FactoryEditor,
    /// `#changeinput` — input help (72912).
    ChangeInput,
    /// `#originlist` — origin list help (73016).
    OriginList,
    /// `#targetlist` — target list help (73020).
    ///
    /// The shipped `html/Ger/modtool.htm` contains no bookmark with this
    /// name (the original IE viewer silently showed the top of the page).
    /// The tag is kept so the ported help action stays identical and a
    /// corrected help file can provide the bookmark.
    TargetList,
    /// `#itemeditor` — item help (73020, 68314).
    ItemEditor,
    /// `#addGoods` — add-goods help (73029; camel case in the HTML).
    AddGoods,
    /// `#harbouractivity` — harbour activity help (73031).
    HarbourActivity,
    /// `#booster` — booster help (73033).
    Booster,
    /// `#shipeditor` — ship help (73695, 68318).
    ShipEditor,
    /// `#publiceditor` — public help (74220, 68322).
    PublicEditor,
    /// `#trelawney` — Trelawney help (77213).
    Trelawney,
}

impl HelpAnchor {
    /// Every anchor in declaration order.
    pub const ALL: [HelpAnchor; 34] = [
        HelpAnchor::Welcome,
        HelpAnchor::Settings,
        HelpAnchor::StartOptions,
        HelpAnchor::Content,
        HelpAnchor::Title,
        HelpAnchor::Trigger,
        HelpAnchor::SaveMod,
        HelpAnchor::IgnoreList,
        HelpAnchor::Fertilities,
        HelpAnchor::ModComposer,
        HelpAnchor::EmergencyTrigger,
        HelpAnchor::ModManager,
        HelpAnchor::FixGuids,
        HelpAnchor::BuildMenu,
        HelpAnchor::GuidManager,
        HelpAnchor::Splitter,
        HelpAnchor::Docklands,
        HelpAnchor::Research,
        HelpAnchor::Demands,
        HelpAnchor::ProductEditor,
        HelpAnchor::Targets,
        HelpAnchor::FarmEditor,
        HelpAnchor::Region,
        HelpAnchor::FactoryEditor,
        HelpAnchor::ChangeInput,
        HelpAnchor::OriginList,
        HelpAnchor::TargetList,
        HelpAnchor::ItemEditor,
        HelpAnchor::AddGoods,
        HelpAnchor::HarbourActivity,
        HelpAnchor::Booster,
        HelpAnchor::ShipEditor,
        HelpAnchor::PublicEditor,
        HelpAnchor::Trelawney,
    ];

    /// The fragment without the leading `#`, exactly as written in the HTML.
    pub const fn as_str(self) -> &'static str {
        match self {
            HelpAnchor::Welcome => "welcome",
            HelpAnchor::Settings => "settings",
            HelpAnchor::StartOptions => "startoptions",
            HelpAnchor::Content => "content",
            HelpAnchor::Title => "title",
            HelpAnchor::Trigger => "trigger",
            HelpAnchor::SaveMod => "savemod",
            HelpAnchor::IgnoreList => "ignorelist",
            HelpAnchor::Fertilities => "fertilities",
            HelpAnchor::ModComposer => "modcomposer",
            HelpAnchor::EmergencyTrigger => "emergency_trigger",
            HelpAnchor::ModManager => "modmanager",
            HelpAnchor::FixGuids => "fixguids",
            HelpAnchor::BuildMenu => "buildmenu",
            HelpAnchor::GuidManager => "guidmanager",
            HelpAnchor::Splitter => "splitter",
            HelpAnchor::Docklands => "docklands",
            HelpAnchor::Research => "research",
            HelpAnchor::Demands => "demands",
            HelpAnchor::ProductEditor => "producteditor",
            HelpAnchor::Targets => "targets",
            HelpAnchor::FarmEditor => "farmeditor",
            HelpAnchor::Region => "Region",
            HelpAnchor::FactoryEditor => "factoryeditor",
            HelpAnchor::ChangeInput => "changeinput",
            HelpAnchor::OriginList => "originlist",
            HelpAnchor::TargetList => "targetlist",
            HelpAnchor::ItemEditor => "itemeditor",
            HelpAnchor::AddGoods => "addGoods",
            HelpAnchor::HarbourActivity => "harbouractivity",
            HelpAnchor::Booster => "booster",
            HelpAnchor::ShipEditor => "shipeditor",
            HelpAnchor::PublicEditor => "publiceditor",
            HelpAnchor::Trelawney => "trelawney",
        }
    }

    /// Parse `tag` with or without a leading `#`, case-insensitively, and
    /// return the canonical anchor.
    pub fn from_tag(tag: &str) -> Option<HelpAnchor> {
        let trimmed = tag.trim();
        let name = trimmed.strip_prefix('#').unwrap_or(trimmed);
        HelpAnchor::ALL
            .into_iter()
            .find(|anchor| anchor.as_str().eq_ignore_ascii_case(name))
    }
}

impl fmt::Display for HelpAnchor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "#{}", self.as_str())
    }
}

/// Help anchor of the About dialog's help button (65662).
pub const ABOUT_HELP_ANCHOR: HelpAnchor = HelpAnchor::Settings;
/// Help anchor for the Start-options dialog (`#startoptions`; the original
/// created `$BTHELPGLOBAL` at 65059 but had no handler for it).
pub const GLOBAL_HELP_ANCHOR: HelpAnchor = HelpAnchor::StartOptions;

/// Help file resolution result (`INFOBOX` 68268–68274).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpFile {
    /// Resolved HTML path.
    pub path: PathBuf,
    /// True when the requested language was missing and German was chosen.
    pub fallback_to_german: bool,
    /// Whether the returned file exists.
    pub exists: bool,
}

/// Find `html\<suffix>\modtool.htm`, tolerating case differences in the
/// directory name (the shipped directory is `html\Ger` while `$G_LANG_SUFFIX`
/// is `ger`; Windows hides this, case-sensitive filesystems do not).
fn help_file_for(app_dir: &Path, language: Language) -> PathBuf {
    if let Ok(entries) = fs::read_dir(app_dir.join("html")) {
        let mut matches: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case(language.suffix()))
            })
            .map(|entry| entry.path().join("modtool.htm"))
            .filter(|candidate| candidate.is_file())
            .collect();
        matches.sort();
        if let Some(found) = matches.into_iter().next() {
            return found;
        }
    }
    // No matching directory (or no readable html dir): return the canonical
    // path so callers can report the missing location.
    html_home_path(app_dir, language)
}

/// Resolve the local help page for `language`, falling back to the German
/// page like `INFOBOX` (68270–68272).
///
/// `SHOWFIRSTRUN` (54999) did not have this fallback; applying it there too
/// is a deliberate fix. If neither file exists, `exists == false` and the
/// requested path is returned.
pub fn resolve_help_file(app_dir: &Path, language: Language) -> HelpFile {
    let current = help_file_for(app_dir, language);
    if current.is_file() {
        return HelpFile {
            path: current,
            fallback_to_german: false,
            exists: true,
        };
    }
    if language != Language::German {
        let german = help_file_for(app_dir, Language::German);
        if german.is_file() {
            return HelpFile {
                path: german,
                fallback_to_german: true,
                exists: true,
            };
        }
    }
    HelpFile {
        path: current,
        fallback_to_german: false,
        exists: false,
    }
}

/// A resolved local help destination plus its toolbar fragment.
///
/// The embedded IE COM object is gone; a WebView or the system browser can
/// load [`Self::file`] and jump to [`Self::tag`], or use [`Self::uri`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpTarget {
    /// Local HTML file (`html\<lang>\modtool.htm`).
    pub file: PathBuf,
    /// Known anchor, when the fragment was recognised.
    pub anchor: Option<HelpAnchor>,
    /// Fragment text without `#` (empty for the bare page).
    pub tag: String,
    /// `file:///...` URL including `#fragment` (`_IENavigate` replacement).
    pub uri: String,
}

impl HelpTarget {
    /// The fragment with a leading `#`, if any.
    pub fn fragment(&self) -> Option<String> {
        if self.tag.is_empty() {
            None
        } else {
            Some(format!("#{}", self.tag))
        }
    }
}

/// Build a `file://` URL for a local path, percent-encoding everything except
/// RFC 3986 unreserved characters, `/` and `:`.
pub fn file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    let mut encoded = String::new();
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/' | b':') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    if raw.starts_with('/') {
        url.push_str(&encoded);
    } else {
        url.push('/');
        url.push_str(&encoded);
    }
    url
}

/// Resolve `anchor` against the help page for `language`.
pub fn help_target(app_dir: &Path, language: Language, anchor: HelpAnchor) -> HelpTarget {
    let file = resolve_help_file(app_dir, language).path;
    let tag = anchor.as_str().to_owned();
    let uri = format!("{}#{}", file_url(&file), tag);
    HelpTarget {
        file,
        anchor: Some(anchor),
        tag,
        uri,
    }
}

/// Resolve an arbitrary `SHOWHTML` tag (with or without `#`); unknown tags
/// are kept verbatim and `anchor` is `None`.
pub fn help_target_tag(app_dir: &Path, language: Language, tag: &str) -> HelpTarget {
    let trimmed = tag.trim();
    let bare = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let file = resolve_help_file(app_dir, language).path;
    if bare.is_empty() {
        return HelpTarget {
            uri: file_url(&file),
            file,
            anchor: None,
            tag: String::new(),
        };
    }
    let anchor = HelpAnchor::from_tag(bare);
    let tag = match anchor {
        Some(anchor) => anchor.as_str().to_owned(),
        None => bare.to_owned(),
    };
    let uri = format!("{}#{}", file_url(&file), tag);
    HelpTarget {
        file,
        anchor,
        tag,
        uri,
    }
}

/// State of the help window (`$HTMLGUI`, `$G_HELP_ON`, position).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpWindow {
    /// Left edge after centering or the last `INFOBOX` move.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Window width (640, 68346–68349).
    pub width: i32,
    /// Window height (590).
    pub height: i32,
    /// Whether `INITHTML` has created the window.
    pub open: bool,
    /// Whether the window is visible (`$G_HELP_ON`).
    pub visible: bool,
    /// Whether the window is on top (`$EXCLUSIVE`).
    pub exclusive: bool,
}

impl HelpWindow {
    fn closed() -> Self {
        Self {
            x: 0,
            y: 0,
            width: HELP_WINDOW_WIDTH,
            height: HELP_WINDOW_HEIGHT,
            open: false,
            visible: false,
            exclusive: true,
        }
    }
}

/// Toolbar control of the help window (INITHTML 68364–68416, CHECKHTML
/// 68279–68340).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HelpControl {
    /// `$IDBUTTON_CONTENT` → `#content`.
    Content,
    /// `$IDBUTTON_HOME` → `#title`.
    Home,
    /// `$IDBUTTON_BACK` → IE back.
    Back,
    /// `$IDBUTTON_FORWARD` → IE forward.
    Forward,
    /// `$IDBUTTON_STOP` → IE stop.
    Stop,
    /// `$IDBUTTON_EXIT` → hide the window.
    Exit,
    /// `$IDBUTTON_PRODUCT` → `#producteditor`.
    Product,
    /// `$IDBUTTON_FARM` → `#farmeditor`.
    Farm,
    /// `$IDBUTTON_FACTORY` → `#factoryeditor`.
    Factory,
    /// `$IDBUTTON_ITEM` → `#itemeditor`.
    Item,
    /// `$IDBUTTON_SHIP` → `#shipeditor`.
    Ship,
    /// `$IDBUTTON_PUBLIC` → `#publiceditor`.
    Public,
    /// `$IDBUTTON_DOCKLANDS` → `#docklands`.
    Docklands,
    /// `$IDBUTTON_RESEARCH` → `#research`.
    Research,
    /// `$IDBUTTON_VIDEOS` → open [`WEBSITE_URL`] (`SHOWVIDEO`).
    Videos,
    /// `$IDBUTTON_VIDEOSCLOSE` → close the video window and re-show help.
    VideosClose,
}

impl HelpControl {
    /// Every toolbar control handled by `CHECKHTML`.
    pub const ALL: [HelpControl; 16] = [
        HelpControl::Content,
        HelpControl::Home,
        HelpControl::Back,
        HelpControl::Forward,
        HelpControl::Stop,
        HelpControl::Exit,
        HelpControl::Product,
        HelpControl::Farm,
        HelpControl::Factory,
        HelpControl::Item,
        HelpControl::Ship,
        HelpControl::Public,
        HelpControl::Docklands,
        HelpControl::Research,
        HelpControl::Videos,
        HelpControl::VideosClose,
    ];

    /// AutoIt control variable name (without `$`).
    pub const fn source_name(self) -> &'static str {
        match self {
            HelpControl::Content => "IDBUTTON_CONTENT",
            HelpControl::Home => "IDBUTTON_HOME",
            HelpControl::Back => "IDBUTTON_BACK",
            HelpControl::Forward => "IDBUTTON_FORWARD",
            HelpControl::Stop => "IDBUTTON_STOP",
            HelpControl::Exit => "IDBUTTON_EXIT",
            HelpControl::Product => "IDBUTTON_PRODUCT",
            HelpControl::Farm => "IDBUTTON_FARM",
            HelpControl::Factory => "IDBUTTON_FACTORY",
            HelpControl::Item => "IDBUTTON_ITEM",
            HelpControl::Ship => "IDBUTTON_SHIP",
            HelpControl::Public => "IDBUTTON_PUBLIC",
            HelpControl::Docklands => "IDBUTTON_DOCKLANDS",
            HelpControl::Research => "IDBUTTON_RESEARCH",
            HelpControl::Videos => "IDBUTTON_VIDEOS",
            HelpControl::VideosClose => "IDBUTTON_VIDEOSCLOSE",
        }
    }

    /// Visible label in `INITHTML` (68366–68416). `Stop` is a legacy global
    /// that the 5.5 toolbar does not create; its label is recorded for
    /// completeness.
    pub const fn label(self) -> &'static str {
        match self {
            HelpControl::Content => "Content",
            HelpControl::Home => "Home",
            HelpControl::Back => "<<",
            HelpControl::Forward => ">>",
            HelpControl::Stop => "Stop",
            HelpControl::Exit => "Close",
            HelpControl::Product => "Products",
            HelpControl::Farm => "Farms",
            HelpControl::Factory => "Factories",
            HelpControl::Item => "Items",
            HelpControl::Ship => "Ships",
            HelpControl::Public => "Public",
            HelpControl::Docklands => "Docklands",
            HelpControl::Research => "Research",
            HelpControl::Videos => "Website",
            HelpControl::VideosClose => "Close",
        }
    }

    /// Look up a control by its AutoIt variable name (with or without `$`),
    /// case-insensitively.
    pub fn from_source_name(name: &str) -> Option<HelpControl> {
        let trimmed = name.trim().trim_start_matches('$');
        HelpControl::ALL
            .into_iter()
            .find(|control| control.source_name().eq_ignore_ascii_case(trimmed))
    }

    /// Translate a click into the action `CHECKHTML` performs.
    pub const fn command(self) -> HelpCommand {
        match self {
            HelpControl::Content => HelpCommand::Navigate {
                anchor: HelpAnchor::Content,
                refresh: true,
            },
            HelpControl::Home => HelpCommand::Navigate {
                anchor: HelpAnchor::Title,
                refresh: true,
            },
            HelpControl::Back => HelpCommand::Back,
            HelpControl::Forward => HelpCommand::Forward,
            HelpControl::Stop => HelpCommand::Stop,
            HelpControl::Exit => HelpCommand::Hide,
            HelpControl::Product => HelpCommand::Navigate {
                anchor: HelpAnchor::ProductEditor,
                refresh: true,
            },
            HelpControl::Farm => HelpCommand::Navigate {
                anchor: HelpAnchor::FarmEditor,
                refresh: true,
            },
            HelpControl::Factory => HelpCommand::Navigate {
                anchor: HelpAnchor::FactoryEditor,
                refresh: true,
            },
            HelpControl::Item => HelpCommand::Navigate {
                anchor: HelpAnchor::ItemEditor,
                refresh: true,
            },
            HelpControl::Ship => HelpCommand::Navigate {
                anchor: HelpAnchor::ShipEditor,
                refresh: true,
            },
            HelpControl::Public => HelpCommand::Navigate {
                anchor: HelpAnchor::PublicEditor,
                refresh: true,
            },
            HelpControl::Docklands => HelpCommand::Navigate {
                anchor: HelpAnchor::Docklands,
                refresh: true,
            },
            HelpControl::Research => HelpCommand::Navigate {
                anchor: HelpAnchor::Research,
                refresh: true,
            },
            HelpControl::Videos => HelpCommand::OpenUrl(WEBSITE_URL),
            HelpControl::VideosClose => HelpCommand::Show,
        }
    }
}

/// Action resulting from a help toolbar click (`CHECKHTML`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpCommand {
    /// Navigate to a local anchor (and refresh, as the old code did after
    /// every `_IENavigate`).
    Navigate {
        /// Destination anchor.
        anchor: HelpAnchor,
        /// Whether `_IEAction("refresh")` followed (true for every
        /// `CHECKHTML` navigation).
        refresh: bool,
    },
    /// Browser back (`_IEAction("back")`).
    Back,
    /// Browser forward (`_IEAction("forward")`).
    Forward,
    /// Stop loading (`_IEAction("stop")`).
    Stop,
    /// Hide the help window (`HIDEHTML`, 68275–68278).
    Hide,
    /// Re-show the help window (`$IDBUTTON_VIDEOSCLOSE`, 68335–68337).
    Show,
    /// Open an external URL in the default browser (`SHOWVIDEO`, 68341–68344).
    OpenUrl(&'static str),
}

/// Metadata for the toolbar buttons created in `INITHTML`, in the original
/// left-to-right tab order (68366–68416).
pub const HELP_NAV_ITEMS: [HelpControl; 14] = [
    HelpControl::Product,
    HelpControl::Farm,
    HelpControl::Factory,
    HelpControl::Item,
    HelpControl::Ship,
    HelpControl::Public,
    HelpControl::Docklands,
    HelpControl::Research,
    HelpControl::Back,
    HelpControl::Forward,
    HelpControl::Home,
    HelpControl::Content,
    HelpControl::Videos,
    HelpControl::Exit,
];

/// Local help window backend (`INITHTML` 68345–68422, `SHOWHTML`
/// 68423–68441, `INFOBOX` 68268–68274, `HIDEHTML` 68275–68278).
///
/// The original embedded a `Shell.Explorer` IE COM object and called
/// `_IENavigate`/`_IEAction`. This type keeps the observable state (open,
/// visible, on-top, position, current target) and resolves targets; the GUI
/// hosts a WebView or the system browser instead.
#[derive(Debug, Clone)]
pub struct HelpViewer {
    /// Application root (`@ScriptDir`).
    pub app_dir: PathBuf,
    /// UI language (`$G_LANG`); `INFOBOX` falls back to German if its HTML
    /// is missing.
    pub language: Language,
    /// Origin of the main 1600×692 window (`$G_GUI_X`, `$G_GUI_Y`).
    pub main_origin: (i32, i32),
    /// Help window state.
    pub window: HelpWindow,
    /// Last target navigated to.
    pub current: Option<HelpTarget>,
}

impl HelpViewer {
    /// Create the backend. The window is not open until [`Self::init`] or a
    /// `show`/`inbox` call (the original called `INITHTML` eagerly at
    /// startup 42938 and lazily from `SHOWHTML` 68424).
    pub fn new(app_dir: impl Into<PathBuf>, language: Language, main_origin: (i32, i32)) -> Self {
        Self {
            app_dir: app_dir.into(),
            language,
            main_origin,
            window: HelpWindow::closed(),
            current: None,
        }
    }

    /// `INITHTML` (68345–68422): centre the 640×590 window over the main
    /// window and mark it open but hidden. Returns the window geometry for
    /// the GUI. The original first assigned 800×470 and immediately
    /// overwrote it with 640×590 (68346–68349); only the final size matters.
    pub fn init(&mut self) -> HelpWindow {
        let (main_x, main_y) = self.main_origin;
        self.window = HelpWindow {
            x: main_x + (MAIN_WINDOW_WIDTH - HELP_WINDOW_WIDTH) / 2,
            y: main_y + (MAIN_WINDOW_HEIGHT - HELP_WINDOW_HEIGHT) / 2,
            width: HELP_WINDOW_WIDTH,
            height: HELP_WINDOW_HEIGHT,
            open: true,
            visible: false,
            exclusive: true,
        };
        self.window.clone()
    }

    /// Resolved local help file for the current language.
    pub fn resolve_file(&self) -> HelpFile {
        resolve_help_file(&self.app_dir, self.language)
    }

    /// Resolve `anchor` against the current help file.
    pub fn target(&self, anchor: HelpAnchor) -> HelpTarget {
        help_target(&self.app_dir, self.language, anchor)
    }

    /// Resolve an arbitrary tag against the current help file.
    pub fn target_tag(&self, tag: &str) -> HelpTarget {
        help_target_tag(&self.app_dir, self.language, tag)
    }

    /// `SHOWHTML` (68423–68441) with a known anchor: create the window if
    /// needed, move it when a position is supplied, make it visible and
    /// on-top if `exclusive`.
    pub fn show(
        &mut self,
        anchor: HelpAnchor,
        exclusive: bool,
        position: Option<(i32, i32)>,
    ) -> HelpTarget {
        if !self.window.open {
            self.init();
        }
        if let Some((x, y)) = position {
            self.window.x = x;
            self.window.y = y;
        }
        let target = self.target(anchor);
        self.window.visible = true;
        self.window.exclusive = exclusive;
        self.current = Some(target.clone());
        target
    }

    /// `SHOWHTML($ADDRESS, $TAG, ...)` with an arbitrary tag (or none):
    /// resolves the current language page and the supplied fragment.
    pub fn show_tag(
        &mut self,
        tag: &str,
        exclusive: bool,
        position: Option<(i32, i32)>,
    ) -> HelpTarget {
        if !self.window.open {
            self.init();
        }
        if let Some((x, y)) = position {
            self.window.x = x;
            self.window.y = y;
        }
        let target = self.target_tag(tag);
        self.window.visible = true;
        self.window.exclusive = exclusive;
        self.current = Some(target.clone());
        target
    }

    /// `INFOBOX($TAG, $_X, $_Y)` (68268–68274): exclusive help at an optional
    /// position, with the German fallback. The About dialog passes
    /// [`inbox_position`].
    pub fn inbox(&mut self, anchor: HelpAnchor, position: Option<(i32, i32)>) -> HelpTarget {
        self.show(anchor, true, position)
    }

    /// `HIDEHTML` (68275–68278): hide but keep the window and current page.
    pub fn hide(&mut self) {
        self.window.visible = false;
    }

    /// Destroy the help window: open/visible flags and current page reset.
    /// The next `show` initialises a fresh window.
    pub fn close(&mut self) {
        self.window = HelpWindow::closed();
        self.current = None;
    }

    /// Handle a toolbar click (`CHECKHTML`, 68279–68340). Local navigation
    /// updates [`Self::current`]; [`HelpCommand::Hide`] hides the window and
    /// [`HelpCommand::Show`] re-shows it. `Back`/`Forward`/`Stop`/`OpenUrl`
    /// are returned for the host to perform.
    pub fn handle_control(&mut self, control: HelpControl) -> HelpCommand {
        let command = control.command();
        match command {
            HelpCommand::Navigate { anchor, .. } => {
                self.current = Some(self.target(anchor));
            }
            HelpCommand::Hide => self.hide(),
            HelpCommand::Show => {
                if self.window.open {
                    self.window.visible = true;
                }
            }
            HelpCommand::Back
            | HelpCommand::Forward
            | HelpCommand::Stop
            | HelpCommand::OpenUrl(_) => {}
        }
        command
    }
}

/// Position `INFOBOX("#settings", ...)` uses for the About dialog's help
/// button (`$GUIX + $GUIW`, `$GUIY - 80`, 65662).
pub fn inbox_position(main_origin: (i32, i32)) -> (i32, i32) {
    (main_origin.0 + MAIN_WINDOW_WIDTH, main_origin.1 - 80)
}

/// `$IDBUTTON_VIDEOS` / `SHOWVIDEO` (68341–68344, 68334, 65733): the only
/// external URL opened by these dialogs. No shell call is made.
pub fn website_url() -> &'static str {
    WEBSITE_URL
}

/// `CHECKERROR` (68442–68443): an empty IE error-handler stub. Kept as a
/// no-op so callers can mirror the event hook; a WebView host should log
/// navigation errors instead of silently ignoring them.
pub fn check_error(_message: &str, _error: i32, _extended: i32) {}

// ---------------------------------------------------------------------------
// Intro mod (INSTALLINTRO / UNINSTALLINTRO)
// ---------------------------------------------------------------------------

/// Paths touched by the intro mod helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntroPaths {
    /// Source mod shipped with ModTool: `<app>\res\ModToolLogo`.
    pub source_dir: PathBuf,
    /// Source `assets.xml`.
    pub source_assets: PathBuf,
    /// Source `intro_vid.bik`.
    pub source_video: PathBuf,
    /// Installed mod: `<game>\mods\ModToolLogo`.
    pub installed_dir: PathBuf,
    /// Disabled/temporary mod: `<game>\mods\_ModToolLogo`.
    pub disabled_dir: PathBuf,
    /// Installed `assets.xml`.
    pub installed_assets: PathBuf,
    /// Installed `intro_vid.bik`.
    pub installed_video: PathBuf,
    /// Game intro video target: `<game>\data\ui\video\intro_vid.bik`.
    pub game_video: PathBuf,
}

/// Compute the intro-mod paths from the application and game folders.
pub fn intro_paths(app_dir: &Path, game_dir: &Path) -> IntroPaths {
    let source_dir = AppPaths::new(app_dir).intro_source_dir();
    let mods_dir = game_dir.join("mods");
    let installed_dir = mods_dir.join(INTRO_MOD_NAME);
    let disabled_dir = mods_dir.join(INTRO_DISABLED_MOD_NAME);
    IntroPaths {
        source_assets: source_dir.join(ASSET_XML_RELATIVE_PATH),
        source_video: source_dir.join(INTRO_VIDEO_RELATIVE_PATH),
        installed_assets: installed_dir.join(ASSET_XML_RELATIVE_PATH),
        installed_video: installed_dir.join(INTRO_VIDEO_RELATIVE_PATH),
        game_video: game_dir.join(INTRO_VIDEO_RELATIVE_PATH),
        source_dir,
        installed_dir,
        disabled_dir,
    }
}

/// Direction of an intro operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntroAction {
    /// `INSTALLINTRO` (74484–74489).
    Install,
    /// `UNINSTALLINTRO` (74490–74494).
    Uninstall,
}

/// Outcome of [`install_intro`] / [`uninstall_intro`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntroOutcome {
    /// What was performed.
    pub action: IntroAction,
    /// Installed mod directory (`<game>\mods\ModToolLogo`).
    pub installed_dir: PathBuf,
    /// True when the mod tree was copied on install.
    pub copied: bool,
    /// Paths that existed and were removed.
    pub removed: Vec<PathBuf>,
    /// True when `<game>\data\ui\video\intro_vid.bik` was removed.
    pub video_removed: bool,
}

/// Whether both the intro mod assets and its video are installed
/// (`<game>\mods\ModToolLogo`).
pub fn intro_installed(game_dir: &Path) -> bool {
    let installed = game_dir.join("mods").join(INTRO_MOD_NAME);
    installed.join(ASSET_XML_RELATIVE_PATH).is_file()
        && installed.join(INTRO_VIDEO_RELATIVE_PATH).is_file()
}

/// `INSTALLINTRO` (74484–74489): remove `mods\_ModToolLogo` and copy
/// `res\ModToolLogo` to `<game>\mods\ModToolLogo` unless the intro is already
/// fully installed.
///
/// Fixes over the original: the source tree is validated (a missing source
/// used to be a silent no-op), and the destination is considered installed
/// only when both `assets.xml` and `intro_vid.bik` exist, so a partial or
/// stale copy is repaired. Existing files are overwritten; unrelated files
/// in the destination are left alone (like `DirCopy(..., 1)`). Symlinks in
/// the source tree, at the destination root, or at an overwritten destination
/// entry are rejected rather than followed.
pub fn install_intro(app_dir: &Path, game_dir: &Path) -> Result<IntroOutcome, SettingsError> {
    let paths = intro_paths(app_dir, game_dir);
    if !paths.source_dir.is_dir() {
        return Err(SettingsError::IntroSourceMissing(paths.source_dir));
    }
    if !paths.source_assets.is_file() {
        return Err(SettingsError::IntroSourceMissing(paths.source_assets));
    }
    if !paths.source_video.is_file() {
        return Err(SettingsError::IntroSourceMissing(paths.source_video));
    }
    if let Ok(existing) = fs::symlink_metadata(&paths.installed_dir)
        && existing.file_type().is_symlink()
    {
        return Err(SettingsError::UnsafeEntry(paths.installed_dir));
    }
    let mut removed = Vec::new();
    if remove_tree(&paths.disabled_dir)? {
        removed.push(paths.disabled_dir.clone());
    }
    let already_installed = paths.installed_assets.is_file() && paths.installed_video.is_file();
    let copied = if already_installed {
        false
    } else {
        copy_tree(&paths.source_dir, &paths.installed_dir)?;
        true
    };
    Ok(IntroOutcome {
        action: IntroAction::Install,
        installed_dir: paths.installed_dir,
        copied,
        removed,
        video_removed: false,
    })
}

/// `UNINSTALLINTRO` (74490–74494): remove `mods\_ModToolLogo`,
/// `mods\ModToolLogo` and `<game>\data\ui\video\intro_vid.bik`.
pub fn uninstall_intro(game_dir: &Path) -> Result<IntroOutcome, SettingsError> {
    let mods_dir = game_dir.join("mods");
    let installed_dir = mods_dir.join(INTRO_MOD_NAME);
    let disabled_dir = mods_dir.join(INTRO_DISABLED_MOD_NAME);
    let game_video = game_dir.join(INTRO_VIDEO_RELATIVE_PATH);
    let mut removed = Vec::new();
    if remove_tree(&disabled_dir)? {
        removed.push(disabled_dir);
    }
    if remove_tree(&installed_dir)? {
        removed.push(installed_dir.clone());
    }
    let video_removed = remove_tree(&game_video)?;
    if video_removed {
        removed.push(game_video);
    }
    Ok(IntroOutcome {
        action: IntroAction::Uninstall,
        installed_dir,
        copied: false,
        removed,
        video_removed,
    })
}

/// About-dialog "Show ModTool intro" checkbox handler (65677–65684): perform
/// the install/uninstall and persist `intro` only when the file operation
/// succeeds.
pub fn set_intro(
    settings: &mut Settings,
    app_dir: &Path,
    game_dir: &Path,
    enabled: bool,
) -> Result<IntroOutcome, SettingsError> {
    let outcome = if enabled {
        install_intro(app_dir, game_dir)?
    } else {
        uninstall_intro(game_dir)?
    };
    settings.intro = enabled;
    Ok(outcome)
}

/// Startup hook (`_STARTUP` 43048–43052): install or uninstall the intro
/// according to the persisted [`Settings::intro`] flag.
pub fn apply_intro_setting(
    settings: &Settings,
    app_dir: &Path,
    game_dir: &Path,
) -> Result<IntroOutcome, SettingsError> {
    if settings.intro {
        install_intro(app_dir, game_dir)
    } else {
        uninstall_intro(game_dir)
    }
}

// ---------------------------------------------------------------------------
// Asset lookups used by the global and about helpers (FILENAMEFROMID /
// _XMLGETVALUEFROMID)
// ---------------------------------------------------------------------------

/// Read-only access to the split asset files under `EditorFiles\_tAll`.
///
/// `FILENAMEFROMID` (48385–48413) looked up `<ID> *` with unspecified
/// wildcard order and preferred `_MOD].xml` only when `$G_PREFER_MODS` was
/// set. This lookup is deterministic: files are sorted by name; a plain
/// `<GUID> [...].xml` wins over `<GUID> [... _MOD].xml` unless
/// [`Self::prefer_mods`] is set. Malformed XML yields `None`/defaults
/// instead of a blocking AutoIt error box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TAllAssets {
    /// Usually `<app>\EditorFiles\_tAll`.
    pub dir: PathBuf,
    /// Mirror `$G_PREFER_MODS` / the `$PREFERMOD` argument.
    pub prefer_mods: bool,
}

impl TAllAssets {
    /// Standard layout under `app_dir`.
    pub fn new(app_dir: &Path) -> Self {
        Self {
            dir: AppPaths::new(app_dir).editor_files_all_dir(),
            prefer_mods: false,
        }
    }

    /// Explicit directory (tests or alternative layouts).
    pub fn from_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            prefer_mods: false,
        }
    }

    /// Set `$G_PREFER_MODS`-style lookup preference.
    pub fn with_prefer_mods(mut self, prefer_mods: bool) -> Self {
        self.prefer_mods = prefer_mods;
        self
    }

    /// `FILENAMEFROMID` (48385–48413): locate `<GUID> [...].xml` for a GUID.
    pub fn find_asset_file(&self, guid: &str) -> Option<PathBuf> {
        let trimmed = guid.trim();
        if trimmed.is_empty() {
            return None;
        }
        // FILENAMEFROMID normalized with `String(Int($ID))`.
        let normalized = trimmed
            .parse::<u64>()
            .map(|value| value.to_string())
            .unwrap_or_else(|_| trimmed.to_owned());
        let prefix = format!("{normalized} ");
        let mut candidates: Vec<(PathBuf, bool)> = fs::read_dir(&self.dir)
            .ok()?
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with(&prefix) {
                    let is_mod = name.contains("_MOD].xml");
                    Some((path, is_mod))
                } else {
                    None
                }
            })
            .collect();
        candidates.sort_by(|left, right| left.0.file_name().cmp(&right.0.file_name()));
        if candidates.is_empty() {
            return None;
        }
        if self.prefer_mods {
            candidates
                .iter()
                .rfind(|(_, is_mod)| *is_mod)
                .or_else(|| candidates.first())
                .map(|(path, _)| path.clone())
        } else {
            candidates
                .iter()
                .find(|(_, is_mod)| !*is_mod)
                .or_else(|| candidates.first())
                .map(|(path, _)| path.clone())
        }
    }

    /// Load and parse the asset XML for `guid`; `None` when missing or not
    /// well-formed enough for the tolerant parser.
    pub fn load_asset(&self, guid: &str) -> Option<Document> {
        let path = self.find_asset_file(guid)?;
        let bytes = fs::read(path).ok()?;
        let document = Document::parse_bytes(&bytes).ok()?;
        // MSXML refused malformed asset XML; the tolerant DOM recovers it,
        // so require a clean parse before using lookup values.
        document.is_well_formed().then_some(document)
    }

    /// `_XMLGETVALUEFROMID($GUID, "//ShipMaintenance/Maintenance")` as used
    /// by `UPDATEMAINTENANCE` (65037): first `<Maintenance>` of the first
    /// `<ShipMaintenance>`, parsed as an unsigned decimal.
    pub fn ship_maintenance(&self, ship_guid: &str) -> Option<u32> {
        let document = self.load_asset(ship_guid)?;
        for ship_maintenance in document.descendants_named(document.root(), "ShipMaintenance") {
            if let Some(node) = document.child(ship_maintenance, "Maintenance")
                && let Some(text) = document.text_content(node)
            {
                return text.trim().parse::<u32>().ok();
            }
        }
        None
    }

    /// `_XMLGETVALUEFROMID($GUID, "//Values/Item/MaxStackSize")` as used when
    /// picking cargo items (65204–65209, 65234–65239): the positive max stack
    /// size, or 1 when missing/zero/unparseable.
    pub fn item_max_stack_size(&self, item_guid: &str) -> u32 {
        let Some(document) = self.load_asset(item_guid) else {
            return 1;
        };
        for values in document.descendants_named(document.root(), "Values") {
            for item in document.children_named(values, "Item") {
                if let Some(node) = document.child(item, "MaxStackSize")
                    && let Some(text) = document.text_content(node)
                    && let Ok(value) = text.trim().parse::<u32>()
                {
                    return if value > 0 { value } else { 1 };
                }
            }
        }
        1
    }

    /// `_XMLGETVALUEFROMID($GUID, "//ItemContainer/SlotCount")` as used when
    /// selecting a ship (65261–65267): the number of cargo slots, if present.
    pub fn ship_slot_count(&self, ship_guid: &str) -> Option<u32> {
        let document = self.load_asset(ship_guid)?;
        for container in document.descendants_named(document.root(), "ItemContainer") {
            if let Some(node) = document.child(container, "SlotCount")
                && let Some(text) = document.text_content(node)
                && let Ok(value) = text.trim().parse::<u32>()
            {
                return Some(value);
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Global start options (CREATEGLOBALGUI, RESETGLOBAL, UPDATEGLOBAL,
// UPDATEGLOBALLV, UPDATEMAINTENANCE)
// ---------------------------------------------------------------------------

/// User-facing labels of the global start-options window, used by the GUI to
/// recreate `CREATEGLOBALGUI` (65044–65471). The original used `GT(...)` for
/// these strings; the GUI can translate them through `GuiTranslations`.
pub const GLOBAL_TITLE: &str = "Start options";
/// Group label for the three starting-funds fields (65074).
pub const GLOBAL_FUNDS_GROUP_LABEL: &str = "Starting funds";
/// Group label for the Old/New World island removal checkboxes (65078).
pub const GLOBAL_REMOVE_RIVERS_GROUP_LABEL: &str = "Remove rivers";
/// Group label for the region unlock checkboxes (65081).
pub const GLOBAL_ENABLE_REGIONS_GROUP_LABEL: &str = "Enable regions";
/// Cargo column label (65151).
pub const GLOBAL_CARGO_LABEL: &str = "Cargo";
/// Fleet-maintenance label (65169).
pub const GLOBAL_MAINTENANCE_LABEL: &str = "Fleet maintenance";
/// Bottom button labels in order (65068–65072).
pub const GLOBAL_BUTTON_LABELS: [&str; 3] = ["Reset", "Save", "Close"];
/// Ship toolbar tooltips in order: add, delete, clone, toggle (65118–65130).
pub const GLOBAL_SHIP_BUTTON_TOOLTIPS: [&str; 4] = [
    "Add ship",
    "Delete selected",
    "Double selected",
    "Toggle fleet",
];
/// Confirmation text for `$BTRESET` (65320).
pub const GLOBAL_RESET_CONFIRM: &str = "Are you sure?";
/// Status text used while saving the start-options mod (65347–65348).
pub const GLOBAL_SAVING_STATUS: &str = "Saving...";
/// Status text shown after a successful save (65464–65465).
pub const GLOBAL_SUCCESS_STATUS: &str = "Success.";

/// The three starting-funds difficulty fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FundKind {
    /// Easy / `Plenty` (`$FUNDS_EASY`).
    Easy,
    /// Medium (`$FUNDS_MEDIUM`).
    Medium,
    /// Hard / `Spare` (`$FUNDS_HARD`).
    Hard,
}

/// Static metadata for one starting-funds input (label + default).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalFundField {
    /// Which field.
    pub kind: FundKind,
    /// UI label (`Easy`, `Medium`, `Hard`; 65085–65108).
    pub label: &'static str,
    /// Default value shown by `CREATEGLOBALGUI` and restored by
    /// `RESETGLOBAL`.
    pub default_value: u32,
}

/// Starting-funds fields in UI order with their labels and defaults
/// (65085–65109).
pub const GLOBAL_FUND_FIELDS: [GlobalFundField; 3] = [
    GlobalFundField {
        kind: FundKind::Easy,
        label: "Easy",
        default_value: GLOBAL_FUNDS_EASY_DEFAULT,
    },
    GlobalFundField {
        kind: FundKind::Medium,
        label: "Medium",
        default_value: GLOBAL_FUNDS_MEDIUM_DEFAULT,
    },
    GlobalFundField {
        kind: FundKind::Hard,
        label: "Hard",
        default_value: GLOBAL_FUNDS_HARD_DEFAULT,
    },
];

/// The six region toggles of `CREATEGLOBALGUI` (65090–65104).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlobalRegionToggle {
    /// Remove Old World islands (`$REMOVE_NORTHERN`, 65090).
    RemoveNorthern,
    /// Remove New World islands (`$REMOVE_SOUTHERN`, 65101).
    RemoveSouthern,
    /// Unlock the New World (`$ENABLENEWWORLD`, 65092).
    EnableNewWorld,
    /// Unlock Trelawney (`$ENABLETRELAWNEY`, 65093).
    EnableTrelawney,
    /// Unlock the Arctic (`$ENABLEARCTIC`, 65103).
    EnableArctic,
    /// Unlock Enbesa (`$ENABLEAFRICA`, 65104).
    EnableAfrica,
}

impl GlobalRegionToggle {
    /// Toggles in UI order: the two "Remove rivers" boxes, then the four
    /// "Enable regions" boxes.
    pub const ALL: [GlobalRegionToggle; 6] = [
        GlobalRegionToggle::RemoveNorthern,
        GlobalRegionToggle::RemoveSouthern,
        GlobalRegionToggle::EnableNewWorld,
        GlobalRegionToggle::EnableTrelawney,
        GlobalRegionToggle::EnableArctic,
        GlobalRegionToggle::EnableAfrica,
    ];

    /// Checkbox label. Note that "New World" is used both for removing New
    /// World rivers and for enabling the New World (as in the original).
    pub const fn label(self) -> &'static str {
        match self {
            GlobalRegionToggle::RemoveNorthern => "Old World",
            GlobalRegionToggle::RemoveSouthern => "New World",
            GlobalRegionToggle::EnableNewWorld => "New World",
            GlobalRegionToggle::EnableTrelawney => "Trelawney",
            GlobalRegionToggle::EnableArctic => "Arctic",
            GlobalRegionToggle::EnableAfrica => "Enbesa",
        }
    }

    /// Group header under which the checkbox appears.
    pub const fn group_label(self) -> &'static str {
        match self {
            GlobalRegionToggle::RemoveNorthern | GlobalRegionToggle::RemoveSouthern => {
                GLOBAL_REMOVE_RIVERS_GROUP_LABEL
            }
            _ => GLOBAL_ENABLE_REGIONS_GROUP_LABEL,
        }
    }

    /// Current checkbox state.
    pub fn get(self, state: &GlobalSwitchState) -> bool {
        match self {
            GlobalRegionToggle::RemoveNorthern => state.remove_northern,
            GlobalRegionToggle::RemoveSouthern => state.remove_southern,
            GlobalRegionToggle::EnableNewWorld => state.enable_new_world,
            GlobalRegionToggle::EnableTrelawney => state.enable_trelawney,
            GlobalRegionToggle::EnableArctic => state.enable_arctic,
            GlobalRegionToggle::EnableAfrica => state.enable_africa,
        }
    }

    /// Set checkbox state.
    pub fn set(self, state: &mut GlobalSwitchState, enabled: bool) {
        match self {
            GlobalRegionToggle::RemoveNorthern => state.remove_northern = enabled,
            GlobalRegionToggle::RemoveSouthern => state.remove_southern = enabled,
            GlobalRegionToggle::EnableNewWorld => state.enable_new_world = enabled,
            GlobalRegionToggle::EnableTrelawney => state.enable_trelawney = enabled,
            GlobalRegionToggle::EnableArctic => state.enable_arctic = enabled,
            GlobalRegionToggle::EnableAfrica => state.enable_africa = enabled,
        }
    }
}

/// All six region toggles in UI order.
pub const GLOBAL_REGION_TOGGLES: [GlobalRegionToggle; 6] = GlobalRegionToggle::ALL;

/// Starting funds of the three difficulty levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlobalFunds {
    /// Easy (`Plenty`).
    pub easy: u32,
    /// Medium.
    pub medium: u32,
    /// Hard (`Spare`).
    pub hard: u32,
}

impl Default for GlobalFunds {
    fn default() -> Self {
        Self {
            easy: GLOBAL_FUNDS_EASY_DEFAULT,
            medium: GLOBAL_FUNDS_MEDIUM_DEFAULT,
            hard: GLOBAL_FUNDS_HARD_DEFAULT,
        }
    }
}

/// One cargo load: product GUID and amount.
///
/// The original carried both as raw control strings; a non-numeric amount
/// could end up in the generated XML. Typed values plus
/// [`CargoEntry::is_valid`] remove that failure mode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CargoEntry {
    /// Product GUID (decimal string, e.g. `1010196`).
    pub product: String,
    /// Amount carried (1..=`MAXSLOT` for generated entries).
    pub amount: u32,
}

impl CargoEntry {
    /// Create a cargo entry.
    pub fn new(product: impl Into<String>, amount: u32) -> Self {
        Self {
            product: product.into(),
            amount,
        }
    }

    /// Whether the entry is emitted: positive decimal product GUID and
    /// `amount > 0` (mirrors `Int($CARGOID) > 0 And Int($CARGOAMOUNT) > 0`,
    /// 65444).
    pub fn is_valid(&self) -> bool {
        self.sanitized().is_some()
    }

    /// Trimmed `(product, amount)` when the entry is valid.
    pub fn sanitized(&self) -> Option<(String, u32)> {
        let product = self.product.trim();
        if product.is_empty() || !product.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let positive = product.parse::<u64>().ok()?;
        if positive == 0 || self.amount == 0 {
            return None;
        }
        Some((product.to_owned(), self.amount))
    }
}

/// Format cargo entries as the semicolon list stored in the list view's
/// third column (`1010196;50;1010218;10;1010221;10`).
///
/// Entries with an empty/non-numeric product or zero amount are skipped
/// (the original appended raw control text and only validated later).
pub fn format_cargo_entries(entries: &[CargoEntry]) -> String {
    let mut out = String::new();
    for entry in entries {
        if let Some((product, amount)) = entry.sanitized() {
            out.push_str(&product);
            out.push(';');
            out.push_str(&amount.to_string());
            out.push(';');
        }
    }
    if out.ends_with(';') {
        out.pop();
    }
    out
}

/// Parse a semicolon list of `product;amount` pairs, preserving order and
/// duplicates. Invalid or incomplete pairs are ignored.
pub fn parse_cargo_string(raw: &str) -> Vec<CargoEntry> {
    let parts: Vec<&str> = raw.split(';').collect();
    let mut entries = Vec::new();
    let mut index = 0usize;
    while index + 1 < parts.len() {
        let product = parts[index].trim();
        let amount_text = parts[index + 1].trim();
        index += 2;
        if let Ok(amount) = amount_text.parse::<u32>() {
            let entry = CargoEntry::new(product, amount);
            if entry.is_valid() {
                entries.push(entry);
            }
        }
    }
    entries
}

/// The eight cargo edit slots of `CREATEGLOBALGUI` (65153–65163).
///
/// Selecting a list row fills the slots from its cargo string; editing a
/// slot calls [`CargoEditor::to_cargo_string`] (`UPDATEGLOBALLV`) and stores
/// the result with [`GlobalSwitchState::update_list_cargo`]. The original
/// left these slots stale on `$BTRESET`; the GUI should call
/// [`CargoEditor::empty`] when resetting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoEditor {
    /// The eight product slots (`$CARGOSLOTS[0..7]`).
    pub slots: [Option<CargoEntry>; GLOBAL_CARGO_SLOTS],
}

impl Default for CargoEditor {
    fn default() -> Self {
        Self::empty()
    }
}

impl CargoEditor {
    /// All slots empty.
    pub fn empty() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
        }
    }

    /// Fill slots from a row's cargo, keeping at most eight entries. The
    /// original wrote into a fixed-size array without bounds checks; extras
    /// are truncated here.
    pub fn from_cargo(entries: &[CargoEntry]) -> Self {
        let mut editor = Self::empty();
        for (slot, entry) in editor
            .slots
            .iter_mut()
            .zip(entries.iter().filter(|entry| entry.is_valid()))
        {
            *slot = Some(entry.clone());
        }
        editor
    }

    /// Fill slots from a fleet row.
    pub fn from_row(row: &FleetRow) -> Self {
        Self::from_cargo(&row.cargo)
    }

    /// Valid entries currently in the slots.
    pub fn to_cargo(&self) -> Vec<CargoEntry> {
        self.slots
            .iter()
            .flatten()
            .filter(|entry| entry.is_valid())
            .cloned()
            .collect()
    }

    /// `UPDATEGLOBALLV` cargo string for the selected row.
    pub fn to_cargo_string(&self) -> String {
        format_cargo_entries(&self.to_cargo())
    }

    /// Read a slot (`0..8`).
    pub fn slot(&self, slot: usize) -> Option<&CargoEntry> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// Set a slot (`0..8`); returns `false` when out of bounds. Passing an
    /// invalid entry clears the slot.
    pub fn set_slot(&mut self, slot: usize, entry: Option<CargoEntry>) -> bool {
        let Some(target) = self.slots.get_mut(slot) else {
            return false;
        };
        *target = entry.filter(CargoEntry::is_valid);
        true
    }

    /// Clear one slot (right-click in the original, 65186–65193).
    pub fn clear_slot(&mut self, slot: usize) -> bool {
        self.set_slot(slot, None)
    }

    /// Clear every slot (needed on `$BTRESET`; the original forgot this).
    pub fn clear(&mut self) {
        self.slots = std::array::from_fn(|_| None);
    }
}

/// `UPDATEGLOBALLV` (64923–64935): compute the cargo string from the eight
/// cargo controls. The GUI assigns the returned value to the selected list
/// row's third column, or calls [`GlobalSwitchState::update_list_cargo`].
pub fn update_global_lv(editor: &CargoEditor) -> String {
    editor.to_cargo_string()
}

/// The three start-ship lists of `CREATEGLOBALGUI` (65166–65168).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FleetKind {
    /// Trade fleet (`TradeFleet`, label "Trade fleet").
    TradeFleet,
    /// War fleet (`WarFleet`, label "War fleet").
    WarFleet,
    /// Flagship (`OneShip`, label "Flagship").
    OneShip,
}

impl FleetKind {
    /// Lists in save/UI order.
    pub const ALL: [FleetKind; 3] = [
        FleetKind::TradeFleet,
        FleetKind::WarFleet,
        FleetKind::OneShip,
    ];

    /// 0-based index in [`Self::ALL`].
    pub const fn index(self) -> usize {
        match self {
            FleetKind::TradeFleet => 0,
            FleetKind::WarFleet => 1,
            FleetKind::OneShip => 2,
        }
    }

    /// Ship-list selector used in the generated `Path` (65167).
    pub const fn asset_name(self) -> &'static str {
        match self {
            FleetKind::TradeFleet => "TradeFleet",
            FleetKind::WarFleet => "WarFleet",
            FleetKind::OneShip => "OneShip",
        }
    }

    /// List label (65113, 65305–65315).
    pub const fn label(self) -> &'static str {
        match self {
            FleetKind::TradeFleet => "Trade fleet",
            FleetKind::WarFleet => "War fleet",
            FleetKind::OneShip => "Flagship",
        }
    }
}

/// One row of a start-ship list: ship GUID plus its cargo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetRow {
    /// Ship GUID (column 1; name is resolved through the text dictionary by
    /// the GUI).
    pub ship_guid: String,
    /// Cargo loads (`ShipLoad/Item`).
    pub cargo: Vec<CargoEntry>,
}

impl FleetRow {
    /// Row without cargo.
    pub fn new(ship_guid: impl Into<String>) -> Self {
        Self {
            ship_guid: ship_guid.into(),
            cargo: Vec::new(),
        }
    }

    /// Row with cargo.
    pub fn with_cargo(ship_guid: impl Into<String>, cargo: Vec<CargoEntry>) -> Self {
        Self {
            ship_guid: ship_guid.into(),
            cargo,
        }
    }

    /// Third-column text (`Name|GUID|Cargo` → cargo column).
    pub fn cargo_string(&self) -> String {
        format_cargo_entries(&self.cargo)
    }
}

/// One of the three start-ship lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetList {
    /// Which list this is.
    pub kind: FleetKind,
    /// Rows in display order.
    pub rows: Vec<FleetRow>,
}

impl FleetList {
    /// The rows `RESETGLOBAL` inserts (64947–64955): a trade ship with
    /// `1010196;50;1010218;10;1010221;10` plus two empty ships for the trade
    /// and war fleets, and one flagship.
    pub fn default_for(kind: FleetKind) -> Self {
        let flagship_cargo = || -> Vec<CargoEntry> {
            GLOBAL_DEFAULT_CARGO
                .iter()
                .map(|(product, amount)| CargoEntry::new(*product, *amount))
                .collect()
        };
        let rows = match kind {
            FleetKind::TradeFleet => vec![
                FleetRow::with_cargo("101121", flagship_cargo()),
                FleetRow::new("100438"),
                FleetRow::new("100438"),
            ],
            FleetKind::WarFleet => vec![
                FleetRow::with_cargo("101121", flagship_cargo()),
                FleetRow::new("100437"),
                FleetRow::new("100437"),
            ],
            FleetKind::OneShip => vec![FleetRow::with_cargo("101121", flagship_cargo())],
        };
        Self { kind, rows }
    }

    /// Cargo string of one row.
    pub fn cargo_string(&self, row: usize) -> Option<String> {
        self.rows.get(row).map(FleetRow::cargo_string)
    }
}

/// Complete state of the global start-options window.
///
/// [`GlobalSwitchState::default`] / [`reset_global`] reproduce `RESETGLOBAL`
/// (64936–64956); [`update_global`] applies an existing `0GlobalStart`
/// document; [`GlobalSwitchState::write_mod`] is the `$BTSAVE` branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalSwitchState {
    /// Starting funds.
    pub funds: GlobalFunds,
    /// `$REMOVE_NORTHERN`: remove Old World islands/rivers.
    pub remove_northern: bool,
    /// `$REMOVE_SOUTHERN`: remove New World islands/rivers.
    pub remove_southern: bool,
    /// `$ENABLENEWWORLD`: unlock the New World.
    pub enable_new_world: bool,
    /// `$ENABLETRELAWNEY`: unlock Trelawney.
    pub enable_trelawney: bool,
    /// `$ENABLEARCTIC`: unlock the Arctic.
    pub enable_arctic: bool,
    /// `$ENABLEAFRICA`: unlock Enbesa.
    pub enable_africa: bool,
    /// Trade fleet list.
    pub trade_fleet: FleetList,
    /// War fleet list.
    pub war_fleet: FleetList,
    /// Flagship list.
    pub one_ship: FleetList,
}

/// Planning-doc alias for [`GlobalSwitchState`] (the global start-options
/// configuration edited by `CREATEGLOBALGUI`).
pub type GlobalConfig = GlobalSwitchState;

impl Default for GlobalSwitchState {
    fn default() -> Self {
        Self::defaults()
    }
}

impl GlobalSwitchState {
    fn defaults() -> Self {
        Self {
            funds: GlobalFunds::default(),
            remove_northern: false,
            remove_southern: false,
            enable_new_world: false,
            enable_trelawney: false,
            enable_arctic: false,
            enable_africa: false,
            trade_fleet: FleetList::default_for(FleetKind::TradeFleet),
            war_fleet: FleetList::default_for(FleetKind::WarFleet),
            one_ship: FleetList::default_for(FleetKind::OneShip),
        }
    }

    /// `RESETGLOBAL` (64936–64956): restore default funds, uncheck every
    /// region toggle and replace all three ship lists with the default rows.
    /// The GUI must also call [`CargoEditor::clear`] for its eight edit
    /// slots; the original left them stale.
    pub fn reset(&mut self) {
        *self = Self::defaults();
    }

    /// Access a fleet list by kind.
    pub fn fleet(&self, kind: FleetKind) -> &FleetList {
        match kind {
            FleetKind::TradeFleet => &self.trade_fleet,
            FleetKind::WarFleet => &self.war_fleet,
            FleetKind::OneShip => &self.one_ship,
        }
    }

    /// Mutable access to a fleet list.
    pub fn fleet_mut(&mut self, kind: FleetKind) -> &mut FleetList {
        match kind {
            FleetKind::TradeFleet => &mut self.trade_fleet,
            FleetKind::WarFleet => &mut self.war_fleet,
            FleetKind::OneShip => &mut self.one_ship,
        }
    }

    /// `UPDATEGLOBALLV` target: replace `row`'s cargo with the editor
    /// contents. Returns `false` when the row index is out of range.
    pub fn update_list_cargo(&mut self, kind: FleetKind, row: usize, editor: &CargoEditor) -> bool {
        let Some(target) = self.fleet_mut(kind).rows.get_mut(row) else {
            return false;
        };
        target.cargo = editor.to_cargo();
        true
    }

    /// Cargo editor contents for a row (selecting a row in the original,
    /// 65268–65281).
    pub fn cargo_editor_for(&self, kind: FleetKind, row: usize) -> Option<CargoEditor> {
        self.fleet(kind).rows.get(row).map(CargoEditor::from_row)
    }

    /// `UPDATEMAINTENANCE` (65028–65043): sum the maintenance of every ship
    /// in `fleet`. A lookup returning `None` contributes 0. The sum saturates
    /// at `u32::MAX`.
    pub fn maintenance_with<F>(&self, kind: FleetKind, lookup: F) -> u32
    where
        F: FnMut(&str) -> Option<u32>,
    {
        update_maintenance(self.fleet(kind), lookup)
    }

    /// [`Self::maintenance_with`] using the `EditorFiles\_tAll` asset lookup.
    pub fn maintenance(&self, kind: FleetKind, assets: &TAllAssets) -> u32 {
        update_maintenance(self.fleet(kind), |guid| assets.ship_maintenance(guid))
    }

    /// Generate the `<ModOps>` document that `$BTSAVE` writes to
    /// `0GlobalStart\data\config\export\main\asset\assets.xml`.
    ///
    /// Byte layout matches `MSXML` creation followed by `BeautifyXML.exe`
    /// (`.NET XmlDocument.Load`/`Save`): `<?xml version="1.0"?>` declaration,
    /// CRLF, two-space indentation, no BOM, no trailing newline, `<X />` for
    /// empty elements. ModOps and attributes appear in the original creation
    /// order. Duplicate cargo GUIDs are merged (first-seen order, summed
    /// amounts), as the original's nested duplicate loop intended.
    pub fn to_modops_xml(&self) -> String {
        let mut children: Vec<XmlNode> = Vec::new();
        children.push(start_credits_modop(
            "/Values/DifficultySettings/StartCredits/Plenty/StartProducts/Item",
            self.funds.easy,
        ));
        children.push(start_credits_modop(
            "/Values/DifficultySettings/StartCredits/Medium/StartProducts/Item",
            self.funds.medium,
        ));
        children.push(start_credits_modop(
            "/Values/DifficultySettings/StartCredits/Spare/StartProducts/Item",
            self.funds.hard,
        ));
        // Order matches 65375–65394: Africa, New World, Trelawney, Arctic.
        if self.enable_africa {
            children.push(locked_modop("add", "112132", "/Values/Locked"));
        }
        if self.enable_new_world {
            children.push(locked_modop("add", "180025", "/Values/Locked"));
        }
        if self.enable_trelawney {
            children.push(locked_modop(
                "replace",
                "110934",
                "/Values/Locked/DefaultLockedState",
            ));
        }
        if self.enable_arctic {
            children.push(locked_modop(
                "replace",
                "180045",
                "/Values/Locked/DefaultLockedState",
            ));
        }
        if self.remove_northern {
            children.push(remove_islands_modop(
                "141652,141643,141651,141619,141620,141621,141626,141622,141645,141644,141616,141646,141654,141617,141804,141618,142520,141653,141649,141805,141648,141650,141679,141623",
            ));
        }
        if self.remove_southern {
            children.push(remove_islands_modop(
                "142078,142000,142001,142002,142003,142004,142005,142006,142007,142158,142130",
            ));
            for guid in [
                "140393", "140395", "140396", "141001", "140397", "140398", "140399", "140400",
                "140401",
            ] {
                children.push(southern_island_add_modop(guid, false));
            }
            for guid in ["140394", "141000"] {
                children.push(southern_island_add_modop(guid, true));
            }
        }
        for kind in FleetKind::ALL {
            children.push(fleet_modop(kind, self.fleet(kind)));
        }
        render_modops_document(&children)
    }

    /// Write the `0GlobalStart` mod: `modtool.tag` and the `<ModOps>`
    /// `assets.xml` under `<game>\mods\<sorter>0GlobalStart` (`$BTSAVE`,
    /// 65346–65465). Both files are written atomically; the directory is
    /// created when missing (the original relied on `FileOpen(..., 9)`).
    pub fn write_mod(
        &self,
        game_dir: &Path,
        modtool_first: bool,
    ) -> Result<GlobalSaveOutcome, SettingsError> {
        let dir = global_start_mod_dir(game_dir, modtool_first);
        fs::create_dir_all(&dir).map_err(|error| io_error(&dir, error))?;
        let tag_path = dir.join("modtool.tag");
        let assets_path = dir.join(ASSET_XML_RELATIVE_PATH);
        atomic_write(&tag_path, GLOBAL_START_TAG.as_bytes())?;
        let xml = self.to_modops_xml();
        atomic_write(&assets_path, xml.as_bytes())?;
        Ok(GlobalSaveOutcome {
            dir,
            tag_path,
            assets_path,
            xml_bytes: xml.len(),
        })
    }
}

/// Outcome of [`GlobalSwitchState::write_mod`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalSaveOutcome {
    /// `<game>\mods\<sorter>0GlobalStart`.
    pub dir: PathBuf,
    /// `modtool.tag` path.
    pub tag_path: PathBuf,
    /// `data\config\export\main\asset\assets.xml` path.
    pub assets_path: PathBuf,
    /// Size of the generated XML in bytes.
    pub xml_bytes: usize,
}

/// `RESETGLOBAL` (64936–64956) as a constructor.
pub fn reset_global() -> GlobalSwitchState {
    GlobalSwitchState::defaults()
}

/// `<game>\mods\<sorter><mod_name>` for a ModTool settings mod.
pub fn global_mod_dir(game_dir: &Path, modtool_first: bool, mod_name: &str) -> PathBuf {
    let prefix = sort_prefix(modtool_first);
    game_dir.join("mods").join(format!("{prefix}{mod_name}"))
}

/// `<game>\mods\<sorter>0GlobalStart` (65052, 65349).
pub fn global_start_mod_dir(game_dir: &Path, modtool_first: bool) -> PathBuf {
    global_mod_dir(game_dir, modtool_first, GLOBAL_START_MOD_NAME)
}

/// `assets.xml` of any settings mod (`0GlobalStart` / `0Global`).
pub fn global_mod_assets_path(game_dir: &Path, modtool_first: bool, mod_name: &str) -> PathBuf {
    global_mod_dir(game_dir, modtool_first, mod_name).join(ASSET_XML_RELATIVE_PATH)
}

/// `MAXSLOT`: read `MaxGoodTransferAmount` from the `0Global` mod
/// (65054–65056), defaulting to [`GLOBAL_DEFAULT_MAX_SLOT`] when the mod or
/// value is absent, zero or not a positive integer.
pub fn max_good_transfer_amount(game_dir: &Path, modtool_first: bool) -> u32 {
    let path = global_mod_assets_path(game_dir, modtool_first, GLOBAL_SETTINGS_MOD_NAME);
    let Ok(bytes) = fs::read(&path) else {
        return GLOBAL_DEFAULT_MAX_SLOT;
    };
    let Ok(document) = Document::parse_bytes(&bytes) else {
        return GLOBAL_DEFAULT_MAX_SLOT;
    };
    if !document.is_well_formed() {
        return GLOBAL_DEFAULT_MAX_SLOT;
    }
    let modops = modop_nodes(&document);
    let needle = "Normal/MaxGoodTransferAmount";
    let value = first_text_under_matching(
        &document,
        &modops,
        |modop| attr_contains(&document, modop, "Path", needle),
        &["MaxGoodTransferAmount"],
    );
    match value.and_then(|text| text.parse::<u32>().ok()) {
        Some(amount) if amount > 0 => amount,
        _ => GLOBAL_DEFAULT_MAX_SLOT,
    }
}

/// Result of [`load_global_start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalStartLoad {
    /// State after defaults + `UPDATEGLOBAL`.
    pub state: GlobalSwitchState,
    /// Whether the `0GlobalStart` assets file existed and parsed.
    pub loaded: bool,
    /// Non-fatal problems (malformed XML/amounts/cargo).
    pub warnings: Vec<String>,
    /// `MAXSLOT` used for cargo splitting.
    pub max_slot: u32,
    /// Path that was read.
    pub path: PathBuf,
}

/// `RESETGLOBAL` followed by `UPDATEGLOBAL` (as `CREATEGLOBALGUI` does at
/// 65173–65174) against the saved `0GlobalStart` mod.
///
/// A missing file, absent `Ships`/ship value, or malformed amount leaves the
/// corresponding defaults in place, matching `UPDATEGLOBAL`'s
/// "only assign when the XPath returned a value" behaviour. A present fleet
/// ModOp with an empty `<Ships/>` clears that list (fix; the original could
/// not persist a cleared fleet).
pub fn load_global_start(game_dir: &Path, modtool_first: bool) -> GlobalStartLoad {
    let path = global_mod_assets_path(game_dir, modtool_first, GLOBAL_START_MOD_NAME);
    let max_slot = max_good_transfer_amount(game_dir, modtool_first);
    let mut state = reset_global();
    let mut warnings = Vec::new();
    match fs::read(&path) {
        Ok(bytes) => match Document::parse_bytes(&bytes) {
            Ok(document) => {
                if !document.is_well_formed() {
                    warnings.push(format!(
                        "global start mod {} is not well-formed XML; showing defaults",
                        path.display()
                    ));
                    GlobalStartLoad {
                        state,
                        loaded: false,
                        warnings,
                        max_slot,
                        path,
                    }
                } else {
                    warnings.extend(update_global(&mut state, &document, max_slot));
                    GlobalStartLoad {
                        state,
                        loaded: true,
                        warnings,
                        max_slot,
                        path,
                    }
                }
            }
            Err(error) => {
                warnings.push(format!(
                    "global start mod {} could not be parsed ({error}); showing defaults",
                    path.display()
                ));
                GlobalStartLoad {
                    state,
                    loaded: false,
                    warnings,
                    max_slot,
                    path,
                }
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => GlobalStartLoad {
            state,
            loaded: false,
            warnings,
            max_slot,
            path,
        },
        Err(error) => {
            warnings.push(format!(
                "global start mod {} could not be read ({error}); showing defaults",
                path.display()
            ));
            GlobalStartLoad {
                state,
                loaded: false,
                warnings,
                max_slot,
                path,
            }
        }
    }
}

/// `UPDATEMAINTENANCE` (65028–65043): sum `Maintenance` values for the ship
/// GUIDs in the selected list. `lookup` maps a ship GUID to its maintenance
/// (for example [`TAllAssets::ship_maintenance`]); `None`/missing contributes
/// 0. The result saturates at `u32::MAX`.
pub fn update_maintenance<F>(fleet: &FleetList, mut lookup: F) -> u32
where
    F: FnMut(&str) -> Option<u32>,
{
    let mut total: u64 = 0;
    for row in &fleet.rows {
        if let Some(value) = lookup(row.ship_guid.trim()) {
            total = total.saturating_add(u64::from(value));
        }
    }
    u32::try_from(total).unwrap_or(u32::MAX)
}

// -- UPDATEGLOBAL ----------------------------------------------------------

fn modop_nodes(document: &Document) -> Vec<NodeId> {
    document
        .descendants_named(document.root(), "ModOp")
        .collect()
}

fn attr_contains(document: &Document, node: NodeId, attribute: &str, needle: &str) -> bool {
    document
        .attr(node, attribute)
        .is_some_and(|value| value.contains(needle))
}

/// First text of `path` under the first matching ModOp (`$VAL[1]`).
fn first_text_under_matching<F>(
    document: &Document,
    modops: &[NodeId],
    predicate: F,
    path: &[&str],
) -> Option<String>
where
    F: Fn(NodeId) -> bool,
{
    for &modop in modops {
        if !predicate(modop) {
            continue;
        }
        if let Some(node) = document.find_path(modop, path)
            && let Some(text) = document.text_content(node)
        {
            return Some(text.trim().to_owned());
        }
    }
    None
}

/// `UPDATEGLOBAL` (64957–65027): apply a `0GlobalStart` document onto
/// `state`, which the caller normally initialised with [`reset_global`].
///
/// The implementation mirrors the original XPath reads:
///
/// * `//ModOp[contains(@Path,'/Plenty/')]/Item/amount` (and `/Medium/`,
///   `/Spare/`) → starting funds; only an unsigned integer is accepted.
/// * `//ModOp[contains(@GUID,'141652')]/@Type` etc. → region checkboxes.
/// * `//ModOp[contains(@Path,'/StartShips/<Fleet>/')]/Ships/Item/Ship` plus
///   `ShipLoad/Item/Product` and `/Amount` → fleet rows. Amounts larger than
///   `max_slot` are split into multiple cargo pairs (65013–65017); an amount
///   requiring more than [`GLOBAL_MAX_CARGO_CHUNKS`] entries is rejected with
///   a warning instead of allocating without bound.
///
/// Malformed values leave the existing/default value in place and are
/// reported in the returned warnings.
pub fn update_global(
    state: &mut GlobalSwitchState,
    document: &Document,
    max_slot: u32,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let modops = modop_nodes(document);
    let max_slot = if max_slot == 0 {
        GLOBAL_DEFAULT_MAX_SLOT
    } else {
        max_slot
    };

    for (needle, kind) in [
        ("/Plenty/", FundKind::Easy),
        ("/Medium/", FundKind::Medium),
        ("/Spare/", FundKind::Hard),
    ] {
        let value = first_text_under_matching(
            document,
            &modops,
            |modop| attr_contains(document, modop, "Path", needle),
            &["Item", "amount"],
        );
        if let Some(text) = value {
            match text.parse::<u32>() {
                Ok(amount) => match kind {
                    FundKind::Easy => state.funds.easy = amount,
                    FundKind::Medium => state.funds.medium = amount,
                    FundKind::Hard => state.funds.hard = amount,
                },
                Err(_) => warnings.push(format!(
                    "global start mod: invalid starting-funds amount {text:?} for {needle}; keeping the current value"
                )),
            }
        }
    }

    let toggle = |needle: &str, path_locked: bool| -> bool {
        modops.iter().any(|&modop| {
            // `//ModOp[contains(@GUID,'…')]/@Type` needs a @Type attribute on
            // the ModOp; the existence of the GUID alone is not enough.
            document.attr(modop, "Type").is_some()
                && attr_contains(document, modop, "GUID", needle)
                && (!path_locked || attr_contains(document, modop, "Path", "Locked"))
        })
    };
    if toggle("141652", false) {
        state.remove_northern = true;
    }
    if toggle("142078", false) {
        state.remove_southern = true;
    }
    if toggle("180025", true) {
        state.enable_new_world = true;
    }
    if toggle("110934", true) {
        state.enable_trelawney = true;
    }
    if toggle("180045", true) {
        state.enable_arctic = true;
    }
    if toggle("112132", true) {
        state.enable_africa = true;
    }

    for kind in FleetKind::ALL {
        let needle = format!("/StartShips/{}/", kind.asset_name());
        let matching: Vec<NodeId> = modops
            .iter()
            .copied()
            .filter(|&modop| attr_contains(document, modop, "Path", &needle))
            .collect();
        if matching.is_empty() {
            // No ModOp for this fleet: keep the defaults from RESETGLOBAL
            // (the original's XPath returned -1 and left the list untouched).
            continue;
        }
        let mut rows: Vec<FleetRow> = Vec::new();
        let mut saw_ships = false;
        for modop in matching {
            let Some(ships) = document.child(modop, "Ships") else {
                continue;
            };
            saw_ships = true;
            for item in document.children_named(ships, "Item") {
                let Some(ship_guid) = document
                    .child(item, "Ship")
                    .and_then(|node| document.text_content(node))
                    .map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty())
                else {
                    warnings.push(
                        "global start mod: Ships/Item without a Ship GUID was skipped".to_owned(),
                    );
                    continue;
                };
                let mut cargo = Vec::new();
                if let Some(ship_load) = document.child(item, "ShipLoad") {
                    for load_item in document.children_named(ship_load, "Item") {
                        let product = document
                            .child(load_item, "Product")
                            .and_then(|node| document.text_content(node))
                            .map(|text| text.trim().to_owned());
                        let amount_text = document
                            .child(load_item, "Amount")
                            .and_then(|node| document.text_content(node))
                            .map(|text| text.trim().to_owned());
                        let (Some(product), Some(amount_text)) = (product, amount_text) else {
                            warnings.push(format!(
                                "global start mod: incomplete cargo entry for ship {ship_guid} was skipped"
                            ));
                            continue;
                        };
                        let Ok(amount) = amount_text.parse::<u32>() else {
                            warnings.push(format!(
                                "global start mod: invalid cargo amount {amount_text:?} for product {product:?} on ship {ship_guid} was skipped"
                            ));
                            continue;
                        };
                        if !CargoEntry::new(&product, amount).is_valid() {
                            warnings.push(format!(
                                "global start mod: invalid cargo product {product:?} on ship {ship_guid} was skipped"
                            ));
                            continue;
                        }
                        if u64::from(amount)
                            > u64::from(max_slot) * u64::from(GLOBAL_MAX_CARGO_CHUNKS)
                        {
                            warnings.push(format!(
                                "global start mod: cargo amount {amount} for product {product:?} on ship {ship_guid} exceeds {GLOBAL_MAX_CARGO_CHUNKS} MAXSLOT chunks and was skipped"
                            ));
                            continue;
                        }
                        // 65013–65017: split loads above MAXSLOT into
                        // multiple MAXSLOT entries plus the remainder.
                        let mut remaining = amount;
                        while remaining > max_slot {
                            cargo.push(CargoEntry::new(&product, max_slot));
                            remaining -= max_slot;
                        }
                        if remaining > 0 {
                            cargo.push(CargoEntry::new(&product, remaining));
                        }
                    }
                }
                rows.push(FleetRow::with_cargo(ship_guid, cargo));
            }
        }
        if saw_ships {
            state.fleet_mut(kind).rows = rows;
        } else {
            warnings.push(format!(
                "global start mod: fleet ModOp for {} has no <Ships> element; keeping the default rows",
                kind.asset_name()
            ));
        }
    }

    warnings
}

// -- XML generation --------------------------------------------------------

#[derive(Debug)]
enum XmlContent {
    Text(String),
    Element(XmlNode),
}

#[derive(Debug)]
struct XmlNode {
    name: &'static str,
    attrs: Vec<(&'static str, String)>,
    content: Vec<XmlContent>,
}

impl XmlNode {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            attrs: Vec::new(),
            content: Vec::new(),
        }
    }

    fn attr(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.attrs.push((name, value.into()));
        self
    }

    fn child(mut self, child: XmlNode) -> Self {
        self.content.push(XmlContent::Element(child));
        self
    }

    fn text(name: &'static str, value: impl fmt::Display) -> Self {
        Self {
            name,
            attrs: Vec::new(),
            content: vec![XmlContent::Text(value.to_string())],
        }
    }
}

fn xml_escape_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(character),
        }
    }
    out
}

fn xml_escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#xD;"),
            '\n' => out.push_str("&#xA;"),
            '\t' => out.push_str("&#x9;"),
            _ => out.push(character),
        }
    }
    out
}

fn xml_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_xml_node(out: &mut String, depth: usize, node: &XmlNode) {
    xml_indent(out, depth);
    out.push('<');
    out.push_str(node.name);
    for (name, value) in &node.attrs {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        out.push_str(&xml_escape_attr(value));
        out.push('"');
    }
    if node.content.is_empty() {
        out.push_str(" />\r\n");
        return;
    }
    if node.content.len() == 1
        && let XmlContent::Text(text) = &node.content[0]
    {
        out.push('>');
        out.push_str(&xml_escape_text(text));
        out.push_str("</");
        out.push_str(node.name);
        out.push_str(">\r\n");
        return;
    }
    out.push_str(">\r\n");
    for content in &node.content {
        if let XmlContent::Element(child) = content {
            write_xml_node(out, depth + 1, child);
        }
    }
    xml_indent(out, depth);
    out.push_str("</");
    out.push_str(node.name);
    out.push_str(">\r\n");
}

fn render_modops_document(children: &[XmlNode]) -> String {
    let mut out = String::from("<?xml version=\"1.0\"?>\r\n<ModOps>\r\n");
    for child in children {
        write_xml_node(&mut out, 1, child);
    }
    out.push_str("</ModOps>");
    out
}

fn start_credits_modop(path: &str, amount: u32) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", "replace")
        .attr("GUID", "2002450")
        .attr("Path", path)
        .child(
            XmlNode::new("Item")
                .child(XmlNode::text("MetaProduct", "1010017"))
                .child(XmlNode::text("amount", amount)),
        )
}

fn locked_modop(kind: &str, guid: &str, path: &str) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", kind)
        .attr("GUID", guid)
        .attr("Path", path)
        .child(XmlNode::text("DefaultLockedState", "0"))
}

fn remove_islands_modop(guids: &str) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", "remove")
        .attr("GUID", guids)
        .attr(
            "Path",
            "/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType",
        )
}

fn southern_island_add_modop(guid: &str, allow_sandbox: bool) -> XmlNode {
    let mut node = XmlNode::new("ModOp")
        .attr("Type", "add")
        .attr("GUID", guid)
        .attr("Path", "/Values/RandomIsland")
        .child(XmlNode::text("IslandRegion", "Colony01"))
        .child(XmlNode::text("IslandDifficulty", "Normal;Hard"))
        .child(XmlNode::text("IslandType", "Normal;Starter"));
    if allow_sandbox {
        node = node.child(XmlNode::text(
            "AllowedGameType",
            "SandboxSingleplayer;SandboxMultilayer",
        ));
    }
    node
}

/// Merge duplicate cargo GUIDs, preserving first-seen order and summing
/// amounts (the original duplicate loop at 65445–65452).
fn merged_cargo(entries: &[CargoEntry]) -> Vec<CargoEntry> {
    let mut merged: Vec<CargoEntry> = Vec::new();
    for entry in entries {
        let Some((product, amount)) = entry.sanitized() else {
            continue;
        };
        if let Some(existing) = merged.iter_mut().find(|item| item.product == product) {
            existing.amount = existing.amount.saturating_add(amount);
        } else {
            merged.push(CargoEntry::new(product, amount));
        }
    }
    merged
}

fn fleet_modop(kind: FleetKind, fleet: &FleetList) -> XmlNode {
    let mut ships = XmlNode::new("Ships");
    for row in &fleet.rows {
        let ship_guid = row.ship_guid.trim();
        if ship_guid.is_empty() {
            continue;
        }
        let mut item = XmlNode::new("Item").child(XmlNode::text("Ship", ship_guid));
        let cargo = merged_cargo(&row.cargo);
        if !cargo.is_empty() {
            let mut ship_load = XmlNode::new("ShipLoad");
            for entry in cargo {
                ship_load = ship_load.child(
                    XmlNode::new("Item")
                        .child(XmlNode::text("Product", &entry.product))
                        .child(XmlNode::text("Amount", entry.amount)),
                );
            }
            item = item.child(ship_load);
        }
        ships = ships.child(item);
    }
    XmlNode::new("ModOp")
        .attr("Type", "replace")
        .attr("GUID", "2002450")
        .attr(
            "Path",
            format!(
                "/Values/DifficultySettings/StartShips/{}/Ships",
                kind.asset_name()
            ),
        )
        .child(ships)
}

// ---------------------------------------------------------------------------
// About dialog backend (CREATEABOUTGUI 65472–65743)
// ---------------------------------------------------------------------------

/// Window title/heading of the About dialog (65491).
pub const ABOUT_TITLE: &str = "Configuration";
/// Cleanup section heading (65549).
pub const ABOUT_CLEANUP_TITLE: &str = "Cleaning up";
/// Label of the user-name combo (65495).
pub const ABOUT_USER_LABEL: &str = "User Name";
/// Label of the base-GUID spinner (65499).
pub const ABOUT_BASE_GUID_LABEL: &str = "Base GUID";
/// Label above the valid GUID range (65508).
pub const ABOUT_VALID_GUID_RANGE_LABEL: &str = "Valid GUID range";
/// `$BTCHOOSEEDITOR` label (65537).
pub const ABOUT_CHOOSE_EDITOR_LABEL: &str = "Choose your text editor";
/// `$BTWEBSITE` label (65568).
pub const ABOUT_WEBSITE_LABEL: &str = "Website";
/// `$BTSETTINGSCLOSE` label (65569).
pub const ABOUT_CLOSE_LABEL: &str = "Close";
/// Help button tooltip used by the other help buttons (no explicit tooltip
/// on `$BTHELPABOUT`, 65486–65487).
pub const ABOUT_HELP_LABEL: &str = "Help";
/// `$BTWEBSITE` opens this URL via `SHOWVIDEO($WEBURL)` (65733).
pub const ABOUT_WEBSITE_URL: &str = WEBSITE_URL;
/// Confirmation for "Clear cache" / "Clear cache + models" (65718, 65725).
pub const ABOUT_EMPTY_CACHE_CONFIRM: &str = "Empty cache, needs restart";
/// Confirmation for "Re-extract data" (65625).
pub const ABOUT_REEXTRACT_CONFIRM: &str = "Are you sure?";

/// Boolean switch shown as a checkbox in the About dialog
/// (`CREATEABOUTGUI` 65525–65540).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AboutToggle {
    /// `$CHANDLEMAINFACTORY` — `auto_isMainFactory`.
    AutoHandleMainFactory,
    /// `$CINSTALLINTRO` — `intro` (new key; toggling also installs/uninstalls
    /// the intro through [`set_intro`]).
    InstallIntro,
    /// `$CMODTOOLFIRST` — `modtool_first` (toggling also calls
    /// `UNDERSCOREMODS`; [`AboutToggle::set`] only persists the flag here,
    /// callers run [`execute_underscore_mods`] for the folder renaming).
    ModToolFirst,
    /// `$CBACKUPMODS` — `backup_mods`.
    BackupMods,
    /// `$CAUTOINSTALL` — `autoinstall`.
    AutoInstall,
    /// `$CMANUALGUID` — `manual_guid`.
    ManualGuid,
    /// `$CAUTOINSTALLMODELS` — `autoinstallmodels`.
    AutoInstallModels,
    /// `$CUSE_F_KEYS` — `use_f_keys`.
    UseFKeys,
}

impl AboutToggle {
    /// Checkboxes in UI order (65525–65540).
    pub const ALL: [AboutToggle; 8] = [
        AboutToggle::AutoHandleMainFactory,
        AboutToggle::InstallIntro,
        AboutToggle::ModToolFirst,
        AboutToggle::BackupMods,
        AboutToggle::AutoInstall,
        AboutToggle::ManualGuid,
        AboutToggle::AutoInstallModels,
        AboutToggle::UseFKeys,
    ];

    /// Checkbox label (`GUI_TRANSLATE(...)` in the original).
    pub const fn label(self) -> &'static str {
        match self {
            AboutToggle::AutoHandleMainFactory => "Auto-handle IsMainFactory",
            AboutToggle::InstallIntro => "Show ModTool intro",
            AboutToggle::ModToolFirst => "Rename mods to load them first",
            AboutToggle::BackupMods => "Backup mods",
            AboutToggle::AutoInstall => "Auto install mods",
            AboutToggle::ManualGuid => "Manual GUIDs",
            AboutToggle::AutoInstallModels => "Auto install models",
            AboutToggle::UseFKeys => "Use F1 - F6 to switch editors",
        }
    }

    /// `AssetEditor.ini` key backing this checkbox.
    pub const fn ini_key(self) -> &'static str {
        match self {
            AboutToggle::AutoHandleMainFactory => "auto_isMainFactory",
            AboutToggle::InstallIntro => "intro",
            AboutToggle::ModToolFirst => "modtool_first",
            AboutToggle::BackupMods => "backup_mods",
            AboutToggle::AutoInstall => "autoinstall",
            AboutToggle::ManualGuid => "manual_guid",
            AboutToggle::AutoInstallModels => "autoinstallmodels",
            AboutToggle::UseFKeys => "use_f_keys",
        }
    }

    /// Current checkbox state (`_ISCHECKED`, 65572–65611).
    pub fn get(self, settings: &Settings) -> bool {
        match self {
            AboutToggle::AutoHandleMainFactory => settings.auto_handle_main_factory,
            AboutToggle::InstallIntro => settings.intro,
            AboutToggle::ModToolFirst => settings.modtool_first,
            AboutToggle::BackupMods => settings.backup_mods,
            AboutToggle::AutoInstall => settings.auto_install,
            AboutToggle::ManualGuid => settings.manual_guid,
            AboutToggle::AutoInstallModels => settings.auto_install_models,
            AboutToggle::UseFKeys => settings.use_f_keys,
        }
    }

    /// Persist a checkbox change. Side effects are separate: use
    /// [`set_intro`] for [`AboutToggle::InstallIntro`] (installs/uninstalls
    /// the mod) and [`execute_underscore_mods`] for
    /// [`AboutToggle::ModToolFirst`].
    pub fn set(self, settings: &mut Settings, checked: bool) {
        match self {
            AboutToggle::AutoHandleMainFactory => settings.auto_handle_main_factory = checked,
            AboutToggle::InstallIntro => settings.intro = checked,
            AboutToggle::ModToolFirst => settings.modtool_first = checked,
            AboutToggle::BackupMods => settings.backup_mods = checked,
            AboutToggle::AutoInstall => settings.auto_install = checked,
            AboutToggle::ManualGuid => settings.manual_guid = checked,
            AboutToggle::AutoInstallModels => settings.auto_install_models = checked,
            AboutToggle::UseFKeys => settings.use_f_keys = checked,
        }
    }
}

/// Checkbox state as the GUI should render it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AboutToggleState {
    /// Which switch.
    pub toggle: AboutToggle,
    /// Label text.
    pub label: &'static str,
    /// Checked state.
    pub checked: bool,
}

/// Everything `CREATEABOUTGUI` reads from the configuration before entering
/// its message loop (65490–65611).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutInfo {
    /// Version label (65570), [`APP_VERSION`].
    pub version: &'static str,
    /// Current author (`$G_MOD_AUTHOR`).
    pub user_name: String,
    /// Current base GUID (`$G_BASEGUID`).
    pub base_guid: u32,
    /// Whether the base GUID is inside the valid range.
    pub base_guid_valid: bool,
    /// Lowest valid base GUID (`$G_BASEGUIDLOWEST`, 65510).
    pub base_guid_lowest: u32,
    /// Highest valid base GUID (`$G_BASEGUIDHIGHEST`, 65510).
    pub base_guid_highest: u32,
    /// User combo entries (`$ODICTUSERS`, 65514–65522).
    pub users: Vec<UserBaseGuid>,
    /// Editor path (`$G_EDITOR`).
    pub editor: String,
    /// `_PATHSPLIT` file-name label shown under the editor button
    /// (65541–65543).
    pub editor_display_name: String,
    /// Checkbox states in UI order.
    pub toggles: Vec<AboutToggleState>,
}

impl AboutInfo {
    /// Build the About-dialog snapshot from the current settings.
    pub fn from_settings(settings: &Settings) -> Self {
        let base_guid_valid = validate_base_guid_input(&settings.base_guid_text()).valid;
        Self {
            version: APP_VERSION,
            user_name: settings.user_name.clone(),
            base_guid: settings.base_guid,
            base_guid_valid,
            base_guid_lowest: BASE_GUID_LOWEST,
            base_guid_highest: BASE_GUID_HIGHEST,
            users: settings.effective_users(),
            editor: settings.editor.clone(),
            editor_display_name: settings.editor_display_name(),
            toggles: AboutToggle::ALL
                .into_iter()
                .map(|toggle| AboutToggleState {
                    toggle,
                    label: toggle.label(),
                    checked: toggle.get(settings),
                })
                .collect(),
        }
    }

    /// Current state of one toggle.
    pub fn toggle_state(&self, toggle: AboutToggle) -> Option<bool> {
        self.toggles
            .iter()
            .find(|state| state.toggle == toggle)
            .map(|state| state.checked)
    }

    /// User names for the combo box, in `<users>` order.
    pub fn user_names(&self) -> Vec<&str> {
        self.users.iter().map(|user| user.name.as_str()).collect()
    }
}

/// Buttons/actions of the About dialog (65486–65741) for GUI metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AboutAction {
    /// `$BTRELEASEGUIDS` (65643–65644) — delegated to the GUID-manager
    /// backend (`crate::guid::release_unused_guids`) through
    /// [`execute_release_unused_guids`].
    ReleaseUnusedGuids,
    /// `$BTPURGECACHE` (65717–65723) — [`MaintenanceAction::ClearCache`].
    ClearCache,
    /// `$BTPURGECACHE2` (65724–65731) —
    /// [`MaintenanceAction::ClearCacheAndModels`].
    ClearCacheAndModels,
    /// `$BTREEXTRACT` (65624–65642) —
    /// [`MaintenanceAction::ReextractData`].
    ReextractData,
    /// `$BTCHOOSEEDITOR` (65619–65623) — GUI file dialog, then
    /// [`Settings::set_editor_if_exists`].
    ChooseEditor,
    /// `$BTWEBSITE` (65732–65733) — open [`WEBSITE_URL`].
    Website,
    /// `$BTHELPABOUT` (65661–65662) — help at [`ABOUT_HELP_ANCHOR`] with
    /// [`inbox_position`].
    Help,
    /// `$BTSETTINGSCLOSE` (65734–65740) — commit with
    /// [`Settings::update_current_user`].
    Close,
}

/// Who executes an About action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AboutExecution {
    /// Implemented in this module (file operations via
    /// [`execute_maintenance`]).
    Backend,
    /// GUI presentation (file dialog, message box, browser, help viewer).
    Gui,
    /// Owned by another backend area (GUID manager).
    Delegated,
}

/// Static metadata for one About action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AboutActionInfo {
    /// Action identifier.
    pub action: AboutAction,
    /// Button label (the image help button uses [`ABOUT_HELP_LABEL`]).
    pub label: &'static str,
    /// Hint text beside the button (65555–65567); empty when none.
    pub description: &'static str,
    /// Confirmation prompt the GUI must show before running
    /// ([`GLOBAL_RESET_CONFIRM`]-style YES/NO).
    pub confirmation: Option<&'static str>,
    /// Whether the action restarts the application on success.
    pub needs_restart: bool,
    /// Where the action is implemented.
    pub execution: AboutExecution,
}

/// All About-dialog actions in UI order with labels, hints, confirmations and
/// implementation ownership (65486–65741).
pub const ABOUT_ACTIONS: [AboutActionInfo; 8] = [
    AboutActionInfo {
        action: AboutAction::ReleaseUnusedGuids,
        label: "Release unused GUIDs",
        description: "Releasing unused GUIDs happens at program start, but you can force it here at any time.",
        confirmation: None,
        needs_restart: false,
        execution: AboutExecution::Delegated,
    },
    AboutActionInfo {
        action: AboutAction::ClearCache,
        label: "Clear cache",
        description: "Forces ModTool to rescan your mod collection and re-integrate found mods into the internal library.",
        confirmation: Some(ABOUT_EMPTY_CACHE_CONFIRM),
        needs_restart: true,
        execution: AboutExecution::Backend,
    },
    AboutActionInfo {
        action: AboutAction::ClearCacheAndModels,
        label: "Clear cache + models",
        description: "Same as above, but here model data is re-imported as well.",
        confirmation: Some(ABOUT_EMPTY_CACHE_CONFIRM),
        needs_restart: true,
        execution: AboutExecution::Backend,
    },
    AboutActionInfo {
        action: AboutAction::ReextractData,
        label: "Re-extract data",
        description: "Re-extract game data. Useful after game updates. All objects are freshly extracted from the game RDAs.",
        confirmation: Some(ABOUT_REEXTRACT_CONFIRM),
        needs_restart: true,
        execution: AboutExecution::Backend,
    },
    AboutActionInfo {
        action: AboutAction::ChooseEditor,
        label: ABOUT_CHOOSE_EDITOR_LABEL,
        description: "",
        confirmation: None,
        needs_restart: false,
        execution: AboutExecution::Gui,
    },
    AboutActionInfo {
        action: AboutAction::Website,
        label: ABOUT_WEBSITE_LABEL,
        description: "",
        confirmation: None,
        needs_restart: false,
        execution: AboutExecution::Gui,
    },
    AboutActionInfo {
        action: AboutAction::Help,
        label: ABOUT_HELP_LABEL,
        description: "",
        confirmation: None,
        needs_restart: false,
        execution: AboutExecution::Gui,
    },
    AboutActionInfo {
        action: AboutAction::Close,
        label: ABOUT_CLOSE_LABEL,
        description: "",
        confirmation: None,
        needs_restart: false,
        execution: AboutExecution::Gui,
    },
];

/// Look up the static metadata of an About action.
pub fn about_action_info(action: AboutAction) -> &'static AboutActionInfo {
    ABOUT_ACTIONS
        .iter()
        .find(|info| info.action == action)
        .expect("every AboutAction has metadata")
}

impl AboutAction {
    /// The maintenance operation behind this action, if it is one of the
    /// file-operation actions implemented by [`execute_maintenance`].
    pub const fn maintenance(self) -> Option<MaintenanceAction> {
        match self {
            AboutAction::ClearCache => Some(MaintenanceAction::ClearCache),
            AboutAction::ClearCacheAndModels => Some(MaintenanceAction::ClearCacheAndModels),
            AboutAction::ReextractData => Some(MaintenanceAction::ReextractData),
            _ => None,
        }
    }
}

/// File-operation actions of the About dialog that are implemented here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaintenanceAction {
    /// `$BTPURGECACHE` (65717–65723): delete `Temp\*.cache`, remove and
    /// recreate `Temp`.
    ClearCache,
    /// `$BTPURGECACHE2` (65724–65731): same, then write the `models` flag so
    /// the next start re-imports models (`CreateCache -f`).
    ClearCacheAndModels,
    /// `$BTREEXTRACT` (65624–65642): delete the extracted data folders,
    /// `modgraphics`, `source_xml` and `Temp`, then recreate `Temp`.
    ReextractData,
}

impl MaintenanceAction {
    /// Confirmation prompt the GUI must show before executing.
    pub const fn confirmation(self) -> &'static str {
        match self {
            MaintenanceAction::ClearCache | MaintenanceAction::ClearCacheAndModels => {
                ABOUT_EMPTY_CACHE_CONFIRM
            }
            MaintenanceAction::ReextractData => ABOUT_REEXTRACT_CONFIRM,
        }
    }

    /// Whether the application must restart afterwards (all three do).
    pub const fn needs_restart(self) -> bool {
        true
    }
}

/// Result of [`execute_maintenance`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintenanceOutcome {
    /// Operation that ran.
    pub action: MaintenanceAction,
    /// Directories/files that existed and were removed.
    pub removed_paths: Vec<PathBuf>,
    /// `Temp\*.cache` files that existed and were removed.
    pub removed_cache_files: Vec<PathBuf>,
    /// Whether `Temp` was recreated (always true).
    pub temp_recreated: bool,
    /// Whether the `models` flag was written (only for
    /// [`MaintenanceAction::ClearCacheAndModels`]).
    pub models_flag_written: bool,
    /// Whether the caller must restart afterwards (always true).
    pub needs_restart: bool,
}

fn collect_cache_files(temp_dir: &Path) -> Result<Vec<PathBuf>, SettingsError> {
    let entries = match fs::read_dir(temp_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(io_error(temp_dir, source)),
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("cache"))
        })
        .collect();
    files.sort();
    Ok(files)
}

/// Execute one of the About maintenance actions (`CREATEABOUTGUI`
/// 65624–65731). The caller must have obtained the user's confirmation
/// first; see [`MaintenanceAction::confirmation`].
///
/// * [`MaintenanceAction::ClearCache`] deletes `Temp\*.cache`, removes
///   `Temp`, and recreates `Temp`.
/// * [`MaintenanceAction::ClearCacheAndModels`] does the same, then writes
///   `<app>\models` (`models\r\n`; overwritten atomically instead of the
///   original's append).
/// * [`MaintenanceAction::ReextractData`] removes
///   `EditorFiles\{_lEffects,_lResidents,FeatureUnlock,PopulationLevel7,
///   RewardItemPool,RewardPool,_tAll,Trigger}`, `modgraphics`, `source_xml`
///   and `Temp`, then recreates `Temp`. (`source_XML` in the original is the
///   same directory on Windows; the canonical lower-case name is used here.)
///
/// Only the listed paths below the supplied application root are touched.
/// Symlinks/reparse points are removed as links, never traversed.
pub fn execute_maintenance(
    app_dir: &Path,
    action: MaintenanceAction,
) -> Result<MaintenanceOutcome, SettingsError> {
    let paths = AppPaths::new(app_dir);
    let temp = paths.temp_dir();
    let mut removed_cache_files = Vec::new();
    for file in collect_cache_files(&temp)? {
        if remove_tree(&file)? {
            removed_cache_files.push(file);
        }
    }
    let mut removed_paths = Vec::new();
    match action {
        MaintenanceAction::ClearCache | MaintenanceAction::ClearCacheAndModels => {
            if remove_tree(&temp)? {
                removed_paths.push(temp.clone());
            }
        }
        MaintenanceAction::ReextractData => {
            let editor_files = paths.editor_files_dir();
            let targets = [
                editor_files.join("_lEffects"),
                editor_files.join("_lResidents"),
                editor_files.join("FeatureUnlock"),
                editor_files.join("PopulationLevel7"),
                editor_files.join("RewardItemPool"),
                editor_files.join("RewardPool"),
                editor_files.join("_tAll"),
                editor_files.join("Trigger"),
                paths.modgraphics_dir(),
                paths.source_xml_dir(),
                temp.clone(),
            ];
            for target in targets {
                if remove_tree(&target)? {
                    removed_paths.push(target);
                }
            }
        }
    }
    fs::create_dir_all(&temp).map_err(|error| io_error(&temp, error))?;
    let mut models_flag_written = false;
    if action == MaintenanceAction::ClearCacheAndModels {
        atomic_write(&paths.models_flag(), MODELS_FLAG_CONTENT.as_bytes())?;
        models_flag_written = true;
    }
    Ok(MaintenanceOutcome {
        action,
        removed_paths,
        removed_cache_files,
        temp_recreated: true,
        models_flag_written,
        needs_restart: true,
    })
}

// ---------------------------------------------------------------------------
// About maintenance orchestration: UNDERSCOREMODS, RELEASEUNUSEDGUIDS,
// CREATETEMPMENU
// ---------------------------------------------------------------------------

/// Suffix of the release message (`"<n>" & GUI_TRANSLATE(" GUIDs released.")`,
/// 47994). The GUI translates this key through its translation table.
pub const GUID_RELEASED_SUFFIX: &str = " GUIDs released.";

fn absolute_path(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Component-wise case-insensitive containment (`path` is `base` or below it).
fn path_within(path: &Path, base: &Path) -> bool {
    let path_abs = absolute_path(path);
    let base_abs = absolute_path(base);
    if let (Ok(path_real), Ok(base_real)) =
        (fs::canonicalize(&path_abs), fs::canonicalize(&base_abs))
        && path_real.starts_with(&base_real)
    {
        return true;
    }
    let components = |value: &Path| -> Vec<String> {
        value
            .components()
            .map(|component| component.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    let path_parts = components(&path_abs);
    let base_parts = components(&base_abs);
    !base_parts.is_empty()
        && path_parts.len() >= base_parts.len()
        && path_parts[..base_parts.len()] == base_parts[..]
}

/// Whether `path` lies inside the read-only shipped `ModTool_5.5/` tree.
///
/// Mirrors `startup::guard_writable_app_dir` and
/// `quicksave::cleanup_refuses_shipped_tree`: a structural ancestor named
/// `ModTool_5.5` that contains `ModTool/res`, or the workspace's own
/// `ModTool_5.5` directory (derived from `CARGO_MANIFEST_DIR`).
pub fn path_in_shipped_distribution(path: &Path) -> bool {
    let absolute = absolute_path(path);
    for ancestor in absolute.ancestors() {
        let named_distribution = ancestor
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("ModTool_5.5"));
        if named_distribution && ancestor.join("ModTool").join("res").is_dir() {
            return true;
        }
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(workspace) = manifest.parent().and_then(Path::parent) {
        let shipped = workspace.join("ModTool_5.5");
        if path_within(&absolute, &shipped) {
            return true;
        }
    }
    false
}

fn refuse_shipped_roots(app_dir: &Path, extra_root: Option<&Path>) -> Result<(), SettingsError> {
    if path_in_shipped_distribution(app_dir) {
        return Err(SettingsError::ShippedTree(app_dir.to_path_buf()));
    }
    if let Some(root) = extra_root
        && path_in_shipped_distribution(root)
    {
        return Err(SettingsError::ShippedTree(root.to_path_buf()));
    }
    Ok(())
}

/// Result of [`execute_underscore_mods`] (`UNDERSCOREMODS`, 47997–48002).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnderscoreModsOutcome {
    /// Combined rename report for `<game>\mods` (first root) and
    /// `<app>\new_mods` (second root).
    pub report: UnderscoreReport,
    /// `<game>\mods` (first root scanned by `UNDERSCOREMODS`).
    pub game_mods_dir: PathBuf,
    /// `<app>\new_mods` (`$GGTARGET`, second root scanned).
    pub new_mods_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` mode: `true` prefixes `_`/`__` (and `-_`/`-__`
    /// for passive mods), `false` strips the leading `_`.
    pub modtool_first: bool,
}

/// `UNDERSCOREMODS($MODE = 1)` (47997–48002) / `_UNDERSCOREMODS`
/// (48003–48064): rename the mod folders of `<game>\mods` and
/// `<app>\new_mods` so mods sort first (`_`/`__`, `-`-prefixed variants) or
/// back (strip leading `_`).
///
/// Delegates to [`crate::modmanager::underscore_mods`] (which reports
/// hidden folders, folders without `modtool.tag`, conflicts and invalid
/// targets instead of silently failing like `DirMove`). Both `app_dir` and
/// `game_dir` inside the read-only shipped distribution are refused with
/// [`SettingsError::ShippedTree`].
pub fn execute_underscore_mods(
    app_dir: &Path,
    game_dir: &Path,
    modtool_first: bool,
) -> Result<UnderscoreModsOutcome, SettingsError> {
    refuse_shipped_roots(app_dir, Some(game_dir))?;
    let paths = AppPaths::new(app_dir);
    let game_mods_dir = game_dir.join("mods");
    let new_mods_dir = paths.new_mods_dir();
    let report = underscore_mods(game_dir, &new_mods_dir, modtool_first, false)?;
    Ok(UnderscoreModsOutcome {
        report,
        game_mods_dir,
        new_mods_dir,
        modtool_first,
    })
}

/// Result of [`execute_release_unused_guids`] (`RELEASEUNUSEDGUIDS(2)`,
/// 47948–47996).
#[derive(Debug, Clone)]
pub struct ReleaseUnusedGuidsOutcome {
    /// Previously known mod-range GUIDs no longer referenced by any scanned
    /// file. The count is the `<n>` in `"<n> GUIDs released."`.
    pub released: Vec<u32>,
    /// Mod-range GUIDs newly discovered by the rescan.
    pub added: Vec<u32>,
    /// XML files parsed (`EditorFiles\_tAll\*_MOD].xml`, game mods, target
    /// mods).
    pub scanned_files: usize,
    /// Non-fatal diagnostics (unreadable XML, missing directories, ...).
    pub warnings: Vec<String>,
    /// `<app>\Temp\guids.cache` rewritten with the rebuilt used-GUID list.
    pub cache_path: PathBuf,
    /// Number of GUIDs written to `guids.cache`.
    pub cache_entries: usize,
    /// The rebuilt used-GUID registry (legacy reservations and non-mod GUIDs
    /// preserved).
    pub registry: GuidRegistry,
}

impl ReleaseUnusedGuidsOutcome {
    /// Number of GUIDs released (the `<n>` of the notice).
    pub fn released_count(&self) -> usize {
        self.released.len()
    }
}

/// Pick the Docklands texts file whose `//Text/GUID` values are preserved
/// (`$APPTEMP\Docklands\data\config\gui\texts_<lang>.xml`, 57449–57458);
/// falls back to the first `texts_*.xml` present.
fn docklands_release_texts(temp_dir: &Path, game_language: &GameLanguage) -> Option<PathBuf> {
    let dir = temp_dir
        .join("Docklands")
        .join("data")
        .join("config")
        .join("gui");
    let preferred = dir.join(game_language.text_file_name());
    if preferred.is_file() {
        return Some(preferred);
    }
    let entries = fs::read_dir(&dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    let lower = name.to_ascii_lowercase();
                    lower.starts_with("texts_") && lower.ends_with(".xml")
                })
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

/// `RELEASEUNUSEDGUIDS(2)` (47948–47996) + `RELEASEUNUSEDGUIDS_XMLGET`
/// (47921–47947): rescan the mod XML files, rebuild the used-GUID registry
/// and release the GUIDs that are no longer referenced.
///
/// Sources match the original order: (1) `EditorFiles\_tAll\*_MOD].xml`,
/// (2) `<game>\mods\<mod>\data\config\export\main\asset\assets.xml`, and
/// (3) `<app>\new_mods\<mod>\...\assets.xml` (with the `SORTER()` prefix
/// resolved by [`crate::guid::release_unused_guids`]). Each file contributes
/// `//Standard/GUID`, `//Standard/InfoDescription`, `//Skin/SkinName` and
/// `//Skin/SkinDescription` values at or above [`BASE_GUID_LOWEST`]. The
/// scan is read-only; the only write is the rebuilt used-GUID list saved
/// atomically to `<app>\Temp\guids.cache` (the port's equivalent of
/// `CACHEFILES` writing `$G_USEDGUIDS`), because the port has no process
/// global array. There is no ModOps rewrite and no `MODDELETE`: the AutoIt
/// function only updates the used-GUID list.
///
/// Deliberate deviation: the returned count is the number of GUIDs actually
/// released (`report.released.len()`), not the legacy
/// `max(0, $BEFORE - $AFTER)` arithmetic which reported 0 when new GUIDs
/// were discovered in the same rescan as released ones.
pub fn execute_release_unused_guids(
    app_dir: &Path,
    game_dir: &Path,
    modtool_first: bool,
    game_language: &GameLanguage,
) -> Result<ReleaseUnusedGuidsOutcome, SettingsError> {
    refuse_shipped_roots(app_dir, Some(game_dir))?;
    let paths = AppPaths::new(app_dir);
    let temp = paths.temp_dir();
    let cache_path = temp.join(GUID_CACHE_FILE_NAME);
    let docklands_texts = docklands_release_texts(&temp, game_language);
    // `GETUSEDGUIDSFROMCACHE` / `GETUSEDGUIDS`: reservations, Docklands text
    // GUIDs and the cached used list form the "before" registry. The legacy
    // `ADDUSEDGUID` threshold is `$G_BASEGUIDLOWEST` (1400000000).
    let used = load_used_guids(&cache_path, docklands_texts.as_deref(), BASE_GUID_LOWEST);
    let roots = ReleaseRoots {
        modtool_xml_dir: Some(paths.editor_files_all_dir()),
        game_mods_dir: Some(game_dir.join("mods")),
        target_mods_dir: Some(paths.new_mods_dir()),
        target_prefix: Some(sort_prefix(modtool_first).to_owned()),
        docklands_texts,
    };
    let report = release_unused_guids(&used.registry, &roots);
    // Persist the rebuilt list (`$G_USEDGUIDS` holds only values at or above
    // `$G_BASEGUIDLOWEST`; `< base` collision records stay registry-only).
    let mut cache = GuidCache::new();
    for guid in report.registry.guids() {
        if guid.value() >= BASE_GUID_LOWEST {
            cache.insert(guid.value());
        }
    }
    let cache_entries = cache.len();
    cache.save(&cache_path)?;
    Ok(ReleaseUnusedGuidsOutcome {
        released: report.released,
        added: report.added,
        scanned_files: report.scanned_files,
        warnings: report.warnings,
        cache_path,
        cache_entries,
        registry: report.registry,
    })
}

/// Result of [`create_temp_menu`] (`CREATETEMPMENU`, 67457–67471).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempMenuOutcome {
    /// `UPDATEBUILDMENUS()` report (working build-menu and population
    /// databases).
    pub update: UpdateBuildMenusReport,
    /// Menu loaded for the preview (`None` when `menu_id` was not supplied).
    pub menu_id: Option<String>,
    /// Loaded menu entries (icon-filtered) from the refreshed database.
    pub loaded_menu: Vec<String>,
    /// Composed 15-slot preview page when a menu id was supplied.
    pub preview: Option<MenuPreview>,
}

/// `CREATETEMPMENU()` (67457–67471): refresh the temporary/working build-menu
/// database (`UPDATEBUILDMENUS`, 74393–74476) and, when `menu_id` is given,
/// load that menu into the 15-slot preview (`UPDATEMENUPREVIEW`,
/// 67215–67414) through [`BuildMenuEditor::load_menu`].
///
/// `use_global_menu` mirrors `$G_USE_GLOBAL_MENU`: `true` scans
/// `<game>\mods`, `false` scans `<app>\new_mods`. The GUI-side painting of
/// the preview buttons and the progress / "This takes a long time" prompt are
/// not part of this pure helper. `app_dir` inside the read-only shipped
/// distribution is refused with [`SettingsError::ShippedTree`].
pub fn create_temp_menu(
    app_dir: &Path,
    game_dir: &Path,
    modtool_first: bool,
    use_global_menu: bool,
    menu_id: Option<&str>,
    icons: &IconTable,
) -> Result<TempMenuOutcome, SettingsError> {
    refuse_shipped_roots(app_dir, None)?;
    let layout =
        BuildMenuLayout::new(app_dir, game_dir.join("mods")).with_modtool_first(modtool_first);
    let options = UpdateBuildMenusOptions {
        use_global_menu,
        ..UpdateBuildMenusOptions::default()
    };
    let update = update_build_menus(&layout, &options)?;
    let (menu_id, loaded_menu, preview) = match menu_id.map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => {
            let mut editor = BuildMenuEditor::new();
            let preview = editor.load_menu(&update.menu_file, id, icons)?;
            (Some(id.to_owned()), editor.loaded_menu, Some(preview))
        }
        None => (None, Vec::new(), None),
    };
    Ok(TempMenuOutcome {
        update,
        menu_id,
        loaded_menu,
        preview,
    })
}
