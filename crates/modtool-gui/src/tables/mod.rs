//! Controls of every window as the AutoIt source creates them, in creation
//! order. German is the text of `trans_ger.xml`. Windows whose places are
//! calculated from their contents are built in code (`control_table`).

use crate::ui::form::{ControlSpec, MenuSpec, WindowSpec};

mod asset_splitter;
mod build_menu;
pub mod buildings;
mod clone_farm_field;
mod configuration;
mod create_mod;
mod demand;
mod docklands;
mod effect_list;
mod emergency;
mod fertility;
mod first_run;
mod guid_manager;
mod help;
mod history;
mod icon_editor;
mod ignore_list;
pub mod item;
mod item_preview;
mod loading;
mod mod_composer;
mod mod_manager;
pub mod product;
mod production_chain;
mod progress;
mod progress_start;
pub mod public;
mod research;
mod splash;
mod splash_small;
mod start_options;
mod title;
mod translator;
pub mod vehicle;
mod world_map;
mod xml_search;

/// A window besides the editors.
#[derive(Debug, Clone, Copy)]
pub struct FormSpec {
    /// Number in the list of windows (`F05`..`F63`).
    pub id: &'static str,
    /// The AutoIt function that creates it.
    pub function: &'static str,
    pub window: WindowSpec,
    pub controls: &'static [ControlSpec],
    pub menus: &'static [MenuSpec],
}

pub const FORMS: &[FormSpec] = &[
    title::FORM,
    icon_editor::FORM,
    item_preview::FORM,
    splash::FORM,
    splash_small::FORM,
    create_mod::FORM,
    first_run::FORM,
    clone_farm_field::FORM,
    ignore_list::FORM,
    history::FORM,
    fertility::FORM,
    progress::FORM,
    progress_start::FORM,
    mod_composer::FORM,
    emergency::FORM,
    mod_manager::FORM,
    start_options::FORM,
    configuration::FORM,
    loading::FORM,
    guid_manager::FORM,
    effect_list::FORM,
    help::FORM,
    asset_splitter::FORM,
    docklands::FORM,
    research::FORM,
    xml_search::FORM,
    translator::FORM,
    demand::FORM,
    build_menu::FORM,
    production_chain::FORM,
    world_map::FORM,
];

pub fn form(id: &str) -> Option<&'static FormSpec> {
    FORMS.iter().find(|form| form.id == id)
}

#[cfg(test)]
mod tests {
    use super::public::PUBLIC_CONTROLS;
    use crate::ui::form::Kind;

    /// 74768–74770: the original creates the checkbox and then repeats the two lines that gave
    /// the button above it (74765–74767) its picture and its tip "Scroll down".
    #[test]
    fn the_power_checkbox_of_the_shipyard_has_no_tip_of_the_scroll_button() {
        let power = PUBLIC_CONTROLS
            .iter()
            .find(|control| control.var == "$CNEEDSPOWER")
            .expect("the checkbox of the shipyard");
        assert_eq!(power.kind, Kind::Checkbox);
        assert_eq!(power.text_en, "Electricity mandatory");
        assert_eq!(
            (power.tooltip_key, power.tooltip_en, power.tooltip_de),
            ("", "", "")
        );
        assert_eq!((power.image, power.images), ("", &[][..]));
    }

    /// 61976, 61999, 62054, 62083: the original writes the column heads of these four lists in
    /// German and hands them to no translation, so every language sees "Produkt" and "Menge".
    #[test]
    fn the_lists_of_the_item_window_have_english_heads_outside_german() {
        use crate::ui::form::Lang;
        let heads = [
            (
                "$LGUILDHOUSEACTIONS",
                "Product|Ratio|ID",
                "Produkt|Ratio|ID",
            ),
            ("$LCRAFTITEMS", "Object|Amount|ID", "Objekt|Menge|ID"),
            ("$LPASSIVELIST", "Product|ID", "Produkt|ID"),
            ("$LRESIDENTBONUS", "Product|.|.", "Produkt|.|."),
        ];
        for (var, english, german) in heads {
            let list = super::item::ITEM_CONTROLS
                .iter()
                .find(|control| control.var == var)
                .unwrap_or_else(|| panic!("{var}"));
            assert_eq!(list.kind, Kind::ListView, "{var}");
            assert_eq!(list.text(Lang::English), english, "{var}");
            assert_eq!(list.text(Lang::Russian), english, "{var}");
            assert_eq!(list.text(Lang::German), german, "{var}");
        }
    }
}
