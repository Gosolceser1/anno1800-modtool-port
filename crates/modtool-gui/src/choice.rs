//! Native Win32 port of the original `QUICKCHOICE` selection dialog
//! (`AssetEditor.decoded.au3` 45681–45827).
//!
//! Used by many editors/tools for "pick from a list" prompts (influence cost
//! type, storage type, object ID, free-area type, shipyard type, target list
//! contents, ...). The dialog is built with the generic
//! [`crate::native::NativeForm`] runtime at the caller's requested size:
//!
//! * frameless popup owned by the parent (`CREATEFRAME` border pictures
//!   `back_s`/`back_w`/`back_e`/`back_s`), background `$COL_BACKCOLOR`;
//! * `$QTITLE0` (12 pt bold, color 4219008) and `$QTITLE1` (10 pt bold, black)
//!   centered labels, each also the label's tooltip (`_GUICTRLCREATELABELTIP`);
//! * `$QPICKLIST2` ListView `SysListView32` with columns `Name|GUID`
//!   (`LVS_SHOWSELALWAYS`, optional `LVS_SORTASCENDING`, optional
//!   `LVS_EX_CHECKBOXES`), rows `TEXTFORID(entry)|entry` (duplicates skipped
//!   and `"name (region)"` when `show_regions` is set, like the source).
//!   The source never calls `GUICtrlSetFont` on the ListView, so it keeps
//!   AutoIt's default GUI font (live dump r63: `Segoe UI/-12px/w400`,
//!   modelled as 9 pt Segoe UI);
//! * `$NUMSEL > 0`: `$OK` (`BS_DEFPUSHBUTTON`, initially disabled) and
//!   `$CANCEL`; `$NUMSEL <= 0`: `$OK` ("Close", off-screen at x = -268, exact
//!   source geometry) and `$CANCEL` ("OK", centered) — the legacy variable
//!   naming is kept 1:1. `_GUICTRLCREATEBUTTONTIP` translates the caption
//!   (`Cancel` -> `Abbruch`, `Close` -> `Schließen` in German, matching the
//!   live `Abbruch` button in r63) and registers the same text as tooltip;
//! * Return value: `"|"`-joined `GUID` column of checked rows (`checkboxes`)
//!   or selected rows; empty/cancel returns `None`.
//!
//! Fixed/noted details: rows whose GUID column parses to `Int(GUID) >=
//! $G_BASEGUIDLOWEST` (1400000000, 45745–45752) get the `$COL_MODCOLOR`
//! background through `listview_set_row_color` (after the list is filled, so
//! `LVS_SORTASCENDING` order is respected); [`QuickChoice::row_background`]
//! exposes the same RGB colour decision.

use windows_sys::Win32::Foundation::HWND;

use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translation_de};
use crate::native::{CreateOptions, NativeForm, UiEvent};
use crate::resources::Resources;
use crate::texts::GameTexts;

const BACKCOLOR: i32 = 14_340_007;
/// `$COL_MODCOLOR` (38380) — background of mod-range GUID rows.
const COL_MODCOLOR: u32 = 13_693_136;
/// `$G_BASEGUIDLOWEST = "1400000000"` (38958).
const MOD_GUID_BASE: i64 = 1_400_000_000;
const BOOKMAN: &str = "Bookman Old Style";
const SHELL: &str = "MS Shell Dlg";
/// AutoIt's default GUI font on Windows 10/11 (the source never calls
/// `GUICtrlSetFont` on `$QPICKLIST2`; live dump r63 shows
/// `Segoe UI/-12px/w400`).
const DEFAULT_GUI_FONT: FontSpec = FontSpec::new(9.0, 400, "Segoe UI");

/// `_GUICTRLCREATEBUTTONTIP` (source helper): button text translated with
/// `GUI_TRANSLATE` and the same translated text registered as tooltip.
fn button_label(key: &'static str) -> (&'static str, &'static str) {
    (key, translation_de(key).unwrap_or(key))
}

/// `If Int($LIST[$T]) >= Int($G_BASEGUIDLOWEST) Then
/// GUICtrlSetBkColor($NEWITEM, $COL_MODCOLOR)` (45745–45746, 45751–45752).
fn mod_row_colour(entry: &str) -> Option<u32> {
    entry
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|value| *value >= MOD_GUID_BASE)
        .map(|_| COL_MODCOLOR)
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Inputs of one `QUICKCHOICE` call (source parameters 45681).
pub struct QuickChoiceParams<'a> {
    /// Parent window (`$PARENT` in the source; passed to `GUICreate`).
    pub parent: HWND,
    pub lang: Lang,
    /// `$TITLE0` — already translated by the caller (`GUI_TRANSLATE(...)`).
    pub title0: &'a str,
    /// `$TITLE1` — subtitle, already translated.
    pub title1: &'a str,
    /// `$CHOICESARR` entries after the AutoIt count element (e.g. GUIDs or
    /// plain captions). Display text is `TEXTFORID(entry)`.
    pub choices: &'a [String],
    /// `$NUMSEL`: exact number of checked rows required, `>= 1000` = any
    /// number, `<= 0` = read-only list mode.
    pub numsel: i32,
    /// `$CHECKBOXES`: `> 0` uses `LVS_EX_CHECKBOXES`, `0` uses row selection.
    pub checkboxes: i32,
    /// `$WIDTH` / `$HEIGHT`.
    pub width: i32,
    pub height: i32,
    /// `$SORT = 1` → `LVS_SORTASCENDING`.
    pub sort: bool,
    /// `$SINGLE`: 0 = both columns, 1 = Name column wide, 2 = GUID column wide.
    pub single: i32,
    /// `$SHOWREGIONS = 1` → `"TEXTFORID(guid) (region)"` (duplicates skipped).
    pub show_regions: bool,
    /// Region lookup for `show_regions` (`MODGETREGION($guid, 1)`).
    pub region_of: Option<&'a dyn Fn(&str) -> String>,
    /// `TEXTFORID` dictionary.
    pub texts: &'a GameTexts,
}

/// Native `QUICKCHOICE` dialog state.
pub struct QuickChoice {
    pub form: NativeForm,
    pub lang: Lang,
    checkboxes: bool,
    numsel: i32,
    /// Accepted return string (`"|"`-joined GUID column).
    pub result: Option<String>,
    pub done: bool,
    pub accepted: bool,
    ok_enabled: std::cell::Cell<bool>,
    entries: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
fn spec(
    instance: &'static str,
    kind: Kind,
    var: &'static str,
    text_en: &'static str,
    text_de: &'static str,
    rect: Rect,
    style_value: i32,
    exstyle_value: i32,
    image: &'static str,
    font: FontSpec,
    fg: i32,
    bg: i32,
    tooltip_en: &'static str,
    tooltip_de: &'static str,
    enabled: bool,
    line: u32,
) -> ControlSpec {
    ControlSpec {
        instance,
        line,
        function: "QUICKCHOICE",
        kind,
        var,
        text_key: "",
        text_en,
        text_de,
        rect,
        style_value,
        style_expr: "",
        exstyle_value,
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
        visible: true,
        enabled,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

fn border_pic(instance: &'static str, image: &'static str, rect: Rect, line: u32) -> ControlSpec {
    let _ = line;
    spec(
        instance,
        Kind::Pic,
        "",
        "",
        "",
        rect,
        -1,
        0x0010_0000, // $GUI_WS_EX_PARENTDRAG
        image,
        FontSpec::new(8.5, 400, SHELL),
        -1,
        -3,
        "",
        "",
        true,
        67735,
    )
}

/// Build the `QUICKCHOICE` control table for a requested dialog size.
fn choice_specs(
    title0: &'static str,
    title1: &'static str,
    width: i32,
    height: i32,
    numsel: i32,
    sort: bool,
) -> Vec<ControlSpec> {
    let mut specs = Vec::new();
    // CREATEFRAME($WW, $WH) 67733–67739: back_s top, back_w, back_e, back_s bottom.
    specs.push(border_pic(
        "Q0001",
        "back_s.bmp",
        Rect::new(0, 0, width, 4),
        67735,
    ));
    specs.push(border_pic(
        "Q0002",
        "back_w.bmp",
        Rect::new(0, 0, 4, height),
        67736,
    ));
    specs.push(border_pic(
        "Q0003",
        "back_e.bmp",
        Rect::new(width - 4, 0, 4, height),
        67737,
    ));
    specs.push(border_pic(
        "Q0004",
        "back_s.bmp",
        Rect::new(0, height - 4, width, 4),
        67738,
    ));
    // $QTITLE0 (45693–45696).
    specs.push(spec(
        "Q0005",
        Kind::Label,
        "$QTITLE0",
        title0,
        title0,
        Rect::new(16, 8, width - 32, 24),
        1, // $SS_CENTER
        -1,
        "",
        FontSpec::new(12.0, 800, BOOKMAN),
        4_219_008,
        -2,
        title0,
        title0,
        true,
        45693,
    ));
    // $QTITLE1 (45697–45700).
    specs.push(spec(
        "Q0006",
        Kind::Label,
        "$QTITLE1",
        title1,
        title1,
        Rect::new(16, 28, width - 32, 16),
        1, // $SS_CENTER
        -1,
        "",
        FontSpec::new(10.0, 800, BOOKMAN),
        0,
        -2,
        title1,
        title1,
        true,
        45697,
    ));
    // $QPICKLIST2 (45709–45712 / 45720).
    let list_style = 0x8 /* LVS_SHOWSELALWAYS */ | 0x1 /* LVS_REPORT */ | if sort { 0x10 /* LVS_SORTASCENDING */ } else { 0 };
    specs.push(spec(
        "Q0007",
        Kind::ListView,
        "$QPICKLIST2",
        "Name|GUID",
        "Name|GUID",
        Rect::new(16, 56, width - 32, height - 108),
        list_style,
        -1,
        "",
        DEFAULT_GUI_FONT,
        -1,
        BACKCOLOR,
        "",
        "",
        true,
        45709,
    ));
    let button_font = FontSpec::new(10.0, 200, BOOKMAN);
    let (ok_en, ok_de) = button_label("OK");
    let (cancel_en, cancel_de) = button_label("Cancel");
    if numsel > 0 {
        // $OK = _GUICTRLCREATEBUTTONTIP("OK", ($WW-160)/2, $WH-40, 64, 24, $BS_DEFPUSHBUTTON)
        specs.push(spec(
            "Q0008",
            Kind::Button,
            "$OK",
            ok_en,
            ok_de,
            Rect::new((width - 160) / 2, height - 40, 64, 24),
            1, // BS_DEFPUSHBUTTON
            -1,
            "",
            button_font,
            -1,
            -3,
            ok_en,
            ok_de,
            false, // GUICtrlSetState($OK, $GUI_DISABLE) at 45718
            45714,
        ));
        // $CANCEL = _GUICTRLCREATEBUTTONTIP("Cancel", $WW/2+16, $WH-40, 64, 24)
        specs.push(spec(
            "Q0009",
            Kind::Button,
            "$CANCEL",
            cancel_en,
            cancel_de,
            Rect::new(width / 2 + 16, height - 40, 64, 24),
            -1,
            -1,
            "",
            button_font,
            -1,
            -3,
            cancel_en,
            cancel_de,
            true,
            45716,
        ));
    } else {
        // 45723–45726: $OK is "Close" off-screen; $CANCEL is the visible "OK"
        // button. The legacy variable naming/geometry is kept 1:1.
        let (close_en, close_de) = button_label("Close");
        specs.push(spec(
            "Q0008",
            Kind::Button,
            "$OK",
            close_en,
            close_de,
            Rect::new(-268, height - 25, 64, 24),
            1,
            -1,
            "",
            button_font,
            -1,
            -3,
            close_en,
            close_de,
            true,
            45723,
        ));
        specs.push(spec(
            "Q0009",
            Kind::Button,
            "$CANCEL",
            ok_en,
            ok_de,
            Rect::new((width - 64) / 2, height - 40, 64, 24),
            -1,
            -1,
            "",
            button_font,
            -1,
            -3,
            ok_en,
            ok_de,
            true,
            45725,
        ));
    }
    specs
}

impl QuickChoice {
    /// Open the dialog (`QUICKCHOICE` 45681–45729). The caller is expected to
    /// disable its own form while the dialog is open and to re-enable it when
    /// `handle_event` returns `true`.
    pub fn open(params: QuickChoiceParams<'_>, resources: &Resources) -> Result<Self, String> {
        let width = params.width.max(120);
        let height = params.height.max(120);
        let title0 = leak(params.title0.to_owned());
        let title1 = leak(params.title1.to_owned());
        let specs = choice_specs(title0, title1, width, height, params.numsel, params.sort);
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = WindowSpec {
            title: "",
            width,
            height,
            style: 0x8000_0000, // $WS_POPUP
            exstyle: 0,
            color_key: 0,
            background: 0x00DA_CF_A7,
            function: "QUICKCHOICE",
            source_line: 45690,
        };
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            params.lang,
            CreateOptions {
                position: None,
                owner: Some(params.parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(((1600 - width) / 2, (692 - height) / 2)),
            },
        )?;
        let checkboxes = params.checkboxes > 0 && params.numsel > 0;
        if checkboxes {
            form.listview_enable_checkboxes("$QPICKLIST2");
        }
        // Column widths (45756–45765).
        if params.single == 1 {
            form.listview_set_column_width("$QPICKLIST2", 0, width - 32);
            form.listview_set_column_width("$QPICKLIST2", 1, 80);
        } else if params.single == 2 {
            form.listview_set_column_width("$QPICKLIST2", 0, 0);
            form.listview_set_column_width("$QPICKLIST2", 1, width - 32);
        } else {
            form.listview_set_column_width("$QPICKLIST2", 0, width - 32 - 80);
            form.listview_set_column_width("$QPICKLIST2", 1, 80);
        }
        // Rows (45737–45755).
        let mut seen: Vec<String> = Vec::new();
        let mut entries = Vec::new();
        for raw in params.choices {
            let entry = raw.trim();
            if entry.is_empty() {
                continue;
            }
            let display = if params.show_regions {
                let region = params
                    .region_of
                    .map(|lookup| lookup(entry))
                    .unwrap_or_default();
                let text = format!("{} ({region})", params.texts.text_for_id(entry));
                if seen.contains(&text) {
                    continue;
                }
                seen.push(text.clone());
                text
            } else {
                params.texts.text_for_id(entry)
            };
            form.listview_add_row("$QPICKLIST2", &[display, entry.to_owned()]);
            entries.push(entry.to_owned());
        }
        // Colour mod-range GUID rows after population: with
        // `LVS_SORTASCENDING` the display row of each entry is only known once
        // every row has been inserted, so resolve the GUID column per row.
        let count = form.listview_count("$QPICKLIST2");
        for row in 0..count {
            let guid = form.listview_cell("$QPICKLIST2", row, 1);
            if let Some(colour) = mod_row_colour(&guid) {
                form.listview_set_row_color("$QPICKLIST2", row, colour);
            }
        }
        let state = Self {
            form,
            lang: params.lang,
            checkboxes,
            numsel: params.numsel,
            result: None,
            done: false,
            accepted: false,
            ok_enabled: std::cell::Cell::new(params.numsel <= 0),
            entries,
        };
        state.form.show();
        Ok(state)
    }

    /// Current `$OK` enabled state (DBLCLK/Enter accept only when enabled).
    pub fn ok_enabled(&self) -> bool {
        self.ok_enabled.get()
    }

    /// `$QPICKLIST2` row entries (GUID column) in current ListView order.
    pub fn entries_len(&self) -> usize {
        self.entries.len()
    }

    /// Mod-range row background colour as painted on `$QPICKLIST2`
    /// (`$COL_MODCOLOR` when the GUID column is `>= 1400000000`, 45745–45752).
    pub fn row_background(&self, row: usize) -> Option<u32> {
        let guid = self.form.listview_cell("$QPICKLIST2", row, 1);
        mod_row_colour(&guid)
    }

    fn checked_rows(&self) -> Vec<usize> {
        (0..self.form.listview_count("$QPICKLIST2"))
            .filter(|row| self.form.listview_is_checked("$QPICKLIST2", *row))
            .collect()
    }

    /// Recompute the `$OK` enabled state (45802–45823 / 45782–45794):
    /// * checkboxes mode: enabled when the checked count equals `$NUMSEL` or
    ///   `$NUMSEL >= 1000`;
    /// * selection mode (`$CHECKBOXES = 0`): enabled on primary click;
    /// * read-only mode (`$NUMSEL <= 0`): always enabled.
    fn refresh_ok(&self) {
        let enabled = if self.numsel <= 0 {
            true
        } else if self.checkboxes {
            let count = self.checked_rows().len() as i32;
            count == self.numsel || self.numsel >= 1000
        } else {
            true
        };
        self.ok_enabled.set(enabled);
        self.form.set_enabled_var("$OK", enabled);
    }

    fn selected_value(&self) -> String {
        let rows = if self.checkboxes {
            self.checked_rows()
        } else {
            self.form.listview_selected_rows("$QPICKLIST2")
        };
        let mut values: Vec<String> = Vec::new();
        for row in rows {
            let guid = self.form.listview_cell("$QPICKLIST2", row, 1);
            if !guid.is_empty() {
                values.push(guid);
            }
        }
        values.join("|")
    }

    fn accept(&mut self) {
        if self.numsel > 0 && !self.ok_enabled.get() {
            return;
        }
        self.result = Some(self.selected_value());
        self.accepted = true;
        self.done = true;
    }

    fn cancel(&mut self) {
        self.result = None;
        self.accepted = false;
        self.done = true;
    }

    /// Run the dialog in front of `parent` until it is answered; returns the
    /// chosen entry.
    pub fn run(mut self, parent: HWND) -> Option<String> {
        use crate::native::{drain_events, pump_messages};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
        use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
        unsafe { EnableWindow(parent, 0) };
        while !self.done && self.form.is_alive() && pump_messages(15) {
            for event in drain_events() {
                if self.handle_event(event) {
                    break;
                }
            }
        }
        let result = self.result.take().filter(|_| self.accepted);
        unsafe { EnableWindow(parent, 1) };
        drop(self);
        unsafe { SetForegroundWindow(parent) };
        result
    }

    /// Process a UI event directed at the dialog window. Returns `true` when
    /// the dialog is finished (`accepted`/`result` hold the outcome).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => {
                self.cancel();
                true
            }
            UiEvent::ContextMenu { window, .. } if window == self.form.hwnd as isize => {
                // $GUI_EVENT_SECONDARYUP cancels (45795–45801).
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => {
                const VK_RETURN: u32 = 0x0D;
                const VK_ESCAPE: u32 = 0x1B;
                if vk == VK_RETURN {
                    self.accept();
                } else if vk == VK_ESCAPE {
                    self.cancel();
                }
                self.done
            }
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                let _ = code;
                match var {
                    "$OK" => {
                        self.accept();
                        self.done
                    }
                    "$CANCEL" => {
                        self.cancel();
                        true
                    }
                    _ => {
                        // Any other click acts as $GUI_EVENT_PRIMARYUP → refresh OK.
                        self.refresh_ok();
                        false
                    }
                }
            }
            UiEvent::Notify { window, id, code } if window == self.form.hwnd as isize => {
                if self.form.kind_by_control_id(id) != Some(Kind::ListView) {
                    return false;
                }
                let code = code as i32;
                match code {
                    // LVN_ITEMCHANGING (-100) / LVN_ITEMCHANGED (-101).
                    -100 | -101 => self.refresh_ok(),
                    // NM_DBLCLK (-3): with selection mode (`$CHECKBOXES = 0`)
                    // the dialog accepts the double-clicked row (45772–45775).
                    -3 if !self.checkboxes => self.accept(),
                    _ => {}
                }
                self.done
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_follow_source_geometry_and_variable_names() {
        let specs = choice_specs("Title", "Sub", 200, 500, 1, false);
        assert_eq!(specs.len(), 9);
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        assert_eq!(by_var("$QTITLE0").rect, Rect::new(16, 8, 168, 24));
        assert_eq!(by_var("$QTITLE0").fg, 4_219_008);
        assert_eq!(by_var("$QTITLE1").rect, Rect::new(16, 28, 168, 16));
        assert_eq!(by_var("$QPICKLIST2").rect, Rect::new(16, 56, 168, 392));
        assert_eq!(by_var("$QPICKLIST2").style_value, 0x8 | 0x1);
        assert_eq!(by_var("$OK").rect, Rect::new(20, 460, 64, 24));
        assert!(!by_var("$OK").enabled);
        assert_eq!(by_var("$CANCEL").rect, Rect::new(116, 460, 64, 24));
        // Read-only mode: legacy naming $OK="Close" off-screen, $CANCEL="OK".
        let specs = choice_specs("T", "", 400, 300, 0, true);
        let by_var = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
        assert_eq!(by_var("$OK").text_en, "Close");
        assert_eq!(by_var("$OK").rect, Rect::new(-268, 275, 64, 24));
        assert_eq!(by_var("$CANCEL").text_en, "OK");
        assert_eq!(by_var("$CANCEL").rect, Rect::new(168, 260, 64, 24));
        assert_eq!(by_var("$QPICKLIST2").style_value, 0x8 | 0x1 | 0x10);
    }
}
