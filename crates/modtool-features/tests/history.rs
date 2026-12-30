use modtool_features::history::{
    HISTORY_MAX, History, WorkspaceParse, ensure_workspace_extension, parse_workspace,
};
use std::fs;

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
fn clear_to_seeds_current_guid() {
    let mut history = History::new();
    history.add("1");
    history.add("2");
    history.remove("1");
    assert_eq!(history.entries(), &["2"]);
    history.clear_to("15000000");
    assert_eq!(history.entries(), &["15000000"]);
    history.clear_to("");
    assert!(history.is_empty());
}

#[test]
fn workspace_roundtrip_and_tolerant_parsing() {
    let mut history = History::new();
    history.add("15000000");
    history.add("1010052");
    let text = history.to_workspace();
    assert_eq!(text, "[history]\r\n15000000\r\n1010052\r\n");

    let report = parse_workspace(&text, HISTORY_MAX);
    assert_eq!(report.entries, history.entries());
    assert!(report.section_found);

    // BOM, LF endings, junk lines, duplicates, trailing section.
    let messy = "\u{feff}header line\r\n[HISTORY]\r\n15000000\r\nnot-a-guid\r\n\r\n15000000\r\n1010052\r\n[other]\r\n99999999\r\n";
    let report = parse_workspace(messy, HISTORY_MAX);
    assert_eq!(report.entries, ["15000000", "1010052"]);
    assert_eq!((report.skipped_invalid, report.skipped_duplicate), (1, 1));

    for text in ["[history-backup]\r\n15000000\r\n", "15000000\r\n"] {
        let report = parse_workspace(text, HISTORY_MAX);
        assert!(report.entries.is_empty() && !report.section_found);
    }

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
    assert_eq!(History::read_workspace(&written).unwrap(), history);

    // Existing .WSP suffix is kept as-is (case-insensitive test, like StringRight).
    let upper = dir.path().join("PLAN.WSP");
    let written_upper = history.write_workspace(&upper).unwrap();
    assert_eq!(written_upper, upper);

    // Overwrite with new content; no temp files remain.
    let mut second = History::new();
    second.add("1010052");
    second.add("1400000001");
    second.write_workspace(&written).unwrap();
    let loaded = History::read_workspace(&written).unwrap();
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
    let cache = history.to_cache();
    let lines: Vec<&str> = cache.lines().collect();
    assert_eq!(lines.len(), HISTORY_MAX + 1, "current line + 640 slots");
    assert_eq!(lines[..4], ["0", "15000000", "1010052", ""]);
    assert_eq!(History::from_cache(&cache), history);
    let messy = "7\r\n15000000\r\nbogus\r\n15000000\r\n";
    assert_eq!(History::from_cache(messy).entries(), &["15000000"]);
}
