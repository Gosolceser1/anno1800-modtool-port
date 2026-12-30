//! `TITLESPLASH`

use super::FormSpec;
use crate::ui::form::{Condition, ControlSpec, FontSpec, Kind, Rect, WindowSpec};

pub const FORM: FormSpec = FormSpec {
    id: "F05",
    function: "TITLESPLASH",
    window: WindowSpec {
        title: "",
        width: 748,
        height: 590,
        style: 0x80000000,
        exstyle: 0x00080000,
        color_key: 0x00FF00FF,
        background: 0x00DACFA7,
        function: "TITLESPLASH",
        source_line: 43311,
    },
    controls: CONTROLS,
    menus: &[],
};

#[rustfmt::skip]
const CONTROLS: &[ControlSpec] = &[
    ControlSpec { instance: "F05-I0002", line: 43313, function: "TITLESPLASH", kind: Kind::Pic, var: "$BACKPIC", text_key: "", text_en: "", text_de: "", rect: Rect { x: 0, y: 0, w: 748, h: 590 }, style_value: -1, style_expr: "", exstyle_value: -1, exstyle_expr: "", parent: "", image: "", images: &[], dynamic_image: false, tooltip_key: "", tooltip_en: "", tooltip_de: "", font: FontSpec { pt: 8.5, weight: 400, face: "MS Shell Dlg" }, fg: -1, bg: -3, visible: true, enabled: true, checked: false, condition: Condition::None, init_kinds: &[], init_lines: &[] },
];
