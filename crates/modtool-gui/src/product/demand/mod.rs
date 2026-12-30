//! Demands of the populations for a product: `REFRESHDEMAND` (50327),
//! `SAVEDEMANDVALUES` (50093), `ADDCONSUMER` (50156), `DELCONSUMER` (50175).

mod amount;
mod edit;
mod needs;
mod plan;
mod types;
mod xml;

pub use modtool_core::autoit::{autoit_int, autoit_round};
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::buildmenu::apply_menu_modops;
use modtool_tools::beautify::beautify_modops;
use windows_sys::Win32::Foundation::HWND;

use crate::demand_ui::{
    self, DemandLayout, DemandPreviewPanel, DemandPreviewUpdate, DemandsDatabase, POP_XML_TAGS,
    POPULATION_GUIDS, POPVAL_AMOUNT, POPVAL_FULLWEIGHTPOPULATIONCOUNT, POPVAL_HAPPINESSVALUE,
    POPVAL_HEATVALUE, POPVAL_MONEYVALUE, POPVAL_NOWEIGHTPOPULATIONCOUNT, POPVAL_REQUIREDFLOORLEVEL,
    POPVAL_SUPPLYWEIGHT, PopulationCopyReport, PopulationInput, SupplyBalance,
};
use crate::form::Lang;
use crate::resources::Resources;
use crate::texts::GameTexts;

pub use amount::*;
pub use needs::*;
pub use plan::*;
pub use types::*;
use xml::*;

/// Product editor population/demand state machine (`$PRODPOP*`).
pub struct PopulationDemandEditor {
    layout: DemandLayout,
    texts: GameTexts,
    product_guid: String,
    is_abstract: bool,
    selected_population: Option<String>,
    rows: Vec<DemandRow>,
    values: DemandInputValues,
    category: DemandCategory,
    last_error: Option<String>,
}

impl PopulationDemandEditor {
    /// New editor state for `layout` (empty `TEXTFORID` dictionary: names
    /// fall back to GUIDs until [`set_texts`](Self::set_texts) /
    /// [`reload_texts`](Self::reload_texts) is called).
    pub fn new(layout: DemandLayout) -> Self {
        Self {
            layout,
            texts: GameTexts::default(),
            product_guid: String::new(),
            is_abstract: false,
            selected_population: None,
            rows: Vec::new(),
            values: DemandInputValues::default(),
            category: DemandCategory::SelectPopulation,
            last_error: None,
        }
    }

    /// New editor state with a loaded `TEXTFORID` dictionary.
    pub fn with_texts(layout: DemandLayout, texts: GameTexts) -> Self {
        let mut editor = Self::new(layout);
        editor.texts = texts;
        editor
    }

    /// Working paths (`Temp/Population`, `EditorFiles/Population`).
    pub fn layout(&self) -> &DemandLayout {
        &self.layout
    }

    /// Load `TEXTFORID` texts for `lang` from `resources` (falls back to an
    /// empty dictionary when the texts file is unavailable).
    pub fn reload_texts(&mut self, resources: &Resources, lang: Lang) {
        self.texts = resources.load_texts(lang).unwrap_or_default();
    }

    /// Replace the `TEXTFORID` dictionary (names are applied on the next
    /// [`refresh_demand`](Self::refresh_demand)).
    pub fn texts(&self) -> &GameTexts {
        &self.texts
    }

    pub fn set_texts(&mut self, texts: GameTexts) {
        self.texts = texts;
    }

    /// `$IGUID` of the product being edited.
    pub fn product_guid(&self) -> &str {
        &self.product_guid
    }

    /// Set `$IGUID` (call [`refresh_demand`](Self::refresh_demand) afterwards,
    /// like `LOADPRODUCTXML` → `REFRESHDEMAND(0)` at 50421).
    pub fn set_product_guid(&mut self, product_guid: &str) {
        self.product_guid = product_guid.trim().to_owned();
    }

    /// `_ISCHECKED($CISABSTRACT)`.
    pub fn is_abstract(&self) -> bool {
        self.is_abstract
    }

    /// Set `$CISABSTRACT` (call [`refresh_demand_values`](Self::refresh_demand_values)
    /// to update the enable/disable state and button images).
    pub fn set_abstract(&mut self, is_abstract: bool) {
        self.is_abstract = is_abstract;
    }

    pub fn selected_population(&self) -> Option<&str> {
        self.selected_population.as_deref()
    }

    /// Rows of `$PRODPOP_LRESIDENTSLIST` (labels, GUIDs, sums, colours;
    /// cloned — see [`rows_slice`](Self::rows_slice) for a borrow).
    pub fn rows(&self) -> Vec<DemandRow> {
        self.rows.clone()
    }

    pub fn row(&self, population_guid: &str) -> Option<&DemandRow> {
        let wanted = population_guid.trim();
        self.rows.iter().find(|row| row.population_guid == wanted)
    }

    pub fn values(&self) -> &DemandInputValues {
        &self.values
    }

    /// `$PRODPOPVALUES[index]` (0 → `""`).
    pub fn value(&self, index: usize) -> &str {
        self.values.get(index)
    }

    /// `GUICtrlSetData($PRODPOPVALUES[index], value)` — returns `false` for
    /// index 0 / out-of-range.
    pub fn set_value(&mut self, index: usize, value: impl Into<String>) -> bool {
        self.values.set(index, value)
    }

    /// `$PRODPOPLABELS[0]` caption as currently known.
    pub fn category(&self) -> DemandCategory {
        self.category
    }

    /// Control enable flags and button images for the current selection /
    /// `$CISABSTRACT` (identical to the `REFRESHDEMANDVALUES` rules).
    pub fn controls_state(&self) -> DemandControlsState {
        let selected = self.selected_population.is_some();
        let editable = selected && !self.is_abstract;
        DemandControlsState {
            inputs_enabled: selected,
            amount_enabled: editable,
            rate_buttons_enabled: editable,
            delete_enabled: selected,
            rate_down1_image: if editable {
                RATE_IMAGE_DOWN1
            } else {
                RATE_IMAGE_DOWN1_DISABLED
            },
            rate_down2_image: if editable {
                RATE_IMAGE_DOWN2
            } else {
                RATE_IMAGE_DOWN2_DISABLED
            },
            rate_up1_image: if editable {
                RATE_IMAGE_UP1
            } else {
                RATE_IMAGE_UP1_DISABLED
            },
            rate_up2_image: if editable {
                RATE_IMAGE_UP2
            } else {
                RATE_IMAGE_UP2_DISABLED
            },
            delete_image: if selected {
                IMAGE_DELETE
            } else {
                IMAGE_DELETE_DISABLED
            },
        }
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    fn fail(&mut self, message: String) -> String {
        self.last_error = Some(message.clone());
        message
    }

    /// `_STARTUP` 42964–42968 / `CREATEDEMANDPREVIEW` 75028: copy
    /// `EditorFiles/Population` to `Temp/Population` when the working copy
    /// does not exist yet.
    pub fn ensure_population_copy(&self) -> Result<PopulationCopyReport, String> {
        demand_ui::ensure_population_copy(&self.layout)
    }

    /// Select a population row by GUID (`$IDDBLCLK = 81811` list selection,
    /// 71643–71654). Returns `false` when the GUID is not in the current
    /// list; call [`refresh_demand_values`](Self::refresh_demand_values)
    /// afterwards like the source (71647).
    pub fn select_population(&mut self, population_guid: &str) -> bool {
        let wanted = population_guid.trim();
        match self
            .rows
            .iter()
            .find(|row| row.population_guid == wanted)
            .map(|row| row.population_guid.clone())
        {
            Some(guid) => {
                self.selected_population = Some(guid);
                true
            }
            None => false,
        }
    }

    /// `REFRESHDEMAND($TYPE)` (50327–50369).
    ///
    /// Rebuilds the population rows for the current product: for each GUID in
    /// `$POPPOPULATIONGUIDS` order that has a `PopulationInputs/Item` for the
    /// product, adds `TEXTFORID(guid) | guid | SUM/MAX` with yellow (`SUM >
    /// MAX`) / red (`SUM < MAX`) row colour, selects row 0 and applies column
    /// widths 80/0/80. Also reproduces the `$PRODPOPVALUES[$POPVAL_AMOUNT]`
    /// side effect (`Round(1 / Amount)`, 50347–50349).
    pub fn refresh_demand(&mut self) -> Result<DemandRefreshReport, String> {
        if let Err(error) = self.ensure_population_copy() {
            self.rows.clear();
            self.selected_population = None;
            let message = self.fail(format!("err: refreshDemand(): {error}"));
            return Err(message);
        }
        let path = self.layout.working_demands_path();
        let db = match DemandsDatabase::load(&path) {
            Ok(db) => db,
            Err(error) => {
                self.rows.clear();
                self.selected_population = None;
                let message =
                    self.fail(format!("err: refreshDemand() {}: {error}", path.display()));
                return Err(message);
            }
        };
        let product = self.product_guid.clone();
        let mut rows = Vec::new();
        let mut warnings = Vec::new();
        let mut amount_override: Option<String> = None;
        for &population in &POPULATION_GUIDS {
            let item = db
                .inputs(population)
                .iter()
                .find(|input| input.product.trim() == product);
            let Some(item) = item else {
                continue;
            };
            let sum = db.demand_supply_sum(population);
            if let Some(building) = demand_ui::population_building_path(&self.layout, population)
                && !building.is_file()
            {
                warnings.push(format!(
                    "RESIDENTSMAX({population}): missing building file {}",
                    building.display()
                ));
            }
            let max = demand_ui::residents_max(&self.layout, population);
            let balance = balance_of(sum, max);
            rows.push(DemandRow {
                population_guid: population.to_owned(),
                name: self.texts.text_for_id(population),
                sum,
                max,
                balance,
                text: format!("{sum}/{max}"),
                colour: row_colour_for_refresh(balance),
            });
            if let Some(amount) = item.amount.as_deref() {
                // 50347–50349: Round(1 / Amount) — the source does not apply
                // the Tourists ×20 rule here (documented quirk).
                if let Some(display) = amount_display_value(amount, "") {
                    amount_override = Some(display);
                }
            }
        }
        if let Some(value) = amount_override.clone() {
            self.values.amount = value;
        }
        self.selected_population = rows.first().map(|row| row.population_guid.clone());
        self.rows = rows;
        self.last_error = None;
        Ok(DemandRefreshReport {
            rows: self.rows.clone(),
            selected_population: self.selected_population.clone(),
            amount_override,
            column_widths: RESIDENT_LIST_COLUMN_WIDTHS,
            warnings,
        })
    }

    /// `REFRESHDEMANDVALUES()` (50199–50270).
    ///
    /// * No selection: caption `Select a population`, inputs 1..9 and the
    ///   amount disabled, rate/delete images `*_d`.
    /// * Selection: caption `Basics` when `HappinessValue` is empty, else
    ///   `Luxury` (50266–50270); inputs enabled; `$CISABSTRACT` disables the
    ///   amount field and the four rate pictures; delete picture active.
    ///   Each `$POP_XMLTAGS[1..9]` value of the selected population's product
    ///   item is loaded, with `Amount` displayed as `Round(1 / Amount)` (×20
    ///   for Tourists, 50254–50259).
    pub fn refresh_demand_values(&mut self) -> Result<DemandValuesView, String> {
        let Some(population) = self.selected_population.clone() else {
            self.category = DemandCategory::SelectPopulation;
            self.last_error = None;
            return Ok(DemandValuesView {
                population_guid: None,
                category: self.category,
                values: self.values.clone(),
                controls: self.controls_state(),
                notes: Vec::new(),
            });
        };
        let path = self.layout.working_demands_path();
        let db = match DemandsDatabase::load(&path) {
            Ok(db) => db,
            Err(error) => {
                // 50229–50230: return before clearing/loading the values.
                let message = self.fail(format!(
                    "err: refreshDemandValues() {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let mut notes = Vec::new();
        self.values.clear();
        let product = self.product_guid.clone();
        if let Some(item) = db
            .inputs(&population)
            .iter()
            .find(|input| input.product.trim() == product)
        {
            for q in 1..=9usize {
                let Some(raw) = input_field(item, q) else {
                    continue;
                };
                let display = if q == POPVAL_AMOUNT {
                    match amount_display_value(raw, &population) {
                        Some(text) => text,
                        None => {
                            notes.push(format!(
                                "Amount {raw:?} of population {population} is zero/non-numeric; $PRODPOPVALUES[1] left empty"
                            ));
                            String::new()
                        }
                    }
                } else {
                    raw.to_owned()
                };
                self.values.set(q, display);
            }
        }
        self.category = if self.values.happiness_value.is_empty() {
            DemandCategory::Basics
        } else {
            DemandCategory::Luxury
        };
        self.last_error = None;
        Ok(DemandValuesView {
            population_guid: Some(population),
            category: self.category,
            values: self.values.clone(),
            controls: self.controls_state(),
            notes,
        })
    }

    /// `RESIDENTSMAX($POPGUID)` read part (50272–50297).
    pub fn residents_max(&self, population_guid: &str) -> i64 {
        demand_ui::residents_max(&self.layout, population_guid)
    }

    /// `DEMANDSUPPLYSUM($POPGUID)` (50298–50326) on the current working
    /// demands database.
    pub fn demand_supply_sum(&self, population_guid: &str) -> Result<i64, String> {
        let path = self.layout.working_demands_path();
        let db = DemandsDatabase::load(&path)?;
        Ok(db.demand_supply_sum(population_guid))
    }

    /// Apply a rate-button click (71564–71597): DOWN1 +1, DOWN2 +10, UP1 −1,
    /// UP2 −10 on the consumption-rate input, clamped at 0. Returns `None`
    /// when `var` is not a rate button, `$CISABSTRACT` is checked or no
    /// population is selected. `shift` is accepted for signature parity and
    /// ignored (the source only uses Shift for the mouse wheel, 71544–71545).
    pub fn apply_rate_button(&mut self, var: &str, shift: bool) -> Option<String> {
        let _ = shift;
        let delta = rate_button_delta(var, shift)?;
        if self.is_abstract || self.selected_population.is_none() {
            return None;
        }
        Some(self.adjust_amount(delta))
    }

    /// Apply a mouse-wheel step on `$PRODPOPVALUES[1]` (71543–71562):
    /// wheel up (`1`) subtracts `10` (`100` with Shift), wheel down (`-1`)
    /// adds it, clamped at 0. Returns `None` when not editable / not ±1.
    pub fn apply_wheel(&mut self, wheel: i32, shift: bool) -> Option<String> {
        let delta = wheel_delta(wheel, shift)?;
        if self.is_abstract || self.selected_population.is_none() {
            return None;
        }
        Some(self.adjust_amount(delta))
    }

    /// `$FLOAT = GUICtrlRead($PRODPOPVALUES[$POPVAL_AMOUNT]); $FLOAT +=/-= delta;
    /// If $FLOAT < 0 Then $FLOAT = 0; GUICtrlSetData(...)` (71549–71595).
    pub fn adjust_amount(&mut self, delta: i64) -> String {
        let current = parse_autoit_number(&self.values.amount).unwrap_or(0.0);
        let mut next = current + delta as f64;
        if next < 0.0 {
            next = 0.0;
        }
        let text = format_autoit_number(next);
        self.values.amount = text.clone();
        text
    }

    /// `$IDDBLCLK = 951` (71629–71636): background colour of
    /// `$PRODPOPVALUES[$POPVAL_AMOUNT]` after saving — `Int(amount) < 1000`
    /// red, `< 2000` yellow, `< 8000` back colour, else green.
    pub fn amount_colour(&self) -> i32 {
        amount_colour_rgb(&self.values.amount)
    }

    /// `SAVEDEMANDDATA` plan for the current product and listed rows
    /// (56238–56309).
    pub fn demand_data_plan(&self) -> Result<DemandDataPlan, String> {
        let populations: Vec<String> = self
            .rows
            .iter()
            .map(|row| row.population_guid.clone())
            .collect();
        build_demand_data_plan(&self.layout, &self.product_guid, &populations, &self.texts)
    }

    /// `$DEFPOPULATION` (71704–71709): `CREATEDEMANDPREVIEW()` → if a
    /// population is selected `UPDATEDEMANDPREVIEW($SELID)` → `@SW_SHOW`.
    /// `DemandPreviewPanel::open` already performs CREATE + conditional
    /// UPDATE + SHOW.
    pub fn open_preview(
        &self,
        parent: HWND,
        lang: Lang,
        resources: &Resources,
    ) -> Result<DemandPreviewPanel, String> {
        DemandPreviewPanel::open(
            parent,
            lang,
            resources,
            &self.layout,
            &self.product_guid,
            self.selected_population.as_deref(),
        )
    }

    /// `UPDATEDEMANDPREVIEW($POPGUID)` (74938–74998): re-target the panel at
    /// the current `$IGUID` and, when a population is selected, refresh its
    /// Basics/Luxury grid (`None` when no population is selected — the
    /// original only calls `UPDATEDEMANDPREVIEW` for a non-empty selection,
    /// 71707).
    pub fn update_preview(
        &self,
        panel: &mut DemandPreviewPanel,
    ) -> Result<Option<DemandPreviewUpdate>, String> {
        panel.set_product_guid(&self.product_guid);
        match self.selected_population.as_deref() {
            Some(population) if !population.is_empty() => {
                panel.update_population(population).map(Some)
            }
            _ => Ok(None),
        }
    }
}
