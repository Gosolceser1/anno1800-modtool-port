//! Native Win32 tests for the settings dialogs (F44 `CREATEABOUTGUI`,
//! F43 `CREATEGLOBALGUI`, F16 `INILOAD`) plus the startup helpers.
//!
//! The tests create real Win32 windows through `NativeForm` / the dialog
//! cores, inspect real descendant controls, and drive the non-blocking cores
//! with synthetic `UiEvent`s (button clicks, EN_CHANGE, combo selection,
//! ListView notifications, context menus, keys). Configuration round-trips go
//! through `modtool_features::settings` (`Settings::load`/`save`,
//! `load_global_start`, `GlobalSwitchState::write_mod`) on temporary
//! directories, so the repository tree stays read-only.

#![allow(clippy::field_reassign_with_default)]

use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::settings::{
    ANNO_REGISTRY_KEY, ANNO_REGISTRY_VALUE, APP_VERSION, CargoEntry, FirstRunSetup, FleetRow,
    GAME_PATH_ENV, GLOBAL_CARGO_SLOTS, GLOBAL_START_TAG, GUID_RELEASED_SUFFIX, GlobalSwitchState,
    HelpAnchor, HelpTarget, MaintenanceAction, NoRegistry, RegistryLookup, Settings, SettingsError,
    TextureQuality, WELCOME_HINT_ENGLISH, WELCOME_HINT_GERMAN, execute_maintenance, first_run_due,
    load_global_start, read_welcome_marker, update_global_lv,
};
use modtool_features::translation::Language;
use modtool_gui::form::{Lang, translate};
use modtool_gui::form_data_extra::form;
use modtool_gui::native::{CreateOptions, NativeForm, UiEvent, inspect};
use modtool_gui::resources::Resources;
use modtool_gui::settings_ui::{
    AboutClose, AboutDialog, AboutOptions, AboutRequest, EDIT_CARGO_AMOUNT_NOTICE, GlobalClose,
    GlobalDialogParams, GlobalRequest, GlobalSettingsDialog, GlobalSettingsOptions, IconTable,
    IniLoadDialog, IniLoadOptions, IniLoadOutcome, IniLoadRequest, PICK_CARGO_NOTICE,
    PICK_SHIP_NOTICE, Win32Registry, about_request_notice, create_temp_menu,
    create_temp_menu_for_settings, dialog_help_target, global_request_notice, ini_save, open_about,
    open_global_settings, open_help_target, open_help_target_panel, open_ini_load,
    settings_app_root, startup_config, take_restart_request, welcome_if_due,
};
use modtool_gui::texts::GameTexts;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetDlgItem, GetParent, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextW, PostMessageW, SendMessageW, WM_CLOSE,
    WM_COMMAND,
};

const EN_CHANGE: u16 = 0x0300;
const CBN_SELCHANGE: u16 = 1;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn window_size(hwnd: HWND) -> (i32, i32) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn exstyle(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn window_title(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

/// Direct child controls of the form (excludes nested helper windows such as
/// a ComboBox's internal edit/list or a ListView header).
fn direct_children(form_hwnd: HWND) -> Vec<inspect::ChildInfo> {
    inspect::children(form_hwnd)
        .into_iter()
        .filter(|child| unsafe { GetParent(child.hwnd as HWND) } == form_hwnd)
        .collect()
}

/// Count direct children of a Win32 window class (class names are matched
/// case-insensitively: Windows canonicalises e.g. "Edit" / "ComboBox").
fn count_class(children: &[inspect::ChildInfo], class: &str) -> usize {
    children
        .iter()
        .filter(|child| child.class.eq_ignore_ascii_case(class))
        .count()
}

/// `WS_VISIBLE` of a control from the direct-children snapshot (works while
/// the top-level window is hidden, where `IsWindowVisible` is always false).
fn child_visible(children: &[inspect::ChildInfo], form: &NativeForm, var: &str) -> bool {
    let id = form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("control {var} has an id")) as i32;
    let child = children
        .iter()
        .find(|child| child.id == id)
        .unwrap_or_else(|| panic!("child info for {var}"));
    (child.style & 0x1000_0000) != 0
}

/// Read a control text directly (`WM_GETTEXT`) for anonymous instances.
fn control_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 1024];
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

fn instance_text(form: &NativeForm, instance: &str) -> String {
    control_text(
        form.hwnd_by_instance(instance)
            .unwrap_or_else(|| panic!("instance {instance} exists")),
    )
}

fn key_event(dialog_hwnd: HWND, vk: u32) -> UiEvent {
    UiEvent::Key {
        vk,
        ctrl: false,
        window: dialog_hwnd as isize,
    }
}

fn about_command(dialog: &mut AboutDialog, var: &str, code: u16) -> bool {
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("F44 control {var} exists"));
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command { window, id, code })
}

fn about_click(dialog: &mut AboutDialog, var: &str) -> bool {
    about_command(dialog, var, 0)
}

fn global_command(dialog: &mut GlobalSettingsDialog, var: &str, code: u16) -> bool {
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("F43 control {var} exists"));
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command { window, id, code })
}

fn global_click(dialog: &mut GlobalSettingsDialog, var: &str) -> bool {
    global_command(dialog, var, 0)
}

fn ini_command(dialog: &mut IniLoadDialog, var: &str, code: u16) -> bool {
    let id = dialog
        .form
        .control_id_for_var(var)
        .unwrap_or_else(|| panic!("F16 control {var} exists"));
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Command { window, id, code })
}

fn ini_click(dialog: &mut IniLoadDialog, var: &str) -> bool {
    ini_command(dialog, var, 0)
}

fn list_notify(dialog: &mut GlobalSettingsDialog, list_var: &str, code: i32) -> bool {
    let id = dialog
        .form
        .control_id_for_var(list_var)
        .unwrap_or_else(|| panic!("F43 list {list_var} exists"));
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::Notify {
        window,
        id,
        code: code as u32,
    })
}

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn write_file(path: &Path, contents: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

fn write_asset(app_dir: &Path, file_name: &str, xml: &str) {
    write_file(
        &app_dir.join("EditorFiles").join("_tAll").join(file_name),
        xml,
    );
}

/// Ship/item assets for F43 slot counts, stack sizes and maintenance:
/// 101121 flagship (SlotCount 3, Maintenance 250), 100438 trade ship
/// (SlotCount 2, Maintenance 100), 100437 war ship (SlotCount 2,
/// Maintenance 100), 1010200 item (MaxStackSize 20).
fn write_global_assets(app_dir: &Path) {
    write_asset(
        app_dir,
        "101121 [Flagship].xml",
        "<Asset><Values><ItemContainer><SlotCount>3</SlotCount></ItemContainer></Values>\
         <ShipMaintenance><Maintenance>250</Maintenance></ShipMaintenance></Asset>",
    );
    write_asset(
        app_dir,
        "100438 [Trade Ship].xml",
        "<Asset><Values><ItemContainer><SlotCount>2</SlotCount></ItemContainer></Values>\
         <ShipMaintenance><Maintenance>100</Maintenance></ShipMaintenance></Asset>",
    );
    write_asset(
        app_dir,
        "100437 [War Ship].xml",
        "<Asset><Values><ItemContainer><SlotCount>2</SlotCount></ItemContainer></Values>\
         <ShipMaintenance><Maintenance>100</Maintenance></ShipMaintenance></Asset>",
    );
    write_asset(
        app_dir,
        "1010200 [Item].xml",
        "<Asset><Values><Item><MaxStackSize>20</MaxStackSize></Item></Values></Asset>",
    );
}

/// Ship names chosen so the `LVS_SORTASCENDING` lists keep the flagship
/// (101121) as row 0 in every fleet.
fn game_texts(dir: &Path) -> GameTexts {
    let path = dir.join("texts_fixture.xml");
    write_file(
        &path,
        "<TextExport><Texts>\
         <Text><GUID>101121</GUID><Text>A Flagship</Text></Text>\
         <Text><GUID>100438</GUID><Text>B Trade Ship</Text></Text>\
         <Text><GUID>100437</GUID><Text>C War Ship</Text></Text>\
         </Texts></TextExport>",
    );
    GameTexts::load(&path).unwrap()
}

fn make_game_dir(root: &Path, name: &str) -> PathBuf {
    let game = root.join(name);
    fs::create_dir_all(game.join("maindata")).unwrap();
    fs::write(game.join("maindata").join("data0.rda"), b"rda").unwrap();
    game
}

fn sample_ini() -> &'static str {
    "lang_gui=0\r\n\
     lang=english\r\n\
     gamepath=C:\\Games\\Anno 1800\r\n\
     editor=C:\\Tools\\MyEditor.exe\r\n\
     base_guid=1400005000\r\n\
     autoinstall=0\r\n\
     autoinstallmodels=1\r\n\
     backup_mods=1\r\n\
     manual_guid=1\r\n\
     modtool_first=0\r\n\
     use_f_keys=1\r\n\
     auto_isMainFactory=0\r\n\
     intro=0\r\n\
     user_name=Alice\r\n\
     <users>\r\n\
     Alice=1400005000\r\n\
     Bob=1400009000\r\n\
     </users>\r\n"
}

fn load_sample_settings(app_dir: &Path) -> Settings {
    write_file(&app_dir.join("AssetEditor.ini"), sample_ini());
    Settings::load(app_dir).unwrap().settings
}

fn fresh_setup_for(game: &Path) -> FirstRunSetup {
    let game_text = game.to_string_lossy().into_owned();
    let env = move |name: &str| -> Option<String> {
        if name == GAME_PATH_ENV {
            Some(game_text.clone())
        } else {
            None
        }
    };
    FirstRunSetup::fresh(&NoRegistry, &env)
}

fn global_params<'a>(
    resources: &'a Resources,
    app_dir: &Path,
    game_dir: &Path,
    texts: &'a GameTexts,
    lang: Lang,
) -> GlobalDialogParams<'a> {
    GlobalDialogParams {
        parent: std::ptr::null_mut(),
        lang,
        resources,
        app_dir: app_dir.to_path_buf(),
        game_dir: game_dir.to_path_buf(),
        modtool_first: true,
        texts,
    }
}

// ---------------------------------------------------------------------------
// 1. Real Win32 creation from the generated inventory tables
// ---------------------------------------------------------------------------

#[test]
fn generated_forms_create_real_win32_windows() {
    let resources = resources();

    // --- F44 CREATEABOUTGUI: 720x750 layered, 42 controls. ---------------
    let spec44 = form("F44").unwrap();
    assert_eq!(spec44.controls.len(), 42);
    let f44 = NativeForm::create(
        &spec44.window,
        spec44.controls,
        spec44.menus,
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("F44 window created");
    assert_eq!(window_size(f44.hwnd), (720, 750));
    assert_eq!(exstyle(f44.hwnd), 0x0008_0000);
    assert_ne!(exstyle(f44.hwnd) & 0x0008_0000, 0, "WS_EX_LAYERED");
    assert_eq!(window_title(f44.hwnd), "");
    let children = direct_children(f44.hwnd);
    assert_eq!(children.len(), 42);
    assert_eq!(count_class(&children, "COMBOBOX"), 1);
    assert_eq!(count_class(&children, "EDIT"), 1);
    assert_eq!(count_class(&children, "BUTTON"), 18);
    assert_eq!(count_class(&children, "STATIC"), 22);
    assert_eq!(f44.text("$LBUSER"), "User Name");
    assert_eq!(f44.text("$BTSETTINGSCLOSE"), "Close");
    assert_eq!(f44.text("$BTWEBSITE"), "Website");
    assert_eq!(f44.text("$BTBASEGUIDDEC"), "<");
    assert_eq!(f44.text("$BTBASEGUIDINC"), ">");
    assert_eq!(f44.text("$CHANDLEMAINFACTORY"), "Auto-handle IsMainFactory");
    assert_eq!(instance_text(&f44, "F44-I0011"), "Configuration");
    assert_eq!(instance_text(&f44, "F44-I0031"), "Cleaning up");
    assert_eq!(instance_text(&f44, "F44-I0042"), "24.10.2022");
    // Pictures are disabled STATIC controls (65485 / 65547).
    assert_eq!(
        unsafe { IsWindowEnabled(f44.hwnd_by_instance("F44-I0009").unwrap()) },
        0
    );
    assert_eq!(
        unsafe { IsWindowEnabled(f44.hwnd_by_instance("F44-I0030").unwrap()) },
        0
    );
    // German table language: inventory texts.
    drop(f44);
    let f44_de = NativeForm::create(
        &spec44.window,
        spec44.controls,
        spec44.menus,
        &resources,
        Lang::German,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .unwrap();
    assert_eq!(f44_de.text("$LBUSER"), "Benutzername");
    assert_eq!(f44_de.text("$BTSETTINGSCLOSE"), "Schließen");
    assert_eq!(
        f44_de.text("$CAUTOINSTALL"),
        "Mods automatisch installieren"
    );
    assert_eq!(instance_text(&f44_de, "F44-I0011"), "Konfiguration");
    drop(f44_de);

    // --- F43 CREATEGLOBALGUI: 640x460, exstyle 0x90000, 55 controls. -----
    let spec43 = form("F43").unwrap();
    assert_eq!(spec43.controls.len(), 55);
    let f43 = NativeForm::create(
        &spec43.window,
        spec43.controls,
        spec43.menus,
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("F43 window created");
    assert_eq!(window_size(f43.hwnd), (640, 460));
    assert_eq!(exstyle(f43.hwnd), 0x0009_0000);
    assert_ne!(exstyle(f43.hwnd) & 0x0008_0000, 0, "WS_EX_LAYERED");
    assert_eq!(window_title(f43.hwnd), "");
    let children = direct_children(f43.hwnd);
    assert_eq!(children.len(), 55);
    assert_eq!(count_class(&children, "SysListView32"), 3);
    assert_eq!(count_class(&children, "EDIT"), 3);
    assert_eq!(count_class(&children, "BUTTON"), 30);
    assert_eq!(count_class(&children, "STATIC"), 19);
    assert_eq!(f43.text("$BTRESET"), "Reset");
    assert_eq!(f43.text("$BTSAVE"), "Save");
    assert_eq!(f43.text("$BTCLOSE"), "Close");
    assert_eq!(f43.text("$FUNDS_EASY"), "75000");
    assert_eq!(f43.text("$FUNDS_MEDIUM"), "50000");
    assert_eq!(f43.text("$FUNDS_HARD"), "25000");
    assert_eq!(f43.text("$LLABEL"), "Trade fleet");
    assert_eq!(instance_text(&f43, "F43-I0010"), "Start options");
    assert!(child_visible(&children, &f43, "$LTRADINGFLEET"));
    assert!(!child_visible(&children, &f43, "$LWARFLEET"));
    assert!(!child_visible(&children, &f43, "$LONESHIP"));
    assert_eq!(
        children
            .iter()
            .filter(
                |c| c.class.eq_ignore_ascii_case("SysListView32") && (c.style & 0x1000_0000) != 0
            )
            .count(),
        1
    );
    drop(f43);
    let f43_de = NativeForm::create(
        &spec43.window,
        spec43.controls,
        spec43.menus,
        &resources,
        Lang::German,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .unwrap();
    assert_eq!(instance_text(&f43_de, "F43-I0010"), "Start-Optionen");
    assert_eq!(f43_de.text("$BTSAVE"), "Sichern");
    assert_eq!(f43_de.text("$BTRESET"), "Reset");
    assert_eq!(f43_de.text("$BTCLOSE"), "Schließen");
    assert_eq!(f43_de.text("$FUNDS_EASY"), "75000");
    assert_eq!(f43_de.text("$REMOVE_NORTHERN"), "Alte Welt");
    drop(f43_de);

    // --- F16 INILOAD first-run: 940x348 layered, 29 controls. ------------
    let spec16 = form("F16").unwrap();
    assert_eq!(spec16.controls.len(), 29);
    let f16 = NativeForm::create(
        &spec16.window,
        spec16.controls,
        spec16.menus,
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("F16 window created");
    assert_eq!(window_size(f16.hwnd), (940, 348));
    assert_eq!(exstyle(f16.hwnd), 0x0008_0000);
    assert_eq!(window_title(f16.hwnd), "");
    let children = direct_children(f16.hwnd);
    assert_eq!(children.len(), 29);
    assert_eq!(count_class(&children, "EDIT"), 3);
    assert_eq!(count_class(&children, "BUTTON"), 11);
    assert_eq!(count_class(&children, "STATIC"), 15);
    assert_eq!(f16.text("$BTEXIT"), "Ende");
    assert_eq!(f16.text("$BTPATH"), "...");
    assert_eq!(f16.text("$LBUSER"), "Benutzer");
    assert_eq!(f16.text("$LBPATH"), "Anno 1800 Spiele-Ordner");
    assert_eq!(instance_text(&f16, "F16-I0010"), "Sprache wählen");
    assert_eq!(f16.text("$RB0"), "Am besten, ~20.2 GB, ~5:00 Minuten");
    assert_eq!(f16.text("$RB5"), "Keine Texturen, ~1.8 GB, ~2:30 Minuten");
    assert_eq!(f16.text("$IUSER"), "Pogobuckel");
}

// ---------------------------------------------------------------------------
// 2. F44 Configuration dialog — binding, language, validation, toggles
// ---------------------------------------------------------------------------

#[test]
fn about_dialog_binds_loaded_ini_and_language() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let settings = load_sample_settings(dir.path());

    let dialog = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        dir.path(),
        settings.clone(),
    )
    .expect("F44 dialog opens");

    assert_eq!(dialog.form.text("$LBUSER"), "User Name");
    assert_eq!(dialog.form.text("$BTSETTINGSCLOSE"), "Close");
    assert_eq!(instance_text(&dialog.form, "F44-I0011"), "Configuration");
    assert_eq!(instance_text(&dialog.form, "F44-I0042"), "24.10.2022");
    assert_eq!(dialog.editor_label(), "MyEditor.exe");
    assert_eq!(dialog.form.text("$BTNEWBASEGUID"), "1400005000");
    assert!(dialog.base_guid_valid());
    assert!(dialog.form.is_enabled_var("$BTSETTINGSCLOSE"));
    // $IUSER combo: every <users> entry, current user selected (65514–65522).
    assert_eq!(dialog.user_names(), ["Alice", "Bob"]);
    assert_eq!(dialog.form.combo_selected("$IUSER"), Some(0));
    assert_eq!(dialog.form.text("$IUSER"), "Alice");
    // The combo is created with dropdown space (defect fix 8): AutoIt's
    // GUICtrlCreateCombo(.., 200, 24) computed it internally; the raw Win32
    // combo reports only the closed edit height through GetWindowRect, so the
    // creation spec carries the dropped height.
    let combo_spec = dialog
        .form
        .specs
        .iter()
        .find(|spec| spec.var == "$IUSER")
        .expect("$IUSER spec");
    assert_eq!(combo_spec.kind, modtool_gui::form::Kind::Combo);
    assert_eq!(combo_spec.rect.h, 24 + 18 * 8);
    // Checkboxes bound from the INI (65572–65611).
    assert!(!dialog.form.is_checked("$CAUTOINSTALL"));
    assert!(dialog.form.is_checked("$CAUTOINSTALLMODELS"));
    assert!(dialog.form.is_checked("$CBACKUPMODS"));
    assert!(dialog.form.is_checked("$CMANUALGUID"));
    assert!(!dialog.form.is_checked("$CMODTOOLFIRST"));
    assert!(dialog.form.is_checked("$CUSE_F_KEYS"));
    assert!(!dialog.form.is_checked("$CHANDLEMAINFACTORY"));
    assert!(!dialog.form.is_checked("$CINSTALLINTRO"));
    // auto_isMainFactory = 0 → $MAINFACTORYCHECK must be enabled in the editor.
    assert!(dialog.main_factory_check_enabled());
    drop(dialog);

    let dialog_de = AboutDialog::open(
        &resources,
        Lang::German,
        std::ptr::null_mut(),
        dir.path(),
        settings,
    )
    .unwrap();
    assert_eq!(dialog_de.form.text("$LBUSER"), "Benutzername");
    assert_eq!(
        dialog_de.form.text("$CAUTOINSTALL"),
        "Mods automatisch installieren"
    );
    assert_eq!(
        dialog_de.form.text("$BTCHOOSEEDITOR"),
        "Wähle deinen Text-Editor"
    );
    assert_eq!(dialog_de.form.text("$BTSETTINGSCLOSE"), "Schließen");
    assert_eq!(
        dialog_de.form.text("$CMODTOOLFIRST"),
        "ModTool-Mods zuerst laden"
    );
    assert_eq!(instance_text(&dialog_de.form, "F44-I0011"), "Konfiguration");
    assert_eq!(instance_text(&dialog_de.form, "F44-I0031"), "Aufräumen");
}

#[test]
fn about_dialog_validation_spinner_user_and_toggle_commit() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let settings = load_sample_settings(dir.path());
    let mut dialog = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        dir.path(),
        settings,
    )
    .unwrap();
    let hwnd = dialog.form.hwnd;
    assert_eq!(dialog.settings.base_guid, 1_400_005_000);

    // EN_CHANGE → LANGVALID($BTNEWBASEGUID) (45369–45373, 55037–55053).
    dialog.form.set_text("$BTNEWBASEGUID", "1399999999");
    about_command(&mut dialog, "$BTNEWBASEGUID", EN_CHANGE);
    assert!(!dialog.base_guid_valid());
    assert!(!dialog.form.is_enabled_var("$BTSETTINGSCLOSE"));
    assert_eq!(dialog.settings.base_guid, 1_400_005_000);
    // Clicking the disabled Close button does nothing.
    assert!(!about_click(&mut dialog, "$BTSETTINGSCLOSE"));
    assert!(!dialog.done);

    dialog.form.set_text("$BTNEWBASEGUID", "14000abc00");
    about_command(&mut dialog, "$BTNEWBASEGUID", EN_CHANGE);
    assert!(!dialog.base_guid_valid());

    // Legacy 10-character truncation writes the truncated value back.
    dialog.form.set_text("$BTNEWBASEGUID", "1400001500999");
    about_command(&mut dialog, "$BTNEWBASEGUID", EN_CHANGE);
    assert_eq!(dialog.form.text("$BTNEWBASEGUID"), "1400001500");
    assert!(dialog.base_guid_valid());
    assert!(dialog.form.is_enabled_var("$BTSETTINGSCLOSE"));
    assert_eq!(dialog.settings.base_guid, 1_400_001_500);

    // Spinner ±1000 (65653–65660); adjust_base_guid clamps to 1.4b..2.1b.
    about_click(&mut dialog, "$BTBASEGUIDINC");
    assert_eq!(dialog.settings.base_guid, 1_400_002_500);
    assert_eq!(dialog.form.text("$BTNEWBASEGUID"), "1400002500");
    about_click(&mut dialog, "$BTBASEGUIDDEC");
    assert_eq!(dialog.settings.base_guid, 1_400_001_500);
    dialog.form.set_text("$BTNEWBASEGUID", "2100000000");
    about_command(&mut dialog, "$BTNEWBASEGUID", EN_CHANGE);
    about_click(&mut dialog, "$BTBASEGUIDINC");
    assert_eq!(dialog.settings.base_guid, 2_100_000_000);
    assert_eq!(dialog.form.text("$BTNEWBASEGUID"), "2100000000");
    dialog.form.set_text("$BTNEWBASEGUID", "1400000000");
    about_command(&mut dialog, "$BTNEWBASEGUID", EN_CHANGE);
    about_click(&mut dialog, "$BTBASEGUIDDEC");
    assert_eq!(dialog.settings.base_guid, 1_400_000_000);

    // $IUSER selection (65645–65652): known user → stored GUID.
    dialog.form.combo_select("$IUSER", 1);
    assert_eq!(dialog.form.text("$IUSER"), "Bob");
    about_command(&mut dialog, "$IUSER", CBN_SELCHANGE);
    assert_eq!(dialog.settings.user_name, "Bob");
    assert_eq!(dialog.settings.base_guid, 1_400_009_000);
    assert_eq!(dialog.form.text("$BTNEWBASEGUID"), "1400009000");
    assert!(dialog.base_guid_valid());

    // Unknown user → added with the current base GUID.
    dialog.form.set_text("$IUSER", "Carol");
    about_command(&mut dialog, "$IUSER", CBN_SELCHANGE);
    assert_eq!(dialog.settings.user_name, "Carol");
    assert_eq!(dialog.settings.base_guid, 1_400_009_000);
    assert!(dialog.user_names().iter().any(|name| name == "Carol"));
    assert!(
        dialog
            .settings
            .effective_users()
            .iter()
            .any(|user| user.name == "Carol" && user.base_guid == 1_400_009_000)
    );

    // Checkbox toggles persist live; $CMODTOOLFIRST emits UNDERSCOREMODS.
    dialog.form.set_checked("$CAUTOINSTALL", true);
    about_click(&mut dialog, "$CAUTOINSTALL");
    assert!(dialog.settings.auto_install);
    dialog.form.set_checked("$CBACKUPMODS", false);
    about_click(&mut dialog, "$CBACKUPMODS");
    assert!(!dialog.settings.backup_mods);
    dialog.form.set_checked("$CMODTOOLFIRST", true);
    about_click(&mut dialog, "$CMODTOOLFIRST");
    assert!(dialog.settings.modtool_first);
    dialog.form.set_checked("$CUSE_F_KEYS", false);
    about_click(&mut dialog, "$CUSE_F_KEYS");
    assert!(!dialog.settings.use_f_keys);
    dialog.form.set_checked("$CMANUALGUID", false);
    about_click(&mut dialog, "$CMANUALGUID");
    assert!(!dialog.settings.manual_guid);
    dialog.form.set_checked("$CAUTOINSTALLMODELS", false);
    about_click(&mut dialog, "$CAUTOINSTALLMODELS");
    assert!(!dialog.settings.auto_install_models);
    dialog.form.set_checked("$CHANDLEMAINFACTORY", true);
    about_click(&mut dialog, "$CHANDLEMAINFACTORY");
    assert!(dialog.settings.auto_handle_main_factory);
    assert!(!dialog.main_factory_check_enabled());
    assert_eq!(
        dialog.take_requests(),
        vec![AboutRequest::UnderscoreMods(true)]
    );

    // $BTSETTINGSCLOSE commits user + base GUID (65734–65740).
    assert!(about_click(&mut dialog, "$BTSETTINGSCLOSE"));
    assert!(dialog.done);
    assert_eq!(dialog.close_reason, AboutClose::CloseButton);
    assert_eq!(dialog.settings.user_name, "Carol");
    assert_eq!(dialog.settings.base_guid, 1_400_009_000);

    // Save round-trip through settings.rs: re-read AssetEditor.ini.
    let mut settings_to_save = dialog.settings.clone();
    let save = settings_to_save.save(dir.path()).unwrap();
    assert!(save.path.ends_with("AssetEditor.ini"));
    let reloaded = Settings::load(dir.path()).unwrap().settings;
    assert_eq!(reloaded.user_name, "Carol");
    assert_eq!(reloaded.base_guid, 1_400_009_000);
    assert!(reloaded.auto_install);
    assert!(!reloaded.backup_mods);
    assert!(reloaded.modtool_first);
    assert!(!reloaded.use_f_keys);
    assert!(!reloaded.manual_guid);
    assert!(!reloaded.auto_install_models);
    assert!(reloaded.auto_handle_main_factory);
    assert_eq!(reloaded.editor, r"C:\Tools\MyEditor.exe");
    assert!(
        reloaded
            .effective_users()
            .iter()
            .any(|user| user.name == "Carol" && user.base_guid == 1_400_009_000)
    );
    drop(dialog);

    // Esc: toggles and validated base GUID stay live, pending combo text is
    // not committed (the source's WM_CLOSE path has no commit).
    let mut escape = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        dir.path(),
        reloaded,
    )
    .unwrap();
    escape.form.set_checked("$CAUTOINSTALL", false);
    about_click(&mut escape, "$CAUTOINSTALL");
    assert!(!escape.settings.auto_install);
    escape.form.set_text("$IUSER", "Dave");
    assert!(escape.handle_event(key_event(hwnd, 0x1B)));
    assert!(escape.done);
    assert_eq!(escape.close_reason, AboutClose::WindowClosed);
    assert_eq!(escape.settings.user_name, "Carol");
    assert!(!escape.settings.auto_install);
}

#[test]
fn about_dialog_editor_requests_help_notices_and_intro() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    fs::create_dir_all(&app_dir).unwrap();
    let game_dir = make_game_dir(dir.path(), "game");
    // Intro mod source shipped in res\ModToolLogo (74484–74489).
    write_file(
        &app_dir.join("res/ModToolLogo/data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );
    write_file(
        &app_dir.join("res/ModToolLogo/data/ui/video/intro_vid.bik"),
        b"bik",
    );
    let resources = resources();
    let mut settings = Settings::default();
    settings.intro = false;
    settings.game_path = game_dir.clone();
    let mut dialog = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app_dir,
        settings,
    )
    .unwrap();

    // $BTCHOOSEEDITOR (65619–65623).
    about_click(&mut dialog, "$BTCHOOSEEDITOR");
    assert_eq!(dialog.take_requests(), vec![AboutRequest::ChooseEditor]);
    let fake_editor = dir.path().join("fake_editor.exe");
    write_file(&fake_editor, b"exe");
    assert!(!dialog.set_editor_path(&dir.path().join("missing.exe")));
    assert_eq!(dialog.settings.editor, "notepad.exe");
    assert_eq!(dialog.editor_label(), "notepad.exe");
    assert!(dialog.set_editor_path(&fake_editor));
    assert_eq!(dialog.settings.editor, fake_editor.to_string_lossy());
    assert_eq!(dialog.editor_label(), "fake_editor.exe");
    assert_eq!(dialog.settings.editor_display_name(), "fake_editor.exe");

    // $BTRELEASEGUIDS (GUID-manager backend) and $CMODTOOLFIRST.
    about_click(&mut dialog, "$BTRELEASEGUIDS");
    about_click(&mut dialog, "$BTWEBSITE");
    about_click(&mut dialog, "$BTHELPABOUT");
    let requests = dialog.take_requests();
    assert_eq!(requests[0], AboutRequest::ReleaseUnusedGuids);
    assert_eq!(
        requests[1],
        AboutRequest::OpenUrl("https://annomodtool.wixsite.com/main".to_owned())
    );
    match &requests[2] {
        AboutRequest::ShowHelp(target) => {
            assert_eq!(target.anchor, Some(HelpAnchor::Settings));
            assert_eq!(target.tag, "settings");
            assert!(target.uri.ends_with("#settings"), "{}", target.uri);
        }
        other => panic!("unexpected request {other:?}"),
    }
    // Every F44 request is implemented by the wrapper now: no honest
    // "not wired" fallback notices remain.
    assert!(about_request_notice(&AboutRequest::ReleaseUnusedGuids).is_none());
    assert!(about_request_notice(&AboutRequest::UnderscoreMods(true)).is_none());
    assert!(about_request_notice(&AboutRequest::OpenUrl(String::new())).is_none());
    assert!(about_request_notice(&AboutRequest::ChooseEditor).is_none());
    // The non-blocking core runs the real GUID release backend on the sandbox.
    let released = dialog.release_unused_guids().expect("release unused guids");
    assert!(released.released.is_empty());
    assert!(released.cache_path.is_file());
    assert_eq!(
        dialog.released_guids.as_ref().map(|r| r.released_count()),
        Some(0)
    );
    assert!(dialog.take_notices().is_empty());

    // $CINSTALLINTRO on/off with real file operations (65677–65684).
    dialog.form.set_checked("$CINSTALLINTRO", true);
    about_click(&mut dialog, "$CINSTALLINTRO");
    assert!(dialog.settings.intro);
    assert!(
        game_dir
            .join("mods/ModToolLogo/data/config/export/main/asset/assets.xml")
            .is_file()
    );
    assert!(
        game_dir
            .join("mods/ModToolLogo/data/ui/video/intro_vid.bik")
            .is_file()
    );
    dialog.form.set_checked("$CINSTALLINTRO", false);
    about_click(&mut dialog, "$CINSTALLINTRO");
    assert!(!dialog.settings.intro);
    assert!(!game_dir.join("mods/ModToolLogo").exists());
    assert!(!game_dir.join("data/ui/video/intro_vid.bik").exists());
    assert!(dialog.take_notices().is_empty());

    // Maintenance buttons only emit requests; the wrapper confirms + runs.
    about_click(&mut dialog, "$BTPURGECACHE");
    about_click(&mut dialog, "$BTPURGECACHE2");
    about_click(&mut dialog, "$BTREEXTRACT");
    assert_eq!(
        dialog.take_requests(),
        vec![
            AboutRequest::Maintenance(MaintenanceAction::ClearCache),
            AboutRequest::Maintenance(MaintenanceAction::ClearCacheAndModels),
            AboutRequest::Maintenance(MaintenanceAction::ReextractData),
        ]
    );
    drop(dialog);

    // Missing intro source: honest notice, checkbox and flag reverted.
    let app_without_source = dir.path().join("app_no_intro");
    fs::create_dir_all(&app_without_source).unwrap();
    let mut missing = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app_without_source,
        Settings {
            intro: false,
            game_path: game_dir.clone(),
            ..Settings::default()
        },
    )
    .unwrap();
    missing.form.set_checked("$CINSTALLINTRO", true);
    about_click(&mut missing, "$CINSTALLINTRO");
    assert!(!missing.settings.intro);
    assert!(!missing.form.is_checked("$CINSTALLINTRO"));
    let notices = missing.take_notices();
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains("Show ModTool intro"), "{}", notices[0]);
    drop(missing);

    // $CMODTOOLFIRST: flag persisted, UNDERSCOREMODS runs the real backend.
    let mut mod_first = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app_without_source,
        Settings::default(),
    )
    .unwrap();
    mod_first.form.set_checked("$CMODTOOLFIRST", false);
    about_click(&mut mod_first, "$CMODTOOLFIRST");
    assert!(!mod_first.settings.modtool_first);
    assert_eq!(
        mod_first.take_requests(),
        vec![AboutRequest::UnderscoreMods(false)]
    );
    let underscore = mod_first
        .execute_underscore_mods(false)
        .expect("underscore mods");
    assert!(!underscore.modtool_first);
    assert_eq!(
        mod_first
            .underscore
            .as_ref()
            .map(|u| u.report.renamed.len()),
        Some(0)
    );
    assert!(
        about_request_notice(&AboutRequest::UnderscoreMods(true)).is_none(),
        "no not-wired fallback notice remains"
    );
    assert!(mod_first.take_notices().is_empty());

    // Help resolution: workspace distribution provides html/Ger/modtool.htm,
    // a missing file yields an honest notice.
    let target = dialog_help_target(&app_dir, &resources, Lang::English, HelpAnchor::Settings);
    assert_eq!(target.tag, "settings");
    let missing_target = HelpTarget {
        file: dir.path().join("missing.htm"),
        anchor: Some(HelpAnchor::Settings),
        tag: "settings".to_owned(),
        uri: "file:///missing.htm#settings".to_owned(),
    };
    let error = open_help_target(&missing_target).unwrap_err();
    assert!(error.contains("Help viewer (INFOBOX)"), "{error}");
}

#[test]
fn about_maintenance_actions_clean_only_their_paths() {
    let resources = resources();

    // ClearCache: Temp\*.cache removed, Temp recreated empty, no models flag.
    let dir1 = tempfile::tempdir().unwrap();
    let app1 = dir1.path().join("app");
    write_file(&app1.join("Temp/old.cache"), b"cache");
    write_file(&app1.join("Temp/sub/keep.txt"), b"keep");
    let mut dialog1 = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app1,
        Settings::default(),
    )
    .unwrap();
    about_click(&mut dialog1, "$BTPURGECACHE");
    assert_eq!(
        dialog1.take_requests(),
        vec![AboutRequest::Maintenance(MaintenanceAction::ClearCache)]
    );
    let outcome = dialog1
        .execute_maintenance(MaintenanceAction::ClearCache)
        .unwrap();
    assert_eq!(outcome.action, MaintenanceAction::ClearCache);
    assert!(outcome.temp_recreated);
    assert!(!outcome.models_flag_written);
    assert!(app1.join("Temp").is_dir());
    assert_eq!(fs::read_dir(app1.join("Temp")).unwrap().count(), 0);
    assert!(!app1.join("models").exists());
    assert!(dialog1.restart_requested);
    assert!(dialog1.done);
    assert_eq!(dialog1.close_reason, AboutClose::Restart);
    assert_eq!(
        dialog1.maintenance.as_ref().unwrap().action,
        MaintenanceAction::ClearCache
    );

    // ClearCache + models writes the `models` flag (65729).
    let dir2 = tempfile::tempdir().unwrap();
    let app2 = dir2.path().join("app");
    write_file(&app2.join("Temp/old.cache"), b"cache");
    let mut dialog2 = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app2,
        Settings::default(),
    )
    .unwrap();
    about_click(&mut dialog2, "$BTPURGECACHE2");
    assert_eq!(
        dialog2.take_requests(),
        vec![AboutRequest::Maintenance(
            MaintenanceAction::ClearCacheAndModels
        )]
    );
    let outcome = dialog2
        .execute_maintenance(MaintenanceAction::ClearCacheAndModels)
        .unwrap();
    assert!(outcome.models_flag_written);
    assert_eq!(
        fs::read_to_string(app2.join("models")).unwrap(),
        "models\r\n"
    );
    assert!(
        outcome
            .removed_cache_files
            .iter()
            .any(|p| p.ends_with("old.cache"))
    );

    // Re-extract data removes the extracted folders and recreates Temp.
    let dir3 = tempfile::tempdir().unwrap();
    let app3 = dir3.path().join("app");
    for rel in [
        "EditorFiles/_tAll",
        "EditorFiles/_lEffects",
        "EditorFiles/RewardPool",
        "modgraphics",
        "source_xml",
        "Temp",
    ] {
        write_file(&app3.join(rel).join("file.txt"), b"x");
    }
    let mut dialog3 = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app3,
        Settings::default(),
    )
    .unwrap();
    about_click(&mut dialog3, "$BTREEXTRACT");
    assert_eq!(
        dialog3.take_requests(),
        vec![AboutRequest::Maintenance(MaintenanceAction::ReextractData)]
    );
    let outcome = dialog3
        .execute_maintenance(MaintenanceAction::ReextractData)
        .unwrap();
    for rel in [
        "EditorFiles/_tAll",
        "EditorFiles/_lEffects",
        "EditorFiles/RewardPool",
        "modgraphics",
        "source_xml",
    ] {
        assert!(!app3.join(rel).exists(), "{rel} should be removed");
    }
    assert!(app3.join("Temp").is_dir());
    assert_eq!(fs::read_dir(app3.join("Temp")).unwrap().count(), 0);
    assert!(outcome.needs_restart);

    // The backend API matches the dialog outcome on the same fixture.
    let dir4 = tempfile::tempdir().unwrap();
    write_file(&dir4.path().join("Temp/a.cache"), b"a");
    let direct = execute_maintenance(dir4.path(), MaintenanceAction::ClearCache).unwrap();
    assert!(
        direct
            .removed_cache_files
            .iter()
            .any(|p| p.ends_with("a.cache"))
    );
}

// ---------------------------------------------------------------------------
// 3. F43 Start options dialog
// ---------------------------------------------------------------------------

#[test]
fn global_dialog_initial_state_loads_defaults_and_layout() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    write_global_assets(&app_dir);
    let game_dir = make_game_dir(dir.path(), "game");
    let texts = game_texts(dir.path());
    let resources = resources();

    let dialog = GlobalSettingsDialog::open(global_params(
        &resources,
        &app_dir,
        &game_dir,
        &texts,
        Lang::English,
    ))
    .expect("F43 dialog opens");

    assert_eq!(instance_text(&dialog.form, "F43-I0010"), "Start options");
    assert_eq!(dialog.form.text("$BTRESET"), "Reset");
    assert_eq!(dialog.form.text("$FUNDS_EASY"), "75000");
    assert_eq!(dialog.form.text("$FUNDS_MEDIUM"), "50000");
    assert_eq!(dialog.form.text("$FUNDS_HARD"), "25000");
    for var in [
        "$REMOVE_NORTHERN",
        "$REMOVE_SOUTHERN",
        "$ENABLENEWWORLD",
        "$ENABLETRELAWNEY",
        "$ENABLEARCTIC",
        "$ENABLEAFRICA",
    ] {
        assert!(!dialog.form.is_checked(var), "{var} unchecked");
    }
    assert_eq!(dialog.form.text("$LLABEL"), "Trade fleet");
    assert!(dialog.form.is_visible_var("$LTRADINGFLEET"));
    assert!(!dialog.form.is_visible_var("$LWARFLEET"));
    assert!(!dialog.form.is_visible_var("$LONESHIP"));
    // Default rows (64947–64955) with TEXTFORID names; sorted ascending.
    assert_eq!(dialog.form.listview_count("$LTRADINGFLEET"), 3);
    assert_eq!(dialog.form.listview_count("$LWARFLEET"), 3);
    assert_eq!(dialog.form.listview_count("$LONESHIP"), 1);
    assert_eq!(
        dialog.form.listview_cells("$LTRADINGFLEET", 0, 3),
        vec![
            "A Flagship".to_owned(),
            "101121".to_owned(),
            "1010196;50;1010218;10;1010221;10".to_owned()
        ]
    );
    assert_eq!(
        dialog.form.listview_cells("$LTRADINGFLEET", 1, 3),
        vec![
            "B Trade Ship".to_owned(),
            "100438".to_owned(),
            String::new()
        ]
    );
    assert_eq!(
        dialog.form.listview_cells("$LWARFLEET", 1, 2),
        vec!["C War Ship".to_owned(), "100437".to_owned()]
    );
    // UPDATEMAINTENANCE (65028–65043): 250 + 100 + 100.
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "450");
    // Row 0 clicked at startup (65180) → cargo slots loaded (65249–65282):
    // ItemContainer\SlotCount = 3 enables slots 0..2.
    assert_eq!(dialog.selected_row, Some(0));
    assert_eq!(dialog.fleet_mode, 0);
    for slot in 0..GLOBAL_CARGO_SLOTS {
        let enabled = dialog.form.is_enabled_var(&format!("$CARGOSLOTS[{slot}]"));
        assert_eq!(enabled, slot < 3, "slot {slot} enabled state");
        assert_eq!(
            dialog
                .form
                .is_enabled_var(&format!("$CARGOAMOUNTS[{slot}]")),
            slot < 3,
            "amount {slot} enabled state"
        );
    }
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "1010196");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[0]"), "50");
    assert_eq!(dialog.form.text("$CARGOSLOTS[1]"), "1010218");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[1]"), "10");
    assert_eq!(dialog.form.text("$CARGOSLOTS[2]"), "1010221");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[2]"), "10");
    assert_eq!(dialog.form.text("$CARGOSLOTS[3]"), "");
    assert!(dialog.form.is_enabled_var("$BTDELSHIP"));
    assert!(dialog.form.is_enabled_var("$BTCLONESHIP"));
    assert!(!dialog.loaded);
    assert_eq!(dialog.max_slot, 50);
    assert!(dialog.load_warnings.is_empty());
    drop(dialog);

    // German language labels.
    let dialog_de = GlobalSettingsDialog::open(global_params(
        &resources,
        &app_dir,
        &game_dir,
        &texts,
        Lang::German,
    ))
    .unwrap();
    assert_eq!(
        instance_text(&dialog_de.form, "F43-I0010"),
        "Start-Optionen"
    );
    assert_eq!(dialog_de.form.text("$BTSAVE"), "Sichern");
    assert_eq!(dialog_de.form.text("$BTCLOSE"), "Schließen");
    assert_eq!(dialog_de.form.text("$LLABEL"), "Handelsflotte");
    assert_eq!(dialog_de.form.text("$REMOVE_NORTHERN"), "Alte Welt");
    assert_eq!(dialog_de.form.text("$CARGOSLOTS[0]"), "1010196");
}

#[test]
fn global_dialog_fleet_switch_clone_delete_add_and_maintenance() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    write_global_assets(&app_dir);
    let game_dir = make_game_dir(dir.path(), "game");
    let texts = game_texts(dir.path());
    let resources = resources();
    let mut dialog = GlobalSettingsDialog::open(global_params(
        &resources,
        &app_dir,
        &game_dir,
        &texts,
        Lang::English,
    ))
    .unwrap();

    // $BTSWITCHFLEET cycles trade → war → flagship (65297–65318).
    global_click(&mut dialog, "$BTSWITCHFLEET");
    assert_eq!(dialog.fleet_mode, 1);
    assert_eq!(dialog.form.text("$LLABEL"), "War fleet");
    assert!(!dialog.form.is_visible_var("$LTRADINGFLEET"));
    assert!(dialog.form.is_visible_var("$LWARFLEET"));
    assert!(!dialog.form.is_visible_var("$LONESHIP"));
    assert_eq!(dialog.selected_row, Some(0));
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "450");
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "1010196");
    global_click(&mut dialog, "$BTSWITCHFLEET");
    assert_eq!(dialog.fleet_mode, 2);
    assert_eq!(dialog.form.text("$LLABEL"), "Flagship");
    assert!(dialog.form.is_visible_var("$LONESHIP"));
    assert!(!dialog.form.is_visible_var("$LWARFLEET"));
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "250");
    assert_eq!(dialog.form.listview_count("$LONESHIP"), 1);
    global_click(&mut dialog, "$BTSWITCHFLEET");
    assert_eq!(dialog.fleet_mode, 0);
    assert_eq!(dialog.form.text("$LLABEL"), "Trade fleet");
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "450");

    // $BTADDSHIP: request + honest notice; add_ship appends a row.
    global_click(&mut dialog, "$BTADDSHIP");
    assert_eq!(dialog.take_requests(), vec![GlobalRequest::PickShip]);
    assert_eq!(
        global_request_notice(&GlobalRequest::PickShip).as_deref(),
        Some(PICK_SHIP_NOTICE)
    );
    assert!(dialog.add_ship("100437", &texts));
    assert_eq!(dialog.form.listview_count("$LTRADINGFLEET"), 4);
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "550");
    let mut rows: Vec<Vec<String>> = (0..4)
        .map(|row| dialog.form.listview_cells("$LTRADINGFLEET", row, 3))
        .collect();
    rows.sort();
    assert!(rows.contains(&vec![
        "C War Ship".to_owned(),
        "100437".to_owned(),
        String::new()
    ]));
    assert!(!dialog.add_ship("  ", &texts));

    // $BTCLONESHIP duplicates the selected row (65324–65329).
    dialog.form.listview_select("$LTRADINGFLEET", 0);
    global_click(&mut dialog, "$BTCLONESHIP");
    assert_eq!(dialog.form.listview_count("$LTRADINGFLEET"), 5);
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "800");

    // $BTDELSHIP deletes, selects the neighbour and reloads cargo (65336–65345).
    dialog.form.listview_select("$LTRADINGFLEET", 0);
    global_click(&mut dialog, "$BTDELSHIP");
    assert_eq!(dialog.form.listview_count("$LTRADINGFLEET"), 4);
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "550");
    assert_eq!(dialog.selected_row, Some(0));
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "1010196");

    // Delete every row: list empty, cargo slots cleared/disabled, buttons
    // disabled, maintenance 0.
    while dialog.form.listview_count("$LTRADINGFLEET") > 0 {
        dialog.form.listview_select("$LTRADINGFLEET", 0);
        global_click(&mut dialog, "$BTDELSHIP");
    }
    assert_eq!(dialog.form.listview_count("$LTRADINGFLEET"), 0);
    assert_eq!(dialog.selected_row, None);
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "0");
    assert!(!dialog.form.is_enabled_var("$BTDELSHIP"));
    assert!(!dialog.form.is_enabled_var("$BTCLONESHIP"));
    for slot in 0..GLOBAL_CARGO_SLOTS {
        assert!(!dialog.form.is_enabled_var(&format!("$CARGOSLOTS[{slot}]")));
        assert_eq!(dialog.form.text(&format!("$CARGOSLOTS[{slot}]")), "");
        assert_eq!(dialog.form.text(&format!("$CARGOAMOUNTS[{slot}]")), "");
    }
    // Switching to a fleet that still has rows restores selection/cargo.
    global_click(&mut dialog, "$BTSWITCHFLEET");
    assert_eq!(dialog.fleet_mode, 1);
    assert_eq!(dialog.selected_row, Some(0));
    assert!(dialog.form.is_enabled_var("$BTDELSHIP"));
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "1010196");
}

#[test]
fn global_dialog_cargo_editing_updates_selected_row() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    write_global_assets(&app_dir);
    let game_dir = make_game_dir(dir.path(), "game");
    let texts = game_texts(dir.path());
    let resources = resources();
    let mut dialog = GlobalSettingsDialog::open(global_params(
        &resources,
        &app_dir,
        &game_dir,
        &texts,
        Lang::English,
    ))
    .unwrap();

    // Picker requests are only emitted for enabled slots.
    global_click(&mut dialog, "$CARGOSLOTS[1]");
    global_click(&mut dialog, "$CARGOAMOUNTS[1]");
    global_click(&mut dialog, "$CARGOSLOTS[5]");
    assert_eq!(
        dialog.take_requests(),
        vec![
            GlobalRequest::PickCargo { slot: 1 },
            GlobalRequest::EditCargoAmount { slot: 1 }
        ]
    );
    assert_eq!(
        global_request_notice(&GlobalRequest::PickCargo { slot: 1 }).as_deref(),
        Some(PICK_CARGO_NOTICE)
    );
    assert_eq!(
        global_request_notice(&GlobalRequest::EditCargoAmount { slot: 2 }).as_deref(),
        Some(EDIT_CARGO_AMOUNT_NOTICE)
    );

    // Item pick: 1010200 has Values/Item/MaxStackSize = 20.
    assert!(dialog.apply_cargo_pick(1, "1010200", false));
    assert_eq!(dialog.form.text("$CARGOSLOTS[1]"), "1010200");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[1]"), "20");
    assert_eq!(
        dialog.form.listview_cell("$LTRADINGFLEET", 0, 2),
        "1010196;50;1010200;20;1010221;10"
    );
    // Reject invalid GUIDs and slots.
    assert!(!dialog.apply_cargo_pick(1, "", false));
    assert!(!dialog.apply_cargo_pick(1, "abc", false));
    assert!(!dialog.apply_cargo_pick(GLOBAL_CARGO_SLOTS, "1010200", false));

    // Amount prompt: clamps to item MaxStackSize / MAXSLOT.
    assert!(dialog.set_cargo_amount(1, "999"));
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[1]"), "20");
    assert!(dialog.set_cargo_amount(1, "7"));
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[1]"), "7");
    assert_eq!(
        dialog.form.listview_cell("$LTRADINGFLEET", 0, 2),
        "1010196;50;1010200;7;1010221;10"
    );
    assert!(!dialog.set_cargo_amount(1, "abc"));
    assert!(!dialog.set_cargo_amount(1, "-3"));
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[1]"), "7");
    // 1010196 has no item asset → product → clamped to MAXSLOT (50).
    assert!(dialog.set_cargo_amount(0, "999"));
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[0]"), "50");
    assert!(dialog.set_cargo_amount(0, "0"));
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[0]"), "0");
    assert_eq!(
        dialog.form.listview_cell("$LTRADINGFLEET", 0, 2),
        "1010200;7;1010221;10"
    );
    assert!(dialog.apply_cargo_pick(0, "1010196", false));
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[0]"), "50");
    assert_eq!(
        dialog.form.listview_cell("$LTRADINGFLEET", 0, 2),
        "1010196;50;1010200;7;1010221;10"
    );

    // NM_CLICK reloads the cargo slots from the selected row (65249–65282).
    list_notify(&mut dialog, "$LTRADINGFLEET", -2);
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "1010196");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[0]"), "50");
    assert_eq!(dialog.form.text("$CARGOSLOTS[1]"), "1010200");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[1]"), "7");
    assert_eq!(dialog.form.text("$CARGOSLOTS[2]"), "1010221");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[2]"), "10");
    assert_eq!(dialog.form.text("$CARGOSLOTS[3]"), "");
    assert!(!dialog.form.is_enabled_var("$CARGOSLOTS[3]"));

    // Right-click (ContextMenu) on a cargo slot clears it and the row cell.
    let slot0 = dialog.form.hwnd_by_var("$CARGOSLOTS[0]").unwrap();
    let window = dialog.form.hwnd as isize;
    dialog.handle_event(UiEvent::ContextMenu {
        window,
        target: slot0 as isize,
    });
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[0]"), "");
    assert_eq!(
        dialog.form.listview_cell("$LTRADINGFLEET", 0, 2),
        "1010200;7;1010221;10"
    );
    assert!(dialog.clear_cargo_slot(2));
    assert_eq!(
        dialog.form.listview_cell("$LTRADINGFLEET", 0, 2),
        "1010200;7"
    );
    assert!(!dialog.clear_cargo_slot(GLOBAL_CARGO_SLOTS));
    // UPDATEGLOBALLV helper matches the edited controls.
    let editor = dialog.read_cargo_editor();
    assert_eq!(update_global_lv(&editor), "1010200;7");

    // Shift-pick fills slots NUM..7 (65216–65222) and updates the row.
    assert!(dialog.apply_cargo_pick(3, "1010200", true));
    for slot in 3..GLOBAL_CARGO_SLOTS {
        assert_eq!(dialog.form.text(&format!("$CARGOSLOTS[{slot}]")), "1010200");
        assert_eq!(dialog.form.text(&format!("$CARGOAMOUNTS[{slot}]")), "20");
    }
    assert_eq!(
        dialog.form.listview_cell("$LTRADINGFLEET", 0, 2),
        "1010200;7;1010200;20;1010200;20;1010200;20;1010200;20;1010200;20"
    );
}

#[test]
fn global_dialog_save_round_trip_and_reset_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    write_global_assets(&app_dir);
    let game_dir = make_game_dir(dir.path(), "game");
    let texts = game_texts(dir.path());
    let resources = resources();
    let mut dialog = GlobalSettingsDialog::open(global_params(
        &resources,
        &app_dir,
        &game_dir,
        &texts,
        Lang::English,
    ))
    .unwrap();

    // Edit funds, region toggles and cargo.
    dialog.form.set_text("$FUNDS_EASY", "99999");
    dialog.form.set_text("$FUNDS_MEDIUM", "12345");
    dialog.form.set_text("$FUNDS_HARD", "1");
    for var in ["$ENABLEAFRICA", "$REMOVE_NORTHERN", "$ENABLEARCTIC"] {
        dialog.form.set_checked(var, true);
        global_click(&mut dialog, var);
    }
    assert!(dialog.apply_cargo_pick(1, "1010200", false));
    assert_eq!(
        dialog.form.listview_cell("$LTRADINGFLEET", 0, 2),
        "1010196;50;1010200;20;1010221;10"
    );

    // $BTSAVE (65346–65465) writes modtool.tag + assets.xml.
    global_click(&mut dialog, "$BTSAVE");
    assert_eq!(dialog.last_status.as_deref(), Some("Success."));
    let saved = dialog.save_outcome.clone().expect("save outcome");
    assert_eq!(saved.dir, game_dir.join("mods").join("_0GlobalStart"));
    assert_eq!(
        fs::read_to_string(&saved.tag_path).unwrap(),
        GLOBAL_START_TAG
    );
    assert_eq!(
        saved.assets_path,
        game_dir
            .join("mods")
            .join("_0GlobalStart")
            .join("data/config/export/main/asset/assets.xml")
    );
    let xml = fs::read_to_string(&saved.assets_path).unwrap();
    assert!(xml.contains("<?xml version=\"1.0\"?>"));
    assert!(xml.contains("<amount>99999</amount>"));
    assert!(xml.contains("<amount>12345</amount>"));
    assert!(xml.contains("<amount>1</amount>"));
    assert!(xml.contains("GUID=\"112132\""), "Africa toggle");
    assert!(xml.contains("GUID=\"141652,"), "Old World rivers");
    assert!(xml.contains("GUID=\"180045\""), "Arctic toggle");
    assert!(xml.contains("<Ship>101121</Ship>"));
    assert!(xml.contains("<Product>1010200</Product>"));
    assert_eq!(dialog.saved_xml.as_deref(), Some(xml.as_str()));
    assert!(dialog.take_notices().is_empty());

    // Backend re-read: funds, toggles and fleets round-trip.
    let loaded = load_global_start(&game_dir, true);
    assert!(loaded.loaded);
    assert_eq!(loaded.state.funds.easy, 99999);
    assert_eq!(loaded.state.funds.medium, 12345);
    assert_eq!(loaded.state.funds.hard, 1);
    assert!(loaded.state.enable_africa);
    assert!(loaded.state.remove_northern);
    assert!(loaded.state.enable_arctic);
    assert!(!loaded.state.enable_new_world);
    assert!(!loaded.state.enable_trelawney);
    assert!(!loaded.state.remove_southern);
    assert_eq!(loaded.state.trade_fleet.rows.len(), 3);
    for kind in [
        modtool_features::settings::FleetKind::TradeFleet,
        modtool_features::settings::FleetKind::WarFleet,
        modtool_features::settings::FleetKind::OneShip,
    ] {
        assert_eq!(
            loaded.state.fleet(kind).rows.len(),
            dialog.form.listview_count(global_list_var(kind))
        );
    }
    let flagship = loaded
        .state
        .trade_fleet
        .rows
        .iter()
        .find(|row| row.ship_guid == "101121")
        .expect("flagship row persisted");
    assert_eq!(
        flagship.cargo,
        vec![
            CargoEntry::new("1010196", 50),
            CargoEntry::new("1010200", 20),
            CargoEntry::new("1010221", 10),
        ]
    );
    assert!(
        loaded
            .state
            .trade_fleet
            .rows
            .iter()
            .filter(|row| row.ship_guid == "100438")
            .count()
            == 2
    );

    // $BTRESET asks for confirmation (65319–65323); No keeps the edits.
    global_click(&mut dialog, "$BTRESET");
    assert_eq!(dialog.take_requests(), vec![GlobalRequest::ConfirmReset]);
    dialog.confirm_reset(false, &texts);
    assert_eq!(dialog.form.text("$FUNDS_EASY"), "99999");
    assert!(dialog.form.is_checked("$ENABLEAFRICA"));
    // Yes restores defaults and clears the cargo editor (fixed defect).
    global_click(&mut dialog, "$BTRESET");
    assert_eq!(dialog.take_requests(), vec![GlobalRequest::ConfirmReset]);
    dialog.confirm_reset(true, &texts);
    assert_eq!(dialog.form.text("$FUNDS_EASY"), "75000");
    assert_eq!(dialog.form.text("$FUNDS_MEDIUM"), "50000");
    assert_eq!(dialog.form.text("$FUNDS_HARD"), "25000");
    for var in [
        "$REMOVE_NORTHERN",
        "$REMOVE_SOUTHERN",
        "$ENABLENEWWORLD",
        "$ENABLETRELAWNEY",
        "$ENABLEARCTIC",
        "$ENABLEAFRICA",
    ] {
        assert!(!dialog.form.is_checked(var), "{var} reset");
    }
    assert_eq!(dialog.form.listview_count("$LTRADINGFLEET"), 3);
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "450");
    assert_eq!(dialog.selected_row, None);
    assert!(!dialog.form.is_enabled_var("$BTDELSHIP"));
    assert!(!dialog.form.is_enabled_var("$BTCLONESHIP"));
    for slot in 0..GLOBAL_CARGO_SLOTS {
        assert!(!dialog.form.is_enabled_var(&format!("$CARGOSLOTS[{slot}]")));
        assert_eq!(dialog.form.text(&format!("$CARGOSLOTS[{slot}]")), "");
        assert_eq!(dialog.form.text(&format!("$CARGOAMOUNTS[{slot}]")), "");
    }
    // Close via $BTCLOSE (65466–65468).
    assert!(global_click(&mut dialog, "$BTCLOSE"));
    assert!(dialog.done);
    assert_eq!(dialog.close_reason, GlobalClose::CloseButton);
    drop(dialog);

    // modtool_first = false: folder is `0GlobalStart` (no underscore).
    let game2 = make_game_dir(dir.path(), "game2");
    let mut dialog2 = GlobalSettingsDialog::open(GlobalDialogParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        app_dir: app_dir.clone(),
        game_dir: game2.clone(),
        modtool_first: false,
        texts: &texts,
    })
    .unwrap();
    global_click(&mut dialog2, "$BTSAVE");
    let saved2 = dialog2.save_outcome.clone().unwrap();
    assert_eq!(saved2.dir, game2.join("mods").join("0GlobalStart"));
    assert!(saved2.tag_path.is_file());
    assert!(!game2.join("mods").join("_0GlobalStart").exists());
    drop(dialog2);

    // Invalid funds: sanitised to 0 with an honest notice.
    let game3 = make_game_dir(dir.path(), "game3");
    let mut dialog3 = GlobalSettingsDialog::open(GlobalDialogParams {
        parent: std::ptr::null_mut(),
        lang: Lang::English,
        resources: &resources,
        app_dir: app_dir.clone(),
        game_dir: game3.clone(),
        modtool_first: true,
        texts: &texts,
    })
    .unwrap();
    dialog3.form.set_text("$FUNDS_EASY", "abc");
    global_click(&mut dialog3, "$BTSAVE");
    let notices = dialog3.take_notices();
    assert_eq!(notices.len(), 1);
    assert!(
        notices[0].contains("Invalid starting-funds value"),
        "{}",
        notices[0]
    );
    assert_eq!(dialog3.current_state().funds.easy, 0);
    let xml3 = fs::read_to_string(&dialog3.save_outcome.as_ref().unwrap().assets_path).unwrap();
    assert!(xml3.contains("<amount>0</amount>"));
    // Esc closes without saving.
    assert!(dialog3.handle_event(key_event(dialog3.form.hwnd, 0x1B)));
    assert_eq!(dialog3.close_reason, GlobalClose::WindowClosed);
}

fn global_list_var(kind: modtool_features::settings::FleetKind) -> &'static str {
    match kind {
        modtool_features::settings::FleetKind::TradeFleet => "$LTRADINGFLEET",
        modtool_features::settings::FleetKind::WarFleet => "$LWARFLEET",
        modtool_features::settings::FleetKind::OneShip => "$LONESHIP",
    }
}

#[test]
fn global_dialog_loads_saved_mod_and_max_slot() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    write_global_assets(&app_dir);
    let game_dir = make_game_dir(dir.path(), "game");
    let texts = game_texts(dir.path());
    let resources = resources();

    // Saved 0GlobalStart mod: custom funds/toggles, one trade ship with cargo
    // 30, cleared war fleet, default flagship.
    let mut state = GlobalSwitchState::default();
    state.funds.easy = 11111;
    state.funds.medium = 22222;
    state.funds.hard = 33333;
    state.enable_new_world = true;
    state.enable_trelawney = true;
    state.trade_fleet.rows = vec![FleetRow::with_cargo(
        "100438",
        vec![CargoEntry::new("1010196", 30)],
    )];
    state.war_fleet.rows = Vec::new();
    state.write_mod(&game_dir, true).unwrap();
    // 0Global MaxGoodTransferAmount = 25 → MAXSLOT 25 (65053–65056).
    write_file(
        &game_dir
            .join("mods")
            .join("_0Global")
            .join("data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"2002450\" \
         Path=\"/Values/Global/Normal/MaxGoodTransferAmount\">\
         <MaxGoodTransferAmount>25</MaxGoodTransferAmount></ModOp></ModOps>",
    );

    let mut dialog = GlobalSettingsDialog::open(global_params(
        &resources,
        &app_dir,
        &game_dir,
        &texts,
        Lang::English,
    ))
    .unwrap();
    assert!(dialog.loaded);
    assert_eq!(dialog.max_slot, 25);
    assert_eq!(dialog.form.text("$FUNDS_EASY"), "11111");
    assert_eq!(dialog.form.text("$FUNDS_MEDIUM"), "22222");
    assert_eq!(dialog.form.text("$FUNDS_HARD"), "33333");
    assert!(dialog.form.is_checked("$ENABLENEWWORLD"));
    assert!(dialog.form.is_checked("$ENABLETRELAWNEY"));
    assert!(!dialog.form.is_checked("$ENABLEAFRICA"));
    assert!(!dialog.form.is_checked("$REMOVE_NORTHERN"));
    // UPDATEGLOBAL splits amounts above MAXSLOT into MAXSLOT chunks
    // (65013–65017): 30 → 25 + 5.
    assert_eq!(dialog.form.listview_count("$LTRADINGFLEET"), 1);
    assert_eq!(
        dialog.form.listview_cells("$LTRADINGFLEET", 0, 3),
        vec![
            "B Trade Ship".to_owned(),
            "100438".to_owned(),
            "1010196;25;1010196;5".to_owned()
        ]
    );
    // A cleared fleet (empty <Ships/>) stays cleared (backend fix 17).
    assert_eq!(dialog.form.listview_count("$LWARFLEET"), 0);
    // Flagship cargo 50 → 25 + 25, 10, 10.
    assert_eq!(dialog.form.listview_count("$LONESHIP"), 1);
    assert_eq!(
        dialog.form.listview_cell("$LONESHIP", 0, 2),
        "1010196;25;1010196;25;1010218;10;1010221;10"
    );
    // Trade row 0 selected; 100438 SlotCount 2 → slots 0,1 enabled with the
    // split cargo.
    assert_eq!(dialog.selected_row, Some(0));
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "100");
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "1010196");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[0]"), "25");
    assert_eq!(dialog.form.text("$CARGOSLOTS[1]"), "1010196");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[1]"), "5");
    assert!(dialog.form.is_enabled_var("$CARGOSLOTS[1]"));
    assert!(!dialog.form.is_enabled_var("$CARGOSLOTS[2]"));

    // Switching to the empty war fleet clears/disables the cargo editor.
    global_click(&mut dialog, "$BTSWITCHFLEET");
    assert_eq!(dialog.fleet_mode, 1);
    assert_eq!(dialog.form.listview_count("$LWARFLEET"), 0);
    assert_eq!(dialog.selected_row, None);
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "0");
    assert!(!dialog.form.is_enabled_var("$BTDELSHIP"));
    assert!(!dialog.form.is_enabled_var("$BTCLONESHIP"));
    assert!(!dialog.form.is_enabled_var("$CARGOSLOTS[0]"));
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "");
    // Flagship list.
    global_click(&mut dialog, "$BTSWITCHFLEET");
    assert_eq!(dialog.fleet_mode, 2);
    assert_eq!(dialog.selected_row, Some(0));
    assert_eq!(dialog.form.text("$GLOBALSHIPMAINTENANCE"), "250");
    assert_eq!(dialog.form.text("$CARGOSLOTS[0]"), "1010196");
    assert_eq!(dialog.form.text("$CARGOAMOUNTS[0]"), "25");
    assert!(dialog.form.is_enabled_var("$CARGOSLOTS[2]"));
}

// ---------------------------------------------------------------------------
// 4. F16 INILOAD first-run dialog
// ---------------------------------------------------------------------------

#[test]
fn ini_load_dialog_first_run_binds_setup_and_validates() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    fs::create_dir_all(&app_dir).unwrap();
    let game_dir = make_game_dir(dir.path(), "Anno 1800");
    let resources = resources();

    // Game path detection: registry value normalises '/' → '\'; env wins.
    let game_text = game_dir.to_string_lossy().into_owned();
    let registry_text = game_text.replace('\\', "/");
    let lookup = move |key: &str, value: &str| -> Option<String> {
        if key == ANNO_REGISTRY_KEY && value == ANNO_REGISTRY_VALUE {
            Some(registry_text.clone())
        } else {
            None
        }
    };
    let from_registry = FirstRunSetup::fresh(&lookup, &|_| None);
    assert_eq!(from_registry.game_path, game_dir);
    let registry_answer = Win32Registry.read_string(
        "HKEY_LOCAL_MACHINE\\Software\\WOW6432Node\\Ubisoft\\Anno 1800",
        "InstallDir",
    );
    let _ = registry_answer; // real machine registry is optional
    let env_setup = fresh_setup_for(&game_dir);
    assert_eq!(env_setup.game_path, game_dir);

    let setup = fresh_setup_for(&game_dir);
    let mut dialog = IniLoadDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app_dir,
        Settings::default(),
        setup,
    )
    .expect("F16 dialog opens");

    // Creation state (55263–55315).
    assert_eq!(instance_text(&dialog.form, "F16-I0010"), "Sprache wählen");
    assert_eq!(dialog.form.text("$LBTOP"), "Sprache wählen");
    assert_eq!(dialog.form.text("$LBPATH"), "Anno 1800 Spiele-Ordner");
    assert_eq!(dialog.form.text("$LBUSER"), "Benutzer");
    assert_eq!(dialog.form.text("$BTEXIT"), "Ende");
    assert_eq!(dialog.form.text("$LBMODELTITLE1"), "3D-Modelle");
    assert_eq!(dialog.form.text("$LBMODELTITLE2"), "Qualität der Texturen");
    assert_eq!(
        dialog.form.text("$RB0"),
        "Am besten, ~20.2 GB, ~5:00 Minuten"
    );
    assert_eq!(
        dialog.form.text("$RB5"),
        "Keine Texturen, ~1.8 GB, ~2:30 Minuten"
    );
    assert_eq!(dialog.form.text("$IPATH_LANG"), game_text);
    assert_eq!(dialog.form.text("$IUSER"), "Pogobuckel");
    assert_eq!(dialog.form.text("$IBASE_LANG"), "1400000000");
    assert!(dialog.form.is_checked("$RB2"));
    assert!(!dialog.form.is_checked("$RB0"));
    assert!(dialog.form.is_enabled_var("$BTSTART_LANG"));
    assert!(dialog.form.is_enabled_var("$BTGER"));
    assert!(dialog.form.is_enabled_var("$BTENG"));
    // Restored fonts (deviation 1): Bookman Old Style; headings larger than
    // the 10 pt radios.
    let (title_face, title_height) =
        inspect::font_face(dialog.form.hwnd_by_var("$LBTOP").unwrap()).expect("LBTOP font");
    assert_eq!(title_face, "Bookman Old Style");
    let (input_face, input_height) =
        inspect::font_face(dialog.form.hwnd_by_var("$IUSER").unwrap()).expect("IUSER font");
    assert_eq!(input_face, "Bookman Old Style");
    let (_, radio_height) =
        inspect::font_face(dialog.form.hwnd_by_var("$RB0").unwrap()).expect("RB0 font");
    let (_, model_title_height) =
        inspect::font_face(dialog.form.hwnd_by_var("$LBMODELTITLE1").unwrap())
            .expect("LBMODELTITLE1 font");
    assert!(title_height < 0 && radio_height < 0);
    assert!(title_height.abs() > input_height.abs());
    assert!(input_height.abs() > radio_height.abs());
    assert_eq!(title_height, model_title_height);

    // $BTENG / $BTGER language switch (55352–55386).
    ini_click(&mut dialog, "$BTENG");
    assert_eq!(dialog.setup.language, Language::English);
    assert_eq!(dialog.setup.game_language.as_str(), "english");
    assert_eq!(dialog.form.text("$LBTOP"), "Language Selector");
    assert_eq!(dialog.form.text("$LBUSER"), "User name");
    assert_eq!(dialog.form.text("$LBPATH"), "Anno 1800 game folder");
    assert_eq!(dialog.form.text("$BTEXIT"), "Exit");
    assert_eq!(dialog.form.text("$LBMODELTITLE1"), "3D-Models");
    assert_eq!(dialog.form.text("$LBMODELTITLE2"), "Texture quality");
    assert_eq!(dialog.form.text("$RB0"), "Best, ~20.2 GB, ~5:00 minutes");
    assert_eq!(
        dialog.form.text("$RB1"),
        "Very good, ~7.5 GB, ~4:00 minutes"
    );
    assert_eq!(dialog.form.text("$RB2"), "Good, ~4.2 GB, ~3:30 minutes");
    assert_eq!(dialog.form.text("$RB3"), "Average, ~3.2 GB, ~3:00 minutes");
    assert_eq!(dialog.form.text("$RB4"), "Bad, ~3.0 GB, ~2:45 minutes");
    assert_eq!(
        dialog.form.text("$RB5"),
        "No textures, ~1.8 GB, ~2:30 minutes"
    );
    ini_click(&mut dialog, "$BTGER");
    assert_eq!(dialog.setup.language, Language::German);
    assert_eq!(dialog.form.text("$LBTOP"), "Sprache wählen");
    assert_eq!(dialog.form.text("$BTEXIT"), "Ende");

    // Texture-quality radios (55292–55309): selecting unchecks the others.
    dialog.form.set_checked("$RB0", true);
    ini_click(&mut dialog, "$RB0");
    assert_eq!(dialog.setup.texture_quality, TextureQuality::Best);
    assert!(dialog.form.is_checked("$RB0"));
    assert!(!dialog.form.is_checked("$RB2"));
    ini_click(&mut dialog, "$RB5");
    assert_eq!(dialog.setup.texture_quality, TextureQuality::NoTextures);
    assert!(dialog.form.is_checked("$RB5"));
    ini_click(&mut dialog, "$RB2");
    assert_eq!(dialog.setup.texture_quality, TextureQuality::Good);
    assert!(dialog.form.is_checked("$RB2"));
    assert!(!dialog.form.is_checked("$RB5"));

    // EN_CHANGE validation (LANGWATCHDOG, 45364–45368): invalid GUID disables
    // Start, >10 characters is truncated.
    dialog.form.set_text("$IBASE_LANG", "123");
    ini_command(&mut dialog, "$IBASE_LANG", EN_CHANGE);
    assert!(!dialog.form.is_enabled_var("$BTSTART_LANG"));
    dialog.form.set_text("$IBASE_LANG", "1400000000123");
    ini_command(&mut dialog, "$IBASE_LANG", EN_CHANGE);
    assert_eq!(dialog.form.text("$IBASE_LANG"), "1400000000");
    assert!(dialog.form.is_enabled_var("$BTSTART_LANG"));
    dialog.form.set_text("$IBASE_LANG", "1399999999");
    ini_command(&mut dialog, "$IBASE_LANG", EN_CHANGE);
    assert!(!dialog.form.is_enabled_var("$BTSTART_LANG"));
    dialog.form.set_text("$IBASE_LANG", "1400000000");
    ini_command(&mut dialog, "$IBASE_LANG", EN_CHANGE);
    assert!(dialog.form.is_enabled_var("$BTSTART_LANG"));

    // Path validation + $BTPATH / SELECTANNOPATH (55322–55332, 64903–64914).
    dialog.form.set_text("$IPATH_LANG", r"C:\does\not\exist");
    ini_command(&mut dialog, "$IPATH_LANG", EN_CHANGE);
    assert!(!dialog.form.is_enabled_var("$BTSTART_LANG"));
    ini_click(&mut dialog, "$BTPATH");
    assert_eq!(dialog.take_requests(), vec![IniLoadRequest::BrowseAnnoPath]);
    let invalid_dir = dir.path().join("not_a_game");
    fs::create_dir_all(&invalid_dir).unwrap();
    dialog.apply_anno_path_choice(Some(&invalid_dir));
    assert_eq!(dialog.form.text("$IPATH_LANG"), "");
    assert!(!dialog.form.is_enabled_var("$BTSTART_LANG"));
    dialog.apply_anno_path_choice(None); // cancelled → unchanged
    assert_eq!(dialog.form.text("$IPATH_LANG"), "");
    dialog.apply_anno_path_choice(Some(&game_dir));
    assert_eq!(dialog.form.text("$IPATH_LANG"), game_text);
    assert_eq!(dialog.setup.game_path, game_dir);
    assert!(dialog.form.is_enabled_var("$BTSTART_LANG"));

    // Change user name; Start saves AssetEditor.ini (55333–55351, INISAVE).
    dialog.form.set_text("$IUSER", "Tester");
    ini_command(&mut dialog, "$IUSER", EN_CHANGE);
    assert!(ini_click(&mut dialog, "$BTSTART_LANG"));
    assert!(dialog.done);
    let outcome = dialog.outcome.take().expect("Started outcome");
    match outcome {
        IniLoadOutcome::Started {
            settings,
            save,
            texture_quality,
            needs_extraction,
            welcome_due,
        } => {
            assert_eq!(settings.user_name, "Tester");
            assert_eq!(settings.language, Language::German);
            assert_eq!(settings.game_language.as_str(), "german");
            assert_eq!(settings.game_path, game_dir);
            assert_eq!(settings.base_guid, 1_400_000_000);
            assert_eq!(texture_quality, TextureQuality::Good);
            assert!(needs_extraction, "source_xml/assets.xml is missing");
            assert!(welcome_due, "no_welcome marker missing");
            assert_eq!(save.path, app_dir.join("AssetEditor.ini"));
            assert!(!save.upgraded_encoding);
            let reloaded = Settings::load(&app_dir).unwrap();
            assert!(reloaded.report.existed);
            assert_eq!(reloaded.settings.user_name, "Tester");
            assert_eq!(reloaded.settings.language, Language::German);
            assert_eq!(reloaded.settings.game_language.as_str(), "german");
            assert_eq!(reloaded.settings.game_path, game_dir);
            assert_eq!(reloaded.settings.base_guid, 1_400_000_000);
            let users = reloaded.settings.effective_users();
            assert_eq!(users.len(), 1, "fresh setup replaces the synthetic user");
            assert_eq!(users[0].name, "Tester");
            assert_eq!(users[0].base_guid, 1_400_000_000);
        }
        other => panic!("unexpected outcome {other:?}"),
    }
    assert!(app_dir.join("AssetEditor.ini").is_file());
    drop(dialog);

    // _STARTUP first-run marker: no_welcome with version + both hints
    // (54998–55007, 43059–43064).
    assert!(first_run_due(&app_dir));
    let welcome = welcome_if_due(&app_dir, Language::German)
        .unwrap()
        .expect("welcome due");
    assert_eq!(welcome.version, APP_VERSION);
    assert_eq!(welcome.marker_path, app_dir.join("no_welcome"));
    assert_eq!(welcome.target.tag, "welcome");
    let marker = read_welcome_marker(&app_dir).expect("marker written");
    assert_eq!(marker.version, APP_VERSION);
    assert_eq!(
        marker.hints,
        vec![WELCOME_HINT_GERMAN, WELCOME_HINT_ENGLISH]
    );
    assert!(!first_run_due(&app_dir));
    assert!(
        welcome_if_due(&app_dir, Language::German)
            .unwrap()
            .is_none()
    );

    // INILOAD prologue: working dirs created, existing config skips the
    // dialog unless Ctrl is held, window origin centred from -1/-1.
    let startup = startup_config(&app_dir, false, (1920, 1080)).unwrap();
    assert!(startup.load_report.existed);
    assert!(!startup.needs_setup);
    assert_eq!(startup.window_origin, (160, 194));
    assert_eq!(startup.settings.user_name, "Tester");
    assert!(app_dir.join("new_mods").is_dir());
    assert!(app_dir.join("new_mods_packages").is_dir());
    let forced = startup_config(&app_dir, true, (1920, 1080)).unwrap();
    assert!(forced.needs_setup);
    assert_eq!(forced.settings.window_origin(1920, 1080), (160, 194));
}

#[test]
fn ini_load_exit_esc_start_blocked_and_blocking_wrapper() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let game_dir = make_game_dir(dir.path(), "Anno 1800");
    let setup = fresh_setup_for(&game_dir);

    // Invalid base GUID: Start stays disabled, synthetic click is ignored.
    let app1 = dir.path().join("app1");
    fs::create_dir_all(&app1).unwrap();
    let mut dialog = IniLoadDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app1,
        Settings::default(),
        setup.clone(),
    )
    .unwrap();
    dialog.form.set_text("$IBASE_LANG", "bad");
    ini_command(&mut dialog, "$IBASE_LANG", EN_CHANGE);
    assert!(!ini_click(&mut dialog, "$BTSTART_LANG"));
    assert!(!dialog.done);
    assert!(!app1.join("AssetEditor.ini").exists());
    // $BTEXIT (55320–55321): closes with Exit, nothing saved.
    assert!(ini_click(&mut dialog, "$BTEXIT"));
    assert!(dialog.done);
    assert!(matches!(dialog.outcome, Some(IniLoadOutcome::Exit)));
    assert!(!app1.join("AssetEditor.ini").exists());
    drop(dialog);

    // Esc closes with Closed.
    let mut cancelled = IniLoadDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app1,
        Settings::default(),
        setup.clone(),
    )
    .unwrap();
    assert!(cancelled.handle_event(key_event(cancelled.form.hwnd, 0x1B)));
    assert!(cancelled.form.is_alive());
    assert!(matches!(cancelled.outcome, Some(IniLoadOutcome::Closed)));
    assert!(!app1.join("AssetEditor.ini").exists());
    drop(cancelled);

    // Enter activates the default Start button when enabled.
    let mut started = IniLoadDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app1,
        Settings::default(),
        setup.clone(),
    )
    .unwrap();
    assert!(started.handle_event(key_event(started.form.hwnd, 0x0D)));
    assert!(started.done);
    match started.outcome.as_ref() {
        Some(IniLoadOutcome::Started {
            settings,
            needs_extraction,
            welcome_due,
            ..
        }) => {
            assert_eq!(settings.game_path, game_dir);
            assert!(*needs_extraction);
            assert!(*welcome_due);
        }
        other => panic!("unexpected outcome {other:?}"),
    }
    assert!(app1.join("AssetEditor.ini").is_file());
    drop(started);

    // Blocking wrapper: existing config + no Ctrl → Skipped (no dialog).
    let skipped = open_ini_load(IniLoadOptions::new(
        std::ptr::null_mut(),
        Lang::English,
        &resources,
        &app1,
    ))
    .expect("skipped open_ini_load");
    assert!(matches!(skipped.outcome, IniLoadOutcome::Skipped { .. }));
    assert_eq!(
        skipped.outcome.settings().map(|s| s.game_path.clone()),
        Some(game_dir.clone())
    );
    assert!(skipped.outcome.welcome_due());
    assert!(skipped.notices.is_empty());

    // Existing config + Ctrl → dialog shown; auto_close_ms closes it.
    let forced = open_ini_load(IniLoadOptions {
        ctrl_held: true,
        setup: Some(setup.clone()),
        auto_close_ms: Some(70),
        ..IniLoadOptions::new(std::ptr::null_mut(), Lang::English, &resources, &app1)
    })
    .expect("forced open_ini_load");
    assert!(matches!(forced.outcome, IniLoadOutcome::Closed));
    assert!(forced.notices.is_empty());

    // Fresh app dir → dialog shown, auto_closed before Start: no config.
    let app2 = dir.path().join("app2");
    fs::create_dir_all(&app2).unwrap();
    let fresh = open_ini_load(IniLoadOptions {
        setup: Some(setup),
        auto_close_ms: Some(70),
        ..IniLoadOptions::new(std::ptr::null_mut(), Lang::English, &resources, &app2)
    })
    .expect("fresh open_ini_load");
    assert!(matches!(fresh.outcome, IniLoadOutcome::Closed));
    assert!(!app2.join("AssetEditor.ini").exists());
}

// ---------------------------------------------------------------------------
// 5. Blocking modal wrappers + startup helpers + honest notices
// ---------------------------------------------------------------------------

#[test]
fn blocking_wrappers_pump_messages_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();

    // --- open_about: closes via auto_close, saves AssetEditor.ini. --------
    let app_about = dir.path().join("about");
    fs::create_dir_all(&app_about).unwrap();
    let mut settings = Settings::default();
    settings.auto_install = false;
    settings.backup_mods = true;
    settings.user_name = "Blocking".to_owned();
    settings.base_guid = 1_400_123_000;
    settings.normalize_users();
    let outcome = open_about(AboutOptions {
        settings: Some(settings.clone()),
        auto_close_ms: Some(70),
        ..AboutOptions::new(std::ptr::null_mut(), Lang::English, &resources, &app_about)
    })
    .expect("open_about returns");
    assert_eq!(outcome.close_reason, AboutClose::WindowClosed);
    assert!(!outcome.restart_requested);
    assert!(outcome.notices.is_empty());
    let saved = outcome.saved.as_ref().expect("AssetEditor.ini written");
    assert_eq!(saved.path, app_about.join("AssetEditor.ini"));
    let reloaded = Settings::load(&app_about).unwrap().settings;
    assert_eq!(reloaded.user_name, "Blocking");
    assert_eq!(reloaded.base_guid, 1_400_123_000);
    assert!(!reloaded.auto_install);
    assert!(reloaded.backup_mods);
    // Saving ASCII content keeps Windows-1252 on write; re-reading detects
    // UTF-8 (backend encoding detection rule); every configuration field
    // matches.
    assert_eq!(reloaded.user_name, outcome.settings.user_name);
    assert_eq!(reloaded.base_guid, outcome.settings.base_guid);
    assert_eq!(reloaded.users, outcome.settings.users);
    assert_eq!(reloaded.auto_install, outcome.settings.auto_install);
    assert_eq!(reloaded.backup_mods, outcome.settings.backup_mods);
    assert_eq!(
        reloaded.encoding,
        modtool_features::settings::TextEncoding::Utf8
    );
    assert!(!outcome.main_factory_check_enabled());

    // --- open_global_settings: auto_close returns the rebuilt state. ------
    let app_global = dir.path().join("global_app");
    write_global_assets(&app_global);
    let game_dir = make_game_dir(dir.path(), "global_game");
    let texts = game_texts(dir.path());
    let outcome = open_global_settings(GlobalSettingsOptions {
        texts: Some(&texts),
        auto_close_ms: Some(70),
        ..GlobalSettingsOptions::new(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            &app_global,
            &game_dir,
        )
    })
    .expect("open_global_settings returns");
    assert_eq!(outcome.close_reason, GlobalClose::WindowClosed);
    assert_eq!(outcome.state.funds.easy, 75_000);
    assert_eq!(outcome.state.trade_fleet.rows.len(), 3);
    assert!(outcome.save.is_none());
    assert!(outcome.notices.is_empty());
    assert!(outcome.requests.is_empty());

    // --- parent window is disabled while modal and re-enabled afterwards. -
    let spec = form("F44").unwrap();
    let parent = NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        &resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .unwrap();
    let app_parent = dir.path().join("parent_app");
    fs::create_dir_all(&app_parent).unwrap();
    let result = open_ini_load(IniLoadOptions {
        parent: parent.hwnd,
        setup: Some(fresh_setup_for(&game_dir)),
        auto_close_ms: Some(70),
        ..IniLoadOptions::new(parent.hwnd, Lang::English, &resources, &app_parent)
    })
    .expect("open_ini_load with parent");
    assert!(matches!(result.outcome, IniLoadOutcome::Closed));
    assert_ne!(
        unsafe { IsWindowEnabled(parent.hwnd) },
        0,
        "parent re-enabled after modal dialog"
    );
}

#[test]
fn startup_helpers_and_honest_notices() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let app_dir = dir.path().join("app");
    fs::create_dir_all(&app_dir).unwrap();
    let game_dir = make_game_dir(dir.path(), "game");

    // startup_config: fresh dir → defaults, needs setup, working dirs.
    let fresh = startup_config(&app_dir, false, (1600, 900)).unwrap();
    assert!(!fresh.load_report.existed);
    assert!(fresh.needs_setup);
    assert_eq!(fresh.settings.user_name, "Pogobuckel");
    assert_eq!(fresh.window_origin, (0, 104));
    assert!(fresh.paths.new_mods_dir().is_dir());
    assert!(fresh.paths.new_mods_packages_dir().is_dir());

    // ini_save (INISAVE): writes a config that Settings::load reads back.
    let mut settings = Settings::default();
    settings.user_name = "Saver".to_owned();
    settings.game_path = game_dir.clone();
    let save = ini_save(&mut settings, &app_dir).unwrap();
    assert_eq!(save.path, app_dir.join("AssetEditor.ini"));
    let loaded = Settings::load(&app_dir).unwrap();
    assert!(loaded.report.existed);
    assert_eq!(loaded.settings.user_name, "Saver");
    assert_eq!(loaded.settings.game_path, game_dir);

    // welcome_if_due writes the marker once.
    let welcome = welcome_if_due(&app_dir, Language::English)
        .unwrap()
        .expect("first welcome");
    assert_eq!(welcome.target.anchor, Some(HelpAnchor::Welcome));
    assert!(welcome.marker_path.is_file());
    assert!(
        welcome_if_due(&app_dir, Language::English)
            .unwrap()
            .is_none()
    );

    // Help target for the dialog (#settings) resolves to the distribution
    // when app_dir has no html folder and provides the #settings fragment.
    let help = dialog_help_target(&app_dir, &resources, Lang::English, HelpAnchor::Settings);
    assert_eq!(help.anchor, Some(HelpAnchor::Settings));
    assert!(help.uri.ends_with("#settings"));
    if let Some(modtool) = &resources.modtool_dir {
        assert!(
            help.file.is_file(),
            "expected shipped help at {}",
            help.file.display()
        );
        assert!(help.file.starts_with(modtool));
    }
    let start_help = dialog_help_target(
        &app_dir,
        &resources,
        Lang::English,
        HelpAnchor::StartOptions,
    );
    assert!(start_help.uri.ends_with("#startoptions"));

    // Every F44 request has a real handler in the wrapper: no not-wired
    // notices remain.
    assert!(about_request_notice(&AboutRequest::ReleaseUnusedGuids).is_none());
    assert!(about_request_notice(&AboutRequest::UnderscoreMods(true)).is_none());
    assert!(
        about_request_notice(&AboutRequest::Maintenance(MaintenanceAction::ClearCache)).is_none()
    );
    assert_eq!(
        global_request_notice(&GlobalRequest::PickShip).as_deref(),
        Some(PICK_SHIP_NOTICE)
    );
    assert_eq!(
        global_request_notice(&GlobalRequest::PickCargo { slot: 0 }).as_deref(),
        Some(PICK_CARGO_NOTICE)
    );
    assert_eq!(
        global_request_notice(&GlobalRequest::EditCargoAmount { slot: 0 }).as_deref(),
        Some(EDIT_CARGO_AMOUNT_NOTICE)
    );
    assert!(global_request_notice(&GlobalRequest::ConfirmReset).is_none());

    // Missing help file → honest notice from open_help_target.
    let missing = HelpTarget {
        file: app_dir.join("html/eng/modtool.htm"),
        anchor: Some(HelpAnchor::Settings),
        tag: "settings".to_owned(),
        uri: "file:///missing#settings".to_owned(),
    };
    assert!(open_help_target(&missing).is_err());

    // Writable app root default is outside the read-only distribution.
    let root = settings_app_root(&resources);
    assert!(root.ends_with("settings-app"));
    if let Some(modtool) = &resources.modtool_dir {
        assert_ne!(&root, modtool);
        assert!(!root.starts_with(modtool));
    }
}

#[test]
fn help_target_panel_opens_native_html_panel_for_settings_and_startoptions() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    fs::create_dir_all(&app_dir).unwrap();
    let resources = resources();

    // #settings (F44 $BTHELPABOUT, 65661-65662): in-process F49 HtmlPanel.
    let target = dialog_help_target(&app_dir, &resources, Lang::English, HelpAnchor::Settings);
    assert_eq!(target.tag, "settings");
    let panel = open_help_target_panel(&target, std::ptr::null_mut(), Lang::English, &resources)
        .expect("native help panel");
    assert!(panel.is_visible());
    assert!(panel.is_topmost());
    assert!(panel.help_on());
    assert_eq!(panel.current_tag(), "#settings");
    assert!(
        panel
            .current_target()
            .to_ascii_lowercase()
            .ends_with("modtool.htm#settings"),
        "{}",
        panel.current_target()
    );
    let mut slot = Some(panel);
    let panel_hwnd = slot.as_ref().unwrap().hwnd() as isize;
    let exit_id = slot
        .as_ref()
        .unwrap()
        .form
        .control_id_for_var("$IDBUTTON_EXIT")
        .unwrap();
    assert!(modtool_gui::html_ui::dispatch_info_box(
        &mut slot,
        UiEvent::Command {
            window: panel_hwnd,
            id: exit_id,
            code: 0,
        }
    ));
    assert!(slot.is_none());

    // #startoptions (F43 $BTHELPGLOBAL, 65059): same native panel.
    let start = dialog_help_target(
        &app_dir,
        &resources,
        Lang::English,
        HelpAnchor::StartOptions,
    );
    assert_eq!(start.tag, "startoptions");
    let mut slot = Some(
        open_help_target_panel(&start, std::ptr::null_mut(), Lang::English, &resources)
            .expect("native help panel"),
    );
    assert_eq!(slot.as_ref().unwrap().current_tag(), "#startoptions");
    // Esc hides the panel through the shared dispatcher.
    assert!(modtool_gui::html_ui::dispatch_info_box(
        &mut slot,
        UiEvent::Key {
            vk: 0x1B,
            ctrl: false,
            window: 0,
        }
    ));
    assert!(slot.is_none());

    // Missing HTML file → honest error (no browser fallback).
    let missing = HelpTarget {
        file: app_dir.join("html/eng/modtool.htm"),
        anchor: Some(HelpAnchor::Settings),
        tag: "settings".to_owned(),
        uri: "file:///missing#settings".to_owned(),
    };
    let error =
        match open_help_target_panel(&missing, std::ptr::null_mut(), Lang::English, &resources) {
            Err(error) => error,
            Ok(_) => panic!("missing help file must not open a panel"),
        };
    assert!(error.contains("missing"), "{error}");
}

// ---------------------------------------------------------------------------
// 5. F44 maintenance actions wired: UNDERSCOREMODS / RELEASEUNUSEDGUIDS /
//    CREATETEMPMENU, confirmation cancel/confirm, restart hook, no shipped
//    writes, outcome propagation
// ---------------------------------------------------------------------------

/// Sandbox fixture for the F44 cleanup actions: one tagged game mod
/// (`_GameMod`, GUID 1400000010), one package mod (`PkgMod`), one tagged
/// target mod (`new_mods/_NewMod`, GUID 1400000011), one `_tAll` `_MOD].xml`
/// wrapper (GUIDs 1400000012/1400000013) and a stale `Temp/guids.cache`
/// entry 1400000099 that must be released.
fn about_maint_fixture(root: &Path) -> (PathBuf, PathBuf) {
    let app = root.join("app");
    let game = root.join("game");
    write_file(
        &app.join("Temp/guids.cache"),
        "1400000010\r\n1400000099\r\n",
    );
    write_file(
        &app.join("EditorFiles/_tAll/1400000012 [Thing_MOD].xml"),
        "<ModOps><Asset><Values><Standard><GUID>1400000012</GUID><InfoDescription>1400000013</InfoDescription></Standard></Values></Asset></ModOps>",
    );
    write_file(
        &game.join("mods/_GameMod/modtool.tag"),
        "[ModTool]\r\nProduct\r\n",
    );
    write_file(
        &game.join("mods/_GameMod/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1400000010\"><Asset><Values><Standard><GUID>1400000010</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    write_file(
        &game.join("mods/PkgMod/modtool.tag"),
        "[ModTool]\r\nMOD package\r\n",
    );
    write_file(
        &app.join("new_mods/_NewMod/modtool.tag"),
        "[ModTool]\r\nProduct\r\n",
    );
    write_file(
        &app.join("new_mods/_NewMod/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"1400000011\"><Asset><Values><Standard><GUID>1400000011</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    (app, game)
}

fn make_about_parent(resources: &Resources) -> NativeForm {
    let spec = form("F44").expect("generated F44 form spec");
    NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        resources,
        Lang::English,
        CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        },
    )
    .expect("parent form")
}

/// Control id of an F44 variable: `CONTROL_ID_BASE (1000) + spec index`.
fn f44_control_id(var: &str) -> u32 {
    let spec = form("F44").expect("generated F44 form spec");
    let index = spec
        .controls
        .iter()
        .position(|control| control.var == var)
        .unwrap_or_else(|| panic!("F44 control {var} exists"));
    1000 + index as u32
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
    unsafe {
        EnumWindows(Some(callback), &mut search as *mut Search as LPARAM);
    }
    if search.found.is_null() {
        None
    } else {
        Some(search.found)
    }
}

/// Wait until the modal dialog owned by `parent` exists and the modal loop
/// has disabled `parent`.
fn wait_owned_dialog(parent: HWND) -> HWND {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Some(dialog) = find_owned_dialog(parent)
            && unsafe { IsWindowEnabled(parent) } == 0
        {
            return dialog;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "modal dialog did not appear"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Post a real `WM_COMMAND`/`BN_CLICKED` from the F44 child control `var` to
/// the dialog window (no global input injection).
fn post_f44_command(dialog: HWND, var: &str) {
    let id = f44_control_id(var);
    let child = unsafe { GetDlgItem(dialog, id as i32) };
    assert!(!child.is_null(), "F44 child {var} exists");
    unsafe {
        PostMessageW(dialog, WM_COMMAND, id as usize, child as isize);
    }
}

/// Set the check state of an F44 checkbox (`BM_SETCHECK`, 0x00F1).
fn set_f44_checked(dialog: HWND, var: &str, checked: bool) {
    let id = f44_control_id(var);
    let child = unsafe { GetDlgItem(dialog, id as i32) };
    assert!(!child.is_null(), "F44 child {var} exists");
    unsafe {
        SendMessageW(child, 0x00F1, usize::from(checked), 0);
    }
}

#[test]
fn about_underscore_and_release_guids_run_in_sandbox() {
    let dir = tempfile::tempdir().unwrap();
    let (app_dir, game_dir) = about_maint_fixture(dir.path());
    let resources = resources();
    let settings = Settings {
        game_path: game_dir.clone(),
        modtool_first: true,
        ..Settings::default()
    };
    let mut dialog = AboutDialog::open(
        &resources,
        Lang::English,
        std::ptr::null_mut(),
        &app_dir,
        settings,
    )
    .unwrap();

    // $CMODTOOLFIRST off → UNDERSCOREMODS(0) strips prefixes from
    // `<game>/mods` and `<app>/new_mods`.
    dialog.form.set_checked("$CMODTOOLFIRST", false);
    about_click(&mut dialog, "$CMODTOOLFIRST");
    assert!(!dialog.settings.modtool_first);
    assert_eq!(
        dialog.take_requests(),
        vec![AboutRequest::UnderscoreMods(false)]
    );
    let off = dialog
        .execute_underscore_mods(false)
        .expect("underscore off");
    let renamed: Vec<(String, String)> = off
        .report
        .renamed
        .iter()
        .map(|rename| (rename.from.clone(), rename.to.clone()))
        .collect();
    assert!(renamed.contains(&("_GameMod".to_owned(), "GameMod".to_owned())));
    assert!(renamed.contains(&("_NewMod".to_owned(), "NewMod".to_owned())));
    assert!(off.report.unchanged.contains(&"PkgMod".to_owned()));
    assert!(game_dir.join("mods/GameMod/modtool.tag").is_file());
    assert!(!game_dir.join("mods/_GameMod").exists());
    assert!(app_dir.join("new_mods/NewMod/modtool.tag").is_file());
    assert!(!app_dir.join("new_mods/_NewMod").exists());
    assert_eq!(
        dialog.underscore.as_ref().map(|u| u.report.renamed.len()),
        Some(2)
    );

    // $CMODTOOLFIRST on → UNDERSCOREMODS(1): Product mods get `_`, MOD
    // package mods get `__`, target mod gets `_`.
    dialog.form.set_checked("$CMODTOOLFIRST", true);
    about_click(&mut dialog, "$CMODTOOLFIRST");
    assert!(dialog.settings.modtool_first);
    assert_eq!(
        dialog.take_requests(),
        vec![AboutRequest::UnderscoreMods(true)]
    );
    let on = dialog.execute_underscore_mods(true).expect("underscore on");
    let renamed: Vec<(String, String)> = on
        .report
        .renamed
        .iter()
        .map(|rename| (rename.from.clone(), rename.to.clone()))
        .collect();
    assert!(renamed.contains(&("GameMod".to_owned(), "_GameMod".to_owned())));
    assert!(renamed.contains(&("PkgMod".to_owned(), "__PkgMod".to_owned())));
    assert!(renamed.contains(&("NewMod".to_owned(), "_NewMod".to_owned())));
    assert!(game_dir.join("mods/_GameMod/modtool.tag").is_file());
    assert!(game_dir.join("mods/__PkgMod/modtool.tag").is_file());
    assert!(app_dir.join("new_mods/_NewMod/modtool.tag").is_file());
    assert!(!game_dir.join("mods/GameMod").exists());
    assert!(dialog.take_notices().is_empty());

    // $BTRELEASEGUIDS → RELEASEUNUSEDGUIDS(2) over _tAll/_MOD].xml, the game
    // mod assets.xml and the `_`-prefixed new_mods target.
    about_click(&mut dialog, "$BTRELEASEGUIDS");
    assert_eq!(
        dialog.take_requests(),
        vec![AboutRequest::ReleaseUnusedGuids]
    );
    let released = dialog.release_unused_guids().expect("release unused guids");
    assert_eq!(released.released, vec![1_400_000_099]);
    assert_eq!(released.released_count(), 1);
    assert_eq!(
        released.added,
        vec![1_400_000_011, 1_400_000_012, 1_400_000_013]
    );
    assert_eq!(released.scanned_files, 3);
    assert!(released.warnings.is_empty(), "{:?}", released.warnings);
    assert_eq!(
        format!(
            "{}{}",
            released.released_count(),
            translate(Lang::English, GUID_RELEASED_SUFFIX)
        ),
        "1 GUIDs released."
    );
    assert_eq!(
        format!(
            "{}{}",
            released.released_count(),
            translate(Lang::German, GUID_RELEASED_SUFFIX)
        ),
        "1 GUIDs freigegeben."
    );
    let cache = fs::read_to_string(&released.cache_path).unwrap();
    for used in ["1400000010", "1400000011", "1400000012", "1400000013"] {
        assert!(cache.lines().any(|line| line == used), "missing {used}");
    }
    assert!(!cache.lines().any(|line| line == "1400000099"));
    assert!(cache.lines().any(|line| line == "1700009001"));
    assert_eq!(
        dialog.released_guids.as_ref().map(|r| r.released_count()),
        Some(1)
    );
    let notices = dialog.take_notices();
    assert!(notices.is_empty(), "{notices:?}");
    assert!(
        notices
            .iter()
            .all(|notice| !notice.contains("not wired") && !notice.contains("not ported"))
    );
}

#[test]
fn open_about_maintenance_confirmation_cancel_confirm_and_restart_hook() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    let game_dir = make_game_dir(dir.path(), "game");
    write_file(&app_dir.join("Temp/old.cache"), b"cache");
    let resources = resources();
    let parent = make_about_parent(&resources);
    let parent_raw = parent.hwnd as isize;
    let settings = Settings {
        game_path: game_dir.clone(),
        ..Settings::default()
    };

    // --- Cancel path: prompt shown, answer NO → nothing runs, dialog stays
    // open until auto_close, cache untouched, no restart request.
    let prompt_seen = std::cell::Cell::new(true);
    let confirm_cancel = |prompt: &str| -> bool {
        if prompt != "Empty cache, needs restart" {
            prompt_seen.set(false);
        }
        false
    };
    let no_notice = |_notice: &str| {};
    let driver = std::thread::spawn(move || {
        let dialog = wait_owned_dialog(parent_raw as HWND);
        post_f44_command(dialog, "$BTPURGECACHE");
    });
    let cancelled = open_about(AboutOptions {
        settings: Some(settings.clone()),
        confirm: Some(&confirm_cancel),
        on_notice: Some(&no_notice),
        auto_close_ms: Some(150),
        ..AboutOptions::new(parent.hwnd, Lang::English, &resources, &app_dir)
    })
    .expect("open_about cancel");
    driver.join().unwrap();
    assert!(prompt_seen.get(), "confirmation prompt text");
    assert_eq!(cancelled.close_reason, AboutClose::WindowClosed);
    assert!(!cancelled.restart_requested);
    assert!(!cancelled.needs_restart());
    assert!(cancelled.maintenance.is_none());
    assert!(cancelled.maintenance_action().is_none());
    assert_eq!(
        cancelled.handled_requests,
        vec![AboutRequest::Maintenance(MaintenanceAction::ClearCache)]
    );
    assert!(cancelled.requests.is_empty());
    assert!(cancelled.notices.is_empty());
    assert!(cancelled.saved.is_some(), "INISAVE on close still runs");
    assert!(
        app_dir.join("Temp/old.cache").is_file(),
        "cancel keeps cache"
    );
    assert!(
        take_restart_request(&cancelled, &app_dir)
            .unwrap()
            .is_none()
    );
    assert!(cancelled.take_restart_request(&app_dir).unwrap().is_none());

    // --- Confirm path: $BTPURGECACHE2 runs ClearCacheAndModels, writes the
    // `models` flag, closes with Restart and surfaces the outcome.
    let confirm_yes = |_prompt: &str| -> bool { true };
    let driver = std::thread::spawn(move || {
        let dialog = wait_owned_dialog(parent_raw as HWND);
        post_f44_command(dialog, "$BTPURGECACHE2");
    });
    let confirmed = open_about(AboutOptions {
        settings: Some(settings.clone()),
        confirm: Some(&confirm_yes),
        on_notice: Some(&no_notice),
        auto_close_ms: Some(5000),
        ..AboutOptions::new(parent.hwnd, Lang::English, &resources, &app_dir)
    })
    .expect("open_about confirm");
    driver.join().unwrap();
    assert_eq!(confirmed.close_reason, AboutClose::Restart);
    assert!(confirmed.restart_requested);
    assert!(confirmed.needs_restart());
    assert_eq!(
        confirmed.maintenance_action(),
        Some(MaintenanceAction::ClearCacheAndModels)
    );
    assert_eq!(
        confirmed.handled_requests,
        vec![AboutRequest::Maintenance(
            MaintenanceAction::ClearCacheAndModels
        )]
    );
    let maintenance = confirmed.maintenance.as_ref().expect("maintenance outcome");
    assert!(maintenance.temp_recreated);
    assert!(maintenance.models_flag_written);
    assert!(maintenance.needs_restart);
    assert!(!app_dir.join("Temp/old.cache").exists());
    assert_eq!(
        fs::read_to_string(app_dir.join("models")).unwrap(),
        "models\r\n"
    );
    assert!(confirmed.notices.is_empty());
    assert!(confirmed.saved.is_some());
    assert!(app_dir.join("AssetEditor.ini").is_file());

    // RELOADAPP hook: prepare_restart saves the INI and removes the crash
    // marker; the host re-enters its loop in-process.
    write_file(&app_dir.join("Temp/app_running"), b"app is running\r\n");
    let request = confirmed
        .take_restart_request(&app_dir)
        .unwrap()
        .expect("restart requested");
    assert_eq!(request.plan.settings_path, app_dir.join("AssetEditor.ini"));
    assert!(request.plan.running_marker_removed);
    assert!(!app_dir.join("Temp/app_running").exists());
    assert!(request.plan.write_caches);
    assert_eq!(request.settings.base_guid, confirmed.settings.base_guid);
    drop(parent);
}

#[test]
fn open_about_wrapper_runs_underscore_and_release_guids_and_reports_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let (app_dir, game_dir) = about_maint_fixture(dir.path());
    let resources = resources();
    let parent = make_about_parent(&resources);
    let parent_raw = parent.hwnd as isize;
    let settings = Settings {
        game_path: game_dir.clone(),
        modtool_first: true,
        ..Settings::default()
    };
    let captured = std::cell::RefCell::new(Vec::<String>::new());
    let hook = |notice: &str| captured.borrow_mut().push(notice.to_owned());
    let driver = std::thread::spawn(move || {
        let dialog = wait_owned_dialog(parent_raw as HWND);
        // Uncheck $CMODTOOLFIRST (was checked) and notify the dialog.
        set_f44_checked(dialog, "$CMODTOOLFIRST", false);
        post_f44_command(dialog, "$CMODTOOLFIRST");
        std::thread::sleep(std::time::Duration::from_millis(120));
        post_f44_command(dialog, "$BTRELEASEGUIDS");
        std::thread::sleep(std::time::Duration::from_millis(120));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let outcome = open_about(AboutOptions {
        settings: Some(settings),
        on_notice: Some(&hook),
        auto_close_ms: Some(5000),
        ..AboutOptions::new(parent.hwnd, Lang::English, &resources, &app_dir)
    })
    .expect("open_about wrapper");
    driver.join().unwrap();
    assert_eq!(outcome.close_reason, AboutClose::WindowClosed);
    assert!(!outcome.restart_requested);
    assert!(!outcome.settings.modtool_first);
    assert_eq!(
        outcome.handled_requests,
        vec![
            AboutRequest::UnderscoreMods(false),
            AboutRequest::ReleaseUnusedGuids
        ]
    );
    let underscore = outcome
        .underscore
        .as_ref()
        .expect("underscore outcome propagated");
    assert!(
        underscore
            .report
            .renamed
            .iter()
            .any(|rename| rename.from == "_GameMod" && rename.to == "GameMod")
    );
    assert!(
        underscore
            .report
            .renamed
            .iter()
            .any(|rename| rename.from == "_NewMod" && rename.to == "NewMod")
    );
    assert!(game_dir.join("mods/GameMod/modtool.tag").is_file());
    assert!(!game_dir.join("mods/_GameMod").exists());
    assert!(app_dir.join("new_mods/NewMod/modtool.tag").is_file());
    let released = outcome
        .released_guids
        .as_ref()
        .expect("release outcome propagated");
    assert_eq!(released.released, vec![1_400_000_099]);
    assert_eq!(released.released_count(), 1);
    assert_eq!(outcome.notices, vec!["1 GUIDs released.".to_owned()]);
    assert_eq!(*captured.borrow(), outcome.notices);
    assert!(
        outcome
            .notices
            .iter()
            .all(|notice| !notice.contains("not wired") && !notice.contains("not ported"))
    );
    let cache = fs::read_to_string(app_dir.join("Temp/guids.cache")).unwrap();
    assert!(cache.lines().any(|line| line == "1400000010"));
    assert!(cache.lines().any(|line| line == "1400000011"));
    assert!(!cache.lines().any(|line| line == "1400000099"));
    assert!(outcome.saved.is_some());
    let reloaded = Settings::load(&app_dir).unwrap().settings;
    assert!(!reloaded.modtool_first);
    assert!(take_restart_request(&outcome, &app_dir).unwrap().is_none());
    drop(parent);
}

#[test]
fn open_about_with_shipped_game_path_reports_errors_without_writing_shipped_tree() {
    let dir = tempfile::tempdir().unwrap();
    let shipped = dir.path().join("ModTool_5.5");
    write_file(&shipped.join("ModTool/res/marker.txt"), b"keep");
    let (app_dir, _) = about_maint_fixture(&dir.path().join("sandbox"));
    let resources = resources();
    let parent = make_about_parent(&resources);
    let parent_raw = parent.hwnd as isize;
    assert!(modtool_gui::settings_ui::path_in_shipped_distribution(
        &shipped
    ));
    assert!(!modtool_gui::settings_ui::path_in_shipped_distribution(
        &app_dir
    ));
    let settings = Settings {
        game_path: shipped.clone(),
        modtool_first: true,
        ..Settings::default()
    };
    let captured = std::cell::RefCell::new(Vec::<String>::new());
    let hook = |notice: &str| captured.borrow_mut().push(notice.to_owned());
    let driver = std::thread::spawn(move || {
        let dialog = wait_owned_dialog(parent_raw as HWND);
        set_f44_checked(dialog, "$CMODTOOLFIRST", false);
        post_f44_command(dialog, "$CMODTOOLFIRST");
        std::thread::sleep(std::time::Duration::from_millis(120));
        post_f44_command(dialog, "$BTRELEASEGUIDS");
        std::thread::sleep(std::time::Duration::from_millis(120));
        unsafe {
            PostMessageW(dialog, WM_CLOSE, 0, 0);
        }
    });
    let outcome = open_about(AboutOptions {
        settings: Some(settings),
        on_notice: Some(&hook),
        auto_close_ms: Some(5000),
        ..AboutOptions::new(parent.hwnd, Lang::English, &resources, &app_dir)
    })
    .expect("open_about shipped game path");
    driver.join().unwrap();
    assert!(!outcome.settings.modtool_first, "toggle flag still updated");
    assert!(outcome.underscore.is_none());
    assert!(outcome.released_guids.is_none());
    assert!(!outcome.restart_requested);
    assert_eq!(
        outcome.handled_requests,
        vec![
            AboutRequest::UnderscoreMods(false),
            AboutRequest::ReleaseUnusedGuids
        ]
    );
    assert_eq!(outcome.notices.len(), 2, "{:?}", outcome.notices);
    assert!(
        outcome.notices[0].contains("UNDERSCOREMODS")
            && outcome.notices[0]
                .contains("refusing to modify the read-only shipped ModTool_5.5 tree"),
        "{:?}",
        outcome.notices
    );
    assert!(
        outcome.notices[1].contains("Release unused GUIDs failed")
            && outcome.notices[1]
                .contains("refusing to modify the read-only shipped ModTool_5.5 tree"),
        "{:?}",
        outcome.notices
    );
    assert!(
        outcome
            .notices
            .iter()
            .all(|notice| !notice.contains("not wired") && !notice.contains("not ported"))
    );
    assert_eq!(*captured.borrow(), outcome.notices);
    // Nothing inside the shipped tree was created or renamed, and the
    // sandbox files were left untouched by the refused operations.
    assert_eq!(
        fs::read(shipped.join("ModTool/res/marker.txt")).unwrap(),
        b"keep"
    );
    assert!(!shipped.join("mods").exists());
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/guids.cache")).unwrap(),
        "1400000010\r\n1400000099\r\n"
    );
    assert!(app_dir.join("new_mods/_NewMod/modtool.tag").is_file());
    assert!(!app_dir.join("new_mods/NewMod").exists());
    drop(parent);
}

const UI_TEMP_MENU_BASE: &str = r#"<ModOps>
  <ModOp GUID="112790" Type="Replace" Path="/">
    <Asset>
      <Template>ConstructionCategory</Template>
      <Values>
        <Standard><GUID>112790</GUID><Name>Base Menu</Name></Standard>
        <ConstructionCategory>
          <BuildingList>
            <Item><Building>1</Building></Item>
            <Item><Building>2</Building></Item>
          </BuildingList>
        </ConstructionCategory>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

const UI_TEMP_MENU_MOD: &str = r#"<ModOps>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard><GUID>1400000001</GUID><Name>new chain</Name></Standard>
        <ProductionChain><Building>500</Building></ProductionChain>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

#[test]
fn temp_menu_helper_builds_working_databases_and_preview() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    let game_dir = make_game_dir(dir.path(), "game");
    write_file(
        &app_dir.join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml"),
        UI_TEMP_MENU_BASE,
    );
    write_file(
        &app_dir.join("EditorFiles/Population/000000 [Demands].xml"),
        r#"<ModOps>
  <ModOp GUID="1010343" Type="Replace" Path="/">
    <Asset>
      <Template>PopulationLevel7</Template>
      <Values>
        <Standard>
          <GUID>1010343</GUID>
          <Name>Pop Original</Name>
          <PopulationInputs><Item><Product>1</Product></Item></PopulationInputs>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#,
    );
    write_file(
        &game_dir.join("mods/_MyMod/data/config/export/main/asset/assets.xml"),
        UI_TEMP_MENU_MOD,
    );
    let icons = IconTable::from_pairs([
        ("1", "icon1.png"),
        ("2", "icon2.png"),
        ("112790", "menu.png"),
        ("1400000001", "icon_mod.png"),
    ]);
    let settings = Settings {
        game_path: game_dir.clone(),
        modtool_first: true,
        use_global_menu: true,
        ..Settings::default()
    };

    // CREATETEMPMENU: UPDATEBUILDMENUS + UPDATEMENUPREVIEW (112790).
    let outcome = create_temp_menu_for_settings(&app_dir, &settings, Some("112790"), &icons)
        .expect("temp menu");
    assert_eq!(outcome.update.mods_scanned, 1);
    assert_eq!(outcome.update.menu_patches_applied, 1);
    assert_eq!(outcome.update.menu_ops_applied, 2);
    let menu_file = app_dir.join("EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml");
    assert_eq!(outcome.update.menu_file, menu_file);
    let menu_text = fs::read_to_string(&menu_file).unwrap();
    assert!(menu_text.contains("<Building>1400000001</Building>"));
    assert!(outcome.update.demands_file.is_file());
    assert_eq!(outcome.menu_id.as_deref(), Some("112790"));
    assert_eq!(
        outcome.loaded_menu,
        vec!["1".to_owned(), "1400000001".to_owned(), "2".to_owned()]
    );
    let preview = outcome.preview.as_ref().expect("preview composed");
    assert_eq!(preview.menu_id, "112790");
    assert_eq!(preview.slots.len(), 15);
    assert_eq!(preview.slots[0].guid, "1");
    assert_eq!(preview.slots[1].guid, "1400000001");
    assert_eq!(preview.slots[2].guid, "2");
    assert_eq!(preview.loaded_len, 3);

    // Refresh only (no menu id): databases rebuilt, no preview.
    let refresh = create_temp_menu(&app_dir, &game_dir, true, true, None, &IconTable::new())
        .expect("refresh only");
    assert!(refresh.preview.is_none());
    assert!(refresh.loaded_menu.is_empty());
    assert_eq!(refresh.update.menu_patches_applied, 1);

    // Shipped distribution tree is refused without writes.
    let shipped_root = dir.path().join("shipped_root");
    let shipped = shipped_root.join("ModTool_5.5");
    write_file(&shipped.join("ModTool/res/marker.txt"), b"keep");
    let error =
        create_temp_menu_for_settings(&shipped, &settings, None, &IconTable::new()).unwrap_err();
    assert!(matches!(error, SettingsError::ShippedTree(_)), "{error}");
    assert_eq!(
        fs::read(shipped.join("ModTool/res/marker.txt")).unwrap(),
        b"keep"
    );
}
