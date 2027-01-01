//! `IMPORTTRIGGERS` and the search in the asset pools (`FINDINASSETPOOL`).

use super::*;

/// Legacy `$TRIGGERINFO` result of `IMPORTTRIGGERS` for population triggers:
/// `[G_TRIGGER_TYPE_POPULATION, G_TRIGGER_ACTION_UNHIDE|UNLOCK, amount,
/// population GUID]` (lines 63502–63516).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedTriggerInfo {
    /// `$G_TRIGGER_TYPE_POPULATION` (always [`TriggerMode::Population`] here).
    pub trigger_type: TriggerMode,
    /// `$G_TRIGGER_ACTION_UNHIDE` (5) for role `Unhide`, `…_UNLOCK` (4) for
    /// role `Unlock`.
    pub action_code: u8,
    /// `CounterAmount`.
    pub amount: u32,
    /// `Context` population GUID.
    pub population_guid: Guid,
}

/// Result of `IMPORTTRIGGERS` (lines 63483–63519) for one trigger definition
/// file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerImport {
    /// Role passed to the import: `Unlock` = legacy mode 0 (sets both sides),
    /// `Unhide` = legacy mode 1 (sets the unhide side only).
    pub role: TriggerRole,
    /// Trigger definition file that was imported.
    pub file: PathBuf,
    /// `Standard/GUID` of the first trigger asset in the file, when present.
    pub trigger_guid: Option<Guid>,
    /// Effective template of the first condition.
    pub template: Option<String>,
    /// State update; `None` when the file has no population condition.
    pub update: Option<TriggerStateUpdate>,
    /// Legacy four-field population info, when applicable.
    pub info: Option<ImportedTriggerInfo>,
}

impl TriggerImport {
    /// Apply the imported state update onto the current state.
    pub fn apply_to(&self, state: &mut TriggerState) {
        if let Some(update) = &self.update {
            update.apply_to(state);
        }
    }
}

pub(super) fn import_from_read(
    read: &TriggerFileRead,
    path: &Path,
    role: TriggerRole,
) -> TriggerImport {
    let base = TriggerImport {
        role,
        file: path.to_path_buf(),
        trigger_guid: read.trigger_guid,
        template: read.template.clone(),
        update: None,
        info: None,
    };
    let Some(update) = &read.update else {
        return base;
    };
    let Some(mode) = update.mode else {
        return base;
    };
    if mode != TriggerMode::Population {
        return base;
    }
    let mut imported = TriggerStateUpdate {
        mode: Some(mode),
        ..TriggerStateUpdate::default()
    };
    let mut info = None;
    let target = update.unhide_population;
    if let (Some(population_guid), Some(amount)) = (target.guid, target.amount) {
        imported.unhide_population = target;
        if role == TriggerRole::Unlock {
            imported.unlock_population = target;
        }
        info = Some(ImportedTriggerInfo {
            trigger_type: TriggerMode::Population,
            action_code: role.cache_action_code(),
            amount,
            population_guid,
        });
    }
    TriggerImport {
        update: Some(imported),
        info,
        ..base
    }
}

/// `IMPORTTRIGGERS` (lines 63483–63519) for an explicit trigger definition
/// file.
///
/// Only a population condition (`ConditionPlayerCounter`) changes the editor:
/// it chooses the radio button, and with both values it fills the targets.
/// `Unlock` (mode 0) sets both sides, `Unhide` (mode 1) the unhide side. For
/// every other condition `update` is `None`.
pub fn import_trigger_file(path: &Path, role: TriggerRole) -> Result<TriggerImport, TriggerError> {
    let read = read_trigger_state_file(path)?;
    Ok(import_from_read(&read, path, role))
}

// ---------------------------------------------------------------------------
// FINDINASSETPOOL
// ---------------------------------------------------------------------------

/// Which legacy asset-pool list `FINDINASSETPOOL` uses (line 63135–63139).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetPoolScope {
    /// `_lAssets` (buildings, ships, public buildings, …).
    Default,
    /// `_lAssets_Items` (`$APPMODE_ITEM`).
    Items,
}

impl AssetPoolScope {
    /// Directory name under `EditorFiles`.
    pub const fn directory(self) -> &'static str {
        match self {
            Self::Default => "_lAssets",
            Self::Items => "_lAssets_Items",
        }
    }
}

/// One asset-pool asset and the GUIDs it lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPoolEntry {
    /// Pool asset GUID (legacy: `IDFROMFILENAME` of the pool file; retail
    /// document: `Standard/GUID`).
    pub id: Guid,
    /// `Standard/Name` when the source asset has one.
    pub name: Option<String>,
    /// Legacy `xml.list` filename, when loaded from a legacy cache.
    pub source_file: Option<String>,
    /// Assets listed in `AssetPool/AssetList/Item/Asset`.
    pub members: Vec<Guid>,
}

/// Result of `FINDINASSETPOOL($GUID, …)`: the requested GUID first (in
/// [`reachable_guids`](Self::reachable_guids)) followed by the pool IDs that
/// contain it, in list/document order, deduplicated like `_ARRAYADDNEW`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPoolMatches {
    /// GUID that was searched for.
    pub requested: Guid,
    /// IDs of pools whose `AssetList` contains [`requested`](Self::requested).
    pub pool_ids: Vec<Guid>,
}

impl AssetPoolMatches {
    /// The legacy return array: `[requested, pool…]`, deduplicated.
    pub fn reachable_guids(&self) -> Vec<Guid> {
        let mut guids = vec![self.requested];
        for pool in &self.pool_ids {
            if !guids.contains(pool) {
                guids.push(*pool);
            }
        }
        guids
    }
}

/// In-memory asset-pool index replacing the legacy `_lAssets/xml.List` +
/// `_tAll` + MSXML scan (`FINDINASSETPOOL`, lines 63131–63159).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPoolIndex {
    pools: Vec<AssetPoolEntry>,
    warnings: Vec<String>,
}

impl AssetPoolIndex {
    /// Load the index from an `assets.xml`-style document (the new engine
    /// equivalent of scanning every `_tAll` pool file): every asset with
    /// `Values/AssetPool/AssetList/Item/Asset` becomes a pool, keyed by its
    /// `Standard/GUID`. Non-numeric members are skipped with a warning.
    pub fn from_document(document: &Document) -> Self {
        let mut index = Self::default();
        for asset in asset_definition_nodes(document) {
            let Some(pool_node) = document.find_path(asset, &["Values", "AssetPool"]) else {
                continue;
            };
            let name = value_at_path(document, asset, &["Values", "Standard", "Name"]);
            let Some(id) = guid_text_at(document, asset, &["Values", "Standard", "GUID"]) else {
                index.warnings.push(format!(
                    "asset pool {:?} without a valid Standard/GUID skipped",
                    name.as_deref().unwrap_or("(unnamed)")
                ));
                continue;
            };
            let members = collect_pool_members(document, pool_node, &mut index.warnings);
            index.pools.push(AssetPoolEntry {
                id,
                name,
                source_file: None,
                members,
            });
        }
        index
    }

    /// Load the index from the legacy `EditorFiles` cache layout:
    /// `<root>/<_lAssets|_lAssets_Items>/xml.list` names files under
    /// `<root>/_tAll/`; each pool file's `Values/AssetPool/AssetList/Item/Asset`
    /// values are indexed under `IDFROMFILENAME` (first space-separated token).
    ///
    /// A missing list file is [`TriggerError::MissingFile`]; individual
    /// unreadable/malformed pool files are skipped with a warning, like the
    /// legacy `_XMLGETVALUEFILE` failure path.
    pub fn from_legacy_cache(
        editor_files_root: &Path,
        scope: AssetPoolScope,
    ) -> Result<Self, TriggerError> {
        Self::from_legacy_cache_with(editor_files_root, scope, &mut |_, _| {})
    }

    /// Like [`Self::from_legacy_cache`]; `progress` gets the percentage and
    /// the name of a file (`FINDINASSETPOOL` 63144–63146 calls `_PROGRESSSET`), unless all are known.
    pub fn from_legacy_cache_with(
        editor_files_root: &Path,
        scope: AssetPoolScope,
        progress: &mut dyn FnMut(usize, &str),
    ) -> Result<Self, TriggerError> {
        let directory = editor_files_root.join(scope.directory());
        let list_path = find_cache_list(&directory)?;
        let list_bytes = fs::read(&list_path).map_err(|source| TriggerError::Read {
            path: list_path.clone(),
            source,
        })?;
        let list_text = modtool_core::autoit::decode_text(&list_bytes);
        let all_dir = editor_files_root.join("_tAll");
        let mut index = Self::default();
        let mut files = Vec::new();
        for line in list_text.lines() {
            // Some lists hold the names as they stand in XML.
            let name = line.trim().replace("&amp;", "&");
            if name.is_empty() {
                continue;
            }
            if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
                index
                    .warnings
                    .push(format!("unsafe asset-pool filename {name:?} skipped"));
                continue;
            }
            match name.split(' ').next().and_then(parse_guid_text) {
                Some(id) => files.push((id, name)),
                None => index.warnings.push(format!(
                    "asset-pool file {name:?} has no numeric IDFROMFILENAME prefix; skipped"
                )),
            }
        }
        let paths: Vec<_> = files.iter().map(|(_, name)| all_dir.join(name)).collect();
        let count = files.len().max(1);
        let status = |done: usize| {
            let name = files.get(done).or(files.last());
            progress(100 * done / count, name.map_or("", |(_, name)| name));
        };
        let pools = POOL_FILES.get(&paths, status, read_pool_file);
        for ((id, name), pool) in files.iter().zip(pools) {
            match pool {
                Ok(pool) => {
                    index.warnings.extend(pool.warnings.iter().cloned());
                    index.pools.push(AssetPoolEntry {
                        id: *id,
                        name: pool.name.clone(),
                        source_file: Some(name.clone()),
                        members: pool.members.clone(),
                    });
                }
                Err(error) => index.warnings.push(error),
            }
        }
        Ok(index)
    }

    /// Pools in scan order.
    pub fn pools(&self) -> &[AssetPoolEntry] {
        &self.pools
    }

    /// Diagnostics collected while loading the index.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// `FINDINASSETPOOL` (lines 63131–63159): all pools whose `AssetList`
    /// contains `guid`, in scan order. The caller can prepend the requested
    /// GUID via [`AssetPoolMatches::reachable_guids`].
    pub fn find_in_asset_pool(&self, guid: Guid) -> AssetPoolMatches {
        let mut pool_ids: Vec<Guid> = Vec::new();
        for pool in &self.pools {
            if pool.members.contains(&guid) && !pool_ids.contains(&pool.id) {
                pool_ids.push(pool.id);
            }
        }
        AssetPoolMatches {
            requested: guid,
            pool_ids,
        }
    }
}

static POOL_FILES: KeptFiles<PoolFile> = KeptFiles::new();

/// An asset-pool file of `_tAll`.
struct PoolFile {
    name: Option<String>,
    members: Vec<Guid>,
    warnings: Vec<String>,
}

fn read_pool_file(path: &Path) -> Result<PoolFile, String> {
    let source = path.display().to_string();
    let bytes = fs::read(path)
        .map_err(|error| format!("asset-pool file {source} could not be read: {error}"))?;
    let document = parse_well_formed_bytes(&bytes, &source)
        .map_err(|error| format!("asset-pool file {source} skipped: {error}"))?;
    let (mut members, mut warnings) = (Vec::new(), Vec::new());
    for node in all_element_nodes(&document) {
        if document.name(node) == Some("AssetPool") {
            members.extend(collect_pool_members(&document, node, &mut warnings));
        }
    }
    Ok(PoolFile {
        name: first_standard_name(&document),
        members,
        warnings,
    })
}

/// Reads the files of [`TriggerCacheStore::find_triggers`] before they are
/// needed.
pub fn read_ahead(editor_files_root: &Path) {
    for scope in [AssetPoolScope::Default, AssetPoolScope::Items] {
        let _ = AssetPoolIndex::from_legacy_cache(editor_files_root, scope);
    }
    if let Ok(files) = TriggerCacheStore::new(editor_files_root).trigger_definition_files() {
        read_trigger_files(&files);
    }
}

/// `collect_pool_members` for an `<AssetPool>` node: its
/// `AssetList/Item/Asset` values.
pub(super) fn collect_pool_members(
    document: &Document,
    pool_node: NodeId,
    warnings: &mut Vec<String>,
) -> Vec<Guid> {
    let mut members = Vec::new();
    let Some(asset_list) = document.child(pool_node, "AssetList") else {
        return members;
    };
    for item in document.children_named(asset_list, "Item") {
        for asset in document.children_named(item, "Asset") {
            if let Some(text) = document.text_content(asset) {
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                match parse_guid_text(text) {
                    Some(guid) => members.push(guid),
                    None => warnings.push(format!(
                        "asset-pool member {text:?} is not a numeric GUID; skipped"
                    )),
                }
            }
        }
    }
    members
}

pub(super) fn first_standard_name(document: &Document) -> Option<String> {
    for node in all_element_nodes(document) {
        if document.name(node) == Some("Asset")
            && let Some(name) = value_at_path(document, node, &["Values", "Standard", "Name"])
        {
            return Some(name);
        }
    }
    None
}

/// Locate `<directory>/xml.list`, tolerating `xml.List` and any case on
/// case-sensitive filesystems.
pub(super) fn find_cache_list(directory: &Path) -> Result<PathBuf, TriggerError> {
    let direct = directory.join("xml.list");
    if direct.is_file() {
        return Ok(direct);
    }
    let alternate = directory.join("xml.List");
    if alternate.is_file() {
        return Ok(alternate);
    }
    let entries = fs::read_dir(directory).map_err(|source| TriggerError::Read {
        path: directory.to_path_buf(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| TriggerError::Read {
            path: directory.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.is_file()
            && entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("xml.list")
        {
            return Ok(path);
        }
    }
    Err(TriggerError::MissingFile(directory.join("xml.list")))
}
