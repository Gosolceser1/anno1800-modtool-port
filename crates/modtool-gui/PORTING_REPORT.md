# ModTool 5.5 — native Win32 GUI port (task-19)

This crate is a **100% Rust** native Win32 port of the original AutoIt GUI and
Product editor. The rejected egui/eframe/rfd prototype was deleted and its
dependencies removed; the application now creates real Win32 controls through
`windows-sys` FFI (user32/gdi32/comctl32/comdlg32/shell32) and runs entirely on
the new Rust engine (`modtool-core` tolerant XML DOM, `modtool-anno` catalog /
splitter, `quick-xml`, pure-Rust `image` decoding). No AutoIt/.NET/C# runtime,
old binaries, helper processes, webview or custom-drawn widget layer is used.

Default language is **English** (AutoIt source strings); the original German
translation table (`local/trans_ger.xml`) is opt-in via `--lang de`, the
language flag button, or `F7`.

Evidence collected for this round is in [`evidence/`](evidence).

---

## 1. Scope delivered this round

| Surface | Status |
|---|---|
| Window shell + Product editor (`CREATEPRODUCTGUI`, 228 inventory instances) | **Ported natively** (209 child-control specs; 2 context menus; 17 menu items) |
| Product load/edit/bind (`LOADPRODUCTXML_INTERNAL`, `SAVEPRODUCT` field mapping) | **Ported** on the new Rust engine, incl. game `TEXTFORID` texts |
| QuickLoad import/chooser dialog (`QUICKLOAD` 780×640) | **Ported natively** (43 controls) |
| GETUSERVALUE input prompt (`GETUSERVALUE`, Clone) | **Ported natively** (300×110, source geometry) |
| Clone, Import, warehouse add/import/delete/clear, expedition picker, trigger population/object pickers, bind, Find-trigger cache read | **Ported** |
| Export (`SAVEPRODUCT` XML/asset part) | **Partial** — writes `<ModOps>` XML via native Save-As; mod folder/language/trigger/warehouse-list generation not ported |
| Help (`INFOBOX`) | Opens the original `html/Ger/modtool.htm#…` in the default browser; embedded IE replaced (original has no English help files) |
| Farm / Factory / Item / Ship / Public / Docklands / Research editors | **Not ported** (native notice on click/F2–F6) |
| Tools menu, history/finder, XML search, translation editor, configuration/about, demand-population editor, producer/consumer lists, icon chooser, mod library/model viewer | **Not ported** (menu items exist; actions show an honest native notice) — object-ID/storage choosers were ported later via QUICKCHOICE (see "Lead additions") |

Product is the first complete native form. The runtime is generic
(`NativeForm::create(window, specs, menus, resources, lang, options)`): the
QuickLoad dialog and GETUSERVALUE prompt already reuse it, so the remaining
forms can be added by generating their specs (`_research/ui-forms/forms_expanded.json`)
and wiring their event cases without changing the widget layer.

---

## 2. Native control inventory (Product form)

Authoritative inventory: `_research/ui-forms/product_form.json` — 228 instances.

| Inventory kind | Count | Native class | Notes |
|---|---|---|---|
| Label | 31 | `STATIC` | forced `SS_NOTIFY\\|SS_LEFT` |
| Pic | 46 | `STATIC` | `SS_NOTIFY\\|SS_BITMAP\\|SS_CENTERIMAGE`; `$GUI_WS_EX_PARENTDRAG` markers on shell chrome |
| Button | 75 | `BUTTON` | forced `WS_TABSTOP`; BS_BITMAP for icons; classic theme + `WM_CTLCOLORBTN` for colours |
| Checkbox | 12 | `BUTTON` | `BS_AUTOCHECKBOX\\|WS_TABSTOP` |
| Radio | 4 | `BUTTON` | `BS_AUTORADIOBUTTON\\|WS_TABSTOP`; `HANDLETRIGGERRADIO` |
| Input | 35 | `EDIT` | `WS_TABSTOP`, default ex-style `WS_EX_CLIENTEDGE`, `ES_MULTILINE` reset |
| Edit | 1 | `EDIT` | `$ES_AUTOVSCROLL` + forced `ES_MULTILINE\\|WS_TABSTOP`, `WS_EX_CLIENTEDGE` |
| Combo | 2 | `COMBOBOX` | `CBS_DROPDOWNLIST\\|CBS_AUTOHSCROLL`, `WS_EX_CLIENTEDGE` |
| ListView | 2 | `SysListView32` | `LVS_REPORT` forced, `LVS_EX_FULLROWSELECT` + `WS_EX_CLIENTEDGE`, original column titles |
| Updown | 1 | `msctls_updown32` | `UDS_ALIGNLEFT\\|UDS_SETBUDDYINT`, buddy `$IEXPBASEMORALE` |
| ContextMenu | 2 | `HMENU` | `$MHISTORYCONTEXT` (2 items) and `$MTOOLSCONTEXT` (15 items incl. 4 separators) |
| MenuItem | 17 | native menu items | `$M_DEFBUILDMENU` correctly absent (`@Compiled`) |

Runtime: **208 active child windows** (209 inventory windows minus the inactive
`$IGUID` branch) + 2 `SysHeader32` children auto-created by the ListViews = 210
child HWNDs, plus 2 native `tooltips_class32` helper windows (AutoIt's
`GUICtrlSetTip` also creates hidden tooltip windows that are not part of the
form inventory).
- Default `$G_MANUAL_GUID = 0` (source 38399): `$IGUID` is a **Button**
  (`I0169`, style `$SS_CENTER`); with `--manual-guid` an **Input** (`I0168`)
  is created instead. Verified by `native_window.rs` and `evidence/native-report-manual-guid.txt`.
- Product form `CREATEPRODUCTGUI`: 228/228 inventory instances accounted for:
  209 child specs (all fields compared in `tests/parity.rs`), 2 menus, 17 items.
- Creation order follows the source call order (CREATEBACKGROUND → LBTOP/LBAPPTITLE
  → CREATETRIGGERGUI → FARMCREATEWAREHOUSE → CREATEDEFBUTTONS → CREATEEXPEDITIONGUI
  → CREATESTANDARDOBJECTGUI → PRODPOPCREATE → remaining direct controls), which
  reproduces the original z-order (e.g. sidebar art covers `$BTDONATE`) and tab order.
- Window: `WS_POPUP` + `WS_EX_LAYERED`, 1600×692, `SetLayeredWindowAttributes(0x00FF00FF,
  0, LWA_COLORKEY)` (57697, 16711935), `GUISetBkColor(14340007)` / `#DACFA7`.
  Frameless; the five frame pictures and `top_clear` carry the parent-drag
  subclass; `$BTMINIMIZE` calls `ShowWindow(SW_MINIMIZE)`; `$DEFCANCEL`/WM_CLOSE
  closes. Native title-style drag works via the source drag rectangles.
- Fonts: bundled `res/BOOKOS.TTF` loaded with `AddFontResourceExW(FR_PRIVATE|FR_NOT_ENUM)`;
  GDI `CreateFontW` with AutoIt's `GUISetFont(10, normal, 0, "Bookman Old Style")`
  after `CREATEBACKGROUND`; `GUICtrlSetFont` overrides exactly as recorded
  (20/800 title, 12/800 headings, 12/200 app-title, 11/800 GUID, 10/800 names,
  9/400 trigger/expedition/pop text, etc.). `CREATEBACKGROUND` controls keep
  AutoIt's pre-`GUISetFont` default (8.5 pt MS Shell Dlg; only the author label
  has explicit visible text, set to Bookman 12/400).
- Colours: `GUICtrlSetColor` / `GUICtrlSetBkColor` final values from the
  inventory, applied through `WM_CTLCOLORSTATIC/BTN/EDIT/LISTBOX` (AutoIt's
  mechanisms; buttons use classic painting as AutoIt documents), ListView
  `LVM_SETBKCOLOR`/`LVM_SETTEXTBKCOLOR`, and `GUICtrlSetDefBkColor(14340007)`
  for controls created after line 57631 (beige inputs/storage/produced/consumed
  buttons; shown in `app.rs` report `ctrl checked`/text and specs).
- Images: every `GUICtrlSetImage`/Pic loaded from `res/` as a real HBITMAP
  (`SS_BITMAP`/`BS_BITMAP`), case-insensitive resource lookup
  (`p_oldworld.bmp`→`p_Oldworld.bmp`, `bt_up2`→`bt_UP2`), dynamic language flag
  `bt_glang_eng/ger.bmp`.
- Tooltips: native `TOOLTIPS_CLASSW` with the inventory's final English/German
  tooltip for every control (verified for all 99 controls that have tips).
- Text: English = source `GUI_TRANSLATE`/`GT` argument; German = original
  `trans_ger.xml` value; `tests/parity.rs` compares every one of the 209 spec
  texts and all tooltips with the inventory.

> Note on `$BTDONATE`: the original creates it in `CREATEBACKGROUND` and then
> `CREATEDEFBUTTONS` paints `purplepatch.bmp`/`modtool.jpg` over it. Z-order is
> preserved 1:1 (so the donate image is covered exactly as in the original);
> the button still exists and its handler shows an honest "not ported" notice.

---

## 3. AutoIt source units implemented (line ranges refer to `AssetEditor.decoded.au3`)

**Form builders**
- `CREATEWINDOW` 67711–67732 (QuickLoad chrome), `CREATEFRAME` 67733–67739 (prompt chrome)
- `CREATEBACKGROUND` 67740–67783, `CREATEDEFBUTTONS` 65812–65909 and wrappers `_GUICTRLCREATEBUTTONTIP`/`_GUICTRLCREATELABELTIP`/`_GUICTRLCREATECHECKBOXTIP` 65910–65928
- `CREATEPRODUCTGUI` 57604–57721
- `CREATESTANDARDOBJECTGUI` 66572–66623, `FARMCREATEWAREHOUSE` 66351–66388, `CREATETRIGGERGUI` 66624–66746, `CREATEEXPDITIONGUI` 59690–59792, `PRODPOPCREATE` 62981–63105
- `SETPRODUCTTIPS` 57515–57523, `SETSTANDARDTIPS` 57473–57494, `SETTRIGGERTIPS` 57495–57500, `SETEXPEDITIONTIPS` 57501–57508, `SETREGIONTIPS` 57509–57514 (final tooltip/tip targets folded into the generated spec; `$IGUID_LBL` unassociated tip at 57475 intentionally not created)

**Product editor behaviour (`PRODUCT_EDITOR` 71460–71764)**
- Initialisation 71466–71510: categories `$LPRODCATEGORIES` (39243), civ levels `$LCIVLEVELS` (39244), defaults `"New product"` / `"A new product. Unknown features."`, `HANDLETRIGGERRADIO($CTRIGGERTRUE)`, warehouse category tips/images (71482–71495), language flag image, column width 320 (57720).
- Event cases ported: `$BTFINDPRODUCER`/`$BTFINDCONSUMER` (honest notice), `$BTGETFRESHGUID` (GETUSERVALUE + `GETFREEGUID`/`UPDATEGUIDLABEL`), `$BTOBJID` (notice), `$ISTORAGELEVEL` (notice), `$BTDONATE` (notice), `$BTMINIMIZE`, `$BTHELP`, `$BTTRANS` (notice), `$BTSWITCHLANG` (real language rebuild), `$BTRELOAD` (reload from DOM), `$BTIMPORTPRODUCTLIST`, `$BTADDPRODUCTLIST`, `$BTREMOVEPRODUCTLIST`, `$BTCLEARPRODUCTLIST`, warehouse category buttons (`QREFRESHLIST`), `$DEFEXPORT` (partial, see below), `$BTICON` (notice; icon fallback), `$DEFCANCEL` exit; `CHECKTRIGGERRADIO` population/object pickers, bind, Find trigger; expedition pickers; `CHECKKEYBOARD` F1–F10/Ctrl+O/Ctrl+S; `CHECKDEFBUTTONS` shell/minimize/exit; tools context menu (`SHOWMENU`/`TrackPopupMenu`).
- Data binding: `LOADPRODUCTXML_INTERNAL` 50429–50552, `XMLREADEXPEDITION` 61446–61480, `GETREGIONSTRING` 48226–48253, `UPDATEGUIDLABEL` 50552–50558, `GETFREEGUID` 57401–57410, `UPDATEGUIDLABEL` yellow clone background.
- Warehouse lists: `GETUSAGELISTS`/`UPDATEPRODUCTUSAGELIST` (47483–47530, 50560–50578) via `ProductList` assets in the catalog (falls back to `EditorFiles/_lProductlists`), `QREFRESHLIST` (46973–47171) for category buttons.
- Triggers: `FINDTRIGGERS` 63313–63482 **trigger-cache path** (`EditorFiles/_tTriggers/<GUID>.xml`, 12-line format), `HANDLETRIGGERRADIO` 57322–57390, `CHECKTRIGGERRADIO` 52188–52330 (population/object picker cases), `$BTTRIGGERBIND` image toggle.
- QuickLoad: `QUICKLOAD` 46485–46962, `ENDQUICKLOAD` 46963–46972, `QREFRESHLIST` 46973–47171, `QLGETFILEFILTER` 45828–45846; `IMPORTOBJECT` 49386–49392 (`QUICKLOAD("", "*", 2, 0)` → `LOADOBJECT` → `LOADPRODUCTXML_INTERNAL`); `SETEXPEDITION` 49320–49332; `$BTIMPORTPRODUCTLIST` `QUICKLOAD("Load asset", "#_pProducts", 1, 0)`; `$BTADDPRODUCTLIST` `QUICKLOAD("Choose", "_lListModerate;_lListColony01;_lListArctic;_lListAfrica", -1, 1)`.
- `GETUSERVALUE` 70586–70655 (Clone name prompt: 300×110, source geometry, Enter=OK, Escape=Cancel, empty input stays open).
- `IMPORTOBJECT`/`LOADOBJECT` 49386–49400: Product assets (declared/effective `Product`) load into this editor; selection of any other family shows an honest "editor not ported" notice.
- `INFOBOX` 68268–68274: original HTML help opened in the default browser via `ShellExecuteW` (`html/Ger/modtool.htm#producteditor|#trigger|#demands`), because the recovered distribution ships only German help.
- Export `SAVEPRODUCT` 55985–56238: **XML part** implemented — fields written into the working DOM (56985–56176 mapping), asset serialized with `modtool_anno::splitter::serialize_asset_xml`, wrapped in
  `<?xml version="1.0"?>` + `<!-- Author: Pogobuckel -->` + `<ModOps>` with
  `Type="Replace" Path="/"` for original GUIDs or `Type="addNextSibling"` anchor `114341` for mod-range GUIDs (matching 56012–56016), saved through the native `GetSaveFileNameW` dialog.

---

## 4. Verified behaviour (release binary unless noted)

Evidence files:
- `evidence/native-report.txt` — full native control dump (class, style, rect, text, GDI font, visibility) + bound model (96,102 assets).
- `evidence/uia-controls.tsv` — 203 descendants read through Windows UI Automation (`UIAutomationClient`).
- `evidence/interaction-log.txt` + `evidence/interaction-report.txt` — scripted real Win32 interaction (WM_GETTEXT/BM_CLICK/EM_REPLACESEL/ListView selection — not screenshots).
- `evidence/native-report-de.txt`, `evidence/native-report-manual-guid.txt` — German opt-in and `$G_MANUAL_GUID=1` branch.

Measured outcomes (release):
- Retail `target/retail-current/data33/.../assets.xml`: **96,102 assets**, 10,104,534 DOM nodes, load 1.64 s (release; debug ≈17 s), 58,682 game texts.
- Bound cotton `1010253`: name **Cotton** (TEXTFORID, not raw `cotton`), description "Notoriously hard work to pick.", template Product, price 5, category 11702 / "Resource", civ 1, storage Building, regions `[Colony01, Africa]`, production `[Colony01]`, expedition Medicine=10, warehouse rows 6, trigger mode Always.
- `--lang de`: `$LBTOP` "Produkte", sidebar "Produkte/Farmen/Fabriken/Öffentlich", XML-Suche, Beenden, "Alte Welt"/"Neue Welt", population button "Einwohner und Bedürfnisse"; Bookman fonts unchanged.
- `--manual-guid`: `$IGUID` is an `Edit` (id 1148) containing `1010253`; `$IGUID_D` contains description GUID `11787`.
- Scripted interaction:
  - Import button → QuickLoad window 780×640, **43 native children**, 6 category buttons, 4-column ListView, 10 rows for category Construction, count "10 Objects", texts for all tag buttons ("Basics, Construction, Luxury, MODs (Products), Other, Process, Raw, Workforce").
  - OK on "Construction" loaded product **1010223 "Advanced Weapons"** (price 12055, category "Processing Good", expedition etc.).
  - Second Import → local search "Advanced" → 1 row / "1 Objects"; Cancel left editor unchanged.
  - Edits via real controls: price 5→**77**, category → Processing Good (11703), region Moderate toggled, railroad toggled, model reflected in report (`price 77`, `category_guid 11703`, `rail=true`).
  - Clone: prompt appears (300×110), name "Cloned Cotton", OK → new GUID **1400000000**, `$IGUID` updated and yellow.
  - Warehouse Add: QuickLoad list chooser (20 rows across 4 region lists) → Add → `$LPRODUCTLISTS` 6→7 rows; model rows synced from the `LVS_SORTASCENDING` ListView.
- Native form tests: 210 child HWNDs (208 controls + 2 headers), class counts (Static 77, Button 91, Edit 35, ComboBox 2, SysListView32 2, SysHeader32 2, msctls_updown32 1); window client 1600×692, `WS_EX_LAYERED`; Bookman Old Style resolved by GDI (10 pt → −13 px, 20 pt → −27 px); ListView / combo / checkbox / menu item counts; `$CMODERATE` hidden/checked state; `$BTSHOWMYITEMS` and `$CLOGSTREET` hidden.

Test suite (`cargo test -p modtool-gui`):
- 11 lib unit tests (reused non-visual loader/pretty_xml helpers)
- 3 `native_window` tests (real HWNDs, default/manual-GUID branches, German)
- 6 `parity` tests (all 209 specs vs inventory, window, menus, styles, translation)
- 7 `product_model` tests (synthetic DOM/texts/cache + live retail cotton, DOM write, trigger cache)
- 3 `quickload` tests (folder expansion/tags, local search, mode 1 add, expedition picker, OK/Cancel/Enter/Esc/double-click, TOPMENU=1 Import)
Total **30 passed, 0 failed**. `cargo clippy -p modtool-gui --all-targets -- -D warnings` clean; `cargo fmt -p modtool-gui` clean; release + debug builds succeed.

### UI Automation / accessibility evidence and caveat
- `evidence/uia-controls.tsv` was produced with `System.Windows.Automation` (`UIAutomationClient`) against the release app: window `ModTool` (class `ModToolNativeGui`, pid), **203 descendants**, each with native `AutomationId` (= Win32 control id), `Name` (window text), `ClassName`, enabled state and screen rectangle. E.g. id 1015 `Product Editor`, 1149 `1010253`, 1151 `Cotton`, 1144 description, 1185 `5`, 1183 `Resource`, 1050 `SysListView32`; window 2400×1038 physical = 1600×692 logical at the desktop's 150% scaling (process is DPI-unaware like AutoIt's default; UIA reports physical pixels).
- **Environment limitation:** on this machine the UIA→MSAA bridge reports `ControlType.Pane` for *every* Win32 child, including a stock WinForms Button/Edit/CheckBox control (`uia-winforms.ps1` probe). That is not caused by the port. Control semantics therefore are evidenced both by UIA names/ids/rects and by the real Win32 class/style dump (`evidence/native-report.txt`). No layout judgement was made from screenshots.

---

## 5. Fixed original defects / deliberate deviations (per user rule)

1. **No orphan `$IGUID_LBL` tooltip**: the unassociated `GUICtrlSetTip` at 57475 is not turned into an invented control; the real GUID label (`$LBLDATATITLE`, 66598) carries its intended tooltip.
2. **Mismatched resource filename case** (`p_oldworld.bmp` vs `p_Oldworld.bmp`, `bt_up2` vs `bt_UP2`): resolved case-insensitively to the actual original bitmaps.
3. **GETUSERVALUE OK/Cancel buttons**: original uses `BS_BITMAP` on text-only buttons (`_GUICTRLCREATEBUTTONTIP("OK", …, BitOR($BS_BITMAP, $BS_DEFPUSHBUTTON))`), which hides the caption under classic button painting. The native prompt drops `BS_BITMAP` so the real OK/Cancel labels render (source geometry/text unchanged).
4. **`$CLOGSTREET` hidden control**: created and kept hidden like the original; its tooltip/state is wired, not omitted.
5. **QuickLoad initial count text**: original `"0" & GUI_TRANSLATE("Items")` yields "0Items"; the port immediately refreshes to the real `"N Objects"` count (as QREFRESHLIST does) and never shows the malformed initial string.
6. **Clone/prompt default/label translation**: `GT("New object:")` is honoured for German; the prompt uses the real 300×110 `GETUSERVALUE` layout instead of a message box.
7. **Name/description fidelity**: the previous egui prototype displayed the raw `<Name>` ("cotton"); this port uses `TEXTFORID` ("Cotton") and the game text cache for descriptions, matching `LOADPRODUCTXML_INTERNAL`. Description edits are written back to the Text asset when present.
8. **Warehouse ListView sorting**: `LVS_SORTASCENDING` reorders rows; the port rebuilds the model rows from the live ListView after add/delete/clear so Pos/row mapping cannot desynchronise (the original's index-based assumptions are unsafe there).
9. **Updown overlap**: original `UDS_ALIGNLEFT` shrinks the edit when the buddy is attached; the native control reproduces this (input reports 34 px + 16 px spin = source 50 px). Not a defect; documented.
10. **`$BTDONATE`** is covered by sidebar art in the original z-order; the port preserves that order rather than "fixing" the layout.
11. **Dependency/lock consequence**: removing eframe/egui/rfd from `crates/modtool-gui/Cargo.toml` made Cargo prune those entries from `Cargo.lock`; the lockfile change is generated by Cargo, no hand edits. No references to eframe/egui/rfd remain in the crate.
12. **DPI**: no DPI-awareness call is made (AutoIt 3.3.14 default is DPI-unaware); the design stays exactly 1600×692 logical pixels. If the original executable is run DPI-aware on a scaled monitor, physical pixel size can differ by the scale factor.

---

## 6. Not ported (explicit, not simulated)

**Forms / windows (of the 63 AutoIt forms, 2 + 1 input prompt are native here):**
- Farm editor (`CREATEFARMGUI` 62891+), Factory (`CREATEFACTORYGUI` 62788+), Item (`CREATEITEMGUI` 61809+), Ship (`CREATEVEHICLEGUI` 61510+), Public (`CREATEPUBLICGUI` 61083+), Docklands (`CREATEDOCKLANDSGUI` 68911+), Research (`CREATERESEARCHGUI` 69989+), and every secondary dialog/tool — Farm/Factory/Item/Ship/Public controls are not shown; sidebar/F2–F6 clicks show an honest notice.
- Mod library/manager/composer/join (`CREATEMODMANGUI`, `CREATEJOINGUI`), MOD Creator dialog (`CREATEMOD`/`CREATEMODGUI`), Asset splitter (`CREATESPLITASSETSGUI`), GUID manager (`CREATEGUIDMGR`), icon chooser/library (`CREATEICONCHOOSERGUI`, `GENICONLIB`), emergency trigger (`CREATEEMERGENCYGUI`), global fertility (`CREATEFERTILITYGUI`), start options (`CREATEGLOBALGUI`), session editor (`WORLDMAPPER`), ignore-mods (`CREATEIGNOREGUI`), configuration/about (`CREATEABOUTGUI`), translation editor (`GUITRANSLATOR`), XML search (`FILTERXML`), global finder/history (`GLOBALFINDER`, `CREATEHISTORYGUI`), model viewer (`MODELVIEWER` — external ModelView.exe deliberately not used), effect list/tier/cost dialogs, etc.

**Product-editor actions deliberately not faked (buttons/menu items exist; show "not ported yet"):**
- Population demand editor: `PRODPOPCREATE` controls are created 1:1, but `REFRESHDEMAND`, `REFRESHDEMANDVALUES`, `ADDCONSUMER`/`DELCONSUMER`/`RESETPOPULATION`, `SAVEDEMANDDATA`, `SAVEDEMANDVALUES`, ramp +/- buttons/delay preview (`CHECKDEMANDPREVIEW`, `CREATEDEMANDPREVIEW`, `DEFPOPULATION`).
- Producer/consumer lists (`SHOWPRODUCER`/`SHOWCOSUMENTS`), icon chooser (`GETITEMIMAGE`), `SHOWRELATEDITEMS`.
  - *(Updated 2026-12-29: object-ID chooser `$BTOBJID` and storage-type chooser `$ISTORAGELEVEL` are now ported through the native `QUICKCHOICE` dialog — see "Lead additions" below; the round-1 statements above/§1 describe the original round-1 state.)*
- Warehouse icon grid (`UPDATEWAREHOUSE`/`CHECKWAREHOUSE`): grid buttons and marker pics are created at exact coordinates; per-asset icon caches (`EditorFiles/_tAll` etc.) are not in the recovered data, so clicking a grid cell does not write a Pos value.
- Import trigger (`IMPORTTRIGGERS`), full `FINDTRIGGERS` discovery scan when `EditorFiles/_tTriggers/<GUID>.xml` is missing (Trigger/ProductionChain scan), trigger save/output (`SAVETRIGGERS`, `OUTPUTTRIGGERS`, `MODCREATETRIGGER`), and trigger XML generation on export.
- Save/quick-state (`DEFSAVE`/`DEFLOAD`, `products.quick`), screenshot/empty-GUI transitions, icon image-list thread (`_CREATEIMAGELIST`/WatchDog), `$PRODPOP_BTADDCONSUMER` etc.
- Export beyond the XML part: `CREATEMOD` mod-folder creation, `modtool.tag`/`modtool.desc`, `SAVELANGUAGES`/`TEXTFORID` new description text assets, warehouse-list `add/remove/addprevsibling` ModOps (SAVEPRODUCT 56130–56190), `SAVEMODTOOLDATA`, `PICKUPMODS`, `AUTOINSTALL`, `ANNOUNCESUCCESS`. New descriptions without an existing Text asset remain editor-only (reported in the export dialog).
- QUICKLOAD approximations (documented): Global Search scans Product-family assets in the new catalog instead of `FINDASSET` over all valid assets; `MODCHECKCOMPATIBILITY` is a Product-family test; MOD deletion/library add, model-viewer toggle, XML-based finder, and tag icons are not implemented; MODs folder caches absent in recovered data. `$G_PREFER_MODS`/last-selection globals persist only per dialog, not across sessions.
- `BTRELOAD`: re-reads the current asset from the working DOM (unsaved model edits discarded); the original's screenshot transition + quick files is not ported. After Export the working DOM is updated, so reload reflects exported edits.
- Language switch: rebuilds the form and re-syncs the model (instead of DEFSAVE/screenshot/delete/recreate); the German game text file (`texts_german.xml`) is used when available; original help has no English HTML, so Help always opens the German page.
- `CHECKKEYBOARD`: F1–F10/Ctrl+O/Ctrl+S implemented; other hotkeys (`Ctrl+Shift+T`, `Ctrl+F`, etc.) not ported.
- F1–F6 editor switching beyond Product: F1 is a no-op (already active); F2–F6 show notices.
- `GUICTRLPUREPNG` icon previews in QuickLoad fall back to `back_button48.bmp`; product icon falls back to `back_factory.bmp` (icons are not shipped in `modgraphics`).
- All 63 forms / 3,469 AutoIt functions / 605 live custom functions of the wider port matrix remain the coverage target; this round delivers Product + QuickLoad + GETUSERVALUE and the generic native runtime, not the whole application.

---

## 7. Architecture / files

| File | Role |
|---|---|
| `src/native.rs` | Generic native Win32 form runtime (window class, layered popup, control creation, GDI fonts/bitmaps/colours, tooltips, HMENU popups, drag subclass, event queue, inspection helpers) |
| `src/form.rs` | Source-driven spec types + AutoIt default/forced style rules + EN/DE translation helpers |
| `src/form_data.rs` | Generated 209 Product control specs + 2 menus/17 items in creation order (from `_research/ui-forms/product_form.json`) |
| `src/translations_data.rs` | Generated 790-entry DE dictionary (`translations.json` / `trans_ger.xml`) |
| `src/app.rs` | Product application: shell, Product_EDITOR events, binding, edit commits, clone/import/export/help/language/reload, native inspection report |
| `src/product.rs` | Product model over `modtool-core`/`modtool-anno` + `TEXTFORID`; field load/write, warehouse usage, trigger cache, expedition attributes, free GUID |
| `src/quickload.rs` | Native 780×640 QUICKLOAD dialog, cache-folder expansion, tags, search, count, OK/Cancel/double-click, mode 0/1 results |
| `src/resources.rs`, `src/texts.rs` | Read-only original res/EditorFiles/retail/data33 discovery; `TEXTFORID` XML parser |
| `src/loader.rs`, `src/pretty_xml.rs` | Reused non-visual catalog loader / XML pretty printer from earlier catalog slice |
| `tools/gen_form_data.py`, `tools/gen_translations.py` | Deterministic regeneration from `_research/ui-forms` |
| `tests/{parity,native_window,product_model,quickload}.rs` | Source-parity, real-win32, model/DOM, QuickLoad tests |
| `evidence/` | Native report, UIA tree, scripted interaction log/report, German/manual-GUID reports |

Regenerate specs: `python crates/modtool-gui/tools/gen_form_data.py && python crates/modtool-gui/tools/gen_translations.py`.
Run: `cargo run -p modtool-gui --release -- [--assets …] [--guid …] [--lang de] [--manual-guid]`; evidence helpers `--auto-close-ms`, `--dump-report`, `--exit-after-bind` are test-only CLI options.

---

## 8. Wave 2 — Farm and Factory editors (added 2026-12-28)

Sections 1–7 describe the first round (Product + QuickLoad + GETUSERVALUE). The
next wave added the Farm and Factory editors on the same generic native Win32
runtime; the Product round-1 details above remain unchanged.

### Forms and runtime tables

| Table | Contents |
|---|---|
| `src/form_data_buildings.rs` | Generated from `_research/ui-forms/forms_expanded.json` (`gen_form_data.py`): `FARM_WINDOW`/`FARM_CONTROLS` (271 child specs)/`FARM_MENUS`, `FACTORY_WINDOW`/`FACTORY_CONTROLS`/`FACTORY_MENUS`, each plus the shared `$FACTORYEXGUI` Extras window (`FARM_EXTRAS_*` / `FACTORY_EXTRAS_*`, 60 specs: 362×372, `SysTabControl32` with 4 pages Fire/Riot/Explosion/Illness + runtime-positioned tab background label). Inventory totals: Farm **360** (300 main + 60 extras + menus/items? inventory 360 incl. 3 context menus with 26 items), Factory **359**. `tests/building_parity.rs` compares every spec/menu/window against the AutoIt inventory (farm + factory). |
| `src/building.rs` | `BuildingModel` over the `modtool-core` DOM: field mapping from `LOADFARMXML_INTERNAL` (51291–51628), `LOADFACTORYXML_INTERNAL` (50839–51047), `XMLREADINCIDENTINFECTABLE` (50721–50799), `XMLGETCOSTSFARMSFACTORIES` (51196–51256), `FFILLFERTILITY` (62779–62787); save writes `SAVEFARM` (54004–54335) / `SAVEFACTORY7` (53413–53738) / `XML_MAKESAVEINCIDENTINFECTABLE` / `XMLOUTPUTTERRAINTYPE`; combos/participants/terrain/fertility/work-area lists; `modops_wrapper` (original GUID `Replace`/`/`, mod GUID `addNextSibling` anchor `100451`). |
| `src/building_app.rs` | `BuildingApp` mirrors `FARM_EDITOR` (71796–72285) / `FACTORY7_EDITOR` (72298–72575): async catalog load/bind (default Farm `1010262` Grain Farm, Factory `1010280` Concrete Factory), `sync_form_from_model`, EN_CHANGE commits, combo handlers, `HANDLEFARMAREARADIO` module/free-area panel switch, checkbox/radio handling, trigger panel state, Extras window show/hide and tab page switching (`TCN_SELCHANGE` → `syncTabFromControl`), clone prompt (new GUID, yellow GUID), reload, F7 language rebuild, F1–F3/F10/Ctrl+S keyboard, tools/history menus, Clone/Export Save-As (XML part), `--dump-report`, honest notices for unported sub-tools. |

### Evidence (`evidence/building-*`, release binary)

- `evidence/building-evidence.txt` — summary of the native reports and scripted interactions:
  - Farm main window: 272 enumerated descendants (`Button` 125, `ComboBox` 4, `Edit` 49, `Static` 90, `SysHeader32` 2, `SysListView32` 2); Extras window: 55 (1 `SysTabControl32`, 4 pages, selected page switching verified).
  - Factory main and the Factory slot asset `1010304` (Coal Mine, `SlotFactoryBuilding7`): 271 descendants (`Button` 134, `ComboBox` 5, `Edit` 44, `Static` 84, headers/ListView).
  - Real edits via Win32 messages (`WM_SETTEXT`/`BM_CLICK`/mouse to tab) on Farm `1010262`, Factory `1010280`, slot factory `1010304`; exported ModOps XML (`building-export-*.xml`) contains the edited name/icon/regions/terrain/outputs/inputs/cycle/flags/build-menu/incident values; Extras tab switching (Fire → Riot → Explosion → Illness) verified; `$BTCLOSEEX` hides Extras.
  - German UI (`--lang de`): `$LBTOP` "Farmen", localized labels; `--show-extras --extras-tab 2` report and `report-farm-de.txt`.
  - Sidebar switching Product → Farm → Factory → Product via real clicks (`switch-editors.ps1`, `switch-log.txt`, `native-report-switch.txt`).
  - UI Automation TSV (`building-uia-farm.tsv` 235 rows, `building-uia-factory.tsv` 245 rows) with the same `ControlType.Pane` environment caveat; the owned Extras popup is verified through native reports/tests.
- Tests: `tests/building_parity.rs` (full inventory parity incl. Item/Vehicle/Public table completeness), `tests/building_model.rs` (synthetic + real retail bind/save), `tests/building_window.rs` (real HWND/class counts, tab pages, visibility, menus).

### Deliberate deviations / fixes

- Old Farm/Factory bugs fixed rather than copied (e.g. tab background geometry computed from the tab display rect; region-conversion/fertility/trigger helpers use typed model state; `$BTEDITFIELDS` keeps the source hidden state; `$FACTORYEXGUI` gets full-alpha layered attributes so it can be shown).
- Unported sub-tools show honest native notices (participant quick edit, clone farm field, fertility editor, build-menu editing, tier/chain editing, trigger cache editing, icon/sound/model pickers, QuickLoad-backed pickers, MOD packaging/language files/quick-save/auto-install).

### Wave 2 next steps (in progress at the time of writing)

- Item (571), Vehicle/Ship (271) and Public buildings (319) inventory tables are generated and verified (`form_data_item.rs`, `form_data_vehicle.rs`, `form_data_public.rs`); native editor runtimes for these three and the remaining ~50 secondary forms are tracked in [`PORT_MATRIX.md`](PORT_MATRIX.md).

### Lead additions (2026-12-29)

- **`QUICKCHOICE` dialog** (`src/choice.rs`, AutoIt 45681–45827): native frameless popup built at the caller's size with `CREATEFRAME` border pics, `$QTITLE0`/`$QTITLE1` labels (also tooltips), `$QPICKLIST2` ListView `Name|GUID` (`LVS_SHOWSELALWAYS`, optional `LVS_SORTASCENDING` + `LVS_EX_CHECKBOXES`), source button geometry/naming (`$OK` initially disabled in selection mode; read-only mode keeps legacy `$OK`="Close" off-screen / `$CANCEL`="OK" visible), duplicate-skip `"name (region)"` rows, `|`-joined GUID-column result. `tests/choice.rs` covers selection mode, checkbox exact-count mode, sort/show-regions, read-only cancel and real Win32 creation.
- **ListView helpers** in `src/native.rs`: `listview_enable_checkboxes`, `listview_is_checked`, `listview_set_checked`, `listview_selected_rows`, `listview_set_column_width`.
- **Wiring**: Farm/Factory `$BTCHOOSEINFLUENCECOSTTYPE` (CHECKINGREDIENTS 66803 list, 200×500, single=1 → model `influence_cost_type`); Product `$BTOBJID` (`res/cache/product_ids.cache`, 400×300 sorted → `$BTOBJID`/model `object_id`) and `$ISTORAGELEVEL` (`"Building"|"Area"` → `$ISTORAGELEVEL`/model `storage_level`).
- **Mod loader tooling** (`crates/modtool-mods`): `modinfo.json` generation/validation, GUID range registry + publication checks, Anno 1800 ModOps subset lint (`compat.rs`) and `modtool mods check` (`check.rs`); see `_research/validation/modinfo_guidranges.md`.

---

## 9. Wave 2 editors — Item and Vehicle (added 2026-12-29)

### Item editor (`src/item_app.rs`, inventory `F33` / `CREATEITEMGUI` 61809+, `ITEM_EDITOR` 72712+)

- Form: `ITEM_WINDOW`/`ITEM_CONTROLS` (552 child specs)/`ITEM_MENUS`; real Win32 form creates **549 child HWNDs** (204 `Static`, 127 `Button`, 119 `Edit`, 6 `ComboBox`, 8 `SysListView32` + 8 `SysHeader32`, 76 `msctls_updown32`, 1 `SysTabControl32`) with 7 tab pages (Production, Harbour, Residents, Incidents, Ships, Diving Vessel, Item Action; only page 0 visible initially) and 2 context menus; `--manual-guid` branch swaps the `$IGUID` button for an input (120 Edit / 126 Button).
- Data: `ItemEditor::load` + reward-pool (`GenPool` → `attach_passive_pool_items`), origin lists (`EditorFiles/_lAllSources`), NATE flags (`_lNate`), trigger cache; 77 `Option<String>` inputs via one shared mapping table, all checkboxes/radios/combos, 6 expedition slots, trigger panel, action-buff/action combos, boost output, `InputAmountUpgrade`, `NeedProvideNeed`, `InputBenefitModifier`, `AddAssemblyOptions`, `PassiveTradeGen`, 8 ListViews (also rebuilt from the model), item-action page enable/disable (`DELETE/CREATEACTIONITEMTAB`), icon rarity backdrop + tooltip.
- Edits: EN_CHANGE commits for all inputs/`$IDESC`, CBN_SELCHANGE, checkbox/radio, Updown buddy commits through `UDN_DELTAPOS` notify + buddy EN_CHANGE (73/76 Updowns attach to Input buddies; the 3 on the Item Action page target checkboxes and are driven via `spec.parent` in the Notify handler), `$ISERVICEDISTANCE` link-range special case, `$BTREMOVEMODE` (incl. legacy 1591/1955 rows), `$BTREMOVECLEAR`, `$BTCALC`, `$ILINK`, `$CNATETRELAWNEY`/`$CNATEARCTIC`, `$BTFINDTRIGGER`, `$BTTRIGGERBIND`, `HANDLETRIGGERRADIO`, default effect-target/trader/origin filter buttons (real `xml.list` caches), Clear/Delete (multiselect) for all 8 ListViews, `$BTZEROALL` confirm → `ZEROITEM()` reset.
- Shell/shortcuts: minimize/exit/clone prompt (`GETUSERVALUE`, new GUID + new desc GUID, yellow `$IGUID`, registered range via `GuidAllocator`), reload, language switch rebuild, help anchors (`#itemeditor`, `#trigger`, `#targetlist`, `#originlist`, `#changeinput`, `#addGoods`, `#harbouractivity`, `#booster`), editor switches (`EditorKind::{Product,Farm,Factory,Vehicle,Public,Docklands,Research}`), tools/history menus, F1–F10/Ctrl+O/Ctrl+S.
- Export (`SAVEITEM`): Save-As (bypassed by `--auto-save`), `save_node` for existing assets, `render_new_asset` for clones, new description GUID when text changed, exact wrapper `<ModOp GUID='{guid}' Type="Replace" Path="/">` / `<ModOp GUID='191388' Type="addNextSibling">`, companion `ModOpRequest`s (origins/research/NATE/reward pool), `validate_export_modops` self-check before writing, confirmation with warnings + unported packaging notes.
- Tests: `tests/item_app.rs` **3 passed** (no-load init, real-retail 110936 bind/edit/export/clone + 191057/191832 binds/language switch, GUID constant), `tests/item_window.rs` **3 passed** (inventory counts, real HWND, German/manual-GUID), 5 unit tests in `item_app.rs`.
- Honest notices (not ported): `$BTICON` chooser (`GETITEMIMAGE`), `$BTNEWLIST` (`CREATEEFFECTLISTGUI`), `$BTPEEK` (`QUICKCHOICE` — the dialog exists in `choice.rs`, wiring pending), QuickLoad-backed product/target/passive/crafting/booster/expedition/action-buff pickers, trigger import/target pickers, `$BTSHOWMYITEMS`, `$BTDONATE`, `$BTTRANS`, `$BTFINDER`, `$DEFXMLSEARCH`, `$DEFIMPORT`, tools/history menu entries, packaging beyond XML.
- Fixed deviations (module doc): `Standard/Name` only marked changed when the displayed name differs; `CanEndItemAction` checked from model value; `InputAmountUpgrade`/`InputBenefitModifier`/`NeedProvideNeed` edit the displayed last row without collapsing other rows; population/booster caches absent → offscreen resident flags left at defaults; clone carries typed fields only; export is XML-only.

### Vehicle / Ship editor (`src/vehicle_app.rs` + `src/vehicle.rs`, inventory `F32` / `CREATEVEHICLEGUI` 61510+, `VEHICLE_EDITOR` 73552–73861)

- Form: `VEHICLE_WINDOW`/`VEHICLE_CONTROLS` (252 child specs)/`VEHICLE_MENUS`; real form creates **252 enumerated descendants** (85 `Static`, 86 `Button`, 74 `Edit`, 3 `ComboBox` = 2 combos + ComboBoxEx inner combo, 1 `ComboBoxEx32`, 1 `SysListView32` + 1 `SysHeader32`, 1 `msctls_updown32`).
- Binding (`__LOADVEHICLEXML` 58960–59118, `XMLREADEXPEDITION`, `XMLGETCOSTSFARMSFACTORIES`): every field via `VehicleState`/`VehicleEditor` (GUID colours, skins ListView, projectile ComboBoxEx `"---"` + 16 `EditorFiles/Projectile` entries, model fields, selection/mesh/path/airship flags, item container (socket/slot/stack/fixed cargo), maintenance/influence/crafting time, 9 walking / 8 attacker / 5+1 attackable fields, costs + ingredient tooltips, hidden maintenance GUIDs, expedition morale + 6 slots with labels, trade settings, trigger panel, `UPDATEAUTOCARGO`). Default ship `100438` Schooner; tested also `114166` AirShip.
- Edits/events: EN_CHANGE for all inputs (name, description, expedition slots via `set_expedition_from_form`, numeric fields empty→`None`, positional cost/maintenance extension, trigger target amount/GUID, trade fields), combo/projectile selection, airship checkbox (`---`/Air vs `OnWaterSlope`/Water), selectable/multi-selectable, CanBeAttackedByPlayer toggle, model-def, skins delete/clear, auto-cargo toggle (`UPDATEAUTOCARGO`), trade reset buttons, trigger radios, clone prompt, reload, language switch rebuild, sidebar switches, tools/history menus, F1–F10/Ctrl+O/Ctrl+S, help anchors (`#shipeditor`, `#trigger`).
- Export (`SAVEVEHICLE`): existing via fresh node + `save_node` + `modops_wrapper` (`Replace` for originals; companion ModOps appended); clone/new via `render_new_asset` + wrapper anchor `114341` `addNextSibling`; description-change GUID allocation; model filename resolution when model GUID changes; `--auto-save` silent path; confirmation with notes.
- Tests: `tests/vehicle_app.rs` **4 passed** (~76 s: real 100438 bind/report, edit/export round trip preserving structure, AirShip 114166 VectorElement preservation + auto-cargo, clone/language/reset buttons/clicks), `tests/vehicle_window.rs` **3 passed** (real Win32 form, no-load init, ComboBoxEx clean destroy), lib unit tests incl. vehicle helpers.
- **Native ComboBoxEx fix**: `NativeForm::comboex_set_items`/`comboex_add_string` sent `CB_ADDSTRING` to the inner ComboBox, desynchronising ComboBoxEx and corrupting the heap at destroy (`STATUS_HEAP_CORRUPTION`); fixed in `native.rs` to use `CBEM_INSERTITEMW` / `CB_DELETESTRING` on the ComboBoxEx window (reads/selection keep using the inner combo) with regression test `comboex_set_items_uses_comboex_messages_and_destroys_cleanly`.
- Deliberate deviations (module doc items 1–14): trade reset buttons restore their own field (legacy wrote all five into index 0); MultiSelectable writes its own field (legacy keyed it off Selectable); empty inputs clear to `None`; positional DOM patching preserves `VectorElement`/`InheritanceMapV2`, `ShootingTracking`, `InfluenceCostType`, absent `Selectable`, avoids materialising unchanged defaults; auto-cargo tip shown for fixed-cargo ships; trade settings UI-global and survive reload/language switch; description GUID only on text change; clone resets baseline so `render_new_asset` writes the complete ship asset; hidden source controls stay hidden.
- Honest notices (not ported): model viewer (`ModelView.exe` deliberately unused), model/icon/fixed-cargo/ingredient product pickers (QuickLoad), ingredient icon blitting (`GUICTRLSETPNG`; icon cache absent), `$BTADDSKIN`/`$BTCLONESKIN` (WatchDog search + MODCLONE), expedition attribute picker, trigger import/find/bind/target pickers, shipyard grid + shipyard/trade-route load/save/restore, session/start-options editors (now dispatched separately), history/finder, XML search, import object, translation editor, ModTool config, tools tools. Export is XML-only (no MOD folder/`modtool.tag`/`SAVELANGUAGES`/`SAVESKINS`/`PICKUPMODS`/`AUTOINSTALL`/`OUTPUTTRIGGERS`, no shipyard selection so no shipyard companion ModOps).

### Other wave-2/3 notes

- **Public editor** (`src/public_app.rs`, 319 instances): **DONE** — see §10.
- **50 remaining forms**: `src/form_data_extra.rs` (`form_data_extra::form("Fxx") -> &ExtraFormSpec`, 1,505 controls over 50 forms, 152 skipped = 145 runtime ListViewItems + 5 `Group` + 1 `GIF` + 1 `Obj`, `tests/form_tables_extra.rs` 7 passing). Native `Kind::Group` (`BUTTON` + `BS_GROUPBOX`, no tab stop) added to `form.rs`/`native.rs`; generator mapping of the 5 skipped `Group` instances is a follow-up.
- **Wave-3 dialogs**: common helper dialogs `GET2VAL`/`YESNO`/`GETUSERVALUES`/`GETUSERGUID` (`src/dialogs.rs`) dispatched; Docklands (F51), Research (F52), World Map/Session (F60) GUI apps dispatched on `docklands_app.rs` / `research_app.rs` / `worldmap_app.rs`; `modtool-features` `icons.rs`/`modmanager.rs` backends dispatched.

---

## 10. Wave 2/3 completions — Public editor, World Map editor, backend ports (added 2026-12-29 ~01:05)

### Public buildings editor (`src/public_app.rs`, inventory `F31` / `CREATEPUBLICGUI`, `PUBLIC_EDITOR` 73878+)

- Form: `PUBLIC_WINDOW`/`PUBLIC_CONTROLS`/`PUBLIC_MENUS` + dynamically created shipyard context menu `$MPUBLICYARDCONTEXT`; default GUID `1010516` Guildhouse; async `CatalogLoader`.
- Binding: `PublicEditor::load_node` at `node_for_record`, `menus_using` (real `_lMenuAll` + global build-menu XMLs), `resolve_model_guid`/`model_filename_for_guid`, `get_effect_lists`, fresh description GUID when `InfoDescription` absent, full form sync with per-template `PublicUiProfile` visibility/labels/enabled states, family pictures, region flags, terrain/decal, 6 cost + 2 maintenance slots + influence, distances, resolver radios/count, 5 services, overlap/power checkboxes, warehouse/pier fields, trigger panel, effect list, build-menu list and shipyard 3×3 grid.
- Edits: EN_CHANGE commits for every input, checkbox/radio/combobox commits with explicit radio-group management, `CONVERTREGION`, trigger target edits/bind, build-menu preview (15-slot viewport, markers, prev/next, arrows, before/after/replace insertion, add/remove/clear rows, double-click fallback position, mode cycling), shipyard grid select/scroll/context menu move/remove/reset.
- Export: `save_node` on existing asset; clone deep-copies source `<Asset>` and diff-saves against source baseline; `<ModOps>` wrapper (`Replace Path="/"` or anchor `114341 addNextSibling`), build-menu ModOps, `WorkforceConnector`/`EffectForward` companion ModOps; confirmation with warnings/notes. Lead wiring: `GuidAllocator` in `next_free_guid` (`--creator`/`--guid-registry`) and `packaging::validate_export_modops` self-check before the save dialog. The self-check exposed legacy comma-separated multi-asset GUID attributes (`<ModOp Type="remove" GUID="249965,269198,…">`); `modtool-mods::modops` now parses/validates comma-separated canonical GUID lists (`ModOp::guids`, `ModOp::guid` = first; new test `accepts_comma_separated_guid_lists_for_multi_asset_ops`; `modtool-mods` 85 tests pass).
- Tests: `tests/public_window.rs` 1, `tests/public_app.rs` 3 (no-load init; real-data bind of 12 public templates + build-menu editing + region conversion + existing export; clone + full export + repeat export), all passing after lead wiring (modtool-mods 85).
- Deviations (module doc): dead range-tab controls never created in source → data-only reset; clone deep-copy instead of shell `render_new_asset`; description GUID only on text change; explicit radio groups; `$CMENUPOSITION` three-state style normalised to BS_GROUPBOX; build-menu preview keeps entries without PNG icons and uses BMP fallback; `$BTBUILDMENU`/`$BTCHOOSEINFLUENCECOSTTYPE` use the input prompt (QUICKCHOICE wiring pending); trigger mode radio always has one checked; right-click `$IRESOLVERCOUNT` decrements; empty build-menu rows reset mode to “after”.
- Honest gaps: QUICKLOAD/QUICKCHOICE pickers (ingredient/maintenance/output/product, sound, model, picking asset, next tier, trigger targets/import, effect-list add, shipyard add), custom-menu editing, history/finder, translation editor, XML search, import object, icon chooser, model viewer, settings, trigger discovery; packaging (`CREATEMOD`, `modtool.tag`, `modtool.data`, `SAVELANGUAGES`/`ADDTHISTEXT`, `MAKEJSON`, auto-install) not written; tooltips only update existing spec tooltips.

### World Map / Session editor (`src/worldmap_app.rs`, inventory `F60` / `WORLDMAPPER` 76844–77468)

- Form: `form_data_extra::form("F60")` (1594×858, source title “World Map”, 47 control specs, 4 ListViews, 1 popup menu `$MSESSIONCONTEXT`, 10 skipped runtime `ListViewItem` rows, no Group/GIF/Obj). Synchronous open on `modtool_features::worldmap`; `$GGANNOPATH` from `MODTOOL_GAME_DIR` or writable sandbox; `--no-load` leaves it unbound.
- Controls: `$WMFLAGS1` (known sessions)/`$WMFLAGS2` (other sessions) columns/widths, `$CONNECTS` routes, `$WMLIST` waypoints, `$WMAUTOBACK`/`$AUTOSAVE`/`$WMSHOWALL`/`$WMREPLACETRELAWNEY`/`$BTFLAGSTOGGLE`, hidden `$WMFLAGS2`/`$DETECTEMPTY`, disabled `$BTCLEAR`, flag slots via `RECALCX/RECALCZ`, expedition slot, `$WMPIC` map picture.
- Events: session/route clicks, add/delete/reduce/clear route, save route/autosave, map context menu (anchor, flag hit-test, add via name prompt, rename, delete confirm, reset all), `$WMREPLACETRELAWNEY`, `$DETECTEMPTY`, `$BTLOADSET`/`$BTSAVESET` honest notice (`.fc` still saved); F10/Ctrl+S converts working XML → `.fc` in-process and writes session-mod `assets.xml` ModOps XML validated by `packaging::validate_export_modops`; `--auto-save` silent path; `$BTSAVECLOSE`/`$BTCLOSE`/WM_CLOSE discard confirmation with complete rollback; F1–F7/F10/Ctrl+S, help anchors, sidebar editors, minimize/exit; `--dump-report` with `editor: World Map (WorldMap)` + bound state.
- Tests: `tests/worldmap_window.rs` 1, `tests/worldmap_app.rs` 4 (no-load/report, bundled-session load + edits + language switch, add/rename/route/export/reopen round-trip, delete/reset/F1), all passing; `tests/form_tables_extra.rs` 7 still passing.
- Deviations/gaps: no runtime control creation (2 static flag slots + 1 expedition slot mapped as selected/first known → slot 0, next known → slot 1, first other → expedition slot; yellow selected-label colour not settable); no custom picture painting / mouse drag (`WMDRAW`/Ctrl+drag not painted or wired; waypoint editing via `$BTLIST` buttons + backend); dynamic menu enable/disable static in spec (guards in handler); ListView per-row colours not painted; `GETSESSIONNAME` reduced to native name prompt; `CROPSESSIONSHOT`, `CREATENEWMENU`, `CREATENEWPRODCHAIN` not used; 7-Zip Load/Save set packaging unported; `CHECKALIENSESSIONS` uses native Yes/No box.

### `modtool-features` `icons.rs` + `modmanager.rs` (backends complete)

- `icons.rs`: `IconLibrary` (ordered `$ODICT*`/free-area caches, `add_icon`/`remove_icon`/`icon_for_id`/`icon_path`/`replace_*`/`append_output`/`load_modtool_caches`), `scan_object_io` with `IconScanReport`, `mod_get_template` + `AssetLookups`/`IconLibraryLookups`, `generate_icon_library` (`GENICONLIB`, 6 template tables, DDS→PNG in-process via `modtool-formats::decode_dds_png`), `icon_copy`/`topng` (`ICONCOPY`/`TOPNG`, no texconv). Fixed defects: `GETMODTYPE` unreachable duplicate branch, `MODNAMEGUID` trimming, `MODDELETE` path traversal/wildcards, `MODCOLLECTFIXMOD` reading moved file/partial replaces/atomic writes, `TOPNG` texconv replacement, `GENICONLIB` empty template slot misclassification, traversal rejects in `SCANOBJECTIO`, exact token `DICTAPPENDITEM`.
- `modmanager.rs`: `ModManager` (`pickup_mods`, `delete_guid`, `add_mod_from_source`, `set_mod_active`, `rename_mod`, `delete_mod_folder`, `read_description`/`save_description`, `clear_loader_cache`, `compatibility`, `underscore`, `fix_mod_guids`), `get_mod_type`/`ModTypeInfo`/`ModInfoSummary` (modinfo.json + legacy `modinfo.Json`), `refresh_modman_lists`/`ModEntry`, `list_icon`, `mod_get_guid`, `CompatibilityList`, `mod_delete`, `mod_name_guid`, `sorter`, `mod_read_tag`/`ModTag`, `mod_find`, `is_sep_mod`, `underscore_mods*`, `pickup_mods*`, `mod_collect_fix_mod`. GUI widgets/event loops (`CREATEMODMANGUI`, `CREATEJOINGUI`, `COMPOSERFILLLIST`, `SHOWPACKAGE`, `COPYMOD`, `MODPACKAGESAVE`) and icon chooser GUI remain for the GUI wave (`icon_ui.rs`/modman UI); `MODCOLLECTSCANNER`/`MODCOLLECTGUIDS` dead in 5.5; `INTEGRATEMOD` flows outside scope; `PICKUPMODS` WatchDog replaced by returned wrapper paths.
- Tests: `crates/modtool-features/tests/icons.rs` 10, `tests/modmanager.rs` 13, lib 15; `cargo clippy -p modtool-features --all-targets -- -D warnings` clean; `modtool-features/Cargo.toml` now depends on `modtool-formats`.

### Other wave-3 notes

- Native `Kind::Group`: `form.rs` maps it to `BUTTON` + `BS_GROUPBOX` (`0x7`, no `WS_TABSTOP`; explicit `$WS_BORDER` keeps `BS_GROUPBOX`), `native.rs` applies the classic theme; unit test `group_box_is_a_button_with_bs_groupbox_and_no_tabstop`; `tests/parity.rs` + `tests/building_parity.rs` updated for the new variant; generator mapping of the 5 skipped `Group` rows (F51 ×1, F52 ×2, F54 ×2) pending.
- QUICKCHOICE wiring: Farm/Factory `$BTOBJID` (`res/cache/farm_ids.cache`/`factory_ids.cache`, 400×300 sorted, 2-column) and Farm `$BTFREEAREATYPE` (`freeAreaTypes.cache`) now open the native QUICKCHOICE and update the control + model on accept (was honest notices). Verified `building_parity` 3, `building_window` 4, `choice` 3 pass.
- `PORT_MATRIX.md` written (71 KB, update log at top); wave-3/4 dialogs/tool UIs dispatched on disjoint modules (`dialogs.rs`, `pickers.rs`, `settings_ui.rs`, `history_ui.rs`, `icon_ui.rs`, `buildmenu_ui.rs`, `guid_ui.rs`, `fertility_ui.rs`, `ignore_ui.rs`).

### Research (GODLIKE) editor (`src/research_app.rs`, inventory `F52` / `CREATERESEARCHGUI`; `research.rs` backend)

- Form: `form_data_extra::form("F52")` (105 inventory instances = 91 native controls + 12 runtime `ListViewItem` rows + 2 skipped `Group` boxes; title `APP_TITLE`; no sidebar/menus in F52). Working set: writable app root = `--modtool-dir` or `<workspace>/target/tmp/research-app`; bundled `EditorFiles/{Godlike,GodlikeBonus,ProgressBalancing,ResearchFeature,_tTriggers/118940.xml}` mirrored there read-only; `ModTool_5.5/ModTool` never written. `--no-load` skips `ResearchEditor::open`.
- Binding/edits: `ResearchEditor::open` (trigger support + name table from game texts + mod texts), `refresh_godlikes` rows, row selection, field/checkbox edits, time normalisation in normal vs Auto mode, ListView double-click 4-row toggle, auto-reselect, trigger panel (radios/layout via `handle_trigger_radio`, target commits, QuickChoice populations/object targets/amount, `$BTTRIGGERBIND` inert like source), 6 cost slots via `CostEditor` (`XML_SAVECOSTS` → 118940 work file, restore from bundled template), Save to selected/Auto, Bonus Mods toggle (copy/remove `2000006*.xml`), population/workforce pickers, Restore Research (native Yes/No), Import MOD (`list_research_packages` + QuickChoice → `load_mod`), Save Research, Close Research (`$CBAUTOSAVE`), Export MOD (`GETUSERVALUE` name → overwrite confirm → `SAVERESEARCH` → `PACKMOD`/`CREATEMODTAG` via `pack_work_xml` + `packaging::package_mod` + data-tree copy), help anchors, Enter, F1–F7/F8/F9/F10, language rebuild, `--auto-save`, `--dump-report` (`# bound editor state`).
- Tests: `tests/research_window.rs` 2 (`research_f52_form_creates_real_win32_controls`, `research_app_no_load_initialises_controls`), `tests/research_app.rs` 3 (bind/edit/language switch, save/export/import/restore round-trip, dump report), all passing.
- Deviations/gaps: inherited backend fixes; auto-save defaults follow AutoIt globals (`bonus_mods = true`, `autosave = false`); ListView per-row colours reported not painted; `YESNO` via `MessageBoxW(MB_YESNO)`; `SHOWINFOMSG` overlay not drawn; trigger/population/ingredient pickers use native `QuickChoice` over `EditorFiles` `xml.list` caches instead of `QUICKLOAD`; cost restore uses bundled template (`_tAll` absent); `$PICICON` backdrop bitmap only; Export MOD skips auto-install prompt; `$BTFINDTRIGGER`/`$BTIMPORTTRIGGER` interactive scan not ported.
- **Vehicle follow-ups**: `VehicleApp` now uses `form.comboex_set_items`; `allocator: Option<GuidAllocator>` wired with `allocate_guid()` (`free_guid_with_extra` + legacy collision guard) for clone object/description GUIDs and description edits; test `vehicle_clone_uses_registered_creator_guid_range` (Vadim range `2000100000`/`2000100001`, description edit in range, `--creator` without `--guid-registry` rejected); export self-check `validate_export_modops` before the save dialog with fatal abort + lint notes. `vehicle_window` 3 + `vehicle_app` 5 pass.
- **Native fix**: `NativeForm::listview_select` (`native.rs`) now clears each item's `LVIS_SELECTED|LVIS_FOCUSED|LVIS_CUT` state individually before selecting the target row (previously a second selection could leave the first row selected; regression assertion in `tests/choice.rs`). Corrected `LVIS_FOCUSED` to `0x0001` (was wrongly `0x8` `LVIS_CUT`).
- **Wave 5A dispatched**: F14 `CREATEMOD` packaging dialog (`src/createmod_ui.rs`, `tests/createmod_ui.rs`) on `crate::packaging`.

### Wave 3 dialogs completed (`dialogs.rs`, `pickers.rs`)

- **Common dialogs** (`src/dialogs.rs`, tests `tests/dialogs.rs` 14 + lib 7): `Get2Val`/`get2val` (F15, `GET2VAL` 54408–54441), `YesNo`/`yes_no` → `YesNoResult { Cancel, Yes, No }` (F18, `YESNO` 55523–55645; dynamic GDI `_STRINGSIZE` height, 18/12 pt rule, `$CLOSE` button-less timed mode, Esc/Enter/Y/J/N), `GetUserValues`/`get_user_values` (F21, `GETUSERVALUES` 55786–55844; dynamic `$WIDTH`, `$ISTYLE`, `CLEANSTRING` via `modtool_features::translation::clean_string`, `$LASTUSERINPUT` default, empty-name cancel fix), `GetUserGuid`/`get_user_guid` (F23, `GETUSERGUID` 55898–55943; client 200×104 via `AdjustWindowRectEx`, ASCII digits in `1_400_000_000..=2_100_000_000` instead of `Number()`, 750 ms invalid message, allocation-pop fix). Shared helpers ported: `CREATEWINDOW`, `CREATEFRAME`, button/label tooltips, `_STRINGSIZE`, `GETFREEGUID`, `$G_USEDGUIDS` thread-local, `$LASTUSERINPUT`. Fixes: `$BS_BITMAP` on text buttons hides captions → def/push buttons; window close → cancel; Enter/Esc added to GET2VAL/GETUSERGUID; blocking helpers own dialog + local key pump. Gaps: topmost approximated by owner z-order; YESNO label drag inert; `$FMT` unused.
- **Pickers** (`src/pickers.rs`, tests `tests/pickers.rs` 13): `QuickFromDictDialog`/`quick_from_dict`/`quick_dict` (F07 `QUICKFROMDICT` 45428–45601: sort, dedupe by value, single/multi-select, checkbox mode, regions, row colours computed via `row_background()`), `FileDlgDialog`/`file_dlg`/`refresh_workspaces` (F08 `FILEDLG` 45616–45680), `ObjectPercentDialog`/`get_object_percent` (F19 `GETOBJECTPERCENT` 55646–55711 on `editors_objects::ObjectPercent`), `ObjectReplaceDialog`/`get_object_replace` (F20 `GETOBJECTREPLACE` 55712–55785 on `ObjectReplace`), `StringToBinaryDialog`/`string_to_binary`/`string_to_binary_hex`/`binary_hex_to_string` (F22 `STRING_TO_BINARY` 55845–55897), `SessionNameDialog`/`get_session_name` (F62 `GETSESSIONNAME` 77987–78155 on `worldmap::{NewSessionDialog, SessionNameCatalog}` with layout preview bitmap + region radio colours). Fixes: `$CC` accumulation, dedupe by value, `$RET2` output + close hang, invalid hex leaves input untouched + `error()`, read-only `res/Sessions` respected, object picker injected callback, `-1`-targeted background colours applied, initial region radio set via `set_checked`. Gaps: blocking wrappers signature-checked only (cores fully tested); ListView row painting; object picker callbacks not yet wired into editors; `DESATURATEGUI` parent effect not ported.

### Wave 4 tool UIs completed (lead-verified)

- **Docklands editor (F51)** (`src/docklands_app.rs`; tests `docklands_window` 3 + `docklands_app` 5): 93 KB runtime on `form_data_extra::form("F51")` + `modtool-features::docklands`; traders list/editor, 4×5 goods grid + selector strips, module limits 6×5 with Updown buddies attached, trade upgrades 5×2, cost editor 6 rows, trigger panel + trade trigger editor, trade-route `0Global`; runtime native goods-slot popup menu, QUICKLOAD cost/trigger pickers, QUICKCHOICE trader load, native prompts/confirms; export pack + `modtool.tag`; F1–F7/F10/Ctrl+S; `--dump-report`; evidence `evidence/native-report-docklands.txt`. Fixes/deviations: all 30 F51 Updown specs lack `parent` → app sets `UDM_SETBUDDY`/`UDM_SETRANGE32`; `GETUSERVALUES` realised as `GETUSERVALUE` prompt split on `|`; `$COST_BT_RESTORE` uses pristine source `601470 [Speicherstadt].xml`; toast overlays not windows; `$TRADELEVELS[*][2]` has no widget; trigger drag-and-drop not ported (no drag notifications in native pump); `$BTFINDTRIGGER` cache branch only; export auto-install/`modinfo.json` unported; F51-I0012 `Group` still skipped in the generated table (lead generator flip pending).
- **Icon UI** (`src/icon_ui.rs`; tests `tests/icon_ui.rs` 13): `gui_layered`/`LayeredWindow` (F26 `GUILAYERED`), `ImportImageDialog`/`import_image`/`import_image_static`/`apply_key_transparency` (F06 `IMPORTIMAGE` 43415–43633 + `UPDATETRANSPARENCY`), `IconChooserState`/`open_icon_chooser`/`create_icon_chooser_gui`/`list_icon_entries` (`CREATEICONCHOOSERGUI`/`ICONCHOOSERLOOP`/`ICONCHOOSERDRAW`/`ICUPDATEARR`), `get_item_image`/`plan_item_image`/`icon_destination_path`/`update_icon`/`icon_for_item` (`GETITEMIMAGE`/`UPDATEICON`/`ICONFORID`), `generate_icon_library_with_resources`/`select_and_generate_icon_library` (`GENICONLIB`). Fixes: R/B byte-order + alpha-0 key range in colour-key math, cursor mapped relative to `$IPIC`, tolerance/pen clamping, Shift-bake semantics, Enter save/Esc cancel, `ICONCHOOSERDRAW` off-by-one (95 cells), Ctrl without `$CURRENTICON` no-op; PNG/BMP/JPG/DDS decoded in-process (TGA/GIF unsupported → error). Gaps: folder/file pickers implemented but not interactively tested; `GENICONLIB` progress form, Win32 image-list thread (uses `BS_BITMAP` buttons), `IMPORTOBJECT` preview not recreated.
- **Settings UIs** (`src/settings_ui.rs`; tests `tests/settings_ui.rs` 14): `open_about`/`AboutDialog` (F44 `CREATEABOUTGUI` 65472–65743), `open_global_settings`/`GlobalSettingsDialog` (F43 `CREATEGLOBALGUI` 65044–65471 incl. fleet/cargo editor, reset, save via `GlobalSwitchState::write_mod`), `open_ini_load`/`IniLoadDialog` (F16 `INILOAD` 55108–55397 first-run, registry/game-path detection, language switch, INISAVE, welcome marker), `startup_config`, `ini_save`, `welcome_if_due`, `Win32Registry`, `settings_app_root`; 29 documented fixes/deviations (F16 restored creation properties, Start enable recompute, `$BTEXIT` returns outcome; F44 spinner clamp/dynamic editor slot/save-on-close; F43 cargo slot clearing/amount clamps/reset; transient overlays/desaturate not ported).
- **Lead evidence**: `evidence/native-report-docklands.txt` (37 KB, exit 0).

### F14 `CREATEMOD` packaging dialog (`src/createmod_ui.rs`, tests `tests/createmod_ui.rs` 15)

- API: `open_create_mod(parent, lang, resources, &CreateModRequest) -> Option<CreateModResult>` (blocking modal), `CreateModDialog::{open, handle_event, try_save, switch_language, plan, duplicate_mods, notices, set_overwrite_confirm}`; `CreateModRequest` (`export: ExportRequest`, `info: CreateModInfo`, `description`, `install: CreateModInstall`, `used_guids_total`); `CreateModResult::{report, summary}`.
- Flow: `export::plan_export` preflight → clean/validate folder name → `CreateModInfo::build` + `modtool_mods::ModInfo::validate` → overwrite confirmation → `export::render_export_outputs` → staging `.createmod-stage-*` via `packaging::package_mod` (`assets.xml`, `modtool.tag`, `modtool.desc`, `modinfo.json`, all 11 `texts_<lang>.xml`) → icon/app mirror + `fix_model` (skipped for Product/Item) + extra resources → atomic publish → `AUTOINSTALL` via `ModStore` (`CollisionPolicy::Backup` when configured). Refuses layouts inside `<workspace>/ModTool_5.5`.
- AutoIt mapping: `CREATEMOD` 53064–53283 (F14 form 53103–53163, loop 53184–53246), `ASKOVERWRITE` 61276–61289, `FIXMODEL` 53284–53355, `AUTOINSTALL`/`MODBACKUP` 54390–54407, `CLEANSTRING` 44131–44182, `SORTER` 67472–67476, `GETREGIONSTRING` 53169–53174, `CREATEMODTAG` 69447–69461, `SAVELANGUAGES` 53899–53958, `SAVEMODTOOLDATA` 48733–48851, `MAKEJSON` 68444–68538.
- Fixes/deviations: Enter saves (legacy mapped both Esc and Enter to Cancel); Save disabled while name/ModInfo invalid and failures keep dialog open; `$BTDELETEDBL` removes only folders directly under `new_mods` + wrappers under configured `EditorFiles`, never game `mods` dir; `$GGUIDCOLLECTOR` CRLF fix; modern `modinfo.json` only (`modtool_<name>` ModID, `1.0.0`); writes `modtool.desc`; atomic staging/replacement with honest note on `_tAll` cleanup gap; duplicate-GUID scan normalized and excludes target; F7 language rebuild preserving state; help opens `html/<lang>/modtool.htm#savemod` or honest notice; `SHOWINFOMSG` overlays, ListView row colours, `CHECKHTML` toolbar and external WatchDog/7-Zip/installer not executed (reported honestly).
- Gaps: legacy `modinfo.Json` not written alongside `modinfo.json`; `ASKOVERWRITE`/`MODDELETE` wrapper cleanup on replacement; AUTOINSTALL needs configured `mods_dir`; blocking modal loop verified by inspection, core fully tested. No `native.rs`/`packaging.rs` changes needed.

### Wave 4 tool UIs completed — second group (lead-verified)

- **F35 `CREATEMENUGUI`** (`menu_ui.rs`, tests 9): source is a dead 69-line Koda form (no callers/loop); form reproduced 1:1 and wired to live `modtool-features::buildmenu` (`load_host_menu`, preview/markers/tiere, 7-column list, Insert/Delete/Ctrl+Delete/Ctrl+M/Ctrl+B, fallback edit, output build via `output_build_menu`, `export_xml` validated by `validate_export_modops`, F5 refresh via `update_build_menus`, language switch). Fixes: 7-column header/widths/text colour, banner/icon fallbacks, dead switch-game-language notice.
- **F47 `CREATEGUIDMGR`** (`guid_ui.rs`, tests 3): mods list (`MODREADTAG`), used-GUID list, double-GUID scan, change GUID (`get_user_guid` + rewrite assets + all `texts_*.xml`), fix double GUIDs (`FIXDOUBLEGUIDS`), modal `create_guid_manager`. Fixes: XML-aware atomic GUID replacement instead of `REPLACESTRINGINFILE`, registry seeded from caches/new_mods, strict decimal validation.
- **F29 `CREATEFERTILITYGUI`** (`fertility_ui.rs`, tests 3): 4 regional tabs × 28 checkboxes (Africa `BS_AUTO3STATE` via Button style 6 workaround), `FERTUPDATE`/`FERTRESTORE`/`FERTSAVE`/`SEPMODLOAD`/`UNPACKMOD`/`PACKMOD`/`CREATEMODTAG`/`AUTOINSTALL`, `QuickChoice` import, GETUSERVALUE save name, validated ModOps before writing. Fixes: assembled/unpacked XML validated, byte-identical unchanged selections, safe folder names, directory validation.
- **F27 `CREATEIGNOREGUI`** (`ignore_ui.rs`, tests 3): scan mods dir, ignore cache load/save, checkbox list (LVS_EX_CHECKBOXES), check all/none, OK rebuilds `$G_IGNORE_ARR` + writes `ignore.cache` + calls real `buildmenu::update_build_menus` with `ignore_mods`. Fixes: help anchor notice, Esc/Enter, case-insensitive matching, atomic cache.
- **F55 `GLOBALFINDER`** (`finder_ui.rs`, tests 8): debounced search over `xml.list`/`_tAll` catalog, template filter, count states, QUICKDICT chooser (paged), OK returns GUID + `$LASTUSERINPUT`. Fixes: zero-match stale state, debounce loop, chooser selection/cancel.
- **F30 `SHOWITEMINFO`** (`iteminfo_ui.rs`, tests 3): dead form ported + filled from `ItemEditor`/`ItemModel` allocation/target fields; backdrop rarity, tooltip; blocking helper. Gaps: custom PNG icon not painted, region text absent.
- **F46 `MODCOLLECTGUIDS`** (`collectguids_ui.rs`, tests 6): dead form reconstructed (`MODCOLLECTSCANNER`+`MODCOLLECTGUIDS`+`MODCOLLECTFIXMOD`), scan mods, checklist, base GUID prompt, fix via backend `mod_collect_fix_mod`; cache purge/`RELOADAPP` honest notices.
- **F57 `CREATEDEMANDPREVIEW`** (`demand_ui.rs`, tests 11): 480×428 layered panel with 48 Basics/Luxury buttons, `DemandPreviewPanel` + `DemandsDatabase`/`DemandSummary`/`residents_max`/`GET*NEEDS`/`DEMANDSUPPLYSUM` backend, icon composites, `Temp/Population` copy with junction refusal/cleanup, class products; API documented for Product editor.
- **F45 `DISPLAYWINDOW` / F05 `TITLESPLASH` / F12,F13 `SHOWWAITSPLASH(2)`** (`overlay_ui.rs`, tests 11): `TransitionOverlay`/`DisplayWindowOptions`/`Desaturation` for all editor modes (36 runtime controls + menus reconciled to 61 inventory; draw rect fix; pure-Rust JPEG scaling), `TitlesSplash` 748×590 with skipped `wheel.gif` reported, `WaitSplash` F12 topmost/F13 not, singleton guard, localized pictures. Gaps: GIF animation, GDI+ desaturation, busy cursor.
- **F49 `INITHTML`/`SHOWHTML`/`HIDEHTML`/`CHECKHTML`/`INFOBOX`** (`html_ui.rs`, tests 8): 24-control form with read-only EDIT replacing ActiveX `Obj` (Win-1252→plain-text help extraction, anchor extraction, native back/forward history, fallback text, German fallback, `ShellExecuteW` for website/video). Gaps: no rich HTML/IE rendering.

## 11. Wave 5 — complete 63-form coverage, native runtime extras, CLI features and wiring (added 2026-12-29 ~03:00)

**Snapshot:** 2026-12-29 ~03:00 local (America/Chicago), mid-wave. Parallel agents were still
polishing the final form batch (`itempreview_ui.rs`, `cropsession_ui.rs`, `clonefarmfield_ui.rs`,
`infomsg_ui.rs`), `trigger_ui.rs`, `product_demand.rs` and the editor wiring passes; timestamps and
targeted runs below record the state at this instant. Sections 1–10 above are preserved unchanged
and keep their earlier-wave numbers.

### 11.1 Form coverage — all 63 forms

- **All 63 `GUICreate` forms are accounted for at this snapshot:** 9 native editors, 46 native
  dialogs/tools/overlays/splashes, 4 native helpers and 4 documented non-app AutoIt UDF examples.
  - **Editors (9):** F24 Product (`app.rs`), F36 Factory / F37 Farm + shared F34 Extras
    (`building_app.rs` / `building.rs`), F33 Item (`item_app.rs`), F32 Vehicle (`vehicle_app.rs`),
    F31 Public (`public_app.rs`), F51 Docklands (`docklands_app.rs`), F52 Research/GODLIKE
    (`research_app.rs`), F60 World Map/Session (`worldmap_app.rs`).
  - **Dialogs/tools/overlays/splashes (46):** F05–F09, F11–F23, F27–F30, F35, F38–F48, F50,
    F54–F59, F62, F63 plus the final-batch F10 `ITEMPREVIEW_INTERNAL` (`itempreview_ui.rs`),
    F25 `CLONEFARMFIELD` (`clonefarmfield_ui.rs`) and F61 `CROPSESSIONSHOT`
    (`cropsession_ui.rs`); F17/F38/F39 live in `infomsg_ui.rs`.
  - **Helpers (4):** F26 `GUILAYERED` (`icon_ui.rs`), F34 `CREATEINCIDENTINFECTABLEGUI` (shared
    Farm/Factory Extras), F49 `INITHTML`/`SHOWHTML`/`CHECKHTML`/`INFOBOX` (`html_ui.rs`),
    F53 `GETUSERVALUE` (`app::build_prompt` single-input prompt).
  - **UDF examples (4, non-app):** F01–F04 — AutoIt UDF example windows, not reachable from
    ModTool, documented as excluded.
- **Final batch (landed after the 02:40 `FORM_COVERAGE.md` snapshot; passing at ~03:03):**
  - **F10 `ITEMPREVIEW_INTERNAL`** — `itempreview_ui.rs` (57,283 B, landed 02:51; `itempreview_ui`
    **3 passed**): read-only layered item-preview panel resolving `Temp/export/current/assets.xml`
    or `EditorFiles/_tAll/<ID> *.xml`, rarity colours, `res/item_dict.txt` property rows and
    dynamic window height. Gaps: QuickLoad preview strip (`QUICKPREVIEW_INTERNAL`/`QUICKLABEL`),
    `SETNEXTMODEL` and model viewer left to the host editor.
  - **F61 `CROPSESSIONSHOT`** — `cropsession_ui.rs` (40,572 B; `cropsession_ui` **3 passed**):
    dead in 5.5 (0 callers), ported to close the inventory; crop rect
    `(0, 1086/1440×H)..(310/2560×W, +300/1440×H)` resized to 268×268, replaces one
    `<Region>/<layout>.png` in `res/Sessions`; desktop capture or caller-supplied image (no
    `WinActivate("Anno 1800")`/process check; `mapshot.bmp` written).
  - **F25 `CLONEFARMFIELD`** — `clonefarmfield_ui.rs` (36,607 B; `clonefarmfield_ui` **4 passed**):
    native F25 dialog delegating clone logic to `modtool_features::editors::clone_farm_field_wrapper`;
    field list from `_tFarmfieldsAll/xml.List`, name prompt + `CLEANSTRING` + `field_` folder
    writer; `PICKUPMODS` reported as an honest note.
  - **F17/F38/F39** — `infomsg_ui.rs` (50,642 B; `infomsg_ui` **5 passed**, fixed from the 02:29
    3/5 snapshot): non-blocking `SHOWINFOMSG` + `_PROGRESSON`/`_PROGRESSONSTART` overlays, timer
    via `tick_at`, tooltips/OK button, F38 topmost / F39 not.
- **Generated 50-form table (`src/form_data_extra.rs`, 1,018,993 B, 1.02 MB):** 50 forms,
  **1,510 controls**, **147 skipped** (145 runtime `ListViewItem` + 1 `GIF` [F05-I0001] + 1 `Obj`
  [F49-I0010]), **5 native `Kind::Group` frames** (F51-I0012, F52-I0035/F52-I0070,
  F54-I0015/F54-I0023), **6 menus / 44 items**, `inventory_total` 1,707, reconciliation residual 0.
  Control mix: Button 547, Pic 411, Label 254, Input 125, Checkbox 46, ListView 42, Updown 32,
  Radio 31, Edit 6, Tab 1, TabItem 5, Combo 2, ComboBoxEx 2, Group 5, Dummy 1. `form_tables_extra`
  7 tests pass.
- **Generator `tools/gen_form_data_extra.py`** is deterministic/idempotent: regenerating the table
  in memory from the read-only inputs at ~03:00 produced output byte-identical to the checked-in
  `form_data_extra.rs` (SHA-256 `994a25acd6051ec4…`, 1,015,020 chars; file on disk has CRLF).
- `FORM_COVERAGE.md` (34 KB, snapshot 02:40, file mtime 02:42) carries the complete F01–F63 table,
  status statistics, test matrix, honest gaps and reproduction commands, but still lists F25/F61/F10
  as placeholders and 51 targets / 312 tests — refresh pending (see §11.6).

### 11.2 Tool / dialog / helper module summary

Counts are `#[test]` runs passing at the 02:53 `verification.txt` / 02:56 docs snapshot or in the
03:03 spot checks noted; `(+lib n)` = module unit tests in `cargo test -p modtool-gui --lib`.

| Module | Forms | Tests | Key fixes / limits (1–2 lines) |
|---|---|---|---|
| `dialogs.rs` | F15, F18, F21, F23 | `dialogs` 14 (+lib 7) | Common `GET2VAL`/`YESNO`/`GETUSERVALUES`/`GETUSERGUID`; `BS_BITMAP` captions fixed, stale-description cancel leak fixed, strict decimal GUID range, `$CLOSE` timer via `tick_at`; local key pump, stay-on-top by ownership; dead helpers (`CREATEWINDOW`/`CREATEFRAME`/`_STRINGSIZE`) ported. |
| `pickers.rs` | F07, F08, F19, F20, F22, F62 | `pickers` 13 | `QUICKFROMDICT`/`FILEDLG`/`GETOBJECTPERCENT`/`GETOBJECTREPLACE`/`STRING_TO_BINARY`/`GETSESSIONNAME`; dedupe by value, checkbox `$CC` fix, safe FileDlg, `$RET2` output; mod-row colours now painted (`15,790,208` / `8,450,176`, sorted-safe); `$MUST_EXIST` signature-only, `DESATURATEGUI` replaced by disabling parent. |
| `choice.rs` | F09 | `choice` 4 (+lib 1) | `QUICKCHOICE` frameless owned popup, legacy `$OK`/`$CANCEL` naming kept 1:1, region rows; mod-range GUIDs (`>= 1400000000`) painted `$COL_MODCOLOR` after sort-resolved GUID column + `row_background()`; picker wiring in editors partial. |
| `quickload.rs` | F11 | `quickload` 3 | 780×640 layered `QUICKLOAD` recreated (43 native specs condensed from 70 call sites), categories, 4-column list, tags, search; global search approximates `FINDASSET`; model viewer / XML finder / mod deletion are honest notices. |
| `history_ui.rs` | F28 | `history_ui` 6 (+lib 4) | Duplicate legend dropped, inverted `$BTHLEGEND` fixed, delete-by-history-index, atomic workspace save, in-place language switch; `$LHHISTORYLIST` rows painted `COL_BACKCOLOR`/`COL_ORGCOLOR`/`COL_MODCOLOR` via `listview_set_row_color`; on-top via `form.set_topmost`; Win32 file dialogs, non-modal panel + blocking wrapper. |
| `icon_ui.rs` | F06, F26, icon chooser/library | `icon_ui` 13 | `IMPORTIMAGE` editor, `GUILAYERED`, 96-cell chooser, `GETITEMIMAGE`/`UPDATEICON`, `GENICONLIB`; color-key R/B byte order + alpha-0 range fixed, chooser off-by-one fixed, PNG/BMP/JPG/DDS in-process; TGA/GIF unsupported, no Win32 image lists, progress form not recreated. |
| `settings_ui.rs` | F16, F43, F44 | `settings_ui` 14 | `INILOAD` first-run, global settings (F43), About (F44); restored creation props, `LANGVALID` Start enable, save-on-close, language rebuild; QuickLoad/YESNO overlays/desaturation are hooks/notices, registry via direct advapi32 FFI. |
| `buildmenu_ui.rs` | F58, F59, F63 | `buildmenu_ui` 21 (+lib 1) | Real F58/F59/F63 forms on `modtool-features::buildmenu`; duplicate `$NEW` pairs, icon-cache filter, Africa nested-if, scratch-layout ModOps validated before writes, export tag/new_mods mirror, Save-As helper; `$LNEWMENUS` row colours for inserted entries via `COLORCTRL`; local `DynamicTips` `cbSize` fixed to 64 (unit test); pickers notices, `package_mod`/`CREATEMOD` not run, F59 `OUTPUTTRIGGERS` not generated, row icons not painted. |
| `menu_ui.rs` | F35 | `menu_ui` 9 | Dead Koda form made a live build-menu editor (7-column list, preview/markers, tier preview, Insert/Delete/Ctrl+M/Ctrl+B, fallback edit, output/export validated, F5 refresh, EN↔DE); QUICKLOAD pickers are requests/notices; no per-row colours in data (only control-wide text colour 16384 via `LVM_SETTEXTCOLOR`). |
| `guid_ui.rs` | F47 | `guid_ui` 3 (+lib 2) | `CREATEGUIDMGR`: mods/used-GUID lists, double-GUID scan, XML-aware atomic GUID replacement + all texts/`texts_*.xml`, registry seeded from caches/new_mods, strict decimal validation; row icon metadata only; help notice. |
| `fertility_ui.rs` | F29 | `fertility_ui` 3 (+lib 3) | 4 regional tabs × 28 boxes, `FERTUPDATE`/`FERTRESTORE`/`FERTSAVE`/`SEPMODLOAD`/`UNPACKMOD`/`PACKMOD`, validated XML, byte-identical unchanged selections, sanitized folder names; all 112 boxes now `Kind::Checkbox` (Africa explicit style 6) with `form.set_check_state`/`check_state` — former `Kind::Button` workaround removed; `MODBACKUP`/`MODDELETE` cleanup omitted. |
| `ignore_ui.rs` | F27 | `ignore_ui` 3 (+lib 2) | `CREATEIGNOREGUI`/`REREADIGNOREGUI`, ignore cache, check all/none, disable/enable rename, OK calls real `update_build_menus(ignore_mods)`; disabled `-name` rows painted `$COL_RED`; help notice. |
| `finder_ui.rs` | F55 | `finder_ui` 8 | Debounced `GLOBALFINDER` over `xml.list`/`_tAll` catalog, QuickDict chooser, zero-match reset, OK returns GUID; shipped `_tAll` absent → template lookups empty (`has_templates`), region column empty. |
| `iteminfo_ui.rs` | F30 | `iteminfo_ui` 3 | Dead-in-5.5 `SHOWITEMINFO` recreated from 15 controls, filled from `ItemEditor` allocation/target, rarity backdrop + tooltip; custom PNG icon not painted (`res/`-only runtime), region line omitted. |
| `collectguids_ui.rs` | F46 | `collectguids_ui` 6 | Dead/unreachable `MODCOLLECTGUIDS` form + reconstructed scanner/fix workflow on backend `mod_collect_fix_mod`, deterministic collision-free GUIDs; synchronous scan (no progress strip/WatchDog), cache purge/`RELOADAPP` notices. |
| `split_ui.rs` | F50 | `split_ui` 4 (+lib 3) | `CREATESPLITASSETSGUI`/`EXPORTTEMPLATES`/`SPLITASSETS`; ignored export result fixed, opens actual `Assets` folder, folder picker, progress phases; no F38 overlay, stock message boxes, no external RDA unpacker. |
| `emergency_ui.rs` | F41 | `emergency_ui` 4 (+lib 3) | `CREATEEMERGENCYGUI`; layered colour-key handle fix, strict manual GUID parse, dedupe, tolerant DOM trigger edit validated with `validate_export_modops`; pickers via callback seam/notice, `INFOBOX` opens help, `SHOWINFOMSG` message box. |
| `modman_ui.rs` | F42, F40 | `modman_ui` 7 | `CREATEMODMANGUI` + `CREATEJOINGUI`; no 7-Zip/WatchDog — packages composed in-process (`.pack_src` + 11 merged language docs), list refresh/activate/rename/delete, overwrite confirm; composer `$LPACKAGES` rows painted `$COL_RED`/`$COL_BLUE`; row icons metadata only, drag replaced by buttons/double-click, legacy `pack.7z` listed with notice. |
| `demand_ui.rs` | F57 | `demand_ui` 11 (+lib 2) | 480×428 `CREATEDEMANDPREVIEW` with 48 Basics/Luxury buttons, `DemandsDatabase`/`DemandSummary`/`residents_max`/`GET*NEEDS`/`DEMANDSUPPLYSUM`, icon composites, safe `Temp/Population` copy; Product wiring (`$DEFPOPULATION`/`$PRODPOP_*`) still pending; visual overlays/mouse-release wait omitted. |
| `overlay_ui.rs` | F05, F12, F13, F45 | `overlay_ui` 11 (+lib 2) | `DISPLAYWINDOW` (rect fixed to 1448×652, Rust scaling), `TITLESPLASH`, wait splashes F12 (topmost) / F13 (not), `DESATURATEGUI` parent-disable; topmost via `form.set_topmost`/`is_topmost`; gaps: `wheel.gif` skipped (`Kind::GIF`), fill animation/hue-sat not drawn, no cursor wait. |
| `html_ui.rs` | F49 | `html_ui` 8 (+lib 5) | `INITHTML`/`SHOWHTML`/`HIDEHTML`/`CHECKHTML`/`INFOBOX`; ActiveX/IE replaced by read-only multiline `EDIT` with plain-text help extraction, anchors, back/forward history; no rich HTML/CSS; website/video only `ShellExecuteW` URLs. |
| `createmod_ui.rs` | F14 | `createmod_ui` 15 | `CREATEMOD` packaging wrapper on `export` + `packaging::package_mod`: staging/atomic replace, validated `modinfo.json`, 11 texts, tag/desc, optional `AUTOINSTALL` via `ModStore`; Enter saves; no overlays/legacy `modinfo.Json`, row shading not painted, wrapper cleanup on replace not run. |
| `search_ui.rs` | F54 | `search_ui` 6 (+lib 6), `tool_ui_workflows` 5 | `FILTERXML` with in-process DOM evaluator replacing WatchDog.exe, off-screen filter selector kept 1:1, ComboBoxEx mapping, QuickFromDict result picker; wired as `$DEFXMLSEARCH`/F8 in 7 editors. |
| `translator_ui.rs` | F56 | `translator_ui` 5, `tool_ui_workflows` 5 | `GUITRANSLATOR`; fixed `$VEHICLEGUI` copy-paste bug, parent-control edits before `trans_ger.xml`, XPath interpolation/quote safety, `CREATELANGXML` structured errors; wired as `$BTTRANS` in 5 editors; GDI+ dimming/progress splash not ported. |
| `effectlist_ui.rs` | F48 | `effectlist_ui` 5, `tool_ui_workflows` 5 | `CREATEEFFECTLISTGUI`: `$BS_BITMAP` caption fix, validated `package_mod` instead of raw cache copies, trace cycles guarded, `GETOBJ` via catalog DOM; wired as `$BTNEWLIST` in Item; `_lEffectsMODs`/`_tAll` cache copies not written. |
| `infomsg_ui.rs` | F17, F38, F39 | `infomsg_ui` 5 | Non-blocking `SHOWINFOMSG` + compact/wide progress overlays, no `Sleep` loops, `$_CANCEL` caption/long-word measurement fixes, tooltips/OK, `$CLOSE` timer via `tick_at`, F38 topmost; unreachable BIG MesgBox skipped. |
| `clonefarmfield_ui.rs` | F25 | `clonefarmfield_ui` 4 | Native clone-farm-field dialog; backend `clone_farm_field_wrapper`, `_tFarmfieldsAll/xml.List`, prompt + `field_` folder; `PICKUPMODS` note; verified at 03:03 snapshot (file touched 02:57). |
| `cropsession_ui.rs` | F61 | `cropsession_ui` 3 | Dead session-screenshot crop tool ported to close coverage; crop/resize 268×268 and replace `<Region>/<layout>.png`; desktop capture or supplied image, `WinActivate` not reproduced; verified at 03:03 snapshot (file touched 02:57). |
| `itempreview_ui.rs` | F10 | `itempreview_ui` 3 | Read-only item preview panel (rarity colours, property rows, dynamic height); QuickLoad preview strip/`SETNEXTMODEL`/model viewer left to host; verified at 03:03 snapshot (file touched 02:57). |
| `quicksave.rs` (support) | — (`SAVEMODTOOLDATA`/`LOADMODTOOLDATA`/`DEFSAVE`/`DEFLOAD`/`SAVELANGUAGES`) | `quicksave` 16 (+lib 3) | `<ModTool>` block parse/load/write, `.quick` files + `SysListView32` sidecars, language file save, `ADDTHISTEXT`; shipped tree read-only. Not yet called from editor save/load/switch paths. |
| `trigger_output.rs` (support) | — (`OUTPUTTRIGGERS`/`MODCREATETRIGGER`/`IMPORTTRIGGERS`/`FINDTRIGGERS`/reset) | `trigger_output` 6 | GUI-side workflow over `modtool_features::triggers`, validates returned documents with `validate_export_modops`, trigger-control/radio snapshots; editor wiring pending. |
| `trigger_ui.rs` (support) | — (`$BTFINDTRIGGER`/`$BTIMPORTTRIGGER` chooser UI) | `trigger_ui` 5 | `TriggerChooser`/`TriggerChoiceAdapter`/`TriggerImportPicker` over `trigger_output`, `QuickChoice` and `FileDlgDialog`; `FINDTRIGGERS` candidates and `HANDLETRIGGERRADIO` sync helpers; editor wiring pending. |
| `product_demand.rs` (support) | — (`$PRODPOP*`/`$DEFPOPULATION` state machine) | `product_demand` 14 (+lib 5; doctest failing) | `PopulationDemandEditor` on `demand_ui` + `apply_menu_modops` (`XMLPATCH`), refresh/save demand values, residents max; 14 integration + 5 lib tests pass, `product_demand.rs` doctest (line 53) fails at snapshot; `app.rs` wiring pending. |
| runtime/workflow targets | — | `native_runtime_extras` 5, `native_runtime_fg_tips` 2, `tool_ui_workflows` 5 | Explicit button styles/check states/row colours/topmost; dynamic fg colour + runtime tooltips; cross-module F48/F54/F56 + helper dialogs/pickers workflows. |
| supporting modules | — | `packaging` 5, `guid_alloc` 2, `form_tables_extra` 7 (+ lib `loader` 1, `pretty_xml` 9, editor-module units) | `packaging::package_mod`/`validate_export_modops`; registered-creator GUID allocator; form-table parity; loaders. |

### 11.3 Native runtime additions (`native.rs` / `form.rs`)

- **`Kind::Group`** (`form.rs`, `native.rs`): `GUICtrlCreateGroup` → `BUTTON` + `BS_GROUPBOX`
  (`0x7`, no `WS_TABSTOP`); explicit `$WS_BORDER` keeps `BS_GROUPBOX`; classic theme applied.
  The generator now emits the 5 former skipped Group rows as native `Kind::Group` controls
  (`F51-I0012`, `F52-I0035`/`F52-I0070`, `F54-I0015`/`F54-I0023`); `docklands` and `research`
  editor evidence was regenerated post-flip (docklands 216 controls / 219 children, research
  93 / 94).
- **`ControlSpec.checked`** is applied at creation (`BM_SETCHECK` = 1 for Checkbox/Radio) instead
  of being ignored; apps still sync model state afterwards.
- **`NativeForm::listview_select`**: clears `LVIS_SELECTED | LVIS_FOCUSED | LVIS_CUT` on every
  item individually before selecting the target (previously a second selection could leave the
  first row selected); `LVIS_FOCUSED` corrected to `0x0001` (was wrongly `0x8` = `LVIS_CUT`).
- **ListView per-row background colours** (verified by `native_runtime_extras` 5):
  `listview_set_row_color(var, row, rgb: u32)` (RGB `0x00RRGGBB`, converted to `COLORREF`;
  `u32::MAX` clears the row), `listview_clear_row_color(var, row)`,
  `listview_clear_row_colors(var)`, `listview_row_color(var, row) -> Option<u32>`.
  `NM_CUSTOMDRAW` is delivered to the parent form's window procedure: ListViews without stored
  colours return `CDRF_DODEFAULT`; with colours `CDDS_PREPAINT` returns `CDRF_NOTIFYITEMDRAW` and
  `CDDS_ITEMPREPAINT` sets `clrTextBk` + `CDRF_NEWFONT` for coloured rows (`CDRF_DODEFAULT`
  otherwise); `NM_CUSTOMDRAW` is no longer queued as a `UiEvent::Notify`. Each `SysListView32`
  is subclassed (`listview_proc`) to release colour/proc state on `WM_NCDESTROY`; the form's
  `WM_DESTROY` and `NativeForm::drop` also clean up. Row colours follow rows on
  `listview_delete_selected`, are cleared by `listview_clear`/`listview_set_columns`, and
  `inspect::colored_listview_count()` exposes the live entry count for tests.
- **Check states + explicit checkbox/radio styles**: `set_check_state(var, u8)` / `check_state(var)
  -> u8` (`BM_SETCHECK`/`BM_GETCHECK`, 0 unchecked / 1 checked / 2 indeterminate);
  `set_checked` delegates with 1/0 and `is_checked` = non-zero state. `form::forced_style` for
  Checkbox/Radio now only forces `WS_TABSTOP`; `native_style` supplies the default
  `BS_AUTOCHECKBOX` (0x3) / `BS_AUTORADIOBUTTON` (0x9) only when `style & 0xF == 0`, preserving
  explicit `BS_AUTO3STATE` (6), `BS_AUTOCHECKBOX` (3), `BS_CHECKBOX` (2), `BS_3STATE` (5),
  `BS_AUTORADIOBUTTON` (9), `BS_PUSHLIKE|BS_AUTO3STATE` (0x1006) verbatim (fixes `$CMENUPOSITION`
  becoming `BS_GROUPBOX` 0x1007 and F29 Africa boxes 6 becoming 7; real click cycle
  0 → 1 → 2 → 0 tested).
- **`set_topmost(&self, bool)` / `is_topmost(&self) -> bool`**: `SetWindowPos(HWND_TOPMOST /
  HWND_NOTOPMOST)` with `SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER`;
  `SWP_NOOWNERZORDER` keeps the owner's z-order untouched and makes `WS_EX_TOPMOST` reflect
  immediately even on hidden never-shown windows; `is_topmost` reads `WS_EX_TOPMOST`.
- **`set_fg_color_var(var, Option<u32>)` / `fg_color_var(var) -> Option<u32>`**: dynamic text
  colour through `WM_CTLCOLOR*` without recreating the control (`None` restores default);
  verified by `native_runtime_fg_tips`.
- **Runtime tooltips**: `ensure_tip(var, text) -> bool` registers a tooltip on demand for controls
  without a spec tooltip (`TTM_ADDTOOLW` on the form's tooltip window), `update_tip(var, text)`
  updates ensured/spec tools (`TTM_UPDATETIPTEXTW`). **`TTTOOLINFOW.cbSize` is
  `offset_of!(TTTOOLINFOW, lpReserved)` (64 on x64), not `size_of::<TTTOOLINFOW>()` (72)** —
  passing 72 makes comctl32 reject `TTM_ADDTOOLW`/`TTM_GETTOOLINFOW`; verified by
  `native_runtime_fg_tips` 2 (`TTM_GETTOOLCOUNT`/`TTM_GETTOOLINFOW`). `buildmenu_ui.rs`'s local
  `DynamicTips::set_tip` had the same 72-byte bug and was fixed in the helper-adoption pass
  (lib unit test `buildmenu_ui::tests::dynamic_tips_register_real_tool_windows` checks
  `TTM_GETTOOLCOUNT == 1` after add/update).
- **`pump_messages` key forwarding**: `WM_KEYDOWN` is still turned into `UiEvent::Key` for
  shortcuts, but for `Edit` and `ComboBox` controls the message is also passed through
  `TranslateMessage`/`DispatchMessageW` so modal prompt text fields stay typable.
- **ComboBoxEx fix**: items are inserted with `CBEM_INSERTITEMW` and the list is reset with a
  `CB_DELETESTRING` loop on the inner ComboBox rather than `CB_RESETCONTENT`, avoiding heap
  corruption / stale child state from the old `CBEM_*`/`CB_RESETCONTENT` mix.
- **Helper-adoption pass (02:42–02:54):** `fertility_ui` tri-state boxes moved from `Kind::Button`
  style 6 to `Kind::Checkbox` style 6 and use `form.set_check_state`/`check_state`;
  `history_ui` (`$LHHISTORYLIST`, `origin_color`), `ignore_ui` (`$LIGNORELIST`, `COL_RED`),
  `modman_ui` composer (`$LPACKAGES`, `COL_RED`/`COL_BLUE`), `buildmenu_ui` (`$LNEWMENUS`,
  `COLORCTRL` for `entry.used` rows), `choice` (`$QPICKLIST2`, mod-range GUIDs `$COL_MODCOLOR`)
  and `pickers` (`$QPICKLIST2`, mod-row colours `15,790,208` / `8,450,176`) now paint their
  row colours (sorted-list-safe where `LVS_SORTASCENDING` applies); `history_ui` and `overlay_ui`
  use `form.set_topmost`/`is_topmost`; `buildmenu_ui` `DynamicTips` `cbSize` fixed (above).
  `menu_ui` has no per-row colour data (only control-wide text colour 16384), so nothing to
  paint there; per-row image lists/icons (`LVSETIMAGE`, `lv_mod.bmp`, `iteminfo_ui` PNG icon)
  remain metadata-only because `native.rs` still has no image-list API.
  `FORM_COVERAGE.md` §gaps and `tool-ui-evidence.md` §2 still contain pre-adoption
  “not painted / workaround” notes.

### 11.4 Editor wiring (passes 1–3 landed; pass 4 in progress at snapshot)

- **Tools menus (passes 1–2, present in source at 02:59):** Product (`app.rs`), Farm/Factory
  (`building_app.rs`), Item (`item_app.rs`), Vehicle (`vehicle_app.rs`), Public (`public_app.rs`),
  Research (`research_app.rs`) and World Map (`worldmap_app.rs`) handle `$M_DEFGLOBAL` (settings),
  `$M_DEFSETTINGS` (about), `$M_DEFWORLDMAPPER`, `$M_DEFICONLIB`, `$M_DEFSPLITTER`,
  `$M_DEFEMERGENCY`, `$M_DEFMODMAN`, `$M_DEFCOMPOSE`, `$M_DEFGUIDMGR`, `$M_DEFFERTILITY`,
  `$M_IGNOREMODS`; `$M_DEFBUILDMENU` plus `$M_BM_*` (`$M_BM_ADDSUBMENU`, `$M_BM_DELCUSTOMMENU`,
  `$M_BM_EDITMENU`, `$M_BM_PRODCHAINS`, `$M_BM_SUBMENUS`, `$M_BM_ADDPRODCHAIN`, and World Map's
  `$M_BM_ADDMODERATE`/`ADDCOLONY`/`ADDARCTIC`/`ADDAFRICA`/`RENAME`/`DELETE`) are handled in
  Farm/Factory, Item, Public and World Map. Docklands has fewer tools-menu hooks (4 `not_ported`
  call sites; no `$M_DEF*` menu items in `docklands_app.rs` at snapshot).
- **Sidebar / editor switches:** `App::run_loop` dispatches all 9 `EditorKind` variants
  (Product, Farm, Factory, Item, Vehicle, Public, Docklands, Research, World Map), F1–F6 and
  sidebar clicks use `request_editor`; `$DEF*` switches and `$M_DEFWORLDMAPPER` are wired across
  the main editors.
- **Sandbox roots:** every editor resolves a writable app root for tool dialogs/wrappers
  (`--modtool-dir`/`--app-dir` or `<workspace>/target/tmp/<name>`, e.g. `research-app`,
  `docklands_workspace`, with system-temp fallback); shipped `ModTool_5.5` is read-only.
- **Pass 3 (search/translator/icon chooser/effect list — present in tree at 02:59):**
  `$DEFXMLSEARCH` / F8 opens `search_ui` `FILTERXML` in 7 editors (Product, Farm/Factory, Item,
  Vehicle, Public, Research, World Map); `$BTTRANS` opens `translator_ui` `GUITRANSLATOR` in
  Product, Item, Vehicle, Public and Research; `$BTICON` opens the `icon_ui` chooser/`GETITEMIMAGE`
  in 5 editors (Product, Farm/Factory, Item, Vehicle, Public; Research/World Map reference
  `icon_ui` helpers only); `$BTNEWLIST` opens `effectlist_ui` in Item; `$BTDONATE` opens About from Product,
  Item, Vehicle, Public and Research. Product `not_ported` call sites dropped from 20 (02:56
  doc) to 15 in source at 02:59 (11 distinct messages), e.g. `$DEFXMLSEARCH`, `$BTTRANS`,
  `$BTICON`, `$BTNEWLIST` are no longer notices.
- **Remaining honest `not_ported` notices at snapshot:** Product still reports `$BTFINDER`
  (GLOBALFINDER), `$BTFINDERCUR` + `$M_HIST_DEL`/`$M_HIST_SHOW` (history /
  `CHECKHISTORY`), `$DEFPOPULATION` and `$PRODPOP_*` (demand preview/editor),
  `$BTIMPORTTRIGGER`, producer/consumer list, warehouse icon grid, `GENICONLIB`, object-ID cache
  chooser and help viewer; other editors keep similar notices (call-site counts at 02:59:
  building 28, item 31, vehicle 24, public 27, research 18, worldmap 11, docklands 4).
- **Pass 4 / not yet wired (at ~03:00):**
  - **History panel** (`history_ui.rs`): no editor references `crate::history_ui` yet; the
    `$M_HIST_DEL`/`$M_HIST_SHOW` menu items in the main editors route to
    `not_ported("History/finder (CHECKHISTORY)")`, and `$BTFINDERCUR` still shows the history
    notice.
  - **Trigger find/import**: `trigger_ui.rs` (5 tests) and `trigger_output.rs` (6 tests) landed
    but no editor references either yet; Product `$BTIMPORTTRIGGER` is still a notice and
    trigger finder/import wiring is pending.
  - **Quick-save / `<ModTool>`**: `quicksave.rs` (16 + 3 tests) is not yet called from editor
    load/save/switch/export paths.
  - **Trigger output export**: `trigger_output.rs` `OUTPUTTRIGGERS`/`MODCREATETRIGGER` is not yet
    called from editor export paths (F59 `OUTPUTTRIGGERS` still `triggers_xml = None`).
  - **Demand editing**: `product_demand.rs` (14 integration + 5 lib tests) and `demand_ui.rs`
    (F57, 11 tests) are not wired into Product `$DEFPOPULATION`/`$PRODPOP_*` (still notices).
  - **Pickers / model viewer**: QUICKLOAD/QUICKCHOICE picker wiring remains partial; tool
    modules (`menu_ui`, `buildmenu_ui`, `emergency_ui`, `modman_ui`, `split_ui`, …) expose picker
    request seams/notices for some tiles/objects; the model viewer replacement, warehouse icon
    grid and producer/consumer lists remain open.
  - No `crates/modtool-gui/evidence/editor-wiring-evidence.md` exists on disk; wiring evidence
    currently comes from source/tests, `README.md` and `docs/IMPLEMENTATION_STATUS.md`.

### 11.5 CLI — `modtool features` (16 subcommands) and `doctor`

`modtool features <command>` exposes the ported feature backends used by the GUI. All commands
accept `--json`; inputs are explicit paths, output is read-only unless `--out` is given, output
guards refuse input/app-dir/shipped-tree targets, and `split-assets`/`export-templates`/
`icons-library` support `--dry-run` (see `docs/FEATURES_CLI.md`, updated 02:56).

| Command | Purpose (AutoIt / backend) |
|---|---|
| `split-assets` | Split `assets.xml` into per-asset ModOps under `<out>/Assets` (`SPLITASSETS`, `modtool-anno::legacy_split`). |
| `export-templates` | Export `templates.xml` with translated comments (`EXPORTTEMPLATES`). |
| `icons-scan` | Build icon/region/input/output dictionaries from EditorFiles (`SCANOBJECTIO`), JSON report via `--out`. |
| `icons-library` | Generate icon-library PNGs from cache/explicit mappings (`GENICONLIB`, DDS→PNG in-process). |
| `mods-list` | List active/passive/source mods and find a GUID (`REFRESHMODMANLISTS`/`MODFIND`). |
| `settings-show` | Read `AssetEditor.ini` and defaults (read-only). |
| `history-parse` | Parse `.wsp` workspace files and report entries/truncation. |
| `assets-origin` | Classify GUIDs by origin (`ASSETTYPE`: original / `_MOD` wrapper / mod-range). |
| `buildmenu-using` | Find menus using an object/chain and inspect wrappers (`MENUSUSING`/`GETPRODCHAIN`). |
| `buildmenu-prodchain` | Inspect production-chain wrappers and binary/ternary layouts (`NEWPRODCHAIN_LOAD`). |
| `translation-create` | Create/complete language XML files (`CREATELANGXML`), with overwrite/input guards. |
| `translation-rows` | List translation rows from language XML (`REFRESHTRANSLIST`). |
| `guid-scan` | Report duplicate GUIDs and separator folders across mods (`SCANDOUBLEGUIDS`). |
| `triggers-render` | Preview trigger/reset ModOps for all modes (`OUTPUTTRIGGERS`), optional `--out`. |
| `guid-check` | Report used-GUID collisions, duplicates and range reasons (`GUIDCHECK`/`GETUSEDGUIDS`/`GuidCache`). |
| `costs` | Inspect cost slots/templates and preview ModOps in memory (`XMLGETCOSTSFARMSFACTORIES`/`XML_GET_COSTS`/`COST_BT_RESTORE`). |

- **`doctor` capabilities:** `modtool doctor --json` reports all 16 booleans under
  `capabilities.features_cli` (`split_assets`, `export_templates`, `icons_scan`, `icons_library`,
  `mods_list`, `settings_show`, `history_parse`, `assets_origin`, `buildmenu_using`,
  `buildmenu_prodchain`, `translation_create`, `translation_rows`, `guid_scan`, `triggers_render`,
  `guid_check`, `costs`); text output prints the feature command lines (including the extended
  batch).
- **Tests:** `cargo test -p modtool-cli` → **27 passed** (4 unit + 9 `tests/cli.rs` + 14
  `tests/features.rs`) per the 02:56 docs; `tests/features.rs` covers all 16 commands and the
  help/doctor advertisement test. `verification.txt` (02:53) records the pre-third-batch count of
  25 (before `guid-check`/`costs` integration tests landed). Known doc lag:
  `crates/modtool-cli/src/commands/features.rs` header table still lists only the first 6
  commands while help/`doctor` advertise 16.
- **Intentionally unexposed APIs** (listed in `docs/FEATURES_CLI.md`): GUID repair/release
  writes, cost writes, translation reset/upsert writers, interactive trigger import/cache state,
  history workspace writes, build-menu editor actions, destructive mod-manager operations,
  editor controller state and export/packaging saves.

### 11.6 Verification, evidence and pending items

- **Evidence docs:** `crates/modtool-gui/evidence/tool-ui-evidence.md` (53 KB, synced ~02:52) —
  per-module AutoIt line maps, fixes, gaps, native-runtime notes; 22 baseline tool/dialog targets
  (182 passed) + 11 additional tool/runtime/workflow targets (62 passed) = **33 targets, 244
  passed, 0 failed** at 02:53. `crates/modtool-gui/evidence/verification.txt` (13.7 KB, refreshed
  02:53) records those 33 targets/244 passed, GUI lib 70 at that run (now 71), engine
  `modtool-features` **414 passed** (17 result lines), `modtool-mods` **85 passed**, `modtool-cli`
  25 at that run (now 27), `cargo check --workspace --exclude modtool-gui` clean, and the six
  editor `--dump-report` files regenerated 02:46 post-Group-flip: item 549 child HWNDs, vehicle
  252, public 291, docklands 216 controls/219 children, research 93/94, worldmap 50 (all six runs
  exit 0). The base Product-era and wave-2/3 blocks are preserved.
- **Editor evidence reports on disk:** `evidence/native-report-{item,vehicle,public,docklands,research,worldmap}.txt`
  (regenerated 02:46) plus earlier `native-report.txt`,
  `native-report-de.txt`, `native-report-manual-guid.txt`, `native-report-switch.txt`,
  `native-report-{farm,farm-de,farm-extras,factory,factory-slot}.txt`, building
  interaction/export/UIA logs and `uia-controls.tsv`/`uia-summary.txt`.
- **Snapshot checks at ~03:00–03:03 (this section's author, tree state):** 57 integration target
  files under `crates/modtool-gui/tests/` containing **346 `#[test]` functions** (matches
  `IMPLEMENTATION_STATUS.md` 02:56); `cargo test -p modtool-gui --lib` → **71 passed, 0 failed**
  (70 in the 02:53–02:56 docs plus the new `buildmenu_ui::tests::dynamic_tips_register_real_tool_windows`
  unit test added with the helper-adoption pass).
  Targeted results re-verified at ~03:03: `itempreview_ui` 3, `product_demand` 14, `trigger_ui` 5,
  `clonefarmfield_ui` 4, `cropsession_ui` 3, `infomsg_ui` 5, `quicksave` 16, `trigger_output` 6,
  `native_runtime_fg_tips` 2, `native_runtime_extras` 5, `choice` 4 — all passed. `cargo test
  -p modtool-gui --doc` → 2 passed, 1 failed (`product_demand.rs` line 53) at snapshot.
  In-memory regeneration of `form_data_extra.rs` was byte-identical (SHA-256
  `994a25acd6051ec4…`).
- **Coverage docs:** `crates/modtool-gui/FORM_COVERAGE.md` (34 KB, snapshot 02:40) is the full
  F01–F63 matrix with the 9-editor / dialogs / helpers / UDF split and reproduction commands; it
  **predates** the F25/F61/F10 landings, the helper-adoption pass and later test counts and needs
  a refresh. `docs/FEATURES_CLI.md` and `docs/IMPLEMENTATION_STATUS.md` were refreshed 02:56,
  `README.md` at 02:59; `docs/PORT_GOAL.md` (02:08) still shows the earlier mid-wave snapshot.
- **In progress / pending (honest list):**
  - Final-batch files were still being touched at 02:57–02:58 (`itempreview_ui.rs` 57,283 B,
    `cropsession_ui.rs` 40,572 B, `clonefarmfield_ui.rs` 36,607 B, `infomsg_ui.rs` 50,642 B,
    `product_demand.rs` 107,510 B, `trigger_ui.rs` 51,005 B); targeted tests pass at 03:03 but
    final stabilization/re-run is pending.
  - `product_demand.rs` doctest (line 53) still fails; editor wiring pass 4 (history panel,
    trigger find/import, quick-save/`<ModTool>`, `trigger_output` export, `product_demand` +
    `demand_ui` Product demand wiring, remaining QUICKLOAD/QUICKCHOICE pickers, model viewer).
  - Documentation refresh: `FORM_COVERAGE.md` (F25/F61/F10, 57 targets/346 tests, helper-adoption
    row colours, F29 Checkbox), `tool-ui-evidence.md` §2 stale “not painted/workaround” rows and
    F10/trigger_ui/product_demand status, `verification.txt` (new targets, lib 71, cli 27,
    doctest status), `PORT_MATRIX.md` body, `features.rs` CLI header table (6 → 16), and the
    `PORTING_REPORT.md` opening wave-1 scope table.
  - Final whole-workspace verification not yet run after the newest waves:
    `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
    `cargo fmt --check`, fresh release build and release evidence.
  - Known runtime approximations remain: ActiveX/IE replaced by plain-text `EDIT` help; `Kind::GIF`
    unsupported (`wheel.gif` skipped); no GDI+ desaturation/toast/fill animations or cursor-wait;
    no ListView per-row image lists/icons; F29 `MODBACKUP`/`MODDELETE` cache cleanup omitted;
    F60 route polyline/Ctrl+drag editing and runtime flag slots not painted; F53 single-input
    prompt subset; external 7-Zip/`WatchDog.exe`/helper processes replaced by in-process code or
    honest notices.
  - **In-game loading validation** on the user's machine remains the human-only acceptance step.

## 12. Wave-5 close-out verification addendum (2026-12-29 ~03:16)

Appended addendum only — §1–§11 above are preserved unchanged. Supporting evidence:
`evidence/verification.txt` (release section + 03:07 counts), `evidence/tool-ui-evidence.md`
(03:11), `evidence/distribution-integrity.txt` (03:10), `FORM_COVERAGE.md` (03:16 snapshot) and
`docs/FEATURES_CLI.md` (03:14).

### Verification summary (03:04–03:16)

| Area | Result |
|---|---|
| Full GUI suite (03:07–03:14) | `cargo test -p modtool-gui --no-fail-fast` → **57 integration targets, 347 tests passed, 0 failed**; lib **71 passed**; doctests **3 passed** (`demand_ui`, `product_demand`, `quicksave`); **421 passed total** |
| GUI clippy (03:12) | `cargo clippy -p modtool-gui --all-targets -- -D warnings` → **clean** (as of 03:12, after fixing `tests/itempreview_ui.rs` and `tests/item_app.rs`) |
| Non-GUI clippy | `cargo clippy --workspace --exclude modtool-gui --all-targets -- -D warnings` → **clean** (the 9 + 5 `modtool-gameindex` findings fixed) |
| Engine / CLI tests | `modtool-gameindex` **22 passed / 2 ignored**; `modtool-cli` **29 passed** (4 unit + 9 `cli` + 16 `features`); `modtool-features` **414 passed**; `modtool-mods` **85 passed** |
| Release build (03:04) | 0 warnings / 0 errors; 7 `evidence/release-native-report-*.txt` matching the debug reports line-for-line (normalized `load_ms`); release CLI smoke passed |
| Distribution integrity | `ModTool_5.5/` **1,566/1,566 files SHA-256 match**, 0 extra/missing, root hygiene clean, no external helper-process invocation in runtime code (`evidence/distribution-integrity.txt`) |

### CLI and documentation refresh

- **CLI:** `modtool features` exposes **18 subcommands** — the 16 recorded in §11.5 plus
  `guid-release-preview` (`RELEASEUNUSEDGUIDS` dry run) and `translation-reset` (`GUITRANSLATOR`
  Reset); `doctor` advertises all 18 flags; reference in `docs/FEATURES_CLI.md`. The brief
  03:04–03:10 debug `modtool` stack overflow (9 `cli` + 16 `features` failures) was fixed by
  boxing the clap `Args` structs; debug CLI tests now pass (29).
- **Docs / evidence refreshed:** `crates/modtool-gui/FORM_COVERAGE.md` (**63/63 forms covered,
  0 placeholders** — 59 native forms + 4 non-app UDF examples),
  `crates/modtool-gui/evidence/tool-ui-evidence.md` (**36 tool/runtime targets, 269 passed**),
  `crates/modtool-gui/evidence/verification.txt`, `docs/FEATURES_CLI.md` (18 commands); `README.md`,
  `docs/IMPLEMENTATION_STATUS.md`, `docs/PORT_GOAL.md` and `crates/modtool-gui/PORT_MATRIX.md`
  being finalized at addendum time.

### Honest pending at addendum time

- **Editor wiring pass 5 in progress:** Product export demand fragment, history panel
  `$M_HIST_DEL`/`$M_HIST_SHOW`, optional `OUTPUTTRIGGERS` export appending;
  `<ModTool>`/`DEFSAVE`/`DEFLOAD`/`SAVELANGUAGES` confirmation in editor save flows; `$BTPEEK`;
  trigger target pickers; remaining QUICKLOAD pickers; model-viewer replacement.
- **Known runtime limits:** ActiveX/IE replaced by plain-text `EDIT` help; GIF (`wheel.gif`),
  toast/fill animations and GDI+ desaturation not drawn; ListView per-row icons/image lists
  unported; legacy `pack.7z` listed/deletable with an honest notice; external 7-Zip/`WatchDog.exe`/
  helper processes replaced by in-process code or honest notices.
- **Formatting / final close-out:** `cargo fmt --all` formatting pending (12 files listed at
  03:14; CLI agent/tests being formatted); the lead runs the final `cargo fmt --all`, release
  rebuild and final workspace verification after the newest edits settle.
- **Human-only:** in-game loading validation on the user's machine remains the acceptance step.

### 12.1 Snapshot reconciliation (2026-12-29 ~03:25)

Appended reconciliation only — §1–§12 above are preserved unchanged. The numbers in §11 and the
early §12 addendum (03:05–03:16 snapshots) are point-in-time records now superseded by later
landings documented in `FORM_COVERAGE.md` (03:20 snapshot: **63/63 forms covered, 0 placeholders;
57 integration targets / 347 tests; 71 lib unit tests; 3 doctests; `product_demand` 15 tests with
its doctest passing**) and in the refreshed `README.md` / `docs/IMPLEMENTATION_STATUS.md` (both
rewritten 03:18, with 03:15 snapshot text); §11/§12 references to their 02:59 text are therefore
superseded as well.

Superseded specifics (current state at ~03:25):
- **Tools/helpers:** `search_ui` has **7** tests. `product_demand` has **15** tests and is wired
  into Product `app.rs` (`$DEFPOPULATION` / `$PRODPOP_*` demand preview/editor);
  `trigger_output`/`trigger_ui` are wired into editors (`$BTFINDTRIGGER` / `$BTIMPORTTRIGGER`);
  `history_ui` is wired in **6 editors** (`$M_HIST_DEL` / `$M_HIST_SHOW`); `append_export_triggers`
  is wired in **5 editor exports**; `quicksave` `$BTRELOAD` sandbox clear is wired in **5 editors**;
  Docklands' default `mods_root` is redirected to a writable sandbox.
- **CLI:** **18 subcommands / 29 tests** (the debug stack overflow is fixed; release smoke reports
  **18/18 flags**).
- **Verification:** non-GUI clippy is clean; non-GUI workspace tests are **60 targets / 754 passed
  / 5 ignored**; full GUI suite passed **57 targets / 347 tests at 03:14** (a post-pass-5 re-run
  is pending); GUI clippy is clean.
- **Pending lead close-out:** `cargo fmt --all` and the final release rebuild/verification.

## 13. Wave 6 / 6c progress (2026-12-29 ~06:30)

> **Historical snapshot (16:20–16:30 -06:00) — superseded by §14 below (Wave 7 progress, 2026-12-29 ~17:45–17:55).** Preserved as written.

Appended section only — §1–§12 above are preserved as written. Companion evidence:
`crates/modtool-gui/evidence/wave6-evidence.md` (new structured snapshot),
`crates/modtool-gui/evidence/tool-ui-evidence.md` §8, and the dated Wave 6/6c update block
at the top of `crates/modtool-gui/FORM_COVERAGE.md`. The heading keeps the requested
nominal `~06:30` wave marker; the live verification for this sync ran at
2026-12-29 16:20–16:30 -06:00 (environment clock). Only completed items are reported as
done; concurrent work is listed as in progress with its owner.

### Completed Wave 6 / 6c work

- **L8 — Editor pass 6 (5 main editors + modman):** `<ModTool>` block (`SAVEMODTOOLDATA`
  48733–48851) in Product, Farm/Factory, Public, Item and Vehicle exports via
  `app.rs::modtool_author` / `base_modtool_data` / `apply_export_modtool_block`
  (Product product-lists + regions; Farm/Factory regions + effect-lists and Factory
  production chain; Public menu-string + regions + effect-lists; Item harbour activity +
  origins + craftable; Vehicle shared version/author/trigger). New lib test
  `export_modtool_block_inserts_shared_and_editor_fields` (`app.rs:4353`). `INFOBOX`
  (68268–68274) → in-process `html_ui::HtmlPanel` (F49) with
  `dispatch_help`/`help_panel`/`open_help`; `$BTFINDER`/`$BTFINDERCUR` →
  `finder_ui::global_finder` (`GLOBALFINDER` 71287–71504) in all five editors. Optional
  `$BTPEEK` remains deferred to the L17 effectlist helper.
- **L9 — Native ListView per-row icons (`native.rs`):** `listview_enable_icons` (16×16
  default auto-enable, 8..=64 clamp), `listview_set_item_icon`,
  `listview_clear_item_icon`/`listview_clear_item_icons`, `listview_item_icon`,
  `listview_has_icons`, `listview_image_list_count`; thread-local per-control state,
  `HIMAGELIST` `LVSIL_SMALL` via `LVM_SETIMAGELIST`, item image via `LVITEMW`/
  `LVM_SETITEMW` (text/state preserved), shared case-insensitive file→index cache,
  display-row semantics under `LVS_SORTASCENDING`, cleanup on `WM_NCDESTROY`, parent
  `WM_DESTROY` and `NativeForm::drop`. Adopted in `modman_ui.rs` (manager
  `$LSOURCEMOD`/`$LACTIVE`/`$LPASSIVE`, composer `$LSOURCEPCK`/`$LPACKAGES`, display-order
  colour + icon composition, language rebuild repaint) and `guid_ui.rs` (`$LVMODS`
  `lv_mod.bmp`). `tests/native_listview_icons.rs` 4 passed; `modman_ui` 7 + `guid_ui` 3
  passed. Deviations: BMP transparency only via image alpha (PNG); only `res/` resource
  names resolved.
- **L10 — Docklands / World Map / Research gap pass:** Docklands F8 XML search via
  `search_ui::filter_xml` (F54) + sandbox `filterxml` presets and `$DEFXMLSEARCH` arm,
  `INFOBOX` → native `HtmlPanel`; `$DEFTOOLS` documented no-op (no F51 control/menu);
  F9/`ImportObject` notices (no retail catalog loader). WorldMap `$BTHELPREPLACETRELAWNEY`
  opens `HtmlPanel` at `#trelawney`; `.7z` session-set load/save notices. Research
  `$BTFINDER` via `finder_ui::global_finder` merged catalog, `$BTFINDERCUR` no-op per
  source, sandbox mirroring of `_lPopulation`/`_pProducts*`/target lists into
  `<work_root>/EditorFiles`, CP1252 `xml.list` lossy decode; F8 has no catalog loader.
  Recorded L10 tests: `docklands_app` 6, `docklands_window` 3, `worldmap_app` 5,
  `worldmap_window` 1, `research_app` 5, `research_window` 2 = 22 passed; live re-run in
  this sync passed `docklands_app` 6, `worldmap_app` 5, `research_app` 5 (window targets
  not re-run here).
- **L11 — `BuildMenuContext` `GuidAllocator`:** `from_resources_with_options` (line 737),
  `from_resources_with_allocator` (749), `from_launch_options` (763), `with_catalog`
  (777), `with_allocator` (785), `next_guid()` (807); registered creator-range
  allocation reserving `used_guids`/companions/catalog/dictionary GUIDs with legacy
  `1400000000` fallback (unchanged when allocator is `None`). Applies to F58/F59 new
  assets, reload, `DO_ONCE` burn, rename/insert re-allocation and L17 trigger GUIDs; F63
  keeps its allocator path. `tests/buildmenu_ui.rs` 3 allocator tests
  (`allocator_uses_registered_creator_range_and_guards` 3296,
  `from_launch_options_validates_creator_and_registry` 3381,
  `f58_f59_new_assets_use_registered_range_and_f63_keeps_allocator` 3440).
- **L12 — Native model viewer (`model_viewer.rs`, 54,592 B):** `ModelViewer`
  (`MODELVIEWER` 76610–76643) with resizable native window, `$MV_PREVIEW`, localized
  labels/title, `$BTCLOSE`, `$MV_STATUS`, placeholder labels + generic
  `back_factory.bmp` fallback, preview resolution order `preview_file` → model/sibling
  image → `res/` → `back_factory.bmp`; `ModelChooser`/`choose_model` (`GETMODEL`
  72576–72581, `_lModels*`), `ModelViewerOptions::{for_model_guid, for_file}`,
  `model_viewer_button_image`. `tests/model_viewer.rs` 6 passed. Deviations: no external
  `ModelView.exe`; 2D preview only (no `.cfg`/`.fc`/`.rdm` 3D geometry/camera);
  `model.txt`/`model.ok` sidecar writes dropped (in-process state); `MODGETREGION`
  caller-supplied.
- **L13 — `picker_support.rs` (17,369 B):** read-only EditorFiles cache helpers
  (`list_cache_entries_in`/`list_cache_entries`, `resolve_folder`, `filter_folders`,
  `list_filter_entries`, `apply_texts`, `quick_options`, `pick_entries`/
  `pick_from_filter`/`pick_guids`, `read_id_cache`/`pick_from_id_cache`,
  `pick_object_percent`/`pick_object_replace`) plus CP1252/UTF-16 `xml.list`/cache decode
  fix (`_lPopulation` 13 entries incl. `114330 [Älteste].xml`).
  `tests/picker_support.rs` 6 passed.
- **L14 — `PICKER_WIRING_PLAN.md`:** updated (12,208 B, mtime 16:11:58) with helper map,
  in-process catalog queries including related items, special flows (IMPORTOBJECT,
  trigger targets, model viewer, effect-list peek, skins), Wave 7 ordering.
- **L15 — `catalog_query.rs` (14,777 B):** in-process WatchDog replacements —
  `show_producer` (`SHOWPRODUCER` 43794–43802), `show_consumers` (`SHOWCOSUMENTS`
  43803–43807), `assets_with_descendant_path`/`assets_with_descendant_value`, plus new
  `find_related_items`/`RelatedItemsReport`/`related_item_filename` for
  `SHOWRELATEDITEMS`/`$BTSHOWMYITEMS` (43757–43779, 52051–52052; direct + indirect item
  rules, WatchDog first-match order, `GUID [Name].xml` with `"name"` fallback).
  `tests/catalog_query.rs` 3 passed. Not yet referenced by editors (`catalog_query::`
  0 refs in `src/` at 16:20 snapshot).
- **L16 — Trigger target pickers (`trigger_ui.rs`):** `pick_trigger_target`/
  `trigger_target_filter`/`trigger_target_entries`/`trigger_target_label`, filters
  `_lPopulation` (populations) and
  `_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods`
  (objects; `CHECKTRIGGERRADIO` 52262–52321, `$FLTALLBUILDINGS` 39320),
  `trigger_output::{TriggerTargetKind, trigger_target_vars}`,
  `participant_quick_update` for `$CPARTICIPANTSQUICK`/`UPDATEPARTICIPANT`
  (48264–48304, not a list picker). `tests/trigger_ui.rs` 8 passed. Deviations: F07
  400×300 flattened picker vs source 780×640 tabbed QuickLoad; objects flattened to 372
  distinct GUIDs from shipped caches; 13 population entries via lossy Latin-1 fallback
  (central decode also fixed in L13); `initial` accepted for symmetry only.
- **L17 — F59 `OUTPUTTRIGGERS` in `buildmenu_ui.rs`:** `NEWPRODCHAINWRITEFILE`
  (76518–76547) calls `OUTPUTTRIGGERS($APPTEMP & "temp_trigger.xml", $ID, "")`
  (76529–76530), deletes stale chain/trigger ModOps (76531–76539), appends the new chain
  (76540) and merges via `MERGEXML` (76541). F59 has no trigger radios, so the source
  takes `OUTPUTTRIGGERTRUE` (54730–54779): one always-true trigger with allocated trigger
  GUID (`GETFREEGUID` in `OUTPUTTRIGGERHEADER` 54717–54729, rendered by
  `triggers::render_trigger_fragment`, allocated through `BuildMenuContext::next_guid()`),
  `ActionUnlockAsset` unhide+unlock of the chain GUID, `TEXTFORID` comment and
  `AdditionalParticipants` footer. Both `$BTSAVE` and `$BTINSERT` paths pass
  `triggers_xml: Some(...)`, validate chain+trigger, and no longer emit the
  “OUTPUTTRIGGERS is not ported” note. F58 `NEWMENUWRITEFILE` (76495–76517) never calls
  `OUTPUTTRIGGERS` in the source, so menu writes remain trigger-free. **No backend
  change was needed:** `new_prodchain_write_file` already removes asset/trigger ModOps
  referencing the chain GUID and merges `triggers_xml` via `merge_modops_fragment`;
  backend test `new_prodchain_write_file_merges_triggers_and_replaces_old_entries`
  verified 1/1. `tests/buildmenu_ui.rs` 25 passed (new
  `f59_outputtriggers_generate_merge_and_remove_stale`, helper
  `assert_chain_trigger_modop`).

### Verification state (live re-check 2026-12-29 16:20–16:30 -06:00)

- GUI lib: `cargo test -p modtool-gui --lib` → **75 passed, 0 failed** (vs 71 at the
  03:16 addendum).
- Live re-verified integration targets (**15 targets, 92 passed, 0 failed**):
  `native_listview_icons` 4, `modman_ui` 7, `guid_ui` 3, `model_viewer` 6,
  `picker_support` 6, `catalog_query` 3, `trigger_ui` 8, `buildmenu_ui` 25,
  `docklands_app` 6, `worldmap_app` 5, `research_app` 5, `item_app` 3, `vehicle_app` 5,
  `public_app` 3. A first 16:20 `modman_ui` run was transient 6/7
  (`modman_descriptions_help_and_errors` at `tests/modman_ui.rs:887`) while the
  tool-dialog `HtmlPanel` adoption (L17, another agent) was mid-edit; after the owner's
  16:25 update the 16:29 retry with `MODTOOL_OFFSCREEN_UI=1` passed 7/7. A transient
  foreign compile error (`App::handle_click` missing while editors were being edited)
  cleared on retry.
- Not re-run here: L10 `*_window` targets (3/1/2), `app.rs`/`building_app.rs` editor
  targets, full GUI suite/doctests, workspace clippy/fmt/release/distribution integrity.
  The live test tree at 16:29 contained 62 integration target files / 400 `#[test]`
  functions, including in-progress L17/L19 files; their results are not claimed.
- **Test/evidence off-screen switch:** `native.rs::offscreen_ui_enabled()` honors
  `MODTOOL_OFFSCREEN_UI=1` (read once per process; default off; not used in production):
  forms are placed at `(-32000, -32000)` and shown `SW_SHOWNOACTIVATE`, never stealing
  focus, with visibility/control/layout semantics unchanged. Test and evidence reruns
  should be prefixed with `$env:MODTOOL_OFFSCREEN_UI='1'; cargo test ...` so windows do
  not cover the desktop or the original AutoIt ModTool copy under observation.
- **Live `not_ported(` snapshot (2026-12-29 16:29:03 -06:00; moving target under L19
  edits):** raw pattern matches / `.not_ported(` call sites — `app.rs` 3/2,
  `building_app.rs` 10/9, `public_app.rs` 21/20, `item_app.rs` 25/24,
  `vehicle_app.rs` 11/10, `docklands_app.rs` 3/2, `research_app.rs` 11/10,
  `worldmap_app.rs` 8/7 (at 16:20 `app.rs` was 7, `building_app.rs` 22,
  `vehicle_app.rs` 18, confirming active edits).

### In progress / remaining (not claimed as done)

- **L17 module pass (in progress, owned by separate agents):**
  - `quickload.rs` F11 upgrades + blocking `pick_quickload` — **in progress (owned by
    history/CLI agent)**.
  - `effectlist_ui.rs` standalone peek helpers — **in progress (owned by public agent)**.
  - `split_ui.rs` F38 overlay + `HtmlPanel` — **in progress (owned by item agent)**.
  - `html_ui.rs` + tool dialogs (`modman_ui`, `createmod_ui`, `emergency_ui`,
    `collectguids_ui`, `settings_ui`, `fertility_ui`, `ignore_ui`, `guid_ui`)
    `HtmlPanel` adoption — **in progress (owned by audit/docs agent)**.
  - `quicksave.rs` `NativeForm` adapter — **in progress (owned by generator agent)**.
  - `finder_ui.rs` lossy decode + `_research/function-inventory/rust_port_matrix`
    refresh — **in progress (owned by search agent)**.
  - `startup.rs` orchestration module — **in progress (owned by startup/orchestration
    agent)**; `src/startup.rs` absent and 0 `startup::` refs at the 16:29 snapshot.
- **L18 original ModTool runtime observation** — **in progress (owned by vehicle
  agent)**: sandbox copy under `target/tmp/orig-run/ModTool/` (shipped tree untouched),
  window/prompt/screenshot/file-side-effect/helper-process observation,
  `_research/original-run/**` + `_research/ORIGINAL_APP_WORKFLOW.md` + prioritized 1:1
  gap list. Not verified by this sync.
- **L19 Wave 7a editor wiring** — **in progress (owned by modman agent / editor
  agents)** in the five main editors (object-id caches, producer/consumer via
  `catalog_query`, GENICONLIB, sound/module/product/effect pickers, model viewer,
  trigger targets, `$CPARTICIPANTSQUICK`, `GETOBJECTREPLACE`/`GETOBJECTPERCENT`,
  cargo/ingredient/expedition, etc.). `not_ported(` counts are dropping as handlers land.
- **L20 Wave 7b remaining** — **not started** (`docs/PORT_GOAL.md` `[ ]`).

### Next steps

1. Finish and integrate L17 module results (QuickLoad/blocking pickers, effect-list peek
   helpers, split overlay/`HtmlPanel`, tool-dialog `HtmlPanel` adoption, quicksave
   `NativeForm` adapter, finder lossy decode + matrix refresh, startup orchestration) and
   the L19 Wave 7a editor wiring pass; verify their tests together.
2. Fold L18 original-app workflow findings into the gap list and re-prioritize.
3. Re-task **L20 / Wave 7b**: wire effect-list peek, `$BTSHOWMYITEMS`/`SHOWRELATEDITEMS`
   via `catalog_query::find_related_items` + `picker_support::pick_guids`, shared
   in-process `IMPORTOBJECT` flow (QuickLoad tag 2 / search), warehouse icon grid, skin
   search/cloning, shipyard editor, tier/build-menu runtime editing, region conversion,
   `DEFSAVE`/`DEFLOAD` quick-save wiring in all editors using the quicksave adapter,
   `<ModTool>` readback/`SAVELANGUAGES` confirmation, startup orchestration wiring, and
   Research/WorldMap/Docklands remaining notices.
4. Re-run full fmt/tests/clippy/release evidence after those land (using
   `MODTOOL_OFFSCREEN_UI=1` for GUI test runs), then final docs refresh; in-game loading
   validation remains the human-only acceptance step.

---

## 14. Wave 7 progress (2026-12-29 ~17:45; live tree sampled 17:50–17:58)

Appended section — §1–§13 above are preserved as written; **§13 is the 16:20–16:30 snapshot and is superseded by this section.** **Final Wave 7 close-out (fmt / full GUI suite / workspace tests / clippy / release build / release-native reports / `verification.txt` / `distribution-integrity.txt`) is PENDING**; the last complete close-out is **03:50** (422 GUI tests, release build 03:49; `evidence/verification.txt` 25,226 B). Companion documents: `docs/PORT_GOAL.md` (~17:55 snapshot; L18/L19/L20 `[x]`, L21/L22 `[~]`), `docs/AGENT_ROSTER.md` (~17:55), `crates/modtool-gui/FORM_COVERAGE.md` Wave 7 update block, `crates/modtool-gui/PORT_MATRIX.md` §1/§3/§4, `crates/modtool-gui/evidence/wave6-evidence.md` ("Wave 7 update"), `_research/ORIGINAL_APP_WORKFLOW.md` (original live trace, 17:35). Only completed/agent-reported items are claimed; in-progress agents are listed with their state.

**Post-snapshot note (observed 18:15–18:25 via `docs/AGENT_ROSTER.md` ~18:15; outside the snapshot counts above):** after this snapshot agents reported completed: F54 prompt/result picker (`search_ui` 12 tests), QuickLoad Create List + pure WMDRAW renderer (`quickload` 10, `worldmap` 17), BuildMenu QUICKLOAD pickers (`buildmenu_ui` 31), startup CLEANUP/crash recovery/Temp seeds (`startup` 12, `quicksave` 19, `quicksave_form` 4), per-GUID blended icons in Mod Manager/GUID Manager (`modman_ui` 10, `guid_ui` 5), real `DESATURATEGUI` painting (`overlay_ui` 14), cache lookup casing + build-menu copy (`translation` 21, `buildmenu` 41 backend tests). Running at ~18:15: 5-editor Wave 7b (still), WorldMap/Research follow-ups, QuickLoad F11 1,140×640 fidelity pass, GIF decoder + TitlesSplash `wheel.gif`, F44 maintenance actions, startup tail, BuildMenu remaining gaps, Anno Mod Loader 2026 compatibility, docs agents. **Final Wave 7 close-out is still pending**; see `docs/AGENT_ROSTER.md` for the live list.

### 14.1 Completed modules (Wave 6/7, snapshot ~17:45)

| Module / suite | What landed | Snapshot tests (passed) | Honest gaps / notes |
|---|---|---:|---|
| `startup.rs` (NEW, 122,330 B, 17:49) | `plan_startup`/`run_startup` (`_STARTUP` 42903–43082, `INILOAD` prologue/tail, `INISAVE`, `welcome_due`, `CACHEINTACT`), in-process `extract_rda_sources` (`RDAEXTRACTFILE` + DDSTOPNG via `modtool_formats::dds`), `run_legacy_split` + `_tAll/_done` (`MAKEASSETS`), `CacheBuilder::build_full`/`CacheMode::CollectionOnly` + `BuildLog` replay, `TitlesSplash`/`WaitSplash`/`ProgressOverlay` (F05/F12/F38/F39), `app_running`, `StartupOutcome::cleanup_report` | `startup` 8 integration + 2 unit (live tree 12 + 2 at 17:51) | Wired into `app::run` in progress (`startup::` 3 refs + `run_startup` call, `startup_due`, `--skip-startup`); progress replayed synchronously (no helper processes), no game-dir writes, `no_welcome` written by caller; CLEANUP/crash-recovery YESNO purge/`Cleaning up...`/`Creating cache...` phases/Temp Population-Docklands-Research seeds in progress |
| `model_viewer.rs` (NEW, 54,592 B) | In-process replacement for `ModelView.exe`: `ModelViewer` (`MODELVIEWER` 76610–76643), `ModelChooser`/`choose_model` (`GETMODEL` 72576–72581, `_lModels*`), `ModelViewerOptions::{for_model_guid, for_file}`, `model_viewer_button_image`; wired Product/Farm-Factory/Vehicle/Public + QuickLoad F7 | `model_viewer` 6 | 2D preview only (no 3D `.cfg`/`.fc`/`.rdm` geometry/camera); `model.txt`/`model.ok` sidecar writes dropped; `MODGETREGION` caller-supplied |
| `picker_support.rs` (NEW, 17,369 B) | `list_cache_entries_in`/`list_cache_entries`, `filter_folders`, `list_filter_entries`, `apply_texts`, `quick_options`, `pick_entries`/`pick_from_filter`/`pick_guids`, `read_id_cache`/`pick_from_id_cache`, `pick_object_percent`/`pick_object_replace`; CP1252/UTF-16 `xml.list` decode fix (`_lPopulation` 13 entries incl. `114330 [Älteste].xml`) | `picker_support` 6 | Read-only caches; blocking pickers are F07 `QUICKFROMDICT` flattened lists (no QuickLoad tabs) |
| `catalog_query.rs` (NEW, 14,777 B) | In-process WatchDog replacements: `show_producer` (`SHOWPRODUCER` 43794–43802), `show_consumers` (`SHOWCOSUMENTS` 43803–43807), `assets_with_descendant_path`/`value`, `find_related_items`/`RelatedItemsReport`/`related_item_filename` (`SHOWRELATEDITEMS`/`$BTSHOWMYITEMS`) | `catalog_query` 3 | Wired Product (4 refs), Farm/Factory (6), Item (3), Public (3); related-items wiring in Item/Public/Farm/Factory in progress |
| `trigger_ui.rs` | Trigger target pickers (`pick_trigger_target`/`trigger_target_filter`/`entries`/`label`, `trigger_output::{TriggerTargetKind, trigger_target_vars}`, `participant_quick_update`) + chooser/import helpers | `trigger_ui` 8 | Wired Product/Farm/Factory/Item/Vehicle/Public/Research (refs 7/4/4/4/4/0/7/0); F07 flattened picker, 372 distinct shipped object GUIDs, 13 population rows |
| `quickload.rs` + `itempreview_ui.rs` | F1–F6 category keys, F7/`$Q_TOGGLE_MODEL` → in-process model viewer, `$BTSEARCH` → `FILTERXML`, `$Q_BT_DELETE_SELECTED` → sandboxed `modmanager::mod_delete`, QUICKPREVIEW strip (`QUICKPREVIEW_INTERNAL`/`QUICKLABEL`, `QuickPreview` 360×640, `open_with_preview`, `pick_*_preview`), blocking `pick_quickload[_with]`/`pick_import_object[_with]` | `quickload` 9 (live 10) + `itempreview_ui` 5 = 14 | `pick_import_object*` referenced by all 8 editors (Wave 7b in progress); remaining QuickLoad approximations (780×640 vs observed 1,140×640 browser, global search over Product family only, per-GUID icons, mod caches); Create List (`$Q_BT_CREATE_LIST`) in progress |
| `effectlist_ui.rs` | Standalone peek helpers `trace_guid_rows`, `peek_guids_choice`, `peek_list_rows`, `PEEK_TITLE_KEY`/`PEEK_LIST_TITLE_KEY` for Item/`CHECKINGREDIENTS` `$BTPEEK` (73012–73014, 66897–66899) + F48 peek delegation | `effectlist_ui` 10 (live 11) | `$BTPEEK` wiring in Item/Public/Farm/Factory in progress; caches not written (validated `package_mod`) |
| `dialogs.rs` | Full F53 `GETUSERVALUE` (`GetUserValueOptions`, `GetUserValueResult::{Single, Multi}`, `get_user_value`: `$VALUES` multi-input, `$COMBO` on 2nd slot, `$CLEAN` single, `$LASTUSERINPUT`, Esc/Enter, width clamp 272 deviation) | `dialogs` 19 (+ lib 7) | `app.rs::build_prompt` remains a single-input subset for editor/tool seams; `search_ui` preset prompt uses full F53 (in progress) |
| `menu_ui.rs` | F35 QuickLoad pickers (`$BTTIER0`, tier-1 `#_pProducts`, tier-2/3 `pc_choose_double` candidates + compatibility, `set_output_object`/`set_tier_object`, Temp `inputs.cache`/`outputs.cache` index) + native F49 help panel (`show_help_target`/`help_panel`, `dispatch_info_box`, missing-help notice, cleanup) | `menu_ui` 16 | No per-row icons; `$BTBUILDMENU` 67678–67686 belongs to live hosts (pending) |
| `buildmenu_ui.rs` | L11 `BuildMenuContext` registered-creator `GuidAllocator` (`from_resources_with_options`/`from_launch_options`/`next_guid()`, legacy unchanged when `None`); L17 F59 `OUTPUTTRIGGERS` (`NEWPRODCHAINWRITEFILE` 76518–76545, `triggers::render_trigger_fragment` `AlwaysTrue`, trigger GUID via `next_guid()`, stale ModOp cleanup/merge in backend); F63 pager + markers + `500945` menu DB | `buildmenu_ui` 25 (live 31 with Wave 7b `$BTMENUADD`/`$BMLOAD` pickers in progress) | F58 menu writes stay trigger-free per source; `package_mod`/CREATEMOD not run; custom BMP fallbacks; per-row icons in F63 not painted; F59 `triggers_xml = None` gone |
| `icon_ui.rs` + `modtool-features::icons` | GENICONLIB progress callback + F38 overlay (`GenIconOptions`/`GenIconStage`/`GenIconLibraryOutcome`), `blend_icon_rgba`/`blend_icon_over_base_files` (`_GDIBLENDIMAGESGETBITMAP` over `icon_empty.bmp`) | `icon_ui` 15, `icons` 14 | GENICONLIB overlay wired; blended per-GUID ListView icons in Mod Manager/GUID Manager in progress |
| `createmod_ui.rs` | SHOWINFOMSG overlays (`Saving...`/`MOD installed.`/`Error installing MOD!`), help panel toolbar routing via native F49 `HtmlPanel` (`#savemod`), `ASKOVERWRITE` `MODDELETE` wrapper cleanup on replacement in sandbox, `$COL_SHADE` duplicate-row painting | `createmod_ui` 19 | Legacy `modinfo.Json` not written; `AUTOINSTALL` needs configured `mods_dir`; still not invoked from editor menus/Save (`open_create_mod` 0 refs in editors) |
| `quicksave.rs` + `quicksave_form.rs` | NativeForm `DEFSAVE`/`DEFLOAD` adapter (`capture_quick_controls`/`capture_quick_state`/`apply_quick_state`/`save_form_quick`/`load_form_quick`/`ApplyQuickReport`; `_WINCONTROLS_*`, `LISTVIEWFROMFILE`), `cleanup_editor_files` (`CLEANUP`), `<ModTool>` load/apply | `quicksave` 16 snapshot (live 19) + `quicksave_form` 4 | Editors `quicksave::` refs Product 20, Farm/Factory/Item/Vehicle/Public 7 each (Wave 7b in progress); Research/WorldMap/Docklands 0; CLEANUP/crash/seeds in progress |
| `finder_ui.rs` | CP1252/UTF-16 `xml.list` decode (`FinderCatalog::from_editor_files`) | `finder_ui` 9 | Wired `$BTFINDER`/`$BTFINDERCUR` via L8/Wave 7a/7b; **dead in original 5.5 (zero callers)**, keep as bonus/not required 1:1; `_tAll` absent → template lookups empty |
| `split_ui.rs` | F38 `ProgressOverlay` for `$BTEXTRACTTEMPLATES`/`$BTCREATESPLITS` + native `HtmlPanel` help (`#splitter`), `dispatch_help`, missing-help notice, `set_language` closes panel | `split_ui` 7 (+ lib 3) | Percentages 0/50/100 documented deviation; stock message box notices; no external RDA unpacker (honest error) |
| `clonefarmfield_ui.rs` | `PICKUPMODS` via `modmanager::pickup_mods`, `SHOWINFOMSG("Success.")` F17 overlay (800 ms green), `Desaturation` guard, folder/tag/11 texts; wired into Farm editor (`clonefarmfield_ui::` 3 refs) | `clonefarmfield_ui` 6 | `$BTMODULE`/`$IMODULEGUID` update caller-side; error notices via `message_box` |
| `iteminfo_ui.rs` + `native.rs` image APIs | Custom per-GUID icon composited over rarity backdrop at 48×48 (`set_image_rgba`, `icon_painted`/`painted_icon_path`/`icon_error`/`composited_icon`, CatmullRom); `set_image_path` (BMP/PNG/JPEG/DDS), `set_image_rgba`/`set_image_rgba_on`, dynamic HBITMAP tracking `inspect::dynamic_image_count`/`image_bitmap_handle`/`image_pixel` | `iteminfo_ui` 5 + `native_image_path` 2 | F30 dead-in-5.5 recreated; region line omitted; dynamic HBITMAP cleanup verified by `native_image_path` |
| `native.rs` ListView icons/images | `listview_enable_icons`/`listview_set_item_icon`/`listview_clear_item_icon(s)`/`listview_item_icon`/`listview_has_icons`/`listview_image_list_count` + raw RGBA `listview_add_item_icon_rgba`/`listview_set_item_icon_index`; adopted in `modman_ui`/`guid_ui` (L9); test-only `offscreen_ui_enabled` (`MODTOOL_OFFSCREEN_UI=1`); tooltip 64-byte `cbSize` fix | `native_listview_icons` 4 + `native_listview_icon_images` 3 | File icons painted; blended per-GUID icons adoption in progress; BMP transparency only via alpha (PNG) |
| `html_ui.rs` + 9 tool dialogs | Shared native F49 help panel `open_info_box`/`show_info_box`/`dispatch_info_box`/`close_info_box`; adopted in `modman_ui`, `createmod_ui`, `emergency_ui`, `collectguids_ui`, `settings_ui`, `fertility_ui`, `ignore_ui`, `guid_ui` + editors' `INFOBOX` | `html_ui` 9 (+ lib 5) + 9 tool suites / 69 tests | Plain-text `EDIT` extraction replaces ActiveX/IE; **styled HTML view in progress**; Website/Video external commands only; German help fallback |
| `overlay_ui.rs` (in progress) | Real `DESATURATEGUI_ON/OFF` painting: parent capture, colour-matrix desaturation, layered overlay, pure `desaturate_rgba` seam (`74559–74581`/`74541–74558`) | `overlay_ui` 11 snapshot (live 14) | Painting/wiring in progress; F45 fill animation not drawn; `wheel.gif` skipped; `CURSORWAIT` not modelled |
| `search_ui.rs` (in progress) | F54 Wave 7b Docklands F8; WP: save-preset prompt via full `dialogs::get_user_value` (VALUES=2, COMBO commands, 71219) + default result picker via `QuickLoad` over sandbox `_gFilterObjects/xml.list` (46466–46484) | `search_ui` 7 (+ lib 6) snapshot (live 12) | Prompt/result picker in progress; WatchDog replaced by in-process DOM XPath subset |
| First-run file contract parity (backend) | `Settings::save` 923 B startup / 924 B exit identical, `no_welcome` 109 B UTF-8, `app_running` 16 B, `_tAll/_done` 6 B, `texts_English.cache`/`texts_German.cache` casing; `execute_maintenance` actions | `settings` 51→54 live; `modtool-anno` create_cache 19 pass / 1 ignored | Follow-ups dispatched: translation cache-name case-insensitivity, buildmenu top-level `_lGlobalBuildMenu/000000 BuildMenus.xml` copy, startup docs/tests casing, GUI exit `prepare_exit`/`clear_app_running` wiring |

### 14.2 Wave 7a / 7b editor wiring

- **Wave 7a — DONE (5 main editors: Product, Farm, Factory, Item, Vehicle, Public):** pickers via shared `PickerSeam` + `picker_support`, trigger targets via `trigger_ui`, in-process `ModelViewer`, GENICONLIB, `catalog_query` producer/consumer/related items, GETOBJECTREPLACE/GETOBJECTPERCENT, sound/effect/ship/expedition arms; agent report: all editor suites pass (12 targets / 46 tests: `parity` 6, `native_window` 3, `product_model` 7, `guid_alloc` 2, `building_model` 5, `building_parity` 3, `building_window` 4, `item_app` 3, `item_window` 3, `vehicle_app` 5, `vehicle_window` 3, `public_app` 3, `public_window` 1), `cargo clippy -p modtool-gui --all-targets -- -D warnings` clean, lib **80** at snapshot.
- **Wave 7b — DONE (Docklands / World Map / Research, 24 tests):** Docklands F8 XML search via `search_ui::filter_xml` + sandbox `filterxml` presets, `INFOBOX` → native `HtmlPanel`, GENICONLIB, `IMPORTOBJECT` via `quickload::pick_import_object` (4 refs; selects matching trader/trigger row or honest notice — no retail catalog loader), `$DEFTOOLS` documented no-op (no F51 control/menu); Research `picker_support` (5 refs)/`trigger_ui` (7), `$BTFINDER` via `finder_ui::global_finder` merged catalog, `$BTFINDERCUR` no-op per source, sandbox mirroring of `_lPopulation`/`_pProducts*`/target lists into `<work_root>/EditorFiles`, CP1252 `xml.list` fixed, `html_ui` help (1), GENICONLIB; World Map `history_ui` (3), `search_ui` (5), `html_ui` `#trelawney` (2), import picker (4), GENICONLIB with F38 overlay, F8 search selects matching session rows or an honest notice, **WMDRAW route/selection painting ported** (`res/WorldMap.jpg` decoded to RGBA via `icon_ui::decode_image`, `worldmap_route_points` + `draw_worldmap_routes`, `set_image_rgba("$WMPIC", …)`; every `WMDRAW(...,1)` site redraws the base map + flags; empty `$WMLIST` shows the base map). Tests: `docklands_app` 6 + `docklands_window` 3, `worldmap_app` 6 snapshot (live 7) + `worldmap_window` 1, `research_app` 6 + `research_window` 2 = 24.
- **Wave 7b — IN PROGRESS (5 main editors, L22):** `IMPORTOBJECT` via `quickload::pick_import_object[_preview]` (refs at 17:52: Product 5, Farm/Factory 1, Item 1, Vehicle 1, Public 1, Docklands 4, Research 3, World Map 4), `$BTPEEK` via `effectlist_ui::peek_list_rows` (Farm/Factory 1, Item 1, Public 1), `app::run` startup wiring (`startup::` 3 refs + `run_startup` in `app.rs`; welcome; `--skip-startup`), cross-editor GUID handoff (`request_load_guid` + template→editor mapping), reset-to-last-GUID, `DEFSAVE`/`DEFLOAD` call sites (`quicksave::` refs Product 20, Farm/Factory/Item/Vehicle/Public 7 each), exit settings (`prepare_exit`/`clear_app_running`), Product `ASKOVERWRITE` `_aw` bug fix. Live refs also show `itempreview_ui::` Item 3, `clonefarmfield_ui::` Farm/Factory 3, `model_viewer::` Product/Farm-Factory/Vehicle 2 and Public 1, `catalog_query::` Product 4/Farm-Factory 6/Item 3/Public 3, `html_ui::` 1–2 per editor, `finder_ui::` 3 in Product/Farm/Factory/Item/Vehicle/Public/Research, `history_ui::` 4 in Product/Farm/Factory/Item/Vehicle/Public + 3 World Map, `search_ui::` 5 each. **Not yet wired:** `open_create_mod`/`createmod_ui::` (0 refs in editors), `HISTADDTHIS` recording (0 refs), trigger refs in Docklands/World Map.
- **Current `not_ported(` snapshot (2026-12-29 17:50:12, re-checked 17:58; moving target): 24 pattern matches = 19 `.not_ported(...)` call sites + 5 helper definitions** (`fn not_ported` at `app.rs:3262`, `building_app.rs:3025`, `item_app.rs:4150`, `vehicle_app.rs:2639`, `worldmap_app.rs:2767`), down from 134 call sites at ~03:20 and 92 pattern matches at 16:29. Exact remaining strings (full list in `PORT_MATRIX.md` §3.1):

| Editor source (size, mtime) | Matches (calls) | Remaining strings |
|---|---:|---|
| `app.rs` (205,813 B, 17:46:29) | 3 (2) | `Warehouse icon grid (UPDATEWAREHOUSE icon cache)`; `Import dialog (QUICKLOAD: {error})` |
| `building_app.rs` (193,179 B, 17:47:14) | 6 (5) | `Production-chain double-slot editor (PC_CHOOSE_DOUBLE)`; `Production-chain tier editing (CREATETIERS)`; `Build menu editing (CHECKBUILDMENU/SETBUILDMENUENTRIES)`; `Build menu entry buttons (UPDATEMENUPREVIEW)`; `Region conversion (CONVERTREGION)` |
| `item_app.rs` (227,137 B, 17:41:30) | 3 (2) | `Resident booster analysis (ITEMHANDLECALC refresh)`; `Resident demand information (QUICKCHOICE)` |
| `vehicle_app.rs` (163,910 B, 17:42:39) | 8 (7) | `Shipyard selection editor (LOADSHIPYARDS/SAVESHIPYARDS)`; `Shipyard selection editor (LISTSHIPYARDMODS/XMLSAVESHIPYARDS)` ×2; `Skin search (WatchDog skin list + QUICKLOAD)`; `Skin cloning (GETUSERVALUES + MODCLONE)`; `Global trade-route load/save (LOADTRADEROUTE/SAVETRADEROUTE + CREATEMOD)`; `Session editor / start options (WORLDMAPPER/CREATEGLOBALGUI)` |
| `public_app.rs` (250,224 B, 17:44:37) | 0 (0) | — |
| `docklands_app.rs` (135,300 B, 16:49:15) | 0 (0) | — |
| `research_app.rs` (171,002 B, 17:57:26 live) | 0 (0) | — |
| `worldmap_app.rs` (142,899 B, 17:43:04) | 4 (3) | **allowed:** `Saving a session set (.7z, ZIPPACK)`; `Add Enbesan session (disabled in source)`; `Loading a session set (.7z, ZIPUNPACK)` |

  **Allowed honest notices: 3 (World Map)**; the other **16 call sites** are real remaining gaps (Product 2, Farm/Factory 5, Item 2, Vehicle 7).

### 14.3 Backend planned-function ports and test counts

- **Newly ported planned functions (L21, 9):** `GETANNOMODS` (60219–60234) and `SPLITMOD` + `XMLPATCH` (74315–74377) in `modtool-features::modmanager`; `REFRESHTEXTS` (44653–44668) in `translation`; `GETREGION`/`GETREGION_INTERNAL`/`GETREGIONNUM` (47265–47305, 48245–48263; `editors.rs`/`editors_objects.rs::GetRegion`), `ZEROPRODUCT` (50370–50393), `XMLOUTPUTUPGRADES` (59354–59357, legacy dead stub), `GETMAXRES` (62962–62970) in `editors`. Skipped GUI-only `CHECKEXPEDITION`/`LOADGENERAL`.
- **`modtool-features` tests (snapshot):** lib 15, `buildmenu` 38, `costs` 10, `docklands` 40, `editors` 43, `editors_objects` 30, `export` 44, `guid_manager` 13, `history` 10, `icons` 14, `modmanager` 16, `research` 19, `settings` 51→54 live (first-run contract parity tests), `translation` 20, `triggers` 49, `worldmap` 17, doctest 1. Integration total **414** at snapshot (417 with `settings` 54), all pass per agent reports; all targets pass after the 9 backend ports.
- **Other crates:** `modtool-mods` 85 passed; `modtool-gameindex` 22 passed / 2 ignored; `modtool-cli` 29 tests (4 lib + 9 `tests/cli.rs` + 16 `tests/features.rs`) / **18 `features` subcommands** (unchanged since the 03:22 release build; `modtool-gui --skip-startup` added to `main.rs --help`); `modtool-anno` `create_cache` 19 pass / 1 ignored.
- **Function inventory** (`_research/function-inventory/rust_port_matrix.tsv/.md`, `area_summary.tsv`, refreshed 17:19; `--check` OK): **722 rows — 472 ported / 92 partial / 19 planned / 139 deferred** (live 5.5: 607, dead 115; live ported 449, live unported 111; stale egui paths removed). **Pending refresh after the 9 new backend ports** (planned should drop to ~10).
- **CLI:** `modtool features` 18 subcommands: `split-assets`, `export-templates`, `icons-scan`, `icons-library`, `mods-list`, `settings-show`, `history-parse`, `assets-origin`, `buildmenu-using`, `buildmenu-prodchain`, `translation-create`, `translation-rows`, `translation-reset`, `guid-scan`, `triggers-render`, `guid-check`, `guid-release-preview`, `costs`.

### 14.4 Original ModTool live observation (`_research/ORIGINAL_APP_WORKFLOW.md`)

- **Outcome (DONE 17:30; L18):** `_research/ORIGINAL_APP_WORKFLOW.md` — 106,781 B, 880 lines on disk at 17:35 (§1–§11: executive summary, method/safety, cold first-run sequence, main shell + end-to-end workflow trace, visual inventory, filesystem side effects, source-vs-runtime-vs-Rust cross-reference, 63-form + dynamic-window coverage matrix, prioritized P0/P1/P2 gap list, evidence index, integrity/cleanup/process-stop verification); the roster (~18:15)/older summaries cite 799 lines (stale line count; same §1–§11 content; `docs/PORT_GOAL.md` ~18:14 says 880). Evidence: `_research/original-run/restart/` **154 top-level files** (199 including `assets/` 27 pristine images and `state/` snapshots: `r00`–`r93`, `restart-timeline.log`, `r02-sideeffects-after-startup-diff.tsv`, `state/mod_beweis_getreide_aw/**`), plus earlier reference evidence `_research/original-run/01-*…31-*` and `first-run/`.
- **Integrity:** `ModTool_5.5/` untouched — **PASS 1,566/1,566** files / 188,029,389 B (`restart/r05-source-integrity.txt`, 17:30:36); copy processes stopped (0); no stray probe scripts.
- **Top findings:** cold restart from pristine copy took **~6 min 4 s** (16:46:28 Start → 16:52:30 Product Editor): F16 language selector (DE/EN, invalid path/base GUID, folder picker) → `AssetEditor.ini` 923 B → F05 `bigback4.bmp` title splash → `RDAExtract.exe` 33/33 batches (2,879 files) → DDSTOPNG sorting + `texconv.exe` → `AssetSplit.exe` (Extract → Merging → inheritances → Format) → `CreateCache.exe` (`Einwohner`, `Sammlung erstellen... 11426/11426`, `Lese Texte...`) → Product Editor → first-run F49 `#welcome` → `no_welcome` 109 B. First-run side effects: **1,566 → 88,316 files / 4,018,814,928 B** (+86,751 files, +7,294 dirs; `modgraphics` 78,684, `EditorFiles` 15,291, `Temp` 182, `source_xml` 15, `bin` 5, `AssetEditor.ini`, `no_welcome`); outputs incl. `Temp/app_running` 16 B, `source_xml/*.xml` 16 files, `EditorFiles/_tAll` 11,983 + `_done`, `bin/collection.xml` 46,114,408 B, `bin/watch.rda`, `bin/fixer.txt`, `Temp/*.cache`, `fake-anno/mods/ModToolLogo` intro mod. All **9 editors** exercised; **11 compiled Tools items** (Build Menu compiled out at 65898–65900); Help/History/Translator/XML-Search/QuickLoad/QuickChoice/Demand Preview/Clone/Export MOD/duplicate-GUID warning/crash-recovery prompt/World Map unsaved prompt observed; **edit → clone → export → install** `_beweis_getreide_aw` (GUID 1010192→1400000000, BasePrice 20→55; 14 files each in `new_mods` and `fake-anno/mods`: `modtool.tag` `[ModTool]\r\nProduct`, `assets.xml` 11,108 B, icon 26,615 B, 13 `texts_<lang>.xml` 170 B) → clean exit (`AssetEditor.ini-final` 924 B, `appmode=6`, `Temp/app_running` removed). Visual inventory: **377 pristine `res/` images** (14,339,320 B) hashed, 27 copied, 321 source-image bindings, 73 enhanced dumps. 63-form matrix: **33 opened live, 1 partial (F45), 4 UDF N/A, 25 `No` rows** (23 unreached clickable forms + F55 dead in original + F63 compiled out); the matrix lists 23 live forms not clicked (incl. dead-within-5.5 F30/F46 and F17 status-only) plus F55 (dead in original) and F63 (compiled out) = 25 `No` rows, matching `docs/PORT_GOAL.md` (~18:14). Source/runtime surprises: F16 `Sprache wählen` title bug and `$LBTOP`; Ship Editor label vs Vehicle Editor title; title control-id shift (Factory title id 98); Build Menu compiled out; Translator 600×1038 left-docked with 1,372 rows; MOD Manager/Composer help-owner confusion; F12 labels vs `cc.txt` protocol; `AssetEditor.exe` wrapper exits immediately (real GUI is `bin\autoit3.exe AssetEditor.a3x`); RDA log order; IE welcome timing; WatchDog/helper lifecycle.
- **P0/P1/P2 gaps mapped in §9:**
  - **P0:** (1) wire and prove `startup.rs` end-to-end in production launch (F16 only when INI missing/Ctrl held → INI → F05 → in-process RDA filter → DDS → legacy split → `_tAll/_done` → cache full/fast → F49 `#welcome` + `no_welcome`) and regenerate release evidence from a pristine copy; (2) first-run modal order/ownership; (3) first-run side-effect contract exactness (INI key order/encoding 923 B, `no_welcome`, `app_running`, cache names/sizes, `collection.xml`, `_tAll/_done`, `ModToolLogo` intro choice).
  - **P1:** (4) QuickLoad/QuickChoice full browser parity (tabs/columns/category counts/row icons/colours, wire editors to real catalog choices); (5) F49 native styled HTML rendering; (6) export/overwrite flow fidelity (Product `ASKOVERWRITE` before `CREATEMOD` `_aw` suffix bug; `Saving...`/`Success.` (2000 ms)/Help ordering; exact `_beweis_getreide_aw` tree); (7) World Map completeness (dynamic flag/expedition controls, route polyline/marker painting, Ctrl+drag, F18 unsaved prompt on Close/Save&Close, session-set UI/7-Zip replacement, full `GETSESSIONNAME`); (8) List per-row/per-GUID icons and image lists; (9) MOD Manager/Composer package pipeline; (10) interactive hooks currently `not_ported`/notices in editors.
  - **P2:** (11) overlay/progress visuals (GIF wheel, live progress/fill, desaturation/hue, STATUS/InfoMsg overlays, blocking timing); (12) unreached tools/forms audit (F06, F07, F08, F10, F13, F15, F17, F19–F23, F25, F26, F30, F34, F35, F46, F48, F58, F59, F61, F62; keep F55 unreachable, F63 compiled out); (13) icon library/crop session/collect GUIDs reachability; (14) fonts/colours/fallback polish; (15) concurrency/clean shutdown (GUI exit `prepare_exit`/`clear_app_running`, modal ownership, atomic INI, temp cache behaviour).
- **Status against those gaps at this snapshot:** `startup.rs` wired into `app::run` in progress (P0 production proof pending); first-run file contract parity backend done (923/924 B, `no_welcome` 109 B, cache casing; P0 UI/exit wiring pending); F49 styled HTML in progress; QuickLoad upgrades landed (blocking pickers/QuickPreview/FILTERXML/delete/Create List in progress) while full tabbed browser fidelity + per-GUID icons remain; WMDRAW route painting ported (Ctrl+drag pending); blended per-GUID icons in progress; F14 overlays/cleanup done (save-flow wiring pending); `not_ported` down to 19 call sites (16 real + 3 allowed).

### 14.5 Verification state snapshot

- **Last complete close-out (03:50; `evidence/verification.txt` 25,226 B):** `cargo fmt --all -- --check` clean; `cargo check --workspace --all-targets` 0 warnings; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; GUI suite **422 passed** (lib 72 + 57 integration targets / 347 tests + 3 doctests); non-GUI workspace 60 targets / 754 passed / 5 ignored; release build 03:48–03:49 (`modtool-gui.exe` 10,422,784 B, `modtool.exe` 5,821,440 B, 0 warnings); 7 release-native editor reports regenerated 03:49; `distribution-integrity.txt` 03:10 PASS 1,566/1,566 (no external helper process in `crates/modtool-gui/src`). **Predates Wave 6/7.**
- **Wave 6/7 snapshot tests (agent-reported; ~17:45–17:55):** see §14.1 and `evidence/wave6-evidence.md`; totals: GUI lib 80; Wave 7a editor suites 12 targets / 46 tests + lib (green, clippy clean); Wave 7b 24 tests (Docklands/WorldMap/Research); module tests listed above; `modtool-features` lib 15 + 414 integration + 1 doctest (430; 433 with settings 54); `modtool-mods` 85; `modtool-gameindex` 22/2 ignored; CLI 29 tests / 18 features; original trace PASS 1,566/1,566.
- **Live moving-tree sample (17:51–17:58, NOT re-run; agents mid-edit):** 65 integration targets / 468 `#[test]`; 86 lib `#[test]`; `buildmenu_ui` 31, `modman_ui` 10, `guid_ui` 5, `overlay_ui` 14, `quickload` 10, `search_ui` 12, `quicksave` 19, `startup` 12 (+2 unit), `worldmap_app` 7, `research_app` 6, `icon_ui` 15, `createmod_ui` 19, `settings_ui` 15, `ignore_ui` 4, `fertility_ui` 4, `collectguids_ui` 7. In-progress results are not claimed. **Final close-out pending.**
- **Stale/lagging artifacts:** `PICKER_WIRING_PLAN.md` header (5/2 vs live 6/3 tests); `rust_port_matrix.tsv/.md` 17:19 snapshot pending refresh after 9 backend ports; `verification.txt`/`release-native-report-*` 03:49, `tool-ui-evidence.md` 16:34 §8, `editor-wiring-evidence.md` 03:28, `distribution-integrity.txt` 03:10 predate Wave 6/7; `docs/IMPLEMENTATION_STATUS.md`/`README.md`/`docs/FEATURES_CLI.md`/`docs/MODTOOL_RUST_REVIVAL_PLAN.md`/`docs/MODTOOL_REVIVAL_BACKLOG.csv` being rewritten by docs agents; the roster (~18:15)/older summaries cite 799 lines for `ORIGINAL_APP_WORKFLOW.md` (880 on disk at 17:35; `docs/PORT_GOAL.md` now says 880); no release reports exist for Farm/Factory; `HISTADDTHIS` recording, F14/`package_mod` editor save-flow wiring, `<ModTool>` readback + `SAVELANGUAGES` confirmation pending.

### 14.6 Pending close-out and next steps

1. **Finish in-progress agents (see `docs/AGENT_ROSTER.md` ~17:55):** 5 main editors Wave 7b (`IMPORTOBJECT`, `$BTPEEK`, startup wiring, cross-editor GUID handoff, reset-last-GUID, `DEFSAVE`/`DEFLOAD`, exit `prepare_exit`/`clear_app_running`, Product `ASKOVERWRITE` `_aw` fix); WorldMap WMDRAW/Research follow-ups (Research overlays/colours/icons, GUID handoff); F54 prompt + QuickLoad result picker; `DESATURATEGUI` painting; BuildMenu `$BTMENUADD`/`$BMLOAD` pickers; blended per-GUID icons in Mod Manager/GUID Manager; QuickLoad `$Q_BT_CREATE_LIST`; startup CLEANUP/crash-recovery/Temp seeds; F49 styled HTML view; first-run contract follow-ups (translation cache-name casing, buildmenu top-level copy, startup docs/tests, exit wiring); docs rewrite.
2. **Final Wave 7 close-out (pending):** `cargo fmt --all -- --check`; full GUI suite with `$env:MODTOOL_OFFSCREEN_UI='1'` (live tree 65 targets / 468 `#[test]` at 17:58, not yet run as a suite); doctests; whole-workspace `cargo test --workspace` + `cargo clippy --workspace --all-targets -- -D warnings`; release build GUI+CLI; regenerate `release-native-report-*.txt` (incl. farm/factory), `verification.txt`, `distribution-integrity.txt`; refresh docs/evidence from the release binary; prove startup from a pristine launch (P0).
3. **Original-report P0/P1/P2 follow-ups:** startup production proof + modal ownership + side-effect contract proof; F49 styled HTML; QuickLoad/QuickChoice full browser fidelity; export/overwrite (`ASKOVERWRITE` `_aw`) fidelity; World Map Ctrl+drag/dynamic controls/session dialog/7z; per-GUID icons everywhere; warehouse icon grid; Vehicle shipyard/skin/session/trade-route; Farm/Factory `CREATETIERS`/build-menu/region/`PC_CHOOSE_DOUBLE`; F14/`package_mod` save-flow wiring; `<ModTool>` readback/`SAVELANGUAGES`/`HISTADDTHIS`; unreached-form audit; visual/font/colour polish; clean shutdown; 5.55 re-baseline decision (`_research/ui-forms/forms_555.json`/`delta_555.json`).
4. **Human in-game validation** on Anno 1800 (definition-of-done item 5; human-only).
