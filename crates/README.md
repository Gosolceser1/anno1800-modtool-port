# Rust workspace architecture

The workspace is split by responsibility: format codecs and engine contracts
know nothing about the desktop UI; the native Win32 GUI and the CLI consume the
same domain crates. The workspace (`Cargo.toml`, edition 2024, MSRV 1.88,
default member `modtool-cli`) has **9 crates**: 7 library crates, 2 binary
crates (`modtool-gui`, `modtool-cli`).

```text
+--------------------------------+          +---------------------------------+
| modtool-cli  (modtool.exe)     |          | modtool-gui  (modtool-gui.exe)  |
| doctor, inspect, extract,      |          | native Win32 GUI: 9 editors,    |
| extract-latest, filedb, dds,   |          | 63/63 forms, native tool UIs,   |
| assets, mods, features         |          | startup, form tables, native/mod.rs |
+---------------+----------------+          +----------------+----------------+
                \                                            /
                 \   direct deps (both): anno, core,        /
                  \  features, formats, mods               /
                   v                                      v
+--------------------------------------------------------------------------------------+
| modtool-features  (15 modules)   deps: anno, core, formats, mods, tools              |
+-------------------+----------------------------------+-------------------------------+
                    |                                  |
                    v                                  v
       +----------------------------+     +-------------------------------+
       | modtool-tools              |     | modtool-mods                  |
       | deps: anno, core           |     | deps: anno, core              |
       +-------------+--------------+     +---------------+---------------+
                     \                                  /
                      +----------------+---------------+
                                       |
                                       v
+----------------------+   +----------------------+   +-------------------------------+
| modtool-anno         |   | modtool-formats      |   | modtool-gameindex (library)   |
| deps: core           |   | deps: core           |   | deps: anno, core, formats     |
+----------+-----------+   +----------+-----------+   +-------------------------------+
           \                          /
            +------------+-----------+
                         |
                         v
           +--------------------------------------+
           | modtool-core  (no internal deps)     |
           +--------------------------------------+
```

Exact internal dependency edges (from each `Cargo.toml`):

| Crate | Internal dependencies |
|---|---|
| `modtool-core` | none |
| `modtool-formats` | `modtool-core` |
| `modtool-anno` | `modtool-core` |
| `modtool-mods` | `modtool-anno`, `modtool-core` |
| `modtool-tools` | `modtool-anno`, `modtool-core` |
| `modtool-gameindex` | `modtool-anno`, `modtool-core`, `modtool-formats` |
| `modtool-features` | `modtool-anno`, `modtool-core`, `modtool-formats`, `modtool-mods`, `modtool-tools` |
| `modtool-cli` | `modtool-anno`, `modtool-core`, `modtool-features`, `modtool-formats`, `modtool-mods` |
| `modtool-gui` | `modtool-anno`, `modtool-core`, `modtool-features`, `modtool-formats`, `modtool-mods` |

`modtool-gui` does not depend on `modtool-tools` directly; it links
`modtool-tools` transitively through `modtool-features`. `modtool-gameindex` is
a workspace library member but is not yet a dependency of `modtool-cli` or
`modtool-gui`.

## Crate responsibilities

| Crate | Responsibility |
|---|---|
| `modtool-core` | Shared contracts (no internal deps): SHA-256 helpers (`hash`), deterministic extraction manifest (`manifest`), portable conservative `SafeRelativePath` (`path`), tolerant/lossless Anno XML DOM (`asset_xml`: model, parse, read, edit, serialize, encoding, config, DTD, text, error submodules). |
| `modtool-formats` | Format codecs: RDA reader/extractor (`rda`: v2.2 fixture/retail-validated, v2.0 code-derived branch, plain/zlib/LCG blocks), FileDB v1/v2/v3 reader/writer (`filedb`), raw hex-XML interchange (`filedb_xml`), typed FileDB interpreter/exporter with `InternalCompression` (`filedb_interp`), pure-Rust DDS→RGBA/PNG (`dds`), retail archive-load-order winner resolver (`game`). |
| `modtool-anno` | Anno 1800 asset domain: asset catalog with `BaseAssetGUID` inheritance and editor families (`catalog`), typed asset projections/edits/validation (`typed`), per-asset ModOps splitter (`splitter`), legacy `AssetSplit.exe` parity port (`legacy_split`), `CreateCache.exe` editor-cache port (`cache`). |
| `modtool-mods` | Mod projects, ModOps model and 2026 mod-loader compatibility: lossless `<ModOps>` model/validation (`modops`), canonical GUID/registry/allocator (`guid`), `modtool.tag`/`modtool.desc` (`metadata`), `modinfo.json` generation/parsing/validation (`modinfo`: Anno 1800 `Anno: 7`, 11 language keys, 24 DLC IDs, `Development` plus deprecated `OptionalDependencies`/`out`/`bundle` aliases normalized to canonical `Development`), GUID range registry + publication policy (`guidranges`: live markdown or embedded 2026-12-29 snapshot, `creator_key`, special rows), Anno 1800 ModOps subset lint (`compat`: 117/2070-only ops/features), offline `mods check` validator (`check`), PACKMOD-compatible compiler (`compiler`), `MODCLONE` (`clone`), staged install store with collision policies/backup/rollback (`store`); private `fsutil`/`xmlspan`. |
| `modtool-tools` | Direct Rust ports of the remaining C# helper tools: `AssetFix` (`assetfix`), `BeautifyXML` (`beautify`), `WatchDog` Mod Composer/Manager backend incl. the 5.55 `SortList` recovery (`watchdog`), world-map helpers (`worldmap`), shared I/O/import helpers (`common`), XPath 1.0 subset (`xpath`), `.NET`-style indented serializer (`pretty`). No external binaries or `.NET` runtime. |
| `modtool-features` | AutoIt feature backends independent of the GUI loop — **15 modules**: `editors` (Farm/Factory models, fertility/incident/terrain helpers, region/product helpers), `editors_objects` (Item/Vehicle/Public models), `docklands`, `research`, `worldmap`, `settings` (`AssetEditor.ini`, first-run, global start options, About/help, intro), `costs`, `guid`, `history`, `export`, `triggers`, `buildmenu`, `translation`, `icons`, `modmanager`. Consumed by **both** `modtool-gui` and `modtool-cli`. The `modtool features` CLI group exposes **22 subcommands in the live tree at 2026-12-29 ~19:10** — the original 18 plus read-only `mods-anno`, `translation-refresh`, `regions-show` and `pop-max-res` just landed in `cli.rs`/`commands/features.rs`; `doctor --json` capability flags and the reference doc are updating alongside (confirm with `modtool features --help`). |
| `modtool-gameindex` | Anno 1800 engine-semantics library: streaming `maindata/file.db` (FileDB v3) index and VFS resolution incl. `.a7m\|member` paths (`filedb_index`), `templates.xml`/`properties.xml` loaders (`templates`, `properties`), effective value computation with inheritance/defaults/scenario overlays (`values`), scenario overlay merging (`scenario`), `TextOverride` localization (`text`), `AssetDatabase` (`database`), dependency-free MD5 (`checksum`). Read-only; see `crates/modtool-gameindex/README.md`. |
| `modtool-gui` | Native Win32 desktop application (`modtool-gui.exe`, `windows-sys` FFI only; no egui/custom-drawn approximation, no AutoIt/.NET/helper processes). Source-derived form specs and tables: `form`, `form_data*` (Product/Farm/Factory/Item/Vehicle/Public + generated 50-form `form_data_extra.rs`), `native/mod.rs` (Win32 controls/styles/GDI/tooltips/HMENU/layered windows), `resources`, `texts`, `translations_data`. **9 editors**: `app` + `product` (Product), `building_app` + `building` (Farm/Factory + shared Extras), `item_app`, `vehicle_app` + `vehicle`, `public_app`, `docklands_app`, `research_app`, `worldmap_app`. Startup orchestration `startup.rs` (F16 first-run, title splash, in-process RDA extraction/DDSTOPNG, `MAKEASSETS`, `CacheBuilder`, crash recovery, INI/welcome contract; `--skip-startup` skips it on interactive launches). Shared workflow helpers: `quickload`, `quicksave`, `trigger_output`, `trigger_ui`, `product_demand`, `packaging`, `catalog_query`, `picker_support`, `pickers`, `choice`, `dialogs`, `loader`, `pretty_xml`. Native tool/dialog UIs: `html_ui` (F49 help), `overlay_ui` + `gif` (overlays/desaturation/GIF), `icon_ui`, `modman_ui`, `createmod_ui`, `split_ui`, `buildmenu_ui`, `menu_ui`, `guid_ui`, `collectguids_ui`, `history_ui`, `settings_ui`, `translator_ui`, `search_ui`, `finder_ui`, `emergency_ui`, `clonefarmfield_ui`, `cropsession_ui`, `demand_ui`, `effectlist_ui`, `fertility_ui`, `ignore_ui`, `infomsg_ui`, `iteminfo_ui`, `itempreview_ui` (QuickPreview), `model_viewer` (in-process replacement for `ModelView.exe`). All 63 inventoried forms have native modules (F01–F04 are documented non-app UDF helpers). |
| `modtool-cli` | `modtool` binary: command layer over the crates above. Commands: `doctor`, `inspect`, `extract`, `extract-latest`, `filedb` (`to-xml`/`from-xml`/`interpret`/`export`), `dds` (`to-png`), `assets` (`catalog`/`split`/`query`/`show`/`validate`), `mods` (`compile`/`install`/`clone`/`check`), `features` (22 subcommands in the live tree at ~19:10, see `docs/FEATURES_CLI.md`). Source: `cli.rs` (clap surface), `main.rs`, `commands/*` handlers, `support/*` helpers. |

### `modtool-gui` tests and evidence conventions

- **Tests:** unit tests live next to the modules in `src/`; integration tests
  are in `crates/modtool-gui/tests/` (66 `*.rs` test targets covering the
  editors, native window creation, tool UIs, startup, packaging, quickload/
  quicksave, trigger output, model viewer, pickers and cross-module workflows).
  Native GUI tests create real Win32 windows and use
  `MODTOOL_OFFSCREEN_UI=1` (see Rules) so forms are parked off-screen.
- **Generated data:** `form_data_extra.rs` (and other form tables) are generated
  by `crates/modtool-gui/tools/gen_form_data*.py` — rerun the generator instead
  of editing generated files by hand.
- **Evidence:** reproducible GUI evidence uses the test/evidence flags in
  `modtool-gui.exe --help` (`--auto-close-ms`, `--exit-after-bind`,
  `--dump-report`, `--auto-save`, `--show-extras`, `--extras-tab`,
  `--skip-startup`). Reports and logs live in `crates/modtool-gui/evidence/`
  (`verification.txt`, `distribution-integrity.txt`,
  `release-native-report-*.txt`, `native-report-*.txt`,
  `tool-ui-evidence.md`, `wave6-evidence.md`, `editor-wiring-evidence.md`).
  Status/coverage docs sit beside them: `FORM_COVERAGE.md`, `PORT_MATRIX.md`,
  `PORTING_REPORT.md`, `PICKER_WIRING_PLAN.md`.

## Rules

- **Read-only inputs.** The supplied tree `ModTool_5.5/` (1,566 files, hash
  baseline `docs/MODTOOL_5.5_SHA256.csv`) and the retail Anno 1800 install are
  **read-only**. Nothing in the Rust workspace writes into either tree.
- **Evidence, not executable spec.** Recovered behavior comes from the
  extracted AutoIt/C# source under `_research/` (see `_research/README.md`).
  Original binaries/scripts are never invoked at runtime, and screenshots are
  not layout authority.
- **No AutoIt/.NET/C#/helper processes.** No `AutoIt`, `.NET`, `AssetSplit.exe`,
  `CreateCache.exe`, `AssetFix.exe`, `BeautifyXML.exe`, `WatchDog.exe`,
  `ModelView.exe`, `xmltest.exe`, `RDAExtract.exe`, `texconv.exe`, 7-Zip or
  `std::process::Command` in GUI/CLI runtime paths — the recovered tools are
  reimplemented in-process in Rust (legacy behavior is the specification only).
- **Original defects are evidence, not requirements.** Crashes, wrong targets,
  broken paths, malformed output, encoding damage, duplicate/mistargeted
  controls and similar bugs in the old AutoIt/C# code are fixed in Rust and the
  deliberate deviation is documented in the module header and the register
  `docs/MODTOOL_ORIGINAL_BUGS.md`. Genuine intended behavior and compatibility
  contracts are preserved.
- **Source-driven 1:1 GUI.** The GUI is a 1:1 port of the AutoIt forms (native
  controls/styles/coordinates/bitmaps/fonts), with polish layered on top — not
  a redesigned dashboard.
- **Safe, explicit, atomic writes; sandboxed scratch.** File writes are atomic,
  target only explicit caller-supplied paths, validate generated relative paths
  through `SafeRelativePath`, refuse unexpected overwrites by default, and never
  write into the shipped tree or game install. Tests write only to temp
  fixtures (`tempfile` sandboxes); keep agent scratch and manual evidence runs
  under `target/tmp/<task>/`, never at the workspace root.
- **Tests.** Every non-trivial behavior needs a regression test; real
  retail/game tests skip cleanly when the local sample is absent.
- **GUI tests run off-screen.** Set `$env:MODTOOL_OFFSCREEN_UI = '1'` before
  launching GUI tests: `native/mod.rs` parks Win32 forms at `-32000, -32000` with
  `SW_SHOWNOACTIVATE` so test/evidence runs do not cover the desktop or steal
  focus. It is a **test-only** switch (read once per process) and has no effect
  on production GUI launches or the CLI.

## Verification

```powershell
# GUI test runs only: park real Win32 windows off-screen (test-only)
$env:MODTOOL_OFFSCREEN_UI = '1'

# Standard gates
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Release builds and CLI smoke
cargo build --release -p modtool-cli -p modtool-gui
.\target\release\modtool.exe features --help
.\target\release\modtool.exe mods check --help
.\target\release\modtool.exe doctor --json

# Read-only distribution integrity check (expect rows=1566 missing=0 mismatches=0)
$bad = 0; $missing = 0
Import-Csv docs\MODTOOL_5.5_SHA256.csv | ForEach-Object {
  $p = Join-Path (Get-Location) $_.relative_path
  if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { $missing++; return }
  $f = Get-Item -LiteralPath $p -Force
  $h = (Get-FileHash -Algorithm SHA256 -LiteralPath $p).Hash
  if ($h.ToLower() -ne $_.sha256.ToLower() -or $f.Length -ne [int64]$_.size_bytes) { $bad++ }
}
"rows=1566 missing=$missing mismatches=$bad"
```

Focused runs are fine during development (`cargo test -p modtool-cli`,
`cargo test -p modtool-mods`, `cargo test -p modtool-gui`, etc.), but the
workspace gates above are the close-out standard.

Final verification logs and evidence live in `crates/modtool-gui/evidence/`
(notably `verification.txt`, `distribution-integrity.txt`,
`release-native-report-*.txt`, `tool-ui-evidence.md`, `wave6-evidence.md`) and
the current status summary lives in `docs/IMPLEMENTATION_STATUS.md`. CLI
reference: `docs/FEATURES_CLI.md`. Evidence files are timestamped snapshots —
check `docs/IMPLEMENTATION_STATUS.md` for the current state and pending
close-out items.
