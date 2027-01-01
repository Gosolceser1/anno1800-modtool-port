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

mod assets;
mod cargo;
mod fleet;
mod load;
mod xml;

pub use assets::*;
pub use cargo::*;
pub use fleet::*;
pub use load::*;
use xml::*;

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
    /// (`.NET XmlDocument.Load`/`Save`): no declaration,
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
            children.push(locked_modop(
                modtool_core::modop_type::ADD,
                "112132",
                "/Values/Locked",
            ));
        }
        if self.enable_new_world {
            children.push(locked_modop(
                modtool_core::modop_type::ADD,
                "180025",
                "/Values/Locked",
            ));
        }
        if self.enable_trelawney {
            children.push(locked_modop(
                modtool_core::modop_type::REPLACE,
                "110934",
                "/Values/Locked/DefaultLockedState",
            ));
        }
        if self.enable_arctic {
            children.push(locked_modop(
                modtool_core::modop_type::REPLACE,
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
            // The islands of the last DLC (6070 to 6079, 8489 to 8495) are newer than the original.
            children.push(remove_islands_modop(
                "142078,142000,142001,142002,142003,142004,142005,142006,142007,142158,142130,6070,6071,6072,6073,6077,6078,6079",
            ));
            for guid in [
                "140393", "140395", "140396", "141001", "140397", "140398", "140399", "140400",
                "140401", "8489", "8490", "8491", "8492", "8493", "8494", "8495",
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
