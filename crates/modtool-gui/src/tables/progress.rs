//! `_PROGRESSON`

use super::FormSpec;
use crate::ui::form::{Condition, ControlSpec, FontSpec, Kind, Rect, WindowSpec};

pub const FORM: FormSpec = FormSpec {
    id: "F38",
    function: "_PROGRESSON",
    window: WindowSpec {
        title: "",
        width: 460,
        height: 87,
        style: 0x80000000,
        exstyle: 0x00080000,
        color_key: 0x00FF00FF,
        background: 0x00DACFA7,
        function: "_PROGRESSON",
        source_line: 63167,
    },
    controls: CONTROLS,
    menus: &[],
};

#[rustfmt::skip]
const CONTROLS: &[ControlSpec] = &[
    ControlSpec { instance: "F38-I0001", line: 63171, function: "_PROGRESSON", kind: Kind::Pic, var: "$HPIC", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 0, w: 460, h: 87 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "progress.bmp", images: &["progress.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: 16777215, bg: -3, visible: true, enabled: false, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F38-I0002", line: 63173, function: "_PROGRESSON", kind: Kind::Label, var: "$PROGMAINTEXT", text_key: "", text_en: "", text_de: "", rect: Rect { x: 16, y: 12, w: 428, h: 18 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 12.0, weight: 800, face: "Bookman Old Style" }, fg: 128, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F38-I0003", line: 63176, function: "_PROGRESSON", kind: Kind::Label, var: "$PROGSUBTEXT", text_key: "", text_en: "", text_de: "", rect: Rect { x: 16, y: 32, w: 428, h: 14 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 9.0, weight: 400, face: "Bookman Old Style" }, fg: 128, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
];
