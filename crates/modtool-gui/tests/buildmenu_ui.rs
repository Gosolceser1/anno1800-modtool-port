//! The windows for own submenus (F58) and production chains (F59) with real
//! controls; everything they write goes to a temporary folder.

use std::fs;
use std::path::PathBuf;

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::{
    BuildMenuLayout, ChainMode, CustomAssetKind, InsertMode, custom_assets, host_menus,
};
use modtool_gui::data::loader::LoadedCatalog;
use modtool_gui::data::texts::GameTexts;
use modtool_gui::editors::object_icon::IconContext;
use modtool_gui::editors::trigger_state::TriggerState;
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::Lang;
use modtool_gui::windows::buildmenu_ui::{
    BuildMenuContext, CustomWindow, CustomWindowOptions, tile_button,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, WS_CLIPSIBLINGS};

const LIST: &str = "$LNEWMENUS";
const HOST: &str = "500945";
const FARM: &str = "1010262";
const FACTORY: &str = "1010264";
const CHAIN: &str = "500100";

fn catalog() -> LoadedCatalog {
    let building = |template: &str, guid: &str, name: &str| {
        format!(
            "<Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID>\
             <Name>{name}</Name><IconFilename>data/ui/2kimages/main/3dicons/icon_wood.png\
             </IconFilename></Standard></Values></Asset>"
        )
    };
    let chain = format!(
        "<Asset><Template>ProductionChain</Template><Values><Standard><GUID>{CHAIN}</GUID>\
         <Name>Chain</Name></Standard><ProductionChain><Building>{FACTORY}</Building><Tier1>\
         <Item><Building>{FARM}</Building></Item></Tier1></ProductionChain></Values></Asset>"
    );
    let xml = format!(
        "<AssetList><Groups><Group><Assets>{}{}{chain}</Assets></Group></Groups></AssetList>",
        building("FarmBuilding", FARM, "Farm"),
        building("FactoryBuilding7", FACTORY, "Factory"),
    );
    LoadedCatalog::from_document(PathBuf::from("assets.xml"), Document::parse(&xml).unwrap())
}

struct Fixture {
    temp: tempfile::TempDir,
    resources: Resources,
    loaded: LoadedCatalog,
    texts: GameTexts,
    lang: Lang,
}

impl Fixture {
    fn new(lang: Lang) -> Self {
        let texts = GameTexts::default();
        texts.insert(FARM, "Farm");
        texts.insert(FACTORY, "Factory");
        Self {
            temp: tempfile::tempdir().unwrap(),
            resources: Resources::discover(None, None, None, None, None),
            loaded: catalog(),
            texts,
            lang,
        }
    }

    fn layout(&self) -> BuildMenuLayout {
        BuildMenuLayout::new(self.temp.path().join("app"), self.temp.path().join("mods"))
    }

    fn aggregate(&self, kind: CustomAssetKind) -> PathBuf {
        self.layout().custom_assets_path(kind)
    }

    fn open(&self, options: CustomWindowOptions) -> Option<CustomWindow<'_>> {
        let objects = IconContext {
            loaded: Some(&self.loaded),
            resources: &self.resources,
            texts: &self.texts,
            lang: self.lang,
        };
        let context = BuildMenuContext::with_layout(objects, None, self.layout()).unwrap();
        CustomWindow::open(context, std::ptr::null_mut(), options, true).unwrap()
    }
}

fn options(kind: CustomAssetKind, new: bool) -> CustomWindowOptions {
    CustomWindowOptions {
        kind,
        host_menu: HOST.to_owned(),
        host_item: FARM.to_owned(),
        force_guid: None,
        new,
        current_guid: FACTORY.to_owned(),
        current_name: "Factory".to_owned(),
        current_icon: String::new(),
        chain: None,
        fallback_position: 3,
        insert_mode: InsertMode::After,
        triggers: TriggerState::default(),
    }
}

fn click_all(window: &mut CustomWindow<'_>, answers: &[&str], buttons: &[&str]) {
    for answer in answers {
        window.answers.push(Some(answer));
    }
    for button in buttons {
        window.click(button);
    }
}

#[test]
fn a_new_menu_is_saved_exported_and_unhooked() {
    let fixture = Fixture::new(Lang::English);
    let menu = CustomAssetKind::Menu;
    let mut window = fixture.open(options(menu, true)).unwrap();
    assert_eq!(window.form.text("$IMENUNAME"), "New menu");
    let guid = window.guid().to_owned();
    assert_eq!(window.form.text("$BTMENUGUID"), guid);
    assert!(!window.form.is_enabled_var("$BTMENUDEL"));

    // The first free tile takes the first of the chosen objects.
    click_all(
        &mut window,
        &[&format!("{FARM};{FACTORY}"), "Animals"],
        &["$BTMENUADD", "$IMENUNAME", "$BTSAVE"],
    );
    assert_eq!(&window.tiles()[..3], [FARM, FACTORY, ""]);
    let entries = custom_assets(&fixture.layout(), menu).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        (entries[0].guid.as_str(), entries[0].used),
        (guid.as_str(), false)
    );
    assert_eq!(window.form.listview_count(LIST), 1);
    assert_eq!(window.form.listview_cell(LIST, 0, 0), "Animals");
    assert_eq!(window.form.listview_cell(LIST, 0, 2), "0Menus");
    assert!(!window.changed(), "saving does not touch the build menus");

    window.click("$BTINSERT");
    assert!(window.changed());
    let file = fixture.aggregate(menu);
    assert_eq!(host_menus(&file, &guid).unwrap(), [HOST]);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("addNextSibling"), "{text}");
    assert!(text.contains("position()=3"), "{text}");
    drop(window);

    // The next window shows the menu, with a new GUID for a copy.
    let mut window = fixture.open(options(menu, false)).unwrap_or_else(|| {
        panic!("the editor's object is known");
    });
    window.form.listview_select(LIST, 0);
    assert_ne!(window.guid(), guid);
    click_all(&mut window, &["My animals"], &["$BTMENUSAVE"]);
    let exported = fs::read_dir(&fixture.layout().mods_root)
        .unwrap()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|path| {
            fs::read_to_string(path.join("modtool.tag")).is_ok_and(|tag| tag.contains("CustMenu"))
                && path.to_string_lossy().contains("nimals")
        })
        .expect("exported mod");
    let xml =
        fs::read_to_string(exported.join("data/config/export/main/asset/assets.xml")).unwrap();
    assert!(xml.contains(&guid));

    // Unhook asks for the menus; a cancelled question changes nothing.
    window.answers.push(None);
    window.click("$BTMENUUNHOOK");
    assert_eq!(host_menus(&file, &guid).unwrap(), [HOST]);
    assert!(!window.changed());
    click_all(&mut window, &[HOST], &["$BTMENUUNHOOK"]);
    assert!(host_menus(&file, &guid).unwrap().is_empty());
    assert!(window.changed());

    window.form.listview_select(LIST, 0);
    window.click("$BTMENUDEL");
    assert!(custom_assets(&fixture.layout(), menu).unwrap().is_empty());
    assert_eq!(window.form.listview_count(LIST), 0);
}

/// The icon is the one of the editor (43737), and the name of the new menu is
/// known to the rest of the program at once.
#[test]
fn a_menu_of_the_open_factory_takes_its_icon_and_name() {
    let fixture = Fixture::new(Lang::English);
    let folder = fixture.layout().modgraphics_dir().join("data");
    fs::create_dir_all(&folder).unwrap();
    let icon = folder.join("icon_shown.png");
    fs::write(&icon, b"png").unwrap();
    let mut window = fixture
        .open(CustomWindowOptions {
            force_guid: Some(FACTORY.to_owned()),
            current_icon: icon.to_string_lossy().into_owned(),
            ..options(CustomAssetKind::Menu, false)
        })
        .unwrap();
    let guid = window.guid().to_owned();
    click_all(&mut window, &["Mill menu"], &["$IMENUNAME", "$BTINSERT"]);
    let saved = fs::read_to_string(fixture.aggregate(CustomAssetKind::Menu)).unwrap();
    assert!(saved.contains("<IconFilename>data/icon_shown.png</IconFilename>"));
    assert_eq!(fixture.texts.text_for_id(&guid), "Mill menu");
}

#[test]
fn tiles_can_be_filled_moved_and_emptied() {
    let fixture = Fixture::new(Lang::English);
    let mut window = fixture.open(options(CustomAssetKind::Menu, true)).unwrap();
    click_all(
        &mut window,
        &[FARM, FACTORY],
        &[&tile_button(1), &tile_button(2)],
    );
    assert_eq!(&window.tiles()[..2], [FARM, FACTORY]);
    assert_eq!(
        window.form.tip_text(&tile_button(1)).unwrap_or_default(),
        format!("Name: Farm\r\nGUID: {FARM}\r\n")
    );
    window.move_tile(2, 1);
    assert_eq!(&window.tiles()[..2], [FACTORY, FARM]);
    window.remove_object(&tile_button(1));
    assert!(
        window
            .tiles()
            .iter()
            .filter(|tile| !tile.is_empty())
            .eq([FARM])
    );
    window.answers.push(None);
    window.click(&tile_button(5));
    assert_eq!(
        window
            .tiles()
            .iter()
            .filter(|tile| !tile.is_empty())
            .count(),
        1
    );
}

#[test]
fn a_chain_is_loaded_changed_and_inserted() {
    let fixture = Fixture::new(Lang::English);
    let chain = CustomAssetKind::Chain;
    let mut start = options(chain, false);
    start.chain = Some(CHAIN.to_owned());
    let mut window = fixture.open(start).unwrap();
    // The picture of the tree leaves the arrow and the buttons on it alone.
    let back = window.form.hwnd_by_var("$BMPBACK").unwrap();
    assert_ne!(
        unsafe { GetWindowLongW(back, GWL_STYLE) } as u32 & WS_CLIPSIBLINGS,
        0
    );
    assert_eq!(window.tiers().mode, ChainMode::Binary);
    assert_eq!(window.tiers().tier0, FACTORY);
    assert_eq!(window.tiers().tier1[0], FARM);
    assert_ne!(window.guid(), CHAIN);
    let guid = window.guid().to_owned();

    click_all(&mut window, &[FARM], &["$TIER2[1]"]);
    assert_eq!(window.tiers().tier2[0], FARM);
    window.click("$BTINSERT");
    let file = fixture.aggregate(chain);
    assert_eq!(host_menus(&file, &guid).unwrap(), [HOST]);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("<Tier2>"), "{text}");

    // Delete everything only after a yes.
    let mut window = fixture.open(options(chain, true)).unwrap();
    window.answers.push(None);
    window.click("$BTMENUKILL");
    assert_eq!(custom_assets(&fixture.layout(), chain).unwrap().len(), 1);
    click_all(&mut window, &[""], &["$BTMENUKILL"]);
    assert!(custom_assets(&fixture.layout(), chain).unwrap().is_empty());
}

/// `NEWMENUBTN_LOAD` (75329-75333): a menu with a BuildingList but no
/// `Standard/IconFilename` shows the "Error" / "IconFilename" notice once and
/// does not load the object.
#[test]
fn a_menu_without_its_icon_names_the_missing_icon_filename() {
    let fixture = Fixture::new(Lang::English);
    let kind = CustomAssetKind::Menu;
    let broken = "1400000010";
    let asset = format!(
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
        <Template>ConstructionCategory</Template>
        <Values><Standard><GUID>{broken}</GUID><Name>Broken menu</Name></Standard>
        <ConstructionCategory><BuildingList><Item><Building>{FARM}</Building></Item></BuildingList></ConstructionCategory>
        </Values></Asset></ModOp></ModOps>"#
    );
    let layout = fixture.layout();
    let aggregate = layout.custom_assets_path(kind);
    fs::create_dir_all(aggregate.parent().unwrap()).unwrap();
    fs::write(&aggregate, &asset).unwrap();
    let wrapper = layout
        .menu_mods_dir()
        .join(format!("{broken} [Broken menu_MOD].xml"));
    fs::create_dir_all(wrapper.parent().unwrap()).unwrap();
    fs::write(&wrapper, &asset).unwrap();

    let window = fixture.open(options(kind, false)).unwrap();
    assert_eq!(window.messages.history(), ["Error\r\nIconFilename"]);
    assert_eq!(&window.tiles()[..1], [FARM]);
}

#[test]
fn the_window_is_translated() {
    let fixture = Fixture::new(Lang::German);
    let window = fixture.open(options(CustomAssetKind::Menu, true)).unwrap();
    let expected = modtool_gui::ui::form::translate(Lang::German, "New menu");
    assert_eq!(window.form.text("$IMENUNAME"), expected);
}
