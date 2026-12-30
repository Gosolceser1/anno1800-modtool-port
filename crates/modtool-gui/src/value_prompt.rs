//! `GETUSERVALUE` (70586) that the ship editor drives itself.

use windows_sys::Win32::Foundation::HWND;

use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec};
use crate::native::{CreateOptions, NativeForm, UiEvent};
use crate::resources::Resources;

pub(crate) struct Prompt {
    pub(crate) form: NativeForm,
    #[allow(dead_code)]
    pub(crate) message: String,
    pub(crate) value: String,
    pub(crate) done: bool,
    pub(crate) accepted: bool,
}

impl Prompt {
    pub(crate) fn finish_ok(&mut self) {
        self.value = self.form.text("$DUSERINPUT");
        if self.value.is_empty() {
            return;
        }
        self.done = true;
        self.accepted = true;
    }

    /// Feed one event to the GETUSERVALUE prompt (Enter/Esc/OK/Cancel/close).
    pub(crate) fn handle_event(&mut self, event: UiEvent) {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Key { vk, .. } => match vk {
                0x0D => self.finish_ok(),
                0x1B => {
                    self.done = true;
                    self.accepted = false;
                }
                _ => {}
            },
            UiEvent::Close { window } if window == hwnd => {
                self.done = true;
                self.accepted = false;
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    if var == "$DUSERINPUT" && code == 0x0300 {
                        self.value = self.form.text("$DUSERINPUT");
                    } else if code == 0 {
                        match var {
                            "$_OK" => self.finish_ok(),
                            "$_NO" => {
                                self.done = true;
                                self.accepted = false;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// `GETUSERVALUE` dialog (70586-70655): 300x110 layered popup owned by the
/// parent, `CREATEFRAME` chrome, centred label, input, OK/Cancel.
pub(crate) fn build_prompt(
    resources: &Resources,
    lang: Lang,
    parent: HWND,
    message: &str,
    default: &str,
) -> Result<Prompt, String> {
    let message_en: &'static str = Box::leak(message.to_owned().into_boxed_str());
    let default_en: &'static str = Box::leak(default.to_owned().into_boxed_str());
    let bookman = |pt: f32, weight: u16| FontSpec::new(pt, weight, "Bookman Old Style");
    let base = ControlSpec {
        instance: "",
        line: 0,
        function: "GETUSERVALUE",
        kind: Kind::Button,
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
        font: bookman(10.0, 400),
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    };
    let pic = |instance: &'static str, line: u32, rect: Rect, image: &'static str| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        image,
        ..base
    };
    let label = ControlSpec {
        instance: "G0005",
        line: 70600,
        kind: Kind::Label,
        var: "$DEFINFOS",
        text_en: message_en,
        text_de: message_en,
        rect: Rect::new(8, 16, 284, 24),
        style_value: 1, // $SS_CENTER
        tooltip_en: message_en,
        tooltip_de: message_en,
        ..base
    };
    let input = ControlSpec {
        instance: "G0006",
        line: 70603,
        kind: Kind::Input,
        var: "$DUSERINPUT",
        text_en: default_en,
        text_de: default_en,
        rect: Rect::new(8, 36, 284, 24),
        ..base
    };
    let (ok_en, ok_de) = ("OK", crate::form::translation_de("OK").unwrap_or("OK"));
    let (cancel_en, cancel_de) = (
        "Cancel",
        crate::form::translation_de("Cancel").unwrap_or("Cancel"),
    );
    let ok = ControlSpec {
        instance: "G0007",
        line: 70617,
        kind: Kind::Button,
        var: "$_OK",
        text_en: ok_en,
        text_de: ok_de,
        rect: Rect::new(77, 70, 68, 24),
        style_value: 1, // $BS_DEFPUSHBUTTON (original BS_BITMAP defect fixed)
        tooltip_en: ok_en,
        tooltip_de: ok_de,
        ..base
    };
    let cancel = ControlSpec {
        instance: "G0008",
        line: 70618,
        kind: Kind::Button,
        var: "$_NO",
        text_en: cancel_en,
        text_de: cancel_de,
        rect: Rect::new(154, 70, 68, 24),
        style_value: 0,
        tooltip_en: cancel_en,
        tooltip_de: cancel_de,
        ..base
    };
    let specs: Vec<ControlSpec> = vec![
        // CREATEFRAME($GUIW, $GUIH) 67733-67739: back_s (top), w, e, s.
        pic("G0001", 67734, Rect::new(0, 0, 300, 4), "back_s.bmp"),
        pic("G0002", 67735, Rect::new(0, 0, 4, 110), "back_w.bmp"),
        pic("G0003", 67736, Rect::new(296, 0, 4, 110), "back_e.bmp"),
        pic("G0004", 67737, Rect::new(0, 106, 300, 4), "back_s.bmp"),
        label,
        input,
        ok,
        cancel,
    ];
    let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
    let window = WindowSpec {
        title: "",
        width: 300,
        height: 110,
        style: 0x8000_0000,
        exstyle: 0x0008_0000,
        color_key: 0x00FF_00FF,
        background: 0x00DA_CF_A7,
        function: "GETUSERVALUE",
        source_line: 70591,
    };
    let form = NativeForm::create(
        &window,
        specs,
        &[],
        resources,
        lang,
        CreateOptions {
            position: None,
            owner: Some(parent),
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: Some(((1600 - 300) / 2, (692 - 110) / 2)),
        },
    )?;
    let value = form.text("$DUSERINPUT");
    form.set_focus_var("$DUSERINPUT");
    form.show();
    // Select the existing text so typing replaces it.
    if let Some(hwnd) = form.hwnd_by_var("$DUSERINPUT") {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                hwnd, 0x00B1, // EM_SETSEL
                0, -1,
            );
        }
    }
    Ok(Prompt {
        form,
        message: message.to_owned(),
        value,
        done: false,
        accepted: false,
    })
}
