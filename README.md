<h1 align="center">Anno 1800 ModTool, rebuilt in Rust</h1>

<p align="center">
  Edit goods, farms, factories, items, ships and public buildings of <b>Anno 1800</b><br>
  in the familiar ModTool windows, and export the result as a mod.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-desktop-5b2a63" alt="Windows desktop program">
  <img src="https://img.shields.io/badge/Rust-1.88%2B-b7410e" alt="Rust 1.88 or newer">
  <img src="https://img.shields.io/badge/status-in%20testing-c79a1e" alt="Status: in testing">
</p>

<p align="center">
  <img src="docs/pictures/factory.webp" alt="The factory editor with the Teff Mill of Enbesa: costs, supplies, trigger, build menu and production chain" width="900">
</p>

<table align="center">
  <tr>
    <td align="center"><img src="docs/pictures/product.webp" alt="The product editor with Schnapps" width="430"><br><sub>Products: price, regions, warehouse lists, demand</sub></td>
    <td align="center"><img src="docs/pictures/farm.webp" alt="The farm editor with the Caoutchouc Plantation" width="430"><br><sub>Farms: fields, fertility, build menu</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/pictures/ship.webp" alt="The ship editor with the Flagship" width="430"><br><sub>Ships: cargo, attack, movement, skins</sub></td>
    <td align="center"><img src="docs/pictures/docklands.webp" alt="The Docklands editor with traders and their goods" width="430"><br><sub>Docklands: traders, goods, unlocks</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/pictures/public.webp" alt="The public buildings editor with the Sailing Shipyard" width="430"><br><sub>Public buildings: costs, menus, assembly</sub></td>
    <td align="center"><img src="docs/pictures/world-map.webp" alt="The session editor with the world map and its five sessions" width="430"><br><sub>World map: sessions and routes</sub></td>
  </tr>
</table>

<p align="center"><sub>Every picture shows this program with real game data.</sub></p>

## What it is

The original [ModTool](https://www.nexusmods.com/anno1800/mods/140) is a program for making Anno 1800 mods without writing
XML by hand. It is written in AutoIt and uses several small helper programs. This project rebuilds ModTool 5.5 as one native
Windows program in Rust.

- **The same windows.** Layout, texts and behaviour follow the original. The deliberate changes, mostly fixes for
  mistakes of the original, are [listed one by one](docs/DIFFERENCES.md).
- **Nine editors.** Product, Farm, Factory, Item, Ship, Public buildings, Docklands, Research and World Map.
- **The tools around them.** XML search, icons, translations, change history, mod manager and mod composer.
- **No AutoIt and no .NET.** The helper programs are rebuilt in Rust too.
- **Also without windows.** `modtool.exe` does much of the work from the command line.

## Where it stands

> [!NOTE]
> The port is being tested against the original, window by window. There is no download yet.

| | |
|---|---|
| Functions of the original that are needed | all 526 ported |
| Automatic tests | more than 900 |
| Comparing every click with the original | [in progress](docs/PORT_PROGRESS.md) |
| Mod format | that of ModTool 5.5; today's mod loader may expect newer forms |

## Speed

Seconds on one Windows 11 PC, with the installed game's data. Smaller is better.

| | Original | This program |
|---|---:|---:|
| Program start until an object can be edited | 28.0 | 0.7 |
| Changing the editor | 1.4 to 6.9 | 0.2 to 0.4 |
| Opening the load window | 0.34 | 0.13 |
| Searching all objects by name | 1.1 | 0.4 |
| Exporting a factory as a mod | 11.2 | 0.24 |
| Exporting a product as a mod | 11.4 | 0.11 |

The first setup takes about 15 seconds. The 22 GB of models follow in the background while the program is already in
use.

## Build it

You need Windows, [Rust](https://rustup.rs) 1.88 or newer, and the original ModTool 5.5. Its pictures and lists are not part
of this repository. Put its folder beside `crates`, so that `ModTool_5.5\ModTool\res` exists.

```powershell
cargo build --release -p modtool-gui -p modtool-cli
```

Then start the factory editor with the `assets.xml` extracted from your game:

```powershell
.\target\release\modtool-gui.exe --editor factory --assets C:\path\to\assets.xml
```

`modtool-gui.exe --help` and `modtool.exe --help` list all options.

<details>
<summary><b>How the code is organised</b></summary>
<br>

| Crate | What it does |
|---|---|
| `modtool-gui` | The program with its windows |
| `modtool-cli` | The command line |
| `modtool-features` | What the editors do, without windows |
| `modtool-mods` | Building, checking and installing mods |
| `modtool-anno` | The game's objects and how they inherit values |
| `modtool-formats` | Game archives, FileDB and DDS pictures |
| `modtool-tools` | The former helper programs |
| `modtool-gameindex` | Reads the game's file index; not used by the programs yet |
| `modtool-core` | XML, AutoIt rules and safe file writing |

Rules, folders and checks: [crates/README.md](crates/README.md).

</details>

## Credits

All credit for the idea, the design and the pictures of the interface belongs to the makers of the original ModTool:
[Nexus Mods](https://www.nexusmods.com/anno1800/mods/140) · [website](https://annomodtool.wixsite.com/main).

<p align="center"><i>Unofficial fan project. Not affiliated with or endorsed by Ubisoft; Anno is a trademark of Ubisoft.</i></p>
