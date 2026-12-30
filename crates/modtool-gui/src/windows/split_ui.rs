//! "Asset Splitter": the game's templates and assets as single files
//! (`CREATESPLITASSETSGUI` 68571, `EXPORTTEMPLATES` 68539, `SPLITASSETS` 68691).

use std::path::{Path, PathBuf};

use modtool_anno::legacy_split::{Language, LocalSource};
use modtool_anno::progress;
use modtool_features::export::{
    ExportTemplatesOptions, SplitAssetsOptions, export_templates, restore_standard_template_filter,
    split_assets, split_template_filter_path,
};
use modtool_features::settings::TextureQuality;
use modtool_features::translation::GameTextDictionary;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Shell::{CSIDL_DESKTOPDIRECTORY, SHGetFolderPathW};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::program::resources::Resources;
use crate::ui::form::{COL_GREEN, COL_RED, Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent};
use crate::ui::tool_dialog::{ToolDialog, create_form, run};
use crate::windows::popups::{ProgressOptions, ProgressOverlay, run_with_status};

const TARGET: &str = "$ITARGETDIR";

struct Splitter<'a> {
    form: NativeForm,
    home: PathBuf,
    lang: Lang,
    resources: &'a Resources,
    messages: Messages,
}

pub(crate) fn open_splitter(parent: HWND, lang: Lang, resources: &Resources) {
    let home = crate::program::paths::home(resources);
    let opened = read_game_files(parent, lang, resources, &home)
        .and_then(|()| Splitter::open(parent, lang, resources, home));
    match opened {
        Ok(window) => drop(run(window, parent, resources)),
        Err(error) => Messages::new(resources, lang, false).error(parent, &error),
    }
}

/// 68577: `RDAEXTRACTFILE` (43862) when the files of the game are missing.
fn read_game_files(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    home: &Path,
) -> Result<(), String> {
    if home.join("source_xml").join("assets.xml").is_file() {
        return Ok(());
    }
    let game = crate::program::paths::game_dir(resources);
    let archive = crate::program::extract::latest_archive(&game.join("maindata"));
    if !game.join("maindata").join(&archive).is_file() {
        return Err(format!("{archive} not found."));
    }
    let quality = TextureQuality::default();
    let mut bar = open_bar(parent, 76, "", "", resources);
    run_with_status(
        |sender| {
            crate::program::extract::extract_game_files(&game, home, quality, &mut |step| {
                let _ = sender.send(step);
            })
        },
        |step| {
            let sub = translate(lang, step.sub) + &step.detail;
            show(&mut bar, step.percent, &translate(lang, step.main), &sub);
        },
    )
}

/// `_PROGRESSON` in the middle of `parent`, moved down by `down`.
fn open_bar(
    parent: HWND,
    down: i32,
    main: &str,
    sub: &str,
    resources: &Resources,
) -> Option<ProgressOverlay> {
    let mut area: RECT = unsafe { std::mem::zeroed() };
    let known = !parent.is_null() && unsafe { GetWindowRect(parent, &mut area) } != 0;
    let options = ProgressOptions {
        parent: (!parent.is_null()).then_some(parent),
        position: known.then_some((
            (area.left + area.right - 460) / 2,
            (area.top + area.bottom - 87) / 2 + down,
        )),
        ..ProgressOptions::main(main, sub)
    };
    ProgressOverlay::open(&options, resources).ok()
}

fn show(bar: &mut Option<ProgressOverlay>, percent: usize, main: &str, sub: &str) {
    if let Some(bar) = bar {
        bar.set_progress(percent as i32, main, sub);
    }
}

/// `@DesktopDir`
fn desktop() -> String {
    let mut path = [0u16; 260];
    let none = std::ptr::null_mut();
    unsafe {
        SHGetFolderPathW(
            none,
            CSIDL_DESKTOPDIRECTORY as i32,
            none,
            0,
            path.as_mut_ptr(),
        )
    };
    String::from_utf16_lossy(path.split(|&unit| unit == 0).next().unwrap_or_default())
}

impl<'a> Splitter<'a> {
    fn open(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        home: PathBuf,
    ) -> Result<Self, String> {
        let form = create_form("F50", parent, lang, resources)?;
        form.set_text(TARGET, &desktop());
        Ok(Self {
            form,
            home,
            lang,
            resources,
            messages: Messages::new(resources, lang, false),
        })
    }

    /// `SOURCE_XML` with the texts of the program's language, else the German
    /// ones (55204).
    fn source(&self) -> LocalSource {
        let folder = self.home.join("source_xml");
        let texts = [self.lang.game_language_name(), "german"].map(Language::from_legacy);
        let language = texts
            .into_iter()
            .find(|texts| texts.texts_path(&folder).is_some_and(|file| file.is_file()));
        LocalSource::from_folder(&folder, &language.unwrap_or(Language::None))
    }

    fn message(&mut self, text: &str, ms: u32, color: u32) {
        self.messages.info(self.form.hwnd, text, ms, color);
    }

    fn standard_filter(&mut self) {
        match restore_standard_template_filter(&self.home) {
            Ok(_) => self.message("Success.", 600, COL_GREEN),
            Err(_) => self.message("Error restoring backup.", 900, COL_RED),
        }
    }

    fn choose_target(&mut self) {
        let title = translate(self.lang, "Select output folder");
        let current = PathBuf::from(self.form.text(TARGET));
        if let Some(folder) = crate::ui::file_dialog::pick_folder(self.form.hwnd, &title, &current)
        {
            self.form.set_text(TARGET, &folder.to_string_lossy());
        }
    }

    /// The buttons "Extract templates" and "Extract assets".
    fn extract(&mut self, extract: impl FnOnce(&Self, &Path) -> Result<PathBuf, String>) {
        let folder = PathBuf::from(self.form.text(TARGET));
        if !folder.exists() {
            return self.message("Invalid output folder.", 900, COL_RED);
        }
        match extract(self, &folder) {
            Ok(written) => {
                self.message("Success.", 600, COL_GREEN);
                // The original opens "Templates" after both buttons.
                let window = self.form.hwnd;
                if self.messages.ask(window, "", "Show target folder?") {
                    crate::program::shell::open(&written.to_string_lossy());
                }
            }
            // The original says "Success." here as well.
            Err(error) => self.messages.error(self.form.hwnd, &error),
        }
    }

    /// `EXPORTTEMPLATES`
    fn templates(&self, folder: &Path) -> Result<PathBuf, String> {
        let options = ProgressOptions {
            parent: Some(self.form.hwnd),
            ..ProgressOptions::main(
                translate(self.lang, "Extracting..."),
                translate(self.lang, "Reading templates.xml..."),
            )
        };
        let _bar = ProgressOverlay::open(&options, self.resources);
        let source = self.source();
        let texts = source.texts.as_deref();
        let written = run_with_status(
            |_: std::sync::mpsc::Sender<()>| {
                let texts =
                    texts.and_then(|file| GameTextDictionary::from_game_texts_xml(file).ok());
                export_templates(&ExportTemplatesOptions {
                    templates_xml: source.templates.clone(),
                    target_dir: folder.to_owned(),
                    dictionary: texts.as_ref(),
                })
            },
            |()| {},
        );
        let report = written.map_err(|error| error.to_string())?;
        Ok(report.templates_dir)
    }

    /// `SPLITASSETS`
    fn assets(&self, folder: &Path) -> Result<PathBuf, String> {
        let mut options = SplitAssetsOptions::new(&self.home, folder, self.source());
        options.subfolders = self.form.is_checked("$CSUBFOLDERS");
        options.fixes = self.form.is_checked("$CFIXBASE");
        options.comments = self.form.is_checked("$CTRANSLATE");
        let text = |key| translate(self.lang, key);
        let reading = text("Reading assets.xml...");
        let start = text("Extracting XML data...");
        let mut bar = open_bar(self.form.hwnd, 0, &start, &reading, self.resources);
        let written = run_with_status(
            |sender| {
                let listener = move |step| drop(sender.send(step));
                progress::with_listener(listener, || split_assets(&options))
            },
            |step: progress::Progress| {
                let (main, sub) = match step.message.as_str() {
                    "Extracting..." => ("Extracting XML data...", reading.as_str()),
                    "Formatting..." => ("Formatting XML data...", " "),
                    file if file.contains(".xml") => ("Completing inheritances...", file),
                    _ => return,
                };
                let percent = 100 * step.current / step.total.max(1);
                show(&mut bar, percent, &text(main), sub);
            },
        );
        let report = written.map_err(|error| error.to_string())?;
        Ok(report.assets_dir)
    }
}

impl ToolDialog for Splitter<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } | UiEvent::Key { vk: 0x1B, .. } => return true,
            UiEvent::Command { id, code: 0, .. } => match self.form.var_by_control_id(id) {
                Some("$BTSTANDARD") => self.standard_filter(),
                Some("$BTLISTTEMPLATES") => {
                    let list = split_template_filter_path(&self.home);
                    crate::program::shell::open(&list.to_string_lossy());
                }
                Some("$BTTARGETDIR") => self.choose_target(),
                Some("$BTHELPSPLIT") => {
                    crate::windows::help::show("#splitter", self.lang, self.resources);
                }
                Some("$BTEXTRACTTEMPLATES") => self.extract(Self::templates),
                Some("$BTCREATESPLITS") => self.extract(Self::assets),
                Some("$BTEXIT") => return true,
                _ => {}
            },
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::ptr::null_mut;

    use super::*;
    use crate::test_drive::{Drive, ESCAPE, help_shows};

    #[test]
    fn templates_and_assets_become_single_files() {
        let temp = tempfile::tempdir().expect("tempdir");
        let write = |path: &str, text: &str| {
            let path = temp.path().join(path);
            fs::create_dir_all(path.parent().expect("folder")).expect("folder");
            fs::write(path, text).expect("file");
        };
        let template = |name| {
            format!(
                "<Template>\n<Name>{name}</Name>\n<Properties>\n<Standard>\n\
                 <Version>main</Version>\n</Standard>\n</Properties>\n</Template>\n"
            )
        };
        let templates = template("Guildhouse") + &template("Product");
        let xml = format!("<Templates>\n<Group>\n{templates}</Group>\n</Templates>");
        write("home/source_xml/templates.xml", &xml);
        write(
            "home/source_xml/properties.xml",
            "<Properties><DefaultValues/></Properties>",
        );
        let asset = |template, guid| {
            format!(
                "<Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID>\
                 <Name>name</Name></Standard></Values></Asset>"
            )
        };
        let assets = asset("Guildhouse", 1001) + &asset("Product", 1003);
        write(
            "home/source_xml/assets.xml",
            &format!("<Assets>{assets}</Assets>"),
        );
        let texts = "<TextExport><Texts><Text><GUID>1001</GUID><Text>My House</Text></Text>\
                     </Texts></TextExport>";
        write("home/source_xml/texts_german.xml", texts);
        write("home/bin/assetsplit.txt", "Guildhouse\n");
        let page = format!("shipped/html/{}/modtool.htm", Lang::English.suffix());
        write(&page, "<html></html>");

        let mut resources = Resources::discover(None, None, None, None, None);
        resources.modtool_dir = Some(temp.path().join("shipped"));
        let home = temp.path().join("home");
        let null = null_mut();
        read_game_files(null, Lang::English, &resources, &home).expect("nothing to read");
        let window = Splitter::open(null, Lang::English, &resources, home.clone());
        let mut window = window.expect("window");
        window.messages = Messages::new(&resources, Lang::English, true);
        assert_eq!(window.form.text(TARGET), desktop());
        assert!(Path::new(&desktop()).is_dir());

        let filter = home.join("bin/assetsplit.txt");
        window.click_on("$BTSTANDARD");
        assert_eq!(window.messages.last(), Some("Error restoring backup."));
        write("home/bin/assetsplit.Backup", "Guildhouse\nProduct\n");
        window.click_on("$BTSTANDARD");
        assert_eq!(window.messages.last(), Some("Success."));
        let standard = fs::read_to_string(filter).expect("filter");
        assert_eq!(standard, "Guildhouse\nProduct\n");
        window.click_on("$BTLISTTEMPLATES");
        window.click_on("$BTHELPSPLIT");
        help_shows("#splitter");

        let out = temp.path().join("out");
        window.form.set_text(TARGET, &out.to_string_lossy());
        for button in ["$BTEXTRACTTEMPLATES", "$BTCREATESPLITS"] {
            window.click_on(button);
            assert_eq!(window.messages.last(), Some("Invalid output folder."));
        }
        fs::create_dir(&out).expect("out");
        window.click_on("$BTEXTRACTTEMPLATES");
        assert_eq!(window.messages.last(), Some("Show target folder?"));
        assert!(out.join("Templates/Guildhouse.xml").is_file());
        assert!(out.join("Templates/Product.xml").is_file());

        window.click_on("$BTCREATESPLITS");
        assert_eq!(window.messages.last(), Some("Show target folder?"));
        let split = out.join("Assets");
        assert!(split.join("Guildhouse/1001 [My House].xml").is_file());
        assert!(split.join("Product").is_dir() && !split.join("BaseAssetGUID").exists());
        window.form.set_checked("$CSUBFOLDERS", false);
        window.click_on("$BTCREATESPLITS");
        assert!(split.join("1001 [My House].xml").is_file());
        assert!(!split.join("Product").exists());

        fs::remove_dir_all(home.join("source_xml")).expect("no game files");
        window.click_on("$BTCREATESPLITS");
        assert_ne!(window.messages.last(), Some("Show target folder?"));
        assert!(read_game_files(null, Lang::English, &resources, &home).is_err());
        assert!(window.click_on("$BTEXIT") && window.press(ESCAPE) && window.close_window());
    }
}
