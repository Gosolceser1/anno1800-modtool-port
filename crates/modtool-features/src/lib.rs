//! New-Rust ports of AutoIt ModTool feature backends that are independent of
//! the native GUI event loop.
//!
//! Each module is a direct port from the recovered AutoIt source
//! (`_research/autoit/AssetEditor.decoded.au3`). GUI-only functions belong to
//! the native Win32 crate and are called out by each module.

macro_rules! rarity_name {
    ($value:expr) => {
        match $value {
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Epic => "Epic",
            Self::Legendary => "Legendary",
        }
    };
}

macro_rules! region_name {
    ($value:expr) => {
        match $value {
            Self::Moderate => "Moderate",
            Self::Colony01 => "Colony01",
            Self::Arctic => "Arctic",
            Self::Africa => "Africa",
        }
    };
}

pub mod buildmenu;
pub mod costs;
pub mod docklands;
pub mod editors;
pub mod export;
pub mod guid;
pub mod history;
pub mod icons;
pub mod item;
pub mod modmanager;
pub mod modops;
pub mod object_files;
pub mod public;
pub mod research;
pub mod settings;
pub mod ship;
pub mod translation;
pub mod triggers;
pub mod worldmap;
