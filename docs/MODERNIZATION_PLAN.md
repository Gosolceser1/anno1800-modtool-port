# Modernization plan

Written 31 December 2026. The goal: a mod tool for 2027 that is fast, has none of
the original's faults, and needs nothing from the 2022 program. What the tool does
for a mod stays the same; how it does it changes.

Every step ends the same way: measured before and after, all tests green, the
difference written into `DIFFERENCES.md`, uploaded. A step that changes how a
window looks is shown to the owner first.

## What does not change

- The tool makes mods for the game's mod loader, as the original did: a mod is a
  folder of files (ModOps for `assets.xml`, text files, its own pictures,
  `modinfo.json`) that the mod loader reads when the game starts.
- The mod loader never talks to the tool. Streaming is only how the tool reads the
  game; what it writes for a mod is the same kind of files as before.
- Only the form the mod loader accepts for Anno 1800 is written (the six
  operation types of 2022 are still the valid ones; the newer short forms are for
  other games).
- Every editor, window and feature of the original stays.
- Mods made with the original tool still open and still load.

## 0. Rules for every step

- Read from the game, never copy it. Write only the mod and the user's own data.
- A cache is a shortcut that may be deleted at any time and is rebuilt on its own.
- An unchanged save of a game object changes nothing in the game.
- No outside program is started. No file of the original program is needed.
- A speed claim is a number measured on the real game folder, cold and warm.

## 1. Know where the time goes (measure)

1. Start timer in the program (done: `Temp\start-times.log`).
2. Find the slow "Loading..." screen on the owner's real screen with that log.
3. Time every step of the first-time setup and of a cache rebuild on the real game.
4. Keep the numbers in `docs/SPEED.md`; every later step adds its line.

## 2. Stream the game instead of copying it

1. Open all archives once; one merged list of files (later archive wins, deleted
   entries honoured), taken from the game's own index where possible.
2. `assets.xml` read as bytes straight from the archive; objects found on all
   processor cores; one small index (GUID, template, name, where it lies).
3. Texts read from the archive per language, only the language in use.
4. Icons: decoded from the archive on first use, kept as small ready files.
5. Installed mods applied in memory in the mod loader's order, no patched copy on disk.
6. The index is rebuilt only for what changed: game updated, a mod added or
   removed, language switched. A crash repairs only what is damaged.
7. Remove the extracted copies and the first-time setup that made them.

Proof: the object lists, search results and every editor show exactly what they
show today (existing tests plus a comparison of old and new index).

## 3. No outside programs, no files of the original

1. 7-Zip replaced by code (zip and 7z written and read by the program itself).
2. Windows user name and build paths removed from the program file.
3. The 246 BMP pictures converted to PNG; unused pictures, lists and help files
   dropped (from the file-by-file audit).
4. Object lists packed into the program; pictures in one pack file beside it.
5. Font: Bookman Old Style may not be shipped publicly. Use the installed Windows
   font by name, with a free look-alike as fallback (shown to the owner first).
6. Result: one program file plus one pack file.

## 4. Mods by today's mod loader rules

1. `modinfo.json`: three-part version, real lists, `Anno: 7` (done).
2. Load order and dependencies (`LoadAfterIds`, `ModDependencies`) where a mod
   builds on another.
3. A mod's own pictures in a folder of its own instead of the shared
   `data/modgraphics`; old mods still open.
4. Never an empty list tag by accident (the engine reads it as "remove all").
5. Decode what the game accepts for a mod's icon (PNG or DDS, which sizes).
6. Every generated mod checked by the mod loader's own checking tool.

### Only what Anno 1800 has

The port writes for Anno 1800 alone. Nothing that only the loader of Anno 117 knows is written: the short way of writing an operation, `Property=`, `MaxRepeat`, `SkipParent`, `ModValue`, and the option words in paths. `crates/modtool-modloader` keeps the two games apart (`Which`), and what the port writes is tried with it as Anno 1800. Saving refuses a mod that holds any of it (`export/anno1800.rs`, test `a_mod_with_what_only_anno_117_reads_is_not_written`).

Proved for Anno 1800 on the real game file: one operation with a list of GUIDs (`GUID="1,2,3"`) gives the same game, byte for byte, as one operation for each (`two_ways_of_writing_give_the_same_game`, the mod `_wood_shortage`: 58 operations and 13,307 bytes become 3 operations and 4,397 bytes).

The joining (`export/joined.rs`) is written and tried, but not switched on: twelve places of the port that read a mod back take `GUID="1,2"` for one number (menus of other mods, custom menus, farm fields, Docklands, shipyard, changing a GUID, sessions of the world map). They are made to read lists first; then the joining is switched on in `build_mod` and the written file checked once more after it.

## 5. No faults carried over

1. Finish the hunt for unchanged-save writers (factories are the last group).
2. Game object names written into the text files only when changed.
3. The remaining text comparisons of GUIDs in the original (four places).
4. Three windows still without a click-by-click comparison.
5. Help pages brought up to date with what the port does.

## 6. A project that explains itself

1. One guide: where is what, how to build, how to test, how to release.
2. `target` holds only what the build makes; old logs and probe files sorted out.
3. Documents of the first porting phase that no longer hold moved to an archive.
4. The test build folder always holds the last tested version with a read-me.

## Order

1 → 2 (the largest gain) → 3.1, 3.2 → 4.2–4.5 → 3.3–3.6 → 5 and 6 alongside.
