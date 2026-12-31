//! Sorting a list by a click on a column header (`WM_NOTIFY` 45070-45073,
//! `_GUICTRLLISTVIEW_SIMPLESORT` 30330).
//!
//! The editors keep their own data next to a list and address it by row
//! number. A row keeps the number it got when it was added; this module knows
//! where every row is shown after the list was sorted.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Globalization::lstrcmpiW;
use windows_sys::Win32::UI::Controls::{
    LVIF_PARAM, LVITEMW, LVM_GETITEMCOUNT, LVM_GETITEMTEXTW, LVM_SETITEMW, LVM_SORTITEMS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

/// Lists a click on the header leaves alone (`$ARRNOSORT`, 44911-44923).
const NEVER_SORTED: [&str; 6] = [
    "$LGODLIKELIST",
    "$LPACKAGES",
    "$PRODPOP_LRESIDENTSLIST",
    "$WMLIST",
    "$WMFLAGS1",
    "$WMFLAGS2",
];

thread_local! {
    /// The number of every shown row, for each list that was sorted.
    static SHOWN: RefCell<HashMap<isize, Vec<usize>>> = RefCell::new(HashMap::new());
    static FIXED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    /// `$G_BSORTSENSE`: one direction for all lists, every click flips it.
    static DESCENDING: Cell<bool> = const { Cell::new(false) };
}

/// Called once for every new list.
pub(crate) fn register(list: HWND, var: &str) {
    if NEVER_SORTED.contains(&var) {
        FIXED.with(|fixed| fixed.borrow_mut().insert(list as isize));
    }
}

/// The list window is gone.
pub(crate) fn unregister(list: HWND) {
    reset(list);
    FIXED.with(|fixed| fixed.borrow_mut().remove(&(list as isize)));
}

/// The list was emptied: rows are shown in the order they are added.
pub(crate) fn reset(list: HWND) {
    SHOWN.with(|shown| shown.borrow_mut().remove(&(list as isize)));
}

/// Where row `row` is shown.
pub(crate) fn position(list: HWND, row: usize) -> usize {
    SHOWN.with(|shown| {
        shown
            .borrow()
            .get(&(list as isize))
            .and_then(|rows| rows.iter().position(|&shown| shown == row))
            .unwrap_or(row)
    })
}

/// The number of the row shown at `position`.
pub(crate) fn row_at(list: HWND, position: usize) -> usize {
    SHOWN.with(|shown| {
        shown
            .borrow()
            .get(&(list as isize))
            .and_then(|rows| rows.get(position).copied())
            .unwrap_or(position)
    })
}

/// A new row, shown at `position` (Windows puts it in the middle of a list
/// with `LVS_SORTASCENDING`); in a sorted list it gets the next free number.
/// Returns `false` for a list without own numbers: there the later rows move
/// down.
pub(crate) fn added(list: HWND, position: usize) -> bool {
    SHOWN.with(|shown| {
        let mut shown = shown.borrow_mut();
        let Some(rows) = shown.get_mut(&(list as isize)) else {
            return false;
        };
        rows.insert(position.min(rows.len()), rows.len());
        true
    })
}

/// The rows with these numbers were deleted; the ones after them move up.
pub(crate) fn removed(list: HWND, gone: &[usize]) {
    SHOWN.with(|shown| {
        if let Some(rows) = shown.borrow_mut().get_mut(&(list as isize)) {
            rows.retain(|row| !gone.contains(row));
            for row in rows {
                *row -= gone.iter().filter(|&&gone| gone < *row).count();
            }
        }
    });
}

/// A click on the header of `column`.
pub(crate) fn header_clicked(list: HWND, column: usize) {
    if FIXED.with(|fixed| fixed.borrow().contains(&(list as isize))) {
        return;
    }
    let count = unsafe { SendMessageW(list, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
    if count == 0 {
        return;
    }
    let descending = DESCENDING.replace(!DESCENDING.get());
    let mut rows: Vec<(Value, usize)> = (0..count)
        .map(|position| (Value::new(&text(list, position, column)), position))
        .collect();
    quick_sort(&mut rows, descending);
    let mut target = vec![0usize; count];
    for (new, (_, old)) in rows.iter().enumerate() {
        target[*old] = new;
    }
    unsafe {
        for (old, new) in target.iter().enumerate() {
            let mut item: LVITEMW = std::mem::zeroed();
            item.mask = LVIF_PARAM;
            item.iItem = old as i32;
            item.lParam = *new as LPARAM;
            SendMessageW(list, LVM_SETITEMW, 0, (&raw const item) as LPARAM);
        }
        SendMessageW(list, LVM_SORTITEMS, 0, by_target as *const () as LPARAM);
    }
    let order: Vec<usize> = rows.iter().map(|(_, old)| row_at(list, *old)).collect();
    SHOWN.with(|shown| shown.borrow_mut().insert(list as isize, order));
}

unsafe extern "system" fn by_target(first: LPARAM, second: LPARAM, _: LPARAM) -> i32 {
    first.cmp(&second) as i32
}

/// Text of a cell, by the position the row is shown at.
pub(crate) fn text(list: HWND, position: usize, column: usize) -> String {
    let mut buffer = [0u16; 4096];
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.iSubItem = column as i32;
    item.pszText = buffer.as_mut_ptr();
    item.cchTextMax = buffer.len() as i32;
    let length =
        unsafe { SendMessageW(list, LVM_GETITEMTEXTW, position, (&raw mut item) as LPARAM) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

/// `StringCompare`: not case sensitive, in the order of the user's language.
/// `Oil Tanker` comes before `O'Mara's Shady Clipper`.
pub(crate) fn compare_names(first: &str, second: &str) -> Ordering {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (first, second) = (wide(first), wide(second));
    unsafe { lstrcmpiW(first.as_ptr(), second.as_ptr()) }.cmp(&0)
}

/// A cell the way the original compares it: a number if the text is one
/// (`StringIsInt`, `StringIsFloat`), else text.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(f64, String),
    Text(String),
}

impl Value {
    fn new(text: &str) -> Self {
        let text = text.trim_end_matches([' ', '\t', '\n', '\u{b}', '\u{c}', '\r', '\0']);
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        let numeric = digits.bytes().any(|byte| byte.is_ascii_digit())
            && digits
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
            && digits.bytes().filter(|&byte| byte == b'.').count() <= 1;
        match text.parse::<f64>() {
            Ok(number) if numeric => Self::Number(number, number.to_string()),
            _ => Self::Text(text.to_owned()),
        }
    }

    fn text(&self) -> &str {
        match self {
            Self::Number(_, text) | Self::Text(text) => text,
        }
    }

    /// Two numbers by value, everything else with `StringCompare` (not case
    /// sensitive, in the order of the user's language).
    fn compare(&self, other: &Self) -> Ordering {
        if let (Self::Number(first, _), Self::Number(second, _)) = (self, other) {
            return first.partial_cmp(second).unwrap_or(Ordering::Equal);
        }
        compare_names(self.text(), other.text())
    }
}

/// `__ARRAYQUICKSORT2D` (5690). It is not stable, so rows with the same value
/// must go through the same steps to end up in the same order.
fn quick_sort(rows: &mut [(Value, usize)], descending: bool) {
    if rows.len() < 2 {
        return;
    }
    let pivot = rows[(rows.len() - 1) / 2].0.clone();
    let compare = |cell: &Value| {
        let order = cell.compare(&pivot);
        if descending { order.reverse() } else { order }
    };
    let (mut left, mut right) = (0isize, rows.len() as isize - 1);
    while left <= right {
        while compare(&rows[left as usize].0).is_lt() {
            left += 1;
        }
        while compare(&rows[right as usize].0).is_gt() {
            right -= 1;
        }
        if left <= right {
            rows.swap(left as usize, right as usize);
            left += 1;
            right -= 1;
        }
    }
    quick_sort(&mut rows[..(right + 1) as usize], descending);
    quick_sort(&mut rows[left as usize..], descending);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apostrophe_hardly_counts_in_names() {
        let mut names = ["O'Mara's Shady Clipper", "Old Nate's Clipper", "oil tanker"];
        names.sort_by(|first, second| compare_names(first, second));
        assert_eq!(
            names,
            ["oil tanker", "Old Nate's Clipper", "O'Mara's Shady Clipper"]
        );
    }

    fn sorted(cells: &[&str], descending: bool) -> Vec<String> {
        let mut rows: Vec<_> = cells
            .iter()
            .enumerate()
            .map(|(index, text)| (Value::new(text), index))
            .collect();
        quick_sort(&mut rows, descending);
        rows.iter().map(|(_, row)| cells[*row].to_owned()).collect()
    }

    #[test]
    fn numbers_sort_by_value_and_text_ignores_case() {
        assert_eq!(
            sorted(&["10", "9", "-1", "2.5"], false),
            ["-1", "2.5", "9", "10"]
        );
        assert_eq!(sorted(&["10", "9", "100"], true), ["100", "10", "9"]);
        assert_eq!(
            sorted(&["beer", "Alpaca", "Bread"], false),
            ["Alpaca", "beer", "Bread"]
        );
        // "1010 " counts as a number, "4ff0" and "1.2.3" do not.
        assert_eq!(Value::new("1010 "), Value::Number(1010.0, "1010".into()));
        assert_eq!(Value::new("4ff0"), Value::Text("4ff0".into()));
        assert_eq!(Value::new("1.2.3"), Value::Text("1.2.3".into()));
        assert_eq!(Value::new("-"), Value::Text("-".into()));
    }

    #[test]
    fn numbering_survives_deleting_and_adding_rows() {
        let list = 0x7777 as HWND;
        SHOWN.with(|shown| shown.borrow_mut().insert(list as isize, vec![2, 0, 3, 1]));
        assert_eq!(position(list, 3), 2);
        assert_eq!(row_at(list, 0), 2);
        removed(list, &[0]);
        assert_eq!(
            [row_at(list, 0), row_at(list, 1), row_at(list, 2)],
            [1, 2, 0]
        );
        added(list, 1);
        assert_eq!(position(list, 3), 1);
        assert_eq!(row_at(list, 2), 2);
        reset(list);
        assert_eq!(position(list, 2), 2);
    }
}
