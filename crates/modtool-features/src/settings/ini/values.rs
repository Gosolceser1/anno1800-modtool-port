//! Editors, picture sizes and users as the file stores them.

/// `$APPMODE_*` editor mode (39146–39151), persisted as `appmode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum AppMode {
    /// Product editor (`$APPMODE_PRODUCT`, 1).
    #[default]
    Product = 1,
    /// Farm editor (`$APPMODE_FARM`, 2).
    Farm = 2,
    /// Factory editor (`$APPMODE_FACTORY`, 3).
    Factory = 3,
    /// Item editor (`$APPMODE_ITEM`, 4).
    Item = 4,
    /// Ship/vehicle editor (`$APPMODE_VEHICLE`, 5).
    Vehicle = 5,
    /// Public-buildings editor (`$APPMODE_PUBLIC`, 6).
    Public = 6,
}

impl AppMode {
    /// All modes in their numeric order.
    pub const ALL: [AppMode; 6] = [
        AppMode::Product,
        AppMode::Farm,
        AppMode::Factory,
        AppMode::Item,
        AppMode::Vehicle,
        AppMode::Public,
    ];

    /// Numeric `$APPMODE` value.
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// Map a numeric `appmode` value; `None` for anything outside 1–6.
    pub const fn from_index(index: i64) -> Option<Self> {
        match index {
            1 => Some(AppMode::Product),
            2 => Some(AppMode::Farm),
            3 => Some(AppMode::Factory),
            4 => Some(AppMode::Item),
            5 => Some(AppMode::Vehicle),
            6 => Some(AppMode::Public),
            _ => None,
        }
    }
}

/// Texture-quality radio choice of the first-run dialog (55292–55309,
/// 55336–55348). The numeric value is the `-c` argument passed to
/// `RDAEXTRACTFILE` (`graphics+_<q>.dds`, 43892); `NoTextures` is 999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum TextureQuality {
    /// "Am besten" (~20.2 GB, ~5:00 min), index 0.
    Best = 0,
    /// "Sehr gut" (~7.5 GB, ~4:00 min), index 1.
    VeryGood = 1,
    /// "Gut" (~4.2 GB, ~3:30 min), index 2 (default, `$G_TEXTURE_QUALITY`, 38285).
    #[default]
    Good = 2,
    /// "Mäßig" (~3.2 GB, ~3:00 min), index 3.
    Average = 3,
    /// "Schlecht" (~3.0 GB, ~2:45 min), index 4.
    Bad = 4,
    /// "Keine Texturen" (~1.8 GB, ~2:30 min), index 999.
    NoTextures = 999,
}

impl TextureQuality {
    /// All radio choices in UI order.
    pub const ALL: [TextureQuality; 6] = [
        TextureQuality::Best,
        TextureQuality::VeryGood,
        TextureQuality::Good,
        TextureQuality::Average,
        TextureQuality::Bad,
        TextureQuality::NoTextures,
    ];

    /// Numeric value used for the extraction filter.
    pub const fn index(self) -> u32 {
        self as u32
    }

    /// Map a numeric texture-quality value.
    pub const fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(TextureQuality::Best),
            1 => Some(TextureQuality::VeryGood),
            2 => Some(TextureQuality::Good),
            3 => Some(TextureQuality::Average),
            4 => Some(TextureQuality::Bad),
            999 => Some(TextureQuality::NoTextures),
            _ => None,
        }
    }
}

/// One `user=base_guid` mapping from the `<users>` block (55101–55105,
/// 55233–55243) or the About user combo (65514–65522).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserBaseGuid {
    /// Author/user name (`$ODICTUSERS` key).
    pub name: String,
    /// Base GUID assigned to that user (`$ODICTUSERS` item).
    pub base_guid: u32,
}

impl UserBaseGuid {
    /// Create a user mapping.
    pub fn new(name: impl Into<String>, base_guid: u32) -> Self {
        Self {
            name: name.into(),
            base_guid,
        }
    }
}
