//! Source-parity tests for the Farm and Factory editors.
//!
//! Every generated `ControlSpec` / `MenuSpec` / `WindowSpec` in
//! `tables::buildings.rs` is re-derived from `_research/ui-forms/forms_expanded.json`
//! (extracted from `_research/autoit/AssetEditor.decoded.au3`) and compared:
//! creation order, kind/class mapping, AutoIt style rules, rectangles,
//! English/German text, images, tooltips, fonts, colours, initial state,
//! conditions, init props, context menus and the shared `$FACTORYEXGUI` window.
//!
//! The Item/Vehicle/Public tables emitted by the same generic generator are
//! checked for inventory totals, creation order, kinds, rectangles, windows,
//! menus and representative dynamic captions (their editors are not wired yet).

#![allow(
    clippy::collapsible_if,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use modtool_gui::tables::buildings::{
    FACTORY_CONTROLS, FACTORY_EXTRAS_CONTROLS, FACTORY_EXTRAS_WINDOW, FACTORY_MENUS,
    FACTORY_WINDOW, FARM_CONTROLS, FARM_EXTRAS_CONTROLS, FARM_EXTRAS_WINDOW, FARM_MENUS,
    FARM_WINDOW,
};
use modtool_gui::tables::item::{ITEM_CONTROLS, ITEM_MENUS, ITEM_WINDOW};
use modtool_gui::tables::public::{PUBLIC_CONTROLS, PUBLIC_MENUS, PUBLIC_WINDOW};
use modtool_gui::tables::vehicle::{VEHICLE_CONTROLS, VEHICLE_MENUS, VEHICLE_WINDOW};
use modtool_gui::ui::form::{
    Condition, ControlSpec, Kind, MenuSpec, WindowSpec, is_drag_handle, listview_exstyle,
    native_exstyle, native_style,
};
use serde_json::Value;

const BACKGROUND: u32 = 14_340_007;
const BOOKMAN: &str = "Bookman Old Style";
const SHELL: &str = "MS Shell Dlg";

/// The list of texts was made with the last of several translations of a key;
/// `CREATEGUITRANS` (44195) takes the first.
fn german_of(key: &str, listed: &str) -> String {
    match modtool_gui::ui::form::translation_de(key) {
        Some(first) if !listed.contains(&first.replace("\\n", "\r\n")) => {
            modtool_gui::ui::form::translate(modtool_gui::ui::form::Lang::German, key)
        }
        _ => listed.to_owned(),
    }
}

fn inventory() -> Option<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_research/ui-forms/forms_expanded.json");
    if !path.is_file() {
        eprintln!("SKIP: UI inventory not found at {}", path.display());
        return None;
    }
    Some(serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap())
}

fn s(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

fn i(value: &Value) -> i64 {
    value.as_i64().unwrap_or(0)
}

fn eval_en(expr: &str) -> Option<String> {
    let mut trimmed = expr.trim();
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        trimmed = &trimmed[1..trimmed.len() - 1];
    }
    let mut literals = Vec::new();
    let mut residue = String::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '"' {
            let mut literal = String::new();
            index += 1;
            while index < chars.len() {
                if chars[index] == '"' {
                    if index + 1 < chars.len() && chars[index + 1] == '"' {
                        literal.push('"');
                        index += 2;
                        continue;
                    }
                    index += 1;
                    break;
                }
                literal.push(chars[index]);
                index += 1;
            }
            literals.push(literal);
        } else {
            residue.push(chars[index]);
            index += 1;
        }
    }
    let residue = residue
        .replace("GUI_TRANSLATE", "")
        .replace("GT", "")
        .replace(['&', '(', ')'], "");
    if residue.trim().is_empty() && !literals.is_empty() {
        Some(literals.join(""))
    } else {
        None
    }
}

fn expected_text(control: &Value) -> (String, String) {
    let kind = s(&control["kind"]);
    if kind == "Pic" {
        return (String::new(), String::new());
    }
    let text = &control["text"];
    let expr = s(&text["expr"]);
    let final_text = s(&text["final"]);
    let status = s(&text["status"]);
    if status == "empty" || status == "none" {
        return (String::new(), String::new());
    }
    let mut english = eval_en(expr).unwrap_or_default();
    let mut german = final_text.to_owned();
    if status == "literal" {
        if !english.is_empty() {
            german = english.clone();
        } else {
            english = final_text.to_owned();
        }
    }
    if english.is_empty() {
        english = s(&text["key"]).to_owned();
    }
    if english.is_empty() {
        english = final_text.to_owned();
    }
    (english, german)
}

fn expected_condition(control: &Value) -> Condition {
    let conditions = control["condition"].as_array().unwrap();
    let joined = conditions
        .iter()
        .filter_map(|value| value.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if joined.contains("IsArray($ATABPOS)") {
        return Condition::TabBkColor;
    }
    if joined.contains("$G_MANUAL_GUID") {
        if joined.contains("Not(") {
            return Condition::ManualGuidButton;
        }
        return Condition::ManualGuidInput;
    }
    Condition::None
}

fn base_font(form: &str, control: &Value) -> (f32, u16, &'static str) {
    let function = s(&control["function"]);
    let line = i(&control["source_line"]);
    let window = s(&control["window"]);
    match form {
        "Farm" | "Factory" => {
            if function == "CREATEBACKGROUND" {
                (8.5, 400, SHELL)
            } else if window == "$FACTORYEXGUI" {
                if function == "CREATEWINDOW" {
                    (8.5, 400, SHELL)
                } else if function == "CREATEINCIDENTINFECTABLEGUI" && line < 62648 {
                    // top_clear picture created before GUISetFont(9) at 62648.
                    (8.5, 400, SHELL)
                } else {
                    (9.0, 400, BOOKMAN)
                }
            } else {
                (10.0, 400, BOOKMAN)
            }
        }
        "Item" => {
            if function == "CREATEBACKGROUND" {
                (8.5, 400, SHELL)
            } else if function == "CREATEITEMGUI" && line > 61868 {
                (9.0, 400, BOOKMAN)
            } else {
                (10.0, 400, BOOKMAN)
            }
        }
        // Vehicle: GUISetFont(9) 61515; Public: GUISetFont(9) 61088.
        _ => (9.0, 400, BOOKMAN),
    }
}

fn expected_kind(kind: &str) -> Kind {
    match kind {
        "Label" => Kind::Label,
        "Button" => Kind::Button,
        "Checkbox" => Kind::Checkbox,
        "Radio" => Kind::Radio,
        "Input" => Kind::Input,
        "Edit" => Kind::Edit,
        "Combo" => Kind::Combo,
        "ListView" => Kind::ListView,
        "Pic" => Kind::Pic,
        "Updown" => Kind::Updown,
        "Tab" => Kind::Tab,
        "TabItem" => Kind::TabItem,
        "Dummy" => Kind::Dummy,
        "ComboBoxEx" => Kind::ComboBoxEx,
        "Group" => Kind::Group,
        other => panic!("unknown inventory kind {other}"),
    }
}

fn check_control(form: &str, spec: &ControlSpec, control: &Value, is_extras: bool) {
    let id = s(&control["instance_id"]);
    let kind_name = s(&control["kind"]);
    let window = s(&control["window"]);
    let function = s(&control["function"]);
    let line = i(&control["source_line"]);
    assert_eq!(spec.instance, id, "{id} instance");
    assert_eq!(spec.line as i64, line, "{id} source line");
    assert_eq!(spec.function, function, "{id} function");
    assert_eq!(spec.kind, expected_kind(kind_name), "{id} kind");
    assert_eq!(spec.kind.inventory_kind(), kind_name, "{id} inventory kind");
    assert_eq!(spec.var, s(&control["var"]), "{id} var");

    // --- explicit style / exstyle ---
    let style = &control["style"];
    let expected_style = style["value"].as_i64().unwrap_or(-1);
    assert_eq!(
        spec.style_value as i64, expected_style,
        "{id} explicit style"
    );
    assert_eq!(spec.style_expr, s(&style["expr"]), "{id} style expr");
    let exstyle = &control["exstyle"];
    let expected_exstyle = exstyle["value"].as_i64().unwrap_or(-1);
    assert_eq!(
        spec.exstyle_value as i64, expected_exstyle,
        "{id} explicit exstyle"
    );
    assert_eq!(spec.exstyle_expr, s(&exstyle["expr"]), "{id} exstyle expr");
    assert_eq!(spec.parent, s(&control["parent"]["var"]), "{id} parent");

    // --- rectangle ---
    let rect_value = |key: &str| control[key]["value"].as_i64();
    if matches!(spec.kind, Kind::TabItem | Kind::Dummy) {
        assert_eq!(
            (spec.rect.x, spec.rect.y, spec.rect.w, spec.rect.h),
            (0, 0, 0, 0),
            "{id} bookkeeping rect"
        );
        assert!(!spec.kind.is_child_window(), "{id} no Win32 window");
        assert_eq!(spec.kind.class_name(), "", "{id} no class");
    } else if spec.condition == Condition::TabBkColor {
        // Runtime-resolved: _GUICtrlTab_GetItemRect(-1) display rectangle.
        assert_eq!(
            (spec.rect.x, spec.rect.y, spec.rect.w, spec.rect.h),
            (0, 0, 0, 0),
            "{id} runtime rect"
        );
        assert!(rect_value("x").is_none() && rect_value("y").is_none());
    } else {
        let expected = [
            rect_value("x").unwrap_or(0),
            rect_value("y").unwrap_or(0),
            rect_value("w").unwrap_or(0),
            rect_value("h").unwrap_or(0),
        ];
        assert_eq!(
            [
                spec.rect.x as i64,
                spec.rect.y as i64,
                spec.rect.w as i64,
                spec.rect.h as i64
            ],
            expected,
            "{id} rect"
        );
        assert!(spec.kind.is_child_window(), "{id} is a child window");
        assert!(!spec.kind.class_name().is_empty());
    }

    // --- AutoIt native style rules ---
    if spec.kind.is_child_window() {
        let native = native_style(spec);
        assert_eq!(native & 0x4000_0000, 0x4000_0000, "{id} WS_CHILD");
        assert_eq!(native & 0x1000_0000 != 0, spec.visible, "{id} WS_VISIBLE");
        assert_eq!(native & 0x0800_0000 != 0, !spec.enabled, "{id} WS_DISABLED");
        match spec.kind {
            Kind::Label => assert_eq!(native & 0x100, 0x100, "{id} SS_NOTIFY forced"),
            Kind::Button => assert_eq!(native & 0x10000, 0x10000, "{id} WS_TABSTOP forced"),
            Kind::Checkbox | Kind::Radio => {
                assert_eq!(native & 0x10000, 0x10000, "{id} WS_TABSTOP forced");
                assert_ne!(native & 0xF, 0, "{id} auto checkbox/radio style");
            }
            Kind::Input => {
                assert_eq!(native & 0x10000, 0x10000, "{id} WS_TABSTOP forced");
                assert_eq!(native & 0x4, 0, "{id} ES_MULTILINE reset");
            }
            Kind::Edit => assert_eq!(native & 0x10004, 0x10004, "{id} ES_MULTILINE|WS_TABSTOP"),
            Kind::Combo => assert_eq!(native & 0x10000, 0x10000, "{id} WS_TABSTOP forced"),
            Kind::ListView => {
                assert_eq!(native & 0x1, 0x1, "{id} LVS_REPORT");
                assert_eq!(listview_exstyle(spec), 0x20, "{id} LVS_EX_FULLROWSELECT");
            }
            Kind::Pic => {
                assert_eq!(native & 0x20E, 0xE, "{id} SS_BITMAP, not centred");
                if spec.style_value < 0 {
                    assert_eq!(native & 0x100, 0x100, "{id} SS_NOTIFY default");
                }
            }
            Kind::Updown => assert!(native & 0x82 == 0x82 && native & 0xC != 0, "{id} UDS_*"),
            Kind::Tab => {
                // GUICtrlCreateTab: default none, forced $TCS_TOOLTIPS,
                // $WS_TABSTOP, $WS_CLIPSIBLINGS.
                assert_eq!(native & 0x0201_4000, 0x0201_4000, "{id} tab forced styles");
                assert_eq!(
                    native & 0xFFFF & !0x4000,
                    0,
                    "{id} no tab style by default (only forced TCS_TOOLTIPS)"
                );
                assert_eq!(native_exstyle(spec), 0, "{id} tab exstyle default");
            }
            Kind::ComboBoxEx => {
                assert_eq!(native & 0x10000, 0x10000, "{id} ComboBoxEx WS_TABSTOP");
            }
            Kind::Group => {
                assert_eq!(native & 0xF, 0x7, "{id} Group BS_GROUPBOX");
                assert_eq!(native & 0x10000, 0, "{id} Group no WS_TABSTOP");
            }
            Kind::TabItem | Kind::Dummy => unreachable!(),
        }
        if matches!(
            spec.kind,
            Kind::Label | Kind::Button | Kind::Pic | Kind::Tab
        ) {
            let default_ex = if spec.kind == Kind::Button { 0x100 } else { 0 };
            let expected_ex = if spec.exstyle_value < 0 {
                default_ex
            } else {
                spec.exstyle_value as u32
            };
            assert_eq!(native_exstyle(spec), expected_ex, "{id} exstyle");
        }
    }
    assert_eq!(
        is_drag_handle(spec),
        kind_name == "Pic" && (spec.exstyle_value as u32 & 0x10_0000) != 0,
        "{id} drag handle"
    );

    // --- English / German captions ---
    let (english, german) = expected_text(control);
    assert_eq!(spec.text_en, english, "{id} English text");
    assert_eq!(
        spec.text_de,
        german_of(spec.text_key, &german),
        "{id} German text"
    );
    assert_eq!(
        spec.text_key,
        s(&control["text"]["key"]),
        "{id} translation key"
    );

    // --- images ---
    let final_images: Vec<String> = control["final_images"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|image| image["file"].as_str().map(str::to_owned))
        .collect();
    let dynamic = control["final_images"]
        .as_array()
        .unwrap()
        .iter()
        .any(|image| image["dynamic"].as_bool().unwrap_or(false));
    let mut last_image: Option<String> = None;
    for prop in control["props"]
        .as_array()
        .unwrap()
        .iter()
        .chain(control["init_props"].as_array().unwrap().iter())
    {
        if s(&prop["kind"]) == "GUICtrlSetImage" {
            if let Some(file) = prop["resolved"]["image"]["file"].as_str() {
                last_image = Some(file.to_owned());
            }
        }
    }
    let expected_initial = if spec.var == "$BTSWITCHLANG" {
        String::new()
    } else {
        last_image
            .or_else(|| final_images.first().cloned())
            .unwrap_or_default()
    };
    assert_eq!(spec.image, expected_initial, "{id} initial image");
    let mut spec_images: Vec<String> = spec
        .images
        .iter()
        .map(|image| (*image).to_owned())
        .collect();
    let mut inventory_images = final_images;
    spec_images.sort();
    inventory_images.sort();
    assert_eq!(spec_images, inventory_images, "{id} image candidates");
    assert_eq!(spec.dynamic_image, dynamic, "{id} dynamic image");

    // --- tooltip ---
    let mut last_tip: Option<&Value> = None;
    for prop in control["props"]
        .as_array()
        .unwrap()
        .iter()
        .chain(control["init_props"].as_array().unwrap().iter())
    {
        if s(&prop["kind"]) == "GUICtrlSetTip" {
            last_tip = Some(prop);
        }
    }
    if let Some(tip) = last_tip {
        let resolved = &tip["resolved"];
        let de = s(&resolved["text"]);
        let args = tip["args_expr"].as_array().unwrap();
        let expr = args.last().map(s).unwrap_or("");
        let mut en = eval_en(expr).unwrap_or_default();
        if en.is_empty() {
            en = s(&resolved["text_key"]).to_owned();
        }
        if en.is_empty() {
            en = de.to_owned();
        }
        assert_eq!(spec.tooltip_en, en, "{id} English tooltip");
        assert_eq!(
            spec.tooltip_de,
            german_of(spec.tooltip_key, de),
            "{id} German tooltip"
        );
    } else {
        // The Clone button has the tip that 66486 gives to the button above it.
        let own_tip = spec.var == "$BTCLONEFARMFIELD";
        assert!(own_tip || spec.tooltip_en.is_empty(), "{id} no tooltip");
        assert!(own_tip || spec.tooltip_de.is_empty(), "{id} no tooltip");
    }

    // --- fonts (base GUISetFont state + explicit GUICtrlSetFont props) ---
    let (mut pt, mut weight, mut face) = base_font(form, control);
    for prop in control["props"]
        .as_array()
        .unwrap()
        .iter()
        .chain(control["init_props"].as_array().unwrap().iter())
    {
        if s(&prop["kind"]) == "GUICtrlSetFont" {
            let resolved = &prop["resolved"];
            if let Some(size) = resolved["size"].as_f64() {
                pt = size as f32;
            }
            if let Some(value) = resolved["weight"].as_u64() {
                weight = value as u16;
            }
            if let Some(font_face) = resolved["font"].as_str() {
                face = font_face;
            }
        }
    }
    assert_eq!(spec.font.pt, pt, "{id} font pt");
    assert_eq!(spec.font.weight, weight, "{id} font weight");
    assert_eq!(spec.font.face, face, "{id} font face");

    // --- colours ---
    let mut fg = -1i64;
    let mut bg = -3i64;
    for prop in control["props"]
        .as_array()
        .unwrap()
        .iter()
        .chain(control["init_props"].as_array().unwrap().iter())
    {
        if let Some(value) = prop["resolved"]["color"]["value"].as_i64() {
            match s(&prop["kind"]) {
                "GUICtrlSetColor" => fg = value,
                "GUICtrlSetBkColor" => bg = value,
                _ => {}
            }
        }
    }
    let def_bk = match form {
        "Farm" => Some(("CREATEFARMGUI", 62927)),
        "Factory" => Some(("CREATEFACTORYGUI", 62838)),
        _ => None,
    };
    if bg == -3 {
        if let Some((fn_name, def_line)) = def_bk {
            if function == fn_name
                && line > def_line
                && matches!(
                    kind_name,
                    "Button" | "Input" | "Edit" | "Combo" | "ListView"
                )
            {
                bg = BACKGROUND as i64;
            }
        }
    }
    assert_eq!(spec.fg as i64, fg, "{id} fg");
    assert_eq!(spec.bg as i64, bg, "{id} bg");

    // --- initial state ---
    let (mut visible, mut enabled, mut checked) = (true, true, false);
    for prop in control["props"]
        .as_array()
        .unwrap()
        .iter()
        .chain(control["init_props"].as_array().unwrap().iter())
    {
        if s(&prop["kind"]) != "GUICtrlSetState" {
            continue;
        }
        let names = prop["resolved"]["state"]["names"]
            .as_array()
            .map(|names| {
                names
                    .iter()
                    .filter_map(|name| name.as_str())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if names.contains(&"$GUI_HIDE") {
            visible = false;
        } else if names.contains(&"$GUI_SHOW") {
            visible = true;
        }
        if names.contains(&"$GUI_DISABLE") {
            enabled = false;
        } else if names.contains(&"$GUI_ENABLE") {
            enabled = true;
        }
        if names.contains(&"$GUI_CHECKED") {
            checked = true;
        } else if names.contains(&"$GUI_UNCHECKED") {
            checked = false;
        }
    }
    assert_eq!(spec.visible, visible, "{id} visible");
    assert_eq!(spec.enabled, enabled, "{id} enabled");
    assert_eq!(spec.checked, checked, "{id} checked");

    // --- condition / active branch ---
    let expected_condition = expected_condition(control);
    assert_eq!(spec.condition, expected_condition, "{id} condition");
    match expected_condition {
        Condition::ManualGuidInput => {
            assert!(spec.active(true));
            assert!(!spec.active(false));
        }
        Condition::ManualGuidButton => {
            assert!(spec.active(false));
            assert!(!spec.active(true));
        }
        Condition::None | Condition::TabBkColor => {
            assert!(spec.active(false) && spec.active(true));
        }
    }

    // --- editor-init properties ---
    let init_kinds: Vec<&str> = control["init_props"]
        .as_array()
        .unwrap()
        .iter()
        .map(|prop| s(&prop["kind"]))
        .collect();
    let init_lines: Vec<i64> = control["init_props"]
        .as_array()
        .unwrap()
        .iter()
        .map(|prop| i(&prop["line"]))
        .collect();
    assert_eq!(spec.init_kinds.to_vec(), init_kinds, "{id} init kinds");
    assert_eq!(
        spec.init_lines
            .iter()
            .map(|line| *line as i64)
            .collect::<Vec<_>>(),
        init_lines,
        "{id} init lines"
    );

    // `$FACTORYEXGUI` rows are the ones in the extras table; every other row
    // belongs to the main window.
    assert_eq!(window == "$FACTORYEXGUI", is_extras, "{id} window grouping");
}

fn expected_menus(
    controls: &[Value],
) -> Vec<(
    String,
    String,
    i64,
    Vec<(String, String, String, bool, bool)>,
)> {
    let mut menus: Vec<(
        String,
        String,
        i64,
        Vec<(String, String, String, bool, bool)>,
    )> = Vec::new();
    let mut last_var = String::new();
    for control in controls {
        match s(&control["kind"]) {
            "ContextMenu" => {
                let parent = &control["parent"];
                let mut owner = s(&parent["var"]).to_owned();
                if owner.is_empty() {
                    owner = s(&parent["expr"]).to_owned();
                }
                if owner.is_empty() {
                    // GUICtrlCreateContextMenu() attaches to the last created control.
                    owner = last_var.clone();
                }
                menus.push((
                    s(&control["var"]).to_owned(),
                    owner,
                    i(&control["source_line"]),
                    Vec::new(),
                ));
            }
            "MenuItem" => {
                let expr = s(&control["text"]["expr"]);
                let final_text = s(&control["text"]["final"]);
                let english = if expr == "\"\"" {
                    String::new()
                } else {
                    eval_en(expr).unwrap_or_else(|| {
                        let key = s(&control["text"]["key"]);
                        if key.is_empty() {
                            final_text.to_owned()
                        } else {
                            key.to_owned()
                        }
                    })
                };
                let german = if expr == "\"\"" {
                    String::new()
                } else {
                    final_text.to_owned()
                };
                let mut disabled = false;
                for prop in control["props"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .chain(control["init_props"].as_array().unwrap().iter())
                {
                    if s(&prop["kind"]) != "GUICtrlSetState" {
                        continue;
                    }
                    let names = prop["resolved"]["state"]["names"]
                        .as_array()
                        .map(|names| {
                            names
                                .iter()
                                .filter_map(|name| name.as_str())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    if names.contains(&"$GUI_DISABLE") {
                        disabled = true;
                    } else if names.contains(&"$GUI_ENABLE") {
                        disabled = false;
                    }
                }
                let separator = expr == "\"\"";
                menus.last_mut().expect("menu item has a menu").3.push((
                    s(&control["var"]).to_owned(),
                    english,
                    german,
                    separator,
                    disabled && !separator,
                ));
            }
            _ => {
                let var = s(&control["var"]);
                if !var.is_empty() {
                    last_var = var.to_owned();
                }
            }
        }
    }
    menus
}

fn check_menus(actual: &[MenuSpec], controls: &[Value]) {
    let expected = expected_menus(controls);
    assert_eq!(actual.len(), expected.len(), "menu count");
    for (menu, (var, owner, line, items)) in actual.iter().zip(expected) {
        assert_eq!(menu.var, var, "menu var");
        assert_eq!(menu.owner, owner, "{var} owner");
        assert_eq!(menu.line as i64, line, "{var} line");
        assert_eq!(menu.items.len(), items.len(), "{var} item count");
        for (item, (item_var, english, german, separator, disabled)) in menu.items.iter().zip(items)
        {
            assert_eq!(item.var, item_var, "{var} item var");
            assert_eq!(item.text_en, english, "{var}/{item_var} English");
            assert_eq!(
                item.text_de,
                german_of(item.text_en, &german),
                "{var}/{item_var} German"
            );
            assert_eq!(item.separator, separator, "{var}/{item_var} separator");
            assert_eq!(item.disabled, disabled, "{var}/{item_var} disabled");
        }
    }
}

fn check_window(actual: &WindowSpec, record: &Value, main: bool, function: &str, line: i64) {
    assert_eq!(actual.title, s(&record["title"]["value"]), "window title");
    assert_eq!(
        actual.width as i64,
        i(&record["width"]["value"]),
        "window width"
    );
    assert_eq!(
        actual.height as i64,
        i(&record["height"]["value"]),
        "window height"
    );
    let style = i(&record["style"]["value"]);
    assert_eq!(actual.style, (style as i32) as u32, "window style");
    let exstyle = i(&record["exstyle"]["value"]);
    assert_eq!(actual.exstyle, (exstyle as i32) as u32, "window exstyle");
    assert_eq!(actual.function, function, "window function");
    assert_eq!(actual.source_line as i64, line, "window source line");
    assert_eq!(actual.background, BACKGROUND, "window background");
    if main {
        assert_eq!(actual.color_key, 0x00FF_00FF, "layered colour key 16711935");
        assert_ne!(actual.style & 0x8000_0000, 0, "WS_POPUP");
        assert_eq!(actual.exstyle, 0x0008_0000, "WS_EX_LAYERED");
    } else {
        // $FACTORYEXGUI: WS_EX_LAYERED without SetLayeredWindowAttributes in
        // the source -> runtime uses LWA_ALPHA=255 (color_key 0).
        assert_eq!(actual.color_key, 0, "extras uses alpha, not colour key");
        assert_eq!(actual.style, 0x8000_0000);
        assert_eq!(actual.exstyle, 0x0008_0000);
        assert_eq!(actual.title, "");
        assert_eq!((actual.width, actual.height), (362, 372));
    }
}

fn expected_kind_counts(controls: &[&Value]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for control in controls {
        *counts.entry(s(&control["kind"]).to_owned()).or_default() += 1;
    }
    counts
}

/// `GUICtrlCreateUpdown` for a checkbox: AutoIt makes no arrows there (62443, 62446, 62449), as seen
/// in the running original.
const NO_ARROWS: [&str; 3] = ["I0510", "I0512", "I0514"];

fn check_pending(
    form: &str,
    json_form: &Value,
    specs: &[ControlSpec],
    menus: &[MenuSpec],
    window: &WindowSpec,
    expected_total: usize,
) {
    let controls = json_form["controls"].as_array().unwrap();
    assert_eq!(controls.len(), expected_total, "{form} pinned total");
    let records = json_form["form_create"].as_array().unwrap();
    assert_eq!(records.len(), 1, "{form} single window");
    check_window(
        window,
        &records[0],
        true,
        s(&records[0]["function"]),
        i(&records[0]["line"]),
    );
    let child_controls: Vec<&Value> = controls
        .iter()
        .filter(|c| s(&c["kind"]) != "ContextMenu" && s(&c["kind"]) != "MenuItem")
        .filter(|c| !(form == "Item" && NO_ARROWS.contains(&s(&c["instance_id"]))))
        .collect();
    assert_eq!(specs.len(), child_controls.len(), "{form} control count");
    // Creation order and the complete kind vocabulary (including Dummy,
    // ComboBoxEx and multi-tab structures that the Farm/Factory forms do not use).
    for (spec, control) in specs.iter().zip(&child_controls) {
        assert_eq!(
            spec.instance,
            s(&control["instance_id"]),
            "{form} creation order"
        );
        assert_eq!(spec.kind, expected_kind(s(&control["kind"])), "{form} kind");
        assert_eq!(spec.function, s(&control["function"]), "{form} function");
        assert_eq!(spec.var, s(&control["var"]), "{form} var");
        if matches!(spec.kind, Kind::TabItem | Kind::Dummy) {
            assert!(!spec.kind.is_child_window());
        } else {
            assert!(spec.kind.is_child_window());
            let expected = [
                control["x"]["value"].as_i64().unwrap_or(0),
                control["y"]["value"].as_i64().unwrap_or(0),
                control["w"]["value"].as_i64().unwrap_or(0),
                control["h"]["value"].as_i64().unwrap_or(0),
            ];
            assert_eq!(
                [
                    spec.rect.x as i64,
                    spec.rect.y as i64,
                    spec.rect.w as i64,
                    spec.rect.h as i64
                ],
                expected,
                "{form}/{} rect",
                spec.instance
            );
        }
    }
    let kinds = expected_kind_counts(&child_controls);
    let spec_kinds: BTreeMap<String, usize> = {
        let mut map = BTreeMap::new();
        for spec in specs {
            *map.entry(spec.kind.inventory_kind().to_owned())
                .or_default() += 1;
        }
        map
    };
    assert_eq!(spec_kinds, kinds, "{form} kind counts");
    // The inventory lacks the shipyard menu (73587).
    let menus: Vec<MenuSpec> = menus
        .iter()
        .filter(|menu| menu.var != "$MYARDCONTEXT")
        .copied()
        .collect();
    check_menus(&menus, controls);
    // Representative dynamic captions recovered from the original German
    // translation table (reverse lookup) where the source passes a variable.
    let find = |var: &str| specs.iter().find(|spec| spec.var == var).unwrap();
    match form {
        "Item" => {
            assert_eq!(find("$TAB1").kind, Kind::Tab);
            assert_eq!(find("$TAB1").text_en, "");
            // 7 real pages, then the closing TabItem and a trailing duplicate.
            assert_eq!(
                specs
                    .iter()
                    .filter(|spec| spec.kind == Kind::TabItem)
                    .count(),
                9
            );
            let label = specs
                .iter()
                .find(|spec| {
                    spec.function == "CREATEITEMGUI"
                        && spec.kind == Kind::Label
                        && spec.text_en == "Productivity"
                })
                .expect("item Productivity label");
            assert_eq!(label.text_de, "Produktivität");
            assert_eq!(find("$BTOBJID").kind, Kind::Dummy);
        }
        "Vehicle" => {
            let label = specs
                .iter()
                .find(|spec| {
                    spec.var == "$CPROJECTILE"
                        || (spec.kind == Kind::Label && spec.text_en == "Attack range")
                })
                .expect("vehicle attack label");
            if label.kind == Kind::Label {
                assert_eq!(label.text_de, "Angriffsreichweite");
            }
            assert_eq!(find("$BTOBJID").kind, Kind::Dummy);
            assert!(
                specs.iter().any(|spec| spec.kind == Kind::ComboBoxEx),
                "ComboBoxEx $CPROJECTILE"
            );
            // Dynamic GT($ATTACKERPROPERTIESTAGS[$T]) labels recovered in English.
            let range = specs
                .iter()
                .find(|spec| spec.kind == Kind::Label && spec.text_de == "Angriffsreichweite")
                .expect("attack range label");
            assert_eq!(range.text_en, "AttackRange");
        }
        "Public" => {
            let illness = specs
                .iter()
                .find(|spec| spec.kind == Kind::Label && spec.text_de == "Krankheitsgefahr")
                .expect("dynamic illness label");
            assert_eq!(illness.text_en, "Illness");
        }
        _ => unreachable!(),
    }
}

#[test]
fn farm_inventory_matches_generated_specs() {
    let Some(data) = inventory() else { return };
    let form = &data["forms"]["Farm"];
    let controls = form["controls"].as_array().unwrap();
    assert_eq!(FARM_CONTROLS.len(), 271);
    assert_eq!(FARM_EXTRAS_CONTROLS.len(), 60);

    let main_controls: Vec<&Value> = controls
        .iter()
        .filter(|c| {
            s(&c["kind"]) != "ContextMenu"
                && s(&c["kind"]) != "MenuItem"
                && s(&c["window"]) == "$FARMGUI"
        })
        .collect();
    let extras_controls: Vec<&Value> = controls
        .iter()
        .filter(|c| {
            s(&c["kind"]) != "ContextMenu"
                && s(&c["kind"]) != "MenuItem"
                && s(&c["window"]) == "$FACTORYEXGUI"
        })
        .collect();
    assert_eq!(main_controls.len(), FARM_CONTROLS.len());
    assert_eq!(extras_controls.len(), FARM_EXTRAS_CONTROLS.len());
    for (spec, control) in FARM_CONTROLS.iter().zip(&main_controls) {
        check_control("Farm", spec, control, false);
    }
    for (spec, control) in FARM_EXTRAS_CONTROLS.iter().zip(&extras_controls) {
        check_control("Farm", spec, control, true);
    }
    check_menus(FARM_MENUS, controls);
    check_window(
        &FARM_WINDOW,
        &form["form_create"][0],
        true,
        "CREATEFARMGUI",
        62895,
    );
    check_window(
        &FARM_EXTRAS_WINDOW,
        &form["form_create"][1],
        false,
        "CREATEINCIDENTINFECTABLEGUI",
        62641,
    );

    // Tab structure: 5 TabItem rows = 4 real pages (Fire/Riot/Explosion/
    // Illness) + the closing empty TabItem; one Tab and one runtime-positioned
    // background label.
    assert_eq!(
        extras_controls
            .iter()
            .filter(|c| s(&c["kind"]) == "TabItem")
            .count(),
        5
    );
    assert_eq!(
        extras_controls
            .iter()
            .filter(|c| s(&c["kind"]) == "Tab")
            .count(),
        1
    );
    let real_pages: Vec<&str> = extras_controls
        .iter()
        .filter(|c| s(&c["kind"]) == "TabItem" && !s(&c["text"]["final"]).is_empty())
        .map(|c| s(&c["text"]["final"]))
        .collect();
    assert_eq!(
        real_pages,
        vec!["Feuer", "Aufstand", "Explosion", "Krankheit"]
    );
    let (english_tabs, german_tabs): (Vec<&str>, Vec<&str>) = FARM_EXTRAS_CONTROLS
        .iter()
        .filter(|spec| spec.kind == Kind::TabItem && !spec.text_en.is_empty())
        .map(|spec| (spec.text_en, spec.text_de))
        .unzip();
    assert_eq!(english_tabs, vec!["Fire", "Riot", "Explosion", "Illness"]);
    assert_eq!(
        german_tabs,
        vec!["Feuer", "Aufstandsgefahr", "Explosion", "Krankheitsgefahr"]
    );
    assert_eq!(
        FARM_EXTRAS_CONTROLS
            .iter()
            .filter(|spec| spec.condition == Condition::TabBkColor)
            .count(),
        1
    );
    // The 51 CREATEINCIDENTINFECTABLEGUI controls plus the 8 CREATEWINDOW
    // border pictures and the tab background label make up the 60 extras rows.
    assert_eq!(
        extras_controls
            .iter()
            .filter(|c| s(&c["window"]) == "$FACTORYEXGUI")
            .count(),
        60
    );
    // 3 context menus, 26 items (9 build-menu items, 2 history, 15 tools).
    assert_eq!(FARM_MENUS.len(), 3);
    assert_eq!(FARM_MENUS.iter().map(|m| m.items.len()).sum::<usize>(), 26);
    assert_eq!(FARM_MENUS[0].var, "$MBUILDMENUCONTEXT");
    assert_eq!(
        FARM_MENUS[0].owner, "$HLASTBUTTON",
        "implicit last-control owner"
    );
    assert_eq!(FARM_MENUS[1].owner, "$BTFINDERCUR");
    assert_eq!(FARM_MENUS[2].owner, "$DEFTOOLS");
    assert!(
        FARM_MENUS[0]
            .items
            .iter()
            .any(|item| item.var == "$M_BM_EDITMENU" && item.disabled)
    );
    assert!(
        FARM_MENUS[0]
            .items
            .iter()
            .any(|item| item.var == "$M_BM_DELCUSTOMMENU" && item.disabled)
    );
}

#[test]
fn factory_inventory_matches_generated_specs() {
    let Some(data) = inventory() else { return };
    let form = &data["forms"]["Factory"];
    let controls = form["controls"].as_array().unwrap();
    assert_eq!(FACTORY_CONTROLS.len(), 270);
    assert_eq!(FACTORY_EXTRAS_CONTROLS.len(), 60);

    let main_controls: Vec<&Value> = controls
        .iter()
        .filter(|c| {
            s(&c["kind"]) != "ContextMenu"
                && s(&c["kind"]) != "MenuItem"
                && s(&c["window"]) == "$FACTORYGUI"
        })
        .collect();
    let extras_controls: Vec<&Value> = controls
        .iter()
        .filter(|c| {
            s(&c["kind"]) != "ContextMenu"
                && s(&c["kind"]) != "MenuItem"
                && s(&c["window"]) == "$FACTORYEXGUI"
        })
        .collect();
    assert_eq!(main_controls.len(), FACTORY_CONTROLS.len());
    assert_eq!(extras_controls.len(), FACTORY_EXTRAS_CONTROLS.len());
    for (spec, control) in FACTORY_CONTROLS.iter().zip(&main_controls) {
        check_control("Factory", spec, control, false);
    }
    for (spec, control) in FACTORY_EXTRAS_CONTROLS.iter().zip(&extras_controls) {
        check_control("Factory", spec, control, true);
    }
    check_menus(FACTORY_MENUS, controls);
    check_window(
        &FACTORY_WINDOW,
        &form["form_create"][0],
        true,
        "CREATEFACTORYGUI",
        62792,
    );
    check_window(
        &FACTORY_EXTRAS_WINDOW,
        &form["form_create"][1],
        false,
        "CREATEINCIDENTINFECTABLEGUI",
        62641,
    );

    // Factory-only tier buttons: 14 tier inputs + $BTTIER0 and the off-screen
    // helper buttons/inputs kept at their source coordinates (fixed layout
    // controls, not dropped).
    for var in [
        "$BTTIER1_1",
        "$BTTIER1_2",
        "$BTTIER2_1_1",
        "$BTTIER3_2_2_2",
        "$BTTIER0",
    ] {
        assert!(
            FACTORY_CONTROLS.iter().any(|spec| spec.var == var),
            "missing {var}"
        );
    }
    for var in [
        "$BTOUTPUT",
        "$BTINPUT1",
        "$BTINPUT2",
        "$IINPUTGUID1",
        "$IINPUTGUID2",
        "$IOUTPUTGUID",
    ] {
        let spec = FACTORY_CONTROLS
            .iter()
            .find(|spec| spec.var == var)
            .unwrap();
        assert!(
            spec.rect.x < 0 || spec.rect.y < 0,
            "{var} stays at source off-screen geometry"
        );
    }
    assert_eq!(FACTORY_MENUS.len(), 3);
    assert_eq!(
        FACTORY_MENUS.iter().map(|m| m.items.len()).sum::<usize>(),
        26
    );
    assert_eq!(
        FACTORY_MENUS[0].owner, "$LBAPPTITLE",
        "implicit last-control owner"
    );
    // Shared Extras window is identical in size and control set.
    assert_eq!(FACTORY_EXTRAS_CONTROLS.len(), FARM_EXTRAS_CONTROLS.len());
    let farm_vars: Vec<&str> = FARM_EXTRAS_CONTROLS.iter().map(|spec| spec.var).collect();
    let factory_vars: Vec<&str> = FACTORY_EXTRAS_CONTROLS
        .iter()
        .map(|spec| spec.var)
        .collect();
    assert_eq!(
        farm_vars, factory_vars,
        "same controls/order in both Extras windows"
    );
    assert_eq!(
        FACTORY_EXTRAS_WINDOW, FARM_EXTRAS_WINDOW,
        "shared extras window geometry"
    );
}

#[test]
fn item_vehicle_public_generated_tables_are_complete() {
    let Some(data) = inventory() else { return };
    check_pending(
        "Item",
        &data["forms"]["Item"],
        ITEM_CONTROLS,
        ITEM_MENUS,
        &ITEM_WINDOW,
        571,
    );
    check_pending(
        "Vehicle",
        &data["forms"]["Vehicle"],
        VEHICLE_CONTROLS,
        VEHICLE_MENUS,
        &VEHICLE_WINDOW,
        271,
    );
    check_pending(
        "Public",
        &data["forms"]["Public"],
        PUBLIC_CONTROLS,
        PUBLIC_MENUS,
        &PUBLIC_WINDOW,
        319,
    );
}
