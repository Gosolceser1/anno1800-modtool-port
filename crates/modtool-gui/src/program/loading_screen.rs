//! The window with "Loading..." that covers the editor until the next one has
//! loaded its object (`SHOWEMPTYGUI` 65987, `HIDEEMPTYGUI` 66000).

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use image::RgbaImage;
use windows_sys::Win32::Foundation::HWND;

use crate::program::app::EditorKind;
use crate::program::resources::Resources;
use crate::tables::form as window_table;
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{ControlSpec, Lang, Rect};
use crate::ui::native::{CreateOptions, NativeForm, WaitCursor, editor_origin, pump_messages};
use crate::ui::pictures;

struct LoadingScreen {
    // The old editor gets its colours back before this window goes away.
    _old_editor: ModalDesaturation,
    _cursor: WaitCursor,
    form: NativeForm,
}

thread_local! {
    /// `$EMPTYGUI`
    /// Not dropped with the thread: the window needs data that may be gone by then.
    static SHOWN: ManuallyDrop<RefCell<Option<LoadingScreen>>> = const { ManuallyDrop::new(RefCell::new(None)) };
}

/// Where the picture of the next editor is drawn (65983).
const PICTURE: Rect = Rect {
    x: 0,
    y: 40,
    w: 1448,
    h: 652,
};

/// Covers `old_editor`, which may be null, until [`hide`]. `editor` chooses
/// the picture. Does nothing while the window is already open.
pub fn show(editor: EditorKind, old_editor: HWND, lang: Lang, resources: &Resources) {
    // The world map opens over the editor; `$G_FLICKER` turns this off.
    let off = modtool_features::settings::Settings::load(&crate::program::paths::home(resources))
        .is_ok_and(|load| load.settings.switch_effect);
    if window().is_some() || editor == EditorKind::WorldMap || off {
        return;
    }
    crate::program::timing::mark("loading picture: begin");
    let old_editor = ModalDesaturation::fixed(old_editor, resources, -50, -25);
    let form = match open(editor, lang, resources) {
        Ok(form) => form,
        Err(error) => return eprintln!("warning: loading window: {error}"),
    };
    form.show();
    form.set_topmost(true);
    let _cursor = WaitCursor::over(form.hwnd);
    // The program is busy from now on, so paint it here.
    pump_messages(0);
    crate::program::timing::mark("loading picture: shown");
    let screen = LoadingScreen {
        _old_editor: old_editor,
        _cursor,
        form,
    };
    drop(SHOWN.with(|kept| kept.replace(Some(screen))));
}

/// Shows an editor that has loaded its object and takes the loading window
/// away. `welcome`: with the help after the first start.
pub fn reveal(editor: &NativeForm, welcome: bool, lang: Lang, resources: &Resources) {
    crate::program::timing::mark("editor: ready to be shown");
    editor.show();
    hide();
    crate::program::timing::mark("editor: shown");
    crate::program::timing::write(&crate::program::paths::home(resources));
    if welcome
        && let Some(chapter) = crate::program::session::welcome_anchor_if_due(resources, lang)
    {
        crate::windows::help::show(&chapter, lang, resources);
    }
}

pub fn hide() {
    drop(SHOWN.with(|kept| kept.take()));
}

/// The window, while it is open.
pub fn window() -> Option<HWND> {
    SHOWN.with(|kept| kept.borrow().as_ref().map(|screen| screen.form.hwnd))
}

/// `DISPLAYWINDOW` (65929)
fn open(editor: EditorKind, lang: Lang, resources: &Resources) -> Result<NativeForm, String> {
    let table = window_table("F45").ok_or("window table missing")?;
    let picture = match editor {
        EditorKind::Product => "empty_product.jpg",
        EditorKind::Farm => "empty_farm.jpg",
        EditorKind::Factory => "empty_factory.jpg",
        EditorKind::Item => "empty_item.jpg",
        EditorKind::Vehicle => "empty_vehicle.jpg",
        EditorKind::Public => "empty_public.jpg",
        _ => "empty_back.jpg",
    };
    let options = CreateOptions {
        position: Some(editor_origin()),
        hidden: true,
        ..CreateOptions::default()
    };
    let controls = controls(table.controls, picture);
    let form = NativeForm::create(
        &table.window,
        controls,
        table.menus,
        resources,
        lang,
        options,
    )?;
    if let Some(image) = large_picture(picture, resources) {
        form.set_image_rgba("$EMPTYBACK", &image);
    }
    Ok(form)
}

/// A picture in the size of the window; making it takes longer than showing it.
fn large_picture(picture: &'static str, resources: &Resources) -> Option<Rc<RgbaImage>> {
    thread_local! {
        static MADE: RefCell<HashMap<&'static str, Rc<RgbaImage>>> = RefCell::default();
    }
    if let Some(image) = MADE.with_borrow(|made| made.get(picture).cloned()) {
        return Some(image);
    }
    let image = crate::windows::icon_ui::decode_image(&resources.res_file(picture)?).ok()?;
    let image = pictures::resized(&image, PICTURE.w as u32, PICTURE.h as u32);
    let image = Rc::new(image);
    MADE.with_borrow_mut(|made| made.insert(picture, image.clone()));
    Some(image)
}

/// The table has a picture for every editor; keep the one that is shown.
fn controls(table: &[ControlSpec], picture: &'static str) -> &'static [ControlSpec] {
    thread_local! {
        static KEPT: RefCell<HashMap<&'static str, &'static [ControlSpec]>> = RefCell::default();
    }
    KEPT.with_borrow_mut(|kept| {
        *kept.entry(picture).or_insert_with(|| {
            let mut controls = table.to_vec();
            controls.retain(|control| control.var != "$EMPTYBACK" || control.image == picture);
            for control in &mut controls {
                if control.var == "$EMPTYBACK" {
                    control.rect = PICTURE;
                }
            }
            controls.leak()
        })
    })
}
