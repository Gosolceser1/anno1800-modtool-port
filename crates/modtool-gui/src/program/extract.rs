//! Copies the game files ModTool works with out of the RDA archives
//! (`RDAEXTRACTFILE` 43862) and converts the icons to PNG (`DDSTOPNG` 74838).

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

use modtool_anno::progress::parallel;
use modtool_core::path::SafeRelativePath;
use modtool_features::settings::TextureQuality;
use modtool_formats::dds::decode_dds_png;
use modtool_formats::game::{GameArchives, LatestEntry};

use super::game_models::write_list;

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

    // The newest version of every wanted file. RDAExtract.exe also keeps old
    // icons and models that a game update deleted.
    let wanted = wanted_files(quality);
    let archives = GameArchives::open(&maindata).map_err(|error| error.to_string())?;
    let mut files = archives.newest(false, |path| is_wanted(path, &wanted));
    files.retain(|file| is_wanted(&file.path, &wanted));
    for file in &files {
        SafeRelativePath::parse(&file.path).map_err(|error| error.to_string())?;
    }
    let (models, mut files): (Vec<_>, Vec<_>) =
        files.into_iter().partition(|file| is_model(&file.path));
    drop_smaller_icons(&mut files);
    let folders: BTreeSet<_> = files
        .iter()
        .filter_map(|file| modgraphics.join(&file.path).parent().map(Path::to_owned))
        .collect();
    for folder in folders {
        create_dir(&folder)?;
    }
    write_list(&modgraphics, &models).map_err(|error| failed("write", &modgraphics, &error))?;

    // Neighbouring files often share one packed block of the archive.
    files.sort_by_key(|file| (file.archive_index, file.entry_index));
    let groups: Vec<_> = files
        .chunk_by(|a, b| a.archive_index == b.archive_index)
        .collect();
    let groups: Vec<_> = groups
        .into_iter()
        .flat_map(|files| files.chunks(16))
        .collect();
    let results = parallel(
        &groups,
        |done| {
            show(Step {
                main: "Models and icons...",
                sub: EXTRACTING,
                detail: format!("RDAs... ({done}/{})", groups.len()),
                percent: 100 * done / groups.len().max(1),
            });
        },
        |group| extract_files(&archives, group, &modgraphics),
    );
    results.into_iter().collect::<Result<(), _>>()?;
    drop(archives);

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
    Ok(())
}

/// Models and their textures are unpacked later (`game_models`).
fn is_model(path: &str) -> bool {
    path.contains("graphics") && !is_icon(path) && !path.ends_with(".xml")
}

fn is_icon(path: &str) -> bool {
    path.starts_with("data/ui/") && path.ends_with(".dds")
}

/// An icon has up to five sizes, `_0.dds` is the largest.
fn drop_smaller_icons(files: &mut Vec<LatestEntry>) {
    let largest: HashSet<String> = files
        .iter()
        .filter(|file| is_icon(&file.path))
        .filter_map(|file| file.path.strip_suffix("_0.dds").map(str::to_owned))
        .collect();
    files.retain(|file| {
        let smaller = (1..=4)
            .find_map(|level| file.path.strip_suffix(&format!("_{level}.dds")))
            .filter(|_| is_icon(&file.path));
        !smaller.is_some_and(|base| largest.contains(base))
    });
}

/// Files of one archive; icons become PNG (`DDSTOPNG` 74838).
fn extract_files(
    archives: &GameArchives,
    files: &[LatestEntry],
    modgraphics: &Path,
) -> Result<(), String> {
    let archive = archives.archive(files[0].archive_index);
    let mut reader = archive
        .reader()
        .map_err(|error| format!("{}: {error}", archive.path().display()))?;
    for file in files {
        let mut target = modgraphics.join(&file.path);
        let mut bytes = match reader.read_entry(file.entry_index) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("warning: {}: {error}", file.path);
                continue;
            }
        };
        if is_icon(&file.path) {
            match decode_dds_png(&bytes, 0) {
                Ok(png) => {
                    let name = target.file_stem().unwrap_or_default().to_string_lossy();
                    let name = name.strip_suffix("_0").unwrap_or(&name);
                    target = target.with_file_name(format!("{name}.png"));
                    bytes = png;
                }
                Err(error) => eprintln!("warning: {}: {error}", file.path),
            }
        }
        fs::write(&target, bytes).map_err(|error| failed("write", &target, &error))?;
    }
    Ok(())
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

    fn walk(folder: &Path) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        for entry in fs::read_dir(folder).unwrap().flatten() {
            match entry.path() {
                path if path.is_dir() => found.extend(walk(&path)),
                path => found.push(path),
            }
        }
        found
    }

    /// Seconds of every step: set `MODTOOL_SPEED_GAME` to the game folder and
    /// `MODTOOL_SPEED_QUALITY` to the number of a texture quality (0 is best).
    #[test]
    #[ignore = "unpacks 22 GB from an installed game"]
    fn speed_of_the_first_start() {
        let game = std::path::PathBuf::from(std::env::var("MODTOOL_SPEED_GAME").unwrap());
        let home = tempfile::tempdir().unwrap();
        let start = std::time::Instant::now();
        let mut last = "";
        let quality =
            std::env::var("MODTOOL_SPEED_QUALITY").map_or(0, |text| text.parse().unwrap());
        let quality = TextureQuality::from_index(quality).unwrap();
        extract_game_files(&game, home.path(), quality, &mut |step| {
            if step.main != last {
                println!("{:8.2?} {}", start.elapsed(), step.main);
                last = step.main;
            }
        })
        .unwrap();
        println!("{:8.2?} done", start.elapsed());
        let Ok(same) = std::env::var("MODTOOL_SPEED_SAME") else {
            return;
        };
        let start = std::time::Instant::now();
        let modgraphics = home.path().join("modgraphics");
        crate::program::game_models::unpack_everything(home.path(), &game);
        println!("{:8.2?} models", start.elapsed());
        // Compared with a folder made by the older way.
        let same = Path::new(&same);
        let files = |folder: &Path| -> BTreeSet<String> {
            let name = |path: &Path| path.strip_prefix(folder).unwrap().display().to_string();
            let found = walk(folder);
            found.iter().map(|path| name(path).to_lowercase()).collect()
        };
        let (new, old) = (files(&modgraphics), files(same));
        for (what, list) in [
            ("only old", old.difference(&new)),
            ("only new", new.difference(&old)),
        ] {
            let list: Vec<_> = list.collect();
            println!("{what}: {} {:?}", list.len(), &list[..list.len().min(8)]);
        }
        let both: Vec<_> = new.intersection(&old).collect();
        let differs = |name: &&String| {
            let (a, b) = (modgraphics.join(name), same.join(name));
            let size = |path: &Path| fs::metadata(path).unwrap().len();
            size(&a) != size(&b)
                || (size(&a) < 2_000_000 && fs::read(&a).unwrap() != fs::read(&b).unwrap())
        };
        let differs = parallel(&both, |_| {}, |name| differs(name));
        let count = differs.iter().filter(|&&differs| differs).count();
        println!(
            "{} in both, {count} differ, {:.2?}",
            both.len(),
            start.elapsed()
        );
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
