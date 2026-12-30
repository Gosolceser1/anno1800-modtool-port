//! Goods on board: the text `guid;amount;...` and the eight fields.

use super::*;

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
