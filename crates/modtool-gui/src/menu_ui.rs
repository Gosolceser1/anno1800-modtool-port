//! Native port of the F35 `CREATEMENUGUI` build-menu editor window.
//!
//! # Source truth and what F35 actually is
//!
//! `CREATEMENUGUI` (AutoIt 62710–62778) is a 69-line Koda form builder that
//! creates the 1600×692 layered popup `$BUILDMENUGUI` titled "Factory Editor"
//! with 87 controls, 2 context menus and 17 menu items (106 inventory
//! instances). In ModTool 5.5 it has **zero callers**: the live build-menu
//! widgets (`FARMCREATEBUILDMENU` 66389–66456, `SHOWBUILDMENU` 67784–67799,
//! `FARMCREATECUSTOMMENUS` 66124–66139) are created inside the Farm / Factory
//! / Public editors instead, and `$BUILDMENUGUI` is never shown or looped.
//! There is no `While 1` event loop and no `$MENUARR`/`$LBUILDMENULIST`
//! handler attached to F35 in the recovered source.
//!
//! The port therefore does two things:
//!
//! 1. **Form parity**: [`MenuEditorDialog`] creates the exact F35 form from
//!    the generated inventory table ([`crate::form_data_extra::form("F35")`]):
//!    window title/size/style/ex-layer/colour key, every control, both
//!    context menus (`$MHISTORYCONTEXT`, `$MTOOLSCONTEXT`) with all 17 items,
//!    fonts, colours, images, tooltips and initial states.
//! 2. **Live build-menu behaviour on those controls**: the shared AutoIt
//!    helpers that operate on these globals in the editors are wired to the
//!    F35 widgets through [`modtool_features::buildmenu`], so the window is a
//!    genuinely usable build-menu editor:
//!
//! | AutoIt helper | Lines | Rust |
//! |---|---|---|
//! | `LOADMENU` / `ME_LOADMENU` | 66902–66929 | [`MenuEditorDialog::load_host_menu`] via `load_menu_from_db` |
//! | `MENUSHOWSELECTED` | 67176–67198 | `BuildMenuEditor::show_selected` |
//! | `UPDATEMENUPREVIEW` / `UPDATEMENUPREVIEWFAST` | 67199–67414 | `BuildMenuEditor::preview` + `render_preview` |
//! | `ENABLEBUILDMENU` | 67415–67448 | `render_preview` / `set_insert_enabled` |
//! | `CHECKBUILDMENU` | 67523–67689 | `handle_event` (`$MENUARR`, `$BTPREVMENU`, `$BTNEXTMENU`, list hits), `add_selection_to_list`, `remove_selected_rows`, `clear_list`, `set_insert_mode`, `cycle_insert_mode` |
//! | `BUILDMENUCOLUMNCORRECT` | 62947–62955 | `BUILD_MENU_COLUMN_WIDTHS` applied in `setup_columns` |
//! | `MENUSUSING` | 47590–47623 | initial list seeding (`seed_list_from_menus_using`) |
//! | `SETBUILDMENUPOS` | 60619–60638 | `set_insert_mode` |
//! | `OUTPUTBUILDMENU` | 54533–54612 | `build_output` / `export_xml` (via `output_build_menu`) |
//! | `CHECKCUSTOMMENU` | 71764–71795 | not wired to F35 (no `$MBUILDMENUCONTEXT` control in the F35 inventory); available through the backend |
//! | `CREATEDEFBUTTONS` | 65812–65813, 65909 | inventory controls/menus; clicks emit [`MenuRequest`]s |
//! | `CHECKDEFBUTTONS` / `CHECKGLOBALSWITCH` def/tool buttons | 72185–72266, 52050–52253 | requests + honest notices via [`menu_request_notice`] |
//! | `GUISWITCHLANG` / `SETLANG` | 52936–52977 | [`MenuEditorDialog::switch_language`] (English ↔ German rebuild) |
//! | `SHOWBUILDMENU` markers | 67784–67799 | `$MENUMARKERARR[1..15]` visibility from `MenuPreview::marker_position` |
//! | `FARMCREATEBUILDMENU` list | 66389–66456 | 7-column `$LBUILDMENULIST` layout (see deviation 1) |
//! | `GETTIP` | 67202–67211 | `tip_for` (product/template/GUID tooltips on preview, output and tier buttons) |
//! | `SETFARMFACTORYTIPS` shared widget tips | 57524–57550 | `apply_shared_tips` |
//! | `INFOBOX("#buildmenu")` / `INFOBOX("#Region")` | 67643, 71907, 72447 | `show_help_target` → native F49 [`crate::html_ui::HtmlPanel`] via `settings_ui::open_help_target_panel` / `html_ui::dispatch_info_box` |
//! | `QUICKLOAD` pickers (`$BTTIER0`, tier buttons) | 72478–72544 | `plan_output_picker` / `plan_tier_picker` → [`handle_request`] (`picker_support::pick_from_filter` / `pick_guids`) → `set_output_object` / `set_tier_object` |
//!
//! # API
//!
//! * Blocking modal helper: [`open_menu_editor`] with [`MenuEditorOptions`] /
//!   [`MenuOutcome`]. Creates the window hidden with `owner: Some(parent)` and
//!   the source centring offset, disables the owner while modal, pumps
//!   messages, handles close/Esc as cancel (and Enter as accept), requests,
//!   honest notices and `auto_close_ms`, then re-enables + foregrounds the
//!   owner, drops the form and returns the outcome.
//! * Non-blocking core: [`MenuEditorDialog`] with
//!   `open(`[`MenuEditorParams`]`)`, [`MenuEditorDialog::handle_event`],
//!   [`MenuEditorDialog::take_requests`], [`MenuEditorDialog::take_notices`]
//!   and the public actions `load_host_menu`, `select_slot`, `page_preview`,
//!   `set_insert_mode`, `cycle_insert_mode`, `set_insert_enabled`,
//!   `set_output_object`, `set_tier_object`, `set_factory_index`,
//!   `set_compatibility`, `add_selection_to_list`, `remove_selected_rows`,
//!   `clear_list`, `edit_row_fallback`, `edit_selected_fallback`,
//!   `refresh_menus`, `reload_preview`, `switch_language`, `build_output`,
//!   `export_xml`, `handle_menu_command`, `show_help_target`,
//!   `help_panel`, `help_panel_hwnd`, `close_help_panel`. [`handle_request`]
//!   executes one queued [`MenuRequest`] (native F49 help panel, About,
//!   fallback prompt, the QuickLoad pickers or an honest notice); the blocking
//!   wrapper drains the queue through it. Non-blocking callers feed panel
//!   events to [`MenuEditorDialog::handle_event`], which routes them through
//!   `html_ui::dispatch_info_box` before the F35 form, or call
//!   [`MenuEditorDialog::show_help_target`] directly for
//!   [`MenuRequest::ShowHelp`].
//! * `layout` ([`BuildMenuLayout`]) supplies all filesystem roots: `app_dir`
//!   (`@ScriptDir`: `EditorFiles`, `Temp`, `new_mods`), `mods_root`
//!   (`$GGANNOPATH\mods`), sorter prefix, base GUID and text file list.
//!   `texts` is the `TEXTFORID` dictionary, `icons` the `LOADMENU` icon
//!   filter ([`default_icon_table`] when not supplied).
//!
//! # Keyboard shortcuts (added: the dead Koda form has no buttons for them)
//!
//! The live editor's `FARMCREATEBUILDMENU` controls (`$BTADDBUILDMENU`,
//! `$BTREMOVEBUILDMENU`, `$BTREMOVEALLBUILDMENU`, `$BTREFRESHMENU`,
//! `$PICMENUMODE`, `$CMENUPOSITION`, `$CBUILDMENUMODE`) do **not** exist in
//! the F35 inventory, so the corresponding actions are reachable by keys and
//! public methods:
//!
//! * `Insert` → [`add_selection_to_list`](MenuEditorDialog::add_selection_to_list)
//!   (`BTADDBUILDMENU`, 67609–67638); double-clicking a `$MENUARR` preview
//!   button does the same (`$IDBUTTONDCLICK` → `$BTADDBUILDMENU`, 71851–71853).
//! * `Delete` → [`remove_selected_rows`](MenuEditorDialog::remove_selected_rows)
//!   (`BTREMOVEBUILDMENU`, 67648–67651); `Ctrl+Delete` →
//!   [`clear_list`](MenuEditorDialog::clear_list) (`BTREMOVEALLBUILDMENU`,
//!   67645–67647).
//! * `Ctrl+M` → [`cycle_insert_mode`](MenuEditorDialog::cycle_insert_mode)
//!   (`PICMENUMODE` / `CMENUPOSITION`, 67652–67677).
//! * `Ctrl+B` → toggle insert preview (`CBUILDMENUMODE`, 67594–67603).
//! * `PageUp` / `PageDown` → [`page_preview`](MenuEditorDialog::page_preview)
//!   (`$BTPREVMENU` / `$BTNEXTMENU`, 67541–67575).
//! * `F5` → [`refresh_menus`](MenuEditorDialog::refresh_menus)
//!   (`BTREFRESHMENU`: `UPDATEBUILDMENUS` + `UPDATEMENUPREVIEW`, 67606–67608).
//! * `F7` → [`switch_language`](MenuEditorDialog::switch_language)
//!   (`$BTSWITCHLANG`, `GUISWITCHLANG`, 72187–72193).
//! * `Enter` → accept/close; `Esc` / window close → cancel/close (standard
//!   Win32 convenience; the Koda form had no loop).
//! * Double-clicking a `$LBUILDMENULIST` row emits
//!   [`MenuRequest::EditFallbackPosition`] (GETUSERVALUE "Enter fallback
//!   position", 71854–71868 / 72367–72381) which the blocking wrapper answers
//!   with the native prompt and `edit_row_fallback`.
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **List columns**: the generated F35 table has the stale 6-column Koda
//!    header `"Menu|Pos.|Obj.| | | "` (62773), but `BUILDMENUCOLUMNCORRECT`
//!    (62947–62955) and every row writer (`BTADDBUILDMENU` 67610–67632,
//!    `GUICtrlCreateListViewItem` 71876) use **seven** columns. The live
//!    editor creates the list with `"Menu|Mode|Object|GUID|Position|Mode|
//!    Fallback"` (`FARMCREATEBUILDMENU` 66413); the patched F35 table uses the
//!    translated 7-column header and applies the 7 column widths. Without it
//!    the fallback-position column would be invisible.
//! 2. **`$FACTORYGUITOP` banner**: the generated table only holds the
//!    `$G_LANG = 1` branch (`top_menu_ger.bmp`, 62733). The patched table
//!    selects `top_menu_ger.bmp` for German and `top_menu.bmp` otherwise
//!    (62732–62736). Both files are among the 15 bitmaps missing from the
//!    shipped `res/` folder, so the picture stays empty (native silently
//!    skips missing images); the window still matches 1:1.
//! 3. **`$MHISTORYCONTEXT` owner**: the generated table attaches the history
//!    context menu to `$BTFINDERCUR` (65878), a header-bar control that F35
//!    never creates (it comes from `CREATEBACKGROUND`, 67765). The menu is
//!    still created with its two items; its commands emit
//!    [`MenuRequest::History`] and the blocking wrapper shows an honest
//!    notice. Nothing is attached to a real control.
//! 4. **Tooltip controls**: the F35 Koda form never calls
//!    `SETFARMFACTORYTIPS`/`SETSTANDARDTIPS`. To let the shared runtime tips
//!    (`GETTIP`, `SETFARMFACTORYTIPS` 57491/57493/57542/57545) be shown on
//!    the preview buttons, `$BTTIER0`, tier buttons, `$BTSWITCHLANG`,
//!    `$LBUILDMENULIST`, `$IOUTPUTAMOUNT` and `$BTDONATE`, those table rows
//!    get a placeholder tooltip `" "` at creation and the real text through
//!    `NativeForm::update_tip` (`apply_shared_tips` / `render`).
//! 5. **Icons**: there is no `$ODICTICONS` icon cache in the port. Preview
//!    buttons, `$BTTIER0` and the tier buttons show `48x48_button01.bmp` /
//!    `back_button48.bmp` (`$G_DEFBACKBUTTON_IMAGE`, 38552) and carry the
//!    GUID in their button text (like `GUICtrlSetData($MENUARR[..], $I)`) and
//!    the `GETTIP` string as tooltip. `LOADMENU`'s icon filter is preserved by
//!    the `IconTable` parameter; [`default_icon_table`] marks every building
//!    GUID referenced by the merged database (and its `all/` wrappers) as
//!    icon-bearing so the default standalone dialog can browse every entry.
//! 6. **`$BTSWITCHGAMELANG`**: created at 62724 but never assigned an image or
//!    handler anywhere in the source. Clicking it emits
//!    [`MenuRequest::SwitchGameLanguage`] and an honest notice.
//! 7. **Language switch**: `GUISWITCHLANG` (52936–52954) opens a language
//!    picker and reloads the app; the standalone dialog toggles English ↔
//!    German, rebuilds the form with the new inventory/translation language
//!    (rebuilding `$FACTORYGUITOP`, dynamic flag bitmap and all captions),
//!    re-localises list position labels ("before/after/replace") and emits
//!    [`MenuRequest::LanguageChanged`]. `$G_GAME_LANGUAGE` is unchanged.
//! 8. **`$DEF*` / tools / `$BTDONATE` / help**: F35 has no handler; the port
//!    maps them to the live definitions: `$BTHELP` → `INFOBOX("#buildmenu")`
//!    (the build-menu help anchor), `$BTINFOREGION` → `#Region` (71906),
//!    `$BTDONATE` → `CREATEABOUTGUI` (66895/71698/73007), `$DEFCANCEL` →
//!    close with [`MenuClose::Exit`], `$DEFPRODUCT`..`$DEFRESEARCH` →
//!    [`MenuRequest::SwitchEditor`], `$DEFTOOLS` click/right-click → shows
//!    `$MTOOLSCONTEXT` (52221–52222) whose items emit [`MenuRequest::Tool`],
//!    `$DEFXMLSEARCH`/`$DEFIMPORT`/`$DEFEXPORT` → [`MenuRequest::Tool`].
//!    The blocking wrapper opens About for `$BTDONATE`, opens the in-process
//!    native F49 help panel for help requests (see deviation 17) and shows
//!    honest notices for everything else.
//! 9. **Hidden placeholders**: `$HLASTBUTTON` (-100,0), `$BTOUTPUT` (-100,56),
//!    `$IOUTPUTGUID` (-300,432) and `$IBUILDMENUGUID` (-200,0) keep their
//!    off-screen source coordinates; they carry live state (`$BTOUTPUT` click
//!    clears the output like `GUIHANDLERCLICK` 52710–52713). The vertices
//!    `$BTTIER3_2_1_1`/`$BTTIER3_2_1_2` keep the swapped source Y positions
//!    (62756/62757).
//! 10. **Tier preview and recipe pickers**: the 14 `$BTTIER*` buttons show
//!     the production chain of the output object when one resolves
//!     (`production_chains_for_building` and `new_prodchain_load`, i.e.
//!     `GETPRODCHAIN`/`NEWPRODCHAIN_LOAD` data). Ternary chains have a third
//!     tier-1 slot for which the F35 form has no button; it is ignored.
//!     Clicking a tier button emits [`MenuRequest::PickTierObject`]; the
//!     blocking wrapper opens the picker (`#_pProducts` for `$BTTIER1_*`,
//!     compatible `$ODICTOUTPUTS` candidates for `$BTTIER2_*`/`$BTTIER3_*`)
//!     and applies the choice via [`MenuEditorDialog::set_tier_object`].
//! 11. **List behaviour**: selecting a row (`NM_CLICK`/`LVN_ITEMCHANGED`)
//!     reproduces `CHECKBUILDMENU` 67527–67539 + `SETBUILDMENUPOS`: loads the
//!     host menu, selects the row's position GUID, centres the page and uses
//!     the row's insert mode. `edit_row_fallback` rejects empty, non-integer
//!     and negative values with a notice (the original wrote raw text into
//!     the cell; `OUTPUTBUILDMENU` then coerced it through `Int()`).
//!     `remove_selected_rows` re-selects row 0 and re-activates it (the
//!     original selected row 0 and let the next loop iteration reload the
//!     preview). `clear_list` leaves the preview untouched like 67645–67647.
//! 12. **Export**: `OUTPUTBUILDMENU` writes only a ModOp fragment. The
//!     standalone [`MenuEditorDialog::export_xml`] wraps it in
//!     `<ModOps>…</ModOps>`, validates it with
//!     [`validate_export_modops`](crate::packaging::validate_export_modops)
//!     (ModOps parse errors are fatal, Anno 1800 lint findings are returned
//!     as notes) and writes the file; the object GUID comes from
//!     `current_object` (falling back to `output_object`) and the cursor
//!     position from the selected item (`$LASTBUTTONPRESSED +
//!     $G_MENUBUTTONSTART`). Invalid GUIDs are rejected by `output_build_menu`
//!     before anything is written.
//! 13. **`UPDATEBUILDMENUS` / refresh**: `F5` / `refresh_menus` calls
//!     `update_build_menus(&layout, default options)` and reloads the preview.
//!     It writes the working merged database and `Temp/Population` below
//!     `layout.app_dir`, so callers must pass a writable app root. When the
//!     original snapshot is missing the error is shown as a notice and the
//!     preview is reloaded from the existing database.
//! 14. **`$LBUILDMENULIST` text colour** (16384) is applied with
//!     `LVM_SETTEXTCOLOR` after creation because the shared native ListView
//!     setup only handles background colours.
//! 15. **QuickLoad pickers use the F07 `QUICKFROMDICT` dialog**: the source
//!     `QUICKLOAD` calls at 72482 / 72498 / 72526 / 72533 open the large
//!     icon browser; the port opens `picker_support`'s F07 picker (400×300,
//!     captions `("", GUI_TRANSLATE("Choose"))`, one selection, sorted
//!     `#_pProducts` rows; `QUICKLOAD`'s category tag `2`/`1` and icon pane
//!     have no F07 equivalent). `$BTTIER0` and `$BTTIER1_*` use
//!     `picker_support::pick_from_filter` with `#_pProducts`; `$BTTIER2_*` /
//!     `$BTTIER3_*` use the candidate list returned by
//!     [`modtool_features::editors::pc_choose_double`] (the data half of the
//!     original handler 72509–72531) and pass it in memory via
//!     `picker_support::pick_guids` (unsorted, preserving producer order).
//!     The original rewrote `EditorFiles/_tChooseOriginal/xml.List` and
//!     `_tChooseMODs/xml.List` on every click and opened `#_tChoose` only
//!     when `$SPLIT[0] > 1`; the port keeps `EditorFiles` read-only and
//!     returns `None` for zero/one candidate (no dialog, no change).
//! 16. **Production index for the tier pickers**: `$ODICTINPUTS` /
//!     `$ODICTOUTPUTS` are loaded from `Temp/inputs.cache` and
//!     `Temp/outputs.cache` below `app_dir` (`DOREFRESH`, 44448–44477) with
//!     the `res/unsupported.guid` compatibility filter
//!     (`MODCHECKCOMPATIBILITY`, 44680–44686; 44367–44371). When the index
//!     has entries, a `$BTTIER1_*` pick mirrors `CREATETIERS`
//!     (`49040–49199`) via `editors::create_tiers`: the picked product is
//!     stored as `$IINPUTGUID1/2` (recovered from the chain preview's tier-1
//!     buildings when possible), `GETOUTPUT` resolves the producer building
//!     into the tier-1 slot and the recursive inputs fill tiers 2/3. Without
//!     a production index the picked GUID is stored directly in the tier-1
//!     slot (no `$ODICTOUTPUTS` to resolve it). Tier-2/3 choices only write
//!     the clicked slot (72528–72530); tooltips are refreshed with
//!     [`MenuEditorDialog::tip_for`] (`GETTIP`) instead of `GUICTRLSETPNG`'s
//!     `TEXTFORID` + region text. `$IINPUTAMOUNT*` / `$IINPUTMAX*` /
//!     `$IINPUTGUID*` do not exist in F35; `set_tier_object` keeps the two
//!     input GUIDs internally.
//!
//! 17. **Native F49 help panel**: `$BTHELP` (`INFOBOX("#buildmenu")`, 67643;
//!     F35 has no `$BTHELPBUILDMENU` control) and `$BTINFOREGION`
//!     (`INFOBOX("#Region")`, 71907 / 72447) queue [`MenuRequest::ShowHelp`]
//!     with the anchor resolved by `settings_ui::dialog_help_target`. The
//!     request handler opens/reuses one native F49
//!     [`crate::html_ui::HtmlPanel`] through
//!     `settings_ui::open_help_target_panel` (and `HtmlPanel::info_box` for
//!     later anchors of the same help page/language, preserving Back/Forward
//!     history). `MenuEditorDialog::handle_event` routes panel events through
//!     `html_ui::dispatch_info_box` first, so the panel's Home / Content /
//!     Back / Forward / topics / Hide/Close (`$IDBUTTON_EXIT`, window close)
//!     and Website commands work, and Esc closes the visible panel before the
//!     dialog (Esc with no visible panel still cancels the dialog). The panel
//!     is destroyed with the dialog (`$DEFCANCEL`, window close, Enter accept,
//!     language rebuild `$BTSWITCHLANG`/F7 and the end of the blocking loop,
//!     including auto-close). A missing help file returns an honest notice
//!     and never falls back to the system browser or `ShellExecuteW`.
//!
//! # Remaining gaps
//!
//! * The tier-2/3 candidate picker and the `CREATETIERS` producer resolution
//!   need a production index. The port reads `Temp/inputs.cache` /
//!   `Temp/outputs.cache` when present and lets hosts replace it with
//!   [`MenuEditorDialog::set_factory_index`]; it does not parse the 289 MB
//!   retail `assets.xml` on demand, so without a `DOREFRESH` cache the
//!   tier-2/3 picker has no candidates (zero/one candidate is a no-op like
//!   the source's `$SPLIT[0] > 1` guard) and tier-1 selections store the
//!   picked GUID directly.
//! * The `$BTBUILDMENU` menu chooser (`CHECKBUILDMENU` 67678–67686,
//!   `QUICKLOAD("", "_lMenu...", 4, ...)` over `_lMenuAll`, `_lMenuConsumable`,
//!   `_lMenuGoods`, `_lMenuResidents` and `_lMenuTown`) belongs to the live
//!   `FARMCREATEBUILDMENU` control set of the Farm / Factory / Public editors,
//!   not to the F35 inventory;
//!   F35 has no `$BTBUILDMENU` control and no `CHECKBUILDMENU` menu-chooser
//!   path (host menus are loaded through [`MenuEditorDialog::load_host_menu`]).
//! * Ctrl+click on `$BTTIER1_1` / `$BTTIER1_2` (`PC_CHOOSE_DOUBLE`,
//!   72479–72480 / 72495–72496) and right-click clearing
//!   (`GUIHANDLERCLICK` 52613–52631) are not distinguished by the F35 click
//!   event; every click emits [`MenuRequest::PickTierObject`] (plain-click
//!   behaviour) and `$BTOUTPUT` clears the output only.
//! * `$BTDONATE` opens the real [`crate::settings_ui::open_about`] dialog in
//!   the blocking wrapper; editor switching, tools-menu tools, history, XML
//!   search, import and MOD Creator stay with the host application.
//! * The legacy external-browser helper `settings_ui::open_help_target` (and
//!   the live-editor `$BTONLINEHELPBUILDMENU` `ShellExecute` arm, 67639–67641,
//!   whose button is not in the F35 inventory) is no longer used by
//!   `menu_ui`; `settings_ui::open_help_target` can be removed later if no
//!   other callers remain (`settings_ui.rs` was not edited here).
//! * `$MBUILDMENUCONTEXT` (custom submenu/chain commands, `FARMCREATECUSTOMMENUS`)
//!   is not part of the F35 inventory and not attached; the backend
//!   [`modtool_features::buildmenu::check_custom_menu_command`] remains ready.
//! * Per-GUID icon bitmaps, `$G_LB...` title labels and the transient
//!   overlays are not painted. `DESATURATEGUI_ON/OFF` is **not** called by
//!   `CREATEMENUGUI` (62710–62778), `CREATENEWMENU` (75666–76494) or the F59
//!   chain dialog in the source, so the blocking `open_menu_editor` helper
//!   creates no desaturation guard; the dimming calls at 71946/72433 belong to
//!   the host `FARM_EDITOR` / `FACTORY7_EDITOR` `$BTEXTRAS` overlays
//!   (outside `menu_ui`).
//! * The `$BTSWITCHGAMELANG` control is dead in the source and stays inert
//!   (honest notice).

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::{
    AssetFiles, BUILD_MENU_BUTTONS, BUILD_MENU_COLUMN_WIDTHS, BuildMenuEditor, BuildMenuError,
    BuildMenuLayout, BuildMenuList, BuildMenuOutput, ChainMode, IconTable, InsertMode, ModeLabels,
    NameTable, TierSlots, UpdateBuildMenusOptions, UpdateBuildMenusReport, guid_number,
    load_menu_from_db, menus_using, new_prodchain_load, output_build_menu,
    production_chains_for_building, update_build_menus,
};
use modtool_features::editors::{
    ChainSelection, FactoryIndex, NameMap, Tier1Branch, TierRecipe, create_tiers, pc_choose_double,
};
use modtool_features::modmanager::CompatibilityList;
use modtool_features::settings::{HelpAnchor, HelpTarget};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, SetForegroundWindow};

use crate::form::{ControlSpec, Kind, Lang, translate};
use crate::form_data_extra;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::packaging::validate_export_modops;
use crate::picker_support;
use crate::resources::Resources;
use crate::texts::GameTexts;

// ---------------------------------------------------------------------------
// Constants / small helpers
// ---------------------------------------------------------------------------

/// Main-window dimensions used for the AutoIt centring formula
/// (`$G_GUI_X + ($G_GUI_W - $GUIW) / 2`; for F35's 1600×692 this is (0, 0)).
const MAIN_WIDTH: i32 = 1600;
const MAIN_HEIGHT: i32 = 692;
/// Message box caption for honest notices.
const MESSAGE_TITLE: &str = "ModTool";
/// Fallback host menu when no `$LBUILDMENUGUID`/row is available (the first
/// entry of `EditorFiles/_lMenuAll/xml.list` and the region-3 default of
/// `UPDATEMENUPREVIEW`, 67246).
pub const DEFAULT_HOST_MENU: &str = "112790";
/// `$G_DEFBACKBUTTON_IMAGE` (38552).
const DEFAULT_BUTTON_BACK: &str = "back_button48.bmp";
/// Generic 48×48 button face (`ENABLEBUILDMENU`, 67428).
const BUTTON_FACE: &str = "48x48_button01.bmp";
/// `$LBUILDMENULIST` text colour (`GUICtrlSetColor(..., 16384)`, 62775).
const LIST_TEXT_COLOR: isize = 16_384;

/// `QUICKLOAD` list filter of the `$BTTIER0` output picker (72533) and the
/// tier-1 recipe pickers (72482 / 72498).
pub const PRODUCTS_PICKER_FILTER: &str = "#_pProducts";
/// Folder prefix of the tier-2/3 candidate list (`QUICKLOAD("", "#_tChoose",
/// 1, 0, ...)`, 72526). The source rewrites `_tChooseOriginal/xml.List` and
/// `_tChooseMODs/xml.List` before opening the picker; the port passes the same
/// candidate GUIDs in memory (`PickerPlan::candidates`) and keeps the shipped
/// `EditorFiles` tree read-only.
pub const TIER_CHOICE_PICKER_FILTER: &str = "#_tChoose";
/// F07 picker width used by the F35 QuickLoad pickers (matches the other
/// editor pickers).
pub const MENU_PICKER_WIDTH: i32 = 400;
/// F07 picker height used by the F35 QuickLoad pickers.
pub const MENU_PICKER_HEIGHT: i32 = 300;

const BN_CLICKED: u16 = 0;
const BN_DOUBLECLICKED: u16 = 5;
const EN_CHANGE: u16 = 0x0300;
const LVN_ITEMCHANGING: i32 = -100;
const LVN_ITEMCHANGED: i32 = -101;
const NM_CLICK: i32 = -2;
const NM_DBLCLK: i32 = -3;

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_INSERT: u32 = 0x2D;
const VK_DELETE: u32 = 0x2E;
const VK_B: u32 = 0x42;
const VK_M: u32 = 0x4D;
const VK_F5: u32 = 0x74;
const VK_F7: u32 = 0x76;

fn leak_str(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Top-left position relative to the owner window: the AutoIt formula
/// `$G_GUI_X + ($G_GUI_W - $GUIW) / 2` for a 1600×692 main window.
fn centering_offset(width: i32, height: i32) -> (i32, i32) {
    ((MAIN_WIDTH - width) / 2, (MAIN_HEIGHT - height) / 2)
}

/// 1-based `$MENUARR[1..15]` slot for a variable name.
fn menu_button_slot(var: &str) -> Option<usize> {
    let rest = var.strip_prefix("$MENUARR[")?.strip_suffix(']')?;
    let slot: usize = rest.parse().ok()?;
    (1..=BUILD_MENU_BUTTONS).contains(&slot).then_some(slot)
}

/// The 14 tier buttons in `NEWPRODCHAIN_LOAD` slot order (74029 area /
/// `NEWPRODCHAINFILEXMLPART` mapping): tier-1 `[x]`, tier-2 `[x][y]`,
/// tier-3 `[x][y][z]`.
const TIER_VARS: [&str; 14] = [
    "$BTTIER1_1",
    "$BTTIER1_2",
    "$BTTIER2_1_1",
    "$BTTIER2_1_2",
    "$BTTIER2_2_1",
    "$BTTIER2_2_2",
    "$BTTIER3_1_1_1",
    "$BTTIER3_1_1_2",
    "$BTTIER3_1_2_1",
    "$BTTIER3_1_2_2",
    "$BTTIER3_2_1_1",
    "$BTTIER3_2_1_2",
    "$BTTIER3_2_2_1",
    "$BTTIER3_2_2_2",
];

fn tier_button_var(var: &str) -> Option<&'static str> {
    TIER_VARS
        .iter()
        .find(|candidate| **candidate == var)
        .copied()
}

/// Tier-slot GUIDs in [`TIER_VARS`] order. A ternary chain's third tier-1
/// slot has no button in the F35 form and is omitted.
fn tier_guids(slots: &TierSlots) -> [String; 14] {
    [
        slots.tier1[0].clone(),
        slots.tier1[1].clone(),
        slots.tier2[0].clone(),
        slots.tier2[1].clone(),
        slots.tier2[2].clone(),
        slots.tier2[3].clone(),
        slots.tier3[0].clone(),
        slots.tier3[1].clone(),
        slots.tier3[2].clone(),
        slots.tier3[3].clone(),
        slots.tier3[4].clone(),
        slots.tier3[5].clone(),
        slots.tier3[6].clone(),
        slots.tier3[7].clone(),
    ]
}

/// Production-chain slot addressed by an F35 tier button variable
/// (`NEWPRODCHAIN_LOAD` row-major layout, see [`TierSlots`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TierSlot {
    /// Tier-1 slot index (`0..3`; F35 buttons only reach `0` / `1`).
    Tier1(usize),
    /// Tier-2 slot index (`0..6`; F35 buttons reach `0..4`).
    Tier2(usize),
    /// Tier-3 slot index (`0..8`; F35 buttons reach `0..8`).
    Tier3(usize),
}

impl TierSlot {
    /// Current building GUID in `slots` (empty when unset / out of range).
    pub fn get(self, slots: &TierSlots) -> &str {
        let slot = match self {
            TierSlot::Tier1(index) => slots.tier1.get(index),
            TierSlot::Tier2(index) => slots.tier2.get(index),
            TierSlot::Tier3(index) => slots.tier3.get(index),
        };
        slot.map(String::as_str).unwrap_or("")
    }

    /// Store `guid` in `slots` (no-op when `index` is out of range).
    pub fn set(self, slots: &mut TierSlots, guid: &str) {
        let slot = match self {
            TierSlot::Tier1(index) => slots.tier1.get_mut(index),
            TierSlot::Tier2(index) => slots.tier2.get_mut(index),
            TierSlot::Tier3(index) => slots.tier3.get_mut(index),
        };
        if let Some(slot) = slot {
            *slot = guid.to_owned();
        }
    }
}

/// Map an F35 tier button variable to its production-chain slot in
/// [`TIER_VARS`] / `NEWPRODCHAIN_LOAD` button order:
///
/// * `$BTTIER1_x` → `tier1[x - 1]`;
/// * `$BTTIER2_x_y` → `tier2[(y - 1) + (x - 1) * 2]`;
/// * `$BTTIER3_x_y_z` → `tier3[(z - 1) + (x - 1) * 4 + (y - 1) * 2]`.
pub fn tier_slot_for_var(var: &str) -> Option<TierSlot> {
    Some(match var {
        "$BTTIER1_1" => TierSlot::Tier1(0),
        "$BTTIER1_2" => TierSlot::Tier1(1),
        "$BTTIER2_1_1" => TierSlot::Tier2(0),
        "$BTTIER2_1_2" => TierSlot::Tier2(1),
        "$BTTIER2_2_1" => TierSlot::Tier2(2),
        "$BTTIER2_2_2" => TierSlot::Tier2(3),
        "$BTTIER3_1_1_1" => TierSlot::Tier3(0),
        "$BTTIER3_1_1_2" => TierSlot::Tier3(1),
        "$BTTIER3_1_2_1" => TierSlot::Tier3(2),
        "$BTTIER3_1_2_2" => TierSlot::Tier3(3),
        "$BTTIER3_2_1_1" => TierSlot::Tier3(4),
        "$BTTIER3_2_1_2" => TierSlot::Tier3(5),
        "$BTTIER3_2_2_1" => TierSlot::Tier3(6),
        "$BTTIER3_2_2_2" => TierSlot::Tier3(7),
        _ => return None,
    })
}

/// Store one `CREATETIERS` tier-1 branch in column `x` (`0` = `$BTTIER1_1`,
/// `1` = `$BTTIER1_2`) of the binary 2×2×2 row-major [`TierSlots`] layout.
fn place_tier_branch(slots: &mut TierSlots, x: usize, branch: &Tier1Branch) {
    if x > 1 {
        return;
    }
    slots.tier1[x] = branch.building.clone();
    for (y, tier2) in branch.tier2.iter().take(2).enumerate() {
        let flat = y + x * 2;
        slots.tier2[flat] = tier2.building.clone();
        for (z, tier3) in tier2.tier3.iter().take(2).enumerate() {
            slots.tier3[z + y * 2 + x * 4] = tier3.clone();
        }
    }
}

/// Convert a `CREATETIERS` / `PC_CHOOSE_DOUBLE` [`TierRecipe`] into the
/// [`TierSlots`] layout shown by the F35 tier buttons.
///
/// The F35 form exposes two tier-1 buttons, so the result always uses the
/// binary (2×2×2) row-major layout; `tier0` is the `$IOUTPUTGUID` output
/// building. The recipe's `tier2_emitted` / `tier3_emitted` flags only affect
/// the XML serialization (`create_tier_data`), not the button texts.
pub fn tier_slots_from_recipe(tier0: &str, recipe: &TierRecipe) -> TierSlots {
    let mut slots = TierSlots::new(ChainMode::Binary);
    slots.tier0 = tier0.to_owned();
    for (x, branch) in recipe.branches.iter().enumerate().take(2) {
        place_tier_branch(&mut slots, x, branch);
    }
    slots
}

/// Pure description of one F35 `QUICKLOAD` picker invocation (fed to the F07
/// `QUICKFROMDICT` dialog through [`picker_support`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerPlan {
    /// `$TITLE0` caption of the F07 dialog (empty, like the other editor
    /// pickers).
    pub title0: String,
    /// `$TITLE1` caption (translated `"Choose"`).
    pub title1: String,
    /// List-cache filter (`#_pProducts`), or `None` when the candidates are
    /// supplied in memory (`candidates`).
    pub filter: Option<&'static str>,
    /// In-memory candidate GUIDs for the tier-2/3 chooser (`#_tChoose`
    /// equivalent). Empty when `filter` is `Some`.
    pub candidates: Vec<String>,
}

impl PickerPlan {
    /// `#_pProducts` picker (`$BTTIER0` 72533, `$BTTIER1_*` 72482 / 72498).
    pub fn products(lang: Lang) -> Self {
        Self {
            title0: String::new(),
            title1: translate(lang, "Choose"),
            filter: Some(PRODUCTS_PICKER_FILTER),
            candidates: Vec::new(),
        }
    }

    /// `#_tChoose` candidate picker (`$BTTIER2_*` / `$BTTIER3_*` 72509–72531).
    pub fn tier_choice(lang: Lang, candidates: Vec<String>) -> Self {
        Self {
            title0: String::new(),
            title1: translate(lang, "Choose"),
            filter: None,
            candidates,
        }
    }
}

/// Picker plan for `$BTTIER0` (`QUICKLOAD("", "#_pProducts", 2, 0, ...)`,
/// 72533): the product list, captions `("", "Choose")`.
pub fn plan_output_picker(lang: Lang) -> PickerPlan {
    PickerPlan::products(lang)
}

/// Picker plan for a tier button click:
///
/// * `$BTTIER1_1` / `$BTTIER1_2` → `#_pProducts` (72482 / 72498);
/// * `$BTTIER2_*` / `$BTTIER3_*` → the `$ODICTOUTPUTS` producer list that
///   contains the clicked building (`$TID = GUICtrlRead($NMSG)`), filtered by
///   `MODCHECKCOMPATIBILITY` (72509–72524; [`pc_choose_double`]). The source
///   wrote `_tChooseOriginal`/`_tChooseMODs` `xml.List` files and opened
///   `QUICKLOAD("", "#_tChoose", 1, 0, ...)` only when `$SPLIT[0] > 1`
///   (72524); the port returns `None` for zero/one candidates (no dialog, no
///   change) and otherwise hands the same GUIDs to the F07 picker in memory.
pub fn plan_tier_picker(
    lang: Lang,
    var: &str,
    current_guid: &str,
    index: &FactoryIndex,
    compatibility: &CompatibilityList,
    names: &NameMap,
) -> Option<PickerPlan> {
    let slot = tier_slot_for_var(var)?;
    if matches!(slot, TierSlot::Tier1(_)) {
        return Some(PickerPlan::products(lang));
    }
    let choice = pc_choose_double(
        index,
        current_guid,
        |guid| compatibility.is_compatible(guid),
        names,
    );
    if !choice.needs_choice {
        return None;
    }
    Some(PickerPlan::tier_choice(lang, choice.candidates))
}

/// Filter a production index like `DOREFRESH` (44448–44477) with
/// `MODCHECKCOMPATIBILITY(..., 0)`: an entry is dropped when its key or any
/// `;`-separated value token is in the unsupported list. Region strings are
/// untouched.
pub fn filter_factory_index(
    mut index: FactoryIndex,
    compatibility: &CompatibilityList,
) -> FactoryIndex {
    index.inputs.retain(|key, values| {
        compatibility.is_compatible(key)
            && values
                .iter()
                .all(|value| compatibility.is_compatible(value))
    });
    index.outputs.retain(|key, values| {
        compatibility.is_compatible(key)
            && values
                .iter()
                .all(|value| compatibility.is_compatible(value))
    });
    index
}

/// Load `$ODICTINPUTS` / `$ODICTOUTPUTS` from `Temp/inputs.cache` and
/// `Temp/outputs.cache` below `app_dir` (`DOREFRESH`, 44448–44477) and apply
/// the `$ODICTCOMPAT` filter ([`filter_factory_index`]). Missing or unreadable
/// files yield an empty index; nothing is written.
pub fn load_factory_index(app_dir: &Path, compatibility: &CompatibilityList) -> FactoryIndex {
    let temp = app_dir.join("Temp");
    let read = |name: &str| {
        fs::read(temp.join(name))
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    };
    let inputs = read("inputs.cache");
    let outputs = read("outputs.cache");
    let index = FactoryIndex::from_cache_text(&inputs, &outputs);
    filter_factory_index(index, compatibility)
}

/// `$ODICTCOMPAT`: GUIDs listed in `res/unsupported.guid` (44367–44371).
/// Missing or unreadable files yield an empty list.
fn load_compatibility(resources: &Resources) -> CompatibilityList {
    resources
        .res_file("unsupported.guid")
        .and_then(|path| CompatibilityList::load(&path).ok())
        .unwrap_or_default()
}

/// True for controls whose tooltips are set at runtime (`SETFARMFACTORYTIPS`,
/// `GETTIP`, tier preview); they get a placeholder tooltip so the native
/// tooltip control creates a tool that `update_tip` can update.
fn runtime_tip_var(var: &str) -> bool {
    menu_button_slot(var).is_some()
        || tier_button_var(var).is_some()
        || matches!(
            var,
            "$BTTIER0" | "$BTSWITCHLANG" | "$LBUILDMENULIST" | "$IOUTPUTAMOUNT" | "$BTDONATE"
        )
}

static MENU_SPECS_EN: OnceLock<Box<[ControlSpec]>> = OnceLock::new();
static MENU_SPECS_DE: OnceLock<Box<[ControlSpec]>> = OnceLock::new();

/// F35 control table, patched per GUI language:
///
/// * `$LBUILDMENULIST` gets the 7-column translated header
///   `"Menu|Mode|Object|GUID|Position|Mode|Fallback"` (`FARMCREATEBUILDMENU`
///   66413) instead of the stale 6-column Koda header (62773).
/// * `$FACTORYGUITOP` selects `top_menu_ger.bmp` for German and `top_menu.bmp`
///   otherwise (62732–62736).
/// * Runtime-tipped controls get the placeholder tooltip `" "` (deviation 4).
fn menu_specs(lang: Lang) -> &'static [ControlSpec] {
    let cell = match lang {
        Lang::German => &MENU_SPECS_DE,
        Lang::English => &MENU_SPECS_EN,
    };
    let specs: &'static [ControlSpec] = cell.get_or_init(|| build_menu_specs(lang));
    specs
}

fn build_menu_specs(lang: Lang) -> Box<[ControlSpec]> {
    let base = form_data_extra::form("F35").expect("generated F35 form spec");
    let header: &'static str = leak_str(translate(
        lang,
        "Menu|Mode|Object|GUID|Position|Mode|Fallback",
    ));
    let mut controls: Vec<ControlSpec> = base.controls.to_vec();
    for control in &mut controls {
        if control.kind == Kind::ListView && control.var == "$LBUILDMENULIST" {
            control.text_en = header;
            control.text_de = header;
        }
        if control.var == "$FACTORYGUITOP" {
            if lang == Lang::German {
                control.image = "top_menu_ger.bmp";
                control.images = &["top_menu_ger.bmp"];
            } else {
                control.image = "top_menu.bmp";
                control.images = &["top_menu.bmp"];
            }
        }
        if runtime_tip_var(control.var)
            && control.tooltip_en.is_empty()
            && control.tooltip_de.is_empty()
        {
            control.tooltip_en = " ";
            control.tooltip_de = " ";
        }
    }
    controls.into_boxed_slice()
}

// ---------------------------------------------------------------------------
// Requests / notices / target enums
// ---------------------------------------------------------------------------

/// How the F35 window was closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuClose {
    /// Enter pressed (convenience "OK": the list and state are returned).
    Accepted,
    /// Esc / `WM_CLOSE` / destroyed.
    Cancelled,
    /// `$DEFCANCEL` ("Exit", 65874–65876 / 72416–72419): in the original
    /// editors this exits ModTool; the standalone dialog returns this outcome.
    Exit,
}

/// The editor switch buttons of `CREATEDEFBUTTONS` (65821–65858).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuEditorTarget {
    /// `$DEFPRODUCT` — Product editor.
    Product,
    /// `$DEFFARM` — Farm editor.
    Farm,
    /// `$DEFFACTORY` — Factory editor.
    Factory,
    /// `$DEFITEM` — Item editor.
    Item,
    /// `$DEFVEHICLE` — Ship editor.
    Vehicle,
    /// `$DEFPUBLIC` — Public buildings editor.
    Public,
    /// `$DEFDOCKLANDS` — Docklands editor.
    Docklands,
    /// `$DEFRESEARCH` — Research editor.
    Research,
}

impl MenuEditorTarget {
    /// AutoIt control variable / label.
    pub const fn label(self) -> &'static str {
        match self {
            MenuEditorTarget::Product => "Product Editor",
            MenuEditorTarget::Farm => "Farm Editor",
            MenuEditorTarget::Factory => "Factory Editor",
            MenuEditorTarget::Item => "Item Editor",
            MenuEditorTarget::Vehicle => "Ship Editor",
            MenuEditorTarget::Public => "Public buildings",
            MenuEditorTarget::Docklands => "Docklands",
            MenuEditorTarget::Research => "Research",
        }
    }
}

fn def_button_target(var: &str) -> Option<MenuEditorTarget> {
    Some(match var {
        "$DEFPRODUCT" => MenuEditorTarget::Product,
        "$DEFFARM" => MenuEditorTarget::Farm,
        "$DEFFACTORY" => MenuEditorTarget::Factory,
        "$DEFITEM" => MenuEditorTarget::Item,
        "$DEFVEHICLE" => MenuEditorTarget::Vehicle,
        "$DEFPUBLIC" => MenuEditorTarget::Public,
        "$DEFDOCKLANDS" => MenuEditorTarget::Docklands,
        "$DEFRESEARCH" => MenuEditorTarget::Research,
        _ => return None,
    })
}

/// Tools context-menu / def-button targets (`$MTOOLSCONTEXT`, 65881–65900;
/// dispatch in `CHECKTRIGGERRADIO`/`CHECKGLOBALSWITCH` 52225–52251).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuTool {
    /// `$M_DEFCOMPOSE` — MOD Composer (`CREATEJOINGUI`).
    ModComposer,
    /// `$M_DEFMODMAN` — MOD Manager (`CREATEMODMANGUI`).
    ModManager,
    /// `$M_DEFFERTILITY` — global fertility (`CREATEFERTILITYGUI`).
    GlobalFertility,
    /// `$M_DEFGLOBAL` — start options (`CREATEGLOBALGUI`).
    StartOptions,
    /// `$M_DEFWORLDMAPPER` — session editor (`WORLDMAPPER`).
    SessionEditor,
    /// `$M_DEFGUIDMGR` — GUID correction (`CREATEGUIDMGR`).
    GuidCorrection,
    /// `$M_DEFEMERGENCY` — emergency trigger (`CREATEEMERGENCYGUI`).
    EmergencyTrigger,
    /// `$M_IGNOREMODS` — ignore mods (`CREATEIGNOREGUI`).
    IgnoreMods,
    /// `$M_DEFSPLITTER` — asset splitter (`CREATESPLITASSETSGUI`).
    AssetSplitter,
    /// `$M_DEFICONLIB` — create icon library (`GENICONLIB`).
    CreateIconLibrary,
    /// `$M_DEFSETTINGS` — ModTool configuration (`CREATEABOUTGUI`).
    ModToolConfiguration,
    /// `$M_DEFBUILDMENU` — build-menu tool (non-compiled item, 65898–65900).
    BuildMenuTool,
    /// `$DEFXMLSEARCH` — XML search (`FILTERXML`, 52223–52224).
    XmlSearch,
    /// `$DEFIMPORT` — import object (`IMPORTOBJECT`, 52219–52220).
    ImportObject,
    /// `$DEFEXPORT` — MOD Creator (`CREATEMOD`).
    ExportMod,
}

impl MenuTool {
    /// English menu label.
    pub const fn label(self) -> &'static str {
        match self {
            MenuTool::ModComposer => "MOD Composer",
            MenuTool::ModManager => "MOD Manager",
            MenuTool::GlobalFertility => "Global fertility",
            MenuTool::StartOptions => "Start options",
            MenuTool::SessionEditor => "Session editor",
            MenuTool::GuidCorrection => "GUID-Correction",
            MenuTool::EmergencyTrigger => "Emergency trigger",
            MenuTool::IgnoreMods => "Ignore mods",
            MenuTool::AssetSplitter => "Asset splitter",
            MenuTool::CreateIconLibrary => "Create icon library",
            MenuTool::ModToolConfiguration => "ModTool configuration",
            MenuTool::BuildMenuTool => "Build Menu",
            MenuTool::XmlSearch => "XML-Search",
            MenuTool::ImportObject => "Import",
            MenuTool::ExportMod => "MOD Creator",
        }
    }
}

fn tool_for_var(var: &str) -> Option<MenuTool> {
    Some(match var {
        "$M_DEFCOMPOSE" => MenuTool::ModComposer,
        "$M_DEFMODMAN" => MenuTool::ModManager,
        "$M_DEFFERTILITY" => MenuTool::GlobalFertility,
        "$M_DEFGLOBAL" => MenuTool::StartOptions,
        "$M_DEFWORLDMAPPER" => MenuTool::SessionEditor,
        "$M_DEFGUIDMGR" => MenuTool::GuidCorrection,
        "$M_DEFEMERGENCY" => MenuTool::EmergencyTrigger,
        "$M_IGNOREMODS" => MenuTool::IgnoreMods,
        "$M_DEFSPLITTER" => MenuTool::AssetSplitter,
        "$M_DEFICONLIB" => MenuTool::CreateIconLibrary,
        "$M_DEFSETTINGS" => MenuTool::ModToolConfiguration,
        "$M_DEFBUILDMENU" => MenuTool::BuildMenuTool,
        _ => return None,
    })
}

/// History context-menu actions (`$MHISTORYCONTEXT`, 65879–65880).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuHistoryAction {
    /// `$M_HIST_DEL` — "Delete all".
    DeleteAll,
    /// `$M_HIST_SHOW` — "Show list".
    ShowList,
}

/// Actions of the F35 window that need the caller (or the blocking wrapper):
/// help, About, pickers, editor/tool switches, fallback-position prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuRequest {
    /// `$BTHELP` / `$BTINFOREGION` — local help anchors `#buildmenu` /
    /// `#Region`.
    ShowHelp(HelpTarget),
    /// `$BTDONATE` — `CREATEABOUTGUI` (66895/71698/73007).
    OpenAbout,
    /// `$DEFPRODUCT`..`$DEFRESEARCH` — switch the host editor.
    SwitchEditor(MenuEditorTarget),
    /// Tools menu / `$DEFXMLSEARCH` / `$DEFIMPORT` / `$DEFEXPORT`.
    Tool(MenuTool),
    /// `$MHISTORYCONTEXT` items (dead menu in F35: `$BTFINDERCUR` is absent).
    History(MenuHistoryAction),
    /// `$BTTIER0` — `QUICKLOAD("", "#_pProducts", 2, 0, ...)` (72532–72544).
    /// The non-blocking core queues the request; the blocking
    /// [`open_menu_editor`] (or [`handle_request`]) opens the picker and
    /// applies the choice through [`MenuEditorDialog::set_output_object`].
    PickOutputObject,
    /// `$BTTIER1_*`..`$BTTIER3_*` — recipe tier pickers (72478–72531):
    /// tier-1 uses `#_pProducts`; tier-2/3 uses the compatible
    /// `$ODICTOUTPUTS` producer candidates (`#_tChoose`, see
    /// [`plan_tier_picker`]). The blocking wrapper applies the choice through
    /// [`MenuEditorDialog::set_tier_object`].
    PickTierObject {
        /// Tier button variable (`$BTTIER1_1`, ...).
        var: &'static str,
    },
    /// Double-click on `$LBUILDMENULIST` — `GETUSERVALUE("Enter fallback
    /// position", ...)` (71854–71868 / 72367–72381); answer with
    /// [`MenuEditorDialog::edit_row_fallback`].
    EditFallbackPosition {
        /// Row index in [`MenuEditorDialog::list`].
        row: usize,
    },
    /// `$BTSWITCHLANG` — the dialog rebuilt itself in `lang`.
    LanguageChanged(Lang),
    /// `$BTSWITCHGAMELANG` — dead control in the source.
    SwitchGameLanguage,
}

/// Former honest notice for the `$BTTIER0` output-object picker. Kept for API
/// compatibility; [`menu_request_notice`] no longer returns it because the
/// blocking wrapper opens the `#_pProducts` picker and applies the choice via
/// [`MenuEditorDialog::set_output_object`].
pub const PICK_OUTPUT_NOTICE: &str = "Output object picker (QUICKLOAD #_pProducts) is not wired to this standalone menu editor yet; use MenuEditorDialog::set_output_object with the chosen GUID.";
/// Former honest notice for the recipe tier pickers. Kept for API
/// compatibility; [`menu_request_notice`] no longer returns it because the
/// blocking wrapper opens the tier pickers (`#_pProducts` / `#_tChoose`
/// candidates) and applies the choice via
/// [`MenuEditorDialog::set_tier_object`].
pub const PICK_TIER_NOTICE: &str = "Recipe tier picker (QUICKLOAD #_pProducts) belongs to the Factory editor and is not wired to this standalone menu editor.";
/// Honest notice for `$BTSWITCHGAMELANG`.
pub const SWITCH_GAME_LANGUAGE_NOTICE: &str = "Switching the game language ($BTSWITCHGAMELANG) is handled by the host application and not wired to this standalone menu editor.";
/// Honest notice for `$MHISTORYCONTEXT`.
pub const HISTORY_NOTICE: &str = "History actions (CHECKHISTORY) are handled by the host editor and not wired to this standalone menu editor.";

/// Honest notice for an editor switch button.
pub fn switch_editor_notice(target: MenuEditorTarget) -> String {
    format!(
        "Switching to the {} ({}) is handled by the host application and not wired to this standalone menu editor.",
        target.label(),
        def_button_var_for_target(target)
    )
}

const fn def_button_var_for_target(target: MenuEditorTarget) -> &'static str {
    match target {
        MenuEditorTarget::Product => "$DEFPRODUCT",
        MenuEditorTarget::Farm => "$DEFFARM",
        MenuEditorTarget::Factory => "$DEFFACTORY",
        MenuEditorTarget::Item => "$DEFITEM",
        MenuEditorTarget::Vehicle => "$DEFVEHICLE",
        MenuEditorTarget::Public => "$DEFPUBLIC",
        MenuEditorTarget::Docklands => "$DEFDOCKLANDS",
        MenuEditorTarget::Research => "$DEFRESEARCH",
    }
}

/// Honest notice for a tools-menu / def-button target.
pub fn tool_notice(tool: MenuTool) -> String {
    format!(
        "{} is handled by the host editor and not wired to this standalone menu editor.",
        tool.label()
    )
}

/// Honest notice for an F35 request the standalone wrapper cannot execute
/// itself; `None` for requests the wrapper handles (help, About, fallback
/// prompt, language notification and the QuickLoad pickers
/// [`MenuRequest::PickOutputObject`] / [`MenuRequest::PickTierObject`]).
pub fn menu_request_notice(request: &MenuRequest) -> Option<String> {
    match request {
        MenuRequest::SwitchGameLanguage => Some(SWITCH_GAME_LANGUAGE_NOTICE.to_owned()),
        MenuRequest::SwitchEditor(target) => Some(switch_editor_notice(*target)),
        MenuRequest::Tool(tool) => Some(tool_notice(*tool)),
        MenuRequest::History(_) => Some(HISTORY_NOTICE.to_owned()),
        MenuRequest::ShowHelp(_)
        | MenuRequest::OpenAbout
        | MenuRequest::PickOutputObject
        | MenuRequest::PickTierObject { .. }
        | MenuRequest::EditFallbackPosition { .. }
        | MenuRequest::LanguageChanged(_) => None,
    }
}

// ---------------------------------------------------------------------------
// Default icon table (`$ODICTICONS` replacement)
// ---------------------------------------------------------------------------

/// Fallback `IconTable` for [`MenuEditorDialog`] when no original icon cache
/// is supplied: every `<Building>` GUID of the merged build-menu database
/// (`EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml`) and of the
/// per-menu wrappers under `EditorFiles/_lGlobalBuildMenu/all/` is marked as
/// icon-bearing (so `LOADMENU`'s `ICONFORID(id) = id` filter keeps every
/// entry of the shipped database). Pass an explicit `icons` table to
/// reproduce the original filter for a specific icon library.
pub fn default_icon_table(layout: &BuildMenuLayout) -> IconTable {
    let mut icons = IconTable::new();
    collect_menu_buildings(&layout.build_menu_path(), &mut icons);
    if icons.is_empty() {
        // No merged database (or no buildings found): scan the per-menu
        // wrappers under `EditorFiles/_lGlobalBuildMenu/all/`.
        if let Ok(entries) = fs::read_dir(layout.build_menu_all_dir()) {
            let mut files: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_file())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
                })
                .collect();
            files.sort();
            for file in files {
                collect_menu_buildings(&file, &mut icons);
            }
        }
    }
    icons
}

fn collect_menu_buildings(path: &Path, icons: &mut IconTable) {
    let Ok(bytes) = fs::read(path) else { return };
    let Ok(document) = Document::parse_bytes(&bytes) else {
        return;
    };
    if !document.is_well_formed() {
        return;
    }
    for building in document.descendants_named(document.root(), "Building") {
        if let Some(text) = document.text_content(building) {
            let guid = text.trim();
            if !guid.is_empty() {
                icons.insert(guid, "auto");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Parameters / dialog core
// ---------------------------------------------------------------------------

/// Parameters of [`MenuEditorDialog::open`].
pub struct MenuEditorParams<'a> {
    /// Owner window.
    pub parent: HWND,
    /// GUI language of the window.
    pub lang: Lang,
    /// Resource discovery (`res/` bitmaps).
    pub resources: &'a Resources,
    /// Filesystem roots (`app_dir`, `mods_root`, sorter, base GUID, texts).
    pub layout: BuildMenuLayout,
    /// `TEXTFORID` dictionary.
    pub texts: GameTexts,
    /// `$ODICTICONS` icon filter for `LOADMENU`; `None` →
    /// [`default_icon_table`].
    pub icons: Option<&'a IconTable>,
    /// `$IGUID` equivalent: the object inserted into host menus and used for
    /// `MENUSUSING` seeding / export.
    pub current_object: String,
    /// Initial `$IOUTPUTGUID` output selection (`$BTTIER0`).
    pub output_object: Option<String>,
    /// Explicit initial host menu (`$IBUILDMENUGUID`); `None` → first seeded
    /// list row, else [`DEFAULT_HOST_MENU`].
    pub menu_id: Option<String>,
}

/// Non-blocking core of the F35 `CREATEMENUGUI` build-menu editor.
pub struct MenuEditorDialog {
    pub form: NativeForm,
    pub lang: Lang,
    parent: HWND,
    resources: Resources,
    /// Filesystem roots (`$GG...`/`$APPSOURCE` equivalents).
    pub layout: BuildMenuLayout,
    assets: AssetFiles,
    icons: IconTable,
    texts: GameTexts,
    names: NameTable,
    /// Preview model (`LOADMENU` + `UPDATEMENUPREVIEW` + `CHECKBUILDMENU`).
    pub editor: BuildMenuEditor,
    /// `$LBUILDMENULIST` rows (`BuildMenuList`).
    pub list: BuildMenuList,
    /// `$IGUID` equivalent (object inserted into the host menus).
    pub current_object: String,
    /// `$IOUTPUTGUID` output selection (`$BTTIER0`).
    pub output_object: String,
    /// `$IBUILDMENUGUID` current host menu.
    pub build_menu_guid: String,
    /// `$HLASTBUTTON` last clicked preview button GUID.
    pub last_button_guid: String,
    /// Production chain preview shown on the `$BTTIER*` buttons.
    pub tier_slots: Option<TierSlots>,
    /// `$ODICTINPUTS` / `$ODICTOUTPUTS` production index used by the
    /// tier-2/3 pickers and `CREATETIERS` rebuilds (built by
    /// [`load_factory_index`], replaceable through [`Self::set_factory_index`]).
    factory_index: FactoryIndex,
    /// `$ODICTCOMPAT` unsupported GUID list (`MODCHECKCOMPATIBILITY`).
    compatibility: CompatibilityList,
    /// `$IINPUTGUID1` / `$IINPUTGUID2` for `CREATETIERS` (`49040–49199`).
    tier_inputs: [String; 2],
    /// Canned picker result for tests (consumed once by [`handle_request`]).
    picker_seam: Option<String>,
    /// In-process native F49 `INFOBOX` help panel (`$BTHELP` →
    /// `#buildmenu`, `$BTINFOREGION` → `#Region`). Lazily opened/reused by
    /// [`Self::show_help_target`] and routed through
    /// [`crate::html_ui::dispatch_info_box`] in [`Self::handle_event`].
    help_panel: Option<crate::html_ui::HtmlPanel>,
    pub done: bool,
    pub close_reason: MenuClose,
    /// Result of the last successful [`Self::export_xml`].
    pub last_export: Option<MenuExportReport>,
    requests: VecDeque<MenuRequest>,
    notices: Vec<String>,
}

impl MenuEditorDialog {
    /// Create the F35 form, seed the build-menu list, resolve the initial
    /// host menu and render preview/output/tier buttons.
    pub fn open(params: MenuEditorParams<'_>) -> Result<Self, String> {
        let spec = form_data_extra::form("F35")
            .ok_or_else(|| "generated F35 (CREATEMENUGUI) form spec is missing".to_owned())?;
        let form = NativeForm::create(
            &spec.window,
            menu_specs(params.lang),
            spec.menus,
            params.resources,
            params.lang,
            CreateOptions {
                position: None,
                owner: Some(params.parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(centering_offset(spec.window.width, spec.window.height)),
            },
        )?;
        let assets = params.layout.default_assets();
        let icons = match params.icons {
            Some(icons) => icons.clone(),
            None => default_icon_table(&params.layout),
        };
        let compatibility = load_compatibility(params.resources);
        let factory_index = load_factory_index(&params.layout.app_dir, &compatibility);
        let mut dialog = Self {
            form,
            lang: params.lang,
            parent: params.parent,
            resources: params.resources.clone(),
            layout: params.layout,
            assets,
            icons,
            texts: params.texts,
            names: NameTable::new(),
            editor: BuildMenuEditor::new(),
            list: BuildMenuList::new(),
            current_object: params.current_object.trim().to_owned(),
            output_object: String::new(),
            build_menu_guid: String::new(),
            last_button_guid: String::new(),
            tier_slots: None,
            factory_index,
            compatibility,
            tier_inputs: [String::new(), String::new()],
            picker_seam: None,
            help_panel: None,
            done: false,
            close_reason: MenuClose::Cancelled,
            last_export: None,
            requests: VecDeque::new(),
            notices: Vec::new(),
        };
        dialog.editor.current_object = dialog.current_object.clone();
        dialog.setup_columns();
        dialog.apply_shared_tips();
        if !dialog.current_object.is_empty() {
            dialog.seed_list_from_menus_using();
        }
        if let Some(output) = params
            .output_object
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let output = output.to_owned();
            dialog.set_output_object(&output);
        }
        // Fill `$LBUILDMENULIST` before selecting its first row.
        dialog.sync_list_view();
        let explicit_menu = params
            .menu_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        match explicit_menu {
            Some(menu_id) => {
                dialog.load_host_menu(&menu_id);
            }
            None if !dialog.list.rows.is_empty() => {
                dialog.form.listview_select("$LBUILDMENULIST", 0);
                dialog.activate_list_row(0);
            }
            None => {
                dialog.load_host_menu(DEFAULT_HOST_MENU);
            }
        }
        dialog.render();
        dialog.form.show();
        Ok(dialog)
    }

    /// Drain queued requests (for custom modal loops / tests).
    pub fn take_requests(&mut self) -> Vec<MenuRequest> {
        self.requests.drain(..).collect()
    }

    /// Drain honest notices.
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// Current preview page (`MenuPreview` data of `UPDATEMENUPREVIEW`).
    pub fn preview(&self) -> modtool_features::buildmenu::MenuPreview {
        self.editor.preview()
    }

    /// List cell values of one row (`Menu|Mode|Object|GUID|Position|Mode|
    /// Fallback`).
    pub fn row_cells(&self, row: usize) -> Option<[String; 7]> {
        self.list.rows.get(row).map(|row| {
            [
                row.menu_name.clone(),
                row.position_label.clone(),
                row.object_name.clone(),
                row.menu_id.clone(),
                row.position_id.clone(),
                row.mode.flag().to_string(),
                row.emergency_position.to_string(),
            ]
        })
    }

    fn mode_labels(&self) -> ModeLabels {
        ModeLabels {
            before: translate(self.lang, "before"),
            after: translate(self.lang, "after"),
            replace: translate(self.lang, "replace"),
        }
    }

    /// Apply `BUILDMENUCOLUMNCORRECT` (62947–62955): seven column widths
    /// `[120, 62, 132, 84, 70, 0, 80]`, plus the text colour 16384
    /// (`GUICtrlSetColor($LBUILDMENULIST, 16384)`, 62775).
    fn setup_columns(&self) {
        for (index, width) in BUILD_MENU_COLUMN_WIDTHS.iter().enumerate() {
            self.form
                .listview_set_column_width("$LBUILDMENULIST", index, *width as i32);
        }
        if let Some(hwnd) = self.form.hwnd_by_var("$LBUILDMENULIST") {
            const LVM_SETTEXTCOLOR: u32 = 0x1024;
            unsafe {
                SendMessageW(hwnd, LVM_SETTEXTCOLOR, 0, LIST_TEXT_COLOR);
            }
        }
    }

    /// Shared widget tooltips from `SETFARMFACTORYTIPS` (57491/57493/57542/
    /// 57545) and `SETSTANDARDTIPS` (57493).
    fn apply_shared_tips(&self) {
        self.form.update_tip(
            "$BTSWITCHLANG",
            &translate(self.lang, "Switch GUI languages"),
        );
        self.form.update_tip(
            "$LBUILDMENULIST",
            &translate(self.lang, "ONLY entries in this list are active"),
        );
        self.form
            .update_tip("$IOUTPUTAMOUNT", &translate(self.lang, "Amount per cycle"));
        self.form
            .update_tip("$BTDONATE", &translate(self.lang, "ModTool configuration"));
    }

    fn cache_name(&mut self, guid: &str) {
        let guid = guid.trim();
        if guid.is_empty() || guid == "0" || self.names.get(guid).is_some() {
            return;
        }
        let text = self.texts.text_for_id(guid);
        if !text.is_empty() && text != guid && text != "0" {
            self.names.insert(guid, text);
        }
    }

    fn cache_names_local(&mut self, guids: &[String]) {
        for guid in guids {
            self.cache_name(guid);
        }
    }

    /// `TEXTFORID` through the cached [`NameTable`] with a `GameTexts`
    /// fallback for GUIDs not cached yet.
    fn name_of(&self, guid: &str) -> String {
        let guid = guid.trim();
        if guid.is_empty() {
            return String::new();
        }
        if self.names.get(guid).is_some() {
            self.names.text_for_id(guid)
        } else {
            self.texts.text_for_id(guid)
        }
    }

    /// `GETTIP($ID)` (67202–67211): name, template, GUID + `(Mod)` /
    /// `(Original)`.
    fn tip_for(&self, guid: &str) -> String {
        let guid = guid.trim();
        if guid.is_empty() {
            return String::new();
        }
        let name = self.name_of(guid);
        let template = self
            .assets
            .template(guid)
            .ok()
            .flatten()
            .unwrap_or_default();
        let kind = if guid_number(guid) >= u64::from(self.layout.base_guid_lowest) {
            "Mod"
        } else {
            "Original"
        };
        format!("{name}\r\n{template}\r\n{guid} ({kind})")
    }

    fn load_menu_items(&self, menu_id: &str) -> Result<Vec<String>, BuildMenuError> {
        let menu_id = menu_id.trim();
        if menu_id.is_empty() {
            return Ok(Vec::new());
        }
        let database = self.layout.build_menu_path();
        let items = load_menu_from_db(&database, menu_id, &self.icons)?;
        if !items.is_empty() || database.exists() {
            return Ok(items);
        }
        // No merged database: fall back to the per-menu wrapper file.
        if let Some(file) = self.assets.resolve(menu_id) {
            return load_menu_from_db(&file, menu_id, &self.icons);
        }
        Ok(items)
    }

    /// `MENUSUSING($IGUID)` seeding (`CHECKBUILDMENU` seed rows, 60321–60331):
    /// one `replace` row per host menu that already contains the current
    /// object.
    fn seed_list_from_menus_using(&mut self) {
        let object = self.current_object.clone();
        self.cache_name(&object);
        let menus = match menus_using(&self.layout, &self.assets, &object) {
            Ok(menus) => menus,
            Err(error) => {
                self.notices
                    .push(format!("MENUSUSING({object}) failed: {error}"));
                Vec::new()
            }
        };
        if menus.is_empty() {
            return;
        }
        self.cache_names_local(&menus);
        let labels = self.mode_labels();
        self.list = BuildMenuList::from_menus_using(&menus, &object, &self.names, &labels);
    }

    /// `LOADMENU` + reset selection/page (66902–66915, `CHECKBUILDMENU`
    /// 67527–67539 without a list row): load `menu_id` into the preview.
    pub fn load_host_menu(&mut self, menu_id: &str) -> modtool_features::buildmenu::MenuPreview {
        let menu_id = menu_id.trim().to_owned();
        let items = match self.load_menu_items(&menu_id) {
            Ok(items) => items,
            Err(error) => {
                self.notices
                    .push(format!("Loading build menu {menu_id:?} failed: {error}"));
                Vec::new()
            }
        };
        self.cache_name(&menu_id);
        self.cache_names_local(&items);
        self.editor.set_loaded_menu(&menu_id, items);
        self.build_menu_guid = menu_id;
        let preview = self.editor.preview();
        self.render();
        preview
    }

    /// Re-load the current host menu from the database without refreshing the
    /// merged database first (`UPDATEMENUPREVIEW()` with no arguments).
    pub fn reload_preview(&mut self) -> modtool_features::buildmenu::MenuPreview {
        let menu_id = if self.build_menu_guid.is_empty() {
            self.editor.menu_id.clone()
        } else {
            self.build_menu_guid.clone()
        };
        if menu_id.is_empty() {
            self.render();
            self.editor.preview()
        } else {
            self.load_host_menu(&menu_id)
        }
    }

    /// `BTREFRESHMENU` (67606–67608): `UPDATEBUILDMENUS()` then reload the
    /// preview. Writes the working database below `layout.app_dir`.
    pub fn refresh_menus(&mut self) -> Result<UpdateBuildMenusReport, BuildMenuError> {
        let report = update_build_menus(&self.layout, &UpdateBuildMenusOptions::default())?;
        self.reload_preview();
        Ok(report)
    }

    /// Activate a `$LBUILDMENULIST` row: apply its insert mode, load its host
    /// menu, select the row's position GUID and centre the page
    /// (`CHECKBUILDMENU` 67527–67539, `SETBUILDMENUPOS` 60619–60638,
    /// `MENUSHOWSELECTED` 67176–67198).
    fn activate_list_row(&mut self, index: usize) -> bool {
        let Some(row) = self.list.rows.get(index).cloned() else {
            return false;
        };
        let items = match self.load_menu_items(&row.menu_id) {
            Ok(items) => items,
            Err(error) => {
                self.notices.push(format!(
                    "Loading build menu {:?} failed: {error}",
                    row.menu_id
                ));
                Vec::new()
            }
        };
        self.cache_name(&row.menu_id);
        self.cache_names_local(&items);
        self.editor.mode = row.mode;
        self.editor.set_loaded_menu(&row.menu_id, items);
        self.editor.select_by_guid(&row.position_id);
        self.editor.show_selected();
        self.build_menu_guid = row.menu_id;
        self.render();
        true
    }

    fn on_list_selection_changed(&mut self) {
        match self.form.listview_selected("$LBUILDMENULIST") {
            Some(index) => {
                self.activate_list_row(index);
            }
            None => {
                let menu_id = if self.build_menu_guid.is_empty() {
                    self.editor.menu_id.clone()
                } else {
                    self.build_menu_guid.clone()
                };
                if !menu_id.is_empty() {
                    self.load_host_menu(&menu_id);
                }
            }
        }
    }

    fn sync_list_view(&mut self) {
        let selected = self.form.listview_selected("$LBUILDMENULIST");
        self.form.listview_clear("$LBUILDMENULIST");
        let rows: Vec<[String; 7]> = (0..self.list.rows.len())
            .filter_map(|index| self.row_cells(index))
            .collect();
        let count = rows.len();
        for cells in &rows {
            self.form.listview_add_row("$LBUILDMENULIST", cells);
        }
        if let Some(index) = selected
            && index < count
        {
            self.form.listview_select("$LBUILDMENULIST", index);
        }
    }

    fn render_preview(&mut self) {
        let preview = self.editor.preview();
        self.build_menu_guid = preview.menu_id.clone();
        for (index, entry) in preview.slots.iter().enumerate() {
            let slot = index + 1;
            let var = format!("$MENUARR[{slot}]");
            let marker = format!("$MENUMARKERARR[{slot}]");
            if entry.guid.is_empty() {
                self.form.set_text(&var, "");
                self.form
                    .set_image(&var, &self.resources, DEFAULT_BUTTON_BACK);
                self.form.update_tip(&var, "");
            } else {
                let tip = self.tip_for(&entry.guid);
                self.form.set_text(&var, &entry.guid);
                self.form.set_image(&var, &self.resources, BUTTON_FACE);
                self.form.update_tip(&var, &tip);
            }
            self.form
                .set_visible_var(&marker, preview.marker_position == Some(slot));
        }
        let prev = preview.can_page_prev;
        let next = preview.can_page_next;
        self.form.set_image(
            "$BTPREVMENU",
            &self.resources,
            if prev {
                "bt_arr_left.bmp"
            } else {
                "bt_arr_left_d.bmp"
            },
        );
        self.form.set_image(
            "$BTNEXTMENU",
            &self.resources,
            if next {
                "bt_arr_right.bmp"
            } else {
                "bt_arr_right_d.bmp"
            },
        );
    }

    fn render_output(&mut self) {
        let output = self.output_object.clone();
        self.form.set_text("$IOUTPUTGUID", &output);
        self.form.set_text("$BTTIER0", &output);
        if output.is_empty() {
            self.form
                .set_image("$BTTIER0", &self.resources, DEFAULT_BUTTON_BACK);
            self.form.update_tip("$BTTIER0", "");
        } else {
            let tip = self.tip_for(&output);
            self.form
                .set_image("$BTTIER0", &self.resources, BUTTON_FACE);
            self.form.update_tip("$BTTIER0", &tip);
        }
    }

    fn render_tiers(&mut self) {
        let guids: [String; 14] = match &self.tier_slots {
            Some(slots) => tier_guids(slots),
            None => std::array::from_fn(|_| String::new()),
        };
        for (index, var) in TIER_VARS.iter().enumerate() {
            let guid = guids[index].clone();
            if guid.is_empty() {
                self.form.set_text(var, "");
                self.form
                    .set_image(var, &self.resources, DEFAULT_BUTTON_BACK);
                self.form.update_tip(var, "");
            } else {
                let tip = self.tip_for(&guid);
                self.form.set_text(var, &guid);
                self.form.set_image(var, &self.resources, BUTTON_FACE);
                self.form.update_tip(var, &tip);
            }
        }
    }

    /// Render preview, output button, tier buttons and hidden state inputs.
    fn render(&mut self) {
        self.render_preview();
        self.render_output();
        self.render_tiers();
        self.form.set_text("$IBUILDMENUGUID", &self.build_menu_guid);
        self.form.set_text("$HLASTBUTTON", &self.last_button_guid);
    }

    /// `$MENUARR[i]` click (`CHECKBUILDMENU` 67576–67586): remember the
    /// button GUID in `$HLASTBUTTON` and select the item in the preview.
    pub fn select_slot(&mut self, slot: usize) -> Option<String> {
        if !(1..=BUILD_MENU_BUTTONS).contains(&slot) {
            return None;
        }
        let guid = self.form.text(&format!("$MENUARR[{slot}]"));
        if guid.is_empty() {
            self.last_button_guid.clear();
            self.form.set_text("$HLASTBUTTON", "");
            return None;
        }
        self.editor.select_by_guid(&guid);
        self.last_button_guid = guid.clone();
        self.form.set_text("$HLASTBUTTON", &guid);
        self.render();
        Some(guid)
    }

    /// `$BTPREVMENU` / `$BTNEXTMENU` (67541–67575): move the 15-slot page.
    pub fn page_preview(&mut self, delta: i32) -> modtool_features::buildmenu::MenuPreview {
        let preview = self.editor.page_by(delta);
        self.render();
        preview
    }

    /// `SETBUILDMENUPOS` / `CMENUPOSITION` (67652–67677): set the insert mode
    /// (before / after / replace) and re-render the preview.
    pub fn set_insert_mode(&mut self, mode: InsertMode) {
        self.editor.mode = mode;
        self.render();
    }

    /// `PICMENUMODE` cycle: before → after → replace → before.
    pub fn cycle_insert_mode(&mut self) -> InsertMode {
        let mode = self.editor.cycle_mode();
        self.render();
        mode
    }

    /// `CBUILDMENUMODE` (67594–67603): show/hide the inserted object in the
    /// preview.
    pub fn set_insert_enabled(&mut self, enabled: bool) {
        self.editor.set_insert_enabled(enabled);
        self.render();
    }

    /// `$BTTIER0` picker result (72532–72544): set `$IOUTPUTGUID` and the
    /// output button, default `$IOUTPUTAMOUNT` to 1 when 0/empty, load the
    /// production-chain tier preview and, when no editor object was supplied,
    /// use the output as the object inserted into menus. An empty string
    /// clears the output (`GUIHANDLERCLICK` 52710–52713).
    ///
    /// The blocking wrapper feeds the `#_pProducts` picker result here
    /// (`QUICKLOAD("", "#_pProducts", 2, 0, ...)`). F35 has no `$IOUTPUTMAX`
    /// control (`72541–72542`) and no `$MAINFACTORYCHECK` (`FIXMAINFACTORY`,
    /// `72543`) so those two source steps are not applied.
    pub fn set_output_object(&mut self, guid: &str) -> bool {
        let guid = guid.trim();
        if guid.is_empty() {
            self.output_object.clear();
            self.tier_slots = None;
            self.tier_inputs = [String::new(), String::new()];
            self.render();
            return false;
        }
        if !guid.bytes().all(|byte| byte.is_ascii_digit()) {
            self.notices
                .push(format!("Invalid output object GUID {guid:?}."));
            return false;
        }
        let guid = guid.to_owned();
        self.output_object = guid.clone();
        self.cache_name(&guid);
        if self
            .form
            .text("$IOUTPUTAMOUNT")
            .trim()
            .parse::<i64>()
            .unwrap_or(0)
            == 0
        {
            self.form.set_text("$IOUTPUTAMOUNT", "1");
        }
        if self.current_object.is_empty() {
            self.current_object = guid.clone();
            self.editor.current_object = guid;
        }
        self.load_tier_preview();
        self.render();
        true
    }

    fn load_tier_preview(&mut self) {
        self.tier_slots = None;
        self.tier_inputs = [String::new(), String::new()];
        let output = self.output_object.clone();
        if output.is_empty() {
            return;
        }
        let chain_guid = production_chains_for_building(&self.layout, &self.assets, &output, None)
            .ok()
            .and_then(|chains| chains.into_iter().next());
        let outcome = match chain_guid {
            Some(chain) => new_prodchain_load(&self.assets, &chain).ok(),
            None => new_prodchain_load(&self.assets, &output)
                .ok()
                .filter(|outcome| outcome.loaded_guid.is_some()),
        };
        let Some(outcome) = outcome else {
            return;
        };
        if outcome.loaded_guid.is_none() {
            return;
        }
        let mut guids: Vec<String> = Vec::new();
        guids.push(outcome.slots.tier0.clone());
        guids.extend(outcome.slots.tier1.iter().cloned());
        guids.extend(outcome.slots.tier2.iter().cloned());
        guids.extend(outcome.slots.tier3.iter().cloned());
        self.cache_names_local(&guids);
        self.tier_slots = Some(outcome.slots);
        self.seed_tier_inputs_from_slots();
    }

    /// Production index used by the tier pickers (`$ODICTOUTPUTS` /
    /// `$ODICTINPUTS`, see [`load_factory_index`]).
    pub fn factory_index(&self) -> &FactoryIndex {
        &self.factory_index
    }

    /// Replace the production index (for example from a live `DOREFRESH`
    /// cache or test fixture) and recover `$IINPUTGUID1/2` from the current
    /// chain preview.
    pub fn set_factory_index(&mut self, index: FactoryIndex) {
        self.factory_index = index;
        self.seed_tier_inputs_from_slots();
    }

    /// Compatibility list (`$ODICTCOMPAT`) used to filter tier-2/3 candidates
    /// (`MODCHECKCOMPATIBILITY`, 44680–44686).
    pub fn compatibility(&self) -> &CompatibilityList {
        &self.compatibility
    }

    /// Replace the compatibility list (`$ODICTCOMPAT`).
    pub fn set_compatibility(&mut self, compatibility: CompatibilityList) {
        self.compatibility = compatibility;
    }

    /// Current `$IINPUTGUID1` / `$IINPUTGUID2` values used by the
    /// `CREATETIERS` rebuild.
    pub fn tier_inputs(&self) -> [&str; 2] {
        [self.tier_inputs[0].as_str(), self.tier_inputs[1].as_str()]
    }

    /// Current GUID shown on a tier button (`GUICtrlRead($BTTIER*)`).
    pub fn tier_button_guid(&self, var: &str) -> String {
        let Some(slot) = tier_slot_for_var(var) else {
            return String::new();
        };
        match &self.tier_slots {
            Some(slots) => slot.get(slots).to_owned(),
            None => self.form.text(var),
        }
    }

    /// Pure picker plan for a tier button click (see [`plan_tier_picker`]).
    pub fn tier_picker_plan(&self, var: &str) -> Option<PickerPlan> {
        let current = self.tier_button_guid(var);
        let names = NameMap::new();
        plan_tier_picker(
            self.lang,
            var,
            &current,
            &self.factory_index,
            &self.compatibility,
            &names,
        )
    }

    fn index_is_empty(&self) -> bool {
        self.factory_index.outputs.is_empty() && self.factory_index.inputs.is_empty()
    }

    /// Recover `$IINPUTGUID1/2` from the loaded chain's tier-1 buildings using
    /// the production index (`$ODICTOUTPUTS`), so a later `CREATETIERS`
    /// rebuild keeps the other branch.
    fn seed_tier_inputs_from_slots(&mut self) {
        let mut inputs = [String::new(), String::new()];
        if let Some(slots) = &self.tier_slots {
            for (index, building) in [slots.tier1[0].trim(), slots.tier1[1].trim()]
                .into_iter()
                .enumerate()
            {
                if building.is_empty() {
                    continue;
                }
                if let Some((product, _)) =
                    self.factory_index.outputs.iter().find(|(_, producers)| {
                        producers.iter().any(|producer| producer == building)
                    })
                {
                    inputs[index] = product.clone();
                }
            }
        }
        self.tier_inputs = inputs;
    }

    /// Apply a tier picker result to the button `var`:
    ///
    /// * `$BTTIER1_1` / `$BTTIER1_2` (`72482` / `72498`): store the picked
    ///   product as `$IINPUTGUID1/2`. When [`Self::factory_index`] has entries
    ///   this reproduces `CREATETIERS` (`49040–49199`): `GETOUTPUT` resolves
    ///   the producer building for both inputs, the producer fills the tier-1
    ///   slot and its `$ODICTINPUTS` / `$ODICTOUTPUTS` tree fills tiers 2/3.
    ///   Without a production index the selected GUID is stored directly in
    ///   the tier-1 slot (deviation: no `$ODICTOUTPUTS` to resolve it).
    /// * `$BTTIER2_*` / `$BTTIER3_*` (`72528–72530`): write the chosen
    ///   building into the clicked slot only.
    ///
    /// Empty input clears the slot (`GUIHANDLERCLICK` 52613–52631 clears the
    /// hidden inputs; a cleared tier-1 input rebuilds via `CREATETIERS` when
    /// an index is loaded). Non-numeric GUIDs are rejected with a notice.
    pub fn set_tier_object(&mut self, var: &str, guid: &str) -> bool {
        let Some(slot) = tier_slot_for_var(var) else {
            return false;
        };
        let guid = guid.trim();
        let tier1_index = match slot {
            TierSlot::Tier1(index) => Some(index),
            _ => None,
        };
        if guid.is_empty() {
            if let Some(index) = tier1_index {
                self.tier_inputs[index].clear();
                if !self.index_is_empty() {
                    self.rebuild_tiers_from_index();
                    return false;
                }
            }
            if let Some(slots) = self.tier_slots.as_mut() {
                slot.set(slots, "");
            }
            self.render_tiers();
            return false;
        }
        if !guid.bytes().all(|byte| byte.is_ascii_digit()) {
            self.notices
                .push(format!("Invalid tier object GUID {guid:?}."));
            return false;
        }
        self.cache_name(guid);
        if let Some(index) = tier1_index {
            if self.index_is_empty() {
                let slots = self
                    .tier_slots
                    .get_or_insert_with(|| TierSlots::new(ChainMode::Binary));
                slot.set(slots, guid);
                self.render_tiers();
            } else {
                self.tier_inputs[index] = guid.to_owned();
                self.rebuild_tiers_from_index();
            }
            return true;
        }
        let slots = self
            .tier_slots
            .get_or_insert_with(|| TierSlots::new(ChainMode::Binary));
        slot.set(slots, guid);
        self.render_tiers();
        true
    }

    /// `CREATETIERS` data + button refresh (`49040–49199`) from the current
    /// `$IINPUTGUID1/2` and production index.
    ///
    /// `create_tiers` packs only the resolvable inputs into
    /// `TierRecipe::branches`, so the branches are placed back into their
    /// `$IINPUTGUID1` / `$IINPUTGUID2` column (`$BTTIER1_1` / `$BTTIER1_2`)
    /// here — a lone second input stays in column 2 like the original.
    fn rebuild_tiers_from_index(&mut self) {
        let outcome = create_tiers(
            &self.factory_index,
            &self.tier_inputs[0],
            &self.tier_inputs[1],
            &ChainSelection::default(),
        );
        let mut slots = TierSlots::new(ChainMode::Binary);
        slots.tier0 = self.output_object.clone();
        let mut branches = outcome.recipe.branches.iter();
        for (x, input) in self.tier_inputs.iter().enumerate() {
            if !self.factory_index.outputs.contains_key(input) {
                continue;
            }
            let Some(branch) = branches.next() else {
                break;
            };
            place_tier_branch(&mut slots, x, branch);
        }
        let mut guids: Vec<String> = Vec::new();
        guids.push(slots.tier0.clone());
        guids.extend(slots.tier1.iter().cloned());
        guids.extend(slots.tier2.iter().cloned());
        guids.extend(slots.tier3.iter().cloned());
        self.cache_names_local(&guids);
        self.tier_slots = Some(slots);
        self.render_tiers();
    }

    /// Test/evidence instrumentation: canned result for the next
    /// [`handle_request`] picker call (consumed once, like `PickerSeam`).
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam = Some(guid.to_owned());
    }

    /// `BTADDBUILDMENU` (67609–67638): add the current preview selection to
    /// `$LBUILDMENULIST` (replacing an existing row for the same host menu).
    pub fn add_selection_to_list(&mut self) -> bool {
        let labels = self.mode_labels();
        let menu_id = self.editor.menu_id.clone();
        self.cache_name(&menu_id);
        let selected_guid = self.editor.selected_index.and_then(|index| {
            self.editor
                .loaded_menu
                .get(index.saturating_sub(1))
                .cloned()
        });
        if let Some(guid) = selected_guid {
            self.cache_name(&guid);
        }
        let current = self.current_object.clone();
        self.cache_name(&current);
        let added = self
            .editor
            .add_to_list(&mut self.list, &self.names, &labels);
        if added {
            self.sync_list_view();
        }
        added
    }

    /// `BTREMOVEBUILDMENU` (67648–67651): delete selected list rows, select
    /// row 0 and re-activate it.
    pub fn remove_selected_rows(&mut self) -> usize {
        let mut rows = self.form.listview_selected_rows("$LBUILDMENULIST");
        rows.sort_unstable();
        rows.dedup();
        let mut removed = 0usize;
        for index in rows.into_iter().rev() {
            if self.list.remove_at(index) {
                removed += 1;
            }
        }
        if removed > 0 {
            self.sync_list_view();
            if !self.list.rows.is_empty() {
                self.form.listview_select("$LBUILDMENULIST", 0);
                self.activate_list_row(0);
            }
        }
        removed
    }

    /// `BTREMOVEALLBUILDMENU` (67645–67647): empty `$LBUILDMENULIST`.
    pub fn clear_list(&mut self) {
        self.list.clear();
        self.form.listview_clear("$LBUILDMENULIST");
    }

    /// Fallback-position edit (`GETUSERVALUE("Enter fallback position")`,
    /// 71858–71866 / 72371–72379): update column 7 of `row_index`. Empty,
    /// non-integer and negative inputs are rejected (the last one with an
    /// honest notice); an unchanged value returns `false`.
    pub fn edit_row_fallback(&mut self, row_index: usize, value: &str) -> bool {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(row) = self.list.rows.get(row_index) else {
            return false;
        };
        if trimmed == row.emergency_position.to_string() {
            return false;
        }
        let Ok(position) = trimmed.parse::<i64>() else {
            self.notices.push(format!(
                "Fallback position {value:?} is not a valid integer."
            ));
            return false;
        };
        if position < 0 {
            self.notices
                .push(format!("Fallback position {value:?} must not be negative."));
            return false;
        }
        self.list.rows[row_index].emergency_position = position;
        self.sync_list_view();
        self.form.listview_select("$LBUILDMENULIST", row_index);
        true
    }

    /// [`Self::edit_row_fallback`] for the currently selected list row.
    pub fn edit_selected_fallback(&mut self, value: &str) -> bool {
        let Some(row) = self.form.listview_selected("$LBUILDMENULIST") else {
            return false;
        };
        self.edit_row_fallback(row, value)
    }

    /// `OUTPUTBUILDMENU` data part for the current list (see
    /// [`output_build_menu`]): object GUID = `current_object` (falling back to
    /// `output_object`).
    pub fn build_output(
        &self,
        chain_guid: Option<&str>,
        cursor_position: i64,
    ) -> Result<BuildMenuOutput, BuildMenuError> {
        output_build_menu(
            &self.list,
            &self.menu_object_guid(),
            chain_guid,
            cursor_position,
            &self.layout,
        )
    }

    /// Object GUID used by [`Self::build_output`]/[`Self::export_xml`].
    pub fn menu_object_guid(&self) -> String {
        if self.current_object.is_empty() {
            self.output_object.clone()
        } else {
            self.current_object.clone()
        }
    }

    /// Export the build-menu rows as a complete `<ModOps>` document:
    /// `output_build_menu` → wrap → [`validate_export_modops`] → write
    /// `path` (parent directories are created). The cursor position is the
    /// selected item index (`$LASTBUTTONPRESSED + $G_MENUBUTTONSTART`).
    pub fn export_xml(
        &mut self,
        path: &Path,
        chain_guid: Option<&str>,
    ) -> Result<MenuExportReport, String> {
        let cursor = self.editor.selected_index.unwrap_or(0) as i64;
        let output = self
            .build_output(chain_guid, cursor)
            .map_err(|error| format!("OUTPUTBUILDMENU failed: {error}"))?;
        let xml = format!("<ModOps>\n{}</ModOps>\n", output.xml);
        let lint_notes = validate_export_modops(&xml)?;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        fs::write(path, xml.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        let report = MenuExportReport {
            path: path.to_path_buf(),
            bytes: xml.len(),
            rows_written: output.rows_written,
            menu_string: output.menu_string,
            xml,
            lint_notes,
        };
        self.last_export = Some(report.clone());
        Ok(report)
    }

    /// `$BTSWITCHLANG` / F7 (`GUISWITCHLANG`, 52936–52954): toggle English ↔
    /// German, rebuild the form with the matching language tables and
    /// re-localise the list position labels.
    pub fn switch_language(&mut self) -> Result<Lang, String> {
        let target = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        self.rebuild_form(target)?;
        self.lang = target;
        let labels = self.mode_labels();
        for row in &mut self.list.rows {
            row.position_label = labels.label(row.mode).to_owned();
        }
        self.sync_list_view();
        self.requests
            .push_back(MenuRequest::LanguageChanged(target));
        Ok(target)
    }

    fn rebuild_form(&mut self, lang: Lang) -> Result<(), String> {
        let spec = form_data_extra::form("F35")
            .ok_or_else(|| "generated F35 (CREATEMENUGUI) form spec is missing".to_owned())?;
        let form = NativeForm::create(
            &spec.window,
            menu_specs(lang),
            spec.menus,
            &self.resources,
            lang,
            CreateOptions {
                position: None,
                owner: Some(self.parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(centering_offset(spec.window.width, spec.window.height)),
            },
        )?;
        self.close_help_panel();
        self.form = form;
        self.setup_columns();
        self.apply_shared_tips();
        self.sync_list_view();
        self.render();
        self.form.show();
        Ok(())
    }

    /// Handle a selected popup menu item by its `$VAR` (public for tests and
    /// custom loops; the blocking loop receives `MenuCommand` events).
    pub fn handle_menu_command(&mut self, item_var: &str) -> bool {
        match item_var {
            "$M_HIST_DEL" => {
                self.requests
                    .push_back(MenuRequest::History(MenuHistoryAction::DeleteAll));
                true
            }
            "$M_HIST_SHOW" => {
                self.requests
                    .push_back(MenuRequest::History(MenuHistoryAction::ShowList));
                true
            }
            other => match tool_for_var(other) {
                Some(tool) => {
                    self.requests.push_back(MenuRequest::Tool(tool));
                    true
                }
                None => false,
            },
        }
    }

    fn handle_menu_command_id(&mut self, id: u32) -> bool {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return false;
        };
        self.handle_menu_command(var)
    }

    fn show_tools_menu(&mut self) {
        if let Some(command) = self.form.show_menu_var("$MTOOLSCONTEXT", true) {
            self.handle_menu_command_id(command);
        }
    }

    /// Open (or reuse) the in-process native F49 `INFOBOX` help panel at
    /// `target` (`open_help_target_panel` / `html_ui::show_info_box`
    /// equivalent; `INFOBOX("#buildmenu")` 67643, `INFOBOX("#Region")` 71907 /
    /// 72447).
    ///
    /// The panel is stored in [`Self::help_panel`], owned by this dialog and
    /// reused across anchors of the same help page and language (calling
    /// `HtmlPanel::info_box`, which keeps the Back/Forward history). A
    /// different help file or GUI language opens a fresh panel and closes the
    /// old one. A missing help file returns the honest notice text and never
    /// falls back to the system browser.
    pub fn show_help_target(
        &mut self,
        target: &HelpTarget,
        resources: &Resources,
    ) -> Result<(), String> {
        if !target.file.is_file() {
            return Err(missing_help_error(target));
        }
        let tag = target.fragment().unwrap_or_default();
        if let Some(panel) = self.help_panel.as_mut()
            && panel.lang == self.lang
            && same_help_page(panel, target)
        {
            panel.info_box(&tag);
            return Ok(());
        }
        let panel = crate::settings_ui::open_help_target_panel(
            target,
            self.form.hwnd,
            self.lang,
            resources,
        )?;
        if let Some(old) = self.help_panel.replace(panel) {
            old.close();
        }
        Ok(())
    }

    /// Active native F49 `INFOBOX` help panel, when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// HWND of the active native F49 help panel, when open.
    pub fn help_panel_hwnd(&self) -> Option<HWND> {
        self.help_panel.as_ref().map(|panel| panel.hwnd())
    }

    /// Hide and destroy the active F49 help panel, if any.
    pub fn close_help_panel(&mut self) {
        crate::html_ui::close_info_box(&mut self.help_panel);
    }

    fn handle_click(&mut self, var: &'static str) {
        match var {
            "$BTSWITCHLANG" => {
                let _ = self.switch_language();
            }
            "$BTSWITCHGAMELANG" => self.requests.push_back(MenuRequest::SwitchGameLanguage),
            "$BTHELP" => {
                let target = crate::settings_ui::dialog_help_target(
                    &self.layout.app_dir,
                    &self.resources,
                    self.lang,
                    HelpAnchor::BuildMenu,
                );
                self.requests.push_back(MenuRequest::ShowHelp(target));
            }
            "$BTINFOREGION" => {
                let target = crate::settings_ui::dialog_help_target(
                    &self.layout.app_dir,
                    &self.resources,
                    self.lang,
                    HelpAnchor::Region,
                );
                self.requests.push_back(MenuRequest::ShowHelp(target));
            }
            "$BTDONATE" => self.requests.push_back(MenuRequest::OpenAbout),
            "$BTPREVMENU" => {
                self.page_preview(-1);
            }
            "$BTNEXTMENU" => {
                self.page_preview(1);
            }
            "$BTTIER0" => self.requests.push_back(MenuRequest::PickOutputObject),
            "$BTOUTPUT" => {
                self.set_output_object("");
            }
            "$DEFCANCEL" => {
                self.close_help_panel();
                self.close_reason = MenuClose::Exit;
                self.done = true;
            }
            "$DEFTOOLS" => self.show_tools_menu(),
            "$DEFXMLSEARCH" => self
                .requests
                .push_back(MenuRequest::Tool(MenuTool::XmlSearch)),
            "$DEFIMPORT" => self
                .requests
                .push_back(MenuRequest::Tool(MenuTool::ImportObject)),
            "$DEFEXPORT" => self
                .requests
                .push_back(MenuRequest::Tool(MenuTool::ExportMod)),
            other => {
                if let Some(slot) = menu_button_slot(other) {
                    self.select_slot(slot);
                } else if let Some(target) = def_button_target(other) {
                    self.requests.push_back(MenuRequest::SwitchEditor(target));
                } else if let Some(tier) = tier_button_var(other) {
                    self.requests
                        .push_back(MenuRequest::PickTierObject { var: tier });
                }
            }
        }
    }

    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        match vk {
            VK_RETURN => {
                self.close_help_panel();
                self.close_reason = MenuClose::Accepted;
                self.done = true;
            }
            VK_ESCAPE => {
                self.close_help_panel();
                self.close_reason = MenuClose::Cancelled;
                self.done = true;
            }
            VK_F7 => {
                let _ = self.switch_language();
            }
            VK_F5 => match self.refresh_menus() {
                Ok(_) => {}
                Err(error) => {
                    self.notices
                        .push(format!("UPDATEBUILDMENUS failed: {error}"));
                    self.reload_preview();
                }
            },
            VK_INSERT => {
                self.add_selection_to_list();
            }
            VK_DELETE => {
                if ctrl {
                    self.clear_list();
                } else {
                    self.remove_selected_rows();
                }
            }
            VK_PRIOR => {
                self.page_preview(-1);
            }
            VK_NEXT => {
                self.page_preview(1);
            }
            VK_M if ctrl => {
                self.cycle_insert_mode();
            }
            VK_B if ctrl => {
                let enabled = !self.editor.insert_enabled;
                self.set_insert_enabled(enabled);
            }
            _ => {}
        }
    }

    /// Feed one UI event. Returns `true` when the dialog finished.
    ///
    /// Events belonging to the native F49 help panel (its `$IDBUTTON_*`
    /// commands, close/destroy notifications, `Website` and `Esc` while the
    /// panel is visible) are consumed by [`crate::html_ui::dispatch_info_box`]
    /// before the F35 dialog sees them. Non-blocking callers pump the help
    /// panel by feeding its events to this method (or by calling
    /// [`crate::html_ui::dispatch_info_box`] on their own
    /// `Option<HtmlPanel>` slot after handling a `MenuRequest::ShowHelp` via
    /// [`Self::show_help_target`]).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if crate::html_ui::dispatch_info_box(&mut self.help_panel, event) {
            return false;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.close_help_panel();
                self.close_reason = MenuClose::Cancelled;
                self.done = true;
                true
            }
            UiEvent::Destroyed { window } if window == hwnd => {
                self.close_help_panel();
                self.done = true;
                true
            }
            UiEvent::Key { vk, ctrl, .. } => {
                self.handle_key(vk, ctrl);
                self.done
            }
            UiEvent::ContextMenu { window, target } if window == hwnd => {
                if let Some(var) = self.form.var_by_hwnd(target as HWND)
                    && var == "$DEFTOOLS"
                {
                    self.show_tools_menu();
                }
                false
            }
            UiEvent::MenuCommand { window, id } if window == hwnd => {
                self.handle_menu_command_id(id);
                false
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if let Some(var) = self.form.var_by_control_id(id)
                    && var == "$LBUILDMENULIST"
                {
                    let code = code as i32;
                    if matches!(code, NM_CLICK | LVN_ITEMCHANGED | LVN_ITEMCHANGING) {
                        self.on_list_selection_changed();
                    } else if code == NM_DBLCLK
                        && let Some(row) = self.form.listview_selected("$LBUILDMENULIST")
                    {
                        self.requests
                            .push_back(MenuRequest::EditFallbackPosition { row });
                    }
                }
                false
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                if code == EN_CHANGE {
                    return false;
                }
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                if code == BN_DOUBLECLICKED {
                    if let Some(slot) = menu_button_slot(var) {
                        self.select_slot(slot);
                        self.add_selection_to_list();
                    }
                    return false;
                }
                if code == BN_CLICKED {
                    self.handle_click(var);
                }
                self.done
            }
            _ => false,
        }
    }
}

impl Drop for MenuEditorDialog {
    fn drop(&mut self) {
        self.close_help_panel();
    }
}

// ---------------------------------------------------------------------------
// Export report / blocking options + outcome / wrapper
// ---------------------------------------------------------------------------

/// Report of [`MenuEditorDialog::export_xml`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuExportReport {
    /// File written.
    pub path: PathBuf,
    /// Number of bytes written.
    pub bytes: usize,
    /// Rows that emitted at least one ModOp (`BuildMenuOutput::rows_written`).
    pub rows_written: usize,
    /// `$MENUSTRING` (`OUTPUTBUILDMENU`) of the export.
    pub menu_string: String,
    /// Complete `<ModOps>` document written to `path`.
    pub xml: String,
    /// Non-fatal Anno 1800 lint notes returned by `validate_export_modops`.
    pub lint_notes: Vec<String>,
}

/// Options of the blocking [`open_menu_editor`] helper.
pub struct MenuEditorOptions<'a> {
    /// Owner window (disabled while the dialog is modal when non-null).
    pub parent: HWND,
    /// GUI language.
    pub lang: Lang,
    /// Resource discovery.
    pub resources: &'a Resources,
    /// Filesystem roots and switches.
    pub layout: BuildMenuLayout,
    /// `TEXTFORID` dictionary; `None` loads from `resources`.
    pub texts: Option<GameTexts>,
    /// `$ODICTICONS` filter; `None` → [`default_icon_table`].
    pub icons: Option<&'a IconTable>,
    /// `$IGUID` equivalent object inserted into host menus.
    pub current_object: String,
    /// Initial output object (`$IOUTPUTGUID`).
    pub output_object: Option<String>,
    /// Explicit initial host menu.
    pub menu_id: Option<String>,
    /// Test/evidence helper: close the dialog after this many milliseconds.
    pub auto_close_ms: Option<u64>,
}

impl<'a> MenuEditorOptions<'a> {
    /// Default options (empty object, no explicit menu).
    pub fn new(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        layout: BuildMenuLayout,
    ) -> Self {
        Self {
            parent,
            lang,
            resources,
            layout,
            texts: None,
            icons: None,
            current_object: String::new(),
            output_object: None,
            menu_id: None,
            auto_close_ms: None,
        }
    }
}

/// Result of the modal F35 dialog.
pub struct MenuOutcome {
    /// How the dialog closed.
    pub close_reason: MenuClose,
    /// Active build-menu rows (`$LBUILDMENULIST`).
    pub list: BuildMenuList,
    /// Object inserted into host menus (`$IGUID` equivalent).
    pub current_object: String,
    /// Output object (`$IOUTPUTGUID`).
    pub output_object: String,
    /// Last previewed host menu (`$IBUILDMENUGUID`).
    pub menu_id: String,
    /// Final GUI language (after any `$BTSWITCHLANG` toggles).
    pub lang: Lang,
    /// Requests not consumed by the modal loop.
    pub requests: Vec<MenuRequest>,
    /// Honest notices shown during the dialog.
    pub notices: Vec<String>,
    /// Result of the last successful export.
    pub last_export: Option<MenuExportReport>,
}

/// Blocking modal `GETUSERVALUE` prompt (`crate::app::build_prompt`) used for
/// the `$LBUILDMENULIST` fallback-position edit (71862 / 72375).
fn prompt_text(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    message: &str,
    default: &str,
) -> Option<String> {
    let mut prompt = crate::app::build_prompt(resources, lang, parent, message, default).ok()?;
    let has_parent = !parent.is_null();
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    loop {
        if !pump_messages(15) {
            break;
        }
        for event in drain_events() {
            prompt.handle_event(event);
            if prompt.done {
                break;
            }
        }
        if prompt.done || !prompt.form.is_alive() {
            break;
        }
    }
    let accepted = prompt.accepted;
    let value = prompt.value.clone();
    drop(prompt);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
        }
    }
    if accepted { Some(value) } else { None }
}

/// Run one pure [`PickerPlan`] through the F07 `QUICKFROMDICT` dialog
/// ([`picker_support::pick_from_filter`] / [`picker_support::pick_guids`]).
/// A primed test result ([`MenuEditorDialog::test_set_picker_result`]) is
/// consumed without opening a modal dialog.
fn run_picker_plan(
    dialog: &mut MenuEditorDialog,
    resources: &Resources,
    plan: &PickerPlan,
) -> Option<String> {
    if let Some(guid) = dialog.picker_seam.take() {
        return Some(guid);
    }
    match plan.filter {
        Some(filter) => picker_support::pick_from_filter(
            dialog.form.hwnd,
            dialog.lang,
            resources,
            &dialog.texts,
            &plan.title0,
            &plan.title1,
            filter,
            MENU_PICKER_WIDTH,
            MENU_PICKER_HEIGHT,
        ),
        None => picker_support::pick_guids(
            dialog.form.hwnd,
            dialog.lang,
            resources,
            &dialog.texts,
            &plan.title0,
            &plan.title1,
            &plan.candidates,
            MENU_PICKER_WIDTH,
            MENU_PICKER_HEIGHT,
            false,
        ),
    }
}

/// Honest notice for a missing help file (`INFOBOX`, 68268–68274 /
/// `$BTHELP*` handlers); same wording as `settings_ui`'s legacy helper.
fn missing_help_error(target: &HelpTarget) -> String {
    format!(
        "Help viewer (INFOBOX): the help file {} is missing; expected html/<lang>/modtool.htm.",
        target.file.display()
    )
}

/// True when `panel` shows the same help page as `target` (used to reuse the
/// native F49 panel across anchors; canonicalises and falls back to a
/// case-insensitive comparison for the mixed-case shipped `html/Ger` path).
fn same_help_page(panel: &crate::html_ui::HtmlPanel, target: &HelpTarget) -> bool {
    let panel_path = panel.home_path();
    if panel_path == target.file {
        return true;
    }
    match (
        fs::canonicalize(&panel_path),
        fs::canonicalize(&target.file),
    ) {
        (Ok(left), Ok(right)) => left == right,
        _ => panel_path
            .to_string_lossy()
            .eq_ignore_ascii_case(&target.file.to_string_lossy()),
    }
}

/// Handle one F35 [`MenuRequest`] the way the blocking wrapper does: opens
/// the native F49 help panel / About, prompts for the fallback position, opens
/// the native `picker_support` pickers for
/// [`MenuRequest::PickOutputObject`] / [`MenuRequest::PickTierObject`] and
/// applies the choice via [`MenuEditorDialog::set_output_object`] /
/// [`MenuEditorDialog::set_tier_object`], or returns the honest notice for
/// unwired requests.
///
/// `Some(notice)` is the message box text; `None` when the request was
/// handled (or is informational). [`MenuRequest::ShowHelp`] opens/reuses the
/// in-process [`crate::html_ui::HtmlPanel`] at the resolved anchor through
/// [`MenuEditorDialog::show_help_target`] (no system-browser fallback); a
/// missing help file returns the honest notice text. Tests can prime the next
/// picker result with [`MenuEditorDialog::test_set_picker_result`] so no modal
/// picker opens.
pub fn handle_request(
    dialog: &mut MenuEditorDialog,
    request: MenuRequest,
    resources: &Resources,
) -> Option<String> {
    match request {
        MenuRequest::ShowHelp(target) => dialog.show_help_target(&target, resources).err(),
        MenuRequest::OpenAbout => {
            // $BTDONATE opens CREATEABOUTGUI (66895/71698/73007); the real
            // About dialog from settings_ui is used.
            let options = crate::settings_ui::AboutOptions::new(
                dialog.form.hwnd,
                dialog.lang,
                resources,
                dialog.layout.app_dir.clone(),
            );
            match crate::settings_ui::open_about(options) {
                Ok(_) => None,
                Err(error) => Some(format!(
                    "Configuration dialog (CREATEABOUTGUI) could not be opened: {error}"
                )),
            }
        }
        MenuRequest::PickOutputObject => {
            // 72533: QUICKLOAD("", "#_pProducts", 2, 0, $FACTORYGUI).
            let plan = plan_output_picker(dialog.lang);
            if let Some(guid) = run_picker_plan(dialog, resources, &plan) {
                dialog.set_output_object(&guid);
            }
            None
        }
        MenuRequest::PickTierObject { var } => {
            // 72478–72531: tier-1 #_pProducts; tier-2/3 compatible
            // $ODICTOUTPUTS candidates (#_tChoose) only when > 1.
            let plan = dialog.tier_picker_plan(var)?;
            if let Some(guid) = run_picker_plan(dialog, resources, &plan) {
                dialog.set_tier_object(var, &guid);
            }
            None
        }
        MenuRequest::EditFallbackPosition { row } => {
            let default = dialog
                .list
                .rows
                .get(row)
                .map(|row| row.emergency_position.to_string())
                .unwrap_or_default();
            let message = translate(dialog.lang, "Enter fallback position");
            let value = prompt_text(dialog.form.hwnd, dialog.lang, resources, &message, &default)?;
            dialog.edit_row_fallback(row, &value);
            None
        }
        MenuRequest::LanguageChanged(_) => None,
        other => menu_request_notice(&other),
    }
}

/// Blocking modal F35 build-menu editor (`CREATEMENUGUI`, 62710–62778, with
/// the shared build-menu helpers wired to its controls).
///
/// The owner window is disabled while the dialog is open, requests are
/// handled (help, About for `$BTDONATE`, fallback prompt, the QuickLoad
/// pickers for `$BTTIER0` / tier buttons, honest notices for unwired
/// tools/editor switches), Esc/close cancels, Enter accepts and the owner is
/// re-enabled and brought to the foreground afterwards.
pub fn open_menu_editor(options: MenuEditorOptions<'_>) -> Result<MenuOutcome, String> {
    let MenuEditorOptions {
        parent,
        lang,
        resources,
        layout,
        texts,
        icons,
        current_object,
        output_object,
        menu_id,
        auto_close_ms,
    } = options;
    let texts = match texts {
        Some(texts) => texts,
        None => resources.load_texts(lang).unwrap_or_default(),
    };
    let mut dialog = MenuEditorDialog::open(MenuEditorParams {
        parent,
        lang,
        resources,
        layout,
        texts,
        icons,
        current_object,
        output_object,
        menu_id,
    })?;
    let mut notices: Vec<String> = Vec::new();
    let has_parent = !parent.is_null();
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    let started = Instant::now();
    while !dialog.done {
        if !pump_messages(10) {
            break;
        }
        for event in drain_events() {
            dialog.handle_event(event);
        }
        while let Some(request) = dialog.requests.pop_front() {
            if let Some(notice) = handle_request(&mut dialog, request, resources) {
                message_box(dialog.form.hwnd, &notice, MESSAGE_TITLE, 0x40);
                notices.push(notice);
            }
        }
        for notice in dialog.take_notices() {
            message_box(dialog.form.hwnd, &notice, MESSAGE_TITLE, 0x40);
            notices.push(notice);
        }
        if let Some(limit) = auto_close_ms
            && started.elapsed().as_millis() as u64 >= limit
            && !dialog.done
        {
            let hwnd = dialog.form.hwnd as isize;
            dialog.handle_event(UiEvent::Close { window: hwnd });
        }
        if !dialog.form.is_alive() {
            break;
        }
    }
    // Also covers an auto-close timeout, a dead form or a pump failure that
    // left the native F49 help panel open.
    dialog.close_help_panel();
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
    for notice in dialog.take_notices() {
        notices.push(notice);
    }
    let outcome = MenuOutcome {
        close_reason: dialog.close_reason,
        list: dialog.list.clone(),
        current_object: dialog.current_object.clone(),
        output_object: dialog.output_object.clone(),
        menu_id: if dialog.build_menu_guid.is_empty() {
            dialog.editor.menu_id.clone()
        } else {
            dialog.build_menu_guid.clone()
        },
        lang: dialog.lang,
        requests: dialog.take_requests(),
        notices,
        last_export: dialog.last_export.clone(),
    };
    drop(dialog);
    Ok(outcome)
}
