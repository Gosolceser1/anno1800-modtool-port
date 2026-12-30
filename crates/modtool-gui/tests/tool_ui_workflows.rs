//! Cross-module workflow tests for the Wave 4E tool UIs (F48 effect list,
//! F54 XML search, F56 translator) driven through real Win32 dialogs together
//! with the shared helper dialogs (`GETUSERVALUES`, `YESNO`, `GETUSERGUID`)
//! and the picker cores (`QUICKFROMDICT`, `FILEDLG`).
//!
//! Every test uses synthetic fixtures in `tempfile` directories only; the
//! shipped `ModTool_5.5` tree is read-only and never written.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use modtool_features::translation::{ControlEditOutcome, GuiTranslations};
use modtool_gui::dialogs::{
    GetUserGuid, GetUserGuidOptions, GetUserValues, GetUserValuesOptions, YesNo, YesNoOptions,
    YesNoResult, set_used_guids, used_guids,
};
use modtool_gui::effectlist_ui::{
    ADD_OBJECTS_FILTER, EFFECT_LISTS_FILTER, EffectListDialog, EffectListOptions,
    read_effect_targets,
};
use modtool_gui::form::{Lang, WindowSpec};
use modtool_gui::loader::{LoadedCatalog, load_assets_file};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent};
use modtool_gui::packaging::{LANGUAGE_TEXT_FILES, validate_export_modops};
use modtool_gui::pickers::{
    FileDlgDialog, FileDlgOptions, QuickFromDictDialog, QuickFromDictOptions,
};
use modtool_gui::resources::Resources;
use modtool_gui::search_ui::{
    FilterHit, FilterPresets, FilterXmlDialog, FilterXmlOptions, FilterXmlResult,
};
use modtool_gui::texts::GameTexts;
use modtool_gui::translator_ui::{TranslatorOptions, TranslatorUi, gui_translator};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, EnumWindows, GW_OWNER, GetClassNameW, GetDlgItem, GetWindow, GetWindowRect, IsWindow,
    PostMessageW, SendMessageW, WM_CLOSE, WM_KEYDOWN,
};

const WS_POPUP: u32 = 0x8000_0000;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const NM_DBLCLK: i32 = -3;
const LVN_ITEMCHANGED: i32 = -101;
const CBN_SELCHANGE: u16 = 1;
const EN_CHANGE: u16 = 0x0300;

/// Synthetic catalog shared by the effect-list and search workflows:
/// 2 guildhouse items (300/301), a farm (200), a specialist (1040001),
/// 3 products (1010001..3), a factory (1030001) and a trade ship (1050001).
const CATALOG_XML: &str = r#"<AssetList><Assets>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>300</GUID><Name>Fireworker</Name></Standard><Item><Rarity>RarityCommon</Rarity></Item></Values></Asset>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>301</GUID><Name>Second Worker</Name></Standard><Item><Rarity>RarityRare</Rarity></Item></Values></Asset>
<Asset><Template>FarmBuilding</Template><Values><Standard><GUID>200</GUID><Name>Farm</Name></Standard><Building><AssociatedRegions>Moderate</AssociatedRegions></Building></Values></Asset>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1040001</GUID><Name>Specialist</Name></Standard><Item><AdditionalHappiness>5</AdditionalHappiness></Item><Item><Rarity>RarityCommon</Rarity></Item></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>1010001</GUID><Name>Grain</Name></Standard><StorageLevel>3</StorageLevel><IsAbstract>1</IsAbstract><FactoryOutputs><Item><Product>1010010</Product></Item><Item><Product>1010011</Product></Item></FactoryOutputs></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>1010002</GUID><Name>Hops</Name></Standard><StorageLevel>5</StorageLevel><IsAbstract>0</IsAbstract></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>1010003</GUID><Name>Grain Field</Name></Standard><StorageLevel>5</StorageLevel><IsAbstract>0</IsAbstract></Values></Asset>
<Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>1030001</GUID><Name>Mill</Name></Standard><StorageLevel>4</StorageLevel><FactoryInputs><Item><Product>1010001</Product></Item></FactoryInputs><FactoryOutputs><Item><Product>1010002</Product></Item></FactoryOutputs></Values></Asset>
<Asset><Template>TradeShip</Template><Values><Standard><GUID>1050001</GUID><Name>Schooner</Name></Standard><ItemContainer><StackLimit>50</StackLimit></ItemContainer></Values></Asset>
</Assets></AssetList>"#;

const TEXTS_XML: &str = r#"<TextExport><Texts>
<Text><GUID>300</GUID><Text>Fireworker</Text></Text>
<Text><GUID>301</GUID><Text>Second Worker</Text></Text>
<Text><GUID>200</GUID><Text>Farm</Text></Text>
<Text><GUID>1040001</GUID><Text>Specialist</Text></Text>
<Text><GUID>1010001</GUID><Text>Grain</Text></Text>
<Text><GUID>1010002</GUID><Text>Hops</Text></Text>
<Text><GUID>1010003</GUID><Text>Grain Field</Text></Text>
<Text><GUID>1030001</GUID><Text>Mill</Text></Text>
<Text><GUID>1050001</GUID><Text>Schooner</Text></Text>
<Text><GUID>RarityCommon</GUID><Text>Common</Text></Text>
<Text><GUID>RarityRare</GUID><Text>Rare</Text></Text>
</Texts></TextExport>"#;

const SEARCH_PRESETS: &str = ";Product\nStorageLevel;StorageLevel;text\nLevel;StorageLevel;int\nOutputs;FactoryOutputs/*/Product;guid_product\nAbstract;IsAbstract;bool\n;Item\nEffect;EffectTargets;guid\nHappiness;Item/AdditionalHappiness;int\n";
const SEARCH_BACKUP: &str = ";Product\nStorageLevel;StorageLevel;text\n";

const TRANSLATOR_SEED: &str = r#"<Translations>
  <Item><gui>Hello</gui><trans>Hallo</trans></Item>
  <Item><gui>World</gui><trans>Welt</trans></Item>
  <Item><gui>Close</gui><trans>Schließen</trans></Item>
</Translations>"#;

// ---------------------------------------------------------------------------
// Shared test helpers
// ---------------------------------------------------------------------------

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn make_parent(title: &'static str) -> NativeForm {
    let window = WindowSpec {
        title,
        width: 400,
        height: 300,
        style: WS_POPUP,
        exstyle: 0,
        color_key: 0,
        background: 0x00DA_CFA7,
        function: "TOOL_WORKFLOW_TEST_PARENT",
        source_line: 0,
    };
    NativeForm::create(
        &window,
        &[],
        &[],
        &resources(),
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

fn build_catalog(dir: &Path) -> LoadedCatalog {
    let path = dir.join("workflow_assets.xml");
    fs::write(&path, CATALOG_XML).unwrap();
    load_assets_file(&path, &mut |_| {}).expect("synthetic catalog loads")
}

fn build_texts(dir: &Path) -> GameTexts {
    let path = dir.join("workflow_texts.xml");
    fs::write(&path, TEXTS_XML).unwrap();
    GameTexts::load(&path).expect("synthetic texts load")
}

fn write_effect_list_file(editor_files: &Path, folder: &str, file: &str, targets: &[&str]) {
    let dir = editor_files.join(folder);
    fs::create_dir_all(&dir).unwrap();
    let items: String = targets
        .iter()
        .map(|guid| format!("<Item><GUID>{guid}</GUID></Item>"))
        .collect();
    let guid = file.split(' ').next().unwrap_or("0");
    let xml = format!(
        "<ModOps><ModOp GUID=\"6000018\" Type=\"AddNextSibling\"><Asset><Template>ItemEffectTargetPool</Template><Values><Standard><GUID>{guid}</GUID></Standard><ItemEffectTargetPool><EffectTargetGUIDs>{items}</EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset></ModOp></ModOps>"
    );
    fs::write(dir.join(file), xml).unwrap();
}

fn window_rect(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(hwnd, &mut rect) };
    (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

fn find_owned_dialog(parent: HWND) -> Option<HWND> {
    struct Search {
        parent: HWND,
        found: HWND,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        if unsafe { GetWindow(hwnd, GW_OWNER) } == search.parent {
            let mut class = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
            let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if name == "ModToolNativeGui" {
                search.found = hwnd;
                return 0;
            }
        }
        1
    }
    let mut search = Search {
        parent,
        found: std::ptr::null_mut(),
    };
    unsafe { EnumWindows(Some(callback), &mut search as *mut Search as LPARAM) };
    if search.found.is_null() {
        None
    } else {
        Some(search.found)
    }
}

fn wait_modal_dialog(parent: HWND) -> HWND {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(dialog) = find_owned_dialog(parent)
            && unsafe { IsWindowEnabled(parent) } == 0
        {
            return dialog;
        }
        assert!(Instant::now() < deadline, "dialog did not appear");
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ===========================================================================
// 1. Effect list creation -> packaging -> reopen round-trip
// ===========================================================================

#[test]
fn effect_list_creation_packaging_and_reopen_roundtrip() {
    let resources = resources();
    set_used_guids(&[]);
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("toolwf-effectlist");
    let loaded = build_catalog(temp.path());
    let texts = build_texts(temp.path());
    let editor_files = temp.path().join("EditorFiles");
    write_effect_list_file(
        &editor_files,
        "_lEffects",
        "500 [Guildhouse].xml",
        &["300", "301"],
    );
    let mods_root = temp.path().join("new_mods");

    let quickload = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        if filter == ADD_OBJECTS_FILTER && tag == 1 && mode == 1 {
            Some("Fireworker->300;Farm->200".to_owned())
        } else if filter == EFFECT_LISTS_FILTER && tag == 1 && mode == 1 {
            Some("Guildhouse->500".to_owned())
        } else if filter == EFFECT_LISTS_FILTER && tag == -1 && mode == 0 {
            Some("1400000000".to_owned())
        } else {
            None
        }
    };

    // F48 `$BTSAVELIST` name prompt composed with the real non-blocking
    // GETUSERVALUES core owned by the effect-list dialog.
    let owner_cell = Cell::new(0isize);
    let prompt_log: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let name_prompt = || -> Option<String> {
        let owner = owner_cell.get() as HWND;
        assert!(!owner.is_null(), "F48 dialog handle published before save");
        let mut prompt = GetUserValues::open(
            owner,
            Lang::English,
            &resources,
            &GetUserValuesOptions {
                text: "List Name",
                clean: false,
                ..Default::default()
            },
        )
        .expect("GETUSERVALUES opens owned by the F48 dialog");
        assert!(prompt.form.is_visible());
        prompt.form.set_text("$DUSERINPUT", "Workflow List");
        prompt.form.set_text("$DUSERINPUT2", "ignored description");
        let hwnd = prompt.form.hwnd as isize;
        let ok_id = prompt.form.control_id_for_var("$_OK").unwrap();
        assert!(prompt.handle_event(UiEvent::Command {
            window: hwnd,
            id: ok_id,
            code: 0,
        }));
        let result = prompt.result.clone();
        prompt_log.borrow_mut().push(
            result
                .as_ref()
                .map(|(name, desc)| format!("{name}|{desc}"))
                .unwrap_or_default(),
        );
        result.map(|(name, _)| name)
    };

    let options = EffectListOptions {
        loaded: Some(&loaded),
        editor_files: Some(&editor_files),
        mods_root: Some(&mods_root),
        quickload: Some(&quickload),
        name_prompt: Some(&name_prompt),
        ..EffectListOptions::new(&texts)
    };
    let mut dialog =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    owner_cell.set(dialog.form.hwnd as isize);
    assert!(dialog.form.is_visible());
    let hwnd = dialog.form.hwnd as isize;
    let click = |dialog: &mut EffectListDialog<'_>, var: &str| -> bool {
        let id = dialog.form.control_id_for_var(var).unwrap();
        dialog.handle_event(UiEvent::Command {
            window: hwnd,
            id,
            code: 0,
        })
    };

    // Add two farm/item objects and one effect-list file.
    assert!(!click(&mut dialog, "$BTADDTOLIST"));
    assert!(!click(&mut dialog, "$BTADDLIST"));
    assert_eq!(
        dialog.rows,
        vec![
            ("500".to_owned(), "LIST".to_owned(), "500".to_owned()),
            ("Farm".to_owned(), "Moderate".to_owned(), "200".to_owned()),
            ("Fireworker".to_owned(), "LIST".to_owned(), "300".to_owned()),
        ],
        "LVS_SORTASCENDING order: 500, Farm, Fireworker"
    );

    // Save: prompts through GETUSERVALUES, allocates legacy GUID 1400000000
    // and packages lst_workflow_list.
    assert!(click(&mut dialog, "$BTSAVELIST"));
    assert!(dialog.done);
    assert_eq!(dialog.result.as_deref(), Some("1400000000"));
    assert_eq!(used_guids(), vec![1_400_000_000]);
    assert_eq!(
        prompt_log.borrow().as_slice(),
        &["Workflow List|ignored description".to_owned()]
    );
    assert!(
        find_owned_dialog(dialog.form.hwnd).is_none(),
        "the composed GETUSERVALUES prompt was dropped"
    );

    let folder = mods_root.join("lst_workflow_list");
    assert!(folder.is_dir(), "packaged mod folder {}", folder.display());
    let assets_path = folder.join("data/config/export/main/asset/assets.xml");
    let assets_xml = fs::read_to_string(&assets_path).unwrap();
    assert!(assets_xml.contains("<ModOp GUID=\"6000018\" Type=\"AddNextSibling\">"));
    assert!(assets_xml.contains("<Template>ItemEffectTargetPool</Template>"));
    assert!(assets_xml.contains("<GUID>1400000000</GUID>"));
    assert!(assets_xml.contains("<Name>workflow_list</Name>"));
    assert!(assets_xml.contains("<Text>Effect List</Text>"));
    // The target list is the GUID column in ListView order: 500, 200, 300.
    assert!(assets_xml.contains(
        "<EffectTargetGUIDs><Item><GUID>500</GUID></Item><Item><GUID>200</GUID></Item><Item><GUID>300</GUID></Item></EffectTargetGUIDs>"
    ));
    validate_export_modops(&assets_xml).expect("packaged assets.xml passes validate_export_modops");
    let modops = modtool_mods::ModOpsDocument::parse(&assets_xml).unwrap();
    assert!(!modops.has_errors());
    assert!(modops.errors().next().is_none());
    assert_eq!(modops.ops().len(), 1);
    let op = &modops.ops()[0];
    assert!(op.is_type("AddNextSibling"));
    assert_eq!(op.guid_raw.as_deref(), Some("6000018"));
    assert_eq!(modops.standard_guids().len(), 1);
    assert_eq!(modops.standard_guids()[0].to_string(), "1400000000");

    let tag = fs::read_to_string(folder.join("modtool.tag")).unwrap();
    assert_eq!(tag, "[ModTool]\nEffect list\n\nGUIDs used:\n1400000000\n");
    for file in LANGUAGE_TEXT_FILES {
        let text_xml = fs::read_to_string(folder.join("data/config/gui").join(file)).unwrap();
        assert!(text_xml.contains("<GUID>1400000000</GUID>"), "{file}");
        assert!(text_xml.contains("<Text>Workflow List</Text>"), "{file}");
    }
    assert!(!folder.join("modinfo.json").exists());

    // The saved ModOps file parses back as an effect-target list.
    let targets = read_effect_targets(&assets_path).unwrap();
    assert_eq!(targets, vec!["500", "200", "300"]);
    drop(dialog);

    // Reopen round-trip: an editor would pick the packaged assets.xml up from
    // the `_lEffects` cache (`EFFECTLISTTOARRAY` copies it there; the port
    // leaves cache copies to the editor). Copy it under the saved GUID name,
    // then load it through `$BTLOADLIST`.
    fs::copy(
        &assets_path,
        editor_files
            .join("_lEffects")
            .join("1400000000 [Workflow List_MOD].xml"),
    )
    .unwrap();
    assert_eq!(
        read_effect_targets(
            &editor_files
                .join("_lEffects")
                .join("1400000000 [Workflow List_MOD].xml")
        )
        .unwrap(),
        vec!["500", "200", "300"]
    );

    let mut reopened =
        EffectListDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    owner_cell.set(reopened.form.hwnd as isize);
    let reopened_hwnd = reopened.form.hwnd as isize;
    let load_id = reopened.form.control_id_for_var("$BTLOADLIST").unwrap();
    assert!(!reopened.handle_event(UiEvent::Command {
        window: reopened_hwnd,
        id: load_id,
        code: 0,
    }));
    assert_eq!(
        reopened.rows,
        vec![
            ("500".to_owned(), "LIST".to_owned(), "500".to_owned()),
            ("Farm".to_owned(), "LIST".to_owned(), "200".to_owned()),
            (
                "Fireworker".to_owned(),
                "Common".to_owned(),
                "300".to_owned()
            ),
        ],
        "reloaded targets 500, 200, 300 with names/rarity resolved via catalog+texts"
    );
    assert_eq!(reopened.form.listview_count("$LVITEMLIST"), 3);
    // The reloaded 500 row is itself a loadable effect list (peek traces it).
    let row_500 = reopened.rows.iter().position(|row| row.2 == "500").unwrap();
    reopened.form.listview_select("$LVITEMLIST", row_500);
    assert_eq!(reopened.peek_guids(), vec!["300", "301"]);
    drop(reopened);
    set_used_guids(&[]);
}

// ===========================================================================
// 2. Filter XML search -> result picker composition -> preset round-trip
// ===========================================================================

fn select_property(dialog: &mut FilterXmlDialog<'_>, name: &str) {
    let index = dialog
        .entries
        .iter()
        .position(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("property {name} not in {:?}", dialog.entries));
    dialog.form.comboex_select("$CBPROPERTY", index);
    let hwnd = dialog.form.hwnd as isize;
    let id = dialog.form.control_id_for_var("$CBPROPERTY").unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id,
        code: CBN_SELCHANGE,
    });
}

fn select_command(dialog: &mut FilterXmlDialog<'_>, raw: &str) {
    let count = dialog.form.comboex_count("$CBCOMMAND");
    for index in 0..count {
        dialog.form.comboex_select("$CBCOMMAND", index);
        if dialog.selected_command() == Some(raw) {
            let hwnd = dialog.form.hwnd as isize;
            let id = dialog.form.control_id_for_var("$CBCOMMAND").unwrap();
            dialog.handle_event(UiEvent::Command {
                window: hwnd,
                id,
                code: CBN_SELCHANGE,
            });
            return;
        }
    }
    panic!("command {raw:?} not offered");
}

fn click_button(dialog: &mut FilterXmlDialog<'_>, var: &str) -> bool {
    let hwnd = dialog.form.hwnd as isize;
    let id = dialog.form.control_id_for_var(var).unwrap();
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id,
        code: 0,
    })
}

#[test]
fn filterxml_search_via_quickfromdict_then_preset_roundtrip() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("toolwf-search");
    let loaded = build_catalog(temp.path());
    let texts = build_texts(temp.path());
    let presets_file = temp.path().join("filter_all.txt");
    let backup_file = temp.path().join("filter_all.Backup");
    fs::write(&presets_file, SEARCH_PRESETS).unwrap();
    fs::write(&backup_file, SEARCH_BACKUP).unwrap();

    // F54 result / candidate picker composed with the real non-blocking
    // QUICKFROMDICT core owned by the FILTERXML dialog.
    let owner_cell = Cell::new(0isize);
    let pick_row = Cell::new(0usize);
    let picker_log: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
    let select_result = |hits: &[FilterHit]| -> Option<String> {
        let owner = owner_cell.get() as HWND;
        assert!(!owner.is_null(), "F54 dialog handle published");
        assert!(
            unsafe { IsWindow(owner) } != 0,
            "F54 dialog alive during pick"
        );
        let choices: Vec<String> = hits.iter().map(|hit| hit.guid.clone()).collect();
        let mut picker = QuickFromDictDialog::open(
            &resources,
            Lang::English,
            owner,
            &QuickFromDictOptions {
                title0: "Filter result",
                title1: "",
                choices: &choices,
                numsel: 1,
                checkboxes: 0,
                width: 400,
                height: 300,
                sort: false,
                show_regions: 0,
                single: 0,
                texts: &texts,
                region_of: None,
                template_of: None,
                is_mod_file: None,
            },
        )
        .expect("QuickFromDict picker opens owned by the FILTERXML dialog");
        assert!(picker.form.is_visible());
        assert_eq!(picker.form.listview_count("$QPICKLIST2"), hits.len());
        let row = pick_row.get().min(hits.len().saturating_sub(1));
        picker.form.listview_select("$QPICKLIST2", row);
        let hwnd = picker.form.hwnd as isize;
        assert!(picker.handle_event(UiEvent::Key {
            vk: VK_RETURN,
            ctrl: false,
            window: hwnd,
        }));
        let result = picker.result.clone();
        picker_log.borrow_mut().push(choices);
        result
    };
    let loaded_guids: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let load_object = |guid: &str| -> bool {
        loaded_guids.borrow_mut().push(guid.to_owned());
        true
    };
    let confirm_answers: RefCell<Vec<bool>> = RefCell::new(vec![true, true]);
    let confirm = |_question: &str| -> bool { confirm_answers.borrow_mut().remove(0) };
    let prompt_answers: RefCell<Vec<Option<(String, String)>>> =
        RefCell::new(vec![Some(("Custom Preset".to_owned(), "int".to_owned()))]);
    let prompt_defaults: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    let preset_prompt = |name: &str, kind: &str| -> Option<(String, String)> {
        prompt_defaults
            .borrow_mut()
            .push((name.to_owned(), kind.to_owned()));
        prompt_answers.borrow_mut().remove(0)
    };
    let options = FilterXmlOptions {
        confirm: Some(&confirm),
        preset_prompt: Some(&preset_prompt),
        select_result: Some(&select_result),
        load_object: Some(&load_object),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };

    // --- Scenario A: Product search "StorageLevel greater than 3".
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    owner_cell.set(dialog.form.hwnd as isize);
    assert_eq!(
        filterxml_radio(&mut dialog, 1),
        ";Product",
        "Product radio selected"
    );
    // "Level" is the int-typed preset for Values//StorageLevel.
    select_property(&mut dialog, "Level");
    assert_eq!(dialog.cur_type, 1);
    assert_eq!(dialog.form.text("$VALLABEL"), "Number");
    dialog.form.set_text("$IVALUE", "3");
    select_command(&mut dialog, "greater than");
    pick_row.set(1); // choose the second hit: 1010003 "Grain Field"
    assert!(click_button(&mut dialog, "$BTSEARCHXML"));
    assert!(dialog.done);
    assert_eq!(
        dialog.result,
        FilterXmlResult::OpenAsset("1010003".to_owned())
    );
    assert_eq!(
        dialog.hits,
        vec![
            FilterHit {
                guid: "1010002".to_owned(),
                name: "Hops".to_owned(),
                file_name: "1010002 [Hops].xml".to_owned(),
            },
            FilterHit {
                guid: "1010003".to_owned(),
                name: "Grain Field".to_owned(),
                file_name: "1010003 [Grain Field].xml".to_owned(),
            },
        ]
    );
    assert_eq!(loaded_guids.borrow().as_slice(), &["1010003".to_owned()]);
    assert_eq!(
        picker_log.borrow().last().unwrap(),
        &vec!["1010002".to_owned(), "1010003".to_owned()],
        "the composed QUICKFROMDICT offered the search hits"
    );
    assert_eq!(dialog.settings.value, "3");
    assert_eq!(dialog.settings.value_xml, "StorageLevel");
    assert!(find_owned_dialog(dialog.form.hwnd).is_none());
    drop(dialog);

    // --- Scenario B: Item "Effect" GUID property, live lookup for "Grain"
    // yields two candidates, $BTMULTICHOOSE runs the multi-entry picker
    // (also through QUICKFROMDICT, here with two rows).
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    owner_cell.set(dialog.form.hwnd as isize);
    filterxml_radio(&mut dialog, 4);
    select_property(&mut dialog, "Effect");
    assert_eq!((dialog.cur_type, dialog.current_mode), (3, 1));
    let hwnd = dialog.form.hwnd as isize;
    let value_id = dialog.form.control_id_for_var("$IVALUE").unwrap();
    dialog.form.set_text("$IVALUE", "Grain");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.candidates, vec!["1010001", "1010003"]);
    assert_eq!(dialog.form.text("$BTMULTICHOOSE"), "2");
    pick_row.set(0);
    assert!(!click_button(&mut dialog, "$BTMULTICHOOSE"));
    assert_eq!(dialog.form.text("$IVALUE"), "1010001");
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Grain");
    assert_eq!(
        picker_log.borrow().last().unwrap(),
        &vec!["1010001".to_owned(), "1010003".to_owned()]
    );
    // Cancel with Escape: no result.
    assert!(dialog.handle_event(UiEvent::Key {
        vk: VK_ESCAPE,
        ctrl: false,
        window: hwnd,
    }));
    assert!(dialog.done);
    assert_eq!(dialog.result, FilterXmlResult::Cancelled);
    drop(dialog);

    // --- Scenario C: save a preset from a typed XML path, verify the file
    // and a fresh dialog reload, then delete it again.
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    owner_cell.set(dialog.form.hwnd as isize);
    filterxml_radio(&mut dialog, 1);
    select_property(&mut dialog, "StorageLevel");
    dialog.form.set_text("$IVALUEXML", "Custom/Path");
    let save_id = *dialog.form.menu_items.get("$M_DEFFLTSAVE").unwrap();
    let dialog_hwnd = dialog.form.hwnd as isize;
    assert!(!dialog.handle_event(UiEvent::MenuCommand {
        window: dialog_hwnd,
        id: save_id,
    }));
    assert_eq!(
        prompt_defaults.borrow().last().cloned(),
        Some(("Custom".to_owned(), "text".to_owned()))
    );
    let saved_file = fs::read_to_string(&presets_file).unwrap();
    let lines: Vec<&str> = saved_file.lines().collect();
    let header = lines.iter().position(|line| *line == ";Product").unwrap();
    assert_eq!(lines[header + 1], "Custom Preset;Custom/Path;int");
    assert_eq!(dialog.entries.len(), 5);
    assert_eq!(
        dialog.entries[dialog.form.comboex_selected("$CBPROPERTY").unwrap() as usize].name,
        "Custom Preset"
    );
    assert_eq!(dialog.cur_type, 1, "saved type 'int' applied to the entry");
    assert_eq!(dialog.form.text("$VALLABEL"), "Number");
    assert_eq!(dialog.form.text("$IVALUEXML"), "Custom/Path");
    // Pure FilterPresets reload sees the saved entry.
    let reloaded = FilterPresets::load(&presets_file).unwrap();
    let product_entries = reloaded.entries_for(1);
    assert!(product_entries.iter().any(|entry| {
        entry.name == "Custom Preset" && entry.xml_path == "Custom/Path" && entry.kind == "int"
    }));
    drop(dialog);

    // A fresh dialog picks the saved preset up and deletes it again.
    let mut fresh =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    owner_cell.set(fresh.form.hwnd as isize);
    filterxml_radio(&mut fresh, 1);
    select_property(&mut fresh, "Custom Preset");
    assert_eq!((fresh.cur_type, fresh.settings.property), (1, 0));
    assert_eq!(fresh.form.text("$VALLABEL"), "Number");
    assert_eq!(fresh.form.text("$IVALUEXML"), "Custom/Path");
    let delete_id = *fresh.form.menu_items.get("$M_DEFFLTDELETE").unwrap();
    let fresh_hwnd = fresh.form.hwnd as isize;
    assert!(!fresh.handle_event(UiEvent::MenuCommand {
        window: fresh_hwnd,
        id: delete_id,
    }));
    let deleted_file = fs::read_to_string(&presets_file).unwrap();
    assert!(!deleted_file.contains("Custom/Path"));
    assert_eq!(fresh.entries.len(), 4);
    assert!(
        fresh
            .entries
            .iter()
            .all(|entry| entry.name != "Custom Preset")
    );
    let after_delete = FilterPresets::load(&presets_file).unwrap();
    assert!(
        after_delete
            .entries_for(1)
            .iter()
            .all(|entry| entry.xml_path != "Custom/Path")
    );
    assert!(
        after_delete
            .entries_for(1)
            .iter()
            .any(|entry| entry.name == "StorageLevel")
    );
}

/// Click a `$CBEDITOR[n]` radio and return the resulting `$CMDSTRING`.
fn filterxml_radio(dialog: &mut FilterXmlDialog<'_>, mode: i32) -> String {
    let hwnd = dialog.form.hwnd as isize;
    let var = format!("$CBEDITOR[{mode}]");
    let id = dialog.form.control_id_for_var(&var).unwrap();
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id,
        code: 0,
    }));
    assert!(dialog.form.is_checked(&var));
    dialog.command_string.clone()
}

// ===========================================================================
// 3. Translator edit -> language file -> reset / outcome / language switch
// ===========================================================================

fn write_translator_seed(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let seed = dir.join("trans_ger.xml");
    fs::write(&seed, TRANSLATOR_SEED).unwrap();
    seed
}

#[test]
fn translator_edit_persist_reset_and_blocking_outcome() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("toolwf-translator");
    let seed_dir = temp.path().join("res");
    let seed_file = write_translator_seed(&seed_dir);
    let app_dir = temp.path().join("app");
    let local_file = app_dir.join("local").join("trans_eng.xml");

    // The translator's edit prompt composed with the real non-blocking
    // GETUSERVALUES core (first input used as the new translation text).
    let owner_cell = Cell::new(0isize);
    let prompt_calls = Cell::new(0usize);
    let edit_prompt = |old: &str| -> Option<String> {
        prompt_calls.set(prompt_calls.get() + 1);
        let owner = owner_cell.get() as HWND;
        assert!(!owner.is_null(), "F56 panel handle published");
        let mut prompt = GetUserValues::open(
            owner,
            Lang::English,
            &resources,
            &GetUserValuesOptions {
                text: "Enter translation",
                default_name: old,
                clean: false,
                ..Default::default()
            },
        )
        .expect("GETUSERVALUES opens owned by the translator panel");
        assert_eq!(
            prompt.form.text("$DUSERINPUT"),
            old,
            "prompt default = old text"
        );
        prompt.form.set_text("$DUSERINPUT", "Hallo Welt");
        let hwnd = prompt.form.hwnd as isize;
        let ok_id = prompt.form.control_id_for_var("$_OK").unwrap();
        assert!(prompt.handle_event(UiEvent::Command {
            window: hwnd,
            id: ok_id,
            code: 0,
        }));
        prompt.result.map(|(name, _)| name)
    };
    let set_lang_calls = Cell::new(0usize);
    let set_lang = || set_lang_calls.set(set_lang_calls.get() + 1);
    let options = TranslatorOptions {
        app_dir: &app_dir,
        res_dir: Some(&seed_dir),
        edit_prompt: Some(&edit_prompt),
        set_lang: Some(&set_lang),
    };
    let mut panel = TranslatorUi::open(parent.hwnd, Lang::English, &resources, &options)
        .expect("translator panel opens with the synthetic seed");
    owner_cell.set(panel.form.hwnd as isize);
    assert_eq!(panel.local_file, local_file);
    assert_eq!(
        panel.rows,
        vec![
            ("Hello".to_owned(), "Hello".to_owned()),
            ("World".to_owned(), "World".to_owned()),
            ("Close".to_owned(), "Close".to_owned()),
        ],
        "create_language_xml seeds <trans> = <gui>"
    );
    assert_eq!(panel.form.listview_count("$LTRANS"), 3);
    assert_eq!(set_lang_calls.get(), 0);

    // Double-click row 0 -> composed GETUSERVALUES prompt -> cell + XML.
    panel.form.listview_select("$LTRANS", 0);
    let panel_hwnd = panel.form.hwnd as isize;
    let lv_id = panel.form.control_id_for_var("$LTRANS").unwrap();
    assert!(!panel.handle_event(UiEvent::Notify {
        window: panel_hwnd,
        id: lv_id,
        code: NM_DBLCLK as u32,
    }));
    assert_eq!(prompt_calls.get(), 1);
    assert_eq!(panel.form.listview_cell("$LTRANS", 0, 1), "Hallo Welt");
    assert_eq!(panel.rows[0].1, "Hallo Welt");
    assert_eq!(set_lang_calls.get(), 1);
    assert!(panel.changed);
    let on_disk = GuiTranslations::load(&local_file).unwrap();
    assert_eq!(on_disk.get("Hello"), Some("Hallo Welt"));
    assert!(find_owned_dialog(panel.form.hwnd).is_none());

    // Control-click edit branch order: old translation value, then GUI key,
    // then a new mapping.
    let outcome = panel.control_clicked("Hallo Welt", "Hallo Erde").unwrap();
    assert_eq!(outcome, ControlEditOutcome::UpdatedByTranslation(1));
    assert_eq!(
        GuiTranslations::load(&local_file).unwrap().get("Hello"),
        Some("Hallo Erde")
    );
    let outcome = panel.control_clicked("Hello", "Hi").unwrap();
    assert_eq!(outcome, ControlEditOutcome::UpdatedByGui(1));
    assert_eq!(
        GuiTranslations::load(&local_file).unwrap().get("Hello"),
        Some("Hi")
    );
    let outcome = panel.control_clicked("Unmapped", "Neu").unwrap();
    assert_eq!(outcome, ControlEditOutcome::Added);
    assert_eq!(panel.rows.len(), 4);
    assert_eq!(
        GuiTranslations::load(&local_file).unwrap().get("Unmapped"),
        Some("Neu")
    );
    assert_eq!(set_lang_calls.get(), 4);

    // Reset restores the three-item skeleton.
    panel.reset().expect("reset succeeds");
    assert_eq!(panel.resets, 1);
    assert_eq!(panel.rows.len(), 3);
    assert_eq!(
        panel.rows,
        vec![
            ("Hello".to_owned(), "Hello".to_owned()),
            ("World".to_owned(), "World".to_owned()),
            ("Close".to_owned(), "Close".to_owned()),
        ]
    );
    let after_reset = GuiTranslations::load(&local_file).unwrap();
    assert_eq!(after_reset.get("Hello"), Some("Hello"));
    assert_eq!(after_reset.get("Unmapped"), None);
    assert!(panel.edit_row(1, "Erde").unwrap());
    assert_eq!(
        GuiTranslations::load(&local_file).unwrap().get("World"),
        Some("Erde")
    );
    drop(panel);

    // Blocking helper outcome via a helper thread: BM_CLICK on Reset (first
    // control, id 1000), then Esc (posted WM_KEYDOWN) to finish.
    let app_dir2 = temp.path().join("app_blocking");
    let expected_local = app_dir2.join("local").join("trans_eng.xml");
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        let reload = unsafe { GetDlgItem(dialog, 1000) };
        assert!(!reload.is_null(), "$RELOAD button exists");
        unsafe {
            SendMessageW(reload, BM_CLICK, 0, 0);
            SendMessageW(reload, BM_CLICK, 0, 0);
            PostMessageW(dialog, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        }
    });
    let blocking_options = TranslatorOptions::new(&app_dir2);
    let outcome = gui_translator(parent.hwnd, Lang::English, &resources, &blocking_options)
        .expect("blocking gui_translator");
    driver.join().unwrap();
    assert_eq!(
        outcome,
        modtool_gui::translator_ui::TranslatorOutcome {
            changed: true,
            resets: 2,
            file: expected_local.clone(),
        }
    );
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(find_owned_dialog(parent.hwnd).is_none());
    assert!(expected_local.is_file());

    // Language switch: German panel uses local/trans_ger.xml; its Reset
    // copies the seed fixture byte-for-byte.
    let app_dir_de = temp.path().join("app_de");
    let options_de = TranslatorOptions {
        app_dir: &app_dir_de,
        res_dir: Some(&seed_dir),
        edit_prompt: None,
        set_lang: None,
    };
    let mut german = TranslatorUi::open(parent.hwnd, Lang::German, &resources, &options_de)
        .expect("German panel opens");
    let local_de = app_dir_de.join("local").join("trans_ger.xml");
    assert_eq!(german.local_file, local_de);
    assert_eq!(german.form.text("$CLOSESAVE"), "Schließen");
    assert_eq!(german.rows.len(), 3);
    assert!(german.edit_row(0, "Geändert").unwrap());
    assert_ne!(fs::read(&local_de).unwrap(), fs::read(&seed_file).unwrap());
    german.reset().expect("German reset copies the seed");
    assert_eq!(
        fs::read(&local_de).unwrap(),
        fs::read(&seed_file).unwrap(),
        "German reset restores trans_ger.xml byte-for-byte"
    );
    assert_eq!(german.rows[0].1, "Hallo");
    let close_id = german.form.control_id_for_var("$CLOSESAVE").unwrap();
    let german_hwnd = german.form.hwnd as isize;
    assert!(german.handle_event(UiEvent::Command {
        window: german_hwnd,
        id: close_id,
        code: 0,
    }));
    assert!(german.done);
}

// ===========================================================================
// 4. Shared helper dialogs + pickers composed across several live forms
// ===========================================================================

#[test]
fn shared_dialogs_and_pickers_work_together_without_interference() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("toolwf-shared");

    // Five non-blocking native dialogs, all owned by the same parent.
    let mut yesno = YesNo::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &YesNoOptions {
            header: "Question",
            text: "Proceed with the workflow?",
            ..Default::default()
        },
    )
    .expect("YESNO opens");
    let mut name_dialog = GetUserValues::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserValuesOptions {
            text: "New Trader Name",
            clean: true,
            ..Default::default()
        },
    )
    .expect("GETUSERVALUES opens");
    let mut guid_dialog = GetUserGuid::open(
        parent.hwnd,
        Lang::English,
        &resources,
        &GetUserGuidOptions {
            text: "New GUID:",
            default: "2000100000",
        },
    )
    .expect("GETUSERGUID opens");
    let texts = GameTexts::default();
    let picks = vec!["101".to_owned(), "102".to_owned(), "103".to_owned()];
    let mut quick = QuickFromDictDialog::open(
        &resources,
        Lang::English,
        parent.hwnd,
        &QuickFromDictOptions {
            title0: "Pick two",
            title1: "items",
            choices: &picks,
            numsel: 2,
            checkboxes: 1,
            width: 400,
            height: 300,
            sort: false,
            show_regions: 0,
            single: 0,
            texts: &texts,
            region_of: None,
            template_of: None,
            is_mod_file: None,
        },
    )
    .expect("QUICKFROMDICT opens");

    // FileDlg over a temp folder with two matching files and one other.
    let workspace = temp.path().join("workspace");
    fs::create_dir_all(&workspace).unwrap();
    fs::write(workspace.join("beta.txt"), "b").unwrap();
    fs::write(workspace.join("alpha.txt"), "a").unwrap();
    fs::write(workspace.join("notes.log"), "l").unwrap();
    let folder_text = workspace.to_string_lossy().into_owned();
    let mut file_dialog = FileDlgDialog::open(
        &resources,
        Lang::English,
        parent.hwnd,
        &FileDlgOptions {
            title: "Workspace",
            folder: &folder_text,
            filter: "*.txt",
            must_exist: false,
        },
    )
    .expect("FILEDLG opens");

    let handles = [
        yesno.form.hwnd,
        name_dialog.form.hwnd,
        guid_dialog.form.hwnd,
        quick.form.hwnd,
        file_dialog.form.hwnd,
    ];
    for (index, &handle) in handles.iter().enumerate() {
        assert!(!handle.is_null(), "form {index} created");
        for (other, &other_handle) in handles.iter().enumerate() {
            if index != other {
                assert_ne!(handle, other_handle, "distinct window handles");
            }
        }
    }
    assert!(yesno.form.is_visible());
    assert!(name_dialog.form.is_visible());
    assert!(guid_dialog.form.is_visible());
    assert!(quick.form.is_visible());
    assert!(file_dialog.form.is_visible());

    // 1. YESNO: click No -> No (2); the other four forms stay open.
    let yn_hwnd = yesno.form.hwnd as isize;
    let no_id = yesno.form.control_id_for_var("$_NO").unwrap();
    assert!(yesno.handle_event(UiEvent::Command {
        window: yn_hwnd,
        id: no_id,
        code: 0,
    }));
    assert_eq!(yesno.result, YesNoResult::No);
    assert!(yesno.done);
    assert!(!name_dialog.done && !guid_dialog.done && !quick.done && !file_dialog.done);

    // 2. GETUSERVALUES: fill both fields, click OK -> cleaned name|desc.
    name_dialog.form.set_text("$DUSERINPUT", "My Trader");
    name_dialog.form.set_text("$DUSERINPUT2", "A nice shop.");
    let name_hwnd = name_dialog.form.hwnd as isize;
    let ok_id = name_dialog.form.control_id_for_var("$_OK").unwrap();
    // A command aimed at another dialog's window must not affect this one.
    assert!(!name_dialog.handle_event(UiEvent::Command {
        window: yn_hwnd,
        id: ok_id,
        code: 0,
    }));
    assert!(!name_dialog.done);
    assert!(name_dialog.handle_event(UiEvent::Command {
        window: name_hwnd,
        id: ok_id,
        code: 0,
    }));
    assert_eq!(
        name_dialog.result,
        Some(("my_trader".to_owned(), "a_nice_shop_".to_owned()))
    );
    assert!(!guid_dialog.done && !quick.done && !file_dialog.done);

    // 3. GETUSERGUID: invalid -> 750 ms message -> restored -> valid accepted.
    guid_dialog.form.set_text("$DUSERINPUT", "not-a-guid");
    let guid_hwnd = guid_dialog.form.hwnd as isize;
    assert!(!guid_dialog.handle_event(UiEvent::Key {
        vk: VK_RETURN,
        ctrl: false,
        window: guid_hwnd,
    }));
    assert_eq!(guid_dialog.form.text("$DTEXT"), "invalid");
    let until = guid_dialog.invalid_until.expect("invalid timer armed");
    assert!(!guid_dialog.tick_at(until - Duration::from_millis(1)));
    guid_dialog.tick_at(until);
    assert_eq!(guid_dialog.form.text("$DTEXT"), "New GUID:");
    guid_dialog.form.set_text("$DUSERINPUT", "2000100123");
    assert!(guid_dialog.handle_event(UiEvent::Key {
        vk: VK_RETURN,
        ctrl: false,
        window: guid_hwnd,
    }));
    assert_eq!(guid_dialog.result.as_deref(), Some("2000100123"));
    assert!(!quick.done && !file_dialog.done);

    // 4. QUICKFROMDICT: OK disabled until exactly two rows are checked.
    let quick_hwnd = quick.form.hwnd as isize;
    let list_id = quick.form.control_id_for_var("$QPICKLIST2").unwrap();
    assert!(!quick.ok_enabled());
    assert!(!quick.form.is_enabled_var("$OK"));
    quick.form.listview_set_checked("$QPICKLIST2", 0, true);
    quick.form.listview_set_checked("$QPICKLIST2", 2, true);
    assert!(!quick.handle_event(UiEvent::Notify {
        window: quick_hwnd,
        id: list_id,
        code: LVN_ITEMCHANGED as u32,
    }));
    assert!(quick.ok_enabled());
    assert!(quick.form.is_enabled_var("$OK"));
    assert!(quick.handle_event(UiEvent::Key {
        vk: VK_RETURN,
        ctrl: false,
        window: quick_hwnd,
    }));
    assert_eq!(quick.result.as_deref(), Some("101|103"));
    assert!(!file_dialog.done);

    // 5. FILEDLG: two matching files listed (alpha.txt, beta.txt); double-click
    // the first row -> folder + name.
    assert_eq!(file_dialog.form.listview_count("$LIST"), 2);
    assert_eq!(file_dialog.form.listview_cell("$LIST", 0, 0), "alpha.txt");
    assert_eq!(file_dialog.form.listview_cell("$LIST", 1, 0), "beta.txt");
    file_dialog.form.listview_select("$LIST", 0);
    let file_hwnd = file_dialog.form.hwnd as isize;
    let file_list_id = file_dialog.form.control_id_for_var("$LIST").unwrap();
    assert!(file_dialog.handle_event(UiEvent::Notify {
        window: file_hwnd,
        id: file_list_id,
        code: NM_DBLCLK as u32,
    }));
    let expected = format!("{folder_text}\\alpha.txt");
    assert_eq!(file_dialog.result.as_deref(), Some(expected.as_str()));
    assert!(file_dialog.accepted);

    // Parent window was never disabled by the non-blocking cores and is
    // still alive after all five dialogs finish.
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(unsafe { IsWindow(parent.hwnd) } != 0);
    drop(quick);
    drop(file_dialog);
    drop(guid_dialog);
    drop(name_dialog);
    drop(yesno);
    assert!(unsafe { IsWindow(parent.hwnd) } != 0);
}

#[test]
fn blocking_yesno_modal_composes_with_workflow_parent() {
    // Blocking YESNO (dialogs.rs) driven by a real posted 'Y' while a temp
    // parent is disabled; confirms the blocking wrapper composes with the
    // workflow parent used by the other tests.
    let resources = resources();
    let parent = make_parent("toolwf-blocking");
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0);
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, 0x59 /* Y */, 0);
        }
    });
    let answer = modtool_gui::dialogs::yes_no(
        parent.hwnd,
        Lang::English,
        &resources,
        &YesNoOptions {
            header: "Confirm",
            text: "Run the workflow?",
            ..Default::default()
        },
    );
    driver.join().unwrap();
    assert_eq!(answer, YesNoResult::Yes);
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(find_owned_dialog(parent.hwnd).is_none());
    // A stray WM_CLOSE on the parent is safe after the modal loop finishes.
    unsafe {
        PostMessageW(parent.hwnd, WM_CLOSE, 0, 0);
    }
    let _ = window_rect(parent.hwnd);
}
