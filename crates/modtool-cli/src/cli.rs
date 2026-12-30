//! Clap command surface for the `modtool` binary.
//!
//! Every command name, flag, default and help text lives here so the CLI
//! contract can be reviewed in one place; handlers live under `commands`.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "modtool",
    version,
    about = "Read-only Anno 1800 ModTool engine — Phase 1"
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Subcommand, Debug)]
pub(crate) enum Command {
    /// Show engine capabilities and optional local-install detection.
    Doctor(DoctorArgs),
    /// Inspect an RDA archive or a FileDB v1 document.
    Inspect(InspectArgs),
    /// Safely extract an RDA archive with an optional deterministic manifest.
    Extract(ExtractArgs),
    /// Resolve live files across the retail archive load order and extract the winners.
    ExtractLatest(ExtractLatestArgs),
    /// Convert FileDB v1 documents to/from raw hex XML.
    Filedb(FiledbArgs),
    /// Decode DDS textures to PNG without an external texconv process.
    Dds(DdsArgs),
    /// Build an asset catalog or split assets.xml into per-asset files.
    Assets(AssetsArgs),
    /// Compile legacy mod projects and install/clone mod folders safely.
    Mods(Box<ModsArgs>),
    /// Expose ported `modtool-features` tools from the CLI: export/icon helpers,
    /// history/buildmenu/translation/GUID/trigger/cost inspection, previews and
    /// settings/mod listing.
    Features(Box<FeaturesArgs>),
}

#[derive(Args, Debug)]
pub(crate) struct DoctorArgs {
    /// Optional Anno 1800 install folder (containing `maindata`) or its `maindata` folder.
    #[arg(long)]
    pub(crate) game: Option<PathBuf>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Args, Debug)]
pub(crate) struct InspectArgs {
    pub(crate) file: PathBuf,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Args, Debug)]
pub(crate) struct ExtractArgs {
    /// RDA archive to extract (Anno 1800 v2.2 is fixture- and retail-validated).
    pub(crate) file: PathBuf,
    #[arg(long)]
    pub(crate) out: PathBuf,
    /// Include only entries matching at least one glob (e.g. `*.xml` or `data/config/**`).
    #[arg(long = "filter", value_name = "GLOB")]
    pub(crate) filters: Vec<String>,
    /// Write a deterministic JSON extraction receipt to this path.
    #[arg(long)]
    pub(crate) manifest: Option<PathBuf>,
    /// Replace existing output files. Without this, any collision aborts before writing.
    #[arg(long)]
    pub(crate) overwrite: bool,
    /// Validate selection/paths and list what would be extracted; write nothing.
    #[arg(long)]
    pub(crate) dry_run: bool,
}

#[derive(Args, Debug)]
pub(crate) struct ExtractLatestArgs {
    /// Game `maindata` folder containing data0.rda … data33.rda and language archives.
    pub(crate) maindata: PathBuf,
    #[arg(long)]
    pub(crate) out: PathBuf,
    /// Include only winning entries matching at least one glob; repeatable.
    /// Default: boot asset XMLs, datasets, game texts and scenario asset overlays.
    #[arg(long = "filter", value_name = "GLOB")]
    pub(crate) filters: Vec<String>,
    /// Write a JSON report naming the winning archive/offset/size/SHA-256 for every file.
    #[arg(long)]
    pub(crate) manifest: Option<PathBuf>,
    #[arg(long)]
    pub(crate) overwrite: bool,
    /// Resolve and list what would be extracted; write nothing.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// Print the extraction report to stdout.
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Args, Debug)]
pub(crate) struct FiledbArgs {
    #[command(subcommand)]
    pub(crate) command: FiledbCommand,
}

#[derive(Subcommand, Debug)]
pub(crate) enum FiledbCommand {
    /// Render a FileDB v1 document as raw hex XML (stdout unless --out is given).
    ToXml {
        file: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Compile raw hex XML back into FileDB v1.
    FromXml {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        overwrite: bool,
        /// Write FileDB v1, v2 or v3 (default: v1).
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
        version: u8,
    },
    /// Apply a FileDBReader interpreter XML file to a FileDB document.
    Interpret {
        file: PathBuf,
        #[arg(long)]
        rules: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Export interpreted XML back to a raw hex FileDB v1/v2/v3.
    Export {
        file: PathBuf,
        #[arg(long)]
        rules: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        overwrite: bool,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
        version: u8,
    },
}

#[derive(Args, Debug)]
pub(crate) struct DdsArgs {
    #[command(subcommand)]
    pub(crate) command: DdsCommand,
}

#[derive(Subcommand, Debug)]
pub(crate) enum DdsCommand {
    /// Decode one DDS file (default first mip) to a PNG.
    ToPng {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 0)]
        mipmap: u32,
        #[arg(long)]
        overwrite: bool,
    },
}

#[derive(Args, Debug)]
pub(crate) struct AssetsArgs {
    #[command(subcommand)]
    pub(crate) command: AssetsCommand,
}

#[derive(Subcommand, Debug)]
pub(crate) enum AssetsCommand {
    /// Build a JSON catalog of every <Asset> in an assets.xml file.
    Catalog {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        overwrite: bool,
    },
    /// Split assets.xml into original ModTool-style `<GUID> [<Name>].xml` files.
    Split {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Exact template names to include; repeat for several. Default: all.
        #[arg(long = "template")]
        templates: Vec<String>,
        /// Exact GUIDs to include; repeat for several. Default: all.
        #[arg(long = "guid")]
        guids: Vec<String>,
        #[arg(long)]
        by_template: bool,
        #[arg(long)]
        overwrite: bool,
    },
    /// Query a previously built catalog JSON file.
    Query {
        catalog: PathBuf,
        /// Exact GUID match.
        #[arg(long)]
        guid: Option<String>,
        /// Case-insensitive substring of the asset name.
        #[arg(long)]
        name: Option<String>,
        /// Exact declared template name.
        #[arg(long)]
        template: Option<String>,
        /// Exact effective (inheritance-resolved) template name.
        #[arg(long = "effective-template")]
        effective_template: Option<String>,
        /// Editor family: product, farm, factory, item, ship, public_building, other.
        #[arg(long)]
        family: Option<String>,
        /// Case-insensitive substring over GUID, name and both templates.
        #[arg(long)]
        search: Option<String>,
        /// Maximum rows to print; 0 prints every match.
        #[arg(long, default_value_t = 100)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Show one asset definition with its raw <Asset> XML.
    Show {
        file: PathBuf,
        #[arg(long)]
        guid: String,
        /// Write the raw <Asset> XML to this path.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },
    /// Validate asset definitions with the typed editor model.
    Validate {
        file: PathBuf,
        /// Validate only this exact GUID.
        #[arg(long)]
        guid: Option<String>,
        /// Restrict validation to one editor family: product, farm, factory, item, ship, public_building, other.
        #[arg(long)]
        family: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args, Debug)]
pub(crate) struct ModsArgs {
    #[command(subcommand)]
    pub(crate) command: ModsCommand,
}

/// Updated Anno Mod Loader `modinfo.json` options (Anno 1800).
/// Docs: <https://jakobharder.github.io/anno-mod-loader/modinfo/>
#[derive(Args, Debug, Default)]
pub(crate) struct ModInfoArgs {
    /// Anno Mod Loader ModID (unique, e.g. modname-creatorname). Any modinfo
    /// flag enables `modinfo.json` generation; ModID, ModName and Category
    /// are then required.
    #[arg(long)]
    pub(crate) mod_id: Option<String>,
    /// Mod version MAJOR.Minor.patch for modinfo.json (default 1.0.0).
    #[arg(long)]
    pub(crate) mod_version: Option<String>,
    /// Mod name (English) for modinfo.json ModName.
    #[arg(long)]
    pub(crate) mod_name: Option<String>,
    /// Category (English) for modinfo.json Category (e.g. Gameplay).
    #[arg(long)]
    pub(crate) category: Option<String>,
    /// Description (English) for modinfo.json Description.
    #[arg(long)]
    pub(crate) mod_description: Option<String>,
    /// CreatorName for modinfo.json (owner in the GUID range registry).
    #[arg(long)]
    pub(crate) creator: Option<String>,
    /// CreatorContact URL for modinfo.json.
    #[arg(long)]
    pub(crate) creator_contact: Option<String>,
    /// Required mod/DLC ModID for ModDependencies (repeatable).
    #[arg(long = "mod-dependency")]
    pub(crate) mod_dependencies: Vec<String>,
    /// ModID that must load before this mod for LoadAfterIds (repeatable;
    /// "*" selects the late loading phase).
    #[arg(long = "load-after")]
    pub(crate) load_after_ids: Vec<String>,
    /// Replaced ModID for DeprecateIds (repeatable).
    #[arg(long = "deprecate")]
    pub(crate) deprecate_ids: Vec<String>,
    /// Incompatible ModID for IncompatibleIds (repeatable).
    #[arg(long = "incompatible")]
    pub(crate) incompatible_ids: Vec<String>,
    /// DLC dependency as DLC:Dependant with Dependant required, partly or
    /// atLeastOneRequired (repeatable).
    #[arg(long = "dlc-dependency")]
    pub(crate) dlc_dependencies: Vec<String>,
    /// Anno Mod Loader GUID range registry markdown (e.g.
    /// `GuidRanges/1800/guids.md`) used for new-asset GUID publication checks.
    #[arg(long = "guid-registry")]
    pub(crate) guid_registry: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
pub(crate) enum ModsCommand {
    /// Compile a project of per-asset ModOps XML files into a ready mod folder.
    Compile {
        /// Project directory containing per-asset ModOps XML fragments.
        project: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Recurse into subdirectories (needed for splitter --by-template output).
        #[arg(long)]
        recursive: bool,
        /// Omit PACKMOD-style `<!-- START file -->` / `<!-- END file -->` markers.
        #[arg(long)]
        no_markers: bool,
        /// Do not copy the project's `data/` resource tree.
        #[arg(long)]
        no_resources: bool,
        /// Skip invalid fragments instead of failing the compile.
        #[arg(long)]
        skip_invalid: bool,
        /// Generate modtool.tag with this content type (e.g. Product, Farm).
        #[arg(long)]
        content_type: Option<String>,
        /// Generate modtool.desc (implies default content type `Product` if omitted).
        #[arg(long)]
        description: Option<String>,
        #[command(flatten)]
        modinfo: ModInfoArgs,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },
    /// Install a prepared mod folder into a mods directory.
    Install {
        source: PathBuf,
        /// Destination mods directory, e.g. the game's `mods` folder (never guessed).
        #[arg(long)]
        mods_dir: PathBuf,
        /// Folder name under `--mods-dir` (defaults to source folder name).
        #[arg(long)]
        name: Option<String>,
        /// Collision policy: error (default), backup, replace or skip.
        #[arg(long, default_value = "error")]
        collision: String,
        /// Validate and print the plan without writing anything.
        #[arg(long)]
        dry_run: bool,
        /// Generate modtool.tag with this content type instead of copying source metadata.
        #[arg(long)]
        content_type: Option<String>,
        /// Generate modtool.desc (implies default content type `Product` if omitted).
        #[arg(long)]
        description: Option<String>,
        #[command(flatten)]
        modinfo: ModInfoArgs,
        #[arg(long)]
        json: bool,
    },
    /// Clone one per-asset ModOps wrapper with a new GUID (recovered MODCLONE).
    Clone {
        file: PathBuf,
        #[arg(long)]
        new_guid: String,
        /// Require the source asset's GUID to equal this value.
        #[arg(long)]
        old_guid: Option<String>,
        /// Anchor GUID for the rewritten addnextsibling operation.
        #[arg(long, default_value = "130248")]
        anchor: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },
    /// Validate a mod folder against the updated Anno Mod Loader rules
    /// (modinfo.json, ModOps XML, Anno 1800 ModOps subset, GUID ranges).
    Check {
        /// Mod folder, modinfo.json or assets.xml file.
        path: PathBuf,
        /// Anno 1800 GUID range registry markdown (e.g. GuidRanges/1800/guids.md).
        #[arg(long, conflicts_with = "no_guidranges")]
        guid_registry: Option<PathBuf>,
        /// Use the bundled Anno 1800 GUID range snapshot instead of a live
        /// registry file (mirrors `annomod check --no-guidranges`; no network).
        /// Personal-use GUIDs, declaration syntax and known reservations are
        /// still checked; reservations absent from the snapshot are skipped.
        #[arg(long)]
        no_guidranges: bool,
        /// Exit with failure when warnings are reported (like errors).
        #[arg(long)]
        warnings_as_errors: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args, Debug)]
pub(crate) struct FeaturesArgs {
    #[command(subcommand)]
    pub(crate) command: FeaturesCommand,
}

/// Arguments for `features split-assets`. Kept in a separate `Args` struct so
/// clap builds its arg temporaries in their own stack frame instead of
/// overflowing the default 1 MB Windows main-thread stack in debug builds.
#[derive(Args, Debug)]
pub(crate) struct SplitAssetsArgs {
    /// Input assets.xml.
    #[arg(long)]
    pub(crate) assets: PathBuf,
    /// Input templates.xml.
    #[arg(long)]
    pub(crate) templates: PathBuf,
    /// Input properties.xml.
    #[arg(long)]
    pub(crate) properties: PathBuf,
    /// Input texts_<language>.xml (display names and -c comments).
    #[arg(long)]
    pub(crate) texts: Option<PathBuf>,
    /// Target folder; output goes to <out>/Assets.
    #[arg(long)]
    pub(crate) out: PathBuf,
    /// ModTool app folder with bin/assetsplit.txt (or bin/used_templates.txt).
    #[arg(long)]
    pub(crate) app_dir: Option<PathBuf>,
    /// Explicit template list file (one template name per line).
    #[arg(long)]
    pub(crate) template_list: Option<PathBuf>,
    /// Use the 131-entry built-in template list compiled into AssetSplit.
    #[arg(long)]
    pub(crate) builtin_templates: bool,
    /// Do not sort extracted assets into <Template>/ subfolders (-t off).
    #[arg(long)]
    pub(crate) no_subfolders: bool,
    /// Do not complete assets with base dependencies (-f off).
    #[arg(long)]
    pub(crate) no_fixes: bool,
    /// Do not insert translated GUID comments (-c off).
    #[arg(long)]
    pub(crate) no_comments: bool,
    /// Replace a non-empty <out>/Assets folder (the source's DirRemove);
    /// without this a non-empty target aborts.
    #[arg(long)]
    pub(crate) overwrite: bool,
    /// Validate inputs and print the plan; write nothing.
    #[arg(long)]
    pub(crate) dry_run: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

/// Arguments for `features triggers-render` (separate stack frame; see
/// [`SplitAssetsArgs`]).
#[derive(Args, Debug)]
pub(crate) struct TriggersRenderArgs {
    /// Asset GUID being unlocked/unhidden.
    #[arg(long)]
    pub(crate) asset: String,
    /// Condition mode: always-true, population, objects or unlock.
    #[arg(long, default_value = "always-true")]
    pub(crate) mode: String,
    /// Object/population GUID for the unhide half (objects / unlock / population modes).
    #[arg(long)]
    pub(crate) unhide_guid: Option<String>,
    /// Object/population GUID for the unlock half.
    #[arg(long)]
    pub(crate) unlock_guid: Option<String>,
    /// Amount for the unhide target (empty/0 -> 1).
    #[arg(long)]
    pub(crate) unhide_amount: Option<u32>,
    /// Amount for the unlock target (empty/0 -> 1).
    #[arg(long)]
    pub(crate) unlock_amount: Option<u32>,
    /// ModOp anchor GUID (default 130248).
    #[arg(long, default_value = "130248")]
    pub(crate) anchor: String,
    /// `$G_PASSIVEGUID`: passive trade list item prepended when > 0.
    #[arg(long)]
    pub(crate) passive_guid: Option<String>,
    /// `$CHAINGUID`: production-chain item appended when > 0.
    #[arg(long)]
    pub(crate) chain_guid: Option<String>,
    /// `TEXTFORID` name as GUID=NAME for trigger comments (repeatable).
    #[arg(long = "name", value_name = "GUID=NAME")]
    pub(crate) names: Vec<String>,
    /// Start GUID for deterministic trigger GUID allocation (default 1400000000).
    #[arg(long, default_value_t = 1_400_000_000)]
    pub(crate) base_guid: u32,
    /// Append the XML_OUTPUTTRIGGERRESET register trigger.
    #[arg(long)]
    pub(crate) reset_trigger: bool,
    /// Write the generated <ModOps> XML to this file (optional; stdout otherwise).
    #[arg(long)]
    pub(crate) out: Option<PathBuf>,
    #[arg(long)]
    pub(crate) overwrite: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

/// Arguments for `features translation-refresh` (separate stack frame; see
/// [`SplitAssetsArgs`]).
#[derive(Args, Debug)]
pub(crate) struct TranslationRefreshArgs {
    /// Mod folder root to scan (e.g. new_mods or a mods folder); defaults to
    /// `<app-dir>/new_mods` or `<anno-dir>/mods`.
    #[arg(long)]
    pub(crate) root: Option<PathBuf>,
    /// ModTool app folder (new_mods/ scan root and source_xml/texts_<lang>.xml seed).
    #[arg(long)]
    pub(crate) app_dir: Option<PathBuf>,
    /// Anno 1800 folder containing the game's `mods` directory (scan root fallback).
    #[arg(long)]
    pub(crate) anno_dir: Option<PathBuf>,
    /// Game language selecting texts_<language>.xml (default: english).
    #[arg(long, default_value = "english")]
    pub(crate) game_language: String,
    /// Game texts_<language>.xml loaded into the dictionary before refresh.
    #[arg(long)]
    pub(crate) texts: Option<PathBuf>,
    /// Treat the root folder as one mod folder (`$DIRECT = 1`).
    #[arg(long)]
    pub(crate) direct: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

/// Arguments for `features regions-show` (separate stack frame; see
/// [`SplitAssetsArgs`]).
#[derive(Args, Debug)]
pub(crate) struct RegionsShowArgs {
    /// One or more asset GUIDs or wrapper/file names to look up.
    #[arg(value_name = "GUID|NAME")]
    pub(crate) targets: Vec<String>,
    /// ModTool app folder (Temp/regions.cache, EditorFiles/_tAll, local/trans_*.xml).
    #[arg(long)]
    pub(crate) app_dir: Option<PathBuf>,
    /// Explicit EditorFiles folder (overrides <app-dir>/EditorFiles for _tAll lookup).
    #[arg(long)]
    pub(crate) editor_files: Option<PathBuf>,
    /// Explicit regions.cache file (overrides <app-dir>/Temp/regions.cache).
    #[arg(long)]
    pub(crate) cache: Option<PathBuf>,
    /// GUI translation XML (e.g. local/trans_ger.xml) for translated region names.
    #[arg(long)]
    pub(crate) gui_trans: Option<PathBuf>,
    /// UI language selecting <app-dir>/local/trans_<suffix>.xml when --gui-trans is omitted.
    #[arg(long)]
    pub(crate) lang: Option<String>,
    /// Prefer `*_MOD].xml` wrapper files when resolving names ($G_PREFER_MODS > 0).
    #[arg(long)]
    pub(crate) prefer_mods: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

/// Arguments for `features pop-max-res` (separate stack frame; see
/// [`SplitAssetsArgs`]).
#[derive(Args, Debug)]
pub(crate) struct PopMaxResArgs {
    /// Folder containing population XML files (normally <app>/Temp/Population).
    #[arg(long)]
    pub(crate) population_dir: Option<PathBuf>,
    /// Resident file name, tier name or index (e.g. farmer, 0, "1010343 [Bauernhaus].xml").
    #[arg(long)]
    pub(crate) population: Option<String>,
    /// Evaluate an arbitrary population XML file directly (GETMAXRES XML part).
    #[arg(long)]
    pub(crate) xml: Option<PathBuf>,
    #[arg(long)]
    pub(crate) json: bool,
}

/// Arguments for `features mods-anno` (separate stack frame; see
/// [`SplitAssetsArgs`]).
#[derive(Args, Debug)]
pub(crate) struct ModsAnnoArgs {
    /// Anno 1800 folder containing the game's `mods` directory.
    #[arg(long)]
    pub(crate) anno_dir: PathBuf,
    /// Filter: all (default), tagged (has modtool.tag) or untagged.
    #[arg(long, default_value = "all")]
    pub(crate) filter: String,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Subcommand, Debug)]
pub(crate) enum FeaturesCommand {
    /// Split assets.xml into per-asset ModOps files (SPLITASSETS / AssetSplit port).
    SplitAssets(SplitAssetsArgs),
    /// Export templates.xml blocks as <out>/Templates/<Name>.xml (EXPORTTEMPLATES).
    ExportTemplates {
        /// Input templates.xml.
        templates: PathBuf,
        /// Target folder; output goes to <out>/Templates.
        #[arg(long)]
        out: PathBuf,
        /// Game texts_<language>.xml used for translated <!-- --> comments.
        #[arg(long)]
        texts: Option<PathBuf>,
        /// Replace existing files in <out>/Templates.
        #[arg(long)]
        overwrite: bool,
        /// Validate the input and print the plan; write nothing.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Scan EditorFiles/<folder> assets into icon dictionaries (SCANOBJECTIO).
    IconsScan {
        /// ModTool app folder (contains EditorFiles/ and modgraphics/).
        #[arg(long)]
        app_dir: Option<PathBuf>,
        /// Explicit EditorFiles folder (overrides <app-dir>/EditorFiles).
        #[arg(long)]
        editor_files: Option<PathBuf>,
        /// Explicit modgraphics folder (default <app-dir>/modgraphics).
        #[arg(long)]
        modgraphics: Option<PathBuf>,
        /// EditorFiles folder name to scan (e.g. _tFactories, _pProducts); repeatable.
        #[arg(long = "folder", value_name = "NAME")]
        folders: Vec<String>,
        /// res/unsupported.guid list (GUIDs excluded from input/output dictionaries).
        #[arg(long)]
        unsupported: Option<PathBuf>,
        /// Also write the combined JSON report to this file.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },
    /// Generate a PNG icon library from icon dictionaries (GENICONLIB).
    IconsLibrary {
        /// ModTool app folder (Temp/*.cache, EditorFiles/_tAll, modgraphics/).
        #[arg(long)]
        app_dir: Option<PathBuf>,
        /// Icon source mapping GUID=PATH (repeatable, added after caches/scans).
        #[arg(long = "icon", value_name = "GUID=PATH")]
        icons: Vec<String>,
        /// EditorFiles/_tAll folder for MODGETTEMPLATE (default <app-dir>/EditorFiles/_tAll).
        #[arg(long)]
        t_all: Option<PathBuf>,
        /// EditorFiles folder name to scan first with SCANOBJECTIO (repeatable; needs --app-dir).
        #[arg(long = "scan-folder", value_name = "NAME")]
        scan_folders: Vec<String>,
        /// res/unsupported.guid list.
        #[arg(long)]
        unsupported: Option<PathBuf>,
        /// Game texts_<language>.xml (TEXTFORID).
        #[arg(long)]
        texts: PathBuf,
        /// local/trans_<lang>.xml GUI translations for category folder names (GT).
        #[arg(long)]
        gui_trans: Option<PathBuf>,
        /// Destination folder for the icon library.
        #[arg(long)]
        out: PathBuf,
        /// Allow writing into an existing non-empty output folder.
        #[arg(long)]
        overwrite: bool,
        /// Validate inputs and list planned icons without writing.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// List active/passive/source mod folders read-only (REFRESHMODMANLISTS / MODFIND).
    ModsList {
        /// Anno 1800 folder containing the game's `mods` directory.
        #[arg(long)]
        anno_dir: Option<PathBuf>,
        /// Source root folder for --mode 3 (or the search root for --find-guid).
        #[arg(long)]
        root: Option<PathBuf>,
        /// 0 = active+passive in <anno-dir>/mods, 1 = active, 2 = passive, 3 = source list in --root.
        #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=3))]
        mode: u8,
        /// SORTER() prefix "_" for `_yard_`/`_0fert_`/… folder classification.
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        modtool_first: bool,
        /// Search folders for a mod whose assets.xml first Standard/GUID equals this GUID (MODFIND).
        #[arg(long)]
        find_guid: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Show AssetEditor.ini settings, paths and load warnings read-only.
    SettingsShow {
        /// ModTool app folder containing AssetEditor.ini (read-only; missing file shows defaults).
        #[arg(long)]
        app_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Parse a ModTool workspace `.wsp` file read-only (history backend).
    HistoryParse {
        /// Workspace `.wsp` file (`[history]` section, one GUID per line).
        file: PathBuf,
        /// Maximum entries kept (default `$G_HISTORY_MAX` = 640).
        #[arg(long)]
        capacity: Option<usize>,
        #[arg(long)]
        json: bool,
    },
    /// Classify a GUID as Original, Edited or Created (ASSETTYPE / COLORCTRL data).
    AssetsOrigin {
        /// Asset GUID to classify.
        #[arg(long)]
        guid: String,
        /// Treat the asset as loaded from a ModTool `*_MOD].xml` file.
        #[arg(long)]
        mod_file: bool,
        #[arg(long)]
        json: bool,
    },
    /// List custom build menus whose BuildingList uses a GUID (MENUSUSING / GETPRODCHAIN).
    BuildmenuUsing {
        /// Production-chain, building or product GUID.
        guid: String,
        /// ModTool app folder containing EditorFiles/ (read-only).
        #[arg(long)]
        app_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Inspect a production-chain wrapper (NEWPRODCHAIN_LOAD / GETPRODCHAINMODE).
    BuildmenuProdchain {
        /// Production-chain GUID.
        guid: String,
        /// ModTool app folder containing EditorFiles/ (read-only).
        #[arg(long)]
        app_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Create or complete a GUI translation XML from a seed file (CREATELANGXML).
    TranslationCreate {
        /// Target `trans_<lang>.xml` file to create/complete (explicit output path).
        #[arg(long)]
        out: PathBuf,
        /// ModTool app folder supplying the default seed `res/trans_ger.xml`.
        #[arg(long)]
        app_dir: Option<PathBuf>,
        /// Explicit seed translation XML (default `<app-dir>/res/trans_ger.xml`).
        #[arg(long)]
        seed: Option<PathBuf>,
        /// Allow completing/replacing an existing target file.
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },
    /// List GUI/translation rows of a `trans_*.xml` file read-only (REFRESHTRANSLIST data).
    TranslationRows {
        /// GUI translation XML file (`<Translations><Item><gui>…`).
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Scan a mods folder for duplicate GUIDs across mods read-only (SCANDOUBLEGUIDS).
    GuidScan {
        /// Folder containing mod folders (e.g. the game's `mods` directory).
        root: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Render trigger ModOps for one asset (OUTPUTTRIGGERS / MODCREATETRIGGER preview).
    TriggersRender(TriggersRenderArgs),
    /// Diagnose used GUIDs, GUIDCHECK matches, collisions and range problems read-only.
    GuidCheck {
        /// Inputs: mods folders (subfolders with assets.xml), assets.xml files, texts_*.xml or guids.cache files.
        #[arg(value_name = "PATH")]
        paths: Vec<PathBuf>,
        /// Additional mods folder scanned with GUIDCHECK / SCANDOUBLEGUIDS (repeatable).
        #[arg(long = "mods-dir", value_name = "DIR")]
        mods_dirs: Vec<PathBuf>,
        /// GUID to look for in mods folders (GUIDCHECK); repeatable.
        #[arg(long = "guid", value_name = "GUID")]
        guids: Vec<String>,
        /// guids.cache file used to build the used-GUID registry (GETUSEDGUIDSFROMCACHE).
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Docklands texts_*.xml contributing used GUIDs (GETUSEDGUIDS / ADDUSEDGUID).
        #[arg(long)]
        docklands_texts: Option<PathBuf>,
        /// Base GUID of the used registry and range checks (default 1400000000).
        #[arg(long, default_value_t = 1_400_000_000)]
        base_guid: u32,
        #[arg(long)]
        json: bool,
    },
    /// Inspect cost slots read-only and preview ModOps costs (XMLGETCOSTSFARMSFACTORIES / XML_GET_COSTS).
    Costs {
        /// Cost XML file to inspect (asset XML or standalone cost template).
        #[arg(value_name = "FILE")]
        file: Option<PathBuf>,
        /// Resolve a restore template by file path or GUID prefix (COST_BT_RESTORE).
        #[arg(long)]
        resolve: Option<String>,
        /// Templates folder searched by --resolve (e.g. EditorFiles/_tAll).
        #[arg(long)]
        templates_dir: Option<PathBuf>,
        /// Emit an in-memory ModOps cost preview (write_modop_costs; writes nothing).
        #[arg(long)]
        preview: bool,
        #[arg(long)]
        json: bool,
    },
    /// Preview which used GUIDs a rescan would release or add, read-only (RELEASEUNUSEDGUIDS).
    GuidReleasePreview {
        /// guids.cache file used as the previous used-GUID registry (GETUSEDGUIDSFROMCACHE).
        #[arg(long)]
        cache: PathBuf,
        /// EditorFiles/_tAll folder scanned for *_MOD].xml files.
        #[arg(long)]
        modtool_xml_dir: Option<PathBuf>,
        /// Game mods folder (one subfolder per mod).
        #[arg(long)]
        game_mods_dir: Option<PathBuf>,
        /// Target mods folder (new_mods; one subfolder per mod).
        #[arg(long)]
        target_mods_dir: Option<PathBuf>,
        /// SORTER() prefix for target mod folders (e.g. "_").
        #[arg(long)]
        target_prefix: Option<String>,
        /// Docklands texts_*.xml contributing used GUIDs (GETUSEDGUIDS).
        #[arg(long)]
        docklands_texts: Option<PathBuf>,
        /// Base GUID of the previous registry and range checks (default 1400000000).
        #[arg(long, default_value_t = 1_400_000_000)]
        base_guid: u32,
        #[arg(long)]
        json: bool,
    },
    /// Reset a GUI translation file from the legacy German seed (GUITRANSLATOR Reset).
    TranslationReset {
        /// Target trans_<suffix>.xml file to reset (explicit output path).
        #[arg(long)]
        out: PathBuf,
        /// Legacy German seed `trans_ger.xml` (backend reads <dir>/trans_ger.xml).
        #[arg(long)]
        seed: Option<PathBuf>,
        /// ModTool app folder supplying the default seed `res/trans_ger.xml`.
        #[arg(long)]
        app_dir: Option<PathBuf>,
        /// Target language (index, name, suffix or game language); default inferred from `--out`.
        #[arg(long)]
        lang: Option<String>,
        /// Allow replacing an existing target file (all edits are discarded).
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },
    /// Load mod game texts read-only and report counts (REFRESHTEXTS / DOREFRESH text pass).
    TranslationRefresh(TranslationRefreshArgs),
    /// Show raw/translated region names and region number for GUIDs/names read-only (GETREGION).
    RegionsShow(RegionsShowArgs),
    /// Show a resident building's ResidentMax from a population XML (GETMAXRES).
    PopMaxRes(PopMaxResArgs),
    /// List installed Anno 1800 mods in <anno-dir>/mods read-only (GETANNOMODS).
    ModsAnno(ModsAnnoArgs),
}
