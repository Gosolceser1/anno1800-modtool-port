//! A clone that was saved as a mod, is loaded again and saved again stays as it is.
//! Skipped without `MODTOOL_ASSETS_XML`.

use modtool_core::asset_xml::{Document, NodeId};
use modtool_gui::editors::building::{BuildingApp, BuildingKind};
use modtool_gui::editors::item::ItemApp;
use modtool_gui::editors::product::ProductApp;
use modtool_gui::editors::public::PublicApp;
use modtool_gui::editors::vehicle::VehicleApp;
use modtool_gui::program::app::{EditorKind, LaunchOptions, take_pending_load_guid};
use std::path::Path;

/// GUIDs of every `step`-th object of the game whose template is wanted.
fn sample(wanted: impl Fn(&str) -> bool, step: usize) -> Vec<String> {
    let text = std::fs::read_to_string(std::env::var("MODTOOL_ASSETS_XML").unwrap()).unwrap();
    let game = Document::parse(&text).unwrap();
    game.descendants_named(game.root(), "Asset")
        .filter(|&asset| {
            wanted(
                game.child_text(asset, "Template")
                    .unwrap_or_default()
                    .trim(),
            )
        })
        .step_by(step)
        .map(|asset| {
            game.path_text(asset, &["Values", "Standard", "GUID"])
                .unwrap()
                .trim()
                .to_owned()
        })
        .collect()
}

/// Every value below `node` with its path.
fn leaves(doc: &Document, node: NodeId, path: &str, out: &mut Vec<String>) {
    let name = doc.name(node).unwrap_or_default();
    let attrs = ["Type", "GUID", "Path"]
        .map(|name| doc.attr(node, name).unwrap_or_default().to_string())
        .concat();
    let path = format!("{path}/{name}{attrs}");
    let children: Vec<_> = doc.child_elements(node).collect();
    if children.is_empty() {
        out.push(format!(
            "{path}={}",
            doc.text_content(node).unwrap_or_default().trim()
        ));
    }
    for child in children {
        leaves(doc, child, &path, out);
    }
}

fn is_public(name: &str) -> bool {
    use modtool_features::public::PublicFamily;
    // Items and effects are only named after the building.
    let other = name.ends_with("Item") || name.ends_with("Buff");
    PublicFamily::of(name) != PublicFamily::Other && !other
}

/// A ModTool folder of its own: mods are only read next to `bin/collection.xml`.
fn options(editor: EditorKind, guid: &str, files: &Path) -> LaunchOptions {
    std::fs::create_dir_all(files.join("_tAll")).unwrap();
    let collection = files.with_file_name("bin").join("collection.xml");
    std::fs::create_dir_all(collection.parent().unwrap()).unwrap();
    std::fs::copy(std::env::var("MODTOOL_ASSETS_XML").unwrap(), &collection).unwrap();
    LaunchOptions {
        editor,
        assets: Some(collection),
        guid: Some(guid.to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(180_000),
        editor_files: Some(files.to_path_buf()),
        ..Default::default()
    }
}

/// Save the first version as a mod, load it with `load`, save it again, compare.
fn again(
    files: &Path,
    source: &str,
    guid: &str,
    first: &str,
    mut load: impl FnMut() -> Option<String>,
) {
    let file = files.join(format!("_tAll/{guid} [My Clone_MOD].xml"));
    std::fs::write(&file, first).unwrap();
    let Some(second) = load() else {
        panic!("{guid}, the clone of {source}, was not loaded");
    };
    std::fs::remove_file(&file).unwrap();
    let list = |text: &str| {
        let doc = Document::parse(text).unwrap();
        let mut out = Vec::new();
        for (n, op) in doc.select("/ModOps/ModOp").into_iter().enumerate() {
            leaves(&doc, op, &format!("{n}"), &mut out);
        }
        out
    };
    let (mut old, mut new) = (list(first), list(&second));
    old.retain(|line| match new.iter().position(|other| other == line) {
        Some(index) => {
            new.remove(index);
            false
        }
        None => true,
    });
    for lines in [&mut old, &mut new] {
        // No button and "Always active" are the same (48937); a second new object gets the
        // next free number.
        lines.retain(|line| {
            !line.ends_with("/ModToolTrigger=0;;;;;;;;")
                && !line.ends_with("/ModToolTrigger=3;;;;;;;;")
                && !(line.contains("ModOpaddnextSibling130248/")
                    && line.contains("/Standard/GUID="))
        });
    }
    assert!(
        old.is_empty() && new.is_empty(),
        "{source}: lost {old:#?}, new {new:#?}"
    );
}

/// The game's `assets.xml` is there.
fn ready() -> bool {
    let ready = std::env::var_os("MODTOOL_ASSETS_XML").is_some();
    if !ready {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
    }
    ready
}

#[test]
fn items() {
    if !ready() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let (files, out) = (
        folder.path().join("EditorFiles"),
        folder.path().join("a.xml"),
    );
    let mut app = ItemApp::new(options(EditorKind::Item, "110936", &files)).unwrap();
    app.run_loop();
    for source in sample(|name| name.ends_with("Item"), 60) {
        if !app.test_bind_guid(&source) {
            let _ = take_pending_load_guid();
            continue;
        }
        app.test_clone("My Clone");
        let guid = app.test_form().text("$IGUID");
        let first = app.test_export_to(&out).unwrap();
        again(&files, &source, &guid, &first, || {
            assert!(app.test_bind_guid(&source));
            assert!(app.test_bind_guid(&guid));
            app.test_export_to(&out)
        });
    }
}

#[test]
fn ships() {
    if !ready() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let (files, out) = (
        folder.path().join("EditorFiles"),
        folder.path().join("a.xml"),
    );
    let mut app = VehicleApp::new(options(EditorKind::Vehicle, "100438", &files)).unwrap();
    app.run_loop();
    for source in sample(
        |name| modtool_features::ship::VEHICLE_TEMPLATES.contains(&name),
        12,
    ) {
        app.test_load_finder_result(&source);
        if app.test_ship().is_none_or(|ship| ship.guid != source) {
            let _ = take_pending_load_guid();
            continue;
        }
        app.test_clone("My Clone");
        let guid = app.test_form().text("$IGUID");
        let first = app.test_export_to(&out).unwrap();
        again(&files, &source, &guid, &first, || {
            app.test_load_finder_result(&source);
            assert_eq!(app.test_form().text("$IGUID"), source);
            app.test_load_finder_result(&guid);
            assert_eq!(app.test_form().text("$IGUID"), guid);
            assert_eq!(app.test_form().text("$INAME"), "My Clone");
            app.test_export_to(&out)
        });
    }
}

#[test]
fn public() {
    if !ready() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let (files, out) = (
        folder.path().join("EditorFiles"),
        folder.path().join("a.xml"),
    );
    let mut app = PublicApp::new(options(EditorKind::Public, "1010516", &files)).unwrap();
    app.run_loop();
    for source in sample(|name| is_public(name), 90) {
        if !app.test_bind_guid(&source) {
            let _ = take_pending_load_guid();
            continue;
        }
        app.test_clone("My Clone");
        let guid = app.test_form().text("$IGUID");
        app.test_export_to(&out);
        let first = std::fs::read_to_string(&out).unwrap();
        again(&files, &source, &guid, &first, || {
            app.test_load_finder_result(&source);
            assert_eq!(app.test_form().text("$IGUID"), source);
            app.test_load_finder_result(&guid);
            (app.test_form().text("$IGUID") == guid).then(|| {
                app.test_export_to(&out);
                std::fs::read_to_string(&out).unwrap()
            })
        });
    }
}

fn building(kind: BuildingKind, editor: EditorKind, start: &str, step: usize) {
    if !ready() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let (files, out) = (
        folder.path().join("EditorFiles"),
        folder.path().join("a.xml"),
    );
    let mut app = BuildingApp::new(options(editor, start, &files), kind).unwrap();
    app.run_loop();
    let prefixes = kind.template_prefixes();
    for source in sample(
        |name| prefixes.iter().any(|prefix| name.starts_with(prefix)),
        step,
    ) {
        app.test_load_finder_result(&source);
        if app.test_model().is_none_or(|model| model.guid != source) {
            let _ = take_pending_load_guid();
            continue;
        }
        app.test_set_picker_result("My Clone");
        app.test_click("$BTGETFRESHGUID");
        let guid = app.test_form().text("$IGUID");
        let first = app.test_export_to(&out).unwrap();
        again(&files, &source, &guid, &first, || {
            app.test_load_finder_result(&source);
            assert_eq!(app.test_form().text("$IGUID"), source);
            app.test_load_finder_result(&guid);
            assert_eq!(app.test_form().text("$IGUID"), guid);
            assert_eq!(app.test_form().text("$INAME"), "My Clone");
            app.test_export_to(&out)
        });
    }
}

#[test]
fn farms() {
    building(BuildingKind::Farm, EditorKind::Farm, "1010262", 8);
}

#[test]
fn factories() {
    building(BuildingKind::Factory, EditorKind::Factory, "1010278", 15);
}

#[test]
fn products() {
    if !ready() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let (files, out) = (
        folder.path().join("EditorFiles"),
        folder.path().join("a.xml"),
    );
    let mut app = ProductApp::new(options(EditorKind::Product, "1010216", &files)).unwrap();
    app.run_loop();
    for source in sample(|name| name == "Product", 30) {
        if !app.test_load(&source) {
            let _ = take_pending_load_guid();
            continue;
        }
        app.test_clone("My Clone");
        let guid = app.test_form().text("$IGUID");
        let first = app.test_export_to(&out).unwrap();
        again(&files, &source, &guid, &first, || {
            assert!(app.test_load(&source));
            assert!(app.test_load(&guid));
            assert_eq!(app.test_form().text("$INAME"), "My Clone");
            app.test_export_to(&out)
        });
    }
}
