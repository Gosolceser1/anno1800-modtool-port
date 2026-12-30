//! Residents of the targets and the goods that supply them.

use super::*;

impl ItemApp {
    pub(super) fn population_folder(&self) -> PathBuf {
        let layout = demand_layout(&self.resources);
        if let Err(error) = crate::demand_ui::ensure_population_copy(&layout) {
            eprintln!("warning: {error}");
        }
        layout.population_temp_dir()
    }

    pub(super) fn residents_shown(&self) -> bool {
        self.form.tab_selected("$TAB1") == Some(RESIDENTS_PAGE)
    }

    /// `$TABREFRESH = 1` (73059-73108): which residents the targets contain.
    pub(super) fn refresh_residents(&mut self) {
        let form = &self.form;
        let targets: Vec<String> = (0..form.listview_count("$LTARGETLIST"))
            .map(|row| form.listview_cell("$LTARGETLIST", row, 1))
            .collect();
        let files = self.resources.editor_files.as_deref();
        let targets = crate::effectlist_ui::trace_guid_rows(&targets, files);
        let folder = self.population_folder();
        let residents = Residents::of(&targets, |kind| get_max_res_for_population(&folder, kind));
        for (kind, label) in RESIDENT_LABELS.into_iter().enumerate() {
            let found = residents.0[kind].is_some();
            form.set_enabled_var(label, found);
            form.set_checked(RESIDENT_CHECKBOXES[kind], found);
        }
        form.set_text("$IBASE", &residents.base().to_string());
        let color = if residents.valid() {
            10_547_360
        } else {
            15_769_760
        };
        form.set_bk_color_var("$BTBOOSTER", Some(color));
        self.residents = residents;
    }

    /// `ITEMHANDLECALC` (66764). Without a supply or known residents the
    /// original writes 0 and so loses the value; it stays as it is here.
    pub(super) fn calculate(&mut self) {
        self.refresh_residents();
        let supply = self.form.text("$ISUPPLYAMOUNT");
        if autoit_int(&supply) > 0 && self.residents.count() > 0 {
            let base = self.form.text("$IBASE");
            let goods = self.form.listview_count("$LRESIDENTBONUS");
            let result = item_handle_calc(self.residents.count(), &supply, &base, goods);
            self.form.set_text("$IRESIDENTSMAX", &result);
        }
    }

    /// `REFRESHTABRESIDENTS` (53034)
    pub(super) fn show_booster_result(&self) {
        let result = refresh_tab_residents(
            self.form.listview_count("$LRESIDENTBONUS") as i64,
            &self.form.text("$ISUPPLYAMOUNT"),
            &self.form.text("$IBASE"),
        );
        if let Some(result) = result {
            self.form.set_text("$IRESIDENTSMAX", &result.to_string());
        }
    }

    /// `GETBOTHNEEDS`
    pub(super) fn needs(&self, kind: usize) -> Vec<String> {
        needs_for_index(&demand_layout(&self.resources), kind)
            .map(|needs| needs.both())
            .unwrap_or_default()
    }

    /// `$BTBOOSTER` (73110-73235)
    pub(super) fn choose_boosters(&mut self) {
        self.calculate();
        if !self.residents.valid() {
            self.yes_no("You have chosen an invalid combination of residents", 2);
            return;
        }
        let choose = match self.yes_no("Choose different bonus goods?", 0) {
            YesNoResult::Yes => true,
            YesNoResult::No => false,
            YesNoResult::Cancel => return,
        };
        self.form.listview_clear("$LRESIDENTBONUS");
        let single = self.residents.count() == 1;
        let mut offer = Offer::default();
        for kind in 0..KINDS {
            if self.residents.0[kind].is_none() {
                continue;
            }
            let (goods, missing) = offer.next(&self.needs(kind), self.residents.goods(kind));
            if missing == 0 {
                continue;
            }
            let chosen = if choose {
                match self.ask_goods(kind, &goods, (!single).then_some(missing)) {
                    Some(chosen) => chosen,
                    None => break,
                }
            } else {
                goods.into_iter().take(missing).collect()
            };
            for good in chosen {
                if self.add_bonus_good(&good) {
                    offer.choose(&good);
                }
            }
            self.show_booster_result();
        }
    }

    /// Goods for one kind of residents; `count` = `None` allows any number.
    pub(super) fn ask_goods(
        &self,
        kind: usize,
        goods: &[String],
        count: Option<usize>,
    ) -> Option<Vec<String>> {
        let number = count.map_or(String::new(), |count| format!("{count} "));
        let subtitle = format!(
            "{} {number}{}",
            translate(self.lang, "Choose"),
            translate(self.lang, "object(s)")
        );
        self.tools()
            .choose(&Choice {
                title: &self.text_for(NEED_POPULATION_GUIDS[kind]),
                subtitle: &subtitle,
                entries: goods,
                numsel: count.map_or(1000, |count| count as i32),
                checkboxes: 1,
                width: 400,
                height: 300,
                sort: true,
                regions: false,
            })
            .filter(|chosen| !chosen.is_empty())
    }

    /// A row in `$LRESIDENTBONUS`; goods with the same name count as one.
    pub(super) fn add_bonus_good(&self, guid: &str) -> bool {
        let list = "$LRESIDENTBONUS";
        let name = self.text_for(guid);
        let known = (0..self.form.listview_count(list))
            .any(|row| self.form.listview_cell(list, row, 0) == name);
        if !known {
            self.add_row(list, &[&name, " ", guid]);
        }
        !known
    }

    /// The labels of the residents: what they need.
    pub(super) fn show_needs(&mut self, kind: usize) {
        let needs = self.needs(kind);
        self.tools().choose(&Choice {
            title: &self.text_for(NEED_POPULATION_GUIDS[kind]),
            subtitle: &translate(self.lang, "Basic demand"),
            entries: &needs,
            numsel: -1,
            checkboxes: 1,
            width: 400,
            height: 300,
            sort: true,
            regions: false,
        });
    }
}
