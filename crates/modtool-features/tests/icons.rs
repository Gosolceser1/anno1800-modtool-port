//! The dictionaries of the objects, their cache files and the icon library.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::icons::{
    AssetLookups, IconCategory, IconLibrary, generate_icon_library, icon_category, object_saved,
};
use modtool_features::modmanager::CompatibilityList;
use modtool_features::translation::{GameTextDictionary, GuiTranslations};
use modtool_formats::dds::decode_dds_png;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn modtool_root() -> PathBuf {
    manifest_dir().join("../../ModTool_5.5/ModTool")
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn touch(path: &Path) {
    write_file(path, b"icon-bytes");
}

fn wrapper_xml(template: &str, guid: &str) -> String {
    format!(
        "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
    )
}

#[test]
fn a_new_picture_replaces_the_old_one() {
    let temp = tempfile::tempdir().unwrap();
    let a = temp.path().join("a.png");
    let b = temp.path().join("b.png");
    touch(&a);
    touch(&b);

    let mut library = IconLibrary::new();
    assert!(library.add_icon("100", &a));
    assert_eq!(library.icon_path("100"), Some(a.as_path()));
    // ADDICON removes the old entry before testing FileExists.
    assert!(!library.add_icon("100", &temp.path().join("missing.png")));
    assert_eq!(library.icon_path("100"), None);
    // Remove + Add: the changed entry is the last one.
    assert!(library.add_icon("100", &a));
    assert!(library.add_icon("200", &b));
    assert!(library.add_icon("100", &b));
    let keys: Vec<&str> = library.icons().map(|(key, _)| key).collect();
    assert_eq!(keys, ["200", "100"]);
}

#[test]
fn a_template_belongs_to_one_group() {
    for (template, group) in [
        ("product", Some(IconCategory::Products)),
        ("Product_Ammunition", Some(IconCategory::Products)),
        ("FarmBuilding_Arctic", Some(IconCategory::Farms)),
        (
            "FactoryBuilding7_BuildPermit",
            Some(IconCategory::Factories),
        ),
        ("GuildhouseItem", Some(IconCategory::Items)),
        ("WarShip", Some(IconCategory::Vehicles)),
        ("PublicServiceBuildingWithBus", Some(IconCategory::Public)),
        // Buildings of the editors that the original has in no group.
        ("FarmBuilding_Electrifiable", Some(IconCategory::Farms)),
        ("FarmBuilding_BuildPermit", Some(IconCategory::Farms)),
        ("FreeAreaBuilding_BuildPermit", Some(IconCategory::Farms)),
        (
            "CityInstitutionBuildingAdvanced",
            Some(IconCategory::Public),
        ),
        ("CityInstitutionBuildingHeated", Some(IconCategory::Public)),
        ("CultureBuildingColony", Some(IconCategory::Public)),
        ("DocklandMain", Some(IconCategory::Public)),
        ("DocklandPierModule", Some(IconCategory::Public)),
        (
            "PublicServiceBuildingWithMusicInfluencer",
            Some(IconCategory::Public),
        ),
        ("Farmfield", None),
        ("", None),
    ] {
        assert_eq!(icon_category(template), group, "{template}");
    }
}

#[test]
fn load_modtool_caches_applies_compatibility_and_placeholders() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path();
    let temp_dir = app.join("Temp");
    let icon100 = app.join("modgraphics/data/modgraphics/icons/icon100.png");
    let icon300 = app.join("modgraphics/data/modgraphics/icons/icon300.png");
    let chocolate = app.join("modgraphics/data/modgraphics/icons/icon_chocolate.png");
    touch(&icon100);
    touch(&icon300);
    touch(&chocolate);

    write_file(
        &temp_dir.join("icons.cache"),
        format!(
            "100->{}\r\n200->{}\r\n300->{}\r\n0->{}\r\nabc->{}\r\n",
            icon100.display(),
            app.join("missing.png").display(),
            icon300.display(),
            icon100.display(),
            icon100.display()
        )
        .as_bytes(),
    );
    write_file(
        &temp_dir.join("regions.cache"),
        b"100->Moderate\r\n200->Arctic\r\nno arrow line\r\n",
    );
    write_file(
        &temp_dir.join("inputs.cache"),
        concat!(
            "300->1010017;000000\r\n",
            "1010205->1010017\r\n",
            "1010017 needs 1010017\r\n",
            "100->1010017;1010205\r\n",
            "300->ignored duplicate\r\n",
            "\r\n",
        )
        .as_bytes(),
    );

    let compatibility = CompatibilityList::from_guids(["1010205"]);
    let library = IconLibrary::load_modtool_caches(app, &compatibility);
    assert_eq!(library.icon_path("100"), Some(icon100.as_path()));
    assert!(
        library.icon_path("200").is_none(),
        "missing file is not added"
    );
    assert_eq!(library.icon_path("300"), Some(icon300.as_path()));
    assert!(library.icon_path("0").is_none());
    assert!(library.icon_path("abc").is_none());
    assert!(library.icon_path("2000006004").is_some());
    assert!(library.icon_path("2000006000").is_none());

    assert_eq!(library.region("100"), Some("Moderate"));
    assert_eq!(library.region("200"), Some("Arctic"));

    assert_eq!(library.inputs("300"), Some("1010017;000000"));
    assert_eq!(library.inputs("100"), None, "blocked token filters line");
    assert_eq!(library.inputs("1010205"), None, "blocked key filters line");
}

#[test]
fn a_saved_factory_changes_the_dictionaries_and_their_files() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path();
    let caches = app.join("Temp");
    write_file(
        &caches.join("inputs.cache"),
        b"150->11;12\r\n151->11;000000\r\n",
    );
    write_file(
        &caches.join("outputs.cache"),
        b"20->1500;150;151\r\n21->150\r\n22->150;152\r\n",
    );
    let old_icon = app.join("modgraphics/data/ui/old.png");
    let new_icon = app.join("modgraphics/data/modgraphics/icons/new.png");
    touch(&old_icon);
    touch(&new_icon);
    let icons = format!("150->{}\r\n151->{0}\r\n", old_icon.display());
    write_file(&caches.join("icons.cache"), icons.as_bytes());
    let file = app.join("EditorFiles/_tFactoriesMODs/150 [Mill_MOD].xml");
    write_file(
        &file,
        b"<ModOps><ModOp><Asset><Template>FactoryBuilding7</Template><Values>\
          <Standard><GUID>150</GUID><IconFilename>data/modgraphics/icons/new.png</IconFilename></Standard>\
          <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>\
          <FactoryBase><FactoryInputs><Item><Product>13</Product></Item></FactoryInputs>\
          <FactoryOutputs><Item><Product>22</Product></Item></FactoryOutputs></FactoryBase>\
          <FreeAreaProductivity><FreeAreaType>Lumberjack</FreeAreaType></FreeAreaProductivity>\
          </Values></Asset></ModOp></ModOps>",
    );

    let compatibility = CompatibilityList::new();
    let save = || {
        IconLibrary::change_modtool_caches(app, &compatibility, |library| {
            object_saved(library, &app.join("modgraphics"), &file, &compatibility);
        })
    };
    save().unwrap();
    save().unwrap();

    let text = |name: &str| fs::read_to_string(caches.join(name)).unwrap();
    // Among the producers of its product it keeps its place.
    assert_eq!(text("outputs.cache"), "22->150;152\r\n20->1500;151\r\n");
    assert_eq!(
        text("freeAreaTypes.cache"),
        "1\r\n-\r\nLumberjack\r\n",
        "a known type is not added again"
    );

    let check = |library: &IconLibrary| {
        assert_eq!(library.inputs("150"), Some("13;000000"));
        assert_eq!(library.inputs("151"), Some("11;000000"));
        assert_eq!(library.region("150"), Some("Arctic"));
        assert_eq!(library.icon_path("150"), Some(new_icon.as_path()));
        assert_eq!(library.icon_path("151"), Some(old_icon.as_path()));
    };
    check(&IconLibrary::load_modtool_caches(app, &compatibility));
    // Another folder first: now the files are read again.
    let other = tempfile::tempdir().unwrap();
    assert!(IconLibrary::load_modtool_caches(other.path(), &compatibility).icons_len() == 0);
    check(&IconLibrary::load_modtool_caches(app, &compatibility));
}

#[test]
fn the_icon_library_has_named_pictures_in_groups() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path();
    let t_all = app.join("EditorFiles/_tAll");
    let sources = app.join("sources");
    let rows = [
        ("5001", "Product"),
        ("5002", "FarmBuilding"),
        ("5003", "FactoryBuilding7_BuildPermit"),
        ("5004", "GuildhouseItem"),
        ("5005", "TradeShip"),
        ("5006", "PublicServiceBuilding"),
        ("5007", "UnknownTemplate"),
        ("5008", "Product"),
        ("5009", "Product"),
    ];
    for (guid, template) in rows {
        if guid != "5009" {
            write_file(
                &t_all.join(format!("{guid} [Asset].xml")),
                wrapper_xml(template, guid).as_bytes(),
            );
        }
        write_file(
            &sources.join(format!("{guid}.png")),
            format!("PNGDATA-{guid}").as_bytes(),
        );
    }

    write_file(
        &t_all.join("5010 [Empty].xml"),
        b"<Asset><Template/></Asset>",
    );
    write_file(
        &t_all.join("5010 [Later].xml"),
        wrapper_xml("Product", "5010").as_bytes(),
    );

    let mut texts = GameTextDictionary::new();
    texts.add_text("5001", "Kartoffel");
    texts.add_text("5002", "Bauer");
    texts.add_text("5003", "Fabrik");
    texts.add_text("5004", "Möbel/Tisch");
    texts.add_text("5005", "Schiff");
    texts.add_text("5006", "Markt");
    texts.add_text("5007", "Unbekannt");
    texts.add_text("5009", "Ohne Template");
    texts.add_text("5010", "Leer");
    // 5008 intentionally has no text.

    let mut library = IconLibrary::new();
    for (guid, _) in rows {
        assert!(library.add_icon(guid, &sources.join(format!("{guid}.png"))));
    }

    assert!(library.add_icon("5010", &sources.join("5001.png")));

    // Without translations the groups have English names.
    let out_en = app.join("out_en");
    let lookups = AssetLookups::new(&texts, None, &t_all);
    let mut calls = Vec::new();
    let report = generate_icon_library(&library, &out_en, &lookups, &mut |done, total| {
        calls.push((done, total));
    })
    .unwrap();
    assert_eq!(report.written.len(), 6);
    assert!(report.failed.is_empty());
    assert_eq!(calls, [(0, 10), (10, 10)]);

    let expectations = [
        ("Products", "5001", "Kartoffel", b"PNGDATA-5001".as_slice()),
        ("Farms", "5002", "Bauer", b"PNGDATA-5002".as_slice()),
        ("Factories", "5003", "Fabrik", b"PNGDATA-5003".as_slice()),
        ("Items", "5004", "Möbel_Tisch", b"PNGDATA-5004".as_slice()),
        ("Vehicles", "5005", "Schiff", b"PNGDATA-5005".as_slice()),
        ("Public", "5006", "Markt", b"PNGDATA-5006".as_slice()),
    ];
    for (folder, guid, name, bytes) in expectations {
        let path = out_en.join(folder).join(format!("{guid} [{name}].png"));
        assert!(path.is_file(), "missing {}", path.display());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    // German names from the shipped local/trans_ger.xml.
    let trans_path = modtool_root().join("local/trans_ger.xml");
    if !trans_path.is_file() {
        return;
    }
    let gui = GuiTranslations::load(&trans_path).unwrap();
    let out_de = app.join("out_de");
    let lookups_de = AssetLookups::new(&texts, Some(&gui), &t_all);
    let report_de = generate_icon_library(&library, &out_de, &lookups_de, &mut |_, _| {}).unwrap();
    assert_eq!(report_de.written.len(), 6);
    for (folder, guid, name) in [
        ("Produkte", "5001", "Kartoffel"),
        ("Farmen", "5002", "Bauer"),
        ("Fabriken", "5003", "Fabrik"),
        ("Items", "5004", "Möbel_Tisch"),
        ("Schiffe", "5005", "Schiff"),
        ("Öffentlich", "5006", "Markt"),
    ] {
        assert!(
            out_de
                .join(folder)
                .join(format!("{guid} [{name}].png"))
                .is_file(),
            "missing German category folder {folder}"
        );
    }
    assert!(!out_de.join("Products").exists());
}

#[test]
fn a_dds_picture_becomes_a_png() {
    let temp = tempfile::tempdir().unwrap();
    let shipped = modtool_root()
        .join("EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    let t_all = temp.path().join("_tAll");
    let mut texts = GameTextDictionary::new();
    let mut library = IconLibrary::new();
    let gone = temp.path().join("gone.png");
    touch(&gone);
    for (guid, picture) in [("6001", &shipped), ("6002", &gone)] {
        write_file(
            &t_all.join(format!("{guid} [A].xml")),
            wrapper_xml("Product", guid).as_bytes(),
        );
        texts.add_text(guid, "Schokolade");
        assert!(library.add_icon(guid, picture));
    }
    fs::remove_file(&gone).unwrap();

    let out = temp.path().join("icons");
    let lookups = AssetLookups::new(&texts, None, &t_all);
    let report = generate_icon_library(&library, &out, &lookups, &mut |_, _| {}).unwrap();
    let written = out.join("Products/6001 [Schokolade].png");
    assert_eq!(report.written, std::slice::from_ref(&written));
    assert_eq!(report.failed.len(), 1, "6002 has no picture any more");
    let png = decode_dds_png(&fs::read(&shipped).unwrap(), 0).unwrap();
    assert_eq!(fs::read(&written).unwrap(), png);
}
