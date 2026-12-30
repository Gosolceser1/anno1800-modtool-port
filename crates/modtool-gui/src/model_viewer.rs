//! The 3D model viewer (`MODELVIEWER` 76610, `SETNEXTMODEL` 76595): the
//! shipped `bin\ModelView.exe`. It watches `model.txt` in its working folder
//! and shows the model named there whenever `model.ok` appears.

use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
};
use windows_sys::w;

use crate::form::{COL_BACKCOLOR, COL_RED, translate};
use crate::messages::Messages;
use crate::native::{NativeForm, pump_messages};
use crate::object_icon::{IconContext, value};
use crate::resources::Resources;

const PROGRAM: &str = "ModelView.exe";
const START_TIMEOUT: Duration = Duration::from_secs(8);

/// The running viewer. It unpacks itself and runs as two processes, so a job
/// object is needed to end both.
struct Viewer {
    process: Child,
    job: isize,
}

impl Drop for Viewer {
    fn drop(&mut self) {
        // The job ends its processes when its last handle is closed.
        unsafe { CloseHandle(self.job as _) };
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

static VIEWER: Mutex<Option<Viewer>> = Mutex::new(None);

/// `$TTHREAD.active`
pub fn is_open() -> bool {
    let mut viewer = VIEWER.lock().unwrap_or_else(|error| error.into_inner());
    let running = viewer
        .as_mut()
        .is_some_and(|viewer| matches!(viewer.process.try_wait(), Ok(None)));
    if !running {
        *viewer = None;
    }
    running
}

pub fn close() {
    *VIEWER.lock().unwrap_or_else(|error| error.into_inner()) = None;
}

pub fn button_image(active: bool) -> &'static str {
    if active {
        "bt_modelview.bmp"
    } else {
        "bt_modelview_d.bmp"
    }
}

/// Show on `button` whether the viewer is open; the user can close it any time.
pub fn update_button(form: &NativeForm, resources: &Resources, button: &str) {
    thread_local! {
        static SHOWN: std::cell::Cell<(isize, bool)> = const { std::cell::Cell::new((0, false)) };
    }
    let state = (form.hwnd as isize, is_open());
    if SHOWN.replace(state) != state {
        form.set_image(button, resources, button_image(state.1));
    }
}

/// `MODGETMODEL` (76552): the model file of an object in `modgraphics`.
fn model_file(context: &IconContext<'_>, guid: &str) -> Option<PathBuf> {
    let path = ["Values", "Object", "Variations", "Item", "Filename"];
    let file = value(context.loaded?, guid, &path)?;
    let graphics = crate::paths::home(context.resources).join("modgraphics");
    Some(graphics.join(file.replace('/', "\\")))
}

/// `SETNEXTMODEL`: the object that the viewer shows next. `appmode` is the
/// editor of the object (1 product … 6 public).
pub fn set_next(context: &IconContext<'_>, guid: &str, appmode: i32, terrain: usize) {
    let folder = crate::paths::home(context.resources).join("bin");
    let model = model_file(context, guid).unwrap_or_default();
    let text = format!(
        "{}\r\n{}\r\n{appmode}\r\n{}\r\n{terrain}\r\n",
        model.display(),
        context.texts.text_for_id(guid),
        context.region(guid),
    );
    // Without these files the viewer keeps the model it shows.
    let _ = std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(folder.join("model.txt"), text))
        .and_then(|()| std::fs::write(folder.join("model.ok"), "\r\n"));
}

fn find_program(resources: &Resources) -> Option<PathBuf> {
    [Some(crate::paths::home(resources)), resources.modtool_dir.clone()]
        .into_iter()
        .flatten()
        .map(|folder| folder.join("bin").join(PROGRAM))
        .find(|program| program.is_file())
}

/// `TOGGLEMODELVIEWER` (76607): open the viewer with the object or close it.
pub fn toggle(owner: HWND, context: &IconContext<'_>, guid: &str, appmode: i32, terrain: usize) {
    set_next(context, guid, appmode, terrain);
    let mut messages = Messages::new(context.resources, context.lang, false);
    let Some(program) = find_program(context.resources) else {
        messages.info(owner, "ModelViewer not installed", 0, COL_RED);
        return;
    };
    if is_open() {
        close();
        return;
    }
    if crate::paths::is_test_run() {
        return;
    }
    let loading = format!(
        "{}\r\n{}",
        translate(context.lang, "Model Viewer"),
        translate(context.lang, "Loading...")
    );
    messages.busy(owner, &loading, COL_BACKCOLOR);
    let folder = crate::paths::home(context.resources).join("bin");
    let model = model_file(context, guid).unwrap_or_default();
    let started = start(&program, &folder, &model);
    match started {
        Ok(viewer) => {
            *VIEWER.lock().unwrap_or_else(|error| error.into_inner()) = Some(viewer);
            wait_for_window();
            messages.hide();
            unsafe { SetForegroundWindow(owner) };
        }
        Err(error) => messages.error(owner, &format!("{}: {error}", program.display())),
    }
}

fn start(program: &Path, folder: &Path, model: &Path) -> std::io::Result<Viewer> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // The viewer reads its window icon from the working folder.
    let icon = "ModelView.ico";
    if !folder.join(icon).is_file() {
        let _ = std::fs::copy(program.with_file_name(icon), folder.join(icon));
    }
    let process = Command::new(program)
        .arg(model)
        .current_dir(folder)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let job = unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        );
        AssignProcessToJobObject(job, process.as_raw_handle());
        job as isize
    };
    Ok(Viewer { process, job })
}

/// Wait until the viewer has a window and keep it above the editor.
fn wait_for_window() {
    let started = Instant::now();
    while started.elapsed() < START_TIMEOUT && is_open() {
        let window = unsafe { FindWindowW(std::ptr::null(), w!("ModelViewer")) };
        if !window.is_null() {
            let flags = SWP_NOMOVE | SWP_NOSIZE;
            unsafe { SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, flags) };
            return;
        }
        if !pump_messages(50) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::Lang;
    use crate::loader::load_assets_file;
    use crate::texts::GameTexts;

    #[test]
    fn next_model_is_written_for_the_viewer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let assets = dir.path().join("assets.xml");
        let xml = r#"<AssetList><Assets><Asset><Template>FarmBuilding</Template><Values>
<Standard><GUID>10</GUID></Standard><Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building>
<Object><Variations><Item><Filename>data/graphics/farm.cfg</Filename></Item></Variations></Object>
</Values></Asset></Assets></AssetList>"#;
        std::fs::write(&assets, xml).expect("write assets");
        let loaded = load_assets_file(&assets, &mut |_| {}).expect("catalog");
        let mut texts = GameTexts::default();
        texts.insert("10", "Farm");
        let resources = Resources {
            workspace_root: Some(dir.path().to_path_buf()),
            ..Resources::default()
        };
        let context = IconContext {
            loaded: Some(&loaded),
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        set_next(&context, "10", 2, 3);
        let home = crate::paths::home(&resources);
        let text = std::fs::read_to_string(home.join("bin/model.txt")).expect("model.txt");
        let model = home.join("modgraphics").join("data\\graphics\\farm.cfg");
        let expected = format!("{}\r\nFarm\r\n2\r\nModerate;Colony01\r\n3\r\n", model.display());
        assert_eq!(text, expected);
        assert!(home.join("bin/model.ok").is_file());
        assert!(!is_open());
    }
}
