# How the Rust code is organised

A port of the Anno 1800 ModTool 5.5 (AutoIt, with C# helper programs) to Rust
and native Windows controls. No AutoIt, .NET or helper program is needed.

## Crates

| Crate | What it does | Uses |
|---|---|---|
| `modtool-core` | Lossless Anno XML (`asset_xml`), AutoIt number and text rules (`autoit`), atomic file writes, safe paths, hashes | - |
| `modtool-formats` | Game file formats: RDA archives, FileDB, DDS pictures, load order of the archives | core |
| `modtool-anno` | The game's objects: catalog with inheritance, `AssetSplit.exe` (`legacy_split`), `CreateCache.exe` (`cache`) | core |
| `modtool-mods` | Mods as such: ModOps, `modinfo.json`, GUID ranges, compile, clone, install, checks for today's mod loader | anno, core |
| `modtool-tools` | What the program uses of the other helper programs: `BeautifyXML.exe`, `WatchDog.exe`, world map files, XPath | anno, core |
| `modtool-features` | What the editors do, without windows: export, triggers, build menu, costs, history, icons, items, ships, Docklands, research, world map, settings, translation | all above |
| `modtool-gameindex` | Reads the game's `file.db` and works out effective values; not used by the two programs yet | anno, core, formats |
| `modtool-gui` | The program `modtool-gui.exe` | all but gameindex |
| `modtool-cli` | The command line `modtool.exe` (`modtool --help`) | all but gameindex, tools |

## `modtool-gui`

| Folder in `src` | Contents |
|---|---|
| `ui` | Windows, controls and drawing, without anything about Anno (`ui/native` holds the Win32 calls) |
| `tables` | The controls of every window, as the AutoIt source creates them; corrected by hand after comparing with the original |
| `program` | Start and end of the program, settings, folders, title pictures, translations of the interface |
| `data` | The loaded objects and their texts, free numbers, the files of a mod |
| `editors` | The nine editors - Product, Farm and Factory (`building`), Item, Ship (`vehicle`), Public, Docklands, Research, World Map - and what they share |
| `windows` | Tool windows and dialogs that open from an editor |

Numbers in comments, such as `SAVEPRODUCT (72056)`, are lines of the decoded
AutoIt source.

## Rules

- **The original decides.** Windows, texts and saved files are those of
  ModTool 5.5. Look it up in the AutoIt source before changing anything.
- **Deliberate differences** (errors of the original that are not repeated)
  are listed in `docs/DIFFERENCES.md`. Add new ones there.
- **Read only:** the supplied `ModTool_5.5/` and the installed game. The user's
  mod folder is written only by the actions that install or change mods.
- **Files are written atomically** (`modtool_core::files::atomic_write`).
- **One place for each task.** Before writing a helper look in `ui`, `data` and
  `modtool-features`; for example `object_files` finds the file of an object by
  its number.
- **Files stay below about 1,000 lines;** larger ones become a folder by topic.
- **Tests** use temporary folders and never the real program folder. Tests that
  need the installed game are skipped without it.
- **Window tests stay out of sight:** `MODTOOL_OFFSCREEN_UI=1` puts the windows
  outside the screen.

## Checks

```powershell
$env:MODTOOL_OFFSCREEN_UI = '1'
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p modtool-cli -p modtool-gui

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
