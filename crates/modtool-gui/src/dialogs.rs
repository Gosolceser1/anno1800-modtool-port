//! Native Win32 ports of the five common ModTool helper dialogs.
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! 78,572 lines). Every dialog is built at runtime as real Win32 controls via
//! [`crate::native::NativeForm`] — pure Rust, no AutoIt/.NET/external helper.
//!
//! | AutoIt function | Lines | Form | Rust entry points |
//! |---|---|---|---|
//! | `GET2VAL` | 54408–54441 | F15 `$ENTER2GUI` (220×200, layered popup) | [`get2val`] / [`Get2Val`] |
//! | `YESNO` | 55523–55645 | F18 `$DLGYESNO` (400 × computed height) | [`yes_no`] / [`YesNo`] |
//! | `GETUSERVALUES` | 55786–55844 | F21 `$DLGGETVAL` (`$WIDTH` × 210) | [`get_user_values`] / [`GetUserValues`] |
//! | `GETUSERVALUE` | 70586–70668 | F53 dynamic `$DLGGETVAL` (no fixed form id; `$WIDTH` × 110 layered popup) | [`get_user_value`] / [`GetUserValue`] |
//! | `GETUSERGUID` | 55898–55943 | F23 `$DLGGETVAL` (200×104, resizable) | [`get_user_guid`] / [`GetUserGuid`] |
//!
//! Shared helpers from the same source: `CREATEWINDOW` 67711–67732,
//! `CREATEFRAME` 67733–67739, `_GUICTRLCREATEBUTTONTIP` 65910–65916,
//! `_GUICTRLCREATELABELTIP` 65917–65922, `CLEANSTRING` 44131–44182 (via
//! [`modtool_features::translation::clean_string`]), `_STRINGSIZE`
//! 37168–37328 ([`strings_size_height`]), `GETPARENTGUI` 63258–63260,
//! `GETFREEGUID` 57401–57410, `_ARRAYPOP($G_USEDGUIDS)` (55924) and the
//! globals `$LASTUSERINPUT` (39076), `$G_BASEGUID` (38957), `$G_GUID_MIN`
//! (38600), `$G_GUID_MAX` (38601), `$COL_BACKCOLOR` (38611), `$COL_GREEN`
//! (38605), `$COL_RED` (38603), `$COL_YELLOW` (38609).
//!
//! # API
//!
//! Each dialog has a testable non-blocking core ([`Get2Val`], [`YesNo`],
//! [`GetUserValues`], [`GetUserValue`], [`GetUserGuid`]) with `open(...)`
//! (creates and shows the native window), `handle_event(UiEvent) -> bool`
//! (returns `true` when the dialog finished) and `run(self)` (blocking modal
//! loop). The blocking convenience functions [`get2val`], [`yes_no`],
//! [`get_user_values`], [`get_user_value`] and [`get_user_guid`] open the
//! dialog and run the modal loop: the parent is disabled while the dialog is
//! open, the dialog is owned by the parent, the loop pumps messages until the
//! dialog finishes, and the parent is re-enabled and brought back to the
//! foreground afterwards (`WinActivate($PARENT)`).
//!
//! Return conventions follow the AutoIt functions:
//!
//! * `GET2VAL` → `Option<(String, String)>`: `(width, height)` raw input text
//!   (`$ARR[0]`, `$ARR[1]`), `None` when cancelled/closed.
//! * `YESNO` → [`YesNoResult`] (`Cancel` = 0, `Yes` = 1, `No` = 2;
//!   `$ANSYES`/`$ANSNO` 38573–38574). Use [`YesNoResult::as_i32`] for the
//!   AutoIt number.
//! * `GETUSERVALUES` → `Option<(String, String)>`: `(name, description)`,
//!   `"name|desc"` via [`format_user_values`]; `None` on cancel.
//! * `GETUSERVALUE` → `Option<GetUserValueResult>`: [`GetUserValueResult::Single`]
//!   for `$VALUES = 1` (the text after the optional `CLEANSTRING`),
//!   [`GetUserValueResult::Multi`] for `$VALUES > 1` (one raw read per input,
//!   in order; ComboBox entries are the selected text), `None` on cancel/close.
//!   Use [`GetUserValueResult::single`] / [`GetUserValueResult::values`] for
//!   access.
//! * `GETUSERGUID` → `Option<String>`: the validated GUID text, `None` on
//!   cancel (`$RET = ""`).
//!
//! Options mirror the AutoIt parameters and defaults:
//! [`Get2ValOptions`] (`$VAL1 = 3`, `$VAL2 = 3`), [`YesNoOptions`] (`$HEADER`,
//! `$TEXT`, `$MODE = 1`, `$CLOSE = 0`, `$FMT = $SS_CENTER`),
//! [`GetUserValuesOptions`] (`$TEXT`, `$DEF`, `$CLEAN = 1`, `$WIDTH = 300`,
//! `$ISTYLE = -1`, `$DEFDESC`), [`GetUserValueOptions`] (`$INFO`, `$DEF`,
//! `$CLEAN = 1`, `$WIDTH = 300`, `$ISTYLE = -1`, `$VALUES = 1`, `$COMBO = 0`)
//! and [`GetUserGuidOptions`] (`$TEXT`, `$DEF`).
//! `$PARENT` is always the explicit `parent: HWND` argument (`$PARENT = ""` /
//! `-1` in AutoIt means "active window" via `GETPARENTGUI`; pass a null handle
//! for an unowned dialog).
//!
//! The single-input prompt in `app.rs::build_prompt` (opened for the Product
//! finder / editor prompts) is a narrow subset of `GETUSERVALUE`: it only
//! handles `$VALUES = 1`, does not apply `$CLEAN`, and has its own copy of the
//! 300×110 spec table. It remains separate for now (owned by `app.rs`) and can
//! migrate to [`GetUserValue`] in a later change.
//!
//! # Modal desaturation helper (`DESATURATEGUI_ON/OFF`)
//!
//! None of the five common helper dialogs calls `DESATURATEGUI_ON` in the
//! AutoIt source: `YESNO`, `GET2VAL`, `GETUSERVALUES`, `GETUSERVALUE` and
//! `GETUSERGUID` only own their dialog to the parent, so the port keeps their
//! plain `EnableWindow(parent, FALSE/TRUE)` modal behaviour (the calls at
//! 55653/55721 belong to `GETOBJECTPERCENT`/`GETOBJECTREPLACE`, ported in
//! `pickers.rs`). This module hosts the shared [`ModalDesaturation`] guard
//! used by the other ported blocking dialogs:
//!
//! * [`ModalDesaturation::on`] — `DESATURATEGUI_ON($PARENT,
//!   $G_DESATURATE_VALUE)`, default step `-20` (74559–74581). The value comes
//!   from `AssetEditor.ini`'s `desaturate_value` via
//!   [`desaturation_value`] (`Settings::load(settings_ui::settings_app_root)`,
//!   default 0 like 55134) or the thread-local test override
//!   ([`set_desaturation_override`]). With value 0 the original returns 0
//!   (74560) and so does this guard (`active() == false`).
//! * [`ModalDesaturation::fixed`] — fixed `$SATURATION`/`$STEP` call sites
//!   (`CREATEEFFECTLISTGUI` `-50`, `-25` at 68127); still gated by
//!   `$G_DESATURATE_VALUE == 0` (74560).
//! * [`ModalDesaturation::unconditional`] — `GUITRANSLATOR`'s own capture and
//!   `For $S = 0 To -100 Step -5` loop (74593–74611), which never consults
//!   `$G_DESATURATE_VALUE`.
//!
//! The guard holds `overlay_ui::Desaturation` for the dialog's lifetime: the
//! parent is disabled and its captured client area desaturated in a child
//! overlay, or guard-only when capture fails/blank (off-screen parent, empty
//! client area). Dropping it or calling [`ModalDesaturation::off`] restores
//! the parent on every exit path. [`active_desaturation`] exposes a
//! diagnostics snapshot keyed by parent handle for tests/embedders.
//!
//! Call sites not adopted by this change (outside the owned modules):
//! `QUICKLOAD` 46520 (`quickload.rs`), `CREATEEMERGENCYGUI` 64326
//! (`emergency_ui.rs`), `CREATEABOUTGUI` 65481 (`settings_ui.rs`),
//! host-editor `$BTEXTRAS` overlays 71946/72433 (`FARM_EDITOR` /
//! `FACTORY7_EDITOR`), plus the non-dialog `choice.rs` / html help /
//! F17/F38 overlays which do not call `DESATURATEGUI_ON` themselves.
//! `SHOWEMPTYGUI` 65989 (`overlay_ui.rs`) and `CLONEFARMFIELD` 57955
//! (`clonefarmfield_ui.rs`) are already wired.
//!
//! # Fixed defects and deliberate deviations
//!
//! Global (all five dialogs):
//!
//! 1. **`BS_BITMAP` on text buttons** — `YESNO` (55573–55589),
//!    `GETUSERVALUES` (55803–55804), `GETUSERGUID` (55909–55910) and
//!    `GETUSERVALUE` (70614–70615) pass `$BS_BITMAP` /
//!    `BitOR($BS_BITMAP, $BS_DEFPUSHBUTTON)` to buttons whose bitmap is never
//!    set, which makes Win32 hide the captions (the buttons are blank coloured
//!    rectangles). The port uses `BS_DEFPUSHBUTTON` for the OK buttons and
//!    `BS_PUSHBUTTON` for the others so the translated captions are visible
//!    (the single-input `app.rs::build_prompt` prompt already applied the same
//!    fix). Colours, fonts and tooltips are unchanged.
//! 2. **Window close** — none of the AutoIt loops handle `$GUI_EVENT_CLOSE`
//!    (`GUIGetMsg()` returns -3 after the user closes the window and the
//!    original loop spins forever). The port treats `UiEvent::Close` as
//!    Cancel (`None` / `0`) in every dialog. `YESNO` and `GETUSERGUID` cancel
//!    on `$GUI_EVENT_SECONDARYUP` (right click) exactly like the source;
//!    `GET2VAL`, `GETUSERVALUES` and `GETUSERVALUE` ignore right clicks like
//!    the source.
//! 3. **Keyboard handling** — the source polls `ISPRESSED()` (asynchronous
//!    `GetAsyncKeyState`) and only some loops look at keys. The port maps the
//!    message-pump `WM_KEYDOWN` events ([`UiEvent::Key`]) to the same keys:
//!    `YESNO` Esc→0, Enter/Y/J→1, N→2 (55599–55625); `GETUSERVALUES`
//!    Esc→Cancel, Enter→OK (55817–55821); `GETUSERVALUE` Esc→Cancel,
//!    Enter→OK (70627–70634). `GET2VAL` (OK only) and `GETUSERGUID`
//!    (OK/Cancel/right-click only) have **no** keyboard handling in the
//!    source; the port adds Enter = OK and Escape = Cancel so every helper
//!    dialog can be driven by keyboard.
//! 4. **Modal loop / parent** — AutoIt owns the dialog to `$PARENT` and runs a
//!    nested loop; the Rust blocking helpers disable the parent while the
//!    loop runs (`EnableWindow(parent, FALSE)`), re-enable it and call
//!    `SetForegroundWindow(parent)` afterwards. Non-blocking `open(...)`
//!    callers manage the parent themselves (like `QuickChoice`).
//! 5. **Message pump** — `native::pump_messages` converts every `WM_KEYDOWN`
//!    into `UiEvent::Key` and drops it, which would leave the dialog inputs
//!    untypable. The blocking loops use a local pump that only turns the
//!    dialog's shortcut keys into `UiEvent::Key` and translates/dispatches all
//!    other keys normally so the focused EDIT/ComboBox receives its input.
//! 6. **Stay-on-top** — `WinSetOnTop($dlg, "", 1)` is approximated by owning
//!    the dialog to its parent (the same convention as `QUICKLOAD` and
//!    `QUICKCHOICE`); the native runtime does not create `WS_EX_TOPMOST`
//!    dialogs.
//! 7. **Dead locals** — `$MPOS = MouseGetPos()` (unused in all five
//!    functions), `$YADD = 0` in `GETUSERVALUE` (never changed, so every
//!    `+ $YADD` is 0), `YESNO`'s `$FONT_WEIGHT`/`$TEXTBOX`, and
//!    `HIDEINFOMSG()`/`Sleep(100)` at the start of `YESNO` (main-window info
//!    overlay, which is not part of a standalone dialog) are omitted.
//! 8. Runtime `ControlSpec` tables and dynamic strings are leaked to
//!    `&'static` (`Box::leak`), the established pattern of `quickload.rs`,
//!    `choice.rs` and the other runtime dialogs in this module.
//!
//! `GET2VAL` (54408–54441):
//!
//! * The two parameters `$VAL1`/`$VAL2` are the **default values** of the
//!   Width/Height inputs (labels are the fixed captions "Width"/"Height"),
//!   both defaulting to `3`.
//! * The source has only an OK button, no Cancel and no validation: it returns
//!   the raw text of both inputs. The port keeps that (no numeric validation;
//!   an empty input returns `""`); `None` is returned only when the added
//!   Esc/Close cancels the dialog.
//! * Source `GUICreate` has no parent window but positions the dialog at
//!   `$G_GUI_X + (1600-220)/2, $G_GUI_Y + (692-200)/2`; the port owns it to
//!   the parent and uses the equivalent owner offset `(690, 246)`.
//! * `$IMODELWIDTH` receives the initial focus (AutoIt focuses the first
//!   control implicitly; explicit in the port).
//!
//! `YESNO` (55523–55645):
//!
//! * Height is computed at runtime from `_STRINGSIZE($TEXT, $FONT_SIZE,
//!   $FONT_WEIGHT, 0, $G_LVFONT, $GUIW - 16, 0)`: `GUIH = $BOX[3] + 80 + 60`,
//!   `-40` when `$HEADER = ""` (the y position 55544–55548 still uses the
//!   unshortened height, so an empty-header dialog sits 40 px above centre of
//!   its final height — reproduced). Text shorter than 24 characters (`$TLEN`
//!   is measured before the empty-text default substitution) uses the 18 pt
//!   font, otherwise 12 pt.
//! * `$FONT_WEIGHT = 200` is only passed to `_STRINGSIZE`; the label itself is
//!   created with `$FW_NORMAL` (400) — reproduced.
//! * `$FMT` is never used by the source (`BitOR($SS_CENTER, 0)` at 55567);
//!   the field is kept in [`YesNoOptions`] for signature parity and ignored
//!   (the label always uses `SS_CENTER`).
//! * `"This is a question"` is a raw literal in the source (no
//!   `GUI_TRANSLATE`); it is kept untranslated. `$HEADER`/`$TEXT` are inserted
//!   verbatim (callers pass `GUI_TRANSLATE(...)` values); only the button
//!   captions go through `translate(lang, ...)` inside the helper
//!   (`_GUICTRLCREATEBUTTONTIP`).
//! * `$MODE = 0`: Yes/No/Cancel visible at x = 40/160/280. Any other `$MODE`:
//!   Yes/No at x = 80/240 and Cancel created **hidden** at x = 160. The
//!   hidden mode-1 Cancel keeps the default 8.5 pt `MS Shell Dlg` font
//!   because the source hides it before any `GUICtrlSetFont` call —
//!   reproduced (mode 0's visible Cancel gets 11 pt bold Bookman and the
//!   yellow background).
//! * `$CLOSE > 0`: no buttons are created, the dialog is shown for `$CLOSE`
//!   milliseconds (source `Sleep($CLOSE)`), input is ignored and the result is
//!   0 ([`YesNoResult::Cancel`]). Non-blocking callers drive this with
//!   [`YesNo::tick_at`]; blocking `run()` pumps and closes on time.
//! * `_STRINGSIZE` gives up (`SetError`, early return with a zeroed box) on a
//!   single word wider than the label; the port hard-breaks such words so the
//!   label and window still get a sensible height (fix).
//! * The text label is a `$GUI_WS_EX_PARENTDRAG` drag handle in the source;
//!   the native runtime installs its drag subclass only for pictures, so
//!   dragging by the text label is not active (chrome pictures of the
//!   header variant remain draggable).
//!
//! `GETUSERVALUES` (55786–55844):
//!
//! * Every width-dependent rectangle is computed from `$WIDTH` (window and
//!   chrome width, label/input width `$WIDTH - 16`, Cancel at `$WIDTH - 88`);
//!   the generated static F21 table has unresolved 0 widths, so the table is
//!   built at runtime. `$WIDTH` is clamped to at least 180 px so the OK (x=20)
//!   and Cancel (`$WIDTH-88`) buttons cannot overlap (all source callers use
//!   the default 300).
//! * `$DEF = ""` shows the global `$LASTUSERINPUT` (thread-local
//!   [`last_user_input`] / [`set_last_user_input`]); an accepted non-empty
//!   name updates it with the cleaned value (55832–55834). An explicit `$DEF`
//!   is shown as given and cleaned only on OK.
//! * `$CLEAN = 1` applies `CLEANSTRING` in its default mode (`$LOW = 1`,
//!   lowercase filename mode) to **both** name and description (55824–55831),
//!   using the shared `modtool_features` port.
//! * OK with an empty name does not close the dialog (the source loops).
//!   Fixed defect: the original stored the cleaned description in `$RET2`
//!   before the empty-name test, so a later Cancel returned `"|<desc>"`; the
//!   caller `ADDTRADER` (69264–69274) only checks for `"|"` and would create a
//!   trader with an empty name. The port returns `None` on cancel and never
//!   leaks a stale description.
//! * `$DUSERINPUT2` is `GUICtrlCreateInput(..., $ES_MULTILINE)`; AutoIt
//!   resets `$ES_MULTILINE` on Input controls (and `native_style` in this
//!   crate does the same), so the 70 px description box is a single-line EDIT
//!   — reproduced 1:1 (Enter still confirms through the dialog shortcut).
//!   `$ISTYLE` is only applied to the name input (55800).
//! * `$TEXT` and the "Description" caption go through `_GUICTRLCREATELABELTIP`
//!   (`GUI_TRANSLATE`), so `text` is passed through `translate(lang, ...)`.
//!
//! `GETUSERGUID` (55898–55943):
//!
//! * Position is screen-centred (`@DesktopWidth/2 - 100`,
//!   `@DesktopHeight/2 - 54` → `GetSystemMetrics`), not owner-relative;
//!   window style `WS_POPUP | WS_SIZEBOX` (0x8004_0000), no layered style,
//!   background 14737568 (`0x00E0E0A0`). AutoIt's `GUICreate` width/height
//!   is the **client** area, while `NativeForm` passes the window spec size
//!   to `CreateWindowExW` as the outer size; because this is the only dialog
//!   with a sizing frame, the port expands the outer size with
//!   `AdjustWindowRectEx` (200x104 client, 214x118 outer at 96 DPI) — an
//!   unadjusted 200x104 outer window has only a 186x90 client area and would
//!   clip the Cancel button (right edge 186, bottom 94).
//! * `$DEF = ""` allocates the next free GUID starting at `$G_BASEGUID`
//!   `"1400000000"` through the thread-local `$G_USEDGUIDS` emulation
//!   ([`used_guids`] / [`set_used_guids`]); a cancel (Cancel button, right
//!   click, Esc, Close) pops that GUID again (`_ARRAYPOP`, 55924). Fixed
//!   defect: the source pops `$G_USEDGUIDS` on every cancel even when `$DEF`
//!   was supplied explicitly (no `GETFREEGUID` call happened), removing an
//!   unrelated GUID; the port only pops a GUID it allocated itself.
//! * Validation fixed: the source accepts OK when `Number($RET) >= $G_GUID_MIN
//!   And Number($RET) <= $G_GUID_MAX And StringLen($RET)` (55928–55930).
//!   AutoIt's `Number()` parses a leading numeric prefix, so `"1400000000abc"`,
//!   `"1.5e9"`, `"1400000000.5"` and `" 1400000000"` were accepted and
//!   returned verbatim as GUID strings. [`valid_guid`] requires a non-empty
//!   string of ASCII digits whose value is in `1400000000..=2100000000`.
//! * Invalid input shows `GUI_TRANSLATE("invalid")` in `$DTEXT` for 750 ms
//!   and then restores `$TEXT` (55933–55935); the blocking loop keeps pumping
//!   messages during that delay instead of freezing in `Sleep(750)`, and the
//!   non-blocking core uses [`GetUserGuid::tick_at`].
//! * `$TEXT` goes through `_GUICTRLCREATELABELTIP` (`GUI_TRANSLATE`) and is
//!   also the label's tooltip. `"invalid"` has no entry in the recovered
//!   German dictionary, so it stays `"invalid"` in both languages.
//!
//! `GETUSERVALUE` (70586–70668):
//!
//! * Dynamic popup (no fixed static form): `$GUIW = $WIDTH`, `$GUIH = 110`,
//!   centred on the 1600×692 editor origin (`$G_GUI_X + (1600 - $GUIW) / 2`,
//!   `$G_GUI_Y + (692 - $GUIH) / 2` → owner offset `((1600 - W) / 2, 291)`),
//!   `WS_POPUP | WS_EX_LAYERED`, magenta colour key 16711935, `CREATEFRAME`
//!   chrome, 10 pt `$G_LVFONT`, `$COL_BACKCOLOR` background, owned by the
//!   parent. `$WIDTH` is clamped to at least 272 px so the OK (x = 68 at 272)
//!   and Cancel (x = 136 at 272) buttons cannot overlap and the input width
//!   stays positive (all source callers pass the default 300; source AutoIt
//!   would still create overlapping/zero/negative-width controls for tiny
//!   widths). `$VALUES = 0` is treated as 1 (the source divides by zero in
//!   `$INPWIDTH = ($GUIW - 16) / $VALUES`).
//! * Controls: for `$T = 0 .. $VALUES - 1`, a centred label at
//!   `(8 + T * $INPWIDTH, 16, $INPWIDTH, 24)` (`$SS_CENTER`, tooltip and
//!   caption translated through `_GUICTRLCREATELABELTIP`) and an input at
//!   `(8 + T * $INPWIDTH, 36, $INPWIDTH, 24)`. `$INPWIDTH = ($GUIW - 16) /
//!   $VALUES` uses AutoIt's float division; every coordinate/width is then
//!   truncated to the Win32 integer AutoIt passes to `CreateWindowEx` (e.g.
//!   width 300 / values 3 gives widths 94 at x = 8, 102, 197). `$INFO` and
//!   `$DEF` are split on `|`; parts missing for larger `$T` become empty
//!   strings (AutoIt's out-of-range read).
//! * `$ISTYLE` is passed to every EDIT input (`style_value = $ISTYLE`,
//!   default -1 → `ES_AUTOHSCROLL`); the ComboBox has its own fixed style.
//! * ComboBox branch (`IsArray($COMBO) And $T = 1`, 70605–70609): only when
//!   `combo` is `Some` **and** the loop reaches `$T = 1` (i.e. `$VALUES > 1`)
//!   the second control is a `CBS_DROPDOWNLIST` (`0x3`) `COMBOBOX` instead of
//!   an EDIT. With `$VALUES = 1` the `$T = 1` branch never runs, so `$COMBO`
//!   is ignored and the single control remains an EDIT (source behaviour;
//!   the source only calls GETUSERVALUE with a ComboBox for `$VALUES = 2`).
//!   The ComboBox is initialised with `$DEF_TEXTS[2]`: AutoIt's
//!   `GUICtrlCreateCombo(text, ...)` inserts a non-empty initial text as the
//!   first item and selects it; an empty initial text leaves no selection
//!   (`GUICtrlRead` → `""`). Then each non-empty `$COMBO[$C]` is applied with
//!   `GUICtrlSetData`: if it matches an existing item (case-insensitively,
//!   as AutoIt's ComboBox lookup does) that item becomes the selected one and
//!   no duplicate is added; otherwise it is appended (without changing the
//!   selection). This reproduces the observed AutoIt item counts/selections,
//!   including an unmatched default text staying as the first selected item.
//!   `GUICtrlRead` of the ComboBox in the result is its selected text (empty
//!   when nothing is selected).
//! * Buttons: OK `$_OK` at `(($GUIW - 68) / 3, 70, 68, 24)` with
//!   `BS_DEFPUSHBUTTON` and Cancel `$_NO` at `(2 * ($GUIW - 68) / 3, 70, 68,
//!   24)` with `BS_PUSHBUTTON` (both captions translated; the `$BS_BITMAP`
//!   defect is fixed as for the other dialogs). Coordinates use AutoIt's
//!   float division truncated to int (for width 300: OK 77, Cancel 154).
//! * `$DEF = ""` (the whole string is empty, 70620–70622) prefills the first
//!   input with `$LASTUSERINPUT`; an explicit `$DEF` whose first `|` part is
//!   empty does **not** substitute `$LASTUSERINPUT`. The first input
//!   (`$DUSERINPUTS[0]`) receives the initial focus (70623).
//! * Keyboard: Esc → Cancel (`$_NO`), Enter → OK (`$_OK`) mirroring the
//!   `ISPRESSED("1b"/"0d")` loop (70627–70634); `WM_CLOSE` cancels (port fix:
//!   the source does not handle `$GUI_EVENT_CLOSE`). Right clicks are ignored
//!   like the source.
//! * OK (70640–70659):
//!   - `$VALUES = 1`: reads the single input; if `$CLEAN = 1` applies
//!     `CLEANSTRING($RET)` in its default mode (`LOW = 1`, lowercase filename
//!     mode → [`modtool_features::translation::clean_string`] with
//!     [`modtool_features::translation::CleanStringMode::Lower`]). An empty
//!     result (raw or after cleaning) keeps the dialog open and leaves
//!     `$LASTUSERINPUT` untouched; a non-empty result stores the cleaned/raw
//!     text in `$LASTUSERINPUT` and returns [`GetUserValueResult::Single`].
//!   - `$VALUES > 1`: **no** `CLEANSTRING` is applied (`$CLEAN` only exists
//!     in the `$VALUES = 1` branch). `$LASTUSERINPUT` is set to the raw read
//!     of `$DUSERINPUTS[0]` (even when empty), the result is
//!     [`GetUserValueResult::Multi`] with every input read in order
//!     (`$DRESULT[0..$VALUES]`, ComboBox = selected text), and the dialog
//!     accepts immediately even when every value is empty.
//! * Cancel returns `None` in the port (the AutoIt function returns the empty
//!   string `$RET = ""`, indistinguishable from an accepted empty value in a
//!   multi-value result).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use modtool_features::translation::{CleanStringMode, clean_string};
use windows_sys::Win32::Foundation::{HWND, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, DeleteObject, GetDC, GetDeviceCaps, GetTextExtentPoint32W, HDC, HGDIOBJ,
    LOGPIXELSY, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, DispatchMessageW, GetSystemMetrics, IsWindow, MSG,
    MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, SendMessageW,
    SetForegroundWindow, TranslateMessage, WM_KEYDOWN, WM_QUIT,
};

use crate::form::{
    Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate, translation_de,
};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, wide};
use crate::overlay_ui::{
    DESATURATION_DEFAULT_STEP, Desaturation, DesaturationCapture, capture_window_client,
};
use crate::resources::Resources;

/// `$G_LVFONT` (38671).
const BOOKMAN: &str = "Bookman Old Style";
/// AutoIt's default dialog font when no `GUISetFont` call applies.
const SHELL: &str = "MS Shell Dlg";

/// `$COL_BACKCOLOR` (38611).
const BACKCOLOR: i32 = 14_340_007;
/// `$COL_YELLOW` (38609).
const YELLOW: i32 = 15_843_084;
/// `$COL_GREEN` (38605).
const GREEN: i32 = 10_547_360;
/// `$COL_RED` (38603).
const RED: i32 = 15_769_760;
/// Colour key `16711935` for `_WinAPI_SetLayeredWindowAttributes` (54428,
/// 55557, 55805).
const COLOR_KEY: u32 = 0x00FF_00FF;
/// Background of `GETUSERGUID` (`GUISetBkColor(14737568, ...)`, 55912).
const USER_GUID_BACKCOLOR: u32 = 0x00E0_E0A0;
/// `$GUI_WS_EX_PARENTDRAG` (drag handle pictures / label style flag).
const PARENTDRAG_EXSTYLE: i32 = 0x0010_0000;

/// `$G_BASEGUID` (38957): first GUID handed out by `GETFREEGUID`.
pub const LEGACY_GUID_BASE: &str = "1400000000";
/// `$G_GUID_MIN` (38600).
pub const GUID_MIN: u64 = 1_400_000_000;
/// `$G_GUID_MAX` (38601).
pub const GUID_MAX: u64 = 2_100_000_000;
/// `Sleep(750)` while `GETUSERGUID` shows `"invalid"` (55934).
pub const INVALID_MESSAGE_MS: u64 = 750;
/// File size constants of the AutoIt geometry.
const SHELL_W: i32 = 1600;
const SHELL_H: i32 = 692;
const GET2VAL_W: i32 = 220;
const GET2VAL_H: i32 = 200;
const YESNO_W: i32 = 400;
const USERVALUES_H: i32 = 210;
const USERVALUE_H: i32 = 110;
const USERGUID_W: i32 = 200;
const USERGUID_H: i32 = 104;
/// `$WIDTH` floor for `GETUSERVALUES` (keeps OK at x=20 and Cancel at
/// `$WIDTH-88` from overlapping; source callers pass 300).
const MIN_USERVALUES_WIDTH: i32 = 180;
/// `$WIDTH` floor for `GETUSERVALUE` (keeps OK at x=68 and Cancel at x=136
/// from overlapping at 272 px and the split inputs positive; source callers
/// pass 300).
pub const MIN_USERVALUE_WIDTH: i32 = 272;

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_Y: u32 = 0x59;
const VK_J: u32 = 0x4A;
const VK_N: u32 = 0x4E;

const SS_CENTER: i32 = 1;

thread_local! {
    /// `$G_USEDGUIDS` emulation for [`GetUserGuid`]'s default value.
    static USED_GUIDS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static GUID_SESSION_BASE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// `$LASTUSERINPUT` (39076): last accepted `GETUSERVALUES` name.
    static LAST_USER_INPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Seed the thread-local `$G_USEDGUIDS` list (e.g. from the application's
/// loaded GUID cache). Affects only the default value generated by
/// [`GetUserGuid`] when `$DEF` is empty.
pub fn set_used_guids(guids: &[u64]) {
    USED_GUIDS.with(|used| {
        *used.borrow_mut() = guids.to_vec();
    });
}

/// `$G_BASEGUID` and `$G_USEDGUIDS` of the running program. Without this
/// call (tests) the editors only look at their own catalog.
pub fn start_guid_session(base: u64, guids: &[u64]) {
    set_used_guids(guids);
    GUID_SESSION_BASE.with(|slot| slot.set(Some(base)));
}

/// `$G_BASEGUID` once [`start_guid_session`] ran.
pub fn guid_session_base() -> Option<u64> {
    GUID_SESSION_BASE.with(std::cell::Cell::get)
}

/// `ADDUSEDGUID` (57412): remember a mod GUID.
pub fn add_used_guid(guid: u64) {
    USED_GUIDS.with(|used| {
        let mut used = used.borrow_mut();
        if guid >= GUID_MIN && !used.contains(&guid) {
            used.push(guid);
        }
    });
}

/// Current thread-local `$G_USEDGUIDS` list.
pub fn used_guids() -> Vec<u64> {
    USED_GUIDS.with(|used| used.borrow().clone())
}

/// Current `$LASTUSERINPUT` (39076).
pub fn last_user_input() -> String {
    LAST_USER_INPUT.with(|value| value.borrow().clone())
}

/// Set `$LASTUSERINPUT` (used by the app to seed/reset the shared default).
pub fn set_last_user_input(value: &str) {
    LAST_USER_INPUT.with(|slot| {
        *slot.borrow_mut() = value.to_owned();
    });
}

// ---------------------------------------------------------------------------
// Shared modal desaturation guard: DESATURATEGUI_ON / _OFF (74559–74581)
// ---------------------------------------------------------------------------

/// Default `$G_DESATURATE_VALUE` (38341, default 0 at 55134; `desaturate_value`
/// in `AssetEditor.ini` defaults to 0): `DESATURATEGUI_ON` returns 0 at 74560
/// while the value is 0, so nothing is dimmed until the user configures it.
pub const DESATURATE_DEFAULT: i32 = 0;

thread_local! {
    /// Thread-local test/embedding override of `$G_DESATURATE_VALUE`
    /// (`None` = read `AssetEditor.ini`). Like `$G_USEDGUIDS` above this stays
    /// per thread so parallel tests cannot affect each other's dialogs.
    static DESATURATION_OVERRIDE: Cell<Option<i32>> = const { Cell::new(None) };
}

/// Set a thread-local override of `$G_DESATURATE_VALUE` used by
/// [`ModalDesaturation`] and [`desaturation_value`] (`None` restores loading
/// `AssetEditor.ini`). Intended for tests/embedders selecting a setting
/// without an INI file.
pub fn set_desaturation_override(value: Option<i32>) {
    DESATURATION_OVERRIDE.with(|slot| slot.set(value));
}

/// Current thread-local `$G_DESATURATE_VALUE` override, if any.
pub fn desaturation_override() -> Option<i32> {
    DESATURATION_OVERRIDE.with(|slot| slot.get())
}

/// `desaturate_value` loaded from `AssetEditor.ini` under `app_dir` via
/// `Settings::load`; a missing or unreadable INI yields
/// [`DESATURATE_DEFAULT`] (0), like `INILOAD` (55134).
pub fn desaturation_value_in(app_dir: &Path) -> i32 {
    modtool_features::settings::Settings::load(app_dir)
        .map(|load| load.settings.desaturate_value)
        .unwrap_or(DESATURATE_DEFAULT)
}

/// `$G_DESATURATE_VALUE` for a dialog: the thread-local override if set,
/// otherwise `desaturation_value_in(settings_ui::settings_app_root(resources))`.
pub fn desaturation_value(resources: &Resources) -> i32 {
    if let Some(value) = desaturation_override() {
        return value;
    }
    desaturation_value_in(&crate::settings_ui::settings_app_root(resources))
}

/// Diagnostics snapshot of an active [`ModalDesaturation`] guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesaturationStatus {
    /// Disabled/desaturated parent window.
    pub parent: HWND,
    /// `$SATURATION` argument passed to `DESATURATEGUI_ON`.
    pub saturation: i32,
    /// `$STEP` argument (`-20` unless a call site overrides it).
    pub step: i32,
    /// Whether the desaturated frame was painted in an overlay child.
    pub painted: bool,
    /// Overlay child `STATIC` handle (`None` when capture/overlay failed).
    pub overlay: Option<HWND>,
}

/// Raw handles are stored as `isize` so the registry stays `Send`; the values
/// are only returned as [`HWND`] diagnostics.
#[derive(Debug, Clone, Copy)]
struct ActiveDesaturation {
    parent: isize,
    saturation: i32,
    step: i32,
    painted: bool,
    overlay: isize,
}

static ACTIVE_DESATURATIONS: Mutex<Vec<ActiveDesaturation>> = Mutex::new(Vec::new());

fn register_desaturation(status: DesaturationStatus) {
    if let Ok(mut active) = ACTIVE_DESATURATIONS.lock() {
        let entry = ActiveDesaturation {
            parent: status.parent as isize,
            saturation: status.saturation,
            step: status.step,
            painted: status.painted,
            overlay: status.overlay.map_or(0, |hwnd| hwnd as isize),
        };
        if let Some(existing) = active.iter_mut().find(|item| item.parent == entry.parent) {
            *existing = entry;
        } else {
            active.push(entry);
        }
    }
}

fn unregister_desaturation(parent: HWND) {
    if let Ok(mut active) = ACTIVE_DESATURATIONS.lock() {
        let parent = parent as isize;
        if let Some(index) = active.iter().position(|entry| entry.parent == parent) {
            active.remove(index);
        }
    }
}

/// Snapshot of the active modal desaturation guard for `parent`, if any
/// (diagnostics/test helper; registered only while a [`ModalDesaturation`]
/// holds a real `overlay_ui::Desaturation` guard).
pub fn active_desaturation(parent: HWND) -> Option<DesaturationStatus> {
    ACTIVE_DESATURATIONS.lock().ok().and_then(|active| {
        active
            .iter()
            .find(|entry| entry.parent == parent as isize)
            .map(|entry| DesaturationStatus {
                parent: entry.parent as HWND,
                saturation: entry.saturation,
                step: entry.step,
                painted: entry.painted,
                overlay: (entry.overlay != 0).then_some(entry.overlay as HWND),
            })
    })
}

/// `DESATURATEGUI_ON` / `DESATURATEGUI_OFF` guard owned by a blocking modal
/// dialog for its lifetime.
///
/// Mirrors 74559–74581 / 74541–74558 through `overlay_ui::Desaturation`:
/// when enabled and the parent is alive, the parent is disabled and its client
/// area captured/desaturated in a child overlay (`painted() == true`), or
/// guard-only when capture fails/blank (`painted() == false`, parent still
/// disabled). Dropping the guard or calling [`Self::off`] destroys the overlay
/// and re-enables/foregrounds the parent. When `$G_DESATURATE_VALUE == 0`
/// (default), the parent is null/dead, or another guard already holds
/// `overlay_ui`'s single `$G_DESATURATEGUI` slot (74561), `active()` is
/// `false`; callers keep their plain `EnableWindow(parent, FALSE/TRUE)`
/// fallback.
#[derive(Debug)]
pub struct ModalDesaturation {
    parent: HWND,
    saturation: i32,
    step: i32,
    enabled: bool,
    guard: Option<Desaturation>,
}

impl ModalDesaturation {
    /// `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` (default `$STEP = -20`,
    /// 74559). `active()` is false when the setting is 0 (74560).
    pub fn on(parent: HWND, resources: &Resources) -> Self {
        let saturation = desaturation_value(resources);
        Self::create(
            parent,
            saturation,
            DESATURATION_DEFAULT_STEP,
            saturation != 0,
        )
    }

    /// Fixed-saturation call sites such as
    /// `DESATURATEGUI_ON($PARENT, -50, -25)` (effect list 68127); still gated
    /// by `$G_DESATURATE_VALUE == 0` (74560).
    pub fn fixed(parent: HWND, resources: &Resources, saturation: i32, step: i32) -> Self {
        let enabled = desaturation_value(resources) != 0 && saturation != 0;
        Self::create(parent, saturation, step, enabled)
    }

    /// `GUITRANSLATOR`'s own dimming (74593–74611): the source captures and
    /// desaturates the parent from 0 to -100 in steps of -5 unconditionally
    /// (it does not call `DESATURATEGUI_ON`, so `$G_DESATURATE_VALUE == 0`
    /// does not disable it).
    pub fn unconditional(parent: HWND, saturation: i32, step: i32) -> Self {
        Self::create(parent, saturation, step, saturation != 0)
    }

    /// Test/evidence seam: [`Self::unconditional`] with an injected capture
    /// callback passed to `Desaturation::on_with_capture` (same validation,
    /// single-slot rule, overlay creation and cleanup).
    pub fn with_capture(
        parent: HWND,
        saturation: i32,
        step: i32,
        capture: DesaturationCapture<'_>,
    ) -> Self {
        Self::build(parent, saturation, step, saturation != 0, Some(capture))
    }

    fn create(parent: HWND, saturation: i32, step: i32, enabled: bool) -> Self {
        Self::build(parent, saturation, step, enabled, None)
    }

    fn build(
        parent: HWND,
        saturation: i32,
        step: i32,
        enabled: bool,
        capture: Option<DesaturationCapture<'_>>,
    ) -> Self {
        let live = enabled && !parent.is_null() && unsafe { IsWindow(parent) != 0 };
        let guard = if live && saturation != 0 {
            // Publish the entry before `Desaturation::on_with_capture` disables
            // the parent: observers that wait for `IsWindowEnabled(parent) == 0`
            // then never race with guard finalisation.
            register_desaturation(DesaturationStatus {
                parent,
                saturation,
                step,
                painted: false,
                overlay: None,
            });
            let guard = match capture {
                Some(capture) => Desaturation::on_with_capture(parent, saturation, step, capture),
                None => Desaturation::on_with_capture(parent, saturation, step, &|parent, rect| {
                    capture_window_client(parent, rect)
                }),
            };
            if let Some(guard) = &guard {
                register_desaturation(DesaturationStatus {
                    parent,
                    saturation,
                    step,
                    painted: guard.painted(),
                    overlay: guard.overlay_hwnd(),
                });
            } else {
                unregister_desaturation(parent);
            }
            guard
        } else {
            None
        };
        Self {
            parent,
            saturation,
            step,
            enabled,
            guard,
        }
    }

    /// Whether a real `Desaturation` guard is held (parent disabled/shaded).
    pub fn active(&self) -> bool {
        self.guard.is_some()
    }

    /// Whether the call itself was enabled (setting non-zero / unconditional).
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Whether the desaturated frame was painted in an overlay child.
    pub fn painted(&self) -> bool {
        self.guard.as_ref().is_some_and(|guard| guard.painted())
    }

    /// Parent handle passed to `DESATURATEGUI_ON`.
    pub fn parent(&self) -> HWND {
        self.parent
    }

    /// Saturation passed to `DESATURATEGUI_ON`.
    pub fn saturation(&self) -> i32 {
        self.saturation
    }

    /// Step passed to `DESATURATEGUI_ON` (`-20` by default).
    pub fn step(&self) -> i32 {
        self.step
    }

    /// Overlay child handle when painted.
    pub fn overlay_hwnd(&self) -> Option<HWND> {
        self.guard.as_ref().and_then(|guard| guard.overlay_hwnd())
    }

    /// Why the effect was not painted (`None` when painted or inactive).
    pub fn last_error(&self) -> Option<&str> {
        self.guard.as_ref().and_then(|guard| guard.last_error())
    }

    /// Underlying `overlay_ui::Desaturation` guard, when active.
    pub fn guard(&self) -> Option<&Desaturation> {
        self.guard.as_ref()
    }

    /// `DESATURATEGUI_OFF`: release the guard now (restores the parent).
    pub fn off(mut self) {
        self.release();
    }

    fn release(&mut self) {
        if let Some(guard) = self.guard.take() {
            guard.off();
            unregister_desaturation(self.parent);
        }
    }
}

impl Drop for ModalDesaturation {
    fn drop(&mut self) {
        self.release();
    }
}

fn leak(text: impl Into<String>) -> &'static str {
    Box::leak(text.into().into_boxed_str())
}

/// Leak one resolved string for both the English and German `ControlSpec`
/// slots (used for caller-provided text that was already translated for the
/// current language).
fn leak_both(text: impl Into<String>) -> (&'static str, &'static str) {
    let leaked = leak(text);
    (leaked, leaked)
}

/// English source key + original `trans_ger.xml` translation for a fixed
/// caption (`GUI_TRANSLATE` string); `NativeForm` picks the slot by language.
fn text_pair(key: &str) -> (&'static str, &'static str) {
    let english = leak(key.to_owned());
    let german = translation_de(key).unwrap_or(english);
    (english, german)
}

/// Template for a runtime `ControlSpec` (neutral defaults; every builder
/// overrides the fields that differ from the AutoIt call).
fn base_spec(function: &'static str, font: FontSpec) -> ControlSpec {
    ControlSpec {
        instance: "",
        line: 0,
        function,
        kind: Kind::Label,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect: Rect::new(0, 0, 0, 0),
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
        font,
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

fn live_parent(parent: HWND) -> Option<HWND> {
    if !parent.is_null() && unsafe { IsWindow(parent) != 0 } {
        Some(parent)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// `_STRINGSIZE` (37168–37328): wrapped text box height used by YESNO
// ---------------------------------------------------------------------------

/// Replace lone CR / lone LF with CRLF (`_STRINGSIZE` line 37253).
fn normalize_crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\r\n");
            }
            '\n' => out.push_str("\r\n"),
            other => out.push(other),
        }
    }
    out
}

unsafe fn text_extent(dc: HDC, text: &str) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut size: SIZE = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetTextExtentPoint32W(dc, units.as_ptr(), units.len() as i32, &mut size) };
    if ok == 0 { (0, 0) } else { (size.cx, size.cy) }
}

/// Greedy word-wrap line count/height of `_STRINGSIZE` lines 37249–37321.
fn measure_lines_height(dc: HDC, text: &str, max_width: i32) -> i32 {
    let normalized = normalize_crlf(text);
    let lines: Vec<&str> = normalized.split("\r\n").collect();
    let mut line_height = 0;
    let mut line_width = 0;
    for line in &lines {
        let (w, h) = unsafe { text_extent(dc, line) };
        line_width = line_width.max(w);
        line_height = line_height.max(h);
    }
    if max_width == 0 || line_width <= max_width {
        // `$AVSIZE_INFO[3] = ($ASLINES[0] * $ILINE_HEIGHT) + 4` (37321).
        return lines.len() as i32 * line_height + 4;
    }
    let mut line_count = 0i32;
    for line in lines {
        let (w, _) = unsafe { text_extent(dc, line) };
        if w < max_width - 4 {
            line_count += 1;
            continue;
        }
        let mut rest: Vec<char> = line.chars().collect();
        while !rest.is_empty() {
            // `$ILAST_WORD` is the number of characters before the last space
            // seen before the width limit is reached.
            let mut last_word = 0usize;
            let mut break_at: Option<usize> = None;
            for i in 1..=rest.len() {
                if rest[i - 1] == ' ' {
                    last_word = i - 1;
                }
                let prefix: String = rest[..i].iter().collect();
                if unsafe { text_extent(dc, &prefix) }.0 >= max_width - 4 {
                    break_at = Some(i);
                    break;
                }
            }
            line_count += 1;
            let Some(_) = break_at else {
                // The remainder fits: it is the last wrapped line.
                break;
            };
            let keep = if last_word > 0 {
                last_word
            } else {
                // Original `_STRINGSIZE` errors out (no space to wrap at) and
                // returns a zeroed box; fixed: hard-break the long word.
                let mut take = 1usize;
                for k in 1..=rest.len() {
                    let prefix: String = rest[..k].iter().collect();
                    if unsafe { text_extent(dc, &prefix) }.0 >= max_width - 4 {
                        break;
                    }
                    take = k;
                }
                take
            };
            let next: String = rest[keep..].iter().collect();
            let trimmed = next.trim_start();
            if trimmed.is_empty() {
                break;
            }
            rest = trimmed.chars().collect();
        }
    }
    line_count * line_height + 4
}

fn fallback_strings_height(text: &str, size_pt: f32, max_width: i32) -> i32 {
    let line_height = ((size_pt * 96.0 / 72.0).round() as i32).max(1);
    let approx_char = (size_pt * 0.65).max(1.0);
    let per_line = if max_width > 0 {
        ((max_width as f32) / approx_char).floor().max(1.0) as usize
    } else {
        usize::MAX
    };
    let normalized = normalize_crlf(text);
    let mut lines = 0i32;
    for line in normalized.split("\r\n") {
        let count = line.chars().count();
        lines += if per_line == usize::MAX {
            1
        } else {
            count.div_ceil(per_line).max(1) as i32
        };
    }
    lines * line_height + 4
}

/// Port of the `_STRINGSIZE` height result (`$BOX[3]`, 37168–37328): measures
/// `text` with `CreateFontW` + `GetTextExtentPoint32W`, greedily wraps lines
/// wider than `max_width` at spaces (as the AutoIt helper does) and returns
/// `line_count * line_height + 4`.
///
/// Deliberate fix: a single word wider than `max_width` makes the AutoIt
/// helper `SetError` and return a zeroed box; here the word is hard-broken so
/// a real height is returned. Lazy `\r`/`\n` are normalised to `\r\n` first
/// (37253).
pub fn strings_size_height(
    text: &str,
    size_pt: f32,
    weight: u16,
    face: &str,
    max_width: i32,
) -> i32 {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return fallback_strings_height(text, size_pt, max_width);
        }
        let dpi = {
            let value = GetDeviceCaps(screen, LOGPIXELSY as i32);
            if value <= 0 { 96 } else { value }
        };
        let height = -(((size_pt * dpi as f32) / 72.0).round() as i32);
        let face_wide = wide(face);
        let font = CreateFontW(
            height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            1, // DEFAULT_CHARSET
            0,
            0,
            0,
            0,
            face_wide.as_ptr(),
        );
        if font.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return fallback_strings_height(text, size_pt, max_width);
        }
        let old = SelectObject(screen, font as HGDIOBJ);
        let result = measure_lines_height(screen, text, max_width);
        SelectObject(screen, old);
        let _ = DeleteObject(font as HGDIOBJ);
        ReleaseDC(std::ptr::null_mut(), screen);
        result
    }
}

// ---------------------------------------------------------------------------
// Modal message pump
// ---------------------------------------------------------------------------

/// Wait for input and pump all pending messages once. Only `WM_KEYDOWN` for
/// the keys in `intercept` becomes a [`UiEvent::Key`] (dialog shortcuts);
/// every other key is translated and dispatched normally so focused EDIT
/// controls receive typed characters.
fn pump_dialog(intercept: &[u32], timeout_ms: u32) -> (bool, Vec<UiEvent>) {
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, timeout_ms, QS_ALLINPUT);
    }
    let mut keys = Vec::new();
    let mut quit = false;
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if message.message == WM_QUIT {
                quit = true;
                break;
            }
            let vk = message.wParam as u32;
            if message.message == WM_KEYDOWN && intercept.contains(&vk) {
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                keys.push(UiEvent::Key {
                    vk,
                    ctrl,
                    window: message.hwnd as isize,
                });
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let mut events = drain_events();
    events.extend(keys);
    (quit, events)
}

/// Start a blocking modal loop: drop stale notifications, disable the parent
/// (when alive), show/foreground the dialog. Returns whether the parent was
/// disabled and must be re-enabled by [`end_modal`].
fn begin_modal(form: &NativeForm, parent: HWND) -> bool {
    let _ = drain_events();
    let alive = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    if alive {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    form.show();
    form.foreground();
    alive
}

/// `GUISwitch($PARENT)` + `WinActivate($PARENT)` (54441, 55642–55643,
/// 55841–55842, 55940–55941): re-enable and foreground the owner. Called
/// after the dialog window has been destroyed.
fn end_modal(parent: HWND, parent_alive: bool) {
    if parent_alive {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
}

// ===========================================================================
// GET2VAL (54408–54441) — F15
// ===========================================================================

/// Inputs of `GET2VAL($VAL1 = 3, $VAL2 = 3)` (54408): initial Width/Height
/// values. `val1`/`val2` are raw input strings (AutoIt's defaults are the
/// numbers 3, 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Get2ValOptions<'a> {
    /// `$VAL1` — initial text of `$IMODELWIDTH` (default `"3"`).
    pub val1: &'a str,
    /// `$VAL2` — initial text of `$IMODELHEIGHT` (default `"3"`).
    pub val2: &'a str,
}

impl Default for Get2ValOptions<'_> {
    fn default() -> Self {
        Self {
            val1: "3",
            val2: "3",
        }
    }
}

/// `GET2VAL` control table (54411–54426): `CREATEWINDOW(220, 200)` chrome,
/// "Model" heading, the three `_GUICTRLCREATELABELTIP` labels, Width/Height
/// labels (SS_CENTER|SS_CENTERIMAGE), the two CENTER inputs and the default OK
/// button.
fn get2val_specs(val1: &'static str, val2: &'static str) -> Vec<ControlSpec> {
    let base = base_spec("GET2VAL", FontSpec::new(10.0, 400, BOOKMAN));
    let chrome = |instance: &'static str, line: u32, image: &'static str, rect: Rect| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        image,
        exstyle_value: PARENTDRAG_EXSTYLE,
        ..base
    };
    let label = |instance: &'static str,
                 line: u32,
                 key: &str,
                 rect: Rect,
                 style: i32,
                 font: FontSpec,
                 fg: i32,
                 bg: i32,
                 tip: bool| {
        let text = text_pair(key);
        ControlSpec {
            instance,
            line,
            kind: Kind::Label,
            text_en: text.0,
            text_de: text.1,
            rect,
            style_value: style,
            font,
            fg,
            bg,
            tooltip_en: if tip { text.0 } else { "" },
            tooltip_de: if tip { text.1 } else { "" },
            ..base
        }
    };
    let input =
        |instance: &'static str, line: u32, var: &'static str, text: &'static str, rect: Rect| {
            ControlSpec {
                instance,
                line,
                kind: Kind::Input,
                var,
                text_en: text,
                text_de: text,
                rect,
                style_value: 1, // $ES_CENTER
                ..base
            }
        };
    let ok = text_pair("OK");
    vec![
        // CREATEWINDOW($GUIW, $GUIH) 67712–67720.
        chrome("G2V-01", 67713, "top_clear.bmp", Rect::new(0, 0, 220, 40)),
        chrome("G2V-02", 67714, "back_w.bmp", Rect::new(0, 40, 4, 160)),
        chrome("G2V-03", 67715, "back_e.bmp", Rect::new(216, 40, 4, 160)),
        chrome("G2V-04", 67716, "back_s.bmp", Rect::new(0, 196, 220, 4)),
        chrome("G2V-05", 67717, "back_sw.bmp", Rect::new(0, 184, 16, 16)),
        chrome("G2V-06", 67718, "back_se.bmp", Rect::new(204, 184, 16, 16)),
        chrome("G2V-07", 67719, "back_nw.bmp", Rect::new(0, 0, 16, 16)),
        chrome("G2V-08", 67720, "back_ne.bmp", Rect::new(204, 0, 16, 16)),
        // GUICtrlCreateLabel(GUI_TRANSLATE("Model"), 16, 4, $GUIW-108, 36)
        // (54413–54416): plain label, no tooltip.
        label(
            "G2V-09",
            54413,
            "Model",
            Rect::new(16, 4, GET2VAL_W - 108, 36),
            -1,
            FontSpec::new(20.0, 800, BOOKMAN),
            YELLOW,
            -2,
            false,
        ),
        label(
            "G2V-10",
            54418,
            "Unknown model size",
            Rect::new(16, 48, 186, 24),
            1,
            FontSpec::new(12.0, 800, BOOKMAN),
            128,
            -3,
            true,
        ),
        label(
            "G2V-11",
            54421,
            "Please enter:",
            Rect::new(16, 72, 186, 24),
            1,
            FontSpec::new(10.0, 400, BOOKMAN),
            -1,
            -3,
            true,
        ),
        label(
            "G2V-12",
            54422,
            "Width",
            Rect::new(16, 100, 60, 21),
            513, // $SS_CENTER | $SS_CENTERIMAGE
            FontSpec::new(10.0, 400, BOOKMAN),
            -1,
            -3,
            true,
        ),
        input(
            "G2V-13",
            54423,
            "$IMODELWIDTH",
            val1,
            Rect::new(16, 118, 60, 21),
        ),
        label(
            "G2V-14",
            54424,
            "Height",
            Rect::new(GET2VAL_W / 2 + 16, 100, 60, 21),
            513,
            FontSpec::new(10.0, 400, BOOKMAN),
            -1,
            -3,
            true,
        ),
        input(
            "G2V-15",
            54425,
            "$IMODELHEIGHT",
            val2,
            Rect::new(GET2VAL_W / 2 + 16, 118, 60, 21),
        ),
        ControlSpec {
            instance: "G2V-16",
            line: 54426,
            kind: Kind::Button,
            var: "$BTOK",
            text_en: ok.0,
            text_de: ok.1,
            rect: Rect::new(GET2VAL_W / 2 - 38, GET2VAL_H - 40, 80, 24),
            style_value: 1, // $BS_DEFPUSHBUTTON
            tooltip_en: ok.0,
            tooltip_de: ok.1,
            ..base
        },
    ]
}

/// Non-blocking `GET2VAL` dialog core.
pub struct Get2Val {
    pub form: NativeForm,
    pub parent: HWND,
    /// `Some((width, height))` after OK; `None` on cancel/close.
    pub result: Option<(String, String)>,
    pub done: bool,
    pub accepted: bool,
}

impl Get2Val {
    /// Create and show the dialog (`$ENTER2GUI`, 54411–54429).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &Get2ValOptions<'_>,
    ) -> Result<Self, String> {
        let val1 = leak(options.val1);
        let val2 = leak(options.val2);
        let specs: &'static [ControlSpec] = Box::leak(get2val_specs(val1, val2).into_boxed_slice());
        let window = WindowSpec {
            title: "",
            width: GET2VAL_W,
            height: GET2VAL_H,
            style: 0x8000_0000,   // $WS_POPUP
            exstyle: 0x0008_0000, // $WS_EX_LAYERED
            color_key: COLOR_KEY,
            background: BACKCOLOR as u32,
            function: "GET2VAL",
            source_line: 54411,
        };
        let owner = live_parent(parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: owner.map(|_| ((SHELL_W - GET2VAL_W) / 2, (SHELL_H - GET2VAL_H) / 2)),
            },
        )?;
        let dialog = Self {
            form,
            parent,
            result: None,
            done: false,
            accepted: false,
        };
        dialog.form.show();
        dialog.form.foreground();
        dialog.form.set_focus_var("$IMODELWIDTH");
        Ok(dialog)
    }

    /// `Case $BTOK` (54433–54438): read both inputs, raw strings.
    pub fn accept(&mut self) -> bool {
        if self.done {
            return true;
        }
        self.result = Some((
            self.form.text("$IMODELWIDTH"),
            self.form.text("$IMODELHEIGHT"),
        ));
        self.accepted = true;
        self.done = true;
        true
    }

    /// Cancel/close (added: the source has no cancel path).
    pub fn cancel(&mut self) -> bool {
        self.result = None;
        self.accepted = false;
        self.done = true;
        true
    }

    /// Process one UI event; returns `true` when the dialog is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => self.cancel(),
            UiEvent::Key { vk, .. } => match vk {
                VK_RETURN => self.accept(),
                VK_ESCAPE => self.cancel(),
                _ => false,
            },
            UiEvent::Command { window, id, code }
                if window == hwnd
                    && code == 0
                    && self.form.var_by_control_id(id) == Some("$BTOK") =>
            {
                self.accept()
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`get2val`].
    pub fn run(mut self) -> Option<(String, String)> {
        let parent = self.parent;
        let parent_alive = begin_modal(&self.form, parent);
        self.form.set_focus_var("$IMODELWIDTH");
        let mut quit = false;
        while !self.done {
            let (q, events) = pump_dialog(&[VK_RETURN, VK_ESCAPE], 10);
            if q {
                quit = true;
                break;
            }
            for event in events {
                if self.handle_event(event) {
                    break;
                }
            }
        }
        if quit && !self.done {
            self.cancel();
        }
        let result = self.result.take();
        drop(self);
        end_modal(parent, parent_alive);
        result
    }
}

/// Blocking `GET2VAL` (54408–54441): asks for the model width and height
/// relative to `parent`. Returns `None` only when cancelled/closed.
pub fn get2val(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &Get2ValOptions<'_>,
) -> Option<(String, String)> {
    match Get2Val::open(parent, lang, resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: GET2VAL dialog could not be created: {error}");
            None
        }
    }
}

// ===========================================================================
// YESNO (55523–55645) — F18
// ===========================================================================

/// Three-way result of `YESNO` (`$RET`: 0 cancel, 1 yes, 2 no; `$ANSYES` = 1,
/// `$ANSNO` = 2, lines 38573–38574).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum YesNoResult {
    /// `$RET = 0`: Escape, cancel button, right click, close or `$CLOSE` delay.
    #[default]
    Cancel = 0,
    /// `$RET = 1`: Yes button, Enter, Y or J.
    Yes = 1,
    /// `$RET = 2`: No button or N.
    No = 2,
}

impl YesNoResult {
    /// The AutoIt numeric return value (0/1/2).
    pub fn as_i32(self) -> i32 {
        self as i32
    }

    /// `= $ANSYES`.
    pub fn is_yes(self) -> bool {
        self == Self::Yes
    }

    /// `= $ANSNO`.
    pub fn is_no(self) -> bool {
        self == Self::No
    }
}

/// Inputs of `YESNO($HEADER = "", $TEXT = "", $MODE = 1, $PARENT = -1,
/// $CLOSE = 0, $FMT = $SS_CENTER)` (55523).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YesNoOptions<'a> {
    /// `$HEADER` — already translated by the caller; empty = bare frame
    /// (`CREATEFRAME`, no header label, 40 px shorter).
    pub header: &'a str,
    /// `$TEXT` — already translated by the caller; empty becomes the source
    /// literal `"This is a question"` (not translated, 18 pt font).
    pub text: &'a str,
    /// `$MODE` — `0`: Yes/No/Cancel; anything else: Yes/No with Cancel hidden.
    pub mode: i32,
    /// `$CLOSE` — `> 0`: no buttons, show for this many milliseconds and
    /// return [`YesNoResult::Cancel`] (0); `0`: interactive.
    pub close: i32,
    /// `$FMT` — accepted for signature parity; the source computes
    /// `BitOR($SS_CENTER, 0)` and never uses `$FMT`, so the label is always
    /// centred here as well.
    pub fmt: i32,
}

impl Default for YesNoOptions<'_> {
    fn default() -> Self {
        Self {
            header: "",
            text: "",
            mode: 1,
            close: 0,
            fmt: SS_CENTER,
        }
    }
}

/// `YESNO` control table (55550–55592): chrome (`CREATEFRAME` or
/// `CREATEWINDOW`), optional header label, centred text label and the
/// Yes/No/Cancel buttons of `$MODE` (none when `$CLOSE > 0`).
#[allow(clippy::too_many_arguments)]
fn yesno_specs(
    options: &YesNoOptions<'_>,
    header: &'static str,
    text: &'static str,
    box_h: i32,
    font_size: f32,
    gui_h: i32,
) -> Vec<ControlSpec> {
    let base = base_spec("YESNO", FontSpec::new(8.5, 400, SHELL));
    let pic = |instance: &'static str, line: u32, image: &'static str, rect: Rect| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        image,
        exstyle_value: PARENTDRAG_EXSTYLE,
        ..base
    };
    let mut specs = Vec::with_capacity(13);
    if header.is_empty() {
        // CREATEFRAME($GUIW, $GUIH) 67733–67739.
        specs.push(pic(
            "YN-01",
            67735,
            "back_s.bmp",
            Rect::new(0, 0, YESNO_W, 4),
        ));
        specs.push(pic("YN-02", 67736, "back_w.bmp", Rect::new(0, 0, 4, gui_h)));
        specs.push(pic(
            "YN-03",
            67737,
            "back_e.bmp",
            Rect::new(YESNO_W - 4, 0, 4, gui_h),
        ));
        specs.push(pic(
            "YN-04",
            67738,
            "back_s.bmp",
            Rect::new(0, gui_h - 4, YESNO_W, 4),
        ));
    } else {
        // CREATEWINDOW($GUIW, $GUIH) 67711–67732 (MODE = 0).
        specs.push(pic(
            "YN-01",
            67713,
            "top_clear.bmp",
            Rect::new(0, 0, YESNO_W, 40),
        ));
        specs.push(pic(
            "YN-02",
            67714,
            "back_w.bmp",
            Rect::new(0, 40, 4, gui_h - 40),
        ));
        specs.push(pic(
            "YN-03",
            67715,
            "back_e.bmp",
            Rect::new(YESNO_W - 4, 40, 4, gui_h - 40),
        ));
        specs.push(pic(
            "YN-04",
            67716,
            "back_s.bmp",
            Rect::new(0, gui_h - 4, YESNO_W, 4),
        ));
        specs.push(pic(
            "YN-05",
            67717,
            "back_sw.bmp",
            Rect::new(0, gui_h - 16, 16, 16),
        ));
        specs.push(pic(
            "YN-06",
            67718,
            "back_se.bmp",
            Rect::new(YESNO_W - 16, gui_h - 16, 16, 16),
        ));
        specs.push(pic("YN-07", 67719, "back_nw.bmp", Rect::new(0, 0, 16, 16)));
        specs.push(pic(
            "YN-08",
            67720,
            "back_ne.bmp",
            Rect::new(YESNO_W - 16, 0, 16, 16),
        ));
    }
    let mut dy = 20;
    if !header.is_empty() {
        specs.push(ControlSpec {
            instance: "YN-HDR",
            line: 55561,
            kind: Kind::Label,
            text_en: header,
            text_de: header,
            rect: Rect::new(16, 4, YESNO_W - 16, 36),
            font: FontSpec::new(20.0, 600, BOOKMAN),
            fg: YELLOW,
            bg: -2,
            ..base
        });
        dy = 56; // 55565
    }
    specs.push(ControlSpec {
        instance: "YN-TXT",
        line: 55567,
        kind: Kind::Label,
        text_en: text,
        text_de: text,
        rect: Rect::new(8, dy, YESNO_W - 16, box_h),
        style_value: 1, // BitOR($SS_CENTER, 0) — the source ignores $FMT.
        exstyle_value: PARENTDRAG_EXSTYLE,
        font: FontSpec::new(font_size, 400, BOOKMAN),
        fg: 0,
        bg: -2,
        ..base
    });
    if options.close <= 0 {
        let button = |instance: &'static str,
                      line: u32,
                      var: &'static str,
                      key: &str,
                      rect: Rect,
                      bg: i32,
                      font: FontSpec,
                      visible: bool| {
            let caption = text_pair(key);
            ControlSpec {
                instance,
                line,
                kind: Kind::Button,
                var,
                text_en: caption.0,
                text_de: caption.1,
                rect,
                // $BS_BITMAP / BitOR($BS_BITMAP, $BS_DEFPUSHBUTTON) in the
                // source; fixed to plain push buttons so captions show.
                style_value: 0,
                font,
                fg: -1,
                bg,
                visible,
                tooltip_en: caption.0,
                tooltip_de: caption.1,
                ..base
            }
        };
        let bold = FontSpec::new(11.0, 700, BOOKMAN);
        let button_y = gui_h - 40;
        if options.mode == 0 {
            // 1*(400-3*80)/4 = 40, 2*(400-3*80)/4+80 = 160,
            // 3*(400-3*80)/4+160 = 280 (55573–55581).
            specs.push(button(
                "YN-09",
                55573,
                "$_YES",
                "Yes",
                Rect::new(40, button_y, 80, 24),
                GREEN,
                bold,
                true,
            ));
            specs.push(button(
                "YN-10",
                55576,
                "$_NO",
                "No",
                Rect::new(160, button_y, 80, 24),
                RED,
                bold,
                true,
            ));
            specs.push(button(
                "YN-11",
                55579,
                "$_CANCEL",
                "Cancel",
                Rect::new(280, button_y, 80, 24),
                YELLOW,
                bold,
                true,
            ));
        } else {
            // 1*(400-2*80)/3 = 80, 2*(400-2*80)/3+80 = 240, 400/2-40 = 160
            // (55583–55590: Cancel created then hidden before GUICtrlSetFont,
            // so it keeps the default 8.5 pt MS Shell Dlg font).
            specs.push(button(
                "YN-09",
                55583,
                "$_YES",
                "Yes",
                Rect::new(80, button_y, 80, 24),
                GREEN,
                bold,
                true,
            ));
            specs.push(button(
                "YN-10",
                55586,
                "$_NO",
                "No",
                Rect::new(240, button_y, 80, 24),
                RED,
                bold,
                true,
            ));
            specs.push(button(
                "YN-11",
                55589,
                "$_CANCEL",
                "Cancel",
                Rect::new(160, button_y, 80, 24),
                -3,
                FontSpec::new(8.5, 400, SHELL),
                false,
            ));
        }
    }
    specs
}

/// Non-blocking `YESNO` dialog core.
pub struct YesNo {
    pub form: NativeForm,
    pub parent: HWND,
    pub result: YesNoResult,
    pub done: bool,
    /// `$CLOSE` in milliseconds (`> 0` = timed, button-less display).
    pub close_ms: i32,
    /// When the dialog was opened (start of the `$CLOSE` delay).
    pub opened_at: Instant,
}

const YESNO_KEYS: [u32; 5] = [VK_ESCAPE, VK_RETURN, VK_Y, VK_J, VK_N];

impl YesNo {
    /// Build and show the dialog (55523–55595).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &YesNoOptions<'_>,
    ) -> Result<Self, String> {
        let text_len = options.text.chars().count();
        let text = if options.text.is_empty() {
            "This is a question" // 55536 (raw literal, not translated)
        } else {
            options.text
        };
        // 55530–55540: $FONT_SIZE = 12, or 18 when $TLEN < 24 ($TLEN is taken
        // before the empty-text default substitution). $FONT_WEIGHT = 200 is
        // only used for _STRINGSIZE; the label uses $FW_NORMAL (400).
        let font_size: f32 = if text_len < 24 { 18.0 } else { 12.0 };
        let box_h = strings_size_height(text, font_size, 200, BOOKMAN, YESNO_W - 16);
        let full_h = box_h + 80 + 60; // 55542–55543
        let gui_h = if options.header.is_empty() {
            full_h - 40 // 55547–55549
        } else {
            full_h
        };
        let y_offset = (SHELL_H - full_h) / 2; // 55544–55545 (before -40)
        let header = leak(options.header);
        let text = leak(text);
        let specs: &'static [ControlSpec] = Box::leak(
            yesno_specs(options, header, text, box_h, font_size, gui_h).into_boxed_slice(),
        );
        let window = WindowSpec {
            title: "",
            width: YESNO_W,
            height: gui_h,
            style: 0x8000_0000,   // $WS_POPUP
            exstyle: 0x0008_0000, // $WS_EX_LAYERED
            color_key: COLOR_KEY,
            background: BACKCOLOR as u32,
            function: "YESNO",
            source_line: 55550,
        };
        let owner = live_parent(parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: owner.map(|_| ((SHELL_W - YESNO_W) / 2, y_offset)),
            },
        )?;
        let dialog = Self {
            form,
            parent,
            result: YesNoResult::Cancel,
            done: false,
            close_ms: options.close.max(0),
            opened_at: Instant::now(),
        };
        dialog.form.show();
        dialog.form.foreground();
        Ok(dialog)
    }

    fn finish(&mut self, result: YesNoResult) -> bool {
        self.result = result;
        self.done = true;
        true
    }

    /// Expire the `$CLOSE` delay at `now` (for `$CLOSE <= 0` this only
    /// reports `done`).
    pub fn tick_at(&mut self, now: Instant) -> bool {
        if !self.done
            && self.close_ms > 0
            && now.saturating_duration_since(self.opened_at)
                >= Duration::from_millis(self.close_ms as u64)
        {
            self.result = YesNoResult::Cancel;
            self.done = true;
        }
        self.done
    }

    /// Process one UI event; returns `true` when the dialog is finished.
    /// With `$CLOSE > 0` input is ignored (the source only `Sleep`s).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        if self.close_ms > 0 {
            return self.tick_at(Instant::now());
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => self.finish(YesNoResult::Cancel),
            UiEvent::ContextMenu { window, .. } if window == hwnd => {
                // $GUI_EVENT_SECONDARYUP, $_CANCEL -> 0 (55629–55631).
                self.finish(YesNoResult::Cancel)
            }
            UiEvent::Key { vk, .. } => {
                // ISPRESSED("1b"/"0d"/"59"/"4a"/"4e"), 55600–55625.
                let result = match vk {
                    VK_ESCAPE => Some(YesNoResult::Cancel),
                    VK_RETURN | VK_Y | VK_J => Some(YesNoResult::Yes),
                    VK_N => Some(YesNoResult::No),
                    _ => None,
                };
                if let Some(result) = result {
                    self.finish(result);
                }
                self.done
            }
            UiEvent::Command { window, id, code } if window == hwnd && code == 0 => {
                match self.form.var_by_control_id(id) {
                    Some("$_YES") => self.finish(YesNoResult::Yes),
                    Some("$_NO") => self.finish(YesNoResult::No),
                    Some("$_CANCEL") => self.finish(YesNoResult::Cancel),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`yes_no`].
    pub fn run(mut self) -> YesNoResult {
        let parent = self.parent;
        let parent_alive = begin_modal(&self.form, parent);
        let mut quit = false;
        while !self.done {
            if self.close_ms > 0 {
                self.tick_at(Instant::now());
                if self.done {
                    break;
                }
                let (q, _events) = pump_dialog(&[], 10);
                if q {
                    quit = true;
                    break;
                }
            } else {
                let (q, events) = pump_dialog(&YESNO_KEYS, 10);
                if q {
                    quit = true;
                    break;
                }
                for event in events {
                    if self.handle_event(event) {
                        break;
                    }
                }
            }
        }
        if quit && !self.done {
            self.result = YesNoResult::Cancel;
            self.done = true;
        }
        let result = self.result;
        drop(self);
        end_modal(parent, parent_alive);
        result
    }
}

/// Blocking `SHOWINFOMSG` (55501-55520): waits for OK, Esc or a right click,
/// or until `close_ms` is over.
pub fn run_info_msg(
    parent: HWND,
    options: &crate::infomsg_ui::InfoMsgOptions,
    resources: &Resources,
) {
    let mut message = match crate::infomsg_ui::show_info_msg(options, resources) {
        Ok(Some(message)) => message,
        Ok(None) => return,
        Err(error) => {
            eprintln!("warning: SHOWINFOMSG window could not be created: {error}");
            return;
        }
    };
    let parent_alive = begin_modal(message.form(), parent);
    while !message.tick() {
        let (quit, events) = pump_dialog(&[VK_ESCAPE], 10);
        if quit {
            break;
        }
        for event in events {
            message.handle_event(event);
        }
    }
    drop(message);
    end_modal(parent, parent_alive);
}

/// Blocking `YESNO` (55523–55645): returns [`YesNoResult::Yes`] (1),
/// [`YesNoResult::No`] (2) or [`YesNoResult::Cancel`] (0).
pub fn yes_no(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &YesNoOptions<'_>,
) -> YesNoResult {
    match YesNo::open(parent, lang, resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: YESNO dialog could not be created: {error}");
            YesNoResult::Cancel
        }
    }
}

// ===========================================================================
// GETUSERVALUES (55786–55844) — F21
// ===========================================================================

/// Inputs of `GETUSERVALUES($TEXT = "", $PARENT = "", $DEF = "", $CLEAN = 1,
/// $WIDTH = 300, $ISTYLE = -1, $DEFDESC = "")` (55786).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetUserValuesOptions<'a> {
    /// `$TEXT` — heading label (translated through `translate(lang, ...)`,
    /// like `_GUICTRLCREATELABELTIP`).
    pub text: &'a str,
    /// `$DEF` — initial name; empty shows `$LASTUSERINPUT` instead.
    pub default_name: &'a str,
    /// `$CLEAN = 1` — run `CLEANSTRING` (`LOW = 1`) over name and description
    /// on OK.
    pub clean: bool,
    /// `$WIDTH = 300` — dialog width (clamped to at least 180).
    pub width: i32,
    /// `$ISTYLE = -1` — style of the name input (`$DUSERINPUT`).
    pub style: i32,
    /// `$DEFDESC` — initial description input text (`$DUSERINPUT2`).
    pub default_desc: &'a str,
}

impl Default for GetUserValuesOptions<'_> {
    fn default() -> Self {
        Self {
            text: "",
            default_name: "",
            clean: true,
            width: 300,
            style: -1,
            default_desc: "",
        }
    }
}

/// `GETUSERVALUES` control table (55797–55804): `CREATEFRAME($WIDTH, 210)`,
/// heading, name input, "Description" caption, description input, OK and
/// right-aligned Cancel.
fn get_user_values_specs(
    options: &GetUserValuesOptions<'_>,
    width: i32,
    default_name: &'static str,
    default_desc: &'static str,
    heading: (&'static str, &'static str),
) -> Vec<ControlSpec> {
    let base = base_spec("GETUSERVALUES", FontSpec::new(10.0, 400, BOOKMAN));
    let pic = |instance: &'static str, line: u32, image: &'static str, rect: Rect| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        image,
        exstyle_value: PARENTDRAG_EXSTYLE,
        ..base
    };
    let (text_en, text_de) = heading;
    let (desc_en, desc_de) = text_pair("Description");
    let (ok_en, ok_de) = text_pair("OK");
    let (cancel_en, cancel_de) = text_pair("Cancel");
    vec![
        // CREATEFRAME($GUIW, $GUIH) 67733–67739.
        pic("GUV-01", 67735, "back_s.bmp", Rect::new(0, 0, width, 4)),
        pic(
            "GUV-02",
            67736,
            "back_w.bmp",
            Rect::new(0, 0, 4, USERVALUES_H),
        ),
        pic(
            "GUV-03",
            67737,
            "back_e.bmp",
            Rect::new(width - 4, 0, 4, USERVALUES_H),
        ),
        pic(
            "GUV-04",
            67738,
            "back_s.bmp",
            Rect::new(0, USERVALUES_H - 4, width, 4),
        ),
        // $DTEXT (55799).
        ControlSpec {
            instance: "GUV-05",
            line: 55799,
            kind: Kind::Label,
            var: "$DTEXT",
            text_en,
            text_de,
            rect: Rect::new(8, 12, width - 16, 24),
            style_value: 1, // $SS_CENTER
            tooltip_en: text_en,
            tooltip_de: text_de,
            ..base
        },
        // $DUSERINPUT (55800): default $DEF or $LASTUSERINPUT, $ISTYLE.
        ControlSpec {
            instance: "GUV-06",
            line: 55800,
            kind: Kind::Input,
            var: "$DUSERINPUT",
            text_en: default_name,
            text_de: default_name,
            rect: Rect::new(8, 32, width - 16, 24),
            style_value: options.style,
            ..base
        },
        // $DTEXT2 = _GUICTRLCREATELABELTIP(GUI_TRANSLATE("Description"), ...)
        // (55801).
        ControlSpec {
            instance: "GUV-07",
            line: 55801,
            kind: Kind::Label,
            var: "$DTEXT2",
            text_en: desc_en,
            text_de: desc_de,
            rect: Rect::new(8, 70, width - 16, 24),
            style_value: 1,
            tooltip_en: desc_en,
            tooltip_de: desc_de,
            ..base
        },
        // $DUSERINPUT2 (55802): GUICtrlCreateInput($DEFDESC, ..., $ES_MULTILINE);
        // AutoIt/native_style reset ES_MULTILINE for Input controls.
        ControlSpec {
            instance: "GUV-08",
            line: 55802,
            kind: Kind::Input,
            var: "$DUSERINPUT2",
            text_en: default_desc,
            text_de: default_desc,
            rect: Rect::new(8, 90, width - 16, 70),
            style_value: 4,
            ..base
        },
        // $_OK (55803): BS_DEFPUSHBUTTON (source ORs $BS_BITMAP; fixed).
        ControlSpec {
            instance: "GUV-09",
            line: 55803,
            kind: Kind::Button,
            var: "$_OK",
            text_en: ok_en,
            text_de: ok_de,
            rect: Rect::new(20, USERVALUES_H - 40, 68, 20),
            style_value: 1,
            tooltip_en: ok_en,
            tooltip_de: ok_de,
            ..base
        },
        // $_NO (55804): BS_PUSHBUTTON (source $BS_BITMAP; fixed).
        ControlSpec {
            instance: "GUV-10",
            line: 55804,
            kind: Kind::Button,
            var: "$_NO",
            text_en: cancel_en,
            text_de: cancel_de,
            rect: Rect::new(width - 88, USERVALUES_H - 40, 68, 20),
            style_value: 0,
            tooltip_en: cancel_en,
            tooltip_de: cancel_de,
            ..base
        },
    ]
}

/// Non-blocking `GETUSERVALUES` dialog core.
pub struct GetUserValues {
    pub form: NativeForm,
    pub parent: HWND,
    pub clean: bool,
    /// `Some((name, description))` after OK with a non-empty name.
    pub result: Option<(String, String)>,
    pub done: bool,
    pub accepted: bool,
}

impl GetUserValues {
    /// Build and show the dialog (55786–55813).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &GetUserValuesOptions<'_>,
    ) -> Result<Self, String> {
        let width = options.width.max(MIN_USERVALUES_WIDTH);
        let default_name = if options.default_name.is_empty() {
            last_user_input() // 55809–55811
        } else {
            options.default_name.to_owned()
        };
        let default_name = leak(default_name);
        let default_desc = leak(options.default_desc);
        let heading = leak_both(translate(lang, options.text));
        let specs: &'static [ControlSpec] = Box::leak(
            get_user_values_specs(options, width, default_name, default_desc, heading)
                .into_boxed_slice(),
        );
        let window = WindowSpec {
            title: "",
            width,
            height: USERVALUES_H,
            style: 0x8000_0000,   // $WS_POPUP
            exstyle: 0x0008_0000, // $WS_EX_LAYERED
            color_key: COLOR_KEY,
            background: BACKCOLOR as u32,
            function: "GETUSERVALUES",
            source_line: 55796,
        };
        let owner = live_parent(parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: owner.map(|_| ((SHELL_W - width) / 2, (SHELL_H - USERVALUES_H) / 2)),
            },
        )?;
        let dialog = Self {
            form,
            parent,
            clean: options.clean,
            result: None,
            done: false,
            accepted: false,
        };
        dialog.form.show();
        dialog.form.foreground();
        dialog.form.set_focus_var("$DUSERINPUT"); // 55812
        Ok(dialog)
    }

    /// `Case $_OK` (55823–55835): read and optionally clean both fields; an
    /// empty name keeps the dialog open.
    pub fn accept(&mut self) -> bool {
        if self.done {
            return true;
        }
        let name_raw = self.form.text("$DUSERINPUT");
        let desc_raw = self.form.text("$DUSERINPUT2");
        let (name, desc) = if self.clean {
            (
                clean_string(&name_raw, CleanStringMode::Lower),
                clean_string(&desc_raw, CleanStringMode::Lower),
            )
        } else {
            (name_raw, desc_raw)
        };
        if name.is_empty() {
            return false;
        }
        set_last_user_input(&name); // 55833
        self.result = Some((name, desc));
        self.accepted = true;
        self.done = true;
        true
    }

    /// `Case $_NO` (55836–55837): cancel. Fixed: never returns a stale
    /// description from a previous empty-name OK.
    pub fn cancel(&mut self) -> bool {
        self.result = None;
        self.accepted = false;
        self.done = true;
        true
    }

    /// Process one UI event; returns `true` when the dialog is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => self.cancel(),
            UiEvent::Key { vk, .. } => match vk {
                VK_ESCAPE => self.cancel(), // 55817–55818
                VK_RETURN => self.accept(), // 55819–55820
                _ => false,
            },
            UiEvent::Command { window, id, code } if window == hwnd && code == 0 => {
                match self.form.var_by_control_id(id) {
                    Some("$_OK") => self.accept(),
                    Some("$_NO") => self.cancel(),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`get_user_values`].
    pub fn run(mut self) -> Option<(String, String)> {
        let parent = self.parent;
        let parent_alive = begin_modal(&self.form, parent);
        self.form.set_focus_var("$DUSERINPUT");
        let mut quit = false;
        while !self.done {
            let (q, events) = pump_dialog(&[VK_RETURN, VK_ESCAPE], 10);
            if q {
                quit = true;
                break;
            }
            for event in events {
                if self.handle_event(event) {
                    break;
                }
            }
        }
        if quit && !self.done {
            self.cancel();
        }
        let result = self.result.take();
        drop(self);
        end_modal(parent, parent_alive);
        result
    }
}

/// Format a [`get_user_values`] result the way the AutoIt function returns it
/// (`$RET & "|" & $RET2`, 55843).
pub fn format_user_values(name: &str, desc: &str) -> String {
    format!("{name}|{desc}")
}

/// Blocking `GETUSERVALUES` (55786–55844): asks for a name and description.
pub fn get_user_values(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &GetUserValuesOptions<'_>,
) -> Option<(String, String)> {
    match GetUserValues::open(parent, lang, resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: GETUSERVALUES dialog could not be created: {error}");
            None
        }
    }
}

// ===========================================================================
// GETUSERGUID (55898–55943) — F23
// ===========================================================================

/// Inputs of `GETUSERGUID($TEXT = "", $PARENT = "", $DEF = "")` (55898).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GetUserGuidOptions<'a> {
    /// `$TEXT` — heading label and tooltip (translated through
    /// `translate(lang, ...)`, like `_GUICTRLCREATELABELTIP`).
    pub text: &'a str,
    /// `$DEF` — initial GUID text; empty allocates the next free GUID from
    /// `$G_BASEGUID` (`1400000000`) using the thread-local used-GUID list.
    pub default: &'a str,
}

/// Fixed GUID validation (55928–55930): a non-empty string of ASCII digits
/// whose numeric value lies in `GUID_MIN..=GUID_MAX`.
///
/// The AutoIt check was `Number($RET) >= $G_GUID_MIN And Number($RET) <=
/// $G_GUID_MAX And StringLen($RET)`, which accepted trailing garbage,
/// floating point/exponent notation and surrounding spaces.
pub fn valid_guid(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value
            .parse::<u64>()
            .is_ok_and(|number| (GUID_MIN..=GUID_MAX).contains(&number))
}

/// `GETFREEGUID($G_BASEGUID)` (57401–57410): first unused GUID from the
/// legacy base, remembered in the thread-local used list.
fn allocate_free_guid() -> String {
    let mut candidate =
        guid_session_base().unwrap_or_else(|| LEGACY_GUID_BASE.parse().unwrap_or(GUID_MIN));
    USED_GUIDS.with(|used| {
        let mut used = used.borrow_mut();
        while used.contains(&candidate) {
            candidate += 1;
        }
        used.push(candidate);
    });
    candidate.to_string()
}

/// `_ARRAYPOP($G_USEDGUIDS)` (55924).
fn pop_used_guid() {
    USED_GUIDS.with(|used| {
        used.borrow_mut().pop();
    });
}

/// `@DesktopWidth/2 - 100, @DesktopHeight/2 - 54` (55905).
fn user_guid_position() -> (i32, i32) {
    unsafe {
        let screen_w = GetSystemMetrics(0); // SM_CXSCREEN
        let screen_h = GetSystemMetrics(1); // SM_CYSCREEN
        (screen_w / 2 - USERGUID_W / 2, screen_h / 2 - 54)
    }
}

/// AutoIt's `GUICreate(w, h, ...)` treats `w`/`h` as the **client area**
/// ("the size specified is the size of the client area of the window"),
/// whereas `NativeForm::create` passes the window spec size straight to
/// `CreateWindowExW` as the outer window size. `GETUSERGUID` is the only one
/// of the five dialogs with a non-client frame (`WS_POPUP | WS_SIZEBOX`), so
/// its outer size is expanded with `AdjustWindowRectEx` to keep a 200x104
/// client area like the original (with an unadjusted 200x104 outer window the
/// 7 px sizing border would clip the Cancel button at the bottom/right).
fn outer_size_for_client(style: u32, exstyle: u32, client_w: i32, client_h: i32) -> (i32, i32) {
    unsafe {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: client_w,
            bottom: client_h,
        };
        if AdjustWindowRectEx(&mut rect, style, 0, exstyle) != 0 {
            (rect.right - rect.left, rect.bottom - rect.top)
        } else {
            (client_w, client_h)
        }
    }
}

/// `GETUSERGUID` control table (55907–55910): heading label, GUID input, OK
/// and Cancel. Font: `GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT)` (55906).
fn get_user_guid_specs(
    text: (&'static str, &'static str),
    default: &'static str,
) -> Vec<ControlSpec> {
    let base = base_spec("GETUSERGUID", FontSpec::new(10.0, 400, BOOKMAN));
    let (ok_en, ok_de) = text_pair("OK");
    let (cancel_en, cancel_de) = text_pair("Cancel");
    vec![
        ControlSpec {
            instance: "GUG-01",
            line: 55907,
            kind: Kind::Label,
            var: "$DTEXT",
            text_en: text.0,
            text_de: text.1,
            rect: Rect::new(8, 8, 184, 24),
            style_value: 1, // $SS_CENTER
            tooltip_en: text.0,
            tooltip_de: text.1,
            ..base
        },
        ControlSpec {
            instance: "GUG-02",
            line: 55908,
            kind: Kind::Input,
            var: "$DUSERINPUT",
            text_en: default,
            text_de: default,
            rect: Rect::new(8, 36, 184, 24),
            ..base
        },
        // $_OK (55909): BS_DEFPUSHBUTTON (source ORs $BS_BITMAP; fixed).
        ControlSpec {
            instance: "GUG-03",
            line: 55909,
            kind: Kind::Button,
            var: "$_OK",
            text_en: ok_en,
            text_de: ok_de,
            rect: Rect::new(20, 74, 67, 20),
            style_value: 1,
            tooltip_en: ok_en,
            tooltip_de: ok_de,
            ..base
        },
        // $_NO (55910): BS_PUSHBUTTON (source $BS_BITMAP; fixed).
        ControlSpec {
            instance: "GUG-04",
            line: 55910,
            kind: Kind::Button,
            var: "$_NO",
            text_en: cancel_en,
            text_de: cancel_de,
            rect: Rect::new(119, 74, 67, 20),
            style_value: 0,
            tooltip_en: cancel_en,
            tooltip_de: cancel_de,
            ..base
        },
    ]
}

/// Non-blocking `GETUSERGUID` dialog core.
pub struct GetUserGuid {
    pub form: NativeForm,
    pub parent: HWND,
    /// Resolved `$TEXT` (restored after the 750 ms `"invalid"` message).
    pub text: String,
    /// Resolved `GUI_TRANSLATE("invalid")`.
    pub invalid_text: String,
    /// `Some(guid)` after a valid OK.
    pub result: Option<String>,
    pub done: bool,
    pub accepted: bool,
    /// Whether the default value came from the `GETFREEGUID` emulation (so a
    /// cancel must pop it again).
    pub allocated_default: bool,
    /// Deadline of the 750 ms `"invalid"` label message.
    pub invalid_until: Option<Instant>,
}

impl GetUserGuid {
    /// Build and show the dialog (55898–55918).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &GetUserGuidOptions<'_>,
    ) -> Result<Self, String> {
        let resolved_text = translate(lang, options.text);
        let heading = leak_both(resolved_text.clone());
        let invalid_text = translate(lang, "invalid");
        let (default, allocated_default) = if options.default.is_empty() {
            (allocate_free_guid(), true) // 55914–55916
        } else {
            (options.default.to_owned(), false)
        };
        let default = leak(default);
        let specs: &'static [ControlSpec] =
            Box::leak(get_user_guid_specs(heading, default).into_boxed_slice());
        let style = 0x8004_0000u32; // $WS_POPUP | $WS_SIZEBOX
        let (outer_w, outer_h) = outer_size_for_client(style, 0, USERGUID_W, USERGUID_H);
        let window = WindowSpec {
            title: "",
            width: outer_w,
            height: outer_h,
            style,
            exstyle: 0, // AutoIt default (-1)
            color_key: 0,
            background: USER_GUID_BACKCOLOR,
            function: "GETUSERGUID",
            source_line: 55905,
        };
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some(user_guid_position()),
                owner: live_parent(parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let dialog = Self {
            form,
            parent,
            text: resolved_text,
            invalid_text,
            result: None,
            done: false,
            accepted: false,
            allocated_default,
            invalid_until: None,
        };
        dialog.form.show();
        dialog.form.foreground();
        dialog.form.set_focus_var("$DUSERINPUT"); // 55917
        Ok(dialog)
    }

    /// `Case $_OK` (55926–55936): validate the GUID; on failure show the
    /// `"invalid"` label for 750 ms and stay open.
    pub fn accept(&mut self) -> bool {
        if self.done {
            return true;
        }
        let value = self.form.text("$DUSERINPUT");
        if valid_guid(&value) {
            // If the 750 ms "invalid" message was still showing, restore
            // $TEXT (the original Sleep(750) always restored it before the
            // next event was processed).
            if self.invalid_until.take().is_some() {
                self.form.set_text("$DTEXT", &self.text);
            }
            self.result = Some(value);
            self.accepted = true;
            self.done = true;
            true
        } else {
            self.form.set_text("$DTEXT", &self.invalid_text);
            self.invalid_until = Some(Instant::now() + Duration::from_millis(INVALID_MESSAGE_MS));
            false
        }
    }

    /// `Case $GUI_EVENT_SECONDARYUP, $_NO` (55923–55925): cancel and give an
    /// allocated default GUID back (only when this dialog allocated it).
    pub fn cancel(&mut self) -> bool {
        if self.done {
            return true;
        }
        if self.allocated_default {
            pop_used_guid();
            self.allocated_default = false;
        }
        self.invalid_until = None;
        self.result = None;
        self.accepted = false;
        self.done = true;
        true
    }

    /// Restore `$TEXT` once the 750 ms `"invalid"` message has elapsed.
    pub fn tick_at(&mut self, now: Instant) -> bool {
        if let Some(until) = self.invalid_until {
            if now >= until {
                self.invalid_until = None;
                if !self.done {
                    self.form.set_text("$DTEXT", &self.text);
                }
            }
        }
        self.done
    }

    /// Process one UI event; returns `true` when the dialog is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        self.tick_at(Instant::now());
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => self.cancel(),
            UiEvent::ContextMenu { window, .. } if window == hwnd => self.cancel(),
            UiEvent::Key { vk, .. } => match vk {
                // Added keyboard handling (the source has none; see module doc).
                VK_ESCAPE => self.cancel(),
                VK_RETURN => self.accept(),
                _ => false,
            },
            UiEvent::Command { window, id, code } if window == hwnd && code == 0 => {
                match self.form.var_by_control_id(id) {
                    Some("$_OK") => self.accept(),
                    Some("$_NO") => self.cancel(),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`get_user_guid`].
    pub fn run(mut self) -> Option<String> {
        let parent = self.parent;
        let parent_alive = begin_modal(&self.form, parent);
        self.form.set_focus_var("$DUSERINPUT");
        let mut quit = false;
        loop {
            if self.done {
                break;
            }
            let now = Instant::now();
            self.tick_at(now);
            if self.done {
                break;
            }
            let timeout = match self.invalid_until {
                Some(until) => until
                    .saturating_duration_since(now)
                    .as_millis()
                    .clamp(1, 10) as u32,
                None => 10,
            };
            let (q, events) = pump_dialog(&[VK_RETURN, VK_ESCAPE], timeout);
            if q {
                quit = true;
                break;
            }
            for event in events {
                if self.handle_event(event) {
                    break;
                }
            }
        }
        if quit && !self.done {
            self.cancel();
        }
        let result = self.result.take();
        drop(self);
        end_modal(parent, parent_alive);
        result
    }
}

/// Blocking `GETUSERGUID` (55898–55943): asks for a GUID in
/// `1400000000..=2100000000`; returns `None` on cancel.
pub fn get_user_guid(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &GetUserGuidOptions<'_>,
) -> Option<String> {
    match GetUserGuid::open(parent, lang, resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: GETUSERGUID dialog could not be created: {error}");
            None
        }
    }
}

// ===========================================================================
// GETUSERVALUE (70586–70668) — F53 (dynamic popup, no fixed form id)
// ===========================================================================

/// Inputs of `GETUSERVALUE($INFO = "", $PARENT = "", $DEF = "", $CLEAN = 1,
/// $WIDTH = 300, $ISTYLE = -1, $VALUES = 1, $COMBO = 0)` (70586).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetUserValueOptions<'a> {
    /// `$INFO` — `|`-separated label captions. Each part goes through
    /// `_GUICTRLCREATELABELTIP` (`translate(lang, ...)`) and is also the
    /// label tooltip; missing parts become empty strings.
    pub info: &'a str,
    /// `$DEF` — `|`-separated initial input texts. When the whole string is
    /// empty, the first input is prefilled with `$LASTUSERINPUT`
    /// (70620–70622) instead; an explicit non-empty `$DEF` whose first part
    /// is empty does not substitute it. Missing parts become empty strings.
    pub default: &'a str,
    /// `$CLEAN = 1` — run `CLEANSTRING` (`LOW = 1`) on the single-value
    /// result (`$VALUES = 1`) only; the multi-value branch never cleans.
    pub clean: bool,
    /// `$WIDTH = 300` — dialog width, clamped to at least 272 px
    /// ([`MIN_USERVALUE_WIDTH`]) so the OK and Cancel buttons cannot overlap
    /// and the split input width stays positive.
    pub width: i32,
    /// `$ISTYLE = -1` — style of every EDIT input (the ComboBox branch uses
    /// the fixed `$CBS_DROPDOWNLIST` style instead).
    pub style: i32,
    /// `$VALUES = 1` — number of label/input pairs. `0` is treated as `1`
    /// (the source divides by zero).
    pub values: usize,
    /// `$COMBO` — `Some` when the source passes an array. Only honoured when
    /// `values > 1` (the source tests `IsArray($COMBO) And $T = 1`, and the
    /// loop only reaches `$T = 1` for `$VALUES > 1`): the second control is
    /// then a `CBS_DROPDOWNLIST` ComboBox populated with every non-empty
    /// entry, instead of an EDIT. `None` mirrors `$COMBO = 0`.
    pub combo: Option<&'a [String]>,
}

impl Default for GetUserValueOptions<'_> {
    fn default() -> Self {
        Self {
            info: "",
            default: "",
            clean: true,
            width: 300,
            style: -1,
            values: 1,
            combo: None,
        }
    }
}

/// Result of `GETUSERVALUE` (`$RET`, 70640–70659).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GetUserValueResult {
    /// `$VALUES = 1`: the single input text (cleaned via `CLEANSTRING` when
    /// `$CLEAN = 1`).
    Single(String),
    /// `$VALUES > 1`: `$DRESULT[0..$VALUES]`, raw reads in input order;
    /// ComboBox entries are the selected text.
    Multi(Vec<String>),
}

impl GetUserValueResult {
    /// The single-value text (`Some` only for [`Self::Single`]).
    pub fn single(&self) -> Option<&str> {
        match self {
            Self::Single(value) => Some(value),
            Self::Multi(_) => None,
        }
    }

    /// All accepted values in input order (a single value wrapped in a
    /// one-element vector).
    pub fn values(&self) -> Vec<String> {
        match self {
            Self::Single(value) => vec![value.clone()],
            Self::Multi(values) => values.clone(),
        }
    }

    /// Consume the result and return the accepted values in input order.
    pub fn into_values(self) -> Vec<String> {
        match self {
            Self::Single(value) => vec![value],
            Self::Multi(values) => values,
        }
    }
}

/// `$DUSERINPUTS[$T]` control variable name for input `index`.
fn user_value_input_var(index: usize) -> String {
    format!("$DUSERINPUTS[{index}]")
}

/// AutoIt's `/` yields a float and `GUICtrlCreate*` truncates coordinates and
/// sizes to Win32 integers; replicate the truncation (towards zero).
fn trunc_i32(value: f64) -> i32 {
    value.trunc() as i32
}

/// `StringSplit($TEXT, "|")` parts; out-of-range reads in the source produce
/// empty strings, so missing trailing parts are `""`.
fn split_pipe_parts(text: &str) -> Vec<&str> {
    text.split('|').collect()
}

fn pipe_part<'a>(parts: &[&'a str], index: usize) -> &'a str {
    parts.get(index).copied().unwrap_or("")
}

/// Populate the `GETUSERVALUE` ComboBox like AutoIt's
/// `GUICtrlCreateCombo(initial, ...)` followed by
/// `GUICtrlSetData($combo, $COMBO[$C])` calls (70605–70609):
///
/// * a non-empty initial text becomes the first item and is selected; an
///   empty initial text leaves no selection (`GUICtrlRead` → `""`);
/// * each non-empty entry is looked up case-insensitively
///   (`CB_FINDSTRINGEXACT`): a match is selected (no duplicate is added),
///   otherwise the entry is appended without changing the selection.
fn populate_user_value_combo(form: &NativeForm, var: &str, initial: &str, entries: &[String]) {
    const CB_ADDSTRING: u32 = 0x0143;
    const CB_FINDSTRINGEXACT: u32 = 0x0158;
    const CB_SETCURSEL: u32 = 0x014E;
    let Some(hwnd) = form.hwnd_by_var(var) else {
        return;
    };
    unsafe {
        if !initial.is_empty() {
            let buffer = wide(initial);
            SendMessageW(hwnd, CB_ADDSTRING, 0, buffer.as_ptr() as isize);
            SendMessageW(hwnd, CB_SETCURSEL, 0, 0);
        }
        for entry in entries {
            if entry.is_empty() {
                continue;
            }
            let buffer = wide(entry);
            let index = SendMessageW(
                hwnd,
                CB_FINDSTRINGEXACT,
                usize::MAX, // -1: search from the start of the list
                buffer.as_ptr() as isize,
            );
            if index >= 0 {
                SendMessageW(hwnd, CB_SETCURSEL, index as usize, 0);
            } else {
                SendMessageW(hwnd, CB_ADDSTRING, 0, buffer.as_ptr() as isize);
            }
        }
    }
}

/// `GETUSERVALUE` control table (70596–70615): `CREATEFRAME($GUIW, $GUIH)`
/// chrome, `$VALUES` pairs of centred label + input (the second control is a
/// ComboBox when `combo_active`), OK and Cancel.
#[allow(clippy::too_many_arguments)]
fn get_user_value_specs(
    width: i32,
    height: i32,
    values: usize,
    style: i32,
    combo_active: bool,
    labels: &[(&'static str, &'static str)],
    defaults: &[&'static str],
) -> Vec<ControlSpec> {
    let base = base_spec("GETUSERVALUE", FontSpec::new(10.0, 400, BOOKMAN));
    let pic = |instance: &'static str, line: u32, image: &'static str, rect: Rect| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        image,
        exstyle_value: PARENTDRAG_EXSTYLE,
        ..base
    };
    let mut specs = Vec::with_capacity(4 + values * 2 + 2);
    // CREATEFRAME($GUIW, $GUIH) 67733–67739 (called from 70597).
    specs.push(pic(
        "USV-01",
        67735,
        "back_s.bmp",
        Rect::new(0, 0, width, 4),
    ));
    specs.push(pic(
        "USV-02",
        67736,
        "back_w.bmp",
        Rect::new(0, 0, 4, height),
    ));
    specs.push(pic(
        "USV-03",
        67737,
        "back_e.bmp",
        Rect::new(width - 4, 0, 4, height),
    ));
    specs.push(pic(
        "USV-04",
        67738,
        "back_s.bmp",
        Rect::new(0, height - 4, width, 4),
    ));
    let inp_width = (width - 16) as f64 / values as f64;
    let inp_w = trunc_i32(inp_width);
    for t in 0..values {
        let x = trunc_i32(8.0 + t as f64 * inp_width);
        let (label_en, label_de) = labels.get(t).copied().unwrap_or(("", ""));
        let default = defaults.get(t).copied().unwrap_or("");
        // _GUICTRLCREATELABELTIP($DEF_INFOS[$T + 1], 8 + T*$INPWIDTH, 16,
        // $INPWIDTH, 24, $SS_CENTER) — 70604.
        specs.push(ControlSpec {
            instance: leak(format!("USV-L{t}")),
            line: 70604,
            kind: Kind::Label,
            text_en: label_en,
            text_de: label_de,
            rect: Rect::new(x, 16, inp_w, 24),
            style_value: 1, // $SS_CENTER
            tooltip_en: label_en,
            tooltip_de: label_de,
            ..base
        });
        let var = leak(user_value_input_var(t));
        if combo_active && t == 1 {
            // GUICtrlCreateCombo($DEF_TEXTS[$T + 1], 8 + T*$INPWIDTH, 36,
            // $INPWIDTH, 24, $CBS_DROPDOWNLIST) — 70606.
            specs.push(ControlSpec {
                instance: leak(format!("USV-I{t}")),
                line: 70606,
                kind: Kind::Combo,
                var,
                text_en: default,
                text_de: default,
                rect: Rect::new(x, 36, inp_w, 24),
                style_value: 3, // $CBS_DROPDOWNLIST
                ..base
            });
        } else {
            // GUICtrlCreateInput($DEF_TEXTS[$T + 1], 8 + T*$INPWIDTH, 36,
            // $INPWIDTH, 24, $ISTYLE) — 70611.
            specs.push(ControlSpec {
                instance: leak(format!("USV-I{t}")),
                line: 70611,
                kind: Kind::Input,
                var,
                text_en: default,
                text_de: default,
                rect: Rect::new(x, 36, inp_w, 24),
                style_value: style, // $ISTYLE
                ..base
            });
        }
    }
    let (ok_en, ok_de) = text_pair("OK");
    let (cancel_en, cancel_de) = text_pair("Cancel");
    let ok_x = trunc_i32((width - 68) as f64 / 3.0);
    let cancel_x = trunc_i32(2.0 * (width - 68) as f64 / 3.0);
    // $_OK = _GUICTRLCREATEBUTTONTIP("OK", ($GUIW-68)/3, $GUIH-40, 68, 24,
    // BitOR($BS_BITMAP, $BS_DEFPUSHBUTTON)) — 70614; BS_BITMAP fixed to a
    // plain default push button so the caption shows.
    specs.push(ControlSpec {
        instance: "USV-OK",
        line: 70614,
        kind: Kind::Button,
        var: "$_OK",
        text_en: ok_en,
        text_de: ok_de,
        rect: Rect::new(ok_x, height - 40, 68, 24),
        style_value: 1, // $BS_DEFPUSHBUTTON
        tooltip_en: ok_en,
        tooltip_de: ok_de,
        ..base
    });
    // $_NO = _GUICTRLCREATEBUTTONTIP("Cancel", 2*($GUIW-68)/3, $GUIH-40, 68,
    // 24, $BS_BITMAP) — 70615; BS_BITMAP fixed to BS_PUSHBUTTON.
    specs.push(ControlSpec {
        instance: "USV-NO",
        line: 70615,
        kind: Kind::Button,
        var: "$_NO",
        text_en: cancel_en,
        text_de: cancel_de,
        rect: Rect::new(cancel_x, height - 40, 68, 24),
        style_value: 0, // $BS_PUSHBUTTON
        tooltip_en: cancel_en,
        tooltip_de: cancel_de,
        ..base
    });
    specs
}

/// Non-blocking `GETUSERVALUE` dialog core.
pub struct GetUserValue {
    pub form: NativeForm,
    pub parent: HWND,
    /// Normalized `$VALUES` count (at least 1).
    pub values: usize,
    /// `$CLEAN` — only used by the single-value OK branch.
    pub clean: bool,
    /// Whether the second control is a ComboBox (`$COMBO` is an array and
    /// `$VALUES > 1`).
    pub combo_active: bool,
    /// `Some(...)` after OK; `None` on cancel/close.
    pub result: Option<GetUserValueResult>,
    pub done: bool,
    pub accepted: bool,
}

impl GetUserValue {
    /// Build and show the dialog (70586–70624).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &GetUserValueOptions<'_>,
    ) -> Result<Self, String> {
        let width = options.width.max(MIN_USERVALUE_WIDTH);
        let count = options.values.max(1);
        let info_parts = split_pipe_parts(options.info);
        let def_parts = split_pipe_parts(options.default);
        let mut labels: Vec<(&'static str, &'static str)> = Vec::with_capacity(count);
        for t in 0..count {
            // _GUICTRLCREATELABELTIP translates each label (and tooltip).
            let label = translate(lang, pipe_part(&info_parts, t));
            labels.push(leak_both(label));
        }
        let mut defaults: Vec<&'static str> = Vec::with_capacity(count);
        for t in 0..count {
            let mut text = pipe_part(&def_parts, t).to_owned();
            if t == 0 && options.default.is_empty() {
                text = last_user_input(); // 70620–70622
            }
            defaults.push(leak(text));
        }
        let combo_active = options.combo.is_some() && count > 1;
        let specs: &'static [ControlSpec] = Box::leak(
            get_user_value_specs(
                width,
                USERVALUE_H,
                count,
                options.style,
                combo_active,
                &labels,
                &defaults,
            )
            .into_boxed_slice(),
        );
        let window = WindowSpec {
            title: "",
            width,
            height: USERVALUE_H,
            style: 0x8000_0000,   // $WS_POPUP
            exstyle: 0x0008_0000, // $WS_EX_LAYERED
            color_key: COLOR_KEY,
            background: BACKCOLOR as u32,
            function: "GETUSERVALUE",
            source_line: 70596,
        };
        let owner = live_parent(parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: owner.map(|_| ((SHELL_W - width) / 2, (SHELL_H - USERVALUE_H) / 2)),
            },
        )?;
        if combo_active && let Some(entries) = options.combo {
            populate_user_value_combo(&form, &user_value_input_var(1), defaults[1], entries);
        }
        let dialog = Self {
            form,
            parent,
            values: count,
            clean: options.clean,
            combo_active,
            result: None,
            done: false,
            accepted: false,
        };
        dialog.form.show();
        dialog.form.foreground();
        dialog.form.set_focus_var(&user_value_input_var(0)); // 70623
        Ok(dialog)
    }

    /// Current texts of `$DUSERINPUTS[0..$VALUES]` in creation order (for the
    /// ComboBox: the selected text, `""` when nothing is selected).
    pub fn values(&self) -> Vec<String> {
        (0..self.values)
            .map(|index| self.form.text(&user_value_input_var(index)))
            .collect()
    }

    /// The accepted result, if OK has finished the dialog.
    pub fn result(&self) -> Option<&GetUserValueResult> {
        self.result.as_ref()
    }

    /// `Case $_OK` (70640–70659): single value cleans when `$CLEAN = 1` and
    /// stays open on empty; multi value never cleans, sets
    /// `$LASTUSERINPUT` to the first read, and accepts immediately.
    pub fn accept(&mut self) -> bool {
        if self.done {
            return true;
        }
        if self.values == 1 {
            let raw = self.form.text(&user_value_input_var(0));
            let value = if self.clean {
                clean_string(&raw, CleanStringMode::Lower) // CLEANSTRING($RET)
            } else {
                raw
            };
            if value.is_empty() {
                return false; // 70646–70649: stay open
            }
            set_last_user_input(&value); // 70647
            self.result = Some(GetUserValueResult::Single(value));
        } else {
            let values = self.values();
            set_last_user_input(&values[0]); // 70651
            self.result = Some(GetUserValueResult::Multi(values));
        }
        self.accepted = true;
        self.done = true;
        true
    }

    /// `Case $_NO` (70660–70661): cancel; `None` result (`$RET = ""`).
    pub fn cancel(&mut self) -> bool {
        if self.done {
            return true;
        }
        self.result = None;
        self.accepted = false;
        self.done = true;
        true
    }

    /// Process one UI event; returns `true` when the dialog is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => self.cancel(),
            UiEvent::Key { vk, .. } => match vk {
                VK_ESCAPE => self.cancel(), // 70627–70630
                VK_RETURN => self.accept(), // 70631–70634
                _ => false,
            },
            UiEvent::Command { window, id, code } if window == hwnd && code == 0 => {
                match self.form.var_by_control_id(id) {
                    Some("$_OK") => self.accept(),
                    Some("$_NO") => self.cancel(),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`get_user_value`].
    pub fn run(mut self) -> Option<GetUserValueResult> {
        let parent = self.parent;
        let parent_alive = begin_modal(&self.form, parent);
        self.form.set_focus_var(&user_value_input_var(0));
        let mut quit = false;
        while !self.done {
            let (q, events) = pump_dialog(&[VK_RETURN, VK_ESCAPE], 10);
            if q {
                quit = true;
                break;
            }
            for event in events {
                if self.handle_event(event) {
                    break;
                }
            }
        }
        if quit && !self.done {
            self.cancel();
        }
        let result = self.result.take();
        drop(self);
        end_modal(parent, parent_alive);
        result
    }
}

/// Blocking `GETUSERVALUE` (70586–70668): asks for one value
/// ([`GetUserValueResult::Single`]) or `$VALUES` values
/// ([`GetUserValueResult::Multi`]). Returns `None` on cancel/close.
pub fn get_user_value(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &GetUserValueOptions<'_>,
) -> Option<GetUserValueResult> {
    match GetUserValue::open(parent, lang, resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: GETUSERVALUE dialog could not be created: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_guid_requires_digits_in_range() {
        assert!(valid_guid("1400000000"));
        assert!(valid_guid("2000100000"));
        assert!(valid_guid("2100000000"));
        assert!(!valid_guid("1399999999"));
        assert!(!valid_guid("2100000001"));
        assert!(!valid_guid(""));
        // Fixed defects: Number() accepted these in the original.
        assert!(!valid_guid("1400000000abc"));
        assert!(!valid_guid("1.5e9"));
        assert!(!valid_guid("1400000000.5"));
        assert!(!valid_guid(" 1400000000"));
        assert!(!valid_guid("-1400000000"));
        assert!(!valid_guid("99999999999999999999999999"));
    }

    #[test]
    fn user_values_pipe_format_matches_autoit() {
        assert_eq!(format_user_values("name", "desc"), "name|desc");
        assert_eq!(format_user_values("name", ""), "name|");
    }

    #[test]
    fn yesno_result_numbers_match_source_constants() {
        assert_eq!(YesNoResult::Cancel.as_i32(), 0);
        assert_eq!(YesNoResult::Yes.as_i32(), 1);
        assert_eq!(YesNoResult::No.as_i32(), 2);
        assert!(YesNoResult::Yes.is_yes());
        assert!(YesNoResult::No.is_no());
        assert!(!YesNoResult::Cancel.is_yes());
    }

    #[test]
    fn normalize_crlf_handles_all_line_endings() {
        assert_eq!(normalize_crlf("a\nb\rc\r\nd"), "a\r\nb\r\nc\r\nd");
        assert_eq!(normalize_crlf(""), "");
    }

    #[test]
    fn get2val_specs_follow_source_geometry() {
        let specs = get2val_specs("10", "20");
        assert_eq!(specs.len(), 16);
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        assert_eq!(by_var("$IMODELWIDTH").rect, Rect::new(16, 118, 60, 21));
        assert_eq!(by_var("$IMODELWIDTH").text_en, "10");
        assert_eq!(by_var("$IMODELHEIGHT").rect, Rect::new(126, 118, 60, 21));
        assert_eq!(by_var("$IMODELHEIGHT").text_en, "20");
        assert_eq!(by_var("$BTOK").rect, Rect::new(72, 160, 80, 24));
        assert_eq!(by_var("$BTOK").style_value, 1);
        assert_eq!(by_var("$BTOK").text_en, "OK");
        // Fixed captions carry the English key and the German translation.
        let texts: Vec<&str> = specs
            .iter()
            .filter(|spec| spec.kind == Kind::Label || spec.kind == Kind::Button)
            .map(|spec| spec.text_de)
            .collect();
        assert!(texts.contains(&"Modell"));
        assert!(texts.contains(&"Unbekannte Größe"));
        assert!(texts.contains(&"Bitte eingeben:"));
        assert!(texts.contains(&"Breite"));
        assert!(texts.contains(&"Höhe"));
    }

    #[test]
    fn yesno_specs_follow_mode_and_close_rules() {
        let options = YesNoOptions {
            header: "Warning",
            text: "A sufficiently long question text for 12pt?",
            ..Default::default()
        };
        let specs = yesno_specs(&options, "Warning", options.text, 24, 12.0, 164);
        // 8 chrome + header + text + 3 buttons.
        assert_eq!(specs.len(), 13);
        let cancel = specs.iter().find(|spec| spec.var == "$_CANCEL").unwrap();
        assert_eq!(cancel.rect, Rect::new(160, 124, 80, 24));
        assert!(!cancel.visible);
        assert_eq!(cancel.style_value, 0);
        assert_eq!(cancel.text_en, "Cancel");
        assert_eq!(cancel.bg, -3);
        let yes = specs.iter().find(|spec| spec.var == "$_YES").unwrap();
        assert_eq!(yes.rect, Rect::new(80, 124, 80, 24));
        assert_eq!(yes.bg, GREEN);
        // mode 0: three visible buttons at 40/160/280.
        let options = YesNoOptions { mode: 0, ..options };
        let specs = yesno_specs(&options, "Warning", options.text, 24, 12.0, 164);
        let cancel = specs.iter().find(|spec| spec.var == "$_CANCEL").unwrap();
        assert_eq!(cancel.rect, Rect::new(280, 124, 80, 24));
        assert_eq!(cancel.text_en, "Cancel");
        assert_eq!(cancel.text_de, "Abbruch");
        assert!(cancel.visible);
        assert_eq!(cancel.font.pt, 11.0);
        assert_eq!(cancel.font.weight, 700);
        // close > 0: no buttons at all.
        let options = YesNoOptions {
            close: 500,
            ..options
        };
        let specs = yesno_specs(&options, "", "Text", 24, 12.0, 84);
        assert_eq!(specs.len(), 5, "4 chrome pics + text label, no buttons");
        assert!(specs.iter().all(|spec| spec.kind != Kind::Button));
    }

    #[test]
    fn user_values_specs_scale_with_width() {
        let options = GetUserValuesOptions {
            text: "New Trader Name",
            default_name: "Ye olde Shoppe",
            clean: false,
            width: 300,
            style: -1,
            default_desc: "desc",
        };
        let heading = leak_both("New Trader Name");
        let specs = get_user_values_specs(&options, 300, "Ye olde Shoppe", "desc", heading);
        assert_eq!(specs.len(), 10);
        let pic = |instance: &str| specs.iter().find(|spec| spec.instance == instance).unwrap();
        assert_eq!(pic("GUV-03").rect, Rect::new(296, 0, 4, 210));
        assert_eq!(pic("GUV-04").rect, Rect::new(0, 206, 300, 4));
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        assert_eq!(by_var("$DUSERINPUT").rect, Rect::new(8, 32, 284, 24));
        assert_eq!(by_var("$DUSERINPUT2").rect, Rect::new(8, 90, 284, 70));
        assert_eq!(by_var("$_OK").rect, Rect::new(20, 170, 68, 20));
        assert_eq!(by_var("$_NO").rect, Rect::new(212, 170, 68, 20));
        let specs = get_user_values_specs(&options, 400, "n", "d", leak_both("Heading"));
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        assert_eq!(by_var("$_NO").rect, Rect::new(312, 170, 68, 20));
        assert_eq!(by_var("$DTEXT").rect, Rect::new(8, 12, 384, 24));
    }
}
