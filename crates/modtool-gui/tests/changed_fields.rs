//! One field of an editor is changed and the object saved: nothing else may change in the mod. When
//! the field gets its old value again, the mod is as before.

use std::fs;
use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_gui::editors::building::{BuildingApp, BuildingKind};
use modtool_gui::editors::item::ItemApp;
use modtool_gui::editors::product::ProductApp;
use modtool_gui::editors::public::PublicApp;
use modtool_gui::editors::vehicle::VehicleApp;
use modtool_gui::program::app::{EditorKind, LaunchOptions, take_pending_load_guid};
use modtool_gui::ui::form::{ControlSpec, Kind};
use modtool_gui::ui::native::inspect::children;
use modtool_gui::ui::native::{NativeForm, UiEvent};

const EN_KILLFOCUS: u16 = 0x0200;
const EN_CHANGE: u16 = 0x0300;
const WS_VISIBLE: u32 = 0x1000_0000;

/// Fields that stay for the next objects: settings of the game and of the window, and the demands,
/// which have their own tests (`product_demand.rs`).
const NOT_OF_THE_OBJECT: [&str; 6] = [
    "$CPARTICIPANTSQUICK",
    "$CUNLOADALL",
    "$TRADEROUTEPROPERTIES",
    "$TRADERREROLL",
    "$IHARBOURRANGE",
    "$PRODPOPVALUES",
];

/// What a field changes besides one value.
const TOGETHER: &[(&str, &[&str])] = &[
    ("$INAME", &["Standard/Name", "Standard/IconFilename"]),
    // The text GUID of a new description moves the ones behind it.
    (
        "$IDESC",
        &["Standard/InfoDescription", "FluffText", "Standard/GUID"],
    ),
    ("$CMODERATE", REGION),
    ("$CCOLONY01", REGION),
    ("$CARCTIC", REGION),
    ("$CAFRICA", REGION),
    // An ingredient without an amount costs nothing and is left out.
    ("$IAMOUNT", &["Cost/Costs/Item"]),
    ("$CADDDECAL", &["Blocking/"]),
    ("$CHEAT", &["Heated/"]),
    ("$CIRRIGATION", &["ModuleOwner/"]),
    (
        "$CADDTOPRODUCTIVITYINCREASE",
        &[
            "ModOp/Item/",
            "ModOp/AssociatedRegions",
            "ModOp/ModuleIrrigation",
            "ModOp=",
        ],
    ),
    ("$IMAINTENANCEAMOUNT", &["Maintenance/Maintenances/Item"]),
    (
        "$IFULLSATISFACTIONDISTANCE",
        &[
            "FullSatisfactionDistance",
            "SocketScopeRadius",
            "ForwardEffectRange",
        ],
    ),
    (
        "$ISERVICEDISTANCE",
        &["BuildingUpgrade", "PowerplantUpgrade"],
    ),
    ("$IEXP", &["ExpeditionAttribute"]),
    ("$CSPECIALMOVEMENTTYPE", &["Mesh/", "Walking/"]),
    ("$ATTACKERPROPERTIES[3]", &["Attacker/"]),
    ("$LBFRESHPRODCHAIN", &[""]),
    // A chosen trigger of a building of the game is written: the ModToolTrigger
    // store line (48756-48766) and both new Trigger assets of OUTPUTTRIGGERS
    // (54791-54812): header 54717-54728, population body 54937-54997, footer
    // 54705-54715. Nothing else of the building may change.
    (
        "$ITRIGGER",
        &[
            "/ModOp/Asset/ModTool/ModToolTrigger=",
            "/ModOp/Asset/Template=Trigger",
            "/ModOp/Asset/Values/Standard/GUID=1400000",
            "/ModOp/Asset/Values/Standard/Name=MOD Trigger",
            "/ModOp/Asset/Values/Trigger/",
            "/ModOp/Asset/Values/TriggerSetup=",
        ],
    ),
];

/// A region brings its workforce, materials, tractors and fertilizer.
const REGION: &[&str] = &[
    "Region",
    "ModuleOwner/",
    "Motorizable/",
    "ModOp/ModuleIrrigation",
    "ModOp=",
    "Maintenance/Maintenances",
    "Cost/Costs/Item",
    "Product/",
];

trait Editor {
    fn load(&mut self, guid: &str) -> bool;
    fn form(&self) -> &NativeForm;
    fn event(&mut self, event: UiEvent);
    fn save(&mut self, file: &Path);
}

macro_rules! editor {
    ($app:ty, |$self:ident, $guid:ident| $load:expr) => {
        impl Editor for $app {
            fn load(&mut $self, $guid: &str) -> bool {
                $load
            }
            fn form(&self) -> &NativeForm {
                self.test_form()
            }
            fn event(&mut self, event: UiEvent) {
                self.test_event(event);
            }
            fn save(&mut self, file: &Path) {
                self.test_export_to(file);
            }
        }
    };
}

editor!(BuildingApp, |self, guid| {
    self.test_load_finder_result(guid);
    self.test_model().is_some_and(|model| model.guid == guid)
});
editor!(VehicleApp, |self, guid| {
    self.test_load_finder_result(guid);
    self.test_ship().is_some_and(|ship| ship.guid == guid)
});
editor!(ItemApp, |self, guid| self.test_bind_guid(guid));
editor!(PublicApp, |self, guid| self.test_bind_guid(guid));
editor!(ProductApp, |self, guid| self.test_load(guid));

/// Every value of the saved mod with its path.
fn saved(app: &mut dyn Editor, file: &Path) -> Vec<String> {
    fn collect(document: &Document, node: NodeId, path: &str, out: &mut Vec<String>) {
        let path = format!("{path}/{}", document.name(node).unwrap_or_default());
        let mut children = document.child_elements(node).peekable();
        if children.peek().is_none() {
            let text = document.text_content(node).unwrap_or_default();
            out.push(format!("{path}={}", text.trim()));
        }
        for child in children {
            collect(document, child, &path, out);
        }
    }
    let _ = fs::remove_file(file);
    app.save(file);
    let document = Document::parse(&fs::read_to_string(file).expect("saved")).unwrap();
    let mut out = Vec::new();
    for operation in document.select("/ModOps/ModOp") {
        collect(&document, operation, "", &mut out);
    }
    out
}

/// What is in only one of both lists.
fn changes(mut old: Vec<String>, mut new: Vec<String>) -> (Vec<String>, Vec<String>) {
    old.retain(|line| match new.iter().position(|other| other == line) {
        Some(index) => {
            new.remove(index);
            false
        }
        None => true,
    });
    (old, new)
}

/// The fields a user can change.
fn fields(form: &NativeForm) -> Vec<&'static ControlSpec> {
    let controls = children(form.hwnd);
    let usable = |spec: &&ControlSpec| {
        matches!(spec.kind, Kind::Input | Kind::Checkbox | Kind::Edit)
            && !spec.var.contains("GUID")
            && !NOT_OF_THE_OBJECT
                .iter()
                .any(|name| spec.var.starts_with(name))
            && form.is_enabled_var(spec.var)
            && form.hwnd_by_var(spec.var).is_some_and(|window| {
                (controls.iter())
                    .any(|child| child.hwnd == window as isize && child.style & WS_VISIBLE != 0)
            })
    };
    form.specs.iter().filter(usable).collect()
}

/// Changes a field like a user does.
fn enter(app: &mut dyn Editor, spec: &ControlSpec, (text, on): (&str, bool)) {
    let form = app.form();
    let window = form.hwnd as isize;
    let id = form.control_id_for_var(spec.var).unwrap();
    let codes = if spec.kind == Kind::Checkbox {
        form.set_checked(spec.var, on);
        &[0][..]
    } else {
        form.set_text(spec.var, text);
        &[EN_CHANGE, EN_KILLFOCUS][..]
    };
    for &code in codes {
        app.event(UiEvent::Command { window, id, code });
    }
}

/// Another value for a field with this text.
fn another(text: &str) -> String {
    match text.parse::<f64>() {
        Ok(number) => (number + 1.0).to_string(),
        Err(_) if text.is_empty() => "7".to_owned(),
        Err(_) => "Another".to_owned(),
    }
}

fn check(app: &mut dyn Editor, guids: &[&str]) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("mod.xml");
    let (mut changed, mut wrong) = (0, Vec::new());
    for guid in guids {
        assert!(app.load(guid), "{guid} is not loaded");
        let before = saved(app, &file);
        for spec in fields(app.form()) {
            let old = (app.form().text(spec.var), app.form().is_checked(spec.var));
            let field = format!("{guid} {} ({:?}, {})", spec.var, old.0, old.1);
            enter(app, spec, (&another(&old.0), !old.1));
            let (gone, new) = changes(before.clone(), saved(app, &file));
            changed += usize::from(!new.is_empty() || !gone.is_empty());
            let together = TOGETHER.iter().find(|(name, _)| spec.var.starts_with(name));
            let fine = match together {
                Some((_, paths)) => (gone.iter().chain(&new))
                    .all(|line| paths.iter().any(|path| line.contains(path))),
                // A value, or a value and its unit in a section that was empty.
                None => gone.len() <= 1 && (new.len() <= 1 || same_section(&gone, &new)),
            };
            if !fine {
                wrong.push(format!("{field}: {gone:?} -> {new:?}"));
            }
            enter(app, spec, (&old.0, old.1));
            let (gone, new) = changes(before.clone(), saved(app, &file));
            // The first save has given the new description a number of its own.
            let numbered = spec.var.starts_with("$IDESC");
            if !numbered && !(gone.is_empty() && new.is_empty()) {
                wrong.push(format!("{field} and back: {gone:?} -> {new:?}"));
            }
            assert!(app.load(guid));
        }
    }
    let _ = take_pending_load_guid();
    println!("{changed} fields changed the mod");
    assert!(
        changed > guids.len() * 5,
        "only {changed} fields had an effect"
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Did an empty section get values, or a value its unit?
fn same_section(gone: &[String], new: &[String]) -> bool {
    let inside = |section: &str| new.iter().all(|line| line.starts_with(section));
    match gone {
        [section] => (section.strip_suffix('=')).is_some_and(|name| inside(&format!("{name}/"))),
        [] => new.len() == 2 && (new[0].split_once("Value=")).is_some_and(|(name, _)| inside(name)),
        _ => false,
    }
}

fn options(editor: EditorKind, guid: &str) -> LaunchOptions {
    LaunchOptions {
        editor,
        guid: Some(guid.to_owned()),
        exit_after_bind: true,
        ..Default::default()
    }
}

fn building(editor: EditorKind, kind: BuildingKind, guids: &[&str]) {
    let mut app = BuildingApp::new(options(editor, guids[0]), kind).unwrap();
    app.run_loop();
    check(&mut app, guids);
}

/// 5458 has three inputs, one more than the window.
#[test]
fn factories() {
    let guids = ["1010278", "1010560", "5458"];
    building(EditorKind::Factory, BuildingKind::Factory, &guids);
}

#[test]
fn farms() {
    let guids = ["1010262", "114447"];
    building(EditorKind::Farm, BuildingKind::Farm, &guids);
}

#[test]
fn items() {
    let mut app = ItemApp::new(options(EditorKind::Item, "110936")).unwrap();
    app.run_loop();
    check(&mut app, &["110936", "191091"]);
}

/// 822 and 118940 have more costs than the window has fields.
#[test]
fn public_buildings() {
    let mut app = PublicApp::new(options(EditorKind::Public, "1010516")).unwrap();
    app.run_loop();
    check(&mut app, &["1010516", "1010372", "822", "118940"]);
}

#[test]
fn ships() {
    let mut app = VehicleApp::new(options(EditorKind::Vehicle, "100438")).unwrap();
    app.run_loop();
    check(&mut app, &["100438", "1010062"]);
}

#[test]
fn products() {
    let mut app = ProductApp::new(options(EditorKind::Product, "1010216")).unwrap();
    app.run_loop();
    check(&mut app, &["1010216", "120020"]);
}
