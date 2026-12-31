//! Changes to the demands.

use super::*;

impl PopulationDemandEditor {
    /// `SAVEDEMANDVALUES($TYPE)` (50093–50155).
    ///
    /// Writes the `$PRODPOPVALUES[1..9]` inputs into the selected
    /// population's `PopulationInputs/Item[Product=$IGUID]` in
    /// `Temp/Population/000000 [Demands].xml` (creating the item if needed),
    /// recomputes `SUM/MAX(!)` and row colours for every listed row, updates
    /// the `Basics`/`Luxury` caption rule and returns the population to pass
    /// to `UPDATEDEMANDPREVIEW` ([`update_preview`](Self::update_preview)).
    ///
    /// `Amount` is stored as `StringFormat("%1.8f", 1 / value)` (Tourists:
    /// `1 / (value / 20)`) unless `$CISABSTRACT` is checked, in which case
    /// `<Amount>` is removed.
    pub fn save_demand_values(&mut self) -> Result<DemandSaveReport, String> {
        let path = self.layout.working_demands_path();
        let Some(population) = self.selected_population.clone() else {
            let message = self.fail("err: saveDemandValues(): no population selected".to_owned());
            return Err(message);
        };
        if self.product_guid.trim().is_empty() {
            let message = self.fail("err: saveDemandValues(): empty product GUID".to_owned());
            return Err(message);
        }
        let product = self.product_guid.trim().to_owned();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = self.fail(format!(
                    "err: saveDemandValues() {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let mut doc = match Document::parse_bytes(&bytes) {
            Ok(doc) => doc,
            Err(error) => {
                let message = self.fail(format!(
                    "err: saveDemandValues() {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let Some(asset) = find_asset_by_guid(&doc, &population) else {
            let message = self.fail(format!(
                "err: saveDemandValues(): population {population} not found in {}",
                path.display()
            ));
            return Err(message);
        };
        let Some(values_node) = doc.child(asset, "Values") else {
            let message = self.fail(format!(
                "err: saveDemandValues(): population {population} has no <Values> in {}",
                path.display()
            ));
            return Err(message);
        };
        let level = match ensure_child(&mut doc, values_node, "PopulationLevel7") {
            Ok(node) => node,
            Err(error) => return Err(self.fail(format!("err: saveDemandValues(): {error}"))),
        };
        let inputs = match ensure_child(&mut doc, level, "PopulationInputs") {
            Ok(node) => node,
            Err(error) => return Err(self.fail(format!("err: saveDemandValues(): {error}"))),
        };
        let (item, item_created) = match find_item(&doc, inputs, &product) {
            Some(item) => (item, false),
            None => {
                // 50104–50107: create Item + Product under PopulationInputs.
                let item = match doc.new_element("Item") {
                    Ok(node) => node,
                    Err(error) => {
                        return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                    }
                };
                let product_node = match doc.new_element("Product") {
                    Ok(node) => node,
                    Err(error) => {
                        return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                    }
                };
                let text = doc.new_text(&product);
                if let Err(error) = doc.append_child(product_node, text) {
                    return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                }
                if let Err(error) = doc.append_child(item, product_node) {
                    return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                }
                if let Err(error) = doc.append_child(inputs, item) {
                    return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                }
                (item, true)
            }
        };
        let mut fields_written: Vec<&'static str> = Vec::new();
        let mut fields_removed: Vec<&'static str> = Vec::new();
        let mut amount_written: Option<String> = None;
        let mut notes: Vec<String> = Vec::new();
        for q in 1..=9usize {
            let tag = POP_XML_TAGS[q];
            let new_value: Option<String> = if q == POPVAL_AMOUNT {
                if self.is_abstract {
                    None
                } else {
                    let raw = self.values.amount.trim();
                    // The window shows a rounded rate; as long as nobody changes it, the exact
                    // amount stays. The original saves the rounded one.
                    let exact = doc
                        .child_text(item, tag)
                        .filter(|amount| {
                            amount_display_value(amount, &population).as_deref() == Some(raw)
                        })
                        .map(|amount| amount.trim().to_owned());
                    match exact.or_else(|| amount_save_value(raw, &population)) {
                        Some(text) => Some(text),
                        None => {
                            notes.push(format!(
                                "consumption rate {raw:?} is empty/zero/non-numeric; <Amount> removed instead of dividing by zero"
                            ));
                            None
                        }
                    }
                }
            } else {
                let raw = self.values.get(q).trim();
                if raw.is_empty() {
                    None
                } else {
                    Some(raw.to_owned())
                }
            };
            // `_XMLREPLACE` (54366–54369): delete the existing child node(s),
            // then append the new node with its value at the end of <Item>.
            let existing: Vec<NodeId> = doc
                .children(item)
                .filter(|child| doc.name(*child) == Some(tag))
                .collect();
            let had_existing = !existing.is_empty();
            for child in existing {
                if let Err(error) = doc.remove(child) {
                    return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                }
            }
            match &new_value {
                Some(text) => {
                    if let Err(error) = append_leaf(&mut doc, item, tag, text) {
                        return Err(self.fail(format!("err: saveDemandValues(): {error}")));
                    }
                    fields_written.push(tag);
                    if q == POPVAL_AMOUNT {
                        amount_written = Some(text.clone());
                    }
                }
                None => {
                    if had_existing {
                        fields_removed.push(tag);
                    }
                }
            }
        }
        let after = match beautify_modops(&doc.to_string()) {
            Ok(xml) => xml.into_bytes(),
            Err(error) => return Err(self.fail(format!("err: saveDemandValues(): {error}"))),
        };
        let modified = after != bytes;
        if modified {
            if let Err(error) = write_atomic(&path, &after) {
                let message = self.fail(format!(
                    "err: saveDemandValues() {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        }
        let db = match DemandsDatabase::parse_bytes(&after) {
            Ok(db) => db,
            Err(error) => {
                let message = self.fail(format!(
                    "err: saveDemandValues(): written XML is invalid ({}): {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        // 50130–50146: recompute every listed row.
        let mut rows = std::mem::take(&mut self.rows);
        for row in &mut rows {
            let sum = db.demand_supply_sum(&row.population_guid);
            let max = demand_ui::residents_max(&self.layout, &row.population_guid);
            let balance = balance_of(sum, max);
            let suffix = if balance == SupplyBalance::Equal {
                ""
            } else {
                "(!)"
            };
            row.sum = sum;
            row.max = max;
            row.balance = balance;
            row.text = format!("{sum}/{max}{suffix}");
            row.colour = Some(row_colour_after_save(balance));
        }
        self.rows = rows;
        // 50147–50154: Basics when HappinessValue empty and SupplyWeight set,
        // otherwise Luxury.
        let supply = self.values.supply_weight.trim();
        let happiness = self.values.happiness_value.trim();
        self.category = if happiness.is_empty() && !supply.is_empty() {
            DemandCategory::Basics
        } else {
            DemandCategory::Luxury
        };
        self.last_error = None;
        Ok(DemandSaveReport {
            population_guid: population.clone(),
            product_guid: product,
            item_created,
            fields_written,
            fields_removed,
            amount_written,
            rows: self.rows.clone(),
            category: self.category,
            preview_population: Some(population),
            modified,
            bytes_written: after.len(),
            path,
            notes,
        })
    }

    /// `ADDCONSUMER()` (50156–50174) after the QuickLoad selection.
    ///
    /// Aborts without changes when any GUID is already listed (duplicate
    /// check 50161; the port pre-checks all GUIDs instead of leaving a
    /// partial add). Otherwise appends a row per GUID, clears the inputs, sets
    /// `HappinessValue = "5"` (and `Amount = "3600"` when not abstract) and
    /// runs `SAVEDEMANDVALUES(0)` for each of them. The caller then
    /// runs `REFRESHDEMAND(0)` (71675), i.e.
    /// [`refresh_demand`](Self::refresh_demand).
    pub fn add_consumer(&mut self, guids: &[String]) -> Result<DemandAddReport, String> {
        let guids: Vec<String> = guids
            .iter()
            .map(|guid| guid.trim().to_owned())
            .filter(|guid| !guid.is_empty())
            .collect();
        if guids.is_empty() {
            return Ok(DemandAddReport {
                added: Vec::new(),
                duplicates: Vec::new(),
                selected_population: self.selected_population.clone(),
                save: None,
                rows: self.rows.clone(),
                values: self.values.clone(),
                category: self.category,
                notes: vec!["no GUID selected".to_owned()],
            });
        }
        let duplicates: Vec<String> = guids
            .iter()
            .filter(|guid| self.rows.iter().any(|row| row.population_guid == **guid))
            .cloned()
            .collect();
        if !duplicates.is_empty() {
            return Ok(DemandAddReport {
                added: Vec::new(),
                duplicates: duplicates.clone(),
                selected_population: self.selected_population.clone(),
                save: None,
                rows: self.rows.clone(),
                values: self.values.clone(),
                category: self.category,
                notes: vec![format!(
                    "population(s) {} already listed; add aborted (50161)",
                    duplicates.join(", ")
                )],
            });
        }
        let db = DemandsDatabase::load(&self.layout.working_demands_path()).ok();
        for guid in &guids {
            let sum = db
                .as_ref()
                .map(|db| db.demand_supply_sum(guid))
                .unwrap_or(0);
            let max = demand_ui::residents_max(&self.layout, guid);
            let balance = balance_of(sum, max);
            self.rows.push(DemandRow {
                population_guid: guid.clone(),
                name: self.texts.text_for_id(guid),
                sum,
                max,
                balance,
                text: String::new(),
                colour: None,
            });
        }
        // 50164-50173. The original saves only the last population, and the
        // others are gone after the REFRESHDEMAND that follows.
        self.values.clear();
        self.values.happiness_value = "5".to_owned();
        if !self.is_abstract {
            self.values.amount = "3600".to_owned();
        }
        let mut save = None;
        for guid in &guids {
            self.selected_population = Some(guid.clone());
            save = Some(self.save_demand_values()?);
        }
        Ok(DemandAddReport {
            added: guids,
            duplicates: Vec::new(),
            selected_population: self.selected_population.clone(),
            save,
            rows: self.rows.clone(),
            values: self.values.clone(),
            category: self.category,
            notes: vec![
                "ADDCONSUMER cleared only $PRODPOPVALUES[0..8]; the hidden $PRODPOPVALUES[9] (RequiredToBeBuilding) is cleared too (fixed defect)".to_owned(),
            ],
        })
    }

    /// `DELCONSUMER()` (50175–50194).
    ///
    /// Deletes `Item[Product=$IGUID]` of the selected population from the
    /// working demands XML, removes the selected row from the list and clamps
    /// the selection (`While $SEL >= $COUNT: $SEL -= 1`, 50190–50192). The
    /// caller then runs `REFRESHDEMANDVALUES()` (71678), i.e.
    /// [`refresh_demand_values`](Self::refresh_demand_values).
    pub fn delete_consumer(&mut self) -> Result<DemandDeleteReport, String> {
        let Some(population) = self.selected_population.clone() else {
            let message = self.fail("err: delConsumer(): no population selected".to_owned());
            return Err(message);
        };
        if self.product_guid.trim().is_empty() {
            let message = self.fail("err: delConsumer(): empty product GUID".to_owned());
            return Err(message);
        }
        let product = self.product_guid.trim().to_owned();
        let path = self.layout.working_demands_path();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = self.fail(format!("err: delConsumer() {}: {error}", path.display()));
                return Err(message);
            }
        };
        let mut doc = match Document::parse_bytes(&bytes) {
            Ok(doc) => doc,
            Err(error) => {
                let message = self.fail(format!("err: delConsumer() {}: {error}", path.display()));
                return Err(message);
            }
        };
        let mut removed = false;
        if let Some(asset) = find_asset_by_guid(&doc, &population)
            && let Some(inputs) =
                doc.find_path(asset, &["Values", "PopulationLevel7", "PopulationInputs"])
            && let Some(item) = find_item(&doc, inputs, &product)
        {
            if let Err(error) = doc.remove(item) {
                let message = self.fail(format!("err: delConsumer(): {error}"));
                return Err(message);
            }
            removed = true;
        }
        let mut notes = Vec::new();
        if removed {
            let after = match beautify_modops(&doc.to_string()) {
                Ok(xml) => xml.into_bytes(),
                Err(error) => return Err(self.fail(format!("err: delConsumer(): {error}"))),
            };
            if after != bytes
                && let Err(error) = write_atomic(&path, &after)
            {
                let message = self.fail(format!("err: delConsumer() {}: {error}", path.display()));
                return Err(message);
            }
        } else {
            notes.push(format!(
                "population {population} has no item for product {product}; working file left unchanged"
            ));
        }
        let old_index = self
            .rows
            .iter()
            .position(|row| row.population_guid == population)
            .unwrap_or(0);
        if let Some(index) = self
            .rows
            .iter()
            .position(|row| row.population_guid == population)
        {
            self.rows.remove(index);
        }
        let selected_index = if self.rows.is_empty() {
            self.selected_population = None;
            None
        } else {
            let index = old_index.min(self.rows.len() - 1);
            self.selected_population = Some(self.rows[index].population_guid.clone());
            Some(index)
        };
        self.last_error = None;
        Ok(DemandDeleteReport {
            population_guid: population,
            removed_from_xml: removed,
            selected_index,
            selected_population: self.selected_population.clone(),
            rows: self.rows.clone(),
            controls: self.controls_state(),
            notes,
        })
    }

    /// Give `to` the demands of `from`, for a new object made from a product.
    /// Populations that already want `to` keep their values.
    pub fn copy_product(&self, from: &str, to: &str) -> Result<(), String> {
        let path = self.layout.working_demands_path();
        let describe = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let bytes = fs::read(&path).map_err(|error| describe(&error))?;
        let mut doc = Document::parse_bytes(&bytes).map_err(|error| describe(&error))?;
        let mut changed = false;
        for population in POPULATION_GUIDS {
            let Some(inputs) = find_asset_by_guid(&doc, population).and_then(|asset| {
                doc.find_path(asset, &["Values", "PopulationLevel7", "PopulationInputs"])
            }) else {
                continue;
            };
            let Some(item) = find_item(&doc, inputs, from) else {
                continue;
            };
            if find_item(&doc, inputs, to).is_some() {
                continue;
            }
            let copy = doc.clone_subtree(item).map_err(|error| describe(&error))?;
            if let Some(product) = doc.child(copy, "Product") {
                doc.set_text_content(product, to)
                    .map_err(|error| describe(&error))?;
            }
            doc.append_child(inputs, copy)
                .map_err(|error| describe(&error))?;
            changed = true;
        }
        if changed {
            write_atomic(&path, &doc.to_bytes())?;
        }
        Ok(())
    }

    /// `RESETPOPULATION($ID)` (50195–50198): find
    /// `EditorFiles/PopulationLevel7/org/<GUID> *.xml` and patch the working
    /// `Temp/Population/000000 [Demands].xml` with it (in-process
    /// `apply_menu_modops` instead of `xmltest.exe`).
    ///
    /// The Product editor's `$PRODPOP_BTRESETCONSUMER` handler then calls
    /// `UPDATEBUILDMENUS("", "", 1)`, `REFRESHDEMAND(0)` and
    /// `REFRESHDEMANDVALUES()` (71683–71687).
    pub fn reset_population(&mut self, population_guid: &str) -> Result<DemandResetReport, String> {
        let guid = population_guid.trim();
        if guid.is_empty() {
            let message = self.fail("err: RESETPOPULATION(): empty population GUID".to_owned());
            return Err(message);
        }
        let org_dir = self
            .layout
            .editor_files()
            .join("PopulationLevel7")
            .join("org");
        let Some(source_file) = modtool_features::object_files::find_by_id(&org_dir, guid, false)
        else {
            let message = self.fail(format!(
                "err: RESETPOPULATION({guid}): no reset file in {}",
                org_dir.display()
            ));
            return Err(message);
        };
        let patch_bytes = match fs::read(&source_file) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot read {}: {error}",
                    source_file.display()
                ));
                return Err(message);
            }
        };
        let patch = match Document::parse_bytes(&patch_bytes) {
            Ok(doc) => doc,
            Err(error) => {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot parse {}: {error}",
                    source_file.display()
                ));
                return Err(message);
            }
        };
        let path = self.layout.working_demands_path();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot read {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let mut doc = match Document::parse_bytes(&bytes) {
            Ok(doc) => doc,
            Err(error) => {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot parse {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        };
        let patch_report = apply_menu_modops(&mut doc, &patch);
        let after = doc.to_bytes();
        let changed = after != bytes;
        if changed {
            if let Err(error) = write_atomic(&path, &after) {
                let message = self.fail(format!(
                    "err: RESETPOPULATION({guid}): cannot write {}: {error}",
                    path.display()
                ));
                return Err(message);
            }
        }
        self.last_error = None;
        Ok(DemandResetReport {
            population_guid: guid.to_owned(),
            source_file: Some(source_file),
            ops_seen: patch_report.ops_seen,
            ops_applied: patch_report.ops_applied,
            ops_skipped_no_match: patch_report.ops_skipped_no_match,
            ops_skipped_unsupported: patch_report.ops_skipped_unsupported,
            changed,
            warnings: patch_report.warnings,
        })
    }

    /// `RESIDENTSMAX($POPGUID, $SET)` write part: returns the previous value
    /// (see `demand_ui::set_residents_max`). An empty `value` performs no
    /// write and returns the current value.
    pub fn set_residents_max(&mut self, population_guid: &str, value: &str) -> Result<i64, String> {
        demand_ui::set_residents_max(&self.layout, population_guid, value)
    }

    /// `$IDDBLCLK = 952` (71615–71625): set the selected population's
    /// `ResidentMax` to `value` and run `REFRESHDEMAND(0)` (50327).
    pub fn set_selected_residents_max(
        &mut self,
        value: &str,
    ) -> Result<DemandRefreshReport, String> {
        let Some(population) = self.selected_population.clone() else {
            let message = self.fail("err: RESIDENTSMAX(): no population selected".to_owned());
            return Err(message);
        };
        if let Err(error) = self.set_residents_max(&population, value) {
            let message = self.fail(format!("err: RESIDENTSMAX({population}): {error}"));
            return Err(message);
        }
        self.refresh_demand()
    }
}
