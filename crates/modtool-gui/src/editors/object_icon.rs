//! Object icons on buttons, like the original's `GUICTRLSETPNG` (49200),
//! `GUICTRLPUREPNG` (49256), `UPDATEICON` (43721) and `_GDIBLENDIMAGES`
//! (43666): the object's icon blended over a backdrop at the button's size.

use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::OnceLock;

use image::{Rgba, RgbaImage};
use modtool_core::asset_xml::NodeId;
use modtool_core::path::SafeRelativePath;
use modtool_features::icons::{IconCategory, icon_category};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipDeleteGraphics, GdipDisposeImage, GdipDrawImageRectI,
    GdipGetImageGraphicsContext, GdipSetInterpolationMode, GdiplusStartup, GdiplusStartupInput,
    GpImage, InterpolationModeHighQualityBicubic,
};

use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;
use crate::editors::product::{warehouse_region_backdrop, warehouse_region_label};
use crate::program::resources::Resources;
use crate::ui::form::{Lang, translate};
use crate::ui::native::NativeForm;
use crate::windows::icon_ui::decode_image;

/// `$G_STD_BTN_BACK` (38901).
pub const DEFAULT_BACKDROP: &str = "back_factory.bmp";
/// Backdrop of mod objects in the build menu grid (67360).
pub const MOD_BACKDROP: &str = "back_uncommon.bmp";

/// Data the lookups need from the running editor.
#[derive(Clone, Copy)]
pub struct IconContext<'a> {
    pub loaded: Option<&'a LoadedCatalog>,
    pub resources: &'a Resources,
    pub texts: &'a GameTexts,
    pub lang: Lang,
}

/// Follow `BaseAssetGUID` while looking for `path` below `Values`. A mod's
/// version of an object counts more than the game's, like in the caches.
pub(crate) fn value(loaded: &LoadedCatalog, guid: &str, path: &[&str]) -> Option<String> {
    let mut guid = guid.trim().to_owned();
    for _ in 0..8 {
        let node: NodeId = loaded.node_of(loaded.record_of(&guid, true)?)?;
        let document = &loaded.document;
        if let Some(text) = document
            .find_path(node, path)
            .and_then(|found| document.text_content(found))
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
        {
            return Some(text);
        }
        guid = document
            .find_path(node, &["BaseAssetGUID"])
            .and_then(|found| document.text_content(found))?
            .trim()
            .to_owned();
    }
    None
}

impl IconContext<'_> {
    /// `Standard/IconFilename` of an object.
    pub fn icon_name(&self, guid: &str) -> Option<String> {
        value(self.loaded?, guid, &["Values", "Standard", "IconFilename"])
    }

    /// `ICONFORID($ID)` as an existing file. Objects without a picture of
    /// their own have one of three general pictures in `icons.cache`.
    pub fn icon_file(&self, guid: &str) -> Option<PathBuf> {
        match self.icon_name(guid) {
            Some(icon) => resolve_icon_path(self.resources, &icon),
            None => self
                .resources
                .res_file(match self.template(guid)?.as_str() {
                    "ItemEffectTargetPool" => "icon_list.png",
                    "AssetPool" => "icon_pool.png",
                    _ => "noicon.png",
                }),
        }
    }

    /// `MODGETTEMPLATE($ID)` (66930)
    fn template(&self, guid: &str) -> Option<String> {
        let loaded = self.loaded?;
        let prefer_mods = crate::windows::quickload::memory().prefer_mods;
        let record = &loaded.catalog.assets[loaded.record_of(guid.trim(), prefer_mods)?];
        Some(record.effective_template.clone())
    }

    /// Rarity of an item (`GETRARITY_INTERNAL` 47274), "Common" when the
    /// game does not say. `None` for all other objects.
    fn rarity(&self, guid: &str) -> Option<String> {
        let template = self.template(guid)?;
        if icon_category(&template) != Some(IconCategory::Items) {
            return None;
        }
        value(self.loaded?, guid, &["Values", "Item", "Rarity"])
            .or_else(|| Some("Common".to_owned()))
    }

    /// `GETREGION_INTERNAL($ID, 0)` (47290).
    pub(crate) fn region(&self, guid: &str) -> String {
        self.loaded
            .and_then(|loaded| {
                value(loaded, guid, &["Values", "Product", "AssociatedRegion"])
                    .or_else(|| value(loaded, guid, &["Values", "Building", "AssociatedRegions"]))
            })
            .unwrap_or_default()
    }

    /// `_GDIBLENDIMAGESGETBITMAP`: `icon` over `backdrop` in the given size.
    pub(crate) fn blended(
        &self,
        icon: Option<&Path>,
        backdrop: &str,
        (width, height): (u32, u32),
    ) -> Option<RgbaImage> {
        blended(self.resources, icon, backdrop, (width, height))
    }

    /// `_GDIBLENDIMAGES`: blend `icon` over `backdrop` and put it on `var`.
    fn blend(&self, form: &NativeForm, var: &str, icon: Option<&Path>, backdrop: &str) -> bool {
        form.control_size(var)
            .and_then(|size| self.blended(icon, backdrop, size))
            .is_some_and(|image| form.set_image_rgba(var, &image))
    }

    /// `GUICTRLSETPNG($CONTROL, $APPRES & file)`: a `res` picture on the
    /// default backdrop, resized to the control.
    pub fn set_res_png(&self, form: &NativeForm, var: &str, file: &str) {
        show_res_picture(self.resources, form, var, file);
    }

    /// The picture of a kind of residents: a portrait in `res`, or a square
    /// icon of the game, which stays square.
    pub(crate) fn set_portrait(&self, form: &NativeForm, var: &str, file: &str) {
        if !file.contains('/') {
            return self.set_res_png(form, var, file);
        }
        let icon =
            resolve_icon_path(self.resources, file).and_then(|path| decode_image(&path).ok());
        let Some((width, height)) = form.control_size(var) else {
            return;
        };
        let Some(mut picture) = self.blended(None, DEFAULT_BACKDROP, (width, height)) else {
            return;
        };
        if let Some(icon) = icon {
            let mut front = RgbaImage::new(width, height);
            let icon = resize_bicubic(&icon, height, height);
            let left = (width.saturating_sub(height) / 2).into();
            image::imageops::replace(&mut front, &icon, left, 0);
            alpha_blend_over(&mut picture, &front);
        }
        form.set_image_rgba(var, &premultiplied(picture));
    }

    /// `CONTROLSETIMAGE($CONTROL, $G_FRONT)`: a `res` picture on
    /// `bt_empty.bmp`.
    pub fn control_set_image(&self, form: &NativeForm, var: &str, file: &str) {
        let file = self.resources.res_file(file);
        self.blend(form, var, file.as_deref(), "bt_empty.bmp");
    }

    /// `CONTROLSETIMAGE($CONTROL, $FILE, $FILE)`: a `res` picture in the size
    /// of the control.
    pub(crate) fn show_plain_file(&self, form: &NativeForm, var: &str, file: &str) {
        self.blend(form, var, self.resources.res_file(file).as_deref(), file);
    }

    /// `CONTROLSETIMAGE($CONTROL, $ODICTICONS.Item($ID), $BACK)`: only the
    /// picture. `false` without one.
    pub(crate) fn set_plain(&self, form: &NativeForm, var: &str, guid: &str, back: &str) -> bool {
        self.icon_file(guid)
            .is_some_and(|file| self.blend(form, var, Some(&file), back))
    }

    /// `GUICTRLSETPNG($CONTROL, $ID, $BACKFILE)`: icon on the backdrop of the
    /// item's rarity or the object's region, and the tooltip name / rarity or
    /// region / GUID ("empty" without a GUID). The GUID is also the button's
    /// text, which Alt+click reads (49229).
    pub fn set_png(&self, form: &NativeForm, var: &str, guid: &str, backdrop: &str) {
        let guid = guid.trim();
        form.set_text(var, guid);
        if guid.parse::<i64>().unwrap_or(0) <= 0 {
            self.blend(form, var, None, backdrop);
            form.update_tip(var, &translate(self.lang, "empty"));
            return;
        }
        let region = self.region(guid);
        let mut tip = self.texts.text_for_id(guid);
        let mut backdrop = backdrop.to_owned();
        if let Some(rarity) = self.rarity(guid) {
            tip = format!("{tip}\r\n{}", translate(self.lang, &rarity));
            backdrop = format!("back_{rarity}.bmp");
        } else if !region.is_empty() {
            let label = warehouse_region_label(&region, &|token| translate(self.lang, token));
            tip = format!("{tip}\r\n{label}");
            let regional = warehouse_region_backdrop(&region);
            if regional != DEFAULT_BACKDROP {
                backdrop = regional.to_owned();
            }
        }
        self.blend(form, var, self.icon_file(guid).as_deref(), &backdrop);
        form.update_tip(var, &format!("{tip}\r\nGUID: {guid}"));
    }

    /// `GUICTRLPUREPNG($CONTROL, $ID, $HILIGHT_BK)`: no region colour, and
    /// `false` for an object without an icon.
    pub fn set_pure_png(&self, form: &NativeForm, var: &str, guid: &str, backdrop: &str) -> bool {
        let icon = self.icon_file(guid);
        let name = self.texts.text_for_id(guid);
        form.update_tip(var, &format!("Name: {name}\r\nGUID: {guid}"));
        self.blend(form, var, icon.as_deref(), backdrop) && icon.is_some()
    }

    /// `GUICTRLPUREPNGIMAGE($CONTROL, $PNG_FILE, $HILIGHT_BK)`.
    pub fn set_icon_file(&self, form: &NativeForm, var: &str, icon: &str, backdrop: &str) {
        let file = resolve_icon_path(self.resources, icon);
        self.blend(form, var, file.as_deref(), backdrop);
    }

    /// `UPDATEICON($NEWIMAGE)`: the big icon button. `icon` is an
    /// `IconFilename` or a file path.
    pub fn update_icon(&self, form: &NativeForm, icon: &str, backdrop: &str) {
        let file = resolve_icon_path(self.resources, icon);
        self.blend(form, "$BTICON", file.as_deref(), backdrop);
        let shown = crate::windows::icon_ui::current_icon(self.resources, icon).unwrap_or_default();
        // A picture of the game is read out of its archives: the tip names it as the game
        // does, not a file of the unpacked copy.
        let in_game = crate::program::game_files::ready().and_then(|game| {
            let name = crate::program::game_files::game_name(Path::new(&shown))?;
            crate::program::game_files::found(&game, &name).map(|_| name)
        });
        form.update_tip("$BTICON", &in_game.unwrap_or(shown));
    }
}

/// `icon` over `backdrop` in the given size.
fn blended(
    resources: &Resources,
    icon: Option<&Path>,
    backdrop: &str,
    (width, height): (u32, u32),
) -> Option<RgbaImage> {
    let picture = |path: &Path| Some(resize_bicubic(&decode_image(path).ok()?, width, height));
    let back = resources
        .res_file(backdrop)
        .or_else(|| resources.res_file(DEFAULT_BACKDROP))
        .and_then(|path| picture(&path));
    let image = match (back, icon.and_then(picture)) {
        (Some(mut back), Some(front)) => {
            alpha_blend_over(&mut back, &front);
            back
        }
        (back, front) => back.or(front)?,
    };
    Some(premultiplied(image))
}

/// `GUICTRLSETPNG` with a `res` picture, for windows without game data.
pub(crate) fn show_res_picture(resources: &Resources, form: &NativeForm, var: &str, file: &str) {
    let file = resources.res_file(file);
    show_picture(resources, form, var, file.as_deref(), DEFAULT_BACKDROP);
}

/// Any picture file on a backdrop, in the size of the control.
pub(crate) fn show_picture(
    resources: &Resources,
    form: &NativeForm,
    var: &str,
    file: Option<&Path>,
    backdrop: &str,
) {
    let image = form
        .control_size(var)
        .and_then(|size| blended(resources, file, backdrop, size));
    if let Some(image) = image {
        form.set_image_rgba(var, &image);
    }
}

/// Existing file at `path`, or the `.dds` sibling when `path` names a
/// missing `.png`.
fn existing_icon_file(path: PathBuf) -> Option<PathBuf> {
    // A picture of the game need not be unpacked: it is read out of the game's archives.
    if path.is_file() || crate::program::game_files::has_file(&path) {
        return Some(path);
    }
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
    {
        let dds = path.with_extension("dds");
        if dds.is_file() {
            return Some(dds);
        }
    }
    None
}

/// The file of an icon: a full path, or a name below `modgraphics`, the
/// ModTool folder or `res`.
pub(crate) fn resolve_icon_path(resources: &Resources, icon: &str) -> Option<PathBuf> {
    let raw = icon.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some(found) = existing_icon_file(PathBuf::from(raw)) {
        return Some(found);
    }
    if let Ok(relative) = SafeRelativePath::parse(raw) {
        let own = Some(crate::windows::icon_ui::modgraphics_dir(resources));
        let found = [own, resources.modtool_dir.clone()]
            .into_iter()
            .flatten()
            .find_map(|folder| existing_icon_file(folder.join(relative.as_path())));
        if found.is_some() {
            return found;
        }
    }
    resources.res_file(raw)
}

/// High-quality bicubic resize (`_GDIPlus_ImageResize` default
/// `$GDIP_INTERPOLATIONMODE_HIGHQUALITYBICUBIC`, 43667–43673).
pub(crate) fn resize_bicubic(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    gdip_resize(image, width, height).unwrap_or_else(|| {
        let filter = image::imageops::FilterType::CatmullRom;
        image::imageops::resize(image, width, height, filter)
    })
}

/// The resize of GDI+ itself: no other one gives its darkened edges.
fn gdip_resize(image: &RgbaImage, width: u32, height: u32) -> Option<RgbaImage> {
    static STARTED: OnceLock<bool> = OnceLock::new();
    let started = *STARTED.get_or_init(|| {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let mut token = 0;
        unsafe { GdiplusStartup(&mut token, &input, null_mut()) == 0 }
    });
    if !started || image.is_empty() || width == 0 || height == 0 {
        return None;
    }
    // GDI+ keeps its pixels as BGRA.
    let swapped = |mut image: RgbaImage| {
        image.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
        image
    };
    const ARGB: i32 = 0x26200A; // PixelFormat32bppARGB
    let bitmap = |pixels: *const u8, width: u32, height: u32| {
        let mut bitmap = null_mut();
        let (w, h, stride) = (width as i32, height as i32, width as i32 * 4);
        unsafe { GdipCreateBitmapFromScan0(w, h, stride, ARGB, pixels, &mut bitmap) };
        bitmap.cast::<GpImage>()
    };
    let source = swapped(image.clone());
    let mut target = RgbaImage::new(width, height);
    let from = bitmap(source.as_ptr(), image.width(), image.height());
    let to = bitmap(target.as_mut_ptr(), width, height);
    let mut graphics = null_mut();
    let done = unsafe {
        let done = GdipGetImageGraphicsContext(to, &mut graphics) == 0
            && GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic) == 0
            && GdipDrawImageRectI(graphics, from, 0, 0, width as i32, height as i32) == 0;
        GdipDeleteGraphics(graphics);
        GdipDisposeImage(to);
        GdipDisposeImage(from);
        done
    };
    done.then(|| swapped(target))
}

/// `_GDIPLUS_BITMAPCREATEHBITMAPFROMBITMAP`: the colours times the
/// alpha channel, which a button wants (11876).
pub(crate) fn premultiplied(mut image: RgbaImage) -> RgbaImage {
    for pixel in image.pixels_mut() {
        let alpha = u32::from(pixel.0[3]);
        pixel.0 = pixel.0.map(|value| (u32::from(value) * alpha / 255) as u8);
        pixel.0[3] = alpha as u8;
    }
    image
}

/// GDI+ `DrawImageRect` SourceOver composite of `src` over `dst` in place
/// (43675); opaque backdrops yield an opaque result.
pub(crate) fn alpha_blend_over(dst: &mut RgbaImage, src: &RgbaImage) {
    let (width, height) = dst.dimensions();
    for y in 0..height.min(src.height()) {
        for x in 0..width.min(src.width()) {
            let top = src.get_pixel(x, y).0;
            let sa = u32::from(top[3]);
            if sa == 0 {
                continue;
            }
            let bottom = dst.get_pixel(x, y).0;
            if sa == 255 {
                dst.put_pixel(x, y, Rgba([top[0], top[1], top[2], 255]));
                continue;
            }
            let da = u32::from(bottom[3]);
            let out_a = sa + (da * (255 - sa) + 127) / 255;
            let blend = |s: u8, d: u8| -> u8 {
                let value = (u32::from(s) * sa + u32::from(d) * da * (255 - sa) / 255 + out_a / 2)
                    / out_a.max(1);
                value.min(255) as u8
            };
            dst.put_pixel(
                x,
                y,
                Rgba([
                    blend(top[0], bottom[0]),
                    blend(top[1], bottom[1]),
                    blend(top[2], bottom[2]),
                    out_a.min(255) as u8,
                ]),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read from the original's picture of the 16x32 arrow button.
    #[test]
    fn a_resized_picture_gets_the_dark_edge_of_gdi_plus() {
        let back = RgbaImage::from_pixel(30, 21, Rgba([219, 207, 167, 255]));
        let small = premultiplied(resize_bicubic(&back, 16, 32));
        assert_eq!(small.get_pixel(8, 16).0, [219, 207, 167, 255]);
        let edge = small.get_pixel(0, 16).0;
        assert!((160..=170).contains(&edge[0]) && edge[3] < 255, "{edge:?}");
    }
}
