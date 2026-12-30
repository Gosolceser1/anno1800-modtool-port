//! The controls of `QUICKLOAD` (46521-46650).

use super::preview;
use crate::ui::control_table::{Table, bookman, set_tip};
use crate::ui::form::{COL_BACKCOLOR, COL_GREEN, COL_RED, COL_YELLOW, ControlSpec, Kind, Rect};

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

/// `editors`: with a button per editor; `with_preview`: 360 pixels wider.
pub(super) fn controls(editors: bool, multi: bool, with_preview: bool) -> Vec<ControlSpec> {
    let x = if with_preview { preview::WIDTH } else { 0 };
    let mut specs = Table::new("QUICKLOAD", 46485);
    specs.window_frame(WIDTH + x, HEIGHT);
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
    specs.controls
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
