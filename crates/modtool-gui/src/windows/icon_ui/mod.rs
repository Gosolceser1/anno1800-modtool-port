//! Pictures of objects: reading and writing them, and the click on the big
//! picture of an object (`GETITEMIMAGE` 43645).

mod editor;
mod library;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use image::RgbaImage;
use modtool_formats::dds::decode_dds_rgba;
use windows_sys::Win32::Foundation::HWND;

use crate::editors::editor_tools::ctrl_pressed;
use crate::editors::object_icon::resize_bicubic;
use crate::program::game_files;
use crate::program::resources::Resources;
use crate::ui::file_dialog::pick_file;
use crate::ui::form::{Lang, translate};
use crate::ui::native::message_box;

pub use editor::IconEditor;
pub use library::{create_icon_library, select_and_create_icon_library};

const MB_ICONERROR: u32 = 0x10;
/// Width and height of the icons that the tool writes.
const ICON_SIZE: u32 = 128;

/// The first picture of a `.dds` file, or a PNG, BMP or JPG.
pub fn decode_image(path: &Path) -> Result<RgbaImage, String> {
    // A picture of the game comes out of the game's archives. Its unpacked copy is read only
    // while the game is still being opened, and when there is no game to read.
    if let Some(name) = game_files::game_name(path) {
        let game = if path.is_file() {
            game_files::ready()
        } else {
            game_files::game()
        };
        if let Some(picture) = game.and_then(|game| game_files::picture(&game, &name)) {
            return picture;
        }
    }
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dds"))
    {
        let bytes =
            fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        return decode_dds_rgba(&bytes, 0).map_err(|error| format!("{}: {error}", path.display()));
    }
    decode_raster(path)
}

/// The windows show the same pictures again and again.
const KEPT_PICTURES: usize = 64 << 20;

/// Size and time of a file, to notice changes.
type Stamp = (u64, SystemTime);

fn decode_raster(path: &Path) -> Result<RgbaImage, String> {
    static KEPT: Mutex<Vec<(PathBuf, Stamp, RgbaImage)>> = Mutex::new(Vec::new());
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let data = fs::metadata(path).ok();
    let stamp = data.and_then(|data| Some((data.len(), data.modified().ok()?)));
    let known = kept()
        .iter()
        .find(|(file, known, _)| file == path && Some(*known) == stamp)
        .map(|(_, _, picture)| picture.clone());
    if let Some(picture) = known {
        return Ok(picture);
    }
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?
        .with_guessed_format()
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let decoded = reader
        .decode()
        .map_err(|error| format!("cannot decode {}: {error}", path.display()))?
        .to_rgba8();
    if let Some(stamp) = stamp {
        let mut kept = kept();
        kept.retain(|(file, _, _)| file != path);
        kept.push((path.to_owned(), stamp, decoded.clone()));
        // The oldest ones go first.
        let mut size: usize = kept.iter().map(|(_, _, picture)| picture.len()).sum();
        while size > KEPT_PICTURES {
            size -= kept.remove(0).2.len();
        }
    }
    Ok(decoded)
}

fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    image::DynamicImage::ImageRgba8(image.clone())
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|error| format!("cannot encode PNG: {error}"))?;
    Ok(bytes)
}

fn write_png(image: &RgbaImage, destination: &Path) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let bytes = encode_png(image)?;
    fs::write(destination, bytes)
        .map_err(|error| format!("cannot write {}: {error}", destination.display()))
}

/// `$APPGFX`: the pictures and models of the game, and those of own mods.
pub(crate) fn modgraphics_dir(resources: &Resources) -> PathBuf {
    crate::program::paths::home(resources).join("modgraphics")
}

/// `$CURRENTICON`: `icon` of an object as a full path.
pub(crate) fn current_icon(resources: &Resources, icon: &str) -> Option<String> {
    let icon = icon.trim();
    if icon.is_empty() {
        return None;
    }
    let file = crate::editors::object_icon::resolve_icon_path(resources, icon)
        .unwrap_or_else(|| modgraphics_dir(resources).join(icon.replace('/', "\\")));
    Some(file.to_string_lossy().into_owned())
}

/// The file of a changed icon (43649), below `modgraphics`.
pub fn icon_destination(modgraphics: &Path, source: &Path) -> PathBuf {
    let name = source.file_stem().unwrap_or_default().to_string_lossy();
    modgraphics
        .join(r"data\modgraphics\icons")
        .join(format!("{name}.png"))
}

/// `IMPORTIMAGE` without its window (43416): the picture as an icon file.
pub fn import_picture(source: &Path, destination: &Path) -> Result<(), String> {
    let picture = decode_image(source)?;
    write_png(&resize_bicubic(&picture, ICON_SIZE, ICON_SIZE), destination)
}

/// A click on the big picture of an object: another picture, or with Ctrl the
/// current one in the icon editor.
pub(crate) fn choose_object_icon(
    owner: HWND,
    lang: Lang,
    resources: &Resources,
    current: Option<&str>,
) -> Option<String> {
    let modgraphics = modgraphics_dir(resources);
    let edit = ctrl_pressed();
    let source = if edit {
        PathBuf::from(current.filter(|icon| !icon.is_empty())?)
    } else {
        pick_file(
            owner,
            &translate(lang, "Choose image"),
            "Images (*.png;*.bmp;*.jpg;*.tga;*.gif)\0*.png;*.bmp;*.jpg;*.tga;*.gif\0",
            &modgraphics.join(r"data\ui\2kimages\main\3dicons"),
            "",
        )?
    };
    let destination = icon_destination(&modgraphics, &source);
    let written = if edit {
        IconEditor::open(owner, lang, resources, &source, &destination)
            .map(|editor| editor.run(owner))
    } else {
        import_picture(&source, &destination).map(|()| true)
    };
    match written {
        Ok(true) => Some(destination.to_string_lossy().replace('/', "\\")),
        Ok(false) => None,
        Err(error) => {
            message_box(owner, &error, "ModTool", MB_ICONERROR);
            None
        }
    }
}
