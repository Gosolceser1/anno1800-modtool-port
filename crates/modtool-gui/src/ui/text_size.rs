//! The room a text needs (`_STRINGSIZE` 37168).

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Gdi::{
    ANSI_CHARSET, GetDC, GetTextExtentPoint32W, HDC, ReleaseDC, SelectObject,
};

/// Width and height of `text`. When a line is wider than `max_width` (0 for no
/// limit), all lines are wrapped at spaces and `max_width` is the width.
pub fn string_size(text: &str, pt: f32, weight: u16, face: &str, max_width: i32) -> (i32, i32) {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let screen = unsafe { GetDC(null_mut()) };
    // Labels have the default character set, the original measures with this one.
    let font = crate::ui::native::font_of(pt, weight, face, ANSI_CHARSET);
    let old_font = unsafe { SelectObject(screen, font) };
    let sizes: Vec<SIZE> = text.split('\n').map(|line| extent(screen, line)).collect();
    let widest = sizes.iter().map(|size| size.cx).max().unwrap_or(0);
    let line_height = extent(screen, "X").cy;
    let (width, lines) = if max_width == 0 || widest <= max_width {
        (widest, sizes.len())
    } else {
        let fits = |part: &str| extent(screen, part).cx < max_width - 4;
        let lines = text.split('\n').map(|line| wrapped_lines(line, fits)).sum();
        (max_width, lines)
    };
    unsafe {
        SelectObject(screen, old_font);
        ReleaseDC(null_mut(), screen);
    }
    (width, lines as i32 * line_height + 4)
}

fn extent(dc: HDC, text: &str) -> SIZE {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE { cx: 0, cy: 0 };
    unsafe { GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size) };
    size
}

/// Number of lines after wrapping. The original gives up at a word that does
/// not fit on a line and shows nothing; here the word is broken.
fn wrapped_lines(line: &str, fits: impl Fn(&str) -> bool) -> usize {
    let mut rest = line;
    let mut count = 1;
    while let Some(end) = line_end(rest, &fits) {
        rest = rest[end..].trim_start();
        count += 1;
    }
    count
}

/// Where the first line of `text` ends, `None` when all of it fits.
fn line_end(text: &str, fits: impl Fn(&str) -> bool) -> Option<usize> {
    let mut last_space = 0;
    for (start, letter) in text.char_indices() {
        if letter == ' ' {
            last_space = start;
        }
        let end = start + letter.len_utf8();
        if !fits(&text[..end]) {
            return Some(match (last_space, start) {
                (0, 0) => end,
                (0, start) => start,
                (space, _) => space,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten letters fit on a line.
    fn lines(text: &str) -> usize {
        wrapped_lines(text, |part| part.len() <= 10)
    }

    #[test]
    fn wraps_at_spaces() {
        assert_eq!(lines(""), 1);
        assert_eq!(lines("ten  chars"), 1);
        assert_eq!(lines("one two three four"), 2);
        assert_eq!(lines("one two three four five"), 3);
    }

    #[test]
    fn breaks_a_long_word() {
        assert_eq!(lines("abcdefghijklmnopqrstuvwxyz"), 3);
    }

    #[test]
    fn measures_lines_and_the_limit() {
        let (width, height) = string_size("Hi", 11.0, 200, "Arial", 0);
        let (_, two_lines) = string_size("Hi\nHi", 11.0, 200, "Arial", 0);
        assert!(width > 0);
        assert_eq!(two_lines - 4, 2 * (height - 4));
        let long = "word ".repeat(40);
        let (width, wrapped) = string_size(&long, 11.0, 200, "Arial", 160);
        assert_eq!(width, 160);
        assert!(wrapped > two_lines);
    }
}
