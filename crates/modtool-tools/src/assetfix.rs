//! Direct Rust port of `AssetFix.exe` (ILSpy:
//! `_research/extracted/ilspy/AssetFix/AssetFix.decompiled.cs`, 869 lines).
//!
//! # C# function -> Rust mapping
//!
//! | C# function | C# lines | Rust |
//! |---|---|---|
//! | constants `fixlist`, `templates_used` | 85-111 | reused [`modtool_anno::legacy_split::FIXLIST`]; `templates_used` is dead in AssetFix (see deviations) |
//! | `parseCMD` (empty stub) | 113-119 | not applicable (no behaviour) |
//! | `deleteWorldMap` | 121-146 | [`crate::worldmap::delete_world_map`] |
//! | `fixWorldMap` | 148-256 | [`crate::worldmap::fix_world_map`] |
//! | `readSplines` | 258-270 | [`crate::worldmap::write_read_splines`] |
//! | `countSplines` | 272-285 | [`crate::worldmap::count_splines`] (unreachable in C#, exposed as `-n`) |
//! | `replaceSplines` | 287-364 | [`crate::worldmap::replace_splines_file`] (`SplineVariant::AssetFix`) |
//! | `CalcZ` | 366-369 | [`crate::worldmap::calc_z`] / [`crate::worldmap::calc_z_string`] |
//! | `ShortHelp` | 371-383 | [`ASSETFIX_SHORT_HELP`], [`AssetFix::run_cli`] |
//! | `Extract` | 385-404 | [`AssetFix::extract_group`] |
//! | `LongHelp` | 406-426 | [`ASSETFIX_LONG_HELP`], [`AssetFix::run_cli`] |
//! | `Main` | 428-581 | [`AssetFix::run_cli`] + [`AssetFix::run_main`] |
//! | `FixFile` | 583-687 | reused [`modtool_anno::legacy_split::fix_file`] (identical function, shared with AssetSplit; fixed by that module's audit) |
//! | `ReadDictionary` | 689-700 | [`read_dictionary`] (thin wrapper over `legacy_split::read_translator`) |
//! | `translate` | 702-709 | [`translate`] |
//! | `findAllNodes` | 711-742 | reused [`modtool_anno::legacy_split::find_all_nodes`] |
//! | `formatXML` | 744-849 | reused [`modtool_anno::legacy_split::format_document`] + [`AssetFix::run_main`] |
//! | `ReadProperties` | 851-868 | [`read_properties`] (wrapper over `legacy_split::read_property_names`) |
//! | `DocumentExtensions.ToXmlDocument` / `ToXDocument` | 34-47 | not needed: the in-memory template merge edits the tolerant DOM directly instead of round-tripping through `XDocument` |
//!
//! # Deliberate deviations (bug fixes)
//!
//! The user rule for this revival is that original defects are not carried
//! into Rust. The following C# behaviours were fixed and are covered by tests:
//!
//! * **Language `none`** (lines 481-484): `modtool_language` was always
//!   `"texts_" + lang + ".xml"`, so the `!= "none"` guard was always true and
//!   `none` tried to load `texts_none.xml`. [`AssetFixLanguage::None`] really
//!   disables localization; the CLI maps `-none`/`none` to it.
//! * **`-y` ignored** (help vs `Main`): `-y` now controls whether an existing
//!   target file may be replaced (`AssetFixRequest::overwrite`). Without `-y`
//!   an existing target is refused with [`ToolsError::OutputExists`]; the old
//!   program silently overwrote it. `AssetFixRequest::overwrite` defaults to
//!   `false` for direct API callers; `run_cli` sets it from `-y`.
//! * **Unreachable `countSplines`** (duplicate `-l` branch, lines 451-462):
//!   `-l` keeps the live `readSplines` meaning; the dead count helper is now
//!   reachable as `-n` and [`AssetFix::count_splines`].
//! * **No merge path** (lines 496-579): if the asset has no `BaseAssetGUID`
//!   merge and its template is not in the fixlist, C# ran `formatXML` on a
//!   missing `result.xml` (exit 2) or, worse, on an unrelated pre-existing
//!   `result.xml`. The port refuses with [`ToolsError::NoMergePath`] and never
//!   formats an arbitrary existing target.
//! * **Wrong target/input overlap**: target equal to the partial asset, the
//!   selected base asset, properties/templates/texts or `used_templates.txt`
//!   is refused instead of overwriting inputs.
//! * **Non-deterministic base asset lookup** (line 506): the old code took
//!   `Directory.GetFiles(...)[0]` (filesystem order). The port sorts candidate
//!   file names case-insensitively and warns when more than one matches.
//! * **`used_templates.txt` dead read** (line 477): `modtool_templates_list`
//!   was never read. [`AssetFixLayout::used_templates_path`] is optional; the
//!   port still reads the file when configured (and fails when it is missing,
//!   preserving the old dependency), reports its line count, but does not
//!   pretend it affects selection.
//! * **`BaseAssetGUID` when `EditorFiles\_tAll` is missing**: C# crashed with
//!   `DirectoryNotFoundException`; the port reports the missing directory when
//!   an editor root is configured, and warns/skips when no editor root was
//!   supplied.
//! * **Target directory**: parent directories of the target are created and
//!   writes are atomic, so a failed save cannot truncate the previous target.
//! * **Translator duplicates**: `Dictionary.Add` threw on duplicate text GUIDs;
//!   the shared reader keeps the last value (same as the AssetSplit port).
//! * **Fixed in reused code**: `FixFile`/`findAllNodes`/`formatXML` are the
//!   shared implementations from `modtool_anno::legacy_split`; the duplicate
//!   sibling paths, comment `newChild` stale-node bug and similar defects noted
//!   there are inherited fixes rather than reimplemented.
//!
//! Behaviour intentionally preserved:
//! * `formatXML` removes every `<VectorElement>`, inserts localized comments
//!   (shared sanitizer, including its hyphen-run fix), and fills
//!   `Cost/Costs/Item[1..6]` with the
//!   hard-coded Africa/default Ingredient GUIDs, preserving existing
//!   `<Ingredient>` children. See `legacy_split::format_document` and its
//!   tests.
//! * `FixFile` copies scalar leaf values only (no attributes), skips any path
//!   containing `BaseAssetGUID`, creates missing paths, strips
//!   `<Item><VectorElement>`, and rewrites the ModOp `GUID` attribute.
//! * The template merge adds template `<Properties>` children and then only
//!   missing `<DefaultValues>` children from `properties.xml`.
//! * The `fixlist` contains 67 templates; non-fixlist templates are only
//!   processed through the BaseAssetGUID path.
//! * `-c` is detected anywhere in the argument list; unknown flags are ignored
//!   (C# `args.Contains("-c")`).
//! * `readSplines` output stays `x|z`; `replaceSplines` input stays
//!   `name;name2;flag` + `x;y;z`.
//!
//! # Paths
//!
//! `AssetFix.exe` ran from `ModTool\bin` and used `..\source_xml`,
//! `..\res\used_templates.txt`, `..\EditorFiles\_tAll`, and `CWD` files
//! `splines.txt`, `splines_count.txt`, `__TEST.xml`. [`AssetFixLayout`] names
//! every one of these explicitly. [`AssetFixLayout::from_modtool_root`] maps
//! the legacy layout relative to an explicit ModTool root and `AnnoMods` root.
//! [`AssetFix::run_cli`] reproduces the argument grammar; the world-map modes
//! derive the C# path from the `AnnoMods` argument (as the old CLI did),
//! while the direct methods use [`AssetFixLayout::world_map_path`].
//!
//! # Dead / UI-only C# state
//!
//! The following AssetFix fields are not carried over because nothing in the
//! decompiled program uses them for behaviour: `FileWatcher_ToUpdate`,
//! `FileWatcher`, `FileWatcher_Updating`, `tasks`, the static `assets`
//! document (loaded empty and never populated), `modtool_templates` (declared
//! but never read), `src_folder`/`AnnoMods` (replaced by explicit layout
//! paths), `fullpath` (only used by `findAllNodes`, which is reused from
//! `legacy_split`), and the 130-entry `templates_used` array (the live code
//! reads `used_templates.txt` into `modtool_templates_list` and never uses it;
//! AssetFix's array is also dead data). `parseCMD` is an empty stub and has no
//! Rust counterpart. The `-y` flag appears only in the help text in C#; its
//! fixed meaning is documented above.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use modtool_anno::legacy_split::{
    self, FIXLIST, FixFileReport, FormatReport, Language, LocalSource,
};
use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use serde::Serialize;

use crate::common::{
    ToolsError, all_elements, csharp_inner_text, ensure_output_not_input, find_prefixed_xml,
    import_node, read_dictionary_file, read_document, read_properties_file, read_property_names,
    read_translator, write_atomic,
};
use crate::pretty::save_pretty;
use crate::worldmap::{
    self, CountSplinesReport, DeleteWorldMapReport, FixWorldMapReport, ReadSplinesReport,
    ReplaceSplinesReport, SplineVariant, assetfix_world_map_path,
};

/// AssetFix short help (C# `ShortHelp`, lines 371-383). Unlike C#, the Rust
/// CLI returns instead of calling `Environment.Exit(1)`.
pub const ASSETFIX_SHORT_HELP: &str = "\n--------------------------------\nAssetFix 1.0, 2022 by Pogobuckel\n--------------------------------\nSyntax:\nAssetFix <asset.xml> <result.xml> <lang> [-c] [-y]\n\nAssetSplit -h for help\n";

/// AssetFix long help. The C# `LongHelp` (lines 406-426) described `<source>`
/// as the game path and `<out>` as an output folder, although the normal mode
/// actually takes a partial asset and a result XML file, and `-y` was never
/// parsed. The port keeps the banner and syntax but corrects those misleading
/// descriptions and documents the fixed `-n` (formerly unreachable
/// `countSplines`) entry point.
pub const ASSETFIX_LONG_HELP: &str = "\n+-------------------------------------------------------------------------+\n|      AssetFix is part of the ModTool Collection (c) 2022 Pogobuckel     |\n+-------------------------------------------------------------------------+\n\nSyntax:\nAssetFix <asset.xml> <result.xml> <lang> [-c] [-y]\n\n<source>    path to the partial asset XML (mandatory)\n<out>       path to the result XML (mandatory)\n<lang>      language to use (mandatory)\n[-c]        create commented GUIDs\n[-y]        overwrite an existing result file\n[-n]        count splines: AssetFix <AnnoMods> -n <XPath>\n\nLanguages can be: english, french, german, italian, polish, spanish, or none\n\n";

/// Language selection for AssetFix. C# built `"texts_" + args[2] + ".xml"` and
/// had a dead `none` check; this enum fixes that while supporting an explicit
/// texts file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetFixLanguage {
    /// No translation dictionary (`-none`). C# would try `texts_none.xml`.
    None,
    /// `<source_root>/texts_<name>.xml`.
    Named(String),
    /// Explicit texts XML path.
    File(PathBuf),
}

impl AssetFixLanguage {
    /// Parse the legacy `<lang>` token; `none` disables localization (fix).
    pub fn from_legacy(token: &str) -> Self {
        if token == "none" {
            Self::None
        } else {
            Self::Named(token.to_owned())
        }
    }

    /// Texts XML path beneath `source_root`, or `None` for [`Self::None`].
    pub fn texts_path(&self, source_root: &Path) -> Option<PathBuf> {
        match self {
            Self::None => None,
            Self::Named(name) => Some(source_root.join(format!("texts_{name}.xml"))),
            Self::File(path) => Some(path.clone()),
        }
    }
}

/// Explicit filesystem locations for AssetFix. All fields are public so callers
/// can place inputs/outputs wherever they like.
#[derive(Debug, Clone)]
pub struct AssetFixLayout {
    /// `..\source_xml`: contains `properties.xml`, `templates.xml`, `texts_*.xml`.
    pub source_root: PathBuf,
    /// `..\res\used_templates.txt`. Optional because the value is dead in the
    /// C# AssetFix; when present it is read and validated for parity.
    pub used_templates_path: Option<PathBuf>,
    /// `..\EditorFiles`: `_tAll` is searched for BaseAssetGUID files. `None`
    /// disables the lookup with a warning.
    pub editor_files_dir: Option<PathBuf>,
    /// `<AnnoMods>\[Sessions] ModTool\...\world_map_01.xml` used by the direct
    /// world-map methods.
    pub world_map_path: PathBuf,
    /// `CWD\splines.txt` (readSplines output, replaceSplines input).
    pub splines_path: PathBuf,
    /// `CWD\splines_count.txt` (countSplines output).
    pub splines_count_path: PathBuf,
    /// `..\source_xml\assets.xml` (Extract input).
    pub extract_assets_path: PathBuf,
    /// `CWD\__TEST.xml` (Extract output).
    pub extract_output_path: PathBuf,
}

impl AssetFixLayout {
    /// Map the original `ModTool\bin`-relative layout onto an explicit ModTool
    /// root (parent of `bin`) and game `mods` folder (`AnnoMods`).
    pub fn from_modtool_root(modtool_root: &Path, anno_mods: &Path) -> Self {
        let source_root = modtool_root.join("source_xml");
        Self {
            source_root: source_root.clone(),
            used_templates_path: Some(modtool_root.join("res").join("used_templates.txt")),
            editor_files_dir: Some(modtool_root.join("EditorFiles")),
            world_map_path: assetfix_world_map_path(anno_mods),
            splines_path: modtool_root.join("bin").join("splines.txt"),
            splines_count_path: modtool_root.join("bin").join("splines_count.txt"),
            extract_assets_path: source_root.join("assets.xml"),
            extract_output_path: modtool_root.join("bin").join("__TEST.xml"),
        }
    }
}

/// Request for the normal `AssetFix <asset.xml> <result.xml> <lang> ...` mode.
#[derive(Debug, Clone)]
pub struct AssetFixRequest {
    pub partial_file: PathBuf,
    pub target_file: PathBuf,
    pub language: AssetFixLanguage,
    /// `-c`: insert localized comments in `formatXML`.
    pub comments: bool,
    /// C# `modtool_fix` is always true; exposed for callers/tests.
    pub fix_dependencies: bool,
    /// Replaces the C# no-op `-y`: allow replacing an existing target file.
    pub overwrite: bool,
}

impl AssetFixRequest {
    /// Defaults: no comments, dependency fixing enabled, existing target
    /// refused (the safe default; pass `-y` / set `overwrite` to replace).
    pub fn new(
        partial_file: impl Into<PathBuf>,
        target_file: impl Into<PathBuf>,
        language: AssetFixLanguage,
    ) -> Self {
        Self {
            partial_file: partial_file.into(),
            target_file: target_file.into(),
            language,
            comments: false,
            fix_dependencies: true,
            overwrite: false,
        }
    }
}

/// Successful BaseAssetGUID merge.
#[derive(Debug, Clone, Serialize)]
pub struct BaseAssetFixReport {
    pub base_guid: String,
    pub base_file: PathBuf,
    pub matched_files: usize,
    pub fix: FixFileReport,
}

/// Successful fixlist template rebuild.
#[derive(Debug, Clone, Serialize)]
pub struct TemplateMergeReport {
    pub template: String,
    pub properties_found: bool,
    pub template_children_imported: usize,
    pub defaults_imported: usize,
    pub fix: FixFileReport,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Report of the normal AssetFix mode.
#[derive(Debug, Clone, Serialize)]
pub struct AssetFixReport {
    pub partial_file: PathBuf,
    pub target_file: PathBuf,
    pub template: String,
    pub guid: String,
    /// Lines of `used_templates.txt` when configured (dead in C#, reported for
    /// evidence).
    pub used_templates_lines: Option<usize>,
    pub translator_entries: usize,
    pub property_names: usize,
    pub base_fix: Option<BaseAssetFixReport>,
    pub template_merge: Option<TemplateMergeReport>,
    pub format: FormatReport,
    pub target_written: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Report of `-x <GUID>` (hidden AssetSplit helper).
#[derive(Debug, Clone, Serialize)]
pub struct ExtractReport {
    pub group_guid: String,
    pub source: PathBuf,
    pub output: PathBuf,
    pub group: String,
    pub attributes_copied: usize,
}

/// Result of parsing/dispatching the C# `Main` command line.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AssetFixOutcome {
    LongHelp,
    ShortHelp,
    Extract(ExtractReport),
    FixWorldMap(FixWorldMapReport),
    DeleteWorldMap(DeleteWorldMapReport),
    ReadSplines(ReadSplinesReport),
    CountSplines(CountSplinesReport),
    ReplaceSplines(ReplaceSplinesReport),
    Main(Box<AssetFixReport>),
}

/// AssetFix engine bound to explicit paths.
#[derive(Debug, Clone)]
pub struct AssetFix {
    layout: AssetFixLayout,
}

impl AssetFix {
    pub fn new(layout: AssetFixLayout) -> Self {
        Self { layout }
    }

    pub fn layout(&self) -> &AssetFixLayout {
        &self.layout
    }

    /// C# `ReadDictionary`: read `//Texts/Text` into `GUID -> Text`.
    pub fn read_dictionary(
        &self,
        texts_path: &Path,
    ) -> Result<HashMap<String, String>, ToolsError> {
        read_dictionary_file(texts_path)
    }

    /// C# `ReadProperties`: names of elements whose `InnerText` is exactly `"0"`.
    pub fn read_properties(&self, properties_path: &Path) -> Result<HashSet<String>, ToolsError> {
        read_properties_file(properties_path)
    }

    /// C# `ReadDictionary(modtool_language)` from the configured source root.
    /// Returns the dictionary and path used. `AssetFixLanguage::None` yields an
    /// empty dictionary and no path (fix for the dead `none` check).
    pub fn load_translator(
        &self,
        language: &AssetFixLanguage,
    ) -> Result<(HashMap<String, String>, Option<PathBuf>), ToolsError> {
        let Some(path) = language.texts_path(&self.layout.source_root) else {
            return Ok((HashMap::new(), None));
        };
        let document = read_document(&path)?;
        Ok((read_translator(&document), Some(path)))
    }

    /// Read `used_templates.txt` (`File.ReadAllLines` semantics). C# required
    /// this file but never used its contents.
    pub fn read_used_templates(&self) -> Result<Vec<String>, ToolsError> {
        let Some(path) = &self.layout.used_templates_path else {
            return Err(ToolsError::InvalidArguments(
                "used_templates_path is not configured".to_owned(),
            ));
        };
        read_csharp_lines_file_wrapper(path)
    }

    /// Run the normal asset mode (`Main`, lines 428-581), with the fixes
    /// documented in the module docs.
    pub fn run_main(&self, request: &AssetFixRequest) -> Result<AssetFixReport, ToolsError> {
        let mut warnings = Vec::new();
        let properties_path = self.layout.source_root.join("properties.xml");
        let templates_path = self.layout.source_root.join("templates.xml");
        let texts_path = request.language.texts_path(&self.layout.source_root);
        let used_templates_path = self.layout.used_templates_path.clone();

        // Validate output before doing any work. The C# version wrote the
        // target even when it was the source asset or an unrelated pre-existing
        // file.
        let mut guard_inputs: Vec<PathBuf> = vec![
            request.partial_file.clone(),
            properties_path.clone(),
            templates_path.clone(),
        ];
        if let Some(texts) = &texts_path {
            guard_inputs.push(texts.clone());
        }
        if let Some(used) = &used_templates_path {
            guard_inputs.push(used.clone());
        }
        let guard_refs: Vec<&Path> = guard_inputs.iter().map(PathBuf::as_path).collect();
        ensure_output_not_input(&request.target_file, &guard_refs)?;
        if request.target_file.exists() && !request.overwrite {
            return Err(ToolsError::OutputExists(request.target_file.clone()));
        }

        // C# line 477: read used_templates.txt (dead value).
        let used_templates_lines = match &used_templates_path {
            Some(path) => {
                if !path.is_file() {
                    return Err(ToolsError::MissingInput(path.clone()));
                }
                let lines = read_csharp_lines_file_wrapper(path)?;
                Some(lines.len())
            }
            None => {
                warnings.push(
                    "used_templates_path is not configured; the C# tool required this dead input"
                        .to_owned(),
                );
                None
            }
        };

        // properties.xml and templates.xml (C# lines 485-491). Read
        // properties once instead of twice.
        if !properties_path.is_file() {
            return Err(ToolsError::MissingInput(properties_path));
        }
        if !templates_path.is_file() {
            return Err(ToolsError::MissingInput(templates_path));
        }
        let properties_document = read_document(&properties_path)?;
        let templates_document = read_document(&templates_path)?;
        let property_names = read_property_names(&properties_document);

        // Translator (C# lines 481-484 / ReadDictionary).
        let translator = match &texts_path {
            Some(path) => {
                if !path.is_file() {
                    return Err(ToolsError::MissingInput(path.clone()));
                }
                let document = read_document(path)?;
                read_translator(&document)
            }
            None => HashMap::new(),
        };

        // C# lines 500-517: load partial, then fix BaseAssetGUID dependency.
        let partial_document = read_document(&request.partial_file)?;
        let mut working_file = request.partial_file.clone();
        let mut base_fix = None;
        let mut target_written = false;
        if request.fix_dependencies
            && let Some(base_guid_node) = find_asset_path(&partial_document, &["BaseAssetGUID"])
        {
            let base_guid = csharp_inner_text(&partial_document, base_guid_node);
            match &self.layout.editor_files_dir {
                    Some(editor_files) => {
                        let t_all = editor_files.join("_tAll");
                        if !t_all.is_dir() {
                            return Err(ToolsError::MissingDirectory(t_all));
                        }
                        let matches =
                            find_prefixed_xml(&t_all, &format!("{base_guid} ["))?;
                        if matches.len() > 1 {
                            warnings.push(format!(
                                "{} files matched BaseAssetGUID {}; using deterministic first match {}",
                                matches.len(),
                                base_guid,
                                matches[0].display()
                            ));
                        }
                        if let Some(base_file) = matches.first() {
                            ensure_output_not_input(&request.target_file, &[base_file.as_path()])?;
                            let mut base_document = read_document(base_file)?;
                            let fix = legacy_split::fix_file(&mut base_document, &partial_document)?;
                            save_legacy_document(&base_document, &request.target_file)?;
                            base_fix = Some(BaseAssetFixReport {
                                base_guid,
                                base_file: base_file.clone(),
                                matched_files: matches.len(),
                                fix,
                            });
                            working_file = request.target_file.clone();
                            target_written = true;
                        } else {
                            warnings.push(format!(
                                "BaseAssetGUID {base_guid} has no matching file in {}; continuing with the partial asset",
                                t_all.display()
                            ));
                        }
                    }
                    None => warnings.push(format!(
                        "partial asset declares BaseAssetGUID {base_guid} but editor_files_dir is not configured; dependency fixing skipped"
                    )),
                }
        }

        // C# lines 518-541: load partialFile (target after BaseAssetGUID fix)
        // and read Template / GUID. Missing nodes were unhandled exceptions.
        let working_document = read_document(&working_file)?;
        let template = find_asset_path(&working_document, &["Template"])
            .map(|node| csharp_inner_text(&working_document, node))
            .ok_or_else(|| {
                ToolsError::missing_element(working_file.display().to_string(), "//Asset/Template")
            })?;
        let guid = find_asset_path(&working_document, &["Values", "Standard", "GUID"])
            .map(|node| csharp_inner_text(&working_document, node))
            .ok_or_else(|| {
                ToolsError::missing_element(
                    working_file.display().to_string(),
                    "//Asset/Values/Standard/GUID",
                )
            })?;

        let mut template_merge = None;
        if FIXLIST.contains(&template.as_str()) {
            // C# lines 542-578: rebuild from template properties + defaults and
            // merge the extracted asset values into it.
            let mut merge_base = build_merge_base(&guid, &template)?;
            let values = find_path_anywhere(&merge_base, &["Asset", "Values"])
                .ok_or_else(|| ToolsError::data(None, "merge base has no Asset/Values"))?;
            let mut merge_report = TemplateMergeReport {
                template: template.clone(),
                properties_found: false,
                template_children_imported: 0,
                defaults_imported: 0,
                fix: FixFileReport::default(),
                warnings: Vec::new(),
            };
            match find_template_properties(&templates_document, &template) {
                Some(properties) => {
                    merge_report.properties_found = true;
                    for child in templates_document.children(properties) {
                        if let Some(imported) =
                            import_node(&mut merge_base, &templates_document, child)?
                        {
                            merge_base.append_child(values, imported)?;
                            merge_report.template_children_imported += 1;
                        }
                    }
                }
                None => merge_report.warnings.push(format!(
                    "template {template:?} not found in {}; rebuilding from defaults and asset values only",
                    templates_path.display()
                )),
            }
            // C# lines 554-576: fill missing children of every Values property
            // from //DefaultValues/<name> in properties.xml.
            let property_children: Vec<NodeId> = merge_base.child_elements(values).collect();
            for property in property_children {
                let Some(property_name) = merge_base.name(property).map(str::to_owned) else {
                    continue;
                };
                let Some(defaults) = find_path_anywhere(
                    &properties_document,
                    &["DefaultValues", property_name.as_str()],
                ) else {
                    continue;
                };
                let existing: HashSet<String> = merge_base
                    .child_elements(property)
                    .filter_map(|child| merge_base.name(child).map(str::to_owned))
                    .collect();
                let default_children: Vec<NodeId> =
                    properties_document.child_elements(defaults).collect();
                for default_child in default_children {
                    let Some(default_name) =
                        properties_document.name(default_child).map(str::to_owned)
                    else {
                        continue;
                    };
                    if existing.contains(&default_name) {
                        continue;
                    }
                    if let Some(imported) =
                        import_node(&mut merge_base, &properties_document, default_child)?
                    {
                        merge_base.append_child(property, imported)?;
                        merge_report.defaults_imported += 1;
                    }
                }
            }
            merge_report.fix = legacy_split::fix_file(&mut merge_base, &working_document)?;
            save_legacy_document(&merge_base, &request.target_file)?;
            template_merge = Some(merge_report);
            target_written = true;
        } else if !target_written {
            // Fixed: C# proceeded to formatXML(targetFile), which either failed
            // or formatted a pre-existing unrelated file.
            return Err(ToolsError::NoMergePath {
                asset: working_file,
                template,
            });
        }

        // C# line 579: formatXML(targetFile).
        let mut target_document = read_document(&request.target_file)?;
        let format = legacy_split::format_document(
            &mut target_document,
            request.comments,
            &property_names,
            &translator,
        )?;
        save_legacy_document(&target_document, &request.target_file)?;

        if let Some(base) = &base_fix {
            warnings.extend(base.fix.warnings.iter().cloned());
        }
        if let Some(merge) = &template_merge {
            warnings.extend(merge.warnings.iter().cloned());
            warnings.extend(merge.fix.warnings.iter().cloned());
        }

        Ok(AssetFixReport {
            partial_file: request.partial_file.clone(),
            target_file: request.target_file.clone(),
            template,
            guid,
            used_templates_lines,
            translator_entries: translator.len(),
            property_names: property_names.len(),
            base_fix,
            template_merge,
            format,
            target_written,
            warnings,
        })
    }

    /// Port of `Extract(arg)` (lines 385-404): clone the first
    /// `//Group[GUID='arg']` from the source assets XML into a
    /// `<ModOps><ModOp>` wrapper and save it as the configured `__TEST.xml`.
    pub fn extract_group(&self, group_guid: &str) -> Result<ExtractReport, ToolsError> {
        ensure_output_not_input(
            &self.layout.extract_output_path,
            &[self.layout.extract_assets_path.as_path()],
        )?;
        let assets = read_document(&self.layout.extract_assets_path)?;
        let root = assets.root_element().ok_or_else(|| {
            ToolsError::missing_element(
                self.layout.extract_assets_path.display().to_string(),
                "root element",
            )
        })?;
        let _ = root;
        let group = all_elements(&assets)
            .into_iter()
            .filter(|&node| assets.name(node) == Some("Group"))
            .find(|&node| {
                assets
                    .children_named(node, "GUID")
                    .any(|guid| csharp_inner_text(&assets, guid) == group_guid)
            })
            .ok_or_else(|| {
                ToolsError::missing_element(
                    self.layout.extract_assets_path.display().to_string(),
                    format!("//Group[GUID='{group_guid}']"),
                )
            })?;
        let mut wrapper = Document::parse("<ModOps><ModOp></ModOp></ModOps>")?;
        let wrapper_root = wrapper
            .root_element()
            .ok_or_else(|| ToolsError::missing_element("Extract wrapper", "ModOps"))?;
        let mod_op = wrapper
            .child(wrapper_root, "ModOp")
            .ok_or_else(|| ToolsError::missing_element("Extract wrapper", "ModOp"))?;
        let imported = import_node(&mut wrapper, &assets, group)?
            .ok_or_else(|| ToolsError::data(None, "group could not be imported"))?;
        let attributes_copied = wrapper.attrs(imported).len();
        wrapper.append_child(mod_op, imported)?;
        save_pretty(&wrapper, &self.layout.extract_output_path)?;
        Ok(ExtractReport {
            group_guid: group_guid.to_owned(),
            source: self.layout.extract_assets_path.clone(),
            output: self.layout.extract_output_path.clone(),
            group: "Group".to_owned(),
            attributes_copied,
        })
    }

    /// `AssetFix <AnnoMods> -w <newguid> <xpos> <ypos>` using
    /// [`AssetFixLayout::world_map_path`].
    pub fn fix_world_map(
        &self,
        new_guid: &str,
        x_pos: &str,
        y_pos: &str,
    ) -> Result<FixWorldMapReport, ToolsError> {
        worldmap::fix_world_map(&self.layout.world_map_path, new_guid, x_pos, y_pos)
    }

    /// `AssetFix <AnnoMods> -d <guid>` using the configured world map.
    pub fn delete_world_map(&self, guid: &str) -> Result<DeleteWorldMapReport, ToolsError> {
        worldmap::delete_world_map(&self.layout.world_map_path, guid)
    }

    /// `AssetFix <AnnoMods> -l <XPath>`: write `x|z` rows to `splines.txt`.
    pub fn read_splines(&self, xpath: &str) -> Result<ReadSplinesReport, ToolsError> {
        worldmap::write_read_splines(
            &self.layout.world_map_path,
            xpath,
            &self.layout.splines_path,
        )
    }

    /// The fixed `countSplines`: write count + `x|z` rows to
    /// `splines_count.txt`.
    pub fn count_splines(&self, xpath: &str) -> Result<CountSplinesReport, ToolsError> {
        worldmap::count_splines(
            &self.layout.world_map_path,
            xpath,
            &self.layout.splines_count_path,
        )
    }

    /// `AssetFix <AnnoMods> -s`: replace spline points from `splines.txt`.
    pub fn replace_splines(&self) -> Result<ReplaceSplinesReport, ToolsError> {
        worldmap::replace_splines_file(
            &self.layout.world_map_path,
            &self.layout.splines_path,
            SplineVariant::AssetFix,
        )
    }

    /// Reproduce `Main` argument parsing and dispatch (lines 428-581) without
    /// exiting the process. Help modes return [`AssetFixOutcome::LongHelp`] /
    /// [`AssetFixOutcome::ShortHelp`] instead of `Environment.Exit(1)`.
    ///
    /// World-map modes (`-w`, `-s`, `-l`, `-n`, `-d`) derive the world-map path
    /// from the `AnnoMods` argument exactly like C#; the direct methods use
    /// [`AssetFixLayout::world_map_path`] instead.
    pub fn run_cli(&self, args: &[String]) -> Result<AssetFixOutcome, ToolsError> {
        if args.len() == 1 && args[0] == "-h" {
            return Ok(AssetFixOutcome::LongHelp);
        }
        if args.len() == 2 && args[0] == "-x" {
            return Ok(AssetFixOutcome::Extract(self.extract_group(&args[1])?));
        }
        if args.len() == 5 && args[1] == "-w" {
            let world_map = assetfix_world_map_path(Path::new(&args[0]));
            return Ok(AssetFixOutcome::FixWorldMap(worldmap::fix_world_map(
                &world_map, &args[2], &args[3], &args[4],
            )?));
        }
        if args.len() == 2 && args[1] == "-s" {
            let world_map = assetfix_world_map_path(Path::new(&args[0]));
            return Ok(AssetFixOutcome::ReplaceSplines(
                worldmap::replace_splines_file(
                    &world_map,
                    &self.layout.splines_path,
                    SplineVariant::AssetFix,
                )?,
            ));
        }
        if args.len() == 3 && args[1] == "-l" {
            let world_map = assetfix_world_map_path(Path::new(&args[0]));
            return Ok(AssetFixOutcome::ReadSplines(worldmap::write_read_splines(
                &world_map,
                &args[2],
                &self.layout.splines_path,
            )?));
        }
        // Fixed: the C# duplicate `-l` branch made countSplines unreachable.
        if args.len() == 3 && args[1] == "-n" {
            let world_map = assetfix_world_map_path(Path::new(&args[0]));
            return Ok(AssetFixOutcome::CountSplines(worldmap::count_splines(
                &world_map,
                &args[2],
                &self.layout.splines_count_path,
            )?));
        }
        if args.len() == 3 && args[1] == "-d" {
            let world_map = assetfix_world_map_path(Path::new(&args[0]));
            return Ok(AssetFixOutcome::DeleteWorldMap(worldmap::delete_world_map(
                &world_map, &args[2],
            )?));
        }
        if args.len() < 3 {
            return Ok(AssetFixOutcome::ShortHelp);
        }
        let mut request = AssetFixRequest::new(
            PathBuf::from(&args[0]),
            PathBuf::from(&args[1]),
            AssetFixLanguage::from_legacy(&args[2]),
        );
        request.comments = args.iter().any(|arg| arg == "-c");
        // `-y` was ignored in C#; it now allows replacing the target.
        request.overwrite = args.iter().any(|arg| arg == "-y");
        Ok(AssetFixOutcome::Main(Box::new(self.run_main(&request)?)))
    }
}

// ---------------------------------------------------------------------------
// Helpers ported from AssetFix
// ---------------------------------------------------------------------------

/// C# `ReadDictionary(language)` (lines 689-700) as a free function: parse a
/// texts XML into `GUID -> Text`. Missing entries/duplicates are handled by
/// the shared reader (last value wins instead of throwing).
pub fn read_dictionary(texts_path: &Path) -> Result<HashMap<String, String>, ToolsError> {
    read_dictionary_file(texts_path)
}

/// C# `translate(guid)` (lines 702-709): translated text or `""`.
pub fn translate(translator: &HashMap<String, String>, guid: &str) -> String {
    translator.get(guid).cloned().unwrap_or_default()
}

/// C# `ReadProperties()` (lines 851-868): element names whose `InnerText` is
/// `"0"`.
pub fn read_properties(properties_path: &Path) -> Result<HashSet<String>, ToolsError> {
    read_properties_file(properties_path)
}

/// C# `fixlist.Contains(template)` helper.
pub fn is_fixlist_template(template: &str) -> bool {
    FIXLIST.contains(&template)
}

/// C# `CalcZ(double picZ)` (lines 366-369); a dead debug print in the original.
pub fn calc_z(pic_z: f64) -> f64 {
    worldmap::calc_z(pic_z)
}

/// C# `CalcZ` formatted for console output.
pub fn calc_z_string(pic_z: f64) -> String {
    worldmap::calc_z_string(pic_z)
}

fn read_csharp_lines_file_wrapper(path: &Path) -> Result<Vec<String>, ToolsError> {
    crate::common::read_csharp_lines_file(path)
}

/// Find `//Asset/<path...>` in a parsed asset document: first `<Asset>` anywhere
/// (including root), then direct child steps. Mirrors the XPath used by
/// AssetFix's Main (`//Asset/Template`, `//Asset/BaseAssetGUID`,
/// `//Asset/Values/Standard/GUID`).
fn find_asset_path(document: &Document, path: &[&str]) -> Option<NodeId> {
    for asset in all_elements(document) {
        if document.name(asset) != Some("Asset") {
            continue;
        }
        if let Some(found) = document.find_path(asset, path) {
            return Some(found);
        }
    }
    None
}

/// Find `//Template[Name='template']/Properties` in templates.xml.
fn find_template_properties(document: &Document, template: &str) -> Option<NodeId> {
    for element in crate::common::all_elements(document) {
        if document.name(element) != Some("Template") {
            continue;
        }
        let name_matches = document
            .children_named(element, "Name")
            .any(|name| csharp_inner_text(document, name) == template);
        if name_matches && let Some(properties) = document.child(element, "Properties") {
            return Some(properties);
        }
    }
    None
}

/// Find the first element with the direct-child path `segments` anywhere in
/// `document` (C# `//a/b/c`). Used for `Asset/Values` in the merge base.
fn find_path_anywhere(document: &Document, segments: &[&str]) -> Option<NodeId> {
    let (&first, rest) = segments.split_first()?;
    let root = document.root_element()?;
    for element in std::iter::once(root).chain(document.descendants(root)) {
        if document.node_kind(element) == Some(NodeKind::Element)
            && document.name(element) == Some(first)
        {
            if rest.is_empty() {
                return Some(element);
            }
            if let Some(found) = document.find_path(element, rest) {
                return Some(found);
            }
        }
    }
    None
}

/// Build the merge wrapper used by C# lines 545-546:
/// `<ModOps><ModOp GUID="guid" Type="Replace" Path="/"><Asset><Template>..
/// </Template><Values /></Asset></ModOp></ModOps>`.
fn build_merge_base(guid: &str, template: &str) -> Result<Document, ToolsError> {
    let mut document = Document::parse("<ModOps><ModOp></ModOp></ModOps>")?;
    let root = document
        .root_element()
        .ok_or_else(|| ToolsError::data(None, "merge base root missing"))?;
    let mod_op = document
        .child(root, "ModOp")
        .ok_or_else(|| ToolsError::data(None, "merge base ModOp missing"))?;
    document.set_attr(mod_op, "GUID", guid)?;
    document.set_attr(mod_op, "Type", "Replace")?;
    document.set_attr(mod_op, "Path", "/")?;
    let asset = document.new_element("Asset")?;
    let template_node = document.new_element("Template")?;
    document.set_text_content(template_node, template)?;
    let values = document.new_element("Values")?;
    document.append_child(asset, template_node)?;
    document.append_child(asset, values)?;
    document.append_child(mod_op, asset)?;
    Ok(document)
}

/// Save a document with the same serializer family as the AssetSplit port:
/// UTF-8, CRLF, two-space indentation, self-closing empty elements, no XML
/// declaration. This aligns AssetFix's `FixFile`/template/format output with
/// `modtool_anno::legacy_split`.
fn save_legacy_document(document: &Document, path: &Path) -> Result<(), ToolsError> {
    let xml = legacy_split::serialize_legacy_document(document);
    write_atomic(path, xml.as_bytes())
}

impl From<Language> for AssetFixLanguage {
    fn from(language: Language) -> Self {
        match language {
            Language::None => AssetFixLanguage::None,
            Language::Named(name) => AssetFixLanguage::Named(name),
            Language::File(path) => AssetFixLanguage::File(path),
        }
    }
}

/// Report from the free-function `formatXML` helper for callers that already
/// hold a parsed document. AssetFix's main flow uses
/// [`modtool_anno::legacy_split::format_document`] directly.
pub fn format_xml(
    document: &mut Document,
    comments: bool,
    property_names: &HashSet<String>,
    translator: &HashMap<String, String>,
) -> Result<FormatReport, ToolsError> {
    Ok(legacy_split::format_document(
        document,
        comments,
        property_names,
        translator,
    )?)
}

/// Convenience wrapper exposing `FixFile` for callers that only need the merge
/// operation. This is the same implementation used by AssetSplit/AssetFix.
pub fn fix_file(base: &mut Document, fix: &Document) -> Result<FixFileReport, ToolsError> {
    Ok(legacy_split::fix_file(base, fix)?)
}

/// Convenience wrapper exposing `findAllNodes` from the shared AssetSplit port.
pub fn find_all_nodes(document: &Document, asset: NodeId) -> Vec<String> {
    legacy_split::find_all_nodes(document, asset)
}

/// Type alias kept for symmetry with the other helper tools.
pub type AssetFixError = ToolsError;

// Keep the `LocalSource` import meaningful for callers that want to feed the
// reused AssetSplit source planner; this is a compile-time use only.
#[allow(dead_code)]
fn _local_source_typecheck(source: &LocalSource) -> &Path {
    &source.assets
}
