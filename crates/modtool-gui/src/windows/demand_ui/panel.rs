//! The window with the goods of a population (`CREATEDEMANDPREVIEW` 74999, `UPDATEDEMANDPREVIEW` 74938, `CHECKDEMANDPREVIEW` 74926).

use super::*;

/// Highlight background of a product button when it is the product currently
/// open in the Product editor (`$PGUID = $PRODUCT`, 74971 / 74979).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewHighlight {
    /// `back_legendary.bmp` (Basics / `HappinessValue` absent).
    Legendary,
    /// `back_uncommon.bmp` (Luxury).
    Uncommon,
}

impl PreviewHighlight {
    /// `res/` bitmap used as the blend background.
    pub const fn background_file(self) -> &'static str {
        match self {
            PreviewHighlight::Legendary => RES_FILE_BACK_LEGENDARY,
            PreviewHighlight::Uncommon => RES_FILE_BACK_UNCOMMON,
        }
    }
}

/// State of one of the 48 demand buttons.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ButtonVisual {
    /// Product GUID shown in the button (`None` = empty
    /// `pop_empty_btn.bmp`).
    pub product: Option<String>,
    /// Resolved product icon file (`ICONFORID`, when present on disk).
    pub icon: Option<PathBuf>,
    /// Highlight background selected for the current product.
    pub highlight: Option<PreviewHighlight>,
    /// Tooltip text (`TEXTFORID`, GUID, `+<SupplyWeight> Residents` for
    /// basics).
    pub tooltip: String,
}

impl ButtonVisual {
    /// Empty button (`pop_empty_btn.bmp`, empty tooltip).
    pub fn empty() -> Self {
        Self::default()
    }

    /// True when no product is displayed in this slot.
    pub fn is_empty(&self) -> bool {
        self.product.is_none()
    }
}

/// Report of one [`DemandPreviewPanel::update_population`] call
/// (`UPDATEDEMANDPREVIEW`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemandPreviewUpdate {
    /// Population GUID passed to the update.
    pub population_guid: String,
    /// Total basic items read from the database.
    pub basics: usize,
    /// Total luxury items read from the database.
    pub luxuries: usize,
    /// Basic items beyond the 24 available buttons (deviation 6).
    pub overflow_basics: usize,
    /// Luxury items beyond the 24 available buttons.
    pub overflow_luxuries: usize,
}

fn at_button_size(image: &RgbaImage) -> RgbaImage {
    resize_bicubic(
        image,
        PREVIEW_BUTTON_SIZE as u32,
        PREVIEW_BUTTON_SIZE as u32,
    )
}

/// Compose `background` (resized to 40×40) with `front` (resized to 40×40)
/// alpha-blended over it, like `_GDIBLENDIMAGES` / `GUICtrlPurePng`.
pub fn compose_button_image(background: &RgbaImage, front: &RgbaImage) -> RgbaImage {
    let mut composed = at_button_size(background);
    let resized_front = at_button_size(front);
    alpha_blend_over(&mut composed, &resized_front);
    premultiplied(composed)
}

/// Control table of `CREATEDEMANDPREVIEW` (F57): the 61 inventory rows of
/// `tables::form("F57")` (8 `CREATEWINDOW` frame pictures, the
/// duplicate 430×40 `top_clear.bmp`, `$TITLE`, labels Basics/Luxury,
/// `$BTCLOSEDEMANDPREVIEW` and the 24 + 24 `$DEMANDSBASICS[n]` /
/// `$DEMANDSLUXURY[n]` bitmap buttons) with a single-space placeholder
/// tooltip on the 48 demand buttons so the native runtime registers them for
/// `GUICtrlSetTip` (deviation 4).
pub fn demand_preview_specs() -> Vec<ControlSpec> {
    let Some(form) = tables::form("F57") else {
        return Vec::new();
    };
    let mut specs = form.controls.to_vec();
    for spec in &mut specs {
        if spec.var.starts_with("$DEMANDSBASICS[") || spec.var.starts_with("$DEMANDSLUXURY[") {
            spec.tooltip_en = " ";
            spec.tooltip_de = " ";
        }
    }
    specs
}

/// `&'static` copy of [`demand_preview_specs`] for `NativeForm::create`
/// (leaked once per process, like the other F-table modules).
fn static_preview_specs() -> Result<&'static [ControlSpec], String> {
    static SPECS: std::sync::OnceLock<&'static [ControlSpec]> = std::sync::OnceLock::new();
    if let Some(specs) = SPECS.get() {
        return Ok(specs);
    }
    let Some(extra) = tables::form("F57") else {
        return Err("F57 CREATEDEMANDPREVIEW inventory spec not available".to_owned());
    };
    let specs = demand_preview_specs();
    if specs.len() != extra.controls.len() || specs.is_empty() {
        return Err("F57 spec table is incomplete".to_owned());
    }
    let leaked: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
    Ok(*SPECS.get_or_init(|| leaked))
}

/// Native "Demand Preview" panel (`CREATEDEMANDPREVIEW`, F57, 74999–75057)
/// with the `UPDATEDEMANDPREVIEW` goods grid.
pub struct DemandPreviewPanel {
    /// Native window (480×428 layered popup, topmost) + 61 real controls.
    pub form: NativeForm,
    /// UI language used for labels, translations and game texts.
    pub lang: Lang,
    resources: Resources,
    layout: DemandLayout,
    texts: GameTexts,
    icons: IconLibrary,
    product_guid: String,
    population_guid: Option<String>,
    basics: Vec<ButtonVisual>,
    luxuries: Vec<ButtonVisual>,
    empty_rgba: Option<RgbaImage>,
    backgrounds: HashMap<&'static str, Option<RgbaImage>>,
    icon_cache: HashMap<PathBuf, Option<RgbaImage>>,
    copy_report: PopulationCopyReport,
    /// `CHECKDEMANDPREVIEW` returned 1 (`$BTCLOSEDEMANDPREVIEW`), or the
    /// window was closed.
    pub done: bool,
}

impl DemandPreviewPanel {
    /// `CREATEDEMANDPREVIEW()` (74999–75057) followed by
    /// `UPDATEDEMANDPREVIEW($POPGUID)` when `population_guid` is non-empty
    /// (the Product editor's `$DEFPOPULATION` handler, 71705–71710).
    ///
    /// * Copies `EditorFiles/Population` to `Temp/Population` when the
    ///   working folder does not exist (75028, [`ensure_population_copy`]).
    /// * Builds the 480×428 layered popup from the F57 inventory, positioned
    ///   at `parent origin + (960, 254)` (with a null parent: `(960, 254)`),
    ///   topmost (`WinSetOnTop`).
    /// * Loads `TEXTFORID` texts from [`Resources`] and the icon dictionary
    ///   from `<layout>/Temp/icons.cache` (`IconLibrary::load_modtool_caches`).
    /// * Shows the panel after the initial reset/draw.
    ///
    /// Errors while reading the working demands database are only
    /// written to the log: the panel opens with empty buttons, like the original.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        layout: &DemandLayout,
        product_guid: &str,
        population_guid: Option<&str>,
    ) -> Result<Self, String> {
        let Some(extra) = tables::form("F57") else {
            return Err("F57 CREATEDEMANDPREVIEW inventory spec not available".to_owned());
        };
        let copy_report = ensure_population_copy(layout)?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let icons = IconLibrary::load_modtool_caches(layout.app_dir(), &resources.compatibility());
        let position = if parent.is_null() {
            (PREVIEW_OFFSET_X, PREVIEW_OFFSET_Y)
        } else {
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetWindowRect(parent, &mut rect);
            }
            (rect.left + PREVIEW_OFFSET_X, rect.top + PREVIEW_OFFSET_Y)
        };
        let specs = static_preview_specs()?;
        let form = NativeForm::create(
            &extra.window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some(position),
                owner: None,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let mut panel = Self {
            form,
            lang,
            resources: resources.clone(),
            layout: layout.clone(),
            texts,
            icons,
            product_guid: product_guid.to_owned(),
            population_guid: None,
            basics: vec![ButtonVisual::empty(); PREVIEW_GRID_SLOTS],
            luxuries: vec![ButtonVisual::empty(); PREVIEW_GRID_SLOTS],
            empty_rgba: None,
            backgrounds: HashMap::new(),
            icon_cache: HashMap::new(),
            copy_report,
            done: false,
        };
        panel.reset_buttons();
        if let Some(population) = population_guid.filter(|guid| !guid.trim().is_empty()) {
            if let Err(error) = panel.update_population(population) {
                eprintln!("warning: demand preview: {error}");
            }
        }
        panel.show();
        Ok(panel)
    }

    /// Show/raise the panel (`PRODUCT_EDITOR` 71708: `GUISetState(@SW_SHOW)`
    /// after `CREATEDEMANDPREVIEW` 74999–75057) and re-apply
    /// `WinSetOnTop($DEMANDGUI, "", 1)` (75029).
    pub fn show(&self) {
        self.form.show();
        // WinSetOnTop only sticks reliably on a visible window, so it runs
        // after ShowWindow (the panel is created hidden, deviation 9).
        unsafe {
            SetWindowPos(
                self.form.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    /// `$IGUID` currently edited in the Product editor (read at each
    /// `UPDATEDEMANDPREVIEW` for the highlight background).
    pub fn product_guid(&self) -> &str {
        &self.product_guid
    }

    /// Set `$IGUID`; call [`refresh`](Self::refresh) to re-apply highlights
    /// (the source reads `$IGUID` on each `UPDATEDEMANDPREVIEW`).
    pub fn set_product_guid(&mut self, product_guid: &str) {
        self.product_guid = product_guid.to_owned();
    }

    /// Last population GUID passed to [`update_population`](Self::update_population).
    pub fn population_guid(&self) -> Option<&str> {
        self.population_guid.as_deref()
    }

    /// [`DemandLayout`] used by this panel.
    pub fn layout(&self) -> &DemandLayout {
        &self.layout
    }

    /// `Temp/Population` copy report from panel creation (75028).
    pub fn copy_report(&self) -> &PopulationCopyReport {
        &self.copy_report
    }

    /// Basic goods grid state (24 slots, `$DEMANDSBASICS[0..23]`).
    pub fn basic_buttons(&self) -> &[ButtonVisual] {
        &self.basics
    }

    /// Luxury goods grid state (24 slots, `$DEMANDSLUXURY[0..23]`).
    pub fn luxury_buttons(&self) -> &[ButtonVisual] {
        &self.luxuries
    }

    /// Icon dictionary used for `ICONFORID`/`GUICtrlPurePng`.
    pub fn icon_library(&self) -> &IconLibrary {
        &self.icons
    }

    /// `CHECKDEMANDPREVIEW` state: `true` once the panel should be destroyed.
    pub fn done(&self) -> bool {
        self.done
    }

    /// Programmatic close (`_GUIDelete($DEMANDGUI)`).
    pub fn close(&mut self) {
        self.done = true;
    }

    // -- text / tooltip helpers -------------------------------------------

    fn basic_tooltip(&self, product: &str, supply_weight: &str) -> String {
        // 74974: TEXTFORID($PRODUCT) & @CRLF & "GUID: " & $PRODUCT & @CRLF &
        //        "+" & $VALSUPPLY[1] & " " & GUI_TRANSLATE("Residents")
        format!(
            "{}\r\nGUID: {}\r\n+{} {}",
            self.texts.text_for_id(product),
            product,
            supply_weight,
            translate(self.lang, "Residents")
        )
    }

    fn luxury_tooltip(&self, product: &str) -> String {
        // 74982: TEXTFORID($PRODUCT) & @CRLF & "GUID: " & $PRODUCT
        format!("{}\r\nGUID: {}", self.texts.text_for_id(product), product)
    }

    // -- image composition -----------------------------------------------

    fn background_image(&mut self, res_name: &'static str) -> Option<RgbaImage> {
        if let Some(cached) = self.backgrounds.get(res_name) {
            return cached.clone();
        }
        let decoded = self
            .resources
            .res_file(res_name)
            .and_then(|path| decode_image(&path).ok())
            .map(|image| at_button_size(&image));
        self.backgrounds.insert(res_name, decoded.clone());
        decoded
    }

    fn empty_button_image(&mut self) -> Option<RgbaImage> {
        if self.empty_rgba.is_none() {
            self.empty_rgba = self
                .resources
                .res_file(RES_FILE_EMPTY_BUTTON)
                .and_then(|path| decode_image(&path).ok())
                .map(|image| at_button_size(&image));
        }
        self.empty_rgba.clone()
    }

    fn product_button_image(
        &mut self,
        icon_path: &Path,
        highlight: Option<PreviewHighlight>,
    ) -> Option<RgbaImage> {
        let background_name = highlight
            .map(PreviewHighlight::background_file)
            .unwrap_or(RES_FILE_BACK_DEFAULT);
        let background = self.background_image(background_name)?;
        let key = icon_path.to_path_buf();
        let front = if let Some(cached) = self.icon_cache.get(&key) {
            cached.clone()
        } else {
            let decoded = decode_image(icon_path)
                .ok()
                .map(|image| at_button_size(&image));
            self.icon_cache.insert(key, decoded.clone());
            decoded
        }?;
        Some(compose_button_image(&background, &front))
    }

    fn resolve_product_icon(&self, product: &str) -> Option<PathBuf> {
        let path = self.icons.icon_path(product)?;
        path.is_file().then(|| path.to_path_buf())
    }

    fn set_slot_visual(&mut self, basic: bool, slot: usize, visual: ButtonVisual) {
        let desired = match (&visual.product, &visual.icon) {
            (Some(_), Some(path)) => match self.product_button_image(path, visual.highlight) {
                Some(image) => Some(image),
                None => self.empty_button_image(),
            },
            _ => self.empty_button_image(),
        };
        let var = if basic {
            ICON_BUTTON_VARS_BASIC[slot]
        } else {
            ICON_BUTTON_VARS_LUXURY[slot]
        };
        if let Some(image) = desired {
            self.form.set_image_rgba(var, &image);
        }
        self.form.update_tip(var, &visual.tooltip);
        self.form.set_text(var, "");
        if basic {
            self.basics[slot] = visual;
        } else {
            self.luxuries[slot] = visual;
        }
    }

    /// Reset every button to `pop_empty_btn.bmp` with an empty tooltip and
    /// text (74954–74959).
    fn reset_buttons(&mut self) {
        for slot in 0..PREVIEW_GRID_SLOTS {
            self.set_slot_visual(true, slot, ButtonVisual::empty());
            self.set_slot_visual(false, slot, ButtonVisual::empty());
        }
    }

    // -- UPDATEDEMANDPREVIEW (74938–74998) --------------------------------

    /// `UPDATEDEMANDPREVIEW($POPGUID)` (74938–74998).
    ///
    /// Resets all 48 buttons to `pop_empty_btn.bmp` (74954–74959), reads the
    /// working `Temp/Population/000000 [Demands].xml`, fills the **Basics**
    /// grid with items that have `SupplyWeight` but no `HappinessValue` and
    /// the **Luxury** grid with the rest, sets the tooltips from
    /// `TEXTFORID`/GUID/`SupplyWeight`, highlights the product equal to
    /// [`product_guid`](Self::product_guid) with `back_legendary.bmp` /
    /// `back_uncommon.bmp`, and blends product icons from the icon
    /// dictionary over the background (or leaves `pop_empty_btn.bmp` when no
    /// icon exists).
    ///
    /// Returns the slot counts and overflow beyond 24 per grid; an unreadable
    /// working database returns `Err` and leaves all buttons empty.
    pub fn update_population(
        &mut self,
        population_guid: &str,
    ) -> Result<DemandPreviewUpdate, String> {
        let guid = population_guid.trim();
        self.population_guid = Some(guid.to_owned());
        self.reset_buttons();
        let db = DemandsDatabase::load(&self.layout.working_demands_path())?;
        let basics = db.preview_basics(guid);
        let luxuries = db.preview_luxuries(guid);
        let report = DemandPreviewUpdate {
            population_guid: guid.to_owned(),
            basics: basics.len(),
            luxuries: luxuries.len(),
            overflow_basics: basics.len().saturating_sub(PREVIEW_GRID_SLOTS),
            overflow_luxuries: luxuries.len().saturating_sub(PREVIEW_GRID_SLOTS),
        };
        let current_product = self.product_guid.trim().to_ascii_lowercase();
        let basics: Vec<(String, String)> = basics
            .into_iter()
            .take(PREVIEW_GRID_SLOTS)
            .map(|input| {
                (
                    input.product.clone(),
                    input.supply_weight.clone().unwrap_or_default(),
                )
            })
            .collect();
        for (slot, (product, supply_weight)) in basics.into_iter().enumerate() {
            let highlight = if !current_product.is_empty()
                && current_product == product.trim().to_ascii_lowercase()
            {
                Some(PreviewHighlight::Legendary)
            } else {
                None
            };
            let icon = self.resolve_product_icon(&product);
            let tooltip = self.basic_tooltip(&product, &supply_weight);
            self.set_slot_visual(
                true,
                slot,
                ButtonVisual {
                    product: Some(product),
                    icon,
                    highlight,
                    tooltip,
                },
            );
        }
        let luxuries: Vec<String> = luxuries
            .into_iter()
            .take(PREVIEW_GRID_SLOTS)
            .map(|input| input.product.clone())
            .collect();
        for (slot, product) in luxuries.into_iter().enumerate() {
            let highlight = if !current_product.is_empty()
                && current_product == product.trim().to_ascii_lowercase()
            {
                Some(PreviewHighlight::Uncommon)
            } else {
                None
            };
            let icon = self.resolve_product_icon(&product);
            let tooltip = self.luxury_tooltip(&product);
            self.set_slot_visual(
                false,
                slot,
                ButtonVisual {
                    product: Some(product),
                    icon,
                    highlight,
                    tooltip,
                },
            );
        }
        Ok(report)
    }

    // -- CHECKDEMANDPREVIEW (74926–74936) ---------------------------------

    fn is_panel_window(&self, window: isize) -> bool {
        window == self.form.hwnd as isize
            || (window != 0 && self.form.var_by_hwnd(window as HWND).is_some())
    }

    /// True when `event` targets this panel: a command from one of its
    /// controls, `WM_CLOSE` of the panel window, or a key pressed on the panel
    /// or one of its controls. The Product editor can use this to decide
    /// whether an event should be passed to [`handle_event`](Self::handle_event)
    /// (which consumes it) or handled by the editor itself.
    pub fn is_panel_event(&self, event: &UiEvent) -> bool {
        match event {
            UiEvent::Close { window } => *window == self.form.hwnd as isize,
            UiEvent::Command { window, .. } => *window == self.form.hwnd as isize,
            UiEvent::Key { window, .. } => self.is_panel_window(*window),
            _ => false,
        }
    }

    /// Feed one UI event to the panel (`CHECKDEMANDPREVIEW`, 74926–74936).
    /// Returns `true` when the panel is done and must be dropped:
    ///
    /// * `$BTCLOSEDEMANDPREVIEW` click (`BN_CLICKED`);
    /// * `WM_CLOSE` on the panel window.
    ///
    /// Clicks on the 48 demand buttons and events for other windows are
    /// ignored (they return `false`).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.done = true;
                true
            }
            UiEvent::Command { window, id, code }
                if window == hwnd
                    && code == BN_CLICKED
                    && self.form.var_by_control_id(id) == Some("$BTCLOSEDEMANDPREVIEW") =>
            {
                self.done = true;
                true
            }
            _ => false,
        }
    }
}
