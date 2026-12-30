//! Integration tests for the AutoIt settings / INI / first-run / registry /
//! help / global-options / About backend port.
//!
//! All tests are English-only and use synthetic files in `tempfile`
//! directories. Read-only references to the shipped distribution under
//! `ModTool_5.5/ModTool` verify help anchors, the intro source tree and the
//! absence of a real `AssetEditor.ini`; those tests skip gracefully when the
//! distribution is not present. No test writes into the repository.

mod about;
mod defaults;
mod first_run;
mod global;
mod global_lv;
mod help;
mod ini;
mod lifecycle;
mod maintenance;
mod parser;
mod startup;
mod update_global;

use std::cell::Cell;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::guid::GuidCache;
use modtool_features::settings::*;
use modtool_features::translation::{GameLanguage, Language};
use modtool_mods::guid::Guid;
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn scratch() -> TempDir {
    tempfile::tempdir().expect("create temporary directory")
}

fn write_file(path: &Path, bytes: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, bytes).expect("write fixture file");
}

/// Convert a raw LF fixture into the CRLF text the port writes.
fn crlf(raw: &str) -> String {
    raw.strip_prefix('\n').unwrap_or(raw).replace('\n', "\r\n")
}

/// Create a synthetic Anno game folder (`maindata\data0.rda`).
fn game_dir(root: &Path) -> PathBuf {
    let game = root.join("game");
    write_file(&game.join("maindata").join("data0.rda"), b"rda");
    game
}

/// Create a synthetic first-run application root with `res\ModToolLogo`.
fn app_with_intro(root: &Path) -> PathBuf {
    let app = root.join("app");
    write_file(
        &app.join("res")
            .join("ModToolLogo")
            .join("data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );
    write_file(
        &app.join("res")
            .join("ModToolLogo")
            .join("data/ui/video/intro_vid.bik"),
        b"bik",
    );
    app
}

fn game_language(name: &str) -> GameLanguage {
    GameLanguage::new(name).expect("valid game language")
}

fn cargo(pairs: &[(&str, u32)]) -> Vec<CargoEntry> {
    pairs
        .iter()
        .map(|(product, amount)| CargoEntry::new(*product, *amount))
        .collect()
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn distribution_modtool_dir() -> Option<PathBuf> {
    let dir = workspace_root().join("ModTool_5.5").join("ModTool");
    dir.is_dir().then_some(dir)
}

/// The intro mod is complete.
fn intro_installed(game_dir: &Path) -> bool {
    [
        "data/config/export/main/asset/assets.xml",
        "data/ui/video/intro_vid.bik",
    ]
    .iter()
    .all(|file| game_dir.join("mods/ModToolLogo").join(file).is_file())
}
