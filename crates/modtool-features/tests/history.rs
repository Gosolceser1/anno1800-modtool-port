//! English tests for the AutoIt History / workspace backend port.

use std::fs;

use modtool_features::history::{
    AssetOrigin, HISTORY_COLUMNS, HISTORY_MAX, History, HistoryLookup, HistoryUiState,
    LIST_INSET_DEFAULT, LIST_INSET_LEGEND, WorkspaceParse, asset_origin,
    ensure_workspace_extension, list_view_column, parse_workspace, workspace_dir,
};

struct Lookup {
    rows: Vec<(&'static str, &'static str, &'static str, &'static str)>,
    mod_files: Vec<&'static str>,
}

impl Lookup {
    fn new() -> Self {
        Self {
            rows: vec![
                ("15000000", "Cotton", "Product", "Moderate"),
                ("1010052", "Farmer Workforce", "Workforce", "Moderate"),
                ("1400000001", "My Product", "Product", "Colony01"),
                ("15000001", "Missing Template", "", ""),
            ],
            mod_files: vec![],
        }
    }
}

impl HistoryLookup for Lookup {
    fn text_for_id(&self, guid: &str) -> String {
        self.rows
            .iter()
            .find(|row| row.0 == guid)
            .map(|row| row.1.to_owned())
            .unwrap_or_default()
    }

    fn template(&self, guid: &str) -> String {
        self.rows
            .iter()
            .find(|row| row.0 == guid)
            .map(|row| row.2.to_owned())
            .unwrap_or_default()
    }

    fn region(&self, guid: &str) -> String {
        self.rows
            .iter()
            .find(|row| row.0 == guid)
            .map(|row| row.3.to_owned())
            .unwrap_or_default()
    }

    fn is_mod_file(&self, guid: &str) -> bool {
        self.mod_files.contains(&guid)
    }
}

#[test]
fn add_enforces_validity_uniqueness_and_capacity() {
    let mut history = History::new();
    assert_eq!(history.capacity(), HISTORY_MAX);
    assert_eq!(history.capacity(), 640);
    assert!(history.add("15000000"));
    assert!(!history.add("15000000"), "duplicate entries are rejected");
    assert!(!history.add(""), "empty values are rejected");
    assert!(!history.add("abc"), "non-numeric values are rejected");
    assert!(!history.add("0"), "zero is not a GUID");
    assert!(!history.add("-1"));
    assert!(
        history.add(" 1400000001 "),
        "surrounding whitespace is trimmed"
    );
    assert_eq!(history.entries(), &["15000000", "1400000001"]);

    let mut tiny = History::with_capacity(2);
    assert!(tiny.add("1"));
    assert!(tiny.add("2"));
    assert!(
        !tiny.add("3"),
        "capacity is enforced (original grew the array)"
    );
    assert_eq!(tiny.len(), 2);
}

#[test]
fn remove_indices_compacts_and_ignores_invalid() {
    let mut history = History::new();
    for guid in ["1", "2", "3", "4"] {
        assert!(history.add(guid));
    }
    assert_eq!(history.remove_indices(&[1, 3, 3, 99]), 2);
    assert_eq!(history.entries(), &["1", "3"]);
    assert_eq!(history.remove_indices(&[]), 0);
}

#[test]
fn clear_to_seeds_current_guid() {
    let mut history = History::new();
    history.add("1");
    history.add("2");
    history.clear_to("15000000");
    assert_eq!(history.entries(), &["15000000"]);
    history.clear_to("");
    assert!(history.is_empty());
}

#[test]
fn buttons_reflect_history_state() {
    let mut history = History::new();
    let buttons = history.buttons();
    assert!(!buttons.can_delete);
    assert!(buttons.can_clear);
    assert!(!buttons.can_save);
    assert!(buttons.can_load);
    assert_eq!(buttons.count, 0);
    history.add("15000000");
    let buttons = history.buttons();
    assert!(buttons.can_delete);
    assert!(buttons.can_save);
    assert_eq!(buttons.count, 1);
}

#[test]
fn rows_filter_unknown_templates_and_classify_origins() {
    let lookup = Lookup {
        mod_files: vec!["15000000"],
        ..Lookup::new()
    };
    assert_eq!(asset_origin("15000000", true), AssetOrigin::Edited);
    assert_eq!(asset_origin("15000000", false), AssetOrigin::Original);
    assert_eq!(asset_origin("1400000001", false), AssetOrigin::Created);

    let mut history = History::new();
    for guid in ["15000000", "1010052", "1400000001", "15000001"] {
        assert!(history.add(guid));
    }
    let rows = history.rows(&lookup);
    assert_eq!(rows.len(), 3, "the entry with an empty template is skipped");
    assert_eq!(
        rows[0].cells(),
        ["Cotton", "15000000", "Product", "Moderate"]
    );
    assert_eq!(rows[0].origin, AssetOrigin::Edited);
    assert_eq!(rows[1].origin, AssetOrigin::Original);
    assert_eq!(rows[2].origin, AssetOrigin::Created);
    assert_eq!(rows[2].name, "My Product");
    assert_eq!(AssetOrigin::Created.asset_type(), 2);
    assert_eq!(AssetOrigin::Created.legend_label(), "Created object");
}

#[test]
fn workspace_roundtrip_and_tolerant_parsing() {
    let mut history = History::new();
    history.add("15000000");
    history.add("1010052");
    let text = history.to_workspace();
    assert_eq!(text, "[history]\r\n15000000\r\n1010052\r\n");

    let (loaded, report) = History::parse_workspace(&text);
    assert_eq!(loaded.entries(), history.entries());
    assert!(report.section_found);
    assert_eq!(report.skipped_invalid, 0);
    assert_eq!(report.skipped_duplicate, 0);

    // BOM, LF endings, junk lines, duplicates, trailing section.
    let messy = "\u{feff}header line\r\n[HISTORY]\r\n15000000\r\nnot-a-guid\r\n\r\n15000000\r\n1010052\r\n[other]\r\n99999999\r\n";
    let (loaded, report) = History::parse_workspace(messy);
    assert_eq!(loaded.entries(), &["15000000", "1010052"]);
    assert!(report.section_found);
    assert_eq!(report.skipped_invalid, 1);
    assert_eq!(report.skipped_duplicate, 1);

    // A substring header is not a section (original bug).
    let (loaded, report) = History::parse_workspace("[history-backup]\r\n15000000\r\n");
    assert!(loaded.is_empty());
    assert!(!report.section_found);

    // No header: nothing is loaded.
    let report = parse_workspace("15000000\r\n", HISTORY_MAX);
    assert!(report.entries.is_empty());
    assert!(!report.section_found);

    // Capacity truncation is reported.
    let report = parse_workspace("[history]\r\n1\r\n2\r\n3\r\n", 2);
    assert_eq!(report.entries, vec!["1", "2"]);
    assert_eq!(report.truncated, 1);
    assert_eq!(
        report,
        WorkspaceParse {
            entries: vec!["1".to_owned(), "2".to_owned()],
            section_found: true,
            skipped_invalid: 0,
            skipped_duplicate: 0,
            truncated: 1,
        }
    );
}

#[test]
fn workspace_files_append_extension_create_parents_and_replace_atomically() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(workspace_dir(dir.path()), dir.path().join("Workspace"));
    let mut history = History::new();
    history.add("15000000");

    let path = dir.path().join("nested").join("plan");
    assert_eq!(ensure_workspace_extension(&path), {
        let mut value = path.as_os_str().to_os_string();
        value.push(".wsp");
        std::path::PathBuf::from(value)
    });
    let written = history.write_workspace(&path).unwrap();
    assert!(written.to_string_lossy().ends_with("plan.wsp"));
    assert!(written.is_file());
    let (loaded, report) = History::read_workspace(&written).unwrap();
    assert_eq!(loaded, history);
    assert!(report.section_found);

    // Existing .WSP suffix is kept as-is (case-insensitive test, like StringRight).
    let upper = dir.path().join("PLAN.WSP");
    let written_upper = history.write_workspace(&upper).unwrap();
    assert_eq!(written_upper, upper);

    // Overwrite with new content; no temp files remain.
    let mut second = History::new();
    second.add("1010052");
    second.add("1400000001");
    second.write_workspace(&written).unwrap();
    let (loaded, _) = History::read_workspace(&written).unwrap();
    assert_eq!(loaded.entries(), &["1010052", "1400000001"]);
    let leftovers: Vec<_> = fs::read_dir(written.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "atomic write leaves no temp file");
}

#[test]
fn history_cache_matches_cachefiles_format() {
    let mut history = History::new();
    history.add("15000000");
    history.add("1010052");
    let cache = history.to_cache(1);
    let lines: Vec<&str> = cache.lines().collect();
    assert_eq!(lines.len(), HISTORY_MAX + 1, "current line + 640 slots");
    assert_eq!(lines[0], "1");
    assert_eq!(lines[1], "15000000");
    assert_eq!(lines[2], "1010052");
    assert!(lines[3].is_empty());

    let (loaded, current, skipped) = History::from_cache(&cache);
    assert_eq!(loaded, history);
    assert_eq!(current, 1);
    assert_eq!(skipped, 0);

    let messy = "7\r\n15000000\r\nbogus\r\n15000000\r\n";
    let (loaded, current, skipped) = History::from_cache(messy);
    assert_eq!(loaded.entries(), &["15000000"]);
    assert_eq!(current, 7);
    assert_eq!(skipped, 2);
}

#[test]
fn ui_state_toggles_and_layout_arithmetic() {
    let mut ui = HistoryUiState::default();
    assert!(!ui.visible && !ui.on_top && !ui.legend);
    assert_eq!(ui.list_inset(), LIST_INSET_DEFAULT);
    assert_eq!(ui.list_rect(692), (8, 48, 252, 592));
    assert!(ui.toggle_visible());
    assert!(ui.toggle_on_top());
    assert!(ui.toggle_legend());
    assert_eq!(ui.list_inset(), LIST_INSET_LEGEND);
    assert_eq!(ui.list_rect(692), (8, 48, 252, 500));
    assert!(!ui.toggle_visible());
    ui.hide();
    assert!(!ui.visible);
    ui.show();
    assert!(ui.visible);
    assert_eq!(HistoryUiState::window_origin(100, 50, 1600), (1700, 50));
    assert_eq!(HISTORY_COLUMNS, ["Name", "GUID", "Template", "Region"]);
}

#[test]
fn lvtoarr_column_helper() {
    let rows = vec![
        vec![
            "Cotton".to_owned(),
            "15000000".to_owned(),
            "Product".to_owned(),
        ],
        vec!["Steel".to_owned(), "15000001".to_owned()],
    ];
    assert_eq!(list_view_column(&rows, 0), vec!["Cotton", "Steel"]);
    assert_eq!(list_view_column(&rows, 1), vec!["15000000", "15000001"]);
    assert_eq!(list_view_column(&rows, 2), vec!["Product", ""]);
    assert_eq!(list_view_column(&rows, 9), vec!["", ""]);
}
