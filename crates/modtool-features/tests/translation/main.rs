//! Integration tests for the AutoIt translation/localization backend port.
//!
//! All fixtures are synthetic unless a test explicitly says "real"; real-data
//! tests read only files shipped with the workspace and return early (skip)
//! when those files are not present. Everything written goes into a temporary
//! directory below `target/tmp/translation-port/` and is cleaned up by
//! `tempfile`. Test names, comments and assertions are English; German and
//! other localized strings are test data taken from the recovered source or
//! the real files.

mod gui;
mod languages;
mod real;
mod save;
mod texts;

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::translation::*;
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Fixtures and helpers
// ---------------------------------------------------------------------------

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn scratch_dir() -> TempDir {
    let base = workspace_root()
        .join("target")
        .join("tmp")
        .join("translation-port");
    fs::create_dir_all(&base).expect("create scratch directory under target/tmp/translation-port");
    tempfile::Builder::new()
        .prefix("test-")
        .tempdir_in(&base)
        .expect("create test temp dir")
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create fixture parent directory");
    }
    fs::write(path, content).expect("write fixture file");
}

fn read_file(path: &Path) -> String {
    fs::read_to_string(path).expect("read file as UTF-8")
}

/// Extract `(GUID, Text)` pairs from any `<Text>` element that has both a
/// direct `<GUID>` child and a direct `<Text>` child (mod language XML).
fn mod_text_entries(path: &Path) -> Vec<(String, String)> {
    let document =
        Document::parse_bytes(&fs::read(path).expect("read XML bytes")).expect("parse XML fixture");
    let mut entries = Vec::new();
    for node in document.descendants_named(document.root(), "Text") {
        let (Some(guid), Some(text)) = (document.child(node, "GUID"), document.child(node, "Text"))
        else {
            continue;
        };
        entries.push((
            document.text_content(guid).unwrap_or_default().into_owned(),
            document.text_content(text).unwrap_or_default().into_owned(),
        ));
    }
    entries
}

fn expected_entries(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(guid, text)| ((*guid).to_owned(), (*text).to_owned()))
        .collect()
}

fn assert_mod_entries(path: &Path, expected: &[(&str, &str)]) {
    assert_eq!(
        mod_text_entries(path),
        expected_entries(expected),
        "entries of {}",
        path.display()
    );
}

fn game_language(name: &str) -> GameLanguage {
    GameLanguage::new(name).expect("valid test game language")
}

const GUI_FIXTURE: &str = r#"<?xml version="1.0"?>
<Translations>
	<!-- translator fixture comment -->
	<Extra id="keep"><foo>bar</foo></Extra>
	<Item>
		<gui>Close</gui>
		<trans>Schließen</trans>
	</Item>
	<Item>
		<gui>Multi\nLine</gui>
		<trans>Zeile1\nZeile2</trans>
	</Item>
	<Item>
		<gui>It's &amp; fine</gui>
		<trans>Es &amp; gut</trans>
	</Item>
	<Item>
		<gui> in menu </gui>
		<trans> im Menü </trans>
	</Item>
	<Item>
		<gui>GUID is in use by</gui>
		<trans/>
	</Item>
	<Item>
		<gui>GUID is in use by</gui>
		<trans>GUID in Benutzung von</trans>
	</Item>
	<Item>
		<gui>Empty first</gui>
		<trans/>
	</Item>
	<Item>
		<gui>Empty first</gui>
		<trans>Real value</trans>
	</Item>
	<Item>
		<gui>Nonempty first</gui>
		<trans>Keep me</trans>
	</Item>
	<Item>
		<gui>Nonempty first</gui>
		<trans/>
	</Item>
	<Item>
		<gui>No trans</gui>
	</Item>
	<Item>
		<gui>Blank only</gui>
		<trans> </trans>
	</Item>
	<Item>
		<gui>Keep me</gui>
		<trans>Schlüssel</trans>
	</Item>
	<Item>
		<gui>Dup nonempty</gui>
		<trans>Erster</trans>
	</Item>
	<Item>
		<gui>Dup nonempty</gui>
		<trans>Zweiter</trans>
	</Item>
</Translations>
"#;
