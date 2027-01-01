//! An OpenGL context on a window that is never shown, for drawing off screen.
//!
//! The window is a tiny pop-up without the visible style; it is never shown, never activated and
//! has no button in the task bar. Everything that uses the context has to run on the thread that
//! made it.
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{null, null_mut};

type Pointer = *mut c_void;

/// PIXELFORMATDESCRIPTOR of Windows.
#[repr(C)]
#[derive(Default)]
struct Pixels {
    size: u16,
    version: u16,
    flags: u32,
    kind: u8,
    color_bits: u8,
    parts: [u8; 13],
    depth_bits: u8,
    stencil_bits: u8,
    rest: [u8; 3],
    masks: [u32; 3],
}

const POPUP: u32 = 0x8000_0000; // WS_POPUP, without WS_VISIBLE
const TOOL_NO_ACTIVATE: u32 = 0x80 | 0x0800_0000; // WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
const PIXELS_FOR_GL: u32 = 0x4 | 0x20 | 0x1; // DRAW_TO_WINDOW | SUPPORT_OPENGL | DOUBLEBUFFER
const VERSION: u32 = 0x1F02; // GL_VERSION
const RENDERER: u32 = 0x1F01; // GL_RENDERER
/// The renderer's shaders are written for this version.
const NEEDED: (u32, u32) = (4, 2);

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        more: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        wide: i32,
        high: i32,
        parent: Pointer,
        menu: Pointer,
        module: Pointer,
        given: Pointer,
    ) -> Pointer;
    fn DestroyWindow(window: Pointer) -> i32;
    fn GetDC(window: Pointer) -> Pointer;
    fn ReleaseDC(window: Pointer, device: Pointer) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn ChoosePixelFormat(device: Pointer, pixels: *const Pixels) -> i32;
    fn SetPixelFormat(device: Pointer, format: i32, pixels: *const Pixels) -> i32;
}

#[link(name = "opengl32")]
unsafe extern "system" {
    fn wglCreateContext(device: Pointer) -> Pointer;
    fn wglDeleteContext(context: Pointer) -> i32;
    fn wglMakeCurrent(device: Pointer, context: Pointer) -> i32;
    fn wglGetProcAddress(name: *const c_char) -> *const c_void;
    fn glGetString(what: u32) -> *const c_char;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleA(name: *const c_char) -> Pointer;
    fn GetProcAddress(module: *const c_void, name: *const c_char) -> *const c_void;
    fn GetLastError() -> u32;
}

/// Where the driver of the current context has the OpenGL function *name*; null: it has none.
/// This is what `Canvas::new` and the renderer ask for.
pub fn find(name: &str) -> *const c_void {
    let Ok(name) = CString::new(name) else { return null() };
    // SAFETY: both names are texts that end with 0 and live until the calls are over.
    unsafe {
        // Newer functions come from the driver, which says -1 to 3 for one that it does not know;
        // the oldest are in Windows' own library.
        let there = wglGetProcAddress(name.as_ptr());
        if (-1..=3).contains(&(there as isize)) {
            GetProcAddress(GetModuleHandleA(c"opengl32".as_ptr()), name.as_ptr())
        } else {
            there
        }
    }
}

/// A hidden window with an OpenGL context that is current on the thread that made it.
pub struct Hidden {
    window: Pointer,
    device: Pointer,
    context: Pointer,
    /// What the driver calls itself and its version, for messages.
    pub card: String,
    pub version: String,
}

impl Hidden {
    /// Make the window and the context and make the context current. An error says which step
    /// failed; a driver older than OpenGL 4.2 is one.
    pub fn new() -> Result<Self, String> {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let failed = |what: &str| format!("{what} failed (Windows error {})", last_error());
        // SAFETY: the class name ends with 0 and lives until the call is over; all else is null.
        let window = unsafe {
            CreateWindowExW(
                TOOL_NO_ACTIVATE,
                class.as_ptr(),
                null(),
                POPUP,
                0,
                0,
                16,
                16,
                null_mut(),
                null_mut(),
                GetModuleHandleA(null()),
                null_mut(),
            )
        };
        if window.is_null() {
            return Err(failed("making the hidden window"));
        }
        let mut own = Self {
            window,
            device: null_mut(),
            context: null_mut(),
            card: String::new(),
            version: String::new(),
        };
        // SAFETY: the window was just made by this thread. From here on `own` gives back what was
        // taken when it is dropped.
        own.device = unsafe { GetDC(window) };
        if own.device.is_null() {
            return Err(failed("taking the window's device"));
        }
        let pixels = Pixels {
            size: size_of::<Pixels>() as u16,
            version: 1,
            flags: PIXELS_FOR_GL,
            color_bits: 32,
            depth_bits: 24,
            stencil_bits: 8,
            ..Pixels::default()
        };
        // SAFETY: the device is live and `pixels` is a whole PIXELFORMATDESCRIPTOR.
        unsafe {
            let format = ChoosePixelFormat(own.device, &pixels);
            if format == 0 || SetPixelFormat(own.device, format, &pixels) == 0 {
                return Err(failed("choosing a pixel format for OpenGL"));
            }
            own.context = wglCreateContext(own.device);
            if own.context.is_null() {
                return Err(failed("making the OpenGL context"));
            }
            if wglMakeCurrent(own.device, own.context) == 0 {
                return Err(failed("making the OpenGL context current"));
            }
            own.version = text(glGetString(VERSION));
            own.card = text(glGetString(RENDERER));
        }
        match too_old(&own.version) {
            Some(offered) => Err(format!(
                "OpenGL {}.{} is needed, but this graphics driver ({}) offers {}.{}",
                NEEDED.0, NEEDED.1, own.card, offered.0, offered.1
            )),
            None => Ok(own),
        }
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: all three were made by `new` on this thread, or are null, which is left alone.
        unsafe {
            if !self.context.is_null() {
                wglMakeCurrent(null_mut(), null_mut());
                wglDeleteContext(self.context);
            }
            if !self.device.is_null() {
                ReleaseDC(self.window, self.device);
            }
            DestroyWindow(self.window);
        }
    }
}

fn last_error() -> u32 {
    // SAFETY: it only reads a number of this thread.
    unsafe { GetLastError() }
}

/// What the driver says about itself; "": nothing.
///
/// # Safety
/// *own* is null or a text that ends with 0.
unsafe fn text(own: *const c_char) -> String {
    if own.is_null() {
        return String::new();
    }
    // SAFETY: the caller holds that it is a text of C.
    unsafe { CStr::from_ptr(own) }.to_string_lossy().into_owned()
}

/// The version that is offered, if it is too old. None: new enough, or the driver does not say.
fn too_old(version: &str) -> Option<(u32, u32)> {
    let number = version.split_whitespace().find(|own| own.contains('.'))?;
    let mut numbers = number.split('.').map(|own| own.parse::<u32>().ok());
    let offered = (numbers.next()??, numbers.next()??);
    (offered < NEEDED).then_some(offered)
}

#[cfg(test)]
mod tests {
    use super::too_old;

    #[test]
    fn an_old_driver_is_told() {
        assert_eq!(too_old("1.1.0"), Some((1, 1)));
        assert_eq!(too_old("4.6.0 NVIDIA 591.44"), None);
        assert_eq!(too_old(""), None);
    }
}
