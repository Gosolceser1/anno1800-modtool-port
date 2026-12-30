//! Object icons on buttons, like the original's `GUICTRLSETPNG` (49200),
//! `GUICTRLPUREPNG` (49256), `UPDATEICON` (43721) and `_GDIBLENDIMAGES`
//! (43666): the object's icon blended over a backdrop at the button's size.

use std::path::{Path, PathBuf};

use modtool_core::asset_xml::NodeId;

use crate::form::{Lang, translate};
use crate::icon_ui::decode_image;
use crate::iteminfo_ui::{alpha_blend_over, resize_bicubic, resolve_icon_path};
use crate::loader::LoadedCatalog;
use crate::native::NativeForm;
use crate::product::{warehouse_region_backdrop, warehouse_region_label};
use crate::resources::Resources;
use crate::texts::GameTexts;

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

/// Follow `BaseAssetGUID` while looking for `path` below `Values`.
pub(crate) fn value(loaded: &LoadedCatalog, guid: &str, path: &[&str]) -> Option<String> {
    let mut guid = guid.trim().to_owned();
    for _ in 0..8 {
        let node: NodeId = loaded.index.first_node_for_guid(&guid)?;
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

    /// `ICONFORID($ID)` as an existing file.
    pub fn icon_file(&self, guid: &str) -> Option<PathBuf> {
        let icon = self.icon_name(guid)?;
        resolve_icon_path(self.resources, &icon)
    }

    /// `GETREGION_INTERNAL($ID, 0)` (47290).
    fn region(&self, guid: &str) -> String {
        self.loaded
            .and_then(|loaded| {
                value(loaded, guid, &["Values", "Product", "AssociatedRegion"])
                    .or_else(|| value(loaded, guid, &["Values", "Building", "AssociatedRegions"]))
            })
            .unwrap_or_default()
    }

    /// `_GDIBLENDIMAGES`: blend `icon` over `backdrop` and put it on `var`.
    fn blend(&self, form: &NativeForm, var: &str, icon: Option<&Path>, backdrop: &str) -> bool {
        let Some((width, height)) = form.control_size(var) else {
            return false;
        };
        let back = self
            .resources
            .res_file(backdrop)
            .or_else(|| self.resources.res_file(DEFAULT_BACKDROP))
            .and_then(|path| decode_image(&path).ok());
        let front = icon.and_then(|path| decode_image(path).ok());
        let mut image = match (&back, &front) {
            (Some(back), _) => resize_bicubic(back, width, height),
            (None, Some(front)) => return form.set_image_rgba(var, front),
            (None, None) => return false,
        };
        if let Some(front) = front {
            alpha_blend_over(&mut image, &resize_bicubic(&front, width, height));
        }
        form.set_image_rgba(var, &image)
    }

    /// `GUICTRLSETPNG($CONTROL, $APPRES & file)`: a `res` picture on the
    /// default backdrop, resized to the control.
    pub fn set_res_png(&self, form: &NativeForm, var: &str, file: &str) {
        let file = self.resources.res_file(file);
        self.blend(form, var, file.as_deref(), DEFAULT_BACKDROP);
    }

    /// `CONTROLSETIMAGE($CONTROL, $G_FRONT)`: a `res` picture on
    /// `bt_empty.bmp`.
    pub fn control_set_image(&self, form: &NativeForm, var: &str, file: &str) {
        let file = self.resources.res_file(file);
        self.blend(form, var, file.as_deref(), "bt_empty.bmp");
    }

    /// `GUICTRLSETPNG($CONTROL, $ID, $BACKFILE)`: region backdrop, icon and
    /// the tooltip name / region / GUID ("empty" without a GUID). The GUID is
    /// also the button's text, which Alt+click reads (49229).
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
        let mut backdrop = backdrop;
        if !region.is_empty() {
            let label = warehouse_region_label(&region, &|token| translate(self.lang, token));
            tip = format!("{tip}\r\n{label}");
            let regional = warehouse_region_backdrop(&region);
            if regional != DEFAULT_BACKDROP {
                backdrop = regional;
            }
        }
        self.blend(form, var, self.icon_file(guid).as_deref(), backdrop);
        form.update_tip(var, &format!("{tip}\r\nGUID: {guid}"));
    }

    /// `GUICTRLPUREPNG($CONTROL, $ID, $HILIGHT_BK)`: no region colour. The
    /// caller sets the tooltip.
    pub fn set_pure_png(&self, form: &NativeForm, var: &str, guid: &str, backdrop: &str) {
        self.blend(form, var, self.icon_file(guid).as_deref(), backdrop);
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
        form.update_tip("$BTICON", &icon.replace('/', "\\"));
    }
}
