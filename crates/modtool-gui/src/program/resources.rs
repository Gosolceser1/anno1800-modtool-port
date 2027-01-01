//! Read-only discovery of the original ModTool resources and the live retail
//! extraction. Nothing is copied into the crate; the original tree is read
//! read-only.
//!
//! * `ModTool_5.5/ModTool/res/` — bitmaps, `BOOKOS.TTF`, `trans_ger.xml`.
//! * `ModTool_5.5/ModTool/EditorFiles/` — original cache lists (warehouse
//!   lists, QuickLoad filters, triggers).
//! * `target/retail-current/data33/...` — live 289 MB retail extraction
//!   (96,102 assets) with `texts_english.xml`/`texts_german.xml`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use modtool_features::icons::IconLibrary;
use modtool_features::modmanager::CompatibilityList;
use modtool_features::translation::GameLanguage;

use crate::data::texts::GameTexts;
use crate::ui::form::Lang;

/// The texts of this run per language.
static TEXTS: Mutex<Vec<(Lang, GameTexts)>> = Mutex::new(Vec::new());

/// Default live retail extraction (96,102 assets, 289 MB).
pub const RETAIL_CURRENT_REL: &str =
    "target/retail-current/data33/data/config/export/main/asset/assets.xml";
/// Second live extraction (96,102 assets).
pub const RETAIL_LIVE_REL: &str = "target/retail-live/data/config/export/main/asset/assets.xml";
/// Older bundled sample (48,866 assets, 90 MB).
pub const RETAIL_SAMPLE_REL: &str =
    "target/retail-sample2/data/config/export/main/asset/assets.xml";

#[derive(Debug, Clone, Default)]
pub struct Resources {
    pub workspace_root: Option<PathBuf>,
    pub modtool_dir: Option<PathBuf>,
    pub res_dir: Option<PathBuf>,
    pub editor_files: Option<PathBuf>,
    pub assets: Option<PathBuf>,
    pub texts_override: Option<PathBuf>,
    /// Lower-case file name -> actual file name inside `res/`.
    res_index: HashMap<String, String>,
}

impl Resources {
    /// Discover the original tree and retail data. Explicit CLI overrides win
    /// over environment variables and auto-detection.
    pub fn discover(
        assets_override: Option<&Path>,
        res_override: Option<&Path>,
        editor_files_override: Option<&Path>,
        texts_override: Option<&Path>,
        modtool_dir_override: Option<&Path>,
    ) -> Self {
        crate::program::timing::mark("files of the program: search begins");
        let bases = candidate_bases();
        let mut paths = Resources::default();

        // Original ModTool distribution folder.
        if let Some(dir) = modtool_dir_override {
            paths.modtool_dir = Some(dir.to_path_buf());
        } else if let Some(dir) = std::env::var_os("MODTOOL_DIR").map(PathBuf::from) {
            if dir.is_dir() {
                paths.modtool_dir = Some(dir);
            }
        }
        // The files that come with the program lie beside it: the folders
        // res, EditorFiles, local, html and bin (pictures, lists, help).
        // Nothing else is needed then. A folder "ModTool" beside it with
        // these folders does as well.
        if paths.modtool_dir.is_none()
            && let Ok(program) = std::env::current_exe()
            && let Some(folder) = program.parent()
        {
            let found = [folder.to_path_buf(), folder.join("ModTool")]
                .into_iter()
                .find(|folder| folder.join("res").is_dir() && folder.join("EditorFiles").is_dir());
            paths.modtool_dir = found;
        }
        if paths.modtool_dir.is_none() {
            for base in &bases {
                let candidate = base.join("ModTool_5.5").join("ModTool");
                if candidate.join("res").is_dir() {
                    paths.modtool_dir = Some(candidate);
                    break;
                }
            }
        }
        if let Some(dir) = res_override {
            paths.res_dir = Some(dir.to_path_buf());
            if paths.modtool_dir.is_none() {
                paths.modtool_dir = dir.parent().map(Path::to_path_buf);
            }
        } else if let Some(dir) = &paths.modtool_dir {
            let res = dir.join("res");
            if res.is_dir() {
                paths.res_dir = Some(res);
            }
        }
        if let Some(dir) = editor_files_override {
            paths.editor_files = Some(dir.to_path_buf());
        } else if let Some(dir) = &paths.modtool_dir {
            let ef = dir.join("EditorFiles");
            if ef.is_dir() {
                paths.editor_files = Some(ef);
            }
        }

        if let Some(dir) = &paths.res_dir {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    if modtool_core::files::is_file(&entry) {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        paths.res_index.insert(name.to_lowercase(), name);
                    }
                }
            }
        }

        paths.workspace_root = bases
            .iter()
            .find(|base| {
                base.join("target").join("retail-current").is_dir()
                    || base.join("target").join("retail-live").is_dir()
                    || base.join("target").join("retail-sample2").is_dir()
                    || base.join("ModTool_5.5").join("ModTool").is_dir()
            })
            .cloned()
            .or_else(|| bases.first().cloned());

        if let Some(assets) = assets_override {
            paths.assets = Some(assets.to_path_buf());
        } else if let Some(assets) = std::env::var_os("MODTOOL_ASSETS_XML").map(PathBuf::from) {
            if assets.is_file() {
                paths.assets = Some(assets);
            }
        }
        if paths.assets.is_none() {
            for base in &bases {
                for rel in [RETAIL_CURRENT_REL, RETAIL_LIVE_REL, RETAIL_SAMPLE_REL] {
                    let candidate = base.join(rel);
                    if candidate.is_file() {
                        paths.assets = Some(candidate);
                        break;
                    }
                }
                if paths.assets.is_some() {
                    break;
                }
            }
        }
        paths.texts_override = texts_override.map(Path::to_path_buf);
        if !crate::program::paths::is_test_run() || std::env::var_os("MODTOOL_APP_ROOT").is_some() {
            paths.use_home(
                editor_files_override.is_none(),
                assets_override.is_none() && std::env::var_os("MODTOOL_ASSETS_XML").is_none(),
            );
        }
        paths
    }

    /// Prefer the working copies in the home folder, so every editor sees what
    /// start-up and the other editors wrote there.
    pub(crate) fn use_home(&mut self, editor_files: bool, assets: bool) {
        if editor_files && let Some(dir) = crate::program::paths::home_editor_files(self) {
            self.editor_files = Some(dir);
        }
        if !assets {
            return;
        }
        let home = crate::program::paths::home(self);
        let collection = home.join("bin").join(crate::data::loader::COLLECTION_FILE);
        let extracted = home.join("source_xml").join("assets.xml");
        // `_done` ends the asset split (42944, 43860).
        if collection.is_file() && home.join("EditorFiles/_tAll/_done").is_file() {
            self.assets = Some(collection);
        } else if extracted.is_file() {
            self.assets = Some(extracted);
        }
    }

    /// Case-insensitive lookup of an original resource file (e.g. `p_oldworld.bmp`).
    ///
    /// Accepts the bare file name (`WorldMap.jpg`), and tolerates a leading
    /// `res/` or `res\` prefix (`res\bt_help.bmp`) that the AutoIt sources use
    /// in `$APPRES & "name"` expressions. Only top-level files of `res/` are
    /// indexed (original images live there; subdirectories such as
    /// `res/cache` or `res/Sessions` are addressed through `res_dir.join`).
    ///
    /// `Resources` has public fields: when `res_dir` is reassigned after
    /// [`Self::discover`] (or the cached index is otherwise stale) the lookup
    /// falls back to a direct case-insensitive directory scan so the file is
    /// still found.
    pub fn res_file(&self, name: &str) -> Option<PathBuf> {
        #[cfg(debug_assertions)]
        asked(name);
        let res_dir = self.res_dir.as_ref()?;
        let normalized = name.trim().replace('\\', "/");
        let stripped = match normalized.get(..4) {
            Some(prefix) if prefix.eq_ignore_ascii_case("res/") => &normalized[4..],
            _ => normalized.as_str(),
        };
        let key = stripped.to_lowercase();
        if key.is_empty() || key.contains('/') {
            return None;
        }
        if let Some(actual) = self.res_index.get(&key) {
            let candidate = res_dir.join(actual);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        // Stale/missing index fallback (e.g. `res_dir` assigned after discover).
        let mut matches: Vec<PathBuf> = fs::read_dir(res_dir)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .file_name()
                        .is_some_and(|file| file.to_string_lossy().to_lowercase() == key)
            })
            .collect();
        modtool_core::files::sort_paths_as_windows(&mut matches);
        matches.into_iter().next()
    }

    /// All resource files under `res/` as `(actual filename)` sorted.
    ///
    /// Uses the index built by [`Self::discover`]; when `res_dir` was assigned
    /// later (empty index) the directory is scanned directly.
    pub fn res_names(&self) -> Vec<String> {
        let mut names: Vec<String> = if self.res_index.is_empty() {
            self.res_dir
                .as_ref()
                .and_then(|dir| fs::read_dir(dir).ok())
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(modtool_core::files::is_file)
                        .map(|entry| entry.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            self.res_index.values().cloned().collect()
        };
        names.sort();
        names.dedup();
        names
    }

    /// Path to the game text file for the UI language.
    pub fn texts_path(&self, lang: Lang) -> Option<PathBuf> {
        let file = lang.text_file_name();
        if let Some(override_path) = &self.texts_override {
            if override_path.is_file() {
                return Some(override_path.clone());
            }
            let candidate = override_path.join(file);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        if let Some(assets) = &self.assets {
            // `source_xml`: assets.xml and the texts share one folder.
            let candidate = assets.with_file_name(file);
            if candidate.is_file() {
                return Some(candidate);
            }
            // <home>/bin/collection.xml -> <home>/source_xml
            if let Some(home) = assets.parent().and_then(Path::parent) {
                let candidate = home.join("source_xml").join(file);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            // .../data/config/export/main/asset/assets.xml -> .../data/config/gui
            if let Some(config) = assets.parent().and_then(|p| p.ancestors().nth(3)) {
                let candidate = config.join("gui").join(file);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        if let Some(root) = &self.workspace_root {
            for rel in [
                "target/retail-current/data33/data/config/gui",
                "target/retail-live/data/config/gui",
                "target/retail-sample2/data/config/gui",
            ] {
                let candidate = root.join(rel).join(file);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    /// The `TEXTFORID` dictionary for the UI language, English when its text
    /// file was not extracted. The running program has one per language.
    pub fn load_texts(&self, lang: Lang) -> Option<GameTexts> {
        crate::program::timing::mark("texts: begin");
        if !crate::program::paths::uses_home() {
            return self.read_texts(lang);
        }
        let mut loaded = TEXTS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, texts)) = loaded.iter().find(|(known, _)| *known == lang) {
            return Some(texts.clone());
        }
        let texts = self.read_texts(lang)?;
        let file = lang.text_file_name();
        texts.overlay_mods(&crate::program::paths::game_mods_dir(self), file);
        texts.overlay_mods(&crate::program::paths::new_mods_dir(self), file);
        // 44326-44349: lists and origins without a text of their own.
        if let Some(files) = &self.editor_files {
            for list in ["_lListAll", "_sGameplayOrigins"] {
                for (guid, name) in crate::data::load_helpers::list_entries(files, list) {
                    texts.insert_missing(&guid, &name);
                }
            }
        }
        texts.insert_missing("12263", &crate::ui::form::translate(lang, "Airship"));
        loaded.push((lang, texts.clone()));
        Some(texts)
    }

    fn read_texts(&self, lang: Lang) -> Option<GameTexts> {
        [lang, Lang::English].into_iter().find_map(|lang| {
            let table = crate::program::paths::uses_home().then(|| {
                let name = GameLanguage::from_language(lang).cache_file_name();
                crate::program::paths::home(self).join("Temp").join(name)
            });
            if let Some(texts) = table.and_then(|path| GameTexts::load_table(&path).ok()) {
                return Some(texts);
            }
            // No table of this language: its texts are read out of the game's archives. Only
            // then the file of the unpacked copy, for when there is no game to read.
            if let Some(texts) = crate::program::game_files::texts(lang) {
                return Some(texts);
            }
            GameTexts::load(&self.texts_path(lang)?)
                .map_err(|error| eprintln!("warning: {error}"))
                .ok()
        })
    }

    /// Read the texts from the files again (start-up).
    pub(crate) fn forget_texts() {
        TEXTS.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    /// `$ODICTCOMPAT`: objects of old game versions (44367).
    pub fn compatibility(&self) -> CompatibilityList {
        self.res_file("unsupported.guid")
            .and_then(|path| CompatibilityList::load(&path).ok())
            .unwrap_or_default()
    }

    /// Icons, regions, inputs and outputs of all objects (`$ODICTICONS`, …),
    /// from the caches in `Temp`.
    pub fn icon_library(&self) -> IconLibrary {
        IconLibrary::load_modtool_caches(&self.cache_dir(), &self.compatibility())
    }

    /// The folder with the caches (`Temp`) and `modgraphics`.
    pub fn cache_dir(&self) -> PathBuf {
        match &self.modtool_dir {
            Some(shipped) if !crate::program::paths::uses_home() => shipped.clone(),
            _ => crate::program::paths::home(self),
        }
    }

    /// Font file for Bookman Old Style (loaded with `AddFontResourceExW`).
    pub fn font_file(&self) -> Option<PathBuf> {
        self.res_file("BOOKOS.TTF")
    }
}

/// Directories from which the project root/original tree may be found. Keeps
/// the binary usable both via `cargo run` from the workspace and via a built
/// executable under `target/<profile>/`.
fn candidate_bases() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    let mut push = |path: PathBuf| {
        if !bases.contains(&path) {
            bases.push(path);
        }
    };
    if let Ok(cwd) = std::env::current_dir() {
        push(cwd.clone());
        for ancestor in cwd.ancestors().take(6) {
            push(ancestor.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors().take(7) {
            push(ancestor.to_path_buf());
        }
    }
    // The folder the program was built in, for the tests only: a finished
    // program must not depend on a folder of the computer that built it.
    if cfg!(debug_assertions) {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        if let Some(root) = manifest.ancestors().nth(2) {
            push(root.to_path_buf());
        }
    }
    bases
}

/// For finding pictures that nothing asks for: with `MODTOOL_RES_ASKED` set to
/// a file, a test build writes every name asked of `res` into it, once.
#[cfg(debug_assertions)]
fn asked(name: &str) {
    use std::collections::HashSet;
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    static SEEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let Some(file) = FILE.get_or_init(|| std::env::var_os("MODTOOL_RES_ASKED").map(PathBuf::from))
    else {
        return;
    };
    let name = name.trim().to_lowercase();
    let Ok(mut seen) = SEEN.lock() else {
        return;
    };
    if !seen.get_or_insert_with(HashSet::new).insert(name.clone()) {
        return;
    }
    if let Ok(mut out) = fs::OpenOptions::new().create(true).append(true).open(file) {
        // One write for a line: several test programs write into the same file.
        let _ = out.write_all(format!("{name}\n").as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> Option<Resources> {
        let res = Resources::discover(None, None, None, None, None);
        res.res_file("WorldMap.jpg")?;
        Some(res)
    }

    #[test]
    fn res_file_is_case_insensitive_and_accepts_res_prefix() {
        let Some(res) = shipped() else {
            return;
        };
        let exact = res.res_file("WorldMap.jpg").expect("WorldMap.jpg");
        assert!(exact.is_file());
        assert_eq!(
            res.res_file("worldmap.jpg").as_deref(),
            Some(exact.as_path()),
            "case-insensitive lookup"
        );
        assert_eq!(
            res.res_file("WORLDMAP.JPG").as_deref(),
            Some(exact.as_path())
        );
        assert_eq!(
            res.res_file("res\\WorldMap.jpg").as_deref(),
            Some(exact.as_path()),
            "leading res\\ prefix tolerated"
        );
        assert_eq!(
            res.res_file("res/WorldMap.jpg").as_deref(),
            Some(exact.as_path()),
            "leading res/ prefix tolerated"
        );
        assert_eq!(res.res_file("does_not_exist.bmp"), None);
        // Only top-level files are indexed; subdirectory paths do not resolve.
        assert_eq!(res.res_file("cache/anything.bmp"), None);
        // No shipped res file uses a different case than the exact names.
        let names = res.res_names();
        assert_eq!(names.len(), res.res_index.len());
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn font_file_resolves_bundled_bookman_ttf() {
        let Some(res) = shipped() else {
            return;
        };
        let font = res.font_file().expect("BOOKOS.TTF in res/");
        assert_eq!(
            font.file_name().and_then(|name| name.to_str()),
            Some("BOOKOS.TTF")
        );
        assert!(font.is_file());
        assert_eq!(res.res_file("bookos.ttf").as_deref(), Some(font.as_path()));
    }

    #[test]
    fn res_file_falls_back_to_scan_when_res_dir_is_reassigned() {
        let temp = tempfile::tempdir().expect("tempdir");
        let res_dir = temp.path().join("res");
        fs::create_dir_all(&res_dir).expect("res dir");
        fs::write(res_dir.join("MixedCase.BMP"), b"x").expect("fixture");
        fs::write(res_dir.join("second.png"), b"y").expect("fixture");
        // `discover` with another res dir first (index has `stale.bmp`), then
        // reassign the public `res_dir` field without rebuilding the index.
        let other = temp.path().join("other-res");
        fs::create_dir_all(&other).expect("other res dir");
        fs::write(other.join("stale.bmp"), b"z").expect("stale fixture");
        let mut res = Resources::discover(None, Some(&other), None, None, None);
        assert_eq!(res.res_file("stale.bmp"), Some(other.join("stale.bmp")));
        res.res_dir = Some(res_dir.clone());
        assert_eq!(
            res.res_file("mixedcase.bmp"),
            Some(res_dir.join("MixedCase.BMP"))
        );
        assert_eq!(res.res_file("SECOND.PNG"), Some(res_dir.join("second.png")));
        assert_eq!(res.res_file("stale.bmp"), None);
        assert_eq!(res.res_file("missing.bmp"), None);
        // A default-constructed Resources with only `res_dir` set (empty index)
        // scans the directory for both lookups and `res_names`.
        let scanned = Resources {
            res_dir: Some(res_dir),
            ..Resources::default()
        };
        let mut names = scanned.res_names();
        names.sort();
        assert_eq!(names, vec!["MixedCase.BMP", "second.png"]);
        assert!(scanned.res_file("second.png").is_some());
    }

    #[test]
    fn texts_follow_the_language_and_fall_back_to_english() {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [("english", "Grain"), ("polish", "Zboze")] {
            fs::write(
                dir.path().join(format!("texts_{name}.xml")),
                format!(
                    "<TextExport><Texts><Text><GUID>1</GUID><Text>{text}</Text></Text></Texts></TextExport>"
                ),
            )
            .unwrap();
        }
        let res = Resources {
            texts_override: Some(dir.path().to_path_buf()),
            ..Resources::default()
        };
        let text = |lang| res.load_texts(lang).unwrap().text_for_id("1");
        assert_eq!(text(Lang::Polish), "Zboze");
        assert_eq!(text(Lang::Korean), "Grain");
    }

    #[test]
    fn fallback_scan_sorts_like_windows_folder() {
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        let mut paths: Vec<PathBuf> = names
            .iter()
            .map(|name| Path::new("res").join(name))
            .collect();
        modtool_core::files::sort_paths_as_windows(&mut paths);
        let sorted: Vec<&str> = paths
            .iter()
            .filter_map(|path| path.file_name().and_then(|name| name.to_str()))
            .collect();
        assert_eq!(sorted, names);
    }
}
