//! Blocks a window while a dialog is open on it and, if the user wants that,
//! takes out its colours (`DESATURATEGUI_ON` 74559, `DESATURATEGUI_OFF` 74541).

use std::cell::Cell;
use std::ptr::null_mut;

use image::RgbaImage;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, SelectObject, UpdateWindow};
use windows_sys::Win32::System::SystemServices::SS_BITMAP;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, FindWindowExW, GetClientRect, HWND_TOP, IsWindow,
    PW_RENDERFULLCONTENT, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos,
    WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};
use windows_sys::w;

use crate::program::resources::Resources;
use crate::ui::form::Kind;
use crate::ui::pictures::{self, Picture};

#[link(name = "user32")]
unsafe extern "system" {
    // windows-sys only has it in a feature for printing.
    fn PrintWindow(window: HWND, target: *mut std::ffi::c_void, flags: u32) -> i32;
}

const PW_CLIENTONLY: u32 = 1;
const STEP: i32 = -20;
/// Title of the picture that covers the window.
const COVER: windows_sys::core::PCWSTR = w!("ModTool desaturated");

thread_local! {
    /// `$G_DESATURATEGUI`: only one window at a time loses its colours.
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static TEST_SETTING: Cell<Option<i32>> = const { Cell::new(None) };
}

/// The blocked window under a dialog. It works again when this is dropped.
#[derive(Debug)]
pub struct ModalDesaturation {
    /// Null when the window was blocked before.
    parent: HWND,
    /// Shows the window without its colours, or null.
    cover: HWND,
    picture: Option<Picture>,
}

impl ModalDesaturation {
    /// Only blocks the window.
    pub fn block(parent: HWND) -> Self {
        Self::unconditional(parent, 0, STEP)
    }

    /// Takes out as much colour as the setting says (0, the default, is none).
    pub fn on(parent: HWND, resources: &Resources) -> Self {
        Self::unconditional(parent, setting(resources), STEP)
    }

    /// For a window without a loop of its own: with the setting 0 the editor
    /// stays usable beside it (74560).
    pub fn if_set(parent: HWND, resources: &Resources) -> Option<Self> {
        (setting(resources) != 0).then(|| Self::on(parent, resources))
    }

    /// A fixed amount, unless the setting is 0.
    pub fn fixed(parent: HWND, resources: &Resources, saturation: i32, step: i32) -> Self {
        let on = setting(resources) != 0;
        Self::unconditional(parent, if on { saturation } else { 0 }, step)
    }

    /// Whatever the setting says (`GUITRANSLATOR` 74593).
    pub fn unconditional(parent: HWND, saturation: i32, step: i32) -> Self {
        let mut effect = Self {
            parent: null_mut(),
            cover: null_mut(),
            picture: None,
        };
        if unsafe { IsWindow(parent) } == 0 {
            return effect;
        }
        if saturation != 0
            && !ACTIVE.get()
            && let Some(image) = capture(parent)
        {
            effect.fade(parent, image, saturation, step);
        }
        let was_blocked = unsafe { EnableWindow(parent, 0) } != 0;
        if !was_blocked {
            effect.parent = parent;
        }
        effect
    }

    /// Whether this blocks the window.
    pub fn active(&self) -> bool {
        !self.parent.is_null()
    }

    fn fade(&mut self, parent: HWND, mut image: RgbaImage, saturation: i32, step: i32) {
        let (width, height) = (image.width() as i32, image.height() as i32);
        self.cover = unsafe {
            CreateWindowExW(
                WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                w!("STATIC"),
                COVER,
                WS_CHILD | SS_BITMAP,
                0,
                0,
                width,
                height,
                parent,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if self.cover.is_null() {
            return;
        }
        ACTIVE.set(true);
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        for amount in (0..)
            .map(|index| index * step)
            .take_while(|&s| s >= saturation)
        {
            desaturate(&mut image, amount);
            self.picture = Picture::new(&image).map(|picture| picture.show(self.cover, Kind::Pic));
            unsafe {
                SetWindowPos(self.cover, HWND_TOP, 0, 0, width, height, flags);
                UpdateWindow(self.cover);
            }
        }
    }
}

impl Drop for ModalDesaturation {
    fn drop(&mut self) {
        if !self.cover.is_null() {
            unsafe { DestroyWindow(self.cover) };
            ACTIVE.set(false);
        }
        if self.active() {
            unsafe {
                EnableWindow(self.parent, 1);
                SetForegroundWindow(self.parent);
            }
        }
    }
}

/// `$G_DESATURATE_VALUE`
fn setting(resources: &Resources) -> i32 {
    TEST_SETTING.get().unwrap_or_else(|| {
        modtool_features::settings::Settings::load(&crate::program::paths::home(resources))
            .map_or(0, |load| load.settings.desaturate_value)
    })
}

/// For tests: another setting than the one in the file, on this thread.
pub fn set_test_setting(value: Option<i32>) {
    TEST_SETTING.set(value);
}

/// Whether `window` is shown without its colours.
pub fn is_desaturated(window: HWND) -> bool {
    !unsafe { FindWindowExW(window, null_mut(), w!("STATIC"), COVER) }.is_null()
}

/// What the window shows, also where another one covers it.
///
/// Windows is asked for the finished picture first. For a window that was shown a moment ago,
/// or while the computer is busy, it hands back a picture into which nothing was drawn and
/// calls that a success; then the window draws itself. A picture that is still empty is not
/// used: the window stays in colour rather than turning black under the dialog.
fn capture(window: HWND) -> Option<RgbaImage> {
    print(window, PW_CLIENTONLY | PW_RENDERFULLCONTENT).or_else(|| print(window, PW_CLIENTONLY))
}

fn print(window: HWND, flags: u32) -> Option<RgbaImage> {
    let mut area: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(window, &mut area) };
    let picture = Picture::new(&RgbaImage::new(area.right as u32, area.bottom as u32))?;
    let drawn = unsafe {
        let target = CreateCompatibleDC(null_mut());
        let old = SelectObject(target, picture.handle());
        let drawn = PrintWindow(window, target, flags);
        SelectObject(target, old);
        DeleteDC(target);
        drawn != 0
    };
    let mut image = pictures::pixels(picture.handle()).filter(|image| drawn && !is_blank(image))?;
    for pixel in image.pixels_mut() {
        pixel.0[3] = 255;
    }
    Some(image)
}

/// Nothing was drawn into the picture: it is as black as it was made.
fn is_blank(image: &RgbaImage) -> bool {
    image.pixels().all(|pixel| pixel.0[..3] == [0, 0, 0])
}

/// GDI+ effect "hue, saturation, lightness" with a negative saturation: moves
/// the colours towards the grey of the same lightness.
fn desaturate(image: &mut RgbaImage, saturation: i32) {
    let keep = 1.0 + saturation as f32 / 100.0;
    for pixel in image.pixels_mut() {
        let [r, g, b, _] = pixel.0;
        let grey = (f32::from(r.max(g).max(b)) + f32::from(r.min(g).min(b))) / 2.0;
        for channel in &mut pixel.0[..3] {
            *channel = (grey + (f32::from(*channel) - grey) * keep).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_into_which_nothing_was_drawn_is_told_from_a_drawn_one() {
        let mut image = RgbaImage::new(4, 3);
        assert!(is_blank(&image));
        // The see-through part says nothing: Windows leaves it at 0 in a drawn picture too.
        image.put_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
        assert!(is_blank(&image));
        image.put_pixel(3, 2, image::Rgba([0, 0, 1, 0]));
        assert!(!is_blank(&image));
    }

    /// A window that was shown this moment: Windows has been seen to hand back a black picture
    /// for it and to call that a success (the first of six tries, 40 ms apart, on 2027-01-01).
    /// The window drawing itself is right from the first moment, and so is what is taken.
    #[test]
    fn a_window_shown_this_moment_is_pictured_as_it_is() {
        use crate::ui::form::{Lang, WindowSpec};
        use crate::ui::native::{CreateOptions, NativeForm, pump_messages};
        let window = WindowSpec {
            title: "",
            width: 120,
            height: 60,
            style: 0x8000_0000, // WS_POPUP
            exstyle: 0,
            color_key: 0,
            background: 0x00C8_6432,
            function: "TEST",
            source_line: 0,
        };
        let resources = Resources::discover(None, None, None, None, None);
        let options = CreateOptions::default();
        let form =
            NativeForm::create(&window, &[], &[], &resources, Lang::English, options).unwrap();
        form.show();
        pump_messages(0);
        let colour = [200, 100, 50, 255];
        // The window draws itself: right from the first moment.
        let own = print(form.hwnd, PW_CLIENTONLY).map(|image| image.get_pixel(10, 10).0);
        assert_eq!(own, Some(colour));
        // The finished picture of Windows may not be there yet, but it is never a wrong one.
        let full = print(form.hwnd, PW_CLIENTONLY | PW_RENDERFULLCONTENT);
        assert!(full.is_none_or(|image| image.get_pixel(10, 10).0 == colour));
        let taken = capture(form.hwnd).map(|image| image.get_pixel(10, 10).0);
        assert_eq!(taken, Some(colour));
    }

    /// The expected colours were read from GDI+.
    #[test]
    fn colours_fade_like_with_gdi_plus() {
        for (colour, amounts, expected) in [
            ([255, 0, 0], &[-100][..], [127, 127, 127]),
            ([255, 0, 0], &[-50], [190, 64, 64]),
            ([200, 100, 50], &[-50], [162, 112, 88]),
            ([0, 0, 255], &[-50], [64, 64, 190]),
            ([0, 255, 0], &[-50], [64, 190, 66]),
            ([200, 100, 50], &[-25], [181, 105, 69]),
            ([255, 0, 0], &[0, -25, -50], [174, 80, 80]),
        ] {
            let [r, g, b] = colour;
            let mut image = RgbaImage::from_pixel(1, 1, image::Rgba([r, g, b, 255]));
            for &amount in amounts {
                desaturate(&mut image, amount);
            }
            let faded = image.get_pixel(0, 0).0;
            for (faded, expected) in faded.iter().zip(expected) {
                assert!(
                    faded.abs_diff(expected) <= 2,
                    "{colour:?} {amounts:?}: {faded}"
                );
            }
        }
    }
}
