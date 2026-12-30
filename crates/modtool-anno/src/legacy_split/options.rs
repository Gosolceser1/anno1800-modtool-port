//! "What to split, how, and what a run reports."

use super::*;

/// Language selection. C# built `texts_<lang>.xml` from the third positional
/// argument; `none` was meant to disable localization but never matched
/// (see the module docs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Language {
    /// No texts file: display names come from `<Name>` and `-c` inserts no
    /// comments. Replaces the broken legacy `-none` path.
    None,
    /// `texts_<name>.xml` inside the source folder, e.g. `Named("english")`.
    Named(String),
    /// Explicit texts XML path.
    File(PathBuf),
}

impl Language {
    /// Legacy `<lang>` token: `"none"` disables language handling; anything
    /// else becomes `texts_<lang>.xml`.
    pub fn from_legacy(arg: &str) -> Self {
        if arg == "none" {
            Self::None
        } else {
            Self::Named(arg.to_owned())
        }
    }

    /// Texts file for this language beneath `root`, if the language is active.
    pub fn texts_path(&self, root: &Path) -> Option<PathBuf> {
        match self {
            Self::None => None,
            Self::Named(name) => Some(root.join(format!("texts_{name}.xml"))),
            Self::File(path) => Some(path.clone()),
        }
    }
}

/// Explicit local inputs consumed by the legacy pipeline. The legacy program
/// expected `assets.xml`, `templates.xml`, `properties.xml` and
/// `texts_<lang>.xml` in one `src_folder`; the live retail extraction keeps
/// them in different archives, so callers may name each file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSource {
    pub assets: PathBuf,
    pub templates: PathBuf,
    pub properties: PathBuf,
    /// `None` when localization is disabled (`-none`).
    pub texts: Option<PathBuf>,
}

impl LocalSource {
    /// Paths that the legacy program would use inside one folder (without
    /// checking that they exist).
    pub fn from_folder(root: &Path, language: &Language) -> Self {
        Self {
            assets: root.join("assets.xml"),
            templates: root.join("templates.xml"),
            properties: root.join("properties.xml"),
            texts: language.texts_path(root),
        }
    }
}

/// Result of inspecting a legacy `<source>` folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourcePlan {
    /// Local XML files are present; the pipeline can run.
    Ready(LocalSource),
    /// The folder exists but local XML files are missing. An Anno install
    /// needs the RDA extraction step (C# `rdaExtract`) before this module can
    /// run; `filter` is the legacy filter string to pass to `extract-latest`.
    NeedsRdaExtract {
        root: PathBuf,
        missing: Vec<String>,
        filter: &'static str,
    },
}

/// Template list for normal extraction (C# `-u[:file]`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TemplateList {
    /// Bundled `ModTool/res/used_templates.txt` (139 lines, including the
    /// literal `[eof]` line shipped in that file; it is harmless as a
    /// substring). This is the default.
    #[default]
    Bundled,
    /// The 131-entry `templates_used` array compiled into AssetSplit.
    Builtin,
    /// Lines read from an explicit file (`-u:file`). Blank lines and
    /// whitespace are preserved; a blank line therefore matches every asset,
    /// exactly like C# `string.Contains("")`.
    File(PathBuf),
    /// Caller-provided lines.
    Lines(Vec<String>),
}

impl TemplateList {
    /// Resolve the list to its lines (C# `File.ReadAllLines` semantics).
    pub fn load(&self) -> Result<Vec<String>, LegacySplitError> {
        match self {
            Self::Bundled => Ok(bundled_used_templates()),
            Self::Builtin => Ok(builtin_used_templates()),
            Self::File(path) => {
                if !path.is_file() {
                    return Err(LegacySplitError::MissingTemplateList(path.clone()));
                }
                let text = fs::read_to_string(path).map_err(|source| LegacySplitError::Io {
                    path: path.clone(),
                    source,
                })?;
                Ok(split_csharp_lines(&text))
            }
            Self::Lines(lines) => Ok(lines.clone()),
        }
    }
}

/// How an existing output root is handled (`-y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverwritePolicy {
    /// Fail when the output folder contains any entry (legacy default).
    #[default]
    FailIfNotEmpty,
    /// Delete a non-empty output folder before writing (legacy `-y`).
    ReplaceOutputRoot,
}

/// Explicit locations for `-m` modtool mode. Legacy used `modtool_out\..` for
/// the sibling folders and the current directory for `collection.xml`; both
/// must be supplied here so nothing is written outside `<out>` implicitly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModToolTargets {
    /// Root for `RewardPool/`, `_lEffects/`, `_lResidents/org/`, ... (legacy:
    /// the parent of `<out>`).
    pub sibling_root: PathBuf,
    /// Destination of the accumulated `collection.xml` (legacy:
    /// `<cwd>/collection.xml`). `None` when the cache step writes it anyway.
    pub collection_path: Option<PathBuf>,
}

/// Parsed legacy command line (`Main` lines 227-274).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyArgs {
    pub source_root: PathBuf,
    pub out_dir: PathBuf,
    pub language: Language,
    /// `-c`: insert translated comments in `formatXML`.
    pub comments: bool,
    /// `-f`: write complete assets and fix `BaseAssetGUID` dependencies.
    pub fix: bool,
    /// `-t`: move formatted files into `<out>/<Template>/`.
    pub template_folders: bool,
    /// `-y`: replace a non-empty output folder.
    pub overwrite: bool,
    /// `-u:file`, or the default bundled list.
    pub templates: TemplateList,
    /// `-g:GUID`; an empty `-g:` is treated as absent, like C#.
    pub guid_only: Option<String>,
    /// `-m`.
    pub modtool: bool,
}

/// Everything [`run_legacy_split`] needs.
#[derive(Debug, Clone)]
pub struct LegacySplitOptions {
    /// Explicit local XML inputs (see [`LocalSource`]).
    pub source: LocalSource,
    /// Output folder (`<out>`). Must not be a filesystem root, the current
    /// directory (or an ancestor), or an ancestor of a source XML file.
    pub out_dir: PathBuf,
    /// Template list for normal extraction (`-u[:file]` / default).
    pub templates: TemplateList,
    /// `-c`.
    pub comments: bool,
    /// `-f`.
    pub fix: bool,
    /// `-t`.
    pub template_folders: bool,
    /// `-y`.
    pub overwrite: OverwritePolicy,
    /// `-g:GUID`. `Some("")` behaves like `None` (C# checks `Length > 0`).
    pub guid_only: Option<String>,
    /// `-m`; `None` disables modtool mode.
    pub modtool: Option<ModToolTargets>,
}

impl LegacySplitOptions {
    /// Options with defaults for everything except the two required paths.
    pub fn new(source: LocalSource, out_dir: impl Into<PathBuf>) -> Self {
        Self {
            source,
            out_dir: out_dir.into(),
            templates: TemplateList::Bundled,
            comments: false,
            fix: false,
            template_folders: false,
            overwrite: OverwritePolicy::FailIfNotEmpty,
            guid_only: None,
            modtool: None,
        }
    }

    /// Parse `AssetSplit <source> <out> <lang> ...` and resolve a local
    /// source folder. When the source is an Anno install that still needs RDA
    /// extraction, returns [`LegacySplitError::RdaExtractionRequired`] with
    /// the legacy filter; extract the files, then call again with the folder
    /// (or build [`LegacySplitOptions`] directly from a [`LocalSource`]).
    pub fn from_legacy_args(
        args: &[String],
        modtool_targets: Option<ModToolTargets>,
    ) -> Result<Self, LegacySplitError> {
        let parsed = parse_legacy_args(args)?;
        let source = match plan_local_source(&parsed.source_root, &parsed.language) {
            SourcePlan::Ready(source) => source,
            SourcePlan::NeedsRdaExtract {
                root,
                missing,
                filter,
            } => {
                return Err(LegacySplitError::RdaExtractionRequired {
                    root,
                    missing,
                    filter,
                });
            }
        };
        parsed.into_options(source, modtool_targets)
    }

    /// Run the full pipeline on the configured local source files.
    pub fn run(&self) -> Result<LegacySplitSummary, LegacySplitError> {
        run_legacy_split(self)
    }
}

impl LegacyArgs {
    /// Build runnable options once local source files are available.
    ///
    /// `-m` requires `modtool_targets`; legacy's implicit `..` / CWD targets
    /// are deliberately not inferred here.
    pub fn into_options(
        self,
        source: LocalSource,
        modtool_targets: Option<ModToolTargets>,
    ) -> Result<LegacySplitOptions, LegacySplitError> {
        let modtool = if self.modtool {
            Some(modtool_targets.ok_or(LegacySplitError::ModToolTargetsRequired)?)
        } else {
            None
        };
        Ok(LegacySplitOptions {
            source,
            out_dir: self.out_dir,
            templates: self.templates,
            comments: self.comments,
            fix: self.fix,
            template_folders: self.template_folders,
            overwrite: if self.overwrite {
                OverwritePolicy::ReplaceOutputRoot
            } else {
                OverwritePolicy::FailIfNotEmpty
            },
            guid_only: self.guid_only,
            modtool,
        })
    }

    /// Inspect `source_root` for the XML files the pipeline needs.
    pub fn plan_source(&self) -> SourcePlan {
        plan_local_source(&self.source_root, &self.language)
    }
}

/// Report returned by [`run_legacy_split`] / [`run_legacy_split_with_document`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LegacySplitSummary {
    /// `//Assets/Asset` definitions visited in normal mode. `-g` does not
    /// iterate definitions, so this stays 0 there.
    pub assets_scanned: usize,
    /// Assets selected by the template list (normal mode) or located by the
    /// recursive `-g` lookup (each located asset in the base chain counts).
    pub assets_matched: usize,
    /// Whether an existing non-empty output root was deleted (`-y`).
    pub output_root_replaced: bool,
    /// Files written to `<out>/` during extraction (not `-f` outputs).
    pub extracted_top_level: usize,
    /// Files written to `<out>/BaseAssetGUID/`.
    pub extracted_base_asset: usize,
    /// Fixlist assets rebuilt from templates, properties and scalar values.
    pub merged_template_assets: usize,
    /// Derived assets written to `<out>/` by `-f` dependency fixing.
    pub fixed_dependencies: usize,
    /// Top-level files processed by `formatXML` (before `-t` moves).
    pub formatted_files: usize,
    /// Comments inserted by `-c`.
    pub comments_inserted: usize,
    /// `<VectorElement>` nodes removed by `formatXML`.
    pub vector_elements_removed: usize,
    /// `<Ingredient>` nodes appended by `formatXML`.
    pub ingredients_added: usize,
    /// Files moved into `<out>/<Template>/` by `-t`.
    pub template_folder_moves: usize,
    /// Files written to modtool sibling folders during extraction.
    pub sibling_folder_writes: usize,
    /// `<ModOp>` nodes imported into `collection.xml`.
    pub collection_modops: usize,
    /// Non-fatal conditions encountered while processing malformed or
    /// incomplete input (the legacy program crashed or silently skipped).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Detailed result of one [`fix_file`] call (C# `FixFile`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FixFileReport {
    /// Unique paths emitted by [`find_all_nodes`]. C#'s duplicate-sibling
    /// entries are fixed; each legitimate indexed path appears once.
    pub paths: usize,
    /// Paths skipped because they were empty, contained `BaseAssetGUID`, or
    /// could not be resolved in the base/fix documents.
    pub paths_skipped: usize,
    /// Paths whose missing base chain was created. Indexed gaps are
    /// materialized up to the requested ordinal (C# created only one sibling
    /// and selected `[last()]`, losing values when an earlier sibling had no
    /// text leaves).
    pub paths_created: usize,
    /// Successful leaf replacements.
    pub replacements: usize,
    /// `<VectorElement>` children of any `<Item>` removed from the base.
    pub vector_elements_removed: usize,
    /// Whether the `<ModOp>` `GUID` attribute was rewritten from
    /// `Standard/GUID`.
    pub guid_attribute_updated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Detailed result of one [`format_document`] call (C# `formatXML`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FormatReport {
    pub vector_elements_removed: usize,
    pub comments_inserted: usize,
    pub ingredients_added: usize,
    /// Text of `//Asset/Template` (used by `-t`); `None` when missing.
    pub template: Option<String>,
}

/// Errors from the legacy pipeline.
#[derive(Debug, Error)]
pub enum LegacySplitError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("XML error: {0}")]
    Xml(#[from] XmlError),
    #[error("cannot parse {path}: {source}")]
    XmlFile {
        path: PathBuf,
        #[source]
        source: XmlError,
    },
    #[error("invalid legacy arguments: {0}")]
    Args(String),
    #[error("{0}")]
    Help(&'static str),
    #[error("source XML file is missing: {0}")]
    MissingSource(PathBuf),
    #[error("source assets XML has no root element: {0}")]
    MissingRoot(PathBuf),
    #[error("template list file is missing: {0}")]
    MissingTemplateList(PathBuf),
    #[error(
        "output folder is not empty: {0}; pass -y / OverwritePolicy::ReplaceOutputRoot to replace it"
    )]
    OutputNotEmpty(PathBuf),
    #[error("refusing unsafe output root: {0}")]
    UnsafeOutputRoot(String),
    #[error("unsafe output path: {0}")]
    UnsafePath(String),
    #[error("unsafe template folder name: {0:?}")]
    UnsafeTemplateFolder(String),
    #[error(
        "modtool mode (-m) requires explicit ModToolTargets (sibling_root and collection_path)"
    )]
    ModToolTargetsRequired,
    #[error(
        "RDA extraction required: local source XMLs are missing in {root}: {missing:?}; extract with filter {filter:?}"
    )]
    RdaExtractionRequired {
        root: PathBuf,
        missing: Vec<String>,
        filter: &'static str,
    },
}
