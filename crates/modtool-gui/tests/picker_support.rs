//! Tests for the shared editor picker helpers (`src/picker_support.rs`):
//! `EditorFiles` list-cache reading, QuickLoad filter expansion, TEXTFORID
//! name resolution and the `QUICKFROMDICT`-backed picker options.

use std::fs;
use std::path::PathBuf;

use modtool_gui::form::Lang;
use modtool_gui::picker_support::{
    PickerEntry, apply_texts, filter_folders, list_cache_entries, list_cache_entries_in,
    list_filter_entries, pick_entries, pick_from_filter, pick_from_id_cache, pick_guids,
    read_id_cache,
};
use modtool_gui::pickers::QuickFromDictDialog;
use modtool_gui::resources::Resources;
use modtool_gui::texts::GameTexts;

fn shipped_editor_files() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/EditorFiles")
}

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn synthetic_texts(pairs: &[(&str, &str)]) -> GameTexts {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("texts_test.xml");
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><TextExport><Texts>");
    for (guid, text) in pairs {
        xml.push_str(&format!(
            "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"
        ));
    }
    xml.push_str("</Texts></TextExport>");
    fs::write(&path, xml).expect("write texts");
    GameTexts::load(&path).expect("load synthetic texts")
}

#[test]
fn lists_shipped_editor_files_caches_read_only() {
    let ef = shipped_editor_files();
    if !ef.is_dir() {
        eprintln!("SKIP: shipped EditorFiles missing");
        return;
    }
    // `_lWorkforce` and `_pProductsRaw` are shipped list caches with
    // `GUID [Name].xml` entries.
    let workforce = list_cache_entries_in(&ef, "_lWorkforce");
    assert!(!workforce.is_empty(), "_lWorkforce entries");
    let mut guids: Vec<&str> = workforce.iter().map(|e| e.guid.as_str()).collect();
    let unique = {
        let mut sorted = guids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        sorted.len()
    };
    assert_eq!(guids.len(), unique, "entries de-duplicated by GUID");
    assert!(workforce.iter().all(|e| !e.guid.is_empty()));
    guids.clear();

    let products = list_cache_entries_in(&ef, "_pProductsRaw");
    assert!(!products.is_empty(), "_pProductsRaw entries");

    // Missing folder → empty (no panic), case-insensitive lookup works.
    assert!(list_cache_entries_in(&ef, "_no_such_list").is_empty());
    let lower = list_cache_entries_in(&ef, "_lworkforce");
    assert_eq!(lower.len(), workforce.len());

    let mut res = Resources::default();
    res.editor_files = Some(ef.clone());
    assert!(list_cache_entries(&res, "_lWorkforce").len() == workforce.len());
    // Without editor_files, nothing is returned.
    assert!(list_cache_entries(&Resources::default(), "_lWorkforce").is_empty());
    assert!(filter_folders(&Resources::default(), "#_lModels").is_empty());

    // QuickLoad `#prefix` filter expansion (`_lModels*` minus `*All`).
    let model_folders = filter_folders(&res, "#_lModels");
    assert!(
        model_folders.iter().any(|f| f == "_lModelsFactory"),
        "{model_folders:?}"
    );
    assert!(
        model_folders.iter().any(|f| f == "_lModelsShips"),
        "{model_folders:?}"
    );
    assert!(
        model_folders
            .iter()
            .all(|f| !f.to_ascii_lowercase().ends_with("all")),
        "{model_folders:?}"
    );
    let mut sorted = model_folders.clone();
    sorted.sort();
    assert_eq!(model_folders, sorted, "folders sorted");

    // Explicit `;`-separated folder lists (and de-duplication).
    let explicit = filter_folders(&res, "_pProducts;_pProductsMODs;_pProducts");
    assert_eq!(explicit, vec!["_pProducts", "_pProductsMODs"]);

    // `list_filter_entries` merges folders and de-duplicates by GUID.
    let models = list_filter_entries(&res, "#_lModels");
    assert!(!models.is_empty(), "model list entries");
    let mut sorted_guids: Vec<&str> = models.iter().map(|e| e.guid.as_str()).collect();
    let before = sorted_guids.len();
    sorted_guids.sort_unstable();
    sorted_guids.dedup();
    assert_eq!(before, sorted_guids.len(), "filter entries de-duplicated");
}

#[test]
fn apply_texts_uses_textforid_with_fallback() {
    let texts = synthetic_texts(&[("1010192", "Hops"), ("300", "Zeta")]);
    let mut entries = vec![
        PickerEntry {
            guid: "1010192".to_owned(),
            name: "raw_hops".to_owned(),
            fallback: "raw_hops".to_owned(),
        },
        PickerEntry {
            guid: "999999".to_owned(),
            name: "unknown".to_owned(),
            fallback: "unknown".to_owned(),
        },
        PickerEntry::from_guid("300"),
    ];
    apply_texts(&mut entries, &texts);
    assert_eq!(entries[0].name, "Hops");
    assert_eq!(entries[1].name, "unknown", "missing id keeps fallback");
    assert_eq!(entries[2].name, "Zeta");
}

#[test]
fn quick_from_dict_dialog_with_picker_rows_returns_guid_value() {
    let texts = synthetic_texts(&[("100", "Alpha"), ("300", "Gamma")]);
    let entries = [
        PickerEntry {
            guid: "300".to_owned(),
            name: "Gamma".to_owned(),
            fallback: "Gamma".to_owned(),
        },
        PickerEntry {
            guid: "100".to_owned(),
            name: "Alpha".to_owned(),
            fallback: "Alpha".to_owned(),
        },
    ];
    let choices: Vec<String> = entries.iter().map(|e| e.guid.clone()).collect();
    let options = modtool_gui::picker_support::quick_options(
        &texts,
        "Choose",
        "Pick an object",
        &choices,
        420,
        300,
        true,
    );
    let mut dialog =
        QuickFromDictDialog::open(&resources(), Lang::English, std::ptr::null_mut(), &options)
            .expect("QUICKFROMDICT opens");
    assert_eq!(dialog.form.listview_count("$QPICKLIST2"), 2);
    // Sorted by Name column: Alpha (100) before Gamma (300); the GUID column
    // holds the raw entry value returned on accept.
    assert_eq!(dialog.form.listview_cell("$QPICKLIST2", 0, 0), "Alpha");
    assert_eq!(dialog.form.listview_cell("$QPICKLIST2", 0, 1), "100");
    assert_eq!(dialog.form.listview_cell("$QPICKLIST2", 1, 0), "Gamma");
    assert_eq!(dialog.form.listview_cell("$QPICKLIST2", 1, 1), "300");
    dialog.form.listview_select("$QPICKLIST2", 1);
    let id = dialog.form.control_id_for_var("$OK").expect("OK id");
    let done = dialog.handle_event(modtool_gui::native::UiEvent::Command {
        window: dialog.form.hwnd as isize,
        id,
        code: 0,
    });
    assert!(done && dialog.accepted);
    assert_eq!(dialog.result.as_deref(), Some("300"));
    drop(dialog);
}

#[test]
fn reads_shipped_id_caches_without_placeholder_row() {
    let res_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/res");
    if !res_dir.is_dir() {
        eprintln!("SKIP: shipped res missing");
        return;
    }
    let mut res = Resources::default();
    res.res_dir = Some(res_dir);
    let products = read_id_cache(&res, "product_ids.cache");
    assert!(!products.is_empty(), "product_ids.cache entries");
    assert!(
        products
            .iter()
            .all(|entry| entry != "-" && !entry.is_empty()),
        "{products:?}"
    );
    assert!(products.iter().any(|entry| entry == "ProductTimber"));
    let farms = read_id_cache(&res, "farm_ids.cache");
    assert!(farms.iter().any(|entry| entry == "CharcoalBurner"));
    // Missing cache → empty; empty cache picker returns None without a dialog.
    assert!(read_id_cache(&res, "no_such_ids.cache").is_empty());
    let texts = GameTexts::default();
    assert!(
        pick_from_id_cache(
            std::ptr::null_mut(),
            Lang::English,
            &Resources::default(),
            &texts,
            "ID",
            "Choose",
            "product_ids.cache",
            400,
            300
        )
        .is_none()
    );
}

#[test]
fn empty_picker_inputs_return_none_without_opening_a_dialog() {
    let texts = GameTexts::default();
    let res = Resources::default();
    assert!(
        pick_entries(
            std::ptr::null_mut(),
            Lang::English,
            &res,
            &texts,
            "T",
            "S",
            &[],
            400,
            300,
            true
        )
        .is_none()
    );
    assert!(
        pick_from_filter(
            std::ptr::null_mut(),
            Lang::English,
            &res,
            &texts,
            "T",
            "S",
            "#_lModels",
            400,
            300
        )
        .is_none()
    );
    assert!(
        pick_guids(
            std::ptr::null_mut(),
            Lang::English,
            &res,
            &texts,
            "T",
            "S",
            &[],
            400,
            300,
            true
        )
        .is_none()
    );
}

#[test]
fn legacy_codepage_and_utf16_xml_lists_are_decoded() {
    let ef = shipped_editor_files();
    if ef.is_dir() {
        // `_lPopulation/xml.list` contains a CP1252 `Ä` (`114330 [Älteste].xml`).
        let population = list_cache_entries_in(&ef, "_lPopulation");
        assert_eq!(population.len(), 13, "all shipped population entries load");
        let oldest = population
            .iter()
            .find(|entry| entry.guid == "114330")
            .expect("114330 entry");
        assert!(
            oldest.fallback.contains("Älteste"),
            "CP1252 name decoded: {:?}",
            oldest.fallback
        );
        assert!(
            population
                .iter()
                .all(|entry| !entry.fallback.contains('\u{FFFD}')),
            "no replacement characters in names"
        );
        // `pick_from_filter("#_lPopulation")` sees the same entries now that
        // the list reader accepts legacy code-page files.
        let mut res = Resources::default();
        res.editor_files = Some(ef);
        let filtered = list_filter_entries(&res, "#_lPopulation");
        assert!(filtered.iter().any(|entry| entry.guid == "114330"));
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let cp1252 = dir.path().join("_cp1252");
    fs::create_dir_all(&cp1252).expect("cp1252 dir");
    fs::write(
        cp1252.join("xml.list"),
        b"111 [Gr\xF6\xDFe].xml\r\n222 [Stra\xDFe].xml\r\n",
    )
    .expect("write cp1252");
    let entries = list_cache_entries_in(dir.path(), "_cp1252");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].guid, "111");
    assert_eq!(entries[0].fallback, "Größe");
    assert_eq!(entries[1].fallback, "Straße");

    // UTF-16LE with BOM (`xml.list` written by a Unicode editor).
    let utf16 = dir.path().join("_utf16");
    fs::create_dir_all(&utf16).expect("utf16 dir");
    let mut bytes = vec![0xFF, 0xFE];
    for unit in "333 [Übersicht].xml\r\n".encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(utf16.join("xml.list"), bytes).expect("write utf16");
    let entries = list_cache_entries_in(dir.path(), "_utf16");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].guid, "333");
    assert_eq!(entries[0].fallback, "Übersicht");
}
