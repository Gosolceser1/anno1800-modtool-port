//! The files of the installed game, read out of its archives at the moment they are needed.
//! Nothing is unpacked for it. One opened game serves the whole program: the pictures here,
//! the live portraits, and what follows them. Opening it reads the lists of all archives
//! once, in the background while the program starts.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anno_files::game::Game;
use image::RgbaImage;
use modtool_formats::dds::decode_dds_rgba;

use crate::program::resources::Resources;

/// The tests name the game to read with this; the program reads the one of its settings.
pub(crate) const GAME_ENV: &str = "MODTOOL_LIVE_PORTRAITS_GAME";

/// The pictures read last are kept: the windows show the same ones again and again.
const KEPT_PICTURES: usize = 64 << 20;

static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
static GAME: OnceLock<Option<Arc<Game>>> = OnceLock::new();
static PICTURES: Mutex<Vec<(String, RgbaImage)>> = Mutex::new(Vec::new());

/// The folder of the game, if there is one to read.
pub(crate) fn folder(resources: &Resources) -> Option<PathBuf> {
    let asked = std::env::var_os(GAME_ENV).map(PathBuf::from);
    let folder = asked.unwrap_or_else(|| crate::program::paths::game_dir(resources));
    modtool_features::settings::is_valid_game_folder(&folder).then_some(folder)
}

/// Names the game of this run and opens it in the background. The first call counts.
pub(crate) fn start(resources: &Resources) {
    let mut first = false;
    let folder = FOLDER.get_or_init(|| {
        first = true;
        folder(resources)
    });
    if first && folder.is_some() {
        let opening = std::thread::Builder::new().name("game files".to_owned());
        // Without the thread the game is opened by whoever asks for it first.
        let _ = opening.spawn(|| drop(game()));
        // Who writes a mod asks here for the pictures that are not unpacked.
        modtool_features::icons::on_demand::set_source(
            modtool_features::icons::on_demand::Source {
                known: has_file,
                fetch,
            },
        );
    }
}

/// The opened game; whoever asks while it is being opened waits for it. None: no game was
/// named, or it cannot be opened, which is said once.
pub(crate) fn game() -> Option<Arc<Game>> {
    let folder = FOLDER.get()?.as_ref()?;
    let opened = GAME.get_or_init(|| {
        let opened = Game::shared(folder);
        if let Err(why) = &opened {
            let folder = folder.display();
            eprintln!(
                "warning: the game in {folder} cannot be opened; its unpacked copy is read: {why}"
            );
        }
        opened.ok()
    });
    opened.clone()
}

/// The opened game, if it is open by now: for whoever has another way and must not wait.
pub(crate) fn ready() -> Option<Arc<Game>> {
    GAME.get().cloned().flatten()
}

/// What a file below a `modgraphics` folder is called in the game: `data/ui/.../icon.png`,
/// in small letters. None: the path is not that of such a file.
pub(crate) fn game_name(path: &Path) -> Option<String> {
    let mut parts = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase());
    parts.by_ref().find(|part| part == "modgraphics")?;
    let rest: Vec<String> = parts.collect();
    (rest.len() > 1 && rest[0] == "data").then(|| rest.join("/"))
}

/// The names under which the archives may hold the picture that an `IconFilename` names.
/// The game keeps `icon.png` as `icon_0.dds`, its full size, down to `icon_4.dds`.
fn candidates(name: &str) -> Vec<String> {
    let name = name.to_lowercase().replace('\\', "/");
    match name.strip_suffix(".png") {
        Some(stem) => vec![format!("{stem}_0.dds"), format!("{stem}.dds"), name.clone()],
        None => vec![name],
    }
}

/// The name under which the game has a picture, if it has it.
pub(crate) fn found(game: &Game, name: &str) -> Option<String> {
    candidates(name).into_iter().find(|name| game.has(name))
}

/// The pixels of a picture of the game in its full size, read and decoded now. None: the
/// game has no such picture.
#[cfg(test)]
pub(crate) fn picture_of(game: &Game, name: &str) -> Option<Result<RgbaImage, String>> {
    found(game, name).map(|found| decode(game, &found))
}

fn decode(game: &Game, found: &str) -> Result<RgbaImage, String> {
    let bytes = game.bytes(found)?;
    if found.ends_with(".dds") {
        return decode_dds_rgba(&bytes, 0).map_err(|error| format!("{found}: {error}"));
    }
    let picture = image::load_from_memory(&bytes).map_err(|error| format!("{found}: {error}"))?;
    Ok(picture.to_rgba8())
}

/// [`picture_of`], with the pictures read last kept.
pub(crate) fn picture(game: &Game, name: &str) -> Option<Result<RgbaImage, String>> {
    let found = found(game, name)?;
    let kept = || PICTURES.lock().unwrap_or_else(PoisonError::into_inner);
    let known = kept()
        .iter()
        .find(|(known, _)| *known == found)
        .map(|(_, picture)| picture.clone());
    if let Some(picture) = known {
        return Some(Ok(picture));
    }
    let decoded = decode(game, &found);
    if let Ok(picture) = &decoded {
        let mut kept = kept();
        kept.push((found, picture.clone()));
        // The oldest ones go first.
        let mut size: usize = kept.iter().map(|(_, picture)| picture.len()).sum();
        while size > KEPT_PICTURES {
            size -= kept.remove(0).1.len();
        }
    }
    Some(decoded)
}

/// The texts of the game in one language, read out of its archives. None: there is no
/// game to read, or it has no texts in that language.
pub(crate) fn texts(lang: crate::ui::form::Lang) -> Option<crate::data::texts::GameTexts> {
    let game = game()?;
    texts_of(&game, lang.text_file_name())
}

fn texts_of(game: &Game, file: &str) -> Option<crate::data::texts::GameTexts> {
    let name = format!("data/config/gui/{}", file.to_lowercase());
    let bytes = game.bytes(&name).ok()?;
    crate::data::texts::GameTexts::from_bytes(&bytes, &name)
        .map_err(|error| eprintln!("warning: {error}"))
        .ok()
}

/// Whether the game has the picture that this file of the unpacked copy stands for.
pub(crate) fn has_file(path: &Path) -> bool {
    let known = |name: String| game().is_some_and(|game| found(&game, &name).is_some());
    is_picture(path) && game_name(path).is_some_and(known)
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("png"))
}

/// Makes sure that a picture is there as a file, for a mod that takes a copy of it: a
/// picture of the game that is not unpacked is written now. Whether it is there.
pub(crate) fn fetch(path: &Path) -> bool {
    path.is_file() || game().is_some_and(|game| fetch_from(&game, path))
}

fn fetch_from(game: &Game, path: &Path) -> bool {
    if path.is_file() {
        return true;
    }
    if !is_picture(path) {
        return false;
    }
    let shown = game_name(path).and_then(|name| picture(game, &name));
    let Some(Ok(shown)) = shown else {
        return false;
    };
    // Written beside it and renamed: nobody reads half a file.
    let part = path.with_extension("png.part");
    let written = path
        .parent()
        .is_some_and(|folder| std::fs::create_dir_all(folder).is_ok())
        && shown
            .save_with_format(&part, image::ImageFormat::Png)
            .is_ok()
        && std::fs::rename(&part, path).is_ok();
    if !written {
        let _ = std::fs::remove_file(&part);
        eprintln!(
            "warning: {} cannot be written out of the game",
            path.display()
        );
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_the_unpacked_copy_has_its_name_in_the_game() {
        let name = |path: &str| game_name(Path::new(path));
        assert_eq!(
            name(
                r"C:\Users\x\AppData\Local\ModTool 5.5\modgraphics\data\ui\2kimages\main\3dicons\Icon_Cereals_2.png"
            ),
            Some("data/ui/2kimages/main/3dicons/icon_cereals_2.png".to_owned())
        );
        // A picture that the tool made for a mod has such a name too; the game has no such file.
        assert_eq!(
            name(r"D:\home\modgraphics\data\modgraphics\icons\icon_mine.png"),
            Some("data/modgraphics/icons/icon_mine.png".to_owned())
        );
        assert_eq!(name(r"D:\home\res\noicon.png"), None);
        assert_eq!(name(r"D:\home\modgraphics\data"), None);
        assert_eq!(name(r"D:\home\modgraphics\other\icon.png"), None);
        assert_eq!(
            candidates(r"data\ui\Icon.PNG"),
            ["data/ui/icon_0.dds", "data/ui/icon.dds", "data/ui/icon.png"]
        );
        assert_eq!(candidates("data/ui/icon_0.dds"), ["data/ui/icon_0.dds"]);
    }

    /// With the real game (`MODTOOL_LIVE_PORTRAITS_GAME`): the icons come out of the archives
    /// as the unpacked copy has them, pixel for pixel, where this computer has such a copy.
    #[test]
    fn the_icons_of_the_game_come_out_of_its_archives_as_they_were_unpacked() {
        let Some(folder) = std::env::var_os(GAME_ENV).map(PathBuf::from) else {
            eprintln!("SKIP: {GAME_ENV} names no game");
            return;
        };
        let started = std::time::Instant::now();
        let game = Game::shared(&folder).expect("the game opens");
        eprintln!("the game is open after {:?}", started.elapsed());
        let icons = "data/ui/2kimages/main/3dicons/";
        let named: Vec<&str> = game
            .names()
            .filter(|name| name.starts_with(icons) && name.ends_with("_0.dds"))
            .collect();
        assert!(named.len() > 500, "{} icons", named.len());
        let first = named[0].replace("_0.dds", ".png");
        let started = std::time::Instant::now();
        let shown = picture_of(&game, &first)
            .expect("it is there")
            .expect("decoded");
        eprintln!(
            "{first}: {:?} in {:?}",
            shown.dimensions(),
            started.elapsed()
        );
        assert!(shown.width() >= 64 && shown.height() >= 64);
        assert_eq!(shown, picture(&game, &first).unwrap().unwrap(), "kept");
        assert!(picture_of(&game, "data/ui/no such picture.png").is_none());

        // The texts of a language come out of the archives too.
        let started = std::time::Instant::now();
        let german = texts_of(&game, "texts_german.xml").expect("the German texts");
        eprintln!("the German texts are read after {:?}", started.elapsed());
        assert_eq!(german.text_for_id("1010052"), "Bauern-Arbeitskaft", "as the game spells it");
        let english = texts_of(&game, "texts_english.xml").expect("the English texts");
        assert_eq!(english.text_for_id("1010052"), "Farmer Workforce");
        assert!(texts_of(&game, "texts_klingon.xml").is_none());

        // For a mod that takes a copy, the picture is written at that moment and no sooner.
        let empty = tempfile::tempdir().expect("a folder");
        let wanted = empty
            .path()
            .join("modgraphics")
            .join(first.replace('/', "\\"));
        assert!(!wanted.exists());
        assert!(fetch_from(&game, &wanted), "{}", wanted.display());
        assert_eq!(image::open(&wanted).expect("a PNG").to_rgba8(), shown);
        assert!(!wanted.with_extension("png.part").exists());
        assert!(!fetch_from(
            &game,
            &wanted.with_file_name("no such picture.png")
        ));
        assert!(!fetch_from(
            &game,
            &empty.path().join("res").join("noicon.png")
        ));

        let home = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let unpacked = home.map(|home| home.join("ModTool 5.5").join("modgraphics"));
        let folder = unpacked.map(|unpacked| unpacked.join(icons.replace('/', "\\")));
        let files = folder.and_then(|folder| std::fs::read_dir(folder).ok());
        let Some(files) = files else {
            eprintln!("SKIP of the comparison: no unpacked copy on this computer");
            return;
        };
        let mut compared = 0;
        for file in files.flatten().map(|file| file.path()) {
            if compared == 12 || file.extension().is_none_or(|kind| kind != "png") {
                continue;
            }
            let name = game_name(&file).expect("below modgraphics");
            let Some(streamed) = picture_of(&game, &name) else {
                continue;
            };
            let unpacked = image::open(&file).expect("the unpacked file").to_rgba8();
            assert_eq!(streamed.expect("decoded"), unpacked, "{name}");
            compared += 1;
        }
        eprintln!("{compared} icons are the same as in the unpacked copy");
        assert!(compared >= 8, "{compared}");
    }
}
