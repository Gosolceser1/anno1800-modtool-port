//! Native Win32 ModTool 5.5 GUI — pure Rust application using OS Win32 APIs.
//!
//! Usage:
//!   modtool-gui [--editor product|farm|factory|item|ship|public|docklands|research|worldmap]
//!               [--assets <assets.xml>] [--res <dir>] [--editor-files <dir>]
//!               [--texts <path>] [--modtool-dir <dir>] [--guid <GUID>] [--lang en|de]
//!               [--manual-guid] [--no-load] [--skip-startup] [--x <n> --y <n>]
//!               [--creator <name> --guid-registry <file>]
//!               [--auto-close-ms <n>] [--dump-report <path>] [--exit-after-bind]
//!               [--auto-save <path>] [--show-extras] [--extras-tab <n>]
//!
//! The default data source is the live retail extraction under
//! `target/retail-current/data33/.../assets.xml` (96,102 assets). Catalog-backed
//! editors default to Product `1010253` (cotton), Farm `1010262` (grain farm),
//! Factory `1010280` (concrete factory), Item `110936`, Ship `100438` and Public
//! `1010516`; Docklands, Research (GODLIKE) and World Map/Session open their own
//! workspace, research or session data. English is the default language.
//! `--help` lists every editor, option and helper.

// The program for the user opens no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use modtool_gui::program::app::{APP_TITLE, EditorKind, LaunchOptions, run};
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::message_box;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_DESKTOP, MB_ICONERROR};

/// Body of `--help` (printed after the [`APP_TITLE`] heading line). Kept in
/// sync with [`parse_editor`] and [`parse_args`].
const HELP_BODY: &str = r#"USAGE:
  modtool-gui [OPTIONS]

EDITORS:
  --editor <name>, -e <name>
        Editor to open (default: the last one). Accepted names (case-insensitive):
          product | prod          Product editor (catalog; default GUID 1010253 cotton)
          farm                    Farm editor (catalog; default GUID 1010262 grain farm)
          factory | fact          Factory editor (catalog; default GUID 1010280 concrete factory)
          item | items            Item editor (catalog; default GUID 110936)
          vehicle | ship | ships  Ship/vehicle editor (catalog; default GUID 100438)
          public | publics        Public buildings editor (catalog; default GUID 1010516)
          docklands | dock        Docklands editor (workspace/new_mods sandbox)
          research                Research (GODLIKE) editor (research XML files)
          worldmap | world-map | session
                                  World Map / Session editor (session mods)
        Runtime switching: sidebar buttons (Product, Farm, Factory, Item, Ship,
        Public, Docklands, Research) and Tools -> Session editor (World Map);
        F1-F6 jump to Product/Farm/Factory/Item/Ship/Public, F7 switches
        language, F8 XML search, F9 import, F10 export.

OPTIONS:
  --assets <file>, -a <file>    assets.xml (default: discovered retail extraction,
                                target/retail-current/data33/...)
  --res <dir>                   original ModTool res directory
  --editor-files <dir>          original ModTool EditorFiles cache directory
  --texts <file|dir>            texts_<lang>.xml override
  --modtool-dir <dir>           original ModTool distribution folder
  --guid <GUID>, -g <GUID>      GUID to open in catalog-backed editors (defaults:
                                Product 1010253 cotton, Farm 1010262 grain farm,
                                Factory 1010280 concrete factory, Item 110936,
                                Ship 100438 Schooner, Public 1010516 Trade Union;
                                MODTOOL_GUID env overrides the default).
                                Docklands/Research/World Map ignore --guid and open
                                their own workspace, research or session data
  --lang <en|de>                UI/game language (default: en; de/ger/german/
                                deutsch select German)
  --manual-guid                 create $IGUID as an input ($G_MANUAL_GUID = 1)
  --no-load                     do not load assets/workspace (empty editor form)
  --skip-startup                skip the _STARTUP/INILOAD orchestration on an
                                interactive launch (evidence flags already skip it)
  --creator <name>              allocate clone/new GUIDs in this creator's
                                registered range (requires --guid-registry;
                                without both, legacy base 1400000000 is used)
  --guid-registry <file>        Anno 1800 GUID range registry markdown
                                (GuidRanges 1800/guids.md; requires --creator)
  --x <n> --y <n>               window position in pixels (both set; default centred)

TEST / EVIDENCE HELPERS:
  --auto-close-ms <n>           close after n milliseconds
  --dump-report <path>          write native control inspection report
  --exit-after-bind             exit as soon as the editor has bound its data
  --auto-save <path>            Save-As/export target without a file dialog
                                (file for catalog editors, directory for Docklands)
  --show-extras                 show the Farm/Factory Extras window after binding
  --extras-tab <n>              select Extras tab page n after binding

OTHER:
  --help, -h                    show this help

All nine editors and the native tool UIs (QuickLoad, QUICKCHOICE, XML search,
translator, effect list, shared dialogs/pickers, settings, history, icons, mod
manager/composer, asset splitter, demand preview, build-menu/chain editors, ...)
run natively on Win32. What is done and what is left: docs/PORT_PROGRESS.md"#;

fn parse_lang(value: &str) -> Lang {
    match value.to_ascii_lowercase().as_str() {
        "de" | "deutsch" => Lang::German,
        name => name.parse().unwrap_or_default(),
    }
}

fn parse_editor(value: &str) -> Result<EditorKind, String> {
    match value.to_ascii_lowercase().as_str() {
        "product" | "prod" => Ok(EditorKind::Product),
        "farm" => Ok(EditorKind::Farm),
        "factory" | "fact" => Ok(EditorKind::Factory),
        "item" | "items" => Ok(EditorKind::Item),
        "vehicle" | "ship" | "ships" => Ok(EditorKind::Vehicle),
        "public" | "publics" => Ok(EditorKind::Public),
        "docklands" | "dock" => Ok(EditorKind::Docklands),
        "research" => Ok(EditorKind::Research),
        "worldmap" | "world-map" | "session" => Ok(EditorKind::WorldMap),
        other => Err(format!(
            "unknown editor '{other}' (expected product, farm, factory, item, ship/vehicle, public, docklands, research, worldmap)"
        )),
    }
}

fn parse_args() -> Result<LaunchOptions, String> {
    let mut options = LaunchOptions {
        last_editor: true,
        ..LaunchOptions::default()
    };
    let mut args = std::env::args().skip(1).peekable();
    while let Some(arg) = args.next() {
        let mut take_value = |name: &str| -> Result<String, String> {
            args.next()
                .ok_or_else(|| format!("missing value for {name}"))
        };
        match arg.as_str() {
            "--editor" | "-e" => {
                options.editor = parse_editor(&take_value("--editor")?)?;
                options.last_editor = false;
            }
            "--assets" | "-a" => options.assets = Some(PathBuf::from(take_value("--assets")?)),
            "--res" => options.res = Some(PathBuf::from(take_value("--res")?)),
            "--editor-files" => {
                options.editor_files = Some(PathBuf::from(take_value("--editor-files")?))
            }
            "--texts" => options.texts = Some(PathBuf::from(take_value("--texts")?)),
            "--modtool-dir" => {
                options.modtool_dir = Some(PathBuf::from(take_value("--modtool-dir")?))
            }
            "--guid" | "-g" => options.guid = Some(take_value("--guid")?),
            "--lang" => options.lang = parse_lang(&take_value("--lang")?),
            "--manual-guid" => options.manual_guid = true,
            "--no-load" => options.no_load = true,
            "--skip-startup" => options.skip_startup = true,
            "--x" => {
                options.x = Some(
                    take_value("--x")?
                        .parse()
                        .map_err(|_| "--x expects an integer".to_owned())?,
                )
            }
            "--y" => {
                options.y = Some(
                    take_value("--y")?
                        .parse()
                        .map_err(|_| "--y expects an integer".to_owned())?,
                )
            }
            "--auto-close-ms" => {
                options.auto_close_ms = Some(
                    take_value("--auto-close-ms")?
                        .parse()
                        .map_err(|_| "--auto-close-ms expects an integer".to_owned())?,
                )
            }
            "--dump-report" => {
                options.dump_report = Some(PathBuf::from(take_value("--dump-report")?))
            }
            "--exit-after-bind" => options.exit_after_bind = true,
            "--auto-save" => options.auto_save = Some(PathBuf::from(take_value("--auto-save")?)),
            "--show-extras" => options.show_extras = true,
            "--creator" => options.creator = Some(take_value("--creator")?),
            "--guid-registry" => {
                options.guid_registry = Some(PathBuf::from(take_value("--guid-registry")?))
            }
            "--extras-tab" => {
                options.extras_tab = Some(
                    take_value("--extras-tab")?
                        .parse()
                        .map_err(|_| "--extras-tab expects an integer".to_owned())?,
                )
            }
            "--help" | "-h" => {
                println!(
                    "{APP_TITLE} — native Win32 ModTool 5.5 GUI (1:1 AutoIt port, Rust engine)\n\n{HELP_BODY}"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(options)
}

fn main() -> ExitCode {
    modtool_gui::program::timing::mark("program started");
    // Started from a console, the program writes there.
    let console = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0;
    let failed = |error: String, code| {
        eprintln!("error: {error}");
        if cfg!(not(debug_assertions)) && !console {
            message_box(HWND_DESKTOP, &error, APP_TITLE, MB_ICONERROR);
        }
        ExitCode::from(code)
    };
    let options = match parse_args() {
        Ok(options) => options,
        Err(error) => return failed(error, 2),
    };
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => failed(error.to_string(), 1),
    }
}
