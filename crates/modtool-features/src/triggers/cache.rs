//! The files in `_tTriggers` (`SAVETRIGGERS`) and `FINDTRIGGERS`.

use super::*;

/// Trigger definition file discovered by `FINDTRIGGERS`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerDefinitionFile {
    /// Path of the definition file under `EditorFiles/Trigger`.
    pub path: PathBuf,
    /// `IDFROMFILENAME` (first space-separated token of the file name), when
    /// it is numeric.
    pub trigger_id: Option<Guid>,
    /// `Standard/GUID` of the first `Template=Trigger` asset.
    pub trigger_guid: Option<Guid>,
    /// `Standard/Name` of the first `Template=Trigger` asset.
    pub name: Option<String>,
}

/// A trigger definition file that was skipped during the search (read/parse
/// failure), reported instead of being silently ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerSearchProblem {
    /// File that failed.
    pub path: PathBuf,
    /// Human-readable error.
    pub message: String,
}

/// Result of searching `EditorFiles/Trigger` for triggers that unlock or
/// unhide an asset (`FINDTRIGGERS`, lines 63396–63443).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerSearch {
    /// Asset GUID that was searched for.
    pub requested_guid: Guid,
    /// Legacy `$RET` array: requested GUID + pool IDs containing it.
    pub reachable_guids: Vec<Guid>,
    /// Trigger definitions that unlock the asset (or a pool containing it).
    pub unlock: Vec<TriggerDefinitionFile>,
    /// Trigger definitions that unhide the asset (or a pool containing it).
    pub unhide: Vec<TriggerDefinitionFile>,
    /// Files skipped because they could not be read or parsed.
    pub skipped: Vec<TriggerSearchProblem>,
    /// Number of `*.xml` files considered (`0` = no trigger definitions).
    pub searched_files: usize,
}

/// Outcome of saving a trigger state cache (`SAVETRIGGERS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerCacheSave {
    /// `$GUID < $G_BASEGUID` with `FORCE = 0`: nothing was written.
    SkippedRetail,
    /// Cache file written atomically.
    Saved {
        /// Destination path.
        path: PathBuf,
    },
}

impl TriggerCacheSave {
    /// Written path, if any.
    pub fn saved_path(&self) -> Option<&Path> {
        match self {
            Self::Saved { path } => Some(path),
            Self::SkippedRetail => None,
        }
    }
}

/// Result of loading a trigger state cache (`FINDTRIGGERS` cache branch,
/// lines 63334–63393).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerCacheRestore {
    /// Restored state. All cached target fields are restored; the mode is
    /// derived from the saved unlock trigger type and target presence, exactly
    /// like the legacy switch, falling back to `AlwaysTrue`.
    pub state: TriggerState,
    /// Diagnostics for missing/corrupt cache fields (the legacy code silently
    /// ignored them).
    pub warnings: Vec<String>,
}

/// Choice resolver for multiple matching trigger definitions, replacing the
/// GUI-only `QUICKCHOICE` dialogs (lines 63446–63469).
///
/// Return `Some(index)` to choose a candidate; `None` or an out-of-range
/// index falls back to the first candidate, matching the legacy
/// cancel/`""` behavior. The unhide choice now receives the unhide candidate
/// list (the 5.5 code passed the unlock list by mistake).
pub trait TriggerChoiceResolver {
    /// Choose among `candidates` for `role` (`Unlock` = unlock trigger list,
    /// `Unhide` = unhide trigger list).
    fn choose(&mut self, role: TriggerRole, candidates: &[TriggerDefinitionFile]) -> Option<usize> {
        let _ = (role, candidates);
        None
    }
}

impl<F> TriggerChoiceResolver for F
where
    F: FnMut(TriggerRole, &[TriggerDefinitionFile]) -> Option<usize>,
{
    fn choose(&mut self, role: TriggerRole, candidates: &[TriggerDefinitionFile]) -> Option<usize> {
        self(role, candidates)
    }
}

/// Default resolver: always picks the first candidate (the legacy fallback
/// when no choice is made).
#[derive(Debug, Clone, Copy, Default)]
pub struct FirstCandidate;

impl TriggerChoiceResolver for FirstCandidate {}

/// Outcome of `FINDTRIGGERS` (lines 63313–63482).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerFindOutcome {
    /// An existing cache was restored; no trigger definitions were scanned
    /// and the cache was not rewritten.
    Cached {
        /// Restored state.
        state: TriggerState,
        /// Diagnostics from cache parsing.
        warnings: Vec<String>,
    },
    /// `EditorFiles/Trigger` contains no `*.xml` files; nothing was found and
    /// no cache was written (the force-delete still happened).
    NoTriggerDefinitions,
    /// Trigger definitions were selected and imported; the state cache was
    /// written with `FORCE = 1`.
    Resolved {
        /// Final state after imports (initial state + unlock import + unhide import).
        state: TriggerState,
        /// Selected unlock trigger, if any.
        unlock: Option<TriggerDefinitionFile>,
        /// Selected unhide trigger, if any.
        unhide: Option<TriggerDefinitionFile>,
        /// Imports in application order (unlock first, then unhide).
        imports: Vec<TriggerImport>,
        /// Cache file that was written.
        cache_path: PathBuf,
        /// Full search result including skipped files.
        search: TriggerSearch,
    },
    /// Trigger definitions exist but none matched (or none produced an
    /// update); the radio is set to `AlwaysTrue` and the cache is written.
    AlwaysTrue {
        /// Final state (`mode` forced to `AlwaysTrue`).
        state: TriggerState,
        /// Cache file that was written.
        cache_path: PathBuf,
        /// Full search result including skipped files.
        search: TriggerSearch,
    },
}

impl TriggerFindOutcome {
    /// Final state for outcomes that produce or restore one.
    pub fn state(&self) -> Option<&TriggerState> {
        match self {
            Self::Cached { state, .. }
            | Self::Resolved { state, .. }
            | Self::AlwaysTrue { state, .. } => Some(state),
            Self::NoTriggerDefinitions => None,
        }
    }

    /// Cache file written/restored, if any.
    pub fn cache_path(&self) -> Option<&Path> {
        match self {
            Self::Resolved { cache_path, .. } | Self::AlwaysTrue { cache_path, .. } => {
                Some(cache_path)
            }
            Self::Cached { .. } | Self::NoTriggerDefinitions => None,
        }
    }
}

pub(super) fn option_guid_text(guid: Option<Guid>) -> String {
    guid.map(|guid| guid.to_string()).unwrap_or_default()
}

pub(super) fn option_amount_text(amount: Option<u32>) -> String {
    amount.map(|amount| amount.to_string()).unwrap_or_default()
}

pub(super) fn trigger_id_from_path(path: &Path) -> Option<Guid> {
    let name = path.file_name()?.to_str()?;
    let prefix = name.split(' ').next()?;
    parse_guid_text(prefix)
}

pub(super) fn is_nonempty_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|metadata| metadata.is_file() && metadata.len() > 0)
        .unwrap_or(false)
}

pub(super) fn read_dir_optional(directory: &Path) -> Result<Vec<(String, PathBuf)>, TriggerError> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(TriggerError::Read {
                path: directory.to_path_buf(),
                source,
            });
        }
    };
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| TriggerError::Read {
            path: directory.to_path_buf(),
            source,
        })?;
        result.push((
            entry.file_name().to_string_lossy().into_owned(),
            entry.path(),
        ));
    }
    result.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(result)
}

pub(super) fn xml_files_in(directory: &Path) -> Result<Vec<PathBuf>, TriggerError> {
    let mut files: Vec<PathBuf> = read_dir_optional(directory)?
        .into_iter()
        .filter(|(name, _)| name.to_ascii_lowercase().ends_with(".xml"))
        .map(|(_, path)| path)
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    Ok(files)
}

pub(super) fn pick_trigger(
    chooser: &mut dyn TriggerChoiceResolver,
    role: TriggerRole,
    candidates: &[TriggerDefinitionFile],
) -> Option<TriggerDefinitionFile> {
    match candidates.len() {
        0 => None,
        1 => Some(candidates[0].clone()),
        _ => {
            let index = match chooser.choose(role, candidates) {
                Some(index) if index < candidates.len() => index,
                _ => 0,
            };
            Some(candidates[index].clone())
        }
    }
}

/// Store for the legacy `EditorFiles` trigger layout:
/// `_tTriggers/<GUID>.xml` state caches, `Trigger/*.xml` definitions,
/// `_tAll/*` fallback definitions and (with [`AssetPoolIndex`]) asset pools.
///
/// `root` is the `EditorFiles` directory; `base_guid` mirrors `$G_BASEGUID`
/// for the `SAVETRIGGERS` retail skip rule; `prefer_mods` mirrors
/// `$G_PREFER_MODS` for `FILENAMEWILD` (`_MOD` variant preference).
#[derive(Debug, Clone)]
pub struct TriggerCacheStore {
    root: PathBuf,
    base_guid: u32,
    prefer_mods: bool,
}

impl TriggerCacheStore {
    /// Create a store rooted at an explicit `EditorFiles` directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            base_guid: modtool_mods::DEFAULT_BASE_GUID,
            prefer_mods: false,
        }
    }

    /// Root directory (`EditorFiles`).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Configure `$G_BASEGUID` (`SAVETRIGGERS` skip threshold).
    pub fn with_base_guid(mut self, base_guid: u32) -> Self {
        self.base_guid = base_guid;
        self
    }

    /// Configure `$G_PREFER_MODS`.
    pub fn with_prefer_mods(mut self, prefer_mods: bool) -> Self {
        self.prefer_mods = prefer_mods;
        self
    }

    /// `$G_PREFER_MODS` value.
    pub fn prefer_mods(&self) -> bool {
        self.prefer_mods
    }

    /// `_tTriggers` directory.
    pub fn cache_dir(&self) -> PathBuf {
        self.root.join(TRIGGER_CACHE_DIR)
    }

    /// `EditorFiles/Trigger` definition directory.
    pub fn definitions_dir(&self) -> PathBuf {
        self.root.join(TRIGGER_DEFINITIONS_DIR)
    }

    /// `_tTriggers/<GUID>.xml` cache path.
    pub fn cache_path(&self, guid: Guid) -> PathBuf {
        self.cache_dir().join(format!("{guid}.xml"))
    }

    /// All `Trigger/*.xml` definition files in deterministic file-name order.
    pub fn trigger_definition_files(&self) -> Result<Vec<PathBuf>, TriggerError> {
        xml_files_in(&self.definitions_dir())
    }

    /// `SAVETRIGGERS` (lines 63261–63312): write the 12-line CRLF cache file
    /// `_tTriggers/<GUID>.xml`.
    ///
    /// * `$GUID < $G_BASEGUID` with `force == false` writes nothing
    ///   ([`TriggerCacheSave::SkippedRetail`]).
    /// * Lines: unhide `[type, 5, pop amount, pop GUID]`, unlock
    ///   `[type, 4, pop amount, pop GUID]`, unhide object `[amount, GUID]`,
    ///   unlock object `[amount, GUID]`. Values are canonical decimal text or
    ///   empty. `type` and action codes always reflect the real mode.
    /// * The `_tTriggers` directory is created when missing and the file is
    ///   written atomically (UTF-8/ASCII, CRLF, no BOM — identical bytes to
    ///   the legacy cache for canonical values).
    pub fn save_state(
        &self,
        guid: Guid,
        state: &TriggerState,
        force: bool,
    ) -> Result<TriggerCacheSave, TriggerError> {
        if guid.value() < self.base_guid && !force {
            return Ok(TriggerCacheSave::SkippedRetail);
        }
        let mode = state.mode.cache_type().to_owned();
        let lines = [
            mode.clone(),
            TRIGGER_ACTION_UNHIDE.to_string(),
            option_amount_text(state.unhide_population.amount),
            option_guid_text(state.unhide_population.guid),
            mode,
            TRIGGER_ACTION_UNLOCK.to_string(),
            option_amount_text(state.unlock_population.amount),
            option_guid_text(state.unlock_population.guid),
            option_amount_text(state.unhide_object.amount),
            option_guid_text(state.unhide_object.guid),
            option_amount_text(state.unlock_object.amount),
            option_guid_text(state.unlock_object.guid),
        ];
        let mut text = String::new();
        for line in &lines {
            text.push_str(line);
            text.push_str("\r\n");
        }
        let path = self.cache_path(guid);
        write_atomic(&path, text.as_bytes())?;
        Ok(TriggerCacheSave::Saved { path })
    }

    /// Load `_tTriggers/<GUID>.xml` (`FINDTRIGGERS` cache branch, lines
    /// 63334–63393). Returns `Ok(None)` when no cache exists.
    ///
    /// The unlock side decides the mode. Only values that fit their saved type
    /// are shown; a missing unhide side gets the unlock values. Malformed
    /// fields produce warnings.
    pub fn load_state(&self, guid: Guid) -> Result<Option<TriggerCacheRestore>, TriggerError> {
        let path = self.cache_path(guid);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(TriggerError::Read { path, source }),
        };
        let bytes = bytes
            .strip_prefix(&[0xEF, 0xBB, 0xBF][..])
            .unwrap_or(&bytes);
        let mut warnings = Vec::new();
        let decoded: Cow<'_, str> = match std::str::from_utf8(bytes) {
            Ok(text) => Cow::Borrowed(text),
            Err(_) => {
                warnings.push(
                    "trigger cache is not valid UTF-8; invalid bytes were replaced".to_owned(),
                );
                Cow::Owned(String::from_utf8_lossy(bytes).into_owned())
            }
        };
        let mut lines: Vec<&str> = decoded
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        if decoded.ends_with('\n') {
            lines.pop();
        }
        if lines.len() < TRIGGER_CACHE_LINE_COUNT {
            warnings.push(format!(
                "trigger cache has {} of {TRIGGER_CACHE_LINE_COUNT} expected lines; missing fields are empty",
                lines.len()
            ));
        } else if lines.len() > TRIGGER_CACHE_LINE_COUNT {
            warnings.push(format!(
                "trigger cache has {} lines; extra lines are ignored",
                lines.len()
            ));
        }
        let field = |index: usize| -> &str { lines.get(index).copied().unwrap_or("").trim() };

        let unhide_type = cache_type_field(field(0), 0, &mut warnings);
        let unlock_type = cache_type_field(field(4), 4, &mut warnings);
        check_cache_action(field(1), 1, TRIGGER_ACTION_UNHIDE, &mut warnings);
        check_cache_action(field(5), 5, TRIGGER_ACTION_UNLOCK, &mut warnings);

        let mut target = |guid: usize, amount: usize| {
            let target = TriggerTarget {
                guid: cache_guid_field(field(guid), guid, &mut warnings),
                amount: cache_amount_field(field(amount), amount, &mut warnings),
            };
            (target.guid.is_some() && target.amount.is_some()).then_some(target)
        };
        let is_population = |mode: Option<TriggerMode>| mode == Some(TriggerMode::Population);
        let is_object = |mode: Option<TriggerMode>| {
            matches!(mode, Some(TriggerMode::Objects | TriggerMode::Unlock))
        };
        let unhide_population = target(3, 2).filter(|_| is_population(unhide_type));
        let unlock_population = target(7, 6).filter(|_| is_population(unlock_type));
        let unhide_object = target(9, 8).filter(|_| is_object(unhide_type));
        let unlock_object = target(11, 10).filter(|_| is_object(unlock_type));

        let mut state = TriggerState::default();
        if let (Some(target), Some(mode)) = (unlock_population.or(unlock_object), unlock_type) {
            state.mode = mode;
            if is_population(unlock_type) {
                state.unlock_population = target;
            } else {
                state.unlock_object = target;
            }
        }
        if let Some(target) = unhide_population.or(unlock_population) {
            state.unhide_population = target;
        } else if let Some(target) = unhide_object.or(unlock_object) {
            state.unhide_object = target;
        }
        Ok(Some(TriggerCacheRestore { state, warnings }))
    }

    /// Resolve `FILENAMEWILD(@ScriptDir & "\\EditorFiles\\Trigger\\" & $GUID)`
    /// (lines 63489–63490): find a trigger definition by numeric ID prefix.
    ///
    /// The lookup scans file names (no glob metacharacters are interpreted, so
    /// a hostile ID cannot widen the match), skips `_MOD].xml` variants unless
    /// only mod variants exist, searches `_tAll/<ID>*` when nothing in
    /// `Trigger/` matches (the second `FileFindFirstFile` of `FILENAMEWILD`),
    /// falls back to `_tAll/<name>` when the selected `Trigger/` file is
    /// missing/empty, and applies `$G_PREFER_MODS` by preferring the
    /// `_MOD].xml` sibling when it exists.
    pub fn find_trigger_definition_file(
        &self,
        trigger_id: &str,
    ) -> Result<Option<PathBuf>, TriggerError> {
        if trigger_id.is_empty() || !trigger_id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(TriggerError::InvalidTriggerId(trigger_id.to_owned()));
        }
        let mut candidates: Vec<(String, PathBuf)> = read_dir_optional(&self.definitions_dir())?
            .into_iter()
            .filter(|(name, _)| name.starts_with(trigger_id))
            .collect();
        let mut from_all = false;
        if candidates.is_empty() {
            from_all = true;
            candidates = read_dir_optional(&self.root.join("_tAll"))?
                .into_iter()
                .filter(|(name, _)| name.starts_with(trigger_id))
                .collect();
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0));
        let Some((file_name, mut chosen)) = candidates
            .iter()
            .find(|(name, _)| !name.contains("_MOD].xml"))
            .or_else(|| candidates.last())
            .cloned()
        else {
            return Ok(None);
        };
        if from_all {
            chosen = self.root.join("_tAll").join(&file_name);
            if !is_nonempty_file(&chosen) {
                return Ok(None);
            }
        } else if !is_nonempty_file(&chosen) {
            // Legacy: an empty/missing Trigger/<name> is retried at
            // _tAll/<name> (FileGetSize = 0 / Not FileExists fallback).
            let candidate = self.root.join("_tAll").join(&file_name);
            if is_nonempty_file(&candidate) {
                chosen = candidate;
            } else {
                return Ok(None);
            }
        }
        if self.prefer_mods
            && let Some(file_name) = chosen.file_name().and_then(|name| name.to_str())
            && file_name.contains("].xml")
        {
            let mod_name = file_name.replace("].xml", "_MOD].xml");
            let mod_path = chosen.with_file_name(mod_name);
            if mod_path.is_file() {
                chosen = mod_path;
            }
        }
        Ok(Some(chosen))
    }

    /// `IMPORTTRIGGERS($GUID, $MODE)` (lines 63483–63519) by numeric ID:
    /// resolve the definition file with
    /// [`find_trigger_definition_file`](Self::find_trigger_definition_file)
    /// and import it. `Ok(None)` when no file matches.
    pub fn import_trigger(
        &self,
        trigger_id: &str,
        role: TriggerRole,
    ) -> Result<Option<TriggerImport>, TriggerError> {
        let Some(path) = self.find_trigger_definition_file(trigger_id)? else {
            return Ok(None);
        };
        import_trigger_file(&path, role).map(Some)
    }

    /// `FINDTRIGGERS` search phase (lines 63396–63443): scan every
    /// `Trigger/*.xml`, match `ActionUnlockAsset` `UnlockAssets`/`UnhideAssets`
    /// entries against the requested GUID and every asset pool containing it.
    ///
    /// The unrelated `ProductionChain` guard and dead `FeatureUnlock` loop are
    /// omitted; malformed definition files are reported in
    /// [`TriggerSearch::skipped`].
    pub fn search_trigger_definitions(
        &self,
        pools: &AssetPoolIndex,
        guid: Guid,
    ) -> Result<TriggerSearch, TriggerError> {
        let reachable = pools.find_in_asset_pool(guid).reachable_guids();
        let files = self.trigger_definition_files()?;
        let mut search = TriggerSearch {
            requested_guid: guid,
            reachable_guids: reachable.clone(),
            unlock: Vec::new(),
            unhide: Vec::new(),
            skipped: Vec::new(),
            searched_files: files.len(),
        };
        for path in files {
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    search.skipped.push(TriggerSearchProblem {
                        path,
                        message: format!("read failed: {error}"),
                    });
                    continue;
                }
            };
            let source = path.display().to_string();
            let document = match parse_well_formed_bytes(&bytes, &source) {
                Ok(document) => document,
                Err(error) => {
                    search.skipped.push(TriggerSearchProblem {
                        path,
                        message: error.to_string(),
                    });
                    continue;
                }
            };
            let assets = collect_trigger_assets(&document);
            if assets.is_empty() {
                continue;
            }
            let mut unlock_targets: Vec<Guid> = Vec::new();
            let mut unhide_targets: Vec<Guid> = Vec::new();
            for asset in &assets {
                for action in &asset.actions {
                    unlock_targets.extend(action.unlock_assets.iter().copied());
                    unhide_targets.extend(action.unhide_assets.iter().copied());
                }
            }
            let matched_unlock = unlock_targets
                .iter()
                .any(|target| reachable.contains(target));
            let matched_unhide = unhide_targets
                .iter()
                .any(|target| reachable.contains(target));
            if !matched_unlock && !matched_unhide {
                continue;
            }
            let first = assets.first();
            let definition = TriggerDefinitionFile {
                trigger_id: trigger_id_from_path(&path),
                trigger_guid: first.and_then(|asset| asset.guid),
                name: first.and_then(|asset| asset.name.clone()),
                path: path.clone(),
            };
            if matched_unlock {
                search.unlock.push(definition.clone());
            }
            if matched_unhide {
                search.unhide.push(definition);
            }
        }
        Ok(search)
    }

    /// `FINDTRIGGERS` (lines 63313–63482): restore a cached state or find,
    /// choose and import trigger definitions, then save the cache.
    ///
    /// Flow:
    /// 1. If `force`, delete any existing cache (`$FORCE > 0`, line 63335).
    /// 2. If a cache exists, restore it and return
    ///    [`TriggerFindOutcome::Cached`].
    /// 3. If `EditorFiles/Trigger` has no XML files, return
    ///    [`TriggerFindOutcome::NoTriggerDefinitions`].
    /// 4. Search definitions; `chooser` resolves several unlock candidates, and
    ///    several unhide candidates when there is at most one to unlock.
    /// 5. Apply the unlock import (mode 0) and then the unhide import (mode 1)
    ///    to a copy of `initial_state`; if nothing matched, set
    ///    `AlwaysTrue` (legacy `HANDLETRIGGERRADIO($CTRIGGERTRUE)`).
    /// 6. Save the resulting state with `force = true` (legacy
    ///    `SAVETRIGGERS($GUID, 1)`).
    ///
    /// Imports use the exact candidate paths rather than re-resolving
    /// `IDFROMFILENAME` through `FILENAMEWILD`, so the `_MOD` preference cannot
    /// substitute a different file than the one that was selected.
    pub fn find_triggers(
        &self,
        pools: &AssetPoolIndex,
        guid: Guid,
        force: bool,
        initial_state: &TriggerState,
        chooser: &mut dyn TriggerChoiceResolver,
    ) -> Result<TriggerFindOutcome, TriggerError> {
        let cache_path = self.cache_path(guid);
        if force {
            match fs::remove_file(&cache_path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(TriggerError::Remove {
                        path: cache_path,
                        source,
                    });
                }
            }
        }
        if let Some(restored) = self.load_state(guid)? {
            return Ok(TriggerFindOutcome::Cached {
                state: restored.state,
                warnings: restored.warnings,
            });
        }
        let search = self.search_trigger_definitions(pools, guid)?;
        if search.searched_files == 0 {
            return Ok(TriggerFindOutcome::NoTriggerDefinitions);
        }
        let unlock_choice = pick_trigger(chooser, TriggerRole::Unlock, &search.unlock);
        // 63440: the trigger chosen from several gives both conditions.
        let unhide_choice = if search.unlock.len() > 1 {
            unlock_choice.clone()
        } else {
            pick_trigger(chooser, TriggerRole::Unhide, &search.unhide)
        };
        let mut state = *initial_state;
        let mut imports = Vec::new();
        if let Some(candidate) = &unlock_choice {
            let import = import_trigger_file(&candidate.path, TriggerRole::Unlock)?;
            import.apply_to(&mut state);
            imports.push(import);
        }
        if let Some(candidate) = &unhide_choice {
            let import = import_trigger_file(&candidate.path, TriggerRole::Unhide)?;
            import.apply_to(&mut state);
            imports.push(import);
        }
        let matched = unlock_choice.is_some() || unhide_choice.is_some();
        if !matched {
            state.mode = TriggerMode::AlwaysTrue;
        }
        let saved_path = match self.save_state(guid, &state, true)? {
            TriggerCacheSave::Saved { path } => path,
            TriggerCacheSave::SkippedRetail => cache_path,
        };
        if matched {
            Ok(TriggerFindOutcome::Resolved {
                state,
                unlock: unlock_choice,
                unhide: unhide_choice,
                imports,
                cache_path: saved_path,
                search,
            })
        } else {
            Ok(TriggerFindOutcome::AlwaysTrue {
                state,
                cache_path: saved_path,
                search,
            })
        }
    }
}

pub(super) fn cache_type_field(
    raw: &str,
    index: usize,
    warnings: &mut Vec<String>,
) -> Option<TriggerMode> {
    if raw.is_empty() {
        return None;
    }
    match raw.parse::<u8>() {
        Ok(value) => match TriggerMode::from_cache_type(value) {
            Some(mode) => Some(mode),
            None => {
                warnings.push(format!(
                    "trigger cache line {} ({}): unknown trigger type {raw:?}; treated as empty",
                    index + 1,
                    CACHE_FIELD_NAMES[index]
                ));
                None
            }
        },
        Err(_) => {
            warnings.push(format!(
                "trigger cache line {} ({}): invalid trigger type {raw:?}; treated as empty",
                index + 1,
                CACHE_FIELD_NAMES[index]
            ));
            None
        }
    }
}

pub(super) fn check_cache_action(
    raw: &str,
    index: usize,
    expected: u8,
    warnings: &mut Vec<String>,
) {
    if raw.is_empty() {
        return;
    }
    match raw.parse::<u8>() {
        Ok(value) if value == expected => {}
        _ => warnings.push(format!(
            "trigger cache line {} ({}): expected action code {expected}, found {raw:?}",
            index + 1,
            CACHE_FIELD_NAMES[index]
        )),
    }
}

pub(super) fn cache_guid_field(
    raw: &str,
    index: usize,
    warnings: &mut Vec<String>,
) -> Option<Guid> {
    if raw.is_empty() {
        return None;
    }
    match parse_guid_text(raw) {
        Some(guid) => Some(guid),
        None => {
            warnings.push(format!(
                "trigger cache line {} ({}): invalid GUID {raw:?}; treated as empty",
                index + 1,
                CACHE_FIELD_NAMES[index]
            ));
            None
        }
    }
}

pub(super) fn cache_amount_field(
    raw: &str,
    index: usize,
    warnings: &mut Vec<String>,
) -> Option<u32> {
    if raw.is_empty() {
        return None;
    }
    match parse_u32_text(raw) {
        Some(amount) => Some(amount),
        None => {
            warnings.push(format!(
                "trigger cache line {} ({}): invalid amount {raw:?}; treated as empty",
                index + 1,
                CACHE_FIELD_NAMES[index]
            ));
            None
        }
    }
}
