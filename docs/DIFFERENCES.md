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
- Product: resetting the demands keeps the menus of mods; adding a consumer that is already listed does nothing.
- Public: numbers that are empty are left out; upgrade costs go with their own goods.

## Item and Ship

- Item: no trigger is written for objects of the game (56382).
- Ship: the reset buttons of the five trade limits reset their own field. In the original all five write into the first one (73552 ff.).
- Ship: changes made in the text editor survive saving.
- Ship: the working copy `assets.xml.old` is not left in the mod folder (59637).

## World Map, Docklands, Research

- Research: Auto, automatic saving and the limit of points work; Bind works in Docklands and Research.
- Triggers keep their numbers when a file is saved again.
- An import that fails keeps the work that is open.
- World Map: the right flag and set are loaded.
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
