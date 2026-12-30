//! The controls of `QUICKLOAD` (46521-46650).

use super::preview;
use crate::form::{
    COL_BACKCOLOR, COL_GREEN, COL_RED, COL_YELLOW, Condition, ControlSpec, FontSpec, Kind, Rect,
    translation_de,
};

pub(super) const LIST: &str = "$QPICKLIST1";
pub(super) const SEARCH: &str = "$ISEARCH";
pub(super) const DELETE: &str = "$Q_BT_DELETE_SELECTED";
pub(super) const DELETE_WITH_MOD: &str = "$Q_BT_DELETE_SELECTED_WITH_MOD";
pub(super) const VIEWER: &str = "$Q_TOGGLE_MODEL";
pub(super) const WIDTH: i32 = 780;
pub(super) const HEIGHT: i32 = 640;
pub(super) const EDITORS: [&str; 6] = [
    "$QLCATBTNS[0]",
    "$QLCATBTNS[1]",
    "$QLCATBTNS[2]",
    "$QLCATBTNS[3]",
    "$QLCATBTNS[4]",
    "$QLCATBTNS[5]",
];
/// "All" and the buttons of the folders.
pub(super) const FOLDERS: [&str; 12] = [
    "$QL_BTN[0]",
    "$QL_BTN[1]",
    "$QL_BTN[2]",
    "$QL_BTN[3]",
    "$QL_BTN[4]",
    "$QL_BTN[5]",
    "$QL_BTN[6]",
    "$QL_BTN[7]",
    "$QL_BTN[8]",
    "$QL_BTN[9]",
    "$QL_BTN[10]",
    "$QL_BTN[11]",
];

pub(super) const fn bookman(pt: f32, weight: u16) -> FontSpec {
    FontSpec::new(pt, weight, "Bookman Old Style")
}

/// Collects the control table.
#[derive(Default)]
pub(super) struct Specs(Vec<ControlSpec>);

impl Specs {
    pub fn add(
        &mut self,
        kind: Kind,
        var: &'static str,
        text: &'static str,
        rect: Rect,
        font: FontSpec,
    ) -> &mut ControlSpec {
        let instance = Box::leak(format!("QL-{}", self.0.len()).into_boxed_str());
        self.0.push(ControlSpec {
            instance,
            line: 46485,
            function: "QUICKLOAD",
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
        self.0.last_mut().expect("just added")
    }

    fn button(
        &mut self,
        var: &'static str,
        text: &'static str,
        rect: Rect,
        font: FontSpec,
    ) -> &mut ControlSpec {
        self.add(Kind::Button, var, text, rect, font)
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

    /// `CREATEWINDOW` (67711)
    fn frame(&mut self, width: i32) {
        let bottom = HEIGHT - 16;
        for (image, rect) in [
            ("top_clear.bmp", Rect::new(0, 0, width, 40)),
            ("back_w.bmp", Rect::new(0, 40, 4, HEIGHT - 40)),
            ("back_e.bmp", Rect::new(width - 4, 40, 4, HEIGHT - 40)),
            ("back_s.bmp", Rect::new(0, HEIGHT - 4, width, 4)),
            ("back_sw.bmp", Rect::new(0, bottom, 16, 16)),
            ("back_se.bmp", Rect::new(width - 16, bottom, 16, 16)),
            ("back_nw.bmp", Rect::new(0, 0, 16, 16)),
            ("back_ne.bmp", Rect::new(width - 16, 0, 16, 16)),
        ] {
            self.add(Kind::Pic, "", "", rect, bookman(10.0, 200)).image = image;
        }
    }
}

fn set_tip(control: &mut ControlSpec, tip: &'static str) {
    control.tooltip_key = tip;
    control.tooltip_en = tip;
    control.tooltip_de = translation_de(tip).unwrap_or(tip);
}

/// `editors`: with a button per editor; `with_preview`: 360 pixels wider.
pub(super) fn controls(editors: bool, multi: bool, with_preview: bool) -> Vec<ControlSpec> {
    let x = if with_preview { preview::WIDTH } else { 0 };
    let mut specs = Specs::default();
    specs.frame(WIDTH + x);
    let names = [
        "Products",
        "Farms",
        "Factories",
        "Items",
        "Vehicles",
        "Public",
    ];
    for (index, (var, name)) in EDITORS.into_iter().zip(names).enumerate() {
        let rect = Rect::new(16 + x + index as i32 * 536 / 6, 56, 85, 22);
        let button = specs.button(var, name, rect, bookman(9.0, 400));
        button.bg = COL_BACKCOLOR as i32;
        button.visible = editors;
    }
    let top = if editors { 80 } else { 56 };
    let rect = Rect::new(16 + x, top, 532, HEIGHT - 44 - top);
    let columns = "Name|GUID|Region| ";
    let list = specs.add(Kind::ListView, LIST, columns, rect, bookman(11.0, 400));
    // LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS, LVS_REPORT and LVS_SINGLESEL
    list.style_value = if multi { 0x49 } else { 0x4D };
    list.bg = COL_BACKCOLOR as i32;
    let rect = Rect::new(16, 4, WIDTH + x - 108, 36);
    let title = specs.add(
        Kind::Label,
        "$QTOP",
        "Choose Object",
        rect,
        bookman(20.0, 800),
    );
    title.fg = COL_YELLOW as i32;
    title.bg = -2;

    let small = bookman(10.0, 200);
    let right = 570 + x;
    specs.picture_button("$SELICON", "", Rect::new(right + 24, 56, 128, 128), "");
    for (index, var) in FOLDERS.into_iter().enumerate() {
        let text = if index == 0 { "All" } else { "" };
        let rect = Rect::new(right, 190 + 28 * index as i32, 176, 25);
        specs.button(var, text, rect, small).visible = index == 0;
    }
    let count = specs.button("$QLCOUNT", "", Rect::new(right, 564, 176, 24), small);
    set_tip(count, "Click to hide/unhide unsupported objects.");
    let ok = specs.button("$OK", "OK", Rect::new(right, 592, 84, 25), small);
    ok.bg = COL_GREEN as i32;
    let rect = Rect::new(right + 92, 592, 84, 25);
    specs.button("$CANCEL", "Cancel", rect, small).bg = COL_RED as i32;
    specs.picture_button(
        DELETE,
        "Remove mod from library.",
        Rect::new(550 + x, 56, 24, 24),
        "bt_delete.bmp",
    );
    specs.picture_button(
        DELETE_WITH_MOD,
        "Remove mod from library AND delete corresponding folder in new_mods.",
        Rect::new(550 + x, 88, 24, 24),
        "bt_kill.bmp",
    );

    let finder = "XML-based asset finder";
    let rect = Rect::new(16, 596, 16, 32);
    specs.picture_button("$BTSEARCH", finder, rect, "bt_arr_left.png");
    let rect = Rect::new(40, 596, 256, 32);
    let label = specs.add(Kind::Label, "", finder, rect, bookman(10.0, 600));
    // SS_RIGHT and SS_CENTERIMAGE
    label.style_value = 0x202;
    let rect = Rect::new(16 + x, 600, 128, 24);
    let mode = specs.button("$BTSEARCHMODE", "", rect, bookman(10.0, 600));
    mode.bg = COL_BACKCOLOR as i32;
    let rect = Rect::new(146 + x, 600, 344, 24);
    specs.add(Kind::Input, SEARCH, "", rect, bookman(12.0, 200));
    specs.picture_button(
        "$BTCLEAR",
        "Search (name or guid)",
        Rect::new(494 + x, 600, 24, 24),
        "bt_clearsearch.bmp",
    );
    let rect = Rect::new(520 + x, 600, 24, 24);
    specs.picture_button(VIEWER, "Toggle model viewer.", rect, "bt_modelview_d.bmp");
    if with_preview {
        preview::add_controls(&mut specs);
    }
    specs.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_have_the_places_of_the_original() {
        let narrow = controls(true, false, false);
        let wide = controls(false, true, true);
        let rect = |specs: &[ControlSpec], var: &str| {
            let spec = specs.iter().find(|spec| spec.var == var);
            spec.expect("control").rect
        };
        assert_eq!(rect(&narrow, LIST), Rect::new(16, 80, 532, 516));
        assert_eq!(rect(&wide, LIST), Rect::new(376, 56, 532, 540));
        assert_eq!(rect(&narrow, FOLDERS[11]), Rect::new(570, 498, 176, 25));
        assert_eq!(rect(&wide, SEARCH), Rect::new(506, 600, 344, 24));
        assert_eq!(rect(&wide, "$BTSEARCH"), Rect::new(16, 596, 16, 32));
        assert_eq!(rect(&narrow, EDITORS[5]), Rect::new(462, 56, 85, 22));
    }
}
