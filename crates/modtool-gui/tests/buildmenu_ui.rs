//! Real Win32 end-to-end tests of the build-menu / production-chain tool UIs
//! (`buildmenu_ui.rs`): F63 `CREATEBUILDMENUGUI`, F58 `CREATENEWMENU`,
//! F59 `CREATENEWPRODCHAIN`.
//!
//! The first block creates the generated `form("F58")` / `form("F59")` /
//! `form("F63")` specs as real Win32 forms and checks descendant counts,
//! window classes, titles, texts, rects, creation visibility and enabled
//! states. The remaining tests drive the non-blocking dialog cores with
//! synthetic `UiEvent`s and temp working roots (never the shipped
//! `ModTool_5.5` tree): pager/region/label logic, tile editing, prompts,
//! yes/no confirmations, validation and backend round-trips.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::{
    AssetFiles, BuildMenuLayout, ChainMode, CustomAssetKind, InsertMode, NewMenuWrite,
    NewProdChainWrite, insert_new_menu, insert_new_prodchain,
};
use modtool_gui::app::LaunchOptions;
use modtool_gui::buildmenu_ui::{
    BUILD_MENU_PICKER_HEIGHT, BUILD_MENU_PICKER_WIDTH, BuildMenuContext, BuildMenuPagerDialog,
    BuildMenuPagerOptions, BuildMenuPickerPlan, ICON_DIALOG_FILTER, ICON_DIALOG_TITLE,
    MENU_ADD_PICKER_FILTER, MENU_TILE_PICKER_FILTER, NewMenuDialog, NewMenuOptions, NewMenuOutcome,
    NewProdChainDialog, NewProdChainOptions, NewProdChainOutcome, PAGER_MENU_PICKER_FILTER,
    PAGER_OBJECT_PICKER_FILTER, PRODCHAIN_TIER_PICKER_FILTER, RegionKind, UNHOOK_CHOICE_HEIGHT,
    UNHOOK_CHOICE_NUMSEL, UNHOOK_CHOICE_TITLE0, UNHOOK_CHOICE_WIDTH, create_build_menu_gui,
    create_new_menu, create_new_prod_chain, icon_dialog_initial_dir, picker_entries,
    picker_has_entries, plan_menu_add_picker, plan_menu_tile_picker, plan_pager_menu_picker,
    plan_pager_object_picker, plan_prodchain_tier_picker,
};
use modtool_gui::form::{Kind, Lang, WindowSpec, translate};
use modtool_gui::form_data_extra;
use modtool_gui::loader::{LoadedCatalog, load_assets_file};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::picker_support;
use modtool_gui::product::GuidAllocator;
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;
use modtool_gui::trigger_output::ADDITIONAL_PARTICIPANTS;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetObjectW, HGDIOBJ, LOGFONTW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETIMAGE, EnumThreadWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextW, IsWindowVisible, PostMessageW, SendMessageW, WM_CLOSE,
};

/// `$COL_MODCOLOR` (38380) — `COLORCTRL` background for mod-range GUIDs.
const COLOR_MODCOLOR: u32 = 13_693_136;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn temp_ctx(res: &Resources, lang: Lang) -> (tempfile::TempDir, BuildMenuContext, PathBuf) {
    let temp = tempfile::tempdir().expect("tempdir");
    let app_dir = temp.path().join("app");
    let mods_root = temp.path().join("mods");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(fixtures.join("_tAll")).expect("fixture dir");
    fs::create_dir_all(app_dir.join("EditorFiles")).expect("app EditorFiles");
    let menu_db = fixtures.join("menu_db.xml");
    fs::write(&menu_db, "<ModOps></ModOps>\n").expect("empty menu db");
    let mut ctx = BuildMenuContext::from_resources(res, lang);
    ctx.layout = BuildMenuLayout::new(&app_dir, &mods_root);
    ctx.modgraphics_dir = app_dir.join("modgraphics");
    ctx.assets = AssetFiles::new([
        app_dir.join("EditorFiles").join("_tAll"),
        fixtures.join("_tAll"),
        fixtures.clone(),
    ])
    .with_prefer_mods(true);
    ctx.menu_db = menu_db;
    ctx.used_guids.clear();
    (temp, ctx, app_dir)
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

/// `(x, y, w, h)` of `child` relative to the client origin of `dialog`.
fn client_rect(dialog: HWND, child: HWND) -> (i32, i32, i32, i32) {
    let (dx, dy, _, _) = window_rect(dialog);
    let (x, y, w, h) = window_rect(child);
    (x - dx, y - dy, w, h)
}

fn class_counts(form: &NativeForm) -> (BTreeMap<String, usize>, usize) {
    let children = inspect::children(form.hwnd);
    let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
    for child in &children {
        *by_class.entry(child.class.clone()).or_default() += 1;
    }
    (by_class, children.len())
}

fn spec_class_expectations(spec: &form_data_extra::ExtraFormSpec) -> (usize, usize, usize, usize) {
    let mut statics = 0;
    let mut buttons = 0;
    let mut listviews = 0;
    for control in spec.controls {
        match control.kind {
            Kind::Pic | Kind::Label => statics += 1,
            Kind::Button => buttons += 1,
            Kind::ListView => listviews += 1,
            other => panic!("unexpected control kind {other:?} in {}", spec.id),
        }
    }
    (statics, buttons, listviews, spec.controls.len())
}

fn assert_spec_form_matches(spec_id: &str, lang: Lang, form: &NativeForm) {
    let spec = form_data_extra::form(spec_id).expect("form spec");
    let (statics, buttons, listviews, total_specs) = spec_class_expectations(spec);
    let (by_class, total) = class_counts(form);
    assert_eq!(total_specs, spec.controls.len());
    assert_eq!(
        by_class.get("Static").copied().unwrap_or(0),
        statics,
        "{spec_id} statics: {by_class:?}"
    );
    assert_eq!(
        by_class.get("Button").copied().unwrap_or(0),
        buttons,
        "{spec_id} buttons: {by_class:?}"
    );
    assert_eq!(
        by_class.get("SysListView32").copied().unwrap_or(0),
        listviews
    );
    assert_eq!(by_class.get("SysHeader32").copied().unwrap_or(0), listviews);
    // Every spec control creates one child window; each ListView adds a
    // SysHeader32 child.
    assert_eq!(
        total,
        total_specs + listviews,
        "{spec_id} descendants: {by_class:?}"
    );
    assert_eq!(form.lang, lang);
}

fn click_event(form: &NativeForm, var: &str) -> UiEvent {
    UiEvent::Command {
        window: form.hwnd as isize,
        id: form
            .control_id_for_var(var)
            .unwrap_or_else(|| panic!("no control {var}")),
        code: 0,
    }
}

fn notify_event(form: &NativeForm, var: &str, code: i32) -> UiEvent {
    UiEvent::Notify {
        window: form.hwnd as isize,
        id: form
            .control_id_for_var(var)
            .unwrap_or_else(|| panic!("no control {var}")),
        code: code as u32,
    }
}

fn key_event(vk: u32) -> UiEvent {
    UiEvent::Key {
        vk,
        ctrl: false,
        window: 0,
    }
}

/// Add `row` to a ListView's selection without clearing the existing rows
/// (`LVM_SETITEMSTATE` with `LVIS_SELECTED`), so multi-row actions like
/// `$BTMENUUNHOOK` over several custom assets can be exercised.
fn add_listview_selection(form: &NativeForm, var: &str, row: usize) {
    use windows_sys::Win32::UI::Controls::{LVITEMW, LVM_SETITEMSTATE};
    let hwnd = form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("missing control {var}"));
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.stateMask = 0x0002; // LVIS_SELECTED
    item.state = 0x0002;
    unsafe {
        SendMessageW(
            hwnd,
            LVM_SETITEMSTATE,
            row,
            &item as *const LVITEMW as isize,
        );
    }
}

/// Window/control ids of an open `QUICKCHOICE` dialog, snapshotted so the
/// owning dialog can be mutably borrowed to dispatch the synthetic events.
struct ChoiceHandles {
    hwnd: isize,
    list_id: u32,
    ok_id: u32,
    cancel_id: u32,
}

fn choice_handles(choice: &modtool_gui::choice::QuickChoice) -> ChoiceHandles {
    ChoiceHandles {
        hwnd: choice.form.hwnd as isize,
        list_id: choice
            .form
            .control_id_for_var("$QPICKLIST2")
            .expect("$QPICKLIST2"),
        ok_id: choice.form.control_id_for_var("$OK").expect("$OK"),
        cancel_id: choice.form.control_id_for_var("$CANCEL").expect("$CANCEL"),
    }
}

fn choice_list_notify(handles: &ChoiceHandles) -> UiEvent {
    UiEvent::Notify {
        window: handles.hwnd,
        id: handles.list_id,
        code: (-101i32) as u32,
    }
}

fn choice_click(handles: &ChoiceHandles, id: u32) -> UiEvent {
    UiEvent::Command {
        window: handles.hwnd,
        id,
        code: 0,
    }
}

/// Attachment of the fixture menu/chain `mod_guid` into host menu `menu_guid`
/// (`ModOp` with `GUID` = host menu and direct child `Item/Building` = custom
/// asset GUID, the XPath `//ModOp[Item/Building="MOD"]` of `UNHOOKMENU`).
fn insertion_modop_xml(menu_guid: &str, mod_guid: &str) -> String {
    format!(
        r#"<ModOp Type="addNextSibling" GUID="{menu_guid}" Path="/Values/ConstructionCategory/BuildingList/Item[Building=1010101]"><Item><Building>{mod_guid}</Building></Item></ModOp>"#
    )
}

/// Append raw ModOp XML to the aggregate `assets.xml`.
fn append_aggregate_modops(aggregate: &Path, extra: &str) {
    let xml = read(aggregate);
    let updated = xml.replace("</ModOps>", &format!("{extra}</ModOps>"));
    assert_ne!(updated, xml, "aggregate must contain </ModOps>");
    write_file(aggregate, &updated);
}

/// Number of `ModOp`s in `aggregate` whose direct child `Item/Building`
/// equals `mod_guid` (the insertions `UNHOOKMENU` targets).
fn insertion_count(aggregate: &Path, mod_guid: &str) -> usize {
    let doc = parse_document(aggregate);
    modops(&doc)
        .into_iter()
        .filter(|op| {
            doc.child_elements(*op).any(|item| {
                doc.name(item) == Some("Item")
                    && doc
                        .child_text(item, "Building")
                        .is_some_and(|text| text.trim() == mod_guid)
            })
        })
        .count()
}

fn close_event(form: &NativeForm) -> UiEvent {
    UiEvent::Close {
        window: form.hwnd as isize,
    }
}

fn has_bitmap(hwnd: HWND) -> bool {
    // Buttons answer BM_GETIMAGE (0xF3), pictures answer STM_GETIMAGE (0x173).
    unsafe { SendMessageW(hwnd, BM_GETIMAGE, 0, 0) != 0 || SendMessageW(hwnd, 0x0173, 0, 0) != 0 }
}

/// `LOGFONTW.lfWeight` of the current GDI font of a control (`WM_GETFONT`).
fn font_weight(hwnd: HWND) -> i32 {
    let font = unsafe {
        SendMessageW(hwnd, 0x0031 /* WM_GETFONT */, 0, 0)
    };
    assert_ne!(font, 0, "control has a GDI font");
    let mut logfont: LOGFONTW = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            font as HGDIOBJ,
            std::mem::size_of::<LOGFONTW>() as i32,
            &mut logfont as *mut LOGFONTW as *mut core::ffi::c_void,
        )
    };
    assert!(got > 0, "GetObjectW(LOGFONTW)");
    logfont.lfWeight
}

fn window_style(hwnd: HWND) -> (u32, u32) {
    unsafe {
        (
            GetWindowLongPtrW(hwnd, GWL_STYLE) as u32,
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32,
        )
    }
}

fn assert_client_rect(form: &NativeForm, var: &str, expected: (i32, i32, i32, i32)) {
    let hwnd = form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("missing control {var}"));
    assert_eq!(client_rect(form.hwnd, hwnd), expected, "{var} rect");
}

fn assert_instance_rect(form: &NativeForm, instance: &str, expected: (i32, i32, i32, i32)) {
    let hwnd = form
        .hwnd_by_instance(instance)
        .unwrap_or_else(|| panic!("missing instance {instance}"));
    assert_eq!(client_rect(form.hwnd, hwnd), expected, "{instance} rect");
}

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, text).expect("write fixture");
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn parse_document(path: &Path) -> Document {
    let bytes = fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    Document::parse_bytes(&bytes)
        .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
}

fn modops(doc: &Document) -> Vec<modtool_core::asset_xml::NodeId> {
    doc.descendants_named(doc.root(), "ModOp").collect()
}

fn path_text(
    doc: &Document,
    node: modtool_core::asset_xml::NodeId,
    path: &[&str],
) -> Option<String> {
    doc.find_path(node, path)
        .and_then(|id| doc.text_content(id))
        .map(|text| text.trim().to_owned())
}

/// Assert that `modop` is the `OUTPUTTRIGGERTRUE` trigger ModOp emitted by
/// F59 `OUTPUTTRIGGERS(..., $ID, "")` for the chain `cguid` and return the
/// allocated trigger asset GUID.
fn assert_chain_trigger_modop(
    doc: &Document,
    modop: modtool_core::asset_xml::NodeId,
    cguid: &str,
) -> String {
    assert_eq!(doc.attr(modop, "Type").as_deref(), Some("addnextSibling"));
    assert_eq!(doc.attr(modop, "GUID").as_deref(), Some("130248"));
    assert_eq!(
        path_text(doc, modop, &["Asset", "Template"]).as_deref(),
        Some("Trigger")
    );
    let trigger_guid = path_text(doc, modop, &["Asset", "Values", "Standard", "GUID"])
        .expect("trigger Standard/GUID");
    assert_ne!(trigger_guid, cguid);
    assert!(
        trigger_guid
            .parse::<u32>()
            .is_ok_and(|value| value >= 1_400_000_000),
        "trigger GUID {trigger_guid} must be a mod-range GUID"
    );
    assert_eq!(
        path_text(doc, modop, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("MOD Trigger")
    );
    assert_eq!(
        path_text(
            doc,
            modop,
            &["Asset", "Values", "Trigger", "TriggerCondition", "Template"]
        )
        .as_deref(),
        Some("ConditionAlwaysTrue")
    );
    let action_path = [
        "Asset",
        "Values",
        "Trigger",
        "TriggerActions",
        "Item",
        "TriggerAction",
    ];
    let mut template_path = action_path.to_vec();
    template_path.push("Template");
    assert_eq!(
        path_text(doc, modop, &template_path).as_deref(),
        Some("ActionUnlockAsset")
    );
    for list in ["UnhideAssets", "UnlockAssets"] {
        let mut list_path = action_path.to_vec();
        list_path.extend(["Values", "ActionUnlockAsset", list]);
        let list_node = doc
            .find_path(modop, &list_path)
            .unwrap_or_else(|| panic!("{list} missing"));
        let items: Vec<_> = doc.children_named(list_node, "Item").collect();
        assert_eq!(
            items.len(),
            1,
            "{list} holds only the chain item (no passive/chain extras)"
        );
        assert_eq!(
            path_text(doc, items[0], &["Asset"]).as_deref(),
            Some(cguid),
            "{list} references the chain GUID"
        );
    }
    let mut participants_path = action_path.to_vec();
    participants_path.extend(["Values", "ActionUnlockAsset", "AdditionalParticipants"]);
    assert_eq!(
        path_text(doc, modop, &participants_path).as_deref(),
        Some(ADDITIONAL_PARTICIPANTS)
    );
    assert!(
        doc.find_path(modop, &["Asset", "Values", "TriggerSetup"])
            .is_some(),
        "OUTPUTTRIGGERFOOTER <TriggerSetup/>"
    );
    trigger_guid
}

fn menu_wrapper_xml(guid: &str, name: &str, items: &[&str]) -> String {
    let items_xml: String = items
        .iter()
        .map(|item| format!("<Item><Building>{item}</Building></Item>"))
        .collect();
    format!(
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
<Template>ConstructionCategory</Template>
<Values><Standard><GUID>{guid}</GUID><Name>{name}</Name><IconFilename>data/modgraphics/icons/x.png</IconFilename></Standard>
<ConstructionCategory><BuildingList>{items_xml}</BuildingList></ConstructionCategory></Values>
</Asset></ModOp></ModOps>"#
    )
}

/// Production-chain asset wrapper fixture. Binary: tier0 1010000, tier1
/// 1010101/1010102, tier2 flat 1010201..1010204, tier3 flat 1010301..1010308.
/// Ternary: tier1 1010101..1010103, tier2 flat 1010201..1010206.
fn chain_wrapper_xml(guid: &str, name: &str, ternary: bool) -> String {
    let tier3 = |base: usize| {
        format!(
            "<Tier3><Item><Building>{}</Building></Item><Item><Building>{}</Building></Item></Tier3>",
            base,
            base + 1
        )
    };
    let chain = if ternary {
        let mut tier1 = String::new();
        for x in 1..=3usize {
            let flat_a = 1 + (x - 1) * 2;
            let flat_b = flat_a + 1;
            tier1.push_str(&format!(
                "<Item><Building>{}</Building><Tier2><Item><Building>{}</Building></Item><Item><Building>{}</Building></Item></Tier2></Item>",
                1010100 + x,
                1010200 + flat_a,
                1010200 + flat_b
            ));
        }
        format!("<Building>1010000</Building><Tier1>{tier1}</Tier1>")
    } else {
        let mut tier1 = String::new();
        for x in 1..=2usize {
            let flat_a = 1 + (x - 1) * 2;
            let flat_b = flat_a + 1;
            let t3_a = 1010300 + 1 + (x - 1) * 4;
            let t3_b = 1010300 + 3 + (x - 1) * 4;
            tier1.push_str(&format!(
                "<Item><Building>{}</Building><Tier2><Item><Building>{}</Building>{}</Item><Item><Building>{}</Building>{}</Item></Tier2></Item>",
                1010100 + x,
                1010200 + flat_a,
                tier3(t3_a),
                1010200 + flat_b,
                tier3(t3_b)
            ));
        }
        format!("<Building>1010000</Building><Tier1>{tier1}</Tier1>")
    };
    format!(
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
<Template>ProductionChain</Template>
<Values><Standard><GUID>{guid}</GUID><Name>{name}</Name><IconFilename>data/modgraphics/icons/chain.png</IconFilename></Standard>
<ProductionChain>{chain}</ProductionChain></Values>
</Asset></ModOp></ModOps>"#
    )
}

fn menu_db_entry(menu_guid: &str, items: &[&str]) -> String {
    let items_xml: String = items
        .iter()
        .map(|item| format!("<Item><Building>{item}</Building></Item>"))
        .collect();
    format!(
        r#"<ModOp GUID="112790" Type="Replace" Path="/"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>{menu_guid}</GUID><Name>fixture</Name></Standard><ConstructionCategory><BuildingList>{items_xml}</BuildingList></ConstructionCategory></Values></Asset></ModOp>"#
    )
}

fn menu_db(items_500945: &[&str], extra: &[(&str, &[&str])]) -> String {
    let mut body = menu_db_entry("500945", items_500945);
    for (guid, items) in extra {
        body.push_str(&menu_db_entry(guid, items));
    }
    format!("<ModOps>{body}</ModOps>")
}

// ---------------------------------------------------------------------------
// Real Win32 creation tests from the generated form specs
// ---------------------------------------------------------------------------

#[test]
fn f63_spec_creates_real_win32_controls() {
    let spec = form_data_extra::form("F63").expect("F63 spec");
    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native F63 form is created");
    assert_spec_form_matches("F63", Lang::English, &form);
    // 62 controls + 2 ListView headers.
    let (_, total) = class_counts(&form);
    assert_eq!(total, 64);

    let (x, y, w, h) = window_rect(form.hwnd);
    assert_eq!((w, h), (1000, 500), "window client size");
    let _ = (x, y, form.text("$BMMENUGUID"));
    let (style, exstyle) = window_style(form.hwnd);
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(
        exstyle & 0x0009_0000,
        0x0009_0000,
        "WS_EX_LAYERED|WS_TABSTOP"
    );
    assert_eq!(spec.window.title, "");
    assert_eq!(spec.window.color_key, 0x00FF00FF);

    // Key texts from CREATEBUILDMENUGUI (78264–78318).
    assert_eq!(form.text("$BMMENUGUID"), "500945");
    assert_eq!(form.text("$BMAFRICA"), "Enbesa");
    assert_eq!(form.text("$BMARCTIC"), "Arctic");
    assert_eq!(form.text("$BMCOLONY01"), "New World");
    assert_eq!(form.text("$BMMODERATE"), "Old World");
    assert_eq!(form.text("$BMLOAD"), "Load");
    assert_eq!(form.text("$BMCLOSE"), "Close");
    assert_eq!(form.text("$BMBOTTOMLABEL"), "");
    assert_eq!(form.text("$BMBUTTONS[1]"), "");
    assert_eq!(form.text("$BMBUTTONS[18]"), "");
    // The title label is an anonymous control at (16, 4, 892, 36).
    let title = inspect::children(form.hwnd)
        .into_iter()
        .find(|child| {
            child.class == "Static"
                && client_rect(form.hwnd, child.hwnd as HWND) == (16, 4, 892, 36)
        })
        .expect("title label");
    let title_hwnd = title.hwnd as HWND;
    let mut buffer = [0u16; 128];
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
            title_hwnd,
            buffer.as_mut_ptr(),
            128,
        );
    }
    let title_text: String = buffer
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| char::from_u32(u32::from(*c)).unwrap_or('?'))
        .collect();
    assert_eq!(title_text, "Construction Menu");

    // Key rects (78308–78318, 78279–78306).
    assert_client_rect(&form, "$BMBUTTONS[1]", (42, 88, 48, 48));
    assert_client_rect(&form, "$BMBUTTONS[18]", (892, 88, 48, 48));
    assert_client_rect(&form, "$BMTOPMARKERS[1]", (58, 81, 16, 7));
    assert_client_rect(&form, "$BMLEFTARR", (16, 88, 24, 48));
    assert_client_rect(&form, "$BMRIGHTARR", (942, 88, 24, 48));
    assert_client_rect(&form, "$BMTOGGLE", (16, 260, 80, 48));
    assert_client_rect(&form, "$BMLIST1", (100, 260, 250, 212));
    assert_client_rect(&form, "$BMLIST2", (360, 260, 250, 212));
    assert_client_rect(&form, "$BMLOAD", (870, 460, 100, 24));
    assert_client_rect(&form, "$BMCLOSE", (760, 460, 100, 24));
    assert_client_rect(&form, "$BMBOTTOMMARKER", (-100, -100, 48, 27));
    assert_client_rect(&form, "$BMBOTTOMOBJECT", (-100, -100, 48, 48));
    assert_client_rect(&form, "$BMBOTTOMLABEL", (-100, -100, 48, 48));
    assert_client_rect(&form, "$BMMODERATE", (16, 320, 80, 32));
    assert_client_rect(&form, "$BMCOLONY01", (16, 360, 80, 32));
    assert_client_rect(&form, "$BMARCTIC", (16, 400, 80, 32));
    assert_client_rect(&form, "$BMAFRICA", (16, 440, 80, 32));

    // Creation visibility: `$BMMENUGUID` and all top markers hidden.
    assert!(!form.is_visible_var("$BMMENUGUID"));
    assert!(form.is_visible_var("$BMMENULABEL"));
    assert!(!form.is_visible_var("$BMTOPMARKERS[1]"));
    assert!(!form.is_visible_var("$BMTOPMARKERS[18]"));
    assert!(form.is_visible_var("$BMBUTTONS[1]"));
    assert!(form.is_visible_var("$BMTOGGLE"));
    // ListViews are empty at creation.
    assert_eq!(form.listview_count("$BMLIST1"), 0);
    assert_eq!(form.listview_count("$BMLIST2"), 0);
    // All F63 buttons are enabled at creation.
    for var in [
        "$BMTOGGLE",
        "$BMLOAD",
        "$BMCLOSE",
        "$BMMODERATE",
        "$BMCOLONY01",
        "$BMARCTIC",
        "$BMAFRICA",
        "$BTHELPGLOBAL",
        "$BMBUTTONS[1]",
    ] {
        assert!(form.is_enabled_var(var), "{var} enabled at creation");
    }
    // Font face/weight of the region buttons (spec: Bookman Old Style 11 pt).
    let moderate = form.hwnd_by_var("$BMMODERATE").unwrap();
    let (face, _) = inspect::font_face(moderate).expect("font");
    assert_eq!(face, "Bookman Old Style");
    drop(form);
}

#[test]
fn f63_spec_german_texts() {
    let spec = form_data_extra::form("F63").expect("F63 spec");
    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources(),
        Lang::German,
        CreateOptions::default(),
    )
    .expect("native F63 form (German)");
    assert_eq!(form.text("$BMARCTIC"), "Arktis");
    assert_eq!(form.text("$BMCOLONY01"), "Neue Welt");
    assert_eq!(form.text("$BMMODERATE"), "Alte Welt");
    assert_eq!(form.text("$BMLOAD"), "Lade");
    assert_eq!(form.text("$BMCLOSE"), "Schließen");
    drop(form);
}

#[test]
fn f58_spec_creates_real_win32_controls() {
    let spec = form_data_extra::form("F58").expect("F58 spec");
    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native F58 form is created");
    assert_spec_form_matches("F58", Lang::English, &form);
    // 79 controls + 1 ListView header.
    let (_, total) = class_counts(&form);
    assert_eq!(total, 80);

    let (_, _, w, h) = window_rect(form.hwnd);
    assert_eq!((w, h), (840, 400));
    let (style, exstyle) = window_style(form.hwnd);
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    assert_eq!(spec.window.title, "");

    // Key texts (75679–75779).
    assert_eq!(form.text("$IMENUNAME"), "New menu");
    assert_eq!(form.text("$BTMENUGUID"), "");
    assert_eq!(form.text("$BTSAVE"), "Save");
    assert_eq!(form.text("$BTINSERT"), "Insert this menu");
    assert_eq!(form.text("$BTCLOSE"), "Close");
    assert_eq!(form.text("$BTMENUDEL"), "Delete menu");
    assert_eq!(form.text("$BTMENUUNHOOK"), "Unhook from menus");
    assert_eq!(form.text("$BTMENUSAVE"), "Export menu to mod");
    assert_eq!(form.text("$BTMENUKILL"), "Delete all custom menus");
    assert_eq!(form.text("$BTMENUADD"), "");
    // The duplicate `$NEW = 0` pair is created by the generated table.
    let duplicate_name = form.hwnd_by_instance("F58-I0015").expect("F58-I0015");
    assert!(form.hwnd_by_instance("F58-I0016").is_some());
    assert_eq!(form.instance_by_control_id(1000 + 14), Some("F58-I0015"));
    let _ = duplicate_name;
    assert_eq!(form.text("$IMENUNAME"), "New menu");

    // Key rects.
    assert_client_rect(&form, "$BTMENUICON", (24, 52, 96, 96));
    assert_client_rect(&form, "$IMENUNAME", (144, 72, 160, 24));
    assert_client_rect(&form, "$BTMENUGUID", (304, 72, 112, 24));
    assert_client_rect(&form, "$BTSAVE", (304, 104, 112, 24));
    assert_client_rect(&form, "$P1", (144, 104, 21, 32));
    assert_client_rect(&form, "$P2", (144, 144, 21, 32));
    assert_client_rect(&form, "$BTINSERT", (110, 360, 200, 24));
    assert_client_rect(&form, "$BTCLOSE", (530, 360, 200, 24));
    assert_client_rect(&form, "$BTMENUADD", (24, 170, 24, 24));
    assert_client_rect(&form, "$BTMENUDEL", (792, 72, 24, 24));
    assert_client_rect(&form, "$BTMENUUNHOOK", (792, 104, 24, 24));
    assert_client_rect(&form, "$BTMENUSAVE", (792, 136, 24, 24));
    assert_client_rect(&form, "$BTMENUKILL", (792, 317, 24, 24));
    assert_client_rect(&form, "$LNEWMENUS", (492, 73, 300, 269));
    // Tile buttons: 4 rows x 12 anonymous 36x36 buttons (I0025..I0072).
    assert_instance_rect(&form, "F58-I0025", (24, 196, 36, 36));
    assert_instance_rect(&form, "F58-I0036", (431, 196, 36, 36));
    assert_instance_rect(&form, "F58-I0037", (24, 233, 36, 36));
    assert_instance_rect(&form, "F58-I0049", (24, 270, 36, 36));
    assert_instance_rect(&form, "F58-I0060", (431, 270, 36, 36));
    assert_instance_rect(&form, "F58-I0061", (24, 307, 36, 36));
    assert_instance_rect(&form, "F58-I0072", (431, 307, 36, 36));

    // Creation state: all controls visible/enabled, ListView empty.
    assert!(form.is_visible_var("$IMENUNAME"));
    assert!(form.is_enabled_var("$BTINSERT"));
    assert!(form.is_enabled_var("$BTCLOSE"));
    for var in [
        "$BTMENUDEL",
        "$BTMENUUNHOOK",
        "$BTMENUSAVE",
        "$BTMENUKILL",
        "$BTMENUADD",
    ] {
        assert!(form.is_enabled_var(var), "{var} enabled at creation");
    }
    for index in 25..=72 {
        let hwnd = form
            .hwnd_by_instance(&format!("F58-I{index:04}"))
            .unwrap_or_else(|| panic!("tile button F58-I{index:04}"));
        assert_eq!(client_rect(form.hwnd, hwnd).2, 36);
    }
    assert_eq!(form.listview_count("$LNEWMENUS"), 0);
    drop(form);
}

#[test]
fn f58_spec_german_texts() {
    let spec = form_data_extra::form("F58").expect("F58 spec");
    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources(),
        Lang::German,
        CreateOptions::default(),
    )
    .expect("native F58 form (German)");
    assert_eq!(form.text("$IMENUNAME"), "Neues Menü");
    assert_eq!(form.text("$BTSAVE"), "Sichern");
    assert_eq!(form.text("$BTINSERT"), "Dieses einfügen");
    assert_eq!(form.text("$BTCLOSE"), "Schließen");
    assert_eq!(form.text("$BTMENUDEL"), "Menü löschen");
    assert_eq!(form.text("$BTMENUUNHOOK"), "Aus Menüs aushängen");
    assert_eq!(form.text("$BTMENUKILL"), "Alle eigenen Menüs entfernen");
    drop(form);
}

#[test]
fn f59_spec_creates_real_win32_controls() {
    let spec = form_data_extra::form("F59").expect("F59 spec");
    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources(),
        Lang::English,
        CreateOptions::default(),
    )
    .expect("native F59 form is created");
    assert_spec_form_matches("F59", Lang::English, &form);
    // 59 controls + 1 ListView header (4 runtime ListViewItem rows skipped).
    let (_, total) = class_counts(&form);
    assert_eq!(total, 60);
    assert_eq!(spec.skipped.len(), 4);

    let (_, _, w, h) = window_rect(form.hwnd);
    assert_eq!((w, h), (840, 436));
    let (style, exstyle) = window_style(form.hwnd);
    assert_eq!(style & 0x8000_0000, 0x8000_0000, "WS_POPUP");
    assert_eq!(exstyle & 0x0008_0000, 0x0008_0000, "WS_EX_LAYERED");
    assert_eq!(spec.window.title, "");

    // Key texts (76124–76204).
    assert_eq!(form.text("$IMENUNAME"), "New menu");
    assert_eq!(form.text("$BTMENUGUID"), "");
    assert_eq!(form.text("$BTSAVE"), "Save");
    assert_eq!(form.text("$BTINSERT"), "Insert this tree");
    assert_eq!(form.text("$BTCLOSE"), "Close");
    assert_eq!(form.text("$BTMENUDEL"), "Delete menu");
    assert_eq!(form.text("$BTMENUUNHOOK"), "Unhook from menus");
    assert_eq!(form.text("$BTMENUSAVE"), "Export to mod");
    assert_eq!(form.text("$BTMENUKILL"), "Delete all custom menus");
    assert_eq!(form.text("$TIER0[1]"), "");
    assert_eq!(form.text("$TIER3[8]"), "");

    // Key rects (76174–76204).
    assert_client_rect(&form, "$BTMENUICON", (24, 52, 96, 96));
    assert_client_rect(&form, "$IMENUNAME", (144, 72, 160, 24));
    assert_client_rect(&form, "$BTMENUGUID", (304, 72, 112, 24));
    assert_client_rect(&form, "$BTSAVE", (304, 104, 112, 24));
    assert_client_rect(&form, "$BTINSERT", (110, 396, 200, 24));
    assert_client_rect(&form, "$BTCLOSE", (530, 396, 200, 24));
    assert_client_rect(&form, "$BTMENUDEL", (792, 72, 24, 24));
    assert_client_rect(&form, "$BTMENUUNHOOK", (792, 104, 24, 24));
    assert_client_rect(&form, "$BTMENUSAVE", (792, 136, 24, 24));
    assert_client_rect(&form, "$BTMENUKILL", (792, 317, 24, 24));
    assert_client_rect(&form, "$LNEWMENUS", (492, 73, 300, 269));
    assert_client_rect(&form, "$TIER3[1]", (145, 120, 32, 32));
    assert_client_rect(&form, "$TIER3[8]", (145, 344, 32, 32));
    assert_client_rect(&form, "$TIER2[1]", (193, 128, 48, 48));
    assert_client_rect(&form, "$TIER2[8]", (193, 576, 48, 48));
    assert_client_rect(&form, "$TIER1[1]", (257, 152, 64, 64));
    assert_client_rect(&form, "$TIER1[8]", (257, 1048, 64, 64));
    assert_client_rect(&form, "$TIER0[1]", (337, 200, 96, 96));
    assert_client_rect(&form, "$TIER0[8]", (337, 200, 96, 96));
    assert_client_rect(&form, "$BMPBACK", (138, 112, 306, 284));

    // Creation state: all tier buttons are hidden, the rest visible; buttons
    // enabled.
    for tier in 0..=3 {
        for index in 1..=8 {
            let var = format!("$TIER{tier}[{index}]");
            assert!(!form.is_visible_var(&var), "{var} hidden at creation");
        }
    }
    assert!(form.is_visible_var("$BTINSERT"));
    assert!(form.is_visible_var("$BMPBACK"));
    assert!(form.is_enabled_var("$BTINSERT"));
    assert!(form.is_enabled_var("$BTCLOSE"));
    assert_eq!(form.listview_count("$LNEWMENUS"), 0);
    let tier_hwnd = form.hwnd_by_var("$TIER0[1]").unwrap();
    assert_eq!(
        inspect::font_face(tier_hwnd)
            .map(|(face, _)| face)
            .as_deref(),
        Some("Bookman Old Style")
    );
    drop(form);
}

#[test]
fn f59_spec_german_texts() {
    let spec = form_data_extra::form("F59").expect("F59 spec");
    let form = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources(),
        Lang::German,
        CreateOptions::default(),
    )
    .expect("native F59 form (German)");
    assert_eq!(form.text("$IMENUNAME"), "Neues Menü");
    assert_eq!(form.text("$BTSAVE"), "Sichern");
    assert_eq!(form.text("$BTINSERT"), "Dieses einfügen");
    assert_eq!(form.text("$BTCLOSE"), "Schließen");
    assert_eq!(form.text("$BTMENUDEL"), "Menü löschen");
    assert_eq!(form.text("$BTMENUKILL"), "Alle eigenen Menüs entfernen");
    drop(form);
}

// ---------------------------------------------------------------------------
// F63 CREATEBUILDMENUGUI interaction tests
// ---------------------------------------------------------------------------

#[test]
fn f63_real_menu_database_pager_and_toggle_behavior() {
    let res = resources();
    let ctx = BuildMenuContext::from_resources(&res, Lang::English);
    let menu_db = ctx.menu_db.clone();
    if !menu_db.is_file() {
        eprintln!("SKIP: shipped build-menu database missing");
        return;
    }
    let known_text = ctx.text("500945");
    let mut dialog = BuildMenuPagerDialog::open(
        &res,
        Lang::English,
        ctx,
        BuildMenuPagerOptions {
            parent: None,
            current_guid: "1010516".to_owned(),
            initial_menu: "500945".to_owned(),
        },
    )
    .expect("F63 opens");
    assert!(!dialog.is_finished());
    // Startup BMLOAD("500945") labels and entries.
    assert_eq!(dialog.menu_guid(), "500945");
    assert!(!dialog.entries().is_empty(), "500945 has building entries");
    assert_eq!(dialog.form().text("$BMMENULABEL"), known_text);
    assert_eq!(dialog.form().text("$BMMENUGUID"), "500945");
    // Pager buttons 1..N show the entry GUIDs, empty slots are blank.
    for (index, guid) in dialog.entries().iter().take(18).enumerate() {
        assert_eq!(
            dialog.form().text(&format!("$BMBUTTONS[{}]", index + 1)),
            *guid
        );
    }
    // Tooltips (GETTIP format) on the first pager button.
    let first_guid = dialog.entries()[0].clone();
    let tip = dialog.pager_tip(1).expect("first pager tip").to_owned();
    assert!(tip.contains(&first_guid), "{tip}");
    assert!(tip.ends_with("(Original)"), "{tip}");
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BMBUTTONS[1]").unwrap()
    ));
    assert!(has_bitmap(dialog.form().hwnd_by_var("$BMTOGGLE").unwrap()));
    // Pager button 18 is beyond a short menu? 500945 has enough entries for
    // the first button; the marker visibility reflects the template.
    assert_eq!(dialog.mode(), 1);
    assert_eq!(dialog.last_button(), 0);
    assert_eq!(dialog.form().text("$BMBOTTOMLABEL"), "");
    assert_eq!(dialog.bottom_object(), "1010516");

    // Click pager button 1 (mode 1 = "after": DX = 42 + 25 = 67).
    let event = click_event(dialog.form(), "$BMBUTTONS[1]");
    assert!(!dialog.handle_event(event));
    assert_eq!(dialog.last_button(), 1);
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMMARKER"),
        (67, 138, 48, 27)
    );
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMOBJECT"),
        (67, 166, 48, 48)
    );
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMLABEL"),
        (127, 158, 230, 60)
    );
    let label = dialog.form().text("$BMBOTTOMLABEL");
    let object_text = dialog.context().text("1010516");
    let button_text = dialog.context().text(&first_guid);
    let menu_text = dialog.context().text("500945");
    assert_eq!(
        label,
        format!("Insert {object_text} after {button_text} in menu {menu_text}")
    );

    // Toggle: mode 1 -> 2 ("replace"), bottom group shifts -25.
    let event = click_event(dialog.form(), "$BMTOGGLE");
    dialog.handle_event(event);
    assert_eq!(dialog.mode(), 2);
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMMARKER"),
        (42, 138, 48, 27)
    );
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMOBJECT"),
        (42, 166, 48, 48)
    );
    let label = dialog.form().text("$BMBOTTOMLABEL");
    assert_eq!(
        label,
        format!("Replace {button_text} in menu {menu_text} with {object_text}")
    );
    // Toggle: mode 2 -> 0 ("before"), shifts -25 again (DX = 17).
    let event = click_event(dialog.form(), "$BMTOGGLE");
    dialog.handle_event(event);
    assert_eq!(dialog.mode(), 0);
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMMARKER"),
        (17, 138, 48, 27)
    );
    let label = dialog.form().text("$BMBOTTOMLABEL");
    assert_eq!(
        label,
        format!("Insert {object_text} before {button_text} in menu {menu_text}")
    );
    // Toggle: mode 0 -> 1 shifts +50 (DX = 67 again).
    let event = click_event(dialog.form(), "$BMTOGGLE");
    dialog.handle_event(event);
    assert_eq!(dialog.mode(), 1);
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMMARKER"),
        (67, 138, 48, 27)
    );

    // Pager button 9 (>= 8): right-aligned label, DX + 8*50 - 240 = 227.
    let event = click_event(dialog.form(), "$BMBUTTONS[9]");
    dialog.handle_event(event);
    assert_eq!(dialog.last_button(), 9);
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMLABEL"),
        (227, 158, 230, 60)
    );
    let label_hwnd = dialog.form().hwnd_by_var("$BMBOTTOMLABEL").unwrap();
    let (style, _) = window_style(label_hwnd);
    assert_eq!(style & 0x1F, 0x2, "SS_RIGHT");
    // Pager button 3 (< 8): left aligned, DX + 2*50 + 60 = 227.
    let event = click_event(dialog.form(), "$BMBUTTONS[3]");
    dialog.handle_event(event);
    assert_eq!(
        client_rect_opt(dialog.form(), "$BMBOTTOMLABEL"),
        (227, 158, 230, 60)
    );
    let (style, _) = window_style(label_hwnd);
    assert_eq!(style & 0x1F, 0x0, "SS_LEFT");

    // QUICKLOAD pickers are wired to the F07 picker; the one-shot seam
    // returns a canned result / cancel without opening a modal dialog.
    dialog.test_set_picker_result("1010517");
    let event = click_event(dialog.form(), "$BMBOTTOMOBJECT");
    dialog.handle_event(event);
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.bottom_object(), "1010517");
    assert_eq!(dialog.form().text("$BMBOTTOMOBJECT"), "1010517");
    let tip = dialog
        .bottom_object_tip()
        .expect("bottom object tip")
        .to_owned();
    assert!(tip.contains("1010517"), "{tip}");
    assert!(tip.ends_with("(Original)"), "{tip}");
    let label = dialog.form().text("$BMBOTTOMLABEL");
    assert!(label.contains(&dialog.context().text("1010517")), "{label}");
    // Cancel keeps the current bottom object and emits no notice.
    dialog.test_set_picker_cancel();
    let event = click_event(dialog.form(), "$BMBOTTOMOBJECT");
    dialog.handle_event(event);
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.bottom_object(), "1010517");
    // $BMLOAD picker cancel keeps the loaded menu (the result path is covered
    // in the fixture test); no notice is emitted.
    dialog.test_set_picker_cancel();
    let event = click_event(dialog.form(), "$BMLOAD");
    dialog.handle_event(event);
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.menu_guid(), "500945");

    // Region buttons (no 25000035 asset in the recovered data → empty lists)
    // still switch fonts.
    let event = click_event(dialog.form(), "$BMARCTIC");
    dialog.handle_event(event);
    assert_eq!(dialog.region(), RegionKind::Arctic);

    // $BTHELPGLOBAL (78262–78263) is created with bt_help.bmp but has no arm
    // in the source F63 `Switch $NMSG`: clicking it is inert (no help panel,
    // no notice, dialog stays open).
    let event = click_event(dialog.form(), "$BTHELPGLOBAL");
    assert!(!dialog.handle_event(event));
    assert!(!dialog.is_finished());
    assert_eq!(dialog.take_notice(), None);

    // Close button, Escape and window close.
    let event = click_event(dialog.form(), "$BMCLOSE");
    assert!(dialog.handle_event(event));
    assert!(dialog.is_finished());
    let outcome = dialog.outcome();
    assert!(outcome.closed);
    assert_eq!(outcome.menu_guid, "500945");
    assert_eq!(outcome.last_button, 3);
    assert_eq!(outcome.mode, 1);
    let _ = menu_db;
}

fn client_rect_opt(form: &NativeForm, var: &str) -> (i32, i32, i32, i32) {
    let hwnd = form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("missing control {var}"));
    client_rect(form.hwnd, hwnd)
}

#[test]
fn f63_fixture_regions_activation_scroll_and_language() {
    let res = resources();
    let (temp, mut ctx, _app_dir) = temp_ctx(&res, Lang::English);
    let fixtures = temp.path().join("fixtures");
    // Construction menu fixture with GUID categories (localized via names).
    write_file(
        &fixtures.join("_tAll").join("25000035 [Construction].xml"),
        r#"<ModOps><ModOp GUID="25000035" Type="Replace" Path="/"><Asset><Template>RegionMenu</Template><Values><RegionMenu>
<Moderate><CategoryMode>
<Tier><Categories><Item><Category>910001</Category></Item><Item><Category>910002</Category></Item></Categories></Tier>
<BuildingCategory><Categories><Item><Category>920001</Category></Item></Categories></BuildingCategory>
</CategoryMode></Moderate>
<Colony01><CategoryMode>
<Tier><Categories><Item><Category>910003</Category></Item></Categories></Tier>
<BuildingCategory><Categories><Item><Category>920002</Category></Item></Categories></BuildingCategory>
</CategoryMode></Colony01>
<Arctic><CategoryMode>
<Tier><Categories><Item><Category>910004</Category></Item></Categories></Tier>
</CategoryMode></Arctic>
<Africa><CategoryMode>
<Tier><Categories><Item><Category>910005</Category></Item></Categories></Tier>
<BuildingCategory><Categories><Item><Category>920003</Category></Item></Categories></BuildingCategory>
</CategoryMode></Africa>
</RegionMenu></Values></Asset></ModOp></ModOps>"#,
    );
    for (guid, name) in [
        ("910001", "Tier 1"),
        ("910002", "Tier 2"),
        ("910003", "NW Tier"),
        ("910004", "Arctic Tier"),
        ("910005", "Enbesa Tier"),
        ("920001", "Harbours"),
        ("920002", "NW Harbour"),
        ("920003", "Enbesa Harbour"),
    ] {
        ctx.names.insert(guid, name);
    }
    // Menu DB: 500945 with 20 entries (scrollable page), 910001 with 2.
    let listing: Vec<String> = (1..=20).map(|n| format!("8100{n:02}")).collect();
    let listing_refs: Vec<&str> = listing.iter().map(String::as_str).collect();
    write_file(
        &ctx.menu_db,
        &menu_db(&listing_refs, &[("910001", &["820001", "820002"])]),
    );
    for guid in listing
        .iter()
        .map(String::as_str)
        .chain(["820001", "820002"])
    {
        ctx.names.insert(guid, format!("Item {guid}"));
    }
    ctx.names.insert("910001", "Tier 1");
    // Template fixtures for the BMUPDATE top markers: 810001 is a production
    // chain, 810002 a construction menu, the other entries have no wrapper.
    write_file(
        &fixtures.join("_tAll").join("810001 [chain].xml"),
        r#"<ModOps><ModOp GUID="112790" Type="Replace" Path="/"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>810001</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &fixtures.join("_tAll").join("810002 [menu].xml"),
        r#"<ModOps><ModOp GUID="112790" Type="Replace" Path="/"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>810002</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    ctx.used_guids.clear();
    let draw_ctx = ctx.clone();
    let mut dialog = BuildMenuPagerDialog::open(
        &res,
        Lang::English,
        ctx,
        BuildMenuPagerOptions {
            parent: None,
            current_guid: "820001".to_owned(),
            initial_menu: "500945".to_owned(),
        },
    )
    .expect("F63 opens");
    assert_eq!(dialog.entries().len(), 20);
    assert_eq!(dialog.form().text("$BMBUTTONS[1]"), "810001");
    assert_eq!(dialog.form().text("$BMBUTTONS[18]"), "810018");
    // Pager tip: Name\r\nTemplate\r\nGUID (Original); the top marker is shown
    // with bt_prodchain.bmp for ProductionChain, bt_buildmenu.bmp for
    // ConstructionCategory and hidden otherwise.
    let tip = dialog.pager_tip(1).unwrap().to_owned();
    assert_eq!(tip, "Item 810001\r\nProductionChain\r\n810001 (Original)");
    assert_eq!(
        dialog.pager_tip(2).unwrap(),
        "Item 810002\r\nConstructionCategory\r\n810002 (Original)"
    );
    assert!(dialog.form().is_visible_var("$BMTOPMARKERS[1]"));
    assert!(dialog.form().is_visible_var("$BMTOPMARKERS[2]"));
    assert!(!dialog.form().is_visible_var("$BMTOPMARKERS[3]"));
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BMTOPMARKERS[1]").unwrap()
    ));
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BMTOPMARKERS[2]").unwrap()
    ));

    // Startup region lists for Moderate: Tier 1/Tier 2 and Harbours.
    assert_eq!(dialog.form().listview_count("$BMLIST1"), 2);
    assert_eq!(
        dialog.form().listview_cells("$BMLIST1", 0, 2),
        vec!["Tier 1".to_owned(), "910001".to_owned()]
    );
    assert_eq!(
        dialog.form().listview_cells("$BMLIST1", 1, 2),
        vec!["Tier 2".to_owned(), "910002".to_owned()]
    );
    assert_eq!(dialog.form().listview_count("$BMLIST2"), 1);
    assert_eq!(
        dialog.form().listview_cells("$BMLIST2", 0, 2),
        vec!["Harbours".to_owned(), "920001".to_owned()]
    );
    // No row selected at startup (source only fills the lists).
    assert_eq!(dialog.form().listview_selected("$BMLIST1"), None);
    // Region buttons: Moderate is created bold (800), the others normal (200).
    assert_eq!(
        font_weight(dialog.form().hwnd_by_var("$BMMODERATE").unwrap()),
        800
    );
    for var in ["$BMCOLONY01", "$BMARCTIC", "$BMAFRICA"] {
        assert_eq!(
            font_weight(dialog.form().hwnd_by_var(var).unwrap()),
            200,
            "{var}"
        );
    }

    // Scroll right: BMSTART 0 -> 1, button 1 shows entry 2.
    let event = click_event(dialog.form(), "$BMRIGHTARR");
    dialog.handle_event(event);
    assert_eq!(dialog.start(), 1);
    assert_eq!(dialog.form().text("$BMBUTTONS[1]"), "810002");
    assert_eq!(dialog.form().text("$BMBUTTONS[18]"), "810019");
    // Markers follow the scrolled page: entry 2 is a ConstructionCategory,
    // entry 3 has no template wrapper.
    assert!(dialog.form().is_visible_var("$BMTOPMARKERS[1]"));
    assert!(!dialog.form().is_visible_var("$BMTOPMARKERS[2]"));
    // Scroll left: back to 0.
    let event = click_event(dialog.form(), "$BMLEFTARR");
    dialog.handle_event(event);
    assert_eq!(dialog.start(), 0);
    assert_eq!(dialog.form().text("$BMBUTTONS[1]"), "810001");
    assert!(dialog.form().is_visible_var("$BMTOPMARKERS[1]"));
    assert!(dialog.form().is_visible_var("$BMTOPMARKERS[2]"));
    // Bank the scroll position for region click semantics (BMSTART kept until
    // the list activation resets it).
    let event = click_event(dialog.form(), "$BMRIGHTARR");
    dialog.handle_event(event);
    assert_eq!(dialog.start(), 1);

    // Clicking a list row (NM_CLICK on $BMLIST1 with row 0 selected) loads
    // the row's GUID menu, refreshes the label and resets BMSTART = 0.
    dialog.form().listview_select("$BMLIST1", 0);
    let event = notify_event(dialog.form(), "$BMLIST1", -2);
    dialog.handle_event(event);
    assert_eq!(dialog.menu_guid(), "910001");
    assert_eq!(
        dialog.entries(),
        &["820001".to_owned(), "820002".to_owned()]
    );
    assert_eq!(dialog.form().text("$BMMENULABEL"), "Tier 1");
    assert_eq!(dialog.form().text("$BMMENUGUID"), "910001");
    // 1:1 source order: BMUPDATE runs with the old BMSTART (= 1) before the
    // list activation resets BMSTART to 0, so this repaint starts at entry 2.
    assert_eq!(dialog.form().text("$BMBUTTONS[1]"), "820002");
    assert_eq!(dialog.form().text("$BMBUTTONS[2]"), "");
    assert_eq!(dialog.start(), 0);
    // No pager button was clicked yet ($BMLASTBUTTON = 0): the label uses an
    // empty button GUID like BMREFRESHLABEL.
    let label = dialog.form().text("$BMBOTTOMLABEL");
    assert_eq!(label, "Insert Item 820001 after  in menu Tier 1");
    // Button 2 is now empty: its tip must be cleared and marker hidden.
    assert_eq!(dialog.pager_tip(2), Some(""));
    assert_eq!(dialog.pager_tip(3), Some(""));
    assert!(!dialog.form().is_visible_var("$BMTOPMARKERS[2]"));
    assert!(!dialog.form().is_visible_var("$BMTOPMARKERS[3]"));
    // The next repaint starts at BMSTART = 0 again.
    dialog.load_menu_by_guid("910001");
    assert_eq!(dialog.form().text("$BMBUTTONS[1]"), "820001");
    assert_eq!(dialog.form().text("$BMBUTTONS[2]"), "820002");
    assert_eq!(dialog.form().text("$BMBUTTONS[3]"), "");
    assert_eq!(dialog.form().text("$BMBOTTOMLABEL"), label);

    // Region button $BMAFRICA loads both lists (fixed nested-if defect),
    // sets the bold font and clicks list1 row 0 (→ menu 910005 missing in the
    // fixture DB, so labels stay and lists clear pager).
    let event = click_event(dialog.form(), "$BMAFRICA");
    dialog.handle_event(event);
    assert_eq!(dialog.region(), RegionKind::Africa);
    // Runtime font switch: Africa becomes bold (800), Moderate normal (200).
    assert_eq!(
        font_weight(dialog.form().hwnd_by_var("$BMAFRICA").unwrap()),
        800
    );
    assert_eq!(
        font_weight(dialog.form().hwnd_by_var("$BMMODERATE").unwrap()),
        200
    );
    assert_eq!(dialog.form().listview_count("$BMLIST1"), 1);
    assert_eq!(
        dialog.form().listview_cells("$BMLIST1", 0, 2),
        vec!["Enbesa Tier".to_owned(), "910005".to_owned()]
    );
    assert_eq!(dialog.form().listview_count("$BMLIST2"), 1);
    assert_eq!(
        dialog.form().listview_cells("$BMLIST2", 0, 2),
        vec!["Enbesa Harbour".to_owned(), "920003".to_owned()]
    );
    assert_eq!(dialog.form().listview_selected("$BMLIST1"), Some(0));
    // 910005 is not in the menu DB: empty array → pager cleared, labels kept.
    assert_eq!(dialog.form().text("$BMMENULABEL"), "Tier 1");
    assert_eq!(dialog.form().text("$BMBUTTONS[1]"), "");
    // The empty fallback bitmap (bt_empty_default.bmp) is still installed.
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BMBUTTONS[1]").unwrap()
    ));

    // $BMLOAD picker (78532–78537): the F07 result runs BMLOAD + BMUPDATE.
    dialog.test_set_picker_result("500945");
    let event = click_event(dialog.form(), "$BMLOAD");
    dialog.handle_event(event);
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.menu_guid(), "500945");
    assert_eq!(dialog.entries().len(), 20);
    assert_eq!(
        dialog.form().text("$BMMENULABEL"),
        dialog.context().text("500945")
    );
    assert_eq!(dialog.form().text("$BMBUTTONS[1]"), "810001");
    assert!(dialog.pager_tip(1).unwrap_or("").contains("810001"));
    let _ = draw_ctx;

    // Menus with ConstructionCategory / ProductionChain templates show the
    // top markers. Menu 910001's entries are plain buildings (template None).
    dialog.load_menu_by_guid("910001");
    assert!(!dialog.form().is_visible_var("$BMTOPMARKERS[1]"));
    // $BMLOAD picker cancel keeps 910001 selected.
    dialog.test_set_picker_cancel();
    let event = click_event(dialog.form(), "$BMLOAD");
    dialog.handle_event(event);
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.menu_guid(), "910001");

    // Close via Escape and window close box.
    assert!(dialog.handle_event(key_event(27)));
    let mut dialog = BuildMenuPagerDialog::open(
        &res,
        Lang::English,
        {
            let mut ctx = dialog.context().clone();
            ctx.used_guids.clear();
            ctx
        },
        BuildMenuPagerOptions::default(),
    )
    .expect("F63 reopens");
    assert!(dialog.handle_event(close_event(dialog.form())));
}

#[test]
fn f63_german_label_and_region_texts() {
    let res = resources();
    let (temp, mut ctx, _app_dir) = temp_ctx(&res, Lang::German);
    let fixtures = temp.path().join("fixtures");
    write_file(
        &fixtures.join("_tAll").join("25000035 [Construction].xml"),
        r#"<ModOps><ModOp GUID="25000035" Type="Replace" Path="/"><Asset><Template>RegionMenu</Template><Values><RegionMenu>
<Moderate><CategoryMode><Tier><Categories><Item><Category>930001</Category></Item></Categories></Tier></CategoryMode></Moderate>
</RegionMenu></Values></Asset></ModOp></ModOps>"#,
    );
    ctx.names.insert("930001", "Stufe 1");
    let res_de = res.clone();
    write_file(&ctx.menu_db, &menu_db(&["830001", "830002"], &[]));
    ctx.names.insert("830001", "Waren A");
    ctx.names.insert("830002", "Waren B");
    ctx.names.insert("500946", "Test Menü");
    ctx.used_guids.clear();
    let mut dialog = BuildMenuPagerDialog::open(
        &res_de,
        Lang::German,
        ctx,
        BuildMenuPagerOptions {
            parent: None,
            current_guid: "830001".to_owned(),
            initial_menu: "500945".to_owned(),
        },
    )
    .expect("F63 opens (German)");
    assert_eq!(dialog.form().text("$BMCLOSE"), "Schließen");
    assert_eq!(dialog.form().text("$BMTOGGLE"), "");
    assert_eq!(dialog.form().text("$BMMODERATE"), "Alte Welt");
    let menu_text = dialog.context().text("500945");
    assert!(!menu_text.is_empty() && menu_text != "500945");
    // Click pager 2: German "Platziere ... hinter ... im Menü ...".
    let event = click_event(dialog.form(), "$BMBUTTONS[2]");
    dialog.handle_event(event);
    assert_eq!(
        dialog.form().text("$BMBOTTOMLABEL"),
        format!("Platziere Waren A hinter Waren B im Menü {menu_text}")
    );
    // Toggle to replace: "Ersetze ... im Menü ... mit ...".
    let event = click_event(dialog.form(), "$BMTOGGLE");
    dialog.handle_event(event);
    assert_eq!(
        dialog.form().text("$BMBOTTOMLABEL"),
        format!("Ersetze Waren B im Menü {menu_text} mit Waren A")
    );
    // Region list name comes from the German dictionary.
    assert_eq!(
        dialog.form().listview_cells("$BMLIST1", 0, 2),
        vec!["Stufe 1".to_owned(), "930001".to_owned()]
    );
}

// ---------------------------------------------------------------------------
// F58 CREATENEWMENU interaction tests
// ---------------------------------------------------------------------------

fn guid_num(text: &str) -> u64 {
    text.trim().parse::<u64>().unwrap_or(0)
}

fn instance_click_event(form: &NativeForm, instance: &str) -> UiEvent {
    let index = form
        .specs
        .iter()
        .position(|spec| spec.instance == instance)
        .unwrap_or_else(|| panic!("missing spec {instance}"));
    UiEvent::Command {
        window: form.hwnd as isize,
        id: modtool_gui::native::CONTROL_ID_BASE + index as u32,
        code: 0,
    }
}

fn context_menu_event(form: &NativeForm, target: HWND) -> UiEvent {
    UiEvent::ContextMenu {
        window: form.hwnd as isize,
        target: target as isize,
    }
}

fn is_window_visible(hwnd: HWND) -> bool {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd) != 0 }
}

fn rename_via_prompt(dialog: &mut NewMenuDialog, new_name: &str) {
    let event = click_event(dialog.form(), "$IMENUNAME");
    assert!(!dialog.handle_event(event));
    assert!(dialog.has_nested_dialog(), "rename prompt opens");
    assert!(
        !dialog.form().is_enabled(),
        "main form disabled during prompt"
    );
    dialog
        .prompt_form()
        .expect("prompt form")
        .set_text("$DUSERINPUT", new_name);
    dialog.handle_event(key_event(13));
    assert!(!dialog.has_nested_dialog(), "prompt closes on Enter");
    assert!(dialog.form().is_enabled());
}

fn rename_via_prompt_chain(dialog: &mut NewProdChainDialog, new_name: &str) {
    let event = click_event(dialog.form(), "$IMENUNAME");
    assert!(!dialog.handle_event(event));
    assert!(dialog.has_nested_dialog(), "rename prompt opens");
    assert!(!dialog.form().is_enabled());
    dialog
        .prompt_form()
        .expect("prompt form")
        .set_text("$DUSERINPUT", new_name);
    dialog.handle_event(key_event(13));
    assert!(!dialog.has_nested_dialog(), "prompt closes on Enter");
    assert!(dialog.form().is_enabled());
}

#[test]
fn f58_open_new_menu_tiles_prompt_and_guid() {
    let res = resources();
    let (temp, ctx, app_dir) = temp_ctx(&res, Lang::English);
    let mods_root = ctx.layout.mods_root.clone();
    let options = NewMenuOptions {
        new: true,
        host_menu: "25000189".to_owned(),
        host_item: "1010101".to_owned(),
        fallback_position: 3,
        insert_mode: InsertMode::After,
        ..Default::default()
    };
    let mut dialog = NewMenuDialog::open(&res, Lang::English, ctx, options).expect("F58 opens");
    assert!(!dialog.is_finished());
    // CREATEMODROOT + _XMLCREATEFILE at 75673–75677.
    assert!(
        mods_root
            .join("_0Menus")
            .join("data/config/export/main/asset/assets.xml")
            .is_file()
    );
    // Active pair visible, duplicate `$NEW = 0` pair hidden.
    assert!(dialog.form().is_visible_var("$IMENUNAME"));
    assert!(dialog.form().is_visible_var("$BTMENUGUID"));
    let dup_name = dialog.form().hwnd_by_instance("F58-I0015").unwrap();
    let dup_guid = dialog.form().hwnd_by_instance("F58-I0016").unwrap();
    assert!(!is_window_visible(dup_name));
    assert!(!is_window_visible(dup_guid));
    // NEW = 1: spec caption + dictionary name "New menu".
    assert_eq!(dialog.form().text("$IMENUNAME"), "New menu");
    // Line 18 GETFREEGUID + DO_ONCE (burn one, allocate one): 1400000002.
    assert_eq!(dialog.cguid(), "1400000002");
    assert_eq!(dialog.form().text("$BTMENUGUID"), "1400000002");
    assert_eq!(dialog.names().text_for_id("1400000002"), "New menu");
    assert!(dialog.icons().raw("1400000002").is_some());
    assert_eq!(dialog.form().text("$BTMENUICON"), "1400000002");
    // Icon/button bitmaps: icon button, P1/P2 and all 48 tile buttons.
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BTMENUICON").unwrap()
    ));
    assert!(has_bitmap(dialog.form().hwnd_by_var("$P1").unwrap()));
    assert!(has_bitmap(dialog.form().hwnd_by_var("$P2").unwrap()));
    for index in 25..=72 {
        let hwnd = dialog
            .form()
            .hwnd_by_instance(&format!("F58-I{index:04}"))
            .unwrap();
        assert!(has_bitmap(hwnd), "tile F58-I{index:04} has fallback bitmap");
    }
    // Tile 1..36 are empty, the 12 overflow buttons are inert.
    assert!(dialog.slots().iter().all(String::is_empty));
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 0);
    // Selection-less button states (fixed defect: refreshed at open).
    assert!(!dialog.form().is_enabled_var("$BTMENUDEL"));
    assert!(!dialog.form().is_enabled_var("$BTMENUUNHOOK"));
    assert!(dialog.form().is_enabled_var("$BTMENUKILL"));
    assert!(!dialog.form().is_enabled_var("$BTMENUSAVE"));
    assert_eq!(dialog.take_notice(), None);
    let _ = app_dir;

    // Rename prompt: default text, typed value, Enter.
    dialog.handle_event(click_event(dialog.form(), "$IMENUNAME"));
    assert!(dialog.has_nested_dialog());
    assert_eq!(
        dialog.prompt_form().unwrap().text("$DUSERINPUT"),
        "New menu"
    );
    dialog
        .prompt_form()
        .unwrap()
        .set_text("$DUSERINPUT", "My Menu");
    dialog.handle_event(key_event(13));
    assert!(!dialog.has_nested_dialog());
    assert_eq!(dialog.form().text("$IMENUNAME"), "My Menu");
    assert_eq!(dialog.names().text_for_id(dialog.cguid()), "My Menu");
    // Escape cancels the rename.
    dialog.handle_event(click_event(dialog.form(), "$IMENUNAME"));
    assert!(dialog.has_nested_dialog());
    dialog.handle_event(key_event(27));
    assert!(!dialog.has_nested_dialog());
    assert_eq!(dialog.form().text("$IMENUNAME"), "My Menu");

    // GUID button: fresh free GUID, name + icon copied along.
    let before = guid_num(dialog.cguid());
    let old_icon = dialog.icons().raw(dialog.cguid()).map(str::to_owned);
    dialog.handle_event(click_event(dialog.form(), "$BTMENUGUID"));
    let after = dialog.cguid().to_owned();
    assert_eq!(guid_num(&after), before + 1);
    assert_eq!(dialog.form().text("$BTMENUGUID"), after);
    assert_eq!(dialog.names().text_for_id(&after), "My Menu");
    assert_eq!(dialog.icons().raw(&after).map(str::to_owned), old_icon);

    // $BTMENUADD click: F07 picker cancel changes nothing; a primed result
    // fills the first free tile, with no notice.
    dialog.test_set_picker_cancel();
    dialog.handle_event(click_event(dialog.form(), "$BTMENUADD"));
    assert_eq!(dialog.take_notice(), None);
    assert!(dialog.slots().iter().all(String::is_empty));
    dialog.test_set_picker_result("1010101");
    dialog.handle_event(click_event(dialog.form(), "$BTMENUADD"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(&dialog.slots()[..2], &["1010101", ""]);

    // Testable tile editing: add / insert / move / ctrl+click / right click.
    assert!(dialog.add_objects(&["1010102".to_owned()]));
    assert_eq!(&dialog.slots()[..3], &["1010101", "1010102", ""]);
    // Plain left click on tile 1: picker cancel leaves slots unchanged.
    dialog.test_set_picker_cancel();
    dialog.handle_event(instance_click_event(dialog.form(), "F58-I0025"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.slots()[0], "1010101");
    // insert_object at occupied slot 2 shifts slot 2 right.
    assert!(dialog.insert_object(2, "1010103"));
    assert_eq!(&dialog.slots()[..4], &["1010101", "1010103", "1010102", ""]);
    // Move slot 3 (1010102) to slot 1.
    assert!(dialog.move_tile(3, 1));
    assert_eq!(&dialog.slots()[..4], &["1010102", "1010101", "1010103", ""]);
    // Ctrl+click tile 1 deletes and shifts left.
    dialog.test_set_picker_cancel();
    dialog.handle_event(instance_click_event(dialog.form(), "F58-I0025"));
    // (ctrl is not held in the test process: picker cancel path, no change)
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(&dialog.slots()[..4], &["1010102", "1010101", "1010103", ""]);
    dialog.click_tile(1, true);
    assert_eq!(&dialog.slots()[..3], &["1010101", "1010103", ""]);
    // Right click tile 1 (context menu on the button hwnd) deletes/shifts.
    let tile1 = dialog.form().hwnd_by_instance("F58-I0025").unwrap();
    dialog.handle_event(context_menu_event(dialog.form(), tile1));
    assert_eq!(&dialog.slots()[..2], &["1010103", ""]);
    // Tile 37..48 (F58-I0061..I0072) are inert.
    dialog.handle_event(instance_click_event(dialog.form(), "F58-I0065"));
    assert_eq!(dialog.take_notice(), None);
    // Slot 36 is usable (fixed defect): fill up to 36 slots.
    dialog.delete_tile(1);
    let filler: Vec<String> = (0..40).map(|index| format!("90{index:04}")).collect();
    assert!(dialog.add_objects(&filler));
    assert!(dialog.slots().iter().all(|slot| !slot.is_empty()));
    assert_eq!(dialog.slots()[35], "900035");
    assert!(!dialog.add_objects(&["910000".to_owned()]));
    // No changed flag yet (only edits; closing does not request a refresh).
    assert!(!dialog.has_changed());

    // Close via $BTCLOSE.
    assert!(dialog.handle_event(click_event(dialog.form(), "$BTCLOSE")));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewMenuOutcome::Closed);
    assert!(!dialog.needs_refresh());
    let _ = temp;
}

#[test]
fn f58_close_via_escape_and_window_close() {
    let res = resources();
    let (_temp, ctx, _) = temp_ctx(&res, Lang::English);
    let options = NewMenuOptions {
        new: true,
        ..Default::default()
    };
    let mut dialog =
        NewMenuDialog::open(&res, Lang::English, ctx.clone(), options.clone()).expect("F58 opens");
    assert!(dialog.handle_event(key_event(27)));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewMenuOutcome::Closed);

    let mut ctx2 = ctx.clone();
    ctx2.used_guids.clear();
    let mut dialog = NewMenuDialog::open(&res, Lang::English, ctx2, options).expect("F58 opens");
    assert!(dialog.handle_event(close_event(dialog.form())));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewMenuOutcome::Closed);
    // $P1 / $P2 are inert labels' icon buttons (not in the AutoIt switch).
    let mut ctx3 = ctx;
    ctx3.used_guids.clear();
    let mut dialog = NewMenuDialog::open(
        &res,
        Lang::English,
        ctx3,
        NewMenuOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("F58 opens");
    dialog.handle_event(click_event(dialog.form(), "$P1"));
    dialog.handle_event(click_event(dialog.form(), "$P2"));
    assert!(!dialog.is_finished());
    assert_eq!(dialog.take_notice(), None);
}

#[test]
fn f58_save_export_unhook_delete_kill_roundtrip() {
    let res = resources();
    let (temp, ctx, app_dir) = temp_ctx(&res, Lang::English);
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Menu);
    let options = NewMenuOptions {
        new: true,
        host_menu: "25000189".to_owned(),
        host_item: "1010101".to_owned(),
        fallback_position: 5,
        insert_mode: InsertMode::After,
        ..Default::default()
    };
    let mut dialog = NewMenuDialog::open(&res, Lang::English, ctx, options).expect("F58 opens");
    rename_via_prompt(&mut dialog, "Test Menu");
    assert!(dialog.add_objects(&["1010101".to_owned(), "1010102".to_owned()]));
    let cguid = dialog.cguid().to_owned();

    // $BTSAVE: validate + new_menu_write_file + reload + "Success.".
    assert!(dialog.save_to_custom());
    assert_eq!(dialog.take_notice().as_deref(), Some("Success."));
    assert!(dialog.form().is_enabled_var("$BTMENUKILL"));
    let report = dialog.last_write_report().expect("write report");
    assert_eq!(report.id, cguid);
    assert_eq!(report.clean_name, "test_menu");
    assert!(
        report.icon_copied,
        "default icon copied into the mod folder"
    );
    assert!(report.t_all_written);
    assert_eq!(report.language_files, 11);
    assert!(
        report
            .per_asset_file
            .ends_with("EditorFiles\\_lMenuMODs\\1400000002 [test_menu_MOD].xml")
            || report
                .per_asset_file
                .ends_with("EditorFiles/_lMenuMODs/1400000002 [test_menu_MOD].xml")
    );
    assert!(report.per_asset_file.is_file());
    assert!(report.t_all_file.is_file());
    // Aggregate ModOps: asset ModOp with GUID, cleaned Name, IconFilename and
    // the two BuildingList items; no insertion ModOp for $BTSAVE.
    let doc = parse_document(&aggregate);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 1);
    let asset = doc
        .descendants_named(ops[0], "Asset")
        .next()
        .expect("Asset node");
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some(cguid.as_str())
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "Name"]).as_deref(),
        Some("test_menu")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "IconFilename"]).as_deref(),
        Some("data/modgraphics/icons/icon_item.png")
    );
    let items: Vec<String> = doc
        .descendants_named(asset, "Item")
        .filter_map(|item| {
            doc.child_text(item, "Building")
                .map(|t| t.trim().to_owned())
        })
        .collect();
    assert_eq!(items, vec!["1010101", "1010102"]);
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("Test Menu")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Text", "LineID"]).as_deref(),
        Some("45755")
    );
    assert!(modtool_gui::packaging::validate_export_modops(&read(&aggregate)).is_ok());
    // Icon + language files in the custom mod folder.
    assert!(
        layout
            .custom_mod_dir(CustomAssetKind::Menu)
            .join("data/modgraphics/icons/icon_item.png")
            .is_file()
    );
    for file in [
        "texts_english.xml",
        "texts_german.xml",
        "texts_french.xml",
        "texts_polish.xml",
    ] {
        let text = read(&layout.custom_text_dir(CustomAssetKind::Menu).join(file));
        assert!(text.contains(&format!("<GUID>{cguid}</GUID>")), "{file}");
        assert!(text.contains("<Text>Test Menu</Text>"), "{file}");
    }
    // List refreshed: one row Name|GUID|File; no selection → buttons disabled.
    assert_eq!(dialog.custom_mods().len(), 1);
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 1);
    assert_eq!(
        dialog.form().listview_cells("$LNEWMENUS", 0, 3),
        vec!["Test Menu".to_owned(), cguid.clone(), "0Menus".to_owned()]
    );
    // Saved but not inserted yet: no `$UARR` ModOp → no `COLORCTRL` row colour.
    assert_eq!(dialog.form().listview_row_color("$LNEWMENUS", 0), None);
    assert!(!dialog.form().is_enabled_var("$BTMENUDEL"));
    assert!(!dialog.form().is_enabled_var("$BTMENUSAVE"));
    let notes = dialog.take_notes();
    assert!(
        notes.iter().all(|note| !note.contains("error")),
        "{notes:?}"
    );

    // Save-As helper (crate::app::save_file_dialog path): validated ModOps XML
    // for the current menu asset, written to a caller-chosen file.
    let current_xml = dialog.current_modops_xml().expect("current menu ModOps");
    assert!(modtool_gui::packaging::validate_export_modops(&current_xml).is_ok());
    let saved_as = temp.path().join("menu-export.xml");
    dialog
        .save_modops_as(&saved_as)
        .expect("save current menu ModOps");
    assert_eq!(read(&saved_as), current_xml);
    let saved_doc = parse_document(&saved_as);
    assert_eq!(modops(&saved_doc).len(), 1);
    assert!(read(&saved_as).contains(&format!("<GUID>{cguid}</GUID>")));

    // Selection: NM_CLICK refreshes states; SAVE stays disabled because the
    // saved menu is not inserted into a host menu yet.
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.handle_event(notify_event(dialog.form(), "$LNEWMENUS", -2));
    assert!(dialog.form().is_enabled_var("$BTMENUDEL"));
    assert!(dialog.form().is_enabled_var("$BTMENUUNHOOK"));
    assert!(!dialog.form().is_enabled_var("$BTMENUSAVE"));

    // Insert the same menu into host 25000189 via the backend so
    // MENUINUSE becomes true; then reload list, select row 0.
    let items = dialog.slots().to_vec();
    let icons = dialog.icons().clone();
    let write = NewMenuWrite {
        id: &cguid,
        name: "Test Menu",
        insert_menu: Some("25000189"),
        position_id: "1010101",
        fallback_position: 3,
        insert_mode: InsertMode::Before,
        items: &items,
    };
    let insert_report = insert_new_menu(&layout, &write, &icons).expect("insert backend");
    assert!(insert_report.t_all_written);
    dialog.reload_custom_mods();
    // Inserted into a host menu → COLORCTRL colours the row (mod-range GUID
    // → $COL_MODCOLOR).
    assert_eq!(
        dialog.form().listview_row_color("$LNEWMENUS", 0),
        Some(COLOR_MODCOLOR)
    );
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    assert!(dialog.form().is_enabled_var("$BTMENUSAVE"));

    // $BTMENUSAVE: prompt GT("Mod name") default "<name> Menu".
    dialog.handle_event(click_event(dialog.form(), "$BTMENUSAVE"));
    assert!(dialog.has_nested_dialog());
    assert_eq!(
        dialog.prompt_form().unwrap().text("$DUSERINPUT"),
        "Test Menu Menu"
    );
    dialog
        .prompt_form()
        .unwrap()
        .set_text("$DUSERINPUT", "Export Mod");
    dialog.handle_event(key_event(13));
    assert!(!dialog.has_nested_dialog());
    assert_eq!(dialog.take_notice().as_deref(), Some("Success."));
    let exported_assets = layout
        .mods_root
        .join("_export_mod")
        .join("data/config/export/main/asset/assets.xml");
    assert!(exported_assets.is_file());
    let exported_xml = read(&exported_assets);
    assert!(modtool_gui::packaging::validate_export_modops(&exported_xml).is_ok());
    let exported_doc = parse_document(&exported_assets);
    let exported_ops = modops(&exported_doc);
    assert_eq!(exported_ops.len(), 2, "asset ModOp + insertion ModOp");
    assert!(exported_xml.contains(&format!("<GUID>{cguid}</GUID>")));
    assert!(exported_xml.contains(&format!("<Building>{cguid}</Building>")));
    let tag = read(&layout.mods_root.join("_export_mod").join("modtool.tag"));
    assert_eq!(tag, "[ModTool]\nCustMenu\n");
    let mirrored = app_dir
        .join("new_mods")
        .join("_export_mod")
        .join("data/config/export/main/asset/assets.xml");
    assert!(mirrored.is_file());
    assert_eq!(read(&mirrored), exported_xml);
    let notes = dialog.take_notes();
    assert!(
        notes.iter().any(|note| note.contains("does not call")
            && note.contains("package_mod")
            && note.contains("CREATEMOD")),
        "{notes:?}"
    );

    // $BTMENUUNHOOK (75926–75940 → UNHOOKMENU 75597–75656): opens the F09
    // QUICKCHOICE host-menu picker listing 25000189.  The submenu is inserted
    // into only that host menu, so the picker has one checked row.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(dialog.has_nested_dialog(), "QUICKCHOICE opens");
    assert!(
        !dialog.form().is_enabled(),
        "F58 disabled while QUICKCHOICE is open"
    );
    assert_eq!(UNHOOK_CHOICE_TITLE0, "Remove from these menus");
    assert_eq!(UNHOOK_CHOICE_NUMSEL, 9999);
    assert_eq!((UNHOOK_CHOICE_WIDTH, UNHOOK_CHOICE_HEIGHT), (400, 300));
    let handles = {
        let choice = dialog.choice_dialog().expect("QUICKCHOICE open");
        assert_eq!(choice.form.text("$QTITLE0"), "Remove from these menus");
        assert_eq!(choice.form.text("$QTITLE1"), "Choose");
        assert_eq!(choice.form.listview_count("$QPICKLIST2"), 1);
        assert_eq!(
            choice.form.listview_cells("$QPICKLIST2", 0, 2),
            vec![dialog.context().text("25000189"), "25000189".to_owned()]
        );
        // Fresh checkboxes picker: $OK starts disabled until the first
        // checkbox/primary-up event (source 45718 + 45782–45794; 9999 = any).
        assert!(!choice.ok_enabled());
        assert!(!choice.form.is_enabled_var("$OK"));
        let handles = choice_handles(choice);
        choice.form.listview_set_checked("$QPICKLIST2", 0, true);
        handles
    };
    dialog.handle_event(choice_list_notify(&handles));
    assert!(
        dialog.choice_dialog().expect("still open").ok_enabled(),
        "9999 enables OK after a checkbox change"
    );
    assert!(dialog.choice_dialog().unwrap().form.is_enabled_var("$OK"));
    assert!(!dialog.handle_event(choice_click(&handles, handles.ok_id)));
    assert!(!dialog.has_nested_dialog(), "QUICKCHOICE closed on OK");
    assert!(dialog.form().is_enabled(), "F58 re-enabled");
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("Sub menu unhooked from menus.")
    );
    assert!(dialog.has_changed());
    let doc = parse_document(&aggregate);
    assert_eq!(modops(&doc).len(), 1, "only the asset ModOp remains");
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 1);
    // Unhooked: the insertion ModOp is gone, so the row colour is cleared.
    assert_eq!(dialog.form().listview_row_color("$LNEWMENUS", 0), None);
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    assert!(!dialog.form().is_enabled_var("$BTMENUSAVE"));
    // The exported copy still has both ModOps.
    assert_eq!(modops(&exported_doc).len(), 2);

    // $BTMENUDEL: removes asset definition + insertion ModOps + GUI texts.
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.handle_event(click_event(dialog.form(), "$BTMENUDEL"));
    let doc = parse_document(&aggregate);
    assert!(modops(&doc).is_empty());
    let english = read(
        &layout
            .custom_text_dir(CustomAssetKind::Menu)
            .join("texts_english.xml"),
    );
    assert!(!english.contains(&format!("<GUID>{cguid}</GUID>")));
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 0);
    assert!(!dialog.form().is_enabled_var("$BTMENUDEL"));
    assert!(dialog.has_changed());

    // $BTMENUKILL: YESNO confirmation; No keeps the folder, Yes deletes it
    // and finishes the dialog.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUKILL"));
    assert!(dialog.has_nested_dialog());
    assert!(dialog.yesno_dialog().is_some());
    assert!(!dialog.form().is_enabled());
    dialog.handle_event(key_event(u32::from(b'N')));
    assert!(!dialog.has_nested_dialog());
    assert!(!dialog.is_finished());
    assert!(layout.custom_mod_dir(CustomAssetKind::Menu).is_dir());
    dialog.handle_event(click_event(dialog.form(), "$BTMENUKILL"));
    dialog.handle_event(key_event(u32::from(b'Y')));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewMenuOutcome::Killed);
    assert!(dialog.needs_refresh());
    assert!(!layout.custom_mod_dir(CustomAssetKind::Menu).exists());
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 0);
}

#[test]
fn f58_insert_icon_chooser_and_roundtrip() {
    let res = resources();
    let (temp, ctx, app_dir) = temp_ctx(&res, Lang::English);
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Menu);
    let options = NewMenuOptions {
        new: true,
        host_menu: "25000189".to_owned(),
        host_item: "1010101".to_owned(),
        fallback_position: 4,
        insert_mode: InsertMode::After,
        ..Default::default()
    };
    let mut dialog = NewMenuDialog::open(&res, Lang::English, ctx, options).expect("F58 opens");
    assert!(dialog.add_objects(&[
        "1010101".to_owned(),
        "1010102".to_owned(),
        "1010103".to_owned()
    ]));
    let old_guid = dialog.cguid().to_owned();
    let old_report_guid = old_guid.clone();

    // Icon chooser: click queues a native file request; the result path
    // copies the PNG into the modgraphics folder and updates the dictionary.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUICON"));
    assert!(dialog.take_file_request());
    let source_png = temp.path().join("my_icon.png");
    let res_icon = res
        .res_file("icon_item.png")
        .expect("shipped icon_item.png");
    fs::copy(&res_icon, &source_png).expect("copy source icon");
    assert!(dialog.choose_icon_from(&source_png));
    let dest_icon = app_dir
        .join("modgraphics")
        .join("data/modgraphics/icons/my_icon.png");
    assert!(dest_icon.is_file());
    assert_eq!(
        dialog.icons().raw(dialog.cguid()).map(PathBuf::from),
        Some(dest_icon.clone())
    );
    assert_eq!(dialog.form().text("$BTMENUICON"), dialog.cguid());
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BTMENUICON").unwrap()
    ));
    // Cancelled chooser leaves the icon unchanged.
    assert!(!dialog.apply_icon_file_dialog(None));
    assert_eq!(
        dialog.icons().raw(dialog.cguid()).map(PathBuf::from),
        Some(dest_icon.clone())
    );
    // Blocking-driver result path: a file chosen in GetOpenFileNameW is copied
    // over the destination and updates the dictionary again (75959–75971).
    let dialog_choice = temp.path().join("dialog-pick").join("my_icon.png");
    write_file(&dialog_choice, "picked-icon-bytes");
    assert!(dialog.apply_icon_file_dialog(Some(&dialog_choice)));
    assert_eq!(read(&dest_icon), "picked-icon-bytes");
    assert_eq!(
        dialog.icons().raw(dialog.cguid()).map(PathBuf::from),
        Some(dest_icon.clone())
    );
    // Restore the real PNG so later insert assertions still see a valid icon.
    fs::copy(&res_icon, &dest_icon).expect("restore icon bytes");
    // OS dialog constants follow `FileOpenDialog("Choose image", @ScriptDir &
    // "\modgraphics\data\ui\2kimages\main\3dicons\", "PNG images (*.png)", …)`.
    assert_eq!(ICON_DIALOG_TITLE, "Choose image");
    assert_eq!(ICON_DIALOG_FILTER, "PNG images (*.png)");
    assert_eq!(
        icon_dialog_initial_dir(&app_dir.join("modgraphics")),
        app_dir
            .join("modgraphics")
            .join("data")
            .join("ui")
            .join("2kimages")
            .join("main")
            .join("3dicons")
    );

    // Rename updates $ODICTIONARY like `Case $IMENUNAME`; a display name that
    // then differs from `DICTITEM($ODICTIONARY, $CGUID)` (simulated by setting
    // the button text directly) makes $BTINSERT allocate a fresh GUID.
    rename_via_prompt(&mut dialog, "Inserted Menu");
    assert_eq!(dialog.names().get(dialog.cguid()), Some("Inserted Menu"));
    dialog.form().set_text("$IMENUNAME", "Direct Name");
    dialog.handle_event(click_event(dialog.form(), "$BTINSERT"));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewMenuOutcome::Inserted);
    assert!(dialog.needs_refresh());
    let new_guid = dialog.cguid().to_owned();
    assert_ne!(new_guid, old_guid);
    assert_eq!(guid_num(&new_guid), guid_num(&old_guid) + 1);
    assert_ne!(new_guid, old_report_guid);
    assert_eq!(dialog.form().text("$BTMENUGUID"), new_guid);
    assert_eq!(dialog.names().get(&new_guid), Some("Direct Name"));
    let report = dialog.last_write_report().expect("insert report");
    assert_eq!(report.id, new_guid);
    assert_eq!(report.clean_name, "direct_name");
    assert!(report.t_all_written);
    assert!(report.per_asset_file.is_file());
    assert!(report.t_all_file.is_file());
    assert!(
        layout
            .custom_mod_dir(CustomAssetKind::Menu)
            .join("data/modgraphics/icons/my_icon.png")
            .is_file()
    );
    let aggregate_xml = read(&aggregate);
    assert!(modtool_gui::packaging::validate_export_modops(&aggregate_xml).is_ok());
    let doc = parse_document(&aggregate);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 2);
    let asset = doc
        .descendants_named(ops[0], "Asset")
        .next()
        .expect("asset");
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some(new_guid.as_str())
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "IconFilename"]).as_deref(),
        Some("data/modgraphics/icons/my_icon.png")
    );
    assert_eq!(
        doc.attr(ops[1], "Type").as_deref(),
        Some("addNextSibling"),
        "insert mode After"
    );
    assert_eq!(doc.attr(ops[1], "GUID").as_deref(), Some("25000189"));
    let path = doc.attr(ops[1], "Path").unwrap_or_default().into_owned();
    assert!(
        path.contains("/Values/ConstructionCategory/BuildingList/Item["),
        "{path}"
    );
    assert!(path.contains("Building=1010101"), "{path}");
    assert!(path.contains("position()=4"), "{path}");
    assert_eq!(
        doc.child_elements(ops[1])
            .find(|node| doc.name(*node) == Some("Item"))
            .and_then(|item| doc.child_text(item, "Building"))
            .as_deref(),
        Some(new_guid.as_str())
    );
    let notes = dialog.take_notes();
    assert!(
        notes.iter().all(|note| !note.contains("failed")),
        "{notes:?}"
    );

    // Round-trip: a fresh dialog with $NEW = 0 + $FORCEGUID loads the saved
    // wrapper from the working `_tAll` folder (tiles, name, GUID refresh).
    let round_ctx = dialog.context().clone();
    let round_options = NewMenuOptions {
        new: false,
        force_guid: Some(new_guid.clone()),
        current_guid: "1010516".to_owned(),
        current_name: "Current".to_owned(),
        ..Default::default()
    };
    let mut round = NewMenuDialog::open(&res, Lang::English, round_ctx, round_options)
        .expect("F58 round-trip opens");
    assert!(!round.is_finished());
    assert_eq!(&round.slots()[..3], &["1010101", "1010102", "1010103"]);
    assert_eq!(round.form().text("$IMENUNAME"), "Direct Name");
    // Mod-range GUID is kept, then DO_ONCE allocates the visible copy GUID
    // (initial free 1400000004 → DO_ONCE burn 1400000005 → visible 1400000006).
    assert_ne!(round.cguid(), new_guid);
    assert_eq!(round.cguid(), "1400000006");
    assert_eq!(round.form().text("$BTMENUGUID"), round.cguid());
    assert_eq!(round.form().text("$BTMENUICON"), round.cguid());
    // The custom-mod list shows the saved asset (name from texts_english.xml).
    assert_eq!(round.custom_mods().len(), 1);
    assert_eq!(
        round.form().listview_cells("$LNEWMENUS", 0, 3),
        vec![
            "Direct Name".to_owned(),
            new_guid.clone(),
            "0Menus".to_owned()
        ]
    );
    assert_eq!(round.take_notice(), None);
}

#[test]
fn f58_unhook_quickchoice_selection_notices_and_cancel() {
    let res = resources();
    let (_temp, ctx, _app_dir) = temp_ctx(&res, Lang::English);
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Menu);
    let options = NewMenuOptions {
        new: true,
        ..Default::default()
    };
    let mut dialog = NewMenuDialog::open(&res, Lang::English, ctx, options).expect("F58 opens");
    rename_via_prompt(&mut dialog, "Hosted Menu");
    assert!(dialog.add_objects(&["1010101".to_owned()]));
    assert!(dialog.save_to_custom());
    let _ = dialog.take_notice();
    let _ = dialog.take_notes();
    let cguid = dialog.cguid().to_owned();
    assert_eq!(insertion_count(&aggregate, &cguid), 0);

    // Not inserted anywhere: `UNHOOKMENU` 75652–75654 queues "This submenu is
    // currently not in use" and opens no picker.
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(!dialog.has_nested_dialog());
    assert!(dialog.choice_dialog().is_none());
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("This submenu is currently not in use")
    );
    assert!(!dialog.has_changed());

    // Insert the menu into two host menus (aggregate insertion ModOps).
    append_aggregate_modops(
        &aggregate,
        &format!(
            "{}{}",
            insertion_modop_xml("25000189", &cguid),
            insertion_modop_xml("25000190", &cguid)
        ),
    );
    dialog.reload_custom_mods();
    assert_eq!(insertion_count(&aggregate, &cguid), 2);
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();

    // $BTMENUUNHOOK opens the real F09 QUICKCHOICE with both host menus.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(dialog.has_nested_dialog());
    assert!(dialog.choice_dialog().is_some());
    assert!(!dialog.form().is_enabled());
    let handles = {
        let choice = dialog.choice_dialog().expect("QUICKCHOICE open");
        assert_eq!(choice.form.text("$QTITLE0"), "Remove from these menus");
        assert_eq!(
            choice.form.text("$QTITLE1"),
            translate(Lang::English, "Choose")
        );
        assert_eq!(choice.form.listview_count("$QPICKLIST2"), 2);
        let mut guids = Vec::new();
        for row in 0..2 {
            let guid = choice.form.listview_cell("$QPICKLIST2", row, 1);
            let name = choice.form.listview_cell("$QPICKLIST2", row, 0);
            assert_eq!(name, dialog.context().text(&guid));
            guids.push(guid);
        }
        guids.sort();
        assert_eq!(guids, vec!["25000189".to_owned(), "25000190".to_owned()]);
        // Check only 25000190 (row whose GUID column is 25000190).
        let row = (0..2)
            .find(|row| choice.form.listview_cell("$QPICKLIST2", *row, 1) == "25000190")
            .expect("25000190 row");
        let handles = choice_handles(choice);
        choice.form.listview_set_checked("$QPICKLIST2", row, true);
        handles
    };
    dialog.handle_event(choice_list_notify(&handles));
    assert!(!dialog.handle_event(choice_click(&handles, handles.ok_id)));
    assert!(!dialog.has_nested_dialog());
    assert!(dialog.form().is_enabled());
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("Sub menu unhooked from menus.")
    );
    assert!(dialog.has_changed());
    assert_eq!(
        insertion_count(&aggregate, &cguid),
        1,
        "only the checked host menu insertion is removed"
    );
    let doc = parse_document(&aggregate);
    let remaining_host = modops(&doc)
        .into_iter()
        .find(|op| {
            doc.child_elements(*op).any(|item| {
                doc.name(item) == Some("Item")
                    && doc
                        .child_text(item, "Building")
                        .is_some_and(|text| text.trim() == cguid)
            })
        })
        .and_then(|op| doc.attr(op, "GUID").map(|guid| guid.into_owned()))
        .expect("remaining insertion");
    assert_eq!(remaining_host, "25000189");

    // Cancel in QUICKCHOICE removes nothing and emits no notice.
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    let handles = choice_handles(dialog.choice_dialog().expect("QUICKCHOICE reopens"));
    assert_eq!(
        dialog
            .choice_dialog()
            .unwrap()
            .form
            .listview_count("$QPICKLIST2"),
        1
    );
    assert!(!dialog.handle_event(choice_click(&handles, handles.cancel_id)));
    assert!(!dialog.has_nested_dialog());
    assert!(dialog.form().is_enabled());
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(insertion_count(&aggregate, &cguid), 1);

    // Queued seam cancel / empty result: no dialog, no change, no notice.
    dialog.test_set_choice_cancel();
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(!dialog.has_nested_dialog());
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(insertion_count(&aggregate, &cguid), 1);
    dialog.test_set_choice_result("");
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(!dialog.has_nested_dialog());
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(insertion_count(&aggregate, &cguid), 1);

    // Queued seam result: checked host GUID removes it synchronously.
    dialog.test_set_choice_result("25000189");
    assert!(dialog.unhook_selected());
    assert!(!dialog.has_nested_dialog());
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("Sub menu unhooked from menus.")
    );
    assert_eq!(insertion_count(&aggregate, &cguid), 0);
    assert!(layout.custom_mod_dir(CustomAssetKind::Menu).is_dir());

    // Second custom menu: multi-row $BTMENUUNHOOK with one queued choice per
    // nested picker call processes both rows in order and notices once.
    let second_ctx = dialog.context().clone();
    let mut second = NewMenuDialog::open(
        &res,
        Lang::English,
        second_ctx,
        NewMenuOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("second F58 opens");
    rename_via_prompt(&mut second, "Second Menu");
    assert!(second.add_objects(&["1010102".to_owned()]));
    assert!(second.save_to_custom());
    let cguid_b = second.cguid().to_owned();
    assert_ne!(cguid_b, cguid);
    drop(second);
    append_aggregate_modops(
        &aggregate,
        &format!(
            "{}{}",
            insertion_modop_xml("25000189", &cguid),
            insertion_modop_xml("25000190", &cguid_b)
        ),
    );
    dialog.reload_custom_mods();
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 2);
    dialog.form().listview_select("$LNEWMENUS", 0);
    add_listview_selection(dialog.form(), "$LNEWMENUS", 1);
    assert_eq!(
        dialog.form().listview_selected_rows("$LNEWMENUS").len(),
        2,
        "both custom menus are selected"
    );
    // Queue one host-menu result per selected row in list order.
    for row in 0..2 {
        let guid = dialog.form().listview_cell("$LNEWMENUS", row, 1);
        if guid == cguid {
            dialog.test_set_choice_result("25000189");
        } else {
            assert_eq!(guid, cguid_b);
            dialog.test_set_choice_result("25000190");
        }
    }
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(!dialog.has_nested_dialog());
    assert_eq!(insertion_count(&aggregate, &cguid), 0);
    assert_eq!(insertion_count(&aggregate, &cguid_b), 0);
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("Sub menu unhooked from menus.")
    );
    assert_eq!(
        dialog.take_notice(),
        None,
        "one notice per $BTMENUUNHOOK click"
    );
}

#[test]
fn f58_load_existing_and_no_guid_paths() {
    let res = resources();
    // Fixture wrapper for a base-game menu GUID (112790) in `_tAll`.
    let (temp, mut ctx, _app_dir) = temp_ctx(&res, Lang::English);
    let fixtures = temp.path().join("fixtures");
    write_file(
        &fixtures.join("_tAll").join("112790 [Fixtures].xml"),
        &menu_wrapper_xml("112790", "Fixture Menu", &["601873", "112113", "114889"]),
    );
    ctx.names.insert("112790", "Entdecker");
    let options = NewMenuOptions {
        new: false,
        force_guid: Some("112790".to_owned()),
        current_guid: "1010516".to_owned(),
        current_name: "Current".to_owned(),
        current_icon: Some("C:/icons/current.png".to_owned()),
        ..Default::default()
    };
    let dialog = NewMenuDialog::open(&res, Lang::English, ctx.clone(), options)
        .expect("F58 opens (existing)");
    assert!(!dialog.is_finished());
    assert_eq!(&dialog.slots()[..4], &["601873", "112113", "114889", ""]);
    // Base-game GUID (< 1400000000) gets a fresh free GUID and the name/icon.
    assert_ne!(dialog.cguid(), "112790");
    assert!(guid_num(dialog.cguid()) >= 1_400_000_000);
    // Initial free GUID (1400000000), base re-alloc (1400000001), DO_ONCE
    // burn (1400000002) and visible copy GUID (1400000003).
    assert_eq!(dialog.cguid(), "1400000003");
    assert_eq!(dialog.form().text("$IMENUNAME"), "Entdecker");
    assert_eq!(dialog.names().text_for_id("1400000001"), "Entdecker");
    assert_eq!(dialog.form().text("$BTMENUGUID"), "1400000003");
    assert!(
        dialog.icons().raw("1400000003").is_some_and(|raw| raw
            .replace('\\', "/")
            .ends_with("data/modgraphics/icons/x.png")),
        "{:?}",
        dialog.icons().raw("1400000003")
    );
    // The fixture icon file does not exist → fallback icon bitmap.
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BTMENUICON").unwrap()
    ));

    // $NEW = 0 with a missing forced GUID: early exit "Export mod first.".
    let options = NewMenuOptions {
        new: false,
        force_guid: Some("999999999".to_owned()),
        ..Default::default()
    };
    let mut missing = NewMenuDialog::open(&res, Lang::English, ctx.clone(), options)
        .expect("F58 opens (missing)");
    assert!(missing.is_finished());
    assert_eq!(missing.outcome(), NewMenuOutcome::NoGuid);
    assert_eq!(missing.take_notice().as_deref(), Some("Export mod first."));
    assert!(!missing.needs_refresh());

    // $NEW = 0 with current GUID that cannot be loaded (CGUID = 0).
    let options = NewMenuOptions {
        new: false,
        current_guid: "123456".to_owned(),
        current_name: "Bad".to_owned(),
        ..Default::default()
    };
    let missing = NewMenuDialog::open(&res, Lang::English, ctx, options).expect("F58 opens");
    assert!(missing.is_finished());
    assert_eq!(missing.outcome(), NewMenuOutcome::NoGuid);
}

#[test]
fn f58_german_texts_save_and_kill_confirmation() {
    let res = resources();
    let (_temp, ctx, _app_dir) = temp_ctx(&res, Lang::German);
    let layout = ctx.layout.clone();
    let options = NewMenuOptions {
        new: true,
        ..Default::default()
    };
    let mut dialog = NewMenuDialog::open(&res, Lang::German, ctx, options).expect("F58 opens (DE)");
    assert_eq!(dialog.form().text("$BTINSERT"), "Dieses einfügen");
    assert_eq!(dialog.form().text("$BTCLOSE"), "Schließen");
    assert_eq!(dialog.form().text("$BTSAVE"), "Sichern");
    assert_eq!(dialog.form().text("$IMENUNAME"), "Neues Menü");
    // Save: clean_string("Neues Menü") = "neues_menue"; notice "Erfolg.".
    assert!(dialog.save_to_custom());
    assert_eq!(dialog.take_notice().as_deref(), Some("Erfolg."));
    let report = dialog.last_write_report().expect("report");
    assert_eq!(report.clean_name, "neues_menue");
    assert!(
        layout
            .menu_mods_dir()
            .join("1400000002 [neues_menue_MOD].xml")
            .is_file()
    );
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 1);
    assert_eq!(
        dialog.form().listview_cells("$LNEWMENUS", 0, 2),
        vec!["Neues Menü".to_owned(), "1400000002".to_owned()]
    );
    // The German text file received the original (uncleaned) name.
    let german = read(
        &layout
            .custom_text_dir(CustomAssetKind::Menu)
            .join("texts_german.xml"),
    );
    assert!(german.contains("<Text>Neues Menü</Text>"));
    // Kill confirmation carries the translated question; No keeps the folder.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUKILL"));
    let yn = dialog.yesno_dialog().expect("yesno");
    let texts: Vec<String> = inspect::children(yn.form.hwnd)
        .into_iter()
        .filter(|child| child.class == "Static")
        .filter_map(|child| {
            let hwnd = child.hwnd as HWND;
            let len =
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd) };
            if len <= 0 {
                return None;
            }
            let mut buffer = vec![0u16; len as usize + 1];
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
                    hwnd,
                    buffer.as_mut_ptr(),
                    buffer.len() as i32,
                );
            }
            let text: String = buffer
                .iter()
                .take_while(|c| **c != 0)
                .filter_map(|c| char::from_u32(u32::from(*c)))
                .collect();
            (!text.is_empty()).then_some(text)
        })
        .collect();
    assert!(
        texts
            .iter()
            .any(|text| text == "Wirklich ALLE eigenen Untermenüs löschen?"),
        "{texts:?}"
    );
    dialog.handle_event(key_event(u32::from(b'N')));
    assert!(!dialog.is_finished());
    assert!(layout.custom_mod_dir(CustomAssetKind::Menu).is_dir());
    dialog.handle_event(click_event(dialog.form(), "$BTMENUKILL"));
    dialog.handle_event(key_event(u32::from(b'Y')));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewMenuOutcome::Killed);
}

// ---------------------------------------------------------------------------
// F59 CREATENEWPRODCHAIN interaction tests
// ---------------------------------------------------------------------------

fn slot_strs(slots: &[String]) -> Vec<&str> {
    slots.iter().map(String::as_str).collect()
}

fn prepare_chains(temp: &Path, ctx: &mut BuildMenuContext) {
    let fixtures = temp.join("fixtures");
    write_file(
        &fixtures.join("_tAll").join("1400000500 [Chain Binary].xml"),
        &chain_wrapper_xml("1400000500", "Chain Binary", false),
    );
    write_file(
        &fixtures
            .join("_tAll")
            .join("1400000501 [Chain Ternary].xml"),
        &chain_wrapper_xml("1400000501", "Chain Ternary", true),
    );
    for (guid, name) in [
        ("1400000500", "Chain Binary"),
        ("1400000501", "Chain Ternary"),
    ] {
        ctx.names.insert(guid, name);
    }
    ctx.used_guids.clear();
}

#[test]
fn f59_open_new_binary_and_ternary_layouts() {
    let res = resources();
    let (temp, mut ctx, app_dir) = temp_ctx(&res, Lang::English);
    prepare_chains(temp.path(), &mut ctx);
    let mods_root = ctx.layout.mods_root.clone();

    // Ternary layout selected from GETPRODCHAINMODE($HOSTITEM).
    let options = NewProdChainOptions {
        new: true,
        host_item: "1400000501".to_owned(),
        ..Default::default()
    };
    let mut dialog = NewProdChainDialog::open(&res, Lang::English, ctx.clone(), options)
        .expect("F59 opens (ternary)");
    assert!(!dialog.is_finished());
    assert!(
        mods_root
            .join("_0Chains")
            .join("data/config/export/main/asset/assets.xml")
            .is_file()
    );
    assert_eq!(dialog.chain_mode(), ChainMode::Ternary);
    assert_eq!(dialog.cguid(), "1400000002");
    assert_eq!(dialog.form().text("$BTMENUGUID"), "1400000002");
    assert_eq!(dialog.form().text("$BTMENUICON"), "1400000002");
    assert_eq!(dialog.form().text("$IMENUNAME"), "New menu");
    assert!(dialog.form().is_visible_var("$BTSAVE"));
    // Duplicate `$NEW = 0` pair hidden.
    assert!(dialog.form().is_visible_var("$IMENUNAME"));
    assert!(!is_window_visible(
        dialog.form().hwnd_by_instance("F59-I0015").unwrap()
    ));
    assert!(!is_window_visible(
        dialog.form().hwnd_by_instance("F59-I0016").unwrap()
    ));
    // Ternary geometry: TIER0[1] (337,200,96,96); TIER1[1..3] 48x48 at
    // (257, 144+80*(t-1)); TIER2[1..6] 32x32 at (185, 132+40*(t-1)).
    assert!(dialog.form().is_visible_var("$TIER0[1]"));
    assert!(!dialog.form().is_visible_var("$TIER0[2]"));
    assert_client_rect(dialog.form(), "$TIER0[1]", (337, 200, 96, 96));
    for t in 1..=3 {
        let var = format!("$TIER1[{t}]");
        assert!(dialog.form().is_visible_var(&var), "{var}");
        assert_client_rect(dialog.form(), &var, (257, 144 + 80 * (t - 1), 48, 48));
    }
    for t in 4..=8 {
        assert!(!dialog.form().is_visible_var(&format!("$TIER1[{t}]")));
    }
    for t in 1..=6 {
        let var = format!("$TIER2[{t}]");
        assert!(dialog.form().is_visible_var(&var), "{var}");
        assert_client_rect(dialog.form(), &var, (185, 132 + 40 * (t - 1), 32, 32));
    }
    for t in 7..=8 {
        assert!(!dialog.form().is_visible_var(&format!("$TIER2[{t}]")));
    }
    for t in 1..=8 {
        assert!(!dialog.form().is_visible_var(&format!("$TIER3[{t}]")));
    }
    assert!(has_bitmap(dialog.form().hwnd_by_var("$TIER0[1]").unwrap()));
    assert!(has_bitmap(dialog.form().hwnd_by_var("$TIER1[1]").unwrap()));
    assert!(has_bitmap(dialog.form().hwnd_by_var("$TIER2[6]").unwrap()));
    assert!(has_bitmap(dialog.form().hwnd_by_var("$BMPBACK").unwrap()));
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BTMENUICON").unwrap()
    ));
    assert!(dialog.slots().tier0.is_empty());
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 0);
    assert!(!dialog.form().is_enabled_var("$BTMENUDEL"));
    assert!(!dialog.form().is_enabled_var("$BTMENUUNHOOK"));
    assert!(dialog.form().is_enabled_var("$BTMENUKILL"));
    assert!(!dialog.form().is_enabled_var("$BTMENUSAVE"));
    assert_eq!(dialog.take_notice(), None);
    drop(dialog);

    // Binary layout for an unknown host item (GETPRODCHAINMODE → 0).
    let mut ctx2 = ctx.clone();
    ctx2.used_guids.clear();
    let options = NewProdChainOptions {
        new: true,
        ..Default::default()
    };
    let mut dialog =
        NewProdChainDialog::open(&res, Lang::English, ctx2, options).expect("F59 opens (binary)");
    assert_eq!(dialog.chain_mode(), ChainMode::Binary);
    assert!(dialog.form().is_visible_var("$TIER0[1]"));
    assert_client_rect(dialog.form(), "$TIER0[1]", (337, 200, 96, 96));
    for t in 1..=8 {
        let var = format!("$TIER3[{t}]");
        assert!(dialog.form().is_visible_var(&var), "{var}");
        assert_client_rect(dialog.form(), &var, (145, 120 + 32 * (t - 1), 32, 32));
    }
    for t in 1..=4 {
        let var = format!("$TIER2[{t}]");
        assert!(dialog.form().is_visible_var(&var), "{var}");
        assert_client_rect(dialog.form(), &var, (193, 128 + 64 * (t - 1), 48, 48));
    }
    for t in 5..=8 {
        assert!(!dialog.form().is_visible_var(&format!("$TIER2[{t}]")));
    }
    for t in 1..=2 {
        let var = format!("$TIER1[{t}]");
        assert!(dialog.form().is_visible_var(&var), "{var}");
        assert_client_rect(dialog.form(), &var, (257, 152 + 128 * (t - 1), 64, 64));
    }
    for t in 3..=8 {
        assert!(!dialog.form().is_visible_var(&format!("$TIER1[{t}]")));
    }
    // Close conventions.
    assert!(dialog.handle_event(click_event(dialog.form(), "$BTCLOSE")));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewProdChainOutcome::Closed);
    assert!(!dialog.needs_refresh());
    let _ = app_dir;
}

#[test]
fn f59_load_edit_save_export_unhook_delete_kill() {
    let res = resources();
    let (temp, mut ctx, app_dir) = temp_ctx(&res, Lang::English);
    let temp_path = temp.path().to_path_buf();
    prepare_chains(temp.path(), &mut ctx);
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Chain);
    let options = NewProdChainOptions {
        new: false,
        force_guid: Some("1400000500".to_owned()),
        host_menu: "25000189".to_owned(),
        host_item: "1010101".to_owned(),
        fallback_position: 2,
        insert_mode: InsertMode::Before,
        ..Default::default()
    };
    let mut dialog =
        NewProdChainDialog::open(&res, Lang::English, ctx, options).expect("F59 opens");
    assert!(!dialog.is_finished());
    // NEWPRODCHAIN_LOAD loaded the binary tree into the tier slots.
    assert_eq!(dialog.chain_mode(), ChainMode::Binary);
    assert_eq!(dialog.slots().tier0, "1010000");
    assert_eq!(
        slot_strs(&dialog.slots().tier1[..2]),
        vec!["1010101", "1010102"]
    );
    assert_eq!(
        slot_strs(&dialog.slots().tier2[..4]),
        vec!["1010201", "1010202", "1010203", "1010204"]
    );
    assert_eq!(
        slot_strs(&dialog.slots().tier3[..8]),
        vec![
            "1010301", "1010302", "1010303", "1010304", "1010305", "1010306", "1010307", "1010308"
        ]
    );
    // The fixture GUID 1400000500 is already in the mod range, so it is kept;
    // DO_ONCE burns one GUID and allocates the visible copy GUID.
    assert_eq!(dialog.form().text("$IMENUNAME"), "Chain Binary");
    assert_eq!(dialog.cguid(), "1400000002");
    assert_eq!(dialog.names().text_for_id("1400000002"), "Chain Binary");
    // Binary layout visible after load.
    for t in 1..=8 {
        assert!(dialog.form().is_visible_var(&format!("$TIER3[{t}]")));
    }
    assert!(dialog.form().is_visible_var("$TIER0[1]"));
    assert!(has_bitmap(dialog.form().hwnd_by_var("$TIER3[1]").unwrap()));
    assert!(has_bitmap(dialog.form().hwnd_by_var("$TIER0[1]").unwrap()));
    // Icon entry was reconstructed from the wrapper IconFilename.
    assert!(
        dialog.icons().raw(dialog.cguid()).is_some_and(|raw| raw
            .replace('\\', "/")
            .ends_with("data/modgraphics/icons/chain.png")),
        "{:?}",
        dialog.icons().raw(dialog.cguid())
    );

    // Tier editing: right click (context menu) clears a slot; ctrl+click
    // clears; plain click shows the QUICKLOAD notice; set_tier_guid restores.
    let tier3_1 = dialog.form().hwnd_by_var("$TIER3[1]").unwrap();
    dialog.handle_event(context_menu_event(dialog.form(), tier3_1));
    assert_eq!(dialog.slots().tier3[0], "");
    assert!(has_bitmap(tier3_1), "fallback bitmap still installed");
    dialog.click_tier(1, 1, true, false);
    assert_eq!(dialog.slots().tier1[0], "");
    dialog.test_set_picker_cancel();
    let event = click_event(dialog.form(), "$TIER2[1]");
    dialog.handle_event(event);
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.slots().tier2[0], "1010201");
    assert!(dialog.set_tier_guid(3, 1, "1010301"));
    assert!(dialog.set_tier_guid(1, 1, "1010101"));
    assert_eq!(dialog.slots().tier3[0], "1010301");
    // Tier 0 only supports slot 1.
    assert!(dialog.set_tier_guid(0, 1, "1010000"));
    assert!(!dialog.set_tier_guid(0, 2, "1010000"));

    // Rename via prompt ("Menu Name", default = current caption).
    dialog.handle_event(click_event(dialog.form(), "$IMENUNAME"));
    assert!(dialog.has_nested_dialog());
    assert_eq!(
        dialog.prompt_form().unwrap().text("$DUSERINPUT"),
        "Chain Binary"
    );
    dialog
        .prompt_form()
        .unwrap()
        .set_text("$DUSERINPUT", "My Chain");
    dialog.handle_event(key_event(13));
    assert_eq!(dialog.form().text("$IMENUNAME"), "My Chain");
    let cguid = dialog.cguid().to_owned();

    // $BTSAVE: validate + new_prodchain_write_file + reload + "Success.".
    dialog.handle_event(click_event(dialog.form(), "$BTSAVE"));
    assert_eq!(dialog.take_notice().as_deref(), Some("Success."));
    let report = dialog.last_write_report().expect("write report");
    assert_eq!(report.id, cguid);
    assert_eq!(report.clean_name, "my_chain");
    assert!(report.per_asset_file.is_file());
    assert!(report.t_all_file.is_file());
    assert_eq!(report.language_files, 11);
    assert_eq!(report.asset_modops_removed, 0);
    assert_eq!(report.trigger_modops_removed, 0);
    assert_eq!(
        report.trigger_modops_merged, 1,
        "OUTPUTTRIGGERS fragment merged into the chain aggregate"
    );
    let aggregate_xml = read(&aggregate);
    assert!(modtool_gui::packaging::validate_export_modops(&aggregate_xml).is_ok());
    // Backend fix: <Building> precedes <Tier1> in the generated chain asset.
    let building_pos = aggregate_xml
        .find("<Building>1010000</Building>")
        .expect("building");
    let tier1_pos = aggregate_xml.find("<Tier1>").expect("tier1");
    assert!(building_pos < tier1_pos, "Building must precede Tier1");
    let doc = parse_document(&aggregate);
    let ops = modops(&doc);
    assert_eq!(
        ops.len(),
        2,
        "ProductionChain ModOp + merged OUTPUTTRIGGERS ModOp"
    );
    let asset = doc.descendants_named(ops[0], "Asset").next().unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some(cguid.as_str())
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "ProductionChain", "Building"]).as_deref(),
        Some("1010000")
    );
    let tier1 = doc
        .find_path(asset, &["Values", "ProductionChain", "Tier1"])
        .expect("Tier1");
    assert_eq!(doc.children_named(tier1, "Item").count(), 2);
    let tier2_items: Vec<_> = doc
        .children_named(tier1, "Item")
        .flat_map(|item| doc.children_named(item, "Tier2").collect::<Vec<_>>())
        .collect();
    assert_eq!(tier2_items.len(), 2);
    for tier2 in tier2_items {
        assert_eq!(doc.children_named(tier2, "Item").count(), 2);
    }
    let tier3_count = doc.descendants_named(asset, "Tier3").count();
    assert_eq!(tier3_count, 4, "four Tier2 items each carry a Tier3");
    // The merged OUTPUTTRIGGERS ModOp follows the chain ModOp and carries
    // the always-true unlock/hide of the chain GUID, the TEXTFORID comment
    // and the AdditionalParticipants footer.
    let trigger_op = ops[1];
    let trigger_guid = assert_chain_trigger_modop(&doc, trigger_op, &cguid);
    assert!(
        aggregate_xml.contains("<!-- My Chain -->"),
        "TEXTFORID($GUID) comment: {aggregate_xml}"
    );
    assert!(
        dialog.context().used_guids.contains(&trigger_guid),
        "trigger GUID comes from GETFREEGUID and is recorded as used"
    );
    let per_asset_xml = read(&report.per_asset_file);
    assert!(
        !per_asset_xml.contains("<Template>Trigger</Template>"),
        "OUTPUTTRIGGERS merges into the aggregate only (MERGEXML target)"
    );
    // Texts + notes: the old "OUTPUTTRIGGERS is not ported" notice is gone.
    let english = read(
        &layout
            .custom_text_dir(CustomAssetKind::Chain)
            .join("texts_english.xml"),
    );
    assert!(english.contains(&format!("<GUID>{cguid}</GUID>")));
    assert!(english.contains("<Text>My Chain</Text>"));
    let notes = dialog.take_notes();
    assert!(
        notes
            .iter()
            .all(|note| !note.contains("OUTPUTTRIGGERS") && !note.contains("not ported")),
        "{notes:?}"
    );
    assert!(
        notes.iter().all(|note| !note.contains("error")),
        "{notes:?}"
    );
    // Save-As helper: validated ModOps XML for the current chain asset.
    let current_xml = dialog.current_modops_xml().expect("current chain ModOps");
    assert!(modtool_gui::packaging::validate_export_modops(&current_xml).is_ok());
    let saved_as = temp_path.join("chain-export.xml");
    dialog
        .save_modops_as(&saved_as)
        .expect("save current chain ModOps");
    assert_eq!(read(&saved_as), current_xml);
    let saved_doc = parse_document(&saved_as);
    assert_eq!(modops(&saved_doc).len(), 1);
    assert!(read(&saved_as).contains("<Tier1>"));
    assert_eq!(dialog.custom_mods().len(), 1);
    assert_eq!(
        dialog.form().listview_cells("$LNEWMENUS", 0, 3),
        vec!["My Chain".to_owned(), cguid.clone(), "0Chains".to_owned()]
    );
    // Saved but not inserted yet: no `UARR` ModOp → no row colour.
    assert_eq!(dialog.form().listview_row_color("$LNEWMENUS", 0), None);
    assert!(!dialog.form().is_enabled_var("$BTMENUDEL"));
    assert!(!dialog.form().is_enabled_var("$BTMENUSAVE"));

    // Select row 0: states refresh; SAVE stays disabled until the chain is
    // inserted into a host menu.
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.handle_event(notify_event(dialog.form(), "$LNEWMENUS", -2));
    assert!(dialog.form().is_enabled_var("$BTMENUDEL"));
    assert!(dialog.form().is_enabled_var("$BTMENUUNHOOK"));
    assert!(!dialog.form().is_enabled_var("$BTMENUSAVE"));

    // Insert the chain via the backend (host 25000189) → MENUINUSE true.
    let slots = dialog.slots().clone();
    let icons = dialog.icons().clone();
    let write = NewProdChainWrite {
        id: &cguid,
        name: "My Chain",
        insert_menu: Some("25000189"),
        position_id: "1010101",
        fallback_position: 2,
        insert_mode: InsertMode::Before,
        slots: &slots,
        triggers_xml: None,
    };
    let insert_report = insert_new_prodchain(&layout, &write, &icons).expect("insert backend");
    assert!(insert_report.t_all_written);
    dialog.reload_custom_mods();
    // Inserted into a host menu → COLORCTRL row colour.
    assert_eq!(
        dialog.form().listview_row_color("$LNEWMENUS", 0),
        Some(COLOR_MODCOLOR)
    );
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    assert!(dialog.form().is_enabled_var("$BTMENUSAVE"));

    // $BTMENUSAVE: prompt "Mod name", default "<name> ProdChain".
    dialog.handle_event(click_event(dialog.form(), "$BTMENUSAVE"));
    assert_eq!(
        dialog.prompt_form().unwrap().text("$DUSERINPUT"),
        "My Chain ProdChain"
    );
    dialog
        .prompt_form()
        .unwrap()
        .set_text("$DUSERINPUT", "Chain Export");
    dialog.handle_event(key_event(13));
    assert_eq!(dialog.take_notice().as_deref(), Some("Success."));
    let exported_assets = layout
        .mods_root
        .join("_chain_export")
        .join("data/config/export/main/asset/assets.xml");
    let exported_xml = read(&exported_assets);
    assert!(modtool_gui::packaging::validate_export_modops(&exported_xml).is_ok());
    let exported_doc = parse_document(&exported_assets);
    assert_eq!(modops(&exported_doc).len(), 2, "asset + insertion ModOp");
    assert!(exported_xml.contains(&format!("<GUID>{cguid}</GUID>")));
    assert!(exported_xml.contains(&format!("<Building>{cguid}</Building>")));
    assert_eq!(
        read(&layout.mods_root.join("_chain_export").join("modtool.tag")),
        "[ModTool]\nProdChain\n"
    );
    assert!(
        app_dir
            .join("new_mods/_chain_export/data/config/export/main/asset/assets.xml")
            .is_file()
    );
    let notes = dialog.take_notes();
    assert!(
        notes.iter().any(|note| note.contains("does not call")
            && note.contains("package_mod")
            && note.contains("CREATEMOD")),
        "{notes:?}"
    );

    // $BTMENUUNHOOK (76418–76432 → UNHOOKMENU 75597–75656): opens the F09
    // QUICKCHOICE host-menu picker listing 25000189; checking it and pressing
    // OK removes the insertion, reloads the CHAIN list (fixed NEWMENU_GETMODS
    // bug) and notices.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(dialog.has_nested_dialog(), "QUICKCHOICE opens");
    assert!(!dialog.form().is_enabled());
    let handles = {
        let choice = dialog.choice_dialog().expect("QUICKCHOICE open");
        assert_eq!(choice.form.text("$QTITLE0"), UNHOOK_CHOICE_TITLE0);
        assert_eq!(
            choice.form.text("$QTITLE1"),
            translate(Lang::English, "Choose")
        );
        assert_eq!(choice.form.listview_count("$QPICKLIST2"), 1);
        assert_eq!(
            choice.form.listview_cells("$QPICKLIST2", 0, 2),
            vec![dialog.context().text("25000189"), "25000189".to_owned()]
        );
        let handles = choice_handles(choice);
        choice.form.listview_set_checked("$QPICKLIST2", 0, true);
        handles
    };
    dialog.handle_event(choice_list_notify(&handles));
    assert!(!dialog.handle_event(choice_click(&handles, handles.ok_id)));
    assert!(!dialog.has_nested_dialog());
    assert!(dialog.form().is_enabled());
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("Production chain unhooked from menus.")
    );
    assert!(dialog.has_changed());
    let doc = parse_document(&aggregate);
    assert_eq!(modops(&doc).len(), 1, "asset ModOp only");
    assert_eq!(insertion_count(&aggregate, &cguid), 0);
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 1);
    assert_eq!(dialog.form().listview_row_color("$LNEWMENUS", 0), None);
    assert_eq!(dialog.custom_mods()[0].folder, "0Chains");
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    assert!(!dialog.form().is_enabled_var("$BTMENUSAVE"));

    // $BTMENUDEL: asset + trigger references + GUI texts removed.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUDEL"));
    let doc = parse_document(&aggregate);
    assert!(modops(&doc).is_empty());
    let english = read(
        &layout
            .custom_text_dir(CustomAssetKind::Chain)
            .join("texts_english.xml"),
    );
    assert!(!english.contains(&format!("<GUID>{cguid}</GUID>")));
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 0);
    assert!(dialog.has_changed());

    // $BTMENUKILL: Yes removes the whole `_0Chains` folder and finishes.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUKILL"));
    assert!(dialog.has_nested_dialog());
    dialog.handle_event(key_event(u32::from(b'Y')));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewProdChainOutcome::Killed);
    assert!(dialog.needs_refresh());
    assert!(!layout.custom_mod_dir(CustomAssetKind::Chain).exists());
    let _ = temp;
}

#[test]
fn f59_unhook_quickchoice_multi_menu_selection() {
    let res = resources();
    let (temp, mut ctx, _app_dir) = temp_ctx(&res, Lang::English);
    prepare_chains(temp.path(), &mut ctx);
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Chain);
    let options = NewProdChainOptions {
        new: true,
        ..Default::default()
    };
    let mut dialog =
        NewProdChainDialog::open(&res, Lang::English, ctx, options).expect("F59 opens");
    rename_via_prompt_chain(&mut dialog, "Hosted Chain");
    assert!(dialog.set_tier_guid(0, 1, "1010000"));
    assert!(dialog.save_to_custom());
    let _ = dialog.take_notice();
    let _ = dialog.take_notes();
    let cguid = dialog.cguid().to_owned();
    assert_eq!(insertion_count(&aggregate, &cguid), 0);
    let asset_ops_before = modops(&parse_document(&aggregate)).len();
    assert_eq!(
        asset_ops_before, 2,
        "chain asset ModOp + OUTPUTTRIGGERS ModOp"
    );

    // Not inserted anywhere: `UNHOOKMENU` 75652–75654 notice, no picker.
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(!dialog.has_nested_dialog());
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("This submenu is currently not in use")
    );
    assert!(!dialog.has_changed());

    // Insert the chain into two host menus; check both rows of the picker.
    append_aggregate_modops(
        &aggregate,
        &format!(
            "{}{}",
            insertion_modop_xml("25000189", &cguid),
            insertion_modop_xml("25000190", &cguid)
        ),
    );
    dialog.reload_custom_mods();
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(dialog.has_nested_dialog());
    assert!(!dialog.form().is_enabled());
    let handles = {
        let choice = dialog.choice_dialog().expect("QUICKCHOICE open");
        assert_eq!(choice.form.text("$QTITLE0"), UNHOOK_CHOICE_TITLE0);
        assert_eq!(
            choice.form.text("$QTITLE1"),
            translate(Lang::English, "Choose")
        );
        assert_eq!(choice.form.listview_count("$QPICKLIST2"), 2);
        let mut guids = Vec::new();
        for row in 0..2 {
            let guid = choice.form.listview_cell("$QPICKLIST2", row, 1);
            assert_eq!(
                choice.form.listview_cell("$QPICKLIST2", row, 0),
                dialog.context().text(&guid)
            );
            choice.form.listview_set_checked("$QPICKLIST2", row, true);
            guids.push(guid);
        }
        guids.sort();
        assert_eq!(guids, vec!["25000189".to_owned(), "25000190".to_owned()]);
        choice_handles(choice)
    };
    dialog.handle_event(choice_list_notify(&handles));
    assert!(!dialog.handle_event(choice_click(&handles, handles.ok_id)));
    assert!(!dialog.has_nested_dialog());
    assert!(dialog.form().is_enabled());
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("Production chain unhooked from menus.")
    );
    assert!(dialog.has_changed());
    assert_eq!(insertion_count(&aggregate, &cguid), 0);
    let doc = parse_document(&aggregate);
    assert_eq!(
        modops(&doc).len(),
        asset_ops_before,
        "both insertion ModOps removed, chain asset + trigger ModOp kept"
    );

    // Seam cancel and seam result on a re-inserted chain.
    append_aggregate_modops(&aggregate, &insertion_modop_xml("25000189", &cguid));
    dialog.reload_custom_mods();
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog.refresh_action_buttons();
    dialog.test_set_choice_cancel();
    dialog.handle_event(click_event(dialog.form(), "$BTMENUUNHOOK"));
    assert!(!dialog.has_nested_dialog());
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(insertion_count(&aggregate, &cguid), 1);
    dialog.test_set_choice_result("25000189");
    assert!(dialog.unhook_selected());
    assert_eq!(
        dialog.take_notice().as_deref(),
        Some("Production chain unhooked from menus.")
    );
    assert_eq!(insertion_count(&aggregate, &cguid), 0);
}

#[test]
fn f59_ternary_roundtrip_insert_and_no_guid() {
    let res = resources();
    let (temp, mut ctx, _app_dir) = temp_ctx(&res, Lang::English);
    prepare_chains(temp.path(), &mut ctx);
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Chain);

    // NEW = 1 with a ternary host item → ternary layout; fill 1/3/6 slots.
    let options = NewProdChainOptions {
        new: true,
        host_item: "1400000501".to_owned(),
        ..Default::default()
    };
    let mut dialog =
        NewProdChainDialog::open(&res, Lang::English, ctx.clone(), options).expect("F59 opens");
    assert_eq!(dialog.chain_mode(), ChainMode::Ternary);
    assert!(dialog.set_tier_guid(0, 1, "1010000"));
    for t in 1..=3 {
        assert!(dialog.set_tier_guid(1, t, &format!("{}", 1010100 + t)));
    }
    for t in 1..=6 {
        assert!(dialog.set_tier_guid(2, t, &format!("{}", 1010200 + t)));
    }
    let saved_guid = dialog.cguid().to_owned();
    assert!(dialog.save_to_custom());
    assert_eq!(dialog.take_notice().as_deref(), Some("Success."));
    let agg_xml = read(&aggregate);
    assert!(!agg_xml.contains("<Tier3>"), "ternary chain has no Tier3");
    assert!(modtool_gui::packaging::validate_export_modops(&agg_xml).is_ok());
    let saved_doc = parse_document(&aggregate);
    let saved_asset = saved_doc
        .descendants_named(saved_doc.root(), "Asset")
        .find(|asset| {
            path_text(&saved_doc, *asset, &["Values", "Standard", "GUID"]).as_deref()
                == Some(saved_guid.as_str())
        })
        .expect("saved ternary asset");
    let saved_tier1 = saved_doc
        .find_path(saved_asset, &["Values", "ProductionChain", "Tier1"])
        .expect("Tier1");
    let saved_tier1_items: Vec<_> = saved_doc.children_named(saved_tier1, "Item").collect();
    assert_eq!(saved_tier1_items.len(), 3);
    let mut saved_tier2_total = 0;
    for (index, item) in saved_tier1_items.iter().enumerate() {
        assert_eq!(
            saved_doc.child_text(*item, "Building").as_deref(),
            Some(format!("{}", 1010101 + index).as_str())
        );
        let tier2 = saved_doc.child(*item, "Tier2").expect("Tier2");
        saved_tier2_total += saved_doc.children_named(tier2, "Item").count();
    }
    assert_eq!(saved_tier2_total, 6);
    let _ = dialog.take_notes();

    // Round-trip NEW = 0 loading the saved ternary chain from `_tAll`.
    let mut ctx2 = ctx.clone();
    ctx2.used_guids.push(saved_guid.clone());
    let options = NewProdChainOptions {
        new: false,
        force_guid: Some(saved_guid.clone()),
        ..Default::default()
    };
    let round =
        NewProdChainDialog::open(&res, Lang::English, ctx2, options).expect("F59 round-trip");
    assert!(!round.is_finished());
    assert_eq!(round.chain_mode(), ChainMode::Ternary);
    assert_eq!(round.slots().tier0, "1010000");
    assert_eq!(
        slot_strs(&round.slots().tier1[..3]),
        vec!["1010101", "1010102", "1010103"]
    );
    assert_eq!(
        slot_strs(&round.slots().tier2[..6]),
        vec![
            "1010201", "1010202", "1010203", "1010204", "1010205", "1010206"
        ]
    );
    // Ternary layout buttons visible after load.
    for t in 1..=3 {
        assert!(round.form().is_visible_var(&format!("$TIER1[{t}]")));
        assert_client_rect(
            round.form(),
            &format!("$TIER1[{t}]"),
            (257, 144 + 80 * (t - 1), 48, 48),
        );
    }
    for t in 1..=6 {
        assert!(round.form().is_visible_var(&format!("$TIER2[{t}]")));
    }
    assert!(!round.form().is_visible_var("$TIER3[1]"));
    // Mod-range GUID kept then DO_ONCE allocates a new visible GUID.
    assert_ne!(round.cguid(), saved_guid);
    assert_eq!(round.form().text("$IMENUNAME"), "New menu");

    // Insert a renamed chain: the rename prompt updates $ODICTIONARY, so
    // $BTINSERT keeps the GUID (same as the source), writes asset + insertion
    // ModOp, validates and closes with Inserted.
    let mut ctx3 = ctx.clone();
    ctx3.used_guids.clear();
    ctx3.used_guids.push(saved_guid.clone());
    let options = NewProdChainOptions {
        new: true,
        host_menu: "25000189".to_owned(),
        host_item: "1010101".to_owned(),
        fallback_position: 7,
        insert_mode: InsertMode::Replace,
        ..Default::default()
    };
    let mut insert =
        NewProdChainDialog::open(&res, Lang::English, ctx3, options).expect("F59 opens");
    assert_eq!(insert.chain_mode(), ChainMode::Binary);
    assert!(insert.set_tier_guid(0, 1, "1010000"));
    assert!(insert.set_tier_guid(1, 1, "1010101"));
    rename_via_prompt_chain(&mut insert, "Inserted Chain");
    assert_eq!(insert.names().get(insert.cguid()), Some("Inserted Chain"));
    let before_guid = insert.cguid().to_owned();
    assert_ne!(before_guid, saved_guid);
    // A display name that differs from DICTITEM($ODICTIONARY) makes
    // $BTINSERT allocate a fresh GUID.
    insert.form().set_text("$IMENUNAME", "Direct Chain");
    insert.handle_event(click_event(insert.form(), "$BTINSERT"));
    assert!(insert.is_finished());
    assert_eq!(insert.outcome(), NewProdChainOutcome::Inserted);
    assert!(insert.needs_refresh());
    let new_guid = insert.cguid().to_owned();
    assert_ne!(new_guid, before_guid);
    assert_eq!(guid_num(&new_guid), guid_num(&before_guid) + 1);
    assert_eq!(insert.names().get(&new_guid), Some("Direct Chain"));
    let report = insert.last_write_report().expect("report");
    assert_eq!(report.id, new_guid);
    assert_eq!(report.clean_name, "direct_chain");
    assert!(report.t_all_written);
    assert!(report.per_asset_file.is_file());
    assert!(report.t_all_file.is_file());
    assert_eq!(report.trigger_modops_merged, 1);
    assert_eq!(report.trigger_modops_removed, 0);
    let agg_xml = read(&aggregate);
    assert!(modtool_gui::packaging::validate_export_modops(&agg_xml).is_ok());
    let doc = parse_document(&aggregate);
    let ops = modops(&doc);
    assert_eq!(
        ops.len(),
        5,
        "saved asset + saved trigger + inserted asset + insertion + new trigger"
    );
    let insertion = ops
        .iter()
        .copied()
        .find(|op| doc.attr(*op, "Path").is_some())
        .expect("insertion ModOp");
    assert_eq!(doc.attr(insertion, "Type").as_deref(), Some("Replace"));
    assert_eq!(doc.attr(insertion, "GUID").as_deref(), Some("25000189"));
    let path = doc.attr(insertion, "Path").unwrap_or_default().into_owned();
    assert!(path.contains("Building=1010101"), "{path}");
    assert!(path.contains("position()=7"), "{path}");
    assert_eq!(
        doc.child_elements(insertion)
            .find(|node| doc.name(*node) == Some("Item"))
            .and_then(|item| doc.child_text(item, "Building"))
            .as_deref(),
        Some(new_guid.as_str())
    );
    // The fresh trigger is merged after the chain asset and insertion.
    let trigger_op = *ops.last().unwrap();
    let trigger_guid = assert_chain_trigger_modop(&doc, trigger_op, &new_guid);
    assert!(insert.context().used_guids.contains(&trigger_guid));
    assert!(
        agg_xml.contains("<!-- Direct Chain -->"),
        "TEXTFORID($GUID) comment: {agg_xml}"
    );
    let notes = insert.take_notes();
    assert!(
        notes
            .iter()
            .all(|note| !note.contains("OUTPUTTRIGGERS") && !note.contains("not ported")),
        "{notes:?}"
    );

    // NEW = 0 with a missing forced chain GUID: "Export mod first.".
    let options = NewProdChainOptions {
        new: false,
        force_guid: Some("999999999".to_owned()),
        ..Default::default()
    };
    let mut missing =
        NewProdChainDialog::open(&res, Lang::English, ctx, options).expect("F59 opens");
    assert!(missing.is_finished());
    assert_eq!(missing.outcome(), NewProdChainOutcome::NoGuid);
    assert_eq!(missing.take_notice().as_deref(), Some("Export mod first."));
    assert!(!missing.needs_refresh());
    let _ = temp;
}

#[test]
fn f59_real_chains_modes_german_and_close() {
    let res = resources();
    // Real shipped production chains (skipped gracefully when absent).
    let real_ctx = BuildMenuContext::from_resources(&res, Lang::English);
    let chain_dir = real_ctx.layout.production_chain_dir();
    let binary_asset = chain_dir.join("112709 [Bretter].xml");
    let ternary_asset = chain_dir.join("137596 [Spielwaren].xml");
    let temp = tempfile::tempdir().expect("tempdir");
    if binary_asset.is_file() {
        let mut ctx = real_ctx.clone();
        ctx.layout = BuildMenuLayout::new(temp.path().join("app"), temp.path().join("mods"));
        ctx.modgraphics_dir = temp.path().join("app/modgraphics");
        ctx.used_guids.clear();
        let options = NewProdChainOptions {
            new: false,
            force_guid: Some("112709".to_owned()),
            ..Default::default()
        };
        let dialog =
            NewProdChainDialog::open(&res, Lang::English, ctx, options).expect("real F59 opens");
        assert_eq!(dialog.chain_mode(), ChainMode::Binary);
        assert_eq!(dialog.slots().tier0, "114704");
        assert_eq!(dialog.slots().tier1[0], "114703");
        assert!(dialog.slots().tier1[1].is_empty());
        for t in 1..=8 {
            assert!(dialog.form().is_visible_var(&format!("$TIER3[{t}]")));
        }
    }
    if ternary_asset.is_file() {
        let mut ctx = real_ctx.clone();
        ctx.layout = BuildMenuLayout::new(temp.path().join("app2"), temp.path().join("mods2"));
        ctx.modgraphics_dir = temp.path().join("app2/modgraphics");
        ctx.used_guids.clear();
        let options = NewProdChainOptions {
            new: true,
            host_item: "137596".to_owned(),
            ..Default::default()
        };
        let dialog =
            NewProdChainDialog::open(&res, Lang::English, ctx, options).expect("real F59 opens");
        assert_eq!(dialog.chain_mode(), ChainMode::Ternary);
        assert!(!dialog.form().is_visible_var("$TIER3[1]"));
        assert!(dialog.form().is_visible_var("$TIER1[3]"));
        assert!(dialog.form().is_visible_var("$TIER2[6]"));
    }

    // German labels + save notice + Escape / window close.
    let (_temp2, mut ctx, _app_dir) = temp_ctx(&res, Lang::German);
    prepare_chains(_temp2.path(), &mut ctx);
    let options = NewProdChainOptions {
        new: true,
        ..Default::default()
    };
    let mut dialog = NewProdChainDialog::open(&res, Lang::German, ctx.clone(), options.clone())
        .expect("F59 opens (DE)");
    assert_eq!(dialog.form().text("$BTINSERT"), "Dieses einfügen");
    assert_eq!(dialog.form().text("$BTCLOSE"), "Schließen");
    assert_eq!(dialog.form().text("$BTSAVE"), "Sichern");
    assert_eq!(dialog.form().text("$IMENUNAME"), "Neues Menü");
    assert!(dialog.set_tier_guid(0, 1, "1010000"));
    assert!(dialog.save_to_custom());
    assert_eq!(dialog.take_notice().as_deref(), Some("Erfolg."));
    let report = dialog.last_write_report().expect("report");
    assert_eq!(report.clean_name, "neues_menue");
    assert_eq!(
        dialog.form().listview_cells("$LNEWMENUS", 0, 3),
        vec![
            "Neues Menü".to_owned(),
            "1400000002".to_owned(),
            "0Chains".to_owned()
        ]
    );
    // F59 messages text.
    dialog.handle_event(click_event(dialog.form(), "$BTMENUKILL"));
    assert!(dialog.yesno_dialog().is_some());
    dialog.handle_event(key_event(27)); // Escape cancels the confirmation
    assert!(!dialog.has_nested_dialog());
    assert!(!dialog.is_finished());
    // Escape closes the dialog; window close box on a fresh dialog.
    assert!(dialog.handle_event(key_event(27)));
    assert_eq!(dialog.outcome(), NewProdChainOutcome::Closed);
    let mut ctx2 = ctx;
    ctx2.used_guids.clear();
    let mut dialog =
        NewProdChainDialog::open(&res, Lang::German, ctx2, options).expect("F59 opens");
    assert!(dialog.handle_event(close_event(dialog.form())));
    assert!(dialog.is_finished());
}

#[test]
fn f59_export_includes_trigger_reference_modops() {
    let res = resources();
    let (_temp, ctx, _app_dir) = temp_ctx(&res, Lang::English);
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Chain);
    let options = NewProdChainOptions {
        new: true,
        ..Default::default()
    };
    let mut dialog =
        NewProdChainDialog::open(&res, Lang::English, ctx, options).expect("F59 opens");
    assert!(dialog.set_tier_guid(0, 1, "1010000"));
    assert!(dialog.save_to_custom());
    let _ = dialog.take_notice();
    let _ = dialog.take_notes();
    let cguid = dialog.cguid().to_owned();
    // Append a trigger UnhideAssets ModOp that references the chain and an
    // unrelated trigger ModOp (F59 $BTMENUSAVE watchdog XPaths 76371–76383).
    let trigger_modops = format!(
        r#"<ModOp Type="addnextsibling" GUID="130248"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000099</GUID></Standard><Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnhideAssets><Item><Asset>{cguid}</Asset></Item></UnhideAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger></Values></Asset></ModOp><ModOp Type="addnextsibling" GUID="130248"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000098</GUID></Standard></Values></Asset></ModOp>"#
    );
    let xml = read(&aggregate).replace("</ModOps>", &format!("{trigger_modops}</ModOps>"));
    write_file(&aggregate, &xml);
    dialog.reload_custom_mods();
    assert_eq!(dialog.form().listview_count("$LNEWMENUS"), 1);
    dialog.form().listview_select("$LNEWMENUS", 0);
    dialog
        .export_selected_to_mod("Trig Export")
        .expect("export");
    let exported_path = layout
        .mods_root
        .join("_trig_export")
        .join("data/config/export/main/asset/assets.xml");
    let exported = read(&exported_path);
    assert!(modtool_gui::packaging::validate_export_modops(&exported).is_ok());
    assert!(exported.contains(&format!("<Asset>{cguid}</Asset>")));
    assert!(exported.contains("<GUID>1400000099</GUID>"));
    assert!(
        !exported.contains("1400000098"),
        "unrelated trigger ModOp must not be exported"
    );
    let doc = parse_document(&exported_path);
    // The saved chain carries the OUTPUTTRIGGERS ModOp generated by
    // $BTSAVE in addition to the appended trigger reference.
    assert_eq!(
        modops(&doc).len(),
        3,
        "asset ModOp + generated OUTPUTTRIGGERS ModOp + appended trigger reference"
    );
    let generated = modops(&doc)
        .into_iter()
        .find(|op| {
            path_text(
                &doc,
                *op,
                &["Asset", "Values", "Trigger", "TriggerCondition", "Template"],
            )
            .as_deref()
                == Some("ConditionAlwaysTrue")
        })
        .expect("generated always-true trigger exported with the chain");
    assert_chain_trigger_modop(&doc, generated, &cguid);
    assert_eq!(
        read(&layout.mods_root.join("_trig_export").join("modtool.tag")),
        "[ModTool]\nProdChain\n"
    );
}

#[test]
fn f59_outputtriggers_generate_merge_and_remove_stale() {
    let res = resources();
    let (temp, mut ctx, app_dir) = temp_ctx(&res, Lang::English);
    prepare_chains(temp.path(), &mut ctx);
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Chain);
    assert!(layout.app_dir.starts_with(temp.path()));
    assert!(layout.mods_root.starts_with(temp.path()));
    assert!(aggregate.starts_with(temp.path()));
    if let Some(editor_files) = res.editor_files.as_ref() {
        assert!(!layout.mods_root.starts_with(editor_files));
        assert!(!layout.app_dir.starts_with(editor_files));
    }
    let _ = app_dir;

    // ---- $BTSAVE (NEWPRODCHAINWRITEFILE 76518–76547) ----
    let options = NewProdChainOptions {
        new: true,
        ..Default::default()
    };
    let mut dialog =
        NewProdChainDialog::open(&res, Lang::English, ctx.clone(), options).expect("F59 opens");
    let cguid = dialog.cguid().to_owned();
    assert!(dialog.set_tier_guid(0, 1, "1010000"));
    // Rename so TEXTFORID($ID) resolves to a dictionary name.
    dialog.handle_event(click_event(dialog.form(), "$IMENUNAME"));
    dialog
        .prompt_form()
        .unwrap()
        .set_text("$DUSERINPUT", "Trigger Chain");
    dialog.handle_event(key_event(13));
    assert_eq!(dialog.form().text("$IMENUNAME"), "Trigger Chain");

    // Stale aggregate: an old chain definition for the GUID, trigger ModOps
    // referencing it from UnhideAssets (1400000901) and UnlockAssets
    // (1400000902), plus an unrelated trigger (1400000903) that must survive.
    let stale_xml = format!(
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>{cguid}</GUID><Name>Old Chain</Name></Standard><ProductionChain><Building>400</Building></ProductionChain></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="130248"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000901</GUID></Standard><Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnhideAssets><Item><Asset>{cguid}</Asset></Item></UnhideAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="130248"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000902</GUID></Standard><Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnlockAssets><Item><Asset>{cguid}</Asset></Item></UnlockAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="130248"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000903</GUID></Standard><Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnhideAssets><Item><Asset>1400000500</Asset></Item></UnhideAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger></Values></Asset></ModOp>
</ModOps>"#
    );
    write_file(&aggregate, &stale_xml);

    dialog.handle_event(click_event(dialog.form(), "$BTSAVE"));
    assert_eq!(dialog.take_notice().as_deref(), Some("Success."));
    let report = dialog.last_write_report().expect("write report").clone();
    assert_eq!(report.id, cguid);
    assert_eq!(report.asset_modops_removed, 1, "stale chain ModOp removed");
    assert_eq!(
        report.trigger_modops_removed, 2,
        "stale Unhide/Unlock trigger ModOps removed"
    );
    assert_eq!(report.trigger_modops_merged, 1, "OUTPUTTRIGGERS merged");
    let notes = dialog.take_notes();
    assert!(
        notes
            .iter()
            .all(|note| !note.contains("OUTPUTTRIGGERS") && !note.contains("not ported")),
        "{notes:?}"
    );
    let xml = read(&aggregate);
    assert!(modtool_gui::packaging::validate_export_modops(&xml).is_ok());
    assert!(!xml.contains("1400000901"), "stale unhide trigger removed");
    assert!(!xml.contains("1400000902"), "stale unlock trigger removed");
    assert!(xml.contains("1400000903"), "unrelated trigger kept");
    assert!(
        !xml.contains("<Name>Old Chain</Name>"),
        "stale chain replaced"
    );
    assert!(
        xml.contains("<!-- Trigger Chain -->"),
        "TEXTFORID($ID) comment: {xml}"
    );
    let doc = parse_document(&aggregate);
    let ops = modops(&doc);
    assert_eq!(
        ops.len(),
        3,
        "unrelated trigger + new chain ModOp + merged trigger ModOp"
    );
    let chain_op = ops[1];
    assert_eq!(
        path_text(&doc, chain_op, &["Asset", "Template"]).as_deref(),
        Some("ProductionChain")
    );
    assert_eq!(
        path_text(&doc, chain_op, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some(cguid.as_str())
    );
    assert_eq!(
        path_text(
            &doc,
            chain_op,
            &["Asset", "Values", "ProductionChain", "Building"]
        )
        .as_deref(),
        Some("1010000")
    );
    // MERGEXML appended the trigger after the chain ModOp.
    let trigger_op = ops[2];
    let trigger_guid = assert_chain_trigger_modop(&doc, trigger_op, &cguid);
    assert!(
        dialog.context().used_guids.contains(&trigger_guid),
        "GETFREEGUID($G_BASEGUID) allocated and recorded the trigger GUID"
    );
    let per_asset = read(&report.per_asset_file);
    assert!(!per_asset.contains("<Template>Trigger</Template>"));
    assert!(!read(&report.t_all_file).contains("<Template>Trigger</Template>"));

    // ---- $BTINSERT (BTINSERT 76468–76493 → NEWPRODCHAINWRITEFILE) ----
    // Continue from the first dialog's context so the trigger GUID allocated
    // by $BTSAVE stays reserved for the shared GETFREEGUID used-GUID list.
    let ctx2 = dialog.context().clone();
    let options = NewProdChainOptions {
        new: true,
        host_menu: "25000189".to_owned(),
        host_item: "1010101".to_owned(),
        fallback_position: 7,
        insert_mode: InsertMode::Replace,
        ..Default::default()
    };
    let mut insert =
        NewProdChainDialog::open(&res, Lang::English, ctx2, options).expect("F59 opens");
    let new_guid = insert.cguid().to_owned();
    assert_ne!(new_guid, cguid);
    assert_ne!(new_guid, trigger_guid);
    assert!(insert.set_tier_guid(0, 1, "1010000"));
    // Append a stale trigger referencing the GUID being inserted: the
    // backend XPath cleanup must remove it before merging the fresh trigger.
    let before = read(&aggregate);
    let stale_trigger = format!(
        r#"<ModOp Type="addnextsibling" GUID="130248"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000904</GUID></Standard><Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnlockAssets><Item><Asset>{new_guid}</Asset></Item></UnlockAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger></Values></Asset></ModOp>"#
    );
    write_file(
        &aggregate,
        &before.replace("</ModOps>", &format!("{stale_trigger}</ModOps>")),
    );

    insert.handle_event(click_event(insert.form(), "$BTINSERT"));
    assert!(insert.is_finished());
    assert_eq!(insert.outcome(), NewProdChainOutcome::Inserted);
    let report = insert.last_write_report().expect("insert report").clone();
    assert_eq!(report.id, new_guid);
    assert!(report.t_all_written);
    assert_eq!(report.asset_modops_removed, 0);
    assert_eq!(
        report.trigger_modops_removed, 1,
        "stale trigger for the inserted chain GUID removed"
    );
    assert_eq!(report.trigger_modops_merged, 1);
    let notes = insert.take_notes();
    assert!(
        notes
            .iter()
            .all(|note| !note.contains("OUTPUTTRIGGERS") && !note.contains("not ported")),
        "{notes:?}"
    );
    let xml = read(&aggregate);
    assert!(modtool_gui::packaging::validate_export_modops(&xml).is_ok());
    assert!(!xml.contains("1400000904"), "stale trigger removed");
    assert!(xml.contains("1400000903"), "unrelated trigger still kept");
    assert!(
        xml.contains("<!-- New menu -->"),
        "TEXTFORID($ID) comment for the inserted chain: {xml}"
    );
    let doc = parse_document(&aggregate);
    let ops = modops(&doc);
    assert_eq!(
        ops.len(),
        6,
        "unrelated trigger + previous chain/trigger + inserted asset + insertion + merged trigger"
    );
    let insertion = ops
        .iter()
        .copied()
        .find(|op| doc.attr(*op, "Path").is_some())
        .expect("insertion ModOp");
    assert_eq!(doc.attr(insertion, "Type").as_deref(), Some("Replace"));
    assert_eq!(doc.attr(insertion, "GUID").as_deref(), Some("25000189"));
    let path = doc.attr(insertion, "Path").unwrap_or_default().into_owned();
    assert!(path.contains("Building=1010101"), "{path}");
    assert!(path.contains("position()=7"), "{path}");
    assert_eq!(
        doc.child_elements(insertion)
            .find(|node| doc.name(*node) == Some("Item"))
            .and_then(|item| doc.child_text(item, "Building"))
            .as_deref(),
        Some(new_guid.as_str())
    );
    let chain_index = ops
        .iter()
        .position(|op| {
            path_text(&doc, *op, &["Asset", "Template"]).as_deref() == Some("ProductionChain")
                && path_text(&doc, *op, &["Asset", "Values", "Standard", "GUID"]).as_deref()
                    == Some(new_guid.as_str())
        })
        .expect("inserted chain asset ModOp");
    let insertion_index = ops
        .iter()
        .position(|op| *op == insertion)
        .expect("insertion index");
    assert!(chain_index < insertion_index);
    // The OUTPUTTRIGGERS ModOp is merged last, after the insertion ModOp.
    let trigger_op = *ops.last().unwrap();
    assert!(insertion_index + 1 == ops.len() - 1);
    let trigger_guid = assert_chain_trigger_modop(&doc, trigger_op, &new_guid);
    assert!(insert.context().used_guids.contains(&trigger_guid));
    let per_asset = read(&report.per_asset_file);
    assert!(!per_asset.contains("<Template>Trigger</Template>"));
    assert!(!read(&report.t_all_file).contains("<Template>Trigger</Template>"));
}

// ---------------------------------------------------------------------------
// Blocking modal helpers (real native message loop, posted WM_CLOSE)
// ---------------------------------------------------------------------------

/// Spawn a helper thread that waits for the visible dialog owned by `parent`
/// on the main thread, records whether the parent was disabled and the dialog
/// position, and posts `WM_CLOSE` to the dialog. Returns
/// `(dialog_hwnd, parent_was_disabled, left, top)`.
fn spawn_close_owned_dialog(parent: HWND) -> std::thread::JoinHandle<(isize, bool, i32, i32)> {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    let main_tid = unsafe { GetCurrentThreadId() };
    let parent_addr = parent as isize;
    std::thread::spawn(move || {
        let mut waited = 0u64;
        loop {
            std::thread::sleep(Duration::from_millis(25));
            waited += 25;
            let mut state: (isize, isize, bool, i32, i32) = (parent_addr, 0, false, 0, 0);
            unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
                let state = unsafe { &mut *(lparam as *mut (isize, isize, bool, i32, i32)) };
                let owner = unsafe { GetWindow(hwnd, GW_OWNER) };
                if owner == state.0 as HWND && unsafe { IsWindowVisible(hwnd) } != 0 {
                    state.1 = hwnd as isize;
                    state.2 = unsafe { IsWindowEnabled(state.0 as HWND) } == 0;
                    let (left, top, _, _) = window_rect(hwnd);
                    state.3 = left;
                    state.4 = top;
                    return 0;
                }
                1
            }
            unsafe {
                EnumThreadWindows(
                    main_tid,
                    Some(callback),
                    &mut state as *mut (isize, isize, bool, i32, i32) as LPARAM,
                );
            }
            if state.1 != 0 {
                unsafe {
                    PostMessageW(state.1 as HWND, WM_CLOSE, 0, 0);
                }
                return (state.1, state.2, state.3, state.4);
            }
            if waited > 5000 {
                return (0, false, 0, 0);
            }
        }
    })
}

fn test_parent(res: &Resources) -> NativeForm {
    let window = WindowSpec {
        title: "Buildmenu test parent",
        width: 400,
        height: 300,
        style: 0x8000_0000, // WS_POPUP
        exstyle: 0,
        color_key: 0,
        background: 14_340_007,
        function: "BUILDMENU_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        res,
        Lang::English,
        CreateOptions {
            position: Some((40, 40)),
            owner: None,
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )
    .expect("parent window")
}

#[test]
fn blocking_helpers_own_centre_disable_and_restore_the_parent() {
    let res = resources();
    let parent = test_parent(&res);
    // `MODTOOL_OFFSCREEN_UI=1` parks the shown parent at (-32000, -32000);
    // owned dialogs keep their exact offsets relative to the actual parent
    // origin.
    let (origin_left, origin_top, _, _) = window_rect(parent.hwnd);

    // F63 CREATEBUILDMENUGUI.
    let ctx = BuildMenuContext::from_resources(&res, Lang::English);
    let closer = spawn_close_owned_dialog(parent.hwnd);
    let outcome = create_build_menu_gui(
        &res,
        Lang::English,
        ctx,
        BuildMenuPagerOptions {
            parent: Some(parent.hwnd),
            current_guid: "1010516".to_owned(),
            initial_menu: "500945".to_owned(),
        },
    );
    let (dialog_hwnd, parent_was_disabled, left, top) = closer.join().expect("closer thread");
    assert_ne!(dialog_hwnd, 0, "blocking F63 dialog window was found");
    assert!(
        parent_was_disabled,
        "parent disabled while modal dialog is open"
    );
    // Owner-centred: parent origin + ((1600-1000)/2, (692-500)/2) = +(300, 96)
    // (on-screen parent (40, 40) → (340, 136)).
    assert_eq!(
        (left, top),
        (origin_left + 300, origin_top + 96),
        "F63 owner centring"
    );
    assert!(outcome.closed, "WM_CLOSE on the dialog closes F63");
    assert!(
        unsafe { IsWindowEnabled(parent.hwnd) } != 0,
        "parent re-enabled"
    );
    assert_eq!(outcome.menu_guid, "500945");

    // F58 CREATENEWMENU.
    let (_temp, ctx, _app) = temp_ctx(&res, Lang::English);
    let closer = spawn_close_owned_dialog(parent.hwnd);
    let outcome = create_new_menu(
        &res,
        Lang::English,
        ctx,
        NewMenuOptions {
            parent: Some(parent.hwnd),
            new: true,
            ..Default::default()
        },
    );
    let (dialog_hwnd, parent_was_disabled, left, top) = closer.join().expect("closer thread");
    assert_ne!(dialog_hwnd, 0, "blocking F58 dialog window was found");
    assert!(parent_was_disabled);
    // Parent origin + ((1600-840)/2, (692-400)/2) = +(380, 146)
    // (on-screen parent (40, 40) → (420, 186)).
    assert_eq!(
        (left, top),
        (origin_left + 380, origin_top + 146),
        "F58 owner centring"
    );
    assert_eq!(outcome, NewMenuOutcome::Closed);
    assert!(unsafe { IsWindowEnabled(parent.hwnd) } != 0);

    // F59 CREATENEWPRODCHAIN.
    let (_temp, ctx, _app) = temp_ctx(&res, Lang::English);
    let closer = spawn_close_owned_dialog(parent.hwnd);
    let outcome = create_new_prod_chain(
        &res,
        Lang::English,
        ctx,
        NewProdChainOptions {
            parent: Some(parent.hwnd),
            new: true,
            ..Default::default()
        },
    );
    let (dialog_hwnd, parent_was_disabled, left, top) = closer.join().expect("closer thread");
    assert_ne!(dialog_hwnd, 0, "blocking F59 dialog window was found");
    assert!(parent_was_disabled);
    // Parent origin + ((1600-840)/2, (692-436)/2) = +(380, 128)
    // (on-screen parent (40, 40) → (420, 168)).
    assert_eq!(
        (left, top),
        (origin_left + 380, origin_top + 128),
        "F59 owner centring"
    );
    assert_eq!(outcome, NewProdChainOutcome::Closed);
    assert!(unsafe { IsWindowEnabled(parent.hwnd) } != 0);
}

// ---------------------------------------------------------------------------
// Registered creator GUID range (--creator / --guid-registry)
// ---------------------------------------------------------------------------

fn guid_registry_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md")
}

fn tiny_loaded_catalog(dir: &Path, guids: &[&str]) -> LoadedCatalog {
    let mut assets = String::new();
    for guid in guids {
        assets.push_str(&format!(
            "<Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><Name>asset {guid}</Name></Standard><Product><BasePrice>1</BasePrice></Product></Values></Asset>\n"
        ));
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<AssetList><Assets>\n{assets}</Assets></AssetList>\n"
    );
    let path = dir.join("assets.xml");
    fs::write(&path, xml).expect("write tiny catalog");
    load_assets_file(&path, &mut |_| {}).expect("tiny catalog loads")
}

fn assert_vadim_guid(guid: &str) {
    let number = guid_num(guid);
    assert!(
        (2_000_100_000..=2_000_100_999).contains(&number),
        "expected a GUID in Vadim's registered range, got {guid}"
    );
}

#[test]
fn allocator_uses_registered_creator_range_and_guards() {
    let res = resources();
    let registry = guid_registry_path();
    if !registry.is_file() {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    }
    let allocator = GuidAllocator::load(&registry, "Vadim").expect("Vadim has a registered range");
    assert_eq!(allocator.owner(), "Vadim");

    // No allocator configured: legacy base 1400000000 sequence unchanged.
    let mut legacy = BuildMenuContext::from_resources_with_options(&res, Lang::English, None);
    legacy.used_guids.clear();
    assert!(legacy.allocator.is_none());
    assert_eq!(legacy.next_guid(), "1400000000");
    assert_eq!(legacy.next_guid(), "1400000001");

    // Allocator configured without a loaded catalog: creator range is used.
    let mut ctx =
        BuildMenuContext::from_resources_with_options(&res, Lang::English, Some(allocator.clone()));
    ctx.used_guids.clear();
    assert!(ctx.allocator.is_some());
    assert!(ctx.catalog.is_none());
    assert_eq!(ctx.next_guid(), "2000100000");
    assert_eq!(ctx.next_guid(), "2000100001");
    assert_eq!(
        ctx.used_guids,
        vec!["2000100000".to_owned(), "2000100001".to_owned()]
    );

    // `used_guids` (including companion IDs) are reserved.
    let mut ctx =
        BuildMenuContext::from_resources_with_options(&res, Lang::English, Some(allocator.clone()));
    ctx.used_guids = vec![
        "2000100000".to_owned(),
        "1010253".to_owned(),
        "2000100002".to_owned(),
    ];
    assert_eq!(ctx.next_guid(), "2000100001");
    assert_eq!(
        ctx.used_guids.last().map(String::as_str),
        Some("2000100001")
    );

    // Existing catalog GUIDs are reserved through free_guid_with_extra.
    let temp = tempfile::tempdir().expect("tempdir");
    let catalog = tiny_loaded_catalog(temp.path(), &["1010253", "2000100000", "2000100002"]);
    let mut ctx =
        BuildMenuContext::from_resources_with_options(&res, Lang::English, Some(allocator.clone()))
            .with_catalog(Arc::new(catalog));
    ctx.used_guids.clear();
    assert_eq!(ctx.next_guid(), "2000100001");

    // Existing `with_allocator(allocator, catalog)` builder.
    let catalog = tiny_loaded_catalog(temp.path(), &["2000100000"]);
    let mut ctx = BuildMenuContext::from_resources(&res, Lang::English)
        .with_allocator(allocator.clone(), Arc::new(catalog));
    ctx.used_guids.clear();
    assert_eq!(ctx.next_guid(), "2000100001");

    // Exhausting the creator range falls back to the legacy base; the
    // collision guard skips an already-used legacy GUID via upward scan.
    let full: Vec<String> = (2_000_100_000u32..=2_000_100_999)
        .map(|guid| guid.to_string())
        .collect();
    assert_vadim_guid("2000100999");
    let mut ctx =
        BuildMenuContext::from_resources_with_options(&res, Lang::English, Some(allocator.clone()));
    ctx.used_guids = full.clone();
    assert_eq!(ctx.next_guid(), "1400000000");

    let mut ctx =
        BuildMenuContext::from_resources_with_options(&res, Lang::English, Some(allocator.clone()));
    ctx.used_guids = full;
    ctx.used_guids.push("1400000000".to_owned());
    assert_eq!(ctx.next_guid(), "1400000001");

    // Alias constructor.
    let mut alias =
        BuildMenuContext::from_resources_with_allocator(&res, Lang::English, Some(allocator));
    alias.used_guids.clear();
    assert_eq!(alias.next_guid(), "2000100000");
}

#[test]
fn from_launch_options_validates_creator_and_registry() {
    let res = resources();

    let mut default_ctx =
        BuildMenuContext::from_launch_options(&res, Lang::English, &LaunchOptions::default())
            .expect("no creator/registry keeps legacy allocation");
    assert!(default_ctx.allocator.is_none());
    default_ctx.used_guids.clear();
    assert_eq!(default_ctx.next_guid(), "1400000000");

    let creator_only = LaunchOptions {
        creator: Some("Vadim".to_owned()),
        ..Default::default()
    };
    let error = BuildMenuContext::from_launch_options(&res, Lang::English, &creator_only)
        .err()
        .expect("--creator without --guid-registry must fail");
    assert!(error.contains("--guid-registry"), "{error}");

    let registry_only = LaunchOptions {
        guid_registry: Some(guid_registry_path()),
        ..Default::default()
    };
    let error = BuildMenuContext::from_launch_options(&res, Lang::English, &registry_only)
        .err()
        .expect("--guid-registry without --creator must fail");
    assert!(error.contains("--creator"), "{error}");

    let registry = guid_registry_path();
    if !registry.is_file() {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    }
    let valid = LaunchOptions {
        creator: Some("Vadim".to_owned()),
        guid_registry: Some(registry.clone()),
        ..Default::default()
    };
    let mut ctx = BuildMenuContext::from_launch_options(&res, Lang::English, &valid)
        .expect("Vadim allocator");
    assert_eq!(
        ctx.allocator.as_ref().map(|alloc| alloc.owner()),
        Some("Vadim")
    );
    assert_eq!(ctx.next_guid(), "2000100000");
    assert_eq!(ctx.next_guid(), "2000100001");

    let unknown = LaunchOptions {
        creator: Some("Nobody".to_owned()),
        guid_registry: Some(registry),
        ..Default::default()
    };
    let error = BuildMenuContext::from_launch_options(&res, Lang::English, &unknown)
        .err()
        .expect("unknown creator must fail");
    assert!(error.contains("no GUID range registered"), "{error}");
}

#[test]
fn f58_f59_new_assets_use_registered_range_and_f63_keeps_allocator() {
    let res = resources();
    let registry = guid_registry_path();
    if !registry.is_file() {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    }
    let allocator = GuidAllocator::load(&registry, "Vadim").expect("Vadim has a registered range");

    // F58 new menu: initial GETFREEGUID 2000100000, DO_ONCE burn 2000100001,
    // visible menu GUID 2000100002.
    let (_temp, mut ctx, _app_dir) = temp_ctx(&res, Lang::English);
    ctx.allocator = Some(allocator.clone());
    let layout = ctx.layout.clone();
    let aggregate = layout.custom_assets_path(CustomAssetKind::Menu);
    let options = NewMenuOptions {
        new: true,
        host_menu: "25000189".to_owned(),
        host_item: "1010101".to_owned(),
        fallback_position: 4,
        insert_mode: InsertMode::After,
        ..Default::default()
    };
    let mut dialog = NewMenuDialog::open(&res, Lang::English, ctx, options).expect("F58 opens");
    assert_vadim_guid(dialog.cguid());
    assert_eq!(dialog.cguid(), "2000100002");
    assert_eq!(dialog.form().text("$BTMENUGUID"), "2000100002");
    assert_eq!(dialog.form().text("$BTMENUICON"), "2000100002");
    assert_eq!(dialog.names().get("2000100002"), Some("New menu"));
    assert!(dialog.icons().raw("2000100002").is_some());
    assert_eq!(
        dialog
            .context()
            .used_guids
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["2000100000", "2000100001", "2000100002"]
    );
    assert!(dialog.add_objects(&["1010101".to_owned(), "1010102".to_owned()]));

    // Insert branch: a display-name mismatch allocates the next range GUID
    // 2000100003 and writes it into the created ModOps/wrapper.
    rename_via_prompt(&mut dialog, "Allocator Menu");
    dialog.form().set_text("$IMENUNAME", "Allocator Direct");
    dialog.handle_event(click_event(dialog.form(), "$BTINSERT"));
    assert!(dialog.is_finished());
    assert_eq!(dialog.outcome(), NewMenuOutcome::Inserted);
    assert!(dialog.needs_refresh());
    let new_guid = dialog.cguid().to_owned();
    assert_vadim_guid(&new_guid);
    assert_eq!(new_guid, "2000100003");
    assert_eq!(dialog.form().text("$BTMENUGUID"), "2000100003");
    assert_eq!(dialog.names().get(&new_guid), Some("Allocator Direct"));
    let report = dialog.last_write_report().expect("insert report");
    assert_eq!(report.id, new_guid);
    assert_eq!(report.clean_name, "allocator_direct");
    assert!(report.t_all_written);
    assert!(report.per_asset_file.is_file());
    let aggregate_xml = read(&aggregate);
    assert!(
        aggregate_xml.contains("2000100003"),
        "created ModOps must carry the allocated menu GUID"
    );
    let doc = parse_document(&aggregate);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 2);
    let asset = doc
        .descendants_named(ops[0], "Asset")
        .next()
        .expect("asset");
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("2000100003")
    );

    // F59 new production chain: initial 2000100000, burn 2000100001,
    // visible chain GUID 2000100002.
    let (_temp2, mut ctx2, _app2) = temp_ctx(&res, Lang::English);
    ctx2.allocator = Some(allocator.clone());
    let chain = NewProdChainDialog::open(
        &res,
        Lang::English,
        ctx2,
        NewProdChainOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("F59 opens");
    assert_vadim_guid(chain.cguid());
    assert_eq!(chain.cguid(), "2000100002");
    assert_eq!(chain.form().text("$BTMENUGUID"), "2000100002");
    assert_eq!(chain.form().text("$BTMENUICON"), "2000100002");
    assert_eq!(chain.names().get("2000100002"), Some("New menu"));
    assert_eq!(
        chain
            .context()
            .used_guids
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["2000100000", "2000100001", "2000100002"]
    );

    // F63 pager carries the allocator context (the pager itself allocates no
    // GUIDs; F58/F59 above cover all build-menu/prodchain allocation sites).
    let (_temp3, mut ctx3, _app3) = temp_ctx(&res, Lang::English);
    ctx3.allocator = Some(allocator);
    let pager =
        BuildMenuPagerDialog::open(&res, Lang::English, ctx3, BuildMenuPagerOptions::default())
            .expect("F63 opens");
    assert_eq!(
        pager
            .context()
            .allocator
            .as_ref()
            .map(|alloc| alloc.owner()),
        Some("Vadim")
    );
    assert_eq!(pager.menu_guid(), "500945");
}

// ---------------------------------------------------------------------------
// F58/F59/F63 QUICKLOAD pickers (F07 QUICKFROMDICT replacement)
// ---------------------------------------------------------------------------

/// Text currently shown/stored in a control without a generated `var`
/// (F58 tiles are created with an empty var; their button data is the GUID).
fn control_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

#[test]
fn picker_plans_filters_captions_and_shipped_entries() {
    // Exact AutoIt QUICKLOAD filter lists (75290, 75975, 76330, 78439, 78533).
    assert_eq!(
        PAGER_OBJECT_PICKER_FILTER,
        "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lProdChainAll;_lProdChainMODs"
    );
    assert_eq!(
        PAGER_MENU_PICKER_FILTER,
        "_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown"
    );
    assert_eq!(
        MENU_ADD_PICKER_FILTER,
        "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs"
    );
    assert_eq!(
        MENU_TILE_PICKER_FILTER,
        "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_lResidents;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs"
    );
    assert_eq!(PRODCHAIN_TIER_PICKER_FILTER, MENU_ADD_PICKER_FILTER);
    assert_eq!(
        (BUILD_MENU_PICKER_WIDTH, BUILD_MENU_PICKER_HEIGHT),
        (400, 300)
    );

    // Captions ("", translate("Choose")), 400×300, sorted, F07 picker.
    for plan in [
        plan_pager_object_picker(Lang::English),
        plan_pager_menu_picker(Lang::English),
        plan_menu_add_picker(Lang::English),
        plan_menu_tile_picker(Lang::English),
        plan_prodchain_tier_picker(Lang::English),
    ] {
        assert_eq!(plan.title0, "");
        assert_eq!(plan.title1, "Choose");
        assert_eq!((plan.width, plan.height), (400, 300));
        assert!(plan.sort);
        assert!(!plan.filter.is_empty());
    }
    assert_eq!(
        plan_pager_object_picker(Lang::English),
        BuildMenuPickerPlan::new(Lang::English, PAGER_OBJECT_PICKER_FILTER)
    );
    for plan in [
        plan_pager_object_picker(Lang::German),
        plan_pager_menu_picker(Lang::German),
        plan_menu_add_picker(Lang::German),
        plan_menu_tile_picker(Lang::German),
        plan_prodchain_tier_picker(Lang::German),
    ] {
        assert_eq!(plan.title1, translate(Lang::German, "Choose"));
        assert_eq!(plan.title1, "Wähle");
    }

    // Shipped EditorFiles caches exist and feed every filter.
    let res = resources();
    let editor_files = res
        .editor_files
        .clone()
        .expect("shipped EditorFiles discovered");
    for folder in [
        "_lMenuAll",
        "_lMenuConsumable",
        "_lMenuGoods",
        "_lMenuResidents",
        "_lMenuTown",
        "_tFarmsAll",
        "_tFactoriesAll",
        "_tPublicAll",
        "_lProdChainAll",
        "_sShipsAll",
    ] {
        assert!(
            editor_files.join(folder).join("xml.list").is_file(),
            "shipped cache {folder}/xml.list"
        );
    }
    let texts = res.load_texts(Lang::English).unwrap_or_default();
    for filter in [
        PAGER_OBJECT_PICKER_FILTER,
        PAGER_MENU_PICKER_FILTER,
        MENU_ADD_PICKER_FILTER,
        MENU_TILE_PICKER_FILTER,
        PRODCHAIN_TIER_PICKER_FILTER,
    ] {
        let entries = picker_entries(&res, &texts, filter);
        assert!(!entries.is_empty(), "shipped entries for {filter}");
        assert!(picker_has_entries(&res, filter), "{filter}");
        assert_eq!(
            entries.len(),
            picker_support::list_filter_entries(&res, filter).len(),
            "{filter} entry count"
        );
        assert!(entries.iter().all(|entry| !entry.guid.is_empty()));
        for entry in &entries {
            let text = texts.text_for_id(&entry.guid);
            if texts.contains(&entry.guid) && !text.trim().is_empty() && text != entry.guid {
                assert_eq!(entry.name, text);
            } else {
                assert_eq!(entry.name, entry.fallback);
            }
        }
    }
    // Menu picker includes _lMenuAll rows; object picker includes farms and
    // production chains (multi-folder filter expansion/de-duplication).
    let menu_entries = picker_entries(&res, &texts, PAGER_MENU_PICKER_FILTER);
    assert!(menu_entries.iter().any(|entry| entry.guid == "112790"));
    let first_farm = picker_support::list_cache_entries(&res, "_tFarmsAll")
        .into_iter()
        .next()
        .expect("_tFarmsAll entries");
    let object_entries = picker_entries(&res, &texts, PAGER_OBJECT_PICKER_FILTER);
    assert!(
        object_entries
            .iter()
            .any(|entry| entry.guid == first_farm.guid)
    );
    let first_chain = picker_support::list_cache_entries(&res, "_lProdChainAll")
        .into_iter()
        .next()
        .expect("_lProdChainAll entries");
    assert!(
        object_entries
            .iter()
            .any(|entry| entry.guid == first_chain.guid)
    );

    // Empty/missing EditorFiles folders yield no entries (honest None).
    let temp = tempfile::tempdir().expect("tempdir");
    let empty_dir = temp.path().join("EmptyEditorFiles");
    fs::create_dir_all(&empty_dir).expect("empty editor files dir");
    let mut empty = res.clone();
    empty.editor_files = Some(empty_dir.clone());
    for filter in [
        PAGER_OBJECT_PICKER_FILTER,
        PAGER_MENU_PICKER_FILTER,
        MENU_ADD_PICKER_FILTER,
        MENU_TILE_PICKER_FILTER,
        PRODCHAIN_TIER_PICKER_FILTER,
    ] {
        assert!(!picker_has_entries(&empty, filter), "{filter} empty dir");
        assert!(
            picker_entries(&empty, &GameTexts::default(), filter).is_empty(),
            "{filter} empty dir entries"
        );
    }
    // Only _tFarmsAll present: object filter still has rows, menu filter not.
    fs::create_dir_all(empty_dir.join("_tFarmsAll")).expect("partial dir");
    fs::write(
        empty_dir.join("_tFarmsAll").join("xml.list"),
        "1010101 [Test Farm].xml\n",
    )
    .expect("partial cache");
    assert!(picker_has_entries(&empty, PAGER_OBJECT_PICKER_FILTER));
    assert!(!picker_has_entries(&empty, PAGER_MENU_PICKER_FILTER));
    empty.editor_files = None;
    assert!(!picker_has_entries(&empty, PAGER_OBJECT_PICKER_FILTER));
}

#[test]
fn pickers_with_empty_editor_files_return_none_without_dialog() {
    let res = resources();
    let temp = tempfile::tempdir().expect("tempdir");
    let empty_dir = temp.path().join("EmptyEditorFiles");
    fs::create_dir_all(&empty_dir).expect("empty editor files dir");
    let mut empty = res.clone();
    empty.editor_files = Some(empty_dir);

    // F63: both picker arms return None before opening any dialog.
    let (_temp, ctx, _app) = temp_ctx(&empty, Lang::English);
    let mut pager = BuildMenuPagerDialog::open(
        &empty,
        Lang::English,
        ctx,
        BuildMenuPagerOptions {
            parent: None,
            current_guid: "1010101".to_owned(),
            initial_menu: "500945".to_owned(),
        },
    )
    .expect("F63 opens");
    pager.handle_event(click_event(pager.form(), "$BMBOTTOMOBJECT"));
    assert_eq!(pager.take_notice(), None);
    assert_eq!(pager.bottom_object(), "1010101");
    pager.handle_event(click_event(pager.form(), "$BMLOAD"));
    assert_eq!(pager.take_notice(), None);
    assert_eq!(pager.menu_guid(), "500945");

    // F58: $BTMENUADD and a plain tile click leave the slots unchanged.
    let (_temp, ctx, _app) = temp_ctx(&empty, Lang::English);
    let mut menu = NewMenuDialog::open(
        &empty,
        Lang::English,
        ctx,
        NewMenuOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("F58 opens");
    menu.handle_event(instance_click_event(menu.form(), "F58-I0025"));
    menu.handle_event(click_event(menu.form(), "$BTMENUADD"));
    assert_eq!(menu.take_notice(), None);
    assert!(menu.slots().iter().all(String::is_empty));

    // F59: plain tier click leaves the slots unchanged.
    let (_temp, ctx, _app) = temp_ctx(&empty, Lang::English);
    let mut chain = NewProdChainDialog::open(
        &empty,
        Lang::English,
        ctx,
        NewProdChainOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("F59 opens");
    chain.handle_event(click_event(chain.form(), "$TIER0[1]"));
    chain.handle_event(click_event(chain.form(), "$TIER2[1]"));
    assert_eq!(chain.take_notice(), None);
    assert_eq!(chain.slots().tier0, "");
    assert_eq!(chain.slots().tier2[0], "");
}

#[test]
fn f63_picker_clicks_apply_bottom_object_and_menu() {
    let res = resources();
    let (temp, mut ctx, _app) = temp_ctx(&res, Lang::English);
    write_file(
        &ctx.menu_db,
        &menu_db(&["810001", "810002"], &[("910001", &["820001"])]),
    );
    for (guid, name) in [
        ("500945", "Base Menu"),
        ("910001", "Tier Menu"),
        ("810001", "Item A"),
        ("810002", "Item B"),
        ("820001", "Item C"),
        ("1010517", "Test Farm"),
    ] {
        ctx.names.insert(guid, name);
    }
    ctx.used_guids.clear();
    let mut dialog = BuildMenuPagerDialog::open(
        &res,
        Lang::English,
        ctx,
        BuildMenuPagerOptions {
            parent: None,
            current_guid: "1010101".to_owned(),
            initial_menu: "500945".to_owned(),
        },
    )
    .expect("F63 opens");
    assert_eq!(
        dialog.entries(),
        &["810001".to_owned(), "810002".to_owned()]
    );
    assert_eq!(
        dialog.bottom_object_picker_plan(),
        plan_pager_object_picker(Lang::English)
    );
    assert_eq!(
        dialog.load_menu_picker_plan(),
        plan_pager_menu_picker(Lang::English)
    );

    // Pager button 1 click gives the bottom label a button context.
    dialog.handle_event(click_event(dialog.form(), "$BMBUTTONS[1]"));
    assert_eq!(dialog.last_button(), 1);

    // $BMBOTTOMOBJECT picker result: text, icon, tooltip, label.
    dialog.test_set_picker_result("1010517");
    dialog.handle_event(click_event(dialog.form(), "$BMBOTTOMOBJECT"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.bottom_object(), "1010517");
    assert_eq!(dialog.form().text("$BMBOTTOMOBJECT"), "1010517");
    assert!(has_bitmap(
        dialog.form().hwnd_by_var("$BMBOTTOMOBJECT").unwrap()
    ));
    let tip = dialog
        .bottom_object_tip()
        .expect("bottom object tooltip")
        .to_owned();
    assert!(tip.contains("Test Farm"), "{tip}");
    assert!(tip.contains("1010517"), "{tip}");
    assert!(tip.ends_with("(Original)"), "{tip}");
    let label = dialog.form().text("$BMBOTTOMLABEL");
    assert!(label.contains("Test Farm"), "{label}");
    assert!(label.contains("Item A"), "{label}");
    assert!(label.contains("Base Menu"), "{label}");

    // Cancel/short result leaves the bottom object unchanged.
    dialog.test_set_picker_cancel();
    dialog.handle_event(click_event(dialog.form(), "$BMBOTTOMOBJECT"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.bottom_object(), "1010517");
    dialog.test_set_picker_result("");
    dialog.handle_event(click_event(dialog.form(), "$BMBOTTOMOBJECT"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.bottom_object(), "1010517");

    // $BMLOAD picker result: BMLOAD + BMUPDATE (entries, label, tips, markers).
    dialog.test_set_picker_result("910001");
    dialog.handle_event(click_event(dialog.form(), "$BMLOAD"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.menu_guid(), "910001");
    assert_eq!(dialog.entries(), &["820001".to_owned()]);
    assert_eq!(dialog.form().text("$BMMENUGUID"), "910001");
    assert_eq!(dialog.form().text("$BMMENULABEL"), "Tier Menu");
    assert_eq!(dialog.form().text("$BMBUTTONS[1]"), "820001");
    assert_eq!(dialog.form().text("$BMBUTTONS[2]"), "");
    let tip = dialog.pager_tip(1).expect("pager tip 1").to_owned();
    assert!(tip.contains("Item C"), "{tip}");
    assert!(tip.contains("820001"), "{tip}");
    assert!(tip.ends_with("(Original)"), "{tip}");
    assert_eq!(dialog.pager_tip(2), Some(""));
    assert!(!dialog.form().is_visible_var("$BMTOPMARKERS[1]"));

    // Cancel keeps the loaded menu.
    dialog.test_set_picker_cancel();
    dialog.handle_event(click_event(dialog.form(), "$BMLOAD"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.menu_guid(), "910001");
    assert_eq!(dialog.entries(), &["820001".to_owned()]);
    let _ = temp;
}

#[test]
fn f58_picker_clicks_apply_menu_add_and_tile_insert() {
    let res = resources();
    let (_temp, ctx, _app) = temp_ctx(&res, Lang::English);
    let mut dialog = NewMenuDialog::open(
        &res,
        Lang::English,
        ctx,
        NewMenuOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("F58 opens");
    assert_eq!(
        dialog.menu_add_picker_plan(),
        plan_menu_add_picker(Lang::English)
    );
    assert_eq!(
        dialog.menu_tile_picker_plan(),
        plan_menu_tile_picker(Lang::English)
    );

    // $BTMENUADD picker result fills the first free tile and repaints it.
    dialog.test_set_picker_result("1010101");
    dialog.handle_event(click_event(dialog.form(), "$BTMENUADD"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(&dialog.slots()[..2], &["1010101", ""]);
    let tile1 = dialog.form().hwnd_by_instance("F58-I0025").unwrap();
    assert_eq!(control_text(tile1), "1010101");
    assert!(has_bitmap(tile1));

    dialog.test_set_picker_result("1010102");
    dialog.handle_event(click_event(dialog.form(), "$BTMENUADD"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(&dialog.slots()[..3], &["1010101", "1010102", ""]);
    let tile2 = dialog.form().hwnd_by_instance("F58-I0026").unwrap();
    assert_eq!(control_text(tile2), "1010102");

    // Cancel (and an empty primed result) leaves the slots unchanged.
    dialog.test_set_picker_cancel();
    dialog.handle_event(click_event(dialog.form(), "$BTMENUADD"));
    dialog.test_set_picker_result("");
    dialog.handle_event(click_event(dialog.form(), "$BTMENUADD"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(&dialog.slots()[..3], &["1010101", "1010102", ""]);

    // Plain tile click = NEWMENUBTN_INSERT empty item: inserts at the clicked
    // tile (occupied tile 1 shifts right) and repaints.
    dialog.test_set_picker_result("1010103");
    dialog.handle_event(instance_click_event(dialog.form(), "F58-I0025"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(&dialog.slots()[..4], &["1010103", "1010101", "1010102", ""]);
    assert_eq!(control_text(tile1), "1010103");
    assert_eq!(control_text(tile2), "1010101");
    let tile3 = dialog.form().hwnd_by_instance("F58-I0027").unwrap();
    assert_eq!(control_text(tile3), "1010102");

    // Empty tile 4 appends after the last occupied tile.
    dialog.test_set_picker_result("1010104");
    dialog.handle_event(instance_click_event(dialog.form(), "F58-I0028"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(
        &dialog.slots()[..5],
        &["1010103", "1010101", "1010102", "1010104", ""]
    );
    let tile4 = dialog.form().hwnd_by_instance("F58-I0028").unwrap();
    assert_eq!(control_text(tile4), "1010104");

    // Cancel on a plain tile click changes nothing and emits no notice.
    dialog.test_set_picker_cancel();
    dialog.handle_event(instance_click_event(dialog.form(), "F58-I0026"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(
        &dialog.slots()[..5],
        &["1010103", "1010101", "1010102", "1010104", ""]
    );
    assert!(dialog.take_notes().is_empty());
}

#[test]
fn f59_picker_click_applies_selected_tier_building() {
    let res = resources();
    let (_temp, ctx, _app) = temp_ctx(&res, Lang::English);
    let mut dialog = NewProdChainDialog::open(
        &res,
        Lang::English,
        ctx,
        NewProdChainOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("F59 opens");
    assert_eq!(
        dialog.tier_picker_plan(),
        plan_prodchain_tier_picker(Lang::English)
    );
    assert_eq!(dialog.slots().tier0, "");

    // Plain click on every tier opens the F07 picker and stores the result in
    // the clicked slot (button data + bitmap + NEWPRODCHAINUPDATE repaint).
    dialog.test_set_picker_result("1010001");
    dialog.handle_event(click_event(dialog.form(), "$TIER0[1]"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.slots().tier0, "1010001");
    assert_eq!(dialog.form().text("$TIER0[1]"), "1010001");
    assert!(has_bitmap(dialog.form().hwnd_by_var("$TIER0[1]").unwrap()));

    dialog.test_set_picker_result("1010101");
    dialog.handle_event(click_event(dialog.form(), "$TIER1[1]"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.slots().tier1[0], "1010101");
    assert_eq!(dialog.form().text("$TIER1[1]"), "1010101");

    dialog.test_set_picker_result("1010203");
    dialog.handle_event(click_event(dialog.form(), "$TIER2[3]"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.slots().tier2[2], "1010203");
    assert_eq!(dialog.form().text("$TIER2[3]"), "1010203");

    dialog.test_set_picker_result("1010308");
    dialog.handle_event(click_event(dialog.form(), "$TIER3[8]"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.slots().tier3[7], "1010308");
    assert_eq!(dialog.form().text("$TIER3[8]"), "1010308");
    assert!(has_bitmap(dialog.form().hwnd_by_var("$TIER3[8]").unwrap()));

    // Cancel / empty result leave the selected slot unchanged.
    dialog.test_set_picker_cancel();
    dialog.handle_event(click_event(dialog.form(), "$TIER2[3]"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.slots().tier2[2], "1010203");
    dialog.test_set_picker_result("");
    dialog.handle_event(click_event(dialog.form(), "$TIER2[3]"));
    assert_eq!(dialog.take_notice(), None);
    assert_eq!(dialog.slots().tier2[2], "1010203");

    // Ctrl+click / right click still clear the slot and the button data.
    dialog.click_tier(2, 3, true, false);
    assert_eq!(dialog.slots().tier2[2], "");
    assert_eq!(dialog.form().text("$TIER2[3]"), "");
    dialog.click_tier(3, 8, false, true);
    assert_eq!(dialog.slots().tier3[7], "");
    assert_eq!(dialog.form().text("$TIER3[8]"), "");
    assert!(dialog.take_notes().is_empty());
}

#[test]
fn pickers_read_shipped_editor_files_without_writing() {
    let res = resources();
    let ship_ef = res
        .editor_files
        .clone()
        .expect("shipped EditorFiles discovered");
    let watched = ["_lMenuAll", "_tFarmsAll", "_lProdChainAll"];
    let list_files: Vec<PathBuf> = watched
        .iter()
        .map(|folder| ship_ef.join(folder).join("xml.list"))
        .collect();
    let before_bytes: Vec<Vec<u8>> = list_files
        .iter()
        .map(|path| fs::read(path).expect("read shipped xml.list"))
        .collect();
    let before_names: Vec<Vec<String>> = watched
        .iter()
        .map(|folder| {
            let mut names: Vec<String> = fs::read_dir(ship_ef.join(folder))
                .expect("read shipped cache dir")
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        })
        .collect();

    // Read the shipped caches through the picker entry helper.
    let texts = res.load_texts(Lang::English).unwrap_or_default();
    assert!(!picker_entries(&res, &texts, PAGER_MENU_PICKER_FILTER).is_empty());
    assert!(!picker_entries(&res, &texts, PAGER_OBJECT_PICKER_FILTER).is_empty());

    // Apply picks in a temp sandbox: nothing is written to the shipped tree.
    let (temp, ctx, app_dir) = temp_ctx(&res, Lang::English);
    assert!(app_dir.starts_with(temp.path()));
    assert!(ctx.layout.mods_root.starts_with(temp.path()));
    assert!(!app_dir.starts_with(&ship_ef));

    write_file(
        &ctx.menu_db,
        &menu_db(&["810001", "810002"], &[("910001", &["820001"])]),
    );
    let mut pager = BuildMenuPagerDialog::open(
        &res,
        Lang::English,
        ctx,
        BuildMenuPagerOptions {
            parent: None,
            current_guid: "1010101".to_owned(),
            initial_menu: "500945".to_owned(),
        },
    )
    .expect("F63 opens");
    pager.test_set_picker_result("1010517");
    pager.handle_event(click_event(pager.form(), "$BMBOTTOMOBJECT"));
    pager.test_set_picker_cancel();
    pager.handle_event(click_event(pager.form(), "$BMBOTTOMOBJECT"));
    assert_eq!(pager.take_notice(), None);
    assert_eq!(pager.bottom_object(), "1010517");

    let (_temp58, ctx58, _app58) = temp_ctx(&res, Lang::English);
    let mut menu = NewMenuDialog::open(
        &res,
        Lang::English,
        ctx58,
        NewMenuOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("F58 opens");
    menu.test_set_picker_result("1010101");
    menu.handle_event(click_event(menu.form(), "$BTMENUADD"));
    menu.test_set_picker_result("1010102");
    menu.handle_event(instance_click_event(menu.form(), "F58-I0026"));
    assert_eq!(menu.take_notice(), None);

    let (_temp59, ctx59, _app59) = temp_ctx(&res, Lang::English);
    let mut chain = NewProdChainDialog::open(
        &res,
        Lang::English,
        ctx59,
        NewProdChainOptions {
            new: true,
            ..Default::default()
        },
    )
    .expect("F59 opens");
    chain.test_set_picker_result("1010101");
    chain.handle_event(click_event(chain.form(), "$TIER1[1]"));
    assert_eq!(chain.take_notice(), None);

    for (index, path) in list_files.iter().enumerate() {
        let after = fs::read(path).expect("re-read shipped xml.list");
        assert_eq!(after, before_bytes[index], "{} unchanged", path.display());
    }
    for (index, folder) in watched.iter().enumerate() {
        let mut names: Vec<String> = fs::read_dir(ship_ef.join(folder))
            .expect("re-read shipped cache dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, before_names[index], "{folder} listing unchanged");
    }
    let _ = temp;
}
