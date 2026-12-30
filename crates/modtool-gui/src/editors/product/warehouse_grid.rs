//! The products of the selected warehouse list as buttons (`UPDATEWAREHOUSE`
//! 57565), and the lists a product is in.

use std::path::Path;

use crate::data::load_helpers::usage_lists;
use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarehouseRow {
    /// Column 0: localized list name (`TEXTFORID(list GUID)`).
    pub list: String,
    /// Column 1: list GUID (`_LVGETSELTEXT($LPRODUCTLISTS, 1)`).
    pub id: String,
    /// Column 2: `Pos` — product GUID before which the current product is
    /// inserted (`CHECKWAREHOUSE` 57559, `SAVEPRODUCT` `addprevsibling`
    /// 56157); empty = append (56149-56154).
    pub pos: String,
}

/// `UPDATEPRODUCTUSAGELIST` (50560): the product lists that contain this
/// product. `Pos` starts empty and is set by clicking a cell in the Product
/// editor (`CHECKWAREHOUSE`).
pub fn collect_warehouse_rows(
    loaded: &LoadedCatalog,
    product_guid: &str,
    editor_files: Option<&Path>,
    texts: &GameTexts,
) -> Vec<WarehouseRow> {
    let Some(editor_files) = editor_files else {
        return Vec::new();
    };
    usage_lists(
        loaded,
        editor_files,
        texts,
        product_guid,
        "_lProductLists",
        "Product",
        None,
    )
    .into_iter()
    .map(|list| WarehouseRow {
        list: list.name,
        id: list.guid,
        pos: String::new(),
    })
    .collect()
}

/// Split `501994 [HeatGoods].xml` into `("501994", "HeatGoods")`.
pub fn parse_list_file_name(file_name: &str) -> Option<(String, String)> {
    let stem = file_name
        .trim()
        .strip_suffix(".xml")
        .unwrap_or(file_name.trim());
    if stem.is_empty() {
        return None;
    }
    if let Some(open) = stem.find(" [") {
        let guid = stem[..open].trim().to_owned();
        let name = stem[open + 2..]
            .strip_suffix(']')
            .unwrap_or(&stem[open + 2..])
            .trim()
            .to_owned();
        Some((guid, name))
    } else {
        Some((stem.trim().to_owned(), stem.trim().to_owned()))
    }
}

/// `$MENUARR[0..19]` icon slots created by
/// `FARMCREATEWAREHOUSE($DX, $DY, 4, 5)` (57625, 66380-66387).
pub const WAREHOUSE_GRID_SLOTS: usize = 20;

/// `$MENUARR[0..19]` and `$PRODUCT_WAREHOUSEARR`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WarehouseGrid {
    /// Products of the selected list; the product being edited is the last.
    pub products: Vec<String>,
    /// Product on each button, `None` for an empty one.
    pub slots: [Option<String>; WAREHOUSE_GRID_SLOTS],
}

impl WarehouseGrid {
    /// Takes over the products of a list and adds the edited product (57581).
    pub fn set_products(&mut self, mut products: Vec<String>, current: &str) {
        if !products.is_empty() {
            products.push(current.to_owned());
        }
        self.products = products;
    }

    /// Fills the buttons from product `offset` on. The edited product is also
    /// put before the product `position`; the last place is then left out
    /// (57595), unless exactly 19 products are left.
    pub fn draw(&mut self, current: &str, position: &str, offset: usize) {
        let mut slot = 0;
        let mut drawn = 0;
        let mut put = |slot: &mut usize, guid: &str| {
            if let Some(button) = self.slots.get_mut(*slot) {
                *button = Some(guid.to_owned());
            }
            *slot += 1;
        };
        for product in self.products.iter().skip(offset).take(WAREHOUSE_GRID_SLOTS) {
            if product == position {
                put(&mut slot, current);
            }
            put(&mut slot, product);
            drawn += 1;
        }
        if drawn < WAREHOUSE_GRID_SLOTS {
            let used = if drawn == WAREHOUSE_GRID_SLOTS - 1 {
                slot
            } else {
                drawn
            };
            self.slots
                .iter_mut()
                .skip(used)
                .for_each(|slot| *slot = None);
        }
    }
}

/// Products of a list in the game data, empty without that list.
pub fn warehouse_list_products(loaded: &LoadedCatalog, list_guid: &str) -> Vec<String> {
    let document = &loaded.document;
    loaded
        .catalog
        .assets
        .iter()
        .enumerate()
        .find(|(_, asset)| asset.template == "ProductList" && asset.guid == list_guid.trim())
        .and_then(|(record, asset)| loaded.index.node_for_record(record, asset))
        .and_then(|node| document.find_path(node, &["Values", "ProductList", "List"]))
        .map(|list| {
            document
                .children_named(list, "Item")
                .filter_map(|item| document.child_text(item, "Product"))
                .map(|product| product.trim().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// `GETREGION_INTERNAL($ID, 1)` (47295-47301): split the raw `;`-separated
/// region tokens, translate each with `translate` and join them with `", "`.
pub fn warehouse_region_label(region_raw: &str, translate: &dyn Fn(&str) -> String) -> String {
    if region_raw.is_empty() {
        return String::new();
    }
    region_raw
        .split(';')
        .map(|token| translate(token.trim()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Backdrop BMP selected by `GUICTRLSETPNG`'s region branch (49211-49221):
/// `StringInStr` priority `Moderate` > `Colony01` > `Arctic` > `Africa`,
/// default [`"back_factory.bmp"`]. File names match the shipped
/// lower-case `res/` files (`back_moderate.bmp` etc.; Windows is
/// case-insensitive like the source's `back_Moderate.bmp`).
pub fn warehouse_region_backdrop(region_raw: &str) -> &'static str {
    if region_raw.contains("Moderate") {
        "back_moderate.bmp"
    } else if region_raw.contains("Colony01") {
        "back_colony01.bmp"
    } else if region_raw.contains("Arctic") {
        "back_arctic.bmp"
    } else if region_raw.contains("Africa") {
        "back_africa.bmp"
    } else {
        "back_factory.bmp"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(count: usize, position: &str, offset: usize) -> Vec<String> {
        let mut grid = WarehouseGrid {
            slots: std::array::from_fn(|_| Some("old".to_owned())),
            ..Default::default()
        };
        grid.set_products(
            (1..=count).map(|index| format!("P{index}")).collect(),
            "CUR",
        );
        grid.draw("CUR", position, offset);
        grid.slots.into_iter().flatten().collect()
    }

    #[test]
    fn the_edited_product_is_last_or_before_its_position() {
        assert_eq!(shown(3, "", 0), ["P1", "P2", "P3", "CUR"]);
        assert_eq!(shown(3, "P2", 0), ["P1", "CUR", "P2", "P3"]);
        assert_eq!(shown(7, "", 5), ["P6", "P7", "CUR"]);
        let full = shown(25, "", 0);
        assert_eq!((full.len(), full[19].as_str()), (20, "P20"));
        let full = shown(19, "P5", 0);
        assert_eq!((full.len(), full[4].as_str()), (20, "CUR"));
        assert_eq!(full[19], "P19");
        assert_eq!(shown(20, "P20", 0)[18..], ["P19", "CUR"]);
        assert_eq!(shown(18, "", 0).len(), 19, "no old button is left");
    }

    #[test]
    fn an_empty_list_changes_no_button() {
        let mut grid = WarehouseGrid::default();
        grid.set_products(Vec::new(), "CUR");
        assert!(grid.products.is_empty());
    }

    #[test]
    fn regions_choose_label_and_background() {
        let label = |raw| warehouse_region_label(raw, &|token| format!("<{token}>"));
        assert_eq!(label("Moderate;Colony01"), "<Moderate>, <Colony01>");
        assert_eq!(label(""), "");
        assert_eq!(
            warehouse_region_backdrop("Colony01;Arctic"),
            "back_colony01.bmp"
        );
        assert_eq!(
            warehouse_region_backdrop("Moderate;Africa"),
            "back_moderate.bmp"
        );
        assert_eq!(warehouse_region_backdrop(""), "back_factory.bmp");
    }
}
