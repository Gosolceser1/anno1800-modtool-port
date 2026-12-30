//! Warehouse lists of the product and the grid with their products.

use super::*;
use crate::object_icon::DEFAULT_BACKDROP;

impl ProductApp {
    /// The list sorts its rows by name; they are saved in that order (48779,
    /// 56137).
    pub(super) fn show_warehouse_rows(&mut self, rows: &[WarehouseRow]) {
        self.form.listview_clear("$LPRODUCTLISTS");
        self.form.listview_clear_row_colors("$LPRODUCTLISTS");
        for row in rows {
            self.form.listview_add_row(
                "$LPRODUCTLISTS",
                &[row.list.clone(), row.id.clone(), row.pos.clone()],
            );
        }
        self.sync_warehouse_model_from_listview();
    }

    /// The first row shows its products after loading (50424).
    pub(super) fn select_first_product_list(&mut self) {
        if self.form.listview_count("$LPRODUCTLISTS") > 0 {
            self.form.listview_select("$LPRODUCTLISTS", 0);
        }
        self.warehouse_row = None;
        self.select_warehouse_row();
    }

    /// Selecting a list draws its products (71642: `UPDATEWAREHOUSE(-1)`).
    pub(super) fn select_warehouse_row(&mut self) {
        let row = self.form.listview_selected("$LPRODUCTLISTS").map(|index| {
            let cells = self.form.listview_cells("$LPRODUCTLISTS", index, 3);
            (index, cells.get(1).cloned().unwrap_or_default())
        });
        if row.is_none() || row == self.warehouse_row {
            return;
        }
        self.warehouse_row = row;
        self.update_warehouse(-1);
    }

    /// `UPDATEWAREHOUSE($OFFSET)` (57565-57603).
    pub(super) fn update_warehouse(&mut self, offset: i32) {
        let cells = self
            .form
            .listview_selected("$LPRODUCTLISTS")
            .map(|index| self.form.listview_cells("$LPRODUCTLISTS", index, 3))
            .unwrap_or_default();
        let cell = |column: usize| cells.get(column).cloned().unwrap_or_default();
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let mut offset = usize::try_from(offset).ok();
        if self.warehouse.products.is_empty() {
            offset = None;
        }
        let current = self.form.text("$IGUID");
        if offset.is_none() {
            if cell(1).is_empty() {
                return;
            }
            let products = warehouse_list_products(loaded, &cell(1));
            self.warehouse.set_products(products, &current);
            if self.warehouse.products.is_empty() {
                return;
            }
        }
        self.warehouse_offset = offset.unwrap_or(0) as i32;
        self.warehouse.draw(&current, &cell(2), offset.unwrap_or(0));
        self.draw_warehouse();
    }

    pub(super) fn draw_warehouse(&self) {
        let current = self.current_icon_path().unwrap_or_default();
        let current_guid = self.form.text("$IGUID");
        for (index, slot) in self.warehouse.slots.iter().enumerate() {
            let var = format!("$MENUARR[{index}]");
            match slot {
                Some(guid) => {
                    let icons = self.icons();
                    icons.set_png(&self.form, &var, guid, DEFAULT_BACKDROP);
                    // `$DEFCURRENT = 1`: a new product shows `$CURRENTICON`.
                    if *guid == current_guid && icons.icon_file(guid).is_none() {
                        icons.set_icon_file(&self.form, &var, &current, DEFAULT_BACKDROP);
                    }
                }
                None => {
                    self.icons()
                        .set_res_png(&self.form, &var, "bt_empty_default.bmp");
                    self.form.set_text(&var, "");
                    self.form.update_tip(&var, "");
                }
            }
        }
    }

    /// `CHECKWAREHOUSE` (57552-57564): insert the product before the clicked
    /// one (column `Pos`).
    pub(super) fn click_warehouse_slot(&mut self, slot: usize) {
        let Some(row) = self.form.listview_selected("$LPRODUCTLISTS") else {
            return;
        };
        let guid = self.warehouse.slots[slot].clone().unwrap_or_default();
        self.form.listview_set_cell("$LPRODUCTLISTS", row, 2, &guid);
        self.sync_warehouse_model_from_listview();
        self.update_warehouse(self.warehouse_offset);
    }

    /// GUID shown by the warehouse button `target`.
    pub(super) fn warehouse_slot(&self, target: isize) -> Option<String> {
        let slot: usize = self
            .form
            .var_by_hwnd(target as HWND)?
            .strip_prefix("$MENUARR[")?
            .strip_suffix(']')?
            .parse()
            .ok()?;
        Some(self.warehouse.slots.get(slot)?.clone().unwrap_or_default())
    }

    /// The nine group buttons (71714-71745).
    pub(super) fn warehouse_show_list(&mut self, folder: &str) {
        self.tools()
            .show_folders(&self.form, "$LPRODUCTLISTS", &[folder]);
        self.sync_warehouse_model_from_listview();
        self.warehouse_row = None;
    }

    /// `$BTIMPORTPRODUCTLIST` (71724): take over the lists of another product.
    pub(super) fn import_product_lists(&mut self) {
        let picked = self.quick_load(&QuickRequest::new("#_pProducts", 1));
        let (Some(guid), Some(loaded)) = (picked.first(), self.loaded.as_ref()) else {
            return;
        };
        let rows = crate::product::collect_warehouse_rows(
            loaded,
            guid,
            self.resources.editor_files.as_deref(),
            &self.texts,
        );
        self.show_warehouse_rows(&rows);
        self.select_first_product_list();
    }

    /// `$BTADDPRODUCTLIST` (71729)
    pub(super) fn add_product_list(&mut self) {
        let request = QuickRequest {
            mode: 1,
            ..QuickRequest::new(
                "_lListModerate;_lListColony01;_lListArctic;_lListAfrica",
                -1,
            )
        };
        for picked in self.quick_load(&request) {
            let (name, guid) = picked.split_once("->").unwrap_or((&picked, ""));
            self.form
                .listview_add_row("$LPRODUCTLISTS", &[name.to_owned(), guid.to_owned()]);
        }
        self.sync_warehouse_model_from_listview();
    }

    /// Rebuild the model's warehouse rows from the live ListView, preserving
    /// the original `LVS_SORTASCENDING` display order and any edited Pos cells.
    pub(super) fn sync_warehouse_model_from_listview(&mut self) {
        let count = self.form.listview_count("$LPRODUCTLISTS");
        let mut rows = Vec::with_capacity(count);
        for index in 0..count {
            let cells = self.form.listview_cells("$LPRODUCTLISTS", index, 3);
            rows.push(crate::product::WarehouseRow {
                list: cells.first().cloned().unwrap_or_default(),
                id: cells.get(1).cloned().unwrap_or_default(),
                pos: cells.get(2).cloned().unwrap_or_default(),
            });
        }
        if let Some(model) = self.model.as_mut() {
            model.warehouse_rows = rows;
        }
    }

    /// `$BTREMOVEPRODUCTLIST` (71734)
    pub(super) fn warehouse_delete_selected(&mut self) {
        self.form.listview_delete_selected("$LPRODUCTLISTS");
        self.sync_warehouse_model_from_listview();
        self.warehouse_row = None;
    }

    pub(super) fn warehouse_clear(&mut self) {
        self.show_warehouse_rows(&[]);
        self.warehouse_row = None;
    }
}
