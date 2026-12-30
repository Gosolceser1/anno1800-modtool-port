//! Times, qualities and targets.

use super::*;

/// `MINTOSEC(text) * 1000`
fn millis_from_text(text: &str) -> i64 {
    i64::try_from(min_to_sec(text).saturating_mul(1000)).unwrap_or(i64::MAX)
}

/// Normalise a GUI workforce-time text the way `SAVEONERESEARCH($UPDATE = 1)`
/// does: a value without `:` becomes `Int(value) & ":00"`.
pub fn normalize_time_input(text: &str) -> String {
    if text.contains(':') {
        text.to_owned()
    } else {
        format!("{}:00", autoit_int(text))
    }
}

/// A workforce duration: exact milliseconds plus the legacy `m:ss` display.
///
/// Keeping both fixes the legacy data loss where `SECTOMIN` → `MINTOSEC`
/// truncated sub-second values. The display text is always
/// `millis_to_minutes_text(millis)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeValue {
    millis: i64,
    text: String,
}

impl TimeValue {
    /// Build from milliseconds; the display text is derived.
    pub fn from_millis(millis: i64) -> Self {
        Self {
            millis,
            text: ms_to_min_text(u64::try_from(millis).unwrap_or(0)),
        }
    }

    /// Build from a `m:ss` (or minutes-only) text as `MINTOSEC * 1000`.
    pub fn from_text(text: &str) -> Self {
        Self::from_millis(millis_from_text(text))
    }

    /// Exact milliseconds preserved for saving.
    pub fn millis(&self) -> i64 {
        self.millis
    }

    /// Legacy `m:ss` display text (empty for non-positive values).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Apply a GUI time text. If it equals the current display text, the exact
    /// millisecond value is kept (no truncation on unchanged fields); otherwise
    /// the text is parsed through `MINTOSEC`.
    pub fn apply_text(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed == self.text {
            return;
        }
        *self = Self::from_text(trimmed);
    }
}

/// A research quality (`$SQUALITY` index 0–4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quality {
    /// `Common`.
    Common,
    /// `Uncommon`.
    Uncommon,
    /// `Rare`.
    Rare,
    /// `Epic`.
    Epic,
    /// `Legendary`.
    Legendary,
}

impl Quality {
    /// All qualities in file order.
    pub const ALL: [Quality; 5] = [
        Self::Common,
        Self::Uncommon,
        Self::Rare,
        Self::Epic,
        Self::Legendary,
    ];

    /// `$SQUALITY[$Q]` (the XML element name).
    pub const fn config_name(self) -> &'static str {
        match self {
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Epic => "Epic",
            Self::Legendary => "Legendary",
        }
    }

    /// `GUI_TRANSLATE($SQUALITY[$Q])` used by `UPDATEONERESEARCH` (English).
    pub const fn label(self) -> &'static str {
        self.config_name()
    }

    /// `back_<quality>.bmp` (the legacy capitalised name is lower-cased here so
    /// the path also resolves on case-sensitive filesystems; the bundled files
    /// are `back_common.bmp`, `back_uncommon.bmp`, ...).
    pub fn backdrop_file(self) -> String {
        format!("back_{}.bmp", self.config_name().to_ascii_lowercase())
    }

    /// Index in `$SQUALITY` / the header list GUID `"0"`–`"4"`.
    pub const fn index(self) -> usize {
        match self {
            Self::Common => 0,
            Self::Uncommon => 1,
            Self::Rare => 2,
            Self::Epic => 3,
            Self::Legendary => 4,
        }
    }

    /// Parse an index `0..=4`.
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Common),
            1 => Some(Self::Uncommon),
            2 => Some(Self::Rare),
            3 => Some(Self::Epic),
            4 => Some(Self::Legendary),
            _ => None,
        }
    }
}

/// A row target in the Godlike list: quality header rows use GUIDs `"0"`–`"4"`;
/// every other GUID is a Godlike item.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GodlikeTarget {
    /// One of the five quality header rows.
    Quality(Quality),
    /// One of the twelve Godlike item GUIDs.
    Item(String),
}

impl GodlikeTarget {
    /// Interpret a list-row GUID exactly as the two legacy branches did:
    /// list rows `0`–`4` select a quality, everything else looks up
    /// `$GODLIKEGUIDS`.
    pub fn from_list_guid(guid: &str) -> Self {
        let trimmed = guid.trim();
        if let Ok(index) = trimmed.parse::<usize>()
            && let Some(quality) = Quality::from_index(index)
        {
            return Self::Quality(quality);
        }
        Self::Item(trimmed.to_owned())
    }

    /// The GUID shown in the Godlike list (`"0"`–`"4"` for quality rows).
    pub fn list_guid(&self) -> String {
        match self {
            Self::Quality(quality) => quality.index().to_string(),
            Self::Item(guid) => guid.clone(),
        }
    }

    /// Stable key for logs/tests.
    pub fn key(&self) -> String {
        match self {
            Self::Quality(quality) => format!("quality:{}", quality.config_name()),
            Self::Item(guid) => format!("godlike:{guid}"),
        }
    }
}

/// The five editable Godlike form fields (`UPDATEONERESEARCH` /
/// `SAVEONERESEARCH`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GodlikeForm {
    /// `$IMINWORKFORCE`.
    pub min_workforce: String,
    /// `$IMINWORKFORCETIME`.
    pub min_time: String,
    /// `$IMAXWORKFORCE`.
    pub max_workforce: String,
    /// `$IMAXWORKFORCETIME`.
    pub max_time: String,
    /// `$IMAXPOINTS` (the `AbsoluteLimit` value).
    pub max_points_cost: String,
}

/// The five "save ticked values" checkboxes (`$CBCRAFT[0..4]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GodlikeChecks {
    /// Write `MinimumWorkforceAmount`.
    pub min_workforce: bool,
    /// Write `MinimumWorkforceTime`.
    pub min_time: bool,
    /// Write `MaximumWorkforceAmount`.
    pub max_workforce: bool,
    /// Write `MaximumWorkforceTime`.
    pub max_time: bool,
    /// Write `AbsoluteLimit`.
    pub max_points_cost: bool,
}

impl Default for GodlikeChecks {
    /// `CREATERESEARCHGUI` starts with all five checkboxes checked.
    fn default() -> Self {
        Self {
            min_workforce: true,
            min_time: true,
            max_workforce: true,
            max_time: true,
            max_points_cost: true,
        }
    }
}

impl GodlikeChecks {
    /// All five fields ticked (the initial GUI state).
    pub const ALL: Self = Self {
        min_workforce: true,
        min_time: true,
        max_workforce: true,
        max_time: true,
        max_points_cost: true,
    };

    /// No field ticked.
    pub const NONE: Self = Self {
        min_workforce: false,
        min_time: false,
        max_workforce: false,
        max_time: false,
        max_points_cost: false,
    };
}

/// One `GODLIKEMM` row: the editable cost fields plus the balancing GUID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CraftingCost {
    /// `GODLIKEMM[row][0]`: `MinimumWorkforceAmount`.
    pub min_workforce: String,
    /// `GODLIKEMM[row][1]`: `MinimumWorkforceTime` (displayed as `m:ss`).
    pub min_time: TimeValue,
    /// `GODLIKEMM[row][2]`: `MaximumWorkforceAmount`.
    pub max_workforce: String,
    /// `GODLIKEMM[row][3]`: `MaximumWorkforceTime` (displayed as `m:ss`).
    pub max_time: TimeValue,
    /// `GODLIKEMM[row][4]`: `ResearchCostConfig` for quality rows,
    /// `CraftingCostBalancing` for Godlike item rows.
    pub balancing_guid: String,
    /// `GODLIKEMM[row][5]`: the referenced `AbsoluteLimit`.
    pub max_points_cost: String,
    /// `true` when the GUI explicitly cleared/changed a previous positive
    /// `AbsoluteLimit` to a non-positive value. Registered by
    /// [`save_one_research`] so `SAVERESEARCH` removes the node; an untouched
    /// empty value keeps the legacy "leave the balancing asset alone" rule.
    pub max_points_cost_cleared: bool,
}

impl CraftingCost {
    /// The form view of this row.
    pub fn form(&self) -> GodlikeForm {
        GodlikeForm {
            min_workforce: self.min_workforce.clone(),
            min_time: self.min_time.text().to_owned(),
            max_workforce: self.max_workforce.clone(),
            max_time: self.max_time.text().to_owned(),
            max_points_cost: self.max_points_cost.clone(),
        }
    }
}

/// One Godlike item row (`GODLIKEMM[Q + 5]`) with its GUID mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GodlikeCost {
    /// `$GODLIKEGUIDS[$Q]`.
    pub guid: String,
    /// `GODLIKEMM[$Q + 5]`.
    pub cost: CraftingCost,
}

impl GodlikeCost {
    pub(super) fn new(guid: &str, balancing_guid: &str) -> Self {
        Self {
            guid: guid.to_owned(),
            cost: CraftingCost {
                balancing_guid: balancing_guid.to_owned(),
                ..CraftingCost::default()
            },
        }
    }
}

/// The complete in-memory research state (`$GODLIKEMM`, the two population
/// GUIDs and the trigger radio state).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchData {
    /// `ResearchFeature/ResearchPopulation` (`$IRESEARCHPOPULATION`).
    pub research_population: String,
    /// `ResearchFeature/ItemCraftingWorkforce` (`$ICRAFTINGPOPULATION`).
    pub item_crafting_workforce: String,
    /// `$GODLIKEMM[0..5]` — the five quality rows.
    pub qualities: Vec<CraftingCost>,
    /// `$GODLIKEMM[5..]` — aligned with [`GODLIKE_GUIDS`].
    pub godlikes: Vec<GodlikeCost>,
    /// The trigger radio and eight target fields of the Research Institute.
    pub trigger_state: TriggerState,
}

impl Default for ResearchData {
    fn default() -> Self {
        Self {
            research_population: String::new(),
            item_crafting_workforce: String::new(),
            qualities: vec![CraftingCost::default(); QUALITIES.len()],
            godlikes: GODLIKE_GUIDS
                .iter()
                .zip(GODLIKE_BALANCE_GUIDS.iter())
                .map(|(guid, balance)| GodlikeCost::new(guid, balance))
                .collect(),
            trigger_state: default_research_trigger_state(),
        }
    }
}

impl ResearchData {
    /// Fresh state with the `RESTORERESEARCH` trigger defaults
    /// (population trigger, GUID 114330, unlock 300, unhide 200).
    pub fn new() -> Self {
        Self::default()
    }

    /// Look up a quality row.
    pub fn quality(&self, quality: Quality) -> &CraftingCost {
        &self.qualities[quality.index()]
    }

    /// Look up a quality row mutably.
    pub fn quality_mut(&mut self, quality: Quality) -> &mut CraftingCost {
        &mut self.qualities[quality.index()]
    }

    /// Look up a Godlike item row by GUID.
    pub fn godlike(&self, guid: &str) -> Option<&GodlikeCost> {
        self.godlikes.iter().find(|row| row.guid == guid)
    }

    /// Look up a Godlike item row by GUID mutably.
    pub fn godlike_mut(&mut self, guid: &str) -> Option<&mut GodlikeCost> {
        self.godlikes.iter_mut().find(|row| row.guid == guid)
    }

    /// The cost row addressed by a list target.
    pub fn target_cost(&self, target: &GodlikeTarget) -> Option<&CraftingCost> {
        match target {
            GodlikeTarget::Quality(quality) => Some(self.quality(*quality)),
            GodlikeTarget::Item(guid) => self.godlike(guid).map(|row| &row.cost),
        }
    }

    /// The cost row addressed by a list target, mutably.
    pub fn target_cost_mut(&mut self, target: &GodlikeTarget) -> Option<&mut CraftingCost> {
        match target {
            GodlikeTarget::Quality(quality) => Some(self.quality_mut(*quality)),
            GodlikeTarget::Item(guid) => self.godlike_mut(guid).map(|row| &mut row.cost),
        }
    }

    /// `UPDATEONERESEARCH` target selection as a typed error.
    pub fn require_target_mut(
        &mut self,
        target: &GodlikeTarget,
    ) -> Result<&mut CraftingCost, ResearchError> {
        let key = target.key();
        match target {
            GodlikeTarget::Quality(quality) => Ok(self.quality_mut(*quality)),
            GodlikeTarget::Item(guid) => self
                .godlike_mut(guid)
                .map(|row| &mut row.cost)
                .ok_or(ResearchError::UnknownTarget(key)),
        }
    }
}

/// The default trigger state applied by `RESTORERESEARCH`
/// (`HANDLETRIGGERRADIO($CTRIGGERPOPULATION)` + GUID 114330, unlock 300,
/// unhide 200; source 69935–69941).
pub fn default_research_trigger_state() -> TriggerState {
    let population = Some(Guid::new(RESEARCH_POPULATION_GUID));
    TriggerState {
        mode: TriggerMode::Population,
        unhide_object: TriggerTarget::EMPTY,
        unlock_object: TriggerTarget::EMPTY,
        unhide_population: TriggerTarget::new(population, Some(RESEARCH_TRIGGER_UNHIDE_AMOUNT)),
        unlock_population: TriggerTarget::new(population, Some(RESEARCH_TRIGGER_UNLOCK_AMOUNT)),
    }
}
