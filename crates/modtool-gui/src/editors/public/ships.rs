//! The ships of a shipyard (`MODGETALLBYTYPE` 60249-60260, `LOADPUBLICXML`
//! 60273-60278, `SHIPYARDDRAW` 61486, `PUBLIC_EDITOR` 73951-73990).

use super::*;

const SHIPS: &str = "#_sShips";
/// `$MPUBLICYARDCONTEXT` (PUBLIC_EDITOR 73869-73877): created dynamically on
/// a Dummy after `CREATEPUBLICGUI`, so it is not part of `PUBLIC_MENUS`.
static YARD_MENU_ITEMS: [MenuItemSpec; 6] = [
    MenuItemSpec {
        var: "$YARDMENULEFT",
        text_en: "Move left",
        text_de: "Nach links",
        line: 73871,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENURIGHT",
        text_en: "Move right",
        text_de: "Nach rechts",
        line: 73872,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "",
        text_en: "",
        text_de: "",
        line: 73873,
        separator: true,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENUADD",
        text_en: "Add",
        text_de: "Hinzu",
        line: 73874,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENUREMOVE",
        text_en: "Remove",
        text_de: "Entfernen",
        line: 73875,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENURESET",
        text_en: "Reset",
        text_de: "Reset",
        line: 73876,
        separator: false,
        disabled: false,
    },
];

pub(super) static YARD_MENU: MenuSpec = MenuSpec {
    var: "$MPUBLICYARDCONTEXT",
    owner: "$HLASTBUTTON",
    line: 73869,
    items: &YARD_MENU_ITEMS,
};

/// `PUBLIC_MENUS` plus the dynamically created shipyard assembly menu.
/// Ships of installed mods: `LOADPUBLICXML` (60274) applies every installed
/// ship mod to the working copy of a shipyard.
pub(super) fn add_installed_ships(asset_xml: &str, guid: &str, game_dir: &Path) -> Option<String> {
    let mut document = Document::parse(&format!(
        "<ModOps><ModOp GUID=\"{guid}\">{asset_xml}</ModOp></ModOps>"
    ))
    .ok()?;
    let mods = game_dir.join("mods");
    for name in get_anno_mods(game_dir, AnnoModsFilter::WithModToolTag) {
        let folder = mods.join(name);
        // MODGETALLBYTYPE (60249): the second line of modtool.tag
        let ship = modtool_core::autoit::read_text(folder.join("modtool.tag")).is_ok_and(|tag| {
            tag.lines()
                .nth(1)
                .is_some_and(|line| line.trim() == "Vehicle")
        });
        if !ship {
            continue;
        }
        let file = folder.join("data/config/export/main/asset/assets.xml");
        match fs::read(&file)
            .map_err(|error| error.to_string())
            .and_then(|bytes| Document::parse_bytes(&bytes).map_err(|error| error.to_string()))
        {
            Ok(patch) => drop(apply_menu_modops(&mut document, &patch)),
            Err(error) => eprintln!("warning: {}: {error}", file.display()),
        }
    }
    let asset = document
        .descendants_named(document.root_element()?, "Asset")
        .find(|asset| {
            document
                .path_text(*asset, &["Values", "Standard", "GUID"])
                .is_some_and(|text| text.trim() == guid)
        })?;
    serialize_asset_xml(&document, asset).ok()
}

/// Number of the cell `$SHIPYARD[n]`.
pub(super) fn yard_cell(var: &str) -> Option<usize> {
    var.strip_prefix("$SHIPYARD[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

impl PublicApp {
    /// `SHIPYARDDRAW` (61486)
    pub(super) fn draw_shipyard(&self) {
        let ships = self
            .building
            .as_ref()
            .map_or(&[][..], |building| &building.ships);
        let icons = self.icons();
        for cell in 0..CELLS {
            let var = format!("$SHIPYARD[{cell}]");
            if let Some(guid) = ships.get(self.yard_start + cell) {
                let backdrop = if menu_panel::is_mod(guid) {
                    MOD_BACKDROP
                } else {
                    DEFAULT_BACKDROP
                };
                icons.set_png(&self.form, &var, guid, backdrop);
            } else {
                icons.set_res_png(&self.form, &var, DEFAULT_BACKDROP);
                self.form.set_text(&var, "");
                self.form.update_tip(&var, "");
            }
        }
    }

    /// `false` when no ship is shown in `cell`.
    pub(super) fn select_ship(&mut self, cell: usize) -> bool {
        let index = self.yard_start + cell;
        let count = self
            .building
            .as_ref()
            .map_or(0, |building| building.ships.len());
        self.yard_selected = Some(index).filter(|index| *index < count);
        self.yard_selected.is_some()
    }

    /// 73956: put a ship before the selected one, or at the end.
    pub(super) fn add_ship(&mut self) {
        let Some(ship) = self.pick_one(SHIPS, 1) else {
            return;
        };
        if let Some(building) = self.building.as_mut() {
            let end = building.ships.len();
            let index = self.yard_selected.unwrap_or(end).min(end);
            building.ships.insert(index, ship);
            self.yard_selected = Some(index);
        }
        self.draw_shipyard();
    }

    pub(super) fn restore_ships(&mut self) {
        if let Some(building) = self.building.as_mut() {
            building.ships = building.loaded_ships.clone();
        }
        self.yard_start = 0;
        self.yard_selected = None;
        self.draw_shipyard();
    }

    /// The menu of the ships (73951-73990). The original mixes up cells and
    /// ships once the list is scrolled; here the menu acts on the clicked ship.
    pub(super) fn yard_command(&mut self, var: &str) {
        if self
            .building
            .as_ref()
            .is_none_or(|building| PublicFamily::of(&building.template) != PublicFamily::Shipyard)
        {
            return;
        }
        match var {
            "$YARDMENUADD" => return self.add_ship(),
            "$YARDMENURESET" => return self.restore_ships(),
            _ => {}
        }
        let (Some(building), Some(ship)) = (self.building.as_mut(), self.yard_selected) else {
            return;
        };
        let ships = &mut building.ships;
        match var {
            "$YARDMENUREMOVE" if ship < ships.len() => {
                ships.remove(ship);
                self.yard_selected = Some(ship).filter(|ship| *ship < ships.len());
            }
            "$YARDMENULEFT" if ship > 0 => {
                ships.swap(ship, ship - 1);
                self.yard_selected = Some(ship - 1);
            }
            "$YARDMENURIGHT" if ship + 1 < ships.len() => {
                ships.swap(ship, ship + 1);
                self.yard_selected = Some(ship + 1);
            }
            _ => return,
        }
        self.draw_shipyard();
    }

    /// One row up or down; the last row keeps an empty cell for a new ship.
    pub(super) fn scroll_shipyard(&mut self, down: bool) {
        let count = self
            .building
            .as_ref()
            .map_or(0, |building| building.ships.len());
        if !down {
            self.yard_start = self.yard_start.saturating_sub(3);
        } else if self.yard_start + CELLS <= count {
            self.yard_start += 3;
        }
        self.draw_shipyard();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_ship_mods_are_added_to_the_shipyard() {
        let game = tempfile::tempdir().unwrap();
        let make = |name: &str, kind: &str, ship: &str| {
            let folder = game.path().join("mods").join(name);
            let file = folder.join("data/config/export/main/asset/assets.xml");
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(
                folder.join("modtool.tag"),
                format!("[ModTool]\r\n{kind}\r\n"),
            )
            .unwrap();
            fs::write(
                file,
                format!(
                    "<ModOps><ModOp Type=\"addNextSibling\" GUID=\"1010520\" Path=\"/Values/Shipyard/AssemblyOptions/Item[Vehicle='100438']\"><Item><Vehicle>{ship}</Vehicle></Item></ModOp></ModOps>"
                ),
            )
            .unwrap();
        };
        make("ship", "Vehicle", "1400000001");
        make("-off", "Vehicle", "1400000002");
        make("item", "Item", "1400000003");
        let asset = "<Asset><Template>Shipyard</Template><Values><Standard><GUID>1010520</GUID></Standard><Shipyard><AssemblyOptions><Item><Vehicle>100438</Vehicle></Item><Item><Vehicle>100439</Vehicle></Item></AssemblyOptions></Shipyard></Values></Asset>";
        let xml = add_installed_ships(asset, "1010520", game.path()).unwrap();
        let document = Document::parse(&xml).unwrap();
        let model = PublicModel::load(&document, document.root_element().unwrap());
        assert_eq!(model.ships, ["100438", "1400000001", "100439"]);
    }
}
