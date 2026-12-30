//! Background loading of an `assets.xml` document, its catalog and indexes.
//!
//! [`load_assets_file`] is the synchronous core (used by tests and by the
//! worker thread); [`CatalogLoader`] wraps it in a named background thread and
//! delivers progress and completion over a channel so the GUI never blocks
//! while a 90 MB retail file is parsed.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use modtool_anno::catalog::{AssetCatalog, AssetRecord, build_catalog_from_document};
use modtool_features::modmanager::import_node;
use modtool_core::asset_xml::{Document, NodeId, ParseLimits, ParseOptions, XmlError};

/// Size of the read buffer used while streaming `assets.xml` off disk.
const READ_CHUNK: usize = 4 * 1024 * 1024;
/// Upper bound for the eagerly reserved byte buffer. Larger files still load,
/// they just grow the buffer as they are read.
const MAX_PREALLOC: usize = 512 * 1024 * 1024;
/// Maximum number of parse diagnostics kept as formatted preview lines.
pub const MAX_DIAGNOSTIC_PREVIEW: usize = 12;
/// Node budget for the GUI loader. The live retail extraction (289 MB,
/// `target/retail-current/data33`) has more than the DOM default of 8M nodes;
/// 24M covers it while still bounding memory for malformed inputs.
pub const MAX_DOM_NODES: usize = 24_000_000;

// ---------------------------------------------------------------------------
// Progress
// ---------------------------------------------------------------------------

/// Coarse phases of [`load_assets_file`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStage {
    Reading,
    Parsing,
    Cataloging,
    Indexing,
}

impl LoadStage {
    /// Short human-readable name for the status UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::Reading => "Reading file",
            Self::Parsing => "Parsing XML",
            Self::Cataloging => "Building catalog",
            Self::Indexing => "Indexing assets",
        }
    }
}

/// One progress report from the loader.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadProgress {
    pub stage: LoadStage,
    /// Known completion fraction for stages with incremental work, or `None`
    /// while the tolerant parser runs (it exposes no progress hooks).
    pub fraction: Option<f32>,
    pub detail: String,
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Why an `assets.xml` file could not be opened or understood.
#[derive(Debug)]
pub enum LoadError {
    /// The path does not exist.
    NotFound { path: PathBuf },
    /// The path exists but is a directory.
    NotAFile { path: PathBuf },
    /// The file could not be read.
    Read { path: PathBuf, source: io::Error },
    /// The tolerant parser rejected the input (for example a DTD, an encoding
    /// failure or the node limit), or the input is not XML at all.
    Parse { path: PathBuf, source: XmlError },
    /// The file parsed as XML but is not recognised as an `assets.xml`.
    InvalidDocument { path: PathBuf, reason: String },
    /// The background loader thread could not be spawned.
    Spawn { path: PathBuf, message: String },
    /// The background loader thread stopped without reporting a result.
    WorkerStopped { path: PathBuf },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { path } => write!(f, "File not found: `{}`", path.display()),
            Self::NotAFile { path } => write!(
                f,
                "`{}` is a directory, not an assets.xml file",
                path.display()
            ),
            Self::Read { path, source } => {
                write!(f, "Could not read `{}`: {source}", path.display())
            }
            Self::Parse { path, source } => {
                write!(f, "Could not parse `{}` as XML: {source}", path.display())
            }
            Self::InvalidDocument { path, reason } => write!(
                f,
                "`{}` is not a recognised assets.xml document: {reason}",
                path.display()
            ),
            Self::Spawn { path, message } => write!(
                f,
                "Could not start the background loader for `{}`: {message}",
                path.display()
            ),
            Self::WorkerStopped { path } => write!(
                f,
                "The background loader stopped unexpectedly while opening `{}`",
                path.display()
            ),
        }
    }
}

impl Error for LoadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Loaded data and indexes
// ---------------------------------------------------------------------------

/// An effective-template filter choice with the number of assets using it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateOption {
    pub template: String,
    pub count: usize,
}

/// Headline counters derived from the catalog for the summary strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogSummary {
    pub assets: usize,
    /// Distinct non-empty effective templates.
    pub effective_templates: usize,
    /// Distinct non-empty declared templates.
    pub declared_templates: usize,
    pub inherited: usize,
    pub unresolved: usize,
    pub duplicate_guids: usize,
}

/// Lower-cased text used by the search box, precomputed once per asset so
/// typing in the search field stays responsive across ~49k rows.
#[derive(Default)]
pub struct SearchIndex {
    haystacks: Vec<Box<str>>,
}

impl fmt::Debug for SearchIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchIndex")
            .field("len", &self.haystacks.len())
            .finish()
    }
}

impl SearchIndex {
    pub fn build(catalog: &AssetCatalog) -> Self {
        let haystacks = catalog
            .assets
            .iter()
            .map(|asset| search_haystack(asset).into_boxed_str())
            .collect();
        Self { haystacks }
    }

    /// Case-insensitive substring test against the precomputed haystack.
    /// `needle_lower` must already be lower-cased; an empty needle matches.
    pub fn contains_lower(&self, record_index: usize, needle_lower: &str) -> bool {
        if needle_lower.is_empty() {
            return self.haystacks.get(record_index).is_some();
        }
        self.haystacks
            .get(record_index)
            .is_some_and(|haystack| haystack.contains(needle_lower))
    }

    pub fn len(&self) -> usize {
        self.haystacks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.haystacks.is_empty()
    }
}

/// The asset fields searched by the catalog search box. Kept in one place so
/// the fast precomputed index and the reference matcher cannot drift apart.
pub fn searchable_fields(asset: &AssetRecord) -> [&str; 5] {
    [
        asset.guid.as_str(),
        asset.name.as_str(),
        asset.template.as_str(),
        asset.effective_template.as_str(),
        asset.base_asset_guid.as_deref().unwrap_or(""),
    ]
}

fn search_haystack(asset: &AssetRecord) -> String {
    let fields = searchable_fields(asset);
    let capacity = fields.iter().map(|field| field.len()).sum::<usize>() + fields.len();
    let mut haystack = String::with_capacity(capacity);
    for (position, field) in fields.iter().enumerate() {
        if position > 0 {
            // Unit separator: cannot appear in ordinary user queries and is not
            // produced by lower-casing asset text.
            haystack.push('\u{1f}');
        }
        haystack.push_str(&field.to_lowercase());
    }
    haystack
}

/// Node ids for every asset definition, aligned with `AssetCatalog::assets`.
///
/// The catalog and the index both walk `Document::descendants_named(root,
/// "Asset")` filtered to definitions directly under `<Assets>`, so their order
/// is identical. The GUID map is a fallback (and the public "locate by GUID"
/// path) built with the same traversal.
#[derive(Debug, Default, Clone)]
pub struct AssetIndex {
    node_ids: Vec<NodeId>,
    by_guid: HashMap<String, NodeId>,
}

impl AssetIndex {
    /// Index asset definition nodes for `catalog` in `document`.
    pub fn build(document: &Document, catalog: &AssetCatalog) -> Self {
        let node_ids = asset_definition_nodes(document);
        let aligned = node_ids.len() == catalog.assets.len();
        let mut by_guid: HashMap<String, NodeId> = HashMap::new();
        if aligned {
            for (asset, &node) in catalog.assets.iter().zip(&node_ids) {
                if !asset.guid.is_empty() {
                    by_guid.entry(asset.guid.clone()).or_insert(node);
                }
            }
        } else {
            // Defensive fallback: the catalog was not built from this exact
            // document (or its node count changed). Match by GUID instead.
            for &node in &node_ids {
                let guid = asset_guid(document, node);
                if !guid.is_empty() {
                    by_guid.entry(guid).or_insert(node);
                }
            }
        }
        Self {
            node_ids: if aligned { node_ids } else { Vec::new() },
            by_guid,
        }
    }

    /// Number of node ids aligned with catalog records (0 when alignment could
    /// not be established).
    pub fn aligned_len(&self) -> usize {
        self.node_ids.len()
    }

    /// First asset definition node carrying `guid`.
    pub fn first_node_for_guid(&self, guid: &str) -> Option<NodeId> {
        self.by_guid.get(guid).copied()
    }

    /// Node for catalog record `record_index`.
    ///
    /// Prefers the position-aligned node so that duplicate GUIDs resolve to the
    /// exact occurrence the row represents; falls back to a GUID lookup.
    pub fn node_for_record(&self, record_index: usize, record: &AssetRecord) -> Option<NodeId> {
        if let Some(&node) = self.node_ids.get(record_index) {
            return Some(node);
        }
        if record.guid.is_empty() {
            None
        } else {
            self.by_guid.get(&record.guid).copied()
        }
    }

    /// Definition node of `guid`.
    pub fn node_by_guid(&self, guid: &str) -> Option<NodeId> {
        self.by_guid.get(guid).copied()
    }
}

/// All `<Asset>` definition nodes: descendants named `Asset` whose parent is
/// `<Assets>`. This excludes scalar GUID references such as `<Asset>1010517
/// </Asset>` elsewhere in the tree.
fn asset_definition_nodes(document: &Document) -> Vec<NodeId> {
    let Some(root) = document.root_element() else {
        return Vec::new();
    };
    document
        .descendants_named(root, "Asset")
        .filter(|&node| is_asset_definition(document, node))
        .collect()
}

fn is_asset_definition(document: &Document, node: NodeId) -> bool {
    document
        .parent(node)
        .and_then(|parent| document.name(parent))
        == Some("Assets")
}

fn asset_guid(document: &Document, node: NodeId) -> String {
    document
        .path_text(node, &["Values", "Standard", "GUID"])
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// Locate the first `<Asset>` definition with `guid` under an `<Assets>`
/// container, using `Document::descendants_named(root, "Asset")`.
///
/// Duplicate GUIDs resolve to the first occurrence, matching the catalog's
/// inheritance rule. Returns `None` for an empty GUID, a missing root, or when
/// no such definition exists.
pub fn find_asset_node(document: &Document, guid: &str) -> Option<NodeId> {
    if guid.is_empty() {
        return None;
    }
    let root = document.root_element()?;
    document
        .descendants_named(root, "Asset")
        .filter(|&node| is_asset_definition(document, node))
        .find(|&node| asset_guid(document, node) == guid)
}

/// The asset as the original's loaders read it: `EditorFiles/_tAll/<guid> *.xml`
/// (`FILENAMEFROMID`, 48385) holds the asset merged with its template values,
/// which the raw game `assets.xml` leaves out.
pub fn merged_asset(editor_files: Option<&Path>, guid: &str) -> Option<(Document, NodeId)> {
    let path = crate::clonefarmfield_ui::find_field_wrapper(
        editor_files?,
        guid,
        crate::quickload::quickload_memory().prefer_mods,
    )?;
    let document = Document::parse_bytes(&fs::read(path).ok()?).ok()?;
    let root = document.root_element()?;
    let node = document
        .descendants_named(root, "Asset")
        .find(|&node| asset_guid(&document, node) == guid)?;
    Some((document, node))
}

/// `EditorFiles/_tAll` of the running program: mods found there are added to
/// every loaded catalog. Not set in tests.
static MOD_ASSETS_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(crate) fn set_mod_assets_dir(dir: PathBuf) {
    if let Ok(mut slot) = MOD_ASSETS_DIR.lock() {
        *slot = Some(dir);
    }
}

/// Everything the GUI needs after a successful load.
///
/// The DOM and catalog are kept for the lifetime of the session so the detail
/// pane can render raw `<Asset>` XML without touching the disk again.
pub struct LoadedCatalog {
    /// Path exactly as it was supplied by the user.
    pub path: PathBuf,
    /// Size of the source file in bytes (bytes actually read).
    pub file_bytes: u64,
    /// Tolerant DOM of the whole `assets.xml`.
    pub document: Document,
    /// Catalog built from `document`.
    pub catalog: AssetCatalog,
    /// Asset definition node lookup.
    pub index: AssetIndex,
    /// Precomputed search haystacks.
    pub search: SearchIndex,
    /// Effective-template filter choices, alphabetical with unresolved last.
    pub template_options: Vec<TemplateOption>,
    /// Total parse diagnostics recorded by the tolerant parser.
    pub diagnostic_count: usize,
    /// Up to [`MAX_DIAGNOSTIC_PREVIEW`] formatted diagnostics.
    pub diagnostics: Vec<String>,
    /// Wall-clock duration of the load.
    pub load_duration: Duration,
    /// DOM node count (for status reporting).
    pub node_count: usize,
    /// Root element name, when present.
    pub root_name: String,
    /// Number of assets from `assets.xml` itself; mods follow after them.
    pub game_assets: usize,
}

impl fmt::Debug for LoadedCatalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedCatalog")
            .field("path", &self.path)
            .field("file_bytes", &self.file_bytes)
            .field("asset_count", &self.catalog.asset_count)
            .field("diagnostic_count", &self.diagnostic_count)
            .field("load_duration", &self.load_duration)
            .finish()
    }
}

impl LoadedCatalog {
    /// Add the object of an `EditorFiles/_tAll/<guid> [<name>_MOD].xml` file,
    /// so it can be found and opened like the game's own objects. A mod of a
    /// game object keeps the game's entry (`$G_PREFER_MODS` decides what the
    /// editors read, 48385).
    pub(crate) fn add_mod_file(&mut self, path: &Path) -> Result<(), String> {
        let fail = |error: String| format!("{}: {error}", path.display());
        let guid = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .and_then(|name| name.split(' ').next().map(str::to_owned))
            .unwrap_or_default();
        let bytes = fs::read(path).map_err(|error| fail(error.to_string()))?;
        let source = Document::parse_bytes(&bytes).map_err(|error| fail(error.to_string()))?;
        let node = source
            .root_element()
            .and_then(|root| {
                source
                    .descendants_named(root, "Asset")
                    .find(|&node| asset_guid(&source, node) == guid)
            })
            .ok_or_else(|| fail(format!("no asset {guid}")))?;
        let position = self
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == guid);
        if position.is_some_and(|index| index < self.game_assets) {
            return Ok(());
        }
        let parent = self
            .index
            .node_ids
            .first()
            .and_then(|&first| self.document.parent(first))
            .or_else(|| self.document.root_element())
            .ok_or_else(|| fail("empty catalog".to_owned()))?;
        let copy = import_node(&mut self.document, &source, node)
            .map_err(|error| fail(error.to_string()))?
            .ok_or_else(|| fail("empty asset".to_owned()))?;
        self.document
            .append_child(parent, copy)
            .map_err(|error| fail(error.to_string()))?;
        let text = |path: &[&str]| {
            source
                .path_text(node, path)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };
        let template = text(&["Template"]);
        let base = text(&["BaseAssetGUID"]);
        let effective_template = if template.is_empty() {
            self.catalog
                .assets
                .iter()
                .find(|asset| asset.guid == base)
                .map(|asset| asset.effective_template.clone())
                .unwrap_or_default()
        } else {
            template.clone()
        };
        let record = AssetRecord {
            guid: guid.clone(),
            template,
            effective_template,
            name: text(&["Values", "Standard", "Name"]),
            base_asset_guid: Some(base).filter(|base| !base.is_empty()),
        };
        let haystack = search_haystack(&record).into_boxed_str();
        self.index.by_guid.insert(guid, copy);
        match position {
            Some(index) => {
                if let Some(slot) = self.index.node_ids.get_mut(index) {
                    *slot = copy;
                }
                self.search.haystacks[index] = haystack;
                self.catalog.assets[index] = record;
            }
            None => {
                self.index.node_ids.push(copy);
                self.search.haystacks.push(haystack);
                self.catalog.assets.push(record);
                self.catalog.asset_count += 1;
            }
        }
        Ok(())
    }

    /// Add every `*_MOD].xml` of `EditorFiles/_tAll`.
    pub(crate) fn add_mod_folder(&mut self, dir: &Path) {
        let mut files: Vec<PathBuf> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.to_string_lossy().ends_with("_MOD].xml"))
            .collect();
        files.sort();
        for file in files {
            if let Err(error) = self.add_mod_file(&file) {
                eprintln!("warning: {error}");
            }
        }
    }

    /// Headline counters for the summary strip.
    pub fn summary(&self) -> CatalogSummary {
        let non_empty = |map: &std::collections::BTreeMap<String, usize>| {
            map.keys().filter(|key| !key.is_empty()).count()
        };
        CatalogSummary {
            assets: self.catalog.assets.len(),
            effective_templates: non_empty(&self.catalog.effective_template_counts),
            declared_templates: non_empty(&self.catalog.template_counts),
            inherited: self.catalog.inherited_template_count,
            unresolved: self.catalog.unresolved_template_count,
            duplicate_guids: self.catalog.duplicate_guids.len(),
        }
    }

    /// A short, GUI-ready label for the loaded file (its final component, or
    /// the full path when there is no file name).
    pub fn display_name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

// ---------------------------------------------------------------------------
// Synchronous loader
// ---------------------------------------------------------------------------

/// Read, parse, catalog and index an `assets.xml` file.
///
/// Progress is reported through `progress`; parsing itself is a single
/// non-interruptible stage, so its report carries `fraction: None`.
pub fn load_assets_file(
    path: &Path,
    progress: &mut dyn FnMut(LoadProgress),
) -> Result<LoadedCatalog, LoadError> {
    let started = Instant::now();
    let bytes = read_file(path, progress)?;
    let file_bytes = bytes.len() as u64;

    progress(LoadProgress {
        stage: LoadStage::Parsing,
        fraction: None,
        detail: format!(
            "Parsing {} of XML in tolerant mode (this can take a few seconds)…",
            human_bytes(file_bytes)
        ),
    });
    // The DOM owns its decoded source text, so the raw bytes can be released
    // before the catalog and indexes are built.
    let parse_options = ParseOptions::tolerant().with_limits(ParseLimits {
        max_nodes: MAX_DOM_NODES,
        ..ParseLimits::default()
    });
    let document =
        Document::parse_bytes_with(&bytes, &parse_options).map_err(|source| LoadError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
    drop(bytes);

    let Some(root) = document.root_element() else {
        let reason = match document.diagnostics().first() {
            Some(diagnostic) => format!(
                "it contains no root element ({})",
                diagnostic.message().trim_end_matches('.')
            ),
            None => "it contains no root element".to_owned(),
        };
        return Err(LoadError::InvalidDocument {
            path: path.to_path_buf(),
            reason,
        });
    };
    let root_name = document.name(root).unwrap_or("").to_owned();

    progress(LoadProgress {
        stage: LoadStage::Cataloging,
        fraction: Some(0.72),
        detail: format!(
            "Building the catalog from {} XML nodes…",
            document.node_count()
        ),
    });
    let catalog = build_catalog_from_document(&document);
    if catalog.asset_count == 0 && root_name != "AssetList" {
        let shown = if root_name.is_empty() {
            "<unnamed>".to_owned()
        } else {
            format!("<{root_name}>")
        };
        return Err(LoadError::InvalidDocument {
            path: path.to_path_buf(),
            reason: format!(
                "root element is {shown}, expected <AssetList>, and no <Asset> definitions under <Assets> were found"
            ),
        });
    }

    progress(LoadProgress {
        stage: LoadStage::Indexing,
        fraction: Some(0.9),
        detail: format!(
            "Indexing {} assets for search and raw XML lookup…",
            catalog.asset_count
        ),
    });
    let index = AssetIndex::build(&document, &catalog);
    let search = SearchIndex::build(&catalog);
    let template_options = template_options(&catalog);

    let source = document.source();
    let diagnostic_count = document.diagnostics().len();
    let diagnostics = document
        .diagnostics()
        .iter()
        .take(MAX_DIAGNOSTIC_PREVIEW)
        .map(|diagnostic| {
            let (line, column) = diagnostic.line_column(source);
            format!("line {line}, column {column}: {}", diagnostic.message())
        })
        .collect();
    let node_count = document.node_count();
    let load_duration = started.elapsed();

    let game_assets = catalog.assets.len();
    let mut loaded = LoadedCatalog {
        path: path.to_path_buf(),
        file_bytes,
        document,
        catalog,
        index,
        search,
        template_options,
        diagnostic_count,
        diagnostics,
        load_duration,
        node_count,
        root_name,
        game_assets,
    };
    let mods = MOD_ASSETS_DIR.lock().ok().and_then(|dir| dir.clone());
    if let Some(dir) = mods {
        loaded.add_mod_folder(&dir);
    }
    Ok(loaded)
}

/// Effective-template choices sorted alphabetically, with the unresolved
/// (`""`) bucket last.
fn template_options(catalog: &AssetCatalog) -> Vec<TemplateOption> {
    let mut options: Vec<TemplateOption> = catalog
        .effective_template_counts
        .iter()
        .map(|(template, &count)| TemplateOption {
            template: template.clone(),
            count,
        })
        .collect();
    options.sort_by(|a, b| {
        a.template
            .is_empty()
            .cmp(&b.template.is_empty())
            .then_with(|| a.template.cmp(&b.template))
    });
    options
}

fn read_file(path: &Path, progress: &mut dyn FnMut(LoadProgress)) -> Result<Vec<u8>, LoadError> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(source) if source.kind() == io::ErrorKind::NotFound => {
            return Err(LoadError::NotFound {
                path: path.to_path_buf(),
            });
        }
        Err(source) => {
            return Err(LoadError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    if metadata.is_dir() {
        return Err(LoadError::NotAFile {
            path: path.to_path_buf(),
        });
    }
    let total = metadata.len();
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(source) if source.kind() == io::ErrorKind::NotFound => {
            return Err(LoadError::NotFound {
                path: path.to_path_buf(),
            });
        }
        Err(source) => {
            return Err(LoadError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let prealloc = usize::try_from(total)
        .unwrap_or(usize::MAX)
        .min(MAX_PREALLOC);
    let mut bytes = Vec::with_capacity(prealloc);
    let mut buffer = vec![0u8; READ_CHUNK];
    let mut read_total: u64 = 0;
    emit_reading(progress, 0, total);
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(source) => {
                return Err(LoadError::Read {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        bytes.extend_from_slice(&buffer[..read]);
        read_total = read_total.saturating_add(read as u64);
        emit_reading(progress, read_total, total);
    }
    // A file can shrink/grow while it is read; always finish with a complete
    // reading (or 0% -> 100% for an empty file).
    if read_total != total || total == 0 {
        emit_reading(progress, read_total.max(total), read_total.max(total));
    }
    Ok(bytes)
}

fn emit_reading(progress: &mut dyn FnMut(LoadProgress), read: u64, total: u64) {
    let ratio = if total == 0 {
        1.0
    } else {
        (read as f64 / total as f64).clamp(0.0, 1.0) as f32
    };
    progress(LoadProgress {
        stage: LoadStage::Reading,
        fraction: Some(0.02 + 0.18 * ratio),
        detail: format!(
            "Reading {} of {}",
            human_bytes(read),
            human_bytes(total.max(read))
        ),
    });
}

/// Format a byte count using binary units ("86.7 MiB").
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

// ---------------------------------------------------------------------------
// Background loader
// ---------------------------------------------------------------------------

/// Result of one load attempt. Boxed inside [`LoaderEvent`] so the common
/// progress event stays small on the channel.
pub type LoadResult = Result<LoadedCatalog, LoadError>;

enum LoadMessage {
    Progress(LoadProgress),
    Finished(Box<LoadResult>),
}

/// An event drained from [`CatalogLoader::poll`].
#[derive(Debug)]
pub enum LoaderEvent {
    Progress(LoadProgress),
    Finished(Box<LoadResult>),
}

struct PendingLoad {
    path: PathBuf,
    receiver: Receiver<LoadMessage>,
    cancel: Arc<AtomicBool>,
}

/// Owns at most one background load at a time.
///
/// The loader is independent of egui so it can be driven and tested headlessly.
#[derive(Default)]
pub struct CatalogLoader {
    pending: Option<PendingLoad>,
}

impl fmt::Debug for CatalogLoader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CatalogLoader")
            .field("loading", &self.is_loading())
            .field("loading_path", &self.loading_path())
            .finish()
    }
}

impl CatalogLoader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a worker is currently loading a file.
    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Path of the file currently being loaded, if any.
    pub fn loading_path(&self) -> Option<&Path> {
        self.pending.as_ref().map(|pending| pending.path.as_path())
    }

    /// Start loading `path` on a background thread.
    ///
    /// Any load already in flight is cancelled (its eventual result is
    /// discarded). Returns only if the worker thread could not be spawned.
    pub fn start(&mut self, path: PathBuf) -> Result<(), LoadError> {
        self.cancel();
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_path = path.clone();
        let spawn_result = thread::Builder::new()
            .name("modtool-assets-loader".to_owned())
            .spawn(move || {
                let mut report = |progress: LoadProgress| {
                    if !worker_cancel.load(Ordering::Relaxed) {
                        let _ = sender.send(LoadMessage::Progress(progress));
                    }
                };
                let result = load_assets_file(&worker_path, &mut report);
                if worker_cancel.load(Ordering::Relaxed) {
                    return;
                }
                let _ = sender.send(LoadMessage::Finished(Box::new(result)));
            });
        if let Err(error) = spawn_result {
            return Err(LoadError::Spawn {
                path,
                message: error.to_string(),
            });
        }
        self.pending = Some(PendingLoad {
            path,
            receiver,
            cancel,
        });
        Ok(())
    }

    /// Abandon the in-flight load. The worker may keep parsing until it reaches
    /// a stage boundary, but its result is dropped and never delivered.
    pub fn cancel(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Drain all pending progress events.
    ///
    /// A finished load clears `pending`; a worker that vanishes without sending
    /// a result produces a [`LoadError::WorkerStopped`] instead of hanging.
    pub fn poll(&mut self) -> Vec<LoaderEvent> {
        let mut events = Vec::new();
        let Some(pending) = self.pending.take() else {
            return events;
        };
        let mut finished = false;
        loop {
            match pending.receiver.try_recv() {
                Ok(LoadMessage::Progress(progress)) => {
                    events.push(LoaderEvent::Progress(progress));
                }
                Ok(LoadMessage::Finished(result)) => {
                    events.push(LoaderEvent::Finished(result));
                    finished = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    events.push(LoaderEvent::Finished(Box::new(Err(
                        LoadError::WorkerStopped {
                            path: pending.path.clone(),
                        },
                    ))));
                    finished = true;
                    break;
                }
            }
        }
        if !finished {
            self.pending = Some(pending);
        }
        events
    }
}

// ---------------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------------

/// Wait for a loader to finish, for headless tests and smoke checks.
///
/// Returns `None` if `timeout` elapses first. Progress events are discarded.
pub fn wait_for_loader(
    loader: &mut CatalogLoader,
    timeout: Duration,
) -> Option<Result<LoadedCatalog, LoadError>> {
    let deadline = Instant::now() + timeout;
    loop {
        for event in loader.poll() {
            if let LoaderEvent::Finished(result) = event {
                return Some(*result);
            }
        }
        if Instant::now() >= deadline {
            loader.cancel();
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_bytes_uses_binary_units() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1023), "1023 B");
        assert_eq!(human_bytes(1024), "1.0 KiB");
        assert_eq!(human_bytes(1024 * 1024), "1.0 MiB");
        assert_eq!(human_bytes(90_951_631), "86.7 MiB");
    }
}
