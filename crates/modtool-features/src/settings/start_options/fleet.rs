//! The ships at the start of a game.

use super::*;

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

pub(super) fn fleet_modop(kind: FleetKind, fleet: &FleetList) -> XmlNode {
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
        .attr("Type", modtool_core::modop_type::REPLACE)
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
