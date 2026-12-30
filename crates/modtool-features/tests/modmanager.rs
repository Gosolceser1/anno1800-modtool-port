//! English tests for the AutoIt mod manager / pickup / compatibility backend.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::modmanager::{
    AnnoModsFilter, CompatibilityList, ModFixOutcome, ModFixSkip, ModListIcon, ModManager,
    ModManagerError, ModOrigin, NameGuid, PickupLayout, anno_mods, assets_xml_in, composer_type,
    filter_split_mod_xml, get_anno_mods, get_mod_type, is_sep_mod, list_icon, mod_collect_fix_mod,
    mod_delete, mod_find, mod_get_guid, mod_name_guid, mod_read_tag, pickup_folder, pickup_mods,
    pickup_mods_internal, read_mod_tag, refresh_modman_lists, sorter, split_mod, underscore_mods,
    underscore_mods_dir, underscore_rename_target, validate_mod_folder_name,
};
use modtool_features::translation::GameTextDictionary;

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

fn make_mod(root: &Path, name: &str, tag: Option<&str>, assets: Option<&str>) -> PathBuf {
    let folder = root.join(name);
    fs::create_dir_all(&folder).unwrap();
    if let Some(tag) = tag {
        write_file(&folder.join("modtool.tag"), tag.as_bytes());
    }
    if let Some(assets) = assets {
        write_file(&assets_xml_in(&folder), assets.as_bytes());
    }
    folder
}

fn product_assets(guid: &str, template: &str) -> String {
    format!(
        "<ModOps><ModOp GUID=\"114341\" Type=\"addNextSibling\"><Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
    )
}

#[test]
fn compatibility_list_loads_shipped_guids_and_normalizes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("unsupported.guid");
    write_file(
        &path,
        "\u{feff}24116\r\n\r\n 100686 \r\n024116\r\n".as_bytes(),
    );
    let list = CompatibilityList::load(&path).unwrap();
    assert_eq!(list.len(), 2);
    assert!(!list.is_compatible("24116"));
    assert!(!list.is_compatible(" 24116 "));
    assert!(!list.is_compatible("100686"));
    assert!(list.is_compatible("1010318"));
    assert_eq!(list.reason("100686"), Some("Unsupported"));
    assert_eq!(list.reason("1010318"), None);
    assert_eq!(
        list.guids().collect::<Vec<_>>(),
        ["100686".to_owned(), "24116".to_owned()]
    );

    let from = CompatibilityList::from_guids(["24116", "", "  ", "24116"]);
    assert_eq!(from.len(), 1);
    assert!(CompatibilityList::new().is_empty());
    assert!(CompatibilityList::load(&temp.path().join("missing.guid")).is_err());

    let shipped = modtool_root().join("res/unsupported.guid");
    if shipped.is_file() {
        let list = CompatibilityList::load(&shipped).unwrap();
        assert!(list.len() > 50);
        assert!(!list.is_compatible("24116"));
        assert!(list.is_compatible("1010318"));
        for line in fs::read_to_string(&shipped).unwrap().lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                assert!(!list.is_compatible(trimmed), "{trimmed} should be blocked");
            }
        }
    }
}

#[test]
fn get_mod_type_classifies_legacy_tags_packages_and_prefixes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();

    make_mod(
        root,
        "legacy",
        Some("[ModTool]\nProduct\n\nGUIDs used:\n2000000001\n"),
        None,
    );
    let info = get_mod_type(root, "legacy", true).unwrap();
    assert_eq!(info.origin, ModOrigin::ModTool);
    assert_eq!(info.origin.as_str(), "ModTool");
    assert_eq!(info.content_type, "Product");
    assert_eq!(info.tag.as_ref().unwrap().first_line, "[ModTool]");
    assert_eq!(info.tag.as_ref().unwrap().content_type, "Product");
    assert!(info.modinfo.is_none());
    assert!(!info.has_assets_xml);
    assert_eq!(list_icon(&info), ModListIcon::ModTool);
    assert_eq!(list_icon(&info).bitmap(), "lv_mod.bmp");

    make_mod(root, "pkg_new", Some("[ModTool]\nMOD package\n"), None);
    write_file(&root.join("pkg_new/package_dir.txt"), b"pkg_new\n");
    let info = get_mod_type(root, "pkg_new", true).unwrap();
    assert_eq!(info.content_type, "MOD package");
    assert_eq!(list_icon(&info), ModListIcon::Package);
    assert_eq!(list_icon(&info).bitmap(), "lv_package.bmp");

    make_mod(root, "pkg_old", Some("[ModTool]\nMOD package\n"), None);
    let info = get_mod_type(root, "pkg_old", true).unwrap();
    assert_eq!(info.content_type, "Old MOD Package");
    assert_eq!(list_icon(&info), ModListIcon::OldPackage);

    make_mod(root, "bonus", Some("Bonus-Mod\nSetting\n"), None);
    let info = get_mod_type(root, "bonus", true).unwrap();
    assert_eq!(info.origin, ModOrigin::ModTool);
    assert_eq!(info.content_type, "Bonus-Mod");
    assert_eq!(list_icon(&info), ModListIcon::Bonus);

    // Prefix table with SORTER() = "_".
    for (name, expected) in [
        ("_yard_a", "Shipyard"),
        ("_0fert_b", "Fertility"),
        ("_trade_c", "Trade Route"),
        ("_lst_d", "Effect List"),
        ("_pub_e", "Public"),
        ("_0pop_f", "Population"),
        ("_field_g", "Farm Field"),
    ] {
        make_mod(root, name, Some("[ModTool]\nOther\n"), None);
        let info = get_mod_type(root, name, true).unwrap();
        assert_eq!(info.content_type, expected, "prefix folder {name}");
    }
    // Prefix overrides a non-empty tag content type.
    make_mod(root, "_pub_override", Some("[ModTool]\nProduct\n"), None);
    assert_eq!(
        get_mod_type(root, "_pub_override", true)
            .unwrap()
            .content_type,
        "Public"
    );

    // Without ModTool-first sorting the prefixes have no leading underscore.
    for (name, expected) in [
        ("yard_x", "Shipyard"),
        ("0fert_x", "Fertility"),
        ("trade_x", "Trade Route"),
        ("lst_x", "Effect List"),
        ("pub_x", "Public"),
        ("0pop_x", "Population"),
        ("field_x", "Farm Field"),
    ] {
        make_mod(root, name, Some("[ModTool]\nOther\n"), None);
        let info = get_mod_type(root, name, false).unwrap();
        assert_eq!(info.content_type, expected, "prefix folder {name}");
    }
    assert_eq!(
        get_mod_type(root, "_yard_a", false).unwrap().content_type,
        "Other",
        "underscore prefix does not match when SORTER() is empty"
    );

    // One-line tag returns early (like FileReadToArray UBound <= 1).
    make_mod(root, "zzz_single", Some("Trigger\r\n"), None);
    let info = get_mod_type(root, "zzz_single", true).unwrap();
    assert_eq!(info.origin, ModOrigin::ModTool);
    assert_eq!(info.content_type, "");
    assert_eq!(list_icon(&info), ModListIcon::ModTool);

    // No tag: Alien, empty content type (early return), assets presence noted.
    make_mod(
        root,
        "alien_product",
        None,
        Some(&product_assets("300", "Product")),
    );
    let info = get_mod_type(root, "alien_product", true).unwrap();
    assert_eq!(info.origin, ModOrigin::Alien);
    assert_eq!(info.origin.as_str(), "Alien");
    assert_eq!(info.content_type, "");
    assert!(info.has_assets_xml);
    assert_eq!(list_icon(&info), ModListIcon::Alien);

    // Tag with an empty second line reaches the template/fertility fallback.
    make_mod(
        root,
        "empty_template",
        Some("[ModTool]\n\n"),
        Some(&product_assets("301", "FactoryBuilding7")),
    );
    assert_eq!(
        get_mod_type(root, "empty_template", true)
            .unwrap()
            .content_type,
        "FactoryBuilding7"
    );
    let fertility = "<ModOps><ModOp GUID=\"1\" Type=\"replace\"><AllowedFertilities><Item><Fertility>114343</Fertility></Item></AllowedFertilities></ModOp></ModOps>";
    make_mod(
        root,
        "empty_fertility",
        Some("[ModTool]\n\n"),
        Some(fertility),
    );
    assert_eq!(
        get_mod_type(root, "empty_fertility", true)
            .unwrap()
            .content_type,
        "Fertility"
    );
    make_mod(root, "empty_nothing", Some("[ModTool]\n\n"), None);
    assert_eq!(
        get_mod_type(root, "empty_nothing", true)
            .unwrap()
            .content_type,
        ""
    );

    assert!(matches!(
        get_mod_type(root, "../escape", true),
        Err(ModManagerError::InvalidFolderName(_))
    ));
    assert!(matches!(
        get_mod_type(root, "a/b", true),
        Err(ModManagerError::InvalidFolderName(_))
    ));
}

#[test]
fn get_mod_type_reads_modern_modinfo_and_real_shipped_mods() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let modern = r#"{
        "Anno": 7,
        "Version": "1.2.3",
        "ModID": "my-mod-vadim",
        "Category": {"English": "Adjustments", "German": "Anpassung"},
        "ModName": {"English": "My Modern Mod", "German": "Mein Mod"},
        "CreatorName": "Vadim",
        "LoadAfterIds": ["*"],
        "ModDependencies": ["base-mod"]
    }"#;
    let folder = make_mod(
        root,
        "modern_mod",
        None,
        Some(&product_assets("400", "Product")),
    );
    write_file(&folder.join("modinfo.json"), modern.as_bytes());
    let info = get_mod_type(root, "modern_mod", true).unwrap();
    assert_eq!(info.origin, ModOrigin::Alien);
    assert_eq!(info.content_type, "");
    let modinfo = info.modinfo.as_ref().unwrap();
    assert_eq!(modinfo.mod_id.as_deref(), Some("my-mod-vadim"));
    assert_eq!(modinfo.version.as_deref(), Some("1.2.3"));
    assert_eq!(modinfo.name.as_deref(), Some("My Modern Mod"));
    assert_eq!(modinfo.category.as_deref(), Some("Adjustments"));
    assert_eq!(modinfo.creator.as_deref(), Some("Vadim"));
    assert_eq!(modinfo.anno, Some(7));
    assert!(modinfo.strict_valid);

    // Legacy ModTool modinfo.Json (null arrays, Version "1") is still read by
    // the lenient summary but fails strict ModInfo validation.
    let legacy_json = r#"{
        "Version": "1",
        "ModID": "legacy_mod",
        "ModDependencies": null,
        "Category": {"English": "Items", "German": null},
        "ModName": {"English": "Legacy Name", "German": null},
        "CreatorName": "Someone"
    }"#;
    let folder = make_mod(root, "legacy_json", Some("[ModTool]\nItem\n"), None);
    write_file(&folder.join("modinfo.Json"), legacy_json.as_bytes());
    let info = get_mod_type(root, "legacy_json", true).unwrap();
    assert_eq!(info.origin, ModOrigin::ModTool);
    assert_eq!(info.content_type, "Item");
    let modinfo = info.modinfo.as_ref().unwrap();
    assert_eq!(modinfo.mod_id.as_deref(), Some("legacy_mod"));
    assert_eq!(modinfo.name.as_deref(), Some("Legacy Name"));
    assert_eq!(modinfo.category.as_deref(), Some("Items"));
    assert!(!modinfo.strict_valid);

    let shipped = modtool_root();
    let bonus = shipped.join("res/BonusMods/Bad language filter removed");
    if bonus.is_dir() {
        let info = get_mod_type(
            &shipped.join("res/BonusMods"),
            "Bad language filter removed",
            true,
        )
        .unwrap();
        assert_eq!(info.origin, ModOrigin::ModTool);
        assert_eq!(info.content_type, "Bonus-Mod");
        assert_eq!(list_icon(&info), ModListIcon::Bonus);
        let modinfo = info.modinfo.as_ref().unwrap();
        assert_eq!(modinfo.mod_id.as_deref(), Some("Spice_LanguageFilter"));
        assert_eq!(modinfo.name.as_deref(), Some("Bad Language Filter removed"));
        assert_eq!(modinfo.category.as_deref(), Some("Adjustments"));
        assert_eq!(modinfo.creator.as_deref(), Some("Spice it up-Team: DaLexy"));
        assert!(!modinfo.strict_valid);
    }
    let pendler = shipped.join("res/pendler_workforce");
    if pendler.is_dir() {
        let info = get_mod_type(&shipped.join("res"), "pendler_workforce", true).unwrap();
        assert_eq!(info.origin, ModOrigin::ModTool);
        assert_eq!(info.content_type, "Public");
        assert!(info.modinfo.is_none());
        assert!(info.has_assets_xml);
    }
    let trigger = shipped.join("res/zzzTrigger");
    if trigger.is_dir() {
        let info = get_mod_type(&shipped.join("res"), "zzzTrigger", true).unwrap();
        assert_eq!(info.origin, ModOrigin::ModTool);
        assert_eq!(info.content_type, "", "single-line tag returns early");
        let modinfo = info.modinfo.as_ref().unwrap();
        assert_eq!(modinfo.mod_id.as_deref(), Some("modtool_1400000012"));
        assert_eq!(modinfo.name.as_deref(), Some("salama_die_seherin"));
        assert!(!modinfo.strict_valid);
    }
    let logo = shipped.join("res/ModToolLogo");
    if logo.is_dir() {
        let info = get_mod_type(&shipped.join("res"), "ModToolLogo", true).unwrap();
        assert_eq!(info.origin, ModOrigin::ModTool);
        assert_eq!(info.content_type, "ModTool Logo");
    }
}

#[test]
fn refresh_modman_lists_modes_and_sorting() {
    let temp = tempfile::tempdir().unwrap();
    let anno = temp.path().join("anno");
    let mods = anno.join("mods");
    make_mod(&mods, "modA", Some("[ModTool]\nProduct\n"), None);
    make_mod(&mods, "_modB", Some("[ModTool]\nProduct\n"), None);
    make_mod(&mods, "-modD", Some("[ModTool]\nProduct\n"), None);
    make_mod(&mods, "-modC", Some("[ModTool]\nMOD package\n"), None);
    write_file(&mods.join("-modC/package_dir.txt"), b"x");
    fs::create_dir_all(mods.join(".cache")).unwrap();
    write_file(&mods.join("plainfile.txt"), b"x");

    let source = temp.path().join("source");
    make_mod(&source, "pkg1", Some("[ModTool]\nMOD package\n"), None);
    write_file(&source.join("pkg1/package_dir.txt"), b"x");
    make_mod(&source, "-x", None, None);
    make_mod(&source, ".hidden", None, None);
    make_mod(&source, "plain", None, None);

    let lists = refresh_modman_lists(&anno, Some(&source), 0, true);
    let active: Vec<&str> = lists
        .active
        .as_ref()
        .unwrap()
        .iter()
        .map(|entry| entry.folder_name.as_str())
        .collect();
    let passive: Vec<&str> = lists
        .passive
        .as_ref()
        .unwrap()
        .iter()
        .map(|entry| entry.folder_name.as_str())
        .collect();
    assert_eq!(active, ["modA", "_modB"], "folder order of Windows");
    assert_eq!(passive, ["-modC", "-modD"]);
    assert!(lists.source.is_none());
    assert_eq!(
        lists.active.as_ref().unwrap()[0].info.content_type,
        "Product"
    );
    assert_eq!(
        lists.passive.as_ref().unwrap()[0].info.content_type,
        "MOD package"
    );
    assert_eq!(
        list_icon(&lists.passive.as_ref().unwrap()[0].info),
        ModListIcon::Package
    );

    let lists = refresh_modman_lists(&anno, Some(&source), 1, true);
    assert!(lists.active.is_some());
    assert!(lists.passive.is_none());
    assert!(lists.source.is_none());

    let lists = refresh_modman_lists(&anno, Some(&source), 2, true);
    assert!(lists.active.is_none());
    assert!(lists.passive.is_some());
    assert!(lists.source.is_none());

    let lists = refresh_modman_lists(&anno, Some(&source), 3, true);
    assert!(lists.active.is_none());
    assert!(lists.passive.is_none());
    let source_entries = lists.source.as_ref().unwrap();
    let names: Vec<&str> = source_entries
        .iter()
        .map(|entry| entry.folder_name.as_str())
        .collect();
    assert_eq!(names, ["-x", ".hidden", "pkg1", "plain"]);
    let pkg1 = source_entries
        .iter()
        .find(|entry| entry.folder_name == "pkg1")
        .unwrap();
    assert_eq!(pkg1.info.content_type, "MOD package");
    let plain = source_entries
        .iter()
        .find(|entry| entry.folder_name == "plain")
        .unwrap();
    assert_eq!(plain.info.origin, ModOrigin::Alien);

    // Mode 3 without a root produces nothing.
    let lists = refresh_modman_lists(&anno, None, 3, true);
    assert!(lists.source.is_none());
    let lists = refresh_modman_lists(&anno, Some(Path::new("")), 3, true);
    assert!(lists.source.is_none());

    // Missing mods directory yields empty lists, not errors.
    let missing = temp.path().join("does-not-exist");
    let lists = refresh_modman_lists(&missing, None, 0, true);
    assert!(lists.active.unwrap().is_empty());
    assert!(lists.passive.unwrap().is_empty());
}

#[test]
fn mod_get_guid_and_mod_find_use_xml_documents() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let multi = "<ModOps><ModOp><Asset><Values><Standard><GUID>300</GUID></Standard><Standard><GUID>301</GUID></Standard></Values></Asset></ModOp><ModOp><Asset><Values><Standard><GUID>999</GUID></Standard></Values></Asset></ModOp></ModOps>";
    make_mod(root, "a", None, Some(multi));
    make_mod(root, "b", None, Some(&product_assets("300", "Product")));
    make_mod(root, "broken", None, Some("not xml at all"));
    make_mod(root, "empty", None, None);

    assert_eq!(
        mod_get_guid(&root.join("a")).unwrap(),
        ["300".to_owned(), "301".to_owned(), "999".to_owned()]
    );
    assert!(matches!(
        mod_get_guid(&root.join("empty")),
        Err(ModManagerError::UnreadableXml(_))
    ));
    assert!(matches!(
        mod_get_guid(&root.join("broken")),
        Err(ModManagerError::UnreadableXml(_))
    ));
    assert!(matches!(
        mod_get_guid(&root.join("missing")),
        Err(ModManagerError::UnreadableXml(_))
    ));

    assert_eq!(mod_find(root, "300"), ["a", "b"]);
    assert_eq!(mod_find(root, " 0300 "), ["a", "b"]);
    assert!(
        mod_find(root, "999").is_empty(),
        "MODFIND only checks the first //Values/Standard/GUID"
    );
    assert!(mod_find(root, "301").is_empty());
}

#[test]
fn mod_delete_scoped_editor_files_and_buildmenu_mods() {
    let temp = tempfile::tempdir().unwrap();
    let editor_files = temp.path().join("EditorFiles");
    let files = [
        "_tAll/123 [Foo_MOD].xml",
        "_tAll/123 [Foo].xml",
        "_tAll/1234 [Bar_MOD].xml",
        "_tAll/123 [NoSuffix].xml",
        "_pProductsMODs/123 [Foo_MOD].xml",
        "_pProductsMODs/nested/123 [Nested_MOD].xml",
        "_tAll/0456 [Lead_MOD].xml",
    ];
    for file in files {
        write_file(&editor_files.join(file), b"<ModOps/>");
    }
    let outside = temp.path().join("outside/123 [Out_MOD].xml");
    write_file(&outside, b"<ModOps/>");

    let mods = temp.path().join("anno/mods");
    let build_menu = |guid: &str| {
        format!(
            "<ModOps><ModOp Type=\"add\"><Asset><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
        )
    };
    make_mod(
        &mods,
        "BuildMenuGood",
        Some("[ModTool]\nBuildMenu\n\nGUIDs used:\n123\n"),
        Some(&build_menu("123")),
    );
    make_mod(
        &mods,
        "BuildMenuLater",
        Some("[ModTool]\nBuildMenu\n"),
        Some(&build_menu("123")),
    );
    make_mod(
        &mods,
        "BuildMenuOther",
        Some("[ModTool]\nBuildMenu\n"),
        Some(&build_menu("124")),
    );
    make_mod(
        &mods,
        "ProductMod",
        Some("[ModTool]\nProduct\n"),
        Some(&build_menu("123")),
    );
    make_mod(&mods, "NoTag", None, Some(&build_menu("123")));

    let report = mod_delete(&editor_files, Some(&mods), "123", true).unwrap();
    assert_eq!(report.deleted_editor_files.len(), 3);
    assert!(
        report
            .deleted_editor_files
            .contains(&editor_files.join(files[0]))
    );
    assert!(
        report
            .deleted_editor_files
            .contains(&editor_files.join(files[4]))
    );
    assert!(
        report
            .deleted_editor_files
            .contains(&editor_files.join(files[5]))
    );
    assert!(
        !report
            .deleted_editor_files
            .contains(&editor_files.join(files[3]))
    );
    assert!(editor_files.join("_tAll/123 [Foo].xml").is_file());
    assert!(editor_files.join("_tAll/1234 [Bar_MOD].xml").is_file());
    assert!(editor_files.join("_tAll/123 [NoSuffix].xml").is_file());
    assert!(editor_files.join("_tAll/0456 [Lead_MOD].xml").is_file());
    assert!(outside.is_file(), "outside files are never touched");

    assert_eq!(report.anno_mod_folder, Some(mods.join("BuildMenuGood")));
    assert!(report.build_menu_changed);
    assert!(!mods.join("BuildMenuGood").exists());
    assert!(
        mods.join("BuildMenuLater").is_dir(),
        "loop stops at first match"
    );
    assert!(mods.join("BuildMenuOther").is_dir());
    assert!(mods.join("ProductMod").is_dir());
    assert!(mods.join("NoTag").is_dir());

    // Without FROMANNO the Anno mod folders stay untouched.
    let report = mod_delete(&editor_files, Some(&mods), "123", false).unwrap();
    assert!(report.deleted_editor_files.is_empty());
    assert!(report.anno_mod_folder.is_none());
    assert!(!report.build_menu_changed);
    assert!(mods.join("BuildMenuLater").is_dir());

    let report = mod_delete(&editor_files, Some(&mods), "124", true).unwrap();
    assert_eq!(report.anno_mod_folder, Some(mods.join("BuildMenuOther")));
    assert!(!mods.join("BuildMenuOther").exists());
    assert!(mods.join("BuildMenuLater").is_dir());

    // Leading zeros match the numeric GUID.
    let report = mod_delete(&editor_files, Some(&mods), "0456", true).unwrap();
    assert_eq!(
        report.deleted_editor_files,
        [editor_files.join("_tAll/0456 [Lead_MOD].xml")]
    );

    for bad in ["", "0", "000", "../123", "12*", "abc"] {
        let result = mod_delete(&editor_files, Some(&mods), bad, true);
        assert!(
            matches!(result, Err(ModManagerError::InvalidGuid(_))),
            "GUID {bad:?} must be rejected"
        );
    }
    assert!(editor_files.join("_tAll/1234 [Bar_MOD].xml").is_file());
}

#[test]
fn name_guid_sep_mod_and_tag_helpers() {
    let parsed = mod_name_guid("1010318 [Baumwollweberei].xml").unwrap();
    assert_eq!(
        parsed,
        NameGuid {
            guid: "1010318".to_owned(),
            name: "Baumwollweberei".to_owned()
        }
    );
    let parsed = mod_name_guid("7 [Äpfel & Birnen].XML").unwrap();
    assert_eq!(parsed.name, "Äpfel & Birnen");
    assert_eq!(
        mod_name_guid("7 [NoExtension]").unwrap().name,
        "NoExtension"
    );
    assert!(mod_name_guid("no separator.xml").is_none());
    assert!(mod_name_guid("1 [A [B]].xml").is_none());

    assert_eq!(is_sep_mod("_yard_a"), Some("Ship yard"));
    assert_eq!(is_sep_mod("yard_a"), Some("Ship yard"));
    assert_eq!(is_sep_mod("__0fert_x"), Some("Fertility"));
    assert_eq!(is_sep_mod("trade_x"), Some("Trade route"));
    assert_eq!(is_sep_mod("lst_x"), Some("Effect list"));
    assert_eq!(is_sep_mod("pub_x"), Some("Global"));
    assert_eq!(is_sep_mod("dock_x"), Some("Docklands, Trade"));
    assert_eq!(is_sep_mod("res_x"), Some("Research"));
    assert_eq!(is_sep_mod("0pop_x"), Some("Population"));
    assert_eq!(is_sep_mod("field_x"), Some("Farm Field"));
    assert_eq!(is_sep_mod("YARD_UPPER"), Some("Ship yard"));
    assert_eq!(is_sep_mod("normal_mod"), None);

    let temp = tempfile::tempdir().unwrap();
    let folder = make_mod(temp.path(), "mod", Some("[ModTool]\nProduct\n"), None);
    assert_eq!(mod_read_tag(&folder), "Product");
    let tag = read_mod_tag(&folder).unwrap();
    assert_eq!(tag.line_count, 2);
    let single = make_mod(temp.path(), "single", Some("Trigger\r\n"), None);
    assert_eq!(mod_read_tag(&single), "");
    assert_eq!(read_mod_tag(&single).unwrap().line_count, 1);
    let no_tag = make_mod(temp.path(), "notag", None, None);
    assert_eq!(mod_read_tag(&no_tag), "");
    assert!(read_mod_tag(&no_tag).is_none());
    assert_eq!(mod_read_tag(&temp.path().join("missing")), "");

    assert_eq!(sorter(true), "_");
    assert_eq!(sorter(false), "");
    assert!(validate_mod_folder_name("ok name [1]").is_ok());
    assert!(validate_mod_folder_name("..").is_err());
    assert!(validate_mod_folder_name("CON").is_err());
    assert!(validate_mod_folder_name("a/b").is_err());
}

#[test]
fn underscore_mods_plans_and_applies_renames() {
    let temp = tempfile::tempdir().unwrap();
    let anno = temp.path().join("anno");
    let mods = anno.join("mods");
    let cases = [
        ("pkg_a", "[ModTool]\nMOD package\n"),
        ("_pkg_b", "[ModTool]\nMOD package\n"),
        ("-pkg_c", "[ModTool]\nMOD package\n"),
        ("-__pkg_d", "[ModTool]\nMOD package\n"),
        ("prod", "[ModTool]\nProduct\n"),
        ("_prod2", "[ModTool]\nProduct\n"),
        ("__prod3", "[ModTool]\nProduct\n"),
        ("-prod4", "[ModTool]\nProduct\n"),
        ("-_prod5", "[ModTool]\nProduct\n"),
        ("sess", "[ModTool]\nSessions\n"),
        ("logo", "[ModTool]\nModTool Logo\n"),
        ("conflict", "[ModTool]\nProduct\n"),
        ("_conflict", "[ModTool]\nProduct\n"),
    ];
    for (name, tag) in cases {
        make_mod(&mods, name, Some(tag), None);
    }
    fs::create_dir_all(mods.join(".hidden")).unwrap();
    write_file(&mods.join(".hidden/modtool.tag"), b"[ModTool]\nProduct\n");
    fs::create_dir_all(mods.join("notag")).unwrap();
    write_file(&mods.join("afile.txt"), b"x");

    // Dry run reports the plan without touching the disk.
    let plan = underscore_mods(&anno, &temp.path().join("new_mods"), true, true).unwrap();
    assert!(plan.dry_run);
    let planned: Vec<(&str, &str)> = plan
        .renamed
        .iter()
        .map(|rename| (rename.from.as_str(), rename.to.as_str()))
        .collect();
    assert_eq!(
        planned,
        [
            ("-pkg_c", "-__pkg_c"),
            ("-prod4", "-_prod4"),
            ("pkg_a", "__pkg_a"),
            ("prod", "_prod"),
            ("_pkg_b", "__pkg_b"),
            ("__prod3", "_prod3"),
        ]
    );
    assert!(
        mods.join("pkg_a").is_dir(),
        "dry run leaves folders untouched"
    );
    assert!(plan.unchanged.contains(&"sess".to_owned()));
    assert!(plan.unchanged.contains(&"logo".to_owned()));
    assert!(
        plan.conflicts
            .contains(&modmanager_rename("conflict", "_conflict"))
    );
    assert!(plan.hidden.contains(&".hidden".to_owned()));
    assert!(plan.without_tag.contains(&"notag".to_owned()));

    // Real run applies the same plan.
    let report = underscore_mods(&anno, &temp.path().join("new_mods"), true, false).unwrap();
    assert!(!report.dry_run);
    for (from, to) in [
        ("pkg_a", "__pkg_a"),
        ("_pkg_b", "__pkg_b"),
        ("-pkg_c", "-__pkg_c"),
        ("prod", "_prod"),
        ("__prod3", "_prod3"),
        ("-prod4", "-_prod4"),
    ] {
        assert!(!mods.join(from).exists(), "{from} should have been renamed");
        assert!(mods.join(to).is_dir(), "{to} should exist");
    }
    for unchanged in [
        "-__pkg_d",
        "_prod2",
        "-_prod5",
        "sess",
        "logo",
        "conflict",
        "_conflict",
    ] {
        assert!(mods.join(unchanged).is_dir(), "{unchanged} stays");
    }
    assert!(mods.join("notag").is_dir());
    assert!(mods.join(".hidden").is_dir());
    assert!(mods.join("afile.txt").is_file());
    assert_eq!(
        fs::read_to_string(mods.join("__pkg_a/modtool.tag")).unwrap(),
        "[ModTool]\nMOD package\n"
    );

    // Mode 0 strips leading underscores without adding prefixes.
    let temp0 = tempfile::tempdir().unwrap();
    let anno0 = temp0.path().join("anno");
    let mods0 = anno0.join("mods");
    for (name, tag) in [
        ("pkg_a", "[ModTool]\nMOD package\n"),
        ("_pkg_b", "[ModTool]\nMOD package\n"),
        ("-__pkg_d", "[ModTool]\nMOD package\n"),
        ("prod", "[ModTool]\nProduct\n"),
        ("_prod2", "[ModTool]\nProduct\n"),
        ("__prod3", "[ModTool]\nProduct\n"),
        ("-prod4", "[ModTool]\nProduct\n"),
        ("-_prod5", "[ModTool]\nProduct\n"),
        ("sess", "[ModTool]\nSessions\n"),
    ] {
        make_mod(&mods0, name, Some(tag), None);
    }
    let report0 = underscore_mods_dir(&mods0, false, false).unwrap();
    for (from, to) in [
        ("_pkg_b", "pkg_b"),
        ("-__pkg_d", "-pkg_d"),
        ("_prod2", "prod2"),
        ("__prod3", "prod3"),
        ("-_prod5", "-prod5"),
    ] {
        assert!(!mods0.join(from).exists());
        assert!(mods0.join(to).is_dir(), "{to} should exist in mode 0");
    }
    for unchanged in ["pkg_a", "prod", "-prod4", "sess"] {
        assert!(mods0.join(unchanged).is_dir());
    }
    assert!(report0.renamed.len() >= 5);

    // ModManager applies UNDERSCOREMODS to mods and new_mods.
    let temp_mgr = tempfile::tempdir().unwrap();
    let mgr = ModManager::new(temp_mgr.path(), temp_mgr.path().join("anno"));
    make_mod(&mgr.mods_dir(), "prod", Some("[ModTool]\nProduct\n"), None);
    make_mod(
        &mgr.new_mods_dir,
        "prod",
        Some("[ModTool]\nProduct\n"),
        None,
    );
    let dry = mgr.underscore(true).unwrap();
    assert_eq!(dry.renamed.len(), 2);
    assert!(dry.renamed.iter().all(|rename| rename.to == "_prod"));
    assert!(mgr.mods_dir().join("prod").is_dir());
    let applied = mgr.underscore(false).unwrap();
    assert_eq!(applied.renamed.len(), 2);
    assert!(mgr.mods_dir().join("_prod").is_dir());
    assert!(mgr.new_mods_dir.join("_prod").is_dir());

    // Tag-level target helper.
    let tag = read_mod_tag(&mods0.join("sess")).unwrap();
    assert_eq!(underscore_rename_target("sess", &tag, true), "sess");
}

fn modmanager_rename(from: &str, to: &str) -> modtool_features::modmanager::ModRename {
    modtool_features::modmanager::ModRename {
        from: from.to_owned(),
        to: to.to_owned(),
    }
}

#[test]
fn pickup_mods_copies_assets_icons_and_production_chains() {
    let temp = tempfile::tempdir().unwrap();
    let layout = PickupLayout::new(temp.path());
    let mod_root = &layout.new_mods_dir;

    let assets = r#"<ModOps>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard><GUID>2000000101</GUID><IconFilename>data/modgraphics/icons/icon_my.png</IconFilename></Standard>
        <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard><GUID>2000000199</GUID></Standard>
        <ConstructionCategory><BuildingList>
          <Item><Building>2000000101</Building></Item>
          <Item><Building>0</Building></Item>
          <Item><Building>2000000102</Building></Item>
        </BuildingList></ConstructionCategory>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#;
    let mymod = make_mod(
        mod_root,
        "_mymod",
        Some("[ModTool]\nProduct\n"),
        Some(assets),
    );
    write_file(
        &mymod.join("data/modgraphics/icons/icon_my.png"),
        b"ICON-MY",
    );

    let mut texts = GameTextDictionary::new();
    texts.add_text("2000000101", "My.Product");

    let report = pickup_mods(&layout, &texts, "mymod").unwrap();
    assert_eq!(report.mods_seen, 1);
    assert!(report.mods_skipped.is_empty());
    assert_eq!(report.production_chains.len(), 1);
    assert_eq!(report.production_chains[0].guid, "2000000101");
    assert_eq!(
        report.production_chains[0].value,
        "2000000199;2000000101;2000000102"
    );
    assert_eq!(report.picked.len(), 1);
    let picked = &report.picked[0];
    assert_eq!(picked.mod_folder, "_mymod");
    assert_eq!(picked.guid, "2000000101");
    assert_eq!(picked.template, "Product");
    assert_eq!(picked.content_type, "Product");
    assert_eq!(picked.destination_folder.as_deref(), Some("_pProductsMODs"));
    assert!(!picked.icon_only);
    assert!(picked.icons_copied);
    let product_file = layout
        .editor_files()
        .join("_pProductsMODs/2000000101 [My_Product_MOD].xml");
    let all_file = layout
        .editor_files()
        .join("_tAll/2000000101 [My_Product_MOD].xml");
    assert_eq!(
        picked.editor_files,
        [product_file.clone(), all_file.clone()]
    );
    let copied = fs::read_to_string(&product_file).unwrap();
    assert!(copied.contains("<ModOps>"));
    assert!(copied.contains("<Template>Product</Template>"));
    assert!(copied.contains("<GUID>2000000101</GUID>"));
    assert!(
        !copied.contains("ProductionChain"),
        "only the first ModOp is extracted"
    );
    assert_eq!(fs::read_to_string(&all_file).unwrap(), copied);
    let icon_copy = layout
        .modgraphics()
        .join("data/modgraphics/icons/icon_my.png");
    assert_eq!(fs::read(&icon_copy).unwrap(), b"ICON-MY");
    assert!(mymod.is_dir(), "source mod folder is not deleted");

    // ICONONLY=1 copies only the icon folder but still reports production chains.
    fs::remove_dir_all(layout.editor_files()).unwrap();
    fs::remove_file(&icon_copy).unwrap();
    let report = pickup_mods_internal(&layout, &texts, mod_root, Some("_mymod"), true).unwrap();
    assert_eq!(report.production_chains.len(), 1);
    assert_eq!(report.picked.len(), 1);
    assert!(report.picked[0].icon_only);
    assert!(report.picked[0].icons_copied);
    assert!(report.picked[0].editor_files.is_empty());
    assert!(report.picked[0].destination_folder.is_none());
    assert_eq!(fs::read(&icon_copy).unwrap(), b"ICON-MY");
    assert!(!layout.editor_files().exists());

    // Unknown tag type -> _uUnknownMODs + _tAll + icons.
    let mystery = make_mod(
        mod_root,
        "_mystery",
        Some("[ModTool]\nMystery\n"),
        Some(&product_assets("2000000201", "Product")),
    );
    write_file(
        &mystery.join("data/modgraphics/icons/icon_m.png"),
        b"ICON-M",
    );
    let report = pickup_mods(&layout, &texts, "mystery").unwrap();
    assert_eq!(report.picked.len(), 1);
    assert_eq!(report.picked[0].content_type, "Mystery");
    assert_eq!(
        report.picked[0].destination_folder.as_deref(),
        Some("_uUnknownMODs")
    );
    assert!(report.picked[0].icons_copied);
    assert_eq!(report.picked[0].editor_files.len(), 2);
    assert!(
        report.picked[0].editor_files[0].ends_with("_uUnknownMODs/2000000201 [2000000201_MOD].xml")
    );
    assert!(report.picked[0].editor_files[1].ends_with("_tAll/2000000201 [2000000201_MOD].xml"));

    // Effect list: only _lEffects, no _tAll and no icon copy.
    let fx = make_mod(
        mod_root,
        "_lst_fx",
        Some("[ModTool]\nOther\n"),
        Some(&product_assets("2000000301", "ItemEffectTargetPool")),
    );
    write_file(&fx.join("data/modgraphics/icons/icon_fx.png"), b"ICON-FX");
    let report = pickup_mods(&layout, &texts, "lst_fx").unwrap();
    assert_eq!(report.picked.len(), 1);
    assert_eq!(report.picked[0].content_type, "Effect List");
    assert_eq!(
        report.picked[0].destination_folder.as_deref(),
        Some("_lEffects")
    );
    assert_eq!(report.picked[0].editor_files.len(), 1);
    assert!(
        report.picked[0].editor_files[0].ends_with("_lEffects/2000000301 [2000000301_MOD].xml")
    );
    assert!(!report.picked[0].icons_copied);
    assert!(
        !layout
            .modgraphics()
            .join("data/modgraphics/icons/icon_fx.png")
            .exists()
    );

    // Tag type is matched case-insensitively ("effect list" -> _lEffects).
    make_mod(
        mod_root,
        "_fx2",
        Some("[ModTool]\neffect list\n"),
        Some(&product_assets("2000000302", "ItemEffectTargetPool")),
    );
    let report = pickup_mods(&layout, &texts, "fx2").unwrap();
    assert_eq!(
        report.picked[0].destination_folder.as_deref(),
        Some("_lEffects")
    );
    assert_eq!(report.picked[0].editor_files.len(), 1);

    // Empty display name: no copy, warning recorded.
    make_mod(
        mod_root,
        "_empty",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("2000000999", "Product")),
    );
    texts.add_text("2000000999", "");
    let report = pickup_mods(&layout, &texts, "empty").unwrap();
    assert!(report.picked.is_empty());
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("empty display name"))
    );

    // Unsafe GUID in XML is rejected without writing outside EditorFiles.
    make_mod(
        mod_root,
        "_badguid",
        Some("[ModTool]\nProduct\n"),
        Some(&product_assets("../escape", "Product")),
    );
    let report = pickup_mods(&layout, &texts, "badguid").unwrap();
    assert!(report.picked.is_empty());
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("unsafe GUID"))
    );
    assert!(!layout.app_dir.join("escape").exists());

    // Scanning the whole root: missing assets folders are skipped.
    make_mod(mod_root, "_noassets", Some("[ModTool]\nProduct\n"), None);
    fs::create_dir_all(layout.editor_files()).unwrap();
    let report = pickup_mods_internal(&layout, &texts, mod_root, None, false).unwrap();
    assert_eq!(report.mods_seen, 6);
    assert!(report.mods_skipped.contains(&"_noassets".to_owned()));
    assert_eq!(report.picked.len(), 4);
    assert_eq!(report.warnings.len(), 2);

    // Folder-name safety.
    assert!(matches!(
        pickup_mods(&layout, &texts, "../escape"),
        Err(ModManagerError::InvalidFolderName(_))
    ));
    assert!(matches!(
        pickup_mods_internal(&layout, &texts, mod_root, Some("a/b"), false),
        Err(ModManagerError::InvalidFolderName(_))
    ));

    // Pickup switch table.
    assert_eq!(pickup_folder("Product"), "_pProductsMODs");
    assert_eq!(pickup_folder("Farm"), "_tFarmsMODs");
    assert_eq!(pickup_folder("Factory"), "_tFactoriesMODs");
    assert_eq!(pickup_folder("Item"), "_iItemsMODs");
    assert_eq!(pickup_folder("Vehicle"), "_sShipsMODs");
    assert_eq!(pickup_folder("Public"), "_tPublicMODs");
    assert_eq!(pickup_folder("Farm Field"), "_tFarmfieldsMODs");
    assert_eq!(pickup_folder("effect list"), "_lEffects");
    assert_eq!(pickup_folder("anything else"), "_uUnknownMODs");
}

#[test]
fn pickup_mods_real_shipped_mods() {
    let shipped = modtool_root();
    let research = shipped.join("EditorFiles/ResearchFeature");
    if research.is_dir() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PickupLayout::new(temp.path());
        let texts = GameTextDictionary::new();
        let report = pickup_mods_internal(
            &layout,
            &texts,
            &shipped.join("EditorFiles"),
            Some("ResearchFeature"),
            false,
        )
        .unwrap();
        assert_eq!(report.mods_seen, 1);
        assert_eq!(report.production_chains.len(), 1);
        assert_eq!(report.production_chains[0].guid, "2000006000");
        assert_eq!(report.production_chains[0].value, "2000006010");
        assert_eq!(report.picked.len(), 1);
        let picked = &report.picked[0];
        assert_eq!(picked.guid, "2000006000");
        assert_eq!(picked.template, "FactoryBuilding7_BuildPermit");
        assert_eq!(picked.content_type, "");
        assert_eq!(picked.destination_folder.as_deref(), Some("_uUnknownMODs"));
        assert!(picked.icons_copied);
        assert_eq!(picked.editor_files.len(), 2);
        assert!(picked.editor_files[0].is_file());
        assert!(
            layout
                .modgraphics()
                .join("data/modgraphics/icons/icon_chocolate.png")
                .is_file()
        );
        let copied = fs::read_to_string(&picked.editor_files[0]).unwrap();
        assert!(copied.contains("<Template>FactoryBuilding7_BuildPermit</Template>"));
        assert!(copied.contains("<GUID>2000006000</GUID>"));
        assert!(!copied.contains("<Template>ProductionChain</Template>"));
    }

    let res = shipped.join("res");
    if res
        .join("zzzTrigger/data/config/export/main/asset/assets.xml")
        .is_file()
    {
        let temp = tempfile::tempdir().unwrap();
        let layout = PickupLayout::new(temp.path());
        let texts = GameTextDictionary::new();
        let report =
            pickup_mods_internal(&layout, &texts, &res, Some("zzzTrigger"), false).unwrap();
        assert_eq!(report.mods_seen, 1);
        assert!(report.production_chains.is_empty());
        assert_eq!(report.picked.len(), 1);
        let picked = &report.picked[0];
        assert_eq!(picked.guid, "2100000001");
        assert_eq!(picked.template, "Trigger");
        assert_eq!(picked.content_type, "");
        assert_eq!(picked.destination_folder.as_deref(), Some("_uUnknownMODs"));
        assert!(!picked.icons_copied);
        assert_eq!(picked.editor_files.len(), 2);
        assert!(picked.editor_files[0].ends_with("_uUnknownMODs/2100000001 [2100000001_MOD].xml"));
        assert!(
            fs::read_to_string(&picked.editor_files[0])
                .unwrap()
                .contains("2100000001")
        );
    }
    let pendler = res.join("pendler_workforce");
    if pendler.is_dir() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PickupLayout::new(temp.path());
        let texts = GameTextDictionary::new();
        let report =
            pickup_mods_internal(&layout, &texts, &res, Some("pendler_workforce"), false).unwrap();
        assert_eq!(report.mods_seen, 1);
        assert!(
            report.picked.is_empty(),
            "mods without ModOp/Asset are not picked"
        );
    }
    let bonus = res.join("BonusMods/Bad language filter removed");
    if bonus.is_dir() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PickupLayout::new(temp.path());
        let texts = GameTextDictionary::new();
        let report = pickup_mods_internal(
            &layout,
            &texts,
            &res.join("BonusMods"),
            Some("Bad language filter removed"),
            false,
        )
        .unwrap();
        assert_eq!(report.mods_seen, 0);
        assert_eq!(
            report.mods_skipped,
            ["Bad language filter removed".to_owned()]
        );
    }
}

#[test]
fn modmanager_active_passive_source_operations() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let anno = temp.path().join("Anno");
    let mgr = ModManager::new(&app, &anno);
    assert_eq!(mgr.sorter(), "_");
    assert_eq!(mgr.language, "german");
    assert_eq!(mgr.new_mods_dir, app.join("new_mods"));
    assert_eq!(mgr.packages_dir, app.join("new_mods_packages"));
    assert_eq!(mgr.bonus_mods_dir, app.join("res/BonusMods"));
    assert_eq!(mgr.mods_dir(), anno.join("mods"));

    let packages = &mgr.packages_dir;
    let pkg_plain = make_mod(
        packages,
        "pkg_plain",
        Some("[ModTool]\nMOD package\n"),
        Some("<ModOps/>"),
    );
    write_file(&pkg_plain.join("package_dir.txt"), b"pkg_plain\n");
    let pkg_mod = make_mod(
        packages,
        "pkg_mod",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );
    write_file(&pkg_mod.join("data/file.txt"), b"hello");

    // Names in the game's mods folder: packages load before single mods.
    assert_eq!(mgr.target_name(&pkg_plain, false), "-__pkg_plain");
    assert_eq!(mgr.target_name(&pkg_plain, true), "__pkg_plain");
    assert_eq!(mgr.target_name(&pkg_mod, true), "_pkg_mod");
    assert_eq!(mgr.target_name(&packages.join("__pkg_mod"), true), "_pkg_mod");
    let unsorted = mgr.clone().with_modtool_first(false);
    assert_eq!(unsorted.target_name(&pkg_plain, false), "-pkg_plain");
    assert_eq!(unsorted.target_name(&packages.join("_x"), true), "x");
    let package = [("modtool.tag", "[ModTool]\nMOD package\n"), ("package_dir.txt", "pkg_plain\n")];
    for name in ["-__pkg_plain", "__pkg_plain"] {
        for (file, text) in package {
            write_file(&mgr.mods_dir().join(name).join(file), text.as_bytes());
        }
    }
    make_mod(
        &mgr.mods_dir(),
        "_pkg_mod",
        Some("[ModTool]\nProduct\n"),
        Some("<ModOps/>"),
    );

    // Deactivate / activate moves between `name` and `-name`.
    let moved = mgr.set_mod_active("_pkg_mod", false, false).unwrap();
    assert_eq!(moved.from, mgr.mods_dir().join("_pkg_mod"));
    assert_eq!(moved.to, mgr.mods_dir().join("-_pkg_mod"));
    assert!(!moved.replaced_existing);
    assert!(moved.to.is_dir());
    assert!(!moved.from.exists());
    assert!(matches!(
        mgr.set_mod_active("-_pkg_mod", false, false),
        Err(ModManagerError::AlreadyPassive(_))
    ));
    let moved = mgr.set_mod_active("-_pkg_mod", true, false).unwrap();
    assert_eq!(moved.to, mgr.mods_dir().join("_pkg_mod"));
    assert!(matches!(
        mgr.set_mod_active("_pkg_mod", true, false),
        Err(ModManagerError::NotPassive(_))
    ));

    // Explicit overwrite removes the active target first.
    let old_passive = make_mod(
        &mgr.mods_dir(),
        "-pkg_swap",
        Some("[ModTool]\nProduct\n"),
        None,
    );
    write_file(&old_passive.join("marker.txt"), b"passive");
    let active = make_mod(
        &mgr.mods_dir(),
        "pkg_swap",
        Some("[ModTool]\nProduct\n"),
        None,
    );
    write_file(&active.join("marker.txt"), b"active");
    assert!(matches!(
        mgr.set_mod_active("-pkg_swap", true, false),
        Err(ModManagerError::DestinationExists(_))
    ));
    assert!(old_passive.is_dir() && active.is_dir());
    let moved = mgr.set_mod_active("-pkg_swap", true, true).unwrap();
    assert!(moved.replaced_existing);
    assert_eq!(fs::read(moved.to.join("marker.txt")).unwrap(), b"passive");
    assert!(!old_passive.exists());
    assert!(matches!(
        mgr.set_mod_active("-", true, false),
        Err(ModManagerError::InvalidFolderName(_)) | Err(ModManagerError::ModNotFound(_))
    ));

    // Rename and delete guards.
    let renamed = mgr
        .rename_mod(&mgr.mods_dir(), "_pkg_mod", "renamed_mod")
        .unwrap();
    assert_eq!(renamed.to, mgr.mods_dir().join("renamed_mod"));
    assert!(renamed.to.is_dir());
    assert!(matches!(
        mgr.rename_mod(&mgr.mods_dir(), "renamed_mod", "__pkg_plain"),
        Err(ModManagerError::DestinationExists(_))
    ));
    mgr.rename_mod(&mgr.mods_dir(), "renamed_mod", "Renamed_Mod")
        .unwrap();
    assert!(
        fs::read_dir(mgr.mods_dir())
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name() == "Renamed_Mod"),
        "only the case changes"
    );
    assert!(matches!(
        mgr.rename_mod(&mgr.mods_dir(), "renamed_mod", "../escape"),
        Err(ModManagerError::InvalidFolderName(_))
    ));
    assert!(matches!(
        mgr.rename_mod(&mgr.mods_dir(), "missing", "new"),
        Err(ModManagerError::ModNotFound(_))
    ));
    let deleted = mgr
        .delete_mod_folder(&mgr.mods_dir(), "renamed_mod")
        .unwrap();
    assert_eq!(deleted, mgr.mods_dir().join("renamed_mod"));
    assert!(!deleted.exists());
    assert!(matches!(
        mgr.delete_mod_folder(&mgr.mods_dir(), "../outside"),
        Err(ModManagerError::InvalidFolderName(_))
    ));
    assert!(matches!(
        mgr.delete_mod_folder(&mgr.mods_dir(), "missing"),
        Err(ModManagerError::ModNotFound(_))
    ));

    // Loader cache cleanup.
    write_file(&mgr.mods_dir().join(".cache/entry.bin"), b"x");
    assert!(mgr.clear_loader_cache().unwrap());
    assert!(!mgr.mods_dir().join(".cache").exists());
    assert!(!mgr.clear_loader_cache().unwrap());

    // Description read/write.
    let desc = mgr
        .save_description(packages, "pkg_mod", "Line one\nLine two")
        .unwrap();
    assert_eq!(desc, pkg_mod.join("modtool.desc"));
    assert_eq!(
        mgr.read_description(packages, "pkg_mod")
            .unwrap()
            .as_deref(),
        Some("Line one\r\nLine two\r\n")
    );
    assert_eq!(mgr.read_description(packages, "pkg_plain").unwrap(), None);
    assert_eq!(mgr.read_description(packages, "missing").unwrap(), None);
    assert!(mgr.save_description(packages, "missing", "x").is_err());

    // Lists use the manager's SORTER().
    let lists = mgr.lists(0, Some(packages));
    let active: Vec<&str> = lists
        .active
        .as_ref()
        .unwrap()
        .iter()
        .map(|entry| entry.folder_name.as_str())
        .collect();
    assert_eq!(active, ["pkg_swap", "__pkg_plain"]);
    let passive: Vec<&str> = lists
        .passive
        .as_ref()
        .unwrap()
        .iter()
        .map(|entry| entry.folder_name.as_str())
        .collect();
    assert_eq!(passive, ["-__pkg_plain"]);
    let lists = mgr.lists(3, Some(packages));
    let source: Vec<&str> = lists
        .source
        .as_ref()
        .unwrap()
        .iter()
        .map(|entry| entry.folder_name.as_str())
        .collect();
    assert_eq!(source, ["pkg_mod", "pkg_plain"]);
    assert_eq!(
        lists
            .source
            .as_ref()
            .unwrap()
            .iter()
            .find(|entry| entry.folder_name == "pkg_plain")
            .unwrap()
            .info
            .content_type,
        "MOD package"
    );

    // Compatibility loads from res/unsupported.guid.
    assert!(matches!(
        mgr.compatibility(),
        Err(ModManagerError::Io { .. })
    ));
    write_file(&mgr.res_dir().join("unsupported.guid"), b"24116\n");
    let compatibility = mgr.compatibility().unwrap();
    assert!(!compatibility.is_compatible("24116"));
}

#[test]
fn mod_collect_fix_mod_rewrites_all_occurrences_and_keeps_backups() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let folder = root.join("alien");
    let texts_path = folder.join("data/config/gui/texts_english.xml");
    let texts_original =
        b"<Translations><Text><GUID>1400000001</GUID><Text>Old \xE4</Text></Text><Text><GUID>1400000001</GUID><Text>Again</Text></Text><Text><GUID>1400000002</GUID><Text>Two</Text></Text></Translations>".to_vec();
    write_file(&texts_path, &texts_original);
    let assets_path = assets_xml_in(&folder);
    let assets_original = r#"<ModOps><ModOp GUID="1400000001" Type="Replace"><Asset><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp><ModOp GUID='1400000002' Type="add"><Asset><Values><X>1400000002</X></Values></Asset></ModOp></ModOps>"#;
    write_file(&assets_path, assets_original.as_bytes());

    let mapping = vec![
        ("1400000001".to_owned(), "2000100001".to_owned()),
        ("1400000002".to_owned(), "2000100002".to_owned()),
        ("1400000003".to_owned(), "2000100003".to_owned()),
    ];
    let outcome = mod_collect_fix_mod(root, "alien", &mapping, "english").unwrap();
    let ModFixOutcome::Fixed(report) = outcome else {
        panic!("expected Fixed, got {outcome:?}");
    };
    assert_eq!(report.texts_file, texts_path);
    assert_eq!(
        report.texts_replacements, 3,
        "all occurrences, not just first line"
    );
    assert_eq!(report.assets_file.as_ref(), Some(&assets_path));
    assert_eq!(report.assets_replacements, 4);
    let texts_backup = PathBuf::from(format!("{}.guid", texts_path.display()));
    let assets_backup = PathBuf::from(format!("{}.guid", assets_path.display()));
    assert_eq!(
        report.backups_created,
        [texts_backup.clone(), assets_backup.clone()]
    );
    assert_eq!(fs::read(&texts_backup).unwrap(), texts_original);
    assert_eq!(
        fs::read(&assets_backup).unwrap(),
        assets_original.as_bytes()
    );

    let expected_texts = b"<Translations><Text><GUID>2000100001</GUID><Text>Old \xE4</Text></Text><Text><GUID>2000100001</GUID><Text>Again</Text></Text><Text><GUID>2000100002</GUID><Text>Two</Text></Text></Translations>";
    assert_eq!(
        fs::read(&texts_path).unwrap(),
        expected_texts,
        "0xE4 byte preserved"
    );
    let expected_assets = r#"<ModOps><ModOp GUID="2000100001" Type="Replace"><Asset><Values><Standard><GUID>2000100001</GUID></Standard></Values></Asset></ModOp><ModOp GUID='2000100002' Type="add"><Asset><Values><X>2000100002</X></Values></Asset></ModOp></ModOps>"#;
    assert_eq!(fs::read_to_string(&assets_path).unwrap(), expected_assets);

    // No `.in` scratch files remain in the gui/asset folders.
    for folder_path in [
        folder.join("data/config/gui"),
        folder.join("data/config/export/main/asset"),
    ] {
        for entry in fs::read_dir(&folder_path).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!name.ends_with(".in"), "leftover .in file: {name}");
        }
    }

    // Second run: replacements are zero and existing backups stay untouched.
    let outcome = mod_collect_fix_mod(root, "alien", &mapping, "english").unwrap();
    let ModFixOutcome::Fixed(report) = outcome else {
        panic!("expected Fixed on second run");
    };
    assert_eq!(report.texts_replacements, 0);
    assert_eq!(report.assets_replacements, 0);
    assert!(report.backups_created.is_empty());
    assert_eq!(fs::read(&texts_backup).unwrap(), texts_original);

    // Skip paths.
    make_mod(
        root,
        "tagged",
        Some("[ModTool]\nProduct\n"),
        Some(assets_original),
    );
    write_file(
        &root.join("tagged/data/config/gui/texts_english.xml"),
        b"<Translations/>",
    );
    assert_eq!(
        mod_collect_fix_mod(root, "tagged", &mapping, "english").unwrap(),
        ModFixOutcome::Skipped(ModFixSkip::HasModToolTag)
    );
    for name in ["-disabled", ".hidden"] {
        let folder = make_mod(root, name, None, Some(assets_original));
        write_file(
            &folder.join("data/config/gui/texts_english.xml"),
            b"<Translations/>",
        );
        assert_eq!(
            mod_collect_fix_mod(root, name, &mapping, "english").unwrap(),
            ModFixOutcome::Skipped(ModFixSkip::HiddenOrDisabled)
        );
        assert_eq!(
            fs::read_to_string(assets_xml_in(&folder)).unwrap(),
            assets_original
        );
    }
    let notexts = make_mod(root, "notexts", None, Some(assets_original));
    assert_eq!(
        mod_collect_fix_mod(root, "notexts", &mapping, "english").unwrap(),
        ModFixOutcome::Skipped(ModFixSkip::MissingTexts)
    );
    assert_eq!(
        fs::read_to_string(assets_xml_in(&notexts)).unwrap(),
        assets_original,
        "assets untouched when texts are missing"
    );

    // Missing assets.xml: texts are still fixed and reported.
    let texts_only = make_mod(root, "texts_only", None, None);
    write_file(
        &texts_only.join("data/config/gui/texts_english.xml"),
        b"<Translations><Text><GUID>1400000001</GUID></Text></Translations>",
    );
    let outcome = mod_collect_fix_mod(root, "texts_only", &mapping, "english").unwrap();
    let ModFixOutcome::Fixed(report) = outcome else {
        panic!("expected Fixed without assets");
    };
    assert_eq!(report.texts_replacements, 1);
    assert!(report.assets_file.is_none());
    assert_eq!(report.assets_replacements, 0);
    assert_eq!(report.backups_created.len(), 1);

    assert!(matches!(
        mod_collect_fix_mod(root, "../escape", &mapping, "english"),
        Err(ModManagerError::InvalidFolderName(_))
    ));
    assert!(matches!(
        mod_collect_fix_mod(root, "texts_only", &mapping, "../english"),
        Err(ModManagerError::InvalidFolderName(_))
    ));

    // ModManager::fix_mod_guids uses the configured language.
    let mgr = ModManager::new(temp.path().join("app"), temp.path().join("anno"))
        .with_language("english")
        .with_modtool_first(false);
    assert_eq!(mgr.sorter(), "");
    let other = make_mod(root, "mgrmod", None, None);
    write_file(
        &other.join("data/config/gui/texts_english.xml"),
        b"<Translations><Text><GUID>1400000001</GUID></Text></Translations>",
    );
    let outcome = mgr.fix_mod_guids(root, "mgrmod", &mapping).unwrap();
    match outcome {
        ModFixOutcome::Fixed(report) => {
            assert_eq!(report.texts_replacements, 1);
            assert_eq!(
                fs::read_to_string(&report.texts_file).unwrap(),
                "<Translations><Text><GUID>2000100001</GUID></Text></Translations>"
            );
        }
        ModFixOutcome::Skipped(reason) => panic!("unexpected skip {reason:?}"),
    }
}

#[test]
fn mod_fix_real_legacy_tag_fixtures_are_classified() {
    // Sanity on a real shipped tag: res/zzzTrigger has a one-line tag and a
    // real modinfo.Json, so origin is ModTool, content type is empty.
    let res = modtool_root().join("res");
    if !res.join("zzzTrigger/modtool.tag").is_file() {
        return;
    }
    let info = get_mod_type(&res, "zzzTrigger", true).unwrap();
    assert_eq!(info.origin, ModOrigin::ModTool);
    assert_eq!(info.content_type, "");
    assert_eq!(mod_read_tag(&res.join("zzzTrigger")), "");
    assert!(info.modinfo.is_some());
}

#[test]
fn get_anno_mods_filters_hidden_disabled_and_modtool_tags() {
    let temp = tempfile::tempdir().unwrap();
    let anno = temp.path().join("Anno");
    let mods = anno.join("mods");
    write_file(
        &mods.join("000_active_mod/modtool.tag"),
        b"[ModTool]\nProduct\n",
    );
    write_file(&mods.join("CaseTag/MODTOOL.TAG"), b"[ModTool]\nFarm\n");
    fs::create_dir_all(mods.join("tagless_mod")).unwrap();
    write_file(&mods.join("plain_file.txt"), b"file entry");
    write_file(
        &mods.join("-disabled_mod/modtool.tag"),
        b"[ModTool]\nProduct\n",
    );
    write_file(
        &mods.join(".hidden_mod/modtool.tag"),
        b"[ModTool]\nProduct\n",
    );

    let all = get_anno_mods(&anno, AnnoModsFilter::All);
    assert_eq!(
        all,
        ["000_active_mod", "CaseTag", "plain_file.txt", "tagless_mod"]
    );
    assert_eq!(anno_mods(&anno), all);
    assert_eq!(
        get_anno_mods(&anno, AnnoModsFilter::WithModToolTag),
        ["000_active_mod", "CaseTag"]
    );
    assert_eq!(
        get_anno_mods(&anno, AnnoModsFilter::WithoutModToolTag),
        ["plain_file.txt", "tagless_mod"]
    );

    // $TYPE integer mapping.
    for filter in [
        AnnoModsFilter::All,
        AnnoModsFilter::WithModToolTag,
        AnnoModsFilter::WithoutModToolTag,
    ] {
        assert_eq!(
            AnnoModsFilter::from_autoit_type(filter.autoit_type()),
            Some(filter)
        );
    }
    assert_eq!(AnnoModsFilter::from_autoit_type(-1), None);
    assert_eq!(AnnoModsFilter::from_autoit_type(3), None);

    // Missing mods folder: every filter is empty.
    let empty = temp.path().join("NoMods");
    for filter in [
        AnnoModsFilter::All,
        AnnoModsFilter::WithModToolTag,
        AnnoModsFilter::WithoutModToolTag,
    ] {
        assert!(get_anno_mods(&empty, filter).is_empty());
    }
}

const SPLITMOD_ASSETS_XML: &str = "<?xml version=\"1.0\"?>\r\n\
<ModOps>\r\n\
  <!-- <ModOp GUID=\"114341\" Type=\"addNextSibling\" Path=\"/Values/ConstructionCategory\" /> -->\r\n\
  <!-- comment block\r\n\
  <ModOp GUID=\"1\" Type=\"addNextSibling\" Path=\"/Values/ConstructionCategory\" />\r\n\
  -->\r\n\
  <ModOp GUID=\"114341\" Type=\"addNextSibling\" Path=\"/Values/Building/ConstructionCategory\" />\r\n\
  <ModOp GUID=\"601470\" Type=\"add\" Path=\"/Values/PopulationLevel7/PopulationInputs\" />\r\n\
  <ModOp GUID=\"999\" Type=\"add\" Path=\"/Values/Building/SomethingElse\" />\r\n\
  <ModOp GUID=\"114341\" Type=\"addNextSibling\">\r\n\
    <Asset>\r\n\
      <Template>Product</Template>\r\n\
      <Values><Standard><GUID>2000000001</GUID></Standard></Values>\r\n\
    </Asset>\r\n\
  </ModOp>\r\n\
  <ModOp GUID=\"114341\" Type=\"addNextSibling\">\r\n\
    <Asset>\r\n\
      <Template>PopulationLevel7</Template>\r\n\
      <Values><Standard><GUID>7001</GUID></Standard></Values>\r\n\
    </Asset>\r\n\
  </ModOp>\r\n\
  <ModOp GUID=\"601470\" Type=\"add\" Path=\"/Values/PopulationLevel7/PopulationInputs\">one-line payload</ModOp>\r\n\
  <ModOp GUID=\"601470\" Type=\"add\" Path=\"/Values/PopulationLevel7/PopulationInputs\">\r\n\
    <Item><Product>1010253</Product></Item>\r\n\
  </ModOp>\r\n\
</ModOps>\r\n";

#[test]
fn split_mod_filters_probes_and_writes_temp_files_only() {
    let filtered = filter_split_mod_xml(SPLITMOD_ASSETS_XML);
    assert_eq!(filtered.kept.len(), 5, "{filtered:?}");
    assert_eq!(filtered.dropped, 2);
    assert_eq!(filtered.unparsed, 0);
    assert_eq!(filtered.comment_blocks_skipped, 2);
    for document in &filtered.kept {
        assert!(document.starts_with("<ModOps>\n"), "{document}");
        assert!(document.ends_with("</ModOps>\n"), "{document}");
    }
    assert!(filtered.kept[0].contains("ConstructionCategory"));
    assert!(filtered.kept[1].contains(
        "<ModOp GUID=\"601470\" Type=\"add\" Path=\"/Values/PopulationLevel7/PopulationInputs\" />"
    ));
    assert!(filtered.kept[2].contains("<Template>PopulationLevel7</Template>"));
    assert!(filtered.kept[2].contains("<GUID>7001</GUID>"));
    // Fixed: a non-self-closing single-line ModOp keeps its payload instead
    // of being truncated to a lone </ModOp>.
    assert!(filtered.kept[3].contains("one-line payload"));
    assert!(filtered.kept[4].contains("<Item><Product>1010253</Product></Item>"));
    assert!(
        filtered
            .kept
            .iter()
            .all(|document| !document.contains("SomethingElse")
                && !document.contains("<Template>Product</Template>"))
    );

    let temp = tempfile::tempdir().unwrap();
    let mods_root = temp.path().join("Anno/mods");
    let mod_dir = mods_root.join("testmod");
    let assets = assets_xml_in(&mod_dir);
    write_file(&assets, SPLITMOD_ASSETS_XML.as_bytes());
    let report = split_mod(&mods_root, "testmod", temp.path(), None).unwrap();
    assert_eq!(report.mod_folder, "testmod");
    assert_eq!(report.assets_path, assets);
    assert_eq!(report.output_dir, temp.path().join("splitmods"));
    assert_eq!(report.kept, 5);
    assert_eq!(report.dropped, 2);
    assert_eq!(report.unparsed, 0);
    assert_eq!(report.comment_blocks_skipped, 2);
    assert_eq!(report.files.len(), 5);
    for (index, path) in report.files.iter().enumerate() {
        assert_eq!(
            path.file_name().unwrap().to_string_lossy(),
            format!("testmod{index:04}.xml")
        );
        assert!(path.starts_with(temp.path().join("splitmods")));
        assert_eq!(fs::read_to_string(path).unwrap(), filtered.kept[index]);
    }
    assert!(!report.output_dir.join("testmod0005.xml").exists());
    // Source assets.xml is only read, never modified.
    assert_eq!(fs::read_to_string(&assets).unwrap(), SPLITMOD_ASSETS_XML);

    // Unparsed candidate (DTD is refused by the tolerant parser): counted and
    // never written as a stray file.
    let bad_xml = "<ModOps>\n<ModOp GUID=\"1\" Path=\"/Values/PopulationInputs\" /><!DOCTYPE ModOps>\n</ModOps>\n";
    let bad = filter_split_mod_xml(bad_xml);
    assert_eq!(bad.kept.len(), 0);
    assert_eq!(bad.unparsed, 1);
    assert_eq!(bad.dropped, 0);

    // Missing assets.xml -> ModNotFound (legacy returned 0).
    fs::create_dir_all(mods_root.join("empty_mod")).unwrap();
    assert!(matches!(
        split_mod(&mods_root, "empty_mod", temp.path(), None),
        Err(ModManagerError::ModNotFound(_))
    ));
    // Path traversal / non-component folder names are rejected.
    for bad_name in ["../escape", "a/b", "a\\b", "", "."] {
        assert!(
            matches!(
                split_mod(&mods_root, bad_name, temp.path(), None),
                Err(ModManagerError::InvalidFolderName(_))
            ),
            "{bad_name:?}"
        );
    }
}

#[test]
fn split_mod_patches_org_file_in_process_instead_of_xmltest() {
    let temp = tempfile::tempdir().unwrap();
    let mods_root = temp.path().join("Anno/mods");
    let assets_xml = "<?xml version=\"1.0\"?>\n\
<ModOps>\n\
  <ModOp GUID=\"601470\" Type=\"add\" Path=\"/Values/PopulationLevel7/PopulationInputs\">\n\
    <Item><Product>1010253</Product></Item>\n\
  </ModOp>\n\
  <ModOp GUID=\"999\" Type=\"add\" Path=\"/Values/Unrelated\" />\n\
</ModOps>\n";
    write_file(
        &assets_xml_in(&mods_root.join("patchmod")),
        assets_xml.as_bytes(),
    );
    let org_path = temp.path().join("000000 BuildMenus.xml");
    let org_xml = "<ModOps>\n\
  <ModOp GUID=\"114341\" Type=\"replace\" Path=\"/\">\n\
    <Asset>\n\
      <Template>PopulationLevel7</Template>\n\
      <Values>\n\
        <Standard><GUID>601470</GUID></Standard>\n\
        <PopulationLevel7><PopulationInputs></PopulationInputs></PopulationLevel7>\n\
      </Values>\n\
    </Asset>\n\
  </ModOp>\n\
</ModOps>\n";
    write_file(&org_path, org_xml.as_bytes());
    let report = split_mod(&mods_root, "patchmod", temp.path(), Some(&org_path)).unwrap();
    assert_eq!(report.kept, 1);
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.org_file.as_deref(), Some(org_path.as_path()));
    assert_eq!(report.ops_applied, 1, "{report:?}");
    assert_eq!(report.ops_skipped_no_match, 0);
    assert_eq!(report.ops_skipped_unsupported, 0);
    assert!(report.patch_warnings.is_empty(), "{report:?}");
    let patched = fs::read_to_string(&org_path).unwrap();
    assert!(patched.contains("<Product>1010253</Product>"), "{patched}");
    assert!(patched.contains("<GUID>601470</GUID>"), "{patched}");

    // Unreadable/missing ORGFILE: split files are still produced and the
    // patch problem is reported as a warning.
    let report = split_mod(
        &mods_root,
        "patchmod",
        temp.path(),
        Some(&temp.path().join("missing-buildmenu.xml")),
    )
    .unwrap();
    assert_eq!(report.kept, 1);
    assert_eq!(report.ops_applied, 0);
    assert!(!report.patch_warnings.is_empty(), "{report:?}");
}

#[test]
fn composer_type_uses_the_name_then_the_template() {
    let dir = tempfile::tempdir().unwrap();
    let assets = |name: &str, xml: &str| make_mod(dir.path(), name, None, Some(xml));
    let product = "<ModOps><ModOp><Asset><Template>Product</Template></Asset></ModOp></ModOps>";
    assert_eq!(composer_type(&assets("_yard_ships", product)), "Ship yard");
    assert_eq!(composer_type(&assets("_bread", product)), "Product");
    let fertility = "<ModOps><ModOp><AllowedFertilities><Item><Fertility>1</Fertility></Item></AllowedFertilities></ModOp></ModOps>";
    assert_eq!(composer_type(&assets("_soil", fertility)), "Fertility");
    assert_eq!(composer_type(&dir.path().join("missing")), "");
}

#[test]
fn underscore_mods_continues_after_a_mod_that_is_in_use() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    for name in ["a", "b"] {
        make_mod(dir.path(), name, Some("[ModTool]\nProduct\n"), None);
    }
    let in_use = dir.path().join("a/open.txt");
    write_file(&in_use, b"");
    let _open = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(in_use)
        .unwrap();
    let report = underscore_mods_dir(dir.path(), true, false).unwrap();
    assert_eq!(report.conflicts, [modmanager_rename("a", "_a")]);
    assert_eq!(report.renamed, [modmanager_rename("b", "_b")]);
    assert!(dir.path().join("a").is_dir());
}
