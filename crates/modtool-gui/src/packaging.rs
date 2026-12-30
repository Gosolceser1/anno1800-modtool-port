//! File names inside a mod, checks of mod names and ModOps, and the shipped
//! 7-Zip (`ZIPPACK`/`ZIPUNPACK` 63616-63624).

use std::ffi::OsStr;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path};
use std::process::{Command, Stdio};

use modtool_mods::{CompatSeverity, ModOpsDocument, check_anno_1800};

use crate::resources::Resources;

/// `$G_ASSETXML` — compiled/generated asset patches path inside a mod.
pub const ASSETS_XML_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";
/// `data/config/gui/` — localization files (Anno 1800 mod loader path).
pub const TEXTS_RELATIVE_DIR: &str = "data/config/gui";
/// Legacy ModTool tag sidecar.
pub const MODTOOL_TAG_FILE: &str = "modtool.tag";
/// `$G_BASEGUIDLOWEST` (38958).
pub const MOD_GUID_BASE: u32 = 1_400_000_000;

/// `$G_LANGUAGE_TEXTFILES` (38954): every language file written by
/// `SAVELANGUAGES`.
pub const LANGUAGE_TEXT_FILES: [&str; 11] = [
    "texts_english.xml",
    "texts_german.xml",
    "texts_french.xml",
    "texts_italian.xml",
    "texts_chinese.xml",
    "texts_japanese.xml",
    "texts_korean.xml",
    "texts_polish.xml",
    "texts_russian.xml",
    "texts_spanish.xml",
    "texts_taiwanese.xml",
];

/// Validate a mod folder name (`$MODNAME` used as a single directory under the
/// mods target). Mirrors the safety rules of the mod store / extension.
pub fn sanitize_mod_folder_name(name: &str) -> Result<String, String> {
    if name.trim().is_empty() {
        return Err("mod folder name must not be empty".to_owned());
    }
    if name != name.trim() {
        return Err(format!(
            "mod folder name {name:?} must not start or end with whitespace"
        ));
    }
    let trimmed = name;
    if trimmed == "." || trimmed == ".." {
        return Err(format!(
            "mod folder name {name:?} is not a valid directory name"
        ));
    }
    let invalid = |ch: char| {
        ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    };
    if trimmed.chars().any(invalid) {
        return Err(format!(
            "mod folder name {name:?} contains path or reserved characters"
        ));
    }
    if trimmed.starts_with('.') || trimmed.starts_with('-') {
        return Err(format!(
            "mod folder name {name:?} must not start with '.' or '-'"
        ));
    }
    if trimmed.ends_with('.') || trimmed.ends_with(' ') {
        return Err(format!(
            "mod folder name {name:?} must not end with '.' or space"
        ));
    }
    let stem = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .to_ascii_uppercase();
    let reserved = stem == "CON"
        || stem == "PRN"
        || stem == "AUX"
        || stem == "NUL"
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return Err(format!(
            "mod folder name {name:?} is a reserved Windows name"
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate an editor-exported ModOps document before writing it to disk.
/// Parse/ModOps errors are fatal; Anno 1800 compatibility findings are
/// returned as notes for the export confirmation.
pub fn validate_export_modops(xml: &str) -> Result<Vec<String>, String> {
    let document = ModOpsDocument::parse(xml)
        .map_err(|error| format!("generated ModOps XML is invalid: {error}"))?;
    if document.has_errors() {
        let issues: Vec<_> = document.errors().cloned().collect();
        return Err(format!(
            "generated ModOps XML has errors: {}",
            modtool_mods::summarize_issues(&issues)
        ));
    }
    Ok(check_anno_1800(&document)
        .into_iter()
        .map(|finding| {
            let level = match finding.severity {
                CompatSeverity::Error => "error",
                CompatSeverity::Warning => "warning",
            };
            format!(
                "Anno 1800 ModOps lint {level} [{}]: {}: {}",
                finding.code, finding.location, finding.message
            )
        })
        .collect())
}

fn run_7zip(resources: &Resources, args: &[&OsStr]) -> Result<String, String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let program = resources
        .modtool_dir
        .iter()
        .flat_map(|dir| [dir.join("bin/7z.exe"), dir.join("bin/7zG.exe")])
        .find(|path| path.is_file())
        .ok_or("7-Zip is missing: bin\\7z.exe was not found in the ModTool folder.")?;
    let output = Command::new(&program)
        .args(args)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("cannot start {}: {error}", program.display()))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    let detail = detail.lines().find(|line| !line.trim().is_empty());
    Err(format!(
        "7-Zip failed ({}): {}",
        output.status,
        detail.unwrap_or("no details").trim()
    ))
}

/// Whether an archive entry stays below the folder it is unpacked to.
fn is_safe_entry(name: &str) -> bool {
    !name.is_empty()
        && Path::new(name)
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

/// `ZIPUNPACK` (63616): unpack the entries of `package` that match `filter`
/// (`*` for all) into `target`, replacing files. Packages with links or paths
/// that leave the folder are refused.
pub fn zip_unpack(
    resources: &Resources,
    package: &Path,
    target: &Path,
    filter: &str,
) -> Result<(), String> {
    if !package.is_file() {
        return Err(format!("{} does not exist.", package.display()));
    }
    let listing = run_7zip(
        resources,
        &[
            "l".as_ref(),
            "-slt".as_ref(),
            "-ba".as_ref(),
            "-sccUTF-8".as_ref(),
            "--".as_ref(),
            package.as_ref(),
        ],
    )?;
    let unsafe_entry = listing.lines().find(|line| {
        line.strip_prefix("Path = ")
            .is_some_and(|name| !is_safe_entry(name))
            || line
                .strip_prefix("Symbolic Link = ")
                .is_some_and(|link| !link.trim().is_empty())
    });
    if let Some(line) = unsafe_entry {
        return Err(format!(
            "{} is not a safe package: {line}",
            package.display()
        ));
    }
    let mut output = std::ffi::OsString::from("-o");
    output.push(target);
    run_7zip(
        resources,
        &[
            "x".as_ref(),
            "-aoa".as_ref(),
            output.as_ref(),
            "--".as_ref(),
            package.as_ref(),
            filter.as_ref(),
        ],
    )
    .map(drop)
}

/// `ZIPPACK` (63622): pack `source` (a folder, or `folder\\*` for its content)
/// into `package`. An existing package is replaced only when packing worked.
pub fn zip_pack(resources: &Resources, package: &Path, source: &Path) -> Result<(), String> {
    let fail = |error: std::io::Error| format!("cannot write {}: {error}", package.display());
    let folder = if source.ends_with("*") {
        source.parent().unwrap_or(source)
    } else {
        source
    };
    if !folder.is_dir() {
        return Err(format!("{} does not exist.", folder.display()));
    }
    if let Some(parent) = package.parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    let fresh = package.with_extension("new.7z");
    let _ = fs::remove_file(&fresh);
    run_7zip(
        resources,
        &[
            "a".as_ref(),
            "-r".as_ref(),
            "--".as_ref(),
            fresh.as_ref(),
            source.as_ref(),
        ],
    )
    .inspect_err(|_| {
        let _ = fs::remove_file(&fresh);
    })?;
    if package.exists() {
        fs::remove_file(package).map_err(fail)?;
    }
    fs::rename(&fresh, package).map_err(fail)
}
