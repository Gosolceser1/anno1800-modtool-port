//! `GETUSERVALUES` (55786): name and description. "Cancel" always means
//! nothing was entered; the original could return a description without name.

use super::*;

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
pub(super) fn get_user_values_specs(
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
