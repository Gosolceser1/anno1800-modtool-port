//! Native Win32 port of the original `QUICKLOAD` import/selection dialog
//! (AssetEditor.decoded.au3 46485-46962; `ENDQUICKLOAD` 46963-46972;
//! `QREFRESHLIST` 46973-47171; `QLGETFILEFILTER` 45828-45846;
//! `CREATEWINDOW` 67711-67732; `CHECKKEYBOARD` QuickLoad branch 52123+).
//!
//! The dialog is built with the same generic [`crate::native::NativeForm`]
//! runtime as the Product editor, so every element is a real Win32 control:
//! a frameless layered popup owned by the parent, `top_clear`/`back_*` chrome,
//! six category buttons (`$QLCATBTNS[0..5]`, 46524-46539), a SysListView32
//! pick list with the original `Name|GUID|Region| ` columns and widths
//! (192/84/100/100, 46541-46556), the 12 tag buttons (`$QL_BTN[0..11]`),
//! fallback icon button (`$SELICON`), count button (`$QLCOUNT`), native
//! OK/Cancel buttons, mod delete/create-list buttons, XML finder button,
//! search mode + filter edit + clear, model viewer toggle and the original
//! list caches (`EditorFiles/_pProducts*`, `_lList*`, ...). That is the full
//! 42-control table of `QUICKLOAD` (46524-46624) + `CREATEWINDOW`
//! (67711-67732) in source creation order (43 windows with the ListView's
//! `SysHeader32`, matching the 43 QuickLoad rows in the live r74 dump).
//!
//! Window size and `$GLOBALX` model (46508-46518):
//!
//! * preview off (`$G_ITEM_PREVIEW = 0`): **780×640**, `$GLOBALX = 0`, 42
//!   QuickLoad controls, centred on the owner at
//!   `owner + ((1600 - 780) / 2, (692 - 640) / 2)` = `(+410, +26)`;
//! * preview on (`$G_ITEM_PREVIEW = 1`, `open_with_preview(..., true)` /
//!   `pick_*_preview*`): **1140×640**, `$GLOBALX = 360`, every shifted
//!   QuickLoad control moved right by 360 (`$BX`/`$DX`), `$QTOP` at x = 16
//!   with width `$GUIW - 108 = 1032`, `$BTSEARCH` (x = 16) and the finder
//!   label (x = 40) staying in the left column, and the `QUICKPREVIEW_INTERNAL`
//!   controls created inside the same window at x = 0..369 (live dump r74:
//!   1710×960 @150% = 1140×640, preview controls `$PREVICON` 21,78,96,96 ->
//!   14,52,64,64 etc.), centred at `(+230, +26)`.
//!
//! # Behaviour parity (from the live dumps + `QREFRESHLIST`/`UPDATELVICONS`)
//!
//! * Tag buttons decode `_xTypeSuffix` folder names exactly like
//!   `QREFRESHLIST` 47044-47068 (`_tFarms1Moderate` -> `1Moderate`, tooltip
//!   `Farms`; `_pProductsMODs` -> `MODs (Products)`), move `MODs` folders to
//!   the end of the column (47022-47030, r74/r91), and paint the selected /
//!   MOD / existing-folder colours (47082-47090).
//! * `$SHOWICON` (default 1) gates the 128×128 `$SELICON` bitmap
//!   (`GUICTRLPUREPNG($SELICON, $ID)` 46725-46736): the GUID's
//!   `$ODICTICONS` icon (`<app_dir>/Temp/icons.cache` + `modgraphics`
//!   placeholders via [`IconLibrary::load_modtool_caches`]) is blended over
//!   `res/back_factory.bmp`; without an icon (or with `$SHOWICON = 0`) the
//!   `back_button48.bmp` fallback is blended. A resolved icon also sets the
//!   `Name: ...\nGUID: ...` tooltip. `$SHOWICON = 0` does not disable row
//!   icons in the source.
//! * `UPDATELVICONS` (43104-43139): `$QPICKLIST1` gets the shared 32×32 image
//!   list; every row whose GUID has a mapped icon receives the blended
//!   `res/icon_empty.bmp` + icon bitmap (deduplicated per icon file like
//!   `CREATEIMAGELIST` 43216-43233). Rows are coloured `$COL_MODCOLOR`
//!   (13693136, `Int(GUID) >= 1400000000`), `$COL_ORGCOLOR` (15790288, name
//!   contains `" (MOD)"`), or 14721184 when `MODCHECKCOMPATIBILITY` reports
//!   the GUID in `res/unsupported.guid`.
//! * Fourth column (`GETRARITY_INTERNAL` 47274-47289): `Temp/rarity.cache`
//!   value for the GUID when present, otherwise the translated asset template
//!   (`MODGETTEMPLATE`: loaded catalog record or the `_tAll` wrapper XML).
//! * Columns: Name 192 / GUID 84 / Region 100 / Rarity 100; `_i` folders
//!   (Items category) set the Region width to 0 (47125-47127).
//! * Delete buttons switch between `bt_delete`/`bt_kill` and the dimmed
//!   `_d` bitmaps depending on whether the selected row carries `" (MOD)"`
//!   (46738-46743).
//! * Count text `"<n> Objects"` and yellow `$QLCOUNT` while unsupported
//!   objects are hidden (46578, 46903-46911). `filter == "*"` resolves
//!   `QLGETFILEFILTER($APPMODE)` via [`QuickLoad::open_with_appmode`] /
//!   [`QuickLoad::set_appmode`].
//!
//! # Search modes (46751-46795)
//!
//! Both modes only evaluate searches longer than one character
//! (`StringLen($STEXT) > 1`).
//!
//! * **Global Search** (`$G_QUICK_SEARCH_MODE = 1`, the source default;
//!   39698): builds `$ODICTVALIDASSETS` from the `EditorFiles/*/xml.list`
//!   caches + `_tAll/*_MOD].xml` names (`INITVALIDASSETS` 44265-44282; the
//!   loaded catalog is only used when no `EditorFiles` root is supplied),
//!   applies `FINDASSET($STEXT, $ODICTVALIDASSETS)` (case-insensitive substring
//!   of the GUID or `TEXTFORID(GUID)`, 70699-70708), keeps hits matching
//!   `EDITORFROMTEMPLATE(MODGETTEMPLATE(E))` (`$__TEMPLATES_*`, 38229-38234)
//!   or — with `$G_GLOBAL_SEARCH = 1`
//!   ([`QuickLoad::set_global_asset_search`], set by `GETMODEL` 72577-72579) —
//!   translated non-editor assets (`TEXTFORID(E) <> E`), writes
//!   `GUID [TEXTFORID(GUID)].xml` lines (CRLF) to the writable sandbox
//!   [`quickload_filter_list_path`] (`<work_root>/EditorFiles/_gFilterObjects/
//!   xml.list`; never the shipped tree) and reads that list back with the
//!   `$SEARCHFILTER` name/GUID match
//!   (`QREFRESHLIST($QPICKLIST1, "#_gFilter", 0, "", 1, $STEXT, 1)`), selecting
//!   row 0. The same sandbox file is what the FilterXML result picker reads
//!   via `QUICKLOAD("", "#_gFilter", ...)`.
//! * **Local Search** (green edit): reloads the active category rows and keeps
//!   only rows whose column 0 (display name) contains the text
//!   (case-insensitive `StringInStr`, 46780-46787).
//!
//! # Selection memory (`$DEFCATELEMARR` / `$ODICTLASTSELECT` / `$G_PREFER_MODS`)
//!
//! Cross-dialog tag selection mirrors the AutoIt globals with a resettable
//! in-process store ([`QuickLoadMemory`], [`quickload_memory`],
//! [`reset_quickload_memory`]):
//!
//! * opening a resolved filter records `$ODICTLASTSELECT[filter] = tag` when
//!   absent, and reuses the remembered tag when `tag >= 0` (46498-46505);
//! * clicking `$QL_BTN[T]` updates `$ODICTLASTSELECT[filter] = T`, `$Q_TAG`
//!   and `$G_PREFER_MODS` (`1` when the caption contains `"MODs"`, 46690-46700);
//! * clicking a category button stores the current tag in
//!   `$DEFCATELEMARR[$LASTCAT]` and reloads the new filter with
//!   `$DEFCATELEMARR[$T]` (initial defaults `[3, 1, 1, 5, 3, 7]`, 46669-46685).
//!
//! The store is thread-local (the port UI runs on one thread, so this matches
//! the globals in the application while isolating parallel test threads);
//! `$G_PREFER_MODS` also drives `FILENAMEWILD` wrapper lookup in the preview
//! strip.
//!
//! # Tool integrations
//!
//! * `$BTSEARCH` (46898-46902) hides the picker and opens the native in-process
//!   `FILTERXML` dialog (F54, 70818-71286) through
//!   [`crate::search_ui::filter_xml`], using writable preset copies under
//!   `<settings-app-root>/quickload/filterxml/`. A chosen search result
//!   (`FilterXmlResult::OpenAsset(guid)`) is returned through the normal
//!   QuickLoad result flow (`guid` in mode 0, `name->guid` otherwise).
//! * `$Q_TOGGLE_MODEL` (46833-46836) and F7 (`CHECKKEYBOARD` 52165-52170)
//!   toggle an in-process [`crate::model_viewer::ModelViewer`]
//!   (`TOGGLEMODELVIEWER` 76607-76609 / `MODELVIEWER` 76610-76643) for the
//!   selected pick-list item. `$Q_TOGGLE_MODEL` shows
//!   [`crate::model_viewer::model_viewer_button_image`]; viewer events are
//!   forwarded, and the viewer closes on QuickLoad accept/cancel/close/drop.
//! * `$Q_BT_CREATE_LIST` (46837-46851) reads the selected pick-list rows
//!   (`GUID [NAME].xml`, skipping non-positive/non-numeric GUIDs and keeping
//!   the displayed ` (MOD)` suffix), prompts for a list name with the native
//!   `GETUSERVALUE` dialog (`"New List Name"`, parent QuickLoad, `CLEAN = 0`)
//!   and writes `<settings-app-root>/quickload/EditorFiles/_l<name>/xml.list`
//!   (CRLF, selected rows in selection order). List names are validated for
//!   path safety and the shipped `EditorFiles` tree is never written; see the
//!   deviation note below.
//! * `$Q_BT_DELETE_SELECTED` / `$Q_BT_DELETE_SELECTED_WITH_MOD` (46852-46893)
//!   confirm with `YESNO`, then delete in the writable sandbox
//!   `quickload_work_root(resources)/{EditorFiles,new_mods,mods}` using
//!   `modtool_features::modmanager::{mod_delete, mod_find}`; the shipped
//!   `ModTool_5.5` tree is never touched.
//! * F1-F6 (`CHECKKEYBOARD` 52147-52163) select the six category buttons
//!   `$QLCATBTNS[0..5]`.
//!
//! # Embedded item preview strip
//!
//! `QUICKPREVIEW_INTERNAL` (46135-46450) / `QUICKPREVIEW` (46466-46468, called
//! at 46745) is rendered inside the widened 1140×640 QuickLoad window whenever
//! `show_preview` (`$G_ITEM_PREVIEW`) is enabled:
//!
//! * the preview controls are real children of the QuickLoad window at
//!   x = 0..369: a 1 px outline (`_GDIPLUS_GRAPHICSDRAWRECT(13, 51, 356, 544)`
//!   modelled as four 1 px labels), `$PREVICON` (14, 52, 64, 64, icon blended
//!   over `res/back_factory.bmp` + `Name`/`GUID` tooltip), `$QP_BKLABEL`
//!   (84, 53, 280, 64, rarity/shade colour), `$QP_NAME` (88, 58, 276, h,
//!   Arial 11 bold, white or black on shade), `$QP_SECOND` (88, 58 + h, 276,
//!   24, Arial 11) and the dynamic `QUICKLABEL` rows from the computed
//!   [`QuickPreviewLayout`];
//! * the layout comes from
//!   [`crate::itempreview_ui::build_quick_preview_layout`] over the
//!   `EditorFiles/_tAll/<ID> *.xml` wrapper (`find_preview_wrapper`, honouring
//!   `$G_PREFER_MODS`), the dialog's `TEXTFORID` dictionary and
//!   `res/item_dict.txt`; the icon is resolved through the dialog's
//!   `$ODICTICONS` (`ICONFORID`);
//! * it updates on open, selection changes (46745), search/filter,
//!   category/tag refreshes; a selected GUID without wrapper/GUID hides the
//!   strip controls honestly; malformed XML is recorded in
//!   [`QuickLoad::last_preview_error`] without a modal box;
//! * accept/cancel/Close/Esc-cancel/drop hide the strip together with the
//!   dialog (Esc with an active search clears the search and keeps the strip,
//!   as in `CHECKKEYBOARD` 46811-46819); `$BTSEARCH` closes it before F54.
//!
//! Enable it with [`QuickLoad::open_with_preview`]`(..., true)`,
//! [`QuickLoad::set_show_preview`], [`QuickLoad::with_preview`], or the
//! blocking [`pick_quickload_preview`] / [`pick_import_object_preview`]
//! variants (and their `_with` seams). The source's `$DO_SHOWPREVIEW = 1`
//! sites — `SHOWRELATEDITEMS` (43771-43774), `SHOWOBJECTSBYXML`
//! (43785-43788), `FILTERXML` (71128-71145) and the Item editor
//! `$BTACTIONBUFF` picker (72925-72927) — map to these preview-enabled calls
//! (in 5.5 `$DO_SHOWPREVIEW` is written but never read by QuickLoad itself).
//! The standalone [`crate::itempreview_ui::QuickPreview`] popup remains
//! available for callers outside QuickLoad.
//!
//! # Blocking picker for editors
//!
//! Editors that do not embed the async dialog call [`pick_import_object`] from
//! their F9 / Ctrl+O / `$DEFIMPORT` handler (`QUICKLOAD("", "*", 2, 0,
//! $PARENT)` 49386-49392 + `LOADOBJECT($RES)`):
//!
//! ```ignore
//! if let Ok(Some(guid)) = crate::quickload::pick_import_object(
//!     self.form.hwnd,
//!     self.lang,
//!     &self.resources,
//!     self.resources.editor_files.as_deref(),
//!     self.loaded.as_ref(),
//!     &self.texts,
//! ) {
//!     self.load_search_result_guid(&guid); // Product-style LOADOBJECT
//! }
//! ```
//!
//! [`pick_quickload`] is the general blocking form (`filter`, `tag`, `mode`,
//! `initial` preselected GUID/name) for expedition (`#_lExpedition`), skin
//! search and other pickers; [`pick_quickload_with`] /
//! [`pick_import_object_with`] are the test seams whose hook runs once after
//! the first refresh. All picker/tool state stays under
//! [`quickload_work_root`].
//!
//! # Deliberate deviations / remaining approximations
//!
//! * **Preview strip implementation details.** The source deletes and
//!   recreates `$CTARR_PREVIEW` controls on every `QUICKPREVIEW_INTERNAL` call
//!   (`GUICtrlDelete` + `GUICtrlCreate*`) and draws the border with GDI+
//!   `DrawRect`; the port pre-creates the fixed preview controls plus a hidden
//!   pool of 40 dynamic label slots (`$QP_L00`..) inside the widened form and
//!   shows/updates/hides them (rect/text/colour/Arial 200/800 font), and
//!   models the 1 px outline with four 1 px labels at (13, 51)-(369, 595).
//!   The standalone `QuickPreview` popup is not used by QuickLoad any more;
//!   [`QuickLoad::preview_hwnd`] returns the QuickLoad window itself while the
//!   strip is visible and [`QuickLoad::quick_preview`] exposes a
//!   [`QuickPreviewPanel`] (layout + icon state). Preview is still opt-in per
//!   dialog (the port API mirrors `$G_ITEM_PREVIEW` per call rather than a
//!   process global); toggling [`QuickLoad::set_show_preview`] at runtime
//!   rebuilds the native form between the 780 and 1140 layouts at the same
//!   position (closing an open model viewer). `$PREVICON` is blank when no
//!   `$ODICTICONS` icon exists (like a failed `GUICTRLPUREPNG`), and the
//!   preview labels use the dialog's `TEXTFORID` dictionary passed to
//!   `refresh`.
//! * **Global Search: in-memory approximation rest + sandbox result list.**
//!   The result list is written to and read back from the sandbox
//!   `<work_root>/EditorFiles/_gFilterObjects/xml.list` (same path/format as
//!   the FilterXML picker; the shipped `EditorFiles/_gFilterObjects/xml.LIST`
//!   is never touched). Differences: when no `EditorFiles` root is supplied
//!   the candidate GUIDs come from the loaded catalog instead of
//!   `$ODICTVALIDASSETS`; templates for assets without a catalog record come
//!   from the `_tAll` wrapper `<Template>` (missing wrapper => not an editor
//!   template, like `EDITORFROMTEMPLATE("") = 0`); entries in `_tAll` whose
//!   `Int(file name)` is 0 are skipped; the source's temporary
//!   `QREFRESHLIST("#_gFilter")` relabels tag buttons while results are shown
//!   (the port keeps the active category tag buttons); write/read failures are
//!   recorded in [`QuickLoad::global_filter_error`] silently; `$G_GLOBAL_SEARCH`
//!   is enabled through [`QuickLoad::set_global_asset_search`] (default 0;
//!   callers such as `GETMODEL` must opt in).
//! * **Local Search count.** Matching follows the source's name-only rule for
//!   queries of at least two characters, but `$QLCOUNT` shows the filtered row
//!   count; AutoIt reloads the full list first (updating `$QLCOUNT`) and then
//!   deletes rows from the ListView without refreshing the count text. The
//!   search box keeps its text when switching categories/tags (source clears
//!   `$LASTTEXT` and re-applies the filter; equivalent result).
//! * **Selection memory is thread-local and out-of-range tags clamp to All.**
//!   [`QuickLoadMemory`] mirrors `$DEFCATELEMARR`, `$ODICTLASTSELECT`,
//!   `$G_PREFER_MODS` and `$Q_TAG` per thread (single UI thread in the app;
//!   isolated test threads). A remembered/default category tag larger than the
//!   folder count selects tag 0 (All folders) in the port, whereas the source
//!   lists all folders without highlighting any tag button.
//! * **`$SHOWICON` gates only `$SELICON`.** Rows are painted from
//!   `$ODICTICONS`/`$G_LVICONLIST` independently, exactly as `UPDATELVICONS`
//!   does; the icon dictionary is loaded synchronously from `Temp/icons.cache`
//!   and `modgraphics` (no background `CREATEIMAGELIST` cache generation, no
//!   placeholder regeneration from `cgen`). When `res/icon_empty.bmp` is
//!   missing a transparent 32×32 base is used instead of failing the blend.
//! * **Template/rarity fallbacks.** `Temp/rarity.cache` is read directly; for
//!   the template column `MODGETTEMPLATE` is emulated from the loaded catalog
//!   record (declared, else effective template) or from the first
//!   `_tAll/<GUID> *.xml` wrapper's `<Template>`; missing cache/wrapper leaves
//!   the fourth column empty (source `GT("")`).
//! * **Caller-supplied `$APPMODE`.** [`Self::open`] and the blocking pickers
//!   keep the historical Product default (`$APPMODE = 1`); farm/factory/item/
//!   vehicle/public callers use [`Self::open_with_appmode`] or
//!   [`Self::set_appmode`] to get their `QLGETFILEFILTER($APPMODE)` category.
//! * **No external process side effects.** `DESATURATEGUI_ON/OFF`
//!   (46520/46967) is not emulated; `$Q_BT_CREATE_LIST` stays hidden as in
//!   the source (46595, never shown again) but remains reachable through
//!   synthetic events.
//! * **Sandboxed search presets and deletion.** F54 preset copies live under
//!   `<settings-app-root>/quickload/filterxml/` (seeded from the shipped
//!   `res/filter_all.txt` when missing); mod deletion targets
//!   `<settings-app-root>/quickload/{EditorFiles,new_mods,mods}` instead of the
//!   read-only `ModTool_5.5` reference tree. A library hit that only exists in
//!   the shipped tree is reported as "No mods found.".
//! * **FILTERXML results route through QuickLoad's result.** AutoIt
//!   `FILTERXML` calls `LOADOBJECT($RES)` itself and returns `1` (71134-71138);
//!   the port returns the chosen GUID (`name->guid` in non-zero modes) through
//!   QuickLoad's accepted result so callers run their normal `LOADOBJECT`
//!   handling.
//! * **FILTERXML Import (`$BTQUICK`) closes QuickLoad with no result.** AutoIt
//!   returns `IMPORTOBJECT()` (49386-49394), which opens a nested import
//!   QuickLoad and calls `LOADOBJECT` directly; QuickLoad has no `LOADOBJECT`
//!   hook, so the Import branch cannot route a GUID through this dialog.
//!   Cancelled likewise returns no result (AutoIt `0 -> ""`).
//! * **Model viewer is in-process.** External `ModelView.exe` is replaced by
//!   [`crate::model_viewer::ModelViewer`]. AutoIt `TOGGLEMODELVIEWER` (76607)
//!   reads the parent editor's `$IGUID`; QuickLoad targets the selected
//!   pick-list item (`selected_guid`), the only model selector available in
//!   this standalone dialog.
//! * **F1-F7 always use the QuickLoad mapping.** `CHECKKEYBOARD` (52123+)
//!   chooses between editor-wide shortcuts (`$G_USE_F_KEYS`) and the QuickLoad
//!   category/viewer shortcuts; key events delivered to this dialog always use
//!   the QuickLoad mapping.
//! * **Prompt seams.** Deletion uses blocking `YESNO`/message boxes by default;
//!   [`QuickLoad::suppress_dialogs`], [`QuickLoad::queued_confirm`],
//!   [`QuickLoad::queued_list_name`] and the recorded notices mirror the other
//!   tool dialogs for tests.
//! * **`$Q_BT_CREATE_LIST` writes to the sandbox.** 46837-46851 reads the
//!   selected rows (`GUID [NAME].xml`, skipping non-positive/non-numeric GUIDs
//!   and keeping the displayed ` (MOD)` suffix), prompts with
//!   `GETUSERVALUE("New List Name", $QUICKLOADGUI, "", 0)` and writes
//!   `<work_root>/EditorFiles/_l<name>/xml.list` (CRLF, one line per selected
//!   row in selection order). List names are trimmed and rejected when empty,
//!   containing path separators or `..`, Windows-reserved characters/devices,
//!   a trailing dot, control characters or more than 200 characters;
//!   non-ASCII names are kept. The shipped `ModTool_5.5/EditorFiles` is never
//!   written. Outcomes are recorded as notices (`No items selected.`,
//!   `Success.`, `Could not create list: ...`); cancelled prompts write
//!   nothing. If every selected GUID fails `Int($GUID) > 0`, the folder is
//!   still created with an empty `xml.list` (legacy `_FILEWRITEFROMARRAY`
//!   returned error 5 and created no file).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use modtool_core::asset_xml::Document;
use modtool_features::editors::autoit_int;
use modtool_features::icons::{IconLibrary, blend_icon_over_base_files, blend_icon_rgba};
use modtool_features::modmanager::{CompatibilityList, mod_delete, mod_find};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, GetDC, GetDeviceCaps, HFONT, LOGPIXELSY, ReleaseDC,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsWindow, PostMessageW, PostQuitMessage, SendMessageW, SetForegroundWindow,
    WM_CLOSE, WM_SETFONT,
};

use crate::dialogs::{GetUserValueOptions, get_user_value};
use crate::form::{
    Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate, translation_de,
};
use crate::itempreview_ui::{
    QUICK_WINDOW_WIDTH, QuickPreviewLayout, build_quick_preview_layout, find_preview_wrapper,
    load_item_dictionary,
};
use crate::loader::LoadedCatalog;
use crate::model_viewer::{
    ModelViewer, ModelViewerOptions, model_viewer_button_image, open_model_viewer,
};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::product::parse_list_file_name;
use crate::resources::Resources;
use crate::search_ui::{FilterXmlOptions, FilterXmlResult, filter_xml};
use crate::texts::GameTexts;

const BACKCOLOR: i32 = 14_340_007;
const GREEN: i32 = 10_547_360;
const RED: i32 = 15_769_760;
const YELLOW: i32 = 15_843_084;
const TAG_SELECTED: i32 = 8_450_176;
const TAG_MODS: i32 = 15_790_208;
const TAG_FOLDER: i32 = 16_777_200;

const QL_W: i32 = 780;
const QL_H: i32 = 640;
/// `$GLOBALX` in preview mode (46511-46516): the source widens the dialog to
/// `$GUIW = 780 + 360 = 1140` and shifts every QuickLoad control right by 360;
/// `QUICKPREVIEW_INTERNAL` creates its controls inside the same window at
/// x = 0..360. Non-preview dialogs keep `$GLOBALX = 0` / 780×640.
const GLOBALX_PREVIEW: i32 = 360;
/// `PREVICON`/dynamic-label pool: the source recreates `$CTARR_PREVIEW`
/// controls on every `QUICKPREVIEW_INTERNAL` call (`GUICtrlDelete` +
/// `GUICtrlCreate*`); the port pre-creates a hidden pool of label slots inside
/// the widened dialog and shows/fills the ones used by the current layout.
/// `QUICKLABEL` clips at y = 590 starting from y = 138 with >= 18 px rows, so
/// at most 26 labels are visible; 40 slots cover the clipping bound.
const QUICK_PREVIEW_LABEL_SLOTS: usize = 40;
const PREVIEW_ICON_VAR: &str = "$PREVICON";
const PREVIEW_BK_VAR: &str = "$QP_BKLABEL";
const PREVIEW_NAME_VAR: &str = "$QP_NAME";
const PREVIEW_SECOND_VAR: &str = "$QP_SECOND";
const PREVIEW_FIXED_VARS: [&str; 8] = [
    "$QP_BORDER_T",
    "$QP_BORDER_B",
    "$QP_BORDER_L",
    "$QP_BORDER_R",
    "$PREVICON",
    "$QP_BKLABEL",
    "$QP_NAME",
    "$QP_SECOND",
];
/// `$DEFCATELEMARR[64] = [3, 1, 1, 5, 3, 7]` (38307): initial remembered tag
/// per category button (Products/Farms/Factories/Items/Vehicles/Public).
const DEFAULT_CATEGORY_TAGS: [i32; 6] = [3, 1, 1, 5, 3, 7];
/// `$COL_MODCOLOR` (38380): rows with `Int(GUID) >= $G_BASEGUIDLOWEST`.
const COL_MODCOLOR: u32 = 13_693_136;
/// `$COL_ORGCOLOR` (38381): original-range GUID rows whose name carries the
/// `" (MOD)"` wrapper suffix.
const COL_ORGCOLOR: u32 = 15_790_288;
/// `UPDATELVICONS` (43130-43131): incompatible GUIDs (`MODCHECKCOMPATIBILITY`
/// = 0) are painted with 14721184 regardless of the MOD row colour.
const COL_INCOMPAT: u32 = 14_721_184;
/// `CREATEIMAGELIST` (43258): `$G_LVICONLIST = _GUIIMAGELIST_CREATE(32, 32)`.
const ROW_ICON_SIZE: u32 = 32;
/// `$SELICON` is a 128×128 `BS_BITMAP` button (46563).
const SELICON_SIZE: u32 = 128;
/// `$G_BASEGUIDLOWEST = "1400000000"` (38958).
const MOD_GUID_BASE: i64 = 1_400_000_000;
/// AutoIt's default GUI font (`MS Shell Dlg`, -11 px at 96 DPI) used for
/// bitmap buttons that never receive `GUICtrlSetFont` (46615-46624, 46563,
/// 46586-46594; live dump `MS Shell Dlg/-11px/w400`).
const ICON_BUTTON_FONT: FontSpec = FontSpec::new(8.25, 400, "MS Shell Dlg");

/// `$__TEMPLATES_*` (38229-38234): template lists accepted by
/// `EDITORFROMTEMPLATE` (47306-47338) for the six editor families, in
/// `$APPMODE` order (Products=1 .. Public=6).
pub(crate) const EDITOR_TEMPLATES: [&[&str]; 6] = [
    &["Product"],
    &[
        "FarmBuilding",
        "FreeAreaBuilding",
        "HeavyFreeAreaBuilding",
        "FreeAreaRecipeBuilding",
        "FarmBuilding_Arctic",
        "HeavyFreeAreaBuilding_Arctic",
        "FreeAreaBuilding_Arctic",
    ],
    &[
        "FactoryBuilding7",
        "FactoryBuilding7_Arctic",
        "HeavyFactoryBuilding",
        "SlotFactoryBuilding7",
        "SlotFactoryBuilding7_Arctic",
        "FactoryBuilding7_BuildPermit",
        "PostBoxBuildingWithDepot",
    ],
    &[
        "GuildhouseItem",
        "HarborOfficeItem",
        "ShipSpecialist",
        "TownhallItem",
        "VehicleItem",
        "CultureItem",
        "QuestItem",
        "ItemSpecialAction",
        "CultureBuff",
        "GuildhouseBuff",
        "VehicleBuff",
        "TownhallBuff",
        "HarbourOfficeBuff",
    ],
    &[
        "AirShip",
        "DivingBellShip",
        "TradeShip",
        "TradeShipPermit",
        "WarShip",
        "EventTradeShip",
    ],
    &[
        "PowerplantBuilding",
        "PublicServiceBuilding",
        "PublicServiceBuildingWithBus",
        "CityInstitutionBuilding",
        "CityInstitutionBuilding_Africa",
        "CultureBuilding",
        "HarborDepot",
        "HarborWarehouseStrategic",
        "HarborLandingStage7",
        "HarborLandingStage7_BuildPermit",
        "DocklandStorageModule",
        "HarborWarehouse7",
        "Warehouse",
        "HarborOffice",
        "Guildhouse",
        "Heater_Arctic",
        "Market",
        "Shipyard",
        "Monument_with_Shipyard",
        "ResearchCenter",
        "Docklands",
        "WorkforceConnector",
        "IrrigationPropagationSource",
    ],
];

/// One row of the QuickLoad pick list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickLoadItem {
    pub name: String,
    pub guid: String,
    pub region: String,
    pub rarity: String,
    pub is_mod: bool,
    pub supported: bool,
}

/// Result returned when the dialog is accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickLoadResult {
    pub text: String,
}

/// Process-wide (thread-local) QuickLoad selection memory mirroring the
/// AutoIt globals `$DEFCATELEMARR[64]` (38307), `$ODICTLASTSELECT`
/// (46498-46502), `$G_PREFER_MODS` (38301) and `$Q_TAG` (46506, 46692-46699).
///
/// The port's UI runs on one thread, so a thread-local store behaves like the
/// AutoIt globals in the application while keeping independent test threads
/// isolated. Use [`reset_quickload_memory`] to restore the defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickLoadMemory {
    /// `$DEFCATELEMARR[64]`: last tag per category button; defaults
    /// `[3, 1, 1, 5, 3, 7]` (38307).
    pub category_tags: [i32; 6],
    /// `$ODICTLASTSELECT`: resolved `$FILEFILTER` -> last tag chosen with a
    /// `$QL_BTN` click.
    pub last_select: HashMap<String, i32>,
    /// `$G_PREFER_MODS` (38301): set on `$QL_BTN` clicks whose caption contains
    /// `"MODs"`; used by `FILENAMEWILD` wrapper lookup in `QUICKPREVIEW`.
    pub prefer_mods: bool,
    /// `$Q_TAG`: last clicked tag button (`-1` until first dialog opens).
    pub current_tag: i32,
    /// `$G_LASTQUICK`: name of the last accepted row, selected again next time.
    pub last_name: String,
    /// `$G_QUICK_SEARCH_MODE` (39698): stays as chosen for the session.
    pub global_search: bool,
    /// `$G_HIDE_UNSUPPORTED`: `None` until read from the INI.
    pub hide_unsupported: Option<bool>,
}

impl Default for QuickLoadMemory {
    fn default() -> Self {
        Self {
            category_tags: DEFAULT_CATEGORY_TAGS,
            last_select: HashMap::new(),
            prefer_mods: false,
            current_tag: -1,
            last_name: String::new(),
            global_search: true,
            hide_unsupported: None,
        }
    }
}

thread_local! {
    static QUICKLOAD_MEMORY: RefCell<QuickLoadMemory> = RefCell::new(QuickLoadMemory::default());
    /// `(normal 200, bold 800)` Arial 11 pt fonts for preview labels
    /// (`QUICKLABEL` 46341 / `GUICtrlSetFont(..., 11, 800)`).
    static PREVIEW_FONTS: RefCell<Option<(HFONT, HFONT)>> = const { RefCell::new(None) };
}

/// Snapshot of the current thread's [`QuickLoadMemory`].
pub fn quickload_memory() -> QuickLoadMemory {
    QUICKLOAD_MEMORY.with(|memory| memory.borrow().clone())
}

/// Reset the current thread's [`QuickLoadMemory`] to the AutoIt initial values
/// (`$DEFCATELEMARR = [3, 1, 1, 5, 3, 7]`, empty `$ODICTLASTSELECT`,
/// `$G_PREFER_MODS = 0`, `$Q_TAG = -1`).
pub fn reset_quickload_memory() {
    QUICKLOAD_MEMORY.with(|memory| *memory.borrow_mut() = QuickLoadMemory::default());
}

/// `$G_PREFER_MODS = 1` (58477): a double click in the history opens the mod.
pub(crate) fn prefer_mods() {
    update_quickload_memory(|memory| memory.prefer_mods = true);
}

/// `$G_HIDE_UNSUPPORTED`: the INI value, or what the count button was set to
/// since the start.
pub(crate) fn hide_unsupported_setting(resources: &Resources) -> bool {
    quickload_memory().hide_unsupported.unwrap_or_else(|| {
        if crate::paths::is_test_run() {
            return false;
        }
        modtool_features::settings::Settings::load(&crate::paths::home(resources))
            .map(|load| load.settings.hide_unsupported)
            .unwrap_or(true)
    })
}

fn update_quickload_memory(update: impl FnOnce(&mut QuickLoadMemory)) {
    QUICKLOAD_MEMORY.with(|memory| update(&mut memory.borrow_mut()));
}

fn update_quickload_memory_with<R>(update: impl FnOnce(&mut QuickLoadMemory) -> R) -> R {
    QUICKLOAD_MEMORY.with(|memory| update(&mut memory.borrow_mut()))
}

/// Embedded QuickLoad preview strip state (`QUICKPREVIEW_INTERNAL` /
/// `QUICKPREVIEW`, 46135-46468). The preview controls are real children of
/// the widened 1140×640 QuickLoad window; this struct exposes the computed
/// layout and icon state for tests/embedders.
#[derive(Debug, Clone)]
pub struct QuickPreviewPanel {
    /// Pick-list GUID passed to `QUICKPREVIEW($ID, ...)` (46745).
    pub id: String,
    /// Computed layout/text model of the current asset.
    pub layout: QuickPreviewLayout,
    /// Resolved icon path (`$ODICTICONS`/`ICONFORID`), when any.
    pub icon_path: Option<PathBuf>,
    /// A preview bitmap was uploaded to `$PREVICON`.
    pub icon_loaded: bool,
}

/// The dialog state: native form + items + selection/search/tag state.
pub struct QuickLoad {
    pub form: NativeForm,
    pub lang: Lang,
    /// Original `$MODE` (0 = return GUID, 1 = "name->guid", ...).
    pub mode: i32,
    pub topmenu: bool,
    pub category: usize,
    pub folders: Vec<String>,
    pub folder_labels: Vec<String>,
    pub tag: i32,
    pub items: Vec<QuickLoadItem>,
    pub search: String,
    pub global_search: bool,
    /// `$G_GLOBAL_SEARCH` (38319/39581, default 0): when `true`, Global Search
    /// also keeps non-editor assets whose `TEXTFORID(GUID) <> GUID`
    /// (`QUICKLOAD` 46763, `QUICKFILTER` 46476; set by `GETMODEL` 72577-72579).
    pub global_asset_search: bool,
    pub hide_unsupported: bool,
    pub selected_guid: Option<String>,
    pub result: Option<QuickLoadResult>,
    pub done: bool,
    pub accepted: bool,
    /// `$SHOWICON` (parameter default 1): gates the 128×128 `$SELICON`
    /// bitmap (`GUICTRLPUREPNG($SELICON, $ID)` 46725-46736). Per-row list
    /// icons (`UPDATELVICONS` 43104-43139) are not gated by `$SHOWICON` in the
    /// source and stay driven by the icon dictionary / image list.
    pub show_icons: bool,
    /// `$APPMODE` (1 = Product, 2 = Farm, 3 = Factory, 4 = Item,
    /// 5 = Vehicle, 6 = Public): selects `QLGETFILEFILTER($APPMODE)` when
    /// `filter == "*"` and the initially green category button.
    pub appmode: i32,
    /// `$G_ITEM_PREVIEW` / `$DO_SHOWPREVIEW` preview mode: the dialog is the
    /// widened 1140×640 layout with the preview strip embedded in its left
    /// 360 px (`$GLOBALX = 360`, 46511-46516).
    pub show_preview: bool,
    /// Embedded preview strip state while a valid asset is displayed
    /// (`QUICKPREVIEW_INTERNAL` / `QUICKPREVIEW`).
    pub quick_preview: Option<QuickPreviewPanel>,
    /// Last preview error (malformed item wrapper XML); recorded without a
    /// modal box, mirroring the source's silent early return.
    pub last_preview_error: Option<String>,
    /// In-process model viewer toggled by `$Q_TOGGLE_MODEL` / F7 (`MODELVIEWER`).
    pub model_viewer: Option<ModelViewer>,
    /// Test/automation: answer consumed by the next YESNO delete confirmation
    /// instead of opening a blocking dialog.
    pub queued_confirm: Option<bool>,
    /// Test/automation: answer consumed by the `$Q_BT_CREATE_LIST`
    /// `GETUSERVALUE("New List Name")` prompt when `suppress_dialogs` is set;
    /// `Some(Some(name))` = accepted name, `Some(None)` = cancelled.
    pub queued_list_name: Option<Option<String>>,
    /// Test/automation: suppress blocking YESNO/message boxes; notices are
    /// recorded in [`QuickLoad::last_notice`] / [`QuickLoad::notices`].
    pub suppress_dialogs: bool,
    /// Last notice / error / confirmation message (`SHOWINFOMSG` equivalent).
    pub last_notice: Option<String>,
    /// Every notice in the order shown.
    pub notices: Vec<String>,
    /// Last YESNO question asked by a delete action.
    pub last_question: Option<String>,
    catalog_guid_index: HashMap<String, usize>,
    editor_files: Option<PathBuf>,
    filter: String,
    owner: HWND,
    form_has_preview: bool,
    /// `$MULTI`: 0 = one row, 1 = `guid;guid`, 3 = `name;name`.
    pub multi: i32,
    /// `STARTTIMER`/`DIFFTIMER`: the search runs one second after typing.
    search_timer: Option<std::time::Instant>,
    /// GUIDs with a `_tAll\\<guid> [..._MOD].xml` file (`FILENAMEMODWILD`).
    mod_files: Option<HashSet<String>>,
    /// `$ODICTVALIDASSETS` cache for Global Search (`INITVALIDASSETS`
    /// 44265-44282): normalized GUIDs from `EditorFiles/*/xml.list` and
    /// `_tAll/*_MOD].xml`.
    valid_assets: Option<Vec<String>>,
    /// Sandbox `<work_root>/EditorFiles/_gFilterObjects/xml.list` written by
    /// the last Global Search (`QUICKLOAD` 46760-46768).
    last_global_filter_file: Option<PathBuf>,
    /// Last Global Search result-list write/read error (recorded silently,
    /// like AutoIt's unchecked `FileOpen`/`FileWriteLine`).
    global_filter_error: Option<String>,
    /// `MODCHECKCOMPATIBILITY` (`res/unsupported.guid`, 44367-44371, 44680-44686).
    compatibility: CompatibilityList,
    /// `$ODICTICONS` loaded from `<app_dir>/Temp/icons.cache` +
    /// `modgraphics` placeholders (44486-44501, `ICONFORID`/`ADDTOIMAGELIST`).
    icon_library: IconLibrary,
    /// `$ODICTRARITYGUID` from `<app_dir>/Temp/rarity.cache` (44516-44528).
    rarity_cache: HashMap<String, String>,
    /// `EditorFiles/_tAll` GUID -> wrapper path index (lazy).
    t_all_index: Option<HashMap<String, PathBuf>>,
    /// GUID -> `<Asset><Template>` from the `_tAll` wrapper (`MODGETTEMPLATE`).
    template_cache: HashMap<String, Option<String>>,
    /// Icon file path (lower-case) -> `$QPICKLIST1` image index (`$ODICTICONLIST`
    /// keyed by icon because `CREATEIMAGELIST` deduplicates identical icons).
    row_icon_indices: HashMap<String, Option<i32>>,
    /// GUID whose icon was blended into `$SELICON` (None = fallback bitmap).
    selicon_icon_guid: Option<String>,
}

/// Writable work root for QuickLoad tool state: the F54 preset copies live in
/// `filterxml/` and mod deletion uses `EditorFiles/`, `new_mods/` and `mods/`
/// below this folder. It is rooted at the settings sandbox (or
/// `MODTOOL_APP_ROOT` / the system temp dir), never in the read-only shipped
/// `ModTool_5.5` tree.
pub fn quickload_work_root(resources: &Resources) -> PathBuf {
    crate::paths::home(resources)
}

/// Writable sandbox path of the `_gFilterObjects/xml.list` result cache
/// (`$APPSOURCE & "_gFilterObjects\xml.list"`, `$APPSOURCE = @ScriptDir &
/// "\EditorFiles\"`, 38547; written at 46473-46480 / 46760-46767 and read back
/// by `QUICKLOAD("", "#_gFilter", ...)` 46481 / 71130):
/// `<quickload_work_root>/EditorFiles/_gFilterObjects/xml.list`. The shipped
/// `ModTool_5.5/EditorFiles` tree is never written.
pub fn quickload_filter_list_path(resources: &Resources) -> PathBuf {
    quickload_work_root(resources)
        .join("EditorFiles")
        .join("_gFilterObjects")
        .join("xml.list")
}

/// `FileDelete` + `FileOpen(..., 9)` + `FileWriteLine` per line: create the
/// parent folder, overwrite the list with CRLF line endings.
fn write_filter_list_file(path: &Path, lines: &[String]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push_str("\r\n");
    }
    fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Arial 11 pt `HFONT` for embedded preview labels (`QUICKLABEL` labels use
/// `GUICtrlSetFont(..., 11, 200/800, Default, "Arial")`); kept process-wide
/// like the native form font cache.
fn preview_font(weight: u16) -> HFONT {
    PREVIEW_FONTS.with(|fonts| {
        let mut fonts = fonts.borrow_mut();
        if fonts.is_none() {
            let dpi = unsafe {
                let screen = GetDC(std::ptr::null_mut());
                let dpi = GetDeviceCaps(screen, LOGPIXELSY as i32);
                ReleaseDC(std::ptr::null_mut(), screen);
                if dpi <= 0 { 96 } else { dpi }
            };
            let height = -(((11.0 * dpi as f32) / 72.0).round() as i32);
            let make = |weight: u16| {
                let face = crate::native::wide("Arial");
                unsafe {
                    CreateFontW(
                        height,
                        0,
                        0,
                        0,
                        weight as i32,
                        0,
                        0,
                        0,
                        1,
                        0,
                        0,
                        0,
                        0,
                        face.as_ptr(),
                    )
                }
            };
            *fonts = Some((make(200), make(800)));
        }
        let (normal, bold) = fonts.expect("preview fonts initialized above");
        if weight >= 600 { bold } else { normal }
    })
}

/// Environment the dialog needs for refreshing (borrowed from the app).
pub struct QuickLoadEnv<'a> {
    pub resources: &'a Resources,
    pub loaded: Option<&'a LoadedCatalog>,
    pub texts: &'a GameTexts,
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn text_pair(key: &'static str) -> (&'static str, &'static str) {
    (key, translation_de(key).unwrap_or(key))
}

#[allow(clippy::too_many_arguments)]
fn qs(
    instance: &'static str,
    line: u32,
    kind: Kind,
    var: &'static str,
    text_en: &'static str,
    text_de: &'static str,
    rect: Rect,
    style_value: i32,
    image: &'static str,
    font: FontSpec,
    fg: i32,
    bg: i32,
    tooltip_en: &'static str,
    tooltip_de: &'static str,
    visible: bool,
) -> ControlSpec {
    ControlSpec {
        instance,
        line,
        function: "QUICKLOAD",
        kind,
        var,
        text_key: "",
        text_en,
        text_de,
        rect,
        style_value,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image,
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en,
        tooltip_de,
        font,
        fg,
        bg,
        visible,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

#[allow(clippy::too_many_arguments)]
fn qbutton(
    instance: &'static str,
    line: u32,
    var: &'static str,
    key: &'static str,
    rect: Rect,
    style: i32,
    image: &'static str,
    font: FontSpec,
    fg: i32,
    bg: i32,
    tip_key: &'static str,
    visible: bool,
) -> ControlSpec {
    let (en, de) = text_pair(key);
    let (tip_en, tip_de) = if tip_key.is_empty() {
        ("", "")
    } else {
        text_pair(tip_key)
    };
    qs(
        instance,
        line,
        Kind::Button,
        var,
        en,
        de,
        rect,
        style,
        image,
        font,
        fg,
        bg,
        tip_en,
        tip_de,
        visible,
    )
}

fn qpic(
    instance: &'static str,
    line: u32,
    var: &'static str,
    rect: Rect,
    image: &'static str,
    visible: bool,
) -> ControlSpec {
    qs(
        instance,
        line,
        Kind::Pic,
        var,
        "",
        "",
        rect,
        -1,
        image,
        FontSpec::new(10.0, 400, "Bookman Old Style"),
        -1,
        -3,
        "",
        "",
        visible,
    )
}

/// Build the QuickLoad control table in AutoIt creation order (source lines in
/// comments): QUICKLOAD 46524-46624 + CREATEWINDOW 67711-67732.
#[cfg(test)]
fn quickload_specs(topmenu: bool) -> Vec<ControlSpec> {
    quickload_specs_for(topmenu, false)
}

/// `quickload_specs_for(true, true)` is the widened 1140×640 preview layout:
/// `$GLOBALX = 360` (46511-46516) shifts the category buttons, pick list,
/// `$SELICON`, tag buttons, `$QLCOUNT`, OK/Cancel, mod buttons, search row and
/// model toggle right by 360; `$QTOP` stays at x = 16 with width `$GUIW - 108`
/// (46557); `$BTSEARCH` (x = 16) and the finder label (x = 40) stay in the
/// left column (46596-46600); `QUICKPREVIEW_INTERNAL` controls occupy
/// x = 0..369 inside the same window.
fn quickload_specs_for(topmenu: bool, preview: bool) -> Vec<ControlSpec> {
    let gx = if preview { GLOBALX_PREVIEW } else { 0 };
    let width = QL_W + gx;
    let bookman = |pt: f32, weight: u16| FontSpec::new(pt, weight, "Bookman Old Style");
    let mut specs = Vec::new();
    // CREATEWINDOW($GUIW, $GUIH) 67711-67732 (MODE=0): chrome pictures.
    specs.push(qpic(
        "Q0001",
        67712,
        "",
        Rect::new(0, 0, width, 40),
        "top_clear.bmp",
        true,
    ));
    specs.push(qpic(
        "Q0002",
        67713,
        "",
        Rect::new(0, 40, 4, QL_H - 40),
        "back_w.bmp",
        true,
    ));
    specs.push(qpic(
        "Q0003",
        67714,
        "",
        Rect::new(width - 4, 40, 4, QL_H - 40),
        "back_e.bmp",
        true,
    ));
    specs.push(qpic(
        "Q0004",
        67715,
        "",
        Rect::new(0, QL_H - 4, width, 4),
        "back_s.bmp",
        true,
    ));
    specs.push(qpic(
        "Q0005",
        67716,
        "",
        Rect::new(0, QL_H - 16, 16, 16),
        "back_sw.bmp",
        true,
    ));
    specs.push(qpic(
        "Q0006",
        67717,
        "",
        Rect::new(width - 16, QL_H - 16, 16, 16),
        "back_se.bmp",
        true,
    ));
    specs.push(qpic(
        "Q0007",
        67718,
        "",
        Rect::new(0, 0, 16, 16),
        "back_nw.bmp",
        true,
    ));
    specs.push(qpic(
        "Q0008",
        67719,
        "",
        Rect::new(width - 16, 0, 16, 16),
        "back_ne.bmp",
        true,
    ));

    // $QLCATBTNS[0..5] 46524-46536: x = 16 + GLOBALX + T*89.333, w = 85, y = 56.
    let names = [
        "Products",
        "Farms",
        "Factories",
        "Items",
        "Vehicles",
        "Public",
    ];
    for (index, name) in names.iter().enumerate() {
        let x = gx + 16 + ((index as f64) * 89.333_333) as i32;
        let (en, de) = text_pair(name);
        specs.push(ControlSpec {
            instance: leak(format!("Q01{index:02}")),
            line: 46527,
            function: "QUICKLOAD",
            kind: Kind::Button,
            var: leak(format!("$QLCATBTNS[{index}]")),
            text_key: "",
            text_en: en,
            text_de: de,
            rect: Rect::new(x, 56, 85, 22),
            style_value: -1,
            style_expr: "",
            exstyle_value: -1,
            exstyle_expr: "",
            parent: "",
            image: "",
            images: &[],
            dynamic_image: false,
            tooltip_key: "",
            tooltip_en: "",
            tooltip_de: "",
            font: bookman(9.0, 400),
            fg: -1,
            bg: if index == 0 { GREEN } else { BACKCOLOR },
            visible: topmenu,
            enabled: true,
            checked: false,
            condition: Condition::None,
            init_kinds: &[],
            init_lines: &[],
        });
    }

    // $QPICKLIST1 46541-46547: y=80 (TOPMENU=1) or 56, height 516/540.
    let (list_y, list_h) = if topmenu {
        (80, QL_H - 124)
    } else {
        (56, QL_H - 100)
    };
    specs.push(qs(
        "Q0020",
        46542,
        Kind::ListView,
        "$QPICKLIST1",
        "Name|GUID|Region| ",
        "Name|GUID|Region| ",
        Rect::new(gx + 16, list_y, 532, list_h),
        0x4D, // LVS_SHAREIMAGELISTS|LVS_REPORT|LVS_SHOWSELALWAYS|LVS_SINGLESEL
        "",
        bookman(11.0, 400),
        -1,
        BACKCOLOR,
        "",
        "",
        true,
    ));
    // $QLSHADE hidden 46548-46550.
    specs.push(qpic(
        "Q0021",
        46548,
        "$QLSHADE",
        Rect::new(gx + 16, 56, 532, QL_H - 100),
        "bk_col_def.bmp",
        false,
    ));
    // $QTOP 46557-46560.
    let (top_en, top_de) = text_pair("Choose Object");
    specs.push(qs(
        "Q0022",
        46557,
        Kind::Label,
        "$QTOP",
        top_en,
        top_de,
        Rect::new(16, 4, width - 108, 36),
        -1,
        "",
        bookman(20.0, 800),
        YELLOW,
        -2,
        "",
        "",
        true,
    ));
    // $SELICON 46561-46562: 128x128 BS_BITMAP; fallback icon is set after refresh.
    specs.push(qbutton(
        "Q0023",
        46561,
        "$SELICON",
        "",
        Rect::new(gx + 594, 56, 128, 128),
        0x80,
        "",
        ICON_BUTTON_FONT,
        -1,
        -3,
        "",
        true,
    ));

    // $QL_BTN[0..11] 46564-46568. QL_BTN[0] gets "All"; the rest are filled by
    // QREFRESHLIST and hidden until used.
    for index in 0..12 {
        let (en, de) = if index == 0 {
            text_pair("All")
        } else {
            ("", "")
        };
        specs.push(ControlSpec {
            instance: leak(format!("Q02{index:02}")),
            line: 46565,
            function: "QUICKLOAD",
            kind: Kind::Button,
            var: leak(format!("$QL_BTN[{index}]")),
            text_key: "",
            text_en: en,
            text_de: de,
            rect: Rect::new(gx + 570, 190 + index * 28, 176, 25),
            style_value: -1,
            style_expr: "",
            exstyle_value: -1,
            exstyle_expr: "",
            parent: "",
            image: "",
            images: &[],
            dynamic_image: false,
            tooltip_key: "",
            tooltip_en: "",
            tooltip_de: "",
            font: bookman(10.0, 200),
            fg: -1,
            bg: -3,
            visible: index == 0,
            enabled: true,
            checked: false,
            condition: Condition::None,
            init_kinds: &[],
            init_lines: &[],
        });
    }

    // $QLCOUNT 46575-46578: "0" & GUI_TRANSLATE("Items"), 10 pt weight 200.
    specs.push(qbutton(
        "Q0300",
        46575,
        "$QLCOUNT",
        "0Items",
        Rect::new(gx + 570, 564, 176, 24),
        -1,
        "",
        bookman(10.0, 200),
        -1,
        -3,
        "Click to hide/unhide unsupported objects.",
        true,
    ));
    // $OK 46579-46581.
    specs.push(qbutton(
        "Q0301",
        46579,
        "$OK",
        "OK",
        Rect::new(gx + 570, 592, 84, 25),
        -1,
        "",
        bookman(10.0, 200),
        -1,
        GREEN,
        "OK",
        true,
    ));
    // $CANCEL 46582-46584.
    specs.push(qbutton(
        "Q0302",
        46582,
        "$CANCEL",
        "Cancel",
        Rect::new(gx + 662, 592, 84, 25),
        -1,
        "",
        bookman(10.0, 200),
        -1,
        RED,
        "Cancel",
        true,
    ));
    // $Q_BT_DELETE_SELECTED / WITH_MOD / CREATE_LIST 46585-46594.
    specs.push(qbutton(
        "Q0303",
        46585,
        "$Q_BT_DELETE_SELECTED",
        "",
        Rect::new(gx + 550, 56, 24, 24),
        0x80,
        "bt_delete.bmp",
        ICON_BUTTON_FONT,
        -1,
        -3,
        "Remove mod from library.",
        true,
    ));
    specs.push(qbutton(
        "Q0304",
        46589,
        "$Q_BT_DELETE_SELECTED_WITH_MOD",
        "",
        Rect::new(gx + 550, 88, 24, 24),
        0x80,
        "bt_kill.bmp",
        ICON_BUTTON_FONT,
        -1,
        -3,
        "Remove mod from library AND delete corresponding folder in new_mods.",
        true,
    ));
    specs.push(qbutton(
        "Q0305",
        46593,
        "$Q_BT_CREATE_LIST",
        "",
        Rect::new(gx + 550, 152, 24, 24),
        0x80,
        "bt_save.bmp",
        ICON_BUTTON_FONT,
        -1,
        -3,
        "Create new list.",
        false,
    ));

    // Bottom bar 46595-46624.
    specs.push(qbutton(
        "Q0306",
        46595,
        "$BTSEARCH",
        "",
        Rect::new(16, QL_H - 44, 16, 32),
        0x80,
        "bt_arr_left.png",
        ICON_BUTTON_FONT,
        -1,
        -3,
        "XML-based asset finder",
        true,
    ));
    let (footer_en, footer_de) = text_pair("XML-based asset finder");
    specs.push(qs(
        "Q0307",
        46599,
        Kind::Label,
        "",
        footer_en,
        footer_de,
        Rect::new(40, QL_H - 44, 256, 32),
        514,
        "",
        bookman(10.0, 600),
        -1,
        -2,
        "",
        "",
        true,
    ));
    // $BTSEARCHMODE / $ISEARCH 46601-46614: `$G_QUICK_SEARCH_MODE = 1`
    // (global, 39698) is the source default -> "Global Search" + backcolor edit;
    // Local Search paints the edit green.
    specs.push(qbutton(
        "Q0308",
        46602,
        "$BTSEARCHMODE",
        "Global Search",
        Rect::new(gx + 16, QL_H - 40, 128, 24),
        -1,
        "",
        bookman(10.0, 600),
        -1,
        BACKCOLOR,
        "",
        true,
    ));
    specs.push(qs(
        "Q0309",
        46606,
        Kind::Input,
        "$ISEARCH",
        "",
        "",
        Rect::new(gx + 146, QL_H - 40, 344, 24),
        -1,
        "",
        bookman(12.0, 200),
        -1,
        BACKCOLOR, // $G_QUICK_SEARCH_MODE = 1 (Global Search) -> backcolor edit
        "",
        "",
        true,
    ));
    specs.push(qbutton(
        "Q0310",
        46617,
        "$BTCLEAR",
        "",
        Rect::new(gx + 494, QL_H - 40, 24, 24),
        0x80,
        "bt_clearsearch.bmp",
        ICON_BUTTON_FONT,
        -1,
        -3,
        "Search (name or guid)",
        true,
    ));
    specs.push(qbutton(
        "Q0311",
        46622,
        "$Q_TOGGLE_MODEL",
        "",
        Rect::new(gx + 520, QL_H - 40, 24, 24),
        0x80,
        "bt_modelview_d.bmp",
        ICON_BUTTON_FONT,
        -1,
        -3,
        "Toggle model viewer.",
        true,
    ));
    if preview {
        // `QUICKPREVIEW_INTERNAL` (46135-46450) controls created inside the
        // QuickLoad window after the 42 QuickLoad controls (live r74 dump
        // ids 51+ parented to the QuickLoad AutoIt GUI).
        specs.extend(preview_control_specs());
    }
    specs
}

/// Controls of the embedded preview strip (`QUICKPREVIEW_INTERNAL`), created
/// in the widened window at x = 0..369, initially hidden until
/// [`QuickLoad::sync_quick_preview`] applies a layout. Dynamic labels use a
/// hidden pool of [`QUICK_PREVIEW_LABEL_SLOTS`] slots (`$QP_L00`..) whose
/// text/rect/colour/font are updated on every preview refresh.
fn preview_control_specs() -> Vec<ControlSpec> {
    let mut specs = Vec::new();
    let border_font = FontSpec::new(8.25, 400, "MS Shell Dlg");
    // `_GDIPLUS_GRAPHICSDRAWRECT($HGRAPHIC, 13, 51, 356, 544)` (46203): 1 px
    // outline from (13, 51) to (369, 595) in the left strip.
    for (index, (var, rect)) in [
        ("$QP_BORDER_T", Rect::new(13, 51, 357, 1)),
        ("$QP_BORDER_B", Rect::new(13, 595, 357, 1)),
        ("$QP_BORDER_L", Rect::new(13, 51, 1, 545)),
        ("$QP_BORDER_R", Rect::new(369, 51, 1, 545)),
    ]
    .into_iter()
    .enumerate()
    {
        specs.push(qs(
            leak(format!("QP-BORDER-{index}")),
            46203,
            Kind::Label,
            var,
            "",
            "",
            rect,
            -1,
            "",
            border_font,
            0,
            0,
            "",
            "",
            false,
        ));
    }
    // `$PREVICON` (46199): 64×64 BS_BITMAP button, initial rect (14, 52).
    specs.push(qbutton(
        "QP-ICON",
        46199,
        PREVIEW_ICON_VAR,
        "",
        Rect::new(14, 52, 64, 64),
        0x80,
        "",
        ICON_BUTTON_FONT,
        -1,
        -3,
        "",
        false,
    ));
    // `$BKLABEL` (46205/46217), name (46209/46221), second line (46213/46225).
    specs.push(qs(
        "QP-BK",
        46205,
        Kind::Label,
        PREVIEW_BK_VAR,
        "",
        "",
        Rect::new(84, 53, 280, 64),
        -1,
        "",
        FontSpec::new(11.0, 200, "Arial"),
        0,
        -3,
        "",
        "",
        false,
    ));
    specs.push(qs(
        "QP-NAME",
        46209,
        Kind::Label,
        PREVIEW_NAME_VAR,
        "",
        "",
        Rect::new(88, 58, 276, 24),
        -1,
        "",
        FontSpec::new(11.0, 800, "Arial"),
        16_777_215,
        -3,
        "",
        "",
        false,
    ));
    specs.push(qs(
        "QP-SECOND",
        46213,
        Kind::Label,
        PREVIEW_SECOND_VAR,
        "",
        "",
        Rect::new(88, 82, 276, 24),
        -1,
        "",
        FontSpec::new(11.0, 200, "Arial"),
        16_777_215,
        -3,
        "",
        "",
        false,
    ));
    // Dynamic label slots (`QUICKLABEL` labels, 46236-46463).
    for index in 0..QUICK_PREVIEW_LABEL_SLOTS {
        specs.push(qs(
            leak(format!("QP-L{:03}", index + 1)),
            46236,
            Kind::Label,
            leak(format!("$QP_L{index:02}")),
            "",
            "",
            Rect::new(20, 138, 1, 1),
            -1,
            "",
            FontSpec::new(11.0, 200, "Arial"),
            0,
            -3,
            "",
            "",
            false,
        ));
    }
    for spec in &mut specs {
        spec.function = "QUICKPREVIEW_INTERNAL";
    }
    specs
}

const _: () = assert!(GLOBALX_PREVIEW == QUICK_WINDOW_WIDTH);

/// Split a cache folder name the way `QREFRESHLIST` (47045-47053) does:
/// `$R` is the first character at offset >= 4 (1-based, after `_x`) whose
/// `Asc()` is below 97 (i.e. not a lower-case ASCII letter: upper-case letter,
/// digit or symbol); `$BTIP = StringTrimLeft(StringLeft($TEXT, $R - 1), 2)`
/// and `$BTEXT = StringTrimLeft($TEXT, $R - 1)` (or the part after `_x` when
/// empty). Returns `(type_prefix, suffix)` without the leading `_x`:
/// `_pProductsBasics` -> `("Products", "Basics")`, `_tFarms1Moderate` ->
/// `("Farms", "1Moderate")`, `_lListModerate` -> `("List", "Moderate")`.
fn folder_parts(folder: &str) -> (String, String) {
    let text = folder.rsplit('\\').next().unwrap_or(folder);
    let Some(stripped) = text.strip_prefix('_') else {
        return (text.to_owned(), text.to_owned());
    };
    let chars: Vec<char> = stripped.chars().collect();
    let mut split = chars.len();
    for (index, c) in chars.iter().enumerate() {
        if index >= 2 && !c.is_ascii_lowercase() {
            split = index;
            break;
        }
    }
    let type_prefix: String = chars
        .get(1..split)
        .map(|part| part.iter().collect())
        .unwrap_or_default();
    let suffix: String = chars[split..].iter().collect();
    let suffix = if suffix.is_empty() {
        type_prefix.clone()
    } else {
        suffix
    };
    (type_prefix, suffix)
}

/// `GUI_TRANSLATE` for folder-derived tag labels. `translations_data` misses
/// a few short category names that the live German r74 dump translates
/// (`Baumaterial`, `Abstrakt`, `Zwischenprodukte`, `Rohstoffe`, `Alle`), so
/// those keep their observed original wording here.
fn translate_folder_text(lang: Lang, key: &str) -> String {
    match (lang, key) {
        (Lang::German, "Construction") => "Baumaterial".to_owned(),
        (Lang::German, "Other") => "Abstrakt".to_owned(),
        (Lang::German, "Process") => "Zwischenprodukte".to_owned(),
        (Lang::German, "Raw") => "Rohstoffe".to_owned(),
        (Lang::German, "All") => "Alle".to_owned(),
        _ => translate(lang, key),
    }
}

/// Decode a cache folder name into its tag-button label (QREFRESHLIST
/// 47047-47068): `_pProductsBasics` -> `Basics`, `_pProductsMODs` ->
/// `MODs (Products)`, `_lListModerate` -> `Moderate`, `_lExpeditionAll` ->
/// `All Expedition`, `_tFarms1Moderate` -> `1Moderate`. Non-underscore
/// entries are translated as a whole (`GUI_TRANSLATE($TEXT)`).
fn folder_label(folder: &str, lang: Lang) -> String {
    let text = folder.rsplit('\\').next().unwrap_or(folder);
    if text.starts_with('_') {
        let (type_prefix, suffix) = folder_parts(folder);
        if suffix == "All" {
            return format!(
                "{} {}",
                translate_folder_text(lang, "All"),
                translate_folder_text(lang, &type_prefix)
            );
        }
        if suffix == "MODs" {
            return format!("MODs ({})", translate_folder_text(lang, &type_prefix));
        }
        return translate_folder_text(lang, &suffix);
    }
    translate_folder_text(lang, text)
}

/// Tag-button tooltip (`GUICtrlSetTip($QL_BTN[$BCOUNT], GUI_TRANSLATE($BTIP))`
/// 47062, or `GUI_TRANSLATE($TEXT)` for plain entries 47066): the folder type
/// prefix (`Products`, `Farms`, `Items`, `List`, `Expedition`, ...).
fn folder_tooltip(folder: &str, lang: Lang) -> String {
    let text = folder.rsplit('\\').next().unwrap_or(folder);
    if text.starts_with('_') {
        translate_folder_text(lang, &folder_parts(folder).0)
    } else {
        translate_folder_text(lang, text)
    }
}

/// `EDITORFROMTEMPLATE` (47306-47338): category index 0..6 for a template from
/// `$__TEMPLATES_*` (38229-38234), or `None` for unlisted templates.
fn editor_from_template(template: &str) -> Option<usize> {
    let template = template.trim();
    if template.is_empty() {
        return None;
    }
    EDITOR_TEMPLATES
        .iter()
        .position(|list| list.contains(&template))
}

/// `$ODICTITEMDEFAULTALLOCATION` (44313-44325): allocation of the item
/// templates in `templates.xml`.
fn default_allocation(template: &str) -> Option<&'static str> {
    DEFAULT_ALLOCATIONS
        .iter()
        .find(|(name, _)| *name == template)
        .map(|(_, allocation)| *allocation)
}

fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Case-insensitive substring test matching AutoIt `StringInStr` default
/// (`caseSense = 0`).
fn contains_ci(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

const DEFAULT_ALLOCATIONS: [(&str, &str); 7] = [
    ("GuildhouseItem", "GuildHouse"),
    ("HarborOfficeItem", "HarborOffice"),
    ("ShipSpecialist", "Ship"),
    ("TownhallItem", "TownHall"),
    ("VehicleItem", "Ship"),
    ("CultureItem", "Zoo"),
    ("QuestItem", "None"),
];

/// First text content of `<tag>...</tag>` in a wrapper XML (`MODGETTEMPLATE`
/// reads `//Asset/Template`, 66934).
fn xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    let text = xml[start..end].trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Load `$ODICTRARITYGUID` from `<app_dir>/Temp/rarity.cache` (44516-44528):
/// lines `GUID->Rarity` whose key satisfies `Int(StringLeft($LINE, 2)) > 0`
/// and with a non-empty value.
fn load_rarity_cache(app_dir: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(bytes) = fs::read(app_dir.join("Temp").join("rarity.cache")) else {
        return map;
    };
    let text = String::from_utf8_lossy(&bytes);
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        let Some((key, value)) = line.split_once("->") else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if autoit_int(key) > 0 && !value.is_empty() {
            map.insert(key.to_owned(), value.to_owned());
        }
    }
    map
}

/// `INITVALIDASSETS` (44265-44282) fallback for global search without a loaded
/// catalog: `$ODICTVALIDASSETS` = GUIDs from every `EditorFiles/*/xml.list`
/// plus `_tAll/*_MOD].xml` wrapper names, first occurrence kept.
fn valid_asset_guids_from_editor_files(editor_files: &Path) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    let mut dirs: Vec<PathBuf> = fs::read_dir(editor_files)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    for dir in dirs {
        let Ok(contents) = fs::read_to_string(dir.join("xml.list")) else {
            continue;
        };
        for line in contents.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some((raw_guid, _)) = parse_list_file_name(line) else {
                continue;
            };
            // `$GUID = String(Int($ARR[$U]))` (44273).
            let guid = autoit_int(&raw_guid).to_string();
            if seen.insert(guid.clone()) {
                out.push(guid);
            }
        }
    }
    if let Ok(entries) = fs::read_dir(editor_files.join("_tAll")) {
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with("_MOD].xml"))
            .collect();
        names.sort();
        for name in names {
            // `$GUID = String(Int($LISTARR[$T]))` (44279).
            let guid = autoit_int(&name).to_string();
            if guid != "0" && seen.insert(guid.clone()) {
                out.push(guid);
            }
        }
    }
    out
}

/// `UPDATELVICONS` (43122-43137) row background: incompatible GUIDs win
/// (`14721184`), then MOD-range GUIDs (`$COL_MODCOLOR`), then names carrying
/// the `" (MOD)"` wrapper suffix (`$COL_ORGCOLOR`), else the default
/// `$C_BACKCOLOR` (no stored colour).
fn row_background_colour(item: &QuickLoadItem) -> Option<u32> {
    if !item.supported {
        return Some(COL_INCOMPAT);
    }
    if autoit_int(&item.guid) >= MOD_GUID_BASE {
        return Some(COL_MODCOLOR);
    }
    if item.name.contains(" (MOD)") {
        return Some(COL_ORGCOLOR);
    }
    None
}

impl QuickLoad {
    /// Open the dialog. `filter` is the original `$FILEFILTER` (e.g. `"*"`,
    /// `"#_pProducts"`, `"_lListModerate;..."`); `tag` the original `$TAG`;
    /// `mode` the original `$MODE`.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        parent: HWND,
        lang: Lang,
        filter: &str,
        tag: i32,
        mode: i32,
        title: &str,
        resources: &Resources,
        editor_files: Option<&Path>,
        loaded: Option<&LoadedCatalog>,
        texts: &GameTexts,
    ) -> Result<Self, String> {
        Self::open_internal(
            parent,
            lang,
            filter,
            tag,
            mode,
            title,
            resources,
            editor_files,
            loaded,
            texts,
            1,
            true,
            false,
        )
    }

    /// Open the dialog with the item preview strip (`QUICKPREVIEW_INTERNAL`)
    /// enabled or disabled. [`Self::open`] keeps the strip disabled for
    /// compatibility with the original 780 px dialog.
    #[allow(clippy::too_many_arguments)]
    pub fn open_with_preview(
        parent: HWND,
        lang: Lang,
        filter: &str,
        tag: i32,
        mode: i32,
        title: &str,
        resources: &Resources,
        editor_files: Option<&Path>,
        loaded: Option<&LoadedCatalog>,
        texts: &GameTexts,
        show_preview: bool,
    ) -> Result<Self, String> {
        Self::open_internal(
            parent,
            lang,
            filter,
            tag,
            mode,
            title,
            resources,
            editor_files,
            loaded,
            texts,
            1,
            true,
            show_preview,
        )
    }

    /// [`Self::open`] with the source's `$APPMODE` (1 = Product, 2 = Farm,
    /// 3 = Factory, 4 = Item, 5 = Vehicle, 6 = Public) and `$SHOWICON`
    /// parameters. `filter == "*"` maps to `QLGETFILEFILTER($APPMODE)`
    /// (`#_pProducts`, `#_tFarms`, `#_tFactories`, `#_iItems`, `#_sShips`,
    /// `#_tPublic`) with the category buttons visible and `$APPMODE - 1`
    /// initially green (46511-46538, 45828-45845).
    #[allow(clippy::too_many_arguments)]
    pub fn open_with_appmode(
        parent: HWND,
        lang: Lang,
        filter: &str,
        tag: i32,
        mode: i32,
        title: &str,
        resources: &Resources,
        editor_files: Option<&Path>,
        loaded: Option<&LoadedCatalog>,
        texts: &GameTexts,
        appmode: i32,
        show_icons: bool,
    ) -> Result<Self, String> {
        Self::open_internal(
            parent,
            lang,
            filter,
            tag,
            mode,
            title,
            resources,
            editor_files,
            loaded,
            texts,
            appmode,
            show_icons,
            false,
        )
    }

    /// `QLGETFILEFILTER($A)` (45828-45845).
    pub fn filter_for_appmode(appmode: i32) -> &'static str {
        let index = (appmode.clamp(1, 6) - 1) as usize;
        Self::filter_for_category(index)
    }

    #[allow(clippy::too_many_arguments)]
    fn open_internal(
        parent: HWND,
        lang: Lang,
        filter: &str,
        tag: i32,
        mode: i32,
        title: &str,
        resources: &Resources,
        editor_files: Option<&Path>,
        loaded: Option<&LoadedCatalog>,
        texts: &GameTexts,
        appmode: i32,
        show_icons: bool,
        show_preview: bool,
    ) -> Result<Self, String> {
        let appmode = appmode.clamp(1, 6);
        let (filter, topmenu, tag) = if filter == "*" {
            (Self::filter_for_appmode(appmode).to_owned(), true, tag)
        } else {
            (filter.to_owned(), false, tag)
        };
        // `$ODICTLASTSELECT` / `$Q_TAG` (46498-46506): reuse the remembered
        // tag for a known resolved `$FILEFILTER` when a non-negative tag was
        // passed, otherwise record the passed tag.
        let mut tag = tag;
        update_quickload_memory(|memory| {
            if let Some(&remembered) = memory.last_select.get(&filter) {
                if tag >= 0 {
                    tag = remembered;
                }
            } else {
                memory.last_select.insert(filter.clone(), tag);
            }
            if tag < 0 {
                tag = -tag;
            }
            if memory.current_tag == -1 {
                memory.current_tag = tag;
            }
        });
        let tag = if tag < 0 { -tag } else { tag };
        let hide_unsupported = hide_unsupported_setting(resources);
        let form = Self::create_form(resources, lang, parent, topmenu, show_preview, None)?;
        // `MODCHECKCOMPATIBILITY` dictionary (44367-44371).
        let compatibility = resources
            .res_file("unsupported.guid")
            .and_then(|path| CompatibilityList::load(&path).ok())
            .unwrap_or_default();
        // `$ODICTICONS` (`ICONFORID`/`ADDTOIMAGELIST`): Temp/icons.cache +
        // modgraphics placeholders; missing cache leaves the dictionary empty.
        let icon_library = resources
            .modtool_dir
            .as_deref()
            .map(|app_dir| IconLibrary::load_modtool_caches(app_dir, &compatibility))
            .unwrap_or_default();
        let rarity_cache = resources
            .modtool_dir
            .as_deref()
            .map(load_rarity_cache)
            .unwrap_or_default();
        let mut state = Self {
            form,
            lang,
            mode,
            topmenu,
            category: if topmenu { (appmode - 1) as usize } else { 0 },
            folder_labels: Vec::new(),
            folders: Vec::new(),
            tag,
            items: Vec::new(),
            search: String::new(),
            // `$G_QUICK_SEARCH_MODE = 1` (39698) -> Global Search default
            // (live dumps r74/r87b/r91 show "Global Search"/"Globale Suche").
            global_search: quickload_memory().global_search,
            global_asset_search: false,
            hide_unsupported,
            selected_guid: None,
            result: None,
            done: false,
            accepted: false,
            show_icons,
            appmode,
            show_preview,
            quick_preview: None,
            last_preview_error: None,
            model_viewer: None,
            queued_confirm: None,
            queued_list_name: None,
            suppress_dialogs: false,
            last_notice: None,
            notices: Vec::new(),
            last_question: None,
            catalog_guid_index: loaded
                .map(|loaded| {
                    loaded
                        .catalog
                        .assets
                        .iter()
                        .enumerate()
                        .map(|(index, asset)| (asset.guid.clone(), index))
                        .collect()
                })
                .unwrap_or_default(),
            editor_files: editor_files.map(Path::to_path_buf),
            filter: String::new(),
            owner: parent,
            form_has_preview: show_preview,
            multi: 0,
            search_timer: None,
            mod_files: None,
            valid_assets: None,
            last_global_filter_file: None,
            global_filter_error: None,
            compatibility,
            icon_library,
            rarity_cache,
            t_all_index: None,
            template_cache: HashMap::new(),
            row_icon_indices: HashMap::new(),
            selicon_icon_guid: None,
        };
        // Column widths set right after creation (46553-46556): Name 192,
        // GUID 84, Region 100, Rarity/template 100.
        state.apply_base_column_widths();
        state.expand_filter(&filter);
        state.selected_guid = None;
        let env = QuickLoadEnv {
            resources,
            loaded,
            texts,
        };
        state.refresh(&env);
        state.form.set_text("$ISEARCH", &state.search);
        state.update_search_ui();
        state.update_count_color();
        state.form.set_focus_var("$ISEARCH");
        state.form.show();
        let _ = title;
        Ok(state)
    }

    /// Create the real Win32 QuickLoad window: 780×640 without preview
    /// (`$GLOBALX = 0`) or 1140×640 with the embedded preview strip controls
    /// (`$GLOBALX = 360`, 46511-46516), centred on the owner with the source
    /// `($G_GUI_W - $GUIW) / 2` offset (46517-46518).
    fn create_form(
        resources: &Resources,
        lang: Lang,
        owner: HWND,
        topmenu: bool,
        preview: bool,
        position: Option<(i32, i32)>,
    ) -> Result<NativeForm, String> {
        let width = if preview {
            QL_W + GLOBALX_PREVIEW
        } else {
            QL_W
        };
        let specs = quickload_specs_for(topmenu, preview);
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = WindowSpec {
            title: "",
            width,
            height: QL_H,
            style: 0x8000_0000,
            exstyle: 0x0008_0000,
            color_key: 0x00FF_00FF,
            background: 0x00DA_CF_A7,
            function: "QUICKLOAD",
            source_line: 46521,
        };
        NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position,
                owner: Some(owner),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(((1600 - width) / 2, (692 - QL_H) / 2)),
            },
        )
    }

    fn apply_base_column_widths(&self) {
        for (column, width) in [(0usize, 192), (1, 84), (2, 100), (3, 100)] {
            self.form
                .listview_set_column_width("$QPICKLIST1", column, width);
        }
    }

    /// Switch `$APPMODE` at runtime. When the category buttons are visible
    /// (`TOPMENU = 1`) this reloads `QLGETFILEFILTER($APPMODE)` and selects the
    /// matching category button; otherwise only the stored mode changes.
    pub fn set_appmode(&mut self, appmode: i32, env: &QuickLoadEnv<'_>) {
        let appmode = appmode.clamp(1, 6);
        self.appmode = appmode;
        if self.topmenu {
            let index = (appmode - 1) as usize;
            self.category = index;
            self.tag = 0;
            self.selected_guid = None;
            let filter = Self::filter_for_category(index);
            self.expand_filter(filter);
            self.refresh(env);
            self.form.set_focus_var("$ISEARCH");
        }
    }

    /// Runtime `$SHOWICON` toggle: updates the stored flag and repaints the
    /// 128×128 `$SELICON` (icon blend vs. `back_button48.bmp` fallback).
    pub fn set_show_icons(&mut self, env: &QuickLoadEnv<'_>, show: bool) {
        self.show_icons = show;
        self.update_selicon(env);
    }

    /// Builder form of [`Self::set_show_icons`].
    pub fn with_show_icons(mut self, env: &QuickLoadEnv<'_>, show: bool) -> Self {
        self.set_show_icons(env, show);
        self
    }

    /// Enable/disable the QuickLoad item preview strip at runtime
    /// (`$G_ITEM_PREVIEW` / `$DO_SHOWPREVIEW` preview mode). Toggling rebuilds
    /// the real Win32 form between the 780×640 layout (`$GLOBALX = 0`, no
    /// preview controls) and the widened 1140×640 layout with the embedded
    /// 360 px strip (`$GLOBALX = 360`, `QUICKPREVIEW_INTERNAL` controls),
    /// preserving the filter, tag, selection, search text, list rows and
    /// notices. (The source decides `$GLOBALX` once at dialog open; the
    /// rebuild backs the port's runtime toggle.)
    pub fn set_show_preview(&mut self, env: &QuickLoadEnv<'_>, show: bool) {
        self.show_preview = show;
        if self.form_has_preview != show {
            if let Err(error) = self.rebuild_form(env, show) {
                self.notify(&format!("Could not resize QuickLoad: {error}"), 0x30);
                self.show_preview = self.form_has_preview;
                return;
            }
        }
        if !show {
            self.close_quick_preview();
            self.last_preview_error = None;
            return;
        }
        self.sync_quick_preview(env);
    }

    /// Builder form of [`Self::set_show_preview`].
    pub fn with_preview(mut self, env: &QuickLoadEnv<'_>, show: bool) -> Self {
        self.set_show_preview(env, show);
        self
    }

    /// Rebuild the native form for the 780 (no preview) or 1140 (embedded
    /// preview) layout at the same screen position/owner, re-applying the
    /// dialog state.
    fn rebuild_form(&mut self, env: &QuickLoadEnv<'_>, preview: bool) -> Result<(), String> {
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(self.form.hwnd, &mut rect);
        }
        let form = Self::create_form(
            env.resources,
            self.lang,
            self.owner,
            self.topmenu,
            preview,
            Some((rect.left, rect.top)),
        )?;
        // The model viewer and preview state belong to the old window.
        self.close_model_viewer();
        self.quick_preview = None;
        self.selicon_icon_guid = None;
        self.row_icon_indices.clear();
        self.form = form;
        self.form_has_preview = preview;
        self.apply_base_column_widths();
        self.form.set_text("$ISEARCH", &self.search);
        self.update_search_ui();
        self.refresh(env);
        if self.hide_unsupported {
            self.update_count_color();
        }
        self.form.set_focus_var("$ISEARCH");
        self.form.show();
        Ok(())
    }

    /// Whether the embedded quick preview strip is currently visible.
    pub fn quick_preview_visible(&self) -> bool {
        self.quick_preview.is_some()
            && self
                .form
                .hwnd_by_var(PREVIEW_NAME_VAR)
                .is_some_and(|_| self.form.is_visible_var(PREVIEW_NAME_VAR))
    }

    /// Window handle hosting the preview strip while visible: the QuickLoad
    /// window itself (the strip is embedded at x = 0..360 of the widened
    /// 1140×640 dialog, not a separate popup).
    pub fn preview_hwnd(&self) -> Option<HWND> {
        self.quick_preview_visible().then_some(self.form.hwnd)
    }

    /// Current embedded quick preview strip (layout/texts/icon state).
    pub fn quick_preview(&self) -> Option<&QuickPreviewPanel> {
        self.quick_preview.as_ref()
    }

    fn hide_preview_controls(&self) {
        for var in PREVIEW_FIXED_VARS {
            self.form.set_visible_var(var, false);
        }
        for index in 0..QUICK_PREVIEW_LABEL_SLOTS {
            self.form
                .set_visible_var(&format!("$QP_L{index:02}"), false);
        }
    }

    fn close_quick_preview(&mut self) {
        if self.form_has_preview {
            self.hide_preview_controls();
        }
        self.quick_preview = None;
    }

    /// Create/update/drop the embedded preview strip for the current selection
    /// (`QUICKPREVIEW($ID, $QUICKLOADGUI, ...)` 46745, `QUICKPREVIEW_INTERNAL`
    /// 46135-46450). The source deletes and recreates `$CTARR_PREVIEW` controls
    /// on every call; the port updates the pre-created controls of the widened
    /// form (or hides them when the wrapper/GUID is missing or malformed).
    fn sync_quick_preview(&mut self, env: &QuickLoadEnv<'_>) {
        if !self.show_preview || !self.form_has_preview {
            self.close_quick_preview();
            return;
        }
        let Some(guid) = self
            .selected_guid
            .clone()
            .filter(|guid| !guid.trim().is_empty())
        else {
            self.close_quick_preview();
            self.last_preview_error = None;
            return;
        };
        if self
            .quick_preview
            .as_ref()
            .is_some_and(|preview| preview.id == guid && self.quick_preview_visible())
        {
            return;
        }
        let prefer_mods = quickload_memory().prefer_mods;
        let app_dir = env.resources.modtool_dir.clone();
        let editor_files = self
            .editor_files
            .clone()
            .or_else(|| app_dir.as_ref().map(|dir| dir.join("EditorFiles")))
            .or_else(|| env.resources.editor_files.clone());
        let Some(editor_files) = editor_files else {
            self.close_quick_preview();
            self.last_preview_error = None;
            return;
        };
        // `FILENAMEWILD($ID & " *")` (46155 → 48414-48444), using
        // `$G_PREFER_MODS` to prefer `_MOD].xml` wrappers.
        let Some(document_path) = find_preview_wrapper(&editor_files, &guid, prefer_mods) else {
            self.close_quick_preview();
            self.last_preview_error = None;
            return;
        };
        if !document_path.is_file() {
            self.close_quick_preview();
            self.last_preview_error = None;
            return;
        }
        let bytes = match fs::read(&document_path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.close_quick_preview();
                self.last_preview_error =
                    Some(format!("cannot read {}: {error}", document_path.display()));
                return;
            }
        };
        let document = match Document::parse_bytes(&bytes) {
            Ok(document) => document,
            Err(error) => {
                self.close_quick_preview();
                self.last_preview_error =
                    Some(format!("cannot parse {}: {error}", document_path.display()));
                return;
            }
        };
        let dictionary = load_item_dictionary(env.resources);
        let layout = match build_quick_preview_layout(&document, env.texts, &dictionary, self.lang)
        {
            Ok(Some(layout)) => layout,
            Ok(None) => {
                self.close_quick_preview();
                self.last_preview_error = None;
                return;
            }
            Err(error) => {
                self.close_quick_preview();
                self.last_preview_error = Some(error);
                return;
            }
        };
        // `GUICTRLPUREPNG` → `ICONFORID($ID)` resolves through the dialog's
        // `$ODICTICONS` dictionary.
        let icon_path = self
            .icon_library
            .icon_path(&layout.guid)
            .filter(|path| path.is_file())
            .map(Path::to_path_buf);
        self.apply_preview_layout(env.resources, guid, layout, icon_path);
        self.last_preview_error = None;
    }

    fn set_rect_var(&self, var: &str, rect: Rect) {
        if let Some(hwnd) = self.form.hwnd_by_var(var) {
            self.form.set_rect(hwnd, rect.x, rect.y, rect.w, rect.h);
        }
    }

    /// Apply a computed `QuickPreviewLayout` to the embedded controls.
    fn apply_preview_layout(
        &mut self,
        resources: &Resources,
        id: String,
        layout: QuickPreviewLayout,
        icon_path: Option<PathBuf>,
    ) {
        let name_fg = if layout.shade { 0 } else { 16_777_215 };
        let rarity_color = layout.rarity_color;
        self.set_rect_var(PREVIEW_ICON_VAR, layout.icon_rect);
        self.set_rect_var(PREVIEW_BK_VAR, layout.background_rect);
        self.set_rect_var(PREVIEW_NAME_VAR, layout.name_rect);
        self.set_rect_var(PREVIEW_SECOND_VAR, layout.second_line_rect);
        for var in [PREVIEW_BK_VAR, PREVIEW_NAME_VAR, PREVIEW_SECOND_VAR] {
            self.form.set_bk_color_var(var, Some(rarity_color));
        }
        for var in [PREVIEW_NAME_VAR, PREVIEW_SECOND_VAR] {
            self.form.set_fg_color_var(var, Some(name_fg));
        }
        self.form.set_text(PREVIEW_NAME_VAR, &layout.name);
        self.form.set_text(PREVIEW_SECOND_VAR, &layout.second_line);
        // `GUICTRLPUREPNG($PREVICON, $ID)` (46200, 49256-49285): icon blended
        // over `res/back_factory.bmp` at 64×64 + Name/GUID tooltip; no mapped
        // icon leaves the bitmap button blank.
        let mut icon_loaded = false;
        if let Some(path) = icon_path.as_deref() {
            if let Some(image) = self.blend_over(resources, "back_factory.bmp", path, 64) {
                icon_loaded = self.form.set_image_rgba(PREVIEW_ICON_VAR, &image);
            }
            let tip = format!("Name: {}\r\nGUID: {}\r\n", layout.name, layout.guid);
            self.form.update_tip(PREVIEW_ICON_VAR, &tip);
        } else {
            self.form.update_tip(PREVIEW_ICON_VAR, "");
        }
        if !icon_loaded {
            let blank = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0]));
            self.form.set_image_rgba(PREVIEW_ICON_VAR, &blank);
        }
        for var in PREVIEW_FIXED_VARS {
            self.form.set_visible_var(var, true);
        }
        for index in 0..QUICK_PREVIEW_LABEL_SLOTS {
            let var = format!("$QP_L{index:02}");
            if let Some(label) = layout.labels.get(index) {
                self.set_rect_var(&var, Rect::new(label.x, label.y, label.w, label.h));
                if let Some(hwnd) = self.form.hwnd_by_var(&var) {
                    let font = preview_font(label.weight);
                    unsafe {
                        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
                    }
                }
                self.form.set_text(&var, &label.text);
                self.form
                    .set_fg_color_var(&var, Some(label.fg.unwrap_or(0)));
                if label.bg >= 0 {
                    self.form.set_bk_color_var(&var, Some(label.bg as u32));
                }
                self.form.set_visible_var(&var, true);
            } else {
                self.form.set_visible_var(&var, false);
            }
        }
        self.quick_preview = Some(QuickPreviewPanel {
            id,
            layout,
            icon_path,
            icon_loaded,
        });
    }

    fn update_count_color(&self) {
        self.form.set_bk_color_var(
            "$QLCOUNT",
            Some(if self.hide_unsupported {
                YELLOW as u32
            } else {
                BACKCOLOR as u32
            }),
        );
    }

    fn filter_for_category(index: usize) -> &'static str {
        match index {
            0 => "#_pProducts",
            1 => "#_tFarms",
            2 => "#_tFactories",
            3 => "#_iItems",
            4 => "#_sShips",
            _ => "#_tPublic",
        }
    }

    fn expand_filter(&mut self, filter: &str) {
        self.filter = filter.to_owned();
        let mut folders: Vec<String> = Vec::new();
        for part in filter.split(';') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if let Some(prefix) = part.strip_prefix('#') {
                if let Some(editor_files) = &self.editor_files {
                    let mut dirs: Vec<String> = fs::read_dir(editor_files)
                        .map(|entries| {
                            entries
                                .flatten()
                                .filter(|entry| entry.path().is_dir())
                                .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
                                .filter(|name| {
                                    starts_with_ci(name, prefix)
                                        && !name.to_ascii_lowercase().ends_with("all")
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    dirs.sort();
                    folders.extend(dirs);
                }
            } else if let Some(prefix) = part.strip_prefix('*') {
                // 47003-47013: the lines of `<name>\\xml.list`, or every
                // folder starting with the name.
                if let Some(editor_files) = &self.editor_files {
                    let list = editor_files.join(prefix).join("xml.list");
                    if let Ok(text) = fs::read_to_string(list) {
                        folders.extend(
                            text.lines()
                                .map(str::trim)
                                .filter(|line| !line.is_empty())
                                .map(str::to_owned),
                        );
                    } else {
                        let mut dirs: Vec<String> = fs::read_dir(editor_files)
                            .into_iter()
                            .flatten()
                            .flatten()
                            .filter(|entry| entry.path().is_dir())
                            .filter_map(|entry| entry.file_name().into_string().ok())
                            .filter(|name| starts_with_ci(name, prefix))
                            .collect();
                        dirs.sort();
                        folders.extend(dirs);
                    }
                }
            } else {
                folders.push(part.to_owned());
            }
        }
        // QREFRESHLIST 47022-47030: folders containing "MODs" move to the end
        // of the tag-button column (live dumps r74/r91 show `MODs (...)` last).
        let mut ordered: Vec<String> = Vec::new();
        let mut mods: Vec<String> = Vec::new();
        for folder in folders {
            if contains_ci(&folder, "MODs") {
                mods.push(folder);
            } else {
                ordered.push(folder);
            }
        }
        ordered.extend(mods);
        self.folder_labels = ordered
            .iter()
            .map(|folder| folder_label(folder, self.lang))
            .collect();
        self.folders = ordered;
        // `$INDEX` outside the folder range means "all folders" (INDEX = 0).
        if self.tag < 0 || self.tag as usize > self.folders.len() {
            self.tag = 0;
        }
    }

    /// `MODGETTEMPLATE($ID)` (66930-66939): declared template from the
    /// loaded catalog record or, without a catalog, from the
    /// `EditorFiles/_tAll/<ID> *.xml` wrapper (`//Asset/Template`).
    fn template_for(&mut self, guid: &str, loaded: Option<&LoadedCatalog>) -> Option<String> {
        if let Some(loaded) = loaded
            && let Some(&index) = self.catalog_guid_index.get(guid)
        {
            let asset = &loaded.catalog.assets[index];
            let template = if !asset.template.is_empty() {
                &asset.template
            } else {
                &asset.effective_template
            };
            if !template.is_empty() {
                return Some(template.clone());
            }
        }
        self.t_all_template(guid)
    }

    fn t_all_template(&mut self, guid: &str) -> Option<String> {
        if let Some(cached) = self.template_cache.get(guid) {
            return cached.clone();
        }
        if self.t_all_index.is_none() {
            let mut index: HashMap<String, PathBuf> = HashMap::new();
            if let Some(editor_files) = &self.editor_files {
                if let Ok(entries) = fs::read_dir(editor_files.join("_tAll")) {
                    let mut paths: Vec<PathBuf> = entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| {
                            path.extension()
                                .and_then(|ext| ext.to_str())
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
                        })
                        .collect();
                    paths.sort();
                    for path in paths {
                        if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                            let key = name.split([' ', '[']).next().unwrap_or("").trim();
                            if !key.is_empty() {
                                index.entry(key.to_owned()).or_insert(path);
                            }
                        }
                    }
                }
            }
            self.t_all_index = Some(index);
        }
        let template = self
            .t_all_index
            .as_ref()
            .and_then(|index| index.get(guid))
            .and_then(|path| {
                fs::read_to_string(path)
                    .ok()
                    .and_then(|xml| xml_tag_text(&xml, "Template"))
            });
        self.template_cache
            .insert(guid.to_owned(), template.clone());
        template
    }

    fn item_from_guid(
        &mut self,
        guid: &str,
        fallback_name: &str,
        loaded: Option<&LoadedCatalog>,
        texts: &GameTexts,
    ) -> QuickLoadItem {
        let mut name = if texts.contains(guid) {
            texts.text_for_id(guid)
        } else {
            fallback_name.to_owned()
        };
        let is_mod = autoit_int(guid) >= MOD_GUID_BASE || self.has_mod_file(guid);
        if is_mod && !name.contains(" (MOD)") {
            name.push_str(" (MOD)");
        }
        // `MODCHECKCOMPATIBILITY($guid, 0) = 1` unless listed in
        // `res/unsupported.guid`.
        let supported = self.compatibility.is_compatible(guid);
        let mut region = String::new();
        if let Some(loaded) = loaded
            && let Some(&index) = self.catalog_guid_index.get(guid)
        {
            region = self.region_for(loaded, index, texts);
        }
        // `GETRARITY_INTERNAL($guid, ...)` (47274-47289): cached item rarity
        // when `$ODICTRARITYGUID` has the GUID, otherwise
        // `GT(MODGETTEMPLATE($guid))` (e.g. "Product"/"Produkt").
        let rarity = match self
            .rarity_cache
            .get(guid)
            .filter(|value| !value.trim().is_empty())
        {
            Some(rarity) => translate(self.lang, rarity.trim()),
            None => self
                .template_for(guid, loaded)
                .map(|template| translate(self.lang, &template))
                .unwrap_or_default(),
        };
        QuickLoadItem {
            name,
            guid: guid.to_owned(),
            region,
            rarity,
            is_mod,
            supported,
        }
    }

    /// `FILENAMEMODWILD($ID, 1)` ends in `_MOD].xml` (47130).
    fn has_mod_file(&mut self, guid: &str) -> bool {
        let editor_files = self.editor_files.clone();
        self.mod_files
            .get_or_insert_with(|| {
                editor_files
                    .and_then(|dir| fs::read_dir(dir.join("_tAll")).ok())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .filter(|name| name.to_ascii_lowercase().ends_with("_mod].xml"))
                    .filter_map(|name| name.split(' ').next().map(str::to_owned))
                    .collect()
            })
            .contains(guid)
    }

    fn region_for(&self, loaded: &LoadedCatalog, index: usize, texts: &GameTexts) -> String {
        let _ = texts;
        let asset = &loaded.catalog.assets[index];
        let Some(node) = loaded.index.node_for_record(index, asset) else {
            return String::new();
        };
        let document = &loaded.document;
        let template = if asset.template.is_empty() {
            &asset.effective_template
        } else {
            &asset.template
        };
        // 47352-47361: items show where they can be used, untranslated.
        if EDITOR_TEMPLATES[3].contains(&template.as_str()) {
            return document
                .find_path(node, &["Values", "Item", "Allocation"])
                .and_then(|node| document.text_content(node))
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
                .or_else(|| default_allocation(template).map(str::to_owned))
                .unwrap_or_default();
        }
        let raw = document
            .find_path(node, &["Values", "Product", "AssociatedRegion"])
            .and_then(|node| document.text_content(node))
            .or_else(|| {
                document
                    .find_path(node, &["Values", "Building", "AssociatedRegions"])
                    .and_then(|node| document.text_content(node))
            })
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        let raw = if raw.is_empty() && contains_ci(template, "_arc") {
            "Arctic".to_owned()
        } else {
            raw
        };
        // `_GETREGION_XML($id, 1)` translates each region token with
        // GUI_TRANSLATE and joins them with ", ".
        raw.split(';')
            .filter(|part| !part.is_empty())
            .map(|part| translate(self.lang, part))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Refresh the pick list for the current category/tag/search (QREFRESHLIST).
    pub fn refresh(&mut self, env: &QuickLoadEnv<'_>) {
        let mut active_folders: Vec<String> = Vec::new();
        if self.tag == 0 {
            active_folders.extend(self.folders.iter().cloned());
        } else if let Some(folder) = self.folders.get((self.tag - 1) as usize) {
            active_folders.push(folder.clone());
        }
        // QREFRESHLIST 47125-47127: `_i` folders hide the Region column (the
        // width stays 0 for the rest of this dialog, as in the source).
        if active_folders.iter().any(|folder| {
            folder
                .rsplit('\\')
                .next()
                .unwrap_or(folder)
                .starts_with("_i")
        }) {
            self.form.listview_set_column_width("$QPICKLIST1", 2, 0);
        }
        // UPDATELVICONS 43105-43107: attach the shared 32x32 icon image list.
        self.form
            .listview_enable_icons("$QPICKLIST1", ROW_ICON_SIZE);

        let mut seen: HashSet<String> = HashSet::new();
        let mut items: Vec<QuickLoadItem> = Vec::new();
        if let Some(editor_files) = self.editor_files.clone() {
            for folder in &active_folders {
                let dir = editor_files.join(folder);
                let list_file = dir.join("xml.list");
                let mut lines: Vec<String> = Vec::new();
                if let Ok(contents) = fs::read_to_string(&list_file) {
                    lines.extend(contents.lines().map(str::to_owned));
                } else if let Ok(entries) = fs::read_dir(&dir) {
                    for entry in entries.flatten() {
                        if let Some(name) = entry.file_name().to_str() {
                            if name.ends_with(".xml") {
                                lines.push(name.to_owned());
                            }
                        }
                    }
                }
                for line in lines {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let Some((guid, fallback)) = parse_list_file_name(line) else {
                        continue;
                    };
                    if !seen.insert(guid.clone()) {
                        continue;
                    }
                    let mut item = self.item_from_guid(&guid, &fallback, env.loaded, env.texts);
                    // 47131-47134: MODs folders show only mods, the other
                    // folders only originals; "All" shows both.
                    let all = self.tag == 0;
                    let mods_folder = !all && folder.to_ascii_lowercase().ends_with("mods");
                    let original = autoit_int(&guid) < MOD_GUID_BASE;
                    if !(all || item.is_mod && mods_folder || original && !mods_folder) {
                        continue;
                    }
                    if original && !mods_folder {
                        item.name = item.name.replace(" (MOD)", "");
                        item.is_mod = false;
                    }
                    items.push(item);
                }
            }
        }
        // Search evaluation (46751-46795): only for searches longer than one
        // character (`StringLen($STEXT) > 1`).
        let global_query = self.global_search && self.search.chars().count() > 1;
        let local_query = !self.global_search && self.search.chars().count() > 1;
        if global_query {
            // Global Search (46757-46775):
            //   $ODICTRESULT = FINDASSET($STEXT, $ODICTVALIDASSETS)
            //   write `$APPSOURCE & "_gFilterObjects\xml.list"` with
            //     `GUID [TEXTFORID(GUID)].xml` for every hit passing
            //     `EDITORFROMTEMPLATE(MODGETTEMPLATE(E)) Or ($G_GLOBAL_SEARCH = 1
            //      And TEXTFORID(E) <> E)`
            //   QREFRESHLIST($QPICKLIST1, "#_gFilter", 0, "", 1, $STEXT, 1)
            // In the port the list is written to the writable sandbox
            // `<work_root>/EditorFiles/_gFilterObjects/xml.list` (never the
            // shipped tree) and read back with the `$SEARCHFILTER` name/GUID
            // match, replacing the category rows.
            items.clear();
            self.global_filter_error = None;
            self.last_global_filter_file = None;
            let candidate_guids: Vec<String> = if self.editor_files.is_some() {
                // `$ODICTVALIDASSETS` (INITVALIDASSETS 44265-44282).
                self.valid_asset_guids_cached()
            } else if let Some(loaded) = env.loaded {
                // Without an EditorFiles root (embedders/tests): approximate
                // the valid-asset dictionary with the loaded catalog.
                loaded
                    .catalog
                    .assets
                    .iter()
                    .map(|asset| asset.guid.clone())
                    .collect()
            } else {
                Vec::new()
            };
            let mut lines: Vec<String> = Vec::new();
            let mut seen_match: HashSet<String> = HashSet::new();
            for guid in candidate_guids {
                // FINDASSET (70699-70708): StringInStr(GUID, $STEXT) or
                // StringInStr(TEXTFORID(GUID), $STEXT).
                let display = env.texts.text_for_id(&guid);
                if !contains_ci(&guid, &self.search) && !contains_ci(&display, &self.search) {
                    continue;
                }
                // MODGETTEMPLATE + EDITORFROMTEMPLATE filter, or translated
                // non-editor assets in `$G_GLOBAL_SEARCH = 1` mode.
                let template = self.template_for(&guid, env.loaded);
                let editor = template.as_deref().and_then(editor_from_template).is_some();
                let has_text = display != guid;
                if !editor && !(self.global_asset_search && has_text) {
                    continue;
                }
                if seen_match.insert(guid.clone()) {
                    lines.push(format!("{guid} [{display}].xml"));
                }
            }
            let path = quickload_filter_list_path(env.resources);
            match write_filter_list_file(&path, &lines) {
                Ok(()) => {
                    self.last_global_filter_file = Some(path.clone());
                    // QREFRESHLIST("#_gFilter", ..., $SEARCHFILTER = $STEXT):
                    // reads the written `_gFilterObjects/xml.list` and keeps
                    // rows whose translated name or GUID contains the search.
                    match fs::read_to_string(&path) {
                        Ok(contents) => {
                            for line in contents.lines() {
                                let line = line.trim();
                                if line.is_empty() {
                                    continue;
                                }
                                let Some((guid, fallback)) = parse_list_file_name(line) else {
                                    continue;
                                };
                                let item =
                                    self.item_from_guid(&guid, &fallback, env.loaded, env.texts);
                                if !contains_ci(&item.name, &self.search)
                                    && !contains_ci(&item.guid, &self.search)
                                {
                                    continue;
                                }
                                items.push(item);
                            }
                        }
                        Err(error) => {
                            self.global_filter_error =
                                Some(format!("cannot read {}: {error}", path.display()));
                        }
                    }
                }
                Err(error) => self.global_filter_error = Some(error),
            }
        } else if local_query {
            // Local Search (46777-46789): the ListView is reloaded with the
            // active category rows and every row whose column 0 (display name)
            // lacks `$STEXT` (case-insensitive StringInStr) is deleted. The
            // port applies the same name-only match while building the rows.
            items.retain(|item| contains_ci(&item.name, &self.search));
        }
        if self.hide_unsupported {
            items.retain(|item| item.supported);
        }
        items.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.guid.cmp(&b.guid))
        });
        // De-duplicate (global search may repeat cache entries).
        let mut unique = Vec::new();
        let mut seen_guid = HashSet::new();
        for item in items {
            if seen_guid.insert(item.guid.clone()) {
                unique.push(item);
            }
        }
        self.items = unique;

        self.form.listview_clear("$QPICKLIST1");
        for row in 0..self.items.len() {
            let (name, guid, region, rarity, colour) = {
                let item = &self.items[row];
                (
                    item.name.clone(),
                    item.guid.clone(),
                    item.region.clone(),
                    item.rarity.clone(),
                    row_background_colour(item),
                )
            };
            self.form
                .listview_add_row("$QPICKLIST1", &[name, guid.clone(), region, rarity]);
            if let Some(colour) = colour {
                self.form.listview_set_row_color("$QPICKLIST1", row, colour);
            }
            self.paint_row_icon(row, &guid, env.resources);
        }
        self.form.set_text(
            "$QLCOUNT",
            &format!("{} {}", self.items.len(), translate(self.lang, "Objects")),
        );
        // Global Search selects row 0 (`_GUICTRLLISTVIEW_SETITEMSELECTED(..., 0)`,
        // 46769-46771); other refreshes preserve the selected GUID when present.
        let select = if global_query {
            0
        } else {
            self.items
                .iter()
                .position(|item| Some(&item.guid) == self.selected_guid.as_ref())
                .unwrap_or(0)
        };
        if !self.items.is_empty() {
            self.form.listview_select("$QPICKLIST1", select);
            self.selected_guid = Some(self.items[select].guid.clone());
        } else {
            self.selected_guid = None;
        }
        self.update_selicon(env);
        self.update_mod_buttons(env.resources);
        self.update_tag_buttons();
        if self
            .model_viewer
            .as_ref()
            .is_some_and(|viewer| viewer.is_closed())
        {
            self.model_viewer = None;
        }
        self.update_model_button(env.resources, self.model_viewer_active());
        self.sync_quick_preview(env);
    }

    /// `$ODICTVALIDASSETS` cache (`INITVALIDASSETS` 44265-44282): normalized
    /// GUIDs from the dialog's `EditorFiles/*/xml.list` caches plus
    /// `_tAll/*_MOD].xml` wrapper names, in discovery order.
    fn valid_asset_guids_cached(&mut self) -> Vec<String> {
        if self.valid_assets.is_none() {
            let list = self
                .editor_files
                .as_deref()
                .map(valid_asset_guids_from_editor_files)
                .unwrap_or_default();
            self.valid_assets = Some(list);
        }
        self.valid_assets.clone().unwrap_or_default()
    }

    /// Set `$G_GLOBAL_SEARCH` (38319/39581, default `false`): when enabled,
    /// Global Search also keeps non-editor assets whose `TEXTFORID(GUID)`
    /// differs from the GUID (46476/46763; `GETMODEL` 72577-72579). Re-runs an
    /// active Global Search immediately.
    pub fn set_global_asset_search(&mut self, env: &QuickLoadEnv<'_>, enabled: bool) {
        self.global_asset_search = enabled;
        if self.global_search && self.search.chars().count() > 1 {
            self.refresh(env);
        }
    }

    /// Builder form of [`Self::set_global_asset_search`].
    pub fn with_global_asset_search(mut self, env: &QuickLoadEnv<'_>, enabled: bool) -> Self {
        self.set_global_asset_search(env, enabled);
        self
    }

    /// Last sandbox `_gFilterObjects/xml.list` written by Global Search
    /// (`<quickload_filter_list_path>`), when the last write succeeded.
    pub fn last_global_filter_file(&self) -> Option<&Path> {
        self.last_global_filter_file.as_deref()
    }

    /// Last Global Search result-list write/read error (recorded silently,
    /// like AutoIt's unchecked FileOpen/FileWriteLine).
    pub fn global_filter_error(&self) -> Option<&str> {
        self.global_filter_error.as_deref()
    }

    /// Blended icon dictionary (`$ODICTICONS`) loaded for this dialog.
    pub fn icon_library(&self) -> &IconLibrary {
        &self.icon_library
    }

    /// GUID whose icon is currently blended into `$SELICON` (`None` while the
    /// `back_button48.bmp` fallback is shown, e.g. `$SHOWICON = 0` or no icon).
    pub fn selicon_icon_guid(&self) -> Option<&str> {
        self.selicon_icon_guid.as_deref()
    }

    /// Row background colour as painted on `$QPICKLIST1` (`UPDATELVICONS`
    /// 43122-43137), or `None` for the default `$C_BACKCOLOR`.
    pub fn row_background(&self, row: usize) -> Option<u32> {
        self.items.get(row).and_then(row_background_colour)
    }

    /// Blend `front_path` over `base_file` at `size`×`size`
    /// (`_GDIBLENDIMAGESGETBITMAP` 43666-43681 used by `ADDTOIMAGELIST` /
    /// `GUICTRLPUREPNG`). Falls back to `icon_ui::decode_image` +
    /// `blend_icon_rgba`, and to a transparent base when `base_file` is
    /// missing, so a mapped icon still displays without `res/icon_empty.bmp`.
    fn blend_over(
        &self,
        resources: &Resources,
        base_file: &str,
        front_path: &Path,
        size: u32,
    ) -> Option<RgbaImage> {
        if let Some(base_path) = resources.res_file(base_file)
            && base_path.is_file()
            && let Ok(bytes) = blend_icon_over_base_files(&base_path, front_path, size, size)
            && let Some(image) = RgbaImage::from_raw(size, size, bytes)
        {
            return Some(image);
        }
        let front = crate::icon_ui::decode_image(front_path).ok()?;
        let base = resources
            .res_file(base_file)
            .and_then(|path| crate::icon_ui::decode_image(&path).ok())
            .unwrap_or_else(|| RgbaImage::from_pixel(size, size, Rgba([0, 0, 0, 0])));
        let bytes = blend_icon_rgba(
            base.as_raw(),
            base.width(),
            base.height(),
            front.as_raw(),
            front.width(),
            front.height(),
            size,
            size,
        )?;
        RgbaImage::from_raw(size, size, bytes)
    }

    /// `ADDTOIMAGELIST` (43185-43200) + `UPDATELVICONS` (43121): blend the
    /// GUID's `$ODICTICONS` icon over `res/icon_empty.bmp` at 32×32, add it to
    /// `$QPICKLIST1`'s image list once per icon file (`CREATEIMAGELIST`
    /// deduplicates identical icon paths) and assign the row image. GUIDs
    /// without a mapped icon keep `iImage = -1` (blank), like the source.
    fn paint_row_icon(&mut self, row: usize, guid: &str, resources: &Resources) {
        let Some(icon_path) = self
            .icon_library
            .icon_path(guid)
            .filter(|path| path.is_file())
            .map(Path::to_path_buf)
        else {
            return;
        };
        let key = icon_path.to_string_lossy().to_ascii_lowercase();
        let index = if let Some(cached) = self.row_icon_indices.get(&key) {
            *cached
        } else {
            let index = self
                .blend_over(resources, "icon_empty.bmp", &icon_path, ROW_ICON_SIZE)
                .and_then(|image| self.form.listview_add_item_icon_rgba("$QPICKLIST1", &image));
            self.row_icon_indices.insert(key, index);
            index
        };
        if let Some(index) = index {
            self.form
                .listview_set_item_icon_index("$QPICKLIST1", row, index);
        }
    }

    /// `$SELICON` update (46724-46736): with `$SHOWICON = 1` and an icon
    /// mapped through `ICONFORID`/`GUICTRLPUREPNG`, blend the icon over
    /// `res/back_factory.bmp` at 128×128 and register the tooltip
    /// `Name: <TEXTFORID>\nGUID: <ID>\n`; otherwise blend/set the
    /// `back_button48.bmp` fallback.
    fn update_selicon(&mut self, env: &QuickLoadEnv<'_>) {
        let selected = self.selected_item_cloned();
        let selected_icon = if self.show_icons {
            selected.as_ref().and_then(|item| {
                let path = self.icon_library.icon_path(&item.guid)?;
                path.is_file()
                    .then(|| (item.guid.clone(), path.to_path_buf(), item.name.clone()))
            })
        } else {
            None
        };
        let blended = if let Some((_, path, _)) = &selected_icon {
            self.blend_over(env.resources, "back_factory.bmp", path, SELICON_SIZE)
        } else if let Some(fallback) = env.resources.res_file("back_button48.bmp") {
            self.blend_over(env.resources, "back_factory.bmp", &fallback, SELICON_SIZE)
        } else {
            None
        };
        let displayed = blended.is_some_and(|image| self.form.set_image_rgba("$SELICON", &image));
        if !displayed {
            self.form
                .set_image("$SELICON", env.resources, "back_button48.bmp");
        }
        self.selicon_icon_guid = if displayed {
            selected_icon.as_ref().map(|(guid, _, _)| guid.clone())
        } else {
            None
        };
        if let Some((guid, _, name)) = &selected_icon {
            let display = name.strip_suffix(" (MOD)").unwrap_or(name);
            self.form
                .update_tip("$SELICON", &format!("Name: {display}\nGUID: {guid}\n"));
        }
    }

    /// Delete-button bitmap file names chosen for the current selection
    /// (46738-46743): active `bt_delete`/`bt_kill` when the selected name
    /// contains `" (MOD)"`, dimmed `_d` variants otherwise.
    pub fn mod_button_images(&self) -> (&'static str, &'static str) {
        let is_mod = self
            .selected_item_cloned()
            .is_some_and(|item| item.is_mod || item.name.contains(" (MOD)"));
        if is_mod {
            ("bt_delete.bmp", "bt_kill.bmp")
        } else {
            ("bt_delete_d.bmp", "bt_kill_d.bmp")
        }
    }

    /// Apply [`Self::mod_button_images`] to the two delete buttons.
    fn update_mod_buttons(&mut self, resources: &Resources) {
        let (delete, kill) = self.mod_button_images();
        self.form
            .set_image("$Q_BT_DELETE_SELECTED", resources, delete);
        self.form
            .set_image("$Q_BT_DELETE_SELECTED_WITH_MOD", resources, kill);
    }

    fn update_tag_buttons(&mut self) {
        for index in 1..12usize {
            let var = format!("$QL_BTN[{index}]");
            let visible = index <= self.folders.len();
            self.form.set_visible_var(&var, visible);
            if index <= self.folders.len() {
                let label = self
                    .folder_labels
                    .get(index - 1)
                    .cloned()
                    .unwrap_or_default();
                self.form.set_text(&var, &label);
                // QREFRESHLIST 47062/47066: tag tooltip = translated folder
                // type prefix (`$BTIP`), e.g. "Products", "Items", "List".
                let tip = folder_tooltip(&self.folders[index - 1], self.lang);
                self.form.update_tip(&var, &tip);
                let selected = self.tag == index as i32;
                let color = if selected {
                    TAG_SELECTED as u32
                } else if self.folders[index - 1].contains("MODs") {
                    TAG_MODS as u32
                } else {
                    TAG_FOLDER as u32
                };
                self.form.set_bk_color_var(&var, Some(color));
            }
        }
        self.form.set_bk_color_var(
            "$QL_BTN[0]",
            Some(if self.tag == 0 {
                TAG_SELECTED as u32
            } else {
                BACKCOLOR as u32
            }),
        );
        for index in 0..6 {
            let var = format!("$QLCATBTNS[{index}]");
            let color = if index == self.category {
                GREEN
            } else {
                BACKCOLOR
            };
            self.form.set_bk_color_var(&var, Some(color as u32));
        }
    }

    fn update_search_ui(&mut self) {
        let label = if self.global_search {
            translate(self.lang, "Global Search")
        } else {
            translate(self.lang, "Local Search")
        };
        self.form.set_text("$BTSEARCHMODE", &label);
        self.form.set_bk_color_var(
            "$ISEARCH",
            Some(if self.global_search {
                BACKCOLOR as u32
            } else {
                GREEN as u32
            }),
        );
    }

    fn accept(&mut self) {
        let mut rows = self.form.listview_selected_rows("$QPICKLIST1");
        if self.multi == 0 {
            rows.truncate(1);
        }
        let chosen: Vec<&QuickLoadItem> =
            rows.iter().filter_map(|&row| self.items.get(row)).collect();
        let Some(last) = chosen.last() else {
            return;
        };
        // 46912-46957
        let text = chosen
            .iter()
            .map(|item| match (self.mode, self.multi) {
                (0, 3) => item.name.clone(),
                (0, _) => item.guid.clone(),
                _ => format!("{}->{}", item.name, item.guid),
            })
            .collect::<Vec<_>>()
            .join(";");
        // 46923/46933: not remembered for multi-select returning GUIDs.
        if self.mode != 0 || self.multi == 0 {
            let name = last.name.clone();
            update_quickload_memory(|memory| memory.last_name = name);
        }
        self.selected_guid = Some(chosen[0].guid.clone());
        self.result = Some(QuickLoadResult { text });
        self.accepted = true;
        self.done = true;
        self.close_quick_preview();
        self.close_model_viewer();
    }

    /// Allow several rows (`$MULTI`; `LVS_SINGLESEL` is left out, 46540).
    pub fn set_multi(&mut self, multi: i32) {
        self.multi = multi;
        self.form
            .listview_allow_multi_select("$QPICKLIST1", multi != 0);
    }

    /// Run the delayed search (46751: `DIFFTIMER() > 1000`).
    pub fn tick(&mut self, env: &QuickLoadEnv<'_>) {
        if self
            .search_timer
            .is_some_and(|started| started.elapsed().as_millis() > 1000)
        {
            self.run_search(env);
        }
    }

    fn run_search(&mut self, env: &QuickLoadEnv<'_>) {
        self.search_timer = None;
        let text = self.form.text("$ISEARCH");
        // One character does not search (46755).
        if text.chars().count() == 1 || text == self.search {
            return;
        }
        self.search = text;
        self.refresh(env);
    }

    /// `$Q_TOGGLE_MODEL` bitmap state (`MODELVIEWER` active flag).
    pub fn model_viewer_active(&self) -> bool {
        self.model_viewer
            .as_ref()
            .is_some_and(|viewer| !viewer.is_closed())
    }

    /// Bitmap file currently shown by `$Q_TOGGLE_MODEL`
    /// ([`crate::model_viewer::model_viewer_button_image`]).
    pub fn toggle_model_button_image(&self) -> &'static str {
        model_viewer_button_image(self.model_viewer_active())
    }

    fn update_model_button(&self, resources: &Resources, active: bool) {
        self.form.set_image(
            "$Q_TOGGLE_MODEL",
            resources,
            model_viewer_button_image(active),
        );
    }

    fn close_model_viewer(&mut self) {
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
        }
    }

    /// `TOGGLEMODELVIEWER` (76607-76609) / `MODELVIEWER($ID, 1)`
    /// (76610-76643): close the active in-process viewer or open one for the
    /// selected pick-list item.
    fn toggle_model_viewer(&mut self, env: &QuickLoadEnv<'_>) {
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
            self.update_model_button(env.resources, false);
            return;
        }
        let Some(guid) = self
            .selected_guid
            .clone()
            .filter(|guid| !guid.trim().is_empty())
        else {
            self.update_model_button(env.resources, false);
            return;
        };
        let item = self.items.iter().find(|item| item.guid == guid).cloned();
        let mut options =
            ModelViewerOptions::for_model_guid(self.lang, guid).with_parent(self.form.hwnd);
        if let Some(item) = item {
            options = options.with_model_name(item.name);
            if !item.region.trim().is_empty() {
                options = options.with_region(item.region);
            }
        }
        match open_model_viewer(env.resources, &options) {
            Ok(Some(viewer)) => {
                let active = !viewer.is_closed();
                self.model_viewer = Some(viewer);
                self.update_model_button(env.resources, active);
            }
            Ok(None) => self.update_model_button(env.resources, false),
            Err(error) => {
                self.update_model_button(env.resources, false);
                let message = format!("Could not open model viewer: {error}");
                self.notify(&message, 0x30);
            }
        }
    }

    fn notify(&mut self, message: &str, flags: u32) {
        self.last_notice = Some(message.to_owned());
        self.notices.push(message.to_owned());
        if !self.suppress_dialogs {
            crate::native::message_box(self.form.hwnd, message, "ModTool", flags);
        }
    }

    fn confirm(&mut self, question: &str, env: &QuickLoadEnv<'_>) -> bool {
        self.last_question = Some(question.to_owned());
        if self.suppress_dialogs {
            return self.queued_confirm.take().unwrap_or(true);
        }
        crate::dialogs::yes_no(
            self.form.hwnd,
            self.lang,
            env.resources,
            &crate::dialogs::YesNoOptions {
                text: question,
                mode: 1,
                ..crate::dialogs::YesNoOptions::default()
            },
        )
        .is_yes()
    }

    fn selected_item_cloned(&self) -> Option<QuickLoadItem> {
        if let Some(index) = self.form.listview_selected("$QPICKLIST1")
            && let Some(item) = self.items.get(index)
        {
            return Some(item.clone());
        }
        self.selected_guid
            .as_ref()
            .and_then(|guid| self.items.iter().find(|item| &item.guid == guid))
            .cloned()
    }

    /// `$QLCATBTNS[i]` / F1-F6 (CHECKKEYBOARD 52147-52163): store the current
    /// category's tag in `$DEFCATELEMARR[$LASTCAT]`, switch `$FILEFILTER` to
    /// `QLGETFILEFILTER($T + 1)` and reload with the remembered tag for the new
    /// category (`QREFRESHLIST($QPICKLIST1, $FILEFILTER, $DEFCATELEMARR[$T])`,
    /// 46669-46685). Out-of-range remembered tags fall back to tag 0 (port
    /// clamp; the source then lists all folders without highlighting a tag).
    fn select_category(&mut self, index: usize, env: &QuickLoadEnv<'_>) {
        if index >= 6 {
            return;
        }
        let previous_category = self.category.min(5);
        let previous_tag = self.tag;
        let remembered = update_quickload_memory_with(|memory| {
            memory.category_tags[previous_category] = previous_tag;
            memory.category_tags[index]
        });
        self.category = index;
        self.selected_guid = None;
        self.tag = remembered;
        let filter = Self::filter_for_category(index);
        self.expand_filter(filter);
        self.refresh(env);
        self.form.set_focus_var("$ISEARCH");
    }

    /// `$BTSEARCH` (46898-46902): hide QuickLoad and run the native `FILTERXML`
    /// dialog (`FilterXmlResult::OpenAsset` closes QuickLoad with the chosen
    /// GUID; Cancel/Import close with no result).
    fn open_xml_search(&mut self, env: &QuickLoadEnv<'_>) -> bool {
        self.close_quick_preview();
        self.close_model_viewer();
        self.form.hide();
        let dir = quickload_work_root(env.resources).join("filterxml");
        let presets = dir.join("filter_all.txt");
        let backup = dir.join("filter_all.Backup");
        let result = {
            let options = FilterXmlOptions::new(&presets, &backup, env.loaded, env.texts);
            filter_xml(self.form.hwnd, self.lang, env.resources, &options)
        };
        match result {
            FilterXmlResult::OpenAsset(guid) => {
                let text = if self.mode != 0 {
                    let name = if env.texts.contains(guid.as_str()) {
                        env.texts.text_for_id(&guid)
                    } else if let Some(item) = self.items.iter().find(|item| item.guid == guid) {
                        item.name.clone()
                    } else {
                        guid.clone()
                    };
                    format!("{name}->{guid}")
                } else {
                    guid.clone()
                };
                self.selected_guid = Some(guid);
                self.result = Some(QuickLoadResult { text });
                self.accepted = true;
                self.done = true;
            }
            FilterXmlResult::ImportObject => {
                // AutoIt returns IMPORTOBJECT() (0 -> ""); the nested import
                // QuickLoad + LOADOBJECT side effect has no QuickLoad hook.
                self.result = None;
                self.accepted = false;
                self.done = true;
            }
            FilterXmlResult::Cancelled => {
                self.result = None;
                self.accepted = false;
                self.done = true;
            }
        }
        true
    }

    /// Ask for the new-list name through `GETUSERVALUE("New List Name",
    /// $QUICKLOADGUI, "", 0)` (46848). Under [`Self::suppress_dialogs`] the
    /// one-shot [`Self::queued_list_name`] seam replaces the modal prompt
    /// (`Some(Some(name))` accepted, `Some(None)` cancelled; a missing answer
    /// cancels so tests never block).
    fn ask_list_name(&mut self, env: &QuickLoadEnv<'_>) -> Option<String> {
        if self.suppress_dialogs {
            return self.queued_list_name.take().flatten();
        }
        let options = GetUserValueOptions {
            info: "New List Name",
            default: "",
            clean: false,
            width: 300,
            ..GetUserValueOptions::default()
        };
        get_user_value(self.form.hwnd, self.lang, env.resources, &options)
            .and_then(|result| result.single().map(str::to_owned))
    }

    /// `$Q_BT_CREATE_LIST` (46837-46851): gather the selected rows of
    /// `$QPICKLIST1` (`_GUICTRLLISTVIEW_GETSELECTEDINDICES($QPICKLIST1, 1)`),
    /// keep entries whose GUID satisfies `Int($GUID) > 0` as
    /// `GUID [NAME].xml`, prompt for a list name and write the list to
    /// `<work_root>/EditorFiles/_l<name>/xml.list` (CRLF lines in selection
    /// order). The shipped `ModTool_5.5/EditorFiles` tree is never modified.
    fn create_list(&mut self, env: &QuickLoadEnv<'_>) {
        let rows = self.form.listview_selected_rows("$QPICKLIST1");
        if rows.is_empty() {
            let message = translate(self.lang, "No items selected.");
            self.notify(&message, 0x40);
            return;
        }
        let mut lines: Vec<String> = Vec::new();
        for row in rows {
            let Some(item) = self.items.get(row) else {
                continue;
            };
            let guid = item.guid.trim();
            if autoit_int(guid) > 0 {
                lines.push(format!("{guid} [{}].xml", item.name));
            }
        }
        let Some(requested) = self.ask_list_name(env) else {
            return;
        };
        let name = match validate_list_name(&requested) {
            Ok(name) => name,
            Err(reason) => {
                let message =
                    format!("Could not create list: invalid list name {requested:?} ({reason})");
                self.notify(&message, 0x30);
                return;
            }
        };
        let dir = quickload_work_root(env.resources)
            .join("EditorFiles")
            .join(format!("_l{name}"));
        let list_file = dir.join("xml.list");
        let write_result = fs::create_dir_all(&dir).and_then(|()| {
            let mut contents = String::new();
            for line in &lines {
                contents.push_str(line);
                contents.push_str("\r\n");
            }
            fs::write(&list_file, contents)
        });
        match write_result {
            Ok(()) => {
                let message = translate(self.lang, "Success.");
                self.notify(&message, 0x40);
            }
            Err(error) => {
                let message = format!("Could not create list: {} ({error})", list_file.display());
                self.notify(&message, 0x30);
            }
        }
    }

    /// `$Q_BT_DELETE_SELECTED` / `$Q_BT_DELETE_SELECTED_WITH_MOD`
    /// (46852-46893): confirm with YESNO, delete the selected MOD's
    /// `*_MOD].xml` wrappers and (with `with_mod`) matching mod folders inside
    /// the writable sandbox. The shipped `ModTool_5.5` tree is never modified.
    fn delete_selected(&mut self, with_mod: bool, env: &QuickLoadEnv<'_>) {
        let Some(item) = self.selected_item_cloned() else {
            let message = translate(self.lang, "You cannot delete originals.");
            self.notify(&message, 0x40);
            return;
        };
        if !item.is_mod && !item.name.contains("(MOD)") {
            let message = translate(self.lang, "You cannot delete originals.");
            self.notify(&message, 0x40);
            return;
        }
        let question_key = if with_mod {
            "Really delete mod AND folders?"
        } else {
            "Really delete mod from library?"
        };
        let question = translate(self.lang, question_key);
        if !self.confirm(&question, env) {
            return;
        }
        let selected_index = self.form.listview_selected("$QPICKLIST1").unwrap_or(0);
        let guid = item.guid.trim().to_owned();
        let work_root = quickload_work_root(env.resources);
        let editor_root = work_root.join("EditorFiles");
        let new_mods_root = work_root.join("new_mods");
        let anno_mods_root = crate::paths::game_mods_dir(env.resources);
        let mut deleted_any = false;
        let mut warnings: Vec<String> = Vec::new();
        if guid.is_empty() || !guid.bytes().all(|byte| byte.is_ascii_digit()) {
            warnings.push(format!("Could not delete: invalid mod GUID {guid:?}"));
        } else {
            match mod_delete(
                &editor_root,
                if with_mod {
                    Some(anno_mods_root.as_path())
                } else {
                    None
                },
                &guid,
                with_mod,
            ) {
                Ok(report) => {
                    if !report.deleted_editor_files.is_empty() || report.anno_mod_folder.is_some() {
                        deleted_any = true;
                    }
                }
                Err(error) => warnings.push(format!("Could not delete mod: {error}")),
            }
            if with_mod {
                // AutoIt 46864/46883-46886: MODFIND($GGTARGET, $VAL) then
                // DirRemove(new_mods\<name>) and DirRemove(mods\<name>).
                for name in mod_find(&new_mods_root, &guid) {
                    if !is_safe_child_folder_name(&name) {
                        warnings.push(format!("Could not delete: unsafe folder name {name:?}"));
                        continue;
                    }
                    for root in [&new_mods_root, &anno_mods_root] {
                        let folder = root.join(&name);
                        let Ok(metadata) = fs::symlink_metadata(&folder) else {
                            continue;
                        };
                        if !metadata.is_dir() || is_reparse_or_symlink(&metadata) {
                            continue;
                        }
                        match fs::remove_dir_all(&folder) {
                            Ok(()) => deleted_any = true,
                            Err(error) => warnings
                                .push(format!("Could not delete: {} ({error})", folder.display())),
                        }
                    }
                }
            }
        }
        if deleted_any {
            self.refresh(env);
            let count = self.items.len();
            if count > 0 {
                let index = selected_index.min(count - 1);
                self.form.listview_select("$QPICKLIST1", index);
                self.selected_guid = Some(self.items[index].guid.clone());
            } else {
                self.selected_guid = None;
            }
            if with_mod {
                let message = translate(self.lang, "Success.");
                self.notify(&message, 0x40);
            }
        } else if warnings.is_empty() {
            let message = translate(self.lang, "No mods found.");
            self.notify(&message, 0x40);
        } else {
            let message = warnings.join("; ");
            self.notify(&message, 0x30);
        }
    }

    /// Process a UI event directed at the QuickLoad window. Returns `true` when
    /// the dialog has finished (accepted or cancelled).
    pub fn handle_event(&mut self, event: UiEvent, env: &QuickLoadEnv<'_>) -> bool {
        // The preview strip is embedded in the QuickLoad window; only the
        // model viewer is a separate owned window whose events are forwarded.
        // Forward events addressed to the in-process model viewer window.
        if let Some(viewer) = self.model_viewer.as_mut() {
            let viewer_hwnd = viewer.hwnd() as isize;
            if event.window() == viewer_hwnd {
                let closed = viewer.handle_event(event);
                if closed {
                    self.model_viewer = None;
                    self.update_model_button(env.resources, false);
                }
                return false;
            }
        }
        match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => {
                self.close_quick_preview();
                self.close_model_viewer();
                self.done = true;
                self.accepted = false;
                true
            }
            UiEvent::Key { vk, ctrl, .. } => {
                let _ = ctrl;
                const VK_RETURN: u32 = 0x0D;
                const VK_ESCAPE: u32 = 0x1B;
                const VK_F1: u32 = 0x70;
                const VK_F6: u32 = 0x75;
                const VK_F7: u32 = 0x76;
                // CHECKKEYBOARD (52147-52163): F1-F6 click $QLCATBTNS[0..5].
                if (VK_F1..=VK_F6).contains(&vk) {
                    self.select_category((vk - VK_F1) as usize, env);
                    return false;
                }
                // CHECKKEYBOARD (52165-52170): F7 calls TOGGLEMODELVIEWER().
                if vk == VK_F7 {
                    self.toggle_model_viewer(env);
                    return false;
                }
                if vk == VK_RETURN {
                    self.accept();
                    return self.done;
                }
                if vk == VK_ESCAPE {
                    if !self.search.is_empty() {
                        self.search.clear();
                        self.form.set_text("$ISEARCH", "");
                        self.refresh(env);
                    } else {
                        self.close_quick_preview();
                        self.close_model_viewer();
                        self.done = true;
                        self.accepted = false;
                    }
                    return self.done;
                }
                false
            }
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                if var == "$ISEARCH" {
                    if code == 0x0300 {
                        // EN_CHANGE
                        self.search_timer = Some(std::time::Instant::now());
                    }
                    return false;
                }
                if var.starts_with("$QLCATBTNS[") {
                    let index: usize = var
                        .trim_start_matches("$QLCATBTNS[")
                        .trim_end_matches(']')
                        .parse()
                        .unwrap_or(0);
                    self.select_category(index, env);
                    return false;
                }
                if var.starts_with("$QL_BTN[") {
                    let index: i32 = var
                        .trim_start_matches("$QL_BTN[")
                        .trim_end_matches(']')
                        .parse()
                        .unwrap_or(0);
                    // 46690-46700: remember `$ODICTLASTSELECT[$FILEFILTER] = T`;
                    // when the tag changed update `$G_PREFER_MODS` from the
                    // button caption ("MODs ...") and `$Q_TAG = T`.
                    let label_has_mods = index > 0
                        && self
                            .folder_labels
                            .get((index - 1) as usize)
                            .is_some_and(|label| label.contains("MODs"));
                    let filter = self.filter.clone();
                    update_quickload_memory(|memory| {
                        memory.last_select.insert(filter, index);
                        if memory.current_tag != index {
                            memory.prefer_mods = label_has_mods;
                        }
                        memory.current_tag = index;
                    });
                    self.tag = index;
                    self.selected_guid = None;
                    self.refresh(env);
                    self.form.set_focus_var("$ISEARCH");
                    return false;
                }
                match var {
                    "$OK" => {
                        self.accept();
                        return self.done;
                    }
                    "$CANCEL" => {
                        self.close_quick_preview();
                        self.close_model_viewer();
                        self.done = true;
                        self.accepted = false;
                        return true;
                    }
                    "$QLCOUNT" => {
                        self.hide_unsupported = !self.hide_unsupported;
                        let hide = self.hide_unsupported;
                        update_quickload_memory(|memory| memory.hide_unsupported = Some(hide));
                        self.update_count_color();
                        self.refresh(env);
                        self.form.set_focus_var("$ISEARCH");
                    }
                    "$BTSEARCHMODE" => {
                        self.global_search = !self.global_search;
                        let global = self.global_search;
                        update_quickload_memory(|memory| memory.global_search = global);
                        self.update_search_ui();
                        self.refresh(env);
                        self.form.set_focus_var("$ISEARCH");
                    }
                    "$BTCLEAR" => {
                        self.search.clear();
                        self.form.set_text("$ISEARCH", "");
                        self.refresh(env);
                        self.form.set_focus_var("$ISEARCH");
                    }
                    "$BTSEARCH" => {
                        return self.open_xml_search(env);
                    }
                    "$Q_TOGGLE_MODEL" => {
                        self.toggle_model_viewer(env);
                    }
                    "$Q_BT_DELETE_SELECTED" | "$Q_BT_DELETE_SELECTED_WITH_MOD" => {
                        let with_mod = var == "$Q_BT_DELETE_SELECTED_WITH_MOD";
                        self.delete_selected(with_mod, env);
                    }
                    "$Q_BT_CREATE_LIST" => {
                        self.create_list(env);
                    }
                    _ => {}
                }
                false
            }
            UiEvent::Notify { window, id, code } if window == self.form.hwnd as isize => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                if var == "$QPICKLIST1" {
                    if code == (-3i32) as u32 {
                        // NM_DBLCLK -> accept (IDDBLCLK = QLLISTCLICK).
                        self.accept();
                        return self.done;
                    }
                    if let Some(index) = self.form.listview_selected("$QPICKLIST1") {
                        let selected = self.items.get(index).map(|item| item.guid.clone());
                        if let Some(guid) = selected {
                            if self.selected_guid.as_deref() != Some(guid.as_str()) {
                                self.selected_guid = Some(guid);
                                // 46720-46745: icon preview + delete button
                                // states + optional quick preview follow the
                                // selected row.
                                self.update_selicon(env);
                                self.update_mod_buttons(env.resources);
                                self.sync_quick_preview(env);
                            }
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }
}

impl Drop for QuickLoad {
    fn drop(&mut self) {
        self.quick_preview = None;
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
        }
    }
}

/// Preselect the `initial` row after the first refresh: a GUID or a
/// case-insensitive display name (the port's `$G_LASTQUICK` equivalent).
fn preselect_initial(quickload: &mut QuickLoad, initial: &str, env: &QuickLoadEnv<'_>) {
    // 46633-46646: otherwise the row chosen last time.
    let last = quickload_memory().last_name;
    let initial = match initial.trim() {
        "" => last.as_str(),
        initial => initial,
    };
    if initial.is_empty() {
        return;
    }
    if let Some(index) = quickload
        .items
        .iter()
        .position(|item| item.guid == initial || item.name.eq_ignore_ascii_case(initial))
    {
        quickload.form.listview_select("$QPICKLIST1", index);
        quickload.selected_guid = Some(quickload.items[index].guid.clone());
        // Keep the selection-dependent UI in sync ($SELICON, mod buttons,
        // embedded quick preview) after overriding the initial selection.
        quickload.update_selicon(env);
        quickload.update_mod_buttons(env.resources);
        quickload.sync_quick_preview(env);
    }
}

/// Blocking modal `QUICKLOAD` picker for editors without an embedded async
/// dialog. Opens [`QuickLoad::open`], disables `parent` while open, pumps
/// native messages and feeds drained events to [`QuickLoad::handle_event`]
/// until the dialog finishes. Returns `Ok(Some(text))` for an accepted result
/// (`text` follows `mode`: GUID for mode 0, `name->guid` otherwise),
/// `Ok(None)` for cancel/close/`WM_QUIT`/destroyed form, or `Err` when the
/// dialog cannot be created. `initial` optionally preselects a GUID/name row
/// (`$G_LASTQUICK` equivalent).
#[allow(clippy::too_many_arguments)]
pub fn pick_quickload(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    editor_files: Option<&Path>,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    filter: &str,
    tag: i32,
    mode: i32,
    initial: &str,
) -> Result<Option<String>, String> {
    pick_quickload_internal(
        parent,
        lang,
        resources,
        editor_files,
        loaded,
        texts,
        &QuickRequest {
            mode,
            ..QuickRequest::new(filter, tag)
        },
        initial,
        preview_setting(resources),
        |_, _| false,
    )
}

/// Test/automation seam of [`pick_quickload`]: `hook` runs once after the
/// dialog opens, refreshes and applies `initial` (with `parent` already
/// disabled). Return `true` when the hook has driven the dialog to completion
/// (e.g. synthetic accept/cancel via [`QuickLoad::handle_event`]); return
/// `false` to continue with the normal modal message pump.
#[allow(clippy::too_many_arguments)]
pub fn pick_quickload_with<F>(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    editor_files: Option<&Path>,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    filter: &str,
    tag: i32,
    mode: i32,
    initial: &str,
    hook: F,
) -> Result<Option<String>, String>
where
    F: FnMut(&mut QuickLoad, &QuickLoadEnv<'_>) -> bool,
{
    pick_quickload_internal(
        parent,
        lang,
        resources,
        editor_files,
        loaded,
        texts,
        &QuickRequest {
            mode,
            ..QuickRequest::new(filter, tag)
        },
        initial,
        false,
        hook,
    )
}

/// [`pick_quickload_with`] with the preview strip.
#[allow(clippy::too_many_arguments)]
pub fn pick_quickload_preview_with<F>(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    editor_files: Option<&Path>,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    filter: &str,
    tag: i32,
    mode: i32,
    initial: &str,
    hook: F,
) -> Result<Option<String>, String>
where
    F: FnMut(&mut QuickLoad, &QuickLoadEnv<'_>) -> bool,
{
    pick_quickload_internal(
        parent,
        lang,
        resources,
        editor_files,
        loaded,
        texts,
        &QuickRequest {
            mode,
            ..QuickRequest::new(filter, tag)
        },
        initial,
        true,
        hook,
    )
}

/// The arguments of one `QUICKLOAD` call.
#[derive(Debug, Clone, Copy)]
pub struct QuickRequest<'a> {
    /// `$FILEFILTER`, e.g. `"#_pProducts"` or `"*"` for the editor's own list.
    pub filter: &'a str,
    /// `$TAG`: folder button chosen at the start (0 = all).  A negative number
    /// ignores the button remembered from the last time.
    pub tag: i32,
    /// `$MODE`: 0 returns GUIDs, 1 returns `name->guid`.
    pub mode: i32,
    /// `$MULTI`: 0 = one row, 1 = several, 3 = several, returning names.
    pub multi: i32,
    /// `$APPMODE` of the editor (1-6), used with `"*"`.
    pub appmode: i32,
    /// `$SHOWICON`
    pub show_icon: bool,
    /// `$G_GLOBAL_SEARCH`: the search also finds objects no editor can open.
    pub all_assets: bool,
    /// Also list objects marked as unsupported (73435).
    pub show_unsupported: bool,
    /// `EditorFiles` folder to read; `None` = `Resources::editor_files`.
    pub editor_files: Option<&'a Path>,
}

impl<'a> QuickRequest<'a> {
    pub fn new(filter: &'a str, tag: i32) -> Self {
        Self {
            filter,
            tag,
            mode: 0,
            multi: 0,
            appmode: 1,
            show_icon: true,
            all_assets: false,
            show_unsupported: false,
            editor_files: None,
        }
    }

    pub fn multi(mut self) -> Self {
        self.multi = 1;
        self
    }
}

/// `$G_ITEM_PREVIEW`: the preview strip is on unless the INI turns it off.
fn preview_setting(resources: &Resources) -> bool {
    modtool_features::settings::Settings::load(&crate::paths::home(resources))
        .map(|load| load.settings.item_preview)
        .unwrap_or(true)
}

/// `QUICKLOAD(...)`: show the window and return the chosen rows, empty when
/// cancelled.
pub fn quick_load(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    request: &QuickRequest<'_>,
) -> Vec<String> {
    let result = pick_quickload_internal(
        parent,
        lang,
        resources,
        request.editor_files.or(resources.editor_files.as_deref()),
        loaded,
        texts,
        request,
        "",
        preview_setting(resources),
        |_, _| false,
    );
    match result {
        Ok(text) => text
            .iter()
            .flat_map(|text| text.split(';'))
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect(),
        Err(error) => {
            crate::native::message_box(parent, &error, "ModTool", 0x10);
            Vec::new()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pick_quickload_internal<F>(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    editor_files: Option<&Path>,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    request: &QuickRequest<'_>,
    initial: &str,
    show_preview: bool,
    mut hook: F,
) -> Result<Option<String>, String>
where
    F: FnMut(&mut QuickLoad, &QuickLoadEnv<'_>) -> bool,
{
    // Build the final layout directly (780×640 without preview or the widened
    // 1140×640 dialog with the embedded strip, centred at owner +
    // (1600 - width) / 2) instead of resizing after creation.
    let mut quickload = QuickLoad::open_internal(
        parent,
        lang,
        request.filter,
        request.tag,
        request.mode,
        "",
        resources,
        editor_files,
        loaded,
        texts,
        request.appmode,
        request.show_icon,
        show_preview,
    )?;
    quickload.set_multi(request.multi);
    quickload.global_asset_search = request.all_assets;
    let env = QuickLoadEnv {
        resources,
        loaded,
        texts,
    };
    if request.show_unsupported && quickload.hide_unsupported {
        quickload.hide_unsupported = false;
        quickload.update_count_color();
        quickload.refresh(&env);
    }
    preselect_initial(&mut quickload, initial, &env);
    let dialog_hwnd = quickload.form.hwnd;
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) } != 0;
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    let mut quit = false;
    let mut parent_close = false;
    let handled = hook(&mut quickload, &env);
    if !handled {
        while !quickload.done && quickload.form.is_alive() {
            if !pump_messages(15) {
                quit = true;
                break;
            }
            quickload.tick(&env);
            for event in drain_events() {
                if has_parent
                    && matches!(event, UiEvent::Close { window } if window == parent as isize)
                {
                    parent_close = true;
                    quickload.handle_event(
                        UiEvent::Close {
                            window: dialog_hwnd as isize,
                        },
                        &env,
                    );
                    break;
                }
                quickload.handle_event(event, &env);
                if quickload.done {
                    break;
                }
            }
        }
    }
    let result = if quickload.accepted {
        quickload.result.as_ref().map(|result| result.text.clone())
    } else {
        None
    };
    drop(quickload);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    if quit {
        // `pump_messages` consumed WM_QUIT; re-post it for the app loop.
        unsafe {
            PostQuitMessage(0);
        }
        return Ok(None);
    }
    Ok(result)
}

/// Blocking `IMPORTOBJECT` picker: `QUICKLOAD("", "*", 2, 0, $PARENT)`
/// (49386-49392). Returns the chosen asset GUID; the caller runs its
/// Product-style `LOADOBJECT` (`load_search_result_guid`).
pub fn pick_import_object(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    editor_files: Option<&Path>,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
) -> Result<Option<String>, String> {
    pick_quickload(
        parent,
        lang,
        resources,
        editor_files,
        loaded,
        texts,
        "*",
        2,
        0,
        "",
    )
}

/// Test/automation seam of [`pick_import_object`] (see [`pick_quickload_with`]).
pub fn pick_import_object_with<F>(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    editor_files: Option<&Path>,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    hook: F,
) -> Result<Option<String>, String>
where
    F: FnMut(&mut QuickLoad, &QuickLoadEnv<'_>) -> bool,
{
    pick_quickload_with(
        parent,
        lang,
        resources,
        editor_files,
        loaded,
        texts,
        "*",
        2,
        0,
        "",
        hook,
    )
}

/// [`pick_import_object_with`] with the preview strip.
pub fn pick_import_object_preview_with<F>(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    editor_files: Option<&Path>,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    hook: F,
) -> Result<Option<String>, String>
where
    F: FnMut(&mut QuickLoad, &QuickLoadEnv<'_>) -> bool,
{
    pick_quickload_preview_with(
        parent,
        lang,
        resources,
        editor_files,
        loaded,
        texts,
        "*",
        2,
        0,
        "",
        hook,
    )
}

/// Deletion only removes direct sandbox children with portable single-component
/// folder names.
/// Validate a `$Q_BT_CREATE_LIST` name for use as `_l<name>` under the
/// sandbox `EditorFiles` folder. The original interpolated the raw
/// `GETUSERVALUE` result into `DirCreate($APPSOURCE & "_l" & $FNAME)`; the
/// port trims the name and rejects empty names, path separators/`..`,
/// Windows-reserved characters/devices, a trailing dot, control characters
/// and names longer than 200 characters. Non-ASCII names are kept.
fn validate_list_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("name is empty");
    }
    if name.chars().count() > 200 {
        return Err("name is longer than 200 characters");
    }
    if name.contains("..") {
        return Err("name contains \"..\"");
    }
    if name.contains(['/', '\\', '<', '>', ':', '"', '|', '?', '*']) {
        return Err("name contains reserved characters");
    }
    if name.chars().any(char::is_control) {
        return Err("name contains control characters");
    }
    if name.ends_with('.') {
        return Err("name ends with a dot");
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim()
        .to_ascii_uppercase();
    let reserved_device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    if reserved_device {
        return Err("name is a reserved Windows device name");
    }
    Ok(name.to_owned())
}

fn is_safe_child_folder_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return false;
    }
    !trimmed.contains(['/', '\\', ':']) && !trimmed.starts_with('.') && !trimmed.ends_with('.')
}

fn is_reparse_or_symlink(metadata: &fs::Metadata) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_match_quickload_source_control_table() {
        let specs = quickload_specs(true);
        assert_eq!(specs.len(), 42);
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        assert_eq!(by_var("$QPICKLIST1").rect, Rect::new(16, 80, 532, 516));
        assert_eq!(by_var("$QPICKLIST1").text_en, "Name|GUID|Region| ");
        assert_eq!(by_var("$QLSHADE").rect, Rect::new(16, 56, 532, 540));
        assert_eq!(by_var("$QLSHADE").image, "bk_col_def.bmp");
        assert!(!by_var("$QLSHADE").visible);
        assert_eq!(by_var("$QTOP").rect, Rect::new(16, 4, 672, 36));
        assert_eq!(by_var("$QLCATBTNS[0]").rect, Rect::new(16, 56, 85, 22));
        assert_eq!(by_var("$QLCATBTNS[1]").rect, Rect::new(105, 56, 85, 22));
        assert_eq!(by_var("$QLCATBTNS[5]").rect, Rect::new(462, 56, 85, 22));
        assert_eq!(by_var("$SELICON").rect, Rect::new(594, 56, 128, 128));
        for index in 0..12 {
            let var = format!("$QL_BTN[{index}]");
            assert_eq!(
                by_var(&var).rect,
                Rect::new(570, 190 + index as i32 * 28, 176, 25)
            );
            assert_eq!(
                by_var(&var).font,
                FontSpec::new(10.0, 200, "Bookman Old Style")
            );
        }
        assert_eq!(by_var("$QLCOUNT").rect, Rect::new(570, 564, 176, 24));
        assert_eq!(by_var("$QLCOUNT").font.weight, 200);
        assert_eq!(by_var("$OK").rect, Rect::new(570, 592, 84, 25));
        assert_eq!(by_var("$OK").font.weight, 200);
        assert_eq!(by_var("$OK").bg, GREEN);
        assert_eq!(by_var("$CANCEL").rect, Rect::new(662, 592, 84, 25));
        assert_eq!(by_var("$CANCEL").font.weight, 200);
        assert_eq!(by_var("$CANCEL").bg, RED);
        assert_eq!(
            by_var("$Q_BT_DELETE_SELECTED").rect,
            Rect::new(550, 56, 24, 24)
        );
        assert_eq!(
            by_var("$Q_BT_DELETE_SELECTED_WITH_MOD").rect,
            Rect::new(550, 88, 24, 24)
        );
        assert_eq!(
            by_var("$Q_BT_CREATE_LIST").rect,
            Rect::new(550, 152, 24, 24)
        );
        assert!(!by_var("$Q_BT_CREATE_LIST").visible);
        assert_eq!(by_var("$Q_BT_CREATE_LIST").image, "bt_save.bmp");
        assert_eq!(by_var("$BTSEARCH").rect, Rect::new(16, 596, 16, 32));
        assert_eq!(by_var("$BTSEARCH").image, "bt_arr_left.png");
        assert_eq!(by_var("$BTSEARCHMODE").rect, Rect::new(16, 600, 128, 24));
        assert_eq!(by_var("$ISEARCH").rect, Rect::new(146, 600, 344, 24));
        assert_eq!(by_var("$BTCLEAR").rect, Rect::new(494, 600, 24, 24));
        assert_eq!(by_var("$Q_TOGGLE_MODEL").rect, Rect::new(520, 600, 24, 24));
        // Fonts: Bookman Old Style with the source weights; bitmap buttons
        // keep AutoIt's default MS Shell Dlg (-11 px).
        assert_eq!(
            by_var("$QTOP").font,
            FontSpec::new(20.0, 800, "Bookman Old Style")
        );
        assert_eq!(
            by_var("$QLCATBTNS[0]").font,
            FontSpec::new(9.0, 400, "Bookman Old Style")
        );
        assert_eq!(
            by_var("$QPICKLIST1").font,
            FontSpec::new(11.0, 400, "Bookman Old Style")
        );
        assert_eq!(by_var("$SELICON").font, ICON_BUTTON_FONT);
        for var in [
            "$Q_BT_DELETE_SELECTED",
            "$Q_BT_DELETE_SELECTED_WITH_MOD",
            "$Q_BT_CREATE_LIST",
            "$BTSEARCH",
            "$BTCLEAR",
            "$Q_TOGGLE_MODEL",
        ] {
            assert_eq!(by_var(var).font, ICON_BUTTON_FONT, "{var}");
        }
        // Default mode is Global Search ($G_QUICK_SEARCH_MODE = 1, 39698)
        // with the backcolor edit; Local Search paints green at runtime.
        assert_eq!(by_var("$BTSEARCHMODE").text_en, "Global Search");
        assert_eq!(by_var("$ISEARCH").bg, BACKCOLOR);
        assert_eq!(
            by_var("$QLCOUNT").tooltip_en,
            "Click to hide/unhide unsupported objects."
        );
        assert_eq!(by_var("$BTSEARCH").tooltip_en, "XML-based asset finder");
        assert_eq!(by_var("$Q_TOGGLE_MODEL").tooltip_en, "Toggle model viewer.");
        // TOPMENU=0: categories hidden, picker moves to y=56 height 540.
        let specs = quickload_specs(false);
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        assert!(!by_var("$QLCATBTNS[0]").visible);
        assert!(!by_var("$QLCATBTNS[5]").visible);
        assert_eq!(by_var("$QPICKLIST1").rect, Rect::new(16, 56, 532, 540));
        assert_eq!(by_var("$QLSHADE").rect, Rect::new(16, 56, 532, 540));
        assert!(by_var("$QL_BTN[0]").visible);
        assert!(!by_var("$QL_BTN[1]").visible);
    }

    #[test]
    fn folder_labels_tooltips_match_qrefreshlist_decoding() {
        let en = Lang::English;
        assert_eq!(folder_label("_pProductsBasics", en), "Basics");
        assert_eq!(folder_tooltip("_pProductsBasics", en), "Products");
        assert_eq!(folder_label("_pProductsMODs", en), "MODs (Products)");
        assert_eq!(folder_tooltip("_pProductsMODs", en), "Products");
        assert_eq!(folder_label("_tFarms1Moderate", en), "1Moderate");
        assert_eq!(folder_tooltip("_tFarms1Moderate", en), "Farms");
        assert_eq!(folder_label("_tFactories3Arctic", en), "3Arctic");
        assert_eq!(folder_label("_iItemsMODs", en), "MODs (Items)");
        assert_eq!(folder_label("_iItemsTownhall_", en), "Townhall_");
        assert_eq!(folder_label("_lListModerate", en), "Moderate");
        assert_eq!(folder_tooltip("_lListModerate", en), "List");
        assert_eq!(folder_label("_lExpeditionAll", en), "All Expedition");
        assert_eq!(folder_tooltip("_lExpeditionAll", en), "Expedition");
        assert_eq!(folder_label("_pProducts", en), "Products");
        assert_eq!(folder_label("plain", en), "plain");
        assert_eq!(folder_tooltip("plain", en), "plain");
        // German labels match the live r74 QuickLoad dump.
        let de = Lang::German;
        assert_eq!(folder_label("_pProductsBasics", de), "Grundbedürfnisse");
        assert_eq!(folder_label("_pProductsConstruction", de), "Baumaterial");
        assert_eq!(folder_label("_pProductsLuxury", de), "Luxusbedürfnisse");
        assert_eq!(folder_label("_pProductsOther", de), "Abstrakt");
        assert_eq!(folder_label("_pProductsProcess", de), "Zwischenprodukte");
        assert_eq!(folder_label("_pProductsRaw", de), "Rohstoffe");
        assert_eq!(folder_label("_pProductsWorkforce", de), "Arbeitskraft");
        assert_eq!(folder_label("_pProductsMODs", de), "MODs (Produkte)");
        assert_eq!(folder_label("_pProductsAll", de), "Alle Produkte");
        assert_eq!(folder_tooltip("_pProductsMODs", de), "Produkte");
    }

    #[test]
    fn editor_template_families_and_helpers_follow_source() {
        assert_eq!(editor_from_template("Product"), Some(0));
        assert_eq!(editor_from_template("FarmBuilding_Arctic"), Some(1));
        assert_eq!(editor_from_template("FactoryBuilding7"), Some(2));
        assert_eq!(editor_from_template("GuildhouseItem"), Some(3));
        assert_eq!(editor_from_template("AirShip"), Some(4));
        assert_eq!(editor_from_template("Docklands"), Some(5));
        assert_eq!(editor_from_template("SomethingElse"), None);
        assert_eq!(editor_from_template(""), None);
        assert!(contains_ci("Blaue Lotusblume", "lotus"));
        assert!(!contains_ci("Blaue Lotusblume", "tulpe"));
        assert_eq!(
            xml_tag_text("<Asset><Template>Product</Template></Asset>", "Template").as_deref(),
            Some("Product")
        );
        assert_eq!(xml_tag_text("<Asset></Asset>", "Template"), None);
        let item = |guid: &str, name: &str, supported: bool| QuickLoadItem {
            name: name.to_owned(),
            guid: guid.to_owned(),
            region: String::new(),
            rarity: String::new(),
            is_mod: autoit_int(guid) >= MOD_GUID_BASE || name.contains(" (MOD)"),
            supported,
        };
        assert_eq!(row_background_colour(&item("1010200", "Fish", true)), None);
        assert_eq!(
            row_background_colour(&item("1010200", "Fish (MOD)", true)),
            Some(COL_ORGCOLOR)
        );
        assert_eq!(
            row_background_colour(&item("1500000099", "TestMod (MOD)", true)),
            Some(COL_MODCOLOR)
        );
        assert_eq!(
            row_background_colour(&item("1500000099", "TestMod (MOD)", false)),
            Some(COL_INCOMPAT)
        );
    }

    #[test]
    fn preview_specs_match_wide_layout_and_quickpreview_controls() {
        let specs = quickload_specs_for(true, true);
        // 42 QuickLoad controls + 4 border lines + $PREVICON + $BKLABEL +
        // name + second line + 40 hidden dynamic-label slots.
        assert_eq!(specs.len(), 42 + 4 + 4 + QUICK_PREVIEW_LABEL_SLOTS);
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        // $GLOBALX = 360 shifted QuickLoad controls (46524-46624, r74 / 1.5).
        assert_eq!(by_var("$QLCATBTNS[0]").rect, Rect::new(376, 56, 85, 22));
        assert_eq!(by_var("$QLCATBTNS[5]").rect, Rect::new(822, 56, 85, 22));
        assert_eq!(by_var("$QPICKLIST1").rect, Rect::new(376, 80, 532, 516));
        assert_eq!(by_var("$QLSHADE").rect, Rect::new(376, 56, 532, 540));
        assert_eq!(by_var("$SELICON").rect, Rect::new(954, 56, 128, 128));
        assert_eq!(by_var("$QL_BTN[0]").rect, Rect::new(930, 190, 176, 25));
        assert_eq!(
            by_var("$QL_BTN[11]").rect,
            Rect::new(930, 190 + 11 * 28, 176, 25)
        );
        assert_eq!(by_var("$QLCOUNT").rect, Rect::new(930, 564, 176, 24));
        assert_eq!(by_var("$OK").rect, Rect::new(930, 592, 84, 25));
        assert_eq!(by_var("$CANCEL").rect, Rect::new(1022, 592, 84, 25));
        assert_eq!(
            by_var("$Q_BT_DELETE_SELECTED").rect,
            Rect::new(910, 56, 24, 24)
        );
        assert_eq!(
            by_var("$Q_BT_DELETE_SELECTED_WITH_MOD").rect,
            Rect::new(910, 88, 24, 24)
        );
        assert_eq!(
            by_var("$Q_BT_CREATE_LIST").rect,
            Rect::new(910, 152, 24, 24)
        );
        assert_eq!(by_var("$BTSEARCHMODE").rect, Rect::new(376, 600, 128, 24));
        assert_eq!(by_var("$ISEARCH").rect, Rect::new(506, 600, 344, 24));
        assert_eq!(by_var("$BTCLEAR").rect, Rect::new(854, 600, 24, 24));
        assert_eq!(by_var("$Q_TOGGLE_MODEL").rect, Rect::new(880, 600, 24, 24));
        // Unshifted controls: title spans 16..1048 (1140 - 108), finder button
        // and label stay at x = 16 / 40.
        assert_eq!(by_var("$QTOP").rect, Rect::new(16, 4, 1032, 36));
        assert_eq!(by_var("$BTSEARCH").rect, Rect::new(16, 596, 16, 32));
        let footer = specs
            .iter()
            .find(|spec| spec.var.is_empty() && spec.text_en == "XML-based asset finder")
            .unwrap();
        assert_eq!(footer.rect, Rect::new(40, 596, 256, 32));
        // Embedded QUICKPREVIEW_INTERNAL controls, hidden until applied.
        let preview = [
            ("$QP_BORDER_T", Rect::new(13, 51, 357, 1)),
            ("$QP_BORDER_B", Rect::new(13, 595, 357, 1)),
            ("$QP_BORDER_L", Rect::new(13, 51, 1, 545)),
            ("$QP_BORDER_R", Rect::new(369, 51, 1, 545)),
            ("$PREVICON", Rect::new(14, 52, 64, 64)),
            ("$QP_BKLABEL", Rect::new(84, 53, 280, 64)),
            ("$QP_NAME", Rect::new(88, 58, 276, 24)),
            ("$QP_SECOND", Rect::new(88, 82, 276, 24)),
            ("$QP_L00", Rect::new(20, 138, 1, 1)),
        ];
        for (var, rect) in preview {
            let spec = by_var(var);
            assert_eq!(spec.rect, rect, "{var}");
            assert!(!spec.visible, "{var} initially hidden");
            assert_eq!(spec.function, "QUICKPREVIEW_INTERNAL", "{var}");
        }
        assert_eq!(by_var("$QP_NAME").font, FontSpec::new(11.0, 800, "Arial"));
        assert_eq!(by_var("$QP_SECOND").font, FontSpec::new(11.0, 200, "Arial"));
        assert_eq!(by_var("$QP_L00").font, FontSpec::new(11.0, 200, "Arial"));
        assert_eq!(by_var("$PREVICON").style_value, 0x80);
        // TOPMENU = 0 preview layout: pick list moves to y = 56/h = 540 at x=376.
        let specs = quickload_specs_for(false, true);
        let pick = specs.iter().find(|spec| spec.var == "$QPICKLIST1").unwrap();
        assert_eq!(pick.rect, Rect::new(376, 56, 532, 540));
        let cat = specs
            .iter()
            .find(|spec| spec.var == "$QLCATBTNS[0]")
            .unwrap();
        assert!(!cat.visible);
    }

    #[test]
    fn shared_memory_defaults_match_autoit_globals() {
        let memory = QuickLoadMemory::default();
        assert_eq!(memory.category_tags, [3, 1, 1, 5, 3, 7]);
        assert!(memory.last_select.is_empty());
        assert!(!memory.prefer_mods);
        assert_eq!(memory.current_tag, -1);
    }
}
