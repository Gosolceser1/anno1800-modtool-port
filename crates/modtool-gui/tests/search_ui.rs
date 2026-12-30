//! Native Win32 tests for the `FILTERXML` XML search tool (F54).

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use modtool_gui::dialogs::{active_desaturation, set_desaturation_override};
use modtool_gui::form::{Lang, WindowSpec};
use modtool_gui::loader::{LoadedCatalog, load_assets_file};
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::quickload::quickload_work_root;
use modtool_gui::resources::Resources;
use modtool_gui::search_ui::{
    FilterHit, FilterPresets, FilterXmlDialog, FilterXmlOptions, FilterXmlResult,
    filter_result_lines, filter_result_list_path, filter_xml, get_choice_array,
    parse_filter_result_guid, parse_filter_result_guids, pick_filter_result_with,
    preset_prompt_payload, write_filter_result_list,
};
use modtool_gui::texts::GameTexts;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetDC, GetTextColor, HDC, MapWindowPoints, ReleaseDC, SetTextColor,
};
use windows_sys::Win32::UI::Controls::TTM_GETTOOLCOUNT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetDlgCtrlID, GetDlgItem, GetWindow, GetWindowLongPtrW, GetWindowRect, IsWindow,
    IsWindowVisible, PostMessageW, SendMessageW, WM_CLOSE, WM_CTLCOLORSTATIC,
};

/// Serializes tests that read/write the shared sandbox
/// `<quickload_work_root>/EditorFiles/_gFilterObjects/xml.list`.
static SANDBOX_LOCK: Mutex<()> = Mutex::new(());

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WM_KEYDOWN: u32 = 0x0100;
const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;
const VK_TAB: usize = 0x09;
const CBN_SELCHANGE: u16 = 1;
const EN_CHANGE: u16 = 0x0300;
const GREEN: i32 = 10_547_360;
/// `$DB` foreground colour for text/int/bool properties (10526880).
const DB_GREY: i32 = 10_526_880;
/// `$DB` foreground colour for GUID properties (0).
const DB_BLACK: i32 = 0;
/// Initial DC text colour before `WM_CTLCOLORSTATIC` runs.
const SENTINEL: u32 = 0x0012_3456;

const CATALOG_XML: &str = r#"<AssetList><Assets>
<Asset><Template>Product</Template><Values><Standard><GUID>1010001</GUID><Name>Grain</Name></Standard>
<StorageLevel>3</StorageLevel><IsAbstract>1</IsAbstract>
<FactoryOutputs><Item><Product>1010010</Product></Item><Item><Product>1010011</Product></Item></FactoryOutputs>
<Costs><Item><Ingredient>1010002</Ingredient></Item></Costs>
<Building><AssociatedRegions>Moderate</AssociatedRegions></Building></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>1010002</GUID><Name>Hops</Name></Standard>
<StorageLevel>5</StorageLevel><IsAbstract>0</IsAbstract>
<Costs><Item><Ingredient>1010003</Ingredient></Item></Costs></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>1010003</GUID><Name>Grain Field</Name></Standard>
<StorageLevel>5</StorageLevel><IsAbstract>0</IsAbstract></Values></Asset>
<Asset><Template>FarmBuilding</Template><Values><Standard><GUID>1020001</GUID><Name>Grain Farm</Name></Standard>
<StorageLevel>3</StorageLevel><InfluenceCostType>Grain</InfluenceCostType><NeededFertility>1010101</NeededFertility>
<Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building></Values></Asset>
<Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>1030001</GUID><Name>Mill</Name></Standard>
<StorageLevel>4</StorageLevel><FactoryInputs><Item><Product>1010001</Product></Item></FactoryInputs>
<FactoryOutputs><Item><Product>1010002</Product></Item></FactoryOutputs>
<Building><AssociatedRegions>Moderate</AssociatedRegions></Building></Values></Asset>
<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1040001</GUID><Name>Fireworker</Name></Standard>
<Item><TradePrice>500</TradePrice><Rarity>RarityCommon</Rarity></Item>
<Item><AdditionalHappiness>5</AdditionalHappiness></Item>
<ReplaceInputs><Item><OldInput>1010001</OldInput><NewInput>1010002</NewInput></Item></ReplaceInputs>
</Values></Asset>
<Asset><Template>TradeShip</Template><Values><Standard><GUID>1050001</GUID><Name>Schooner</Name></Standard>
<ItemContainer><StackLimit>50</StackLimit></ItemContainer><Costs><Item><Ingredient>1010001</Ingredient></Item></Costs>
<Building><AssociatedRegions>Moderate</AssociatedRegions></Building></Values></Asset>
<Asset><Template>PublicServiceBuilding</Template><Values><Standard><GUID>1060001</GUID><Name>Marketplace</Name></Standard>
<StorageLevel>2</StorageLevel><Building><AssociatedRegions>Moderate</AssociatedRegions></Building></Values></Asset>
</Assets></AssetList>"#;

const TEXTS_XML: &str = r#"<TextExport><Texts>
<Text><GUID>1010001</GUID><Text>Grain</Text></Text>
<Text><GUID>1010002</GUID><Text>Hops</Text></Text>
<Text><GUID>1010003</GUID><Text>Grain Field</Text></Text>
<Text><GUID>1020001</GUID><Text>Grain Farm</Text></Text>
<Text><GUID>1030001</GUID><Text>Mill</Text></Text>
<Text><GUID>1040001</GUID><Text>Fireworker</Text></Text>
<Text><GUID>1050001</GUID><Text>Schooner</Text></Text>
<Text><GUID>1060001</GUID><Text>Marketplace</Text></Text>
</Texts></TextExport>"#;

const PRESETS_MIN: &str = ";Product\nStorageLevel;StorageLevel;text\n;Item\nG;G;bool\n";
const BACKUP_MIN: &str = ";Product\nStorageLevel;StorageLevel;text\n";

const PRESETS_FULL: &str = ";Product\nStorageLevel;StorageLevel;text\nOutputs;FactoryOutputs/*/Product;guid_product\nAbstract;IsAbstract;bool\nShips Stack Limit;../../Asset[./Template[contains(., 'Ship')]]/Values/ItemContainer/StackLimit;int\n;Farm\nStorageLevel;StorageLevel;text\nNeededFertility;NeededFertility;guid_Fertility\nInfluence;InfluenceCostType;text\n;Factory\nStorageLevel;StorageLevel;text\nInputs;FactoryInputs/*/Product;guid_product\n;Item\nEffect;EffectTargets;guid_target\nHappiness;Item/AdditionalHappiness;int\nReplace with;ReplaceInputs/*/NewInput;guid_product\n;Vehicle\nStackLimit;ItemContainer/StackLimit;int\n;Public\nStorageLevel;StorageLevel;text\n";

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
        function: "SEARCH_TEST_PARENT",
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

fn load_catalog(dir: &Path) -> LoadedCatalog {
    let path = dir.join("catalog_assets.xml");
    fs::write(&path, CATALOG_XML).unwrap();
    load_assets_file(&path, &mut |_| {}).expect("catalog loads")
}

fn load_texts(dir: &Path) -> GameTexts {
    let path = dir.join("texts_english.xml");
    fs::write(&path, TEXTS_XML).unwrap();
    GameTexts::load(&path).expect("texts load")
}

/// Write `presets_file` and `presets_backup_file` in `dir`.
fn write_presets(dir: &Path, presets: &str, backup: &str) -> (PathBuf, PathBuf) {
    let presets_file = dir.join("filter_all.txt");
    let backup_file = dir.join("filter_all.Backup");
    fs::write(&presets_file, presets).unwrap();
    fs::write(&backup_file, backup).unwrap();
    (presets_file, backup_file)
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

fn client_rect(dialog: HWND, child: HWND) -> (i32, i32, i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(child, &mut rect) };
    let mut points = [
        POINT {
            x: rect.left,
            y: rect.top,
        },
        POINT {
            x: rect.right,
            y: rect.bottom,
        },
    ];
    unsafe { MapWindowPoints(std::ptr::null_mut(), dialog, points.as_mut_ptr(), 2) };
    (
        points[0].x,
        points[0].y,
        points[1].x - points[0].x,
        points[1].y - points[0].y,
    )
}

fn style_of(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

fn exstyle_of(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn window_text(hwnd: HWND) -> String {
    let len = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd) };
    let mut buffer = vec![0u16; len.max(0) as usize + 1];
    let copied = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
            hwnd,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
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

/// Direct/descendant child windows of `dialog` with Win32 class `class`, in
/// ascending control-id (creation) order.
fn children_of_class(dialog: HWND, class: &str) -> Vec<HWND> {
    struct Search {
        class: String,
        list: Vec<(i32, isize)>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let search = unsafe { &mut *(lparam as *mut Search) };
        let mut name = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
        let name = String::from_utf16_lossy(&name[..len.max(0) as usize]);
        if name.eq_ignore_ascii_case(&search.class) {
            search
                .list
                .push((unsafe { GetDlgCtrlID(hwnd) }, hwnd as isize));
        }
        1
    }
    let mut search = Search {
        class: class.to_owned(),
        list: Vec::new(),
    };
    unsafe {
        EnumChildWindows(dialog, Some(callback), &mut search as *mut Search as LPARAM);
    }
    search.list.sort_by_key(|(id, _)| *id);
    search
        .list
        .into_iter()
        .map(|(_, hwnd)| hwnd as HWND)
        .collect()
}

fn child_by_class(dialog: HWND, class: &str, occurrence: usize) -> HWND {
    children_of_class(dialog, class)
        .get(occurrence)
        .copied()
        .unwrap_or_else(|| panic!("dialog has no {class} child #{occurrence}"))
}

/// Cross-thread-safe `WM_GETTEXT`.
fn control_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 512];
    let len = unsafe {
        SendMessageW(
            hwnd,
            0x000D, /* WM_GETTEXT */
            buffer.len(),
            buffer.as_mut_ptr() as isize,
        )
    };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn set_control_text(hwnd: HWND, text: &str) {
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SendMessageW(
            hwnd,
            0x000C, /* WM_SETTEXT */
            0,
            units.as_ptr() as isize,
        );
    }
}

fn combo_item(hwnd: HWND, index: usize) -> String {
    let mut buffer = [0u16; 128];
    let len = unsafe {
        SendMessageW(
            hwnd,
            0x0148, /* CB_GETLBTEXT */
            index,
            buffer.as_mut_ptr() as isize,
        )
    };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

/// Snapshot of the shipped `EditorFiles/_gFilterObjects` directory so tests
/// can prove the sandbox writer never touches it.
#[derive(Debug, PartialEq, Eq)]
struct ShippedFilterSnapshot {
    exists: bool,
    xml_upper: Option<Vec<u8>>,
    xml_lower: Option<Vec<u8>>,
}

fn shipped_filter_objects_snapshot() -> Option<ShippedFilterSnapshot> {
    let resources = resources();
    let root = resources.editor_files?;
    let dir = root.join("_gFilterObjects");
    Some(ShippedFilterSnapshot {
        exists: dir.exists(),
        xml_upper: fs::read(dir.join("xml.LIST")).ok(),
        xml_lower: fs::read(dir.join("xml.list")).ok(),
    })
}

fn send_command(dialog: &mut FilterXmlDialog<'_>, var: &str) -> bool {
    let hwnd = dialog.form.hwnd as isize;
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("no control {var}"));
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id,
        code: 0,
    })
}

fn send_notify(dialog: &mut FilterXmlDialog<'_>, var: &str, code: u16) -> bool {
    let hwnd = dialog.form.hwnd as isize;
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("no control {var}"));
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id,
        code,
    })
}

fn send_menu(dialog: &mut FilterXmlDialog<'_>, var: &str) -> bool {
    let hwnd = dialog.form.hwnd as isize;
    let id = *dialog
        .form
        .menu_items
        .get(var)
        .unwrap_or_else(|| panic!("no menu item {var}"));
    dialog.handle_event(UiEvent::MenuCommand { window: hwnd, id })
}

/// `0x00RRGGBB` (API convention) -> Win32 `COLORREF` `0x00BBGGRR`.
fn colorref(rgb: u32) -> u32 {
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

/// Send a synthetic `WM_CTLCOLORSTATIC` for `var` to the dialog form and
/// return the resulting DC text colour (the DC starts at `SENTINEL` so an
/// uncoloured control leaves it untouched).
fn ctlcolor_text(dialog: &FilterXmlDialog<'_>, var: &str, hdc: HDC) -> u32 {
    let form = &dialog.form;
    let child = form
        .hwnd_by_var(var)
        .unwrap_or_else(|| panic!("no control {var}"));
    unsafe {
        SetTextColor(hdc, SENTINEL);
        let brush = SendMessageW(form.hwnd, WM_CTLCOLORSTATIC, hdc as usize, child as isize);
        assert_ne!(brush, 0, "WM_CTLCOLORSTATIC returns a brush for {var}");
        GetTextColor(hdc) as u32
    }
}

fn tool_count(dialog: &FilterXmlDialog<'_>) -> usize {
    unsafe { SendMessageW(dialog.form.tooltip_hwnd(), TTM_GETTOOLCOUNT, 0, 0) as usize }
}

/// Open a fresh FILTERXML dialog and switch it to the Product radio (which
/// re-fills `$CBPROPERTY` with the `;Product` section).
fn open_on_product<'a>(
    parent: &NativeForm,
    resources: &'a Resources,
    options: &'a FilterXmlOptions<'a>,
) -> FilterXmlDialog<'a> {
    let mut dialog = FilterXmlDialog::open(parent.hwnd, Lang::English, resources, options).unwrap();
    send_command(&mut dialog, "$CBEDITOR[1]");
    dialog
}

fn select_property_by_name(dialog: &mut FilterXmlDialog<'_>, name: &str) -> usize {
    let index = dialog
        .entries
        .iter()
        .position(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("property {name} not in {:?}", dialog.entries));
    dialog.form.comboex_select("$CBPROPERTY", index);
    send_notify(dialog, "$CBPROPERTY", CBN_SELCHANGE);
    index
}

fn select_command_by_raw(dialog: &mut FilterXmlDialog<'_>, raw: &str) -> usize {
    let count = dialog.form.comboex_count("$CBCOMMAND");
    for index in 0..count {
        dialog.form.comboex_select("$CBCOMMAND", index);
        if dialog.selected_command() == Some(raw) {
            send_notify(dialog, "$CBCOMMAND", CBN_SELCHANGE);
            return index;
        }
    }
    panic!(
        "command {raw:?} not offered (selected {:?})",
        dialog.selected_command()
    );
}

#[test]
fn filterxml_window_layout_controls_and_initial_property() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-layout");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(temp.path(), PRESETS_MIN, BACKUP_MIN);
    let options = FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts);
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let form = &dialog.form;
    assert!(form.is_visible());

    // 632 x 280 at the main-shell centre (484, 206).
    let (px, py, _, _) = window_rect(parent.hwnd);
    let (x, y, w, h) = window_rect(form.hwnd);
    assert_eq!((x - px, y - py), (484, 206));
    assert_eq!((w, h), (632, 280));
    assert_eq!(style_of(form.hwnd) & WS_POPUP, WS_POPUP);
    assert_ne!(exstyle_of(form.hwnd) & WS_EX_LAYERED, 0);

    // Classes: 8 chrome + 8 labels (Static 16); 5 buttons + 7 radios + 2
    // groups (Button 14); 4 edits; 2 ComboBoxEx32 + 2 inner ComboBox.
    let children = inspect::children(form.hwnd);
    let count = |class: &str| children.iter().filter(|child| child.class == class).count();
    assert_eq!(count("Static"), 16, "8 chrome + 8 labels");
    assert_eq!(count("Button"), 14, "5 buttons + 7 radios + 2 groups");
    assert_eq!(count("Edit"), 4);
    assert_eq!(count("ComboBoxEx32"), 2);
    assert_eq!(
        count("ComboBox"),
        2,
        "inner combos of the ComboBoxEx controls"
    );

    let ctl = |instance: &str| form.hwnd_by_instance(instance).unwrap();
    let rect = |instance: &str| client_rect(form.hwnd, ctl(instance));
    assert_eq!(rect("FX-01"), (0, 0, 632, 40)); // top_clear.bmp
    assert_eq!(rect("FX-02"), (0, 40, 4, 240));
    assert_eq!(rect("FX-03"), (628, 40, 4, 240));
    assert_eq!(rect("FX-04"), (0, 276, 632, 4));
    assert_eq!(rect("FX-05"), (0, 264, 16, 16));
    assert_eq!(rect("FX-05B"), (616, 264, 16, 16));
    assert_eq!(rect("FX-06"), (0, 0, 16, 16));
    assert_eq!(rect("FX-07"), (616, 0, 16, 16));
    assert_eq!(rect("FX-08"), (16, 4, 524, 36)); // "Filter assets"
    assert_eq!(rect("FX-09"), (170, 220, 120, 32)); // $BTSEARCHXML
    assert_eq!(rect("FX-10"), (341, 220, 120, 32)); // $BTCANCEL
    assert_eq!(rect("FX-11"), (540, 220, 60, 32)); // "Import"
    assert_eq!(rect("FX-12"), (608, 220, 16, 32)); // $BTQUICK
    assert_eq!(rect("FX-13"), (16, -200, 600, 24)); // "Filter" (off-screen)
    assert_eq!(rect("FX-14"), (16, -176, 600, 64)); // group $WS_BORDER
    assert_eq!(rect("FX-15"), (48, -168, 150, 24)); // Product radio
    assert_eq!(rect("FX-16"), (48, -144, 150, 24)); // Farm
    assert_eq!(rect("FX-17"), (198, -168, 150, 24)); // Factory
    assert_eq!(rect("FX-18"), (198, -144, 150, 24)); // Item
    assert_eq!(rect("FX-19"), (348, -168, 150, 24)); // Vehicle
    assert_eq!(rect("FX-20"), (348, -144, 150, 24)); // Public
    assert_eq!(rect("FX-21"), (498, -168, 102, 48)); // All
    assert_eq!(rect("FX-22"), (-99, -99, 1, 1)); // closing group
    assert_eq!(rect("FX-23"), (16, 52, 156, 24)); // "Property"
    assert_eq!(rect("FX-24"), (352, 52, 92, 24)); // $VALLABEL
    assert_eq!(rect("FX-25"), (448, 52, 84, 24)); // $DB "Find"
    // Windows shrinks CBS_DROPDOWNLIST / ComboBoxEx windows to their closed
    // height, so only x/y/width are compared here (the requested drop-down
    // heights 175/250 are in the spec).
    let (cx, cy, cw, ch) = rect("FX-26");
    assert_eq!((cx, cy, cw), (16, 76, 188));
    assert!(ch > 0 && ch < 175, "closed combo height {ch}");
    let (cx, cy, cw, ch) = rect("FX-27");
    assert_eq!((cx, cy, cw), (208, 76, 140));
    assert!(ch > 0 && ch < 250, "closed combo height {ch}");
    assert_eq!(
        form.specs
            .iter()
            .find(|s| s.var == "$CBPROPERTY")
            .unwrap()
            .rect
            .h,
        175
    );
    assert_eq!(rect("FX-28"), (352, 76, 92, 22)); // $IVALUE
    assert_eq!(rect("FX-29"), (448, 76, 168, 22)); // $IVALUELABEL
    assert_eq!(rect("FX-30"), (552, 52, 64, 22)); // $BTMULTICHOOSE
    assert_eq!(rect("FX-31"), (16, 108, 600, 24)); // $VALDESC
    assert_eq!(rect("FX-32"), (16, 132, 372, 24));
    assert_eq!(rect("FX-33"), (16, 156, 112, 22)); // readonly prefix input
    assert_eq!(rect("FX-34"), (128, 156, 448, 22)); // $IVALUEXML
    assert_eq!(rect("FX-35"), (580, 156, 32, 22)); // $BTPROPSPOPUP

    // Texts.
    assert_eq!(window_text(ctl("FX-08")), "Filter assets");
    assert_eq!(window_text(ctl("FX-09")), "Search");
    assert_eq!(window_text(ctl("FX-10")), "Cancel");
    assert_eq!(window_text(ctl("FX-11")), "Import");
    assert_eq!(window_text(ctl("FX-12")), "");
    assert_eq!(window_text(ctl("FX-13")), "Filter");
    assert_eq!(window_text(ctl("FX-15")), "Product");
    assert_eq!(window_text(ctl("FX-16")), "Farm");
    assert_eq!(window_text(ctl("FX-17")), "Factory");
    assert_eq!(window_text(ctl("FX-18")), "Item");
    assert_eq!(window_text(ctl("FX-19")), "Vehicle");
    assert_eq!(window_text(ctl("FX-20")), "Public");
    assert_eq!(window_text(ctl("FX-21")), "All");
    assert_eq!(window_text(ctl("FX-23")), "Property");
    assert_eq!(window_text(ctl("FX-25")), "Find");
    assert_eq!(window_text(ctl("FX-32")), "XML Element to look up");
    assert_eq!(window_text(ctl("FX-33")), "Asset/Values//");
    assert_eq!(window_text(ctl("FX-35")), "...");

    // Styles / fonts / colours of representative controls.
    assert_eq!(
        style_of(ctl("FX-09")) & 0x10000,
        0x10000,
        "Search WS_TABSTOP"
    );
    assert_eq!(window_text(ctl("FX-09")), "Search");
    let search_spec = form.specs.iter().find(|s| s.var == "$BTSEARCHXML").unwrap();
    assert_eq!(search_spec.bg, GREEN);
    assert_eq!(search_spec.font.pt, 12.0);
    let (face, height) = inspect::font_face(ctl("FX-08")).unwrap();
    assert_eq!(
        (face.as_str(), height),
        ("Bookman Old Style", -27),
        "20 pt title"
    );
    let (face, height) = inspect::font_face(ctl("FX-23")).unwrap();
    assert_eq!(
        (face.as_str(), height),
        ("Bookman Old Style", -13),
        "10 pt bold"
    );
    let (face, height) = inspect::font_face(ctl("FX-28")).unwrap();
    assert_eq!((face.as_str(), height), ("Bookman Old Style", -13));
    assert_eq!(style_of(ctl("FX-33")) & 0x800, 0x800, "$ES_READONLY");
    assert_eq!(style_of(ctl("FX-33")) & 0x4, 0, "single-line input");
    let quick_spec = form.specs.iter().find(|s| s.var == "$BTQUICK").unwrap();
    assert_eq!(quick_spec.style_value, 128);
    assert_eq!(quick_spec.image, "bt_arr_right.png");
    let property_spec = form.specs.iter().find(|s| s.var == "$CBPROPERTY").unwrap();
    assert_eq!(
        property_spec.style_value, 259,
        "$CBS_SORT|$CBS_DROPDOWNLIST"
    );
    assert_eq!(property_spec.font.weight, 200);
    let all_spec = form.specs.iter().find(|s| s.var == "$CBEDITOR[7]").unwrap();
    assert!(all_spec.checked);
    assert_eq!(all_spec.style_value, 3072);
    assert_eq!(all_spec.font.pt, 12.0);
    assert!(form.is_checked("$CBEDITOR[7]"));
    assert_eq!(
        style_of(ctl("FX-15")) & 0xF,
        0x9,
        "radio BS_AUTORADIOBUTTON"
    );

    // Context menu (generated F54 menu table): 4 items / 3 commands.
    let menu = form
        .menu_for_var("$MFLTCONTEXT")
        .expect("preset context menu");
    assert_eq!(
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetMenuItemCount(menu) },
        4
    );
    for var in ["$M_DEFFLTDELETE", "$M_DEFFLTSAVE", "$M_DEFFLTRESTORE"] {
        assert!(form.menu_items.contains_key(var), "{var}");
    }

    // Initial FILLCOMBO for $DISPMODE = 7 ("*") over PRESETS_MIN yields two
    // entries in file order (a native ComboBoxEx32 keeps the insertion order
    // even with $CBS_SORT; the metadata follows the actual item order,
    // deviation 2): index 0 is "StorageLevel" (text).
    assert_eq!(dialog.display_mode, 7);
    assert_eq!(dialog.command_string, "*");
    assert_eq!(form.comboex_count("$CBPROPERTY"), 2);
    assert_eq!(
        dialog
            .entries
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        vec!["StorageLevel", "G"]
    );
    assert_eq!(dialog.cur_type, 0, "StorageLevel is text -> $CURTYPE = 0");
    assert_eq!(dialog.current_mode, 0);
    assert_eq!(form.text("$VALLABEL"), "Text");
    assert_eq!(form.text("$VALDESC"), "StorageLevel");
    assert_eq!(form.text("$IVALUEXML"), "StorageLevel");
    assert_eq!(form.text("$IVALUE"), "0", "initial $G_FLT_VALUE = 0");
    assert!(form.is_enabled_var("$IVALUE"));
    assert!(!form.is_enabled_var("$IVALUELABEL"));
    assert!(!form.is_visible_var("$BTMULTICHOOSE"));
    assert!(dialog.db_grey);
    assert_eq!(form.comboex_count("$CBCOMMAND"), 4);
    assert_eq!(dialog.selected_command(), Some("contains"));
    form.comboex_select("$CBCOMMAND", 1);
    assert_eq!(dialog.selected_command(), Some("does not contain"));
    assert_eq!(dialog.settings.value, "0", "$G_FLT_VALUE = 0 -> \"0\"");

    // Selecting combo index 1 ("G", bool) and notifying CBN_SELCHANGE applies
    // the boolean configuration: $IVALUE cleared + disabled, 2 commands.
    form.comboex_select("$CBPROPERTY", 1);
    assert!(!send_notify(&mut dialog, "$CBPROPERTY", CBN_SELCHANGE));
    assert_eq!(dialog.cur_type, 2);
    assert_eq!(dialog.current_mode, 0);
    assert_eq!(dialog.form.text("$VALLABEL"), "Boolean");
    assert_eq!(dialog.form.text("$VALDESC"), "G");
    assert_eq!(dialog.form.text("$IVALUEXML"), "G");
    assert_eq!(
        dialog.form.text("$IVALUE"),
        "",
        "bool clears $IVALUE (71012)"
    );
    assert!(!dialog.form.is_enabled_var("$IVALUE"));
    assert!(!dialog.form.is_enabled_var("$IVALUELABEL"));
    assert!(!dialog.form.is_visible_var("$BTMULTICHOOSE"));
    assert!(dialog.db_grey);
    assert_eq!(dialog.form.comboex_count("$CBCOMMAND"), 2);
    assert_eq!(dialog.selected_command(), Some("is true"));
    dialog.form.comboex_select("$CBCOMMAND", 1);
    assert_eq!(dialog.selected_command(), Some("is false"));

    // German captions from the shipped translation table.
    let german = FilterXmlDialog::open(parent.hwnd, Lang::German, &resources, &options).unwrap();
    let gtext = |instance: &str| window_text(german.form.hwnd_by_instance(instance).unwrap());
    assert_eq!(gtext("FX-08"), "Assets suchen");
    assert_eq!(gtext("FX-09"), "Suche");
    assert_eq!(gtext("FX-10"), "Abbruch");
    assert_eq!(gtext("FX-11"), "Import");
    assert_eq!(gtext("FX-13"), "Filter");
    assert_eq!(gtext("FX-15"), "Produkt");
    assert_eq!(gtext("FX-17"), "Fabrik");
    assert_eq!(gtext("FX-19"), "Schiff");
    assert_eq!(gtext("FX-20"), "Öffentlich");
    assert_eq!(gtext("FX-21"), "ALLE");
    assert_eq!(gtext("FX-23"), "Eigenschaft");
    // $VALLABEL was "Value"/"Wert" at creation; the property refresh replaced
    // it with GT("Text") for the initial StorageLevel (text) property.
    assert_eq!(gtext("FX-24"), "Text");
    assert_eq!(gtext("FX-26"), "");
    assert_eq!(gtext("FX-32"), "XML-Element suchen");
    drop(german);
    drop(dialog);
}

#[test]
fn filterxml_property_types_commands_and_preset_menu() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-properties");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(temp.path(), PRESETS_FULL, BACKUP_MIN);

    let confirm_answer = Cell::new(true);
    let confirm_questions: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let confirm = |question: &str| -> bool {
        confirm_questions.borrow_mut().push(question.to_owned());
        confirm_answer.get()
    };
    let prompt_answers: RefCell<Vec<Option<(String, String)>>> = RefCell::new(Vec::new());
    let prompt_defaults: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    let preset_prompt = |name: &str, kind: &str| -> Option<(String, String)> {
        prompt_defaults
            .borrow_mut()
            .push((name.to_owned(), kind.to_owned()));
        prompt_answers.borrow_mut().remove(0)
    };
    let quickload_calls: RefCell<Vec<(String, i32, i32)>> = RefCell::new(Vec::new());
    let quickload = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        quickload_calls
            .borrow_mut()
            .push((filter.to_owned(), tag, mode));
        Some("1010001".to_owned())
    };
    let options = FilterXmlOptions {
        confirm: Some(&confirm),
        preset_prompt: Some(&preset_prompt),
        quickload: Some(&quickload),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();

    // "*" mode has 11 deduplicated entries (StorageLevel appears once; the
    // Vehicle StackLimit is a different line from the Product Ships Stack
    // Limit).
    assert_eq!(dialog.entries.len(), 11);
    assert_eq!(dialog.form.comboex_count("$CBPROPERTY"), 11);

    // Radio Product (mode 1): QUICKLOAD-style section ";Product" with 4
    // entries; the radio check state follows the selection.
    assert!(!send_command(&mut dialog, "$CBEDITOR[1]"));
    assert_eq!(dialog.display_mode, 1);
    assert_eq!(dialog.command_string, ";Product");
    assert_eq!(dialog.entries.len(), 4);
    assert_eq!(dialog.form.comboex_count("$CBPROPERTY"), 4);
    assert!(dialog.form.is_checked("$CBEDITOR[1]"));
    assert!(!dialog.form.is_checked("$CBEDITOR[7]"));
    let names: Vec<&str> = dialog.entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"StorageLevel"));
    assert!(names.contains(&"Outputs"));
    assert!(names.contains(&"Abstract"));
    assert!(names.contains(&"Ships Stack Limit"));

    // Text property.
    select_property_by_name(&mut dialog, "StorageLevel");
    assert_eq!((dialog.cur_type, dialog.current_mode), (0, 0));
    assert_eq!(dialog.form.text("$VALLABEL"), "Text");
    assert_eq!(dialog.form.text("$VALDESC"), "StorageLevel");
    assert_eq!(dialog.form.text("$IVALUEXML"), "StorageLevel");
    assert!(dialog.form.is_enabled_var("$IVALUE"));
    assert!(!dialog.form.is_enabled_var("$IVALUELABEL"));
    assert!(!dialog.form.is_visible_var("$BTMULTICHOOSE"));
    assert!(dialog.db_grey);
    assert_eq!(dialog.form.comboex_count("$CBCOMMAND"), 4);
    let mut text_commands = Vec::new();
    for index in 0..4 {
        dialog.form.comboex_select("$CBCOMMAND", index);
        text_commands.push(dialog.selected_command().unwrap());
    }
    assert_eq!(
        text_commands,
        vec![
            "contains",
            "does not contain",
            "is equal to",
            "is not equal to"
        ]
    );

    // GUID property (guid_product): enables $IVALUELABEL and shows
    // $BTMULTICHOOSE; single-selection goes through
    // FILTERXML_GETCHOICEARR -> "#_pProducts" for guideline_product.
    select_property_by_name(&mut dialog, "Outputs");
    assert_eq!((dialog.cur_type, dialog.current_mode), (3, 1));
    assert_eq!(dialog.form.text("$VALLABEL"), "GUID");
    assert_eq!(dialog.form.text("$IVALUEXML"), "FactoryOutputs/*/Product");
    assert!(dialog.form.is_enabled_var("$IVALUE"));
    assert!(dialog.form.is_enabled_var("$IVALUELABEL"));
    assert!(dialog.form.is_visible_var("$BTMULTICHOOSE"));
    assert!(!dialog.db_grey);
    let mut guid_commands = Vec::new();
    for index in 0..4 {
        dialog.form.comboex_select("$CBCOMMAND", index);
        guid_commands.push(dialog.selected_command().unwrap());
    }
    assert_eq!(
        guid_commands,
        vec![
            "contains",
            "does not contain",
            "is equal to",
            "is not equal to"
        ]
    );
    // BTMULTICHOOSE with no multiple candidates: single QUICKLOAD picker.
    dialog.form.set_text("$BTMULTICHOOSE", "...");
    assert!(!send_command(&mut dialog, "$BTMULTICHOOSE"));
    assert_eq!(
        quickload_calls.borrow().last().cloned(),
        Some(("#_pProducts".to_owned(), 1, 0))
    );
    assert_eq!(dialog.form.text("$IVALUE"), "1010001");
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Grain");
    assert_eq!(dialog.value_tooltip, "Grain");
    assert_eq!(dialog.label_tooltip, "Grain");
    assert_eq!(get_choice_array("guid_product"), "#_pProducts");

    // Bool property: $IVALUE cleared + disabled; commands in $BOOLCOMMANDS
    // order map back to the raw names.
    select_property_by_name(&mut dialog, "Abstract");
    assert_eq!((dialog.cur_type, dialog.current_mode), (2, 0));
    assert_eq!(dialog.form.text("$VALLABEL"), "Boolean");
    assert_eq!(dialog.form.text("$IVALUE"), "");
    assert!(!dialog.form.is_enabled_var("$IVALUE"));
    assert!(!dialog.form.is_enabled_var("$IVALUELABEL"));
    assert!(!dialog.form.is_visible_var("$BTMULTICHOOSE"));
    assert!(dialog.db_grey);
    assert_eq!(dialog.form.comboex_count("$CBCOMMAND"), 2);
    dialog.form.comboex_select("$CBCOMMAND", 0);
    assert_eq!(dialog.selected_command(), Some("is true"));
    dialog.form.comboex_select("$CBCOMMAND", 1);
    assert_eq!(dialog.selected_command(), Some("is false"));

    // Int property: $INTCOMMANDS order maps to the raw INT commands.
    select_property_by_name(&mut dialog, "Ships Stack Limit");
    assert_eq!((dialog.cur_type, dialog.current_mode), (1, 0));
    assert_eq!(dialog.form.text("$VALLABEL"), "Number");
    assert_eq!(
        dialog.form.text("$IVALUEXML"),
        "../../Asset[./Template[contains(., 'Ship')]]/Values/ItemContainer/StackLimit"
    );
    let mut int_commands = Vec::new();
    for index in 0..4 {
        dialog.form.comboex_select("$CBCOMMAND", index);
        int_commands.push(dialog.selected_command().unwrap());
    }
    assert_eq!(
        int_commands,
        vec![
            "is equal to",
            "is not equal to",
            "lesser than",
            "greater than"
        ]
    );

    // --- Save preset: replaces the entry with the same XML path in the
    // current section (here Product) and stores the lower-cased type.
    select_property_by_name(&mut dialog, "StorageLevel");
    prompt_answers
        .borrow_mut()
        .push(Some(("My Level".to_owned(), "Text".to_owned())));
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    assert_eq!(
        prompt_defaults.borrow().last().cloned(),
        Some(("StorageLevel".to_owned(), "text".to_owned()))
    );
    let saved = fs::read_to_string(&presets_file).unwrap();
    assert!(saved.contains("My Level;StorageLevel;text"));
    // Product entry replaced, Farm/Factory/Public StorageLevel entries kept.
    let presets = FilterPresets::from_text(&saved);
    assert_eq!(
        presets
            .entries_for(1)
            .iter()
            .filter(|e| e.xml_path == "StorageLevel")
            .count(),
        1
    );
    assert!(presets.entries_for(1).iter().any(|e| e.name == "My Level"));
    assert!(
        presets
            .entries_for(2)
            .iter()
            .any(|e| e.name == "StorageLevel")
    );
    // The saved entry is selected and the property branch was re-applied.
    assert_eq!(
        dialog.entries[dialog.form.comboex_selected("$CBPROPERTY").unwrap() as usize].name,
        "My Level"
    );
    assert_eq!(dialog.form.text("$VALDESC"), "My Level");
    assert_eq!(dialog.form.text("$IVALUEXML"), "StorageLevel");
    assert_eq!(dialog.cur_type, 0);

    // --- Save new preset: $IVALUEXML is an editable input (70913), so a
    // new XML path is typed there and saved as a new entry inserted at the
    // top of the section and selected.
    select_property_by_name(&mut dialog, "Outputs");
    dialog.form.set_text("$IVALUEXML", "Brand/New/Path");
    prompt_answers
        .borrow_mut()
        .push(Some(("My Outputs".to_owned(), "guid".to_owned())));
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    assert_eq!(
        prompt_defaults.borrow().last().cloned(),
        Some(("Brand".to_owned(), "guid".to_owned())),
        "default name is the first path segment of the current $IVALUEXML"
    );
    let saved = fs::read_to_string(&presets_file).unwrap();
    let lines: Vec<&str> = saved.lines().collect();
    let header = lines.iter().position(|line| *line == ";Product").unwrap();
    assert_eq!(lines[header + 1], "My Outputs;Brand/New/Path;guid");
    assert_eq!(dialog.entries.len(), 5);
    assert_eq!(
        dialog.entries[dialog.form.comboex_selected("$CBPROPERTY").unwrap() as usize].name,
        "My Outputs"
    );
    assert_eq!(dialog.form.text("$IVALUEXML"), "Brand/New/Path");
    assert_eq!(dialog.cur_type, 3);
    assert_eq!(dialog.form.text("$VALLABEL"), "GUID");

    // Empty name ignores the save.
    let before = fs::read_to_string(&presets_file).unwrap();
    prompt_answers
        .borrow_mut()
        .push(Some((String::new(), "guid".to_owned())));
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    assert_eq!(fs::read_to_string(&presets_file).unwrap(), before);

    // --- Delete preset: cancelled confirm keeps the file.
    select_property_by_name(&mut dialog, "My Level");
    confirm_answer.set(false);
    assert!(!send_menu(&mut dialog, "$M_DEFFLTDELETE"));
    assert_eq!(confirm_questions.borrow().last().unwrap(), "Are you sure?");
    assert_eq!(fs::read_to_string(&presets_file).unwrap(), before);
    // Confirmed delete removes "My Level" (path StorageLevel in ;Product).
    confirm_answer.set(true);
    assert!(!send_menu(&mut dialog, "$M_DEFFLTDELETE"));
    assert_eq!(confirm_questions.borrow().len(), 2);
    let after_delete = fs::read_to_string(&presets_file).unwrap();
    assert!(!after_delete.contains("My Level;StorageLevel;text"));
    // Only the ;Product scope was edited; the ;Farm StorageLevel entry stays.
    assert!(
        after_delete
            .replace("\r\n", "\n")
            .contains(";Farm\nStorageLevel;StorageLevel;text")
    );
    assert!(dialog.entries.iter().all(|e| e.name != "My Level"));
    // Selection falls back to the first refreshed entry.
    assert_eq!(dialog.form.text("$VALDESC"), dialog.entries[0].name);

    // --- Restore presets: copies the backup file over the preset file and
    // reports "Success." as a non-blocking info.
    assert!(!send_menu(&mut dialog, "$M_DEFFLTRESTORE"));
    assert_eq!(
        fs::read_to_string(&presets_file).unwrap(),
        fs::read_to_string(&backup_file).unwrap()
    );
    assert_eq!(dialog.take_info().as_deref(), Some("Success."));
    assert!(dialog.entries.iter().all(|e| e.name != "My Outputs"));
    assert_eq!(dialog.entries.len(), 1);
    assert_eq!(dialog.form.text("$VALDESC"), "StorageLevel");
    assert_eq!(dialog.cur_type, 0);
}

#[test]
fn filterxml_live_guid_lookup_and_multi_choose() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-lookup");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(temp.path(), PRESETS_FULL, BACKUP_MIN);
    let picked_hits: RefCell<Vec<Vec<FilterHit>>> = RefCell::new(Vec::new());
    let select_result = |hits: &[FilterHit]| -> Option<String> {
        picked_hits.borrow_mut().push(hits.to_vec());
        hits.last().map(|hit| hit.guid.clone())
    };
    let options = FilterXmlOptions {
        select_result: Some(&select_result),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();

    // Item mode: "Effect" is a plain guid property.
    send_command(&mut dialog, "$CBEDITOR[4]");
    assert_eq!(dialog.display_mode, 4);
    select_property_by_name(&mut dialog, "Effect");
    assert_eq!((dialog.cur_type, dialog.current_mode), (3, 1));
    assert_eq!(dialog.form.text("$VALLABEL"), "GUID");
    let value_id = dialog.form.control_id_for_var("$IVALUE").unwrap();
    let label_id = dialog.form.control_id_for_var("$IVALUELABEL").unwrap();
    let hwnd = dialog.form.hwnd as isize;

    // Type a GUID in $IVALUE: FINDASSET by GUID -> one candidate.
    dialog.form.set_text("$IVALUE", "1010001");
    assert!(!dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    }));
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Grain");
    assert_eq!(dialog.candidates, vec!["1010001"]);
    assert_eq!(dialog.candidate_names, vec!["Grain"]);
    assert_eq!(dialog.label_tooltip, "1010001");
    assert_eq!(dialog.form.text("$BTMULTICHOOSE"), "...");

    // Type a name ("Grain") in $IVALUE: three case-insensitive matches, label
    // shows the first item text and the button shows the count.
    dialog.form.set_text("$IVALUE", "grain");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    });
    assert_eq!(
        dialog.candidates,
        vec!["1010001", "1010003", "1020001"],
        "GUID or TEXTFORID substring, catalog order"
    );
    assert_eq!(
        dialog.candidate_names,
        vec!["Grain", "Grain Field", "Grain Farm"]
    );
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Grain");
    assert_eq!(dialog.form.text("$BTMULTICHOOSE"), "3");

    // $BTMULTICHOOSE with count > 1 opens the multiple-entry picker.
    assert!(!send_command(&mut dialog, "$BTMULTICHOOSE"));
    let hits = picked_hits.borrow().last().cloned().unwrap();
    assert_eq!(
        hits.iter()
            .map(|h| h.file_name.as_str())
            .collect::<Vec<_>>(),
        vec![
            "1010001 [Grain].xml",
            "1010003 [Grain Field].xml",
            "1020001 [Grain Farm].xml"
        ]
    );
    assert_eq!(dialog.form.text("$IVALUE"), "1020001");
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Grain Farm");
    assert_eq!(dialog.form.text("$BTMULTICHOOSE"), "...");
    assert_eq!(dialog.candidates.len(), 3, "candidate list kept for later");

    // Edit the label instead: $IVALUE stays unchanged, the lookup runs on
    // the label text, finds "Schooner" and fills $IVALUE with its GUID.
    dialog.form.set_text("$IVALUE", "1040001");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.candidates, vec!["1040001"]);
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Fireworker");
    dialog.form.set_text("$IVALUELABEL", "Schooner");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: label_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.form.text("$IVALUE"), "1050001");
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Schooner");
    assert_eq!(dialog.candidates, vec!["1050001"]);

    // No match: label cleared, tooltip cleared, "..." + no candidates.
    dialog.form.set_text("$IVALUE", "zzzz");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    });
    assert!(dialog.candidates.is_empty());
    assert_eq!(dialog.form.text("$IVALUELABEL"), "");
    assert_eq!(dialog.label_tooltip, "");
    assert_eq!(dialog.form.text("$BTMULTICHOOSE"), "...");
    // One-character queries are ignored (StringLen($CURTEXT) > 1).
    dialog.form.set_text("$IVALUE", "1");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    });
    assert!(dialog.candidates.is_empty());
    assert_eq!(dialog.form.text("$IVALUELABEL"), "");

    // Farm mode + guid_Fertility property: single picker uses "#_lFertility".
    let quickload_calls: RefCell<Vec<(String, i32, i32)>> = RefCell::new(Vec::new());
    let quickload = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        quickload_calls
            .borrow_mut()
            .push((filter.to_owned(), tag, mode));
        Some("1010101".to_owned())
    };
    let options2 = FilterXmlOptions {
        quickload: Some(&quickload),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut farm =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options2).unwrap();
    send_command(&mut farm, "$CBEDITOR[2]");
    assert_eq!(farm.display_mode, 2);
    select_property_by_name(&mut farm, "NeededFertility");
    assert_eq!(farm.cur_type, 3);
    farm.form.set_text("$BTMULTICHOOSE", "...");
    send_command(&mut farm, "$BTMULTICHOOSE");
    assert_eq!(
        quickload_calls.borrow().last().cloned(),
        Some(("#_lFertility".to_owned(), 1, 0))
    );
    assert_eq!(farm.form.text("$IVALUE"), "1010101");
    assert_eq!(farm.form.text("$IVALUELABEL"), "1010101");
    assert_eq!(farm.value_tooltip, "1010101");
    assert_eq!(farm.label_tooltip, "1010101");
}

#[test]
fn filterxml_dynamic_db_color_and_runtime_tooltips() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-dynamic-colour-tips");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(temp.path(), PRESETS_FULL, BACKUP_MIN);
    let select_result =
        |hits: &[FilterHit]| -> Option<String> { hits.last().map(|hit| hit.guid.clone()) };
    let quickload =
        |_filter: &str, _tag: i32, _mode: i32| -> Option<String> { Some("1010001".to_owned()) };
    let options = FilterXmlOptions {
        select_result: Some(&select_result),
        quickload: Some(&quickload),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let hdc = unsafe { GetDC(dialog.form.hwnd) };
    assert!(!hdc.is_null(), "dialog DC acquired");
    let tooltip = dialog.form.tooltip_hwnd();
    assert!(!tooltip.is_null(), "F54 owns its native tooltip window");

    // Initial StorageLevel (text) property: $DB is grey and the label really
    // paints with the grey COLORREF through WM_CTLCOLORSTATIC.
    assert_eq!(dialog.db_color(), DB_GREY);
    assert!(dialog.db_grey);
    assert_eq!(dialog.form.fg_color_var("$DB"), Some(DB_GREY as u32));
    assert_eq!(
        ctlcolor_text(&dialog, "$DB", hdc),
        colorref(DB_GREY as u32),
        "$DB text painted grey for text/int/bool properties"
    );
    // No runtime tooltips exist until the GUID live lookup sets one.
    assert!(!dialog.form.has_tip("$IVALUE"));
    assert!(!dialog.form.has_tip("$IVALUELABEL"));
    assert_eq!(dialog.value_tooltip, "");
    assert_eq!(dialog.label_tooltip, "");
    assert_eq!(tool_count(&dialog), 0);

    // Switch to the Item editor: "Effect" is a plain guid property -> black.
    send_command(&mut dialog, "$CBEDITOR[4]");
    select_property_by_name(&mut dialog, "Effect");
    assert_eq!((dialog.cur_type, dialog.current_mode), (3, 1));
    assert_eq!(dialog.db_color(), DB_BLACK);
    assert!(!dialog.db_grey);
    assert_eq!(dialog.form.fg_color_var("$DB"), Some(DB_BLACK as u32));
    assert_eq!(
        ctlcolor_text(&dialog, "$DB", hdc),
        0,
        "$DB text painted black for GUID properties"
    );

    // Back to Product/text: grey again; the bool property keeps grey too.
    send_command(&mut dialog, "$CBEDITOR[1]");
    select_property_by_name(&mut dialog, "StorageLevel");
    assert_eq!(dialog.db_color(), DB_GREY);
    assert_eq!(
        ctlcolor_text(&dialog, "$DB", hdc),
        colorref(DB_GREY as u32),
        "$DB returns to grey when switching from GUID back to text"
    );
    select_property_by_name(&mut dialog, "Abstract");
    assert_eq!(dialog.cur_type, 2);
    assert!(dialog.db_grey);
    assert_eq!(dialog.db_color(), DB_GREY);
    assert_eq!(
        ctlcolor_text(&dialog, "$DB", hdc),
        colorref(DB_GREY as u32),
        "$DB stays grey for bool properties"
    );

    // Back to the Item/Effect GUID property for the runtime tooltips.
    send_command(&mut dialog, "$CBEDITOR[4]");
    select_property_by_name(&mut dialog, "Effect");
    assert_eq!((dialog.cur_type, dialog.current_mode), (3, 1));
    let value_id = dialog.form.control_id_for_var("$IVALUE").unwrap();
    let label_id = dialog.form.control_id_for_var("$IVALUELABEL").unwrap();
    let hwnd = dialog.form.hwnd as isize;

    // Typing a GUID sets the label tooltip to the typed text (71052) and
    // registers it on the native tooltip window.
    dialog.form.set_text("$IVALUE", "1010001");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.label_tooltip, "1010001");
    assert!(dialog.form.has_tip("$IVALUELABEL"));
    assert_eq!(
        dialog.form.tip_text("$IVALUELABEL").as_deref(),
        Some("1010001")
    );
    assert!(!dialog.form.has_tip("$IVALUE"));
    assert_eq!(dialog.value_tooltip, "");
    assert_eq!(tool_count(&dialog), 1);

    // Typing a name updates the same label tool (no duplicate registration).
    dialog.form.set_text("$IVALUE", "grain");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.candidates.len(), 3);
    assert_eq!(dialog.label_tooltip, "grain");
    assert_eq!(
        dialog.form.tip_text("$IVALUELABEL").as_deref(),
        Some("grain")
    );
    assert_eq!(tool_count(&dialog), 1, "updates reuse the registered tool");

    // $BTMULTICHOOSE (button text "3") picks the item from the multi-entry
    // picker; the tracked tooltips keep their previous values on this branch.
    assert_eq!(dialog.form.text("$BTMULTICHOOSE"), "3");
    assert!(!send_command(&mut dialog, "$BTMULTICHOOSE"));
    assert_eq!(dialog.form.text("$IVALUE"), "1020001");
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Grain Farm");
    assert_eq!(dialog.value_tooltip, "");
    assert_eq!(dialog.label_tooltip, "grain");
    assert!(!dialog.form.has_tip("$IVALUE"));
    assert_eq!(
        dialog.form.tip_text("$IVALUELABEL").as_deref(),
        Some("grain")
    );
    assert_eq!(tool_count(&dialog), 1);

    // No match clears the label tooltip text (tracked + native).
    dialog.form.set_text("$IVALUE", "zzzz");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: value_id,
        code: EN_CHANGE,
    });
    assert!(dialog.candidates.is_empty());
    assert_eq!(dialog.label_tooltip, "");
    assert_eq!(dialog.form.tip_text("$IVALUELABEL").as_deref(), Some(""));
    assert_eq!(dialog.value_tooltip, "", "unchanged by the value lookup");
    assert!(!dialog.form.has_tip("$IVALUE"));
    assert_eq!(tool_count(&dialog), 1);

    // Editing the label finds "Schooner" and updates the label tooltip to the
    // tracked value_text (71055 branch).
    dialog.form.set_text("$IVALUELABEL", "Schooner");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: label_id,
        code: EN_CHANGE,
    });
    assert_eq!(dialog.form.text("$IVALUE"), "1050001");
    assert_eq!(dialog.label_tooltip, "zzzz");
    assert_eq!(
        dialog.form.tip_text("$IVALUELABEL").as_deref(),
        Some("zzzz")
    );
    assert_eq!(tool_count(&dialog), 1);

    // A label lookup with no match hits the 71064/71067 branch: $IVALUE is
    // restored and its tooltip becomes the value text, registering a second
    // native tool.
    dialog.form.set_text("$IVALUELABEL", "does not exist");
    dialog.handle_event(UiEvent::Command {
        window: hwnd,
        id: label_id,
        code: EN_CHANGE,
    });
    assert!(dialog.candidates.is_empty());
    assert_eq!(dialog.form.text("$IVALUE"), "1050001");
    assert_eq!(dialog.value_tooltip, "1050001");
    assert!(dialog.form.has_tip("$IVALUE"));
    assert_eq!(dialog.form.tip_text("$IVALUE").as_deref(), Some("1050001"));
    assert_eq!(dialog.label_tooltip, "zzzz");
    assert_eq!(
        dialog.form.tip_text("$IVALUELABEL").as_deref(),
        Some("zzzz")
    );
    assert_eq!(tool_count(&dialog), 2);

    // Single QUICKLOAD choice ("..." button text -> else branch): both
    // tooltips are set to the chosen item's name and updated in place.
    dialog.form.set_text("$BTMULTICHOOSE", "...");
    assert!(!send_command(&mut dialog, "$BTMULTICHOOSE"));
    assert_eq!(dialog.form.text("$IVALUE"), "1010001");
    assert_eq!(dialog.form.text("$IVALUELABEL"), "Grain");
    assert_eq!(dialog.value_tooltip, "Grain");
    assert_eq!(dialog.label_tooltip, "Grain");
    assert_eq!(dialog.form.tip_text("$IVALUE").as_deref(), Some("Grain"));
    assert_eq!(
        dialog.form.tip_text("$IVALUELABEL").as_deref(),
        Some("Grain")
    );
    assert_eq!(tool_count(&dialog), 2, "no extra tools were added");

    unsafe {
        ReleaseDC(dialog.form.hwnd, hdc);
    }
    drop(dialog);
    unsafe {
        assert_eq!(IsWindow(tooltip), 0, "tooltip window destroyed with F54");
    }
}

#[test]
fn filterxml_search_execution_results_and_commands() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-search");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(temp.path(), PRESETS_FULL, BACKUP_MIN);
    let selected_hits: RefCell<Vec<Vec<FilterHit>>> = RefCell::new(Vec::new());
    let loaded_guids: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let pick_last = Cell::new(true);
    let select_result = |hits: &[FilterHit]| -> Option<String> {
        selected_hits.borrow_mut().push(hits.to_vec());
        if pick_last.get() {
            hits.last().map(|hit| hit.guid.clone())
        } else {
            hits.first().map(|hit| hit.guid.clone())
        }
    };
    let load_object = |guid: &str| -> bool {
        loaded_guids.borrow_mut().push(guid.to_owned());
        true
    };
    let options = FilterXmlOptions {
        select_result: Some(&select_result),
        load_object: Some(&load_object),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();

    // --- text "is equal to" on Product: StorageLevel == "3" -> 1010001.
    send_command(&mut dialog, "$CBEDITOR[1]");
    let storage_index = select_property_by_name(&mut dialog, "StorageLevel");
    dialog.form.set_text("$IVALUE", "3");
    let command_index = select_command_by_raw(&mut dialog, "is equal to");
    assert!(send_command(&mut dialog, "$BTSEARCHXML"));
    assert!(dialog.done);
    assert_eq!(
        dialog.result,
        FilterXmlResult::OpenAsset("1010001".to_owned())
    );
    let hits = selected_hits.borrow().last().cloned().unwrap();
    assert_eq!(
        hits,
        vec![FilterHit {
            guid: "1010001".to_owned(),
            name: "Grain".to_owned(),
            file_name: "1010001 [Grain].xml".to_owned()
        }]
    );
    assert_eq!(loaded_guids.borrow().as_slice(), &["1010001".to_owned()]);
    assert_eq!(dialog.settings.value, "3");
    assert_eq!(dialog.settings.value_xml, "StorageLevel");
    assert_eq!(dialog.settings.property, storage_index as i32);
    assert_eq!(dialog.settings.command, command_index as i32);

    // --- int "greater than" with the "Ships Stack Limit" path: every Product
    // evaluates the TradeShip's StackLimit 50 (Values//../../Asset[...]) ->
    // 50 > 40 matches all three Products; picker returns the last one.
    dialog = open_on_product(&parent, &resources, &options);
    select_property_by_name(&mut dialog, "Ships Stack Limit");
    dialog.form.set_text("$IVALUE", "40");
    select_command_by_raw(&mut dialog, "greater than");
    assert!(send_command(&mut dialog, "$BTSEARCHXML"));
    assert_eq!(
        dialog.result,
        FilterXmlResult::OpenAsset("1010003".to_owned())
    );
    let hits = selected_hits.borrow().last().cloned().unwrap();
    assert_eq!(
        hits.iter().map(|h| h.guid.as_str()).collect::<Vec<_>>(),
        vec!["1010001", "1010002", "1010003"]
    );

    // --- no matches: stays open, "No matching assets." info (71122–71125).
    dialog = open_on_product(&parent, &resources, &options);
    select_property_by_name(&mut dialog, "StorageLevel");
    dialog.form.set_text("$IVALUE", "99");
    select_command_by_raw(&mut dialog, "is equal to");
    assert!(!send_command(&mut dialog, "$BTSEARCHXML"));
    assert!(!dialog.done);
    assert_eq!(dialog.take_info().as_deref(), Some("No matching assets."));
    assert_eq!(dialog.hits, Vec::new());

    // --- bool "is true": $IVALUE is empty/disabled but the search forces
    // value "1" (71114–71118) -> only IsAbstract == 1 (1010001).
    dialog = open_on_product(&parent, &resources, &options);
    select_property_by_name(&mut dialog, "Abstract");
    assert_eq!(dialog.form.text("$IVALUE"), "");
    select_command_by_raw(&mut dialog, "is true");
    assert!(send_command(&mut dialog, "$BTSEARCHXML"));
    assert_eq!(
        dialog.result,
        FilterXmlResult::OpenAsset("1010001".to_owned())
    );
    assert_eq!(
        dialog.settings.value, "",
        "G_FLT_VALUE stays the raw IVALUE"
    );
    assert_eq!(dialog.settings.value_xml, "IsAbstract");
    let hits = selected_hits.borrow().last().cloned().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].guid, "1010001");

    // --- guid_product "contains" and "does not contain" on
    // FactoryOutputs/*/Product: contains "101001" matches 1010001; the
    // negative comparison matches the two Products without FactoryOutputs
    // nodes (WatchDog semantics: no violation -> match).
    pick_last.set(false);
    dialog = open_on_product(&parent, &resources, &options);
    select_property_by_name(&mut dialog, "Outputs");
    dialog.form.set_text("$IVALUE", "101001");
    select_command_by_raw(&mut dialog, "contains");
    assert!(send_command(&mut dialog, "$BTSEARCHXML"));
    assert_eq!(
        dialog.result,
        FilterXmlResult::OpenAsset("1010001".to_owned())
    );

    dialog = open_on_product(&parent, &resources, &options);
    select_property_by_name(&mut dialog, "Outputs");
    dialog.form.set_text("$IVALUE", "101001");
    select_command_by_raw(&mut dialog, "does not contain");
    assert!(send_command(&mut dialog, "$BTSEARCHXML"));
    let hits = selected_hits.borrow().last().cloned().unwrap();
    assert_eq!(
        hits.iter().map(|h| h.guid.as_str()).collect::<Vec<_>>(),
        vec!["1010002", "1010003"]
    );
    assert_eq!(
        dialog.result,
        FilterXmlResult::OpenAsset("1010002".to_owned())
    );

    // --- Enter executes the search (71082–71084); Esc cancels; Tab opens
    // the multi chooser; Cancel/Close cancel; BTQUICK returns ImportObject.
    pick_last.set(true);
    dialog = open_on_product(&parent, &resources, &options);
    select_property_by_name(&mut dialog, "StorageLevel");
    dialog.form.set_text("$IVALUE", "3");
    select_command_by_raw(&mut dialog, "is equal to");
    let hwnd = dialog.form.hwnd as isize;
    assert!(dialog.handle_event(UiEvent::Key {
        vk: VK_RETURN as u32,
        ctrl: false,
        window: hwnd
    }));
    assert_eq!(
        dialog.result,
        FilterXmlResult::OpenAsset("1010001".to_owned())
    );

    let mut escaped =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let hwnd = escaped.form.hwnd as isize;
    assert!(escaped.handle_event(UiEvent::Key {
        vk: VK_ESCAPE as u32,
        ctrl: false,
        window: hwnd
    }));
    assert!(escaped.done);
    assert_eq!(escaped.result, FilterXmlResult::Cancelled);

    let mut cancelled =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    assert!(send_command(&mut cancelled, "$BTCANCEL"));
    assert_eq!(cancelled.result, FilterXmlResult::Cancelled);

    let mut closed =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    let hwnd = closed.form.hwnd as isize;
    assert!(closed.handle_event(UiEvent::Close { window: hwnd }));
    assert_eq!(closed.result, FilterXmlResult::Cancelled);

    let import_calls = Cell::new(0usize);
    let import_object = || -> bool {
        import_calls.set(import_calls.get() + 1);
        true
    };
    let options_import = FilterXmlOptions {
        import_object: Some(&import_object),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut quick =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options_import).unwrap();
    assert!(send_command(&mut quick, "$BTQUICK"));
    assert!(quick.done);
    assert_eq!(quick.result, FilterXmlResult::ImportObject);
    assert_eq!(import_calls.get(), 1);

    // Tab on a GUID property with one candidate runs the single picker; the
    // quickload callback receives FILTERXML_GETCHOICEARR's filter.
    let quickload_calls: RefCell<Vec<(String, i32, i32)>> = RefCell::new(Vec::new());
    let quickload = |filter: &str, tag: i32, mode: i32| -> Option<String> {
        quickload_calls
            .borrow_mut()
            .push((filter.to_owned(), tag, mode));
        Some("1040001".to_owned())
    };
    let options_tab = FilterXmlOptions {
        quickload: Some(&quickload),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut tab_dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options_tab).unwrap();
    send_command(&mut tab_dialog, "$CBEDITOR[4]");
    select_property_by_name(&mut tab_dialog, "Effect");
    let hwnd = tab_dialog.form.hwnd as isize;
    assert!(!tab_dialog.handle_event(UiEvent::Key {
        vk: VK_TAB as u32,
        ctrl: false,
        window: hwnd
    }));
    assert_eq!(
        quickload_calls.borrow().last().cloned(),
        Some((
            "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lEffects".to_owned(),
            1,
            0
        )),
        "FILTERXML_GETCHOICEARR(guid_target)"
    );
    assert_eq!(tab_dialog.form.text("$IVALUE"), "1040001");
    assert_eq!(tab_dialog.form.text("$IVALUELABEL"), "Fireworker");

    // --- no catalog loaded: honest notice, stays open.
    let options_no_catalog = FilterXmlOptions::new(&presets_file, &backup_file, None, &texts);
    let mut no_catalog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options_no_catalog).unwrap();
    assert!(!send_command(&mut no_catalog, "$BTSEARCHXML"));
    assert!(!no_catalog.done);
    let notice = no_catalog.take_notice().expect("missing catalog notice");
    assert!(notice.contains("No asset catalog"), "{notice}");
}

#[test]
fn filterxml_bad_preset_path_reports_bad_xml_format() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-badpath");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(
        temp.path(),
        ";Product\nBroken;Bad[Step;text\nGood;StorageLevel;text\n",
        ";Product\nGood;StorageLevel;text\n",
    );
    let options = FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts);
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    send_command(&mut dialog, "$CBEDITOR[1]");
    select_property_by_name(&mut dialog, "Broken");
    assert_eq!(dialog.form.text("$IVALUEXML"), "Bad[Step");
    assert!(!send_command(&mut dialog, "$BTSEARCHXML"));
    assert!(!dialog.done);
    let notice = dialog.take_notice().expect("bad xml notice");
    assert!(notice.starts_with("Bad XML format."), "{notice}");
}

#[test]
fn filterxml_presets_seed_from_resources_and_blocking_helper() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let presets_file = temp.path().join("filter_all.txt");
    let backup_file = temp.path().join("filter_all.Backup");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let parent = make_parent("filterxml-presets");

    // Seed a missing preset copy from res/filter_all.txt; Restore seeds the
    // backup from res/filter_all.Backup.
    let confirm_questions: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let confirm = |question: &str| -> bool {
        confirm_questions.borrow_mut().push(question.to_owned());
        true
    };
    let options = FilterXmlOptions {
        confirm: Some(&confirm),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    assert!(
        presets_file.is_file(),
        "presets seeded from res/filter_all.txt"
    );
    assert_eq!(
        fs::read(&presets_file).unwrap(),
        fs::read(resources.res_file("filter_all.txt").unwrap()).unwrap()
    );
    // The shipped table yields a populated "*" property list; the first item
    // (sorted) is configured as a property type.
    let entry_count = dialog.entries.len();
    assert!(entry_count > 40, "shipped entries: {entry_count}");
    assert_eq!(dialog.form.comboex_count("$CBPROPERTY"), entry_count);
    assert!(!dialog.form.text("$VALLABEL").is_empty());
    // Product radio -> Product section entries of the shipped file.
    send_command(&mut dialog, "$CBEDITOR[1]");
    assert_eq!(dialog.command_string, ";Product");
    assert!(
        dialog
            .entries
            .iter()
            .any(|e| e.name == "InputAmountUpgrade")
    );
    assert!(dialog.entries.iter().any(|e| e.name == "StorageLevel"));
    // Restore -> backup seeded from res/filter_all.Backup, copied over.
    assert!(!send_menu(&mut dialog, "$M_DEFFLTRESTORE"));
    assert_eq!(
        confirm_questions.borrow().as_slice(),
        &["Are you sure?".to_owned()]
    );
    assert!(
        backup_file.is_file(),
        "backup seeded from res/filter_all.Backup"
    );
    assert_eq!(
        fs::read(&presets_file).unwrap(),
        fs::read(resources.res_file("filter_all.Backup").unwrap()).unwrap()
    );
    assert_eq!(dialog.take_info().as_deref(), Some("Success."));
    drop(dialog);

    // Blocking helper: parent disabled, BTQUICK returns ImportObject (real
    // BM_CLICK on FX-12 -> control id 1011), parent re-enabled.
    // $G_DESATURATE_VALUE = -50: DESATURATEGUI_ON($PARENT, -50) (70826).
    set_desaturation_override(Some(-50));
    let parent_raw = parent.hwnd as isize;
    let import_calls = Cell::new(0usize);
    let import_object = || -> bool {
        import_calls.set(import_calls.get() + 1);
        true
    };
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        assert_eq!(unsafe { IsWindowEnabled(parent) }, 0, "parent disabled");
        let status = active_desaturation(parent)
            .expect("FILTERXML desaturation active during the modal loop");
        assert_eq!(status.parent, parent);
        assert_eq!((status.saturation, status.step), (-50, -20));
        assert_ne!(unsafe { IsWindowVisible(dialog) }, 0);
        // FX-12 ($BTQUICK) is spec index 12 (8 chrome + title + Search +
        // Cancel + Import label before it) -> control id 1012.
        let quick = unsafe { GetDlgItem(dialog, 1012) };
        assert!(!quick.is_null(), "$BTQUICK button exists");
        unsafe {
            SendMessageW(quick, BM_CLICK, 0, 0);
        }
    });
    let options = FilterXmlOptions {
        import_object: Some(&import_object),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let result = filter_xml(parent.hwnd, Lang::English, &resources, &options);
    driver.join().unwrap();
    assert_eq!(result, FilterXmlResult::ImportObject);
    assert_eq!(import_calls.get(), 1);
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(
        active_desaturation(parent.hwnd).is_none(),
        "FILTERXML desaturation released"
    );
    assert!(find_owned_dialog(parent.hwnd).is_none());

    // Blocking helper: WM_CLOSE cancels.
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        let status = active_desaturation(parent).expect("FILTERXML desaturation active");
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let result = filter_xml(parent.hwnd, Lang::English, &resources, &options);
    driver.join().unwrap();
    assert_eq!(result, FilterXmlResult::Cancelled);
    assert!(active_desaturation(parent.hwnd).is_none());
    assert!(find_owned_dialog(parent.hwnd).is_none());

    // Blocking helper: Esc (posted WM_KEYDOWN) cancels too.
    let parent_raw = parent.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let parent = parent_raw as HWND;
        let dialog = wait_modal_dialog(parent);
        let status = active_desaturation(parent).expect("FILTERXML desaturation active");
        assert_eq!((status.saturation, status.step), (-50, -20));
        unsafe {
            PostMessageW(dialog, WM_KEYDOWN, VK_ESCAPE, 0);
        }
    });
    let result = filter_xml(parent.hwnd, Lang::English, &resources, &options);
    driver.join().unwrap();
    assert_eq!(result, FilterXmlResult::Cancelled);
    assert!(active_desaturation(parent.hwnd).is_none());
    assert!(find_owned_dialog(parent.hwnd).is_none());
    set_desaturation_override(None);
}

// ===========================================================================
// Wave 7: Save-preset 2-value ComboBox prompt + QuickLoad result picker
// ===========================================================================

#[test]
fn filterxml_save_preset_payload_and_hook_semantics() {
    // --- Pure payload builder (71217–71219).
    let payload = preset_prompt_payload(Lang::English, "FactoryOutputs/*/Product", 3);
    assert_eq!(payload.info, "Name|Type");
    assert_eq!(payload.default_name, "FactoryOutputs");
    assert_eq!(payload.default_type, "guid");
    assert_eq!(payload.default_value, "FactoryOutputs|guid");
    assert_eq!(payload.combo, vec!["text", "int", "bool", "guid"]);

    let payload = preset_prompt_payload(Lang::English, "StorageLevel", 0);
    assert_eq!(payload.default_name, "StorageLevel");
    assert_eq!(payload.default_type, "text");
    assert_eq!(payload.default_value, "StorageLevel|text");

    let payload = preset_prompt_payload(Lang::English, "", 2);
    assert_eq!(payload.default_name, "");
    assert_eq!(payload.default_type, "bool");
    assert_eq!(payload.default_value, "|bool");

    let payload = preset_prompt_payload(Lang::English, "Brand/New/Path", 99);
    assert_eq!(payload.default_name, "Brand");
    assert_eq!(
        payload.default_type, "guid",
        "out-of-range cur_type clamps to 3 ($CURTYPE is 0..=3 in the source)"
    );
    assert_eq!(payload.default_value, "Brand|guid");

    let german = preset_prompt_payload(Lang::German, "Outputs/Path", 3);
    assert_eq!(german.info, "Name|Typ");
    assert_eq!(german.default_name, "Outputs");
    assert_eq!(german.default_type, "guid");

    // --- preset_prompt hook flow: uppercase type lowercased, replace in
    // place (no duplicates), cancel leaves everything untouched, accepted
    // empty name refreshes the property branch.
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-preset-hook");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(temp.path(), PRESETS_FULL, BACKUP_MIN);
    let defaults: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    let answers: RefCell<Vec<Option<(String, String)>>> = RefCell::new(Vec::new());
    let preset_prompt = |name: &str, kind: &str| -> Option<(String, String)> {
        defaults
            .borrow_mut()
            .push((name.to_owned(), kind.to_owned()));
        answers.borrow_mut().remove(0)
    };
    let options = FilterXmlOptions {
        preset_prompt: Some(&preset_prompt),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    send_command(&mut dialog, "$CBEDITOR[1]");
    select_property_by_name(&mut dialog, "Outputs");
    assert_eq!(dialog.cur_type, 3);
    let before = fs::read_to_string(&presets_file).unwrap();
    let lines_before = before.lines().count();
    answers
        .borrow_mut()
        .push(Some(("My Outputs".to_owned(), "INT".to_owned())));
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    assert_eq!(
        defaults.borrow().last().cloned(),
        Some(("FactoryOutputs".to_owned(), "guid".to_owned()))
    );
    let saved = fs::read_to_string(&presets_file).unwrap();
    assert!(saved.contains("My Outputs;FactoryOutputs/*/Product;int"));
    assert!(!saved.contains("INT"));
    assert_eq!(saved.lines().count(), lines_before, "replace, no duplicate");
    let presets = FilterPresets::from_text(&saved);
    let outputs: Vec<_> = presets
        .entries_for(1)
        .into_iter()
        .filter(|entry| entry.xml_path == "FactoryOutputs/*/Product")
        .collect();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].name, "My Outputs");
    assert_eq!(outputs[0].kind, "int");
    let selected = dialog.form.comboex_selected("$CBPROPERTY").unwrap() as usize;
    assert_eq!(dialog.entries[selected].name, "My Outputs");
    assert_eq!(dialog.cur_type, 1);
    assert_eq!(dialog.form.text("$VALLABEL"), "Number");

    // New xml path + uppercase GUID -> inserted at top of ;Product lowercased.
    dialog.form.set_text("$IVALUEXML", "Brand/New/Path");
    answers
        .borrow_mut()
        .push(Some(("New Preset".to_owned(), "GUID".to_owned())));
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    assert_eq!(
        defaults.borrow().last().cloned(),
        Some(("Brand".to_owned(), "int".to_owned()))
    );
    let saved = fs::read_to_string(&presets_file).unwrap();
    let lines: Vec<&str> = saved.lines().collect();
    let header = lines.iter().position(|line| *line == ";Product").unwrap();
    assert_eq!(lines[header + 1], "New Preset;Brand/New/Path;guid");
    assert_eq!(dialog.cur_type, 3);

    // Cancelled prompt (None): file and property selection unchanged.
    select_property_by_name(&mut dialog, "Abstract");
    let before_cancel = fs::read_to_string(&presets_file).unwrap();
    let valdesc = dialog.form.text("$VALDESC");
    let selected_before = dialog.form.comboex_selected("$CBPROPERTY");
    answers.borrow_mut().push(None);
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    assert_eq!(fs::read_to_string(&presets_file).unwrap(), before_cancel);
    assert_eq!(dialog.form.text("$VALDESC"), valdesc);
    assert_eq!(dialog.form.comboex_selected("$CBPROPERTY"), selected_before);

    // Accepted empty name: file unchanged, FILLCOMBO refresh selects entry 0.
    let before_empty = fs::read_to_string(&presets_file).unwrap();
    answers
        .borrow_mut()
        .push(Some((String::new(), "text".to_owned())));
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    assert_eq!(fs::read_to_string(&presets_file).unwrap(), before_empty);
    let selected = dialog.form.comboex_selected("$CBPROPERTY").unwrap() as usize;
    assert_eq!(selected, 0, "FILLCOMBO resets to the first entry (71276)");
    assert_eq!(dialog.form.text("$VALDESC"), dialog.entries[0].name);
}

#[test]
fn filterxml_save_preset_uses_multivalue_combobox_prompt() {
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-preset-prompt");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(temp.path(), PRESETS_FULL, BACKUP_MIN);
    let options = FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts);
    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    send_command(&mut dialog, "$CBEDITOR[1]");
    select_property_by_name(&mut dialog, "Outputs");
    let filter_hwnd = dialog.form.hwnd as isize;

    // --- Real GETUSERVALUE prompt: Name|Type labels, 2 inputs, Type ComboBox
    // over PROPERTY_TYPES; empty name accepted -> no write, FILLCOMBO refresh.
    let before = fs::read_to_string(&presets_file).unwrap();
    let driver = std::thread::spawn(move || {
        let prompt = wait_modal_dialog(filter_hwnd as HWND);
        let labels: Vec<String> = children_of_class(prompt, "Static")
            .into_iter()
            .map(control_text)
            .filter(|text| !text.is_empty())
            .collect();
        let edit = child_by_class(prompt, "Edit", 0);
        let combo = child_by_class(prompt, "ComboBox", 0);
        let edit_text = control_text(edit);
        let count = unsafe {
            SendMessageW(combo, 0x0146 /* CB_GETCOUNT */, 0, 0)
        };
        let items: Vec<String> = (0..count.max(0))
            .map(|index| combo_item(combo, index as usize))
            .collect();
        let cursel = unsafe {
            SendMessageW(combo, 0x0147 /* CB_GETCURSEL */, 0, 0)
        };
        set_control_text(edit, "");
        unsafe {
            PostMessageW(prompt, WM_KEYDOWN, VK_RETURN, 0);
        }
        assert_eq!(labels, vec!["Name".to_owned(), "Type".to_owned()]);
        assert_eq!(edit_text, "FactoryOutputs", "$SPLIT[1] default name");
        assert_eq!(count, 4);
        // AutoIt's GUICtrlCreateCombo inserts the creation text ("guid", the
        // current $COMMANDS[$CURTYPE]) as item 0; GUICtrlSetData then
        // appends text/int/bool and selects the matching "guid" entry.
        assert_eq!(items, vec!["guid", "text", "int", "bool"]);
        assert_eq!(cursel, 0, "current $COMMANDS[$CURTYPE] = guid selected");
    });
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    driver.join().unwrap();
    assert_eq!(
        fs::read_to_string(&presets_file).unwrap(),
        before,
        "empty name does not write the preset file"
    );
    assert_eq!(dialog.form.comboex_selected("$CBPROPERTY"), Some(0));
    assert_eq!(dialog.form.text("$VALDESC"), dialog.entries[0].name);

    // --- Real prompt: replace Outputs with "My Outputs" and Type = bool.
    select_property_by_name(&mut dialog, "Outputs");
    let lines_before = fs::read_to_string(&presets_file).unwrap().lines().count();
    let driver = std::thread::spawn(move || {
        let prompt = wait_modal_dialog(filter_hwnd as HWND);
        let edit = child_by_class(prompt, "Edit", 0);
        let combo = child_by_class(prompt, "ComboBox", 0);
        let edit_text = control_text(edit);
        let count = unsafe {
            SendMessageW(combo, 0x0146 /* CB_GETCOUNT */, 0, 0)
        };
        let items: Vec<String> = (0..count.max(0))
            .map(|index| combo_item(combo, index as usize))
            .collect();
        let cursel = unsafe { SendMessageW(combo, 0x0147, 0, 0) };
        let bool_index = items.iter().position(|item| item == "bool").unwrap_or(3) as usize;
        set_control_text(edit, "My Outputs");
        unsafe {
            SendMessageW(combo, 0x014E /* CB_SETCURSEL */, bool_index, 0);
            PostMessageW(prompt, WM_KEYDOWN, VK_RETURN, 0);
        }
        assert_eq!(edit_text, "FactoryOutputs");
        assert_eq!(items, vec!["guid", "text", "int", "bool"]);
        assert_eq!(cursel, 0);
        assert_eq!(bool_index, 3);
    });
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    driver.join().unwrap();
    let saved = fs::read_to_string(&presets_file).unwrap();
    assert!(saved.contains("My Outputs;FactoryOutputs/*/Product;bool"));
    assert_eq!(
        saved.lines().count(),
        lines_before,
        "replace without duplicate"
    );
    let presets = FilterPresets::from_text(&saved);
    let outputs: Vec<_> = presets
        .entries_for(1)
        .into_iter()
        .filter(|entry| entry.xml_path == "FactoryOutputs/*/Product")
        .collect();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].name, "My Outputs");
    assert_eq!(outputs[0].kind, "bool");
    let selected = dialog.form.comboex_selected("$CBPROPERTY").unwrap() as usize;
    assert_eq!(dialog.entries[selected].name, "My Outputs");
    assert_eq!(dialog.cur_type, 2);
    assert_eq!(dialog.form.text("$VALLABEL"), "Boolean");

    // --- Real prompt cancelled with Esc: file and selection unchanged.
    select_property_by_name(&mut dialog, "My Outputs");
    let before_cancel = fs::read_to_string(&presets_file).unwrap();
    let valdesc = dialog.form.text("$VALDESC");
    let selected_before = dialog.form.comboex_selected("$CBPROPERTY");
    let driver = std::thread::spawn(move || {
        let prompt = wait_modal_dialog(filter_hwnd as HWND);
        unsafe {
            PostMessageW(prompt, WM_KEYDOWN, VK_ESCAPE, 0);
        }
    });
    assert!(!send_menu(&mut dialog, "$M_DEFFLTSAVE"));
    driver.join().unwrap();
    assert_eq!(fs::read_to_string(&presets_file).unwrap(), before_cancel);
    assert_eq!(dialog.form.text("$VALDESC"), valdesc);
    assert_eq!(dialog.form.comboex_selected("$CBPROPERTY"), selected_before);
}

#[test]
fn filterxml_result_list_builder_and_sandbox_guard() {
    let _guard = SANDBOX_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let catalog_path = temp.path().join("builder_catalog.xml");
    fs::write(
        &catalog_path,
        r#"<AssetList><Assets>
<Asset><Template>Product</Template><Values><Standard><GUID>1010001</GUID></Standard></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>1900003</GUID></Standard></Asset>
<Asset><Template>WonderBuilding</Template><Values><Standard><GUID>1900001</GUID></Standard></Asset>
<Asset><Template>NamelessThing</Template><Values><Standard><GUID>1900002</GUID></Standard></Asset>
</Assets></AssetList>"#,
    )
    .unwrap();
    let loaded = load_assets_file(&catalog_path, &mut |_| {}).expect("builder catalog loads");
    let texts_path = temp.path().join("builder_texts.xml");
    fs::write(
        &texts_path,
        r#"<TextExport><Texts>
<Text><GUID>1010001</GUID><Text>Grain</Text></Text>
<Text><GUID>1900003</GUID><Text></Text></Text>
<Text><GUID>1900001</GUID><Text>Wonder</Text></Text>
</Texts></TextExport>"#,
    )
    .unwrap();
    let texts = GameTexts::load(&texts_path).expect("builder texts load");
    let hit = |guid: &str, name: &str| FilterHit {
        guid: guid.to_owned(),
        name: name.to_owned(),
        file_name: format!("{guid} [{name}].xml"),
    };
    let hits = vec![
        hit("1010001", "Grain"),
        hit("1900003", "name"),
        hit("1900001", "Wonder"),
        hit("1900002", "1900002"),
    ];
    // Editor templates are kept (1010001 Product, 1900003 Product with the
    // "name" fallback for empty text); non-editor templates need
    // $G_GLOBAL_SEARCH = 1 AND TEXTFORID != guid.
    assert_eq!(
        filter_result_lines(Some(&loaded), &texts, &hits, false),
        vec!["1010001 [Grain].xml", "1900003 [name].xml"]
    );
    assert_eq!(
        filter_result_lines(Some(&loaded), &texts, &hits, true),
        vec![
            "1010001 [Grain].xml",
            "1900003 [name].xml",
            "1900001 [Wonder].xml"
        ]
    );
    // Without a catalog/template match only the global-search branch keeps a
    // named asset.
    assert!(filter_result_lines(None, &texts, &hits, false).is_empty());
    assert_eq!(
        filter_result_lines(None, &texts, &hits, true),
        vec!["1010001 [Grain].xml", "1900001 [Wonder].xml"]
    );

    // Sandbox path / write: CRLF lines under quickload_work_root/EditorFiles,
    // never the shipped EditorFiles tree.
    let before_shipped = shipped_filter_objects_snapshot();
    let lines = filter_result_lines(Some(&loaded), &texts, &hits, false);
    let path = write_filter_result_list(&resources, &lines).expect("sandbox list written");
    assert_eq!(path, filter_result_list_path(&resources));
    let sandbox_root = quickload_work_root(&resources).join("EditorFiles");
    assert!(path.starts_with(&sandbox_root), "{}", path.display());
    if let Some(shipped) = &resources.editor_files {
        assert!(!path.starts_with(shipped), "{}", path.display());
    }
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "1010001 [Grain].xml\r\n1900003 [name].xml\r\n"
    );
    assert_eq!(
        shipped_filter_objects_snapshot(),
        before_shipped,
        "shipped EditorFiles untouched"
    );
    let _ = fs::remove_dir_all(sandbox_root.join("_gFilterObjects"));
}

#[test]
fn filterxml_result_picker_quickload_and_parser() {
    let _guard = SANDBOX_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // --- Pure result parser: name->guid, bare guid, multi ';' entries.
    assert_eq!(
        parse_filter_result_guid("Grain->1010001"),
        Some("1010001".to_owned())
    );
    assert_eq!(
        parse_filter_result_guid("1010001"),
        Some("1010001".to_owned())
    );
    assert_eq!(parse_filter_result_guid(""), None);
    assert_eq!(parse_filter_result_guid("   "), None);
    assert_eq!(
        parse_filter_result_guids("Grain->1010001;Grain Farm->1020001"),
        vec!["1010001", "1020001"]
    );
    assert_eq!(
        parse_filter_result_guid("Grain->1010001;Grain Farm->1020001"),
        Some("1010001".to_owned()),
        "OpenAsset uses the first selected result"
    );
    assert_eq!(
        parse_filter_result_guid("Name -> X->123"),
        Some("123".to_owned())
    );

    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-result-picker");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let hit = |guid: &str, name: &str| FilterHit {
        guid: guid.to_owned(),
        name: name.to_owned(),
        file_name: format!("{guid} [{name}].xml"),
    };
    let hits = vec![hit("1010001", "Grain"), hit("1020001", "Grain Farm")];
    let before_shipped = shipped_filter_objects_snapshot();

    // --- Accept default selection: QuickLoad over sandbox _gFilterObjects
    // with #_gFilter, tag 0, mode 1 and the preview strip enabled.
    let seen = RefCell::new(Vec::new());
    let result = pick_filter_result_with(
        parent.hwnd,
        Lang::English,
        &resources,
        Some(&loaded),
        &texts,
        &hits,
        false,
        |ql, env| {
            assert_eq!(ql.mode, 1);
            assert_eq!(ql.tag, 0);
            assert!(ql.show_preview, "$DO_SHOWPREVIEW = 1 preview strip");
            assert_eq!(ql.folders, vec!["_gFilterObjects".to_owned()]);
            seen.borrow_mut().push(
                ql.items
                    .iter()
                    .map(|item| (item.guid.clone(), item.name.clone()))
                    .collect::<Vec<_>>(),
            );
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Key {
                    vk: VK_RETURN as u32,
                    ctrl: false,
                    window,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert_eq!(result.as_deref(), Some("1010001"));
    assert_eq!(
        seen.borrow().as_slice(),
        &[vec![
            ("1010001".to_owned(), "Grain".to_owned()),
            ("1020001".to_owned(), "Grain Farm".to_owned())
        ]]
    );
    assert_eq!(
        fs::read_to_string(filter_result_list_path(&resources)).unwrap(),
        "1010001 [Grain].xml\r\n1020001 [Grain Farm].xml\r\n"
    );
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(find_owned_dialog(parent.hwnd).is_none());

    // --- Select the second row: mode 1 text "Grain Farm->1020001" parsed
    // back to the GUID.
    let result = pick_filter_result_with(
        parent.hwnd,
        Lang::English,
        &resources,
        Some(&loaded),
        &texts,
        &hits,
        false,
        |ql, env| {
            let index = ql
                .items
                .iter()
                .position(|item| item.guid == "1020001")
                .expect("second item");
            ql.form.listview_select("$QPICKLIST1", index);
            let window = ql.form.hwnd as isize;
            ql.handle_event(
                UiEvent::Key {
                    vk: VK_RETURN as u32,
                    ctrl: false,
                    window,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert_eq!(result.as_deref(), Some("1020001"));

    // --- Cancel via $CANCEL: None (Cancelled).
    let result = pick_filter_result_with(
        parent.hwnd,
        Lang::English,
        &resources,
        Some(&loaded),
        &texts,
        &hits,
        true,
        |ql, env| {
            let window = ql.form.hwnd as isize;
            let id = ql.form.control_id_for_var("$CANCEL").expect("$CANCEL");
            ql.handle_event(
                UiEvent::Command {
                    window,
                    id,
                    code: 0,
                },
                env,
            );
            true
        },
    )
    .expect("picker opens");
    assert_eq!(result, None);
    assert_ne!(unsafe { IsWindowEnabled(parent.hwnd) }, 0);
    assert!(find_owned_dialog(parent.hwnd).is_none());
    assert_eq!(shipped_filter_objects_snapshot(), before_shipped);

    let _ = fs::remove_dir_all(
        quickload_work_root(&resources)
            .join("EditorFiles")
            .join("_gFilterObjects"),
    );
}

#[test]
fn filterxml_default_search_picker_uses_quickload() {
    let _guard = SANDBOX_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let resources = resources();
    let temp = tempfile::tempdir().unwrap();
    let parent = make_parent("filterxml-default-picker");
    let loaded = load_catalog(temp.path());
    let texts = load_texts(temp.path());
    let (presets_file, backup_file) = write_presets(temp.path(), PRESETS_FULL, BACKUP_MIN);
    let loaded_guids: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let load_object = |guid: &str| -> bool {
        loaded_guids.borrow_mut().push(guid.to_owned());
        true
    };
    let options = FilterXmlOptions {
        load_object: Some(&load_object),
        ..FilterXmlOptions::new(&presets_file, &backup_file, Some(&loaded), &texts)
    };
    let before_shipped = shipped_filter_objects_snapshot();

    let mut dialog =
        FilterXmlDialog::open(parent.hwnd, Lang::English, &resources, &options).unwrap();
    send_command(&mut dialog, "$CBEDITOR[1]");
    select_property_by_name(&mut dialog, "StorageLevel");
    dialog.form.set_text("$IVALUE", "3");
    select_command_by_raw(&mut dialog, "is equal to");
    let filter_hwnd = dialog.form.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let ql = wait_modal_dialog(filter_hwnd as HWND);
        assert_ne!(unsafe { IsWindowVisible(ql) }, 0);
        unsafe {
            PostMessageW(ql, WM_KEYDOWN, VK_RETURN, 0);
        }
    });
    assert!(send_command(&mut dialog, "$BTSEARCHXML"));
    driver.join().unwrap();
    assert!(dialog.done);
    assert_eq!(
        dialog.result,
        FilterXmlResult::OpenAsset("1010001".to_owned())
    );
    assert_eq!(loaded_guids.borrow().as_slice(), &["1010001".to_owned()]);
    assert_eq!(
        fs::read_to_string(filter_result_list_path(&resources)).unwrap(),
        "1010001 [Grain].xml\r\n"
    );
    assert_eq!(shipped_filter_objects_snapshot(), before_shipped);

    // Cancel in QuickLoad keeps FILTERXML open (source `$RES = ""` path).
    let mut cancelled = open_on_product(&parent, &resources, &options);
    select_property_by_name(&mut cancelled, "StorageLevel");
    cancelled.form.set_text("$IVALUE", "3");
    select_command_by_raw(&mut cancelled, "is equal to");
    let filter_hwnd = cancelled.form.hwnd as isize;
    let driver = std::thread::spawn(move || {
        let ql = wait_modal_dialog(filter_hwnd as HWND);
        unsafe {
            PostMessageW(ql, WM_KEYDOWN, VK_ESCAPE, 0);
        }
    });
    assert!(!send_command(&mut cancelled, "$BTSEARCHXML"));
    driver.join().unwrap();
    assert!(!cancelled.done);
    assert_eq!(cancelled.result, FilterXmlResult::Cancelled);
    assert_eq!(
        loaded_guids.borrow().len(),
        1,
        "cancelled picker loads nothing"
    );
    assert_ne!(unsafe { IsWindowEnabled(cancelled.form.hwnd) }, 0);
    assert!(find_owned_dialog(cancelled.form.hwnd).is_none());
    assert_eq!(shipped_filter_objects_snapshot(), before_shipped);

    let _ = fs::remove_dir_all(
        quickload_work_root(&resources)
            .join("EditorFiles")
            .join("_gFilterObjects"),
    );
}
