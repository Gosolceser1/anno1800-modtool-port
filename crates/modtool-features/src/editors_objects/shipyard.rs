//! The ships a shipyard builds.

use super::*;

/// `Values/Shipyard/AssemblyOptions` state (also used by the Public editor
/// when editing a `Shipyard` asset).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShipyardState {
    /// Yard asset GUID.  In the editor cache the original read
    /// `//ModOp/@GUID`; for a plain asset the `Values/Standard/GUID` is used.
    pub yard_guid: Option<String>,
    /// `AssemblyOptions/Item/Vehicle` values in order.
    pub vehicles: Vec<String>,
}

/// Result of `XMLSAVESHIPYARDS` (59173–59214).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShipyardMove {
    /// Companion ModOps (add, remove, addprevsibling/addnextsibling).
    pub requests: Vec<ModOpRequest>,
    /// `$YARDSTRING`: `yard;vehicle;0;neighbour;` (stored in modtool.data).
    pub yard_data: String,
}

impl ShipyardState {
    /// Parse `//AssemblyOptions/Item/Vehicle` and `//ModOp/@GUID` from any
    /// document (a `ModOps` wrapper in the editor cache or a plain asset
    /// list).  Returns `None` when no `AssemblyOptions` element exists.
    pub fn load(doc: &Document) -> Option<Self> {
        let root = doc.root_element()?;
        let assembly = if doc.name(root) == Some("AssemblyOptions") {
            root
        } else {
            doc.descendants_named(root, "AssemblyOptions").next()?
        };
        let mut vehicles = Vec::new();
        for item in doc.children_named(assembly, "Item") {
            if let Some(vehicle) = leaf_value(doc, item, "Vehicle") {
                vehicles.push(vehicle);
            }
        }
        let mut yard_guid = None;
        for ancestor in doc.ancestors(assembly) {
            if doc.name(ancestor) == Some("ModOp") {
                yard_guid = doc.attr(ancestor, "GUID").map(|v| v.trim().to_string());
                break;
            }
        }
        if yard_guid.is_none() {
            // Plain asset: use the containing asset's Standard/GUID.
            for ancestor in doc.ancestors(assembly) {
                if doc.name(ancestor) == Some("Asset") {
                    yard_guid = asset_guid(doc, ancestor);
                    break;
                }
            }
        }
        Some(Self {
            yard_guid: yard_guid.filter(|g| !g.is_empty()),
            vehicles,
        })
    }

    /// Load the shipyard section of a specific asset node (used by
    /// `LOADPUBLICXML` for `Shipyard`/`Monument_with_Shipyard`, 60536–60544).
    pub fn from_asset(doc: &Document, asset: NodeId) -> Option<Self> {
        let vehicles = read_item_list(
            doc,
            values_of(doc, asset)?,
            &["Shipyard", "AssemblyOptions"],
            |doc, item| leaf_value(doc, item, "Vehicle"),
        );
        // Only treat the asset as a shipyard when the section exists.
        values_of(doc, asset)
            .and_then(|values| walk_path(doc, values, &["Shipyard", "AssemblyOptions"]))
            .map(|_| Self {
                yard_guid: asset_guid(doc, asset),
                vehicles,
            })
    }

    /// `XMLSAVESHIPYARDS($ASSETFILE)` (59173–59214) as a plan.
    ///
    /// The original first appended the vehicle to the list and then returned
    /// without emitting anything when the GUID was not already present
    /// (59181–59187) — only an existing yard member can be repositioned.  The
    /// port returns [`ShipyardError::NotInYard`] explicitly.  A one-vehicle
    /// yard is a no-op (the original indexed `$YARDARRAY[2]` out of bounds),
    /// reported as an empty plan with the legacy `$YARDSTRING` prefix.
    pub fn reposition_modops(
        &self,
        vehicle_guid: &str,
        anchor_guid: &str,
    ) -> Result<ShipyardMove, ShipyardError> {
        let yard = self
            .yard_guid
            .clone()
            .filter(|g| !g.trim().is_empty())
            .ok_or(ShipyardError::NoYardGuid)?;
        let Some(position) = self.vehicles.iter().position(|v| v == vehicle_guid) else {
            return Err(ShipyardError::NotInYard(vehicle_guid.to_string()));
        };
        let mut yard_data = format!("{yard};{vehicle_guid};");
        if self.vehicles.len() <= 1 {
            return Ok(ShipyardMove {
                requests: Vec::new(),
                yard_data,
            });
        }
        let (mode, neighbour, path) = if position == 0 {
            let neighbour = self.vehicles[1].clone();
            (
                "addprevsibling",
                neighbour.clone(),
                format!("/Values/Shipyard/AssemblyOptions/Item[Vehicle='{neighbour}']"),
            )
        } else {
            let neighbour = self.vehicles[position - 1].clone();
            (
                "addnextsibling",
                neighbour.clone(),
                format!("/Values/Shipyard/AssemblyOptions/Item[Vehicle='{neighbour}']"),
            )
        };
        yard_data.push_str(&format!("0;{neighbour};"));
        let item = format!(
            "<Item><Vehicle>{}</Vehicle></Item>",
            escape_xml_text(vehicle_guid)
        );
        let requests = vec![
            ModOpRequest::new(
                "add",
                &yard,
                "/Values/Shipyard/AssemblyOptions",
                item.clone(),
            ),
            ModOpRequest::new(
                "remove",
                &yard,
                &format!(
                    "/Values/Shipyard/AssemblyOptions/Item[Vehicle='{}']",
                    escape_xml_attr(vehicle_guid)
                ),
                "",
            ),
            ModOpRequest::new(mode, &yard, &path, item),
        ];
        let _ = (anchor_guid, yard_data.as_str());
        Ok(ShipyardMove {
            requests,
            yard_data,
        })
    }

    /// `SAVESHIPYARDS($ASSETFILE)` (59215–59238): `replace` the whole
    /// `/Values/Shipyard/AssemblyOptions` from the current vehicle list.
    pub fn replace_modops(&self) -> Result<Vec<ModOpRequest>, ShipyardError> {
        let yard = self
            .yard_guid
            .clone()
            .filter(|g| !g.trim().is_empty())
            .ok_or(ShipyardError::NoYardGuid)?;
        let mut payload = String::from("<AssemblyOptions>");
        for vehicle in &self.vehicles {
            payload.push_str(&format!(
                "<Item><Vehicle>{}</Vehicle></Item>",
                escape_xml_text(vehicle)
            ));
        }
        payload.push_str("</AssemblyOptions>");
        Ok(vec![ModOpRequest::new(
            "replace",
            &yard,
            "/Values/Shipyard/AssemblyOptions",
            payload,
        )])
    }
}

/// `LISTSHIPYARDMODS` (73503–73532): hard-coded shipyard IDs followed by every
/// scanned asset whose template is `Shipyard` (the original scanned
/// `_tPublicMODs/*.xml`).
pub fn list_shipyard_mods(assets: &[(String, String)]) -> Vec<String> {
    let mut result: Vec<String> = SHIPYARD_MOD_IDS.iter().map(|s| (*s).to_string()).collect();
    for (guid, template) in assets {
        if template == "Shipyard" {
            result.push(guid.clone());
        }
    }
    result
}
