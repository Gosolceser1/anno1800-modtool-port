//! What an editor asks for, and what it gets back.

use super::*;

/// Source of the editor's save XML (`$SAVENAME`).
#[derive(Debug, Clone)]
pub enum SaveXml {
    /// Path to a temporary save file (`Temp\tmpproduct.xml`, `Temp\tmp.xml`, ...).
    File(PathBuf),
    /// In-memory `<ModOps>` document (what the new Rust editors produce).
    Inline(String),
}

impl Default for SaveXml {
    fn default() -> Self {
        Self::Inline("<ModOps>\n</ModOps>\n".to_owned())
    }
}

impl SaveXml {
    pub(super) fn load(&self) -> Result<Vec<u8>, ExportError> {
        match self {
            Self::File(path) => read_bytes(path),
            Self::Inline(text) => Ok(text.as_bytes().to_vec()),
        }
    }
}

/// How [`build_mod`] handles an existing `<new_mods>/<sorter><mod_name>` folder
/// (`ASKOVERWRITE`, 61276–61289).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverwritePolicy {
    /// `ASKOVERWRITE` would answer "No", or the preflight was not confirmed:
    /// fail with [`ExportError::ModExists`] and keep the existing mod.
    #[default]
    Fail,
    /// `ASKOVERWRITE` answered "Yes": replace the folder atomically.
    Replace,
}

/// `AUTOINSTALL` options (54390–54407).
#[derive(Debug, Clone, Default)]
pub struct InstallOptions {
    /// `$GGANNOPATH\mods`: the game's mods directory.  `None` disables
    /// auto-install (the original `$GINSTALLFLAG = 0`).
    pub target: Option<PathBuf>,
    /// `$G_BACKUPMODS`: move an existing installed mod to `-<name>.NNNN`
    /// (`MODBACKUP`) instead of deleting it (`CollisionPolicy::Backup` vs
    /// `CollisionPolicy::Replace`).
    pub backup_existing: bool,
    /// Ask the store for a dry-run plan only; nothing is copied.
    pub dry_run: bool,
}

/// An extra file or directory copied into the mod folder before the atomic
/// swap and install.
///
/// The original save routines copy such resources themselves after
/// `CREATEMOD` (for example `SAVESKINS` copies skin graphics; other editors
/// write scripts/resources).  The port keeps those extra copies inside the
/// staged folder so the mod folder is still published atomically and installed
/// with the same content.  Paths are mod-relative and validated with
/// `SafeRelativePath`; an explicit resource is copied after the generated
/// files (so it may deliberately override a generated file) and a missing
/// source is a structured error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtraResource {
    /// Copy one file to `<mod>/<relative_path>`.
    File {
        /// Source file (read-only).
        source: PathBuf,
        /// Mod-relative destination with `/` or `\` separators.
        relative_path: String,
    },
    /// Recursively copy a directory to `<mod>/<relative_path>`.
    Directory {
        /// Source directory (read-only).
        source: PathBuf,
        /// Non-empty mod-relative destination root.
        relative_path: String,
    },
}

impl ExtraResource {
    /// Convenience constructor for [`ExtraResource::File`].
    pub fn file(source: impl Into<PathBuf>, relative_path: impl Into<String>) -> Self {
        Self::File {
            source: source.into(),
            relative_path: relative_path.into(),
        }
    }

    /// Convenience constructor for [`ExtraResource::Directory`].
    pub fn directory(source: impl Into<PathBuf>, relative_path: impl Into<String>) -> Self {
        Self::Directory {
            source: source.into(),
            relative_path: relative_path.into(),
        }
    }
}

/// Validate the relative destination of an [`ExtraResource`].
pub(super) fn validate_extra_resource(resource: &ExtraResource) -> Result<(), ExportError> {
    match resource {
        ExtraResource::File {
            source,
            relative_path,
        } => {
            safe_relative(relative_path, relative_path)?;
            if !source.is_file() {
                return Err(ExportError::MissingInput(source.clone()));
            }
        }
        ExtraResource::Directory {
            source,
            relative_path,
        } => {
            if relative_path.trim().is_empty() {
                return Err(ExportError::InvalidInput(
                    "extra resource directory needs a non-empty relative path".to_owned(),
                ));
            }
            safe_relative(relative_path, relative_path)?;
            if !source.is_dir() {
                return Err(ExportError::MissingInput(source.clone()));
            }
        }
    }
    Ok(())
}

/// `OUTPUTPRODUCTIONCHAIN` input (`$ICON`, `$T_GUID` and the factory tier data).
#[derive(Debug, Clone)]
pub struct ChainOutputRequest {
    /// `$ICON`: icon filename written to `Standard/IconFilename`.
    pub icon: String,
    /// `$T_GUID`: chain GUID allocated by the caller.  When it equals the
    /// object GUID, [`output_production_chain`] allocates a fresh GUID from the
    /// shared registry.
    pub chain_guid: String,
    /// `CREATETIERDATA` tier tree.
    pub tiers: FactoryTierData,
}

/// `OUTPUTTRIGGERS` input: trigger editor state, rendering options and names.
#[derive(Debug, Clone)]
pub struct TriggerExportRequest {
    /// Radio mode and the eight target fields.
    pub state: TriggerState,
    /// Anchor GUID, passive-trade GUID and production-chain GUID.
    pub options: TriggerOutputOptions,
    /// `TEXTFORID` names used for XML comments.
    pub names: TriggerNames,
}

/// The save-time output builders appended after the editor's asset ModOp.
///
/// The order of the fields mirrors the original save routines: chain, pool
/// lists, build menu, triggers, trigger reset.  They are rendered by the
/// reused `buildmenu`/`triggers` ports (the production-chain wrapper
/// `EditorFiles/_tAll/<chainGUID> [ PC <name>_MOD].xml` is written as a side
/// effect of [`output_production_chain`], exactly like the original).
#[derive(Debug, Clone, Default)]
pub struct ExportOutputs {
    /// `OUTPUTPRODUCTIONCHAIN` request; `None` when the editor has no
    /// production-chain inputs.
    pub chain: Option<ChainOutputRequest>,
    /// `OUTPUTPOOLLISTS` rows (`LTARGETLIST`, third column GUID); their
    /// first-column names also feed `ModToolEffectList` for Farm/Factory/Public
    /// unless [`ModToolData::effect_lists`] is set.
    pub pools: Vec<PoolListRow>,
    /// `OUTPUTBUILDMENU` rows (`LBUILDMENULIST`); its `$MENUSTRING` feeds
    /// `ModToolMenu` unless [`ModToolData::menu_string`] is set.
    pub build_menu: Option<BuildMenuList>,
    /// `OUTPUTTRIGGERS` request; `None` when the editor did not configure
    /// triggers (the original always called it; a state-less request still
    /// emits the always-true trigger).
    pub triggers: Option<TriggerExportRequest>,
    /// `$G_CREATE_RESET_TRIGGER != 0`: append `XML_OUTPUTTRIGGERRESET`.
    pub create_reset_trigger: bool,
}

/// `SAVELANGUAGES` inputs (53908–53958).
///
/// Empty text fields are filled from the [`ExportRequest`] (object name,
/// description, GUIDs, chain GUID), so a caller can provide only the
/// dictionary or extra entries.  `dictionary` is the `$ODICTIONARY` used for
/// the chain text (`TEXTFORID($IOUTPUTGUID)`) and for `MAKEJSON`.
#[derive(Debug, Clone, Default)]
pub struct LanguagesRequest {
    /// `$ODICTIONARY` (and `$ODICTORIGINALTEXTS`); cloned before the save.
    pub dictionary: GameTextDictionary,
    /// `$DESC`.
    pub desc: String,
    /// `$ONAME`.
    pub object_name: String,
    /// `$CHAINGUID`; defaults to the final chain GUID of the export.
    pub chain_guid: String,
    /// `$IOUTPUTGUID` used for the chain text lookup.
    pub output_guid: String,
    /// `$GUID`.
    pub guid: String,
    /// `$GUID_D`.
    pub desc_guid: String,
    /// Extra `(GUID, text)` entries appended after the standard ones.
    pub extra_entries: Vec<(String, String)>,
    /// `$LSKINS` GUIDs (Vehicle): resolved through `_tAll` with
    /// [`vehicle_skin_language_entries`] and appended after `extra_entries`.
    pub skin_guids: Vec<String>,
}

impl LanguagesRequest {
    /// Request with a dictionary; the text/GUID fields are auto-filled from
    /// the export request.
    pub fn new(dictionary: GameTextDictionary) -> Self {
        Self {
            dictionary,
            ..Self::default()
        }
    }
}

/// Complete description of one MOD export.
///
/// Use [`ExportRequest::new`] and the `with_*` builders; every field is public
/// for GUI binding.  Defaults mirror the non-dialog choices of `CREATEMOD`:
/// overwrite fails unless confirmed, auto-install is disabled, no icon/model,
/// only the always-true trigger state in `ModToolTrigger`.
#[derive(Debug, Clone)]
pub struct ExportRequest {
    /// Paths and global switches (`@ScriptDir`, `new_mods`, author, version).
    pub layout: ExportLayout,
    /// Editor family (`$APPMODE`).
    pub editor: LegacyEditor,
    /// `$ONAME`: object display name before cleaning.
    pub object_name: String,
    /// `$GUID`: object GUID.
    pub object_guid: String,
    /// `$GUID_D`: description text GUID (`"0"` when unused).
    pub description_guid: String,
    /// `$DESC`: description text.
    pub description: String,
    /// `GETREGIONSTRING()` value (e.g. `Moderate;Colony01`).
    pub region: String,
    /// Dialog override of the mod name (`$IMODNAME_SAVE`); cleaned with
    /// `CLEANSTRING` and used verbatim.  `None` derives the name from the
    /// object name plus the region suffix.
    pub mod_name: Option<String>,
    /// `$SAVENAME`: the editor's ModOps document.
    pub save: SaveXml,
    /// `OUTPUT*` pieces appended to the save document.
    pub outputs: ExportOutputs,
    /// `SAVEMODTOOLDATA` values; fields not set here are filled from the
    /// export (region, author, build-menu string, chain GUID, pool names).
    pub modtool: ModToolData,
    /// `TEXTFORID` names for the production-chain wrapper label and tier
    /// comments (`output_production_chain`).
    pub names: NameTable,
    /// `$CURRENTICON`: icon source (PNG).  `None` = no icon.
    pub icon_source: Option<PathBuf>,
    /// Mirror the icon into `@ScriptDir\modgraphics\data\modgraphics\icons`
    /// (the original does this for editor previews).  Default `true`.
    pub mirror_icon_to_app: bool,
    /// `$MODEL` + `FIXMODEL` options.  `None` = no model.
    pub model: Option<ModelRequest>,
    /// `SAVELANGUAGES` override; `None` writes the eleven default files from
    /// the request's object/description data with an empty dictionary.
    pub languages: Option<LanguagesRequest>,
    /// `MAKEJSON` options.  `None` still writes `modinfo.Json` for
    /// [`LegacyEditor::Public`] (like `SAVEPUBLIC`); set `Some` for other
    /// editors or to override the defaults.
    pub modinfo: Option<ModInfoRequest>,
    /// `modtool.tag` content-type line; defaults to [`editor_tag_type`].
    pub tag_type: Option<String>,
    /// Existing-folder policy (`ASKOVERWRITE` result).
    pub overwrite: OverwritePolicy,
    /// `AUTOINSTALL` options.
    pub install: InstallOptions,
    /// GUID allocator used for the chain re-allocation, trigger and reset
    /// trigger GUIDs (`GETFREEGUID`).  The caller should pre-populate it with
    /// all used GUIDs; the updated copy is returned in
    /// [`ExportResult::rendered`].  The default starts at
    /// `BuildMenuLayout::base_guid_lowest` and reserves the legacy
    /// `GETUSEDGUIDS` built-ins.
    pub guid_registry: GuidRegistry,
    /// Extra GUIDs for the duplicate-GUID scan (the original
    /// `$GGUIDCOLLECTOR` also contained GUIDs allocated by the editor).  The
    /// object, description, chain and trigger GUIDs are added automatically.
    pub guid_collector: Vec<String>,
    /// Extra files/directories copied into the mod folder before the swap and
    /// install (see [`ExtraResource`]).
    pub extra_resources: Vec<ExtraResource>,
}

impl ExportRequest {
    /// Request with defaults for the given editor and object.
    pub fn new(
        layout: ExportLayout,
        editor: LegacyEditor,
        object_name: impl Into<String>,
        object_guid: impl Into<String>,
    ) -> Self {
        let mut guid_registry = GuidRegistry::with_base(layout.build.base_guid_lowest);
        guid_registry.reserve_legacy_builtin_guids();
        Self {
            layout,
            editor,
            object_name: object_name.into(),
            object_guid: object_guid.into(),
            description_guid: "0".to_owned(),
            description: String::new(),
            region: String::new(),
            mod_name: None,
            save: SaveXml::default(),
            outputs: ExportOutputs::default(),
            modtool: ModToolData::default(),
            names: NameTable::new(),
            icon_source: None,
            mirror_icon_to_app: true,
            model: None,
            languages: None,
            modinfo: None,
            tag_type: None,
            overwrite: OverwritePolicy::Fail,
            install: InstallOptions::default(),
            guid_registry,
            guid_collector: Vec::new(),
            extra_resources: Vec::new(),
        }
    }

    /// Set `$DESC` and `$GUID_D`.
    pub fn with_description(
        mut self,
        description: impl Into<String>,
        description_guid: impl Into<String>,
    ) -> Self {
        self.description = description.into();
        self.description_guid = description_guid.into();
        self
    }

    /// Set `GETREGIONSTRING()`.
    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = region.into();
        self
    }

    /// Set the dialog mod-name override.
    pub fn with_mod_name(mut self, mod_name: impl Into<String>) -> Self {
        self.mod_name = Some(mod_name.into());
        self
    }

    /// Use a save file (`$SAVENAME`).
    pub fn with_save_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.save = SaveXml::File(path.into());
        self
    }

    /// Use in-memory save XML.
    pub fn with_save_xml(mut self, xml: impl Into<String>) -> Self {
        self.save = SaveXml::Inline(xml.into());
        self
    }

    /// Confirm (`Replace`) or refuse (`Fail`) replacing an existing mod folder.
    pub fn with_overwrite(mut self, policy: OverwritePolicy) -> Self {
        self.overwrite = policy;
        self
    }

    /// Configure `AUTOINSTALL`.
    pub fn with_install(mut self, install: InstallOptions) -> Self {
        self.install = install;
        self
    }

    /// Set the `TEXTFORID` names.
    pub fn with_names(mut self, names: NameTable) -> Self {
        self.names = names;
        self
    }

    /// Use a pre-populated GUID registry.
    pub fn with_guid_registry(mut self, registry: GuidRegistry) -> Self {
        self.guid_registry = registry;
        self
    }

    /// Set the icon source (`$CURRENTICON`).
    pub fn with_icon(mut self, icon_source: impl Into<PathBuf>) -> Self {
        self.icon_source = Some(icon_source.into());
        self
    }

    /// Set the model request (`$MODEL`).
    pub fn with_model(mut self, model: ModelRequest) -> Self {
        self.model = Some(model);
        self
    }

    /// Set the `ModTool` values.
    pub fn with_modtool(mut self, modtool: ModToolData) -> Self {
        self.modtool = modtool;
        self
    }

    /// Set the tag content-type line.
    pub fn with_tag_type(mut self, tag_type: impl Into<String>) -> Self {
        self.tag_type = Some(tag_type.into());
        self
    }

    /// Enable `MAKEJSON` with explicit options.
    pub fn with_modinfo(mut self, modinfo: ModInfoRequest) -> Self {
        self.modinfo = Some(modinfo);
        self
    }

    /// Set the `SAVELANGUAGES` inputs.
    pub fn with_languages(mut self, languages: LanguagesRequest) -> Self {
        self.languages = Some(languages);
        self
    }

    /// Add extra files/directories copied into the mod folder.
    pub fn with_extra_resources(
        mut self,
        resources: impl IntoIterator<Item = ExtraResource>,
    ) -> Self {
        self.extra_resources = resources.into_iter().collect();
        self
    }
}

/// Non-dialog result of the `CREATEMOD` preparation: what a GUI shows in the
/// export dialog before the overwrite question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportPlan {
    /// Editor family.
    pub editor: LegacyEditor,
    /// `CLEANSTRING($ONAME)` (icon file base name; no region suffix).
    pub icon_name: String,
    /// Default name shown in the "Mod name" field.
    pub default_mod_name: String,
    /// Final cleaned mod name.
    pub mod_name: String,
    /// Final folder name (`SORTER()` + mod name).
    pub folder_name: String,
    /// `<new_mods>/<folder_name>`.
    pub mod_dir: PathBuf,
    /// The folder already exists (`ASKOVERWRITE` would ask).
    pub exists: bool,
    /// Content-type line of `modtool.tag`.
    pub tag_type: String,
    /// Final `assets.xml` path.
    pub assets_xml_path: PathBuf,
    /// Icon destination inside the mod folder (when an icon was given).
    pub icon_destination: Option<PathBuf>,
    /// Preview-cache icon destination inside the app `modgraphics` folder.
    pub mirror_icon_destination: Option<PathBuf>,
    /// Model `.cfg` destination (when a model was given).
    pub model_cfg_destination: Option<PathBuf>,
    /// Model `.ifo` destination (when a model was given).
    pub model_ifo_destination: Option<PathBuf>,
    /// `data/config/gui` (always written by `SAVELANGUAGES`).
    pub language_dir: PathBuf,
    /// `modinfo.Json` destination when `MAKEJSON` runs.
    pub modinfo_path: Option<PathBuf>,
    /// Installed folder path when `AUTOINSTALL` is enabled.
    pub install_path: Option<PathBuf>,
    /// Existing mod folders that already contain one of the used GUIDs
    /// (`$DBLARR` / "Double GUIDs found."); the export's own target folder is
    /// excluded.
    pub duplicate_guids: Vec<String>,
    /// GUIDs used for the duplicate scan (for display in the dialog).
    pub collector_guids: Vec<String>,
}

/// Result of [`render_export_outputs`]: the final `assets.xml` plus the reports
/// of every output builder.
#[derive(Debug, Clone)]
pub struct RenderedExport {
    /// Final, validated ModOps text (what becomes `assets.xml`).
    pub assets_xml: String,
    /// Resolved `ModTool` values (after defaults and auto-fills).
    pub modtool: ModToolData,
    /// `OUTPUTBUILDMENU` result, including `$MENUSTRING`.
    pub build_menu: Option<BuildMenuOutput>,
    /// `OUTPUTPRODUCTIONCHAIN` result (chain GUID, XML, `_tAll` wrapper).
    pub chain: Option<ProductionChainOutcome>,
    /// `OUTPUTTRIGGERS` result.
    pub trigger_generation: Option<TriggerGeneration>,
    /// `XML_OUTPUTTRIGGERRESET` result.
    pub reset_trigger: Option<TriggerResetOutcome>,
    /// Updated GUID registry (chain, trigger and reset trigger GUIDs reserved).
    pub registry: GuidRegistry,
    /// GUIDs allocated while rendering, in allocation order.
    pub allocated_guids: Vec<Guid>,
    /// `$GGUIDCOLLECTOR` GUIDs used for the duplicate scan.
    pub collector: Vec<String>,
    /// Existing mod folders with a duplicate GUID.
    pub duplicate_guids: Vec<String>,
    /// Non-fatal conditions.
    pub warnings: Vec<String>,
}

/// Result of [`build_mod`].
#[derive(Debug, Clone)]
pub struct ExportResult {
    /// Preflight computed before writing; `duplicate_guids`/`collector_guids`
    /// are the final values after all outputs were rendered.
    pub plan: ExportPlan,
    /// Final cleaned mod name (without the sorter prefix).
    pub mod_name: String,
    /// Final folder name (with the sorter prefix).
    pub folder_name: String,
    /// Final mod folder path in `new_mods`.
    pub mod_dir: PathBuf,
    /// Rendered output and the updated GUID registry.
    pub rendered: RenderedExport,
    /// All mod-relative files written, sorted with `/` separators.
    pub files: Vec<String>,
    /// Mod-relative paths written from [`ExportRequest::extra_resources`].
    pub extra_resources: Vec<String>,
    /// Written `modtool.tag` content.
    pub tag_contents: String,
    /// Icon copy report.
    pub icon: Option<IconReport>,
    /// Model copy report.
    pub model: Option<ModelCopyReport>,
    /// Language files written by `SAVELANGUAGES`.
    pub languages: SaveLanguagesReport,
    /// `modinfo.Json` report.
    pub modinfo: Option<ModInfoReport>,
    /// `AUTOINSTALL` result.
    pub install: Option<InstallOutcome>,
    /// `AUTOINSTALL` error message when the mod folder was created but the
    /// install failed (the original showed "Error installing MOD!").
    pub install_error: Option<String>,
    /// An existing mod folder was replaced.
    pub replaced_existing: bool,
    /// Old-content folders that could not be removed after a successful swap.
    pub leftover_paths: Vec<PathBuf>,
    /// Non-fatal conditions.
    pub warnings: Vec<String>,
    /// Duplicate GUIDs found in other mod folders.
    pub duplicate_guids: Vec<String>,
    /// `true` when the mod folder was written.
    pub created: bool,
}

impl ExportResult {
    /// Final `assets.xml` text.
    pub fn assets_xml(&self) -> &str {
        &self.rendered.assets_xml
    }

    /// Updated GUID registry (callers should replace their registry with it).
    pub fn registry(&self) -> &GuidRegistry {
        &self.rendered.registry
    }

    /// GUIDs allocated during the export.
    pub fn allocated_guids(&self) -> &[Guid] {
        &self.rendered.allocated_guids
    }

    /// Build-menu output (including the `$MENUSTRING` for `ModToolMenu`).
    pub fn build_menu(&self) -> Option<&BuildMenuOutput> {
        self.rendered.build_menu.as_ref()
    }

    /// Final `assets.xml` path.
    pub fn assets_xml_path(&self) -> PathBuf {
        self.mod_dir.join(ASSETS_XML_RELATIVE_PATH)
    }
}
