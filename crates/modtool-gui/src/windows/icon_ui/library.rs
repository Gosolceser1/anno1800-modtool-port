//! "Create icon library" of the Tools menu (`GENICONLIB` 43150).

use std::fs;
use std::path::Path;

use modtool_features::icons::{
    AssetLookups, IconLibrary, IconLibraryReport, generate_icon_library,
};
use modtool_features::translation::GuiTranslations;
use windows_sys::Win32::Foundation::HWND;

use super::MB_ICONERROR;
use crate::program::resources::Resources;
use crate::ui::file_dialog::pick_folder;
use crate::ui::form::{Lang, translate};
use crate::ui::native::message_box;
use crate::windows::popups::{ProgressOptions, ProgressOverlay};

/// `GENICONLIB` (43150) with its progress window.
pub fn create_icon_library(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    library: &IconLibrary,
    destination: &Path,
) -> Result<IconLibraryReport, String> {
    let mut progress =
        ProgressOptions::main(translate(lang, "Creating icon library..."), r"in .\Icons");
    progress.parent = Some(parent);
    let mut progress = ProgressOverlay::open(&progress, resources)?;

    let texts = resources.load_texts(lang).unwrap_or_default();
    let texts = texts.dictionary();
    let local = resources.cache_dir().join("local");
    let translations = GuiTranslations::load(&local.join(lang.gui_file_name())).ok();
    let editor_files = resources.editor_files.clone().unwrap_or_default();
    let lookups = AssetLookups::new(&texts, translations.as_ref(), &editor_files.join("_tAll"));
    generate_icon_library(library, destination, &lookups, &mut |done, total| {
        progress.set_percent((done * 100).checked_div(total).unwrap_or(100) as i32);
    })
    .map_err(|error| error.to_string())
}

/// Tools menu "Create icon library" (52234-52237). True if all icons were created.
pub fn select_and_create_icon_library(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    library: &IconLibrary,
) -> bool {
    let folder = crate::program::paths::home(resources).join("Icons");
    let _ = fs::create_dir_all(&folder);
    let title = translate(lang, "Select destination folder");
    let Some(destination) = pick_folder(parent, &title, &folder) else {
        return false;
    };
    match create_icon_library(parent, lang, resources, library, &destination) {
        Ok(report) => {
            for failure in &report.failed {
                eprintln!("warning: icon library: {failure}");
            }
            report.failed.is_empty()
        }
        Err(error) => {
            message_box(parent, &error, "Icon Library", MB_ICONERROR);
            false
        }
    }
}
