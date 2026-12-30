//! Trade settings of the game (`LOADTRADEROUTE` 59239, `SAVETRADEROUTE` 59273)
//! and the cargo amount that follows them.

use super::*;

/// Fields with the text that names them in an error message.
const FIELDS: [(&str, &str); 8] = [
    (NORMAL_AMOUNT, "Transfer amount (normal and mail)"),
    (
        "$TRADEROUTEPROPERTIES[1]",
        "Trade actions (normal and mail)",
    ),
    (OIL_AMOUNT, "Transfer amount (oil)"),
    ("$TRADEROUTEPROPERTIES[3]", "Trade actions (oil)"),
    ("$TRADEROUTEPROPERTIES[4]", "Transfer amount (charter)"),
    ("$IHARBOURRANGE", "Harbour range"),
    ("$TRADERREROLLCOSTBASE", "Reroll cost"),
    ("$TRADERREROLLCOSTINCREASE", "Reroll cost increase"),
];
const NORMAL_AMOUNT: &str = "$TRADEROUTEPROPERTIES[0]";
const OIL_AMOUNT: &str = "$TRADEROUTEPROPERTIES[2]";

/// The settings in the order of [`FIELDS`].
fn values(settings: &mut TradeRouteSettings) -> [&mut u32; 8] {
    [
        &mut settings.max_good_transfer_amount_normal,
        &mut settings.max_trade_actions_per_station_normal,
        &mut settings.max_good_transfer_amount_oil,
        &mut settings.max_trade_actions_per_station_oil,
        &mut settings.max_good_transfer_amount_charter,
        &mut settings.harbour_construction_area_radius,
        &mut settings.trader_item_reroll_cost,
        &mut settings.trader_item_reroll_cost_increase,
    ]
}

pub(super) fn show(form: &NativeForm, settings: &TradeRouteSettings) {
    for ((var, _), value) in FIELDS.iter().zip(values(&mut settings.clone())) {
        form.set_text(var, &value.to_string());
    }
    form.set_checked("$AUTOSHIPCARGO", settings.auto_adjust_ship_cargo);
}

/// The settings of the fields; names the first field without a number.
fn read(form: &NativeForm) -> Result<TradeRouteSettings, String> {
    let mut settings = TradeRouteSettings {
        auto_adjust_ship_cargo: form.is_checked("$AUTOSHIPCARGO"),
        ..TradeRouteSettings::default()
    };
    for ((var, label), value) in FIELDS.iter().zip(values(&mut settings)) {
        let text = form.text(var);
        *value = text
            .trim()
            .parse()
            .map_err(|_| format!("{label}: \"{text}\" is not a whole number."))?;
    }
    Ok(settings)
}

impl VehicleApp {
    /// The amount that the cargo of this ship follows.
    fn cargo_source(&self) -> &'static str {
        if autoit_int(&self.form.text("$IFIXEDCARGOGUID")) > 0 {
            OIL_AMOUNT
        } else {
            NORMAL_AMOUNT
        }
    }

    /// `UPDATEAUTOCARGO` (58913)
    pub(super) fn update_auto_cargo(&self) {
        if self.form.is_checked("$AUTOSHIPCARGO") {
            let amount = self.form.text(self.cargo_source());
            self.form.set_text("$ICARGOSTACK", &amount);
        }
        self.mark_auto_cargo();
    }

    pub(super) fn mark_auto_cargo(&self) {
        let (color, tip) = if self.form.is_checked("$AUTOSHIPCARGO") {
            let tip = translate(self.lang, "Adjusted to match global settings");
            (COL_GREEN, tip)
        } else {
            (COL_BACKCOLOR, String::new())
        };
        self.form.set_bk_color_var("$ICARGOSTACK", Some(color));
        self.form.update_tip("$ICARGOSTACK", &tip);
    }

    /// 73632: a changed amount is also the cargo of this ship.
    pub(super) fn trade_field_changed(&self, var: &str) {
        if var == self.cargo_source() {
            self.form.set_text("$ICARGOSTACK", &self.form.text(var));
        }
    }

    /// `$AUTOSHIPCARGO`, also remembered for the next start.
    pub(super) fn switch_auto_cargo(&self) {
        self.update_auto_cargo();
        if !crate::program::paths::uses_home() {
            return;
        }
        let home = crate::program::paths::home(&self.resources);
        if let Ok(load) = Settings::load(&home)
            && load.report.existed
        {
            let mut settings = load.settings;
            settings.auto_ship_cargo = self.form.is_checked("$AUTOSHIPCARGO");
            if let Err(error) = settings.save(&home) {
                eprintln!("warning: {error}");
            }
        }
    }

    /// `RESETGLOBALSETTINGS` (73540)
    pub(super) fn reset_trade(&self) {
        let auto_adjust_ship_cargo = self.form.is_checked("$AUTOSHIPCARGO");
        show(
            &self.form,
            &TradeRouteSettings {
                auto_adjust_ship_cargo,
                ..TradeRouteSettings::default()
            },
        );
        self.update_auto_cargo();
    }

    /// The reset button of one field. The original writes every value into the
    /// first field (73781-73790).
    pub(super) fn reset_trade_field(&self, var: &str) {
        let mut defaults = TradeRouteSettings::default();
        if let Some(index) = FIELDS.iter().position(|field| field.0 == var) {
            let value = values(&mut defaults)[index].to_string();
            self.form.set_text(var, &value);
            self.trade_field_changed(var);
        }
    }

    /// `new_mods` folder and whether mods of the tool are loaded first.
    fn trade_mod_location(&self) -> (PathBuf, bool) {
        let root = export_app_root(&self.resources, self.export_root_override.as_deref());
        let layout = export_layout(&root, "");
        (root.join("new_mods"), layout.sorter() == "_")
    }

    /// `LOADTRADEROUTE` (59239)
    pub(super) fn load_trade(&self, verbose: bool) {
        let (mods, first) = self.trade_mod_location();
        let path = trade_route_path(&mods, first);
        let saved = load_traderoute(&path).unwrap_or_else(|error| {
            eprintln!("warning: {}: {error}", path.display());
            None
        });
        let (text, wait) = match saved {
            Some(settings) => {
                show(&self.form, &settings);
                self.update_auto_cargo();
                ("Success.", 500)
            }
            None => ("No saved settings found", 2000),
        };
        if verbose {
            let text = translate(self.lang, text);
            self.tools().info(&text, wait, COL_BACKCOLOR);
        }
    }

    /// Write the `0Global` mod; returns its folder.
    pub(super) fn save_trade(&self) -> Result<PathBuf, String> {
        let settings = read(&self.form)?;
        let (mods, first) = self.trade_mod_location();
        save_traderoute_mod(&mods, first, &settings, true)
            .map(|outcome| outcome.package_dir)
            .map_err(|error| format!("Could not save the settings: {error}"))
    }

    /// `$BTSAVETRADE` (73801): save, then offer to install.
    pub(super) fn save_trade_dialog(&self) {
        let (mods, first) = self.trade_mod_location();
        let folder = mods.join(if first { "_0Global" } else { "0Global" });
        // ASKOVERWRITE (61276)
        let overwrite = translate(self.lang, "Mod exists. Overwrite?");
        if folder.exists() && !self.tools().ask(&overwrite) {
            return;
        }
        match self.save_trade() {
            Ok(folder) => {
                let text = translate(self.lang, "Success.");
                self.tools().info(&text, 800, COL_GREEN);
                self.tools().ask_auto_install(&folder);
            }
            Err(error) => self.warn(&error),
        }
    }
}
