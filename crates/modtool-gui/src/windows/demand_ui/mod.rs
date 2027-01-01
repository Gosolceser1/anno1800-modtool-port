//! Native demand preview panel (`CREATEDEMANDPREVIEW`, F57) + population
//! demand helpers (wave 5B).
//!
//! AutoIt: `CREATEDEMANDPREVIEW` 74999, `UPDATEDEMANDPREVIEW` 74938,
//! `CHECKDEMANDPREVIEW` 74926, `_GDIBLENDIMAGES` 43695,
//! `_GDIBLENDIMAGESGETBITMAP` 43666, `GUICTRLPUREPNG` 49256,
//! `_GUICTRLCREATEBUTTONTIP` 65910, `RESIDENTSMAX` 50272

use modtool_core::autoit::autoit_int;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::editors::{
    ARTISTA_HOUSE, ARTISTA_HOUSE_FILE, HACIENDA_ARTISTA_HOUSE, HACIENDA_ARTISTA_HOUSE_FILE,
};
use modtool_features::icons::IconLibrary;

use crate::data::texts::GameTexts;
use crate::editors::object_icon::{alpha_blend_over, premultiplied, resize_bicubic};
use crate::program::resources::Resources;
use crate::tables;
use crate::ui::form::{ControlSpec, Lang, translate};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent};
use crate::windows::icon_ui::decode_image;

mod database;
mod files;
mod panel;
mod residents;

pub use database::*;
pub use files::*;
pub use panel::*;
pub use residents::*;

/// `$GUIW = 480` (75016).
pub const PREVIEW_WIDTH: i32 = 480;
/// `$GUIH = 428` (75017).
pub const PREVIEW_HEIGHT: i32 = 428;
/// `$G_GUI_W` / `$G_GUI_H` of the 1600×692 main shell used by the source
/// position formula `$G_GUI_X + $G_GUI_W - $GUIW - 160`,
/// `$G_GUI_Y + $G_GUI_H - $GUIH - 10` (75019).
pub const MAIN_WIDTH: i32 = 1600;
pub const MAIN_HEIGHT: i32 = 692;
/// Horizontal offset from the Product window origin (`1600 - 480 - 160`).
pub const PREVIEW_OFFSET_X: i32 = MAIN_WIDTH - PREVIEW_WIDTH - 160;
/// Vertical offset from the Product window origin (`692 - 428 - 10`).
pub const PREVIEW_OFFSET_Y: i32 = MAIN_HEIGHT - PREVIEW_HEIGHT - 10;
/// 6 rows × 4 columns of 40×40 buttons per side (75040–75046).
pub const PREVIEW_GRID_SLOTS: usize = 24;
/// Button edge in pixels (`GUICtrlCreateButton(..., 40, 40)`).
pub const PREVIEW_BUTTON_SIZE: i32 = 40;
/// `$DEMANDSBASICS[0..23]` control variables (Basics grid, 4 columns × 6
/// rows).
pub const ICON_BUTTON_VARS_BASIC: [&str; PREVIEW_GRID_SLOTS] = [
    "$DEMANDSBASICS[0]",
    "$DEMANDSBASICS[1]",
    "$DEMANDSBASICS[2]",
    "$DEMANDSBASICS[3]",
    "$DEMANDSBASICS[4]",
    "$DEMANDSBASICS[5]",
    "$DEMANDSBASICS[6]",
    "$DEMANDSBASICS[7]",
    "$DEMANDSBASICS[8]",
    "$DEMANDSBASICS[9]",
    "$DEMANDSBASICS[10]",
    "$DEMANDSBASICS[11]",
    "$DEMANDSBASICS[12]",
    "$DEMANDSBASICS[13]",
    "$DEMANDSBASICS[14]",
    "$DEMANDSBASICS[15]",
    "$DEMANDSBASICS[16]",
    "$DEMANDSBASICS[17]",
    "$DEMANDSBASICS[18]",
    "$DEMANDSBASICS[19]",
    "$DEMANDSBASICS[20]",
    "$DEMANDSBASICS[21]",
    "$DEMANDSBASICS[22]",
    "$DEMANDSBASICS[23]",
];
/// `$DEMANDSLUXURY[0..23]` control variables (Luxury grid, 4 columns × 6
/// rows).
pub const ICON_BUTTON_VARS_LUXURY: [&str; PREVIEW_GRID_SLOTS] = [
    "$DEMANDSLUXURY[0]",
    "$DEMANDSLUXURY[1]",
    "$DEMANDSLUXURY[2]",
    "$DEMANDSLUXURY[3]",
    "$DEMANDSLUXURY[4]",
    "$DEMANDSLUXURY[5]",
    "$DEMANDSLUXURY[6]",
    "$DEMANDSLUXURY[7]",
    "$DEMANDSLUXURY[8]",
    "$DEMANDSLUXURY[9]",
    "$DEMANDSLUXURY[10]",
    "$DEMANDSLUXURY[11]",
    "$DEMANDSLUXURY[12]",
    "$DEMANDSLUXURY[13]",
    "$DEMANDSLUXURY[14]",
    "$DEMANDSLUXURY[15]",
    "$DEMANDSLUXURY[16]",
    "$DEMANDSLUXURY[17]",
    "$DEMANDSLUXURY[18]",
    "$DEMANDSLUXURY[19]",
    "$DEMANDSLUXURY[20]",
    "$DEMANDSLUXURY[21]",
    "$DEMANDSLUXURY[22]",
    "$DEMANDSLUXURY[23]",
];

/// `$POPPOPULATIONGUIDS[32]` (38144): the 13 population asset GUIDs in index
/// order.
pub const POPULATION_GUIDS: [&str; 14] = [
    "15000000", "15000001", "15000002", "15000003", "15000004", "118745", "601379", "15000005",
    "15000006", "112642", "112643", "114329", "114330", "5403",
];
/// `$POPBUILDINGSFILENAME[32]` (38143), and the house of the artistas.
pub const POPULATION_BUILDING_FILENAMES: [&str; 14] = [
    "1010343 [Bauernhaus].xml",
    "1010344 [Arbeiterhaus].xml",
    "1010345 [Handwerkerhaus].xml",
    "1010346 [Ingenieurshaus].xml",
    "1010347 [Investorenhaus].xml",
    "114445 [Gelehrtenhaus].xml",
    "601445 [Grand Hotel].xml",
    "101254 [Jornalero-Haus].xml",
    "101255 [Obrero-Haus].xml",
    "112091 [Entdecker-Behausung].xml",
    "112652 [Techniker-Behausung].xml",
    "114436 [Hirtenhaus].xml",
    "114437 [Aeltestenhaus].xml",
    ARTISTA_HOUSE_FILE,
];
/// `$POP_XMLTAGS[32]` (38160): tag order of the `PopulationInputs/Item`
/// fields.
pub const POP_XML_TAGS: [&str; 10] = [
    "Product",
    "Amount",
    "SupplyWeight",
    "MoneyValue",
    "HappinessValue",
    "FullWeightPopulationCount",
    "NoWeightPopulationCount",
    "HeatValue",
    "RequiredFloorLevel",
    "RequiredToBeBuilding",
];
/// `$POPVAL_AMOUNT`.
pub const POPVAL_AMOUNT: usize = 1;
/// `$POPVAL_SUPPLYWEIGHT`.
pub const POPVAL_SUPPLYWEIGHT: usize = 2;
/// `$POPVAL_MONEYVALUE`.
pub const POPVAL_MONEYVALUE: usize = 3;
/// `$POPVAL_HAPPINESSVALUE`.
pub const POPVAL_HAPPINESSVALUE: usize = 4;
/// `$POPVAL_FULLWEIGHTPOPULATIONCOUNT`.
pub const POPVAL_FULLWEIGHTPOPULATIONCOUNT: usize = 5;
/// `$POPVAL_NOWEIGHTPOPULATIONCOUNT`.
pub const POPVAL_NOWEIGHTPOPULATIONCOUNT: usize = 6;
/// `$POPVAL_HEATVALUE`.
pub const POPVAL_HEATVALUE: usize = 7;
/// `$POPVAL_REQUIREDFLOORLEVEL`.
pub const POPVAL_REQUIREDFLOORLEVEL: usize = 8;

const BN_CLICKED: u16 = 0;
const RES_FILE_EMPTY_BUTTON: &str = "pop_empty_btn.bmp";
const RES_FILE_BACK_DEFAULT: &str = "back_factory.bmp";
const RES_FILE_BACK_LEGENDARY: &str = "back_legendary.bmp";
const RES_FILE_BACK_UNCOMMON: &str = "back_uncommon.bmp";
