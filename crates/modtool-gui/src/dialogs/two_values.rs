//! `GET2VAL` (54408): asks for the width and height of a model of unknown
//! size. The original has only "OK"; here Esc and the close button cancel.

use super::*;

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
pub(super) fn get2val_specs(val1: &'static str, val2: &'static str) -> Vec<ControlSpec> {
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
