//! `GETSESSIONNAME` (77987): name, region, traders, key and map of a session
//! that is added to the World Map.

use modtool_features::worldmap::{
    DEFAULT_SESSION_KEY, NewSessionDialog, NewSessionSelection, SessionNameCatalog, SessionRegion,
    WorldMapLayout,
};
use windows_sys::Win32::Foundation::HWND;

use crate::program::resources::Resources;
use crate::ui::control_table::{Table, bookman, popup};
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_BACKCOLOR, COL_GREEN, COL_RED, Kind, Lang, Rect, translate};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent};
use crate::ui::tool_dialog::{LVN_ITEMCHANGED, NM_CLICK, ToolDialog, run_blocking};

const SIZE: (i32, i32) = (600, 424);
const LIST: &str = "$LLAYOUT";
const PICTURE: &str = "$PLAYOUT";
const REGIONS: [(&str, &str, SessionRegion); 4] = [
    ("$RADIOOLDWORLD", "Moderate", SessionRegion::Moderate),
    ("$RADIONEWWORLD", "Colony01", SessionRegion::Colony01),
    ("$RADIOARCTIC", "Arctic", SessionRegion::Arctic),
    ("$RADIOAFRICA", "Africa", SessionRegion::Africa),
];
const TRADERS: [(&str, &str); 6] = [
    ("$TRADER[0]", "Blake"),
    ("$TRADER[1]", "Eli"),
    ("$TRADER[2]", "Kahina"),
    ("$TRADER[3]", "Nate"),
    ("$TRADER[4]", "Harlow"),
    ("$TRADER[5]", "Sarmento"),
];

struct SessionWindow<'a> {
    form: NativeForm,
    resources: &'a Resources,
    layout: &'a WorldMapLayout,
    names: SessionNameCatalog,
    /// Names that are in use.
    existing: &'a [String],
    model: NewSessionDialog,
    result: Option<NewSessionSelection>,
}

/// Different for each call.
fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |elapsed| elapsed.as_nanos() as u64)
}

pub fn ask_new_session(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    layout: &WorldMapLayout,
    region: SessionRegion,
    existing: &[String],
) -> Option<NewSessionSelection> {
    match SessionWindow::open(lang, resources, layout, region, existing) {
        Ok(window) => run_blocking(window, parent, ModalDesaturation::block(parent)).result,
        Err(error) => {
            crate::ui::native::message_box(parent, &error, "ModTool", 0x10);
            None
        }
    }
}

impl<'a> SessionWindow<'a> {
    fn open(
        lang: Lang,
        resources: &'a Resources,
        layout: &'a WorldMapLayout,
        region: SessionRegion,
        existing: &'a [String],
    ) -> Result<Self, String> {
        let names = SessionNameCatalog::load(layout);
        let model = NewSessionDialog::new(layout, &names, "", "", region, existing, seed())
            .map_err(|error| error.to_string())?;
        let mut table = Table::new("GETSESSIONNAME", 77987);
        table.frame(SIZE.0, SIZE.1);
        let font = bookman(11.0, 400);
        let info = translate(lang, "New session name:");
        table.text(Kind::Label, "", &info, Rect::new(16, 16, 268, 24), font);
        let rect = Rect::new(16, 36, 240, 24);
        table.text(Kind::Input, "$INPUT", &model.name, rect, bookman(11.0, 800));
        table.picture_button("$RANDNAME", "", Rect::new(260, 36, 24, 24), "bt_dice.bmp");
        for (index, (var, text, _)) in REGIONS.into_iter().enumerate() {
            let (x, y) = ([16, 157][index % 2], 70 + 24 * (index as i32 / 2));
            let radio = table.add(Kind::Radio, var, text, Rect::new(x, y, 134, 24), font);
            if index == 3 {
                radio.bg = COL_RED as i32;
            }
        }
        for (index, (var, name)) in TRADERS.into_iter().enumerate() {
            let rect = Rect::new(16 + 94 * index as i32, 310, 94, 24);
            table.text(Kind::Checkbox, var, name, rect, font);
        }
        let background = COL_BACKCOLOR as i32;
        let rect = Rect::new(16, 340, 150, 24);
        table
            .add(Kind::Label, "", "Keyboard shortcut", rect, font)
            .bg = background;
        let rect = Rect::new(170, 340, 134, 24);
        table
            .text(Kind::Input, "$DEFAULTKEY", DEFAULT_SESSION_KEY, rect, font)
            .bg = background;
        let rect = Rect::new(16, 130, 268, 174);
        table.text(Kind::ListView, LIST, "Layout", rect, font).bg = background;
        table.picture_button(PICTURE, "", Rect::new(316, 36, 268, 268), "bt_empty.bmp");
        for (var, text, x, color) in [
            ("$_OK", "OK", 353, COL_GREEN),
            ("$_NO", "Cancel", 459, COL_RED),
        ] {
            let rect = Rect::new(x, SIZE.1 - 40, 68, 24);
            table.text(Kind::Button, var, text, rect, font).bg = color as i32;
        }
        let options = CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        };
        let window = popup("GETSESSIONNAME", 77987, SIZE, true);
        let form = NativeForm::create(&window, table.leak(), &[], resources, lang, options)?;
        form.listview_set_column_width(LIST, 0, 300);
        let mut window = Self {
            form,
            resources,
            layout,
            names,
            existing,
            model,
            result: None,
        };
        window.show_region();
        Ok(window)
    }

    /// `NEWSESSIONFILL` (77867): the maps of the region.
    fn show_region(&mut self) {
        for (var, _, region) in REGIONS {
            self.form.set_checked(var, region == self.model.region);
        }
        self.form.listview_clear(LIST);
        for name in &self.model.layouts {
            self.form.listview_add_row(LIST, std::slice::from_ref(name));
        }
        if !self.model.layouts.is_empty() {
            self.form.listview_select(LIST, 0);
            self.choose_layout(0);
        }
    }

    fn choose_layout(&mut self, row: usize) {
        let name = self.form.listview_cell(LIST, row, 0);
        if name.is_empty() || self.model.selected_layout.as_ref() == Some(&name) {
            return;
        }
        let Ok(preview) = self.model.choose_layout(self.layout, &name) else {
            return;
        };
        self.form.set_text("$INPUT", &name);
        if let (true, Some(folder), Some(file)) = (
            preview.png.is_file(),
            preview.png.parent(),
            preview.png.file_name().and_then(|name| name.to_str()),
        ) {
            let pictures = Resources::discover(None, Some(folder), None, None, None);
            self.form.set_image(PICTURE, &pictures, file);
        } else {
            self.form.set_image(PICTURE, self.resources, "bt_empty.bmp");
        }
    }

    fn click(&mut self, var: &str) -> bool {
        if let Some((_, _, region)) = REGIONS.into_iter().find(|(radio, ..)| *radio == var) {
            if region != self.model.region && self.model.set_region(self.layout, region).is_ok() {
                self.show_region();
            }
            return false;
        }
        match var {
            "$RANDNAME" => {
                self.model.randomize(&self.names, self.existing, seed());
                self.form.set_text("$INPUT", &self.model.name);
                false
            }
            "$_OK" => self.accept(),
            "$_NO" => true,
            _ => false,
        }
    }

    fn accept(&mut self) -> bool {
        self.model.name = self.form.text("$INPUT");
        if self.model.name.is_empty() {
            return false;
        }
        self.model.keyboard_shortcut = self.form.text("$DEFAULTKEY");
        self.model.traders = TRADERS.map(|(var, _)| self.form.is_checked(var));
        self.result = Some(self.model.selection());
        true
    }
}

impl ToolDialog for SessionWindow<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } => true,
            UiEvent::Notify { id, code, .. } if self.form.var_by_control_id(id) == Some(LIST) => {
                if matches!(code, NM_CLICK | LVN_ITEMCHANGED)
                    && let Some(&row) = self.form.listview_selected_rows(LIST).first()
                {
                    self.choose_layout(row);
                }
                false
            }
            UiEvent::Command { id, code: 0, .. } => match self.form.var_by_control_id(id) {
                Some(var) => self.click(var),
                None => false,
            },
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_drive::Drive;

    #[test]
    fn a_map_gives_the_session_its_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        let layout = WorldMapLayout::new("", dir.path());
        for (region, map) in [
            ("Moderate", "Old"),
            ("Moderate", "Second"),
            ("Arctic", "Ice"),
        ] {
            let folder = dir.path().join("res").join("Sessions").join(region);
            std::fs::create_dir_all(&folder).expect("folder");
            for extension in ["a7t", "a7te", "a7tinfo"] {
                std::fs::write(folder.join(map).with_extension(extension), "").expect("map");
            }
        }
        let resources = Resources::default();
        let region = SessionRegion::Moderate;
        let mut window =
            SessionWindow::open(Lang::English, &resources, &layout, region, &[]).expect("window");
        assert_eq!(window.form.text("$INPUT"), "Old");
        assert!(!window.click_row(LIST, 1));
        assert_eq!(window.form.text("$INPUT"), "Second");
        assert!(!window.click_on("$RANDNAME"));
        assert_ne!(window.form.text("$INPUT"), "Second");
        for (radio, count) in [
            ("$RADIONEWWORLD", 0),
            ("$RADIOAFRICA", 0),
            ("$RADIOOLDWORLD", 2),
            ("$RADIOARCTIC", 1),
        ] {
            assert!(!window.click_on(radio));
            assert_eq!(window.form.listview_count(LIST), count, "{radio}");
        }
        assert_eq!(window.form.text("$INPUT"), "Ice");
        window.form.set_checked("$TRADER[1]", true);
        window.form.set_text("$INPUT", "");
        assert!(!window.click_on("$_OK"), "a name is needed");
        window.form.set_text("$INPUT", "My session");
        window.form.set_text("$DEFAULTKEY", "Keypad 8");
        assert!(window.click_on("$_NO") && window.close_window());
        assert!(window.result.is_none());
        assert!(window.click_on("$_OK"));
        let result = window.result.expect("result");
        assert_eq!(result.name, "My session");
        assert_eq!(result.region, SessionRegion::Arctic);
        assert_eq!(result.layout.as_deref(), Some("Ice"));
        assert_eq!(result.keyboard_shortcut, "Keypad 8");
        assert_eq!(result.traders, [false, true, false, false, false, false]);
    }
}
