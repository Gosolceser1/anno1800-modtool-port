//! Between the controls and the product.

use super::*;

pub(super) fn create_product_form(
    resources: &Resources,
    lang: Lang,
    manual_guid: bool,
    x: Option<i32>,
    y: Option<i32>,
) -> Result<NativeForm, String> {
    let mut window = PRODUCT_WINDOW;
    window.title = APP_TITLE;
    NativeForm::create(
        &window,
        PRODUCT_CONTROLS,
        PRODUCT_MENUS,
        resources,
        lang,
        CreateOptions {
            position: match (x, y) {
                (Some(x), Some(y)) => Some((x, y)),
                _ => None,
            },
            owner: None,
            manual_guid,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        },
    )
}

impl ProductApp {
    /// Initial control state from `PRODUCT_EDITOR` (71460-71510):
    /// categories, civ levels, default texts, trigger radio and combos.
    pub(super) fn initialise_product_controls(&mut self) {
        let categories: Vec<String> = PRODUCT_CATEGORIES
            .iter()
            .map(|guid| self.texts.text_for_id(guid))
            .collect();
        self.form
            .combo_set_items("$CBCATEGORYPRODUCT", &categories, Some(0));
        let civ: Vec<String> = CIV_LEVELS.iter().map(|level| (*level).to_owned()).collect();
        self.form.combo_set_items("$CBCIVLEVEL", &civ, Some(0));
        self.form.set_text("$INAME", "New product");
        self.form
            .set_text("$IDESC", "A new product. Unknown features.");
        crate::editors::trigger_panel::show(&self.form, &self.resources, &self.empty_trigger());
        self.form.set_text("$LBAPPTITLE", "");
    }

    pub(super) fn empty_trigger(&self) -> TriggerState {
        TriggerState {
            bind: crate::editors::trigger_panel::bound(),
            ..TriggerState::default()
        }
    }

    pub(super) fn sync_form_from_model(&mut self) {
        let Some(model) = self.model.clone() else {
            return;
        };
        // Combo: insert items in $LPRODCATEGORIES order; select matching GUID.
        let categories: Vec<String> = model
            .category_options
            .iter()
            .map(|option| option.label.clone())
            .collect();
        let category_index = model
            .category_options
            .iter()
            .position(|option| option.guid == model.category_guid)
            .unwrap_or(0);
        self.form
            .combo_set_items("$CBCATEGORYPRODUCT", &categories, Some(category_index));
        let civ_index = model
            .civ_options
            .iter()
            .position(|item| item == &model.civ_level)
            .unwrap_or(0);
        self.form
            .combo_set_items("$CBCIVLEVEL", &model.civ_options, Some(civ_index));

        // Standard object.
        crate::data::load_helpers::show_guid(&self.form, &model.guid);
        self.form.set_text("$IGUID_D", &model.description_guid);
        self.form.set_text("$INAME", &model.name);
        self.form.set_text("$IDESC", &model.description);
        self.form.set_text("$IPRICE", &model.price);
        self.form.set_text("$ISTORAGELEVEL", &model.storage_level);
        self.form.set_text("$BTOBJID", &model.object_id);
        self.form.set_text("$BTTEMPLATE", &model.template);
        // UPDATEICON: background blend target is back_factory.bmp; the real
        // icon would come from modgraphics/<IconFilename> (not shipped in the
        // recovered distribution, like the original fallback).
        self.icons()
            .update_icon(&self.form, &model.icon_filename, "back_factory.bmp");

        // Regions / production / logistics checkboxes.
        let region_vars = ["$CMODERATE", "$CCOLONY01", "$CARCTIC", "$CAFRICA"];
        for (index, var) in region_vars.iter().enumerate() {
            self.form.set_checked(var, model.regions[index]);
        }
        let prod_vars = [
            "$CMODERATEPROD",
            "$CCOLONY01PROD",
            "$CARCTICPROD",
            "$CAFRICAPROD",
        ];
        for (index, var) in prod_vars.iter().enumerate() {
            self.form.set_checked(var, model.production_regions[index]);
        }
        self.form.set_checked("$CLOGRAIL", model.rail);
        self.form.set_checked("$CLOGSTREET", model.street);
        self.form.set_checked("$CLOGSTRATEGIC", model.strategic);
        self.form.set_checked("$CISABSTRACT", model.abstract_good);

        // Expedition.
        self.form.set_text("$IEXPBASEMORALE", &model.morale);
        for index in 0..6 {
            let slot = &model.expedition[index];
            let n = index + 1;
            self.form.set_text(&format!("$BTEXP{n}"), &slot.label);
            self.form.set_text(&format!("$IEXP{n}"), &slot.amount);
            self.form
                .set_text(&format!("$IEXPGUID{n}"), &slot.attribute);
        }

        self.show_warehouse_rows(&model.warehouse_rows);
        crate::editors::trigger_panel::show(&self.form, &self.resources, &model.trigger);
        // LBAPPTITLE is the original status label; after a successful bind it
        // is empty, like _CREATEIMAGELIST does.
        self.form.set_text("$LBAPPTITLE", "");
    }

    pub(super) fn commit_var(&mut self, var: &str) {
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let text = self.form.text(var);
        match var {
            "$INAME" => model.name = text,
            "$IDESC" => model.description = text,
            "$IPRICE" => model.price = text,
            "$IEXPBASEMORALE" => model.morale = text,
            "$IEXP1" | "$IEXP2" | "$IEXP3" | "$IEXP4" | "$IEXP5" | "$IEXP6" => {
                if let Some(slot) = var[5..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|number| model.expedition.get_mut(number - 1))
                {
                    slot.amount = text;
                }
            }
            "$CBCATEGORYPRODUCT" => {
                if let Some(option) = self
                    .form
                    .combo_selected(var)
                    .and_then(|index| model.category_options.get(index))
                {
                    model.category_guid.clone_from(&option.guid);
                }
            }
            "$CBCIVLEVEL" => {
                if let Some(level) = self
                    .form
                    .combo_selected(var)
                    .and_then(|index| model.civ_options.get(index))
                {
                    model.civ_level.clone_from(level);
                }
            }
            "$CMODERATE" => model.regions[0] = self.form.is_checked(var),
            "$CCOLONY01" => model.regions[1] = self.form.is_checked(var),
            "$CARCTIC" => model.regions[2] = self.form.is_checked(var),
            "$CAFRICA" => model.regions[3] = self.form.is_checked(var),
            "$CMODERATEPROD" => model.production_regions[0] = self.form.is_checked(var),
            "$CCOLONY01PROD" => model.production_regions[1] = self.form.is_checked(var),
            "$CARCTICPROD" => model.production_regions[2] = self.form.is_checked(var),
            "$CAFRICAPROD" => model.production_regions[3] = self.form.is_checked(var),
            "$CLOGRAIL" => model.rail = self.form.is_checked(var),
            "$CLOGSTREET" => model.street = self.form.is_checked(var),
            "$CLOGSTRATEGIC" => model.strategic = self.form.is_checked(var),
            "$CISABSTRACT" => model.abstract_good = self.form.is_checked(var),
            _ => {}
        }
    }

    /// Take all values of the window into the model, after a quick file or a
    /// right click changed them.
    pub(super) fn read_form(&mut self) {
        for var in [
            "$INAME",
            "$IDESC",
            "$IPRICE",
            "$IEXPBASEMORALE",
            "$IEXP1",
            "$IEXP2",
            "$IEXP3",
            "$IEXP4",
            "$IEXP5",
            "$IEXP6",
            "$CBCATEGORYPRODUCT",
            "$CBCIVLEVEL",
            "$CMODERATE",
            "$CCOLONY01",
            "$CARCTIC",
            "$CAFRICA",
            "$CMODERATEPROD",
            "$CCOLONY01PROD",
            "$CARCTICPROD",
            "$CAFRICAPROD",
            "$CLOGRAIL",
            "$CLOGSTREET",
            "$CLOGSTRATEGIC",
            "$CISABSTRACT",
        ] {
            self.commit_var(var);
        }
        self.sync_warehouse_model_from_listview();
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let form = &self.form;
        model.guid = form.text("$IGUID").trim().to_owned();
        model.description_guid = form.text("$IGUID_D").trim().to_owned();
        model.storage_level = form.text("$ISTORAGELEVEL");
        model.object_id = form.text("$BTOBJID");
        for (index, slot) in model.expedition.iter_mut().enumerate() {
            let number = index + 1;
            slot.label = form.text(&format!("$BTEXP{number}"));
            slot.attribute = form.text(&format!("$IEXPGUID{number}"));
        }
        model.trigger = crate::editors::trigger_panel::read(form);
        crate::editors::trigger_panel::show(form, &self.resources, &model.trigger);
        let guid = model.guid.clone();
        crate::data::load_helpers::show_guid(&self.form, &guid);
    }
}
