//! What an item does, in the style of the game: the lines from
//! `res\item_dict.txt` that the item has values for. Shown in a window of its
//! own (`ITEMPREVIEW_INTERNAL` 45853) and beside the object list
//! (`QUICKPREVIEW_INTERNAL` 46135, see [`crate::windows::quickload`]).

use modtool_features::object_files::find_by_id;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::autoit::autoit_int;
use modtool_features::research::xml_select_values;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, IsWindow, SetForegroundWindow};

use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;
use crate::editors::object_icon::{DEFAULT_BACKDROP, IconContext};
use crate::program::resources::Resources;
use crate::tables;
use crate::ui::form::{ControlSpec, FontSpec, Kind, Lang, Rect, translate};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent};
use crate::ui::text_size::string_size;

const FORM: &str = "F10";
const ARIAL: &str = "Arial";
const WIDTH: i32 = 360;
const MIN_HEIGHT: i32 = 100;
const LINE: i32 = 18;
/// Lines beside the object list end here (`QUICKLABEL` 46451).
const STRIP_BOTTOM: i32 = 590;
/// `$COL_SHADE01`
const NO_RARITY: u32 = 13_484_957;
/// `$ARRRARITIES` (39319) with their colours.
const RARITIES: [(&str, u32); 5] = [
    ("Common", 10_855_845),
    ("Uncommon", 4_548_155),
    ("Rare", 7_637_429),
    ("Epic", 6_765_434),
    ("Legendary", 11_574_828),
];
/// `$ODICTEXPREVERSE`: text ids of the expedition skills.
const SKILLS: [(&str, &str); 24] = [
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

/// One line of `item_dict.txt`: `kind->xpath#description`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    kind: String,
    xpath: String,
    description: String,
}

/// `ITEMFILLDICT` (72666)
pub fn load_properties(resources: &Resources) -> Vec<Property> {
    let bytes = resources
        .res_file("item_dict.txt")
        .and_then(|path| fs::read(path).ok())
        .unwrap_or_default();
    parse_properties(&String::from_utf8_lossy(&bytes))
}

/// A key that stands there twice counts only the first time (dictionary).
fn parse_properties(text: &str) -> Vec<Property> {
    let mut known = HashSet::new();
    text.lines()
        .filter_map(|line| {
            let (key, description) = line.split_once('#').unwrap_or((line, line));
            let (kind, xpath) = key.split_once("->")?;
            known.insert(key).then(|| Property {
                kind: kind.to_owned(),
                xpath: xpath.to_owned(),
                description: description.to_owned(),
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub text: String,
    pub rect: Rect,
    pub bold: bool,
}

/// Everything the preview shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub guid: String,
    pub name: String,
    pub name_height: i32,
    pub rarity: Option<String>,
    /// Behind the name.
    pub color: u32,
    pub labels: Vec<Label>,
    /// Below the last line.
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Window,
    /// Beside the object list, with limited space.
    Strip,
}

/// The place beside the list has no more room.
struct Full;

struct Builder<'a> {
    place: Place,
    texts: &'a GameTexts,
    lang: Lang,
    labels: Vec<Label>,
    x: i32,
    y: i32,
}

impl Builder<'_> {
    fn gt(&self, text: &str) -> String {
        translate(self.lang, text)
    }

    fn put(&mut self, text: String, x: i32, w: i32, mut h: i32, bold: bool) -> Result<(), Full> {
        if self.place == Place::Strip {
            if self.y > STRIP_BOTTOM {
                return Err(Full);
            }
            h = h.min(STRIP_BOTTOM - self.y);
        }
        let rect = Rect::new(x, self.y, w, h);
        self.labels.push(Label { text, rect, bold });
        Ok(())
    }

    /// One line: a description and, to the right, its value.
    fn line(&mut self, text: String, value: Option<String>) -> Result<(), Full> {
        self.wide_line(text, 290, value)
    }

    /// A line whose description is `width` wide.
    fn wide_line(&mut self, text: String, width: i32, value: Option<String>) -> Result<(), Full> {
        self.put(text, self.x, width, LINE, false)?;
        if let Some(value) = value {
            let (width, _) = string_size(&value, 11.0, 200, ARIAL, 160);
            self.put(value, self.x + 332 - width, width, LINE, false)?;
        }
        self.y += LINE;
        Ok(())
    }

    /// Text of several lines, as wide as it needs or `whole` width.
    fn paragraph(&mut self, text: String, whole: bool) -> Result<(), Full> {
        let (width, height) = string_size(&text, 11.0, 200, ARIAL, 344);
        let width = if whole { 344 } else { width };
        self.put(text, self.x, width, height, false)?;
        self.y += height;
        Ok(())
    }

    fn names(&self, guids: &[String]) -> String {
        let names: Vec<String> = guids.iter().map(|id| self.texts.text_for_id(id)).collect();
        names.join(", ")
    }

    fn properties(&mut self, document: &Document, properties: &[Property]) -> Result<(), Full> {
        let read = |property: Option<&Property>| {
            property.and_then(|property| values(document, &property.xpath))
        };
        let mut header: Option<usize> = None;
        let mut header_end = self.y;
        let mut index = 0;
        while let Some(property) = properties.get(index) {
            let found = read(Some(property));
            let second = read(properties.get(index + 1));
            let third = read(properties.get(index + 2));
            let kind = property.kind.as_str();
            index += 1;
            if found.is_none() && kind != "header" {
                continue;
            }
            let found = found.unwrap_or_default();
            let first = found.first().cloned().unwrap_or_default();
            let description = self.gt(&property.description);
            let signed = || {
                let plus = if autoit_int(&first) > 0 { "+" } else { "" };
                format!("{plus}{first}")
            };
            match kind {
                "simple_list" => {
                    let names = self.names(&found);
                    self.paragraph(names, false)?;
                }
                "text" => {
                    if self.place == Place::Window || !first.trim().is_empty() {
                        let value = self.gt(&first);
                        self.line(description, Some(value))?;
                    }
                }
                "txt" => {
                    let value = self.texts.text_for_id(&first);
                    if value != "0" && !value.is_empty() {
                        self.line(description, Some(value))?;
                    }
                }
                "bool" => {
                    if autoit_int(&first) != 0 {
                        self.line(description, None)?;
                    }
                }
                "percent" => self.line(description, Some(signed() + "%"))?,
                "int" => self.line(description, Some(signed()))?,
                "header" => {
                    // A header without lines gives way to the next one.
                    if header_end == self.y
                        && let Some(empty) = header.take()
                    {
                        self.y -= 28;
                        self.labels.truncate(empty);
                    }
                    self.y += 10;
                    if self.place == Place::Strip && self.y >= 560 {
                        return Err(Full);
                    }
                    header = Some(self.labels.len());
                    self.put(description, self.x, 290, LINE, true)?;
                    self.y += LINE;
                    header_end = self.y;
                }
                "end" => {
                    if header_end == self.y
                        && let Some(empty) = header
                    {
                        self.labels.truncate(empty);
                        if self.place == Place::Strip {
                            header = None;
                        }
                    }
                }
                "expedition" => {
                    index += 2;
                    if autoit_int(&first) != 0 {
                        let morale = self.gt("Base Morale");
                        self.wide_line(morale, 180, Some(first))?;
                    }
                    let skills = second.unwrap_or_default();
                    for (skill, amount) in skills.iter().zip(third.unwrap_or_default()) {
                        let name = match SKILLS.iter().find(|(key, _)| key == skill) {
                            Some((_, id)) => self.texts.text_for_id(id),
                            None => format!("<<{skill}>>"),
                        };
                        self.line(name, Some(amount))?;
                    }
                }
                "addgoods" => {
                    index += 2;
                    let cycles = second.unwrap_or_default();
                    let amounts = third.unwrap_or_default();
                    for ((good, cycle), amount) in found.iter().zip(cycles).zip(amounts) {
                        let name = self.texts.text_for_id(good);
                        self.line(name, Some(format!("({cycle}/{amount})")))?;
                    }
                }
                "replace" => {
                    index += 1;
                    if let Some(new) = second {
                        let lines: Vec<String> = found
                            .iter()
                            .zip(new)
                            .map(|(old, new)| {
                                let old = self.texts.text_for_id(old);
                                format!("{old} => {}", self.texts.text_for_id(&new))
                            })
                            .collect();
                        self.paragraph(lines.join("\r\n"), false)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn values(document: &Document, xpath: &str) -> Option<Vec<String>> {
    xml_select_values(document, xpath).ok().flatten()
}

/// The slot an item belongs to.
fn allocation(document: &Document) -> Option<String> {
    let first = |xpath| values(document, xpath)?.into_iter().next();
    if let Some(allocation) = first("//Item/Allocation").filter(|text| !text.is_empty()) {
        return Some(allocation);
    }
    let slot = match first("//Asset/Template")?.as_str() {
        "ItemSpecialAction" | "ShipSpecialist" | "VehicleItem" => "Ship",
        "GuildhouseItem" => "Guildhouse",
        "HarborOfficeItem" => "HarborOffice",
        "TownhallItem" => "Townhall",
        "CultureItem" => "Zoo",
        _ => return None,
    };
    Some(slot.to_owned())
}

/// `None` when `document` holds no object.
pub fn build(
    document: &Document,
    properties: &[Property],
    texts: &GameTexts,
    lang: Lang,
    place: Place,
) -> Option<Preview> {
    let first = |xpath| values(document, xpath)?.into_iter().next();
    let guid = first("//Standard/GUID").filter(|guid| !guid.is_empty())?;
    let mut name = texts.text_for_id(&guid);
    if name == guid {
        name = first("//Standard/Name").unwrap_or(name);
    }
    let rarity = first("//Values/Item/Rarity");
    let color = rarity.as_ref().map_or(NO_RARITY, |rarity| {
        let known = RARITIES
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(rarity));
        known.unwrap_or(&RARITIES[0]).1
    });
    let mut builder = Builder {
        place,
        texts,
        lang,
        labels: Vec::new(),
        x: if place == Place::Strip { 20 } else { 8 },
        y: if place == Place::Strip { 138 } else { 128 },
    };
    // `Err` only means that there is no room for more.
    let _ = (|| {
        if let Some(allocation) = allocation(document) {
            let text = format!("{} {}", builder.gt("Equipped in"), builder.gt(&allocation));
            builder.put(text, builder.x, 290, 24, true)?;
            builder.y += 24;
        }
        if let Some(targets) = values(document, "//ItemEffect/EffectTargets/Item/GUID") {
            let text = format!("{} {}", builder.gt("Affects"), builder.names(&targets));
            builder.paragraph(text, true)?;
        }
        builder.properties(document, properties)
    })();
    Some(Preview {
        name_height: string_size(&name, 11.0, 800, ARIAL, 284).1,
        guid,
        name,
        rarity,
        color,
        bottom: builder.y,
        labels: builder.labels,
    })
}

/// The file of an object in `_tAll` with the setting for mods.
pub fn object_file(editor_files: &Path, guid: &str) -> Option<PathBuf> {
    let prefer_mods = crate::windows::quickload::memory().prefer_mods;
    find_by_id(&editor_files.join("_tAll"), guid, prefer_mods)
}

pub fn read_document(path: &Path) -> Option<Document> {
    Document::parse_bytes(&fs::read(path).ok()?).ok()
}

/// An object of the loaded data as a document of its own.
pub fn document_of(loaded: &LoadedCatalog, node: NodeId) -> Option<Document> {
    let xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, node).ok()?;
    Document::parse_bytes(xml.as_bytes()).ok()
}

/// `$PROPSGUI`: the preview in a window of its own.
pub struct ItemPreview {
    pub form: NativeForm,
}

impl ItemPreview {
    /// Show the object of `document` at `position`, or at the mouse. The
    /// window gets no focus. `None` when the document holds no object.
    pub fn open(
        parent: HWND,
        icons: &IconContext<'_>,
        document: &Document,
        position: Option<(i32, i32)>,
    ) -> Result<Option<Self>, String> {
        let properties = load_properties(icons.resources);
        let Some(preview) = build(
            document,
            &properties,
            icons.texts,
            icons.lang,
            Place::Window,
        ) else {
            return Ok(None);
        };
        let blank = string_size(" ", 12.0, 800, ARIAL, 344).1;
        let height = (preview.bottom + 24 + blank).max(MIN_HEIGHT);
        let table = tables::form(FORM).ok_or("form F10 is not defined")?;
        let mut window = table.window;
        window.height = height;
        let controls = window_controls(table.controls, &preview, height, icons.lang);
        let position = position.unwrap_or_else(|| {
            let mut mouse = POINT { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut mouse) };
            (mouse.x, mouse.y)
        });
        let owner = Some(parent).filter(|&parent| unsafe { IsWindow(parent) } != 0);
        let form = NativeForm::create(
            &window,
            Box::leak(controls.into_boxed_slice()),
            &[],
            icons.resources,
            icons.lang,
            CreateOptions {
                position: Some(position),
                owner,
                hidden: true,
                ..CreateOptions::default()
            },
        )?;
        icons.set_png(&form, "$PREVICON", &preview.guid, DEFAULT_BACKDROP);
        form.show();
        if let Some(owner) = owner {
            unsafe { SetForegroundWindow(owner) };
        }
        Ok(Some(Self { form }))
    }

    /// Returns `true` once the window is closed.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        const VK_ESCAPE: u32 = 0x1B;
        let own = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } => window == own,
            UiEvent::Key { vk, .. } => vk == VK_ESCAPE,
            _ => false,
        }
    }
}

/// The controls of the form in the size of `preview`, plus its lines.
fn window_controls(
    table: &[ControlSpec],
    preview: &Preview,
    height: i32,
    lang: Lang,
) -> Vec<ControlSpec> {
    let leak = |text: &str| -> &'static str { Box::leak(text.to_owned().into_boxed_str()) };
    let find = |instance: &str| {
        *table
            .iter()
            .find(|spec| spec.instance == instance)
            .unwrap_or_else(|| panic!("{instance} is missing in {FORM}"))
    };
    let mut controls = Vec::new();
    for (instance, rect) in [
        ("F10-I0026", Rect::new(0, 0, WIDTH - 50, 40)),
        ("F10-I0027", Rect::new(0, 40, 4, height - 40)),
        ("F10-I0028", Rect::new(WIDTH - 4, 40, 4, height - 40)),
        ("F10-I0029", Rect::new(0, height - 4, WIDTH, 4)),
        ("F10-I0030", Rect::new(0, height - 16, 16, 16)),
        ("F10-I0031", Rect::new(WIDTH - 16, height - 16, 16, 16)),
        ("F10-I0032", Rect::new(0, 0, 16, 16)),
        ("F10-I0033", Rect::new(WIDTH - 16, 0, 16, 16)),
        ("F10-I0001", Rect::new(8, 44, 64, 64)),
        ("F10-I0002", Rect::new(72, 44, WIDTH - 80, 64)),
    ] {
        let mut control = find(instance);
        control.rect = rect;
        control.bg = if instance == "F10-I0002" {
            preview.color as i32
        } else {
            control.bg
        };
        controls.push(control);
    }
    let rarity = translate(lang, preview.rarity.as_deref().unwrap_or("Common"));
    let second = 48 + preview.name_height;
    for (instance, text, weight, y, h) in [
        (
            "F10-I0003",
            preview.name.as_str(),
            800,
            48,
            preview.name_height,
        ),
        ("F10-I0004", rarity.as_str(), 200, second, 24),
    ] {
        let mut control = find(instance);
        control.text_key = "";
        control.text_en = leak(text);
        control.text_de = control.text_en;
        control.rect = Rect::new(76, y, WIDTH - 84, h);
        control.font = FontSpec::new(11.0, weight, ARIAL);
        control.fg = 0x00FF_FFFF;
        control.bg = preview.color as i32;
        controls.push(control);
    }
    for (index, label) in preview.labels.iter().enumerate() {
        let mut control = find("F10-I0004");
        control.instance = leak(&format!("LINE-{index}"));
        control.kind = Kind::Label;
        control.text_key = "";
        control.text_en = leak(&label.text);
        control.text_de = control.text_en;
        control.rect = label.rect;
        control.font = FontSpec::new(11.0, if label.bold { 800 } else { 200 }, ARIAL);
        control.fg = 0;
        control.bg = -3;
        controls.push(control);
    }
    controls.push(find("F10-I0034"));
    controls
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROPERTIES: &str = "header->//1#Empty\n\
        header->//2#Effects\n\
        percent->//Factory/Productivity#Productivity\n\
        int->//Factory/Workforce#Workforce\n\
        bool->//Factory/Electric#Needs no power\n\
        text->//Factory/Note#Note\n\
        end->//Factory#end\n\
        header->//3#Expedition\n\
        expedition->//Expedition/Morale#x\n\
        expedition->//Expedition/Skill#x\n\
        expedition->//Expedition/Amount#x\n\
        addgoods->//Extra/Product#x\n\
        addgoods->//Extra/Cycle#x\n\
        addgoods->//Extra/Amount#x\n\
        replace->//Replace/Old#x\n\
        replace->//Replace/New#x\n\
        header->//4#Twice\n\
        percent->//Factory/Productivity#Not again\n\
        end->//Replace#end\n";
    const ITEM: &str = "<ModOps><Asset><Template>GuildhouseItem</Template><Values>\
        <Standard><GUID>190001</GUID></Standard><Item><Rarity>Rare</Rarity></Item>\
        <ItemEffect><EffectTargets><Item><GUID>1</GUID></Item><Item><GUID>2</GUID></Item></EffectTargets></ItemEffect>\
        <Factory><Productivity>20</Productivity><Workforce>-10</Workforce><Electric>1</Electric><Note></Note></Factory>\
        <Expedition><Morale>5</Morale><Skill>Faith</Skill><Amount>30</Amount></Expedition>\
        <Extra><Product>2</Product><Cycle>3</Cycle><Amount>1</Amount></Extra>\
        <Replace><Old>1</Old><New>2</New></Replace>\
        </Values></Asset></ModOps>";

    fn texts() -> GameTexts {
        let texts = GameTexts::default();
        for (id, text) in [
            ("1", "Fish"),
            ("2", "Wood"),
            ("3925", "Faith"),
            ("190001", "Monk"),
        ] {
            texts.insert(id, text);
        }
        texts
    }

    fn preview(xml: &str, properties: &str, place: Place) -> Preview {
        let document = Document::parse_bytes(xml.as_bytes()).expect("xml");
        let properties = parse_properties(properties);
        build(&document, &properties, &texts(), Lang::English, place).expect("preview")
    }

    #[test]
    fn an_item_lists_what_it_does() {
        let preview = preview(ITEM, PROPERTIES, Place::Strip);
        let texts: Vec<&str> = preview
            .labels
            .iter()
            .map(|label| label.text.as_str())
            .collect();
        let expected = [
            "Equipped in Guildhouse",
            "Affects Fish, Wood",
            "Effects",
            "Productivity",
            "+20%",
            "Workforce",
            "-10",
            "Needs no power",
            "Expedition",
            "Base Morale",
            "5",
            "Faith",
            "30",
            "Wood",
            "(3/1)",
            "Fish => Wood",
        ];
        assert_eq!(texts, expected);
        assert_eq!(preview.name, "Monk");
        assert_eq!(preview.color, 7_637_429);
        assert_eq!(preview.labels[0].rect, Rect::new(20, 138, 290, 24));
        let value = preview.labels[4].rect;
        assert_eq!(value.x + value.w, 352, "values end at the right edge");
    }

    #[test]
    fn the_strip_ends_at_its_bottom() {
        let many: String = (0..60)
            .map(|n| format!("int->//Factory/W{n}#Workforce\n"))
            .collect();
        let values: String = (0..60).map(|n| format!("<W{n}>5</W{n}>")).collect();
        let item = ITEM.replace("<Factory>", &format!("<Factory>{values}"));
        let strip = preview(&item, &many, Place::Strip);
        let last = strip.labels.last().expect("labels").rect;
        assert!(last.y <= STRIP_BOTTOM && last.y + last.h <= STRIP_BOTTOM);
        let window = preview(&item, &many, Place::Window);
        assert_eq!(window.labels.len(), 2 + 2 * 60);
    }

    #[test]
    fn objects_without_rarity_have_the_plain_colour() {
        let xml = "<Asset><Template>Product</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset>";
        let preview = preview(xml, "", Place::Window);
        assert_eq!((preview.color, preview.labels.len()), (NO_RARITY, 0));
        let document = Document::parse_bytes(b"<Assets/>").expect("xml");
        let none = build(&document, &[], &texts(), Lang::English, Place::Window);
        assert_eq!(none, None);
    }

    #[test]
    fn the_window_closes_with_escape() {
        let document = Document::parse_bytes(ITEM.as_bytes()).expect("xml");
        let (resources, texts) = (Resources::default(), texts());
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let parent = std::ptr::null_mut();
        let window = ItemPreview::open(parent, &icons, &document, Some((30, 40)));
        let mut window = window.expect("window").expect("object");
        let own = window.form.hwnd as isize;
        let key = |vk| UiEvent::Key {
            vk,
            ctrl: false,
            window: own,
        };
        assert!(!window.handle_event(key(0x41)) && window.handle_event(key(0x1B)));
        assert!(!window.handle_event(UiEvent::Close { window: 1 }));
        assert!(window.handle_event(UiEvent::Close { window: own }));
        let empty = Document::parse_bytes(b"<Assets/>").expect("xml");
        let none = ItemPreview::open(parent, &icons, &empty, None).expect("window");
        assert!(none.is_none());
    }
}
