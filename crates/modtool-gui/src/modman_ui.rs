//! Native MOD manager and MOD composer/joiner windows (wave 4C).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! SHA-256 `0D2723C6…EF22F716`). Every line reference below is to that file.
//!
//! | Form | AutoIt entry point | Lines | Rust entry point |
//! |---|---|---|---|
//! | F42 | `CREATEMODMANGUI` | 64454–64892 | [`ModManDialog`], [`mod_manager`], [`ModManOptions`], [`ModManExit`] |
//! | F40 | `CREATEJOINGUI` | 63742–64170 | [`ComposerDialog`], [`mod_composer`], [`ComposerOptions`], [`ComposerExit`] |
//!
//! ## F42 MOD manager (`CREATEMODMANGUI`, 1080×680, owned by the parent)
//!
//! * Forms: `CREATEBACKGROUND(1080, 680, 2)` (67740–67783) + second
//!   `top_clear.bmp`, `$LBTOP` "MOD Manager" (20 pt bold yellow, transparent
//!   background), help bitmap button, 11 list/action buttons, 3 hidden
//!   description-save buttons, 3 `$G_LBAUTHOR` panels etc.
//! * Lists: `$LSOURCEMOD` (packages → mods → bonus mods toggle via
//!   `$BTSWITCHMOD` / `$LBLMODTOOL`), `$LPASSIVE` (Anno `-name` folders),
//!   `$LACTIVE` (Anno `name` folders), columns `MOD|Origin|Type` (col 0 =
//!   150 px, col 1 = 62 px, `LVS_SORTASCENDING`), filled by
//!   `REFRESHMODMANLISTS` (64187–64237, modes 0–3) through
//!   `modtool_features::modmanager::ModManager::lists` / `GETMODTYPE`
//!   (47871–47920). Row icons (`LVSETIMAGE`, 64171–64185) are computed by
//!   [`modtool_features::modmanager::list_icon`], painted on the list rows
//!   through a 16×16 `LVSIL_SMALL` image list (`listview_enable_icons` +
//!   `listview_set_item_icon` / `listview_set_item_icon_index`) and exposed
//!   via [`ModManDialog::row_icon`]. When the dialog's icon dictionary
//!   (`IconLibrary::load_modtool_caches` over `<app_dir>/Temp/icons.cache`)
//!   maps a row's asset GUID (`MODGETGUID` 64238–64241 / `MODNAMEGUID`
//!   66940–66947) to an icon, that icon is blended over `res/icon_empty.bmp`
//!   at 16×16 (`_GDIBLENDIMAGESGETBITMAP` 43666–43681, `ADDTOIMAGELIST`
//!   43185–43200) and cached per ListView (`GUID -> image index`); rows
//!   without a mapped/decodable icon keep the generic `LVSETIMAGE` bitmap
//!   (see deviation 11).
//! * Actions (all wired): `$BTSWITCHMOD`/`$LBLMODTOOL` source switch
//!   (64771–64786, `FITLABEL` 64242–64253 approximated), `$BTADDMOD` /
//!   `$LSOURCEMOD` double-click copy to inactive (64787–64810; tooltip 64474
//!   "Add mod as INACTIVE (or double click)"), source → active copy
//!   (`IDDBLCLK = 3002`, 64811–64844; drag gesture in the original, exposed
//!   as [`ModManDialog::add_selected_active`]), `$BTACTIVATEMOD` /
//!   `$LPASSIVE` double-click (64849–64862), `$BTDEACTIVATEMOD` /
//!   `$LACTIVE` double-click (64863–64876), rename (64690–64721,
//!   `GETUSERVALUE("MOD Name")`),
//!   delete with YESNO confirmation + `MODDELETE` EditorFiles cleanup for
//!   source mods (64722–64770, 44687–44723), description load on click
//!   (11/12/13, 64623–64654) and save (64661–64687; the three save buttons
//!   are hidden in the original forever — the port reveals the matching
//!   button when a row is selected, deviation 5), `$M_DEFDELETELOADERCACHE`
//!   (64658–64660), `$BTHELPMODMAN` (`INFOBOX("#modmanager")`, 64688–64689),
//!   `$BTCLOSEMODMAN` → `UNDERSCOREMODS` then exit
//!   ([`ModManExit::Close`]), `$BTJUMPCOMPOSER` → `UNDERSCOREMODS` then exit
//!   ([`ModManExit::Composer`], 64883–64889). `Esc`/window close behave like
//!   `$BTCLOSEMODMAN`.
//! * `GETMODTYPE`, `REFRESHMODMANLISTS`, `LVSETIMAGE`, `MODGETGUID`,
//!   `MODCHECKCOMPATIBILITY` (`CompatibilityList`), `MODDELETE`, `MODNAMEGUID`,
//!   `SORTER`, `MODREADTAG`, `MODFIND`, `ISSEPMOD`, `UNDERSCOREMODS`,
//!   `PICKUPMODS` and `MODCOLLECTFIXMOD` live in
//!   `modtool_features::modmanager` (already ported and tested).
//!
//! ## F40 MOD composer / joiner (`CREATEJOINGUI`, 1000×700, owned by parent)
//!
//! * Forms: `CREATEBACKGROUND(1000, 700, 2)` + second `top_clear.bmp`,
//!   `$LBTOP` "MOD Composer", help button, two 3-column ListViews
//!   `$LSOURCEPCK` / `$LPACKAGES` (`MOD|Type|Content`, 463×340,
//!   `LVS_SORTASCENDING`, col widths 200/120 and 220/120), description edits
//!   `$ESOURCEDESC` / `$EPACKAGEDESC`, checkboxes `$COVERWRITE`
//!   (`$G_OVERWRITE_PCK`) and `$CCREATEINFO` (`$G_PACKAGE_CREATE_INFO`),
//!   buttons `$BTTOGGLEARCHIVE` (dead in 5.5 — no event case exists, kept
//!   1:1 with an honest notice), `$BTSAVEPCK`, `$BTREMPCK`, `$BTNEWPCK`,
//!   `$BTADDPCK`, `$BTUNPACKPCK`, `$BTREMMOD`, `$BTCANCELPCK` and
//!   `$BTJUMPMODMAN`.
//! * `COMPOSERFILLLIST` (63520–63589): source list mode 0/1 (folders of
//!   `new_mods`, skipping `-*`/`.*`, type from `GETMODTYPE`), package list
//!   mode 2 (folders of `new_mods_packages`: `MOD package`, `Old MOD package`
//!   without `package_dir.txt` (red), `Empty MOD package` with a zero-byte
//!   `package_dir.txt` (blue)), staging list mode 3 (`..` row first, then the
//!   mods staged in `Temp\pack7z`).
//! * Package model: `SHOWPACKAGE` (63626–63647) and `MODPACKAGESAVE`
//!   (63698–63741) are implemented in pure Rust. Packages are written as
//!   unpacked mod folders (`modtool.tag` = `[ModTool]\r\nMOD package`,
//!   `package_dir.txt`, `package_info.txt`, merged `assets.xml`, the 11
//!   `texts_<lang>.xml` files and copied non-`config` `data` folders; the
//!   `compose` step mirrors the ported `WatchDog::compose` layout using
//!   `modtool_mods::{compile_fragments, CompiledMod::write_to_folder_with}` —
//!   `modtool-gui` does not depend on `modtool-tools`). The list of selected
//!   mod folders plus `modtool.desc` is stored in a hidden `.pack_src` folder
//!   inside the package folder so the package can be reopened for editing;
//!   `pack.7z` itself is **not** created (no 7-Zip writer in pure Rust).
//!   Legacy `pack.7z` packages are listed and can be deleted; opening one
//!   shows an honest notice.
//! * Loop (63848–64170): description load/save (`$BTSOURCEDESCSAVE` 63950,
//!   `$BTPACKAGEDESCSAVE` 63958), `$BTREMMOD` delete source folder,
//!   `$BTREMPCK` delete package / remove mod from package, `$BTNEWPCK` and
//!   the first `$BTADDPCK` click create a new package (`MODPACKAGESAVE("new_mod")`
//!   asks for the package name with `GETUSERVALUE`), `$BTADDPCK` copies the
//!   selected source mods into the package (overwrite confirm unless
//!   `$COVERWRITE`), `$BTUNPACKPCK` extracts selected staged mods back to
//!   `new_mods` (with overwrite confirm + `PICKUPMODS`), `$BTSAVEPCK` saves,
//!   `$COVERWRITE`/`$CCREATEINFO` sync their flags, `$BTCANCELPCK` /
//!   `$BTJUMPMODMAN` / `Esc` / close ask "Save changes?" when the package is
//!   dirty and remove `Temp\pack7z` ([`ComposerExit::Close`] /
//!   [`ComposerExit::ModManager`]).
//!
//! ## Dialog plumbing
//!
//! Both windows follow the `guid_ui.rs` pattern: a non-blocking core
//! (`open` + `handle_event`) that feeds synthetic or native [`UiEvent`]s and
//! a blocking wrapper (`mod_manager`, `mod_composer`) that disables the
//! parent, pumps messages, treats a parent close as cancel (re-posting
//! `WM_CLOSE`), drops the form and re-enables/foregrounds the parent. Real
//! blocking `YESNO` (`crate::dialogs::yes_no`) and `GETUSERVALUE`
//! (`crate::app::build_prompt`) dialogs are used unless `suppress_dialogs` is
//! set (tests queue answers through `queued_confirm` / `queued_name_input`).
//!
//! ## Deliberate deviations / fixed defects
//!
//! 1. **No 7-Zip (`pack.7z`)**: the original shells out to `7zg.exe`
//!    (`ZIPPACK`/`ZIPUNPACK`, 63616–63625) and `WatchDog.exe compose`.
//!    The port composes packages in-process (`compile_fragments` +
//!    `CompiledMod::write_to_folder_with` + 11 merged language docs), never
//!    starts helper processes, keeps the selected mods in `<package>/.pack_src`
//!    instead of `pack.7z`, and reports an honest notice when a legacy
//!    `pack.7z` package is opened or when "extract package" is used outside a
//!    package. `SHOWPACKAGE` therefore reopens only packages composed by this
//!    port.
//! 2. **`$BTREMPCK` with `..` selected** (64121–64124): the original removed
//!    `Temp\pack7z\..` recursively (i.e. `Temp`!) when ".." was among the
//!    selected rows. The port never deletes `..`.
//! 3. **`BTPACKAGEDESCSAVE` in package mode** (63962–63966): the original
//!    wrote `Temp\pack7z\<selected row>\modtool.desc` while `MODPACKAGESAVE`
//!    copies `Temp\pack7z\modtool.desc`; the port consistently uses the
//!    staging root `Temp\pack7z\modtool.desc` for the package description.
//! 4. **`$BTSAVEPCK` hide/tooltip before creation** (63785–63786): the source
//!    calls `GUICtrlSetTip`/`GUICtrlSetState` before `$BTSAVEPCK` exists, so
//!    the button starts visible without a tooltip (matches the inventory).
//!    The port keeps it visible initially and hides/shows it like the loop.
//! 5. **Hidden description-save buttons** (`$BTSAVEDESCSOURCE` etc., 64502–64513
//!    and 63761–63768): hidden in the original with no show call; the port
//!    reveals the matching save button while the description is loaded so the
//!    save path is reachable. Saving remains available via the button command.
//! 6. **Drag & drop gestures** (`$DRAG_MM_*`/`$DRAG*PCK` + cursor probes,
//!    64580–64611 / 63930–63948): not wired because the native runtime has no
//!    drag tracking. The equivalent buttons (`$BTADDMOD`, `$BTACTIVATEMOD`,
//!    `$BTDEACTIVATEMOD`; `$BTADDPCK`, `$BTUNPACKPCK`) and the tooltip's
//!    "(or double click)" shortcuts are fully implemented: `$LPASSIVE` /
//!    `$LACTIVE` double-click activate/deactivate, `$LSOURCEMOD` double-click
//!    adds as INACTIVE (in the original the generic source-list double-click
//!    ends in the unhandled `$IDDBLCLK = -1`), and the drag-only source →
//!    active copy (3002) / source → passive (3001) / active → passive (3006)
//!    / passive → source (3003) / active → source (3005) / passive → active
//!    (3004) moves are available through
//!    [`ModManDialog::add_selected_active`] (source → active) or the arrow
//!    buttons. In the composer the two drag moves (`2010`, `2011`) are the
//!    `$BTUNPACKPCK` / `$BTADDPCK` buttons.
//! 7. **`REFRESHMODMANLISTS` / `COMPOSERFILLLIST` order**: row order comes
//!    from `ModManager::lists` (case-insensitive sort) plus the real Win32
//!    `LVS_SORTASCENDING` control; the AutoIt composer's template fallback for
//!    folders without `modtool.tag` is replaced by `GETMODTYPE`'s content type
//!    (alien folders therefore show an empty Type column instead of a scanned
//!    XML template).
//! 8. **`FITLABEL`** (64242–64253): `_StringSize` is approximated with a
//!    7 px average glyph width for 10 pt Bookman; the caption trimming rule
//!    (`...` prefix + 4-char steps) and the tooltip update are preserved.
//! 9. **Composer new-package flow**: after a successful name prompt
//!    (`MODPACKAGESAVE("new_mod")`) the port keeps the staged mods in
//!    `Temp\pack7z` (the original 5.5 `WatchDog compose` read `new_mods`),
//!    so the first `$BTADDPCK` copy lands in the new package on the next
//!    `$BTSAVEPCK`; closing asks "Save changes?" when dirty.
//! 10. **Startup**: the original clicks row 0 of both composer lists (which
//!     would immediately open the first existing package via `SHOWPACKAGE`).
//!     The port selects source row 0 (loading its description) and selects
//!     package row `$G_JOIN_PACKAGE_LAST_SEL` without auto-opening it.
//! 11. **Row icons / row colours**: `LVSETIMAGE` bitmaps are painted on the
//!     manager lists (`$LSOURCEMOD`, `$LACTIVE`, `$LPASSIVE`) and composer
//!     lists (`$LSOURCEPCK`, `$LPACKAGES`) through a 16×16 `LVSIL_SMALL`
//!     image list (`listview_enable_icons` + `listview_set_item_icon` /
//!     `listview_set_item_icon_index`) using the bitmap names exposed by
//!     [`ModManDialog::row_icon`] / [`ComposerDialog::row_icon`]. On top of
//!     that generic bitmap, rows whose asset GUID maps to an icon in the
//!     dialog's `IconLibrary` (`<app_dir>/Temp/icons.cache` +
//!     `modgraphics` placeholders, loaded once per dialog from
//!     `ModManager::app_dir`; an empty cache skips all GUID scanning) get a
//!     per-GUID blended icon (`ADDTOIMAGELIST` 43185–43200 /
//!     `_CREATEIMAGELIST` 43201–43254 / `ICONFORID` 44885–44891): the row
//!     GUID is resolved from a `GUID [Name]` folder name (`MODNAMEGUID`,
//!     66940–66947; leading `_`/`-` ModTool/Anno prefixes are stripped) or
//!     from the first `//Standard/GUID` of `assets.xml` (`MODGETGUID`,
//!     64238–64241) that has a mapped icon file; the icon is blended over
//!     `res/icon_empty.bmp` (or a transparent 16×16 fallback when the
//!     resource is missing) with
//!     [`modtool_features::icons::blend_icon_over_base_files`] /
//!     [`modtool_features::icons::blend_icon_rgba`] at 16×16 and cached per
//!     ListView (`GUID -> image index`, like `$ODICTICONLIST`), so duplicate
//!     GUIDs, refills and source-mode switches reuse one image. Rows without
//!     a GUID, without a mapped icon or whose icon fails to decode/blend keep
//!     the generic `lv_mod*.bmp` / `lv_package*.bmp` bitmap. This per-GUID
//!     row icon is an enhancement over F42/F40: the source only used
//!     `$G_LVICONLIST`/`ADDTOIMAGELIST` in the editor pickers
//!     (`UPDATELVICONS` 43104–43121, `CREATEIMAGELIST` 43256–43271), while
//!     `LVSETIMAGE`/`COMPOSERFILLLIST` only set the generic bitmaps.
//!     Deviations: the blend runs at the dialogs' 16×16 `LVSIL_SMALL` size
//!     instead of the picker list's 32×32 and keeps `listview_enable_icons` at
//!     16; icons are blended lazily on first paint instead of a background
//!     `_CREATEIMAGELIST` thread; the source's
//!     `SHOWINFO("re-creating icons...")` (43192) on image-list add failure
//!     is not shown (the row falls back to the generic bitmap instead);
//!     package rows keep `lv_package*.bmp` unless a GUID maps; the icon
//!     dictionary is read from the dialog's app dir (`ModManager::app_dir`),
//!     never the read-only shipped tree, and `ComposerDialog`/
//!     `ModManDialog::open_with_icon_library` allows injecting a synthetic
//!     dictionary. The composer's `$LPACKAGES` row colours (`$COL_RED` old
//!     package, `$COL_BLUE` empty package, `COMPOSERFILLLIST` mode 2) are
//!     painted with `listview_set_row_color` and also exposed via
//!     [`ComposerDialog::row_background`]; colours and icons are applied in
//!     current display order after each refill (all these lists use
//!     `LVS_SORTASCENDING`) and compose independently (a mode-2 package row
//!     with a mapped GUID keeps its colour and gets the blended icon). The
//!     manager lists (`$LSOURCEMOD`/`$LPASSIVE`/`$LACTIVE`), the composer
//!     source list and the staging list have no row colours in the source.
//! 12. **Active copy overwrite** (`IDDBLCLK 3002`): `ModManager::add_mod_from_source`
//!     requires an explicit `overwrite` flag; the port asks "Overwrite existing
//!     mods?" when a destination exists and retries with overwrite on Yes.
//!     Passive deactivation keeps the original no-overwrite `DirMove` semantics
//!     (an existing `-name` folder produces an honest notice).
//! 13. **Help buttons**: `INFOBOX("#modmanager" / "#modcomposer")`
//!     (64688–64689, 63972) opens the in-process native F49 `HtmlPanel`
//!     (`html_ui::show_info_box`); the panel is owned by the dialog, stays
//!     interactive through `handle_event`, and closes on its Close button or
//!     `Esc`. Missing help HTML produces an honest notice (no browser).
//! 14. **`$BTTOGGLEARCHIVE`** has no case in the original loop (dead button);
//!     the port keeps the control and shows an honest notice on click.
//! 15. **`$BTDEACTIVATEMOD`/`$BTACTIVATEMOD`/etc. refresh selection**: the
//!     original selects the moved row; the port selects the row by name in
//!     the refilled list. Checkbox initial states are applied with
//!     `set_checked` because `NativeForm::create` ignores `ControlSpec::checked`.
//! 16. **`DESATURATEGUI_ON/OFF`** (63747/64160/64164 for `CREATEJOINGUI`,
//!     64455/64880/64886 for `CREATEMODMANGUI`): adopted in the blocking
//!     `mod_manager` / `mod_composer` wrappers through the shared `run_modal`
//!     loop with `dialogs::ModalDesaturation::on(parent, resources)` —
//!     `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` (default step `-20`),
//!     gated by the INI `desaturate_value` setting (0 = no-op like 74560),
//!     released on every exit (wire close, parent close, `WM_QUIT`, drop)
//!     before the parent is explicitly re-enabled. Capture failure/blank
//!     capture keeps guard-only mode (`painted() == false`, parent still
//!     disabled/restored). Non-blocking `ModManDialog::open` /
//!     `ComposerDialog::open` do not create a guard. `CREATEEMERGENCYGUI`
//!     (64326) lives in `emergency_ui.rs`, which is outside this module.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SetForegroundWindow, WM_CLOSE};

use modtool_features::icons::{IconLibrary, blend_icon_over_base_files, blend_icon_rgba};
use modtool_features::modmanager::{
    CompatibilityList, ModDeleteReport, ModEntry, ModManager, ModManagerError, ModOrigin,
    UnderscoreReport, get_mod_type, is_sep_mod, list_icon, mod_get_guid, mod_name_guid,
    mod_read_tag, sorter, validate_mod_folder_name,
};
use modtool_features::translation::GameTextDictionary;
use modtool_mods::{
    CompileOptions, CompiledMod, CompiledResource, ModOpsDocument, ModOpsFragment, WriteOptions,
    compile_fragments,
};

use crate::dialogs::{ModalDesaturation, YesNoOptions, yes_no};
use crate::form::{
    Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate, translation_de,
};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::resources::Resources;

/// Inventory form id of `CREATEMODMANGUI`.
pub const FORM_ID_MODMAN: &str = "F42";
/// Inventory form id of `CREATEJOINGUI`.
pub const FORM_ID_COMPOSER: &str = "F40";
/// Source window geometry (64457–64458).
pub const MODMAN_WIDTH: i32 = 1080;
pub const MODMAN_HEIGHT: i32 = 680;
/// Source window geometry (63748–63749).
pub const COMPOSER_WIDTH: i32 = 1000;
pub const COMPOSER_HEIGHT: i32 = 700;

/// `$COL_BACKCOLOR` (38611).
const COL_BACKCOLOR: i32 = 14_340_007;
/// `$COL_RED` (38603).
const COL_RED: i32 = 15_769_760;
/// `$COL_YELLOW` (38609).
const COL_YELLOW: i32 = 15_843_084;
/// `$COL_BLUE` (38606).
const COL_BLUE: i32 = 12_632_319;
/// `$COL_BACK_DARK` (38602).
const COL_BACK_DARK: i32 = 5_712_735;

const BOOKMAN: &str = "Bookman Old Style";
const SHELL: &str = "MS Shell Dlg";
const WINDOW_BG: u32 = 0x00DA_CF_A7;
const MAGENTA_KEY: u32 = 0x00FF_00FF;
const WS_POPUP_STYLE: u32 = 0x8000_0000;
const WS_EX_LAYERED_STYLE: u32 = 0x0008_0000;
const GUI_WS_EX_PARENTDRAG: i32 = 0x0010_0000;
/// `$G_GUI_W` / `$G_GUI_H` of the 1600×692 main shell used for centring.
const MAIN_W: i32 = 1600;
const MAIN_H: i32 = 692;

const VK_ESCAPE: u32 = 0x1B;
/// `NM_CLICK` (`NM_FIRST - 2`).
const NM_CLICK: i32 = -2;
/// `NM_DBLCLK` (`NM_FIRST - 3`).
const NM_DBLCLK: i32 = -3;

/// The eleven language files `WatchDog compose` / `MODPACKAGESAVE` create
/// (C# Compose lines 224–235 / `modtool-tools::watchdog::COMPOSE_LANGUAGES`).
/// Repeated here because `modtool-gui` does not depend on `modtool-tools`.
pub const COMPOSE_LANGUAGES: [&str; 11] = [
    "english",
    "german",
    "french",
    "italian",
    "chinese",
    "japanese",
    "korean",
    "polish",
    "russian",
    "spanish",
    "taiwanese",
];

/// Hidden companion folder inside a composed package that keeps the staged
/// mod folders + `modtool.desc` (port replacement for `pack.7z`, deviation 1).
pub const PACK_SRC_DIR: &str = ".pack_src";

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// English / German pair for a literal AutoIt `GT`/`GUI_TRANSLATE` key.
fn pair(key: &'static str) -> (&'static str, &'static str) {
    (key, translation_de(key).unwrap_or(key))
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Default [`ControlSpec`] template.
fn base_spec(function: &'static str, font: FontSpec) -> ControlSpec {
    ControlSpec {
        instance: "",
        line: 0,
        function,
        kind: Kind::Label,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect: Rect::new(0, 0, 0, 0),
        style_value: -1,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font,
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

fn with_text(mut spec: ControlSpec, key: &'static str) -> ControlSpec {
    let (en, de) = pair(key);
    spec.text_en = en;
    spec.text_de = de;
    spec
}

fn with_tip(mut spec: ControlSpec, key: &'static str) -> ControlSpec {
    let (en, de) = pair(key);
    spec.tooltip_en = en;
    spec.tooltip_de = de;
    spec
}

/// `CREATEBACKGROUND($GUIW, $GUIH, 2)` (67740–67783): border/frame pictures,
/// the `$GUIW - 300` `top_clear.bmp` strip and the `$G_LBAUTHOR` dark panel
/// (`$COL_BACK_DARK`, yellow 12 pt Bookman, `SS_CENTERIMAGE|SS_RIGHT`).
fn background_specs(function: &'static str, width: i32, height: i32) -> Vec<ControlSpec> {
    let shell = base_spec(function, FontSpec::new(8.5, 400, SHELL));
    let pic = |instance: &'static str, line: u32, rect: Rect, image: &'static str| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        exstyle_value: GUI_WS_EX_PARENTDRAG,
        image,
        ..shell
    };
    let mut specs = vec![
        pic(
            "BG-W",
            67741,
            Rect::new(0, 40, 4, height - 40),
            "back_w.bmp",
        ),
        pic(
            "BG-E",
            67742,
            Rect::new(width - 4, 40, 4, height - 40),
            "back_e.bmp",
        ),
        pic(
            "BG-S",
            67743,
            Rect::new(0, height - 4, width, 4),
            "back_s.bmp",
        ),
        pic(
            "BG-SW",
            67744,
            Rect::new(0, height - 16, 16, 16),
            "back_sw.bmp",
        ),
        pic(
            "BG-SE",
            67745,
            Rect::new(width - 16, height - 16, 16, 16),
            "back_se.bmp",
        ),
        pic(
            "BG-TOP",
            67746,
            Rect::new(0, 0, width - 300, 40),
            "top_clear.bmp",
        ),
    ];
    // $G_LBAUTHOR (67779–67782): $GUIW - 750, 550×40, style 514.
    specs.push(ControlSpec {
        instance: "BG-AUTHOR",
        line: 67779,
        kind: Kind::Label,
        var: "$G_LBAUTHOR",
        rect: Rect::new(width - 750, 0, 550, 40),
        style_value: 514,
        fg: COL_YELLOW,
        bg: COL_BACK_DARK,
        font: FontSpec::new(12.0, 400, BOOKMAN),
        ..base_spec(function, FontSpec::new(12.0, 400, BOOKMAN))
    });
    specs
}

fn popup_window(function: &'static str, line: u32, width: i32, height: i32) -> WindowSpec {
    WindowSpec {
        title: "",
        width,
        height,
        style: WS_POPUP_STYLE,
        exstyle: WS_EX_LAYERED_STYLE,
        color_key: MAGENTA_KEY,
        background: WINDOW_BG,
        function,
        source_line: line,
    }
}

fn create_options(parent: HWND, width: i32, height: i32) -> CreateOptions {
    if parent.is_null() {
        CreateOptions {
            position: None,
            owner: None,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        }
    } else {
        CreateOptions {
            position: None,
            owner: Some(parent),
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: Some(((MAIN_W - width) / 2, (MAIN_H - height) / 2)),
        }
    }
}

/// `FITLABEL($CTRL, $TEXT, 320)` caption trimming (64242–64253): while the
/// rendered text is wider than 320 px the first 4 characters are dropped and
/// `"..."` is prepended. `_StringSize` is approximated with 7 px per character
/// for 10 pt Bookman (deviation 8).
pub fn fit_label_text(full: &str) -> String {
    const MAX_PX: usize = 320;
    const CHAR_PX: usize = 7;
    let mut text: Vec<char> = full.chars().collect();
    while text.len() * CHAR_PX > MAX_PX {
        let mut next: Vec<char> = "...".chars().collect();
        let skip = 4.min(text.len());
        next.extend(text.into_iter().skip(skip));
        text = next;
    }
    text.into_iter().collect()
}

/// Square size of the per-row `LVSIL_SMALL` image lists used by the MOD
/// manager, MOD composer and GUID Manager lists (matches the 16×16 shipped
/// `lv_mod.bmp`/`lv_package*.bmp` bitmaps).
pub(crate) const ROW_ICON_SIZE: u32 = 16;

/// Compatibility list (`res/unsupported.guid`) passed to
/// [`IconLibrary::load_modtool_caches`]; a missing or unreadable file behaves
/// like an empty list (no GUID is filtered).
pub(crate) fn icon_compatibility(resources: &Resources) -> CompatibilityList {
    resources
        .res_file("unsupported.guid")
        .and_then(|path| CompatibilityList::load(&path).ok())
        .unwrap_or_default()
}

/// Per-dialog blender and cache for per-GUID ListView row icons.
///
/// Port of the editor pickers' `$G_LVICONLIST`/`$ODICTICONLIST` image-list
/// cache (`CREATEIMAGELIST` 43256–43271, `ADDTOIMAGELIST` 43185–43200,
/// `ICONFORID` 44885–44891) applied to the MOD Manager (F42), MOD Composer
/// (F40) and GUID Manager (F47) lists:
///
/// * The icon dictionary comes from [`IconLibrary::load_modtool_caches`]
///   (`<app_dir>/Temp/icons.cache` + `modgraphics` placeholders), loaded once
///   per dialog by the dialog's `open` (or injected through
///   `open_with_icon_library`). An empty dictionary disables all GUID
///   scanning and blending, so rows keep their generic file icons at zero
///   overhead.
/// * A row's asset GUID is taken from a `GUID [Name]` folder name
///   (`MODNAMEGUID` 66940–66947, with leading `_`/`-` prefixes stripped) or
///   from `//Standard/GUID` values in the mod's `assets.xml` (`MODGETGUID`
///   64238–64241) in document order; the first GUID with a mapped icon file
///   wins. Results are cached per folder path.
/// * The mapped icon is resized and alpha-blended over `res/icon_empty.bmp`
///   at [`ROW_ICON_SIZE`]² (`_GDIBLENDIMAGESGETBITMAP` 43666–43681; the
///   editor picker list uses 32×32, these dialogs keep their existing 16×16
///   `LVSIL_SMALL` image lists) and appended to the ListView's image list
///   once per GUID (`listview_add_item_icon_rgba`).
/// * Image indices are cached per ListView control and GUID
///   (`ADDTOIMAGELIST` replaces `$ODICTICONLIST`), so duplicate GUIDs,
///   refills and source-mode switches reuse one image. Decode/blend failures
///   are cached as `None`, so the row keeps its generic bitmap and a bad
///   icon is not retried on every repaint.
pub(crate) struct GuidIconPainter {
    library: IconLibrary,
    /// Decoded `res/icon_empty.bmp` (or transparent 16×16 fallback), cached
    /// for the fallback RGBA blend path.
    base: Option<RgbaImage>,
    /// Folder path -> resolved GUID (or `None` when no mapped icon exists).
    folder_guids: HashMap<PathBuf, Option<String>>,
    /// ListView hwnd -> GUID -> image index (or `None` when blending or
    /// adding failed).
    list_indices: HashMap<isize, HashMap<String, Option<i32>>>,
}

impl GuidIconPainter {
    /// Wrap an explicit icon dictionary (tests/embedders).
    pub(crate) fn from_library(library: IconLibrary) -> Self {
        Self {
            library,
            base: None,
            folder_guids: HashMap::new(),
            list_indices: HashMap::new(),
        }
    }

    /// True when no GUID→icon mapping is loaded.
    pub(crate) fn is_empty(&self) -> bool {
        self.library.icons_is_empty()
    }

    /// Underlying icon dictionary (`IconLibrary`, `$ODICTICONS`).
    pub(crate) fn library(&self) -> &IconLibrary {
        &self.library
    }

    /// True when `guid` has a mapped icon file in the dictionary.
    fn has_icon(&self, guid: &str) -> bool {
        self.library.icon_path(guid).is_some_and(Path::is_file)
    }

    /// Resolve the representative asset GUID for `folder` (`folder_name` is
    /// the row's column-0 text). Returns the first candidate GUID with a
    /// mapped icon file:
    ///
    /// 1. `GUID [Name]` folder names (`MODNAMEGUID` 66940–66947), trying the
    ///    raw GUID part and the `_`/`-` stripped form (ModTool/Anno prefixes);
    /// 2. `assets.xml` `//Standard/GUID` values (`MODGETGUID` 64238–64241)
    ///    in document order.
    ///
    /// `None` when the library is empty or no GUID maps to an icon file.
    pub(crate) fn resolve_guid(&mut self, folder: &Path, folder_name: &str) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        if let Some(cached) = self.folder_guids.get(folder) {
            return cached.clone();
        }
        let mut resolved: Option<String> = None;
        if let Some(name_guid) = mod_name_guid(folder_name) {
            let raw = name_guid.guid.trim();
            let stripped = raw.trim_start_matches(['_', '-']);
            for candidate in [raw, stripped] {
                if !candidate.is_empty() && self.has_icon(candidate) {
                    resolved = Some(candidate.to_owned());
                    break;
                }
            }
        }
        if resolved.is_none()
            && let Ok(guids) = mod_get_guid(folder)
            && let Some(guid) = guids
                .iter()
                .map(|guid| guid.trim())
                .find(|guid| !guid.is_empty() && self.has_icon(guid))
        {
            resolved = Some(guid.to_owned());
        }
        self.folder_guids
            .insert(folder.to_path_buf(), resolved.clone());
        resolved
    }

    /// Decoded base image for the fallback RGBA blend: `res/icon_empty.bmp`
    /// through [`crate::icon_ui::decode_image`], or a transparent 16×16
    /// placeholder when the resource is missing/undecodable.
    fn ensure_base(&mut self, resources: &Resources) -> &RgbaImage {
        if self.base.is_none() {
            let decoded = resources
                .res_file("icon_empty.bmp")
                .and_then(|path| crate::icon_ui::decode_image(&path).ok());
            let base = decoded.unwrap_or_else(|| {
                RgbaImage::from_pixel(ROW_ICON_SIZE, ROW_ICON_SIZE, Rgba([0, 0, 0, 0]))
            });
            self.base = Some(base);
        }
        self.base.as_ref().expect("base image initialized above")
    }

    /// Decode and blend `icon_path` over the base at [`ROW_ICON_SIZE`]²
    /// (`_GDIBLENDIMAGESGETBITMAP` 43666–43681). Returns `None` when
    /// decoding or blending fails.
    fn blend_icon(&mut self, resources: &Resources, icon_path: &Path) -> Option<RgbaImage> {
        // Preferred: file-level pure-Rust blend of `res/icon_empty.bmp` and
        // the mapped icon (BMP/PNG/DDS) at the list icon size.
        if let Some(base_path) = resources.res_file("icon_empty.bmp")
            && base_path.is_file()
            && let Ok(bytes) =
                blend_icon_over_base_files(&base_path, icon_path, ROW_ICON_SIZE, ROW_ICON_SIZE)
            && let Some(image) = RgbaImage::from_raw(ROW_ICON_SIZE, ROW_ICON_SIZE, bytes)
        {
            return Some(image);
        }
        // Fallback (missing/undecodable base or unsupported PNG variant):
        // decode through `icon_ui::decode_image` (BMP/PNG/JPEG/DDS) and blend
        // the RGBA buffers; a missing `res/icon_empty.bmp` uses a transparent
        // 16×16 base.
        let icon = crate::icon_ui::decode_image(icon_path).ok()?;
        let base = self.ensure_base(resources);
        let bytes = blend_icon_rgba(
            base.as_raw(),
            base.width(),
            base.height(),
            icon.as_raw(),
            icon.width(),
            icon.height(),
            ROW_ICON_SIZE,
            ROW_ICON_SIZE,
        )?;
        RgbaImage::from_raw(ROW_ICON_SIZE, ROW_ICON_SIZE, bytes)
    }

    /// Decode and blend `guid`'s mapped icon over the base at 16×16 without
    /// touching a ListView (`_GDIBLENDIMAGESGETBITMAP` 43666–43681). `None`
    /// when `guid` has no mapped icon or decoding/blending fails.
    pub(crate) fn blended_icon(&mut self, resources: &Resources, guid: &str) -> Option<RgbaImage> {
        let icon_path = self.library.icon_path(guid)?.to_path_buf();
        self.blend_icon(resources, &icon_path)
    }

    /// Ensure `guid`'s blended icon is in the ListView's image list and
    /// return its cached image index (`ADDTOIMAGELIST`, 43185–43200).
    /// `None` when the GUID has no mapped icon, decoding/blending fails or
    /// the ListView cannot accept the image.
    fn icon_index(
        &mut self,
        form: &NativeForm,
        var: &str,
        guid: &str,
        resources: &Resources,
    ) -> Option<i32> {
        let list_key = form.hwnd_by_var(var)? as isize;
        if let Some(cached) = self
            .list_indices
            .get(&list_key)
            .and_then(|map| map.get(guid))
        {
            return *cached;
        }
        let index = self
            .blended_icon(resources, guid)
            .and_then(|image| form.listview_add_item_icon_rgba(var, &image));
        self.list_indices
            .entry(list_key)
            .or_default()
            .insert(guid.to_owned(), index);
        index
    }

    /// Assign `guid`'s blended icon to display row `row` of `var`. Returns
    /// `true` when the icon was assigned through the image list
    /// (`ADDTOIMAGELIST` + `listview_set_item_icon_index`); `false` leaves
    /// the row for the generic file bitmap fallback.
    pub(crate) fn paint_guid_icon(
        &mut self,
        form: &NativeForm,
        var: &str,
        row: usize,
        guid: &str,
        resources: &Resources,
    ) -> bool {
        let Some(index) = self.icon_index(form, var, guid, resources) else {
            return false;
        };
        if form.listview_set_item_icon_index(var, row, index) {
            return true;
        }
        // The image list may have been recreated (indices reset): drop the
        // stale entry so the next paint re-adds the blended image.
        if let Some(hwnd) = form.hwnd_by_var(var)
            && let Some(map) = self.list_indices.get_mut(&(hwnd as isize))
        {
            map.remove(guid);
        }
        false
    }
}

/// Result/row bookkeeping: bitmap name / background colour decided for a
/// ListView row (identified by list variable + column-0 text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowVisual {
    /// ListView control variable (`$LSOURCEMOD`, `$LPASSIVE`, `$LACTIVE`,
    /// `$LSOURCEPCK`, `$LPACKAGES`).
    pub list_var: &'static str,
    /// Column-0 text of the row.
    pub name: String,
    /// Generic bitmap file name (`LVSETIMAGE` / `COMPOSERFILLLIST` image),
    /// painted when no per-GUID blended icon is available.
    pub icon: Option<&'static str>,
    /// Resolved asset GUID whose icon is blended over `res/icon_empty.bmp`
    /// (`None` when the row has no GUID or no mapped icon; the generic
    /// [`Self::icon`] bitmap is painted then).
    pub guid: Option<String>,
    /// Row background colour (`$COL_RED` / `$COL_BLUE` in the composer).
    pub background: Option<u32>,
}

/// Apply the recorded row visuals (background colour and per-row icon) to one
/// ListView in current display order. Because the lists use
/// `LVS_SORTASCENDING`, rows are matched by their column-0 text instead of
/// insertion index; the image list must already be enabled.
///
/// Background colours are painted independently of the icon choice (so
/// composer mode-2 colours compose with a per-GUID blended icon). For the
/// icon, the per-GUID blended image (`ADDTOIMAGELIST` 43185–43200) wins when
/// the row has a mapped GUID; otherwise (or when blending/adding fails) the
/// generic file bitmap is painted.
fn apply_row_visuals(
    form: &NativeForm,
    visuals: &[RowVisual],
    resources: &Resources,
    icons: &mut GuidIconPainter,
    var: &str,
) {
    let count = form.listview_count(var);
    for row in 0..count {
        let name = form.listview_cell(var, row, 0);
        let Some(visual) = visuals
            .iter()
            .find(|visual| visual.list_var == var && visual.name == name)
        else {
            continue;
        };
        if let Some(rgb) = visual.background {
            form.listview_set_row_color(var, row, rgb);
        }
        let mut painted = false;
        if let Some(guid) = visual.guid.as_deref() {
            painted = icons.paint_guid_icon(form, var, row, guid, resources);
        }
        if !painted && let Some(icon) = visual.icon {
            let _ = form.listview_set_item_icon(var, row, icon, resources);
        }
    }
}

/// Non-blocking dialog core used by the blocking modal wrappers.
trait ModalCore {
    type Output;
    fn form_ref(&self) -> &NativeForm;
    fn process_event(&mut self, event: UiEvent) -> bool;
    fn take_result(&mut self) -> Self::Output;
}

/// Blocking modal event loop shared by [`mod_manager`] and [`mod_composer`].
///
/// `desaturate` creates `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)`
/// (64455 / 63747) for the loop's lifetime through
/// [`ModalDesaturation::on`]; the guard is dropped before the explicit
/// parent re-enable below (the fallback when the guard is inactive).
fn run_modal<D: ModalCore>(
    mut dialog: D,
    parent: HWND,
    modal: bool,
    resources: &Resources,
    desaturate: bool,
) -> D::Output {
    let dialog_hwnd = dialog.form_ref().hwnd;
    let has_parent = modal && !parent.is_null();
    let desaturation = if has_parent && desaturate {
        Some(ModalDesaturation::on(parent, resources))
    } else {
        None
    };
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    let mut parent_close = false;
    let mut finished = false;
    while !finished {
        if !pump_messages(15) {
            break; // WM_QUIT
        }
        for event in drain_events() {
            if has_parent && matches!(event, UiEvent::Close { window } if window == parent as isize)
            {
                parent_close = true;
                finished = dialog.process_event(UiEvent::Close {
                    window: dialog_hwnd as isize,
                });
                break;
            }
            if dialog.process_event(event) {
                finished = true;
                break;
            }
        }
        if !finished && !dialog.form_ref().is_alive() {
            break;
        }
    }
    let output = dialog.take_result();
    drop(dialog);
    drop(desaturation);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    output
}

/// Blocking native `GETUSERVALUE` prompt (`crate::app::build_prompt`, 300×110)
/// used for the rename / package-name prompts. Returns `None` on cancel, Esc,
/// close or empty input (the prompt itself keeps open on empty Enter).
fn prompt_text(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    message: &str,
    default: &str,
) -> Option<String> {
    let mut prompt = crate::app::build_prompt(resources, lang, parent, message, default).ok()?;
    let has_parent = !parent.is_null();
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    let mut parent_close = false;
    loop {
        if !pump_messages(15) {
            break;
        }
        for event in drain_events() {
            if has_parent && matches!(event, UiEvent::Close { window } if window == parent as isize)
            {
                parent_close = true;
                prompt.handle_event(UiEvent::Close {
                    window: prompt.form.hwnd as isize,
                });
                break;
            }
            prompt.handle_event(event);
            if prompt.done {
                break;
            }
        }
        if prompt.done || !prompt.form.is_alive() {
            break;
        }
    }
    let accepted = prompt.accepted;
    let value = prompt.value.clone();
    drop(prompt);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    if accepted { Some(value) } else { None }
}

/// Sorted immediate child directory names (case-insensitive).
fn child_dirs_sorted(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// `modtool.desc` contents as the original reads it (`FileReadToArray` + each
/// line followed by `@CRLF`), or `None` when the file does not exist.
fn read_desc_text(folder: &Path) -> Option<String> {
    let bytes = fs::read(folder.join("modtool.desc")).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut out = String::new();
    for line in text.lines() {
        out.push_str(line);
        out.push_str("\r\n");
    }
    Some(out)
}

/// Copy a file (no links) / directory tree, creating `dst`.
fn copy_tree(src: &Path, dst: &Path) -> Result<usize, String> {
    let mut files = 0usize;
    copy_tree_inner(src, dst, &mut files)?;
    Ok(files)
}

fn copy_tree_inner(src: &Path, dst: &Path, files: &mut usize) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|error| format!("create {}: {error}", dst.display()))?;
    let entries = fs::read_dir(src).map_err(|error| format!("read {}: {error}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", src.display()))?;
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue; // never follow links
        }
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_tree_inner(&entry.path(), &target, files)?;
        } else if file_type.is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::copy(entry.path(), &target).map_err(|error| {
                format!(
                    "copy {} -> {}: {error}",
                    entry.path().display(),
                    target.display()
                )
            })?;
            *files += 1;
        }
    }
    Ok(())
}

/// Collected warning lines from package composition.
fn collect_resources(
    dir: &Path,
    relative: &str,
    out: &mut Vec<CompiledResource>,
    warnings: &mut Vec<String>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = format!("{relative}/{name}");
        if file_type.is_dir() {
            collect_resources(&entry.path(), &rel, out, warnings);
        } else if file_type.is_file() {
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            out.push(CompiledResource {
                relative_path: rel,
                source_path: entry.path(),
                size,
            });
        } else {
            warnings.push(format!("compose: skipped link {}", entry.path().display()));
        }
    }
}

// ===========================================================================
// F42 — CREATEMODMANGUI (64454–64892)
// ===========================================================================

/// Exit target of the MOD manager (`$BTCLOSEMODMAN` vs `$BTJUMPCOMPOSER`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModManExit {
    /// `$BTCLOSEMODMAN`, `Esc` or window close (64877–64882).
    Close,
    /// `$BTJUMPCOMPOSER` `<< MOD Composer` (64883–64889): the original
    /// creates `CREATEJOINGUI(GETPARENTGUI())` after closing this window.
    Composer,
}

/// Configuration of one [`ModManDialog`].
#[derive(Debug, Clone)]
pub struct ModManOptions {
    /// Manager rooted at the ModTool `new_mods` / `new_mods_packages` /
    /// `res/BonusMods` / Anno `mods` folders (`ModManager::new(app_dir, anno_dir)`).
    pub manager: ModManager,
    /// Test/automation: do not open blocking YESNO / GETUSERVALUE dialogs;
    /// queue answers through [`ModManDialog::queued_confirm`] /
    /// [`ModManDialog::queued_name_input`].
    pub suppress_dialogs: bool,
}

impl ModManOptions {
    pub fn new(manager: ModManager) -> Self {
        Self {
            manager,
            suppress_dialogs: false,
        }
    }
}

/// The three MOD manager lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModList {
    /// `$LSOURCEMOD` (packages / `new_mods` / bonus mods).
    Source,
    /// `$LPASSIVE` (`<anno>/mods/-*`).
    Passive,
    /// `$LACTIVE` (`<anno>/mods` without leading `-`/`.`).
    Active,
}

impl ModList {
    fn list_var(self) -> &'static str {
        match self {
            ModList::Source => "$LSOURCEMOD",
            ModList::Passive => "$LPASSIVE",
            ModList::Active => "$LACTIVE",
        }
    }

    fn edit_var(self) -> &'static str {
        match self {
            ModList::Source => "$ESOURCEMOD",
            ModList::Passive => "$EPASSIVEMOD",
            ModList::Active => "$EACTIVEMOD",
        }
    }

    fn save_var(self) -> &'static str {
        match self {
            ModList::Source => "$BTSAVEDESCSOURCE",
            ModList::Passive => "$BTSAVEDESCPASSIVE",
            ModList::Active => "$BTSAVEDESCACTIVE",
        }
    }
}

/// Bitmap-button row of [`modman_specs`]: `(instance, line, var, rect,
/// image, tooltip key, hidden)`.
type BitmapButtonSpec = (
    &'static str,
    u32,
    &'static str,
    Rect,
    &'static str,
    &'static str,
    Option<&'static str>,
);

fn modman_specs(
    source_full: &'static str,
    mods_full: &'static str,
    modtool_label: &'static str,
) -> Vec<ControlSpec> {
    let function = "CREATEMODMANGUI";
    let mut specs = background_specs(function, MODMAN_WIDTH, MODMAN_HEIGHT);
    let shell = base_spec(function, FontSpec::new(8.5, 400, SHELL));
    let bookman10 = base_spec(function, FontSpec::new(10.0, 400, BOOKMAN));
    let bookman12 = base_spec(function, FontSpec::new(12.0, 800, BOOKMAN));
    let bookman9 = base_spec(function, FontSpec::new(9.0, 400, BOOKMAN));

    // 64462: second top_clear strip (width = $GUIW - 50).
    specs.push(ControlSpec {
        instance: "F42-TOPCLEAR",
        line: 64462,
        kind: Kind::Pic,
        rect: Rect::new(0, 0, MODMAN_WIDTH - 50, 40),
        exstyle_value: GUI_WS_EX_PARENTDRAG,
        image: "top_clear.bmp",
        ..shell
    });
    // $LBTOP (64463–64466).
    let (lb_en, lb_de) = pair("MOD Manager");
    specs.push(ControlSpec {
        instance: "F42-LBTOP",
        line: 64463,
        kind: Kind::Label,
        var: "$LBTOP",
        text_en: lb_en,
        text_de: lb_de,
        rect: Rect::new(16, 4, MODMAN_WIDTH - 108, 36),
        fg: COL_YELLOW,
        bg: -2,
        font: FontSpec::new(20.0, 800, BOOKMAN),
        ..bookman10
    });
    // $BTHELPMODMAN (64467–64468).
    specs.push(ControlSpec {
        instance: "F42-HELP",
        line: 64467,
        kind: Kind::Button,
        var: "$BTHELPMODMAN",
        rect: Rect::new(1030, 0, 50, 40),
        style_value: 128,
        image: "bt_help.bmp",
        ..shell
    });
    // Action buttons (64472–64513).
    let bitmaps: [BitmapButtonSpec; 13] = [
        (
            "F42-ADDMOD",
            64472,
            "$BTADDMOD",
            Rect::new(344, 250, 28, 28),
            "bt_arr_right_green.bmp",
            "Add mod as INACTIVE (or double click)",
            None,
        ),
        (
            "F42-ACTIVATE",
            64475,
            "$BTACTIVATEMOD",
            Rect::new(704, 180, 28, 28),
            "bt_arr_right_green.bmp",
            "Activate mod (or double click)",
            None,
        ),
        (
            "F42-DEACTIVATE",
            64478,
            "$BTDEACTIVATEMOD",
            Rect::new(704, 320, 28, 28),
            "bt_arr_left_red.bmp",
            "Deactivate mod (or double click)",
            None,
        ),
        (
            "F42-SWITCH",
            64481,
            "$BTSWITCHMOD",
            Rect::new(16, 52, 28, 28),
            "lv_package.bmp",
            "Toggle single mod, packages, and bonus mods",
            None,
        ),
        (
            "F42-RENAME-SOURCE",
            64484,
            "$BTRENAMEMOD",
            Rect::new(275, 52, 28, 28),
            "bt_rename.bmp",
            "Rename selected mod. NO FANCY NAMES, standard chars only!",
            None,
        ),
        (
            "F42-DELETE-SOURCE",
            64487,
            "$BTDELETEMOD",
            Rect::new(311, 52, 28, 28),
            "bt_delete_28.bmp",
            "Delete mod",
            None,
        ),
        (
            "F42-RENAME-PASSIVE",
            64490,
            "$BTRENAMEMODPASSIVE",
            Rect::new(636, 52, 28, 28),
            "bt_rename.bmp",
            "Rename selected mod. NO FANCY NAMES, standard chars only!",
            None,
        ),
        (
            "F42-DELETE-PASSIVE",
            64493,
            "$BTDELETEPASSIVE",
            Rect::new(671, 52, 28, 28),
            "bt_delete_28.bmp",
            "Delete mod",
            None,
        ),
        (
            "F42-RENAME-ACTIVE",
            64496,
            "$BTRENAMEMODACTIVE",
            Rect::new(996, 52, 28, 28),
            "bt_rename.bmp",
            "Rename selected mod. NO FANCY NAMES, standard chars only!",
            None,
        ),
        (
            "F42-DELETE-ACTIVE",
            64499,
            "$BTDELETEACTIVE",
            Rect::new(1031, 52, 28, 28),
            "bt_delete_28.bmp",
            "Delete mod",
            None,
        ),
        (
            "F42-SAVE-DESC-SOURCE",
            64502,
            "$BTSAVEDESCSOURCE",
            Rect::new(311, 503, 28, 28),
            "bt_save.bmp",
            "Save description",
            Some("Save description"),
        ),
        (
            "F42-SAVE-DESC-PASSIVE",
            64506,
            "$BTSAVEDESCPASSIVE",
            Rect::new(671, 503, 28, 28),
            "bt_save.bmp",
            "Save description",
            Some("Save description"),
        ),
        (
            "F42-SAVE-DESC-ACTIVE",
            64510,
            "$BTSAVEDESCACTIVE",
            Rect::new(1031, 503, 28, 28),
            "bt_save.bmp",
            "Save description",
            Some("Save description"),
        ),
    ];
    for (instance, line, var, rect, image, tip_key, hidden) in bitmaps {
        let spec = ControlSpec {
            instance,
            line,
            kind: Kind::Button,
            var,
            rect,
            style_value: 128,
            image,
            visible: hidden.is_none(),
            ..shell
        };
        specs.push(with_tip(spec, tip_key));
    }
    // $LBLMODTOOL (64517–64519): runtime text "ModTool-Packages (1/3)".
    specs.push(ControlSpec {
        instance: "F42-LBLMODTOOL",
        line: 64517,
        kind: Kind::Label,
        var: "$LBLMODTOOL",
        text_en: modtool_label,
        text_de: modtool_label,
        rect: Rect::new(52, 56, 200, 25),
        fg: 128,
        ..bookman12
    });
    // Left column: Description label, $LBLSOURCE, $LSOURCEMOD, $ESOURCEMOD.
    specs.push(with_text(
        ControlSpec {
            instance: "F42-DESC-SOURCE-LABEL",
            line: 64520,
            kind: Kind::Label,
            var: "$LDESC_SOURCE",
            rect: Rect::new(16, 418, 140, 25),
            ..bookman12
        },
        "Description",
    ));
    let (source_fitted_en, source_fitted_de) = (
        leak(fit_label_text(source_full)),
        leak(fit_label_text(source_full)),
    );
    specs.push(ControlSpec {
        instance: "F42-LBLSOURCE",
        line: 64522,
        kind: Kind::Label,
        var: "$LBLSOURCE",
        text_en: source_fitted_en,
        text_de: source_fitted_de,
        rect: Rect::new(16, 88, 323, 24),
        tooltip_en: source_full,
        tooltip_de: source_full,
        ..bookman10
    });
    let (list_header_en, list_header_de) = ("MOD|Origin|Type", "MOD|Origin|Type");
    specs.push(ControlSpec {
        instance: "F42-LSOURCEMOD",
        line: 64523,
        kind: Kind::ListView,
        var: "$LSOURCEMOD",
        text_en: list_header_en,
        text_de: list_header_de,
        rect: Rect::new(16, 112, 323, 300),
        style_value: 25, // LVS_REPORT | LVS_SHOWSELALWAYS | LVS_SORTASCENDING
        fg: 128,
        bg: COL_BACKCOLOR,
        font: FontSpec::new(9.0, 400, BOOKMAN),
        ..bookman9
    });
    specs.push(ControlSpec {
        instance: "F42-ESOURCEMOD",
        line: 64526,
        kind: Kind::Edit,
        var: "$ESOURCEMOD",
        rect: Rect::new(16, 440, 323, 182),
        bg: COL_BACKCOLOR,
        ..bookman10
    });
    // Middle column: Inactive Mods (Anno).
    specs.push(with_text(
        ControlSpec {
            instance: "F42-INACTIVE-LABEL",
            line: 64527,
            kind: Kind::Label,
            var: "$LINACTIVE",
            rect: Rect::new(376, 56, 200, 25),
            fg: 128,
            ..bookman12
        },
        "Inactive Mods (Anno)",
    ));
    let (mods_fitted_en, mods_fitted_de) = (
        leak(fit_label_text(mods_full)),
        leak(fit_label_text(mods_full)),
    );
    specs.push(ControlSpec {
        instance: "F42-LBLPASSIVE",
        line: 64530,
        kind: Kind::Label,
        var: "$LBLPASSIVE",
        text_en: mods_fitted_en,
        text_de: mods_fitted_de,
        rect: Rect::new(376, 88, 323, 24),
        tooltip_en: mods_full,
        tooltip_de: mods_full,
        ..bookman10
    });
    specs.push(ControlSpec {
        instance: "F42-LPASSIVE",
        line: 64531,
        kind: Kind::ListView,
        var: "$LPASSIVE",
        text_en: list_header_en,
        text_de: list_header_de,
        rect: Rect::new(376, 112, 323, 300),
        style_value: 25,
        fg: 8_388_608,
        bg: COL_BACKCOLOR,
        font: FontSpec::new(9.0, 400, BOOKMAN),
        ..bookman9
    });
    specs.push(with_text(
        ControlSpec {
            instance: "F42-DESC-PASSIVE-LABEL",
            line: 64534,
            kind: Kind::Label,
            var: "$LDESC_PASSIVE",
            rect: Rect::new(376, 418, 140, 25),
            ..bookman12
        },
        "Description",
    ));
    specs.push(ControlSpec {
        instance: "F42-EPASSIVEMOD",
        line: 64536,
        kind: Kind::Edit,
        var: "$EPASSIVEMOD",
        rect: Rect::new(376, 440, 323, 182),
        bg: COL_BACKCOLOR,
        ..bookman10
    });
    // Right column: Active Mods (Anno).
    specs.push(with_text(
        ControlSpec {
            instance: "F42-ACTIVE-LABEL",
            line: 64537,
            kind: Kind::Label,
            var: "$LACTIVE_MODS",
            rect: Rect::new(736, 56, 200, 25),
            fg: 128,
            ..bookman12
        },
        "Active Mods (Anno)",
    ));
    let (mods_fitted2_en, mods_fitted2_de) = (
        leak(fit_label_text(mods_full)),
        leak(fit_label_text(mods_full)),
    );
    specs.push(ControlSpec {
        instance: "F42-LBLACTIVE",
        line: 64540,
        kind: Kind::Label,
        var: "$LBLACTIVE",
        text_en: mods_fitted2_en,
        text_de: mods_fitted2_de,
        rect: Rect::new(736, 88, 323, 24),
        tooltip_en: mods_full,
        tooltip_de: mods_full,
        ..bookman10
    });
    specs.push(ControlSpec {
        instance: "F42-LACTIVE",
        line: 64541,
        kind: Kind::ListView,
        var: "$LACTIVE",
        text_en: list_header_en,
        text_de: list_header_de,
        rect: Rect::new(736, 112, 323, 300),
        style_value: 25,
        fg: 32_768,
        bg: COL_BACKCOLOR,
        font: FontSpec::new(9.0, 400, BOOKMAN),
        ..bookman9
    });
    specs.push(with_text(
        ControlSpec {
            instance: "F42-DESC-ACTIVE-LABEL",
            line: 64544,
            kind: Kind::Label,
            var: "$LDESC_ACTIVE",
            rect: Rect::new(736, 418, 140, 25),
            ..bookman12
        },
        "Description",
    ));
    specs.push(ControlSpec {
        instance: "F42-EACTIVEMOD",
        line: 64546,
        kind: Kind::Edit,
        var: "$EACTIVEMOD",
        rect: Rect::new(736, 440, 323, 182),
        bg: COL_BACKCOLOR,
        ..bookman10
    });
    // Bottom buttons (64547–64551).
    specs.push(with_text(
        ControlSpec {
            instance: "F42-CLOSE",
            line: 64547,
            kind: Kind::Button,
            var: "$BTCLOSEMODMAN",
            rect: Rect::new(480, 640, 120, 24),
            bg: COL_BACKCOLOR,
            ..bookman10
        },
        "Close",
    ));
    specs.push(with_text(
        ControlSpec {
            instance: "F42-CLEAR-CACHE",
            line: 64548,
            kind: Kind::Button,
            var: "$M_DEFDELETELOADERCACHE",
            rect: Rect::new(860, 640, 204, 24),
            bg: COL_RED,
            ..bookman10
        },
        "Empty mod loader cache",
    ));
    specs.push(ControlSpec {
        instance: "F42-JUMP-COMPOSER",
        line: 64550,
        kind: Kind::Button,
        var: "$BTJUMPCOMPOSER",
        text_en: "<< MOD Composer",
        text_de: "<< MOD Composer",
        rect: Rect::new(16, 640, 140, 24),
        bg: COL_YELLOW,
        ..bookman10
    });
    specs
}

/// Native F42 MOD manager dialog (64454–64892).
pub struct ModManDialog {
    pub form: NativeForm,
    pub lang: Lang,
    resources: Resources,
    manager: ModManager,
    suppress_dialogs: bool,
    /// Queued answer consumed by the next YESNO confirmation (test hook;
    /// `None` → Yes).
    pub queued_confirm: Option<bool>,
    /// Queued answer consumed by the next `GETUSERVALUE` text prompt (test
    /// hook; `Some("")` means "cancelled").
    pub queued_name_input: Option<String>,
    /// 1 = `$GGPACKAGES` (`ModTool-Packages`), 2 = `$GGTARGET`
    /// (`ModTool-Mods`), 3 = `$APPRES\BonusMods` (`Bonus mods`).
    pub source_mode: u8,
    /// Current `$ROOT` of the source list.
    pub source_root: PathBuf,
    row_visuals: Vec<RowVisual>,
    /// Per-GUID blended ListView icons (`$ODICTICONS` + per-list image index
    /// cache); empty dictionary → generic `LVSETIMAGE` bitmaps only.
    icon_painter: GuidIconPainter,
    /// Last notice / error / confirmation message (source `SHOWINFOMSG`).
    pub last_notice: Option<String>,
    /// Every notice in order.
    pub notices: Vec<String>,
    /// Last YESNO question asked.
    pub last_question: Option<String>,
    /// Last `GETUSERVALUE` prompt requested (`"message [default]"`).
    pub last_prompt: Option<String>,
    /// Result of `UNDERSCOREMODS($G_MODTOOL_FIRST)` run on close (64878/64884).
    pub last_underscore: Option<UnderscoreReport>,
    /// Reports of the `MODDELETE` EditorFiles cleanups during deletes.
    pub delete_reports: Vec<ModDeleteReport>,
    /// In-process `INFOBOX` help panel (`#modmanager`), F49 `html_ui`.
    help_panel: Option<crate::html_ui::HtmlPanel>,
    /// Exit target once `done` is set.
    pub exit: Option<ModManExit>,
    pub done: bool,
}

impl ModManDialog {
    /// Build, fill (`REFRESHMODMANLISTS()` + `(3, $ROOT)`) and show the window.
    ///
    /// The per-GUID icon dictionary is loaded once from the manager's app
    /// directory (`<app_dir>/Temp/icons.cache` via
    /// [`IconLibrary::load_modtool_caches`]); when the cache is missing the
    /// dictionary is empty and every row keeps its generic `LVSETIMAGE`
    /// bitmap.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: ModManOptions,
    ) -> Result<Self, String> {
        let library = IconLibrary::load_modtool_caches(
            &options.manager.app_dir,
            &icon_compatibility(resources),
        );
        Self::open_with_icon_library(resources, lang, parent, options, library)
    }

    /// [`Self::open`] with an explicit per-GUID icon dictionary
    /// (tests/embedders; `open` loads it from
    /// `options.manager.app_dir/Temp/icons.cache`).
    pub fn open_with_icon_library(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: ModManOptions,
        icon_library: IconLibrary,
    ) -> Result<Self, String> {
        let manager = options.manager;
        let source_root = manager.packages_dir.clone();
        let mods_text = manager.mods_dir().display().to_string();
        let source_text = source_root.display().to_string();
        let modtool_label = leak(format!("{} (1/3)", translate(lang, "ModTool-Packages")));
        let source_full = leak(source_text);
        let mods_full = leak(mods_text);
        let specs = modman_specs(source_full, mods_full, modtool_label);
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = popup_window("CREATEMODMANGUI", 64460, MODMAN_WIDTH, MODMAN_HEIGHT);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, MODMAN_WIDTH, MODMAN_HEIGHT),
        )?;
        // Column widths (64561–64566) and 16×16 row-icon image lists.
        for var in ["$LSOURCEMOD", "$LACTIVE", "$LPASSIVE"] {
            form.listview_set_column_width(var, 0, 150);
            form.listview_set_column_width(var, 1, 62);
            form.listview_enable_icons(var, 16);
        }
        let mut dialog = Self {
            form,
            lang,
            resources: resources.clone(),
            manager,
            suppress_dialogs: options.suppress_dialogs,
            queued_confirm: None,
            queued_name_input: None,
            source_mode: 1,
            source_root,
            row_visuals: Vec::new(),
            icon_painter: GuidIconPainter::from_library(icon_library),
            last_notice: None,
            notices: Vec::new(),
            last_question: None,
            last_prompt: None,
            last_underscore: None,
            delete_reports: Vec::new(),
            help_panel: None,
            exit: None,
            done: false,
        };
        dialog.refresh_lists(0);
        dialog.refresh_lists(3);
        dialog.form.show();
        Ok(dialog)
    }

    /// Per-GUID icon dictionary in use (`$ODICTICONS`; empty when the app
    /// directory has no `Temp/icons.cache`).
    pub fn icon_library(&self) -> &IconLibrary {
        self.icon_painter.library()
    }

    fn notice(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.last_notice = Some(message.clone());
        self.notices.push(message);
    }

    fn fit_label(&self, var: &str, full: &str) {
        self.form.set_text(var, &fit_label_text(full));
        self.form.update_tip(var, full);
    }

    fn fill_mod_list(&mut self, var: &'static str, entries: &[ModEntry]) {
        self.form.listview_clear(var);
        self.row_visuals.retain(|visual| visual.list_var != var);
        let base_dir = match var {
            "$LACTIVE" | "$LPASSIVE" => self.manager.mods_dir(),
            _ => self.source_root.clone(),
        };
        for entry in entries {
            let cells = [
                entry.folder_name.clone(),
                entry.info.origin.as_str().to_owned(),
                entry.info.content_type.clone(),
            ];
            self.form.listview_add_row(var, &cells);
            // Per-GUID blended icon (`ADDTOIMAGELIST` 43185–43200) when the
            // dialog's dictionary maps one of the mod's GUIDs; otherwise the
            // generic `LVSETIMAGE` bitmap stays.
            let guid = if self.icon_painter.is_empty() {
                None
            } else {
                let folder = base_dir.join(&entry.folder_name);
                self.icon_painter.resolve_guid(&folder, &entry.folder_name)
            };
            self.row_visuals.push(RowVisual {
                list_var: var,
                name: entry.folder_name.clone(),
                icon: Some(list_icon(&entry.info).bitmap()),
                guid,
                background: None,
            });
        }
        apply_row_visuals(
            &self.form,
            &self.row_visuals,
            &self.resources,
            &mut self.icon_painter,
            var,
        );
    }

    /// `REFRESHMODMANLISTS($MODE, $ROOT)` (64187–64237): mode 0 = active +
    /// passive, 1 = active, 2 = passive, 3 = source list of `self.source_root`.
    pub fn refresh_lists(&mut self, mode: u8) {
        let lists = self.manager.lists(mode, Some(&self.source_root));
        if (mode == 0 || mode == 1) && lists.active.is_some() {
            self.fill_mod_list("$LACTIVE", lists.active.as_deref().unwrap_or(&[]));
        }
        if (mode == 0 || mode == 2) && lists.passive.is_some() {
            self.fill_mod_list("$LPASSIVE", lists.passive.as_deref().unwrap_or(&[]));
        }
        if mode == 3 && lists.source.is_some() {
            self.fill_mod_list("$LSOURCEMOD", lists.source.as_deref().unwrap_or(&[]));
        }
    }

    /// Generic bitmap name decided for a row (`LVSETIMAGE` 64171–64185);
    /// this bitmap is painted when no per-GUID blended icon is available.
    pub fn row_icon(&self, list_var: &str, row: usize) -> Option<&'static str> {
        let name = self.form.listview_cell(list_var, row, 0);
        self.row_visuals
            .iter()
            .find(|visual| visual.list_var == list_var && visual.name == name)
            .and_then(|visual| visual.icon)
    }

    /// Asset GUID resolved for a row's per-GUID blended icon
    /// (`MODGETGUID` / `MODNAMEGUID`), or `None` when the row has no GUID or
    /// no mapped icon in the dialog's dictionary.
    pub fn row_guid(&self, list_var: &str, row: usize) -> Option<&str> {
        let name = self.form.listview_cell(list_var, row, 0);
        self.row_visuals
            .iter()
            .find(|visual| visual.list_var == list_var && visual.name == name)
            .and_then(|visual| visual.guid.as_deref())
    }

    /// Selected column-0 names of one list.
    pub fn selected_names(&self, list: ModList) -> Vec<String> {
        let var = list.list_var();
        self.form
            .listview_selected_rows(var)
            .into_iter()
            .map(|row| self.form.listview_cell(var, row, 0))
            .filter(|name| !name.is_empty())
            .collect()
    }

    fn base_dir_for(&self, list: ModList) -> PathBuf {
        match list {
            ModList::Source => self.source_root.clone(),
            ModList::Passive | ModList::Active => self.manager.mods_dir(),
        }
    }

    fn select_row_by_name(&self, var: &str, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        let row = (0..self.form.listview_count(var))
            .find(|row| self.form.listview_cell(var, *row, 0) == name)?;
        self.form.listview_select(var, row);
        Some(row)
    }

    fn ask_confirm(&mut self, question: &str) -> bool {
        self.last_question = Some(question.to_owned());
        if self.suppress_dialogs {
            return self.queued_confirm.take().unwrap_or(true);
        }
        yes_no(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &YesNoOptions {
                text: question,
                mode: 1,
                ..YesNoOptions::default()
            },
        )
        .is_yes()
    }

    fn ask_text(&mut self, message: &str, default: &str) -> Option<String> {
        self.last_prompt = Some(format!("{message} [{default}]"));
        if self.suppress_dialogs {
            return self.queued_name_input.take();
        }
        prompt_text(self.form.hwnd, self.lang, &self.resources, message, default)
    }

    fn open_help(&mut self, anchor: &str) {
        if let Err(error) = crate::html_ui::show_info_box(
            &mut self.help_panel,
            &self.resources,
            self.lang,
            anchor,
            self.form.hwnd,
        ) {
            self.notice(format!("Help requested: {anchor} ({error})"));
        }
    }

    /// Active native `INFOBOX` help panel (F49), when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// `$BTSWITCHMOD` / `$LBLMODTOOL` (64771–64786): cycle packages → mods →
    /// bonus mods → packages.
    pub fn switch_source_mode(&mut self) {
        let (mode, root, label_key, suffix, icon) = match self.source_mode {
            1 => (
                2,
                self.manager.new_mods_dir.clone(),
                "ModTool-Mods",
                " (2/3)",
                "lv_mod.bmp",
            ),
            2 => (
                3,
                self.manager.bonus_mods_dir.clone(),
                "Bonus mods",
                " (3/3)",
                "lv_mod_bonus.bmp",
            ),
            _ => (
                1,
                self.manager.packages_dir.clone(),
                "ModTool-Packages",
                " (1/3)",
                "lv_package.bmp",
            ),
        };
        self.source_mode = mode;
        self.source_root = root;
        let label = format!("{}{suffix}", translate(self.lang, label_key));
        self.form.set_text("$LBLMODTOOL", &label);
        self.form.set_image("$BTSWITCHMOD", &self.resources, icon);
        let root_text = self.source_root.display().to_string();
        self.fit_label("$LBLSOURCE", &root_text);
        self.refresh_lists(3);
    }

    /// Click / double-click handler for `IDDBLCLK = 11|12|13`
    /// (64623–64654): loads `modtool.desc` into the matching description edit
    /// and reveals the (hidden in the original) save button.
    pub fn load_description(&mut self, list: ModList) {
        let var = list.list_var();
        let Some(row) = self.form.listview_selected(var) else {
            return;
        };
        let name = self.form.listview_cell(var, row, 0);
        if name.is_empty() {
            return;
        }
        let base = self.base_dir_for(list);
        let text = self
            .manager
            .read_description(&base, &name)
            .ok()
            .flatten()
            .unwrap_or_default();
        self.form.set_text(list.edit_var(), &text);
        self.form.set_visible_var(list.save_var(), true);
    }

    /// `$BTSAVEDESCSOURCE/PASSIVE/ACTIVE` (64661–64687): writes `modtool.desc`
    /// of the first selected row.
    pub fn save_description(&mut self, list: ModList) {
        let var = list.list_var();
        let Some(row) = self.form.listview_selected(var) else {
            return;
        };
        let name = self.form.listview_cell(var, row, 0);
        if name.is_empty() {
            return;
        }
        let base = self.base_dir_for(list);
        let text = self.form.text(list.edit_var());
        if let Err(error) = self.manager.save_description(&base, &name, &text) {
            self.notice(error.to_string());
        }
    }

    /// `$BTRENAMEMOD` / `PASSIVE` / `ACTIVE` (64690–64721).
    pub fn rename_selected(&mut self, list: ModList) {
        let var = list.list_var();
        let Some(row) = self.form.listview_selected(var) else {
            return;
        };
        let source = self.form.listview_cell(var, row, 0);
        if source.is_empty() {
            return;
        }
        let default = if list == ModList::Passive {
            source.strip_prefix('-').unwrap_or(&source).to_owned()
        } else {
            source.clone()
        };
        let Some(input) = self.ask_text("MOD Name", &default) else {
            return;
        };
        if input.is_empty() {
            return;
        }
        let new_name = if list == ModList::Passive {
            format!("-{input}")
        } else {
            input
        };
        if new_name == source {
            self.form.listview_set_cell(var, row, 0, &new_name);
            return;
        }
        let base = self.base_dir_for(list);
        match self.manager.rename_mod(&base, &source, &new_name) {
            Ok(_) => {
                self.form.listview_set_cell(var, row, 0, &new_name);
            }
            Err(_) => {
                let message = format!("{}: {new_name}", translate(self.lang, "Illegal name"));
                self.notice(message);
            }
        }
    }

    /// `$BTDELETEMOD` / `PASSIVE` / `ACTIVE` (64722–64770).
    pub fn delete_selected(&mut self, list: ModList) {
        let var = list.list_var();
        let rows = self.form.listview_selected_rows(var);
        if rows.is_empty() {
            return;
        }
        if !self.ask_confirm(&translate(self.lang, "Really DELETE this folder?")) {
            return;
        }
        self.notice(translate(self.lang, "deleting..."));
        let base = self.base_dir_for(list);
        for row in &rows {
            let name = self.form.listview_cell(var, *row, 0);
            if name.is_empty() {
                continue;
            }
            // Source list (mods / bonus mods): remove the EditorFiles
            // `_MOD].xml` wrappers of every asset GUID first (64748–64756).
            if list == ModList::Source && self.source_mode != 1 {
                if let Ok(guids) = mod_get_guid(&base.join(&name)) {
                    for guid in guids {
                        match self.manager.delete_guid(&guid, false) {
                            Ok(report) => {
                                if !report.deleted_editor_files.is_empty() {
                                    self.delete_reports.push(report);
                                }
                            }
                            Err(error) => self.notice(error.to_string()),
                        }
                    }
                }
            }
            if let Err(error) = self.manager.delete_mod_folder(&base, &name) {
                self.notice(error.to_string());
            }
        }
        match list {
            ModList::Source => self.refresh_lists(3),
            ModList::Passive => self.refresh_lists(2),
            ModList::Active => self.refresh_lists(0),
        }
        self.form.set_text(list.edit_var(), "");
        self.notice(translate(self.lang, "Success."));
    }

    /// `$BTADDMOD` (64787–64810): copy selected source mods to `<anno>/mods`
    /// as INACTIVE (`-` prefixed) folders.
    pub fn add_selected_inactive(&mut self) {
        let names = self.selected_names(ModList::Source);
        if names.is_empty() {
            return;
        }
        let root = self.source_root.clone();
        let mut last = String::new();
        for name in &names {
            match self.manager.add_mod_from_source(&root, name, false, false) {
                Ok(outcome) => {
                    last = outcome
                        .destination
                        .file_name()
                        .map(|value| value.to_string_lossy().into_owned())
                        .unwrap_or_default();
                }
                Err(error) => self.notice(error.to_string()),
            }
        }
        self.refresh_lists(2);
        self.select_row_by_name("$LPASSIVE", &last);
    }

    /// Source → active copy (`IDDBLCLK = 3002`, 64811–64844): copy the
    /// selected source mods to `<anno>/mods` as ACTIVE folders. This is the
    /// drag source-list → active-list gesture in the original (not wired to
    /// mouse events, deviation 6). Existing destinations ask
    /// `Overwrite existing mods?` once (deviation 12).
    pub fn add_selected_active(&mut self) {
        let names = self.selected_names(ModList::Source);
        if names.is_empty() {
            return;
        }
        let root = self.source_root.clone();
        let mut last = String::new();
        let mut conflicts: Vec<String> = Vec::new();
        for name in &names {
            match self.manager.add_mod_from_source(&root, name, true, false) {
                Ok(outcome) => {
                    last = outcome
                        .destination
                        .file_name()
                        .map(|value| value.to_string_lossy().into_owned())
                        .unwrap_or_default();
                }
                Err(ModManagerError::DestinationExists(_)) => conflicts.push(name.clone()),
                Err(error) => self.notice(error.to_string()),
            }
        }
        if !conflicts.is_empty()
            && self.ask_confirm(&translate(self.lang, "Overwrite existing mods?"))
        {
            for name in &conflicts {
                match self.manager.add_mod_from_source(&root, name, true, true) {
                    Ok(outcome) => {
                        last = outcome
                            .destination
                            .file_name()
                            .map(|value| value.to_string_lossy().into_owned())
                            .unwrap_or_default();
                    }
                    Err(error) => self.notice(error.to_string()),
                }
            }
        }
        self.refresh_lists(0);
        self.select_row_by_name("$LACTIVE", &last);
    }

    /// `$BTACTIVATEMOD` / `$LPASSIVE` double-click (64849–64862).
    pub fn activate_selected(&mut self) {
        let names = self.selected_names(ModList::Passive);
        if names.is_empty() {
            return;
        }
        let mut last = String::new();
        for name in &names {
            match self.manager.set_mod_active(name, true, true) {
                Ok(outcome) => {
                    last = outcome
                        .to
                        .file_name()
                        .map(|value| value.to_string_lossy().into_owned())
                        .unwrap_or_default();
                }
                Err(error) => self.notice(error.to_string()),
            }
        }
        self.refresh_lists(0);
        self.select_row_by_name("$LACTIVE", &last);
    }

    /// `$BTDEACTIVATEMOD` / `$LACTIVE` double-click (64863–64876).
    pub fn deactivate_selected(&mut self) {
        let names = self.selected_names(ModList::Active);
        if names.is_empty() {
            return;
        }
        let mut last = String::new();
        for name in &names {
            match self.manager.set_mod_active(name, false, false) {
                Ok(outcome) => {
                    last = outcome
                        .to
                        .file_name()
                        .map(|value| value.to_string_lossy().into_owned())
                        .unwrap_or_default();
                }
                Err(error) => self.notice(error.to_string()),
            }
        }
        self.refresh_lists(0);
        self.select_row_by_name("$LPASSIVE", &last);
    }

    /// `$M_DEFDELETELOADERCACHE` (64658–64660).
    pub fn clear_loader_cache(&mut self) {
        match self.manager.clear_loader_cache() {
            Ok(_) => self.notice(translate(self.lang, "Success.")),
            Err(error) => self.notice(error.to_string()),
        }
    }

    fn finish(&mut self, exit: ModManExit) {
        crate::html_ui::close_info_box(&mut self.help_panel);
        // 64878 / 64884: UNDERSCOREMODS($G_MODTOOL_FIRST) before closing.
        match self.manager.underscore(false) {
            Ok(report) => self.last_underscore = Some(report),
            Err(error) => self.notice(error.to_string()),
        }
        self.exit = Some(exit);
        self.done = true;
    }

    /// Feed one UI event to the dialog. Returns `true` when the window closes.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if crate::html_ui::dispatch_info_box(&mut self.help_panel, event) {
            return false;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.finish(ModManExit::Close);
                true
            }
            UiEvent::Key { vk, .. } => {
                if vk == VK_ESCAPE {
                    self.finish(ModManExit::Close);
                    true
                } else {
                    false
                }
            }
            UiEvent::Command { window, id, .. } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$M_DEFDELETELOADERCACHE" => self.clear_loader_cache(),
                    "$BTSAVEDESCSOURCE" => self.save_description(ModList::Source),
                    "$BTSAVEDESCPASSIVE" => self.save_description(ModList::Passive),
                    "$BTSAVEDESCACTIVE" => self.save_description(ModList::Active),
                    "$BTHELPMODMAN" => self.open_help("#modmanager"),
                    "$BTRENAMEMOD" => self.rename_selected(ModList::Source),
                    "$BTRENAMEMODPASSIVE" => self.rename_selected(ModList::Passive),
                    "$BTRENAMEMODACTIVE" => self.rename_selected(ModList::Active),
                    "$BTDELETEMOD" => self.delete_selected(ModList::Source),
                    "$BTDELETEPASSIVE" => self.delete_selected(ModList::Passive),
                    "$BTDELETEACTIVE" => self.delete_selected(ModList::Active),
                    "$BTSWITCHMOD" | "$LBLMODTOOL" => self.switch_source_mode(),
                    "$BTADDMOD" => self.add_selected_inactive(),
                    "$BTACTIVATEMOD" => self.activate_selected(),
                    "$BTDEACTIVATEMOD" => self.deactivate_selected(),
                    "$BTCLOSEMODMAN" => {
                        self.finish(ModManExit::Close);
                        return true;
                    }
                    "$BTJUMPCOMPOSER" => {
                        self.finish(ModManExit::Composer);
                        return true;
                    }
                    _ => {}
                }
                false
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match (var, code as i32) {
                    ("$LSOURCEMOD", NM_CLICK) => self.load_description(ModList::Source),
                    ("$LPASSIVE", NM_CLICK) => self.load_description(ModList::Passive),
                    ("$LACTIVE", NM_CLICK) => self.load_description(ModList::Active),
                    // "(or double click)" tooltips (64474/64477/64480).
                    ("$LSOURCEMOD", NM_DBLCLK) => self.add_selected_inactive(),
                    ("$LPASSIVE", NM_DBLCLK) => self.activate_selected(),
                    ("$LACTIVE", NM_DBLCLK) => self.deactivate_selected(),
                    _ => {}
                }
                false
            }
            _ => false,
        }
    }
}

impl ModalCore for ModManDialog {
    type Output = Option<ModManExit>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<ModManExit> {
        self.exit
    }
}

/// Blocking MOD manager (`CREATEMODMANGUI`, 64454–64892): returns the exit
/// target chosen (`Close` or `Composer`), `None` when the window could not be
/// created. `modtool_first` comes from `options.manager.modtool_first`.
pub fn mod_manager(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: ModManOptions,
) -> Option<ModManExit> {
    let dialog = ModManDialog::open(resources, lang, parent, options).ok()?;
    run_modal(dialog, parent, true, resources, true)
}

// ===========================================================================
// F40 — CREATEJOINGUI (63742–64170)
// ===========================================================================

/// Exit target of the MOD composer (`$BTCANCELPCK` vs `$BTJUMPMODMAN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposerExit {
    /// `$BTCANCELPCK`, `Esc` or window close (64163–64166).
    Close,
    /// `$BTJUMPMODMAN` `MOD Manager >>` (64159–64162): the original closes
    /// this window and creates `CREATEMODMANGUI(GETPARENTGUI())`.
    ModManager,
}

/// Configuration of one [`ComposerDialog`].
#[derive(Debug, Clone)]
pub struct ComposerOptions {
    /// Manager rooted at ModTool `app_dir` and Anno `anno_dir`
    /// (`new_mods`, `new_mods_packages`, `Temp`).
    pub manager: ModManager,
    /// Initial `$G_OVERWRITE_PCK` (default 0, 38565) — `$COVERWRITE` state.
    pub overwrite_package: bool,
    /// Initial `$G_PACKAGE_CREATE_INFO` (default 1, 39697) — `$CCREATEINFO`.
    pub create_info: bool,
    /// Test/automation: do not open blocking YESNO / GETUSERVALUE dialogs.
    pub suppress_dialogs: bool,
}

impl ComposerOptions {
    /// Defaults matching the AutoIt globals (`overwrite = false`,
    /// `create_info = true`).
    pub fn new(manager: ModManager) -> Self {
        Self {
            manager,
            overwrite_package: false,
            create_info: true,
            suppress_dialogs: false,
        }
    }
}

/// Result of one `MODPACKAGESAVE` composition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSaveReport {
    /// Package folder name under `new_mods_packages`.
    pub package_name: String,
    /// Target package folder.
    pub package_dir: PathBuf,
    /// Mod folders composed into the package (list order, without `..`).
    pub mods: Vec<String>,
    /// `<ModOp>` operations in the merged `assets.xml`.
    pub assets_modops: usize,
    /// Total `<ModOp>` operations across the eleven `texts_<lang>.xml` files.
    pub language_modops: usize,
    /// Non-`config` `data` folders copied from the staged mods.
    pub data_dirs_copied: usize,
    /// Files copied from the staged mods (resources).
    pub files_copied: usize,
    /// Non-fatal notes (Anno 1800 ModOps lint, malformed language files, …).
    pub warnings: Vec<String>,
    /// A previous package folder was replaced.
    pub overwritten: bool,
    /// `modtool.desc` was generated from `package_info.txt` (`$CCREATEINFO`).
    pub desc_from_info: bool,
}

fn composer_specs() -> Vec<ControlSpec> {
    let function = "CREATEJOINGUI";
    let mut specs = background_specs(function, COMPOSER_WIDTH, COMPOSER_HEIGHT);
    let shell = base_spec(function, FontSpec::new(8.5, 400, SHELL));
    let bookman10 = base_spec(function, FontSpec::new(10.0, 400, BOOKMAN));
    let bookman12 = base_spec(function, FontSpec::new(12.0, 800, BOOKMAN));

    // 63754: second top_clear strip ($GUIW - 50 = 950).
    specs.push(ControlSpec {
        instance: "F40-TOPCLEAR",
        line: 63754,
        kind: Kind::Pic,
        rect: Rect::new(0, 0, COMPOSER_WIDTH - 50, 40),
        exstyle_value: GUI_WS_EX_PARENTDRAG,
        image: "top_clear.bmp",
        ..shell
    });
    // $LBTOP (63755–63758).
    let (lb_en, lb_de) = pair("MOD Composer");
    specs.push(ControlSpec {
        instance: "F40-LBTOP",
        line: 63755,
        kind: Kind::Label,
        var: "$LBTOP",
        text_en: lb_en,
        text_de: lb_de,
        rect: Rect::new(16, 4, COMPOSER_WIDTH - 108, 36),
        fg: COL_YELLOW,
        bg: -2,
        font: FontSpec::new(20.0, 800, BOOKMAN),
        ..bookman10
    });
    // $BTHELPJOIN (63759–63760).
    specs.push(ControlSpec {
        instance: "F40-HELP",
        line: 63759,
        kind: Kind::Button,
        var: "$BTHELPJOIN",
        rect: Rect::new(950, 0, 50, 40),
        style_value: 128,
        image: "bt_help.bmp",
        ..shell
    });
    // $BTSOURCEDESCSAVE / $BTPACKAGEDESCSAVE (63761–63768): hidden.
    for (instance, line, var, x) in [
        ("F40-SAVE-DESC-SOURCE", 63761, "$BTSOURCEDESCSAVE", 311),
        ("F40-SAVE-DESC-PACKAGE", 63763, "$BTPACKAGEDESCSAVE", 671),
    ] {
        specs.push(with_tip(
            ControlSpec {
                instance,
                line,
                kind: Kind::Button,
                var,
                rect: Rect::new(x, 430, 28, 28),
                style_value: 128,
                image: "bt_save.bmp",
                visible: false,
                ..shell
            },
            "Save description",
        ));
    }
    // Column headings (63769–63774).
    specs.push(with_text(
        ControlSpec {
            instance: "F40-LBL-SOURCE",
            line: 63769,
            kind: Kind::Label,
            var: "$LBCOMPOSERSOURCE",
            rect: Rect::new(46, 56, 160, 25),
            fg: 128,
            ..bookman12
        },
        "Available mods",
    ));
    specs.push(with_text(
        ControlSpec {
            instance: "F40-LBL-PACKAGES",
            line: 63772,
            kind: Kind::Label,
            var: "$LPACKAGES_LABEL",
            rect: Rect::new(516, 56, 200, 25),
            fg: 128,
            ..bookman12
        },
        "MOD packages",
    ));
    // $BTREMMOD (63775–63777).
    specs.push(with_tip(
        ControlSpec {
            instance: "F40-REM-MOD",
            line: 63775,
            kind: Kind::Button,
            var: "$BTREMMOD",
            text_en: "X",
            text_de: "X",
            rect: Rect::new(455, 54, 24, 24),
            style_value: 128,
            image: "bt_delete.bmp",
            ..shell
        },
        "Delete mod",
    ));
    // $COVERWRITE (63778–63779).
    specs.push(with_tip(
        with_text(
            ControlSpec {
                instance: "F40-COVERWRITE",
                line: 63778,
                kind: Kind::Checkbox,
                var: "$COVERWRITE",
                rect: Rect::new(279, 424, 200, 24),
                style_value: 544, // BS_RIGHTBUTTON | BS_RIGHT
                ..shell
            },
            "Auto-overwrite",
        ),
        "Auto overwrite existing mods in a package",
    ));
    // $CCREATEINFO (63780–63781).
    specs.push(with_tip(
        with_text(
            ControlSpec {
                instance: "F40-CREATEINFO",
                line: 63780,
                kind: Kind::Checkbox,
                var: "$CCREATEINFO",
                rect: Rect::new(779, 424, 200, 24),
                style_value: 544,
                ..shell
            },
            "Create info",
        ),
        "Generate description text",
    ));
    // $BTTOGGLEARCHIVE (63782–63784): dead in 5.5 (no event case).
    specs.push(with_tip(
        ControlSpec {
            instance: "F40-TOGGLE",
            line: 63782,
            kind: Kind::Button,
            var: "$BTTOGGLEARCHIVE",
            text_en: "X",
            text_de: "X",
            rect: Rect::new(16, 54, 24, 24),
            style_value: 128,
            image: "lv_mod.bmp",
            ..shell
        },
        "Toggle archived <> active mods",
    ));
    // $BTSAVEPCK (63787–63788): visible initially (deviation 4).
    specs.push(ControlSpec {
        instance: "F40-SAVE-PCK",
        line: 63787,
        kind: Kind::Button,
        var: "$BTSAVEPCK",
        text_en: "X",
        text_de: "X",
        rect: Rect::new(895, 54, 24, 24),
        style_value: 128,
        image: "bt_save.bmp",
        ..shell
    });
    // $BTREMPCK (63789–63792).
    specs.push(with_tip(
        ControlSpec {
            instance: "F40-REM-PCK",
            line: 63789,
            kind: Kind::Button,
            var: "$BTREMPCK",
            text_en: "X",
            text_de: "X",
            rect: Rect::new(955, 54, 24, 24),
            style_value: 128,
            image: "bt_delete.bmp",
            ..shell
        },
        "Delete package",
    ));
    // $BTNEWPCK (63793–63795).
    specs.push(with_tip(
        ControlSpec {
            instance: "F40-NEW-PCK",
            line: 63793,
            kind: Kind::Button,
            var: "$BTNEWPCK",
            text_en: "X",
            text_de: "X",
            rect: Rect::new(925, 54, 24, 24),
            style_value: 128,
            image: "bt_clear.bmp",
            ..shell
        },
        "New package",
    ));
    // $BTADDPCK (63796–63799): hidden.
    specs.push(with_tip(
        ControlSpec {
            instance: "F40-ADD-PCK",
            line: 63796,
            kind: Kind::Button,
            var: "$BTADDPCK",
            text_en: ">",
            text_de: ">",
            rect: Rect::new(487, 200, 26, 25),
            style_value: 128,
            image: "bt_add_pck.bmp",
            visible: false,
            ..shell
        },
        "Add MOD to package",
    ));
    // $BTUNPACKPCK (63800–63803): hidden.
    specs.push(with_tip(
        ControlSpec {
            instance: "F40-UNPACK",
            line: 63800,
            kind: Kind::Button,
            var: "$BTUNPACKPCK",
            text_en: "<",
            text_de: "<",
            rect: Rect::new(487, 240, 26, 25),
            style_value: 128,
            image: "bt_unpack.bmp",
            visible: false,
            ..shell
        },
        "Unpack mod package.",
    ));
    // $LSOURCEPCK / $LPACKAGES (63807–63808): MOD|Type|Content.
    for (instance, line, var, x) in [
        ("F40-LSOURCEPCK", 63807, "$LSOURCEPCK", 16),
        ("F40-LPACKAGES", 63808, "$LPACKAGES", 516),
    ] {
        specs.push(ControlSpec {
            instance,
            line,
            kind: Kind::ListView,
            var,
            text_en: "MOD|Type|Content",
            text_de: "MOD|Type|Content",
            rect: Rect::new(x, 80, 463, 340),
            style_value: 25, // LVS_REPORT | LVS_SHOWSELALWAYS | LVS_SORTASCENDING
            bg: COL_BACKCOLOR,
            ..bookman10
        });
    }
    // Left "Description" label + $ESOURCEDESC (63809–63811).
    specs.push(with_text(
        ControlSpec {
            instance: "F40-DESC-SOURCE-LABEL",
            line: 63809,
            kind: Kind::Label,
            var: "$LDESC_SOURCE",
            rect: Rect::new(16, 432, 160, 25),
            ..bookman12
        },
        "Description",
    ));
    specs.push(ControlSpec {
        instance: "F40-ESOURCEDESC",
        line: 63811,
        kind: Kind::Edit,
        var: "$ESOURCEDESC",
        rect: Rect::new(16, 460, 463, 180),
        bg: COL_BACKCOLOR,
        ..bookman10
    });
    // Right "Description" label + $EPACKAGEDESC (63812–63814).
    specs.push(with_text(
        ControlSpec {
            instance: "F40-DESC-PACKAGE-LABEL",
            line: 63812,
            kind: Kind::Label,
            var: "$LDESC_PACKAGE",
            rect: Rect::new(516, 432, 160, 25),
            ..bookman12
        },
        "Description",
    ));
    specs.push(ControlSpec {
        instance: "F40-EPACKAGEDESC",
        line: 63814,
        kind: Kind::Edit,
        var: "$EPACKAGEDESC",
        rect: Rect::new(516, 460, 463, 180),
        bg: COL_BACKCOLOR,
        ..bookman10
    });
    // $BTCANCELPCK (63815).
    specs.push(with_text(
        ControlSpec {
            instance: "F40-CLOSE",
            line: 63815,
            kind: Kind::Button,
            var: "$BTCANCELPCK",
            rect: Rect::new(440, 660, 120, 25),
            bg: COL_BACKCOLOR,
            ..bookman10
        },
        "Close",
    ));
    // $BTJUMPMODMAN (63816–63817): "MOD Manager  >>" (two spaces).
    let modman_de = translation_de("MOD Manager").unwrap_or("MOD Manager");
    let jump_de = leak(format!("{modman_de}  >>"));
    specs.push(ControlSpec {
        instance: "F40-JUMP-MODMAN",
        line: 63816,
        kind: Kind::Button,
        var: "$BTJUMPMODMAN",
        text_en: "MOD Manager  >>",
        text_de: jump_de,
        rect: Rect::new(830, 660, 140, 25),
        bg: COL_YELLOW,
        ..bookman10
    });
    specs
}

/// Native F40 MOD composer / joiner dialog (63742–64170).
pub struct ComposerDialog {
    pub form: NativeForm,
    pub lang: Lang,
    resources: Resources,
    manager: ModManager,
    suppress_dialogs: bool,
    /// Queued answer consumed by the next YESNO confirmation (test hook;
    /// `None` → Yes).
    pub queued_confirm: Option<bool>,
    /// Queued answer consumed by the next `GETUSERVALUE` prompt (test hook;
    /// `Some("")` means "cancelled").
    pub queued_name_input: Option<String>,
    /// `$GGTARGET` (`new_mods`).
    source_root: PathBuf,
    /// `$GGPACKAGES` (`new_mods_packages`).
    packages_dir: PathBuf,
    /// `$APPTEMP\pack7z`.
    staging_dir: PathBuf,
    /// `$G_IN_PACKAGE`: `None` while browsing packages, `Some("newpack")` or
    /// the package name while editing a staging set.
    pub in_package: Option<String>,
    /// `$G_MOD_PACKAGE_CHANGED`.
    pub changed: i32,
    /// `$G_OVERWRITE_PCK` (`$COVERWRITE`).
    pub overwrite_checked: bool,
    /// `$G_PACKAGE_CREATE_INFO` (`$CCREATEINFO`).
    pub create_info: bool,
    /// `$G_JOIN_SOURCE_LAST_SEL`, `$G_JOIN_PACKAGE_LAST_SEL`, `$LASTSEL`.
    pub source_last_sel: i32,
    pub package_last_sel: i32,
    pub last_sel: i32,
    /// `$LASTUSERINPUT` (default of the package-name prompt).
    pub last_user_input: String,
    row_visuals: Vec<RowVisual>,
    /// Per-GUID blended ListView icons (`$ODICTICONS` + per-list image index
    /// cache); empty dictionary → generic `COMPOSERFILLLIST` bitmaps only.
    icon_painter: GuidIconPainter,
    pub last_notice: Option<String>,
    pub notices: Vec<String>,
    pub last_question: Option<String>,
    pub last_prompt: Option<String>,
    /// Report of the last successful package composition.
    pub last_save: Option<PackageSaveReport>,
    /// In-process `INFOBOX` help panel (`#modcomposer`), F49 `html_ui`.
    help_panel: Option<crate::html_ui::HtmlPanel>,
    pub exit: Option<ComposerExit>,
    pub done: bool,
}

impl ComposerDialog {
    /// Build, fill both lists, load the initial row descriptions and show the
    /// window. The per-GUID icon dictionary is loaded once from
    /// `options.manager.app_dir/Temp/icons.cache`; a missing cache leaves it
    /// empty (generic `COMPOSERFILLLIST` bitmaps only).
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: ComposerOptions,
    ) -> Result<Self, String> {
        let library = IconLibrary::load_modtool_caches(
            &options.manager.app_dir,
            &icon_compatibility(resources),
        );
        Self::open_with_icon_library(resources, lang, parent, options, library)
    }

    /// [`Self::open`] with an explicit per-GUID icon dictionary
    /// (tests/embedders).
    pub fn open_with_icon_library(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        options: ComposerOptions,
        icon_library: IconLibrary,
    ) -> Result<Self, String> {
        let manager = options.manager;
        let source_root = manager.new_mods_dir.clone();
        let packages_dir = manager.packages_dir.clone();
        let staging_dir = manager.temp_dir().join("pack7z");
        let specs = composer_specs();
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = popup_window("CREATEJOINGUI", 63752, COMPOSER_WIDTH, COMPOSER_HEIGHT);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, COMPOSER_WIDTH, COMPOSER_HEIGHT),
        )?;
        // Column widths (63822–63825) and 16×16 row-icon image lists.
        form.listview_set_column_width("$LSOURCEPCK", 0, 200);
        form.listview_set_column_width("$LSOURCEPCK", 1, 120);
        form.listview_enable_icons("$LSOURCEPCK", 16);
        form.listview_set_column_width("$LPACKAGES", 0, 220);
        form.listview_set_column_width("$LPACKAGES", 1, 120);
        form.listview_enable_icons("$LPACKAGES", 16);
        // $COVERWRITE / $CCREATEINFO initial states (63829–63838).
        form.set_checked("$COVERWRITE", options.overwrite_package);
        form.set_checked("$CCREATEINFO", options.create_info);
        let mut dialog = Self {
            form,
            lang,
            resources: resources.clone(),
            manager,
            suppress_dialogs: options.suppress_dialogs,
            queued_confirm: None,
            queued_name_input: None,
            source_root,
            packages_dir,
            staging_dir,
            in_package: None,
            changed: 0,
            overwrite_checked: options.overwrite_package,
            create_info: options.create_info,
            source_last_sel: 0,
            package_last_sel: 0,
            last_sel: 0,
            last_user_input: String::new(),
            row_visuals: Vec::new(),
            icon_painter: GuidIconPainter::from_library(icon_library),
            last_notice: None,
            notices: Vec::new(),
            last_question: None,
            last_prompt: None,
            last_save: None,
            help_panel: None,
            exit: None,
            done: false,
        };
        dialog.fill_source_list();
        dialog.fill_package_list_mode2();
        // Startup clicks (63840–63842): select source row
        // `$G_JOIN_SOURCE_LAST_SEL` and load its description; select package
        // row `$G_JOIN_PACKAGE_LAST_SEL` without auto-opening it (deviation 10).
        let source_count = dialog.form.listview_count("$LSOURCEPCK");
        if source_count > 0 {
            let row = (dialog.source_last_sel.max(0) as usize).min(source_count - 1);
            dialog.form.listview_select("$LSOURCEPCK", row);
            dialog.source_last_sel = row as i32;
            dialog.on_source_click();
        }
        let package_count = dialog.form.listview_count("$LPACKAGES");
        if package_count > 0 {
            let row = (dialog.package_last_sel.max(0) as usize).min(package_count - 1);
            dialog.form.listview_select("$LPACKAGES", row);
        }
        dialog.form.show();
        Ok(dialog)
    }

    fn notice(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.last_notice = Some(message.clone());
        self.notices.push(message);
    }

    fn ask_confirm(&mut self, question: &str) -> bool {
        self.last_question = Some(question.to_owned());
        if self.suppress_dialogs {
            return self.queued_confirm.take().unwrap_or(true);
        }
        yes_no(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &YesNoOptions {
                text: question,
                mode: 1,
                ..YesNoOptions::default()
            },
        )
        .is_yes()
    }

    fn ask_text(&mut self, message: &str, default: &str) -> Option<String> {
        self.last_prompt = Some(format!("{message} [{default}]"));
        let answer = if self.suppress_dialogs {
            self.queued_name_input.take()
        } else {
            prompt_text(self.form.hwnd, self.lang, &self.resources, message, default)
        };
        if let Some(value) = &answer {
            if !value.is_empty() {
                self.last_user_input = value.clone();
            }
        }
        answer
    }

    fn open_help(&mut self, anchor: &str) {
        if let Err(error) = crate::html_ui::show_info_box(
            &mut self.help_panel,
            &self.resources,
            self.lang,
            anchor,
            self.form.hwnd,
        ) {
            self.notice(format!("Help requested: {anchor} ({error})"));
        }
    }

    /// Active native `INFOBOX` help panel (F49), when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// Generic bitmap name decided for a row (`COMPOSERFILLLIST` images);
    /// this bitmap is painted when no per-GUID blended icon is available.
    pub fn row_icon(&self, list_var: &str, row: usize) -> Option<&'static str> {
        let name = self.form.listview_cell(list_var, row, 0);
        self.row_visuals
            .iter()
            .find(|visual| visual.list_var == list_var && visual.name == name)
            .and_then(|visual| visual.icon)
    }

    /// Asset GUID resolved for a row's per-GUID blended icon, or `None` when
    /// the row has no GUID or no mapped icon in the dialog's dictionary.
    pub fn row_guid(&self, list_var: &str, row: usize) -> Option<&str> {
        let name = self.form.listview_cell(list_var, row, 0);
        self.row_visuals
            .iter()
            .find(|visual| visual.list_var == list_var && visual.name == name)
            .and_then(|visual| visual.guid.as_deref())
    }

    /// Per-GUID icon dictionary in use (`$ODICTICONS`; empty when the app
    /// directory has no `Temp/icons.cache`).
    pub fn icon_library(&self) -> &IconLibrary {
        self.icon_painter.library()
    }

    /// Row background colour decided by `COMPOSERFILLLIST` mode 2
    /// (`$COL_RED` old package without `package_dir.txt`, `$COL_BLUE` empty
    /// package); painted on `$LPACKAGES` with `listview_set_row_color` in
    /// display order together with the row icons, and exposed here as RGB
    /// metadata.
    pub fn row_background(&self, list_var: &str, row: usize) -> Option<u32> {
        let name = self.form.listview_cell(list_var, row, 0);
        self.row_visuals
            .iter()
            .find(|visual| visual.list_var == list_var && visual.name == name)
            .and_then(|visual| visual.background)
    }

    fn selected_names(&self, var: &str) -> Vec<String> {
        self.form
            .listview_selected_rows(var)
            .into_iter()
            .map(|row| self.form.listview_cell(var, row, 0))
            .filter(|name| !name.is_empty())
            .collect()
    }

    fn select_row_by_name(&self, var: &str, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        let row = (0..self.form.listview_count(var))
            .find(|row| self.form.listview_cell(var, *row, 0) == name)?;
        self.form.listview_select(var, row);
        Some(row)
    }

    /// `COMPOSERFILLLIST($ARR, $LSOURCEPCK, $ROOT)` mode 0 (63520–63589):
    /// folders of `new_mods`, skipping `-*` and `.*`, columns
    /// `name | content type`.
    pub fn fill_source_list(&mut self) {
        let var = "$LSOURCEPCK";
        self.form.listview_clear(var);
        self.row_visuals.retain(|visual| visual.list_var != var);
        let entries = self
            .manager
            .lists(3, Some(&self.source_root))
            .source
            .unwrap_or_default();
        for entry in entries {
            if entry.folder_name.starts_with('-') || entry.folder_name.starts_with('.') {
                continue;
            }
            let cells = [entry.folder_name.clone(), entry.info.content_type.clone()];
            self.form.listview_add_row(var, &cells);
            let guid = if self.icon_painter.is_empty() {
                None
            } else {
                let folder = self.source_root.join(&entry.folder_name);
                self.icon_painter.resolve_guid(&folder, &entry.folder_name)
            };
            self.row_visuals.push(RowVisual {
                list_var: var,
                name: entry.folder_name,
                icon: Some("lv_mod.bmp"),
                guid,
                background: None,
            });
        }
        apply_row_visuals(
            &self.form,
            &self.row_visuals,
            &self.resources,
            &mut self.icon_painter,
            var,
        );
    }

    /// `COMPOSERFILLLIST($ARR_PCK, $LPACKAGES, $GGPACKAGES, 2)`
    /// (63527–63545): package folders with type, icon and background colour.
    pub fn fill_package_list_mode2(&mut self) {
        let var = "$LPACKAGES";
        self.form.listview_clear(var);
        self.row_visuals.retain(|visual| visual.list_var != var);
        for name in child_dirs_sorted(&self.packages_dir) {
            let dir_file = self.packages_dir.join(&name).join("package_dir.txt");
            let (type_key, icon, background) = match fs::metadata(&dir_file) {
                Err(_) => (
                    "Old MOD package",
                    "lv_package_old.bmp",
                    Some(COL_RED as u32),
                ),
                Ok(meta) if meta.len() == 0 => (
                    "Empty MOD package",
                    "lv_package_empty.bmp",
                    Some(COL_BLUE as u32),
                ),
                Ok(_) => ("MOD package", "lv_package.bmp", None),
            };
            let type_text = translate(self.lang, type_key);
            self.form.listview_add_row(var, &[name.clone(), type_text]);
            // Packages keep `lv_package*.bmp` unless one of the package's
            // GUIDs maps to an icon in the dialog dictionary.
            let guid = if self.icon_painter.is_empty() {
                None
            } else {
                let folder = self.packages_dir.join(&name);
                self.icon_painter.resolve_guid(&folder, &name)
            };
            self.row_visuals.push(RowVisual {
                list_var: var,
                name,
                icon: Some(icon),
                guid,
                background,
            });
        }
        // Paint `GUICtrlSetBkColor(+ -1, $COL_RED / $COL_BLUE)` (63532/63536)
        // and the row icons in display order after the sorted list is filled.
        apply_row_visuals(
            &self.form,
            &self.row_visuals,
            &self.resources,
            &mut self.icon_painter,
            var,
        );
    }

    /// `COMPOSERFILLLIST($ARR_PCK, $LPACKAGES, $APPTEMP & "pack7z", 3)`
    /// (63523–63526 + 63546–63588): `..` row first, then the staged mods.
    pub fn fill_package_list_staging(&mut self) {
        let var = "$LPACKAGES";
        self.form.listview_clear(var);
        self.row_visuals.retain(|visual| visual.list_var != var);
        self.form
            .listview_add_row(var, &["..".to_owned(), String::new()]);
        self.row_visuals.push(RowVisual {
            list_var: var,
            name: "..".to_owned(),
            icon: None,
            guid: None,
            background: None,
        });
        if self.staging_dir.is_dir() {
            let entries = self
                .manager
                .lists(3, Some(&self.staging_dir))
                .source
                .unwrap_or_default();
            for entry in entries {
                if entry.folder_name.starts_with('.') {
                    continue;
                }
                let cells = [entry.folder_name.clone(), entry.info.content_type.clone()];
                self.form.listview_add_row(var, &cells);
                let guid = if self.icon_painter.is_empty() {
                    None
                } else {
                    let folder = self.staging_dir.join(&entry.folder_name);
                    self.icon_painter.resolve_guid(&folder, &entry.folder_name)
                };
                self.row_visuals.push(RowVisual {
                    list_var: var,
                    name: entry.folder_name,
                    icon: Some("lv_mod.bmp"),
                    guid,
                    background: None,
                });
            }
        }
        apply_row_visuals(
            &self.form,
            &self.row_visuals,
            &self.resources,
            &mut self.icon_painter,
            var,
        );
    }

    fn update_package_tips(&self, in_package: bool) {
        let (delete_key, unpack_key) = if in_package {
            ("Delete mod from package", "Extract mod from package")
        } else {
            ("Delete package", "Extract package")
        };
        self.form
            .update_tip("$BTREMPCK", &translate(self.lang, delete_key));
        self.form
            .update_tip("$BTUNPACKPCK", &translate(self.lang, unpack_key));
    }

    fn load_package_description(&mut self) {
        if self.in_package.is_none() {
            let selected = self
                .form
                .listview_selected("$LPACKAGES")
                .map(|row| self.form.listview_cell("$LPACKAGES", row, 0))
                .filter(|name| !name.is_empty());
            let text = selected
                .as_deref()
                .filter(|name| *name != "..")
                .and_then(|name| read_desc_text(&self.packages_dir.join(name)))
                .unwrap_or_default();
            self.form.set_text("$EPACKAGEDESC", &text);
            if selected.is_some() {
                self.form.set_visible_var("$BTPACKAGEDESCSAVE", true);
            }
        } else {
            let text = read_desc_text(&self.staging_dir).unwrap_or_default();
            self.form.set_text("$EPACKAGEDESC", &text);
            self.form.set_visible_var("$BTPACKAGEDESCSAVE", true);
        }
    }

    /// `IDDBLCLK = 502` (63890–63928): source row click: reveal `$BTADDPCK`
    /// (and `$BTUNPACKPCK` when a package item is selected), load
    /// `$ESOURCEDESC` and `$EPACKAGEDESC`.
    pub fn on_source_click(&mut self) {
        let Some(row) = self.form.listview_selected("$LSOURCEPCK") else {
            return;
        };
        self.source_last_sel = row as i32;
        let source_name = self.form.listview_cell("$LSOURCEPCK", row, 0);
        self.form.set_visible_var("$BTADDPCK", true);
        let package_sel = self
            .form
            .listview_selected("$LPACKAGES")
            .map(|prow| self.form.listview_cell("$LPACKAGES", prow, 0))
            .unwrap_or_default();
        let show_unpack = !package_sel.is_empty() && package_sel != "..";
        self.form.set_visible_var("$BTUNPACKPCK", show_unpack);
        if !source_name.is_empty() {
            let text = read_desc_text(&self.source_root.join(&source_name)).unwrap_or_default();
            self.form.set_text("$ESOURCEDESC", &text);
            self.form.set_visible_var("$BTSOURCEDESCSAVE", true);
        }
        self.load_package_description();
    }

    /// `IDDBLCLK = 503` (63856–63889): package row click. With `..` selected
    /// inside a package it offers to save, clears `$G_IN_PACKAGE`, removes
    /// `Temp\pack7z` and returns to the package overview. Without a package
    /// it opens the selected package (`SHOWPACKAGE`).
    pub fn on_package_click(&mut self) {
        let Some(row) = self.form.listview_selected("$LPACKAGES") else {
            return;
        };
        let selected = self.form.listview_cell("$LPACKAGES", row, 0);
        if self.in_package.is_some() && selected == ".." {
            if self.changed != 0 {
                if self.ask_confirm(&translate(self.lang, "Save changes?")) {
                    let name = self.in_package.clone().unwrap_or_default();
                    if self.save_package(&name) {
                        self.notice(translate(self.lang, "Success."));
                    }
                }
            }
            self.in_package = None;
            self.changed = 0;
            let _ = fs::remove_dir_all(&self.staging_dir);
            self.fill_package_list_mode2();
            let count = self.form.listview_count("$LPACKAGES");
            if count > 0 {
                let target_row = (self.last_sel.max(0) as usize).min(count - 1);
                self.form.listview_select("$LPACKAGES", target_row);
            }
            self.load_package_description();
            self.update_package_tips(false);
            self.form.set_visible_var("$BTSAVEPCK", false);
        } else if self.in_package.is_none() && !selected.is_empty() && selected != ".." {
            self.last_sel = row as i32;
            self.package_last_sel = row as i32;
            if self.open_package(&selected) {
                self.update_package_tips(true);
                self.form.set_visible_var("$BTSAVEPCK", true);
            } else {
                // Legacy pack.7z package: keep its description editable.
                self.load_package_description();
            }
        }
    }

    fn clear_staging(&mut self) -> bool {
        if self.staging_dir.exists() {
            if let Err(error) = fs::remove_dir_all(&self.staging_dir) {
                self.notice(format!(
                    "cannot clear {}: {error}",
                    self.staging_dir.display()
                ));
                return false;
            }
        }
        if let Err(error) = fs::create_dir_all(&self.staging_dir) {
            self.notice(format!(
                "cannot create {}: {error}",
                self.staging_dir.display()
            ));
            return false;
        }
        true
    }

    /// `SHOWPACKAGE($SNAME)` (63626–63647): open a package for editing.
    /// Legacy `pack.7z` packages cannot be extracted (deviation 1); packages
    /// composed by this port carry their staged mods in `.pack_src`.
    pub fn open_package(&mut self, name: &str) -> bool {
        if name.is_empty() || name == ".." {
            return false;
        }
        let package_dir = self.packages_dir.join(name);
        if !package_dir.is_dir() {
            return false;
        }
        if package_dir.join("pack.7z").is_file() {
            self.notice(format!(
                "Package {name}: extracting legacy pack.7z archives is not ported (no 7z backend); only packages composed by this port can be reopened"
            ));
            return false;
        }
        let pack_src = package_dir.join(PACK_SRC_DIR);
        if !pack_src.is_dir() {
            self.notice(format!(
                "Package {name}: no {} folder found (legacy or empty package); cannot reopen for editing",
                PACK_SRC_DIR
            ));
            return false;
        }
        if !self.clear_staging() {
            return false;
        }
        if let Err(error) = copy_tree(&pack_src, &self.staging_dir) {
            self.notice(error);
            return false;
        }
        // SHOWPACKAGE copies <package>\modtool.desc over the staging desc.
        if let Ok(bytes) = fs::read(package_dir.join("modtool.desc")) {
            let _ = fs::write(self.staging_dir.join("modtool.desc"), bytes);
        }
        self.in_package = Some(name.to_owned());
        self.changed = 0;
        self.fill_package_list_staging();
        self.load_package_description();
        true
    }

    /// `$BTSOURCEDESCSAVE` (63950–63957): save `$ESOURCEDESC` to the selected
    /// source mod's `modtool.desc`.
    pub fn save_source_description(&mut self) {
        let Some(row) = self.form.listview_selected("$LSOURCEPCK") else {
            return;
        };
        let name = self.form.listview_cell("$LSOURCEPCK", row, 0);
        if name.is_empty() {
            return;
        }
        let text = self.form.text("$ESOURCEDESC");
        if let Err(error) = self
            .manager
            .save_description(&self.source_root, &name, &text)
        {
            self.notice(error.to_string());
        }
    }

    /// `$BTPACKAGEDESCSAVE` (63958–63970): save `$EPACKAGEDESC` to
    /// `<packages>\<name>\modtool.desc`, or `Temp\pack7z\modtool.desc` while
    /// editing a package (increments `$G_MOD_PACKAGE_CHANGED`).
    pub fn save_package_description(&mut self) {
        let Some(row) = self.form.listview_selected("$LPACKAGES") else {
            return;
        };
        if self.form.listview_cell("$LPACKAGES", row, 0).is_empty() {
            return;
        }
        let text = self.form.text("$EPACKAGEDESC");
        if self.in_package.is_none() {
            let name = self.form.listview_cell("$LPACKAGES", row, 0);
            if name == ".." {
                return;
            }
            if let Err(error) = self
                .manager
                .save_description(&self.packages_dir, &name, &text)
            {
                self.notice(error.to_string());
            }
        } else {
            if let Err(error) = fs::create_dir_all(&self.staging_dir) {
                self.notice(format!("cannot create staging folder: {error}"));
                return;
            }
            if let Err(error) = fs::write(self.staging_dir.join("modtool.desc"), text.as_bytes()) {
                self.notice(format!("cannot write staging description: {error}"));
                return;
            }
            self.changed += 1;
        }
    }

    fn delete_source_selected(&mut self) {
        let names = self.selected_names("$LSOURCEPCK");
        if names.is_empty() {
            return;
        }
        if !self.ask_confirm(&translate(self.lang, "Really DELETE this folder?")) {
            return;
        }
        for name in &names {
            if let Err(error) = self.manager.delete_mod_folder(&self.source_root, name) {
                self.notice(error.to_string());
            }
        }
        self.fill_source_list();
        self.form.set_text("$ESOURCEDESC", "");
    }

    fn delete_package_or_item(&mut self) {
        let selected: Vec<String> = self
            .selected_names("$LPACKAGES")
            .into_iter()
            .filter(|name| name != "..")
            .collect();
        if self.in_package.is_none() {
            if selected.is_empty() {
                return;
            }
            if !self.ask_confirm(&translate(self.lang, "Really DELETE this package?")) {
                return;
            }
            for name in &selected {
                if let Err(error) = self.manager.delete_mod_folder(&self.packages_dir, name) {
                    self.notice(error.to_string());
                }
            }
            self.fill_package_list_mode2();
            self.form.set_text("$EPACKAGEDESC", "");
        } else {
            // AutoIt only acts when something is selected; the ".." row is
            // never treated as a mod to remove (deviation 2: the original
            // could recursively delete Temp\pack7z\..).
            if self.selected_names("$LPACKAGES").is_empty() || selected.is_empty() {
                return;
            }
            let question = format!("{}?", translate(self.lang, "Remove mod from package"));
            if !self.ask_confirm(&question) {
                return;
            }
            self.changed += 1;
            for name in &selected {
                if self.staging_dir.join(name).is_dir() {
                    let _ = fs::remove_dir_all(self.staging_dir.join(name));
                }
            }
            self.fill_package_list_staging();
        }
    }

    fn new_package_action(&mut self) {
        // 64082–64089 / 63975–63983: clear Temp\pack7z, G_IN_PACKAGE =
        // "newpack", list the (empty) staging dir, show the save button and
        // ask for the package name (MODPACKAGESAVE("new_mod")).
        if !self.clear_staging() {
            return;
        }
        self.in_package = Some("newpack".to_owned());
        self.changed = 0;
        self.fill_package_list_staging();
        self.form.set_visible_var("$BTSAVEPCK", true);
        self.save_package("new_mod");
    }

    /// `$BTADDPCK` (63973–64008): add the selected source mods to the open
    /// package (creating a new package first when none is open).
    pub fn add_selected_to_package(&mut self) {
        if self.in_package.is_none() {
            if !self.clear_staging() {
                return;
            }
            self.in_package = Some("newpack".to_owned());
            self.changed = 0;
            self.fill_package_list_staging();
            self.form.set_visible_var("$BTSAVEPCK", true);
            self.save_package("new_mod");
        }
        if self.in_package.is_none() {
            return;
        }
        let names = self.selected_names("$LSOURCEPCK");
        if names.is_empty() {
            return;
        }
        let overwrite = self.overwrite_checked;
        let mut added = 0i32;
        for name in &names {
            let source = self.source_root.join(name);
            if !source.is_dir() {
                continue;
            }
            let destination = self.staging_dir.join(name);
            if destination.exists() {
                if !overwrite {
                    let question = format!(
                        "{name}\r\n{}",
                        translate(self.lang, "Object exists. Overwrite?")
                    );
                    if !self.ask_confirm(&question) {
                        continue;
                    }
                }
                if destination.is_dir() {
                    let _ = fs::remove_dir_all(&destination);
                }
            }
            match copy_tree(&source, &destination) {
                Ok(_) => {
                    self.changed += 1;
                    added += 1;
                }
                Err(error) => self.notice(error),
            }
        }
        if added > 0 {
            self.fill_package_list_staging();
        }
        self.form.set_visible_var("$BTSAVEPCK", true);
    }

    /// `$BTUNPACKPCK` (64009–64074): inside a package, copy the selected
    /// staged mods back to `new_mods` (asking `Overwrite existing mods?` when
    /// any destination exists) and run `PICKUPMODS`; outside a package the
    /// legacy `pack.7z` extraction is not ported (honest notice).
    pub fn unpack_selected(&mut self) {
        if self.in_package.is_none() {
            self.notice(
                "Extracting pack.7z packages is not ported (no 7z backend); open a package and extract single mods instead",
            );
            return;
        }
        let selected: Vec<String> = self
            .selected_names("$LPACKAGES")
            .into_iter()
            .filter(|name| name != "..")
            .collect();
        if selected.is_empty() {
            return;
        }
        let existing = selected
            .iter()
            .filter(|name| self.source_root.join(name).exists())
            .count();
        if existing > 0 && !self.ask_confirm(&translate(self.lang, "Overwrite existing mods?")) {
            return;
        }
        self.notice(translate(self.lang, "Unpacking..."));
        let mut unpacked = Vec::new();
        for name in &selected {
            let source = self.staging_dir.join(name);
            if !source.is_dir() {
                continue;
            }
            let destination = self.source_root.join(name);
            if destination.exists() {
                let _ = fs::remove_dir_all(&destination);
            }
            match copy_tree(&source, &destination) {
                Ok(_) => unpacked.push(name.clone()),
                Err(error) => self.notice(error),
            }
        }
        // PICKUPMODS($SEL) after each extracted mod (64032).
        let texts = GameTextDictionary::new();
        for name in &unpacked {
            if let Ok(report) = self.manager.pickup_mods(&texts, name) {
                for warning in report.warnings {
                    self.notice(warning);
                }
            }
        }
        self.fill_source_list();
        let count = self.form.listview_count("$LSOURCEPCK");
        if let Some(last) = unpacked.last() {
            self.select_row_by_name("$LSOURCEPCK", last);
        } else if count > 0 {
            self.form.listview_select("$LSOURCEPCK", 0);
        }
    }

    /// `MODPACKAGESAVE($PCKNAME)` (63698–63741): compose the staged mods into
    /// `<packages>\<name>` (see [`PackageSaveReport`]).
    pub fn save_package(&mut self, pckname: &str) -> bool {
        if self.in_package.is_none() {
            return false;
        }
        let row_count = self.form.listview_count("$LPACKAGES");
        if row_count == 0 {
            return false;
        }
        let mut rows: Vec<(String, String)> = Vec::new();
        for row in 0..row_count {
            let name = self.form.listview_cell("$LPACKAGES", row, 0);
            if name.is_empty() || name == ".." {
                continue;
            }
            let kind = self.form.listview_cell("$LPACKAGES", row, 1);
            rows.push((name, kind));
        }
        let package_name = if pckname.is_empty() || pckname == "new_mod" {
            let default = self.last_user_input.clone();
            let Some(input) = self.ask_text("Enter MOD package name", &default) else {
                // 63706–63711: cancelled name prompt clears the package mode.
                if pckname == "new_mod" {
                    self.in_package = None;
                    self.fill_package_list_mode2();
                    self.form.set_visible_var("$BTSAVEPCK", false);
                }
                return false;
            };
            if input.is_empty() {
                if pckname == "new_mod" {
                    self.in_package = None;
                    self.fill_package_list_mode2();
                    self.form.set_visible_var("$BTSAVEPCK", false);
                }
                return false;
            }
            if pckname == "new_mod" {
                self.in_package = Some(input.clone());
            }
            input
        } else {
            pckname.to_owned()
        };
        let package_name = package_name.trim().to_owned();
        if package_name.is_empty() {
            return false;
        }
        if validate_mod_folder_name(&package_name).is_err() {
            let message = format!("{}: {package_name}", translate(self.lang, "Illegal name"));
            self.notice(message);
            return false;
        }
        let target = self.packages_dir.join(&package_name);
        if target.exists()
            && pckname.is_empty()
            && !self.ask_confirm(&translate(self.lang, "package already exists. Overwrite?"))
        {
            return false;
        }
        let composed = match self.compose_package(&package_name, &rows) {
            Ok(report) => report,
            Err(error) => {
                self.notice(error);
                return false;
            }
        };
        // Keep the staged mods + desc for reopening (.pack_src, deviation 1).
        let pack_src = target.join(PACK_SRC_DIR);
        if pack_src.exists() {
            let _ = fs::remove_dir_all(&pack_src);
        }
        if self.staging_dir.is_dir() {
            if let Err(error) = copy_tree(&self.staging_dir, &pack_src) {
                self.notice(error);
            }
        }
        // 63737–63738: copy staging modtool.desc, then optionally overwrite
        // it with package_info.txt when $G_PACKAGE_CREATE_INFO = 1.
        if let Ok(bytes) = fs::read(self.staging_dir.join("modtool.desc")) {
            let _ = fs::write(target.join("modtool.desc"), bytes);
        }
        let mut report = composed;
        if self.create_info {
            if let Ok(info) = fs::read(target.join("package_info.txt")) {
                if fs::write(target.join("modtool.desc"), info).is_ok() {
                    report.desc_from_info = true;
                }
            }
        }
        self.last_save = Some(report);
        self.changed = 0;
        true
    }

    /// Compose staged mods into `packages_dir/<package_name>` (in-process
    /// equivalent of `MODPACKAGESAVE` + `WatchDog compose`).
    fn compose_package(
        &self,
        package_name: &str,
        rows: &[(String, String)],
    ) -> Result<PackageSaveReport, String> {
        let target = self.packages_dir.join(package_name);
        let mut warnings: Vec<String> = Vec::new();
        // 1. assets.xml fragments.
        let mut fragments: Vec<ModOpsFragment> = Vec::new();
        for (name, _kind) in rows {
            let data_dir = self.staging_dir.join(name).join("data");
            if !data_dir.is_dir() {
                return Err(format!("mod {name:?}: data directory is missing"));
            }
            let assets = data_dir
                .join("config")
                .join("export")
                .join("main")
                .join("asset")
                .join("assets.xml");
            let xml = fs::read_to_string(&assets).map_err(|error| {
                format!("mod {name:?}: cannot load {}: {error}", assets.display())
            })?;
            ModOpsDocument::parse(&xml).map_err(|error| {
                format!("mod {name:?}: cannot parse {}: {error}", assets.display())
            })?;
            fragments.push(ModOpsFragment::new(format!("{name}.xml"), xml));
        }
        let options = CompileOptions::default()
            .without_markers()
            .without_resources();
        let assets_xml = if fragments.is_empty() {
            "<ModOps>\r\n</ModOps>".to_owned()
        } else {
            compile_fragments(&fragments, &options)
                .map_err(|error| format!("compose assets.xml: {error}"))?
                .assets_xml
        };
        let assets_doc = ModOpsDocument::parse(&assets_xml)
            .map_err(|error| format!("composed assets.xml is invalid: {error}"))?;
        if assets_doc.has_errors() {
            let issues: Vec<_> = assets_doc.errors().cloned().collect();
            return Err(format!(
                "composed assets.xml has errors: {}",
                modtool_mods::summarize_issues(&issues)
            ));
        }
        let mut lint = crate::packaging::validate_export_modops(&assets_xml)?;
        warnings.append(&mut lint);
        let assets_modops = assets_doc.ops().len();
        // 2. non-config data folders.
        let mut resources: Vec<CompiledResource> = Vec::new();
        let mut data_dirs_copied = 0usize;
        for (name, _kind) in rows {
            let data_dir = self.staging_dir.join(name).join("data");
            let Ok(entries) = fs::read_dir(&data_dir) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .filter(|path| {
                    path.file_name()
                        .map(|file| !file.eq_ignore_ascii_case("config"))
                        .unwrap_or(false)
                })
                .collect();
            dirs.sort();
            for dir in dirs {
                let Some(dir_name) = dir
                    .file_name()
                    .map(|value| value.to_string_lossy().into_owned())
                else {
                    continue;
                };
                data_dirs_copied += 1;
                collect_resources(
                    &dir,
                    &format!("data/{dir_name}"),
                    &mut resources,
                    &mut warnings,
                );
            }
        }
        // 3. language texts (merged per language like WatchDog compose).
        // Legacy ModTool text ModOps carry no modern `GUID` attribute, so the
        // merge uses the tolerant `<ModOps>` inner XML instead of the strict
        // compiler validation (which is applied to assets.xml above).
        let mut language_docs: Vec<(String, String)> = Vec::new();
        let mut language_modops = 0usize;
        for language in COMPOSE_LANGUAGES {
            let mut merged = String::from("<ModOps>\r\n");
            let mut ops = 0usize;
            let mut any = false;
            for (name, _kind) in rows {
                let path = self
                    .staging_dir
                    .join(name)
                    .join("data")
                    .join("config")
                    .join("gui")
                    .join(format!("texts_{language}.xml"));
                if !path.is_file() {
                    continue;
                }
                let xml = match fs::read_to_string(&path) {
                    Ok(xml) => xml,
                    Err(error) => {
                        warnings.push(format!(
                            "mod {name:?}: language file {} could not be read ({error}); skipped",
                            path.display()
                        ));
                        continue;
                    }
                };
                match ModOpsDocument::parse(&xml) {
                    Ok(doc) if doc.root_name() == Some("ModOps") => {
                        let inner = doc.inner().trim();
                        if !inner.is_empty() {
                            merged.push_str(inner);
                            merged.push_str("\r\n");
                            ops += doc.ops().len();
                            any = true;
                        }
                    }
                    Ok(_) => warnings.push(format!(
                        "mod {name:?}: language file {} has no <ModOps> root; skipped",
                        path.display()
                    )),
                    Err(error) => warnings.push(format!(
                        "mod {name:?}: language file {} could not be loaded ({error}); skipped",
                        path.display()
                    )),
                }
            }
            merged.push_str("</ModOps>");
            let xml = if any {
                merged
            } else {
                "<ModOps>\r\n</ModOps>".to_owned()
            };
            language_modops += ops;
            language_docs.push((language.to_owned(), xml));
        }
        // 4. write through the mod compiler's atomic staging writer.
        let files_copied = resources.len();
        let compiled = CompiledMod {
            assets_xml,
            fragments: Vec::new(),
            resources,
            issues: Vec::new(),
            skipped: Vec::new(),
            guids_used: assets_doc.standard_guids().to_vec(),
            metadata: None,
            modinfo: None,
        };
        let write = compiled
            .write_to_folder_with(&target, &WriteOptions { overwrite: true })
            .map_err(|error| format!("compose write failed: {error}"))?;
        // 5. tag, package_dir.txt, package_info.txt, language texts.
        fs::write(target.join("modtool.tag"), b"[ModTool]\r\nMOD package")
            .map_err(|error| format!("write modtool.tag: {error}"))?;
        if !rows.is_empty() {
            let mut dirs_text = String::new();
            let mut info_text = String::new();
            for (name, kind) in rows {
                dirs_text.push_str(name);
                dirs_text.push_str("\r\n");
                info_text.push_str(&format!("{name} ({kind})\r\n"));
            }
            fs::write(target.join("package_dir.txt"), dirs_text.as_bytes())
                .map_err(|error| format!("write package_dir.txt: {error}"))?;
            fs::write(target.join("package_info.txt"), info_text.as_bytes())
                .map_err(|error| format!("write package_info.txt: {error}"))?;
        }
        let gui_dir = target.join("data").join("config").join("gui");
        fs::create_dir_all(&gui_dir)
            .map_err(|error| format!("create {}: {error}", gui_dir.display()))?;
        for (language, xml) in &language_docs {
            fs::write(
                gui_dir.join(format!("texts_{language}.xml")),
                xml.as_bytes(),
            )
            .map_err(|error| format!("write texts_{language}.xml: {error}"))?;
        }
        Ok(PackageSaveReport {
            package_name: package_name.to_owned(),
            package_dir: target,
            mods: rows.iter().map(|(name, _)| name.clone()).collect(),
            assets_modops,
            language_modops,
            data_dirs_copied,
            files_copied,
            warnings,
            overwritten: write.replaced_existing,
            desc_from_info: false,
        })
    }

    fn finish(&mut self, jump_to_manager: bool) {
        crate::html_ui::close_info_box(&mut self.help_panel);
        if self.in_package.is_some() && self.changed != 0 {
            if self.ask_confirm(&translate(self.lang, "Save changes?")) {
                let name = self.in_package.clone().unwrap_or_default();
                self.save_package(&name);
            }
        }
        self.overwrite_checked = self.form.is_checked("$COVERWRITE");
        self.create_info = self.form.is_checked("$CCREATEINFO");
        self.changed = 0;
        self.in_package = None;
        let _ = fs::remove_dir_all(&self.staging_dir);
        self.exit = Some(if jump_to_manager {
            ComposerExit::ModManager
        } else {
            ComposerExit::Close
        });
        self.done = true;
    }

    /// Feed one UI event to the dialog. Returns `true` when the window closes.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if crate::html_ui::dispatch_info_box(&mut self.help_panel, event) {
            return false;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.finish(false);
                true
            }
            UiEvent::Key { vk, .. } => {
                if vk == VK_ESCAPE {
                    self.finish(false);
                    true
                } else {
                    false
                }
            }
            UiEvent::Command { window, id, .. } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$BTSOURCEDESCSAVE" => self.save_source_description(),
                    "$BTPACKAGEDESCSAVE" => self.save_package_description(),
                    "$BTHELPJOIN" => self.open_help("#modcomposer"),
                    "$BTADDPCK" => self.add_selected_to_package(),
                    "$BTUNPACKPCK" => self.unpack_selected(),
                    "$BTSAVEPCK" => {
                        if let Some(name) = self.in_package.clone() {
                            self.notice(translate(self.lang, "Saving..."));
                            if self.save_package(&name) {
                                self.notice(translate(self.lang, "Success."));
                            }
                        }
                    }
                    "$BTNEWPCK" => self.new_package_action(),
                    "$BTREMMOD" => self.delete_source_selected(),
                    "$BTREMPCK" => self.delete_package_or_item(),
                    "$COVERWRITE" => {
                        self.overwrite_checked = self.form.is_checked("$COVERWRITE");
                    }
                    "$CCREATEINFO" => {
                        self.create_info = self.form.is_checked("$CCREATEINFO");
                    }
                    "$BTTOGGLEARCHIVE" => self.notice(
                        "Toggle archived <> active mods: not implemented in ModTool 5.5 (dead button)",
                    ),
                    "$BTCANCELPCK" => {
                        self.finish(false);
                        return true;
                    }
                    "$BTJUMPMODMAN" => {
                        self.finish(true);
                        return true;
                    }
                    _ => {}
                }
                false
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match (var, code as i32) {
                    ("$LSOURCEPCK", NM_CLICK) => self.on_source_click(),
                    ("$LPACKAGES", NM_CLICK) => self.on_package_click(),
                    _ => {}
                }
                false
            }
            _ => false,
        }
    }
}

impl ModalCore for ComposerDialog {
    type Output = Option<ComposerExit>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<ComposerExit> {
        self.exit
    }
}

/// Blocking MOD composer (`CREATEJOINGUI`, 63742–64170): returns the exit
/// target chosen (`Close` or `ModManager`), `None` when the window could not
/// be created.
pub fn mod_composer(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: ComposerOptions,
) -> Option<ComposerExit> {
    let dialog = ComposerDialog::open(resources, lang, parent, options).ok()?;
    run_modal(dialog, parent, true, resources, true)
}

// Silence unused-import warnings for helper APIs referenced only in docs /
// follow-up wiring (kept importable from this module's public surface).
#[allow(dead_code)]
fn _backend_surface_probe() {
    let _ = (
        get_mod_type as fn(&Path, &str, bool) -> _,
        is_sep_mod as fn(&str) -> _,
        mod_name_guid as fn(&str) -> _,
        mod_read_tag as fn(&Path) -> _,
        sorter as fn(bool) -> _,
        ModOrigin::ModTool,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_png(path: &Path, rgba: [u8; 4], size: u32) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        RgbaImage::from_pixel(size, size, Rgba(rgba))
            .save(path)
            .unwrap();
    }

    #[test]
    fn guid_icon_painter_blends_over_icon_empty_and_falls_back() {
        let temp = tempfile::tempdir().unwrap();
        let res_dir = temp.path().join("res");
        fs::create_dir_all(&res_dir).unwrap();
        // 8x8 opaque white base saved as 24-bit BMP.
        image::RgbImage::from_pixel(8, 8, image::Rgb([255, 255, 255]))
            .save(res_dir.join("icon_empty.bmp"))
            .unwrap();
        let resources = Resources::discover(None, Some(&res_dir), None, None, Some(temp.path()));
        assert!(resources.res_file("icon_empty.bmp").is_some());

        let icons = temp.path().join("icons");
        let red = icons.join("red.png");
        let half_blue = icons.join("half_blue.png");
        let bad = icons.join("bad.png");
        write_png(&red, [255, 0, 0, 255], 32);
        write_png(&half_blue, [0, 0, 255, 128], 32);
        fs::write(&bad, b"not an image").unwrap();

        let mut library = IconLibrary::new();
        assert!(library.add_icon("1900000001", &red));
        assert!(library.add_icon("1900000002", &half_blue));
        assert!(library.add_icon("1900000003", &bad));
        assert_eq!(library.icons_len(), 3);

        let mut painter = GuidIconPainter::from_library(library);
        // Opaque icon over the white base: exact icon colour, 16x16.
        let blended = painter
            .blended_icon(&resources, "1900000001")
            .expect("opaque icon blend");
        assert_eq!(blended.dimensions(), (ROW_ICON_SIZE, ROW_ICON_SIZE));
        assert!(blended.pixels().all(|pixel| pixel.0 == [255, 0, 0, 255]));
        // Half-transparent blue over white: SourceOver leaves it opaque.
        let blended = painter
            .blended_icon(&resources, "1900000002")
            .expect("semi-transparent icon blend");
        assert!(
            blended
                .pixels()
                .all(|pixel| pixel.0 == [127, 127, 255, 255]),
            "{:?}",
            blended.get_pixel(0, 0)
        );
        // Corrupt icon and unmapped GUID fail honestly (generic fallback).
        assert!(painter.blended_icon(&resources, "1900000003").is_none());
        assert!(painter.blended_icon(&resources, "1999999999").is_none());

        // Missing `res/icon_empty.bmp`: transparent base fallback keeps the
        // icon's alpha.
        let no_res = Resources::default();
        let mut library = IconLibrary::new();
        assert!(library.add_icon("1900000002", &half_blue));
        let mut painter = GuidIconPainter::from_library(library);
        let blended = painter
            .blended_icon(&no_res, "1900000002")
            .expect("transparent base blend");
        assert_eq!(blended.get_pixel(0, 0).0, [0, 0, 255, 128]);
    }

    #[test]
    fn guid_icon_painter_resolves_folder_name_and_asset_guids() {
        let temp = tempfile::tempdir().unwrap();
        let icons = temp.path().join("icons");
        let red = icons.join("red.png");
        write_png(&red, [255, 0, 0, 255], 16);
        let mut library = IconLibrary::new();
        assert!(library.add_icon("1900000001", &red));
        assert!(library.add_icon("1900000002", &red));

        // Folder-name GUID (`MODNAMEGUID`), including the `-`/`_` prefixes
        // (each row passes its own folder path, as the dialogs do).
        let mut painter = GuidIconPainter::from_library(library);
        assert_eq!(
            painter.resolve_guid(
                &temp.path().join("1900000001 [Named]"),
                "1900000001 [Named]"
            ),
            Some("1900000001".to_owned())
        );
        assert_eq!(
            painter.resolve_guid(
                &temp.path().join("-1900000001 [Passive]"),
                "-1900000001 [Passive]"
            ),
            Some("1900000001".to_owned())
        );
        assert_eq!(
            painter.resolve_guid(
                &temp.path().join("_1900000002 [Active]"),
                "_1900000002 [Active]"
            ),
            Some("1900000002".to_owned())
        );
        // No GUID anywhere -> None (cached per folder path).
        assert_eq!(
            painter.resolve_guid(&temp.path().join("plain_mod"), "plain_mod"),
            None
        );

        // assets.xml `//Standard/GUID` order: first mapped GUID wins.
        let folder = temp.path().join("multi_mod");
        let assets = folder.join("data/config/export/main/asset/assets.xml");
        fs::create_dir_all(assets.parent().unwrap()).unwrap();
        fs::write(
            &assets,
            "<ModOps><ModOp Type=\"modify\"><Asset><Values><Standard><GUID>2999999999</GUID></Standard></Values></Asset></ModOp>\
             <ModOp Type=\"modify\"><Asset><Values><Standard><GUID>1900000002</GUID></Standard></Values></Asset></ModOp></ModOps>",
        )
        .unwrap();
        assert_eq!(
            painter.resolve_guid(&folder, "multi_mod"),
            Some("1900000002".to_owned())
        );

        // Empty library: no GUID resolution / no assets.xml scan.
        let mut empty = GuidIconPainter::from_library(IconLibrary::new());
        assert!(empty.is_empty());
        assert_eq!(
            empty.resolve_guid(
                &temp.path().join("1900000001 [Named]"),
                "1900000001 [Named]"
            ),
            None
        );
    }
}
