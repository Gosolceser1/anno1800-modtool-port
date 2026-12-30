//! The lists and the buttons that choose objects.

use super::*;

impl ItemApp {
    pub(super) fn add_row(&self, list: &str, cells: &[&str]) {
        let cells: Vec<String> = cells.iter().map(|cell| (*cell).to_owned()).collect();
        self.form.listview_add_row(list, &cells);
    }

    /// `SCOLONSTRINGTOLISTVIEW` / `PASSIVETRADESTRINGTOLISTVIEW` (49348) for
    /// `GUID` or `name->GUID` entries.
    pub(super) fn add_objects(&self, list: &str, entries: &[String]) {
        for entry in entries {
            let (name, guid) = match entry.rsplit_once("->") {
                Some((name, guid)) => (name.replace("].xml", ""), guid.trim()),
                None => (self.text_for(entry), entry.trim()),
            };
            let known = (0..self.form.listview_count(list))
                .any(|row| self.form.listview_cell(list, row, 1).trim() == guid);
            if known || guid.is_empty() {
                continue;
            }
            let weight = match list {
                "$LORIGINSLIST" => self.origin_weight(guid, None),
                _ => None,
            };
            match weight {
                Some(weight) => self.add_row(list, &[&name, guid, &weight]),
                None => self.add_row(list, &[&name, guid]),
            }
        }
    }

    /// `QREFRESHLIST` behind the trader and target buttons: adds the objects,
    /// with Shift it replaces the list.
    pub(super) fn fill_list(&self, list: &str, folders: &[&str], only: &str, replace: bool) {
        if replace || shift_pressed() {
            self.form.listview_clear(list);
        }
        self.tools().add_folders(&self.form, list, folders, only);
    }

    pub(super) fn selected_cell(&self, list: &str, column: usize) -> String {
        self.form
            .listview_selected(list)
            .map(|row| self.form.listview_cell(list, row, column))
            .unwrap_or_default()
    }

    /// `GETOBJECTPERCENT` with this editor's data.
    pub(super) fn ask_percent(
        &mut self,
        object: &str,
        percent: &str,
        show_percent: bool,
    ) -> Option<(String, String)> {
        pick_object_percent(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            PRODUCTS,
            object,
            percent,
            show_percent,
        )
        .filter(|(object, _)| !object.trim().is_empty())
    }

    /// `GETOBJECTREPLACE` and its row.
    pub(super) fn ask_replacement(&mut self, old: &str, new: &str) -> Option<[String; 4]> {
        let (old, new) = pick_object_replace(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            PRODUCTS,
            old,
            new,
        )
        .filter(|(old, _)| !old.trim().is_empty())?;
        Some([self.text_for(&old), self.text_for(&new), old, new])
    }

    /// 72876-72960: change the selected row of a list.
    pub(super) fn double_click(&mut self, list: &str) {
        let Some(row) = self.form.listview_selected(list) else {
            return;
        };
        let cells: Vec<String> = match list {
            "$LORIGINSLIST" => {
                let guid = self.selected_cell(list, 1);
                if self.template_of(&guid) == WEIGHTED_POOL {
                    let weight = match self.selected_cell(list, 2) {
                        weight if weight.trim().is_empty() => "50".to_owned(),
                        weight => weight,
                    };
                    if let Some(weight) = self.ask("Probability:", &weight, false) {
                        self.form.listview_set_cell(list, row, 2, &weight);
                    }
                }
                return;
            }
            "$LCRAFTITEMS" | "$LGUILDHOUSEACTIONS" | "$LNEEDBONUS" => {
                let (object, amount) = (self.selected_cell(list, 2), self.selected_cell(list, 1));
                let need = list == "$LNEEDBONUS";
                let amount = if need {
                    amount.trim_end_matches('%').trim()
                } else {
                    amount.trim()
                };
                let Some((object, mut amount)) = self.ask_percent(&object, amount, need) else {
                    return;
                };
                if need {
                    amount.push_str(" %");
                } else if list == "$LGUILDHOUSEACTIONS" && !amount.contains('/') {
                    let number = autoit_int(&amount);
                    amount = format!("{number}/{}", number + 3);
                }
                vec![self.text_for(&object), amount, object]
            }
            "$LREPLACE" => {
                let (old, new) = (self.selected_cell(list, 2), self.selected_cell(list, 3));
                match self.ask_replacement(&old, &new) {
                    Some(cells) => cells.to_vec(),
                    None => return,
                }
            }
            _ => return,
        };
        self.form.listview_delete_selected(list);
        self.form.listview_add_row(list, &cells);
    }

    /// 72790-72825: the kind of the list under the mouse.
    pub(super) fn show_list_tip(&mut self) {
        let front = unsafe { GetForegroundWindow() } == self.form.hwnd;
        let hovered = ["$LORIGINSLIST", "$LTARGETLIST"]
            .into_iter()
            .filter(|_| front)
            .find_map(|list| Some((list, self.form.listview_row_at_mouse(list)?)));
        if hovered == self.hovered {
            return;
        }
        for (list, _) in self.hovered.into_iter().chain(hovered) {
            self.form.update_tip(list, "");
        }
        self.hovered = hovered;
        let Some((list, row)) = hovered else {
            return;
        };
        let mut tip = self.template_of(&self.form.listview_cell(list, row, 1));
        if list == "$LORIGINSLIST" && tip == WEIGHTED_POOL {
            let weight = match self.form.listview_cell(list, row, 2) {
                weight if weight.is_empty() => "50".to_owned(),
                weight => weight,
            };
            tip = format!(
                "{tip}\r\n{} {weight}\r\n{}",
                translate(self.lang, "Probability:"),
                translate(self.lang, "Double click to change")
            );
        }
        self.form.update_tip(list, &tip);
        unsafe { SendMessageW(self.form.tooltip_hwnd(), TTM_POP, 0, 0) };
    }

    /// `$BTRESEARCHORIGINLIST` (73325)
    pub(super) fn add_research_origin(&mut self) {
        let rarity = self.form.combo_selected("$CBRARITY").unwrap_or(0);
        if rarity == 0 {
            let text = translate(self.lang, "We need at least a level UNCOMMON item.");
            self.tools().info(&text, 0, COL_BACK);
            return;
        }
        let template = self.form.text("$BTTEMPLATE");
        let list = research_list(&template, &self.form.text("$CBITEMTYPE"), RARITIES[rarity]);
        let Some(files) = self.resources.editor_files.as_ref() else {
            return;
        };
        // FileFindFirstFile("?????? [<list>*.xml")
        let guid = fs::read_dir(files.join("_tAll"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|file| file.file_name().into_string().ok())
            .filter(|name| {
                let name = name.to_lowercase();
                name.split_once(" [").is_some_and(|(guid, rest)| {
                    guid.len() == 6 && rest.starts_with(&list.to_lowercase())
                })
            })
            .min()
            .and_then(|name| Some(name.split_once(" [")?.0.to_owned()));
        if let Some(guid) = guid {
            self.add_objects("$LORIGINSLIST", &[guid]);
        }
    }

    pub(super) fn trader(&self, only: &str) {
        self.fill_list("$LORIGINSLIST", &TRADERS, only, false);
    }

    pub(super) fn default_targets(&self, folder: &str) {
        self.fill_list("$LTARGETLIST", &[folder], "", false);
    }

    /// Buttons that show an object.
    pub(super) fn pick_object(&mut self, button: &str, hidden: &str) {
        let request = match button {
            "$BTREPLACEWORKFORCE" => QuickRequest::new("_lWorkforce", 0),
            "$BTADDFERTILITY" => QuickRequest::new("#_lFertility", 0),
            "$LREMOVE" => QuickRequest::new("#_pProduct", 3),
            "$BTPROVIDEPRODUCT" | "$BTPROVIDEBUILDING" => QuickRequest::new(PRODUCTS, 3),
            _ => QuickRequest::new("#_sShips", 3),
        };
        if let Some(guid) = self.quick_load(&request).into_iter().next() {
            self.form.set_text(button, &self.text_for(&guid));
            self.form.set_text(hidden, &guid);
        }
    }

    /// `CHECKEXPEDITION` (51902)
    pub(super) fn pick_expedition(&mut self, slot: &str) {
        let tools = crate::editor_tools::Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: self.loaded.as_ref(),
        };
        if let Some(pick) = pick_expedition(&mut self.picker_seam, &tools) {
            let form = &self.form;
            form.set_text(&format!("$BTEXP{slot}"), &pick.label);
            if let Some(attribute) = pick.attribute {
                form.set_text(&format!("$IEXPGUID{slot}"), &attribute);
            }
            form.set_text(&format!("$IEXP{slot}"), pick.amount);
        }
    }

    /// `$BTADDITIONAL` (73444)
    pub(super) fn add_products(&mut self) {
        let picked = self.quick_load(&QuickRequest::new(PRODUCTS, 1).multi());
        let amount = autoit_int(&self.form.text("$IADDPRODUCT"));
        let amount = if amount == 0 { 1 } else { amount };
        for good in picked {
            let mut cycle = autoit_int(&self.form.text("$ICYCLE"));
            if cycle == 0 || self.form.is_checked("$CRANDOMRATIO") {
                cycle = random_cycle();
            }
            let ratio = format!("{amount}/{cycle}");
            let name = self.text_for(&good);
            self.add_row("$LGUILDHOUSEACTIONS", &[&name, &ratio, &good]);
        }
    }

    /// `$BTREMOVEMODE` (72936): the item adds an input good instead of
    /// removing one.
    pub(super) fn switch_remove_mode(&mut self) {
        let list = "$LREPLACE";
        let add = autoit_int(&self.form.text("$IREMOVEAMOUNT")) < 0;
        let rows: Vec<usize> = (0..self.form.listview_count(list))
            .filter(|&row| {
                REMOVE_MODE_GOODS.contains(&self.form.listview_cell(list, row, 2).as_str())
            })
            .collect();
        if !add {
            for row in rows.into_iter().rev() {
                self.form.listview_delete_row(list, row);
            }
        } else if rows.is_empty() {
            let mut product = self.form.text("$LREMOVEGUID").trim().to_owned();
            if autoit_int(&product) == 0 {
                product = "1010222".to_owned();
            }
            let name = self.text_for(&product);
            for good in REMOVE_MODE_GOODS {
                self.add_row(list, &[&self.text_for(good), &name, good, &product]);
            }
            self.form.set_text("$LREMOVEGUID", &product);
            self.form.set_text("$LREMOVE", &name);
        }
        self.form
            .set_text("$IREMOVEAMOUNT", if add { "1" } else { "-1" });
        form::show_remove_mode(&self.form, &self.resources);
    }

    /// `$BTNEWLIST` (73009): the new list becomes a target of the item.
    pub(super) fn new_effect_list(&mut self) {
        let mods_root = crate::paths::new_mods_dir(&self.resources);
        let free_guid = || self.free_guid(&[&self.guid()]);
        let mut options = crate::effectlist_ui::EffectListOptions::new(&self.texts);
        options.loaded = self.loaded.as_ref();
        options.editor_files = self.resources.editor_files.as_deref();
        options.mods_root = Some(mods_root.as_path());
        options.free_guid = Some(&free_guid);
        let created = crate::effectlist_ui::effect_list_dialog(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &options,
        );
        if let Some(guid) = created {
            if let Some(loaded) = self.loaded.as_mut() {
                loaded.refresh_mods();
            }
            if let Ok(guid) = guid.parse() {
                crate::dialogs::add_used_guid(guid);
            }
            self.add_objects("$LTARGETLIST", &[guid]);
            let text = translate(self.lang, "Success.");
            self.tools().info(&text, 800, COL_GREEN);
        }
    }

    /// `$BTPEEK` (66897)
    pub(super) fn peek_target_list(&mut self) {
        let rows = crate::object_picks::traced_list_rows(&self.form, "$LTARGETLIST", 1);
        if rows.is_empty() || crate::object_picks::capture_peek_rows(&mut self.picker_seam, &rows) {
            return;
        }
        crate::effectlist_ui::peek_list_rows(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            &rows,
            self.resources.editor_files.as_deref(),
        );
    }
}

/// Name of the research list for an item (73327-73368).
fn research_list(template: &str, item_type: &str, rarity: &str) -> String {
    let template = template.to_lowercase();
    let base = [
        ("guildhouseitem", "Prod"),
        ("harborofficeitem", "Harbour"),
        ("townhallitem", "City"),
        ("vehicleitem", "Harbour"),
        ("shipspecialist", "Harbour"),
    ]
    .into_iter()
    .find(|(name, _)| template.contains(name));
    let Some((_, base)) = base else {
        return "AnimalsHigh".to_owned();
    };
    let kind = match item_type.trim() {
        "Normal" => "Tech",
        "Specialist" => "Talent",
        _ => "",
    };
    format!("{base}{kind}{rarity}")
}

/// `Random(2, 10, 1)`
fn random_cycle() -> i64 {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    2 + time.map_or(0, |time| i64::from(time.subsec_nanos() / 100 % 9))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn research_lists() {
        let list = research_list("GuildhouseItem", "Specialist", "Epic");
        assert_eq!(list, "ProdTalentEpic");
        let list = research_list("VehicleItem", "Normal", "Rare");
        assert_eq!(list, "HarbourTechRare");
        assert_eq!(
            research_list("CultureItem", "Animal", "Rare"),
            "AnimalsHigh"
        );
    }
}
