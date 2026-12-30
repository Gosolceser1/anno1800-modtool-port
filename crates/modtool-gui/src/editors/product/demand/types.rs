//! What the demand part of the Product editor shows and reports.

use std::path::PathBuf;

use crate::ui::form::{Lang, translate};
use crate::windows::demand_ui::{
    POPVAL_AMOUNT, POPVAL_FULLWEIGHTPOPULATIONCOUNT, POPVAL_HAPPINESSVALUE, POPVAL_HEATVALUE,
    POPVAL_MONEYVALUE, POPVAL_NOWEIGHTPOPULATIONCOUNT, POPVAL_REQUIREDFLOORLEVEL,
    POPVAL_SUPPLYWEIGHT, SupplyBalance,
};

pub const RESIDENT_LIST_COLUMN_WIDTHS: [i32; 3] = [80, 0, 80];

/// Active rate-button images (63005–63016).
pub const RATE_IMAGE_DOWN1: &str = "bt_down1.bmp";

pub const RATE_IMAGE_DOWN2: &str = "bt_down2.bmp";

pub const RATE_IMAGE_UP1: &str = "bt_up1.bmp";

pub const RATE_IMAGE_UP2: &str = "bt_up2.bmp";

/// Disabled rate-button images (63099–63102, 50213–50216).
pub const RATE_IMAGE_DOWN1_DISABLED: &str = "bt_down1_d.bmp";

pub const RATE_IMAGE_DOWN2_DISABLED: &str = "bt_down2_d.bmp";

pub const RATE_IMAGE_UP1_DISABLED: &str = "bt_up1_d.bmp";

pub const RATE_IMAGE_UP2_DISABLED: &str = "bt_up2_d.bmp";

/// Delete-consumer images (63083, 63104, 50218, 50227).
pub const IMAGE_DELETE: &str = "bt_delete.bmp";

pub const IMAGE_DELETE_DISABLED: &str = "bt_delete_d.bmp";

/// `$PRODPOPLABELS[0]` caption (`Select a population`, `Basics`, `Luxury`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DemandCategory {
    /// No population row selected (50206, `PRODPOPCREATE` 63092).
    SelectPopulation,
    /// `HappinessValue` empty (50268–50269) / `HappinessValue = "" And
    /// SupplyWeight <> ""` after save (50150–50151).
    Basics,
    /// Otherwise (50152–50153, 50266–50267).
    Luxury,
}

impl DemandCategory {
    /// `GUI_TRANSLATE` key of the caption.
    pub const fn label_key(self) -> &'static str {
        match self {
            DemandCategory::SelectPopulation => "Select a population",
            DemandCategory::Basics => "Basics",
            DemandCategory::Luxury => "Luxury",
        }
    }

    /// Localized caption (`GUI_TRANSLATE`).
    pub fn label(self, lang: Lang) -> String {
        translate(lang, self.label_key())
    }
}

/// The nine editable `$PRODPOPVALUES[1..9]` inputs, in `$POP_XMLTAGS` order
/// (index 0 / `$PRODPOPVALUES[0]` is the hidden input at −500,414; the source
/// only loads the product GUID into it in `REFRESHDEMANDVALUES` and never
/// reads it in `SAVEDEMANDVALUES`, so it is not tracked).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemandInputValues {
    /// Index 1 — `Amount` (the GUI shows the consumption rate `1 / Amount`,
    /// 50111–50116 / 50254–50259).
    pub amount: String,
    /// Index 2 — `SupplyWeight`.
    pub supply_weight: String,
    /// Index 3 — `MoneyValue`.
    pub money_value: String,
    /// Index 4 — `HappinessValue`.
    pub happiness_value: String,
    /// Index 5 — `FullWeightPopulationCount`.
    pub full_weight_population_count: String,
    /// Index 6 — `NoWeightPopulationCount`.
    pub no_weight_population_count: String,
    /// Index 7 — `HeatValue`.
    pub heat_value: String,
    /// Index 8 — `RequiredFloorLevel`.
    pub required_floor_level: String,
    /// Index 9 — `RequiredToBeBuilding` (hidden input at −300,−300).
    pub required_to_be_building: String,
}

impl DemandInputValues {
    /// Value by `$POPVAL_*` index (`0` / out of range → `""`).
    pub fn get(&self, index: usize) -> &str {
        match index {
            POPVAL_AMOUNT => &self.amount,
            POPVAL_SUPPLYWEIGHT => &self.supply_weight,
            POPVAL_MONEYVALUE => &self.money_value,
            POPVAL_HAPPINESSVALUE => &self.happiness_value,
            POPVAL_FULLWEIGHTPOPULATIONCOUNT => &self.full_weight_population_count,
            POPVAL_NOWEIGHTPOPULATIONCOUNT => &self.no_weight_population_count,
            POPVAL_HEATVALUE => &self.heat_value,
            POPVAL_REQUIREDFLOORLEVEL => &self.required_floor_level,
            9 => &self.required_to_be_building,
            _ => "",
        }
    }

    /// Set the value at `$POPVAL_*` index 1..=9 (`false` for index 0 /
    /// out-of-range).
    pub fn set(&mut self, index: usize, value: impl Into<String>) -> bool {
        let value = value.into();
        match index {
            POPVAL_AMOUNT => self.amount = value,
            POPVAL_SUPPLYWEIGHT => self.supply_weight = value,
            POPVAL_MONEYVALUE => self.money_value = value,
            POPVAL_HAPPINESSVALUE => self.happiness_value = value,
            POPVAL_FULLWEIGHTPOPULATIONCOUNT => self.full_weight_population_count = value,
            POPVAL_NOWEIGHTPOPULATIONCOUNT => self.no_weight_population_count = value,
            POPVAL_HEATVALUE => self.heat_value = value,
            POPVAL_REQUIREDFLOORLEVEL => self.required_floor_level = value,
            9 => self.required_to_be_building = value,
            _ => return false,
        }
        true
    }

    /// Clear `$PRODPOPVALUES[0..8]` plus the hidden `[9]`
    /// (`RequiredToBeBuilding`; fixed defect, see module header).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// All values are empty.
    pub fn is_empty(&self) -> bool {
        self.amount.is_empty()
            && self.supply_weight.is_empty()
            && self.money_value.is_empty()
            && self.happiness_value.is_empty()
            && self.full_weight_population_count.is_empty()
            && self.no_weight_population_count.is_empty()
            && self.heat_value.is_empty()
            && self.required_floor_level.is_empty()
            && self.required_to_be_building.is_empty()
    }
}

/// Enable/disable state and images of the `$PRODPOP_*` controls as computed
/// by `REFRESHDEMANDVALUES` (50199–50270) / `PRODPOPCREATE` (63099–63104).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandControlsState {
    /// `$PRODPOPLABELS[1..9]` and `$PRODPOPVALUES[1..9]` enabled.
    pub inputs_enabled: bool,
    /// `$PRODPOPVALUES[$POPVAL_AMOUNT]` enabled (i.e. `$CISABSTRACT` is not
    /// checked and a population is selected).
    pub amount_enabled: bool,
    /// Rate pictures active (`bt_*` instead of `bt_*_d`).
    pub rate_buttons_enabled: bool,
    /// `$PRODPOP_BTDELCONSUMER` active (`bt_delete.bmp` vs
    /// `bt_delete_d.bmp`).
    pub delete_enabled: bool,
    pub rate_down1_image: &'static str,
    pub rate_down2_image: &'static str,
    pub rate_up1_image: &'static str,
    pub rate_up2_image: &'static str,
    pub delete_image: &'static str,
}

impl Default for DemandControlsState {
    fn default() -> Self {
        Self {
            inputs_enabled: false,
            amount_enabled: false,
            rate_buttons_enabled: false,
            delete_enabled: false,
            rate_down1_image: RATE_IMAGE_DOWN1_DISABLED,
            rate_down2_image: RATE_IMAGE_DOWN2_DISABLED,
            rate_up1_image: RATE_IMAGE_UP1_DISABLED,
            rate_up2_image: RATE_IMAGE_UP2_DISABLED,
            delete_image: IMAGE_DELETE_DISABLED,
        }
    }
}

/// One row of `$PRODPOP_LRESIDENTSLIST` (`Name | GUID | Curr./Max.`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandRow {
    /// Population GUID (column 1, written with column width 0 — hidden but
    /// readable through `_LVGETSELTEXT(..., 1)`).
    pub population_guid: String,
    /// `TEXTFORID(population_guid)` (column 0).
    pub name: String,
    /// `DEMANDSUPPLYSUM(population_guid)`.
    pub sum: i64,
    /// `RESIDENTSMAX(population_guid)`.
    pub max: i64,
    /// `sum` vs `max`.
    pub balance: SupplyBalance,
    /// Column 2 text: `"sum/max"` after `REFRESHDEMAND`, `"sum/max(!)"` when
    /// unbalanced after `SAVEDEMANDVALUES`.
    pub text: String,
    /// `GUICtrlSetBkColor($NEWITEM, …)` as data: `Some(COL_YELLOW)` /
    /// `Some(COL_RED)` after `REFRESHDEMAND`; `Some(COL_BACKCOLOR)` for equal
    /// rows and the row colours above after `SAVEDEMANDVALUES`; `None` =
    /// leave the list background (`$COL_SHADE`).
    pub colour: Option<i32>,
}

impl DemandRow {
    /// Three column cells for a ListView row.
    pub fn cells(&self) -> [&str; 3] {
        [&self.name, &self.population_guid, &self.text]
    }
}

/// Report of [`PopulationDemandEditor::refresh_demand`] (`REFRESHDEMAND`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandRefreshReport {
    /// Rows in `$POPPOPULATIONGUIDS` order (only populations whose
    /// `PopulationInputs` contain an item for the current product).
    pub rows: Vec<DemandRow>,
    /// Row selected after the refresh (`_GUICtrlListView_SetItemSelected(0)`,
    /// 50367); `None` when the list is empty.
    pub selected_population: Option<String>,
    /// Last `Round(1 / Amount)` written into `$PRODPOPVALUES[$POPVAL_AMOUNT]`
    /// while scanning (50347–50349, without the Tourists ×20 rule).
    pub amount_override: Option<String>,
    /// Column widths applied after the refresh (50364–50366): `[80, 0, 80]`.
    pub column_widths: [i32; 3],
    /// Non-fatal notes (e.g. missing building file for `RESIDENTSMAX`).
    pub warnings: Vec<String>,
}

/// Result of [`PopulationDemandEditor::refresh_demand_values`]
/// (`REFRESHDEMANDVALUES`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandValuesView {
    /// Selected population (`None` → `Select a population` state).
    pub population_guid: Option<String>,
    /// `$PRODPOPLABELS[0]` caption.
    pub category: DemandCategory,
    /// `$PRODPOPVALUES[1..9]` values.
    pub values: DemandInputValues,
    /// Enable/disable flags and button images.
    pub controls: DemandControlsState,
    /// Non-fatal notes (e.g. unconvertible `Amount`).
    pub notes: Vec<String>,
}

/// Report of [`PopulationDemandEditor::save_demand_values`]
/// (`SAVEDEMANDVALUES`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandSaveReport {
    /// Selected population GUID.
    pub population_guid: String,
    /// Product GUID (`$IGUID`).
    pub product_guid: String,
    /// A new `<Item>` was appended because no item for the product existed.
    pub item_created: bool,
    /// `$POP_XMLTAGS[1..9]` fields written (in tag order).
    pub fields_written: Vec<&'static str>,
    /// Fields removed because their input was empty (only tags that existed).
    pub fields_removed: Vec<&'static str>,
    /// Formatted `<Amount>` text written (`None` when abstract / cleared).
    pub amount_written: Option<String>,
    /// Rows after the `SUM/MAX(!)` recomputation (50130–50146).
    pub rows: Vec<DemandRow>,
    /// `$PRODPOPLABELS[0]` after the save (50147–50154).
    pub category: DemandCategory,
    /// Population passed to `UPDATEDEMANDPREVIEW($ID)` (50149).
    pub preview_population: Option<String>,
    /// The working demands file changed (bytes before != after).
    pub modified: bool,
    /// Size of the written working demands file.
    pub bytes_written: usize,
    /// Working demands file path.
    pub path: PathBuf,
    /// Non-fatal notes (e.g. Amount removed instead of dividing by zero).
    pub notes: Vec<String>,
}

/// Report of [`PopulationDemandEditor::add_consumer`] (`ADDCONSUMER`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandAddReport {
    /// GUIDs appended to the list (empty when aborted by a duplicate).
    pub added: Vec<String>,
    /// GUIDs already present in the list (non-empty → nothing added).
    pub duplicates: Vec<String>,
    /// Selected row after the add (last added GUID).
    pub selected_population: Option<String>,
    /// Result of the embedded `SAVEDEMANDVALUES(0)` (50173).
    pub save: Option<DemandSaveReport>,
    /// List rows.
    pub rows: Vec<DemandRow>,
    /// `$PRODPOPVALUES[1..9]` after the defaults (`HappinessValue = "5"`,
    /// non-abstract `Amount = "3600"`).
    pub values: DemandInputValues,
    /// `$PRODPOPLABELS[0]` after the save.
    pub category: DemandCategory,
    pub notes: Vec<String>,
}

/// Report of [`PopulationDemandEditor::delete_consumer`] (`DELCONSUMER`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandDeleteReport {
    /// Population removed from the list.
    pub population_guid: String,
    /// The `<Item>` was found and removed from the working demands XML.
    pub removed_from_xml: bool,
    /// New selected row index (`None` when the list became empty).
    pub selected_index: Option<usize>,
    /// New selected population GUID.
    pub selected_population: Option<String>,
    /// List rows after the removal.
    pub rows: Vec<DemandRow>,
    /// Control state for the new selection (apply after
    /// `refresh_demand_values` like 71678).
    pub controls: DemandControlsState,
    pub notes: Vec<String>,
}

/// Report of [`PopulationDemandEditor::reset_population`]
/// (`RESETPOPULATION` + `XMLPATCH`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandResetReport {
    pub population_guid: String,
    /// `EditorFiles/PopulationLevel7/org/<GUID> *.xml` used as patch.
    pub source_file: Option<PathBuf>,
    pub ops_seen: usize,
    pub ops_applied: usize,
    pub ops_skipped_no_match: usize,
    pub ops_skipped_unsupported: usize,
    /// Working demands file changed.
    pub changed: bool,
    pub warnings: Vec<String>,
}
