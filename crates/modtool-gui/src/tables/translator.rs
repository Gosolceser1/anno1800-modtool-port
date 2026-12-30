//! `GUITRANSLATOR`

use super::FormSpec;
use crate::ui::form::{Condition, ControlSpec, FontSpec, Kind, Rect, WindowSpec};

pub const FORM: FormSpec = FormSpec {
    id: "F56",
    function: "GUITRANSLATOR",
    window: WindowSpec {
        title: "",
        width: 400,
        height: 692,
        style: 0x80000000,
        exstyle: 0x00080000,
        color_key: 0x00FF00FF,
        background: 0x00DACFA7,
        function: "GUITRANSLATOR",
        source_line: 74612,
    },
    controls: CONTROLS,
    menus: &[],
};

#[rustfmt::skip]
const CONTROLS: &[ControlSpec] = &[
    ControlSpec { instance: "F56-I0001", line: 74613, function: "GUITRANSLATOR", kind: Kind::Button, var: "$RELOAD", text_key: "Reset", text_en: "Reset", text_de: "Reset", rect: Rect { x: 55, y: 652, w: 90, h: 24 }, style_value: -1, style_expr: "", exstyle_value: -1, exstyle_expr: "", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "Reset", tooltip_de: "Reset", font: FontSpec { pt: 11.0, weight: 400, face: "Bookman Old Style" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0002", line: 74615, function: "GUITRANSLATOR", kind: Kind::Button, var: "$CLOSESAVE", text_key: "Close", text_en: "Close", text_de: "Schließen", rect: Rect { x: 255, y: 652, w: 90, h: 24 }, style_value: -1, style_expr: "", exstyle_value: -1, exstyle_expr: "", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "Close", tooltip_de: "Schließen", font: FontSpec { pt: 11.0, weight: 400, face: "Bookman Old Style" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0003", line: 67713, function: "CREATEWINDOW", kind: Kind::Pic, var: "", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 0, w: 400, h: 40 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "top_clear.bmp", images: &["top_clear.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0004", line: 67714, function: "CREATEWINDOW", kind: Kind::Pic, var: "", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 40, w: 4, h: 652 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "back_w.bmp", images: &["back_w.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0005", line: 67715, function: "CREATEWINDOW", kind: Kind::Pic, var: "", text_key: "", text_en: "", text_de: "", rect: Rect { x: 396, y: 40, w: 4, h: 652 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "back_e.bmp", images: &["back_e.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0006", line: 67716, function: "CREATEWINDOW", kind: Kind::Pic, var: "", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 688, w: 400, h: 4 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "back_s.bmp", images: &["back_s.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0007", line: 67717, function: "CREATEWINDOW", kind: Kind::Pic, var: "", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 676, w: 16, h: 16 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "back_sw.bmp", images: &["back_sw.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0008", line: 67718, function: "CREATEWINDOW", kind: Kind::Pic, var: "", text_key: "", text_en: "", text_de: "", rect: Rect { x: 384, y: 676, w: 16, h: 16 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "back_se.bmp", images: &["back_se.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0009", line: 67719, function: "CREATEWINDOW", kind: Kind::Pic, var: "", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 0, w: 16, h: 16 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "back_nw.bmp", images: &["back_nw.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0010", line: 67720, function: "CREATEWINDOW", kind: Kind::Pic, var: "", text_key: "", text_en: "", text_de: "", rect: Rect { x: 384, y: 0, w: 16, h: 16 }, style_value: -1, style_expr: "+ -1", exstyle_value: 1048576, exstyle_expr: "$GUI_WS_EX_PARENTDRAG", parent: "", image: "back_ne.bmp", images: &["back_ne.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
    ControlSpec { instance: "F56-I0011", line: 74618, function: "GUITRANSLATOR", kind: Kind::ListView, var: "$LTRANS", text_key: "", text_en: "GUI Text|Translation", text_de: "GUI Text|Translation", rect: Rect { x: 8, y: 48, w: 384, h: 596 }, style_value: 9, style_expr: "BitOR($LVS_REPORT, $LVS_SHOWSELALWAYS)", exstyle_value: -1, exstyle_expr: "", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 11.0, weight: 400, face: "Bookman Old Style" }, fg: -1, bg: 14340007, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
];
