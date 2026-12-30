//! Copies the game files ModTool works with out of the RDA archives
//! (`RDAEXTRACTFILE` 43862) and converts the icons to PNG (`DDSTOPNG` 74838).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::progress::parallel;
use modtool_core::path::SafeRelativePath;
use modtool_features::settings::TextureQuality;
use modtool_formats::dds::decode_dds_png;
use modtool_formats::game::{archive_load_order, archive_rank, discover_newest_versions};
use modtool_formats::rda::RdaArchive;

/// What the progress window shows. `main` and `sub` are translation keys,
/// `detail` follows `sub` as it is.
pub(crate) struct Step {
    pub main: &'static str,
    pub sub: &'static str,
    pub detail: String,
    pub percent: usize,
}

const EXTRACTING: &str = "Extracting from ";

/// `dataN.rda` with the highest number, counted from `data0.rda` (43867).
pub(crate) fn latest_archive(maindata: &Path) -> String {
    let name = |number: u32| format!("data{number}.rda");
    let count = (0..)
        .take_while(|&number| maindata.join(name(number)).is_file())
        .count();
    name((count as u32).saturating_sub(1))
}

/// The files to extract: `;` separates alternatives, all `+` parts of one
/// must occur in the path (43886-43901).
fn wanted_files(quality: TextureQuality) -> String {
    let models = match quality.index() {
        level @ 0..5 => format!(
            "graphics+_{level}.dds;graphics+.rdm;graphics+.bfg;graphics+.prp;graphics+.fc;\
             graphics+.cfg;graphics+.ifo;"
        ),
        _ => "graphics+.cfg;graphics+.ifo;".to_owned(),
    };
    format!(
        "data/config/gui/texts;data/config/export/main/asset/assets.xml;\
         data/config/export/main/asset/templates.xml;\
         data/config/export/main/asset/properties.xml;{models}\
         ui/2kimages/main+3rd+.dds;ui/2kimages/main+ai_+.dds;\
         ui/2kimages/main+ico+.dds;ui/2kimages/main+item_+.dds"
    )
}

fn is_wanted(path: &str, wanted: &str) -> bool {
    wanted
        .split(';')
        .any(|parts| parts.split('+').all(|part| path.contains(part)))
}

/// Fill `home\source_xml` and `home\modgraphics` from the archives of the
/// game. A file that cannot be read is skipped with a warning; a file that
/// cannot be written stops the extraction (the disk may be full).
pub(crate) fn extract_game_files(
    game: &Path,
    home: &Path,
    quality: TextureQuality,
    show: &mut dyn FnMut(Step),
) -> Result<(), String> {
    let maindata = game.join("maindata");
    let source_xml = home.join("source_xml");
    let modgraphics = home.join("modgraphics");
    if source_xml.exists() {
        fs::remove_dir_all(&source_xml).map_err(|error| failed("delete", &source_xml, &error))?;
    }
    create_dir(&source_xml)?;
    show(Step {
        main: "Templates, properties, assets...",
        sub: EXTRACTING,
        detail: latest_archive(&maindata),
        percent: 0,
    });

    // The newest version of every wanted file, by archive. RDAExtract.exe also
    // keeps old icons and models that a game update deleted.
    let wanted = wanted_files(quality);
    let mut files: BTreeMap<String, Vec<(usize, PathBuf)>> = BTreeMap::new();
    for entry in discover_newest_versions(&maindata).map_err(|error| error.to_string())? {
        if !is_wanted(&entry.path, &wanted) {
            continue;
        }
        let path = SafeRelativePath::parse(&entry.path).map_err(|error| error.to_string())?;
        files
            .entry(entry.archive.to_ascii_lowercase())
            .or_default()
            .push((entry.entry_index, modgraphics.join(path.as_path())));
    }
    let folders: BTreeSet<&Path> = files
        .values()
        .flatten()
        .filter_map(|(_, target)| target.parent())
        .collect();
    for folder in folders {
        create_dir(folder)?;
    }

    let mut archives = archive_load_order(&maindata).map_err(|error| error.to_string())?;
    archives.reverse();
    let archive_name = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        name.to_string_lossy().to_ascii_lowercase()
    };
    archives.retain(|path| {
        let name = archive_name(path);
        files.contains_key(&name) || archive_rank(&name).is_some_and(|(group, _)| group == 0)
    });
    let total = archives.len();
    for (index, path) in archives.iter().enumerate() {
        if let Some(files) = files.get(&archive_name(path)) {
            extract_archive(path, files)?;
        }
        show(Step {
            main: "Models and icons...",
            sub: EXTRACTING,
            detail: format!("RDAs... ({}/{total})", index + 1),
            percent: 100 * (index + 1) / total,
        });
    }

    let moving = |percent| Step {
        main: "Moving files...",
        sub: "",
        detail: String::new(),
        percent,
    };
    show(moving(0));
    let config = modgraphics.join("data").join("config");
    move_xml_files(&config.join("export/main/asset"), &source_xml)?;
    show(moving(50));
    move_xml_files(&config.join("gui"), &source_xml)?;
    show(moving(100));
    if !source_xml.join("assets.xml").is_file() {
        return Err(format!("{}: assets.xml not found.", maindata.display()));
    }
    convert_icons(&modgraphics.join("data").join("ui"), show)
}

fn extract_archive(path: &Path, files: &[(usize, PathBuf)]) -> Result<(), String> {
    let fail = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let archive = RdaArchive::open(path).map_err(|error| fail(&error))?;
    // Neighbouring files often share one packed block of the archive.
    let groups: Vec<_> = files.chunks(32).collect();
    let results = parallel(
        &groups,
        |_| {},
        |group| {
            let mut reader = archive.reader().map_err(|error| fail(&error))?;
            for (entry, target) in *group {
                match reader.read_entry(*entry) {
                    Ok(bytes) => {
                        fs::write(target, bytes)
                            .map_err(|error| failed("write", target, &error))?;
                    }
                    Err(error) => eprintln!("warning: {}", fail(&error)),
                }
            }
            Ok(())
        },
    );
    results.into_iter().collect()
}

/// `DDSTOPNG` (74838): keep the largest size of every icon, as PNG.
fn convert_icons(folder: &Path, show: &mut dyn FnMut(Step)) -> Result<(), String> {
    let mut step = |sub, done: usize, total: usize| {
        show(Step {
            main: "Creating Icons...",
            sub,
            detail: String::new(),
            percent: 100 * done / total.max(1),
        });
    };
    let mut icons = Vec::new();
    find_dds(folder, &mut icons);
    step("Sorting files...", 0, icons.len());
    for (index, icon) in icons.iter().enumerate() {
        if index % 50 == 0 {
            step("Sorting files...", index, icons.len());
        }
        let name = icon.to_string_lossy();
        if let Some(base) = name.strip_suffix("_0.dds") {
            for level in 1..=4 {
                let _ = fs::remove_file(format!("{base}_{level}.dds"));
            }
        }
    }
    icons.retain(|icon| icon.is_file());
    let converted = parallel(
        &icons,
        |done| step("Converting icons to PNG...", done, icons.len()),
        |icon| convert_icon(icon),
    );
    converted.into_iter().collect()
}

fn convert_icon(icon: &Path) -> Result<(), String> {
    let bytes = fs::read(icon).map_err(|error| failed("read", icon, &error))?;
    let png = match decode_dds_png(&bytes, 0) {
        Ok(png) => png,
        Err(error) => {
            eprintln!("warning: {}: {error}", icon.display());
            return Ok(());
        }
    };
    let name = icon.file_stem().unwrap_or_default().to_string_lossy();
    let name = name.strip_suffix("_0").unwrap_or(&name);
    let target = icon.with_file_name(format!("{name}.png"));
    fs::write(&target, png).map_err(|error| failed("write", &target, &error))?;
    fs::remove_file(icon).map_err(|error| failed("delete", icon, &error))
}

fn find_dds(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_dds(&path, found);
        } else if path
            .extension()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("dds"))
        {
            found.push(path);
        }
    }
}

fn move_xml_files(from: &Path, to: &Path) -> Result<(), String> {
    for entry in fs::read_dir(from).into_iter().flatten().flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("xml"))
        {
            fs::rename(&path, to.join(entry.file_name()))
                .map_err(|error| failed("move", &path, &error))?;
        }
    }
    Ok(())
}

fn create_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|error| failed("create", path, &error))
}

fn failed(action: &str, path: &Path, error: &std::io::Error) -> String {
    format!("Cannot {action} {}: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_quality_selects_the_files() {
        let good = wanted_files(TextureQuality::Good);
        assert!(is_wanted("data/config/export/main/asset/assets.xml", &good));
        assert!(is_wanted("data/config/gui/texts_german.xml", &good));
        assert!(is_wanted("data/graphics/ships/maps/ship_diff_2.dds", &good));
        assert!(!is_wanted(
            "data/graphics/ships/maps/ship_diff_0.dds",
            &good
        ));
        assert!(is_wanted("data/graphics/ships/rdm/ship.rdm", &good));
        assert!(is_wanted("data/ui/2kimages/main/icons/icon_a_0.dds", &good));
        assert!(!is_wanted("data/ui/2kimages/main/other/a_0.dds", &good));
        let none = wanted_files(TextureQuality::NoTextures);
        assert!(is_wanted("data/graphics/ships/ship.cfg", &none));
        assert!(!is_wanted("data/graphics/ships/rdm/ship.rdm", &none));
    }

    #[test]
    fn latest_archive_stops_at_the_first_gap() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(latest_archive(dir.path()), "data0.rda");
        for number in [0, 1, 2, 5] {
            fs::write(dir.path().join(format!("data{number}.rda")), "").unwrap();
        }
        assert_eq!(latest_archive(dir.path()), "data2.rda");
    }
}
