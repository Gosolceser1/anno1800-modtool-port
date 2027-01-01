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
- Objects that the lists offer can be opened: electric farms, culture buildings of the New World, the heated institution of the Arctic, the building with music, the docklands and their pier. The original has these templates in its lists or its load code, but not in the table that chooses the editor (38230, 38234, with "Docklands" for "DocklandMain"), and does nothing.
- An effect list that contains itself no longer hangs the program.
- Cancelling the object picker of a trigger changes nothing.
- Cancelling "Load" in the history window keeps the list. The original empties it (58530).
- Tab, Enter and Esc work in the windows. In the original the browser control of the help takes these keys away from every window.
- The arrows of a number field write 1000. The original writes "1,000" (or "1.000", as Windows is set) into the field, and this text goes into the mod: morale (56069, 56638, 59529), harbour modules (69563).
- Icon editor: the arrows of "Pen size" stay between 1 and 512. In the original they go below 0, where the pen does nothing (43537).
- An object of the game is shown as it is in the game, unless the changed one is chosen. The original takes the first file of the folder (48409), which is the changed one when its name comes first in the alphabet.
- Save is disabled for names that cannot be a folder name.
- The own mod is not reported as a second user of its own GUID.
- ModOps are written with the six `Type` spellings of the Anno 1800 loader documentation (`add`, `addNextSibling`, `addPrevSibling`, `remove`, `replace`, `merge`). The original also wrote `Replace`, `Add`, `AddNextSibling`, `addnextsibling`, `addnextSibling` and `addprevsibling`; mods with those spellings are still read, as the loader ignores case and so do the port's readers. Text that the port passes on from a shipped file gets the same spelling on the way: the intro mod (the shipped one says `AddNextSibling`), the emergency trigger and the production chain templates; the shipped files themselves are not changed.

## Product, Farm, Factory, Public

- Public buildings: the police and the hospital of Enbesa and the electric police, fire stations and hospitals show who they send out, and get the units of their own kind when that is changed. The original knows only the older ones and takes the ranger station for the others; it also saves the ranger station's headline as its icon (60454-60474, 60958-60963).
- Docklands, German: the fourth column is headed "Verladekai". The translation file has this text for "Speed" as a third entry, which the original never reaches (it takes the first, "Geschwindigkeit", 44208).
- Ctrl+Shift+T opens the translation panel in the six editors, where its button is. The original opens it over any window, also over message boxes (38281).
- History: the legend button only shows or hides the legend. In the original it also switches "always on top", while the pin button keeps showing the old state (58485, 58490).
- History: "No" on the question "Overwrite" keeps the saved workspace. In the original only Esc keeps it, No overwrites like Yes (58511).
- GUID Manager: "… double GUIDs fixed" has an OK button; the original shows Yes and No and ignores the answer (67937).
- "Release unused GUIDs" keeps the numbers of a mod that is switched off (its folder starts with "-"), in the game's `mods` and in the output folder. The original skips such folders and gives their numbers free (47976, 47985); a new object could then get one of them and clash with the mod as soon as it is switched on again.
- Farm, Factory, Public: the influence type "Guildhouse" is written as `GuildHouse`, the spelling of the game. The original writes `Guildhouse` (66803), which the game does not know.
- Product: "Mod exists. Overwrite?" comes once, for the name given in the Create Mod window. The original asks before that window too, for a mod named like the product, and deletes that mod at once (56187, 61283) — also when the window is then cancelled or another name is chosen.
- Product: right click on the warehouse grid does not draw the construction menu over it (52394).
- Building editor: DLC12 ore mines show and can choose 1389/DLC12Ore1 and 1391/DLC12Ore2 and save the right SlotType/WorkArea; an unknown WorkArea stays as the game has it. The original list ends at 1309/Bauxite (39095-39097).
- Product: Artista (5403) shows 40/40 instead of 80/40 because the two demands for the third hacienda quarter 6086 no longer count in the supply sum, like 24792/24793; the original checks only those two (50319-50320).
- Farm: the tip "Create a new Farm Field" stands on "Clone" (66486 puts it on "Fertility editor").
- Product: demands come from the installed game. The original takes them from a file of May 2022 that it brings along (`Population\000000 [Demands].xml`): 103 of 311 demands are missing in it and 16 have old values. It writes them into the mod whenever any product is saved (56176, 56238), so a mod for another price also changes who needs the product.
- Product: only demands that were changed are written, with all their values. The original replaces the whole entry by nine values (56288) and loses the rest in 270 of 311 demands: bonus need, research value, conditions on buildings and residents.
- Product: the ID button lists the Product IDs of the installed game, so SA Gas (`ProductSAGas`) and Region Mail (`ProductDeliveredMail`) can be chosen and DLC flags are no longer listed; the original uses its 89-line cache of May 2022 [38885, 44479, 71689-71693].
- Product: the consumption of a demand stays exact until it is changed; the original saves the rounded number of its window (30 of 231 change). For Tourists 3610 stays 3610; the original rounds before it multiplies by 20 and shows 3620 (50256).
- Product: goods for the hacienda quarters do not count in the sum of a population, as meant in 50320. The game has a new name for this condition, so the original shows "25/10(!)" for Jornaleros.
- Product: a cloned product takes over the demand of every population with its amounts. The original writes them only for the population on screen; the others get an entry without an amount.
- Product: an existing copy of the old demand table is renewed at startup even when the build-menu original is missing, so Artista and new demands show and saving does not change them unseen. The original copies the population table independently of the menu [74397-74400].
- Building editor: the participant list now includes Tourist, spells Jornalero correctly in English and German, and handles both Tourist spellings of the game; an unchanged building keeps its spelling, choosing saves `Resident_Tourist_atWork`. The original has 12 rows, lacks Tourist and shows "Journalero" [39254-39258, 71813-71820].
- Farm: a changed farm keeps its `SoundEmitter`.
- Farm, Factory: when costs are changed, the materials without an amount stay (109 of 220 farms and factories of the game list them) and so do rows after the sixth; the original writes only filled rows (54107). The `ShutdownThreshold` of the workforce stays when "Convert region" puts the workforce of another region in its place.
- Farm: a harvester module follows the region like the tractor and silo (269839 Moderate, 269849 Colony01, 119027 Africa), so a farm changed to another region no longer saves a module of the old region; the original converts only tractor, silo and fertilizer [57779-57813].
- Factory: a saved factory keeps its place among the producers of its product. The original puts it behind all others (53678); as production chains take the first producer of the region (48545), saving the fishery 1010278 made later chains name its copy for build permits, 24652. Chains never name the three newer buildings for build permits (24652, 24657, 24658), like the three of 2022 that the original leaves out (48545).
- Public: the six advanced police, fire and hospital headquarters (CityInstitutionBuildingAdvanced) can be opened, found and saved; the original has no editor and no public list entry for them [38234, 47306-47338].
- Farm: the two BuildPermit farms 24657 Forester and 24658 Aquafarm can be opened and saved as farms, while 24652 Water Purifier stays a factory; the original's farm template list has no BuildPermit templates [38230-38231, 47312-47320].
- Factory: the own copy of a changed production chain keeps its steps (54461 writes them only into the mod).
- Product: the description is written to the language files; the icon path stays when there is no icon file; expedition amounts without an effect are left out.
- Product: the five airship ammunition goods of the game (846 Bombs, 847 Sea Mines, 848 Flyers, 849 Care Packages, 850 Water Drop, template `Product_Ammunition`) can be opened, found and saved; they appear in the product choices and keep their template, needed DLC, expedition text and `BombardmentAmmo`. The original has no product template for them and writes `<Template>Product</Template>` on save [38229, 47306-47338, 56004, 56053].
- A trigger that is reset has its `Template` inside its `Asset`.
- Triggers: Find triggers also searches the asset pools that the 2022 lists miss (112 general and 16 item pools, for example for item 8348, factory 5862 and ship 1654); the original finds no trigger there and sets the trigger to Always [63131-63159, 63412].
- Public: power plants write only the chosen output; harbour warehouses get no `PathLayers` or `TransporterCountMax`; "none" removes `SocketScopeRadiusOverlapCategory`; `modinfo.json` also goes to a mod folder that starts with `_`.
- Public: `CultureBuildingColony`, `HarborWarehouseSlot7` and the range of the oil power plant show their own values; the original shows only 50 and 100, or old ones (60368-60440).
- Farm: the field of the game is opened for all regions only when the farm stands in a region the field does not have, and loses its irrigation outside Africa only when it has one. The original writes both with every save of a farm (54301-54320): every field of the game became buildable in all four regions.
- Product: a product of the game stays where the game has it in its lists; a list that is added, a chosen position and every list of a new product are written. The original takes the product out of each of its lists and puts it at the end with every save, and adds every saved product to the storage list 120055 (56163), also money and the 100 other products the game keeps out of it.
- Product: resetting the demands keeps the menus of mods; adding a consumer that is already listed does nothing. Cancelling "add" keeps the amount of the selected population; the original shows the one of the last population and saves it for the selected one (71673).
- Farm: an object without `TerrainType` shows "Solid ground". The original shows nothing, or the terrain of the object that was open before (51353); both save `Terrain` at the first object.
- Public: an object without an influence type shows "None"; the original keeps the type of the object that was open before (60353).
- Public: numbers that are empty are left out; upgrade costs go with their own goods.

## Menus, chains, fertility and farm fields

- Chains: an object the tool does not support (`res\unsupported.guid`: test buildings of the game such as 668 "TreePlanter_GGJ_TEST", which says it makes wood, and 131 more) is never a maker and is never followed, whatever the lists were made from. The original leaves them out where it reads its caches and the working files [44455-44475, 44837-44848], but lets the asset of an installed mod through [44642]; the port also made its lists from the game data when there were no caches yet, and then offered those test buildings.
- New menu: an object that is no menu stays on the first tile. The original clears the tile and saves an empty `BuildingList` (75315).
- Production chains: a building lists each chain once and uses the current file from `_tAll` instead of an old-named leftover; the original appends every file found by `GETPRODCHAIN`, so 23 old leftovers list the same chain twice (47567-47586).
- Icon paths of menus and chains use `/`, as in the game files.
- Menu window: inserting on an empty tile adds at the end; dragging an empty tile does nothing.
- Menu and chain window: after "unhook" or "delete" nothing is selected, so Delete, Unhook and Export are grey; in the original they stay clickable without effect.
- Menu and chain window: without a chosen menu Delete, Unhook and Export are grey from the start. The original greys them only after the first click (75799-75823).
- Chain window: the arrows end at the tiles. In the original their tips lie one pixel over the frames of the tiles (76189).
- Construction menu list: "before" the first entry can be added also while the object is not shown in the preview; "after" on slot 15 does not crash; a menu with exactly 14 entries is not shifted; adding a row keeps rows that contain the GUID of the menu only as a position; a submenu of a building keeps the building.
- Construction menu preview: a right click on the tile that shows the building itself keeps the chosen entry. The original then names the building as the entry to replace, so it would replace itself (52415). A right click on an empty tile names the chosen entry too, the original names none. The tile that shows the building does not carry the small symbol of the entry below it.
- All choices: objects that the game does not have are not offered (64 objects, for example "Silo_Test" 269951 and six ships 420015-420033). The lists of the original also hold mods of its author, such as "oliven" 1400000026 among the raw goods; a new mod can get the same number and then stands there, too.
- Shipyards: the finished airship hangar of the Old World (636 since the game gave 635 to the New World) and the three stages of the New World hangar (692, 693, 695) are offered; "Import shipyards..." of the ship editor names both hangars (73510 knows only 635).
- Pickers: "Add" of the effect targets in the farm, factory and public editors takes several objects at once; the original adds every chosen one too (71966) but lets only one be chosen (71964, 72462, 74232). The action buff and the removed product of an item take one object; the original lets several be chosen and writes them all into the one field (72926) or drops all but the first (72976).
- Farm fields: the powered pasture of the Nandu farm (8026) and, in the New World, the grain, potato, pepper and spice fields of the hacienda farms can be chosen.
- Clone farm field: powered pastures and pools (24845, 24861) get no `ModuleIrrigation`, which their templates do not have; the original writes it into every clone (58008).
- Clone farm field: no `Locked` inside actions (57932); the window stays open when nothing is selected.
- Clone farm field, clone ship skin: `modtool.tag` of the new mod names its type and its GUIDs, as the tags of Fertility, Docklands and Research do. The original means the same but writes into the folder without the leading `_` (57941, while 57912 made the folder with `SORTER()`), so with "ModTool first" on its tag has neither.
- Fertility: the lists of the regions come from the installed game. The original starts with its files of May 2022 (58200) and replaces the whole list of a region, so that every fertility mod takes herbs and orchids (6250, 6251) from the New World and the goods of the last DLC cannot be grown.
- Fertility: herbs and orchids (6250, 6251) have boxes of their own in an eighth row, with their fields 5464 and 5815; the rows stand 21 instead of 24 pixels apart. The original does not know them (58733).
- Fertility: cancelling "Create mod" keeps the irrigation. The original empties `000000 [FarmFix].xml` (58044) before it asks for the name (58045); after Cancel the Enbesa page shows the irrigated goods as only ticked when the window is opened again.
- Fertility: saving stops with a message when the file of a region is missing or broken. The original reports it and saves the rest (58058).
- Construction menu preview: the menu of a loaded object is shown at once; the original shows it after the first click in the window (67527).
- Construction menu list: `ModToolMenu` in the mod keeps the fallback position of every entry. The original writes the menu button clicked last there (54576, 54586, 54607) and takes it for the position at the next import (48892).
- All choices and the search know the objects of today's game: 18 factories, 5 farms, 37 goods, 16 production chains, 74 items, 50 effects, 18 ships and airships, menus, reward pools and more. The original ships its lists (`EditorFiles\_*\xml.list`) with the state of October 2022 and never renews them, so that the last DLC, "New World Rising", is missing. The first start adds what the installed game has (`cache/newer_objects.txt`).
- Model picker: the models of 318 objects that the lists of 2022 miss are offered in their groups (16 factories, 7 farms, 90 other, 168 ornaments, 9 public buildings, 2 houses, 26 ships); the original's `_lModels*` lists stop at 2022 [72576-72580].
- Factory: a mine or river building whose work area is changed keeps the rest of its slot (`SlotCategoryName`, `AutoChangeVariation`, `SnapsToSlot`; 19 buildings of the game have such values). The original builds the slot anew (53557-53576).
- Factory: a third input stays when one of the first two is changed. Eight factories of the last DLC have three; the original writes only its two fields (53592-53612).
- Factory: an unchanged factory of the game keeps its production chain. The original replaces the chain with a generic one (Name "production chain", its own icon, text and tiers; 53478-53495, 54442-54473).
- Factory: an unchanged factory with several chains leaves the game's construction menus alone. The original writes a "replace" row for every chain into the game's `ConstructionCategory` lists with each save (53492, 54533-54612, 47590-47601).
- Factory: a deleted row of a game build menu is removed from the game's `ConstructionCategory` list when the factory is saved (the item's `<Building>` entry is the factory's ProductionChain GUID, or its own GUID when it has no chain; 47590-47601, 51020-51029). The original loops only over the rows still in the list and writes no remove (54533-54612, 54567-54608), so the game kept the deleted row. Only rows of the game's own baseline are removed, never those of clones or own objects, and nothing when a row was only moved.
- Factory: a factory without a production chain of its own (1010289, 117744) gets no new chain and no always-true trigger when saved unchanged; the original writes a new chain and a Trigger that unlocks it from the start (53478-53495, 54442-54473, 54791-54812). A trigger chosen in the window for a factory of the game is written (53493, 54791-54812).
- The artistas are everywhere the other residents are: a seventh row of residents in the item editor (the rows are one pixel closer together for it), the boosters for them, "Residents" of farms and factories with voice, workforce, unlock condition, menu and region, their demands and the residents of their house. The original has fixed lists of 12 or 13 kinds of residents (38142-38144, 39100-39102, 39253-39258, 62090-62106). The game has no portrait of them, so their icon is shown.
- Farm, Factory: "Boost enabled" shows what the installed game says. The original reads its own copy of the workforce menu of 2022 (66053), in which 38 of 197 buildings are missing, and adds a building that is listed already a second time with every save (53662, 54289). Unticking takes the building out of the menu; in the original it does nothing.
- Triggers of game objects always come from the installed game. The original brings the triggers of 147 objects along (`EditorFiles\_tTriggers`, 63336) and prefers them; 46 are outdated by now, and saving a public building writes them into the mod (60734).
- Ship: the choice of projectiles has the nine that are newer than the original (73566).
- Farm, Factory, Public building: the workforce comes back when one of several regions is left. The original removes it when a second region is ticked (57736), so that a building loses it if the new region is ticked before the old one is cleared. The voice of the building is that of its workforce, not always of the first residents of the region (57738), and the workforce of the artistas is known.
- Item: clearing the service distance also clears the linked power distance. The original only disables that field and saves its old number (72838).
- Farm: "Convert region" works (dead in the original, 71889).
- Farm, Factory, Product: saving changes only what was changed. The original writes every section anew with what its window shows and loses the rest: in the 188 farms and factories of the game for example 135 times the explosion damage, 21 times the ground and 13 times the second model; in products the needed DLC of a region and the expedition text.
- Farm, Factory: a building without regions shows those the game takes for it. The original shows Arctic (50912, 51350).
- Factory: "Auto-handle IsMainFactory" leaves the mark of a factory alone that already produces the good. The original marks every factory that is saved (49310), so that a good with several factories gets a second main factory.
- All buildings: the upkeep of a paused building keeps its share of the upkeep, in whole numbers. The original always writes half, in some editors as "25.5" (59886), and gives half to workforce too (53629), so that a paused building keeps half of its workers; the game does neither.
- Public building, Docklands, Research: costs behind the sixth stay. 64 objects of the game have up to eleven (harbour defences, monuments, research centres); the window has six fields, and the original deletes the rest when it saves (59838, 68893).
- Trade union: the radius also counts for the third decree. The list of effects in the original (61019) has only its old version and misses four of today's game, so that this decree keeps the old radius.
- Commuter pier: the New World gets no second list of workforce. The game has one with the artistas by now; the original adds another one without them (60994).
- Farm: the irrigation of a farm stays as the game has it until one of its two boxes or the regions are changed. The original writes it with every save, so that "Sanga" 114439 and the goat farm 114456 got the icon 125036 and the amount 4 instead of their own.
- Farm: without irrigation no empty `EnableIrrigationFertilizer` is added; a removed one is 0. The original means 0 but writes an empty value (54204).
- All objects with a 3D model: the model is the one of the object that has it as its first model. The original takes the first object that names the file anywhere, and then saves the first model of that one (47529, 54613).
- A decimal comma counts as a point ("5,5" is 5.5). The original stops at the comma and calculates with 5.
- Farm: "Cuts trees" is ticked when the asset says nothing, as in the game. The original shows it as off and saves that (51526, 54242).
- Public: the "?" next to the regions opens the help; in the original it has no function there (only 71906 and 72446).
- Public: the ID button offers the known IDs; in the original it has no function (the other editors handle it in 71689, 72026 and 72473).
- Factory: an empty participant changes nothing (the original adds a row without GUID); the tip of the chain buttons shows the region.
- "Remove rivers: New World" in the start options also knows the seven river islands of the last DLC (6070 to 6079) and their islands without a river (65400, 65403).

## Item and Ship

- Item: the type "None" and the action "SONARPING" of the game can be chosen, too (62478, 72736).
- Item: the propaganda and care-package buffs of the airship goods (FlyersBuff 1284-1289, CareBuff 1292-1299) can be chosen as the action buff of an item; the original's `_tBuffGuildhouse` and `_tBuffTownhall` lists miss them [72924-72931].
- Item, Farm, Factory, Public: the lists of the town hall can be chosen. The buff picker of an item has the kind "Townhall" (its list ships with 286 buffs), and the picker of effect targets has "Townhall" with the residences. The original leaves out every folder whose name ends in "All", without regard to case, and so also `_tBuffTownhall` and `_lEffectsTownhall` (46996); for the items its author went around that with the folder `_iItemsTownhall_`, which the original shows as "Townhall_" in English. The port leaves out only the real "All" folders and shows "Townhall" [46994-47000, 72926, 68194, 71964, 72462].
- Item: no trigger is written for objects of the game (56382).
- Item: the chances of the trade goods of the game are kept (the original sets them all to 20); values without a field in the window are kept, too.
- Item: "Old Nate" is not listed as an origin of the items he crafts; his two boxes show it. The original lists him by mistake (the list of 50059 is not emptied before 50069) and then saves an entry for a reward pool that he (117422) does not have.
- Item: a clone gets its own description number; adding a trader or target twice makes no second row; Enter without a supply does not set the residents to 0.
- Item: choosing a hacienda quarter (6086, 24792, 24793), Skyline Tower (406) or an Investor/Engineer skyscraper (601882-601891) as effect target now checks its resident kind, shows the limit of the smallest chosen house and accepts the combination; the original compares only the first house of each kind [39102, 73070-73091].
- Ship: the eight WarAirShip airships can be opened, found and saved as ships and their template values (air movement, layer, sockets) are shown; the original has no WarAirShip in its vehicle list or split merge [38233, 47327-47330].
- Ship: the projectile list comes from the installed game: 102033 shows `Large_Single_Shot_BattleCruiser`, 102267 `Modern_Gun_Small_Shot_Monitor`, 102405 `Flamethrower_Small_Shot_Py`, and the exploding projectiles 1518 `RocketProjectile` and 101955 `Big_Bertha_Shell` can be chosen instead of "---". The original builds the list from the filenames in `EditorFiles\Projectile`, which keep old names and hold no exploding projectiles [73566-73579].
- Ships, items and public buildings: saving writes only what was changed, like farms, factories and products. The original writes everything its windows show: an unchanged ship lost its skin names and influence type, an item its traits without an amount ("PerkPolyglot") and its difficulty (always "Hard", 56656), a police or fire station its units, texts and cooldown. With another template all shown values are written, because the new template has others.
- Values that an object takes from its template are shown as they are: heat range 18, storage 100 of the harbour warehouse, influence type of trade union and harbour office, rarity "Quest" and "Narrative", item type "Normal", stack 1 and price 100. The original shows 50, nothing, "None", "Common", "Specialist", 50 and 100000, and saves the last three into the item (56403): two of three items of the game would become specialists.
- Item, Ship: a text of its own for expeditions stays when the description is changed (236 items and one ship of the game have one). The original replaces it by the description each time (56659, 59550).
- Item, Ship, Product, Farm, Factory: only objects of mods get a trigger. The original compares the numbers as texts there (53493, 54074, 56041, 56381, 59429), so that every object of the game whose number begins with 15 to 99 (190667 "Taxman Tim", for example) got a trigger with each save that unlocks it for all players from the start. An item or ship of the game gets a trigger when another one is chosen for it in the window, whatever its number.
- Item: an item of the game is added only to pools and crafters that do not offer it yet. The original adds it again to every one with each save (57163-57207): in the game it is then in each pool twice, and an entry without a weight gets 50.
- Item: the goods of a harbour activity stay in the pool of the game until they are changed; the original makes a new pool each time (57069).
- An object without a description stays one in every editor; the original gives it a new text that is empty or says "Produces goods." (50883).
- Public building: a building of the game keeps the trigger of the game until another one is chosen in the window. The original writes "always" into every building it saves (60734), which unlocks buildings from the start that wait for a population (100415, for example).
- Public building: the number of transporters stays as the game has it. The original writes 1 into every building it saves (60783); the hacienda 6006 and the two research buildings 118938 and 118939 have 2.
- Public building: "Show decals offshore" shows whether the building has a ground. The original ticks the box for every building on water (60335) and so adds one when it is saved.
- Ship: a ship of the game whose shipyard list is as the game has it is not taken out of the list and put back (59173-59214); a changed list, another place in it and every new ship are written.
- Ship: the skins a ship of the game has in the game stay as they are; a skin that is added to it, and every skin of a new ship, is written. The original replaces all skins of a ship with every save, without their ID and unlocked (59685-59687), so that saving the schooner unlocked its two DLC skins 133393 and 133404.
- Ship: the reset buttons of the five trade limits reset their own field. In the original all five write into the first one (73552 ff.).
- Ship: changes made in the text editor survive saving.
- Ship: "---" removes the projectile; `MultiSelectable` and the reroll cost write their own values; the skins of a clone get their own text numbers; the trade settings load without a message at the start.
- Ship: the cargo follows the global settings only while "Auto-adjust cargo of all ships" is ticked. The original asks the program setting (58914), so the box can be off (saved settings, 59267) and the cargo still changes and is saved.
- Ship: the working copy `assets.xml.old` is not left in the mod folder (59637).

## World Map, Docklands, Research

- Research: Auto, automatic saving and the limit of points work; Bind works in Docklands and Research.
- Research: "Restore all" keeps the working files when the shipped ones are missing. The original empties the folder first and then has nothing to copy (69929).
- Research: a Godlike item now uses its own 17000090xx balancing copy with the values of its balancing asset in the game (125340 has 250/1000/2000 from 129525, not 126888's curve), and a limit edit changes only that copy, not the other nine or 126888/129525. The original forces the index-paired copy, whose shipped 1700009005 carries 126888's values (70296-70326).
- Triggers keep their numbers when a file is saved again.
- An import that fails keeps the work that is open.
- World Map: the right flag and set are loaded.
- World Map: saving without a route does nothing (the original says "Success.", 77405); "Show other" keeps the chosen session (77064).
- World Map: a route that is thinned keeps its first and last point; the original can lose them, so the route ends before its goal (77155).
- World Map: a single other session mod is asked about too. The original counts one too few (76818) and leaves both world maps active.
- World Map: a session mod gets no text files for Brazilian and Portuguese. The game ships such files but cannot show these languages (its language table has eleven entries), so the two copies the original makes are never read [77526, 77540, 77827, 77841]. Where an older mod holds such a file it is still changed together with the others.
- World Map, new session: the files of the chosen layout are taken as they lie. The original first copies them over the region's own files in its `res` folder and builds the session from those (78086-78088, 77557-77559), so it writes into its program folder with every click in the list. A layout without a map of its own gets the region's map, as it does there: the download holds the map of the Arctic layout "Drönland" under a damaged name, and it is the same file as the region's.
- Docklands, Research: the main wharf and the research institute come from the installed game. The original exports them whole from files of 2022 (69924, 69947), so that every such mod turns them back: the institute counts as a ship for attacks, its finished-phase message and the texts of its events are missing, and both lose the names of their skins.
- Docklands: Cancel in "Add new trader" keeps the chosen trader (69179); "Restore trigger" without a selection does nothing, the original copies an unrelated file into the mod (69903); a good without its trigger selects none, the original selects a wrong one that Delete then removes (69312); Good and Amount are grey while "AlwaysTrue" is chosen.
- Docklands: the pictures of the goods are there when the window opens. The original draws them before the window is shown and so finds no size for them (69066).
- GUID Manager: a double click on a GUID works (dead in the original, 67916).
- Ignore list: a mod that is unticked is used again. The original removes one entry too few (58451), so the last mod of the old list stays ignored.
- MOD Composer: the archive button works (dead in the original); Save appears when there is something to save.
- MOD Manager: the description of the mod chosen before does not stay, so it cannot be saved into another mod; it asks before it replaces an inactive copy, the original leaves it out without a word.
- Mod packages: asks before a file is replaced, refuses archives with unsafe paths, numbers used twice get new ones.
- Rarity, allocation, action, category, level, placement or path planner that the lists do not have (for example 86 items with "Quest" or "Narrative" and 52 products): the port shows the real value as a row of its own and saves it. The original adds the row but keeps the selection of the object before, and saves that over the real value; the placement of a ship is even emptied (49652-49665, 50526-50538, 59503).
- Expedition morale, price of a product and the incident values of the extras window: only numbers are written, "0,5" as 0.5. The original writes any text, and an empty `BaseMorale` for an empty field (56072, 56641, 59532).
- Demand: after every refresh the values of the selected residents are shown. The original selects the first row but shows the amount of the last one, for Tourists also without the factor 20 (50347-50366); a save then writes it to the wrong residents.

## Files

- A file is looked up by its whole number. The original looks for `<number>*` [48418, 47268, 63489], so a number that has no file was "found" in the file of a longer number beginning with the same figures: trigger 444 in the file of 4445, a region of 101001 in that of 1010017. Now such a number has no file.
- Of two files of one number the game's comes before a mod's unless mods are preferred; the original takes the first that Windows lists, which is a mod's when its name sorts first [48409]. Among equals the first in the order Windows keeps a folder in is taken, as before (names compared in capitals).
- The kind of a tool-made folder (`yard_`, `0fert_`, `trade_`, ...) is told in any case everywhere, as the original does [63595]; the list of double GUIDs looked at the case and took `_YARD_x` for an ordinary mod.
- "Scan double GUIDs", "Fix double GUIDs" and the GUID check skip folders starting with `.` or `-`, which the game does not load; the original scanned them too (68018, 67993).
- Lists of files and folders, and the first file taken from a folder, follow the order Windows keeps a folder in everywhere (names compared in capitals, 16-bit unit by unit: `131764 [TradeContractFeatureBonus].xml` before `131764 [TradeContractFeature].xml`, and a letter before `_`). The original had that order from the folder itself; the port sorts the same way on every drive.
- The search field of the load window starts 0.3 seconds after the last key, not one second (46751).
- The first start unpacks only the game data and the icons before the program opens. The models (22 GB) follow in the background; a model that is needed earlier is unpacked at once. The list of the open ones is `modgraphics\not_unpacked.txt`. As in the original, a mod's model does not replace one of the game.
- The split of the game files keeps values that `AssetSplit.exe` loses: it replaces the first `<Item>` instead of the numbered one, for example the first accuracy of 62 ships.
- `CreateCache.exe` compares numbers by "contains" and so drops some; the port compares them as a whole.
- The translation window keeps its file readable. The original loses the line `<Translations>`.
- The translation window also lists the four texts with `|`; the original leaves them out.
- "Create icon library" says "Success." when it is done; the original says nothing (52234).
- "Create icon library" also writes the icons of nine kinds of buildings that the editors open but the groups of the original leave out (38230, 38234): electrifiable farms, the two farms for build permits, the electric and the heated institutions, the cultural buildings of the New World, the Docklands main building and pier, the music pavilion.
- Started without a console, the program writes its warnings, and the reason of a crash, to `warnings.log` in its data folder, new at every start; the steps of a start with their seconds are in `Temp\start-times.log`. The original writes notes only with `g_debug=1` in its settings: 21 lines (steps of the start, failed steps of the extraction) to `debug.txt` [74495], and five notices as windows [55413]. The port has no such mode (the setting is read and written back, nothing depends on it): its notes are always written, and a mod folder that cannot be deleted is always named with the reason - "Success." is then not said, as the original does [46885-46888].

- `modinfo.json` follows the mod loader of today (3.x): `"Version": "1.0.0"` instead of `"1"` (two or three numbers are accepted), `"IncompatibleIds": []` instead of `[null]` (a list with an entry that is no mod), and `"Anno": 7` in front. The file is named `modinfo.json`, not `modinfo.Json` (68484). Original: `MAKEJSON` 68486-68536 wrote the 2022 form.
- `MAKEJSON` 68446/68459-68469 did the `ModID` as `modtool_<localized GUIDs>`; the port adds the cleaned mod name (`modtool_<name>_<guids>`) so two mods touching the same object do not collide, and `ModInfoRequest.mod_id` can override it.
- The export writes `LoadAfterIds` (and `ModDependencies` where another mod's new asset is referenced) inferred from the other enabled mods in `new_mods` (and the install target mods folder), sorted, with `"*"` when a referenced mod is late phase; the original wrote `ModDependencies` null and never wrote `LoadAfterIds` (68449, 68491). Explicit request lists are merged and kept in their order.
- Reading `modinfo.json` follows the 2026 loader/annomod rules: `Version` with two or three numeric parts, null localized entries and `KnownIssues`, JSONC comments in `modinfo.jsonc`, legacy `modinfo.Json` replaced case-insensitively, and unknown localized language keys are warnings.

- A mod writes neighbouring alike operations on different objects as one `<ModOp GUID="1,2,3">` operation; the game does them in that order (the original writes one operation for each object). Item effect lists and this joining are applied before the final `assets.xml` is checked, and the mod folder is created only when the finished text is a valid ModOps document without Anno 117-only syntax (`Property`, `MaxRepeat`, `SkipParent`, `ModValue`).

- "Show ModTool intro" (About window) is remembered. In the original the switch lives only in the variable `$G_INTRO`, which starts as 1 at every start (38487) and is never read from or written to the settings file, so the mod `ModToolLogo` came back into the game's `mods` folder at every start (43048-43049). The port keeps the choice in `AssetEditor.ini` (`intro=0`) and removes the mod at the start when it is off.
- The intro can also be switched off the mod loader's way: a folder `-ModToolLogo` in the game's `mods` is not loaded, and the start of the program leaves it alone and makes no second copy beside it (the original copies the intro again at every start, 43048-43052 with 74484-74489). Ticking "Show ModTool intro" brings the intro back; switching it off there removes every copy, also a switched-off one.

- A changed game and changed mods are noticed at the start. The original reads the game only when its copy of `assets.xml` is missing and renews its lists only after a crash, with Shift, or when a cache file is gone (`_STARTUP` 42903-43040), so after a game update it went on with the old game, and a mod installed in the game did not appear. The port keeps a note of the game's archives and of the files in `mods` (`bin\made-of.txt`: name, size, time) and at a start reads the game anew, or makes the lists anew, when the note no longer fits. The first start with this version takes the game as changed when one of its archives is newer than the copy that was read from it.

## Help

- Help pages without an English version show the German one.
- The help uses the Windows browser control. "Back" can lose the chapter.
