//! The help window (`INITHTML` 68345, `INFOBOX` 68268, `CHECKHTML` 68279).
//! There is one for the whole program; it works next to every other window,
//! also while a dialog blocks the editor.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;

use crate::program::resources::Resources;
use crate::tables::form as window_table;
use crate::ui::browser::Browser;
use crate::ui::form::{Lang, Rect};
use crate::ui::native::{
    CreateOptions, NativeForm, UiEvent, editor_origin, handle_events, keep_focus, message_box,
};

/// Where the browser is in the window (68363).
const PAGE: Rect = Rect {
    x: 4,
    y: 64,
    w: 632,
    h: 478,
};

/// `$WEBURL`
pub const WEBSITE: &str = "https://annomodtool.wixsite.com/main";

/// The buttons and the chapters they open.
const CHAPTERS: [(&str, &str); 10] = [
    ("$IDBUTTON_CONTENT", "content"),
    ("$IDBUTTON_HOME", "title"),
    ("$IDBUTTON_PRODUCT", "producteditor"),
    ("$IDBUTTON_FARM", "farmeditor"),
    ("$IDBUTTON_FACTORY", "factoryeditor"),
    ("$IDBUTTON_ITEM", "itemeditor"),
    ("$IDBUTTON_SHIP", "shipeditor"),
    ("$IDBUTTON_PUBLIC", "publiceditor"),
    ("$IDBUTTON_DOCKLANDS", "docklands"),
    ("$IDBUTTON_RESEARCH", "research"),
];

struct Help {
    browser: Browser,
    form: NativeForm,
    page: PathBuf,
}

thread_local! {
    /// `$HTMLGUI`
    /// Not dropped with the thread: the window needs data that may be gone by then.
    static HELP: ManuallyDrop<RefCell<Option<Help>>> = const { ManuallyDrop::new(RefCell::new(None)) };
}

/// Opens the help at a chapter like `#trigger`, in the middle of the editor or
/// where it was closed.
pub fn show(chapter: &str, lang: Lang, resources: &Resources) {
    show_at(chapter, None, lang, resources);
}

/// The same with the window at a place on the screen.
pub fn show_at(chapter: &str, place: Option<(i32, i32)>, lang: Lang, resources: &Resources) {
    if window().is_none() {
        match open(lang, resources) {
            Ok(help) => drop(HELP.with(|kept| kept.replace(Some(help)))),
            Err(error) => {
                let text = format!("The help cannot be shown: {error}");
                message_box(std::ptr::null_mut(), &text, "ModTool", 0x30);
                return;
            }
        }
    }
    HELP.with(|kept| {
        let help = kept.borrow();
        let Some(help) = help.as_ref() else { return };
        if let Some((x, y)) = place {
            help.form.move_to(x, y);
        }
        help.form.set_topmost(true);
        help.browser
            .navigate(&help.page, chapter.trim_start_matches('#'));
        help.form.show();
    });
}

/// Another language has another page (52970).
pub fn close() {
    drop(HELP.with(|kept| kept.take()));
}

/// The window, open or closed, once it was used.
pub fn window() -> Option<HWND> {
    HELP.with(|kept| kept.borrow().as_ref().map(|help| help.form.hwnd))
}

/// The page and chapter in the window.
pub fn address() -> Option<String> {
    HELP.with(|kept| kept.borrow().as_ref().map(|help| help.browser.address()))
}

/// `html\<language>\modtool.htm`; German if there is none.
fn page(lang: Lang, resources: &Resources) -> Option<PathBuf> {
    let home = crate::program::paths::home(resources);
    let folders = [Some(home), resources.modtool_dir.clone()];
    [lang, Lang::German].iter().find_map(|lang| {
        let file = Path::new("html").join(lang.suffix()).join("modtool.htm");
        let mut files = folders.iter().flatten().map(|folder| folder.join(&file));
        files.find(|file| file.exists())
    })
}

fn open(lang: Lang, resources: &Resources) -> Result<Help, String> {
    let page = page(lang, resources).ok_or("html\\ger\\modtool.htm is missing")?;
    let table = window_table("F49").ok_or("window table missing")?;
    let (x, y) = editor_origin();
    let size = (table.window.width, table.window.height);
    let options = CreateOptions {
        position: Some((x + (1600 - size.0) / 2, y + (692 - size.1) / 2)),
        hidden: true,
        ..CreateOptions::default()
    };
    let form = NativeForm::create(
        &table.window,
        table.controls,
        table.menus,
        resources,
        lang,
        options,
    )?;
    let browser = Browser::open(form.hwnd, PAGE).ok_or("no browser control")?;
    // The page gets the keyboard, not the first button.
    keep_focus(form.hwnd, browser.window());
    handle_events(form.hwnd, on_event);
    Ok(Help {
        browser,
        form,
        page,
    })
}

fn on_event(event: UiEvent) {
    let UiEvent::Command { id, code: 0, .. } = event else {
        return;
    };
    HELP.with(|kept| {
        let help = kept.borrow();
        let Some(help) = help.as_ref() else { return };
        let button = help.form.var_by_control_id(id).unwrap_or_default();
        match button {
            "$IDBUTTON_BACK" => help.browser.back(),
            "$IDBUTTON_FORWARD" => help.browser.forward(),
            "$IDBUTTON_VIDEOS" => crate::program::shell::open(WEBSITE),
            "$IDBUTTON_EXIT" => help.form.hide(),
            _ => {
                if let Some((_, chapter)) = CHAPTERS.iter().find(|(name, _)| *name == button) {
                    help.browser.navigate(&help.page, chapter);
                }
            }
        }
    });
}
