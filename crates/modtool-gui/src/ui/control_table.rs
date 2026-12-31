//! Builds the control tables of windows whose layout depends on arguments.

use crate::ui::form::{
    COL_BACKCOLOR, Condition, ControlSpec, FontSpec, Kind, Rect, WindowSpec, translation_de,
};

pub(crate) const fn bookman(pt: f32, weight: u16) -> FontSpec {
    FontSpec::new(pt, weight, "Bookman Old Style")
}

/// A frameless window in the usual background colour. `layered`: magenta is
/// transparent.
pub(crate) const fn popup(
    function: &'static str,
    source_line: u32,
    (width, height): (i32, i32),
    layered: bool,
) -> WindowSpec {
    WindowSpec {
        title: "",
        width,
        height,
        style: 0x8000_0000,
        exstyle: if layered { 0x0008_0000 } else { 0 },
        color_key: if layered { 0x00FF_00FF } else { 0 },
        background: COL_BACKCOLOR,
        function,
        source_line,
    }
}

pub(crate) struct Table {
    function: &'static str,
    line: u32,
    pub controls: Vec<ControlSpec>,
}

impl Table {
    pub fn new(function: &'static str, line: u32) -> Self {
        Self {
            function,
            line,
            controls: Vec::new(),
        }
    }

    /// `text` is translated.
    pub fn add(
        &mut self,
        kind: Kind,
        var: &'static str,
        text: &'static str,
        rect: Rect,
        font: FontSpec,
    ) -> &mut ControlSpec {
        let instance =
            Box::leak(format!("{}-{}", self.function, self.controls.len()).into_boxed_str());
        self.controls.push(ControlSpec {
            instance,
            line: self.line,
            function: self.function,
            kind,
            var,
            text_key: text,
            text_en: text,
            text_de: translation_de(text).unwrap_or(text),
            rect,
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
        });
        self.controls.last_mut().expect("just added")
    }

    /// Text that is shown as it is.
    pub fn text(
        &mut self,
        kind: Kind,
        var: &'static str,
        text: &str,
        rect: Rect,
        font: FontSpec,
    ) -> &mut ControlSpec {
        let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
        let control = self.add(kind, var, "", rect, font);
        (control.text_en, control.text_de) = (text, text);
        control
    }

    /// `_GUICTRLCREATELABELTIP`: a centred label with its text as tooltip.
    pub fn heading(
        &mut self,
        var: &'static str,
        text: &str,
        rect: Rect,
        font: FontSpec,
    ) -> &mut ControlSpec {
        let label = self.text(Kind::Label, var, text, rect, font);
        // The original translates here once more (65918): a caller may pass
        // English, like "Storage".
        label.text_de = translation_de(label.text_en).unwrap_or(label.text_en);
        label.style_value = 1;
        (label.tooltip_en, label.tooltip_de) = (label.text_en, label.text_de);
        label
    }

    pub fn button(
        &mut self,
        var: &'static str,
        text: &'static str,
        rect: Rect,
        font: FontSpec,
    ) -> &mut ControlSpec {
        self.add(Kind::Button, var, text, rect, font)
    }

    /// `_GUICTRLCREATEBUTTONTIP`: a button with its text as tooltip.
    pub fn button_tip(
        &mut self,
        var: &'static str,
        text: &'static str,
        rect: Rect,
        font: FontSpec,
    ) -> &mut ControlSpec {
        let button = self.button(var, text, rect, font);
        set_tip(button, text);
        button
    }

    /// A button with `BS_BITMAP`.
    pub fn picture_button(
        &mut self,
        var: &'static str,
        tip: &'static str,
        rect: Rect,
        image: &'static str,
    ) -> &mut ControlSpec {
        let button = self.button(var, "", rect, FontSpec::new(8.25, 400, "MS Shell Dlg"));
        button.style_value = 0x80;
        button.image = image;
        set_tip(button, tip);
        button
    }

    fn pictures(&mut self, pictures: &[(&'static str, Rect)]) {
        for &(image, rect) in pictures {
            let picture = self.add(Kind::Pic, "", "", rect, bookman(10.0, 200));
            picture.image = image;
            // $GUI_WS_EX_PARENTDRAG
            picture.exstyle_value = 0x0010_0000;
        }
    }

    /// `CREATEWINDOW` (67711)
    pub fn window_frame(&mut self, width: i32, height: i32) {
        let bottom = height - 16;
        self.pictures(&[
            ("top_clear.bmp", Rect::new(0, 0, width, 40)),
            ("back_w.bmp", Rect::new(0, 40, 4, height - 40)),
            ("back_e.bmp", Rect::new(width - 4, 40, 4, height - 40)),
            ("back_s.bmp", Rect::new(0, height - 4, width, 4)),
            ("back_sw.bmp", Rect::new(0, bottom, 16, 16)),
            ("back_se.bmp", Rect::new(width - 16, bottom, 16, 16)),
            ("back_nw.bmp", Rect::new(0, 0, 16, 16)),
            ("back_ne.bmp", Rect::new(width - 16, 0, 16, 16)),
        ]);
    }

    /// `CREATEFRAME` (67733)
    pub fn frame(&mut self, width: i32, height: i32) {
        self.pictures(&[
            ("back_s.bmp", Rect::new(0, 0, width, 4)),
            ("back_w.bmp", Rect::new(0, 0, 4, height)),
            ("back_e.bmp", Rect::new(width - 4, 0, 4, height)),
            ("back_s.bmp", Rect::new(0, height - 4, width, 4)),
        ]);
    }

    /// The table for `NativeForm::create`, which keeps it until the end.
    pub fn leak(self) -> &'static [ControlSpec] {
        Box::leak(self.controls.into_boxed_slice())
    }
}

pub(crate) fn set_tip(control: &mut ControlSpec, tip: &'static str) {
    control.tooltip_key = tip;
    control.tooltip_en = tip;
    control.tooltip_de = translation_de(tip).unwrap_or(tip);
}
