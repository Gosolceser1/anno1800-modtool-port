//! The folders of a run and its options.

use super::*;

/// Explicit filesystem layout for a cache build.
///
/// `from_app_root` mirrors the original directory layout relative to the
/// ModTool root (the parent of `bin`, where `CreateCache.exe` ran):
/// `res/`, `source_xml/`, `EditorFiles/`, `modgraphics/`, `Temp/`,
/// `new_mods/`, `bin/collection.xml` and `bin/include_texts.txt`.
/// Every field is public so callers can point at extracted data in a different
/// location (for example `target/retail-current/...`).
#[derive(Debug, Clone, Serialize)]
pub struct CacheLayout {
    /// ModTool root; base for icon path strings (`<root>\res\noicon.png`,
    /// `<root>\modgraphics\...`).
    pub app_root: PathBuf,
    /// Game install folder that contains `mods/`. `None` skips game mods.
    pub anno_dir: Option<PathBuf>,
    pub res_dir: PathBuf,
    pub source_xml_dir: PathBuf,
    pub editor_files_dir: PathBuf,
    pub modgraphics_dir: PathBuf,
    /// Directory receiving the eleven `.cache` files (original `..\Temp`).
    pub cache_out_dir: PathBuf,
    /// Output path of `collection.xml` (original `bin\collection.xml`).
    pub collection_path: PathBuf,
    /// `include_texts.txt` used by `cleanLanguage`; missing files are
    /// diagnosed and treated as empty instead of crashing.
    pub include_texts_path: Option<PathBuf>,
    /// `new_mods` container scanned by `addExternalMods` (original `..\new_mods`).
    pub new_mods_dir: PathBuf,
    /// `Temp` container scanned as mods by `addExternalMods` (original `..\Temp`)
    /// and the default cache output directory.
    pub temp_dir: PathBuf,
}

impl CacheLayout {
    /// Build the standard ModTool layout rooted at `app_root`.
    pub fn from_app_root(app_root: impl Into<PathBuf>) -> Self {
        let app_root = app_root.into();
        Self {
            res_dir: app_root.join("res"),
            source_xml_dir: app_root.join("source_xml"),
            editor_files_dir: app_root.join("EditorFiles"),
            modgraphics_dir: app_root.join("modgraphics"),
            cache_out_dir: app_root.join("Temp"),
            collection_path: app_root.join("bin").join("collection.xml"),
            include_texts_path: Some(app_root.join("bin").join("include_texts.txt")),
            new_mods_dir: app_root.join("new_mods"),
            temp_dir: app_root.join("Temp"),
            anno_dir: None,
            app_root,
        }
    }

    /// Set the game directory (enables scanning `<anno>/mods`).
    pub fn with_anno_dir(mut self, anno_dir: impl Into<PathBuf>) -> Self {
        self.anno_dir = Some(anno_dir.into());
        self
    }

    pub(super) fn t_all_dir(&self) -> PathBuf {
        self.editor_files_dir.join("_tAll")
    }

    pub(super) fn build_menu_path(&self) -> PathBuf {
        self.editor_files_dir.join(BUILD_MENU_RELATIVE_PATH)
    }
}

/// Options that mirror command-line flags of `CreateCache.exe`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CacheOptions {
    /// `-f` / `force_model_copy`: when copying mod `data` folders, overwrite
    /// existing files at every nesting level (defect fix: the C# only
    /// overwrote nested files).
    pub force_model_copy: bool,
    /// Gets every target before it is looked at.
    #[serde(skip)]
    pub before_copy: Option<fn(&Path)>,
}

/// Build mode corresponding to the original command lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum CacheMode {
    /// `CreateCache.exe <lang> <Anno-Path>`: full cache build.
    Full,
    /// `CreateCache.exe -c` / `-io`: `CreateCollection()` only.
    CollectionOnly,
}
