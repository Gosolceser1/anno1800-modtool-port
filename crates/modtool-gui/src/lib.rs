// Win32 FFI wrappers intentionally take/return raw window handles; the
// source-driven tables use readable non-uniform hex groups (0x00DA_CFA7);
// nested `if let`s mirror the AutoIt source structure.
#![allow(
    clippy::collapsible_if,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::unusual_byte_groupings,
    clippy::vec_init_then_push,
    clippy::needless_range_loop
)]

//! Native Win32 port of the original ModTool 5.5 AutoIt GUI.
//!
//! The rejected egui prototype was removed completely. Every visible element
//! is a real Win32 control created through `windows-sys` FFI, driven by a
//! source-derived form specification generated from the recovered AutoIt code
//! and the `_research/ui-forms/` inventory:
//!
//! * [`form`] — declarative AutoIt control specs + AutoIt's native style rules.
//! * [`form_data`] — 209 Product-form child windows, 2 context menus and 17
//!   menu items in AutoIt creation order, mapped 1:1 to the 228 inventory
//!   instances (`_research/ui-forms/product_form.json`).
//! * [`native`] — real STATIC/BUTTON/EDIT/COMBOBOX/SysListView32/
//!   msctls_updown32 controls, native tooltips, HMENU popups, GDI fonts/bitmaps
//!   and colours, layered magenta colour-key window.
//! * [`texts`] — `TEXTFORID` game text cache (`texts_<lang>.xml`).
//! * [`resources`] — read-only discovery of the original resources/reail data.
//! * [`product`] — Product model over the new Rust engine (`modtool-core` DOM,
//!   `modtool-anno` catalog) with `LOADPRODUCTXML_INTERNAL`/`SAVEPRODUCT` field
//!   mapping.
//! * [`app`] — Product application/event loop.
//! * [`quickload`] — the real QUICKLOAD import dialog (780x640).
//! * [`loader`], [`pretty_xml`] — reusable non-visual engine helpers from the
//!   catalog slice.

pub mod app;
pub mod browser;
pub mod building;
pub mod buildmenu_ui;
pub mod catalog_query;
pub mod choice;
pub mod clonefarmfield_ui;
pub mod composer_ui;
pub mod createmod_ui;
pub mod demand_ui;
pub mod desaturate;
pub mod dialogs;
pub mod docklands_app;
pub(crate) mod editor_tools;
pub mod effectlist_ui;
pub mod emergency_ui;
mod extract;
pub(crate) mod feature_window;
pub mod fertility_ui;
pub mod finder_ui;
pub mod form;
pub mod form_data;
pub mod form_data_buildings;
pub mod form_data_extra;
pub mod form_data_item;
pub mod form_data_public;
pub mod form_data_vehicle;
pub mod guid_allocator;
pub mod guid_ui;
pub mod guids;
pub mod help;
pub mod history_side;
pub mod history_ui;
pub mod icon_ui;
pub mod ignore_ui;
pub mod infomsg_ui;
pub mod item;
pub mod iteminfo_ui;
pub mod itempreview_ui;
mod language_ui;
mod list_order;
pub mod load_helpers;
pub mod loader;
pub mod loading_screen;
pub mod menu_panel;
pub mod messages;
pub(crate) mod mod_export;
pub mod model_viewer;
pub mod modman_ui;
pub mod mouse;
pub mod native;
pub mod object_icon;
pub(crate) mod object_picks;
pub mod packaging;
pub mod paths;
pub mod picker_support;
pub mod pickers;
pub mod pictures;
pub mod pretty_xml;
pub mod product;
pub mod public;
pub(crate) mod quick_files;
pub mod quickload;
pub mod quicksave;
pub(crate) mod related;
pub mod research_app;
pub mod resources;
pub(crate) mod save_tools;
pub mod search_ui;
pub(crate) mod session;
pub mod settings_ui;
pub mod shell;
pub mod splash;
pub mod split_ui;
pub mod startup;
mod strong_rows;
pub mod text_size;
pub mod texts;
pub mod tool_dialog;
pub mod translations_data;
pub mod translator_ui;
pub mod trigger_output;
pub(crate) mod trigger_panel;
pub mod trigger_state;
pub mod trigger_ui;
pub(crate) mod value_prompt;
pub mod vehicle;
pub mod vehicle_app;
pub mod vehicle_skins;
pub mod worldmap_app;

pub use app::{APP_TITLE, DEFAULT_PRODUCT_GUID, EditorKind, LaunchOptions, run};
pub use form::{ControlSpec, Kind, Lang, MenuSpec, WindowSpec};
pub use native::NativeForm;
pub use product::ProductModel;
