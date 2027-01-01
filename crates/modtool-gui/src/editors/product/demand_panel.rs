//! The controls of the population demands (`$PRODPOP*`).

use super::*;

/// `SHOWINFOMSG("", "err: saveDemandValues() " & $SFILE)` (50100): the
/// original's first line, then the file and reason of the port error.
fn save_demand_error_notice(error: &str) -> String {
    let detail = error
        .strip_prefix("err: saveDemandValues()")
        .unwrap_or(error)
        .trim_start_matches([':', ' ']);
    if detail.is_empty() {
        "err: saveDemandValues()".to_owned()
    } else {
        format!("err: saveDemandValues()\r\n{detail}")
    }
}

impl ProductApp {
    /// `LOADPRODUCTXML` → `REFRESHDEMAND(0)` (50421) + `REFRESHDEMANDVALUES`
    /// (50199–50270): rebuild the demand editor for the current model.
    pub(super) fn refresh_demand_panel(&mut self) {
        let Some(model) = self.model.as_ref() else {
            self.demand = None;
            return;
        };
        let guid = model.guid.clone();
        let is_abstract = model.abstract_good;
        let layout = demand_layout(&self.resources);
        let mut demand = demand::PopulationDemandEditor::new(layout);
        demand.reload_texts(&self.resources, self.lang);
        demand.set_product_guid(&guid);
        demand.set_abstract(is_abstract);
        self.demand = Some(demand);
        self.reload_demand_rows();
    }

    /// Sync `$IGUID` / `$CISABSTRACT` into the demand editor state.
    pub(super) fn demand_set_current(&mut self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let guid = model.guid.clone();
        let is_abstract = model.abstract_good;
        if let Some(demand) = self.demand.as_mut() {
            demand.set_product_guid(&guid);
            demand.set_abstract(is_abstract);
        }
    }

    pub(super) fn render_demand_rows(&self, rows: &[demand::DemandRow]) {
        let form = &self.form;
        form.listview_clear("$PRODPOP_LRESIDENTSLIST");
        form.listview_clear_row_colors("$PRODPOP_LRESIDENTSLIST");
        for (index, row) in rows.iter().enumerate() {
            let cells: Vec<String> = row.cells().iter().map(|cell| (*cell).to_owned()).collect();
            form.listview_add_row("$PRODPOP_LRESIDENTSLIST", &cells);
            if let Some(colour) = row.colour {
                form.listview_set_row_color("$PRODPOP_LRESIDENTSLIST", index, colour as u32);
            }
        }
        // A new row widens its columns: the GUIDs stay hidden (50175).
        for (column, width) in demand::RESIDENT_LIST_COLUMN_WIDTHS.into_iter().enumerate() {
            form.listview_set_column_width("$PRODPOP_LRESIDENTSLIST", column, width);
        }
    }

    /// `REFRESHDEMAND(0)` (50327–50369): rebuild `$PRODPOP_LRESIDENTSLIST`, select the first row
    /// and show its values. The original shows the amount of the last row instead (50349), so a
    /// save gives it to the first one; only after "Reset" it reads the values again (71687).
    pub(super) fn reload_demand_rows(&mut self) {
        let result = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.refresh_demand()
        };
        match result {
            Ok(report) => {
                self.render_demand_rows(&report.rows);
                let selected = self
                    .demand
                    .as_ref()
                    .and_then(|demand| demand.selected_population())
                    .and_then(|guid| {
                        report
                            .rows
                            .iter()
                            .position(|row| row.population_guid == guid)
                    });
                if let Some(index) = selected {
                    self.form.listview_select("$PRODPOP_LRESIDENTSLIST", index);
                }
                self.render_demand_values();
            }
            Err(_) => {
                self.render_demand_rows(&[]);
            }
        }
    }

    /// `REFRESHDEMANDVALUES()` (50199–50270): caption, inputs, enable state
    /// and button images for the selected population.
    pub(super) fn render_demand_values(&mut self) {
        let view = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            match demand.refresh_demand_values() {
                Ok(view) => view,
                Err(_) => return,
            }
        };
        let colour = self
            .demand
            .as_ref()
            .filter(|demand| demand.selected_population().is_some())
            .map(|demand| demand.amount_colour() as u32);
        let form = &self.form;
        form.set_bk_color_var(
            "$PRODPOPVALUES[1]",
            Some(colour.unwrap_or(demand::COL_BACKCOLOR as u32)),
        );
        form.set_text("$PRODPOPLABELS[0]", &view.category.label(self.lang));
        for index in 1..=9usize {
            form.set_text(&format!("$PRODPOPVALUES[{index}]"), view.values.get(index));
            form.set_enabled_var(
                &format!("$PRODPOPLABELS[{index}]"),
                view.controls.inputs_enabled,
            );
            form.set_enabled_var(
                &format!("$PRODPOPVALUES[{index}]"),
                if index == 1 {
                    view.controls.amount_enabled
                } else {
                    view.controls.inputs_enabled
                },
            );
        }
        form.set_image(
            "$PRODPOP_BTRATEDOWN1",
            &self.resources,
            view.controls.rate_down1_image,
        );
        form.set_image(
            "$PRODPOP_BTRATEDOWN2",
            &self.resources,
            view.controls.rate_down2_image,
        );
        form.set_image(
            "$PRODPOP_BTRATEUP1",
            &self.resources,
            view.controls.rate_up1_image,
        );
        form.set_image(
            "$PRODPOP_BTRATEUP2",
            &self.resources,
            view.controls.rate_up2_image,
        );
        form.set_image(
            "$PRODPOP_BTDELCONSUMER",
            &self.resources,
            view.controls.delete_image,
        );
    }

    /// `SAVEDEMANDVALUES` (50093): store the values and show the new sums.
    pub(super) fn save_demand_values(&mut self) {
        let result = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.save_demand_values()
        };
        let report = match result {
            Ok(report) => report,
            Err(error) => {
                // 50099-50101: the original names the file it could not open.
                let show = self.demand.as_ref().is_some_and(|demand| {
                    demand.selected_population().is_some()
                        && !demand.product_guid().trim().is_empty()
                });
                if show {
                    self.messages.info(
                        self.form.hwnd,
                        &save_demand_error_notice(&error),
                        0,
                        demand::COL_BACKCOLOR as u32,
                    );
                }
                return;
            }
        };
        let colour = self
            .demand
            .as_ref()
            .map_or(demand::COL_BACKCOLOR, |demand| demand.amount_colour());
        let form = &self.form;
        form.set_text("$PRODPOPLABELS[0]", &report.category.label(self.lang));
        form.set_bk_color_var("$PRODPOPVALUES[1]", Some(colour as u32));
        const LIST: &str = "$PRODPOP_LRESIDENTSLIST";
        for index in 0..form.listview_count(LIST) {
            let guid = form.listview_cell(LIST, index, 1);
            if let Some(row) = report.rows.iter().find(|row| row.population_guid == guid) {
                form.listview_set_cell(LIST, index, 2, &row.text);
                if let Some(colour) = row.colour {
                    form.listview_set_row_color(LIST, index, colour as u32);
                }
            }
        }
        self.update_demand_preview();
    }

    /// `UPDATEDEMANDPREVIEW($SELID)` (74938–74998) on the open panel, if any.
    pub(super) fn update_demand_preview(&mut self) {
        let update = {
            let (Some(demand), Some(panel)) = (self.demand.as_ref(), self.demand_preview.as_mut())
            else {
                return;
            };
            demand.update_preview(panel)
        };
        if let Err(error) = update {
            eprintln!("warning: demand preview update failed: {error}");
        }
    }

    /// `$DEFPOPULATION` (71704–71710): `CREATEDEMANDPREVIEW` → if a row is
    /// selected `UPDATEDEMANDPREVIEW($SELID)` → `@SW_SHOW`.
    pub(super) fn open_demand_preview(&mut self) {
        if self.demand_preview.is_some() {
            self.update_demand_preview();
            return;
        }
        let opened = {
            let Some(demand) = self.demand.as_ref() else {
                return;
            };
            demand.open_preview(self.form.hwnd, self.lang, &self.resources)
        };
        match opened {
            Ok(panel) => self.demand_preview = Some(panel),
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the demand preview: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `ADDCONSUMER` (50156) and `REFRESHDEMAND` (71675)
    pub(super) fn add_demand_consumers(&mut self) {
        let picked = self.quick_load(&QuickRequest::new("_lPopulation", 1).multi());
        let Some(demand) = self.demand.as_mut() else {
            return;
        };
        match demand.add_consumer(&picked) {
            Ok(report) if report.added.is_empty() => {}
            Ok(_) => {
                self.reload_demand_rows();
                self.update_demand_preview();
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
            }
        }
    }

    /// `DELCONSUMER` (50175–50194, 71676–71678).
    pub(super) fn delete_demand_consumer(&mut self) {
        let Some(demand) = self
            .demand
            .as_mut()
            .filter(|demand| demand.selected_population().is_some())
        else {
            return;
        };
        match demand.delete_consumer() {
            Ok(report) => {
                self.render_demand_rows(&report.rows);
                if let Some(index) = report.selected_index {
                    if index < report.rows.len() {
                        self.form.listview_select("$PRODPOP_LRESIDENTSLIST", index);
                    }
                }
                self.render_demand_values();
                self.update_demand_preview();
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
            }
        }
    }

    /// `$PRODPOP_BTRESETCONSUMER` (71679-71688): the game's demands again, with
    /// the changes of the installed mods.
    pub(super) fn reset_demand_consumer(&mut self) {
        let Some(demand) = self.demand.as_mut() else {
            return;
        };
        let Some(population) = demand.selected_population().map(str::to_owned) else {
            return;
        };
        // The game data has no file for this step (`PopulationLevel7\org`).
        let _ = demand.reset_population(&population);
        if crate::program::paths::uses_home() {
            let home = crate::program::paths::home(&self.resources);
            crate::data::save_tools::refresh_build_menus(&self.resources, &home);
        }
        self.reload_demand_rows();
        self.update_demand_preview();
    }

    /// Rate buttons (71563-71603): the rate changes as long as the button is
    /// held down.
    pub(super) fn change_demand_amount(&mut self, var: &str) {
        let mut changed = false;
        while let Some(amount) = self
            .demand
            .as_mut()
            .and_then(|demand| demand.apply_rate_button(var, false))
        {
            changed = true;
            self.form.set_text("$PRODPOPVALUES[1]", &amount);
            if !button_held(&self.form, var) {
                break;
            }
            self.form.repaint("$PRODPOPVALUES[1]");
            std::thread::sleep(Duration::from_millis(40));
        }
        if changed {
            self.save_demand_values();
        }
    }

    pub(super) fn commit_demand_value(&mut self, var: &str) {
        let Some(index) = var
            .strip_prefix("$PRODPOPVALUES[")
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|index| index.parse::<usize>().ok())
        else {
            return;
        };
        let value = self.form.text(var);
        let Some(demand) = self.demand.as_mut() else {
            return;
        };
        if demand.value(index) != value && demand.set_value(index, value) {
            self.save_demand_values();
        }
    }

    pub(super) fn select_demand_row_from_list(&mut self) {
        let Some(row) = self.form.listview_selected("$PRODPOP_LRESIDENTSLIST") else {
            return;
        };
        let guid = self.form.listview_cell("$PRODPOP_LRESIDENTSLIST", row, 1);
        if guid.is_empty() {
            return;
        }
        let selected = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.select_population(&guid)
        };
        if selected {
            self.render_demand_values();
        }
    }

    /// Double click on a population (71615-71625)
    pub(super) fn ask_residents_max(&mut self) {
        let Some(current) = self.demand.as_ref().and_then(|demand| {
            let guid = demand.selected_population()?;
            Some(demand.residents_max(guid).to_string())
        }) else {
            return;
        };
        let Some(value) = self.ask("Enter max. residents", &current, true) else {
            return;
        };
        let Some(demand) = self.demand.as_mut() else {
            return;
        };
        match demand.set_selected_residents_max(&value) {
            Ok(_) => {
                self.reload_demand_rows();
                self.update_demand_preview();
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
            }
        }
    }
}
