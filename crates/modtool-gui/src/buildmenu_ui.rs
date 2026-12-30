//! What the build-menu windows share, and the build-menu viewer
//! `CREATEBUILDMENUGUI` (78249–78535, form F63). The windows for the user's
//! own menus and production chains are in [`crate::custommenu_ui`].

use std::collections::VecDeque;

use modtool_anno::splitter::serialize_asset_xml;
use modtool_features::buildmenu::{
    self, AssetFiles, BuildMenuLayout, CONSTRUCTION_MENU_ID, CustomAssetKind, IconTable,
    InsertMode,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetWindowLongPtrW, PostQuitMessage, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, WM_GETFONT, WM_SETFONT,
};

use crate::form::translate;
use crate::form_data_extra;
use crate::infomsg_ui::InfoMsgOptions;
use crate::iteminfo_ui::resolve_icon_path;
use crate::loader::LoadedCatalog;
use crate::menu_panel::{
    HOST_MENU_FILTER, HoldScroll, HoldStep, add_custom_names, is_mod, menu_entries, menu_layout,
    mode_label, mode_picture, object_tip,
};
use crate::native::{
    CreateOptions, ModalParentGuard, NativeForm, UiEvent, pump_modal_messages, test_popup_ms,
};
use crate::object_icon::{IconContext, MOD_BACKDROP};
use crate::product::{GuidAllocator, free_guid_with_extra};
use crate::quickload::{QuickRequest, quick_load};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// `$COL_BACKCOLOR`, `$COL_GREEN`, `$COL_BLUE`
pub(crate) const COLOR_BACK: u32 = 14_340_007;
pub(crate) const COLOR_GREEN: u32 = 65_280;
pub(crate) const COLOR_BLUE: u32 = 16_711_680;

pub(crate) const NM_CLICK: u32 = (-2i32) as u32;
pub(crate) const LVN_ITEMCHANGED: u32 = (-101i32) as u32;

// ---------------------------------------------------------------------------
// Data
// ---------------------------------------------------------------------------

/// Names, icons, GUIDs and object files for the build-menu windows.
pub struct BuildMenuContext<'a> {
    pub objects: IconContext<'a>,
    loaded: &'a LoadedCatalog,
    allocator: Option<&'a GuidAllocator>,
    pub layout: BuildMenuLayout,
    assets: AssetFiles,
    /// Names and icons given in these windows.
    names: GameTexts,
    pub(crate) icons: IconTable,
    given: Vec<u32>,
}

impl<'a> BuildMenuContext<'a> {
    /// `None` while the game's objects are still being read.
    pub fn new(objects: IconContext<'a>, allocator: Option<&'a GuidAllocator>) -> Option<Self> {
        let layout = menu_layout(objects.resources);
        let mut names = GameTexts::default();
        add_custom_names(&mut names, &layout, objects.lang);
        let given = CustomAssetKind::ALL
            .iter()
            .filter_map(|kind| buildmenu::custom_assets(&layout, *kind).ok())
            .flatten()
            .filter_map(|entry| entry.guid.parse().ok())
            .collect();
        Some(Self {
            loaded: objects.loaded?,
            allocator,
            assets: AssetFiles::new([layout.menu_mods_dir(), layout.chain_mods_dir()])
                .with_prefer_mods(true),
            layout,
            names,
            icons: IconTable::new(),
            given,
            objects,
        })
    }

    /// `TEXTFORID`
    pub fn text(&self, guid: &str) -> String {
        if self.names.contains(guid) {
            self.names.text_for_id(guid)
        } else {
            self.objects.texts.text_for_id(guid)
        }
    }

    /// `ICONFORID`: an `IconFilename` or a file; empty without one.
    pub fn icon(&self, guid: &str) -> String {
        self.icons
            .raw(guid)
            .map(str::to_owned)
            .or_else(|| self.objects.icon_name(guid))
            .or_else(|| self.assets.icon_filename(guid).ok().flatten())
            .unwrap_or_default()
    }

    /// Give a new object its name and icon (`$ODICTIONARY`, `$ODICTICONS`).
    pub fn set_object(&mut self, guid: &str, name: &str, icon: &str) {
        self.names.insert(guid, name);
        // The file is needed for the copy in the mod.
        let file = resolve_icon_path(self.objects.resources, icon)
            .map_or_else(|| icon.to_owned(), |file| file.to_string_lossy().into_owned());
        self.icons.insert(guid, file);
    }

    /// `GETFREEGUID` (57401)
    pub fn next_guid(&mut self) -> String {
        let guid = free_guid_with_extra(self.loaded, self.allocator, &self.given);
        self.given.extend(guid.parse::<u32>());
        guid
    }

    /// The object files, with `guid` in them if the game or a mod has it.
    pub fn object(&mut self, guid: &str) -> &AssetFiles {
        if self.assets.resolve(guid).is_none()
            && let Some(node) = self.loaded.index.node_by_guid(guid)
            && let Ok(asset) = serialize_asset_xml(&self.loaded.document, node)
        {
            self.assets.insert_object(guid, asset);
        }
        &self.assets
    }

    fn template(&self, guid: &str) -> String {
        crate::menu_panel::template_of(&self.objects, guid)
    }

    fn set_icon(&self, form: &NativeForm, var: &str, guid: &str, backdrop: &str) {
        let icon = if guid.is_empty() {
            String::new()
        } else {
            self.icon(guid)
        };
        self.objects.set_icon_file(form, var, &icon, backdrop);
    }
}

/// Create the extra form `id` in the middle of the editor, still hidden.
pub(crate) fn create_form(
    id: &str,
    parent: HWND,
    objects: &IconContext<'_>,
) -> Result<NativeForm, String> {
    let spec = form_data_extra::form(id).ok_or_else(|| format!("{id} form is missing"))?;
    let window = &spec.window;
    NativeForm::create(
        window,
        spec.controls,
        spec.menus,
        objects.resources,
        objects.lang,
        CreateOptions {
            owner: Some(parent),
            hidden: true,
            owner_offset: Some(((1600 - window.width) / 2, (692 - window.height) / 2)),
            ..Default::default()
        },
    )
}

// ---------------------------------------------------------------------------
// Modal windows
// ---------------------------------------------------------------------------

/// Answers given in advance to the questions of a window (tests).
#[derive(Default)]
pub struct Answers(VecDeque<Option<String>>);

impl Answers {
    /// `None` cancels the question.
    pub fn push(&mut self, answer: Option<&str>) {
        self.0.push_back(answer.map(str::to_owned));
    }

    pub(crate) fn or_ask(&mut self, ask: impl FnOnce() -> Option<String>) -> Option<String> {
        self.0.pop_front().unwrap_or_else(ask)
    }

    /// `QUICKLOAD`; a prepared answer holds the GUIDs separated by `;`.
    pub(crate) fn pick(
        &mut self,
        parent: HWND,
        objects: &IconContext<'_>,
        request: &QuickRequest<'_>,
    ) -> Vec<String> {
        match self.0.pop_front() {
            Some(answer) => answer
                .iter()
                .flat_map(|guids| guids.split(';'))
                .map(str::to_owned)
                .collect(),
            None => quick_load(
                parent,
                objects.lang,
                objects.resources,
                objects.loaded,
                objects.texts,
                request,
            ),
        }
    }
}

/// A window that is used until it is closed.
pub(crate) trait ModalWindow {
    fn form(&self) -> &NativeForm;
    fn finished(&self) -> bool;
    fn handle_event(&mut self, event: UiEvent);
    /// Called on every turn of the loop, for held mouse buttons.
    fn poll(&mut self);
}

/// Show `window` in front of `parent` and wait until it is finished. Esc and
/// Alt+F4 do nothing, like in the original's loops.
pub(crate) fn run_modal(window: &mut impl ModalWindow, parent: HWND) {
    let guard = ModalParentGuard::disable(parent);
    window.form().show();
    window.form().foreground();
    while !window.finished() && window.form().is_alive() {
        let (keep_going, events) = pump_modal_messages(window.form().hwnd, &[], 15);
        for event in events {
            window.handle_event(event);
            if window.finished() {
                break;
            }
        }
        if !keep_going {
            unsafe { PostQuitMessage(0) };
            break;
        }
        window.poll();
    }
    // The parent has to be enabled before this window disappears.
    drop(guard);
    window.form().hide();
    unsafe { SetForegroundWindow(parent) };
}

/// `SHOWINFOMSG($HEADER, $TEXT, $CLOSE, $COLOR)`; 0 ms waits for OK.
pub(crate) fn show_message(
    parent: HWND,
    resources: &Resources,
    header: &str,
    text: &str,
    ms: u32,
    color: u32,
) {
    let options = InfoMsgOptions {
        header: header.to_owned(),
        text: text.to_owned(),
        close_ms: match ms {
            0 => test_popup_ms().unwrap_or(0),
            _ => ms,
        },
        color,
        parent: Some(parent),
        ..Default::default()
    };
    crate::dialogs::run_info_msg(parent, &options, resources);
}

// ---------------------------------------------------------------------------
// Build-menu viewer
// ---------------------------------------------------------------------------

/// `$BMBUTTONS[0]`
const BUTTONS: usize = 18;
/// The menu shown first (78264).
const FIRST_MENU: &str = "500945";
const EMPTY_BUTTON: &str = "bt_empty_default.bmp";
const LISTS: [&str; 2] = ["$BMLIST1", "$BMLIST2"];
/// Region buttons and their names in the construction menu asset.
const REGIONS: [(&str, &str); 4] = [
    ("$BMMODERATE", "Moderate"),
    ("$BMCOLONY01", "Colony01"),
    ("$BMARCTIC", "Arctic"),
    ("$BMAFRICA", "Africa"),
];

/// `CREATEBUILDMENUGUI`: look through every build menu and see where the
/// edited object would go.
pub struct BuildMenuWindow<'a> {
    pub form: NativeForm,
    context: BuildMenuContext<'a>,
    /// `$CURSELMENU`
    menu: String,
    /// `$BMMENU`
    entries: Vec<String>,
    /// `$BMSTART`
    start: usize,
    /// `$IMODE`
    mode: InsertMode,
    /// `$BMLASTBUTTON`, 0 = none
    button: usize,
    /// `$BMBOTTOMOBJECT`
    object: String,
    hold: HoldScroll,
    /// Bold and normal font of the region buttons.
    fonts: [isize; 2],
    pub answers: Answers,
    finished: bool,
}

impl<'a> BuildMenuWindow<'a> {
    /// `None` without the construction menu asset (78258).
    pub fn open(
        mut context: BuildMenuContext<'a>,
        parent: HWND,
        object: &str,
    ) -> Result<Option<Self>, String> {
        let menu = context.object(CONSTRUCTION_MENU_ID);
        if !matches!(menu.template(CONSTRUCTION_MENU_ID), Ok(Some(_))) {
            return Ok(None);
        }
        let form = create_form("F63", parent, &context.objects)?;
        let font = |var| {
            form.hwnd_by_var(var)
                .map_or(0, |hwnd| unsafe { SendMessageW(hwnd, WM_GETFONT, 0, 0) })
        };
        let fonts = [font("$BMMODERATE"), font("$BMAFRICA")];
        let mut window = Self {
            form,
            context,
            menu: String::new(),
            entries: Vec::new(),
            start: 0,
            mode: InsertMode::After,
            button: 0,
            object: String::new(),
            hold: HoldScroll::default(),
            fonts,
            answers: Answers::default(),
            finished: false,
        };
        window.show_menu(FIRST_MENU);
        window.fill_lists("Moderate");
        window.set_object(object);
        window.draw_mode();
        Ok(Some(window))
    }

    pub fn menu(&self) -> &str {
        &self.menu
    }

    pub fn start(&self) -> usize {
        self.start
    }

    /// `BMLOAD` (78205) and `BMUPDATE`; objects without a name are left out.
    fn show_menu(&mut self, menu: &str) {
        self.menu = menu.to_owned();
        self.entries = menu_entries(&self.context.objects, menu);
        self.entries.retain(|guid| self.context.text(guid) != *guid);
        self.start = 0;
        if !self.entries.is_empty() {
            self.form.set_text("$BMMENULABEL", &self.context.text(menu));
        }
        self.draw(false);
        self.refresh_label();
    }

    /// `BMUPDATE` (78156). `quick` only changes the pictures.
    fn draw(&self, quick: bool) {
        for slot in 0..BUTTONS {
            let button = format!("$BMBUTTONS[{}]", slot + 1);
            let marker = format!("$BMTOPMARKERS[{}]", slot + 1);
            let entry = self.entries.get(self.start + slot);
            let guid = entry.map_or("", String::as_str);
            let backdrop = if is_mod(guid) { MOD_BACKDROP } else { EMPTY_BUTTON };
            self.form.set_text(&button, guid);
            self.context.set_icon(&self.form, &button, guid, backdrop);
            if quick && entry.is_some() {
                continue;
            }
            let (tip, picture) = match entry {
                Some(guid) => {
                    let template = self.context.template(guid);
                    let picture = match template.as_str() {
                        "ProductionChain" => "bt_prodchain.bmp",
                        "ConstructionCategory" => "bt_buildmenu.bmp",
                        _ => "",
                    };
                    (object_tip(&self.context.text(guid), &template, guid), picture)
                }
                None => (String::new(), ""),
            };
            self.form.update_tip(&button, &tip);
            if !picture.is_empty() {
                let resources = self.context.objects.resources;
                self.form.set_image(&marker, resources, picture);
            }
            self.form.set_visible_var(&marker, !picture.is_empty());
        }
    }

    /// `BMSCROLL` (78229)
    fn scroll(&mut self, step: isize, quick: bool) {
        let last = self.entries.len().saturating_sub(BUTTONS - 1);
        self.start = self.start.saturating_add_signed(step).min(last);
        self.draw(quick);
        if !quick {
            self.refresh_label();
        }
    }

    /// The region's menus (78446–78517). A list without entries for the
    /// region keeps its rows.
    fn fill_lists(&self, region: &str) {
        let assets = &self.context.assets;
        let Ok(menus) = buildmenu::load_region_menu_categories(assets, region) else {
            return;
        };
        for (list, guids) in LISTS.iter().zip([menus.tiers, menus.building_categories]) {
            if guids.is_empty() {
                continue;
            }
            self.form.listview_clear(list);
            for guid in guids {
                let name = self.context.text(&guid);
                if name != guid {
                    self.form.listview_add_row(list, &[name, guid]);
                }
            }
            self.form.listview_set_column_width(list, 0, 150);
            self.form.listview_set_column_width(list, 1, 100);
        }
        for (var, name) in REGIONS {
            if let Some(hwnd) = self.form.hwnd_by_var(var) {
                let font = self.fonts[usize::from(name != region)];
                unsafe { SendMessageW(hwnd, WM_SETFONT, font as usize, 1) };
            }
        }
    }

    /// The row chosen in `list` (`CHECKLISTHIT`, 78345).
    fn row_chosen(&mut self, list: &str) {
        let Some(row) = self.form.listview_selected(list) else {
            return;
        };
        let menu = self.form.listview_cell(list, row, 1);
        if menu != self.menu || self.start != 0 {
            self.show_menu(&menu);
        }
    }

    fn set_object(&mut self, guid: &str) {
        self.object = guid.to_owned();
        self.form.set_text("$BMBOTTOMOBJECT", guid);
        self.context
            .set_icon(&self.form, "$BMBOTTOMOBJECT", guid, EMPTY_BUTTON);
        self.refresh_label();
    }

    fn draw_mode(&self) {
        let picture = mode_picture(self.mode);
        self.context
            .objects
            .set_res_png(&self.form, "$BMTOGGLE", picture);
    }

    /// Move marker, object and label to the clicked button (78410, 78518).
    fn place(&self) {
        let Some(index) = self.button.checked_sub(1) else {
            return;
        };
        let shift = match self.mode {
            InsertMode::Before => -25,
            InsertMode::After => 25,
            InsertMode::Replace => 0,
        };
        let x = 42 + shift + index as i32 * 50;
        // The label is right of the first buttons and left of the others.
        let (label_x, style) = if self.button < 8 { (x + 60, 0) } else { (x - 240, 2) };
        if let Some(label) = self.form.hwnd_by_var("$BMBOTTOMLABEL") {
            unsafe {
                let old = GetWindowLongPtrW(label, GWL_STYLE);
                SetWindowLongPtrW(label, GWL_STYLE, (old & !0x1F) | style);
                InvalidateRect(label, std::ptr::null(), 1);
            }
            self.form.set_rect(label, label_x, 158, 230, 60);
        }
        for (var, y, width, height) in [
            ("$BMBOTTOMMARKER", 138, 48, 27),
            ("$BMBOTTOMOBJECT", 166, 48, 48),
        ] {
            if let Some(hwnd) = self.form.hwnd_by_var(var) {
                self.form.set_rect(hwnd, x, y, width, height);
            }
        }
    }

    /// `BMREFRESHLABEL` (78536)
    fn refresh_label(&self) {
        let Some(slot) = self.button.checked_sub(1) else {
            return;
        };
        let lang = self.context.objects.lang;
        let gt = |text: &str| translate(lang, text);
        let selected = self
            .entries
            .get(self.start + slot)
            .map(|guid| self.context.text(guid))
            .unwrap_or_default();
        let object = self.context.text(&self.object);
        let menu = format!("{}{}", gt(" in menu "), self.context.text(&self.menu));
        let text = if self.mode == InsertMode::Replace {
            format!("{} {selected}{menu} {} {object}", gt("Replace"), gt("with"))
        } else {
            let mode = mode_label(self.mode, lang);
            format!("{} {object} {mode} {selected}{menu}", gt("Insert"))
        };
        self.form.set_text("$BMBOTTOMLABEL", &text);
    }

    pub fn click(&mut self, var: &str) {
        if let Some((_, region)) = REGIONS.iter().find(|(button, _)| *button == var) {
            self.fill_lists(region);
            self.form.listview_select(LISTS[0], 0);
            self.row_chosen(LISTS[0]);
            return;
        }
        if let Some(number) = var
            .strip_prefix("$BMBUTTONS[")
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|number| number.parse().ok())
        {
            self.button = number;
            self.place();
            self.refresh_label();
            return;
        }
        match var {
            "$BMLEFTARR" | "$BMRIGHTARR" => {
                let step = if var == "$BMLEFTARR" { -1 } else { 1 };
                let held = self.hold.press(step);
                self.scroll(step, held);
            }
            "$BMTOGGLE" => {
                self.mode = self.mode.next();
                self.draw_mode();
                self.place();
                self.refresh_label();
            }
            "$BMLOAD" => {
                let request = QuickRequest::new(HOST_MENU_FILTER, 4);
                if let Some(menu) = self.pick(&request) {
                    self.show_menu(&menu);
                }
            }
            "$BMBOTTOMOBJECT" => {
                let filter = "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lProdChainAll;_lProdChainMODs";
                if let Some(object) = self.pick(&QuickRequest::new(filter, 2)) {
                    self.set_object(&object);
                }
            }
            "$BMCLOSE" => self.finished = true,
            _ => {}
        }
    }

    fn pick(&mut self, request: &QuickRequest<'_>) -> Option<String> {
        self.answers
            .pick(self.form.hwnd, &self.context.objects, request)
            .into_iter()
            .next()
    }
}

impl ModalWindow for BuildMenuWindow<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn finished(&self) -> bool {
        self.finished
    }

    fn handle_event(&mut self, event: UiEvent) {
        if event.window() != self.form.hwnd as isize {
            return;
        }
        match event {
            // A second quick click on an arrow has code 1.
            UiEvent::Command { id, code: 0 | 1, .. } => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    self.click(var);
                }
            }
            UiEvent::Notify {
                id,
                code: NM_CLICK | LVN_ITEMCHANGED,
                ..
            } => {
                if let Some(list) = self.form.var_by_control_id(id) {
                    self.row_chosen(list);
                }
            }
            _ => {}
        }
    }

    fn poll(&mut self) {
        match self.hold.poll() {
            HoldStep::Idle => {}
            HoldStep::Scroll(step) => self.scroll(step, true),
            HoldStep::Released => self.scroll(0, false),
        }
    }
}

/// `CREATEBUILDMENUGUI($PARENT)`
pub fn create_build_menu_gui(objects: IconContext<'_>, parent: HWND, object: &str) {
    let Some(context) = BuildMenuContext::new(objects, None) else {
        return;
    };
    match BuildMenuWindow::open(context, parent, object) {
        Ok(Some(mut window)) => run_modal(&mut window, parent),
        Ok(None) => {}
        Err(error) => eprintln!("warning: {error}"),
    }
}
