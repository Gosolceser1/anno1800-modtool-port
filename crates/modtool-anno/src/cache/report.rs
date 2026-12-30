//! Errors, messages and what a run reports.

use super::*;

/// Error type for cache input/output operations.
#[derive(Debug, Error)]
pub enum CacheError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("XML error in {path}: {source}")]
    Xml {
        path: PathBuf,
        #[source]
        source: XmlError,
    },
    #[error("XML error while building cache output: {0}")]
    XmlDocument(#[from] XmlError),
    #[error("required cache input is missing: {0}")]
    MissingInput(PathBuf),
    #[error("unsafe path or name: {0}")]
    UnsafePath(String),
    #[error("invalid cache configuration: {0}")]
    Config(String),
}

impl CacheError {
    pub(super) fn io(path: &Path, source: io::Error) -> Self {
        CacheError::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// Severity of a [`CacheDiagnostic`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticLevel {
    Info,
    Warning,
    Error,
}

/// Structured diagnostic for missing optional inputs, skipped mods and
/// malformed individual files. The original program often swallowed such
/// failures in `catch {}` blocks; the port records them instead.
#[derive(Debug, Clone, Serialize)]
pub struct CacheDiagnostic {
    pub level: DiagnosticLevel,
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
}

/// One entry of the `statusOut(...)` progress protocol.
///
/// `CreateCache.exe` writes `owner|message;current;total` to `cc.txt` and
/// touches `cc.ok` so that the AutoIt launcher can display progress. The Rust
/// port records the same updates in memory instead of using handshake files
/// (`statusOut`, decompiled lines 466-473).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusUpdate {
    pub owner: String,
    pub message: String,
    pub current: usize,
    pub total: usize,
}

/// Accumulated side outputs of a cache build: diagnostics, progress events,
/// scanned mods, generated ModTool mod files and pending mod-graphics copies.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BuildLog {
    pub diagnostics: Vec<CacheDiagnostic>,
    pub status: Vec<StatusUpdate>,
    pub mods: Vec<ModScan>,
    pub generated_mod_files: Vec<GeneratedModFile>,
    pub graphics_copies: Vec<GraphicsCopy>,
}

impl BuildLog {
    pub(super) fn push(
        &mut self,
        level: DiagnosticLevel,
        code: &'static str,
        message: impl Into<String>,
        path: Option<&Path>,
    ) {
        self.diagnostics.push(CacheDiagnostic {
            level,
            code,
            message: message.into(),
            path: path.map(Path::to_path_buf),
        });
    }

    pub(super) fn info(
        &mut self,
        code: &'static str,
        message: impl Into<String>,
        path: Option<&Path>,
    ) {
        self.push(DiagnosticLevel::Info, code, message, path);
    }

    pub(super) fn warning(
        &mut self,
        code: &'static str,
        message: impl Into<String>,
        path: Option<&Path>,
    ) {
        self.push(DiagnosticLevel::Warning, code, message, path);
    }

    pub(super) fn status(&mut self, owner: &str, message: &str, current: usize, total: usize) {
        crate::progress::report(owner, message, current, total);
        self.status.push(StatusUpdate {
            owner: owner.to_owned(),
            message: message.to_owned(),
            current,
            total,
        });
    }
}

/// A scanned mod folder (`addExternalMods`).
#[derive(Debug, Clone, Serialize)]
pub struct ModScan {
    /// Folder name inside the scanned container (e.g. `MyMod`).
    pub name: String,
    pub folder: PathBuf,
    /// Status owner string passed to `addExternalMods` (`ModTool: ` or `Anno 1800: `).
    pub info: String,
    /// Author from `modinfo.Json` (`CreatorName`), or `unknown`.
    pub author: String,
    /// Folder contains `modtool.tag`; its assets were re-emitted to `_tAll`.
    pub is_modtool: bool,
    /// `texts_<lang>.xml` loaded and integrated.
    pub has_language: bool,
    /// Number of `/ModOps/ModOp/Asset` nodes in the mod's `assets.xml`.
    pub assets: usize,
    /// Text entries integrated from the mod's language file.
    pub language_entries: usize,
    /// ModTool-authored files emitted for this mod.
    pub generated_files: usize,
    /// Subdirectories of the mod's `data` folder (excluding `config`) that
    /// are copied to `modgraphics/data/<name>`.
    pub graphics_dirs: Vec<String>,
    /// Contents of `modtool.desc`, if present (not read by the C# program;
    /// recorded as metadata for the Rust tooling).
    pub modtool_desc: Option<String>,
}

/// One ModTool-authored ModOp file produced by `integrate` for a mod that
/// carries `modtool.tag`.
#[derive(Debug, Clone, Serialize)]
pub struct GeneratedModFile {
    /// File name (invalid Windows characters removed, `_MOD].xml` suffix).
    pub filename: String,
    /// One of the `*MODs` folders below `EditorFiles`, if the template maps to
    /// one; the file is always also written to `_tAll`.
    pub mod_folder: Option<String>,
    pub guid: String,
    pub template: String,
    /// Effective author (`modinfo.Json`, comment override or existing value).
    pub author: String,
    /// Serialized `<ModOps><ModOp ...>...</ModOp></ModOps>` document.
    pub xml: String,
}

/// Pending copy of a mod's `data/<name>` folder to `modgraphics/data/<name>`.
#[derive(Debug, Clone, Serialize)]
pub struct GraphicsCopy {
    pub mod_name: String,
    pub source: PathBuf,
    /// Directory name below `data` (for example `modgraphics`).
    pub data_subdir: String,
    /// Owner string of the scanned container (for diagnostics).
    pub info: String,
}
