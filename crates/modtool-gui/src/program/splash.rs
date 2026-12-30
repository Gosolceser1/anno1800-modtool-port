//! The pictures shown while the program works: the title with the turning
//! wheel (`TITLESPLASH` 43308) and the wait picture (`SHOWWAITSPLASH` 52886).

use std::fs::File;
use std::io::BufReader;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, RgbaImage, imageops};
use windows_sys::Win32::Foundation::HWND;

use crate::program::resources::Resources;
use crate::tables::form as window_table;
use crate::ui::form::Lang;
use crate::ui::native::{CreateOptions, NativeForm, editor_origin};
use crate::ui::pictures;
use crate::windows::icon_ui::decode_image;

/// Title of the program.
pub const TITLE: &str = "bigback3.bmp";
/// Title while the game files are extracted.
pub const TITLE_EXTRACTING: &str = "bigback4.bmp";

/// The title of the program, in the middle of where the editor opens.
pub struct TitleSplash {
    // Has to stop before its window goes away.
    _wheel: Option<Wheel>,
    pub form: NativeForm,
    pub picture: &'static str,
}

impl TitleSplash {
    pub fn open(picture: &'static str, resources: &Resources) -> Result<Self, String> {
        let form = open_window("F05", (426, 51), null_owner(), Lang::English, resources)?;
        form.set_image("$BACKPIC", resources, picture);
        form.show();
        let wheel = form
            .hwnd_by_var("$BACKPIC")
            .zip(wheel_frames(picture, resources))
            .map(|(control, frames)| Wheel::start(control, frames));
        Ok(Self {
            _wheel: wheel,
            form,
            picture,
        })
    }
}

/// Place of the wheel in the title.
const WHEEL: (i32, i32) = (298, 425);

/// The frames of the wheel, each on its part of the title.
fn wheel_frames(title: &str, resources: &Resources) -> Option<Vec<(RgbaImage, Duration)>> {
    let title = decode_image(&resources.res_file(title)?).ok()?;
    let file = BufReader::new(File::open(resources.res_file("wheel.gif")?).ok()?);
    let frames = GifDecoder::new(file).ok()?.into_frames();
    let frames = frames.map_while(Result::ok).map(|frame| {
        // The original's player never shows a frame shorter than 20 ms.
        let time = Duration::from(frame.delay()).max(Duration::from_millis(20));
        let wheel = frame.into_buffer();
        let (x, y) = (WHEEL.0 as u32, WHEEL.1 as u32);
        let mut picture =
            imageops::crop_imm(&title, x, y, wheel.width(), wheel.height()).to_image();
        imageops::overlay(&mut picture, &wheel, 0, 0);
        (picture, time)
    });
    Some(frames.collect())
}

/// Turns on a thread of its own like in the original, so also while the
/// program is busy.
struct Wheel {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Wheel {
    fn start(control: HWND, frames: Vec<(RgbaImage, Duration)>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let control = control as isize;
        let thread = std::thread::spawn(move || {
            for (picture, time) in frames.iter().cycle() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                pictures::draw(control as HWND, WHEEL, picture);
                std::thread::sleep(*time);
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Wheel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The small wait picture with three texts.
pub struct WaitSplash {
    pub form: NativeForm,
}

impl WaitSplash {
    /// While the program starts (`SHOWWAITSPLASH`).
    pub fn at_start(parent: HWND, lang: Lang, resources: &Resources) -> Result<Self, String> {
        let splash = Self::open("F12", (570, 376), "wait2", parent, lang, resources)?;
        splash.form.set_topmost(true);
        Ok(splash)
    }

    /// Before the program starts again (`SHOWWAITSPLASH2` 52908).
    pub fn at_restart(parent: HWND, lang: Lang, resources: &Resources) -> Result<Self, String> {
        Self::open("F13", (578, 306), "wait1", parent, lang, resources)
    }

    fn open(
        table: &str,
        offset: (i32, i32),
        picture: &str,
        parent: HWND,
        lang: Lang,
        resources: &Resources,
    ) -> Result<Self, String> {
        let form = open_window(table, offset, parent, lang, resources)?;
        let picture = ["eng", lang.suffix()]
            .map(|language| format!("{picture}_{language}.jpg"))
            .into_iter()
            .rfind(|file| resources.res_file(file).is_some());
        if let Some(picture) = picture {
            form.set_image("$HPIC", resources, &picture);
        }
        form.show();
        Ok(Self { form })
    }

    pub fn set_texts(&self, left: &str, middle: &str, right: &str) {
        for (label, text) in [
            ("$ISTATUS_L", left),
            ("$ISTATUS", middle),
            ("$ISTATUS_R", right),
        ] {
            self.form.set_text(label, text);
        }
    }
}

fn null_owner() -> HWND {
    std::ptr::null_mut()
}

fn open_window(
    table: &str,
    offset: (i32, i32),
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> Result<NativeForm, String> {
    let table = window_table(table).ok_or("window table missing")?;
    let (x, y) = editor_origin();
    let options = CreateOptions {
        position: Some((x + offset.0, y + offset.1)),
        owner: Some(parent).filter(|parent| !parent.is_null()),
        hidden: true,
        ..CreateOptions::default()
    };
    let (window, controls) = (&table.window, table.controls);
    NativeForm::create(window, controls, table.menus, resources, lang, options)
}
