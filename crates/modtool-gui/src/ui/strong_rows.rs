//! List rows drawn bold and dark blue. The item editor shows reward pools
//! among an item's origins this way (`WM_NOTIFY` 44946–44962); like there, a
//! row is looked at while it is drawn.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{CreateFontW, SelectObject};
use windows_sys::Win32::UI::Controls::NMLVCUSTOMDRAW;

use crate::ui::form::G_LVFONT;
use crate::ui::list_order;
use crate::ui::native::wide;

/// `COLORREF` of RGB(0x40, 0x40, 0x60).
const TEXT_COLOR: u32 = 6_307_904;

struct StrongRows {
    column: usize,
    values: HashSet<String>,
}

thread_local! {
    static LISTS: RefCell<HashMap<isize, StrongRows>> = RefCell::new(HashMap::new());
    /// `$LVFONTHILIGHT1` (39685).
    static FONT: isize = unsafe {
        let face = wide(G_LVFONT);
        CreateFontW(16, 0, 0, 0, 800, 0, 0, 0, 1, 0, 0, 0, 0, face.as_ptr()) as isize
    };
}

/// From now on rows with one of `values` in `column` are drawn bold.
pub(crate) fn set(list: HWND, column: usize, values: HashSet<String>) {
    LISTS.with_borrow_mut(|lists| lists.insert(list as isize, StrongRows { column, values }));
}

pub(crate) fn remove(list: HWND) {
    LISTS.with_borrow_mut(|lists| lists.remove(&(list as isize)));
}

pub(crate) fn has(list: HWND) -> bool {
    LISTS.with_borrow(|lists| lists.contains_key(&(list as isize)))
}

/// Set the font and colour for the row that is about to be drawn; `false` for
/// an ordinary row.
pub(crate) fn prepare(draw: &mut NMLVCUSTOMDRAW) -> bool {
    let list = draw.nmcd.hdr.hwndFrom;
    let strong = LISTS.with_borrow(|lists| {
        lists.get(&(list as isize)).is_some_and(|rows| {
            let value = list_order::text(list, draw.nmcd.dwItemSpec, rows.column);
            rows.values.contains(value.trim())
        })
    });
    if strong {
        draw.clrText = TEXT_COLOR;
        FONT.with(|&font| unsafe { SelectObject(draw.nmcd.hdc, font as _) });
    }
    strong
}
