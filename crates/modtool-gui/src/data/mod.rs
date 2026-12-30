//! What the editors work with: the loaded objects and their texts, free
//! numbers, and the files of a mod.

pub mod guid_allocator;
pub mod guids;
pub mod load_helpers;
pub mod loader;
pub(crate) mod mod_export;
pub(crate) mod modtool_data;
pub(crate) mod object_info;
pub mod packaging;
pub mod pretty_xml;
pub(crate) mod quick_files;
pub(crate) mod related;
pub(crate) mod save_tools;
pub mod texts;
