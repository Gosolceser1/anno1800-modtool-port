//! `_PROGRESSONSTART`

use super::FormSpec;
use crate::ui::form::{Condition, ControlSpec, FontSpec, Kind, Rect, WindowSpec};

pub const FORM: FormSpec = FormSpec {
    id: "F39",
    function: "_PROGRESSONSTART",
    window: WindowSpec {
        title: "",
        width: 430,
        height: 8,
        style: 0x80000000,
        exstyle: 0x00080000,
        color_key: 0x00FF00FF,
        background: 0x00DACFA7,
        function: "_PROGRESSONSTART",
        source_line: 63194,
    },
    controls: CONTROLS,
    menus: &[],
};

#[rustfmt::skip]
const CONTROLS: &[ControlSpec] = &[
    ControlSpec { instance: "F39-I0001", line: 63198, function: "_PROGRESSONSTART", kind: Kind::Pic, var: "$HPIC", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 0, w: 430, h: 8 }, style_value: -1, style_expr: "", exstyle_value: -1, exstyle_expr: "", parent: "", image: "progressstart.bmp", images: &["progressstart.bmp"], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: 16777215, bg: -3, visible: true, enabled: false, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
];
