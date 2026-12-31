# Where the port differs from ModTool 5.5 on purpose

The port does what the original does. These are the exceptions: mistakes of the
original that would lose work or show something wrong. Numbers are lines of
`AssetEditor.decoded.au3`.

## All editors

- "GUID is in use by" has a German text (its first translation in the original is empty).
- A text with `|` or a line break is not kept for the next start. The original writes a file that it cannot read again (75151).
- The trigger question at the start is asked once and is always visible.
- An object whose trigger has another condition (for example `ConditionIsCreativeMode`) shows "Always active". The original shows and saves the trigger of the object that was open before.
- The number of objects in the picker is the number of rows found; the original does not count the rows again after a local search.
- A failed save keeps the window open; files are replaced only after the new one is complete.
- The mod list in `custom_assets` checks every object by itself, not only the first of a file.
- Names and translations are rebuilt after a change of the language (43323).
- An effect list that contains itself no longer hangs the program.
- Cancelling the object picker of a trigger changes nothing.
- Cancelling "Load" in the history window keeps the list. The original empties it (58530).
- Tab, Enter and Esc work in the windows. In the original the browser control of the help takes these keys away from every window.
- The arrows of a number field write 1000. The original writes "1,000" (or "1.000", as Windows is set) into the field, and this text goes into the mod: morale (56069, 56638, 59529), harbour modules (69563).
- Icon editor: the arrows of "Pen size" stay between 1 and 512. In the original they go below 0, where the pen does nothing (43537).
- An object of the game is shown as it is in the game, unless the changed one is chosen. The original takes the first file of the folder (48409), which is the changed one when its name comes first in the alphabet.
- Save is disabled for names that cannot be a folder name.
- The own mod is not reported as a second user of its own GUID.

## Product, Farm, Factory, Public

- Product: right click on the warehouse grid does not draw the construction menu over it (52394).
- Farm: the tip "Create a new Farm Field" stands on "Clone" (66486 puts it on "Fertility editor").
- Product: a cloned product takes over the demand of every population with its amounts. The original writes them only for the population on screen; the others get an entry without an amount.
- Farm: a changed farm keeps its `SoundEmitter`.
- Factory: the own copy of a changed production chain keeps its steps (54461 writes them only into the mod).
- Product: the description is written to the language files; the icon path stays when there is no icon file; expedition amounts without an effect are left out.
- A trigger that is reset has its `Template` inside its `Asset`.
- Public: power plants write only the chosen output; harbour warehouses get no `PathLayers` or `TransporterCountMax`; "none" removes `SocketScopeRadiusOverlapCategory`; `modinfo.json` also goes to a mod folder that starts with `_`.
- Public: `CultureBuildingColony`, `HarborWarehouseSlot7` and the range of the oil power plant show their own values; the original shows only 50 and 100, or old ones (60368-60440).
- Product: resetting the demands keeps the menus of mods; adding a consumer that is already listed does nothing. Cancelling "add" keeps the amount of the selected population; the original shows the one of the last population and saves it for the selected one (71673).
- Farm: an object without `TerrainType` shows "Solid ground". The original shows nothing, or the terrain of the object that was open before (51353); both save `Terrain` at the first object.
- Public: an object without an influence type shows "None"; the original keeps the type of the object that was open before (60353).
- Public: numbers that are empty are left out; upgrade costs go with their own goods.

## Menus, chains, fertility and farm fields

- New menu: an object that is no menu stays on the first tile. The original clears the tile and saves an empty `BuildingList` (75315).
- Icon paths of menus and chains use `/`, as in the game files.
- Menu window: inserting on an empty tile adds at the end; dragging an empty tile does nothing.
- Menu and chain window: after "unhook" or "delete" nothing is selected, so Delete, Unhook and Export are grey; in the original they stay clickable without effect.
- Construction menu list: "before" the first entry can be added also while the object is not shown in the preview; "after" on slot 15 does not crash; a menu with exactly 14 entries is not shifted; adding a row keeps rows that contain the GUID of the menu only as a position; a submenu of a building keeps the building.
- Construction menu preview: a right click on the tile that shows the building itself keeps the chosen entry. The original then names the building as the entry to replace, so it would replace itself (52415). A right click on an empty tile names the chosen entry too, the original names none. The tile that shows the building does not carry the small symbol of the entry below it.
- Clone farm field: no `Locked` inside actions (57932); `modtool.tag` names the type; the window stays open when nothing is selected.
- Fertility: cancelling "Create mod" keeps the irrigation. The original empties `000000 [FarmFix].xml` (58044) before it asks for the name (58045); after Cancel the Enbesa page shows the irrigated goods as only ticked when the window is opened again.
- Fertility: saving stops with a message when the file of a region is missing or broken. The original reports it and saves the rest (58058).
- Construction menu preview: the menu of a loaded object is shown at once; the original shows it after the first click in the window (67527).
- Construction menu list: `ModToolMenu` in the mod keeps the fallback position of every entry. The original writes the menu button clicked last there (54576, 54586, 54607) and takes it for the position at the next import (48892).
- Farm: "Convert region" works (dead in the original, 71889).
- Public: the "?" next to the regions opens the help; in the original it has no function there (only 71906 and 72446).
- Public: the ID button offers the known IDs; in the original it has no function (the other editors handle it in 71689, 72026 and 72473).
- Factory: an empty participant changes nothing (the original adds a row without GUID); the tip of the chain buttons shows the region.

## Item and Ship

- Item: no trigger is written for objects of the game (56382).
- Item: the chances of the trade goods of the game are kept (the original sets them all to 20); values without a field in the window are kept, too.
- Item: "Old Nate" is not listed as an origin of the items he crafts; his two boxes show it. The original lists him by mistake (the list of 50059 is not emptied before 50069) and then saves an entry for a reward pool that he (117422) does not have.
- Item: a clone gets its own description number; adding a trader or target twice makes no second row; Enter without a supply does not set the residents to 0.
- Ship: the reset buttons of the five trade limits reset their own field. In the original all five write into the first one (73552 ff.).
- Ship: changes made in the text editor survive saving.
- Ship: "---" removes the projectile; `MultiSelectable` and the reroll cost write their own values; the skins of a clone get their own text numbers; the trade settings load without a message at the start.
- Ship: the cargo follows the global settings only while "Auto-adjust cargo of all ships" is ticked. The original asks the program setting (58914), so the box can be off (saved settings, 59267) and the cargo still changes and is saved.
- Ship: the working copy `assets.xml.old` is not left in the mod folder (59637).

## World Map, Docklands, Research

- Research: Auto, automatic saving and the limit of points work; Bind works in Docklands and Research.
- Triggers keep their numbers when a file is saved again.
- An import that fails keeps the work that is open.
- World Map: the right flag and set are loaded.
- World Map: saving without a route does nothing (the original says "Success.", 77405); "Show other" keeps the chosen session (77064).
- World Map: a route that is thinned keeps its first and last point; the original can lose them, so the route ends before its goal (77155).
- Docklands: Cancel in "Add new trader" keeps the chosen trader (69179); "Restore trigger" without a selection does nothing, the original copies an unrelated file into the mod (69903); a good without its trigger selects none, the original selects a wrong one that Delete then removes (69312); Good and Amount are grey while "AlwaysTrue" is chosen.
- GUID Manager: a double click on a GUID works (dead in the original, 67916).
- MOD Composer: the archive button works (dead in the original); Save appears when there is something to save.
- MOD Manager: the description of the mod chosen before does not stay, so it cannot be saved into another mod; it asks before it replaces an inactive copy, the original leaves it out without a word.
- Mod packages: asks before a file is replaced, refuses archives with unsafe paths, numbers used twice get new ones.

## Files

- The split of the game files keeps values that `AssetSplit.exe` loses: it replaces the first `<Item>` instead of the numbered one, for example the first accuracy of 62 ships.
- `CreateCache.exe` compares numbers by "contains" and so drops some; the port compares them as a whole.
- The translation window keeps its file readable. The original loses the line `<Translations>`.
- The translation window also lists the four texts with `|`; the original leaves them out.
- "Create icon library" shows nothing when it is done (52234), as the original does.

## Help

- Help pages without an English version show the German one.
- The help uses the Windows browser control. "Back" can lose the chapter.
