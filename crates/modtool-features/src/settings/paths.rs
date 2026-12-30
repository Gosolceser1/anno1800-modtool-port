//! The folders of ModTool and of the game.

use super::*;

/// The ModTool directory layout relative to the application root.
///
/// Mirrors `@ScriptDir` paths from `_STARTUP` (38542–38551), `INILOAD`
/// (55109–55117) and the first-run/welcome helpers (39552–39553, 55056).
/// None of these accessors touch the filesystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    /// Layout rooted at `root` (the directory that contains
    /// `AssetEditor.ini`, `bin`, `res`, ...).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Layout rooted at the directory containing `exe`.
    pub fn from_exe(exe: &Path) -> Option<Self> {
        exe.parent().map(|parent| Self {
            root: parent.to_path_buf(),
        })
    }

    /// The application root (`@ScriptDir`).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `<app>\AssetEditor.ini` (55056, 55126).
    pub fn config_file(&self) -> PathBuf {
        self.root.join(CONFIG_FILE_NAME)
    }

    /// `<app>\no_welcome` (39552).
    pub fn no_welcome(&self) -> PathBuf {
        self.root.join(WELCOME_MARKER_FILE)
    }

    /// `<app>\models` (42997, 65729).
    pub fn models_flag(&self) -> PathBuf {
        self.root.join(MODELS_FLAG_FILE)
    }

    /// `<app>\Temp` (`$APPTEMP`, 38544).
    pub fn temp_dir(&self) -> PathBuf {
        self.root.join("Temp")
    }

    /// `<app>\Temp\app_running` (`$G_APP_RUNNING`, 39553).
    pub fn running_marker(&self) -> PathBuf {
        self.temp_dir().join(APP_RUNNING_FILE)
    }

    /// `<app>\res` (`$APPRES`, 38543).
    pub fn res_dir(&self) -> PathBuf {
        self.root.join("res")
    }

    /// `<app>\res\ModToolLogo` (`$APPRES & "ModToolLogo"`, 74487).
    pub fn intro_source_dir(&self) -> PathBuf {
        self.res_dir().join(INTRO_MOD_NAME)
    }

    /// `<app>\source_xml` (`$GG...` parents, 55109–55112).
    pub fn source_xml_dir(&self) -> PathBuf {
        self.root.join("source_xml")
    }

    /// `<app>\source_xml\assets.xml` (`$GGASSETS`, 55109).
    pub fn assets_xml(&self) -> PathBuf {
        self.source_xml_dir().join("assets.xml")
    }

    /// `<app>\source_xml\texts_<game language>.xml`.
    ///
    /// Fixes the dead `$GGTEXTS` substitution at 55110/55144/55147, which
    /// rewrote `texts_german.xml` with the *UI* language display name and was
    /// never read anywhere else in the source.
    pub fn texts_xml(&self, game_language: &GameLanguage) -> PathBuf {
        self.source_xml_dir().join(game_language.text_file_name())
    }

    /// `<app>\source_xml\templates.xml` (`$GGTEMPLATES`, 55111).
    pub fn templates_xml(&self) -> PathBuf {
        self.source_xml_dir().join("templates.xml")
    }

    /// `<app>\source_xml\properties.xml` (`$GGPROPERTIES`, 55112).
    pub fn properties_xml(&self) -> PathBuf {
        self.source_xml_dir().join("properties.xml")
    }

    /// `<app>\_ASSETS_` (`$GGOUTPUT`, 55113).
    pub fn output_dir(&self) -> PathBuf {
        self.root.join("_ASSETS_")
    }

    /// `<app>\new_mods` (`$GGTARGET`, 55114).
    pub fn new_mods_dir(&self) -> PathBuf {
        self.root.join("new_mods")
    }

    /// `<app>\new_mods_packages` (`$GGPACKAGES`, 55116).
    pub fn new_mods_packages_dir(&self) -> PathBuf {
        self.root.join("new_mods_packages")
    }

    /// `<app>\EditorFiles` (`$APPSOURCE`, 38547).
    pub fn editor_files_dir(&self) -> PathBuf {
        self.root.join("EditorFiles")
    }

    /// `<app>\EditorFiles\_tAll` (`$GGALLASSETS`, 38551).
    pub fn editor_files_all_dir(&self) -> PathBuf {
        self.editor_files_dir().join("_tAll")
    }

    /// `<app>\modgraphics` (`$APPGFX`, 38548).
    pub fn modgraphics_dir(&self) -> PathBuf {
        self.root.join("modgraphics")
    }

    /// `<app>\local` (GUI translation files).
    pub fn local_dir(&self) -> PathBuf {
        self.root.join("local")
    }

    /// `<app>\html` (local help).
    pub fn html_dir(&self) -> PathBuf {
        self.root.join("html")
    }

    /// Create `new_mods` and `new_mods_packages` as `INILOAD` does
    /// (55115, 55117). Existing directories are left untouched.
    pub fn ensure_working_dirs(&self) -> Result<(), SettingsError> {
        for directory in [self.new_mods_dir(), self.new_mods_packages_dir()] {
            fs::create_dir_all(&directory).map_err(|error| io_error(&directory, error))?;
        }
        Ok(())
    }
}

/// Injectable registry reader.
///
/// `modtool-features` does not depend on `windows-sys`; the GUI (which
/// already links `windows-sys`) supplies a reader backed by
/// `RegOpenKeyExW`/`RegQueryValueExW`, or the CLI can use [`NoRegistry`].
/// Closures `Fn(&str, &str) -> Option<String>` implement this trait
/// automatically: `key` is the full key path (for example
/// [`ANNO_REGISTRY_KEY`]) and `value_name` is [`ANNO_REGISTRY_VALUE`].
pub trait RegistryLookup {
    /// Read a `REG_SZ` value, returning `None` when the key/value is missing
    /// or unreadable.
    fn read_string(&self, key: &str, value_name: &str) -> Option<String>;
}

impl<F> RegistryLookup for F
where
    F: Fn(&str, &str) -> Option<String>,
{
    fn read_string(&self, key: &str, value_name: &str) -> Option<String> {
        self(key, value_name)
    }
}

/// Where a resolved game path came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GamePathSource {
    /// `MODTOOL_GAME_PATH` environment override (new in the Rust port).
    Environment,
    /// Registry `HKLM\Software\WOW6432Node\Ubisoft\Anno 1800\InstallDir`
    /// (55274).
    Registry,
    /// Built-in fallback `C:\Games\Anno 1800` (38956, 55118).
    Default,
}

/// Result of [`resolve_game_path`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePathResolution {
    /// Resolved game folder.
    pub path: PathBuf,
    /// How the path was chosen.
    pub source: GamePathSource,
    /// Raw value before separator normalisation, when not the default.
    pub raw: Option<String>,
}

/// Normalise a Windows game path: trim, `/` → `\`.
fn normalize_windows_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed.replace('/', "\\")))
}

/// Resolve the first-run default game folder.
///
/// Priority: [`GAME_PATH_ENV`] (an explicit override added by the Rust port)
/// → registry `InstallDir` → [`DEFAULT_GAME_PATH`]. An existing config's
/// `gamepath` always wins over this helper.
pub fn resolve_game_path(
    lookup: &dyn RegistryLookup,
    env: &dyn Fn(&str) -> Option<String>,
) -> GamePathResolution {
    if let Some(raw) = env(GAME_PATH_ENV)
        && let Some(path) = normalize_windows_path(&raw)
    {
        return GamePathResolution {
            path,
            source: GamePathSource::Environment,
            raw: Some(raw.trim().to_owned()),
        };
    }
    if let Some(raw) = lookup.read_string(ANNO_REGISTRY_KEY, ANNO_REGISTRY_VALUE)
        && let Some(path) = normalize_windows_path(&raw)
    {
        return GamePathResolution {
            path,
            source: GamePathSource::Registry,
            raw: Some(raw.trim().to_owned()),
        };
    }
    GamePathResolution {
        path: PathBuf::from(DEFAULT_GAME_PATH),
        source: GamePathSource::Default,
        raw: None,
    }
}
