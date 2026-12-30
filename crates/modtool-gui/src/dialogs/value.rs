//! `GETUSERVALUE` (70586): one or more values, the second may be a list to
//! choose from. An empty single value keeps the window open.

use super::*;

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
pub(super) fn get_user_value_specs(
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
            let (q, events) = crate::native::pump_shortcuts(&[VK_RETURN, VK_ESCAPE], 10);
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
