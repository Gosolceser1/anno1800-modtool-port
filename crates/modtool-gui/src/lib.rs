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
//! Every visible element is a real Win32 control, created from the control
//! tables in [`tables`] (taken from the AutoIt source).

pub mod data;
pub mod editors;
pub mod program;
pub mod tables;
#[cfg(test)]
mod test_drive;
pub mod ui;
pub mod windows;

pub use editors::product::ProductModel;
pub use program::app::{APP_TITLE, DEFAULT_PRODUCT_GUID, EditorKind, LaunchOptions, run};
pub use ui::form::{ControlSpec, Kind, Lang, MenuSpec, WindowSpec};
pub use ui::native::NativeForm;
