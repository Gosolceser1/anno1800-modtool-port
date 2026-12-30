//! Object icons on buttons, like the original's `GUICTRLSETPNG` (49200),
//! `GUICTRLPUREPNG` (49256), `UPDATEICON` (43721) and `_GDIBLENDIMAGES`
//! (43666): the object's icon blended over a backdrop at the button's size.

use std::path::{Path, PathBuf};

use modtool_core::asset_xml::NodeId;
use modtool_features::icons::{IconCategory, icon_category};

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
        let prefer_mods = crate::quickload::quickload_memory().prefer_mods;
        let record = &loaded.catalog.assets[loaded.record_of(guid.trim(), prefer_mods)?];
        Some(record.effective_template.clone())
    }

    /// Rarity of an item (`GETRARITY_INTERNAL` 47274); its template when the
    /// game does not say. `None` for all other objects.
    fn rarity(&self, guid: &str) -> Option<String> {
        let template = self.template(guid)?;
        if icon_category(&template) != Some(IconCategory::Items) {
            return None;
        }
        value(self.loaded?, guid, &["Values", "Item", "Rarity"]).or(Some(template))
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
