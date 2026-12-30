//! Fixed names and lists of CreateCache.exe and AssetSplit.exe.

/// Directory names of the `*MODs` output folders used by `integrate`.
pub const MOD_FOLDER_PRODUCTS: &str = "_pProductsMODs";
pub const MOD_FOLDER_FARMS: &str = "_tFarmsMODs";
pub const MOD_FOLDER_FACTORIES: &str = "_tFactoriesMODs";
pub const MOD_FOLDER_ITEMS: &str = "_iItemsMODs";
pub const MOD_FOLDER_SHIPS: &str = "_sShipsMODs";
pub const MOD_FOLDER_PUBLIC: &str = "_tPublicMODs";
pub const MOD_FOLDER_SKINS: &str = "_lSkinsMODs";
pub const MOD_FOLDER_PROD_CHAIN: &str = "_lProdChainMODs";
pub const MOD_FOLDER_MENUS: &str = "_lMenuMODs";
pub const MOD_FOLDER_EFFECTS: &str = "_lEffectsMODs";
pub const MOD_FOLDER_FARMFIELDS: &str = "_tFarmfieldsMODs";

/// Relative folder of the merged global build menu file.
pub const BUILD_MENU_RELATIVE_PATH: &str = "_lGlobalBuildMenu/org/000000 BuildMenus.xml";

/// `$G_LANG_NAMES` (AutoIt line 38952) in `$G_LANG` order, excluding the
/// trailing empty sentinel. The original launcher passed these strings to
/// `CreateCache.exe` (`CreateCache.exe German "<game>"`), which used the first
/// argument verbatim as `g_lang` in `..\Temp\texts_<g_lang>.cache`.
pub const CACHE_LANGUAGE_NAMES: [&str; 11] = [
    "English",
    "German",
    "French",
    "Italian",
    "Chinese",
    "Japanese",
    "Korean",
    "Polish",
    "Russian",
    "Spanish",
    "Taiwanese",
];

/// Canonical `$G_LANG_NAMES` spelling used in the `texts_<name>.cache` file
/// name for a language argument.
///
/// The known eleven language names are matched case-insensitively and mapped
/// to their `$G_LANG_NAMES` spelling (`"german"` → `"German"`, `"English"` →
/// `"English"`); anything else (for example retail extras `"brazilian"`) is
/// returned trimmed but otherwise unchanged, mirroring the C# `g_lang =
/// args[0]`.
pub fn cache_language_name(language: &str) -> &str {
    let trimmed = language.trim();
    CACHE_LANGUAGE_NAMES
        .iter()
        .copied()
        .find(|name| name.eq_ignore_ascii_case(trimmed))
        .unwrap_or(trimmed)
}

/// Hard-coded whitelist prefixes in `CreateCache.cleanLanguage` (lines 497-543
/// of the decompiled source). Duplicates are preserved exactly as in the C#.
pub const CLEAN_LANGUAGE_HARDCODED_IDS: [&str; 47] = [
    "2111001",
    "2121100",
    "1340001",
    "1340003",
    "1340005",
    "1340007",
    "1340009",
    "1340011",
    "1340013",
    "1340015",
    "1340017",
    "1340018",
    "1340019",
    "1340021",
    "1340023",
    "1340025",
    "1340027",
    "1340029",
    "180025",
    "180023",
    "180045",
    "800384",
    "800385",
    "800386",
    "800387",
    "800390",
    "800432",
    "800384",
    "800385",
    "800386",
    "800387",
    "800390",
    "800432",
    "800433",
    "800703",
    "801999",
    "110934",
    "133700000",
    "1414010000",
    "1414010003",
    "1414010005",
    "1414010007",
    "112132",
    "803423",
    "803421",
    "803422",
    "2221100",
];
