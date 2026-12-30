//! The preview beside the picker (`QUICKPREVIEW_INTERNAL` 46135): like the
//! item preview, but 360 x 640, cut off at the bottom, and with template and
//! region for objects that have no rarity.

use std::fs;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, IsWindow};

use modtool_core::asset_xml::Document;
use modtool_features::editors::autoit_int;

use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate};
use crate::itempreview_ui::*;
use crate::native::{CreateOptions, NativeForm, UiEvent};
use crate::resources::Resources;
use crate::text_size::string_size;
use crate::texts::GameTexts;

/// `QUICKPREVIEW_INTERNAL` AutoIt entry point recorded in its control specs.
pub const QUICKPREVIEW_FUNCTION: &str = "QUICKPREVIEW_INTERNAL";
/// Quick preview popup width (the 360 px `$GLOBALX` strip, 46511–46513).
pub const QUICK_WINDOW_WIDTH: i32 = 360;
/// Quick preview popup height (QuickLoad window height, 46509).
pub const QUICK_WINDOW_HEIGHT: i32 = 640;
/// `QUICKLABEL` clips/stops at `Y > 590` (46452–46456).
pub const QUICK_CLIP_BOTTOM: i32 = 590;
/// `$XOFF = 12` (46197).
pub const QUICK_XOFF: i32 = 12;
/// `$YOFF = 10` (46198).
pub const QUICK_YOFF: i32 = 10;

/// Pure geometry/text model of the QuickLoad preview strip
/// (`QUICKPREVIEW_INTERNAL`, 46135–46450).
#[derive(Debug, Clone, PartialEq)]
pub struct QuickPreviewLayout {
    /// `$PID` (`//Standard/GUID`).
    pub guid: String,
    /// `TEXTFORID($PID)`.
    pub name: String,
    /// Raw `//Values/Item/Rarity`, when present.
    pub rarity: Option<String>,
    /// Second header line: translated rarity when known, otherwise
    /// `"{Template}, {Region}"` (`MODGETTEMPLATE`/`MODGETREGION`, 46213).
    pub second_line: String,
    /// Rarity colour index (`0..4`; `5` = missing-rarity `$COL_SHADE01`).
    pub rarity_index: usize,
    /// Background colour of the name/second-line block.
    pub rarity_color: u32,
    /// `true` when `//Values/Item/Rarity` is missing (`$PSELRARITY = 5`):
    /// shade background with black text and the template/region line.
    pub shade: bool,
    /// `//Asset/Template` value.
    pub template: Option<String>,
    /// `MODGETREGION($ID, 1)` translated region list (`;`-joined).
    pub region: String,
    /// Resolved allocation (`//Item/Allocation` / template map / Zoo).
    pub allocation: Option<String>,
    /// `$PREVICON` rectangle (14, 52, 64, 64).
    pub icon_rect: Rect,
    /// `$BKLABEL` rectangle (84, 53, 280, 64).
    pub background_rect: Rect,
    /// Name label rectangle (88, 58, 276, name height).
    pub name_rect: Rect,
    /// Second-line label rectangle (88, 58 + name height, 276, 24).
    pub second_line_rect: Rect,
    /// Popup size (`360 × 640`, the QuickLoad preview strip).
    pub width: i32,
    pub height: i32,
    /// Dynamic labels from "Equipped in" to the last clipped item-dict row.
    pub labels: Vec<ItemPreviewLabel>,
}

impl QuickPreviewLayout {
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

fn quick_region(document: &Document, lang: Lang) -> String {
    let raw = first_value(document, "//Values/Building/AssociatedRegions")
        .or_else(|| first_value(document, "//Values/Product/AssociatedRegion"))
        .unwrap_or_default();
    raw.split(';')
        .filter(|part| !part.is_empty())
        .map(|part| translate(lang, part))
        .collect::<Vec<_>>()
        .join(";")
}

/// `QUICKLABEL` (46451–46465): stop when `Y > 590`, clip `H` so `Y + H <= 590`,
/// then append the black label. Returns `false` when the label was dropped
/// (source `Return 1` → caller `ExitLoop`).
#[allow(clippy::too_many_arguments)]
fn push_quick_label(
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
    style: i32,
) -> bool {
    if y > QUICK_CLIP_BOTTOM {
        return false;
    }
    let h = if y + h > QUICK_CLIP_BOTTOM {
        QUICK_CLIP_BOTTOM - y
    } else {
        h
    };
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
        style,
        line,
        spacer: false,
        header,
    });
    true
}

/// Build the `QUICKPREVIEW_INTERNAL` layout from an asset document
/// (46135–46450). Returns `Ok(None)` when the document has no
/// `//Standard/GUID` (legacy silent return, 46162).
pub fn build_quick_preview_layout(
    document: &Document,
    texts: &GameTexts,
    dictionary: &[ItemDictionaryEntry],
    lang: Lang,
) -> Result<Option<QuickPreviewLayout>, String> {
    let Some(guid) = first_value(document, "//Standard/GUID") else {
        return Ok(None);
    };
    if guid.is_empty() {
        return Ok(None);
    }
    let name = texts.text_for_id(&guid);
    let rarity = first_value(document, "//Values/Item/Rarity");
    let template = first_value(document, "//Asset/Template");
    let region = quick_region(document, lang);
    let (rarity_index, rarity_color, shade, second_line) = match &rarity {
        Some(raw) => {
            let index = RARITIES
                .iter()
                .position(|candidate| candidate == raw)
                .unwrap_or(0);
            (index, RARITY_COLORS[index], false, translate(lang, raw))
        }
        None => (
            5,
            COL_SHADE01,
            true,
            format!("{}, {}", template.clone().unwrap_or_default(), region),
        ),
    };
    let allocation = allocation_of(document);

    let (_, name_height) = string_size(&name, 11.0, 800, ARIAL, 284);
    let xoff = QUICK_XOFF;
    let yoff = QUICK_YOFF;
    let mut labels: Vec<ItemPreviewLabel> = Vec::new();
    let mut dy = 80 + 24 + 24 + yoff; // 138 (46230)
    if let Some(allocation) = &allocation {
        let text = format!(
            "{} {}",
            translate(lang, "Equipped in"),
            translate(lang, allocation)
        );
        push_quick_label(
            &mut labels,
            8 + xoff,
            dy,
            290,
            24,
            text,
            11.0,
            800,
            46236,
            false,
            -1,
        );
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
        push_quick_label(
            &mut labels,
            8 + xoff,
            dy,
            344,
            box_h,
            text,
            11.0,
            200,
            46248,
            false,
            -1,
        );
        dy += box_h;
    }

    let mut last_header: Option<usize> = None;
    let mut last_header_pos = dy;
    let mut stop = false;
    let mut index = 0usize;
    while index < dictionary.len() {
        let entry = &dictionary[index];
        let val = xml_values(document, &entry.xpath);
        if val.is_none() && entry.kind != "header" {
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
                if !push_quick_label(
                    &mut labels,
                    8 + xoff,
                    dy,
                    box_w,
                    box_h,
                    text,
                    11.0,
                    200,
                    46283,
                    false,
                    -1,
                ) {
                    stop = true;
                } else {
                    dy += box_h;
                }
            }
            "text" => {
                // 46287: QUICKPREVIEW skips blank/whitespace text values.
                if !first.trim().is_empty() {
                    let description = translate(lang, &entry.description);
                    if !push_quick_label(
                        &mut labels,
                        8 + xoff,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        46288,
                        false,
                        -1,
                    ) {
                        stop = true;
                    } else {
                        let value = translate(lang, &first);
                        let (box_w, _) = string_size(&value, 11.0, 200, ARIAL, 160);
                        if !push_quick_label(
                            &mut labels,
                            360 - box_w - 20 + xoff,
                            dy,
                            box_w,
                            18,
                            value,
                            11.0,
                            200,
                            46291,
                            false,
                            SS_RIGHT,
                        ) {
                            stop = true;
                        } else {
                            dy += 18;
                        }
                    }
                }
            }
            "txt" => {
                let value = texts.text_for_id(&first);
                if value != "0" && !value.is_empty() {
                    let description = translate(lang, &entry.description);
                    if !push_quick_label(
                        &mut labels,
                        8 + xoff,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        46298,
                        false,
                        -1,
                    ) {
                        stop = true;
                    } else {
                        let (box_w, _) = string_size(&value, 11.0, 200, ARIAL, 160);
                        if !push_quick_label(
                            &mut labels,
                            360 - box_w - 20 + xoff,
                            dy,
                            box_w,
                            18,
                            value,
                            11.0,
                            200,
                            46301,
                            false,
                            SS_RIGHT,
                        ) {
                            stop = true;
                        } else {
                            dy += 18;
                        }
                    }
                }
            }
            "bool" => {
                if first != "0" && autoit_int(&first) != 0 {
                    let description = translate(lang, &entry.description);
                    if !push_quick_label(
                        &mut labels,
                        8 + xoff,
                        dy,
                        290,
                        18,
                        description,
                        11.0,
                        200,
                        46307,
                        false,
                        -1,
                    ) {
                        stop = true;
                    } else {
                        dy += 18;
                    }
                }
            }
            "percent" => {
                let description = translate(lang, &entry.description);
                if !push_quick_label(
                    &mut labels,
                    8 + xoff,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    46312,
                    false,
                    -1,
                ) {
                    stop = true;
                } else {
                    let mut value = first.clone();
                    if autoit_int(&value) > 0 {
                        value = format!("+{value}");
                    }
                    value.push('%');
                    let (box_w, _) = string_size(&value, 11.0, 200, ARIAL, 160);
                    if !push_quick_label(
                        &mut labels,
                        360 - box_w - 20 + xoff,
                        dy,
                        box_w,
                        18,
                        value,
                        11.0,
                        200,
                        46317,
                        false,
                        SS_RIGHT,
                    ) {
                        stop = true;
                    } else {
                        dy += 18;
                    }
                }
            }
            "int" => {
                let description = translate(lang, &entry.description);
                if !push_quick_label(
                    &mut labels,
                    8 + xoff,
                    dy,
                    290,
                    18,
                    description,
                    11.0,
                    200,
                    46321,
                    false,
                    -1,
                ) {
                    stop = true;
                } else {
                    let mut value = first.clone();
                    if autoit_int(&value) > 0 {
                        value = format!("+{value}");
                    }
                    let (box_w, _) = string_size(&value, 11.0, 200, ARIAL, 160);
                    if !push_quick_label(
                        &mut labels,
                        360 - box_w - 20 + xoff,
                        dy,
                        box_w,
                        18,
                        value,
                        11.0,
                        200,
                        46325,
                        false,
                        SS_RIGHT,
                    ) {
                        stop = true;
                    } else {
                        dy += 18;
                    }
                }
            }
            "header" => {
                if last_header_pos == dy
                    && let Some(header_index) = last_header.take()
                {
                    dy -= 28;
                    if header_index < labels.len() {
                        labels.remove(header_index);
                    }
                }
                dy += 10;
                if dy < 560 {
                    let text = translate(lang, &entry.description);
                    if !push_quick_label(
                        &mut labels,
                        8 + xoff,
                        dy,
                        290,
                        18,
                        text,
                        11.0,
                        800,
                        46337,
                        true,
                        -1,
                    ) {
                        stop = true;
                    } else {
                        last_header = Some(labels.len() - 1);
                        dy += 18;
                        last_header_pos = dy;
                    }
                } else {
                    stop = true;
                }
            }
            "end" => {
                if last_header_pos == dy
                    && let Some(header_index) = last_header.take()
                    && header_index < labels.len()
                {
                    labels.remove(header_index);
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
                        if !push_quick_label(
                            &mut labels,
                            8 + xoff,
                            dy,
                            180,
                            18,
                            label,
                            11.0,
                            200,
                            46370,
                            false,
                            -1,
                        ) {
                            stop = true;
                        } else {
                            let (box_w, _) = string_size(&base, 11.0, 200, ARIAL, 160);
                            if !push_quick_label(
                                &mut labels,
                                360 - box_w - 20 + xoff,
                                dy,
                                box_w,
                                18,
                                base,
                                11.0,
                                200,
                                46373,
                                false,
                                SS_RIGHT,
                            ) {
                                stop = true;
                            } else {
                                dy += 18;
                            }
                        }
                    }
                    if !stop {
                        let count = val2.len().min(val3.len());
                        for row in 0..count {
                            let display = expedition_display(&val2[row], texts);
                            if !push_quick_label(
                                &mut labels,
                                8 + xoff,
                                dy,
                                290,
                                18,
                                display,
                                11.0,
                                200,
                                46387,
                                false,
                                -1,
                            ) {
                                stop = true;
                                break;
                            }
                            let amount = val3[row].clone();
                            let (box_w, _) = string_size(&amount, 11.0, 200, ARIAL, 160);
                            if !push_quick_label(
                                &mut labels,
                                360 - box_w - 20 + xoff,
                                dy,
                                box_w,
                                18,
                                amount,
                                11.0,
                                200,
                                46391,
                                false,
                                SS_RIGHT,
                            ) {
                                stop = true;
                                break;
                            }
                            dy += 18;
                        }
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
                        if !push_quick_label(
                            &mut labels,
                            8 + xoff,
                            dy,
                            290,
                            18,
                            name,
                            11.0,
                            200,
                            46414,
                            false,
                            -1,
                        ) {
                            stop = true;
                            break;
                        }
                        let right = format!("({}/{})", val2[row], val3[row]);
                        let (box_w, _) = string_size(&right, 11.0, 200, ARIAL, 160);
                        if !push_quick_label(
                            &mut labels,
                            360 - box_w - 20 + xoff,
                            dy,
                            box_w,
                            18,
                            right,
                            11.0,
                            200,
                            46418,
                            false,
                            SS_RIGHT,
                        ) {
                            stop = true;
                            break;
                        }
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
                        let (box_w, box_h) = string_size(&text, 11.0, 200, ARIAL, 344);
                        if !push_quick_label(
                            &mut labels,
                            8 + xoff,
                            dy,
                            box_w,
                            box_h,
                            text,
                            11.0,
                            200,
                            46437,
                            false,
                            -1,
                        ) {
                            stop = true;
                        } else {
                            dy += box_h;
                        }
                    }
                    index += 1;
                }
            }
            _ => {}
        }
        if stop {
            break;
        }
        index += 1;
    }

    Ok(Some(QuickPreviewLayout {
        guid,
        name,
        rarity,
        second_line,
        rarity_index,
        rarity_color,
        shade,
        template,
        region,
        allocation,
        icon_rect: Rect::new(2 + xoff, 42 + yoff, 64, 64),
        background_rect: Rect::new(72 + xoff, 43 + yoff, 280, 64),
        name_rect: Rect::new(76 + xoff, 48 + yoff, 276, name_height),
        second_line_rect: Rect::new(76 + xoff, 48 + name_height + yoff, 276, 24),
        width: QUICK_WINDOW_WIDTH,
        height: QUICK_WINDOW_HEIGHT,
        labels,
    }))
}

/// Options of one [`QuickPreview`] strip.
#[derive(Debug, Clone, Default)]
pub struct QuickPreviewOptions {
    /// `$ID`: `None`/`"0"` opens `Temp/export/current/assets.xml`; otherwise
    /// the `EditorFiles/_tAll/<ID> *.xml` wrapper is opened.
    pub id: Option<String>,
    /// Explicit asset XML path override (tests/embedders).
    pub document_path: Option<PathBuf>,
    /// Explicit screen position (`$POSX`, `$POSY`); `None` = mouse position.
    pub position: Option<(i32, i32)>,
    /// `$G_ITEM_PREVIEW` / preview mode; `false` = no strip.
    pub enabled: bool,
    /// `@ScriptDir` override (`Temp/export/current/assets.xml`,
    /// `EditorFiles/_tAll`, `Temp/icons.cache`); default
    /// `resources.modtool_dir`.
    pub app_dir: Option<PathBuf>,
    /// Explicit `EditorFiles` root for `_tAll/<ID> *.xml` wrappers (QuickLoad
    /// passes its own `editor_files`); falls back to `<app-dir>/EditorFiles`
    /// and then `resources.editor_files`.
    pub editor_files: Option<PathBuf>,
    /// `$G_PREFER_MODS` for wrapper lookup.
    pub prefer_mods: bool,
    /// Explicit icon PNG override instead of `IconLibrary` (`$ODICTICONS`).
    pub icon_path: Option<PathBuf>,
}

impl QuickPreviewOptions {
    /// Enabled strip for asset `id`.
    pub fn for_id(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            enabled: true,
            ..Self::default()
        }
    }

    /// Enabled strip for an explicit XML file (tests/tools).
    pub fn for_document(path: impl Into<PathBuf>) -> Self {
        Self {
            document_path: Some(path.into()),
            enabled: true,
            ..Self::default()
        }
    }
}

fn quick_border_spec(instance: &'static str, rect: Rect) -> ControlSpec {
    ControlSpec {
        instance,
        line: 46203,
        function: QUICKPREVIEW_FUNCTION,
        kind: Kind::Label,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect,
        style_value: -1,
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
        font: FontSpec::new(11.0, 200, ARIAL),
        fg: 0,
        bg: 0,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

fn build_quick_preview_specs(layout: &QuickPreviewLayout, tooltip: &str) -> Vec<ControlSpec> {
    let mut specs: Vec<ControlSpec> = Vec::new();
    // `_GDIPLUS_GRAPHICSDRAWRECT($HGRAPHIC, 13, 51, 356, 544)` (46203): a 1 px
    // black border, represented by four static styles clamped to the 360 px
    // popup (`x <= 359`).
    specs.push(quick_border_spec("QP-BORDER-T", Rect::new(13, 51, 347, 1)));
    specs.push(quick_border_spec("QP-BORDER-B", Rect::new(13, 595, 347, 1)));
    specs.push(quick_border_spec("QP-BORDER-L", Rect::new(13, 51, 1, 545)));
    specs.push(quick_border_spec("QP-BORDER-R", Rect::new(359, 51, 1, 545)));
    // `$PREVICON` (46199): 64×64 BS_BITMAP button, tooltip from
    // `GUICTRLPUREPNG` (49265–49266: Name/GUID).
    let mut icon = spec_by_instance("F10-I0001");
    icon.instance = "QP-ICON";
    icon.line = 46199;
    icon.function = QUICKPREVIEW_FUNCTION;
    icon.rect = layout.icon_rect;
    let tip = leak(tooltip.to_owned());
    icon.tooltip_en = tip;
    icon.tooltip_de = tip;
    specs.push(icon);
    // `$BKLABEL` (46205/46217).
    let mut background = spec_by_instance("F10-I0002");
    background.instance = "QP-BK";
    background.line = if layout.shade { 46205 } else { 46217 };
    background.function = QUICKPREVIEW_FUNCTION;
    background.rect = layout.background_rect;
    background.bg = layout.rarity_color as i32;
    specs.push(background);
    // Name label (46209/46221): white on rarity colour, black on shade.
    let fg = if layout.shade { 0 } else { 16_777_215 };
    let mut name = spec_by_instance("F10-I0003");
    name.instance = "QP-NAME";
    name.line = if layout.shade { 46209 } else { 46221 };
    name.function = QUICKPREVIEW_FUNCTION;
    name.rect = layout.name_rect;
    let name_text = leak(layout.name.clone());
    name.text_en = name_text;
    name.text_de = name_text;
    name.font = FontSpec::new(11.0, 800, ARIAL);
    name.fg = fg;
    name.bg = layout.rarity_color as i32;
    specs.push(name);
    // Second line (46213/46225): template+region on shade, rarity otherwise.
    let mut second = spec_by_instance("F10-I0004");
    second.instance = "QP-LINE";
    second.line = if layout.shade { 46213 } else { 46225 };
    second.function = QUICKPREVIEW_FUNCTION;
    second.rect = layout.second_line_rect;
    let second_text = leak(layout.second_line.clone());
    second.text_en = second_text;
    second.text_de = second_text;
    second.font = FontSpec::new(11.0, 200, ARIAL);
    second.fg = fg;
    second.bg = layout.rarity_color as i32;
    specs.push(second);
    // Dynamic labels (Equipped/Affects/item-dict rows).
    for (index, label) in layout.labels.iter().enumerate() {
        let instance = leak(format!("QP-L{:03}", index + 1));
        let text = leak(label.text.clone());
        specs.push(ControlSpec {
            instance,
            line: label.line,
            function: QUICKPREVIEW_FUNCTION,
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
    specs
}

/// Built quick preview: native popup, layout, resolved icon path and whether
/// an icon/background bitmap was uploaded.
type QuickPreviewBuild = (NativeForm, QuickPreviewLayout, Option<PathBuf>, bool);

fn open_quick_preview_form(
    parent: Option<HWND>,
    lang: Lang,
    resources: &Resources,
    options: &QuickPreviewOptions,
    position: (i32, i32),
) -> Result<Option<QuickPreviewBuild>, String> {
    if !options.enabled {
        return Ok(None);
    }
    let app_dir = options
        .app_dir
        .clone()
        .or_else(|| resources.modtool_dir.clone());
    let Some(document_path) = resolve_source_document(
        options.id.as_deref(),
        options.document_path.as_deref(),
        options.editor_files.as_deref(),
        app_dir.as_deref(),
        resources,
        options.prefer_mods,
    ) else {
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
    let Some(layout) = build_quick_preview_layout(&document, &texts, &dictionary, lang)? else {
        return Ok(None);
    };
    let icon_path = resolve_icon_path_override(
        options.icon_path.as_deref(),
        app_dir.as_deref(),
        &layout.guid,
    );
    // `GUICTRLPUREPNG` (49256–49285): icon over `back_factory.bmp` (no rarity
    // background).
    let icon_image = compose_preview_icon(resources, None, icon_path.as_deref());
    let tooltip = format!("Name: {}\r\nGUID: {}", layout.name, layout.guid);
    let specs: &'static [ControlSpec] =
        Box::leak(build_quick_preview_specs(&layout, &tooltip).into_boxed_slice());
    let window = WindowSpec {
        title: "",
        width: layout.width,
        height: layout.height,
        style: 0x8000_0000,   // $WS_POPUP
        exstyle: 0x0008_0000, // $WS_EX_LAYERED
        color_key: COLOR_KEY,
        background: DIALOG_BG,
        function: QUICKPREVIEW_FUNCTION,
        source_line: 46135,
    };
    let live = parent.filter(|hwnd| !hwnd.is_null() && unsafe { IsWindow(*hwnd) } != 0);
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
    Ok(Some((form, layout, icon_path, icon_loaded)))
}

/// Native non-blocking QuickLoad preview strip (`QUICKPREVIEW_INTERNAL`,
/// 46135–46450). See the module header for geometry, control and deviation
/// details.
pub struct QuickPreview {
    /// Live native layered popup.
    pub form: NativeForm,
    /// UI language used for the labels.
    pub lang: Lang,
    /// Computed layout/text model of the current asset.
    pub layout: QuickPreviewLayout,
    /// Resolved preview icon path (`IconLibrary`/`icon_path`), when any.
    pub icon_path: Option<PathBuf>,
    /// A preview bitmap was uploaded to `$PREVICON` (icon/background fallback).
    pub icon_loaded: bool,
    /// Esc/Close/[`Self::close`] closed the strip.
    pub closed: bool,
    /// Requested outer screen position (kept across [`Self::set_item`]).
    pub position: (i32, i32),
    visible: bool,
    parent: Option<HWND>,
    app_dir: Option<PathBuf>,
    editor_files: Option<PathBuf>,
    prefer_mods: bool,
    icon_override: Option<PathBuf>,
}

impl QuickPreview {
    /// Open the quick preview strip.
    ///
    /// Returns `Ok(None)` when `enabled` is false, the source
    /// document/wrapper is missing, or it has no `//Standard/GUID` (legacy
    /// silent returns 46136/46156/46162). `Err` describes malformed input
    /// (XML parse error, failed window creation).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &QuickPreviewOptions,
    ) -> Result<Option<Self>, String> {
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
        let parent = (!parent.is_null()).then_some(parent);
        let Some((form, layout, icon_path, icon_loaded)) =
            open_quick_preview_form(parent, lang, resources, options, position)?
        else {
            return Ok(None);
        };
        let mut preview = Self {
            form,
            lang,
            layout,
            icon_path,
            icon_loaded,
            closed: false,
            position,
            visible: false,
            parent,
            app_dir: options.app_dir.clone(),
            editor_files: options.editor_files.clone(),
            prefer_mods: options.prefer_mods,
            icon_override: options.icon_path.clone(),
        };
        preview.form.show();
        preview.visible = true;
        Ok(Some(preview))
    }

    /// Rebuild the strip for another asset (`QUICKPREVIEW_INTERNAL` deletes
    /// and recreates the `$CTARR_PREVIEW` controls; the port replaces its
    /// popup form at the same position/owner). Returns `Ok(false)` when the
    /// asset has no wrapper/`Standard/GUID` (the strip is hidden); `Err` on
    /// malformed XML or creation failure.
    pub fn set_item(&mut self, resources: &Resources, id: &str) -> Result<bool, String> {
        let options = QuickPreviewOptions {
            id: Some(id.to_owned()),
            document_path: None,
            position: Some(self.position),
            enabled: true,
            app_dir: self.app_dir.clone(),
            editor_files: self.editor_files.clone(),
            prefer_mods: self.prefer_mods,
            icon_path: self.icon_override.clone(),
        };
        let Some((form, layout, icon_path, icon_loaded)) =
            open_quick_preview_form(self.parent, self.lang, resources, &options, self.position)?
        else {
            self.form.hide();
            self.visible = false;
            self.closed = false;
            return Ok(false);
        };
        let old = std::mem::replace(&mut self.form, form);
        drop(old);
        self.layout = layout;
        self.icon_path = icon_path;
        self.icon_loaded = icon_loaded;
        self.closed = false;
        self.form.show();
        self.visible = true;
        Ok(true)
    }

    /// Alias of [`Self::set_item`].
    pub fn show_for(&mut self, resources: &Resources, id: &str) -> Result<bool, String> {
        self.set_item(resources, id)
    }

    /// Window handle.
    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    /// Whether the strip is currently visible.
    pub fn is_visible(&self) -> bool {
        !self.closed && self.visible && self.form.is_visible()
    }

    /// Whether the strip was closed with Esc/Close/[`Self::close`].
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Show the strip again (no-op once closed).
    pub fn show(&mut self) {
        if self.closed {
            return;
        }
        self.form.show();
        self.visible = true;
    }

    /// Hide the strip without closing it.
    pub fn hide(&mut self) {
        self.form.hide();
        self.visible = false;
    }

    /// Hide and mark the strip closed.
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.hide();
        self.closed = true;
    }

    /// Process a UI event; Esc and window close/WM_CLOSE close the strip.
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
