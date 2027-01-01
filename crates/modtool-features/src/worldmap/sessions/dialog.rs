//! The window \"New session\": layouts, preview and random names.

use super::*;

/// The map layout names offered by `NEWSESSIONFILL` (source 77867–77878):
/// every `*.a7tinfo` in `res/Sessions/<Region>` whose stem is not the region's
/// own `<Region>.a7tinfo`, in the order Windows keeps the folder. A missing
/// region folder yields an empty list.
pub fn new_session_fill(
    layout: &WorldMapLayout,
    region: SessionRegion,
) -> Result<Vec<String>, WorldMapError> {
    let dir = layout.res_sessions_dir().join(region.dir_name());
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut layouts = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|source| io_error(&dir, source))? {
        let entry = entry.map_err(|source| io_error(&dir, source))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let Some(stem) = lower.strip_suffix(".a7tinfo") else {
            continue;
        };
        if stem == region.dir_name().to_ascii_lowercase() {
            continue;
        }
        // Preserve the original file stem's case for the list label.
        let original_stem = &name[..name.len() - ".a7tinfo".len()];
        layouts.push(original_stem.to_owned());
    }
    layouts.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
    Ok(layouts)
}

/// File paths of one selectable layout (`GETSESSIONNAME` preview + the files
/// `CREATESESSION` copies).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutPreview {
    /// Region of the layout.
    pub region: SessionRegion,
    /// Layout stem, or `None` for the region's default layout.
    pub layout: Option<String>,
    /// Preview PNG (`<layout>.png`; may not exist for some layouts).
    pub png: PathBuf,
    /// `a7t` map file.
    pub a7t: PathBuf,
    /// `a7te` editor header.
    pub a7te: PathBuf,
    /// `a7tinfo` template info.
    pub a7tinfo: PathBuf,
}

/// Build the source paths for a region layout. `layout = None` selects the
/// default `<Region>.*` files; `Some(stem)` selects `<stem>.*`.
pub fn layout_preview(
    layout: &WorldMapLayout,
    region: SessionRegion,
    layout_name: Option<&str>,
) -> Result<LayoutPreview, WorldMapError> {
    let stem = match layout_name {
        Some(name) => {
            validate_layout_name(name)?;
            name.to_owned()
        }
        None => region.dir_name().to_owned(),
    };
    let dir = layout.res_sessions_dir().join(region.dir_name());
    Ok(LayoutPreview {
        region,
        layout: layout_name.map(str::to_owned),
        png: dir.join(format!("{stem}.png")),
        a7t: map_file(&dir, region, &stem, "a7t"),
        a7te: map_file(&dir, region, &stem, "a7te"),
        a7tinfo: dir.join(format!("{stem}.a7tinfo")),
    })
}

/// The map of a layout: its own, or the region's where it has none.
///
/// The original copies the files of the chosen layout over the region's
/// (78086-78088) and builds the session from the region's (77557-77559). A copy
/// that finds no file leaves the region's map in place, so such a layout gets
/// that one. The download holds the Arctic layout "Drönland" so: its map and
/// header lie there under a damaged name, and they are the same files as the
/// region's. The port writes nothing into `res`, so it takes the region's map
/// itself.
fn map_file(dir: &Path, region: SessionRegion, stem: &str, extension: &str) -> PathBuf {
    let own = dir.join(format!("{stem}.{extension}"));
    let regions = dir.join(format!("{}.{extension}", region.dir_name()));
    if !own.is_file() && regions.is_file() {
        regions
    } else {
        own
    }
}

pub(in crate::worldmap) fn validate_layout_name(name: &str) -> Result<(), WorldMapError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('\0')
    {
        return Err(WorldMapError::Invalid(format!(
            "invalid session layout name: {name:?}"
        )));
    }
    Ok(())
}

/// `names.txt` plus the default name, used by `GETSESSIONNAME`'s random-name
/// chooser (source 43066–43071).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionNameCatalog {
    /// Candidate names (`"Pogobuckel's Paradise"` first, then non-empty lines
    /// of `res/Sessions/names.txt`).
    pub names: Vec<String>,
}

impl SessionNameCatalog {
    /// Load the catalog from `res/Sessions/names.txt`; a missing file leaves
    /// only [`DEFAULT_SESSION_NAME`], mirroring the startup code.
    pub fn load(layout: &WorldMapLayout) -> Self {
        let mut names = vec![DEFAULT_SESSION_NAME.to_owned()];
        if let Ok(text) = fs::read_to_string(layout.session_names_file()) {
            for line in text.lines() {
                let name = line.trim_end_matches('\r');
                if !name.is_empty() {
                    names.push(name.to_owned());
                }
            }
        }
        Self { names }
    }

    /// Pick an unused name using [`random_session_name`].
    pub fn suggest(&self, existing: &[String], seed: u64) -> String {
        random_session_name(&self.names, existing, seed)
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

/// Random unused session name, matching `GETSESSIONNAME`'s retry loop
/// (source 77995–78013): pick a random entry from `names`, retry while it is
/// already used by an existing session, give up after a bounded number of
/// attempts (the original gave up after one second).
///
/// `seed` makes the choice reproducible for tests; the GUI passes a changing
/// seed (for example the current time). An empty candidate list returns `""`.
pub fn random_session_name(names: &[String], existing: &[String], seed: u64) -> String {
    if names.is_empty() {
        return String::new();
    }
    let used: BTreeSet<&str> = existing.iter().map(String::as_str).collect();
    let mut state = if seed == 0 {
        0x5EED_1234_ABCD_9876
    } else {
        seed
    };
    let attempts = names.len().saturating_mul(3).max(16);
    for _ in 0..attempts {
        let index = (splitmix64(&mut state) % names.len() as u64) as usize;
        let candidate = &names[index];
        if !used.contains(candidate.as_str()) {
            return candidate.clone();
        }
    }
    String::new()
}

/// `GETSESSIONNAME` defaults and current dialog state (source 77987–78155).
///
/// The GUI dialog owns the input boxes and preview images; this struct holds
/// the name, region, layout list, trader checkboxes and key-binding shortcut.
/// It never copies layout files over `res/` (see deviation 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSessionDialog {
    /// Dialog caption/info text (`$INFO`).
    pub info: String,
    /// Current name input (`$INPUT`).
    pub name: String,
    /// Selected region radio (`$RETARR[1]`).
    pub region: SessionRegion,
    /// Six trader checkboxes (`$TRADER[0..6]`).
    pub traders: [bool; 6],
    /// Keyboard shortcut input (`$DEFAULTKEY`, default "Keypad 7").
    pub keyboard_shortcut: String,
    /// Layout rows from `NEWSESSIONFILL` for `region`.
    pub layouts: Vec<String>,
    /// Selected layout stem, when the user clicked one.
    pub selected_layout: Option<String>,
}

impl NewSessionDialog {
    /// Create the dialog model.
    ///
    /// When `name` is empty, a random unused name is chosen from `catalog`
    /// avoiding `existing_names`. `seed` feeds [`random_session_name`].
    /// `default_region` is the initial radio (`$DEFREGION` 0–3).
    pub fn new(
        layout: &WorldMapLayout,
        catalog: &SessionNameCatalog,
        info: impl Into<String>,
        name: &str,
        default_region: SessionRegion,
        existing_names: &[String],
        seed: u64,
    ) -> Result<Self, WorldMapError> {
        let name = if name.is_empty() {
            catalog.suggest(existing_names, seed)
        } else {
            name.to_owned()
        };
        let layouts = new_session_fill(layout, default_region)?;
        Ok(Self {
            info: info.into(),
            name,
            region: default_region,
            traders: [false; 6],
            keyboard_shortcut: DEFAULT_SESSION_KEY.to_owned(),
            layouts,
            selected_layout: None,
        })
    }

    /// Radio click: switch the region and refresh the layout list
    /// (`NEWSESSIONFILL`), without changing the name.
    pub fn set_region(
        &mut self,
        layout: &WorldMapLayout,
        region: SessionRegion,
    ) -> Result<(), WorldMapError> {
        self.region = region;
        self.layouts = new_session_fill(layout, region)?;
        self.selected_layout = None;
        Ok(())
    }

    /// Layout-list click: set the name input to the layout stem, remember the
    /// selection and return the preview/source paths.
    pub fn choose_layout(
        &mut self,
        layout: &WorldMapLayout,
        layout_name: &str,
    ) -> Result<LayoutPreview, WorldMapError> {
        validate_layout_name(layout_name)?;
        if !self
            .layouts
            .iter()
            .any(|candidate| candidate == layout_name)
        {
            return Err(WorldMapError::Invalid(format!(
                "layout {layout_name:?} is not offered for region {}",
                self.region.dir_name()
            )));
        }
        self.name = layout_name.to_owned();
        self.selected_layout = Some(layout_name.to_owned());
        layout_preview(layout, self.region, Some(layout_name))
    }

    /// Random-name button (`$RANDNAME`): choose another unused name and update
    /// the name input.
    pub fn randomize(&mut self, catalog: &SessionNameCatalog, existing: &[String], seed: u64) {
        let candidate = catalog.suggest(existing, seed);
        if !candidate.is_empty() {
            self.name = candidate;
        }
    }

    /// Convert the dialog values to the `GETSESSIONNAME` return array
    /// (`[name, region, trader flags..., key]`).
    pub fn selection(&self) -> NewSessionSelection {
        NewSessionSelection {
            name: self.name.trim().to_owned(),
            region: self.region,
            traders: self.traders,
            keyboard_shortcut: self.keyboard_shortcut.trim().to_owned(),
            layout: self.selected_layout.clone(),
        }
    }

    /// Validate the name before creating (non-blank, at least one alphanumeric
    /// character after `CLEANSTRING`).
    pub fn validate_name(&self) -> Result<String, WorldMapError> {
        validate_session_name(&self.name)
    }
}

/// The validated values returned by `GETSESSIONNAME` (`$RETARR`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSessionSelection {
    /// `$RETARR[0]`: display name (must be non-empty to create).
    pub name: String,
    /// `$RETARR[1]`: region (`"Moderate"`, `"Colony01"`, `"Arctic"`,
    /// `"Africa"`).
    pub region: SessionRegion,
    /// `$RETARR[2..8]`: trader checkboxes.
    pub traders: [bool; 6],
    /// `$RETARR[8]`: key-binding default key.
    pub keyboard_shortcut: String,
    /// Chosen layout stem (fix: passed directly to `CREATESESSION` instead of
    /// copying over `res/Sessions/<Region>/<Region>.*`).
    pub layout: Option<String>,
}

/// Validate a session display name and return its `CLEANSTRING` clean name.
///
/// Rejects blank names and names whose clean form has no ASCII alphanumeric
/// character (the original allowed `"???"` or `"   "`, producing `_`/`___`
/// folders that collide).
pub fn validate_session_name(name: &str) -> Result<String, WorldMapError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(WorldMapError::Invalid(
            "session name must not be empty".to_owned(),
        ));
    }
    let clean = clean_string(trimmed);
    if clean.is_empty() || !clean.bytes().any(|byte| byte.is_ascii_alphanumeric()) {
        return Err(WorldMapError::Invalid(format!(
            "session name {name:?} has no usable characters after CLEANSTRING"
        )));
    }
    Ok(clean)
}
