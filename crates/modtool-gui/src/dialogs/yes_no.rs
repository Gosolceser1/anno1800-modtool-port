//! `YESNO` (55523): questions and short messages, and the waiting form of
//! `SHOWINFOMSG` (55501). The height follows the text; without a header the
//! window sits 40 px higher, as in the original.

use super::*;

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
pub(super) fn yesno_specs(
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
        let box_h = string_size(text, font_size, 200, BOOKMAN, YESNO_W - 16).1;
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
                let (q, _events) = crate::native::pump_shortcuts(&[], 10);
                if q {
                    quit = true;
                    break;
                }
            } else {
                let (q, events) = crate::native::pump_shortcuts(&YESNO_KEYS, 10);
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
        let (quit, events) = crate::native::pump_shortcuts(&[VK_ESCAPE], 10);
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
