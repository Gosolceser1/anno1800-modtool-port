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
