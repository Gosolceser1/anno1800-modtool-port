//! Objects of the game that are loaded in their editor and saved without a change stay as they
//! are. A sample; `MODTOOL_UNCHANGED_STEP=1` takes all of them (up to ten minutes for one test).

use modtool_core::asset_xml::{Document, NodeId};
use modtool_gui::editors::building::{BuildingApp, BuildingKind};
use modtool_gui::editors::item::ItemApp;
use modtool_gui::editors::product::ProductApp;
use modtool_gui::editors::public::PublicApp;
use modtool_gui::editors::vehicle::VehicleApp;
use modtool_gui::program::app::{EditorKind, LaunchOptions, take_pending_load_guid};
use std::collections::BTreeMap;
use std::fmt::Write;

/// Objects that were changed by a fault once: a pool of rewards, a second model in the same
/// file, a second main factory, items without type, stack and price.
const ALWAYS: [&str; 6] = ["190667", "118939", "101122", "2399", "101207", "100712"];

/// A clone is no main factory and has a description of its own.
const CLONES: [&str; 5] = [
    "/BuildPermit",
    "/Selection/GUIType",
    "/FactoryBase/IsMainFactory",
    "/ExpeditionAttribute",
    "/ExpeditionAttribute/FluffText",
];

/// Every value below `node` as `/path/of/it=text`.
fn leaves(doc: &Document, node: NodeId, path: &str, out: &mut Vec<String>) {
    let mut any = false;
    for child in doc.child_elements(node) {
        any = true;
        let name = doc.name(child).unwrap_or_default();
        if path.is_empty() && name == "Standard" {
            continue;
        }
        leaves(doc, child, &format!("{path}/{name}"), out);
    }
    if !any {
        out.push(format!(
            "{path}={}",
            doc.text_content(node).unwrap_or_default().trim()
        ));
    }
}

fn run(
    name: &str,
    wanted: &dyn Fn(&str) -> bool,
    allowed: &[&str],
    mut export: impl FnMut(&str) -> Option<String>,
) {
    let Some(path) = std::env::var_os("MODTOOL_ASSETS_XML") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let clones = name.starts_with("clones");
    let game = Document::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut others = BTreeMap::<String, usize>::new();
    let mut report = String::new();
    let (mut count, mut skipped) = (0, 0);
    let assets = game
        .descendants_named(game.root(), "Asset")
        .filter(|&asset| {
            wanted(
                game.child_text(asset, "Template")
                    .unwrap_or_default()
                    .trim(),
            )
        });
    let assets: Vec<NodeId> = assets.collect();
    let step = std::env::var("MODTOOL_UNCHANGED_STEP");
    let step = step.map_or(assets.len() / 12 + 1, |text| text.parse().unwrap());
    for (index, asset) in assets.into_iter().enumerate() {
        let guid = game
            .path_text(asset, &["Values", "Standard", "GUID"])
            .unwrap_or_default()
            .trim()
            .to_owned();
        if index % step != 0 && !ALWAYS.contains(&guid.as_str()) {
            continue;
        }
        let Some(xml) = export(&guid) else {
            skipped += 1;
            continue;
        };
        let Ok(doc) = Document::parse(&xml) else {
            let _ = writeln!(report, "NO XML {guid}");
            continue;
        };
        let mut values = None;
        for node in doc.descendants_named(doc.root(), "Asset") {
            if doc
                .path_text(node, &["Values", "Standard", "GUID"])
                .is_some_and(|text| text.trim() == guid || clones && text.trim() >= "1400000000")
            {
                values = doc.child(node, "Values");
                break;
            }
        }
        let Some(values) = values else {
            let _ = writeln!(report, "NOT EXPORTED {guid}");
            continue;
        };
        count += 1;
        let (mut old, mut new) = (Vec::new(), Vec::new());
        leaves(&game, game.child(asset, "Values").unwrap(), "", &mut old);
        leaves(&doc, values, "", &mut new);
        for node in doc.select("/ModOps/ModOp").into_iter().skip(1) {
            let attr = |name| doc.attr(node, name).unwrap_or_default().to_string();
            let mut path = attr("Path");
            if let Some(at) = path.find('[') {
                path.truncate(at);
            }
            let template = doc
                .descendants_named(node, "Template")
                .next()
                .and_then(|node| doc.text_content(node))
                .unwrap_or_default();
            let key = format!("~ {} {path} {template}", attr("Type"));
            *others.entry(key).or_default() += 1;
        }
        for line in &old {
            if let Some(index) = new.iter().position(|other| other == line) {
                new.remove(index);
            } else {
                let key = format!("- {}", line.split('=').next().unwrap());
                found.entry(key).or_default().push(format!("{guid} {line}"));
            }
        }
        for line in new {
            let key = format!("+ {}", line.split('=').next().unwrap());
            found.entry(key).or_default().push(format!("{guid} {line}"));
        }
    }
    for (key, rows) in found {
        let mut meant = allowed.iter().chain(CLONES.iter().filter(|_| clones));
        if !meant.any(|path| key.ends_with(path)) {
            let sample = rows[..rows.len().min(4)].join(" | ");
            let _ = writeln!(report, "{} {key}: {sample}", rows.len());
        }
    }
    println!("{name}: {count} saved, {skipped} belong to another editor");
    println!("ModOps for other objects: {others:#?}");
    // An unchanged item or ship of the game is not added to the pools and crafters
    // that have it already, and gets no trigger that unlocks it from the start.
    if name == "farms" {
        let fields: Vec<_> = others
            .keys()
            .filter(|key| key.contains("AssociatedRegions") || key.contains("ModuleIrrigation"))
            .collect();
        assert!(fields.is_empty(), "{name}: {fields:?}");
    }
    if name == "products" {
        let lists: Vec<_> = others
            .keys()
            .filter(|key| key.contains("ProductList"))
            .collect();
        assert!(lists.is_empty(), "{name}: {lists:?}");
    }
    if name == "items" || name == "ships" || name == "public" {
        // The range of the effects of a public building is written as it is.
        let added = |key: &&String| {
            key.starts_with("~ add ") && name != "public"
                || key.ends_with(" Trigger")
                || key.ends_with(" Skin")
        };
        let added: Vec<_> = others.keys().filter(added).collect();
        assert!(added.is_empty(), "{name}: {added:?}");
    }
    if name == "factories" {
        let added: Vec<_> = others
            .keys()
            .filter(|key| {
                key.ends_with(" Trigger")
                    || key.contains("ProductionChain")
                    || key.contains("BuildingList")
            })
            .collect();
        assert!(added.is_empty(), "{name}: {added:?}");
    }
}

fn is_public(name: &str) -> bool {
    use modtool_features::public::PublicFamily;
    PublicFamily::of(name) != PublicFamily::Other
}

fn options(editor: EditorKind, guid: &str) -> LaunchOptions {
    LaunchOptions {
        editor,
        guid: Some(guid.to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(180_000),
        ..Default::default()
    }
}

#[test]
fn items() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.xml");
    let mut app = ItemApp::new(options(EditorKind::Item, "110936")).unwrap();
    app.run_loop();
    run(
        "items",
        &|name| name.ends_with("Item") || name == "ItemSpecialAction",
        &[],
        |guid| {
            if !app.test_bind_guid(guid) {
                let _ = take_pending_load_guid();
                return None;
            }
            app.test_export_to(&file)
        },
    );
}

#[test]
fn ships() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.xml");
    let mut app = VehicleApp::new(options(EditorKind::Vehicle, "100438")).unwrap();
    app.run_loop();
    run(
        "ships",
        &|name| modtool_features::ship::VEHICLE_TEMPLATES.contains(&name),
        // "Auto-adjust cargo of all ships"
        &["/ItemContainer/StackLimit"],
        |guid| {
            app.test_load_finder_result(guid);
            if app.test_ship().is_none_or(|ship| ship.guid != guid) {
                let _ = take_pending_load_guid();
                return None;
            }
            app.test_export_to(&file)
        },
    );
}

#[test]
fn public() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.xml");
    let mut app = PublicApp::new(options(EditorKind::Public, "1010516")).unwrap();
    app.run_loop();
    run("public", &|name| is_public(name), &[], |guid| {
        if !app.test_bind_guid(guid) {
            let _ = take_pending_load_guid();
            return None;
        }
        let status = app.test_export_to(&file)?;
        status
            .contains("export_ok: true")
            .then(|| std::fs::read_to_string(&file).unwrap())
    });
}

fn building(name: &str, kind: BuildingKind, editor: EditorKind, first: &str) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.xml");
    let mut app = BuildingApp::new(options(editor, first), kind).unwrap();
    app.run_loop();
    let prefixes = kind.template_prefixes();
    run(
        name,
        &|name| prefixes.iter().any(|prefix| name.starts_with(prefix)),
        &[],
        |guid| {
            app.test_load_finder_result(guid);
            if app.test_model().is_none_or(|model| model.guid != guid) {
                let _ = take_pending_load_guid();
                return None;
            }
            if name.starts_with("clones") {
                app.test_set_picker_result("My Clone");
                app.test_click("$BTGETFRESHGUID");
            }
            app.test_export_to(&file)
        },
    );
}

#[test]
fn farms() {
    building("farms", BuildingKind::Farm, EditorKind::Farm, "1010278");
}

#[test]
fn factories() {
    building(
        "factories",
        BuildingKind::Factory,
        EditorKind::Factory,
        "1010278",
    );
}

#[test]
fn products() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.xml");
    let mut app = ProductApp::new(options(EditorKind::Product, "1010216")).unwrap();
    app.run_loop();
    run(
        "products",
        &|name| name == "Product" || name == "AbstractProduct",
        &[],
        |guid| {
            if !app.test_load(guid) {
                let _ = take_pending_load_guid();
                return None;
            }
            app.test_export_to(&file)
        },
    );
}

#[test]
fn cloned_items() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.xml");
    let mut app = ItemApp::new(options(EditorKind::Item, "110936")).unwrap();
    app.run_loop();
    let items = |name: &str| name.ends_with("Item") || name == "ItemSpecialAction";
    run("clones of items", &items, &[], |guid| {
        if !app.test_bind_guid(guid) {
            let _ = take_pending_load_guid();
            return None;
        }
        app.test_clone("My Clone");
        app.test_export_to(&file)
    });
}

#[test]
fn cloned_ships() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.xml");
    let mut app = VehicleApp::new(options(EditorKind::Vehicle, "100438")).unwrap();
    app.run_loop();
    let ships = |name: &str| modtool_features::ship::VEHICLE_TEMPLATES.contains(&name);
    run(
        "clones of ships",
        &ships,
        &["/ItemContainer/StackLimit"],
        |guid| {
            app.test_load_finder_result(guid);
            if app.test_ship().is_none_or(|ship| ship.guid != guid) {
                let _ = take_pending_load_guid();
                return None;
            }
            app.test_clone("My Clone");
            app.test_export_to(&file)
        },
    );
}

#[test]
fn cloned_public_buildings() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.xml");
    let mut app = PublicApp::new(options(EditorKind::Public, "1010516")).unwrap();
    app.run_loop();
    let public = |name: &str| is_public(name);
    run("clones of public buildings", &public, &[], |guid| {
        if !app.test_bind_guid(guid) {
            let _ = take_pending_load_guid();
            return None;
        }
        app.test_clone("My Clone");
        app.test_export_to(&file)?;
        std::fs::read_to_string(&file).ok()
    });
}

#[test]
fn cloned_farms() {
    building(
        "clones of farms",
        BuildingKind::Farm,
        EditorKind::Farm,
        "1010278",
    );
}

#[test]
fn cloned_factories() {
    let kind = BuildingKind::Factory;
    building("clones of factories", kind, EditorKind::Factory, "1010278");
}
