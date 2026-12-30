//! Loads the objects the editors work with.
//!
//! The original never reads the raw `assets.xml` while it runs: every object
//! comes from `EditorFiles\_tAll` (`FILENAMEFROMID`, 48385), where inherited and
//! template values are filled in. `bin\collection.xml` holds all these files in
//! one document. Own and installed mods (`* _MOD].xml`) are read from the folder
//! itself, because they change while the program runs. A raw `assets.xml` can
//! still be opened (`--assets`, tests).

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use modtool_anno::catalog::{
    AssetCatalog, AssetRecord, asset_definition_nodes, asset_record, build_catalog_from_document,
};
use modtool_anno::legacy_split::import_node;
use modtool_core::asset_xml::{Document, NodeId, ParseLimits, ParseOptions, XmlError};

use crate::app::{self, EditorKind};
use crate::quick_files;
use crate::quicksave::QuickSaveWorkspace;
use crate::resources::Resources;

/// File name of the joined `_tAll` folder (`CreateCache -c`).
pub const COLLECTION_FILE: &str = "collection.xml";
/// The raw retail file (289 MB) has more nodes than the parser's default limit.
const MAX_DOM_NODES: usize = 24_000_000;

// ---------------------------------------------------------------------------
// Progress
// ---------------------------------------------------------------------------

/// Coarse phases of [`load_assets_file`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStage {
    Reading,
    Parsing,
    Cataloging,
}

impl LoadStage {
    /// Short human-readable name for the status UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::Reading => "Reading file",
            Self::Parsing => "Parsing XML",
            Self::Cataloging => "Building catalog",
        }
    }
}

/// One progress report from the loader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadProgress {
    pub stage: LoadStage,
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
// Loaded data
// ---------------------------------------------------------------------------

/// Definition node of every catalog record, plus the record of each GUID.
#[derive(Debug, Default, Clone)]
pub struct AssetIndex {
    nodes: Vec<NodeId>,
    by_guid: HashMap<String, usize>,
}

impl AssetIndex {
    fn build(document: &Document, catalog: &AssetCatalog) -> Self {
        let mut index = Self::default();
        for (asset, node) in catalog.assets.iter().zip(asset_definition_nodes(document)) {
            index.push(&asset.guid, node);
        }
        index
    }

    /// The first definition of a GUID wins, so a mod of a game object does not
    /// hide the original (`FILENAMEFROMID` without `$G_PREFER_MODS`).
    fn push(&mut self, guid: &str, node: NodeId) {
        self.nodes.push(node);
        if !guid.is_empty() {
            self.by_guid
                .entry(guid.to_owned())
                .or_insert(self.nodes.len() - 1);
        }
    }

    /// First asset definition node carrying `guid`.
    pub fn first_node_for_guid(&self, guid: &str) -> Option<NodeId> {
        self.nodes.get(*self.by_guid.get(guid)?).copied()
    }

    /// Node for catalog record `record_index`.
    pub fn node_for_record(&self, record_index: usize, record: &AssetRecord) -> Option<NodeId> {
        self.nodes
            .get(record_index)
            .copied()
            .or_else(|| self.first_node_for_guid(&record.guid))
    }
}

/// Size and time of a file, to notice changes.
type FileStamp = (u64, Option<SystemTime>);

/// One `_MOD].xml` file of `_tAll`.
#[derive(Debug, Clone)]
struct ModFile {
    stamp: FileStamp,
    /// Catalog record, unless the file holds no object.
    record: Option<usize>,
}

/// Everything the editors need after a load.
#[derive(Clone)]
pub struct LoadedCatalog {
    pub path: PathBuf,
    pub document: Document,
    /// Catalog built from `document`.
    pub catalog: AssetCatalog,
    pub index: AssetIndex,
    pub load_duration: Duration,
    pub node_count: usize,
    /// `EditorFiles\_tAll`, when `path` is the collection.
    mod_folder: Option<PathBuf>,
    mods: HashMap<String, ModFile>,
    /// Unchanged copies of the records an editor has loaded.
    untouched: HashMap<usize, NodeId>,
}

impl fmt::Debug for LoadedCatalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedCatalog")
            .field("path", &self.path)
            .field("assets", &self.catalog.assets.len())
            .field("load_duration", &self.load_duration)
            .finish()
    }
}

impl LoadedCatalog {
    pub fn from_document(path: PathBuf, document: Document) -> Self {
        let catalog = build_catalog_from_document(&document);
        Self {
            path,
            index: AssetIndex::build(&document, &catalog),
            node_count: document.node_count(),
            document,
            catalog,
            load_duration: Duration::ZERO,
            mod_folder: None,
            mods: HashMap::new(),
            untouched: HashMap::new(),
        }
    }

    /// Record of an object; `prefer_mod` picks the mod's version of a game
    /// object, the last one of several (`$G_PREFER_MODS` in `FILENAMEFROMID`,
    /// 48385).
    pub fn record_of(&self, guid: &str, prefer_mod: bool) -> Option<usize> {
        let modded = || {
            self.mods
                .values()
                .filter_map(|file| file.record)
                .filter(|&record| self.catalog.assets[record].guid == guid)
                .max()
        };
        prefer_mod
            .then(modded)
            .flatten()
            .or_else(|| self.index.by_guid.get(guid).copied())
    }

    /// The `<Asset>` of a record.
    pub fn node_of(&self, record: usize) -> Option<NodeId> {
        self.index.nodes.get(record).copied()
    }

    /// [`Self::record_of`] with the current `$G_PREFER_MODS`.
    pub fn find_object(&self, guid: &str) -> Option<usize> {
        self.record_of(guid, crate::quickload::quickload_memory().prefer_mods)
    }

    /// Whether `record` comes from a `_MOD].xml` file.
    pub fn is_mod_record(&self, record: usize) -> bool {
        self.mods.values().any(|file| file.record == Some(record))
    }

    /// Read the `_MOD].xml` files that appeared, changed or vanished since the
    /// last call. The original reads an object's file whenever it is opened.
    pub fn refresh_mods(&mut self) {
        let Some(folder) = self.mod_folder.clone() else {
            return;
        };
        let Ok(entries) = fs::read_dir(&folder) else {
            return;
        };
        let mut found: Vec<(String, FileStamp)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                guid_of_mod_file(&name)?;
                Some((name, stamp(&entry.metadata().ok()?)))
            })
            .collect();
        found.sort();
        let gone: Vec<String> = self
            .mods
            .keys()
            .filter(|name| !found.iter().any(|(other, _)| other == *name))
            .cloned()
            .collect();
        for name in gone {
            self.forget_mod(&name);
        }
        for (name, stamp) in found {
            if self.mods.get(&name).is_some_and(|file| file.stamp == stamp) {
                continue;
            }
            self.forget_mod(&name);
            let record = read_mod_asset(&folder.join(&name), guid_of_mod_file(&name))
                .and_then(|(document, asset)| self.add_asset(&document, asset).ok());
            self.mods.insert(name, ModFile { stamp, record });
        }
    }

    fn add_asset(&mut self, source: &Document, asset: NodeId) -> Result<usize, XmlError> {
        let root = self.document.root_element().ok_or(XmlError::InvalidNode)?;
        let node = import_node(&mut self.document, source, asset)?.ok_or(XmlError::InvalidNode)?;
        let modop = self.document.new_element("ModOp")?;
        self.document.append_child(modop, node)?;
        self.document.append_child(root, modop)?;
        let record = asset_record(&self.document, node);
        self.index.push(&record.guid, node);
        self.catalog.assets.push(record);
        self.catalog.asset_count = self.catalog.assets.len();
        Ok(self.catalog.assets.len() - 1)
    }

    /// The record stays as an empty entry, so other record numbers keep their
    /// meaning.
    fn forget_mod(&mut self, name: &str) {
        let Some(record) = self.mods.remove(name).and_then(|file| file.record) else {
            return;
        };
        let _ = self.document.remove(self.index.nodes[record]);
        let guid = std::mem::take(&mut self.catalog.assets[record]).guid;
        self.untouched.remove(&record);
        if self.index.by_guid.get(&guid) == Some(&record) {
            self.index.by_guid.remove(&guid);
        }
    }

    /// Call before an editor loads a record: undoes what an earlier save wrote
    /// into the document. The original copies the object's file again on every
    /// load, and a save only writes the mod's own file.
    pub fn restore_record(&mut self, record: usize) {
        let Some(&node) = self.index.nodes.get(record) else {
            return;
        };
        let Some(&untouched) = self.untouched.get(&record) else {
            if let Ok(copy) = self.document.clone_subtree(node) {
                self.untouched.insert(record, copy);
            }
            return;
        };
        let Some(parent) = self.document.parent(node) else {
            return;
        };
        if let Ok(copy) = self.document.clone_subtree(untouched)
            && self.document.insert_before(parent, node, copy).is_ok()
        {
            let _ = self.document.remove(node);
            self.index.nodes[record] = copy;
        }
    }
}

fn stamp(data: &fs::Metadata) -> FileStamp {
    (data.len(), data.modified().ok())
}

/// GUID in `<guid> [<name>_MOD].xml`.
fn guid_of_mod_file(name: &str) -> Option<&str> {
    let (guid, rest) = name.split_once(' ')?;
    rest.to_ascii_uppercase()
        .ends_with("_MOD].XML")
        .then_some(guid)
}

/// The object of a `_MOD].xml` file: the asset the file is named after.
fn read_mod_asset(path: &Path, guid: Option<&str>) -> Option<(Document, NodeId)> {
    let document = Document::parse_bytes(&fs::read(path).ok()?).ok()?;
    let assets = asset_definition_nodes(&document);
    let named = assets
        .iter()
        .find(|&&node| Some(asset_record(&document, node).guid.as_str()) == guid);
    let asset = *named.or(assets.first())?;
    Some((document, asset))
}

/// `EditorFiles\_tAll` of the home folder that holds `bin\collection.xml`.
fn t_all_of(collection: &Path) -> Option<PathBuf> {
    if !collection
        .file_name()?
        .eq_ignore_ascii_case(COLLECTION_FILE)
    {
        return None;
    }
    let home = collection.parent()?.parent()?;
    Some(home.join("EditorFiles").join("_tAll"))
}

/// Drop the mods from the collection; it only knows them as of the last start.
fn remove_mod_entries(document: &mut Document) {
    let Some(root) = document.root_element() else {
        return;
    };
    let mut guids: HashSet<String> = HashSet::new();
    let mut mods = Vec::new();
    for modop in document.children_named(root, "ModOp") {
        let guid = document
            .path_text(modop, &["Asset", "Values", "Standard", "GUID"])
            .unwrap_or_default();
        // The splitter writes `Type="Replace"` and one file per GUID.
        if document.attr(modop, "Type").as_deref() != Some("Replace")
            || document.find_path(modop, &["Asset", "ModTool"]).is_some()
            || !guids.insert(guid.into_owned())
        {
            mods.push(modop);
        }
    }
    for modop in mods {
        let _ = document.remove(modop);
    }
}

// ---------------------------------------------------------------------------
// Synchronous loader
// ---------------------------------------------------------------------------

/// The collection as read last. It is large and does not change after
/// start-up, so the next editor gets a copy instead of parsing it again.
static COLLECTION: Mutex<Option<(FileStamp, LoadedCatalog)>> = Mutex::new(None);

/// Read, parse and index `collection.xml` or a raw `assets.xml`.
pub fn load_assets_file(
    path: &Path,
    progress: &mut dyn FnMut(LoadProgress),
) -> Result<LoadedCatalog, LoadError> {
    let started = Instant::now();
    let mut loaded = match t_all_of(path) {
        Some(folder) => load_collection(path, folder, progress)?,
        None => {
            let document = read_document(path, progress)?;
            LoadedCatalog::from_document(path.to_path_buf(), document)
        }
    };
    if loaded.catalog.assets.is_empty() {
        let root = loaded.document.root_element();
        let name = root.and_then(|root| loaded.document.name(root));
        if name != Some("AssetList") {
            return Err(LoadError::InvalidDocument {
                path: path.to_path_buf(),
                reason: format!("root element is <{}>, no assets found", name.unwrap_or("")),
            });
        }
    }
    loaded.load_duration = started.elapsed();
    Ok(loaded)
}

fn load_collection(
    path: &Path,
    folder: PathBuf,
    progress: &mut dyn FnMut(LoadProgress),
) -> Result<LoadedCatalog, LoadError> {
    let current = fs::metadata(path)
        .map(|data| stamp(&data))
        .map_err(|source| read_error(path, source))?;
    // Held while parsing: a second loader waits instead of parsing as well.
    let mut cache = COLLECTION.lock().unwrap_or_else(PoisonError::into_inner);
    let mut loaded = match &*cache {
        Some((stamp, loaded)) if *stamp == current && loaded.path == path => loaded.clone(),
        _ => {
            *cache = None;
            let mut document = read_document(path, progress)?;
            remove_mod_entries(&mut document);
            let mut loaded = LoadedCatalog::from_document(path.to_path_buf(), document);
            loaded.mod_folder = Some(folder);
            *cache = Some((current, loaded.clone()));
            loaded
        }
    };
    drop(cache);
    loaded.refresh_mods();
    Ok(loaded)
}

fn read_document(
    path: &Path,
    progress: &mut dyn FnMut(LoadProgress),
) -> Result<Document, LoadError> {
    let mut report = |stage| progress(LoadProgress { stage });
    report(LoadStage::Reading);
    if path.is_dir() {
        return Err(LoadError::NotAFile {
            path: path.to_path_buf(),
        });
    }
    let bytes = fs::read(path).map_err(|source| read_error(path, source))?;
    report(LoadStage::Parsing);
    let options = ParseOptions::tolerant().with_limits(ParseLimits {
        max_nodes: MAX_DOM_NODES,
        ..ParseLimits::default()
    });
    let document =
        Document::parse_bytes_with(&bytes, &options).map_err(|source| LoadError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
    report(LoadStage::Cataloging);
    Ok(document)
}

fn read_error(path: &Path, source: io::Error) -> LoadError {
    let path = path.to_path_buf();
    if source.kind() == io::ErrorKind::NotFound {
        LoadError::NotFound { path }
    } else {
        LoadError::Read { path, source }
    }
}

// ---------------------------------------------------------------------------
// LOADOBJECT
// ---------------------------------------------------------------------------

/// Where [`load_object`] opens an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadTarget {
    /// Record for the running editor to load.
    Here(usize),
    /// Another editor, which finds the GUID when it opens.
    Editor(EditorKind),
    /// Unknown object, or no editor for its template: nothing happens.
    Nowhere,
}

/// `LOADOBJECT` (72105): find the editor for an object and drop the input saved
/// for that editor.
pub(crate) fn load_object(
    mut loaded: Option<&mut LoadedCatalog>,
    resources: &Resources,
    workspace: &QuickSaveWorkspace,
    guid: &str,
    current: EditorKind,
) -> LoadTarget {
    let guid = guid.trim();
    if let Some(loaded) = loaded.as_deref_mut() {
        loaded.refresh_mods();
    }
    let loaded = loaded.as_deref();
    let template = app::template_for_guid(loaded, resources.editor_files.as_deref(), guid);
    let Some(kind) = template.and_then(|template| app::template_editor_kind(&template)) else {
        return LoadTarget::Nowhere;
    };
    if let Some(quick) = quick_files::quick_kind_for_editor(kind) {
        let _ = quick_files::clear_quick_kind(workspace, quick);
    }
    if kind != current {
        app::request_load_guid(guid);
        return LoadTarget::Editor(kind);
    }
    loaded
        .and_then(|loaded| loaded.find_object(guid))
        .map_or(LoadTarget::Nowhere, LoadTarget::Here)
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

    fn asset(guid: &str, name: &str, extra: &str) -> String {
        format!(
            "<Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID>\
             <Name>{name}</Name></Standard></Values>{extra}</Asset>"
        )
    }

    fn name_of(loaded: &LoadedCatalog, record: usize) -> String {
        let node = loaded.index.nodes[record];
        loaded
            .document
            .path_text(node, &["Values", "Standard", "Name"])
            .unwrap()
            .into_owned()
    }

    #[test]
    fn collection_gives_game_objects_and_the_current_mod_files() {
        let home = tempfile::tempdir().unwrap();
        let t_all = home.path().join("EditorFiles/_tAll");
        fs::create_dir_all(&t_all).unwrap();
        fs::create_dir(home.path().join("bin")).unwrap();
        let collection = home.path().join("bin").join(COLLECTION_FILE);
        let replace = |guid: &str, body: &str| {
            format!("<ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\">{body}</ModOp>")
        };
        let mod_file = |guid: &str, name: &str| {
            let body = asset(guid, name, "<ModTool/>");
            format!("<ModOps><ModOp GUID=\"9\" Type=\"addNextSibling\">{body}</ModOp></ModOps>")
        };
        fs::write(
            &collection,
            format!(
                "<ModOps>{}{}{}</ModOps>",
                replace("10", &asset("10", "Cotton", "")),
                replace("10", &asset("10", "Old mod", "<ModTool/>")),
                replace("1400000009", &asset("1400000009", "Deleted", "<ModTool/>")),
            ),
        )
        .unwrap();
        fs::write(t_all.join("10 [Cotton_MOD].xml"), mod_file("10", "Mine")).unwrap();
        let mut loaded = load_assets_file(&collection, &mut |_| {}).unwrap();

        let game = loaded.record_of("10", false).unwrap();
        let modded = loaded.record_of("10", true).unwrap();
        assert_eq!(name_of(&loaded, game), "Cotton");
        assert_eq!(name_of(&loaded, modded), "Mine");
        assert!(loaded.is_mod_record(modded) && !loaded.is_mod_record(game));
        assert_eq!(loaded.record_of("1400000009", true), None);

        // A saved mod can be opened at once, a changed one shows its new values.
        let own = t_all.join("1400000000 [Own_MOD].xml");
        fs::write(&own, mod_file("1400000000", "Own")).unwrap();
        loaded.refresh_mods();
        let record = loaded.record_of("1400000000", false).unwrap();
        assert_eq!(name_of(&loaded, record), "Own");
        fs::write(&own, mod_file("1400000000", "Own again")).unwrap();
        loaded.refresh_mods();
        let record = loaded.record_of("1400000000", false).unwrap();
        assert_eq!(name_of(&loaded, record), "Own again");

        // The next editor works on the cached copy plus the current files.
        fs::remove_file(&own).unwrap();
        let next = load_assets_file(&collection, &mut |_| panic!("parsed again")).unwrap();
        assert_eq!(next.record_of("1400000000", false), None);
        loaded.refresh_mods();
        assert_eq!(loaded.record_of("1400000000", false), None);
    }

    #[test]
    fn loading_an_object_again_drops_what_a_save_changed() {
        let xml = format!(
            "<AssetList><Assets>{}</Assets></AssetList>",
            asset("10", "Cotton", "")
        );
        let document = Document::parse(&xml).unwrap();
        let mut loaded = LoadedCatalog::from_document(PathBuf::new(), document);
        for _ in 0..2 {
            loaded.restore_record(0);
            assert_eq!(name_of(&loaded, 0), "Cotton");
            let node = loaded
                .document
                .find_path(loaded.index.nodes[0], &["Values", "Standard", "Name"])
                .unwrap();
            loaded.document.set_text_content(node, "Edited").unwrap();
            assert_eq!(name_of(&loaded, 0), "Edited");
        }
    }
}
