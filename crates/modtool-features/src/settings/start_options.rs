//! Global start options: CREATEGLOBALGUI and its functions.
//!
//! # Mistakes of the original that are corrected
//!
//! * **Global start options** (65044–65471): empty `<Ships/>` was not
//!   distinguished from an absent fleet (`_XMLGETVALUE` returned -1), so
//!   clearing a fleet and saving restored the defaults on the next open;
//!   cargo amounts were raw strings that could become non-numeric XML;
//!   duplicate cargo GUIDs were merged by mutating the split array; and
//!   `$BTRESET` left the 8 cargo edit buttons stale. The typed port
//!   overrides a fleet whenever its ModOp exists (even with zero ships),
//!   validates/sanitises cargo, merges duplicates deterministically
//!   (first-seen order, summed amounts), and exposes the cargo editor so
//!   the GUI can clear it on reset.
//! * **`UPDATEMAINTENANCE` / `FILENAMEFROMID`** relied on unspecified
//!   wildcard order and only ever added the first `<Maintenance>` value.
//!   [`TAllAssets`] uses a deterministic sorted lookup (preferring plain
//!   files, `_MOD].xml` only when requested) and reads the first value of
//!   the first `ShipMaintenance`, matching the `$VAL[1]` access.
//! * **`UPDATEGLOBAL` fleet merging** combined XPath positional indexes
//!   across all matching ModOps. Multiple matching ModOps are now
//!   concatenated in document order.

use super::*;

/// Read-only access to the split asset files under `EditorFiles\_tAll`.
///
/// `FILENAMEFROMID` (48385–48413) looked up `<ID> *` with unspecified
/// wildcard order and preferred `_MOD].xml` only when `$G_PREFER_MODS` was
/// set. This lookup is deterministic: files are sorted by name; a plain
/// `<GUID> [...].xml` wins over `<GUID> [... _MOD].xml` unless
/// [`Self::prefer_mods`] is set. Malformed XML yields `None`/defaults
/// instead of a blocking AutoIt error box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TAllAssets {
    /// Usually `<app>\EditorFiles\_tAll`.
    pub dir: PathBuf,
    /// Mirror `$G_PREFER_MODS` / the `$PREFERMOD` argument.
    pub prefer_mods: bool,
}

impl TAllAssets {
    /// Standard layout under `app_dir`.
    pub fn new(app_dir: &Path) -> Self {
        Self {
            dir: AppPaths::new(app_dir).editor_files_all_dir(),
            prefer_mods: false,
        }
    }

    /// Explicit directory (tests or alternative layouts).
    pub fn from_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            prefer_mods: false,
        }
    }

    /// Set `$G_PREFER_MODS`-style lookup preference.
    pub fn with_prefer_mods(mut self, prefer_mods: bool) -> Self {
        self.prefer_mods = prefer_mods;
        self
    }

    /// `FILENAMEFROMID` (48385–48413): locate `<GUID> [...].xml` for a GUID.
    pub fn find_asset_file(&self, guid: &str) -> Option<PathBuf> {
        let trimmed = guid.trim();
        if trimmed.is_empty() {
            return None;
        }
        // FILENAMEFROMID normalized with `String(Int($ID))`.
        let normalized = trimmed
            .parse::<u64>()
            .map(|value| value.to_string())
            .unwrap_or_else(|_| trimmed.to_owned());
        let prefix = format!("{normalized} ");
        let mut candidates: Vec<(PathBuf, bool)> = fs::read_dir(&self.dir)
            .ok()?
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with(&prefix) {
                    let is_mod = name.contains("_MOD].xml");
                    Some((path, is_mod))
                } else {
                    None
                }
            })
            .collect();
        candidates.sort_by(|left, right| left.0.file_name().cmp(&right.0.file_name()));
        if candidates.is_empty() {
            return None;
        }
        if self.prefer_mods {
            candidates
                .iter()
                .rfind(|(_, is_mod)| *is_mod)
                .or_else(|| candidates.first())
                .map(|(path, _)| path.clone())
        } else {
            candidates
                .iter()
                .find(|(_, is_mod)| !*is_mod)
                .or_else(|| candidates.first())
                .map(|(path, _)| path.clone())
        }
    }

    /// Load and parse the asset XML for `guid`; `None` when missing or not
    /// well-formed enough for the tolerant parser.
    pub fn load_asset(&self, guid: &str) -> Option<Document> {
        let path = self.find_asset_file(guid)?;
        let bytes = fs::read(path).ok()?;
        let document = Document::parse_bytes(&bytes).ok()?;
        // MSXML refused malformed asset XML; the tolerant DOM recovers it,
        // so require a clean parse before using lookup values.
        document.is_well_formed().then_some(document)
    }

    /// `_XMLGETVALUEFROMID($GUID, "//ShipMaintenance/Maintenance")` as used
    /// by `UPDATEMAINTENANCE` (65037): first `<Maintenance>` of the first
    /// `<ShipMaintenance>`, parsed as an unsigned decimal.
    pub fn ship_maintenance(&self, ship_guid: &str) -> Option<u32> {
        let document = self.load_asset(ship_guid)?;
        for ship_maintenance in document.descendants_named(document.root(), "ShipMaintenance") {
            if let Some(node) = document.child(ship_maintenance, "Maintenance")
                && let Some(text) = document.text_content(node)
            {
                return text.trim().parse::<u32>().ok();
            }
        }
        None
    }

    /// `_XMLGETVALUEFROMID($GUID, "//Values/Item/MaxStackSize")` as used when
    /// picking cargo items (65204–65209, 65234–65239): the positive max stack
    /// size, or 1 when missing/zero/unparseable.
    pub fn item_max_stack_size(&self, item_guid: &str) -> u32 {
        let Some(document) = self.load_asset(item_guid) else {
            return 1;
        };
        for values in document.descendants_named(document.root(), "Values") {
            for item in document.children_named(values, "Item") {
                if let Some(node) = document.child(item, "MaxStackSize")
                    && let Some(text) = document.text_content(node)
                    && let Ok(value) = text.trim().parse::<u32>()
                {
                    return if value > 0 { value } else { 1 };
                }
            }
        }
        1
    }

    /// `_XMLGETVALUEFROMID($GUID, "//ItemContainer/SlotCount")` as used when
    /// selecting a ship (65261–65267): the number of cargo slots, if present.
    pub fn ship_slot_count(&self, ship_guid: &str) -> Option<u32> {
        let document = self.load_asset(ship_guid)?;
        for container in document.descendants_named(document.root(), "ItemContainer") {
            if let Some(node) = document.child(container, "SlotCount")
                && let Some(text) = document.text_content(node)
                && let Ok(value) = text.trim().parse::<u32>()
            {
                return Some(value);
            }
        }
        None
    }
}

/// Group label for the Old/New World island removal checkboxes (65078).
pub const GLOBAL_REMOVE_RIVERS_GROUP_LABEL: &str = "Remove rivers";
/// Group label for the region unlock checkboxes (65081).
pub const GLOBAL_ENABLE_REGIONS_GROUP_LABEL: &str = "Enable regions";
/// Confirmation text for `$BTRESET` (65320).
pub const GLOBAL_RESET_CONFIRM: &str = "Are you sure?";
/// Status text used while saving the start-options mod (65347–65348).
pub const GLOBAL_SAVING_STATUS: &str = "Saving...";
/// Status text shown after a successful save (65464–65465).
pub const GLOBAL_SUCCESS_STATUS: &str = "Success.";

/// The three starting-funds difficulty fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FundKind {
    /// Easy / `Plenty` (`$FUNDS_EASY`).
    Easy,
    /// Medium (`$FUNDS_MEDIUM`).
    Medium,
    /// Hard / `Spare` (`$FUNDS_HARD`).
    Hard,
}

/// The six region toggles of `CREATEGLOBALGUI` (65090–65104).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlobalRegionToggle {
    /// Remove Old World islands (`$REMOVE_NORTHERN`, 65090).
    RemoveNorthern,
    /// Remove New World islands (`$REMOVE_SOUTHERN`, 65101).
    RemoveSouthern,
    /// Unlock the New World (`$ENABLENEWWORLD`, 65092).
    EnableNewWorld,
    /// Unlock Trelawney (`$ENABLETRELAWNEY`, 65093).
    EnableTrelawney,
    /// Unlock the Arctic (`$ENABLEARCTIC`, 65103).
    EnableArctic,
    /// Unlock Enbesa (`$ENABLEAFRICA`, 65104).
    EnableAfrica,
}

impl GlobalRegionToggle {
    /// Toggles in UI order: the two "Remove rivers" boxes, then the four
    /// "Enable regions" boxes.
    pub const ALL: [GlobalRegionToggle; 6] = [
        GlobalRegionToggle::RemoveNorthern,
        GlobalRegionToggle::RemoveSouthern,
        GlobalRegionToggle::EnableNewWorld,
        GlobalRegionToggle::EnableTrelawney,
        GlobalRegionToggle::EnableArctic,
        GlobalRegionToggle::EnableAfrica,
    ];

    /// Checkbox label. Note that "New World" is used both for removing New
    /// World rivers and for enabling the New World (as in the original).
    pub const fn label(self) -> &'static str {
        match self {
            GlobalRegionToggle::RemoveNorthern => "Old World",
            GlobalRegionToggle::RemoveSouthern => "New World",
            GlobalRegionToggle::EnableNewWorld => "New World",
            GlobalRegionToggle::EnableTrelawney => "Trelawney",
            GlobalRegionToggle::EnableArctic => "Arctic",
            GlobalRegionToggle::EnableAfrica => "Enbesa",
        }
    }

    /// Group header under which the checkbox appears.
    pub const fn group_label(self) -> &'static str {
        match self {
            GlobalRegionToggle::RemoveNorthern | GlobalRegionToggle::RemoveSouthern => {
                GLOBAL_REMOVE_RIVERS_GROUP_LABEL
            }
            _ => GLOBAL_ENABLE_REGIONS_GROUP_LABEL,
        }
    }

    /// Current checkbox state.
    pub fn get(self, state: &GlobalSwitchState) -> bool {
        match self {
            GlobalRegionToggle::RemoveNorthern => state.remove_northern,
            GlobalRegionToggle::RemoveSouthern => state.remove_southern,
            GlobalRegionToggle::EnableNewWorld => state.enable_new_world,
            GlobalRegionToggle::EnableTrelawney => state.enable_trelawney,
            GlobalRegionToggle::EnableArctic => state.enable_arctic,
            GlobalRegionToggle::EnableAfrica => state.enable_africa,
        }
    }

    /// Set checkbox state.
    pub fn set(self, state: &mut GlobalSwitchState, enabled: bool) {
        match self {
            GlobalRegionToggle::RemoveNorthern => state.remove_northern = enabled,
            GlobalRegionToggle::RemoveSouthern => state.remove_southern = enabled,
            GlobalRegionToggle::EnableNewWorld => state.enable_new_world = enabled,
            GlobalRegionToggle::EnableTrelawney => state.enable_trelawney = enabled,
            GlobalRegionToggle::EnableArctic => state.enable_arctic = enabled,
            GlobalRegionToggle::EnableAfrica => state.enable_africa = enabled,
        }
    }
}

/// All six region toggles in UI order.
pub const GLOBAL_REGION_TOGGLES: [GlobalRegionToggle; 6] = GlobalRegionToggle::ALL;

/// Starting funds of the three difficulty levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlobalFunds {
    /// Easy (`Plenty`).
    pub easy: u32,
    /// Medium.
    pub medium: u32,
    /// Hard (`Spare`).
    pub hard: u32,
}

impl Default for GlobalFunds {
    fn default() -> Self {
        Self {
            easy: GLOBAL_FUNDS_EASY_DEFAULT,
            medium: GLOBAL_FUNDS_MEDIUM_DEFAULT,
            hard: GLOBAL_FUNDS_HARD_DEFAULT,
        }
    }
}

/// One cargo load: product GUID and amount.
///
/// The original carried both as raw control strings; a non-numeric amount
/// could end up in the generated XML. Typed values plus
/// [`CargoEntry::is_valid`] remove that failure mode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CargoEntry {
    /// Product GUID (decimal string, e.g. `1010196`).
    pub product: String,
    /// Amount carried (1..=`MAXSLOT` for generated entries).
    pub amount: u32,
}

impl CargoEntry {
    /// Create a cargo entry.
    pub fn new(product: impl Into<String>, amount: u32) -> Self {
        Self {
            product: product.into(),
            amount,
        }
    }

    /// Whether the entry is emitted: positive decimal product GUID and
    /// `amount > 0` (mirrors `Int($CARGOID) > 0 And Int($CARGOAMOUNT) > 0`,
    /// 65444).
    pub fn is_valid(&self) -> bool {
        self.sanitized().is_some()
    }

    /// Trimmed `(product, amount)` when the entry is valid.
    pub fn sanitized(&self) -> Option<(String, u32)> {
        let product = self.product.trim();
        if product.is_empty() || !product.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let positive = product.parse::<u64>().ok()?;
        if positive == 0 || self.amount == 0 {
            return None;
        }
        Some((product.to_owned(), self.amount))
    }
}

/// Format cargo entries as the semicolon list stored in the list view's
/// third column (`1010196;50;1010218;10;1010221;10`).
///
/// Entries with an empty/non-numeric product or zero amount are skipped
/// (the original appended raw control text and only validated later).
pub fn format_cargo_entries(entries: &[CargoEntry]) -> String {
    let mut out = String::new();
    for entry in entries {
        if let Some((product, amount)) = entry.sanitized() {
            out.push_str(&product);
            out.push(';');
            out.push_str(&amount.to_string());
            out.push(';');
        }
    }
    if out.ends_with(';') {
        out.pop();
    }
    out
}

/// Parse a semicolon list of `product;amount` pairs, preserving order and
/// duplicates. Invalid or incomplete pairs are ignored.
pub fn parse_cargo_string(raw: &str) -> Vec<CargoEntry> {
    let parts: Vec<&str> = raw.split(';').collect();
    let mut entries = Vec::new();
    let mut index = 0usize;
    while index + 1 < parts.len() {
        let product = parts[index].trim();
        let amount_text = parts[index + 1].trim();
        index += 2;
        if let Ok(amount) = amount_text.parse::<u32>() {
            let entry = CargoEntry::new(product, amount);
            if entry.is_valid() {
                entries.push(entry);
            }
        }
    }
    entries
}

/// The eight cargo edit slots of `CREATEGLOBALGUI` (65153–65163).
///
/// Selecting a list row fills the slots from its cargo string; editing a
/// slot calls [`CargoEditor::to_cargo_string`] (`UPDATEGLOBALLV`) and stores
/// the result with [`GlobalSwitchState::update_list_cargo`]. The original
/// left these slots stale on `$BTRESET`; the GUI should call
/// [`CargoEditor::empty`] when resetting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoEditor {
    /// The eight product slots (`$CARGOSLOTS[0..7]`).
    pub slots: [Option<CargoEntry>; GLOBAL_CARGO_SLOTS],
}

impl Default for CargoEditor {
    fn default() -> Self {
        Self::empty()
    }
}

impl CargoEditor {
    /// All slots empty.
    pub fn empty() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
        }
    }

    /// Fill slots from a row's cargo, keeping at most eight entries. The
    /// original wrote into a fixed-size array without bounds checks; extras
    /// are truncated here.
    pub fn from_cargo(entries: &[CargoEntry]) -> Self {
        let mut editor = Self::empty();
        for (slot, entry) in editor
            .slots
            .iter_mut()
            .zip(entries.iter().filter(|entry| entry.is_valid()))
        {
            *slot = Some(entry.clone());
        }
        editor
    }

    /// Fill slots from a fleet row.
    pub fn from_row(row: &FleetRow) -> Self {
        Self::from_cargo(&row.cargo)
    }

    /// Valid entries currently in the slots.
    pub fn to_cargo(&self) -> Vec<CargoEntry> {
        self.slots
            .iter()
            .flatten()
            .filter(|entry| entry.is_valid())
            .cloned()
            .collect()
    }

    /// `UPDATEGLOBALLV` cargo string for the selected row.
    pub fn to_cargo_string(&self) -> String {
        format_cargo_entries(&self.to_cargo())
    }

    /// Read a slot (`0..8`).
    pub fn slot(&self, slot: usize) -> Option<&CargoEntry> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// Set a slot (`0..8`); returns `false` when out of bounds. Passing an
    /// invalid entry clears the slot.
    pub fn set_slot(&mut self, slot: usize, entry: Option<CargoEntry>) -> bool {
        let Some(target) = self.slots.get_mut(slot) else {
            return false;
        };
        *target = entry.filter(CargoEntry::is_valid);
        true
    }

    /// Clear one slot (right-click in the original, 65186–65193).
    pub fn clear_slot(&mut self, slot: usize) -> bool {
        self.set_slot(slot, None)
    }

    /// Clear every slot (needed on `$BTRESET`; the original forgot this).
    pub fn clear(&mut self) {
        self.slots = std::array::from_fn(|_| None);
    }
}

/// `UPDATEGLOBALLV` (64923–64935): compute the cargo string from the eight
/// cargo controls. The GUI assigns the returned value to the selected list
/// row's third column, or calls [`GlobalSwitchState::update_list_cargo`].
pub fn update_global_lv(editor: &CargoEditor) -> String {
    editor.to_cargo_string()
}

/// The three start-ship lists of `CREATEGLOBALGUI` (65166–65168).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FleetKind {
    /// Trade fleet (`TradeFleet`, label "Trade fleet").
    TradeFleet,
    /// War fleet (`WarFleet`, label "War fleet").
    WarFleet,
    /// Flagship (`OneShip`, label "Flagship").
    OneShip,
}

impl FleetKind {
    /// Lists in save/UI order.
    pub const ALL: [FleetKind; 3] = [
        FleetKind::TradeFleet,
        FleetKind::WarFleet,
        FleetKind::OneShip,
    ];

    /// 0-based index in [`Self::ALL`].
    pub const fn index(self) -> usize {
        match self {
            FleetKind::TradeFleet => 0,
            FleetKind::WarFleet => 1,
            FleetKind::OneShip => 2,
        }
    }

    /// Ship-list selector used in the generated `Path` (65167).
    pub const fn asset_name(self) -> &'static str {
        match self {
            FleetKind::TradeFleet => "TradeFleet",
            FleetKind::WarFleet => "WarFleet",
            FleetKind::OneShip => "OneShip",
        }
    }

    /// List label (65113, 65305–65315).
    pub const fn label(self) -> &'static str {
        match self {
            FleetKind::TradeFleet => "Trade fleet",
            FleetKind::WarFleet => "War fleet",
            FleetKind::OneShip => "Flagship",
        }
    }
}

/// One row of a start-ship list: ship GUID plus its cargo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetRow {
    /// Ship GUID (column 1; name is resolved through the text dictionary by
    /// the GUI).
    pub ship_guid: String,
    /// Cargo loads (`ShipLoad/Item`).
    pub cargo: Vec<CargoEntry>,
}

impl FleetRow {
    /// Row without cargo.
    pub fn new(ship_guid: impl Into<String>) -> Self {
        Self {
            ship_guid: ship_guid.into(),
            cargo: Vec::new(),
        }
    }

    /// Row with cargo.
    pub fn with_cargo(ship_guid: impl Into<String>, cargo: Vec<CargoEntry>) -> Self {
        Self {
            ship_guid: ship_guid.into(),
            cargo,
        }
    }

    /// Third-column text (`Name|GUID|Cargo` → cargo column).
    pub fn cargo_string(&self) -> String {
        format_cargo_entries(&self.cargo)
    }
}

/// One of the three start-ship lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetList {
    /// Which list this is.
    pub kind: FleetKind,
    /// Rows in display order.
    pub rows: Vec<FleetRow>,
}

impl FleetList {
    /// The rows `RESETGLOBAL` inserts (64947–64955): a trade ship with
    /// `1010196;50;1010218;10;1010221;10` plus two empty ships for the trade
    /// and war fleets, and one flagship.
    pub fn default_for(kind: FleetKind) -> Self {
        let flagship_cargo = || -> Vec<CargoEntry> {
            GLOBAL_DEFAULT_CARGO
                .iter()
                .map(|(product, amount)| CargoEntry::new(*product, *amount))
                .collect()
        };
        let rows = match kind {
            FleetKind::TradeFleet => vec![
                FleetRow::with_cargo("101121", flagship_cargo()),
                FleetRow::new("100438"),
                FleetRow::new("100438"),
            ],
            FleetKind::WarFleet => vec![
                FleetRow::with_cargo("101121", flagship_cargo()),
                FleetRow::new("100437"),
                FleetRow::new("100437"),
            ],
            FleetKind::OneShip => vec![FleetRow::with_cargo("101121", flagship_cargo())],
        };
        Self { kind, rows }
    }

    /// Cargo string of one row.
    pub fn cargo_string(&self, row: usize) -> Option<String> {
        self.rows.get(row).map(FleetRow::cargo_string)
    }
}

/// Complete state of the global start-options window.
///
/// [`GlobalSwitchState::default`] / [`reset_global`] reproduce `RESETGLOBAL`
/// (64936–64956); [`update_global`] applies an existing `0GlobalStart`
/// document; [`GlobalSwitchState::write_mod`] is the `$BTSAVE` branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalSwitchState {
    /// Starting funds.
    pub funds: GlobalFunds,
    /// `$REMOVE_NORTHERN`: remove Old World islands/rivers.
    pub remove_northern: bool,
    /// `$REMOVE_SOUTHERN`: remove New World islands/rivers.
    pub remove_southern: bool,
    /// `$ENABLENEWWORLD`: unlock the New World.
    pub enable_new_world: bool,
    /// `$ENABLETRELAWNEY`: unlock Trelawney.
    pub enable_trelawney: bool,
    /// `$ENABLEARCTIC`: unlock the Arctic.
    pub enable_arctic: bool,
    /// `$ENABLEAFRICA`: unlock Enbesa.
    pub enable_africa: bool,
    /// Trade fleet list.
    pub trade_fleet: FleetList,
    /// War fleet list.
    pub war_fleet: FleetList,
    /// Flagship list.
    pub one_ship: FleetList,
}

impl Default for GlobalSwitchState {
    fn default() -> Self {
        Self::defaults()
    }
}

impl GlobalSwitchState {
    fn defaults() -> Self {
        Self {
            funds: GlobalFunds::default(),
            remove_northern: false,
            remove_southern: false,
            enable_new_world: false,
            enable_trelawney: false,
            enable_arctic: false,
            enable_africa: false,
            trade_fleet: FleetList::default_for(FleetKind::TradeFleet),
            war_fleet: FleetList::default_for(FleetKind::WarFleet),
            one_ship: FleetList::default_for(FleetKind::OneShip),
        }
    }

    /// `RESETGLOBAL` (64936–64956): restore default funds, uncheck every
    /// region toggle and replace all three ship lists with the default rows.
    /// The GUI must also call [`CargoEditor::clear`] for its eight edit
    /// slots; the original left them stale.
    pub fn reset(&mut self) {
        *self = Self::defaults();
    }

    /// Access a fleet list by kind.
    pub fn fleet(&self, kind: FleetKind) -> &FleetList {
        match kind {
            FleetKind::TradeFleet => &self.trade_fleet,
            FleetKind::WarFleet => &self.war_fleet,
            FleetKind::OneShip => &self.one_ship,
        }
    }

    /// Mutable access to a fleet list.
    pub fn fleet_mut(&mut self, kind: FleetKind) -> &mut FleetList {
        match kind {
            FleetKind::TradeFleet => &mut self.trade_fleet,
            FleetKind::WarFleet => &mut self.war_fleet,
            FleetKind::OneShip => &mut self.one_ship,
        }
    }

    /// `UPDATEGLOBALLV` target: replace `row`'s cargo with the editor
    /// contents. Returns `false` when the row index is out of range.
    pub fn update_list_cargo(&mut self, kind: FleetKind, row: usize, editor: &CargoEditor) -> bool {
        let Some(target) = self.fleet_mut(kind).rows.get_mut(row) else {
            return false;
        };
        target.cargo = editor.to_cargo();
        true
    }

    /// Cargo editor contents for a row (selecting a row in the original,
    /// 65268–65281).
    pub fn cargo_editor_for(&self, kind: FleetKind, row: usize) -> Option<CargoEditor> {
        self.fleet(kind).rows.get(row).map(CargoEditor::from_row)
    }

    /// `UPDATEMAINTENANCE` (65028–65043): sum the maintenance of every ship
    /// in `fleet`. A lookup returning `None` contributes 0. The sum saturates
    /// at `u32::MAX`.
    pub fn maintenance_with<F>(&self, kind: FleetKind, lookup: F) -> u32
    where
        F: FnMut(&str) -> Option<u32>,
    {
        update_maintenance(self.fleet(kind), lookup)
    }

    /// [`Self::maintenance_with`] using the `EditorFiles\_tAll` asset lookup.
    pub fn maintenance(&self, kind: FleetKind, assets: &TAllAssets) -> u32 {
        update_maintenance(self.fleet(kind), |guid| assets.ship_maintenance(guid))
    }

    /// Generate the `<ModOps>` document that `$BTSAVE` writes to
    /// `0GlobalStart\data\config\export\main\asset\assets.xml`.
    ///
    /// Byte layout matches `MSXML` creation followed by `BeautifyXML.exe`
    /// (`.NET XmlDocument.Load`/`Save`): `<?xml version="1.0"?>` declaration,
    /// CRLF, two-space indentation, no BOM, no trailing newline, `<X />` for
    /// empty elements. ModOps and attributes appear in the original creation
    /// order. Duplicate cargo GUIDs are merged (first-seen order, summed
    /// amounts), as the original's nested duplicate loop intended.
    pub fn to_modops_xml(&self) -> String {
        let mut children: Vec<XmlNode> = Vec::new();
        children.push(start_credits_modop(
            "/Values/DifficultySettings/StartCredits/Plenty/StartProducts/Item",
            self.funds.easy,
        ));
        children.push(start_credits_modop(
            "/Values/DifficultySettings/StartCredits/Medium/StartProducts/Item",
            self.funds.medium,
        ));
        children.push(start_credits_modop(
            "/Values/DifficultySettings/StartCredits/Spare/StartProducts/Item",
            self.funds.hard,
        ));
        // Order matches 65375–65394: Africa, New World, Trelawney, Arctic.
        if self.enable_africa {
            children.push(locked_modop("add", "112132", "/Values/Locked"));
        }
        if self.enable_new_world {
            children.push(locked_modop("add", "180025", "/Values/Locked"));
        }
        if self.enable_trelawney {
            children.push(locked_modop(
                "replace",
                "110934",
                "/Values/Locked/DefaultLockedState",
            ));
        }
        if self.enable_arctic {
            children.push(locked_modop(
                "replace",
                "180045",
                "/Values/Locked/DefaultLockedState",
            ));
        }
        if self.remove_northern {
            children.push(remove_islands_modop(
                "141652,141643,141651,141619,141620,141621,141626,141622,141645,141644,141616,141646,141654,141617,141804,141618,142520,141653,141649,141805,141648,141650,141679,141623",
            ));
        }
        if self.remove_southern {
            children.push(remove_islands_modop(
                "142078,142000,142001,142002,142003,142004,142005,142006,142007,142158,142130",
            ));
            for guid in [
                "140393", "140395", "140396", "141001", "140397", "140398", "140399", "140400",
                "140401",
            ] {
                children.push(southern_island_add_modop(guid, false));
            }
            for guid in ["140394", "141000"] {
                children.push(southern_island_add_modop(guid, true));
            }
        }
        for kind in FleetKind::ALL {
            children.push(fleet_modop(kind, self.fleet(kind)));
        }
        render_modops_document(&children)
    }

    /// Write the `0GlobalStart` mod: `modtool.tag` and the `<ModOps>`
    /// `assets.xml` under `<game>\mods\<sorter>0GlobalStart` (`$BTSAVE`,
    /// 65346–65465). Both files are written atomically; the directory is
    /// created when missing (the original relied on `FileOpen(..., 9)`).
    pub fn write_mod(
        &self,
        game_dir: &Path,
        modtool_first: bool,
    ) -> Result<GlobalSaveOutcome, SettingsError> {
        let dir = global_start_mod_dir(game_dir, modtool_first);
        fs::create_dir_all(&dir).map_err(|error| io_error(&dir, error))?;
        let tag_path = dir.join("modtool.tag");
        let assets_path = dir.join(ASSET_XML_RELATIVE_PATH);
        atomic_write(&tag_path, GLOBAL_START_TAG.as_bytes())?;
        let xml = self.to_modops_xml();
        atomic_write(&assets_path, xml.as_bytes())?;
        Ok(GlobalSaveOutcome {
            dir,
            tag_path,
            assets_path,
            xml_bytes: xml.len(),
        })
    }
}

/// Outcome of [`GlobalSwitchState::write_mod`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalSaveOutcome {
    /// `<game>\mods\<sorter>0GlobalStart`.
    pub dir: PathBuf,
    /// `modtool.tag` path.
    pub tag_path: PathBuf,
    /// `data\config\export\main\asset\assets.xml` path.
    pub assets_path: PathBuf,
    /// Size of the generated XML in bytes.
    pub xml_bytes: usize,
}

/// `RESETGLOBAL` (64936–64956) as a constructor.
pub fn reset_global() -> GlobalSwitchState {
    GlobalSwitchState::defaults()
}

/// `<game>\mods\<sorter><mod_name>` for a ModTool settings mod.
pub fn global_mod_dir(game_dir: &Path, modtool_first: bool, mod_name: &str) -> PathBuf {
    let prefix = sort_prefix(modtool_first);
    game_dir.join("mods").join(format!("{prefix}{mod_name}"))
}

/// `<game>\mods\<sorter>0GlobalStart` (65052, 65349).
pub fn global_start_mod_dir(game_dir: &Path, modtool_first: bool) -> PathBuf {
    global_mod_dir(game_dir, modtool_first, GLOBAL_START_MOD_NAME)
}

/// `assets.xml` of any settings mod (`0GlobalStart` / `0Global`).
pub fn global_mod_assets_path(game_dir: &Path, modtool_first: bool, mod_name: &str) -> PathBuf {
    global_mod_dir(game_dir, modtool_first, mod_name).join(ASSET_XML_RELATIVE_PATH)
}

/// `MAXSLOT`: read `MaxGoodTransferAmount` from the `0Global` mod
/// (65054–65056), defaulting to [`GLOBAL_DEFAULT_MAX_SLOT`] when the mod or
/// value is absent, zero or not a positive integer.
pub fn max_good_transfer_amount(game_dir: &Path, modtool_first: bool) -> u32 {
    let path = global_mod_assets_path(game_dir, modtool_first, GLOBAL_SETTINGS_MOD_NAME);
    let Ok(bytes) = fs::read(&path) else {
        return GLOBAL_DEFAULT_MAX_SLOT;
    };
    let Ok(document) = Document::parse_bytes(&bytes) else {
        return GLOBAL_DEFAULT_MAX_SLOT;
    };
    if !document.is_well_formed() {
        return GLOBAL_DEFAULT_MAX_SLOT;
    }
    let modops = modop_nodes(&document);
    let needle = "Normal/MaxGoodTransferAmount";
    let value = first_text_under_matching(
        &document,
        &modops,
        |modop| attr_contains(&document, modop, "Path", needle),
        &["MaxGoodTransferAmount"],
    );
    match value.and_then(|text| text.parse::<u32>().ok()) {
        Some(amount) if amount > 0 => amount,
        _ => GLOBAL_DEFAULT_MAX_SLOT,
    }
}

/// Result of [`load_global_start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalStartLoad {
    /// State after defaults + `UPDATEGLOBAL`.
    pub state: GlobalSwitchState,
    /// Whether the `0GlobalStart` assets file existed and parsed.
    pub loaded: bool,
    /// Non-fatal problems (malformed XML/amounts/cargo).
    pub warnings: Vec<String>,
    /// `MAXSLOT` used for cargo splitting.
    pub max_slot: u32,
    /// Path that was read.
    pub path: PathBuf,
}

/// `RESETGLOBAL` followed by `UPDATEGLOBAL` (as `CREATEGLOBALGUI` does at
/// 65173–65174) against the saved `0GlobalStart` mod.
///
/// A missing file, absent `Ships`/ship value, or malformed amount leaves the
/// corresponding defaults in place, matching `UPDATEGLOBAL`'s
/// "only assign when the XPath returned a value" behaviour. A present fleet
/// ModOp with an empty `<Ships/>` clears that list (fix; the original could
/// not persist a cleared fleet).
pub fn load_global_start(game_dir: &Path, modtool_first: bool) -> GlobalStartLoad {
    let path = global_mod_assets_path(game_dir, modtool_first, GLOBAL_START_MOD_NAME);
    let max_slot = max_good_transfer_amount(game_dir, modtool_first);
    let mut state = reset_global();
    let mut warnings = Vec::new();
    match fs::read(&path) {
        Ok(bytes) => match Document::parse_bytes(&bytes) {
            Ok(document) => {
                if !document.is_well_formed() {
                    warnings.push(format!(
                        "global start mod {} is not well-formed XML; showing defaults",
                        path.display()
                    ));
                    GlobalStartLoad {
                        state,
                        loaded: false,
                        warnings,
                        max_slot,
                        path,
                    }
                } else {
                    warnings.extend(update_global(&mut state, &document, max_slot));
                    GlobalStartLoad {
                        state,
                        loaded: true,
                        warnings,
                        max_slot,
                        path,
                    }
                }
            }
            Err(error) => {
                warnings.push(format!(
                    "global start mod {} could not be parsed ({error}); showing defaults",
                    path.display()
                ));
                GlobalStartLoad {
                    state,
                    loaded: false,
                    warnings,
                    max_slot,
                    path,
                }
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => GlobalStartLoad {
            state,
            loaded: false,
            warnings,
            max_slot,
            path,
        },
        Err(error) => {
            warnings.push(format!(
                "global start mod {} could not be read ({error}); showing defaults",
                path.display()
            ));
            GlobalStartLoad {
                state,
                loaded: false,
                warnings,
                max_slot,
                path,
            }
        }
    }
}

/// `UPDATEMAINTENANCE` (65028–65043): sum `Maintenance` values for the ship
/// GUIDs in the selected list. `lookup` maps a ship GUID to its maintenance
/// (for example [`TAllAssets::ship_maintenance`]); `None`/missing contributes
/// 0. The result saturates at `u32::MAX`.
pub fn update_maintenance<F>(fleet: &FleetList, mut lookup: F) -> u32
where
    F: FnMut(&str) -> Option<u32>,
{
    let mut total: u64 = 0;
    for row in &fleet.rows {
        if let Some(value) = lookup(row.ship_guid.trim()) {
            total = total.saturating_add(u64::from(value));
        }
    }
    u32::try_from(total).unwrap_or(u32::MAX)
}

// -- UPDATEGLOBAL ----------------------------------------------------------

fn modop_nodes(document: &Document) -> Vec<NodeId> {
    document
        .descendants_named(document.root(), "ModOp")
        .collect()
}

fn attr_contains(document: &Document, node: NodeId, attribute: &str, needle: &str) -> bool {
    document
        .attr(node, attribute)
        .is_some_and(|value| value.contains(needle))
}

/// First text of `path` under the first matching ModOp (`$VAL[1]`).
fn first_text_under_matching<F>(
    document: &Document,
    modops: &[NodeId],
    predicate: F,
    path: &[&str],
) -> Option<String>
where
    F: Fn(NodeId) -> bool,
{
    for &modop in modops {
        if !predicate(modop) {
            continue;
        }
        if let Some(node) = document.find_path(modop, path)
            && let Some(text) = document.text_content(node)
        {
            return Some(text.trim().to_owned());
        }
    }
    None
}

/// `UPDATEGLOBAL` (64957–65027): apply a `0GlobalStart` document onto
/// `state`, which the caller normally initialised with [`reset_global`].
///
/// The implementation mirrors the original XPath reads:
///
/// * `//ModOp[contains(@Path,'/Plenty/')]/Item/amount` (and `/Medium/`,
///   `/Spare/`) → starting funds; only an unsigned integer is accepted.
/// * `//ModOp[contains(@GUID,'141652')]/@Type` etc. → region checkboxes.
/// * `//ModOp[contains(@Path,'/StartShips/<Fleet>/')]/Ships/Item/Ship` plus
///   `ShipLoad/Item/Product` and `/Amount` → fleet rows. Amounts larger than
///   `max_slot` are split into multiple cargo pairs (65013–65017); an amount
///   requiring more than [`GLOBAL_MAX_CARGO_CHUNKS`] entries is rejected with
///   a warning instead of allocating without bound.
///
/// Malformed values leave the existing/default value in place and are
/// reported in the returned warnings.
pub fn update_global(
    state: &mut GlobalSwitchState,
    document: &Document,
    max_slot: u32,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let modops = modop_nodes(document);
    let max_slot = if max_slot == 0 {
        GLOBAL_DEFAULT_MAX_SLOT
    } else {
        max_slot
    };

    for (needle, kind) in [
        ("/Plenty/", FundKind::Easy),
        ("/Medium/", FundKind::Medium),
        ("/Spare/", FundKind::Hard),
    ] {
        let value = first_text_under_matching(
            document,
            &modops,
            |modop| attr_contains(document, modop, "Path", needle),
            &["Item", "amount"],
        );
        if let Some(text) = value {
            match text.parse::<u32>() {
                Ok(amount) => match kind {
                    FundKind::Easy => state.funds.easy = amount,
                    FundKind::Medium => state.funds.medium = amount,
                    FundKind::Hard => state.funds.hard = amount,
                },
                Err(_) => warnings.push(format!(
                    "global start mod: invalid starting-funds amount {text:?} for {needle}; keeping the current value"
                )),
            }
        }
    }

    let toggle = |needle: &str, path_locked: bool| -> bool {
        modops.iter().any(|&modop| {
            // `//ModOp[contains(@GUID,'…')]/@Type` needs a @Type attribute on
            // the ModOp; the existence of the GUID alone is not enough.
            document.attr(modop, "Type").is_some()
                && attr_contains(document, modop, "GUID", needle)
                && (!path_locked || attr_contains(document, modop, "Path", "Locked"))
        })
    };
    if toggle("141652", false) {
        state.remove_northern = true;
    }
    if toggle("142078", false) {
        state.remove_southern = true;
    }
    if toggle("180025", true) {
        state.enable_new_world = true;
    }
    if toggle("110934", true) {
        state.enable_trelawney = true;
    }
    if toggle("180045", true) {
        state.enable_arctic = true;
    }
    if toggle("112132", true) {
        state.enable_africa = true;
    }

    for kind in FleetKind::ALL {
        let needle = format!("/StartShips/{}/", kind.asset_name());
        let matching: Vec<NodeId> = modops
            .iter()
            .copied()
            .filter(|&modop| attr_contains(document, modop, "Path", &needle))
            .collect();
        if matching.is_empty() {
            // No ModOp for this fleet: keep the defaults from RESETGLOBAL
            // (the original's XPath returned -1 and left the list untouched).
            continue;
        }
        let mut rows: Vec<FleetRow> = Vec::new();
        let mut saw_ships = false;
        for modop in matching {
            let Some(ships) = document.child(modop, "Ships") else {
                continue;
            };
            saw_ships = true;
            for item in document.children_named(ships, "Item") {
                let Some(ship_guid) = document
                    .child(item, "Ship")
                    .and_then(|node| document.text_content(node))
                    .map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty())
                else {
                    warnings.push(
                        "global start mod: Ships/Item without a Ship GUID was skipped".to_owned(),
                    );
                    continue;
                };
                let mut cargo = Vec::new();
                if let Some(ship_load) = document.child(item, "ShipLoad") {
                    for load_item in document.children_named(ship_load, "Item") {
                        let product = document
                            .child(load_item, "Product")
                            .and_then(|node| document.text_content(node))
                            .map(|text| text.trim().to_owned());
                        let amount_text = document
                            .child(load_item, "Amount")
                            .and_then(|node| document.text_content(node))
                            .map(|text| text.trim().to_owned());
                        let (Some(product), Some(amount_text)) = (product, amount_text) else {
                            warnings.push(format!(
                                "global start mod: incomplete cargo entry for ship {ship_guid} was skipped"
                            ));
                            continue;
                        };
                        let Ok(amount) = amount_text.parse::<u32>() else {
                            warnings.push(format!(
                                "global start mod: invalid cargo amount {amount_text:?} for product {product:?} on ship {ship_guid} was skipped"
                            ));
                            continue;
                        };
                        if !CargoEntry::new(&product, amount).is_valid() {
                            warnings.push(format!(
                                "global start mod: invalid cargo product {product:?} on ship {ship_guid} was skipped"
                            ));
                            continue;
                        }
                        if u64::from(amount)
                            > u64::from(max_slot) * u64::from(GLOBAL_MAX_CARGO_CHUNKS)
                        {
                            warnings.push(format!(
                                "global start mod: cargo amount {amount} for product {product:?} on ship {ship_guid} exceeds {GLOBAL_MAX_CARGO_CHUNKS} MAXSLOT chunks and was skipped"
                            ));
                            continue;
                        }
                        // 65013–65017: split loads above MAXSLOT into
                        // multiple MAXSLOT entries plus the remainder.
                        let mut remaining = amount;
                        while remaining > max_slot {
                            cargo.push(CargoEntry::new(&product, max_slot));
                            remaining -= max_slot;
                        }
                        if remaining > 0 {
                            cargo.push(CargoEntry::new(&product, remaining));
                        }
                    }
                }
                rows.push(FleetRow::with_cargo(ship_guid, cargo));
            }
        }
        if saw_ships {
            state.fleet_mut(kind).rows = rows;
        } else {
            warnings.push(format!(
                "global start mod: fleet ModOp for {} has no <Ships> element; keeping the default rows",
                kind.asset_name()
            ));
        }
    }

    warnings
}

// -- XML generation --------------------------------------------------------

#[derive(Debug)]
enum XmlContent {
    Text(String),
    Element(XmlNode),
}

#[derive(Debug)]
struct XmlNode {
    name: &'static str,
    attrs: Vec<(&'static str, String)>,
    content: Vec<XmlContent>,
}

impl XmlNode {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            attrs: Vec::new(),
            content: Vec::new(),
        }
    }

    fn attr(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.attrs.push((name, value.into()));
        self
    }

    fn child(mut self, child: XmlNode) -> Self {
        self.content.push(XmlContent::Element(child));
        self
    }

    fn text(name: &'static str, value: impl fmt::Display) -> Self {
        Self {
            name,
            attrs: Vec::new(),
            content: vec![XmlContent::Text(value.to_string())],
        }
    }
}

fn xml_escape_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(character),
        }
    }
    out
}

fn xml_escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#xD;"),
            '\n' => out.push_str("&#xA;"),
            '\t' => out.push_str("&#x9;"),
            _ => out.push(character),
        }
    }
    out
}

fn xml_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_xml_node(out: &mut String, depth: usize, node: &XmlNode) {
    xml_indent(out, depth);
    out.push('<');
    out.push_str(node.name);
    for (name, value) in &node.attrs {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        out.push_str(&xml_escape_attr(value));
        out.push('"');
    }
    if node.content.is_empty() {
        out.push_str(" />\r\n");
        return;
    }
    if node.content.len() == 1
        && let XmlContent::Text(text) = &node.content[0]
    {
        out.push('>');
        out.push_str(&xml_escape_text(text));
        out.push_str("</");
        out.push_str(node.name);
        out.push_str(">\r\n");
        return;
    }
    out.push_str(">\r\n");
    for content in &node.content {
        if let XmlContent::Element(child) = content {
            write_xml_node(out, depth + 1, child);
        }
    }
    xml_indent(out, depth);
    out.push_str("</");
    out.push_str(node.name);
    out.push_str(">\r\n");
}

fn render_modops_document(children: &[XmlNode]) -> String {
    let mut out = String::from("<?xml version=\"1.0\"?>\r\n<ModOps>\r\n");
    for child in children {
        write_xml_node(&mut out, 1, child);
    }
    out.push_str("</ModOps>");
    out
}

fn start_credits_modop(path: &str, amount: u32) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", "replace")
        .attr("GUID", "2002450")
        .attr("Path", path)
        .child(
            XmlNode::new("Item")
                .child(XmlNode::text("MetaProduct", "1010017"))
                .child(XmlNode::text("amount", amount)),
        )
}

fn locked_modop(kind: &str, guid: &str, path: &str) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", kind)
        .attr("GUID", guid)
        .attr("Path", path)
        .child(XmlNode::text("DefaultLockedState", "0"))
}

fn remove_islands_modop(guids: &str) -> XmlNode {
    XmlNode::new("ModOp")
        .attr("Type", "remove")
        .attr("GUID", guids)
        .attr(
            "Path",
            "/Values/RandomIsland/IslandRegion | /Values/RandomIsland/IslandDifficulty | /Values/RandomIsland/IslandType",
        )
}

fn southern_island_add_modop(guid: &str, allow_sandbox: bool) -> XmlNode {
    let mut node = XmlNode::new("ModOp")
        .attr("Type", "add")
        .attr("GUID", guid)
        .attr("Path", "/Values/RandomIsland")
        .child(XmlNode::text("IslandRegion", "Colony01"))
        .child(XmlNode::text("IslandDifficulty", "Normal;Hard"))
        .child(XmlNode::text("IslandType", "Normal;Starter"));
    if allow_sandbox {
        node = node.child(XmlNode::text(
            "AllowedGameType",
            "SandboxSingleplayer;SandboxMultilayer",
        ));
    }
    node
}

/// Merge duplicate cargo GUIDs, preserving first-seen order and summing
/// amounts (the original duplicate loop at 65445–65452).
fn merged_cargo(entries: &[CargoEntry]) -> Vec<CargoEntry> {
    let mut merged: Vec<CargoEntry> = Vec::new();
    for entry in entries {
        let Some((product, amount)) = entry.sanitized() else {
            continue;
        };
        if let Some(existing) = merged.iter_mut().find(|item| item.product == product) {
            existing.amount = existing.amount.saturating_add(amount);
        } else {
            merged.push(CargoEntry::new(product, amount));
        }
    }
    merged
}

fn fleet_modop(kind: FleetKind, fleet: &FleetList) -> XmlNode {
    let mut ships = XmlNode::new("Ships");
    for row in &fleet.rows {
        let ship_guid = row.ship_guid.trim();
        if ship_guid.is_empty() {
            continue;
        }
        let mut item = XmlNode::new("Item").child(XmlNode::text("Ship", ship_guid));
        let cargo = merged_cargo(&row.cargo);
        if !cargo.is_empty() {
            let mut ship_load = XmlNode::new("ShipLoad");
            for entry in cargo {
                ship_load = ship_load.child(
                    XmlNode::new("Item")
                        .child(XmlNode::text("Product", &entry.product))
                        .child(XmlNode::text("Amount", entry.amount)),
                );
            }
            item = item.child(ship_load);
        }
        ships = ships.child(item);
    }
    XmlNode::new("ModOp")
        .attr("Type", "replace")
        .attr("GUID", "2002450")
        .attr(
            "Path",
            format!(
                "/Values/DifficultySettings/StartShips/{}/Ships",
                kind.asset_name()
            ),
        )
        .child(ships)
}
