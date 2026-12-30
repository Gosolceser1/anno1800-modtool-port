//! The preview of an item with its properties (`ITEMPREVIEW_INTERNAL` 45853,
//! form F10). The rows come from `res\item_dict.txt`; the preview beside the
//! picker is in `quickpreview_ui.rs`.
//!
//! Unlike the original the height is known before the window opens, and words
//! that are too long are broken instead of losing the whole text.

use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, IsWindow, SetForegroundWindow};

use modtool_core::asset_xml::Document;
use modtool_features::editors::autoit_int;
use modtool_features::icons::IconLibrary;
use modtool_features::modmanager::CompatibilityList;
use modtool_features::research::xml_select_values;

use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate};
use crate::form_data_extra::form as extra_form;
use crate::native::{CreateOptions, NativeForm, UiEvent};
use crate::object_icon::{alpha_blend_over, resize_bicubic};
use crate::resources::Resources;
use crate::text_size::string_size;
use crate::texts::GameTexts;

/// Form id in `form_data_extra`.
pub const FORM_ID: &str = "F10";
/// AutoIt entry point.
pub const FORM_FUNCTION: &str = "ITEMPREVIEW_INTERNAL";
/// Window width (`$GUIW = 360`, 45860).
pub const WINDOW_WIDTH: i32 = 360;
/// Initial / minimum window height (`$GUIH = 100`, 45861).
pub const MIN_WINDOW_HEIGHT: i32 = 100;
/// `$COL_BACKCOLOR` (38611).
pub const COL_BACK: u32 = 14_340_007;
/// `$COL_YELLOW` (38609).
pub const COL_YELLOW: u32 = 15_843_084;
/// `$COL_COMMON` (38612).
pub const COL_COMMON: u32 = 10_855_845;
/// `$COL_UNCOMMON` (38613).
pub const COL_UNCOMMON: u32 = 4_548_155;
/// `$COL_RARE` (38614).
pub const COL_RARE: u32 = 7_637_429;
/// `$COL_EPIC` (38615).
pub const COL_EPIC: u32 = 6_765_434;
/// `$COL_LEGENDARY` (38616).
pub const COL_LEGENDARY: u32 = 11_574_828;
/// `$COL_SHADE01` (38383), missing-rarity background index 5.
pub const COL_SHADE01: u32 = 13_484_957;
/// `$ARRRARITIES` (39319): `$COLORS[0..5]`.
pub const RARITIES: [&str; 5] = ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
/// Rarity background colours `$COLORS[0..5]` (45859).
pub const RARITY_COLORS: [u32; 5] = [COL_COMMON, COL_UNCOMMON, COL_RARE, COL_EPIC, COL_LEGENDARY];
/// `$SS_RIGHT` style used by quick-preview value labels (46291 etc.).
pub(crate) const SS_RIGHT: i32 = 0x0000_0002;
/// `$ODICTEXPREVERSE` (44397–44421): expedition attribute → text GUID.
pub const EXPEDITION_REVERSE: [(&str, &str); 24] = [
    ("PerkJackOfAllTraits", "12260"),
    ("PerkAirship", "12263"),
    ("PerkEntertainer", "12261"),
    ("PerkArcheologist", "12262"),
    ("PerkPolyglot", "12266"),
    ("Diplomacy", "3920"),
    ("Melee", "3921"),
    ("Might", "3922"),
    ("Navigation", "3923"),
    ("Medicine", "3924"),
    ("Faith", "3925"),
    ("Crafting", "3926"),
    ("Hunting", "3927"),
    ("PerkAnthropologist", "3928"),
    ("PerkHypnotist", "3929"),
    ("PerkFormerPirate", "3930"),
    ("PerkDiver", "3931"),
    ("PerkMilitaryShip", "3932"),
    ("PerkTradeShip", "3933"),
    ("PerkZoologist", "9998"),
    ("PerkFemale", "15798"),
    ("PerkMale", "15797"),
    ("PerkSailingShip", "15796"),
    ("PerkSteamShip", "15795"),
];

pub(crate) const ARIAL: &str = "Arial";
pub(crate) const COLOR_KEY: u32 = 0x00FF_00FF;
pub(crate) const DIALOG_BG: u32 = 0x00DA_CF_A7;
pub(crate) const VK_ESCAPE: u32 = 0x1B;

pub(crate) fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

pub(crate) fn spec_by_instance(instance: &str) -> ControlSpec {
    extra_form(FORM_ID)
        .and_then(|table| {
            table
                .controls
                .iter()
                .find(|spec| spec.instance == instance)
                .copied()
        })
        .unwrap_or_else(|| panic!("F10 spec {instance} missing"))
}

// ---------------------------------------------------------------------------
// Item dictionary (`ITEMFILLDICT`, 72669–72689)
// ---------------------------------------------------------------------------

/// One `res/item_dict.txt` entry (`type->xpath#description`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDictionaryEntry {
    /// Render kind (`header`, `text`, `txt`, `bool`, `percent`, `int`,
    /// `simple_list`, `expedition`, `addgoods`, `replace`, `end`, ...).
    pub kind: String,
    /// XPath relative to the asset document (`_XMLGETVALUE`).
    pub xpath: String,
    /// Description/label (key itself when no `#`).
    pub description: String,
}

/// Parse `res/item_dict.txt` (72669–72689): lines containing `->`, split at
/// the first `#` into `type->xpath` and description; without `#` the
/// description is the whole key (legacy `$ITEM = $ARR[1]`).
pub fn parse_item_dictionary(text: &str) -> Vec<ItemDictionaryEntry> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if !line.contains("->") {
            continue;
        }
        let (key, description) = match line.split_once('#') {
            Some((key, description)) => (key, description.to_owned()),
            None => (line, line.to_owned()),
        };
        let Some((kind, xpath)) = key.split_once("->") else {
            continue;
        };
        entries.push(ItemDictionaryEntry {
            kind: kind.to_owned(),
            xpath: xpath.to_owned(),
            description,
        });
    }
    entries
}

/// Load and parse `<res>/item_dict.txt`; missing file yields an empty list
/// (like `ITEMFILLDICT` returning early).
pub fn load_item_dictionary(resources: &Resources) -> Vec<ItemDictionaryEntry> {
    let Some(path) = resources.res_file("item_dict.txt") else {
        return Vec::new();
    };
    let bytes = fs::read(&path).unwrap_or_default();
    parse_item_dictionary(&String::from_utf8_lossy(&bytes))
}

// ---------------------------------------------------------------------------
// Layout model
// ---------------------------------------------------------------------------

/// One dynamic label of the F10 panel (in AutoIt creation order).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemPreviewLabel {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub text: String,
    pub font_pt: f32,
    pub weight: u16,
    pub face: &'static str,
    /// Text colour; `None` = default black.
    pub fg: Option<u32>,
    /// Background: `-3` default, `-2` transparent or a colour value.
    pub bg: i32,
    pub style: i32,
    /// AutoIt creation line.
    pub line: u32,
    /// `true` for the trailing spacer label (" ", 12 pt bold, 46117).
    pub spacer: bool,
    /// `true` for section headers (11 pt bold, 46121/46021).
    pub header: bool,
}

/// Pure geometry/text model of the F10 item preview panel.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemPreviewLayout {
    /// `$PID` (`//Standard/GUID`).
    pub guid: String,
    /// `TEXTFORID($PID)`.
    pub name: String,
    /// Raw `//Values/Item/Rarity` value, when present.
    pub rarity: Option<String>,
    /// Displayed rarity (`GUI_TRANSLATE($VAL[1])`, or `"Common"` when absent).
    pub rarity_label: String,
    /// Rarity colour index (`0..4`; `5` = missing-rarity `$COL_SHADE01`).
    pub rarity_index: usize,
    /// Background colour of the name/rarity block (`$COLORS[$PSELRARITY]`).
    pub rarity_color: u32,
    /// `//Asset/Template` value.
    pub template: Option<String>,
    /// Resolved allocation (`//Item/Allocation` or template mapping /
    /// `CultureItem` → `Zoo`).
    pub allocation: Option<String>,
    /// `$PREVICON` rectangle (8, 44, 64, 64).
    pub icon_rect: Rect,
    /// `$BKLABEL` rectangle (72, 44, 280, 64).
    pub background_rect: Rect,
    /// Name label rectangle (76, 48, 276, name height).
    pub name_rect: Rect,
    /// Rarity label rectangle (76, 48 + name height, 276, 24).
    pub rarity_rect: Rect,
    /// Title label rectangle (16, 4, 252, 36).
    pub title_rect: Rect,
    /// Window size (`width = 360`, `height = max(100, DY)`).
    pub width: i32,
    pub height: i32,
    /// Dynamic labels from "Equipped in" to the spacer (creation order).
    pub labels: Vec<ItemPreviewLabel>,
}

impl ItemPreviewLayout {
    /// Dynamic label texts in order.
    pub fn label_texts(&self) -> Vec<&str> {
        self.labels
            .iter()
            .map(|label| label.text.as_str())
            .collect()
    }

    /// Find a dynamic label by exact text.
    pub fn label(&self, text: &str) -> Option<&ItemPreviewLabel> {
        self.labels.iter().find(|label| label.text == text)
    }
}

pub(crate) fn xml_values(document: &Document, xpath: &str) -> Option<Vec<String>> {
    xml_select_values(document, xpath).ok().flatten()
}

pub(crate) fn first_value(document: &Document, xpath: &str) -> Option<String> {
    xml_values(document, xpath).and_then(|values| values.into_iter().next())
}

pub(crate) fn expedition_display(attribute: &str, texts: &GameTexts) -> String {
    match EXPEDITION_REVERSE.iter().find(|(key, _)| *key == attribute) {
        Some((_, guid)) => texts.text_for_id(guid),
        None => format!("<<{attribute}>>"),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_label(
    labels: &mut Vec<ItemPreviewLabel>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    text: String,
    font_pt: f32,
    weight: u16,
    line: u32,
    header: bool,
) {
    labels.push(ItemPreviewLabel {
        x,
        y,
        w,
        h,
        text,
        font_pt,
        weight,
        face: ARIAL,
        fg: Some(0),
        bg: -3,
        style: -1,
        line,
        spacer: false,
        header,
    });
}

/// Where the item is used (45895-45916, 45934-45942): its own value or the
/// usual one of its template.
pub(crate) fn allocation_of(document: &Document) -> Option<String> {
    let template = first_value(document, "//Asset/Template");
    let mut allocation = match template.as_deref() {
        Some("ItemSpecialAction" | "ShipSpecialist" | "VehicleItem") => "Ship".to_owned(),
        Some("GuildhouseItem") => "Guildhouse".to_owned(),
        Some("HarborOfficeItem") => "HarborOffice".to_owned(),
        Some("TownhallItem") => "Townhall".to_owned(),
        _ => String::new(),
    };
    if let Some(value) = first_value(document, "//Item/Allocation") {
        allocation = value;
    }
    if allocation.is_empty() && template.as_deref() == Some("CultureItem") {
        allocation = "Zoo".to_owned();
    }
    (!allocation.is_empty()).then_some(allocation)
}

/// Build the F10 preview layout from an asset document
/// (`ITEMPREVIEW_INTERNAL`, 45853–46134). Returns `Ok(None)` when the
/// document has no `//Standard/GUID` (legacy silent return, 45884).
pub fn build_item_preview_layout(
    document: &Document,
    texts: &GameTexts,
    dictionary: &[ItemDictionaryEntry],
    lang: Lang,
) -> Result<Option<ItemPreviewLayout>, String> {
    let Some(guid) = first_value(document, "//Standard/GUID") else {
        return Ok(None);
    };
    if guid.is_empty() {
        return Ok(None);
    }
    let name = texts.text_for_id(&guid);
    // Rarity (45886–45894): missing node → index 5, label "Common".
    let rarity = first_value(document, "//Values/Item/Rarity");
    let (rarity_index, rarity_label, rarity_color) = match &rarity {
        Some(raw) => {
            let index = RARITIES
                .iter()
                .position(|candidate| candidate == raw)
                .unwrap_or(0);
            (index, translate(lang, raw), RARITY_COLORS[index])
        }
        None => (5, translate(lang, "Common"), COL_SHADE01),
    };
    let allocation = allocation_of(document);

    let mut labels: Vec<ItemPreviewLabel> = Vec::new();
    let mut dy = 80 + 24 + 24; // 128
    let width = WINDOW_WIDTH;
    let mut last_header: Option<usize> = None;
    let mut last_header_pos = dy;

    if let Some(allocation) = &allocation {
        let text = format!(
            "{} {}",
            translate(lang, "Equipped in"),
            translate(lang, allocation)
        );
        push_label(&mut labels, 8, dy, 290, 24, text, 11.0, 800, 45939, false);
        dy += 24;
    }
    if let Some(targets) = xml_values(document, "//ItemEffect/EffectTargets/Item/GUID") {
        let mut text = format!("{} ", translate(lang, "Affects"));
        let names: Vec<String> = targets
            .iter()
            .map(|target| texts.text_for_id(target))
            .collect();
        text.push_str(&names.join(", "));
        let (_, box_h) = string_size(&text, 11.0, 200, ARIAL, 344);
        push_label(
            &mut labels,
            8,
            dy,
            344,
            box_h,
            text,
            11.0,
            200,
            45951,
            false,
        );
        dy += box_h;
    }

    let mut index = 0usize;
    while index < dictionary.len() {
        let entry = &dictionary[index];
        let val = xml_values(document, &entry.xpath);
        let process = val.is_some() || entry.kind == "header";
        if !process {
            index += 1;
            continue;
        }
        let first = val
            .as_ref()
            .and_then(|values| values.first())
            .cloned()
            .unwrap_or_default();
        match entry.kind.as_str() {
            "simple_list" => {
                let text = val
                    .as_ref()
                    .map(|values| {
                        values
                            .iter()
                            .map(|value| texts.text_for_id(value))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                let (box_w, box_h) = string_size(&text, 11.0, 200, ARIAL, 344);
                push_label(
                    &mut labels,
                    8,
                    dy,
                    box_w,
                    box_h,
                    text,
                    11.0,
                    200,
                    45982,
                    false,
                );
                dy += box_h;
            }
            "text" => {
                let description = translate(lang, &entry.description);
                push_label(
                    &mut labels,
                    8,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    45985,
                    false,
                );
                let value = translate(lang, &first);
                let (box_w, _) = string_size(&value, 11.0, 200, ARIAL, 160);
                push_label(
                    &mut labels,
                    360 - box_w - 20,
                    dy,
                    box_w,
                    18,
                    value,
                    11.0,
                    200,
                    45987,
                    false,
                );
                dy += 18;
            }
            "txt" => {
                let value = texts.text_for_id(&first);
                if value != "0" && !value.is_empty() {
                    let description = translate(lang, &entry.description);
                    push_label(
                        &mut labels,
                        8,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        45992,
                        false,
                    );
                    let (box_w, _) = string_size(&value, 11.0, 200, ARIAL, 160);
                    push_label(
                        &mut labels,
                        360 - box_w - 20,
                        dy,
                        box_w,
                        18,
                        value,
                        11.0,
                        200,
                        45994,
                        false,
                    );
                    dy += 18;
                }
            }
            "bool" => {
                if autoit_int(&first) != 0 {
                    let description = translate(lang, &entry.description);
                    push_label(
                        &mut labels,
                        8,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        45999,
                        false,
                    );
                    dy += 18;
                }
            }
            "percent" => {
                let description = translate(lang, &entry.description);
                push_label(
                    &mut labels,
                    8,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    46003,
                    false,
                );
                let mut value = first.clone();
                if autoit_int(&value) > 0 {
                    value = format!("+{value}");
                }
                value.push('%');
                let (box_w, _) = string_size(&value, 11.0, 200, ARIAL, 160);
                push_label(
                    &mut labels,
                    360 - box_w - 20,
                    dy,
                    box_w,
                    18,
                    value,
                    11.0,
                    200,
                    46007,
                    false,
                );
                dy += 18;
            }
            "int" => {
                let description = translate(lang, &entry.description);
                push_label(
                    &mut labels,
                    8,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    46010,
                    false,
                );
                let mut value = first.clone();
                if autoit_int(&value) > 0 {
                    value = format!("+{value}");
                }
                let (box_w, _) = string_size(&value, 11.0, 200, ARIAL, 160);
                push_label(
                    &mut labels,
                    360 - box_w - 20,
                    dy,
                    box_w,
                    18,
                    value,
                    11.0,
                    200,
                    46013,
                    false,
                );
                dy += 18;
            }
            "header" => {
                if last_header_pos == dy
                    && let Some(header_index) = last_header
                {
                    dy -= 28;
                    if header_index < labels.len() {
                        labels.remove(header_index);
                    }
                }
                dy += 10;
                let text = translate(lang, &entry.description);
                push_label(&mut labels, 8, dy, 290, 18, text, 11.0, 800, 46021, true);
                last_header = Some(labels.len() - 1);
                dy += 18;
                last_header_pos = dy;
            }
            "end" => {
                if last_header_pos == dy
                    && let Some(header_index) = last_header
                {
                    if header_index < labels.len() {
                        labels.remove(header_index);
                    }
                    last_header = None;
                }
            }
            "expedition" => {
                let val2 = dictionary
                    .get(index + 1)
                    .and_then(|next| xml_values(document, &next.xpath));
                let val3 = dictionary
                    .get(index + 2)
                    .and_then(|next| xml_values(document, &next.xpath));
                if let (Some(val), Some(val2), Some(val3)) = (&val, &val2, &val3) {
                    let base = val.first().cloned().unwrap_or_default();
                    if autoit_int(&base) != 0 {
                        let label = translate(lang, "Base Morale");
                        push_label(&mut labels, 8, dy, 180, 18, label, 11.0, 200, 46047, false);
                        let (box_w, _) = string_size(&base, 11.0, 200, ARIAL, 160);
                        push_label(
                            &mut labels,
                            360 - box_w - 20,
                            dy,
                            box_w,
                            18,
                            base,
                            11.0,
                            200,
                            46049,
                            false,
                        );
                        dy += 18;
                    }
                    let count = val2.len().min(val3.len());
                    for row in 0..count {
                        let display = expedition_display(&val2[row], texts);
                        push_label(
                            &mut labels,
                            8,
                            dy,
                            290,
                            18,
                            display,
                            11.0,
                            200,
                            46062,
                            false,
                        );
                        let amount = val3[row].clone();
                        let (box_w, _) = string_size(&amount, 11.0, 200, ARIAL, 160);
                        push_label(
                            &mut labels,
                            360 - box_w - 20,
                            dy,
                            box_w,
                            18,
                            amount,
                            11.0,
                            200,
                            46065,
                            false,
                        );
                        dy += 18;
                    }
                }
                index += 2;
            }
            "addgoods" => {
                let val2 = dictionary
                    .get(index + 1)
                    .and_then(|next| xml_values(document, &next.xpath));
                let val3 = dictionary
                    .get(index + 2)
                    .and_then(|next| xml_values(document, &next.xpath));
                if let (Some(val), Some(val2), Some(val3)) = (&val, &val2, &val3) {
                    for row in 0..val.len() {
                        if row >= val2.len() || row >= val3.len() {
                            break;
                        }
                        let name = texts.text_for_id(&val[row]);
                        push_label(&mut labels, 8, dy, 290, 18, name, 11.0, 200, 46087, false);
                        let right = format!("({}/{})", val2[row], val3[row]);
                        let (box_w, _) = string_size(&right, 11.0, 200, ARIAL, 160);
                        push_label(
                            &mut labels,
                            360 - box_w - 20,
                            dy,
                            box_w,
                            18,
                            right,
                            11.0,
                            200,
                            46090,
                            false,
                        );
                        dy += 18;
                    }
                }
                index += 2;
            }
            "replace" => {
                if let Some(val) = &val {
                    if let Some(val2) = dictionary
                        .get(index + 1)
                        .and_then(|next| xml_values(document, &next.xpath))
                    {
                        let mut text = String::new();
                        for row in 0..val.len() {
                            let new = val2.get(row).cloned().unwrap_or_default();
                            text.push_str(&format!(
                                "{} => {}\r\n",
                                texts.text_for_id(&val[row]),
                                texts.text_for_id(&new)
                            ));
                        }
                        if text.ends_with("\r\n") {
                            text.truncate(text.len() - 2);
                        }
                        let (_, box_h) = string_size(&text, 11.0, 200, ARIAL, 344);
                        push_label(
                            &mut labels,
                            8,
                            dy,
                            344,
                            box_h,
                            text,
                            11.0,
                            200,
                            46108,
                            false,
                        );
                        dy += box_h;
                    }
                    index += 1;
                }
            }
            _ => {}
        }
        index += 1;
    }

    // Spacer label " " (12 pt weight 800) and dynamic height (46115–46125).
    let (_, spacer_h) = string_size(" ", 12.0, 800, ARIAL, 344);
    push_label(
        &mut labels,
        8,
        dy,
        344,
        spacer_h,
        " ".to_owned(),
        12.0,
        800,
        46117,
        false,
    );
    labels.last_mut().expect("spacer label").spacer = true;
    dy += 24 + spacer_h;
    let height = dy.max(MIN_WINDOW_HEIGHT);

    let (_, name_height) = string_size(&name, 11.0, 800, ARIAL, 284);
    Ok(Some(ItemPreviewLayout {
        guid,
        name,
        rarity,
        rarity_label,
        rarity_index,
        rarity_color,
        template: first_value(document, "//Asset/Template"),
        allocation,
        icon_rect: Rect::new(8, 44, 64, 64),
        background_rect: Rect::new(72, 44, 280, 64),
        name_rect: Rect::new(76, 48, 276, name_height),
        rarity_rect: Rect::new(76, 48 + name_height, 276, 24),
        title_rect: Rect::new(16, 4, 252, 36),
        width,
        height,
        labels,
    }))
}

// ---------------------------------------------------------------------------
// Image helpers
// ---------------------------------------------------------------------------

pub(crate) fn decode_raster(path: &Path) -> Result<RgbaImage, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?
        .with_guessed_format()
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let decoded = reader
        .decode()
        .map_err(|error| format!("cannot decode {}: {error}", path.display()))?;
    Ok(decoded.to_rgba8())
}

/// Compose the `$PREVICON` 64×64 bitmap: `back_<rarity>.bmp` (fallback
/// `back_factory.bmp` / `bt_item_unknown.bmp`) with the icon PNG blended on
/// top (`GUICTRLSETPNG` 45922–45923).
pub(crate) fn compose_preview_icon(
    resources: &Resources,
    rarity: Option<&str>,
    icon_path: Option<&Path>,
) -> Option<RgbaImage> {
    let background = rarity
        .and_then(|rarity| resources.res_file(&format!("back_{rarity}.bmp")))
        .or_else(|| resources.res_file("back_factory.bmp"))
        .or_else(|| resources.res_file("bt_item_unknown.bmp"));
    let mut canvas = background
        .as_deref()
        .and_then(|path| decode_raster(path).ok())
        .map(|image| resize_bicubic(&image, 64, 64))
        .unwrap_or_else(|| RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0])));
    let mut drew_icon = false;
    if let Some(path) = icon_path
        && let Ok(icon) = decode_raster(path)
    {
        let icon = resize_bicubic(&icon, 64, 64);
        alpha_blend_over(&mut canvas, &icon);
        drew_icon = true;
    }
    if !drew_icon && background.is_none() {
        return None;
    }
    Some(canvas)
}

pub(crate) fn resolve_icon_path_override(
    icon_override: Option<&Path>,
    app_dir: Option<&Path>,
    id: &str,
) -> Option<PathBuf> {
    if let Some(path) = icon_override {
        return Some(path.to_path_buf());
    }
    let app_dir = app_dir?;
    let library = IconLibrary::load_modtool_caches(app_dir, &CompatibilityList::default());
    let resolved = library.icon_for_id(id);
    let path = PathBuf::from(&resolved);
    if path.is_file() {
        return Some(path);
    }
    None
}

pub(crate) fn resolve_icon_path(
    options: &ItemPreviewOptions,
    app_dir: Option<&Path>,
    id: &str,
) -> Option<PathBuf> {
    resolve_icon_path_override(options.icon_path.as_deref(), app_dir, id)
}

// ---------------------------------------------------------------------------
// Options / dialog
// ---------------------------------------------------------------------------

/// Options of one `ITEMPREVIEW_INTERNAL` panel.
#[derive(Debug, Clone, Default)]
pub struct ItemPreviewOptions {
    /// `$ID`: `None`/`"0"` opens `Temp/export/current/assets.xml`; otherwise
    /// the `EditorFiles/_tAll/<ID> *.xml` wrapper is opened.
    pub id: Option<String>,
    /// Explicit asset XML path override (tests/embedders).
    pub document_path: Option<PathBuf>,
    /// Explicit screen position (`$POSX`, `$POSY`); `None` = mouse position.
    pub position: Option<(i32, i32)>,
    /// `$CLOSE` passed to `CREATEWINDOW($GUIW, $GUIH, $CLOSE)` (only changes
    /// the `top_clear.bmp` width, 46123).
    pub close_param: i32,
    /// `$G_ITEM_PREVIEW` (38399 global default 1); `false` = no panel.
    pub enabled: bool,
    /// `@ScriptDir` override (`Temp/export/current/assets.xml`,
    /// `EditorFiles/_tAll`, `Temp/icons.cache`); default
    /// `resources.modtool_dir`.
    pub app_dir: Option<PathBuf>,
    /// `$G_PREFER_MODS` for wrapper lookup.
    pub prefer_mods: bool,
    /// Explicit icon PNG override instead of `IconLibrary` (`$ODICTICONS`).
    pub icon_path: Option<PathBuf>,
}

impl ItemPreviewOptions {
    /// Enabled panel for asset `id`.
    pub fn for_id(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            enabled: true,
            ..Self::default()
        }
    }

    /// Enabled panel for an explicit XML file (tests/tools).
    pub fn for_document(path: impl Into<PathBuf>) -> Self {
        Self {
            document_path: Some(path.into()),
            enabled: true,
            ..Self::default()
        }
    }
}

/// Find `EditorFiles/_tAll/<id> *.xml` (`FILENAMEWILD($ID & " *")`,
/// 45877). `$G_PREFER_MODS` selects the `_MOD].xml` wrapper first; otherwise
/// the first non-mod wrapper is preferred.
pub fn find_preview_wrapper(editor_files: &Path, id: &str, prefer_mods: bool) -> Option<PathBuf> {
    let dir = editor_files.join("_tAll");
    let prefix = format!("{id} ");
    let mut candidates: Vec<PathBuf> = fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                name.starts_with(&prefix) && name.to_ascii_lowercase().ends_with(".xml")
            })
        })
        .collect();
    candidates.sort();
    let is_mod = |path: &Path| {
        path.file_name()
            .is_some_and(|name| name.to_string_lossy().contains("_MOD].xml"))
    };
    if prefer_mods {
        if let Some(path) = candidates.iter().find(|path| is_mod(path)) {
            return Some(path.clone());
        }
    } else if let Some(path) = candidates.iter().find(|path| !is_mod(path)) {
        return Some(path.clone());
    }
    candidates.into_iter().next()
}

pub(crate) fn resolve_source_document(
    id: Option<&str>,
    document_path: Option<&Path>,
    editor_files: Option<&Path>,
    app_dir: Option<&Path>,
    resources: &Resources,
    prefer_mods: bool,
) -> Option<PathBuf> {
    if let Some(path) = document_path {
        return Some(path.to_path_buf());
    }
    let id = id.unwrap_or("0").trim();
    if id.is_empty() || id == "0" {
        return app_dir.map(|dir| dir.join("Temp/export/current/assets.xml"));
    }
    let editor_files = editor_files
        .map(Path::to_path_buf)
        .or_else(|| app_dir.map(|dir| dir.join("EditorFiles")))
        .or_else(|| resources.editor_files.clone())?;
    find_preview_wrapper(&editor_files, id, prefer_mods)
}

pub(crate) fn resolve_document_path(
    options: &ItemPreviewOptions,
    resources: &Resources,
    app_dir: Option<&Path>,
) -> Option<PathBuf> {
    resolve_source_document(
        options.id.as_deref(),
        options.document_path.as_deref(),
        None,
        app_dir,
        resources,
        options.prefer_mods,
    )
}

pub(crate) fn build_preview_specs(
    layout: &ItemPreviewLayout,
    close_param: i32,
    tooltip: &str,
) -> Vec<ControlSpec> {
    let height = layout.height;
    let width = layout.width;
    let mut specs: Vec<ControlSpec> = Vec::new();
    // CREATEWINDOW($GUIW, $GUIH, $CLOSE) 67710–67720 (F10-I0026..I0033).
    let top_width = (width - 50 * close_param).max(0);
    let frames = [
        ("F10-I0026", "top_clear.bmp", Rect::new(0, 0, top_width, 40)),
        ("F10-I0027", "back_w.bmp", Rect::new(0, 40, 4, height - 40)),
        (
            "F10-I0028",
            "back_e.bmp",
            Rect::new(width - 4, 40, 4, height - 40),
        ),
        (
            "F10-I0029",
            "back_s.bmp",
            Rect::new(0, height - 4, width, 4),
        ),
        (
            "F10-I0030",
            "back_sw.bmp",
            Rect::new(0, height - 16, 16, 16),
        ),
        (
            "F10-I0031",
            "back_se.bmp",
            Rect::new(width - 16, height - 16, 16, 16),
        ),
        ("F10-I0032", "back_nw.bmp", Rect::new(0, 0, 16, 16)),
        ("F10-I0033", "back_ne.bmp", Rect::new(width - 16, 0, 16, 16)),
    ];
    for (instance, image, rect) in frames {
        let mut spec = spec_by_instance(instance);
        spec.rect = rect;
        spec.image = image;
        specs.push(spec);
    }
    // $PREVICON (45920) + $BKLABEL (45921).
    let mut icon = spec_by_instance("F10-I0001");
    icon.rect = layout.icon_rect;
    let tip = leak(tooltip.to_owned());
    icon.tooltip_en = tip;
    icon.tooltip_de = tip;
    specs.push(icon);
    let mut background = spec_by_instance("F10-I0002");
    background.rect = layout.background_rect;
    background.bg = layout.rarity_color as i32;
    specs.push(background);
    // Name label (45927, 11 pt weight 800, white on rarity colour).
    let mut name = spec_by_instance("F10-I0003");
    name.rect = layout.name_rect;
    let name_text = leak(layout.name.clone());
    name.text_en = name_text;
    name.text_de = name_text;
    name.font = FontSpec::new(11.0, 800, ARIAL);
    name.fg = 16_777_215;
    name.bg = layout.rarity_color as i32;
    specs.push(name);
    // Rarity label (45930, 11 pt regular, white on rarity colour).
    let mut rarity = spec_by_instance("F10-I0004");
    rarity.rect = layout.rarity_rect;
    let rarity_text = leak(layout.rarity_label.clone());
    rarity.text_en = rarity_text;
    rarity.text_de = rarity_text;
    rarity.font = FontSpec::new(11.0, 200, ARIAL);
    rarity.fg = 16_777_215;
    rarity.bg = layout.rarity_color as i32;
    specs.push(rarity);
    // Dynamic labels (Equipped/Affects/item-dict rows/spacer).
    for (index, label) in layout.labels.iter().enumerate() {
        let instance = leak(format!("P{:04}", index + 1));
        let text = leak(label.text.clone());
        specs.push(ControlSpec {
            instance,
            line: label.line,
            function: FORM_FUNCTION,
            kind: Kind::Label,
            var: "",
            text_key: "",
            text_en: text,
            text_de: text,
            rect: Rect::new(label.x, label.y, label.w, label.h),
            style_value: label.style,
            style_expr: "",
            exstyle_value: -1,
            exstyle_expr: "",
            parent: "",
            image: "",
            images: &[],
            dynamic_image: false,
            tooltip_key: "",
            tooltip_en: "",
            tooltip_de: "",
            font: FontSpec::new(label.font_pt, label.weight, label.face),
            fg: label.fg.map(|value| value as i32).unwrap_or(0),
            bg: label.bg,
            visible: true,
            enabled: true,
            checked: false,
            condition: Condition::None,
            init_kinds: &[],
            init_lines: &[],
        });
    }
    // Title label created last (46126–46129; F10-I0034); keeps the generated
    // EN/DE text ("Item Preview" / "Item-Vorschau").
    let mut title = spec_by_instance("F10-I0034");
    title.rect = layout.title_rect;
    specs.push(title);
    specs
}

/// Live native `ITEMPREVIEW_INTERNAL` panel.
pub struct ItemPreview {
    /// The native layered window.
    pub form: NativeForm,
    /// UI language used for the labels.
    pub lang: Lang,
    /// Computed layout/text model.
    pub layout: ItemPreviewLayout,
    /// Resolved preview icon path (`IconLibrary`/`icon_path`), when any.
    pub icon_path: Option<PathBuf>,
    /// A preview bitmap was uploaded to `$PREVICON` (icon or fallback).
    pub icon_loaded: bool,
    /// Esc/Close closed the panel.
    pub closed: bool,
}

impl ItemPreview {
    /// Open the item preview panel.
    ///
    /// Returns `Ok(None)` when `enabled` is false (`$G_ITEM_PREVIEW = 0`),
    /// when the source document/wrapper is missing or when it has no
    /// `//Standard/GUID` (legacy silent returns). `Err` describes malformed
    /// input (XML parse error, failed window creation).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &ItemPreviewOptions,
    ) -> Result<Option<Self>, String> {
        if !options.enabled {
            return Ok(None);
        }
        let app_dir = options
            .app_dir
            .clone()
            .or_else(|| resources.modtool_dir.clone());
        let Some(document_path) = resolve_document_path(options, resources, app_dir.as_deref())
        else {
            return Ok(None);
        };
        if !document_path.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(&document_path)
            .map_err(|error| format!("cannot read {}: {error}", document_path.display()))?;
        let document = Document::parse_bytes(&bytes)
            .map_err(|error| format!("cannot parse {}: {error}", document_path.display()))?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let dictionary = load_item_dictionary(resources);
        let Some(layout) = build_item_preview_layout(&document, &texts, &dictionary, lang)? else {
            return Ok(None);
        };
        let icon_path = resolve_icon_path(options, app_dir.as_deref(), &layout.guid);
        let icon_image =
            compose_preview_icon(resources, layout.rarity.as_deref(), icon_path.as_deref());
        let mut tooltip = layout.name.clone();
        if let Some(rarity) = &layout.rarity {
            tooltip.push_str("\r\n");
            tooltip.push_str(&translate(lang, rarity));
        }
        tooltip.push_str(&format!("\r\nGUID: {}", layout.guid));
        let specs: &'static [ControlSpec] = Box::leak(
            build_preview_specs(&layout, options.close_param, &tooltip).into_boxed_slice(),
        );
        let window = WindowSpec {
            title: "",
            width: layout.width,
            height: layout.height,
            style: 0x8000_0000,   // $WS_POPUP
            exstyle: 0x0008_0000, // $WS_EX_LAYERED
            color_key: COLOR_KEY,
            background: DIALOG_BG,
            function: FORM_FUNCTION,
            source_line: 45918,
        };
        let position = match options.position {
            Some(position) => position,
            None => {
                let mut point = POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut point);
                }
                (point.x, point.y)
            }
        };
        let live = (!parent.is_null() && unsafe { IsWindow(parent) } != 0).then_some(parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some(position),
                owner: live,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let icon_loaded = icon_image.is_some_and(|image| form.set_image_rgba("$PREVICON", &image));
        form.show();
        if let Some(parent) = live {
            // `WinActivate($PARENT)` (46132).
            unsafe {
                SetForegroundWindow(parent);
            }
        }
        Ok(Some(Self {
            form,
            lang,
            layout,
            icon_path,
            icon_loaded,
            closed: false,
        }))
    }

    /// Window handle.
    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    /// Whether the panel is visible.
    pub fn is_visible(&self) -> bool {
        !self.closed && self.form.is_visible()
    }

    /// Whether the panel was closed with Esc/Close/[`Self::close`].
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Hide the panel (the caller replaces/drops it on the next selection).
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.form.hide();
        self.closed = true;
    }

    /// Process a UI event; Esc and window close/WM_CLOSE close the panel.
    /// Returns `true` when closed.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.closed {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.close();
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE => {
                self.close();
                true
            }
            _ => false,
        }
    }
}
