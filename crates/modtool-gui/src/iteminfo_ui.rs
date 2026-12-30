//! Native item info preview (`SHOWITEMINFO`, form `F30`).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` 60639–60677. The
//! original dialog is **dead in 5.5** (zero callers; `editors_objects.rs`
//! documents it in its dead-function list): it opens a 360×280 read-only
//! popup owned by the Item editor, fills the picture button with
//! `GUICTRLSETPNG($IIPIC, GUICtrlRead($IGUID), $G_DEFBACKBUTTON)` and leaves
//! the `$IIALLOCATION` / `$IITARGET` labels empty until the user right-clicks
//! (`$GUI_EVENT_SECONDARYUP`), which just deletes the window.
//!
//! | AutoIt | Lines | Rust |
//! |---|---|---|
//! | `SHOWITEMINFO` | 60639–60677 | [`ItemInfoDialog`], [`show_item_info`] |
//! | `CREATEWINDOW(360, 280, 0)` frame | 67711–67744 | `form_data_extra::form("F30")` |
//! | `GUICTRLSETPNG` picture/tooltip | 49200–49263 | [`ItemInfoData::backdrop`], [`ItemInfoData::tooltip`], [`ItemInfoDialog::icon_painted`] / [`ItemInfoDialog::painted_icon_path`] |
//! | `ICONFORID` | 44885–44891 | icon source path [`ItemInfoData::icon`] (via `resolve_icon_path`) |
//! | `_GDIBLENDIMAGES` / `_GDIBLENDIMAGESGETBITMAP` | 43695–43699 / 43666–43681 | `resize_bicubic` + `alpha_blend_over` + [`NativeForm::set_image_rgba`] |
//! | `_GDIPLUS_IMAGERESIZE` (high-quality bicubic default) | 43669/43672 | `image::imageops::FilterType::CatmullRom` to F30 `$IIPIC` 48×48 |
//! | `EDITORFROMTEMPLATE` / `GETRARITY_INTERNAL` | 47306–47330 / 47274–47288 | template check, `ItemFields::rarity` |
//! | item data | — | [`ItemInfoData::from_model`], [`ItemInfoData::from_document`], [`ItemInfoData::from_asset_file`] |
//!
//! The window/layout, texts, fonts, colours and images are the generated F30
//! table (`form_data_extra::form("F30")`, 15 controls, 15 inventory rows):
//! frame pictures, second top drag strip, the yellow 20 pt "Item Info" title,
//! `$IIPIC` (`back_common.bmp`), "Allocation " / "Influences " labels and the
//! value labels `$IIALLOCATION` / `$IITARGET`.
//!
//! # Ported behaviour (1:1 + documented fixes)
//!
//! * Created hidden with `owner: Some(parent)` centred on the canonical
//!   1600×692 editor (`owner_offset = ((1600-360)/2, (692-280)/2) =
//!   (620, 206)`, source `$G_GUI_X + ($G_GUI_W - $GUIW) / 2`, 60644–60645).
//! * `$IIPIC`: `GUICtrlSetData($IIPIC, $GUID)` → button text = item GUID;
//!   `GUICTRLSETPNG(..., $G_DEFBACKBUTTON)` → tooltip `TEXTFORID(GUID)` +
//!   optional translated rarity line + `GUID: <guid>`, or `GT("empty")` for
//!   GUID ≤ 0; backdrop `back_<rarity>.bmp` when the rarity backdrop exists
//!   in `res/`, otherwise `back_common.bmp`.
//! * Right-click (`$GUI_EVENT_SECONDARYUP`), window close and Esc end the
//!   dialog (the original only handled secondary-up; close/Esc were ignored
//!   because the loop had no `$GUI_EVENT_CLOSE` case — fixed).
//! * `ItemInfoData::from_model` / `from_document` load the typed
//!   [`ItemEditor`] model (`ItemFields::allocation`, `ItemFields::rarity`,
//!   `ItemEffectFields::targets`, `StandardFields::name`).
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **Dead labels are actually filled.** The original never wrote
//!    `$IIALLOCATION` / `$IITARGET`. The port fills:
//!    `$IIALLOCATION` = `Item/Allocation` (falling back to
//!    `default_allocation_for_template`), `$IITARGET` = the `ItemEffect`
//!    target GUIDs translated through `TEXTFORID` and joined with `", "`
//!    (empty when there are none, like the original's empty label).
//! 2. **Custom icon painting (gap resolved).** `GUICTRLSETPNG` (49200–49263)
//!    loads `ICONFORID($ID)` and blends it over the rarity backdrop with
//!    `_GDIBLENDIMAGES` / `_GDIBLENDIMAGESGETBITMAP` (43695–43699 /
//!    43666–43681): both the backdrop and the icon are resized to the
//!    `$IIPIC` control size (F30 `48×48`, 60655) with GDI+ high-quality
//!    bicubic (`CatmullRom` here) and the icon is drawn stretched over the
//!    backdrop at `(0, 0, 48, 48)` with SourceOver alpha blending; the old
//!    button bitmap is deleted after `BM_SETIMAGE` (43697).
//!
//!    The port resolves [`ItemInfoData::icon`] (the asset's
//!    `Standard/IconFilename`; `None`/empty = no icon) in this order: the path
//!    as given (absolute or cwd-relative), `<modtool_dir>/modgraphics/<icon>`
//!    (the AutoIt `$APPGFX` layout, with a `.png` → `.dds` sibling fallback),
//!    `<modtool_dir>/<icon>`, `<editor_files>/<icon>`, `<res_dir>/<icon>` and
//!    `Resources::res_file` for bare `res/` file names. BMP/PNG/JPEG and DDS
//!    are decoded with [`crate::icon_ui::decode_image`] (pure-Rust DDS path).
//!    The `48×48` composited opaque RGBA image is uploaded through
//!    [`NativeForm::set_image_rgba`] (`BM_SETIMAGE` on `$IIPIC`); bitmap
//!    lifetime is tracked/freed by `NativeForm`.
//!
//!    Honest state: [`ItemInfoDialog::icon_painted`],
//!    [`ItemInfoDialog::painted_icon_path`], [`ItemInfoDialog::painted_backdrop`]
//!    and [`ItemInfoDialog::composited_icon`] expose the result;
//!    [`ItemInfoDialog::icon_error`] records why a configured icon could not
//!    be painted (not found / decode error / bitmap creation failure). When
//!    there is no icon path, or resolving/decoding the icon fails, the
//!    existing fallback is kept: `$IIPIC` shows the rarity backdrop (or
//!    `back_common.bmp`) via [`NativeForm::set_image`] at its original 75×75
//!    bitmap size (AutoIt instead resized the backdrop to 48×48 through the
//!    same blend when the icon was missing).
//!
//!    Deviations: the AutoIt `$ODICTICONS` cache (`ICONFORID` returning a
//!    GUID-mapped absolute path, 44885–44891) is not loaded inside this dead
//!    dialog; callers can pass the absolute icon path in
//!    [`ItemInfoData::icon`] (or rely on the relative/`modgraphics`/`res`
//!    candidates above). The `ControlGetPos($G_PNG_WND, …)` size lookup
//!    (49247) uses `$G_PNG_WND = ""` in `SHOWITEMINFO`; the port uses the F30
//!    `$IIPIC` spec rectangle (`48×48`). The composite is stretched to the
//!    whole control like AutoIt (no aspect-preserving letterboxing).
//! 3. **Region line omitted.** `GUICTRLSETPNG` appends the translated region
//!    when the region dictionary knows the object; `ItemModel` carries no
//!    region list, so the tooltip has the name, rarity and GUID lines.
//! 4. **Self-contained data lookup.** The original read the current Item
//!    editor's `$IGUID` global; the Rust dialog takes an [`ItemInfoData`]
//!    value, so it works without an open Item editor. The Item editor can
//!    build it later with [`ItemInfoData::from_model`].
//! 5. **Modal option.** The source does not disable its parent; the blocking
//!    helper accepts `modal: bool` and only disables/re-enables the owner when
//!    asked (requirement for modal helpers).

use std::fs;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, PostQuitMessage, SetForegroundWindow};

use modtool_core::asset_xml::Document;
use modtool_features::editors_objects::{ItemEditor, ItemModel, default_allocation_for_template};
use modtool_features::icons::safe_icon_relative;
use modtool_features::translation::GameTextDictionary;

use crate::form::{Lang, translate};
use crate::form_data_extra;
use crate::icon_ui::decode_image;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::resources::Resources;

/// Inventory id of the item info dialog (`SHOWITEMINFO`).
pub const ITEMINFO_FORM_ID: &str = "F30";
/// `$GUIW` (60640).
pub const ITEMINFO_WIDTH: i32 = 360;
/// `$GUIH` (60641).
pub const ITEMINFO_HEIGHT: i32 = 280;
/// `$G_DEFBACKBUTTON` (38553) / F30 `$IIPIC` spec image.
pub const ITEMINFO_DEFAULT_IMAGE: &str = "back_common.bmp";
/// `$IIPIC` icon/image size in the F30 table (`GUICtrlCreateButton("", 16, 56,
/// 48, 48, $BS_BITMAP)`, 60655); fallback for the spec-driven size used by
/// `GUICTRLSETPNG`'s `_GDIBLENDIMAGES` target (49247/49253).
pub const ITEMINFO_ICON_SIZE: u32 = 48;
/// Centring offset relative to the 1600×692 editor (`$G_GUI_W/H`).
pub const ITEMINFO_OWNER_OFFSET: (i32, i32) =
    ((1600 - ITEMINFO_WIDTH) / 2, (692 - ITEMINFO_HEIGHT) / 2);

/// Item data shown by [`ItemInfoDialog`].
///
/// Built by the Item editor / callers from the typed [`ItemModel`] (or
/// directly in tests). Fields map to the widgets the original declared:
/// * `name` / `rarity` / `guid` → `$IIPIC` tooltip (`GUICTRLSETPNG`);
/// * `allocation` → `$IIALLOCATION` (original left it empty);
/// * `influences` → `$IITARGET` (original left it empty).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemInfoData {
    /// Item GUID (`$IGUID` / `GUICtrlSetData($IIPIC, $ID)`).
    pub guid: String,
    /// Display name (`TEXTFORID(guid)` or `Standard/Name`).
    pub name: String,
    /// Asset template (`Asset/Template`).
    pub template: String,
    /// `Item/Rarity` (e.g. `Rare`; selects `back_<rarity>.bmp` and adds a
    /// translated tooltip line).
    pub rarity: Option<String>,
    /// `Item/Allocation` (e.g. `Guildhouse`).
    pub allocation: String,
    /// `ItemEffect/EffectTargets/Item/GUID` translated names joined by `", "`.
    pub influences: String,
    /// `Standard/IconFilename` (or an absolute icon path); painted over the
    /// rarity backdrop by `GUICTRLSETPNG` (see module deviation 2).
    pub icon: Option<String>,
}

impl ItemInfoData {
    /// Minimal empty item (`guid` only, all labels empty).
    pub fn empty(guid: &str) -> Self {
        Self {
            guid: guid.to_owned(),
            ..Self::default()
        }
    }

    /// Build from a loaded [`ItemModel`] and the `TEXTFORID` dictionary.
    ///
    /// * `name`: `TEXTFORID(guid)` when translated, else `Standard/Name`, else
    ///   the GUID itself.
    /// * `allocation`: `Item/Allocation`, else
    ///   `default_allocation_for_template(template)` (the value
    ///   `LOADITEMXML_INTERNAL` 49477–49490 uses), else empty.
    /// * `influences`: every `ItemEffect` target GUID resolved through
    ///   `TEXTFORID` and joined with `", "`.
    pub fn from_model(model: &ItemModel, names: &GameTextDictionary) -> Self {
        let translated = names.text_for_id(&model.guid);
        let name = if !translated.is_empty() && translated != model.guid {
            translated
        } else {
            model
                .standard
                .name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| model.guid.clone())
        };
        let allocation = model
            .item
            .allocation
            .clone()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| default_allocation_for_template(&model.template).map(str::to_owned))
            .unwrap_or_default();
        let influences = model
            .item_effect
            .targets
            .iter()
            .map(|target| names.text_for_id(target))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        let rarity = model
            .item
            .rarity
            .clone()
            .filter(|value| !value.trim().is_empty());
        Self {
            guid: model.guid.clone(),
            name,
            template: model.template.clone(),
            rarity,
            allocation,
            influences,
            icon: model.standard.icon_filename.clone(),
        }
    }

    /// Load an item from an `assets.xml`-shaped [`Document`] by GUID using
    /// `ItemEditor::load` and build its info data.
    pub fn from_document(
        document: &Document,
        guid: &str,
        names: &GameTextDictionary,
    ) -> Result<Self, String> {
        let editor = ItemEditor::load(document, guid).map_err(|error| error.to_string())?;
        Ok(Self::from_model(&editor.model, names))
    }

    /// Read an XML file (e.g. `EditorFiles/_tAll/<guid> [Name].xml`), load the
    /// item asset by `guid` and build its info data.
    pub fn from_asset_file(
        path: &Path,
        guid: &str,
        names: &GameTextDictionary,
    ) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let document = Document::parse_bytes(&bytes)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Self::from_document(&document, guid, names)
    }

    /// Rarity backdrop file name chosen by `GUICTRLSETPNG` (`back_<rarity>.bmp`,
    /// AUTOCOLOR = 1 and Item editor mode), falling back to `back_common.bmp`
    /// when the bitmap is not shipped or the item has no rarity.
    pub fn backdrop(&self, resources: &Resources) -> String {
        if let Some(rarity) = self
            .rarity
            .as_deref()
            .map(str::trim)
            .filter(|rarity| !rarity.is_empty())
        {
            let candidate = format!("back_{}.bmp", rarity.to_lowercase());
            if resources.res_file(&candidate).is_some() {
                return candidate;
            }
        }
        ITEMINFO_DEFAULT_IMAGE.to_owned()
    }

    /// `GUICTRLSETPNG` tooltip (49211–49227):
    /// `TEXTFORID(ID)` + optional `\r\n<translated rarity>` + `\r\nGUID: ID`;
    /// `GT("empty")` when the GUID is not a positive integer.
    pub fn tooltip(&self, lang: Lang) -> String {
        let positive = self
            .guid
            .trim()
            .parse::<i64>()
            .map(|value| value > 0)
            .unwrap_or(false);
        if !positive {
            return translate(lang, "empty");
        }
        let display_name = if self.name.is_empty() {
            self.guid.clone()
        } else {
            self.name.clone()
        };
        let mut tip = display_name;
        if let Some(rarity) = self
            .rarity
            .as_deref()
            .map(str::trim)
            .filter(|rarity| !rarity.is_empty())
        {
            tip.push_str("\r\n");
            tip.push_str(&translate(lang, rarity));
        }
        tip.push_str("\r\nGUID: ");
        tip.push_str(self.guid.trim());
        tip
    }
}

/// `$IIPIC` control dimensions from the F30 table (`48×48`, 60655);
/// [`ITEMINFO_ICON_SIZE`] is the fallback if the row is not found.
fn icon_control_size() -> (u32, u32) {
    form_data_extra::form(ITEMINFO_FORM_ID)
        .and_then(|form| form.controls.iter().find(|spec| spec.var == "$IIPIC"))
        .map(|spec| (spec.rect.w.max(1) as u32, spec.rect.h.max(1) as u32))
        .unwrap_or((ITEMINFO_ICON_SIZE, ITEMINFO_ICON_SIZE))
}

/// Existing file at `path`, or the `.dds` sibling when `path` names a
/// missing `.png` (`icon_copy`/`topng` convention for shipped DDS icons).
fn existing_icon_file(path: PathBuf) -> Option<PathBuf> {
    if path.is_file() {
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

/// Resolve [`ItemInfoData::icon`] (`Standard/IconFilename` or an absolute
/// path) to an existing file: direct path, `<modtool_dir>/modgraphics/<icon>`
/// (the `$APPGFX` layout, `.png` → `.dds` fallback), `<modtool_dir>/<icon>`,
/// `<editor_files>/<icon>`, `<res_dir>/<icon>`, then `Resources::res_file`
/// for bare `res/` names.
pub(crate) fn resolve_icon_path(resources: &Resources, icon: &str) -> Option<PathBuf> {
    let raw = icon.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some(found) = existing_icon_file(PathBuf::from(raw)) {
        return Some(found);
    }
    if let Some(relative) = safe_icon_relative(raw) {
        // Icons of own mods (53272).
        let own = crate::paths::home(resources).join("modgraphics");
        if let Some(found) = existing_icon_file(own.join(&relative)) {
            return Some(found);
        }
        if let Some(modtool_dir) = &resources.modtool_dir {
            for base in [modtool_dir.join("modgraphics"), modtool_dir.clone()] {
                if let Some(found) = existing_icon_file(base.join(&relative)) {
                    return Some(found);
                }
            }
        }
        if let Some(editor_files) = &resources.editor_files
            && let Some(found) = existing_icon_file(editor_files.join(&relative))
        {
            return Some(found);
        }
        if let Some(res_dir) = &resources.res_dir
            && let Some(found) = existing_icon_file(res_dir.join(&relative))
        {
            return Some(found);
        }
    }
    if let Some(found) = resources.res_file(raw) {
        return Some(found);
    }
    None
}

/// High-quality bicubic resize (`_GDIPlus_ImageResize` default
/// `$GDIP_INTERPOLATIONMODE_HIGHQUALITYBICUBIC`, 43667–43673).
pub(crate) fn resize_bicubic(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if image.width() == width && image.height() == height {
        return image.clone();
    }
    image::imageops::resize(
        image,
        width,
        height,
        image::imageops::FilterType::CatmullRom,
    )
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
                dst.put_pixel(x, y, image::Rgba([top[0], top[1], top[2], 255]));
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
                image::Rgba([
                    blend(top[0], bottom[0]),
                    blend(top[1], bottom[1]),
                    blend(top[2], bottom[2]),
                    out_a.min(255) as u8,
                ]),
            );
        }
    }
}

/// Native `SHOWITEMINFO` dialog (F30: 360×280 popup).
pub struct ItemInfoDialog {
    /// The native F30 form (15 controls).
    pub form: NativeForm,
    lang: Lang,
    info: ItemInfoData,
    done: bool,
    painted_icon: Option<PathBuf>,
    icon_error: Option<String>,
    painted_backdrop: Option<String>,
    composited_icon: Option<RgbaImage>,
}

impl ItemInfoDialog {
    /// Create, fill and show the dialog hidden-first with `owner` set when
    /// `parent` is a real window. Centred on the 1600×692 editor like 60644.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        info: ItemInfoData,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form(ITEMINFO_FORM_ID)
            .ok_or_else(|| "form spec F30 (SHOWITEMINFO) is missing".to_owned())?;
        let owner = if parent.is_null() { None } else { Some(parent) };
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(ITEMINFO_OWNER_OFFSET),
            },
        )?;
        let mut dialog = Self {
            form,
            lang,
            info,
            done: false,
            painted_icon: None,
            icon_error: None,
            painted_backdrop: None,
            composited_icon: None,
        };
        dialog.fill(resources);
        dialog.form.show();
        Ok(dialog)
    }

    /// Fill every widget from the info data:
    /// * `$IIALLOCATION` / `$IITARGET` from the typed model (deviation 1);
    /// * `$IIPIC` text (`GUICtrlSetData`), icon-over-rarity-backdrop composite
    ///   or fallback backdrop + tooltip (`GUICTRLSETPNG`, 49200–49263).
    fn fill(&mut self, resources: &Resources) {
        self.form.set_text("$IIALLOCATION", &self.info.allocation);
        self.form.set_text("$IITARGET", &self.info.influences);
        self.form.set_text("$IIPIC", self.info.guid.trim());
        let backdrop = self.info.backdrop(resources);
        self.painted_backdrop = Some(backdrop.clone());
        self.painted_icon = None;
        self.icon_error = None;
        self.composited_icon = None;
        let mut painted = false;
        if let Some(icon_raw) = self
            .info
            .icon
            .as_deref()
            .map(str::trim)
            .filter(|icon| !icon.is_empty())
        {
            match self.paint_icon(resources, icon_raw, &backdrop) {
                Ok((icon_path, composite)) => {
                    self.painted_icon = Some(icon_path);
                    self.composited_icon = Some(composite);
                    painted = true;
                }
                Err(error) => {
                    self.icon_error = Some(error);
                }
            }
        }
        if !painted {
            // Existing rarity-backdrop fallback (`set_image` on `res/`).
            self.form.set_image("$IIPIC", resources, &backdrop);
        }
        self.form
            .update_tip("$IIPIC", &self.info.tooltip(self.lang));
    }

    /// Paint `GUICTRLSETPNG` (`_GDIBLENDIMAGES`, 43666–43681 / 49251–49253):
    /// decode icon + backdrop, resize both to the `$IIPIC` control size
    /// (48×48, high-quality bicubic `CatmullRom`), alpha-blend the icon over
    /// the backdrop and upload the resulting opaque RGBA DIB through
    /// `NativeForm::set_image_rgba` (`BM_SETIMAGE`).
    fn paint_icon(
        &self,
        resources: &Resources,
        icon_raw: &str,
        backdrop: &str,
    ) -> Result<(PathBuf, RgbaImage), String> {
        let icon_path = resolve_icon_path(resources, icon_raw)
            .ok_or_else(|| format!("icon not found: {icon_raw}"))?;
        let icon =
            decode_image(&icon_path).map_err(|error| format!("icon decode failed: {error}"))?;
        let backdrop_path = resources
            .res_file(backdrop)
            .ok_or_else(|| format!("backdrop not found: {backdrop}"))?;
        let backdrop_image = decode_image(&backdrop_path)
            .map_err(|error| format!("backdrop decode failed: {error}"))?;
        let (width, height) = icon_control_size();
        let mut composite = resize_bicubic(&backdrop_image, width, height);
        let front = resize_bicubic(&icon, width, height);
        alpha_blend_over(&mut composite, &front);
        if self.form.set_image_rgba("$IIPIC", &composite) {
            Ok((icon_path, composite))
        } else {
            Err("could not create bitmap for item icon".to_owned())
        }
    }

    /// Current info data.
    pub fn info(&self) -> &ItemInfoData {
        &self.info
    }

    /// `true` when a custom icon was composited over the backdrop and set on
    /// `$IIPIC`; `false` when the plain rarity-backdrop fallback is shown.
    pub fn icon_painted(&self) -> bool {
        self.painted_icon.is_some()
    }

    /// Resolved icon file that was painted over the backdrop (`None` when the
    /// backdrop fallback is shown or no icon is configured).
    pub fn painted_icon_path(&self) -> Option<&Path> {
        self.painted_icon.as_deref()
    }

    /// Rarity backdrop file used for compositing / fallback
    /// (`back_<rarity>.bmp` or `back_common.bmp`).
    pub fn painted_backdrop(&self) -> Option<&str> {
        self.painted_backdrop.as_deref()
    }

    /// Why a configured [`ItemInfoData::icon`] was not painted (`None` when
    /// no icon is configured or painting succeeded); the backdrop fallback is
    /// shown in that case.
    pub fn icon_error(&self) -> Option<&str> {
        self.icon_error.as_deref()
    }

    /// Final 48×48 composited RGBA image uploaded to `$IIPIC` when an icon was
    /// painted (`None` for the backdrop fallback); tests/evidence helper.
    pub fn composited_icon(&self) -> Option<&RgbaImage> {
        self.composited_icon.as_ref()
    }

    /// Current UI language.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// `true` after right-click / close / Esc.
    pub fn is_finished(&self) -> bool {
        self.done
    }

    /// Replace the shown data (keeps the window open).
    pub fn set_info(&mut self, resources: &Resources, info: ItemInfoData) {
        self.info = info;
        self.fill(resources);
    }

    /// Re-create the form in another language preserving the shown data
    /// (including the painted icon / fallback state, which `fill` recomputes
    /// on the new form).
    pub fn set_language(
        &mut self,
        resources: &Resources,
        lang: Lang,
        parent: HWND,
    ) -> Result<(), String> {
        let spec = form_data_extra::form(ITEMINFO_FORM_ID)
            .ok_or_else(|| "form spec F30 (SHOWITEMINFO) is missing".to_owned())?;
        let owner = if parent.is_null() { None } else { Some(parent) };
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(ITEMINFO_OWNER_OFFSET),
            },
        )?;
        let old = std::mem::replace(&mut self.form, form);
        drop(old);
        self.lang = lang;
        self.fill(resources);
        self.form.show();
        Ok(())
    }

    /// Feed one event. Returns `true` when the dialog finished.
    ///
    /// * `$GUI_EVENT_SECONDARYUP` (any context-menu event of this dialog) →
    ///   close (60670–60674).
    /// * Close / Destroyed / Esc → close (fixed; the source ignored them).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.done = true;
            }
            UiEvent::ContextMenu { window, .. } if window == hwnd => {
                self.done = true;
            }
            UiEvent::Key { vk: 0x1B, .. } => {
                self.done = true;
            }
            _ => {}
        }
        self.done
    }
}

/// Blocking `SHOWITEMINFO` helper (60639–60677): creates the dialog centred on
/// the editor, optionally disables `parent` (`modal`), pumps messages until
/// right-click / close / Esc, then drops the form (re-enabling and focusing
/// `parent` when it was disabled).
pub fn show_item_info(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    info: ItemInfoData,
    modal: bool,
) {
    show_item_info_with_hook(parent, lang, resources, info, modal, None);
}

/// [`show_item_info`] with a test/embedding hook run once right after the
/// window is shown (same pattern as `history_ui::open_history`'s
/// `on_opened`).
pub fn show_item_info_with_hook(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    info: ItemInfoData,
    modal: bool,
    mut hook: Option<&mut dyn FnMut(&mut ItemInfoDialog)>,
) {
    let dialog = match ItemInfoDialog::open(resources, lang, parent, info) {
        Ok(dialog) => dialog,
        Err(_) => return,
    };
    let dialog = std::cell::RefCell::new(dialog);
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    let disable_parent = modal && has_parent;
    if disable_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(hook) = hook.as_mut() {
        hook(&mut dialog.borrow_mut());
    }
    loop {
        {
            let current = dialog.borrow();
            if current.is_finished() {
                break;
            }
        }
        if !pump_messages(10) {
            unsafe {
                PostQuitMessage(0);
            }
            break;
        }
        let events = drain_events();
        let mut guard = dialog.borrow_mut();
        let mut finished = false;
        for event in events {
            if guard.handle_event(event) {
                finished = true;
                break;
            }
        }
        drop(guard);
        if finished {
            break;
        }
    }
    drop(dialog);
    if disable_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
}
