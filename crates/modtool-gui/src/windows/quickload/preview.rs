//! The item preview to the left of the list (`QUICKPREVIEW_INTERNAL` 46135).

use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetWindowLongPtrW, SendMessageW, SetWindowLongPtrW, WM_SETFONT,
};

use super::lists::Lists;
use crate::editors::object_icon::DEFAULT_BACKDROP;
use crate::ui::control_table::{Table, bookman};
use crate::ui::form::{FontSpec, Kind, Rect, translate};
use crate::ui::native::NativeForm;
use crate::windows::item_preview::{
    LEFT, Place, Property, build, document_of, load_properties, object_file, read_document,
};

/// Width of the strip.
pub(super) const WIDTH: i32 = 360;
/// Enough for a description and a value on each line.
const LINES: usize = 60;
const FRAME: [&str; 4] = ["$FRAME_T", "$FRAME_B", "$FRAME_L", "$FRAME_R"];
const HEADER: [&str; 4] = ["$PREVICON", "$BKLABEL", "$PREVNAME", "$PREVKIND"];

/// The hidden controls. The original creates them for every object.
pub(super) fn add_controls(specs: &mut Table) {
    let frame = [
        Rect::new(13, 51, 357, 1),
        Rect::new(13, 595, 357, 1),
        Rect::new(13, 51, 1, 545),
        Rect::new(369, 51, 1, 545),
    ];
    for (var, rect) in FRAME.into_iter().zip(frame) {
        let line = specs.add(Kind::Label, var, "", rect, bookman(10.0, 200));
        line.bg = 0;
        line.visible = false;
    }
    specs
        .picture_button(HEADER[0], "", Rect::new(14, 52, 64, 64), "")
        .visible = false;
    let plain = FontSpec::DEFAULT;
    let bold = FontSpec::new(11.0, 800, "Arial");
    for (var, rect, font) in [
        (HEADER[1], Rect::new(84, 53, 280, 64), plain),
        (HEADER[2], Rect::new(88, 58, 276, 18), bold),
        (HEADER[3], Rect::new(88, 76, 276, 24), plain),
    ] {
        specs.add(Kind::Label, var, "", rect, font).visible = false;
    }
    for index in 0..LINES {
        let var: &'static str = Box::leak(line_var(index).into_boxed_str());
        let rect = Rect::new(20, 138, 1, 1);
        let label = specs.add(Kind::Label, var, "", rect, plain);
        label.fg = 0;
        label.visible = false;
    }
}

fn line_var(index: usize) -> String {
    format!("$CTARR_PREVIEW[{index}]")
}

pub(super) struct Strip {
    properties: Vec<Property>,
}

impl Strip {
    pub fn new(lists: &Lists<'_>) -> Self {
        Self {
            properties: load_properties(lists.icons.resources),
        }
    }

    /// Show an object. Without its data the strip keeps the last one.
    pub fn show(&self, form: &NativeForm, lists: &Lists<'_>, guid: &str) {
        let icons = &lists.icons;
        let Some(document) = object_file(&lists.library(), guid)
            .and_then(|path| read_document(&path))
            .or_else(|| {
                let loaded = icons.loaded?;
                document_of(loaded, loaded.node_of(loaded.find_object(guid)?)?)
            })
        else {
            return;
        };
        let place = Place::Strip;
        let Some(preview) = build(&document, &self.properties, icons.texts, icons.lang, place)
        else {
            return;
        };
        let (kind, color) = match &preview.rarity {
            Some(rarity) => (translate(icons.lang, rarity), 0x00FF_FFFF),
            None => {
                let template = lists.template(guid);
                (format!("{template}, {}", icons.region(guid)), 0)
            }
        };
        let place = |var: &str, rect: Rect| {
            if let Some(hwnd) = form.hwnd_by_var(var) {
                form.set_rect(hwnd, rect.x, rect.y, rect.w, rect.h);
            }
        };
        place(HEADER[2], Rect::new(88, 58, 276, preview.name_height));
        place(HEADER[3], Rect::new(88, 58 + preview.name_height, 276, 24));
        for var in &HEADER[1..] {
            form.set_bk_color_var(var, Some(preview.color));
            form.set_fg_color_var(var, Some(color));
        }
        form.set_text(HEADER[2], &preview.name);
        form.set_text(HEADER[3], &kind);
        if !icons.set_pure_png(form, HEADER[0], guid, DEFAULT_BACKDROP) {
            icons.set_res_png(form, HEADER[0], DEFAULT_BACKDROP);
        }
        for var in FRAME.iter().chain(&HEADER) {
            form.set_visible_var(var, true);
        }
        for index in 0..LINES {
            let var = line_var(index);
            let Some(label) = preview.labels.get(index) else {
                form.set_visible_var(&var, false);
                continue;
            };
            place(&var, label.rect);
            if let Some(hwnd) = form.hwnd_by_var(&var) {
                let FontSpec { pt, weight, face } = label.font;
                let font = crate::ui::native::font(pt, weight, face);
                // The values stand at the right edge: SS_RIGHT.
                let right = if label.rect.x > LEFT { 2 } else { 0 };
                unsafe {
                    let style = GetWindowLongPtrW(hwnd, GWL_STYLE) & !3;
                    SetWindowLongPtrW(hwnd, GWL_STYLE, style | right);
                    SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
                }
            }
            form.set_text(&var, &label.text);
            form.set_visible_var(&var, true);
        }
    }
}
