//! Source-parity tests: every generated native control spec is checked against
//! the authoritative AutoIt UI inventory (`_research/ui-forms/product_form.json`,
//! extracted from `_research/autoit/AssetEditor.decoded.au3`).
//!
//! These are not screenshot/golden tests: class mapping, AutoIt style rules,
//! rectangles, English/German text, images, tooltips, fonts, colours, initial
//! state, conditions, init props and creation order are all recomputed from the
//! inventory and compared with the control tables.

#![allow(clippy::collapsible_if, clippy::type_complexity)]

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use modtool_gui::tables::product::{PRODUCT_CONTROLS, PRODUCT_MENUS, PRODUCT_WINDOW};
use modtool_gui::ui::form::{
    Condition, Kind, Lang, is_drag_handle, listview_exstyle, native_exstyle, native_style,
    translate, translation_de,
};
use serde_json::Value;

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
        .join("../../_research/ui-forms/product_form.json");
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

fn opt_i(value: &Value) -> Option<i64> {
    value.as_i64()
}

/// Evaluate the English form of an AutoIt literal / `GUI_TRANSLATE` expression.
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

fn expected_english_text(control: &Value) -> String {
    let text = &control["text"];
    let expr = s(&text["expr"]);
    let key = s(&text["key"]);
    let final_text = s(&text["final"]);
    match control["instance_id"].as_str().unwrap_or("") {
        "I0166" => return "GUID".to_owned(),
        "I0170" => return "Name".to_owned(),
        "I0035" => return "Unhide at".to_owned(),
        "I0036" => return "Unlock at".to_owned(),
        "I0137" => return "Expedition Bonus".to_owned(),
        "I0138" => return "Morale".to_owned(),
        "I0195" => return "RequiredToBeBuilding".to_owned(),
        _ => {}
    }
    if let Some(english) = eval_en(expr) {
        return english;
    }
    if !key.is_empty() {
        return key.to_owned();
    }
    final_text.to_owned()
}

const POP_TOOLTIP_EN: &[(&str, &str)] = &[
    ("I0173", "Luxury"),
    ("I0181", "Residents"),
    ("I0185", "Happiness"),
    ("I0183", "Coins"),
    ("I0187", "Full effect from"),
    ("I0189", "No demand until"),
    ("I0191", "Heat"),
    ("I0193", "High-rise upgrade"),
    ("I0195", "RequiredToBeBuilding"),
];

const CAPTION_TOOLTIP_EN: &[(&str, &str)] = &[
    ("I0218", "Old World"),
    ("I0219", "New World"),
    ("I0220", "The Arctic"),
    ("I0221", "Enbesa"),
];

#[test]
fn product_inventory_counts_and_creation_order_match_source() {
    let Some(data) = inventory() else { return };
    let controls = data["controls"].as_array().unwrap();
    assert_eq!(controls.len(), 228);

    let by_kind: HashMap<String, usize> = controls
        .iter()
        .filter(|c| s(&c["kind"]) != "ContextMenu" && s(&c["kind"]) != "MenuItem")
        .fold(HashMap::new(), |mut map, c| {
            *map.entry(s(&c["kind"]).to_owned()).or_default() += 1;
            map
        });
    let spec_by_kind: HashMap<String, usize> =
        PRODUCT_CONTROLS
            .iter()
            .fold(HashMap::new(), |mut map, spec| {
                *map.entry(spec.kind.inventory_kind().to_owned())
                    .or_default() += 1;
                map
            });
    assert_eq!(by_kind, spec_by_kind, "kind counts");
    assert_eq!(by_kind.get("Button"), Some(&75));
    assert_eq!(by_kind.get("Checkbox"), Some(&12));
    assert_eq!(by_kind.get("Combo"), Some(&2));
    assert_eq!(by_kind.get("Edit"), Some(&1));
    assert_eq!(by_kind.get("Input"), Some(&35));
    assert_eq!(by_kind.get("Label"), Some(&31));
    assert_eq!(by_kind.get("ListView"), Some(&2));
    assert_eq!(by_kind.get("Pic"), Some(&46));
    assert_eq!(by_kind.get("Radio"), Some(&4));
    assert_eq!(by_kind.get("Updown"), Some(&1));
    assert_eq!(PRODUCT_CONTROLS.len(), 209);

    let by_function: HashMap<String, usize> = controls
        .iter()
        .filter(|c| s(&c["kind"]) != "ContextMenu" && s(&c["kind"]) != "MenuItem")
        .fold(HashMap::new(), |mut map, c| {
            *map.entry(s(&c["function"]).to_owned()).or_default() += 1;
            map
        });
    let spec_by_function: HashMap<String, usize> =
        PRODUCT_CONTROLS
            .iter()
            .fold(HashMap::new(), |mut map, spec| {
                *map.entry(spec.function.to_owned()).or_default() += 1;
                map
            });
    assert_eq!(by_function, spec_by_function, "function counts");

    // Independently reconstruct AutoIt creation order (calls at 57611-57629
    // plus the direct controls at 57634-57694).
    let non_menu: Vec<&Value> = controls
        .iter()
        .filter(|c| s(&c["kind"]) != "ContextMenu" && s(&c["kind"]) != "MenuItem")
        .collect();
    let function_rows = |function: &str| -> Vec<&Value> {
        non_menu
            .iter()
            .copied()
            .filter(|c| s(&c["function"]) == function)
            .collect()
    };
    let mut expected: Vec<&Value> = Vec::new();
    expected.extend(function_rows("CREATEBACKGROUND"));
    let direct = function_rows("CREATEPRODUCTGUI");
    expected.extend(
        direct
            .iter()
            .copied()
            .filter(|c| i(&c["source_line"]) < 57620),
    );
    expected.extend(function_rows("CREATETRIGGERGUI"));
    let warehouse = function_rows("FARMCREATEWAREHOUSE");
    let grid_buttons: BTreeMap<i64, &Value> = warehouse
        .iter()
        .filter_map(|c| {
            let var = s(&c["var"]);
            var.strip_prefix("$MENUARR[")
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|n| n.parse().ok())
                .map(|n| (n, *c))
        })
        .collect();
    let grid_markers: BTreeMap<i64, &Value> = warehouse
        .iter()
        .filter_map(|c| {
            let var = s(&c["var"]);
            var.strip_prefix("$MENUMARKERARR[")
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|n| n.parse().ok())
                .map(|n| (n, *c))
        })
        .collect();
    expected.extend(warehouse.iter().copied().filter(|c| {
        !s(&c["var"]).starts_with("$MENUARR[") && !s(&c["var"]).starts_with("$MENUMARKERARR[")
    }));
    for index in 0..20 {
        expected.push(grid_buttons[&index]);
        expected.push(grid_markers[&index]);
    }
    expected.extend(function_rows("CREATEDEFBUTTONS"));
    expected.extend(function_rows("CREATEEXPEDITIONGUI"));
    expected.extend(function_rows("CREATESTANDARDOBJECTGUI"));
    let mut pop = function_rows("PRODPOPCREATE");
    pop.sort_by_key(|c| i(&c["source_line"]));
    expected.extend(pop);
    expected.extend(
        direct
            .iter()
            .copied()
            .filter(|c| i(&c["source_line"]) >= 57620),
    );
    assert_eq!(expected.len(), PRODUCT_CONTROLS.len());

    for (index, (control, spec)) in expected.iter().zip(PRODUCT_CONTROLS.iter()).enumerate() {
        assert_eq!(
            s(&control["instance_id"]),
            spec.instance,
            "creation-order entry #{index}"
        );
        assert_eq!(spec.line as i64, i(&control["source_line"]));
        assert_eq!(spec.function, s(&control["function"]));
    }

    // Source-order lines are non-decreasing inside every helper function.
    for function in [
        "CREATEBACKGROUND",
        "CREATEDEFBUTTONS",
        "CREATEEXPEDITIONGUI",
        "CREATESTANDARDOBJECTGUI",
        "CREATETRIGGERGUI",
        "PRODPOPCREATE",
    ] {
        let lines: Vec<i64> = PRODUCT_CONTROLS
            .iter()
            .filter(|spec| spec.function == function)
            .map(|spec| spec.line as i64)
            .collect();
        assert!(
            lines.windows(2).all(|pair| pair[0] <= pair[1]),
            "{function} order"
        );
    }
}

#[test]
fn every_product_control_spec_matches_the_autoit_inventory() {
    let Some(data) = inventory() else { return };
    let controls = data["controls"].as_array().unwrap();
    let spec_by_instance: HashMap<&str, &modtool_gui::ui::form::ControlSpec> = PRODUCT_CONTROLS
        .iter()
        .map(|spec| (spec.instance, spec))
        .collect();
    assert_eq!(spec_by_instance.len(), 209, "unique instance ids");

    let mut checked = 0usize;
    for control in controls {
        let kind_name = s(&control["kind"]);
        if kind_name == "ContextMenu" || kind_name == "MenuItem" {
            continue;
        }
        let id = s(&control["instance_id"]);
        let spec = spec_by_instance
            .get(id)
            .unwrap_or_else(|| panic!("{id} missing from PRODUCT_CONTROLS"));
        checked += 1;

        // --- kind, class, source location ---
        assert_eq!(spec.kind.inventory_kind(), kind_name, "{id} kind");
        let expected_class = match kind_name {
            "Label" | "Pic" => "STATIC",
            "Button" | "Checkbox" | "Radio" => "BUTTON",
            "Input" | "Edit" => "EDIT",
            "Combo" => "COMBOBOX",
            "ListView" => "SysListView32",
            "Updown" => "msctls_updown32",
            other => panic!("unexpected kind {other}"),
        };
        assert_eq!(spec.kind.class_name(), expected_class, "{id} class");
        assert_eq!(spec.line as i64, i(&control["source_line"]), "{id} line");
        assert_eq!(spec.function, s(&control["function"]), "{id} function");

        // --- geometry ---
        assert_eq!(spec.rect.x as i64, i(&control["x"]["value"]), "{id} x");
        assert_eq!(spec.rect.y as i64, i(&control["y"]["value"]), "{id} y");
        assert_eq!(spec.rect.w as i64, i(&control["w"]["value"]), "{id} w");
        assert_eq!(spec.rect.h as i64, i(&control["h"]["value"]), "{id} h");

        // --- text (English source string + original German translation) ---
        if kind_name != "Pic" {
            let expected_en = expected_english_text(control);
            let expected_de = s(&control["text"]["final"]);
            assert_eq!(spec.text_en, expected_en, "{id} English text");
            assert_eq!(
                spec.text_de,
                german_of(spec.text_key, expected_de),
                "{id} German text"
            );
            if kind_name != "Updown" {
                assert_eq!(
                    spec.text_key,
                    s(&control["text"]["key"]),
                    "{id} translation key"
                );
            }
        }

        // --- style / exstyle supplied by the source ---
        let style = &control["style"];
        let expected_style = match opt_i(&style["value"]) {
            Some(value) if s(&style["status"]) == "resolved" => value,
            _ => -1,
        };
        assert_eq!(
            spec.style_value as i64, expected_style,
            "{id} explicit style"
        );
        assert_eq!(spec.style_expr, s(&style["expr"]), "{id} style expr");
        let exstyle = &control["exstyle"];
        let expected_exstyle = match opt_i(&exstyle["value"]) {
            Some(value) if s(&exstyle["status"]) == "resolved" => value,
            _ => -1,
        };
        assert_eq!(
            spec.exstyle_value as i64, expected_exstyle,
            "{id} explicit exstyle"
        );
        assert_eq!(spec.exstyle_expr, s(&exstyle["expr"]), "{id} exstyle expr");

        // AutoIt's forced styles and visibility are present in native_style.
        let native = native_style(spec);
        assert_eq!(native & 0x4000_0000, 0x4000_0000, "{id} WS_CHILD");
        assert_eq!(
            native & 0x1000_0000 != 0,
            spec.visible,
            "{id} WS_VISIBLE matches initial state"
        );
        assert_eq!(
            native & 0x0800_0000 != 0,
            !spec.enabled,
            "{id} WS_DISABLED matches initial state"
        );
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
                assert_eq!(native_exstyle(spec), 0x200, "{id} WS_EX_CLIENTEDGE default");
            }
            Kind::Edit => {
                assert_eq!(
                    native & 0x10004,
                    0x10004,
                    "{id} ES_MULTILINE|WS_TABSTOP forced"
                );
                assert_eq!(native_exstyle(spec), 0x200, "{id} WS_EX_CLIENTEDGE default");
            }
            Kind::Combo => {
                assert_eq!(native & 0x10000, 0x10000, "{id} WS_TABSTOP forced");
                assert_eq!(native_exstyle(spec), 0x200, "{id} WS_EX_CLIENTEDGE default");
            }
            Kind::ListView => {
                assert_eq!(native & 0x1, 0x1, "{id} LVS_REPORT forced");
                assert_eq!(
                    listview_exstyle(spec),
                    0x20,
                    "{id} LVS_EX_FULLROWSELECT default"
                );
            }
            Kind::Pic => {
                // Forced SS_BITMAP; SS_NOTIFY is the default
                // (kept when style = -1, replaced by an explicit style like $BS_BITMAP).
                assert_eq!(native & 0x20E, 0xE, "{id} SS_BITMAP forced, not centred");
                if spec.style_value < 0 {
                    assert_eq!(native & 0x100, 0x100, "{id} SS_NOTIFY default");
                }
            }
            Kind::Updown => assert!(
                native & 0x2 != 0 && native & 0xC != 0,
                "{id} UDS_ALIGNLEFT|UDS_SETBUDDYINT"
            ),
            // Not present in the Product form; covered by the Farm/Factory and
            // pending-form parity tests.
            Kind::Tab | Kind::TabItem | Kind::Dummy | Kind::ComboBoxEx | Kind::Group => {
                panic!("unexpected non-Product kind in Product form: {id}")
            }
        }
        if matches!(spec.kind, Kind::Label | Kind::Button | Kind::Pic) {
            let default_ex = if spec.kind == Kind::Button { 0x100 } else { 0 };
            let expected_ex = if spec.exstyle_value < 0 {
                default_ex
            } else {
                spec.exstyle_value as u32
            };
            assert_eq!(native_exstyle(spec), expected_ex, "{id} exstyle");
        }
        assert_eq!(
            is_drag_handle(spec),
            kind_name == "Pic" && (spec.exstyle_value as u32 & 0x10_0000) != 0,
            "{id} drag handle"
        );

        // --- parent (only the UpDown declares a logical parent) ---
        let parent_var = s(&control["parent"]["var"]);
        assert_eq!(spec.parent, parent_var, "{id} parent");
        if kind_name == "Updown" {
            assert_eq!(spec.parent, "$IEXPBASEMORALE");
        }

        // --- image (initial image = last GUICtrlSetImage; candidates = final_images) ---
        let final_images: Vec<String> = control["final_images"]
            .as_array()
            .map(|images| {
                images
                    .iter()
                    .filter_map(|image| image["file"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let dynamic = control["final_images"]
            .as_array()
            .map(|images| {
                images
                    .iter()
                    .any(|image| image["dynamic"] == Value::Bool(true))
            })
            .unwrap_or(false);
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
        let expected_initial = if s(&control["var"]) == "$BTSWITCHLANG" {
            String::new()
        } else {
            last_image
                .or_else(|| final_images.first().cloned())
                .unwrap_or_default()
        };
        assert_eq!(spec.image, expected_initial, "{id} initial image");
        let mut spec_images: Vec<String> = spec.images.iter().map(|s| (*s).to_owned()).collect();
        let mut inventory_images = final_images.clone();
        spec_images.sort();
        inventory_images.sort();
        assert_eq!(spec_images, inventory_images, "{id} final image candidates");
        assert_eq!(spec.dynamic_image, dynamic, "{id} dynamic image flag");
        if s(&control["var"]) == "$BTSWITCHLANG" {
            assert_eq!(spec.image_for(Lang::English), "bt_glang_eng.bmp");
            assert_eq!(spec.image_for(Lang::German), "bt_glang_ger.bmp");
        }

        // --- tooltip (last GUICtrlSetTip + German translation) ---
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
            if let Some((_, value)) = POP_TOOLTIP_EN.iter().find(|(key, _)| *key == id) {
                en = (*value).to_owned();
            }
            if let Some((_, value)) = CAPTION_TOOLTIP_EN.iter().find(|(key, _)| *key == id) {
                en = (*value).to_owned();
            }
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
            assert_eq!(spec.tooltip_en, "", "{id} no tooltip");
            assert_eq!(spec.tooltip_de, "", "{id} no tooltip");
        }

        // --- fonts ---
        let (mut pt, mut weight, mut face) = (10.0f32, 400u16, "Bookman Old Style");
        if s(&control["function"]) == "CREATEBACKGROUND" {
            pt = 8.5;
            weight = 400;
            face = "MS Shell Dlg";
        }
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
                if let Some(weight_value) = resolved["weight"].as_u64() {
                    weight = weight_value as u16;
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
        if bg == -3
            && s(&control["function"]) == "CREATEPRODUCTGUI"
            && i(&control["source_line"]) > 57631
            && matches!(
                kind_name,
                "Button" | "Input" | "Edit" | "Combo" | "ListView"
            )
        {
            bg = 14_340_007;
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
        if id == "I0173" {
            // The loop that disables the labels starts with the second (63090).
            enabled = true;
        }
        assert_eq!(spec.visible, visible, "{id} visible");
        assert_eq!(spec.enabled, enabled, "{id} enabled");
        assert_eq!(spec.checked, checked, "{id} checked");

        // --- conditional $IGUID branch ---
        let expected_condition = match id {
            "I0168" => Condition::ManualGuidInput,
            "I0169" => Condition::ManualGuidButton,
            _ => Condition::None,
        };
        assert_eq!(spec.condition, expected_condition, "{id} condition");
        assert_eq!(
            spec.active(false),
            id != "I0168",
            "{id} active with $G_MANUAL_GUID = 0"
        );
        assert_eq!(
            spec.active(true),
            id != "I0169",
            "{id} active with $G_MANUAL_GUID = 1"
        );

        // --- editor-init properties (PRODUCT_EDITOR 71473-71499) ---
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
        assert_eq!(spec.init_kinds.to_vec(), init_kinds, "{id} init prop kinds");
        assert_eq!(
            spec.init_lines
                .iter()
                .map(|line| *line as i64)
                .collect::<Vec<_>>(),
            init_lines,
            "{id} init prop lines"
        );
    }
    assert_eq!(checked, 209);

    // Only 11 controls receive editor-init properties: the two combos and the
    // nine warehouse category buttons (71473-71499).
    let with_init: Vec<&str> = PRODUCT_CONTROLS
        .iter()
        .filter(|spec| !spec.init_kinds.is_empty())
        .map(|spec| spec.instance)
        .collect();
    assert_eq!(with_init.len(), 11);
    assert!(with_init.contains(&"I0203"));
    assert!(with_init.contains(&"I0207"));
    assert!(with_init.contains(&"I0042"));
    assert!(with_init.contains(&"I0050"));
}

#[test]
fn product_window_spec_matches_guicreate_and_original_constants() {
    let Some(data) = inventory() else { return };
    let form = &data["form"];
    assert_eq!(PRODUCT_WINDOW.title, s(&form["title"]["value"]));
    assert_eq!(PRODUCT_WINDOW.width as i64, i(&form["width"]["value"]));
    assert_eq!(PRODUCT_WINDOW.height as i64, i(&form["height"]["value"]));
    // AutoIt stores $WS_POPUP as a signed 32-bit integer (-2147483648).
    assert_eq!(
        PRODUCT_WINDOW.style as i32 as i64,
        i(&form["style"]["value"])
    );
    assert_eq!(PRODUCT_WINDOW.exstyle as i64, i(&form["exstyle"]["value"]));
    assert_eq!(PRODUCT_WINDOW.style, 0x8000_0000, "WS_POPUP");
    assert_eq!(PRODUCT_WINDOW.exstyle, 0x0008_0000, "WS_EX_LAYERED");
    assert_eq!(PRODUCT_WINDOW.function, "CREATEPRODUCTGUI");
    assert_eq!(PRODUCT_WINDOW.source_line, 57608);
    // _WinAPI_SetLayeredWindowAttributes($PRODUCTGUI, 16711935) at 57697.
    assert_eq!(PRODUCT_WINDOW.color_key, 0x00FF_00FF);
    assert_eq!(PRODUCT_WINDOW.color_key, 16_711_935);
    // GUISetBkColor(14340007) at 57631.
    assert_eq!(PRODUCT_WINDOW.background, 14_340_007);
}

#[test]
fn context_menus_and_items_match_createdefbuttons() {
    let Some(data) = inventory() else { return };
    let controls = data["controls"].as_array().unwrap();
    let mut expected_menus: Vec<(String, String, Vec<(String, String, String, bool)>)> = Vec::new();
    for control in controls {
        match s(&control["kind"]) {
            "ContextMenu" => {
                let owner = {
                    let parent = &control["parent"];
                    if !s(&parent["var"]).is_empty() {
                        s(&parent["var"]).to_owned()
                    } else {
                        s(&parent["expr"]).to_owned()
                    }
                };
                expected_menus.push((s(&control["var"]).to_owned(), owner, Vec::new()));
            }
            "MenuItem" => {
                let current = expected_menus.last_mut().expect("menu item has a menu");
                let expr = s(&control["text"]["expr"]);
                let final_text = s(&control["text"]["final"]);
                let english = eval_en(expr).unwrap_or_else(|| {
                    if expr == "\"\"" {
                        String::new()
                    } else {
                        final_text.to_owned()
                    }
                });
                let german = if expr == "\"\"" {
                    String::new()
                } else {
                    final_text.to_owned()
                };
                current.2.push((
                    s(&control["var"]).to_owned(),
                    english,
                    german,
                    expr == "\"\"",
                ));
            }
            _ => {}
        }
    }
    assert_eq!(PRODUCT_MENUS.len(), 2);
    assert_eq!(expected_menus.len(), PRODUCT_MENUS.len());
    for (index, ((menu_var, owner, items), spec)) in
        expected_menus.iter().zip(PRODUCT_MENUS.iter()).enumerate()
    {
        assert_eq!(spec.var, menu_var, "menu #{index} var");
        assert_eq!(spec.owner, owner, "menu #{index} owner");
        assert_eq!(spec.items.len(), items.len(), "menu #{index} item count");
        for (position, ((var, en, de, separator), item)) in
            items.iter().zip(spec.items.iter()).enumerate()
        {
            assert_eq!(item.var, var, "menu #{index} item #{position} var");
            assert_eq!(item.text_en, en, "menu #{index} item #{position} English");
            assert_eq!(
                item.text_de,
                german_of(item.text_en, de),
                "menu #{index} item #{position} German"
            );
            assert_eq!(
                item.separator, *separator,
                "menu #{index} item #{position} separator"
            );
        }
    }
    assert_eq!(PRODUCT_MENUS[0].owner, "$BTFINDERCUR");
    assert_eq!(PRODUCT_MENUS[0].items.len(), 2);
    assert_eq!(PRODUCT_MENUS[1].owner, "$DEFTOOLS");
    assert_eq!(PRODUCT_MENUS[1].items.len(), 15);
    let separators = PRODUCT_MENUS
        .iter()
        .flat_map(|menu| menu.items.iter())
        .filter(|item| item.separator)
        .count();
    assert_eq!(separators, 4);
}

#[test]
fn english_default_and_original_german_switch() {
    // Original translations resolved through the generated trans_ger table.
    assert_eq!(translate(Lang::English, "Old World"), "Old World");
    assert_eq!(translate(Lang::German, "Old World"), "Alte Welt");
    assert_eq!(translate(Lang::English, "Product Editor"), "Product Editor");
    assert_eq!(translate(Lang::German, "Product Editor"), "Produkte");
    assert_eq!(
        translate(Lang::English, "Quit this program"),
        "Quit this program"
    );
    assert_eq!(
        translate(Lang::German, "Quit this program"),
        "Programm beenden"
    );
    assert_eq!(translation_de("New World"), Some("Neue Welt"));
    assert_eq!(translation_de("nonexistent key"), None);
    // English is the AutoIt source string on every translated control; German
    // comes from trans_ger.xml (the inventory's `final` value).
    let label = PRODUCT_CONTROLS
        .iter()
        .find(|spec| spec.instance == "I0016")
        .unwrap();
    assert_eq!(label.text(Lang::English), "Product Editor");
    assert_eq!(label.text(Lang::German), "Produkte");
    let region = PRODUCT_CONTROLS
        .iter()
        .find(|spec| spec.instance == "I0213")
        .unwrap();
    assert_eq!(region.text(Lang::English), "Old World");
    assert_eq!(region.text(Lang::German), "Alte Welt");
    // Tooltips with concatenated source text.
    let product_button = PRODUCT_CONTROLS
        .iter()
        .find(|spec| spec.instance == "I0099")
        .unwrap();
    assert_eq!(
        product_button.tooltip(Lang::English),
        "Edit or create goods (F1)"
    );
    assert_eq!(
        product_button.tooltip(Lang::German),
        "Waren bearbeiten oder neu erstellen (F1)"
    );
    let import_button = PRODUCT_CONTROLS
        .iter()
        .find(|spec| spec.instance == "I0115")
        .unwrap();
    assert_eq!(
        import_button.tooltip(Lang::English),
        "Import an object. (F9), Ctrl-O"
    );
}

#[test]
fn native_style_rules_match_autoit_documentation() {
    let spec = |instance: &str| {
        PRODUCT_CONTROLS
            .iter()
            .find(|spec| spec.instance == instance)
            .unwrap()
    };
    // Label $LBTOP: no explicit style -> forced SS_NOTIFY + WS_CHILD|WS_VISIBLE.
    assert_eq!(native_style(spec("I0016")), 0x100 | 0x5000_0000);
    // Label (Category): SS_RIGHT|SS_CENTERIMAGE (514) + forced SS_NOTIFY.
    assert_eq!(native_style(spec("I0202")), 514 | 0x100 | 0x5000_0000);
    // Input with no style: ES_AUTOHSCROLL|WS_TABSTOP|WS_CHILD|WS_VISIBLE.
    assert_eq!(native_style(spec("I0205")), 0x80 | 0x10000 | 0x5000_0000);
    assert_eq!(native_exstyle(spec("I0205")), 0x200);
    // Edit $IDESC: ES_AUTOVSCROLL (64) | forced ES_MULTILINE|WS_TABSTOP.
    assert_eq!(native_style(spec("I0164")), 64 | 4 | 0x10000 | 0x5000_0000);
    // Hidden checkbox $CLOGSTREET: BS_AUTOCHECKBOX|WS_TABSTOP, no WS_VISIBLE.
    let street = native_style(spec("I0226"));
    assert_eq!(street & 0x3, 0x3);
    assert_eq!(street & 0x1000_0000, 0);
    // Pic $top_clear: SS_NOTIFY|SS_BITMAP|SS_CENTERIMAGE + state bits.
    assert_eq!(native_style(spec("I0006")), 0x10E | 0x5000_0000);
    assert!(is_drag_handle(spec("I0006")));
    assert!(is_drag_handle(spec("I0004")), "back_sw drag handle");
    assert!(
        !is_drag_handle(spec("I0010")),
        "button is not a drag handle"
    );
    // Updown: UDS_ALIGNLEFT|UDS_SETBUDDYINT and, not in the original, UDS_NOTHOUSANDS.
    assert_eq!(native_style(spec("I0140")), 0x8A | 0x5000_0000);
    // ListView $LPRODUCTLISTS: LVS_REPORT|LVS_SHOWSELALWAYS|LVS_SORTASCENDING. WS_TABSTOP is
    // not in the documentation, but the running original has it.
    assert_eq!(
        native_style(spec("I0051")),
        25 | 0x1 | 0x10000 | 0x5000_0000
    );
    assert_eq!(listview_exstyle(spec("I0051")), 0x20);
    // Clone button: BS_PUSHBUTTON with WS_TABSTOP.
    assert_eq!(native_style(spec("I0165")), 0x5001_0000);
    // 12 blank-line? — no: $IGUID button branch uses $SS_CENTER (1) as style.
    assert_eq!(native_style(spec("I0169")), 1 | 0x10000 | 0x5000_0000);
}

#[test]
fn gui_translate_extended_dictionary_crlf_and_angle_wrapper() {
    use modtool_gui::ui::form::{COL_BACKCOLOR, COL_YELLOW, G_LVFONT, translate, translation_de};
    assert_eq!(COL_BACKCOLOR, 0x00DA_CFA7);
    assert_eq!(COL_YELLOW, 0x00F1_BF0C);
    assert_eq!(G_LVFONT, "Bookman Old Style");
    // Form-spec/tooltip example keys (inventory literals) translate.
    assert_eq!(
        translate(Lang::German, "The native region of this object"),
        "In welcher Region soll das Objekt benutzt werden"
    );
    assert_eq!(
        translate(Lang::German, "Elektricity mandatory"),
        "Braucht Elektrizität"
    );
    assert_eq!(
        translate(Lang::German, "Maintenance costs"),
        "Unterhaltskosten"
    );
    assert_eq!(
        translate(Lang::German, "Choose a menu for preview"),
        "Wähle ein Menü, in welches das Objekt integriert werden soll."
    );
    // Full trans_ger.xml dictionary: keys outside the literal-key subset now
    // translate for runtime lookups.
    assert_eq!(
        translate(Lang::German, "Enter Farm Field name"),
        "Namen des Feldes eingeben"
    );
    assert_eq!(translate(Lang::German, "no_fertility"), "Keine benötigt");
    // GUI_TRANSLATE literal "\n" -> @CRLF (51882).
    let value = translate(Lang::German, "Value is calculated.");
    assert!(value.contains("\r\n"), "{value:?}");
    assert!(!value.contains("\\n"), "{value:?}");
    // GUI_TRANSLATE "<<...>>" fallback (51883–51885).
    assert_eq!(translate(Lang::German, "<<UnknownPerk>>"), "UnknownPerk");
    // Inventory-derived duplicate-key values stay consistent with form tables.
    assert_eq!(translate(Lang::German, "Costs"), "Kosten");
    assert_eq!(translate(Lang::German, "Save"), "Speichern");
    assert_eq!(translate(Lang::German, "Choose"), "Auswahl");
    assert_eq!(translate(Lang::German, "All"), "Alle");
    assert_eq!(
        translation_de("Elektricity mandatory"),
        Some("Braucht Elektrizität")
    );
    assert_eq!(
        translation_de("Maintenance costs"),
        Some("Unterhaltskosten")
    );
    assert_eq!(
        translation_de("Choose a menu for preview"),
        Some("Wähle ein Menü, in welches das Objekt integriert werden soll.")
    );
}
