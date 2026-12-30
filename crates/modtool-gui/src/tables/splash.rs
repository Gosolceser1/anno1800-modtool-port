//! `SHOWWAITSPLASH`

use super::FormSpec;
use crate::ui::form::{Condition, ControlSpec, FontSpec, Kind, Rect, WindowSpec};

pub const FORM: FormSpec = FormSpec {
    id: "F12",
    function: "SHOWWAITSPLASH",
    window: WindowSpec {
        title: "",
        width: 460,
        height: 87,
        style: 0x80000000,
        exstyle: 0x00080000,
        color_key: 0x00FF00FF,
        background: 0x00DACFA7,
        function: "SHOWWAITSPLASH",
        source_line: 52890,
    },
    controls: CONTROLS,
    menus: &[],
};

#[rustfmt::skip]
const CONTROLS: &[ControlSpec] = &[
    ControlSpec { instance: "F12-I0001", line: 52896, function: "SHOWWAITSPLASH", kind: Kind::Pic, var: "$HPIC", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 0, w: 460, h: 87 }, style_value: -1, style_expr: "", exstyle_value: -1, exstyle_expr: "", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: 16777215, bg: -3, visible: true, enabled: false, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F12-I0002", line: 52898, function: "SHOWWAITSPLASH", kind: Kind::Label, var: "$ISTATUS", text_key: "", text_en: "", text_de: "", rect: Rect { x: 100, y: 62, w: 260, h: 20 }, style_value: 513, style_expr: "BitOR($SS_CENTER, $SS_CENTERIMAGE)", exstyle_value: -1, exstyle_expr: "", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: 16777215, bg: -2, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F12-I0003", line: 52900, function: "SHOWWAITSPLASH", kind: Kind::Label, var: "$ISTATUS_L", text_key: "", text_en: "", text_de: "", rect: Rect { x: 20, y: 62, w: 160, h: 20 }, style_value: 512, style_expr: "BitOR($SS_LEFT, $SS_CENTERIMAGE)", exstyle_value: -1, exstyle_expr: "", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: 16777215, bg: -2, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F12-I0004", line: 52902, function: "SHOWWAITSPLASH", kind: Kind::Label, var: "$ISTATUS_R", text_key: "", text_en: "", text_de: "", rect: Rect { x: 360, y: 62, w: 80, h: 20 }, style_value: 514, style_expr: "BitOR($SS_RIGHT, $SS_CENTERIMAGE)", exstyle_value: -1, exstyle_expr: "", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: 16777215, bg: -2, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
];
