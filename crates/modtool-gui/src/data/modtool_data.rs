//! What ModTool keeps about a mod inside its `assets.xml`: the `<ModTool>`
//! block (`SAVEMODTOOLDATA` 48733, `LOADMODTOOLDATA` 48852).

use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_core::autoit::autoit_int;
use modtool_features::export::{BASE_GUID_LOWEST, ModToolData, write_modtool_data};
use modtool_features::triggers::parse_modtool_trigger_string;
use modtool_mods::compiler::LegacyEditor;

/// 48869
const NO_VERSION: &str = "01.01.2020";
/// 48886: older mods have no position in the menu entries.
const MENU_POSITIONS_SINCE: Date = (2022, 6, 12);
/// 48980: older mods have no weight in the origins.
const ORIGIN_WEIGHTS_SINCE: Date = (2022, 9, 8);

type Date = (u32, u32, u32);

/// One entry of `ModToolMenu` (48898).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MenuEntry {
    pub menu: String,
    pub entry: String,
    /// 0 before, 1 after, 2 instead of the entry.
    pub mode: i64,
    pub position: i64,
}

/// A loaded block.
#[derive(Debug, Clone, Default)]
pub(crate) struct ModToolBlock {
    pub data: ModToolData,
    pub menu: Vec<MenuEntry>,
    /// Made with a ModTool from before June 2022 (48886).
    pub old_version: bool,
}

/// `LOADMODTOOLDATA` (48852)
pub(crate) fn load(file: &Path, guid: &str) -> Result<ModToolBlock, String> {
    let document = std::fs::read(file)
        .map_err(|error| error.to_string())
        .and_then(|bytes| Document::parse_bytes(&bytes).map_err(|error| error.to_string()))
        .map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(read(&document, guid))
}

fn read(document: &Document, guid: &str) -> ModToolBlock {
    let block = modtool_node(document);
    let text = |name: &str| {
        let node = document.child(block?, name)?;
        Some(
            document
                .text_content(node)
                .unwrap_or_default()
                .trim()
                .to_owned(),
        )
    };
    let list = |name: &str| -> Vec<String> {
        let text = text(name).unwrap_or_default();
        text.split(';')
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let pairs = |name: &str| -> Vec<(String, String)> {
        let text = text(name).unwrap_or_default();
        let fields: Vec<&str> = text.split(';').collect();
        fields
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (pair[0].to_owned(), pair[1].to_owned()))
            .collect()
    };

    let version = text("ModToolVersion");
    let date = date(version.as_deref().unwrap_or(NO_VERSION));
    let older = |than: Date| date.is_some_and(|date| date < than);
    let old_version =
        older(MENU_POSITIONS_SINCE) && autoit_int(guid) >= i64::from(BASE_GUID_LOWEST);
    let menu_string = text("ModToolMenu");
    let craftable = text("ModToolItemCraftable");
    let data = ModToolData {
        version,
        trigger_state: text("ModToolTrigger")
            .and_then(|state| parse_modtool_trigger_string(&state).ok()),
        regions: text("ModToolRegions"),
        author: text("ModToolAuthor"),
        product_lists: pairs("ModToolProductList"),
        effect_lists: list("ModToolEffectList"),
        tiers: text("ModToolTiers").map(|tiers| tiers.split(';').map(str::to_owned).collect()),
        production_chain: text("ModToolProductionChain"),
        item_harbour_activity: list("ModToolItemHarbourActivity"),
        item_origins: if older(ORIGIN_WEIGHTS_SINCE) {
            let lists = list("ModToolItemOrigin").into_iter();
            lists.map(|list| (list, String::new())).collect()
        } else {
            pairs("ModToolItemOrigin")
        },
        item_craftable: craftable
            .and_then(|both| Some(both.split_once(';')?).map(|(a, b)| (a == "1", b == "1"))),
        menu_string,
    };
    ModToolBlock {
        menu: menu_entries(
            data.menu_string.as_deref().unwrap_or_default(),
            if old_version { 3 } else { 4 },
        ),
        data,
        old_version,
    }
}

/// `$G_MODTOOL_TAGROOT/ModTool`: in the asset of the first `ModOp`.
fn modtool_node(document: &Document) -> Option<NodeId> {
    let root = document.root_element()?;
    let modop = document.descendants_named(root, "ModOp").next()?;
    document.child(document.child(modop, "Asset")?, "ModTool")
}

/// `DD.MM.YYYY` (48873)
fn date(version: &str) -> Option<Date> {
    let parts: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    match parts?[..] {
        [day, month, year] => Some((year, month, day)),
        _ => None,
    }
}

/// 48894-48916. An unknown word keeps the mode of the entry before.
fn menu_entries(text: &str, fields: usize) -> Vec<MenuEntry> {
    let mut mode = 0;
    let parts: Vec<&str> = text.split(';').collect();
    parts
        .chunks_exact(fields)
        .map(|entry| {
            mode = match entry[0].to_lowercase().as_str() {
                "prev" => 0,
                "next" => 1,
                "replace" => 2,
                _ => mode,
            };
            MenuEntry {
                menu: entry[1].to_owned(),
                entry: entry[2].to_owned(),
                mode,
                position: entry.get(3).map_or(1, |position| autoit_int(position)),
            }
        })
        .collect()
}

/// `SAVEMODTOOLDATA` (48733): put the block into the first asset of `output`.
/// Problems are added to `notes`.
pub(crate) fn save(
    output: &mut String,
    editor: LegacyEditor,
    data: &ModToolData,
    author: &str,
    notes: &mut Vec<String>,
) {
    let updated = write_modtool_data(output, editor, data, author)
        .map_err(|error| error.to_string())
        .and_then(|xml| {
            let lint = crate::data::packaging::validate_export_modops(&xml)?;
            Ok((xml, lint))
        });
    match updated {
        Ok((xml, lint)) => {
            *output = xml;
            notes.extend(lint);
        }
        Err(error) => notes.push(format!("ModTool block not written: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(inner: &str) -> ModToolBlock {
        let xml = format!(
            "<ModOps><ModOp><Asset><Values/><ModTool>{inner}</ModTool></Asset></ModOp></ModOps>"
        );
        read(&Document::parse(&xml).expect("document"), "1400000123")
    }

    #[test]
    fn a_current_mod_is_read() {
        let block = block(
            "<ModToolVersion>21.03.2023</ModToolVersion>\
             <ModToolMenu>prev;1;2;5;next;3;4;1</ModToolMenu>\
             <ModToolItemOrigin>7;10;8;20</ModToolItemOrigin>\
             <ModToolItemCraftable>0;1</ModToolItemCraftable>\
             <ModToolEffectList>11;12</ModToolEffectList>",
        );
        assert!(!block.old_version);
        let menu: Vec<_> = block
            .menu
            .iter()
            .map(|entry| (&*entry.menu, &*entry.entry, entry.mode, entry.position))
            .collect();
        assert_eq!(menu, [("1", "2", 0, 5), ("3", "4", 1, 1)]);
        let origins = [("7", "10"), ("8", "20")].map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!(block.data.item_origins, origins);
        assert_eq!(block.data.item_craftable, Some((false, true)));
        assert_eq!(block.data.effect_lists, ["11", "12"]);
    }

    #[test]
    fn an_old_mod_has_no_positions_and_no_weights() {
        let block = block(
            "<ModToolVersion>01.02.2022</ModToolVersion>\
             <ModToolMenu>replace;1;2;next;3;4</ModToolMenu>\
             <ModToolItemOrigin>7;8</ModToolItemOrigin>",
        );
        assert!(block.old_version);
        let modes: Vec<_> = block.menu.iter().map(|e| (e.mode, e.position)).collect();
        assert_eq!(modes, [(2, 1), (1, 1)]);
        let origins = ["7", "8"].map(|list| (list.to_owned(), String::new()));
        assert_eq!(block.data.item_origins, origins);
    }

    #[test]
    fn without_a_block_a_mod_counts_as_old() {
        let document = Document::parse("<ModOps><ModOp><Asset/></ModOp></ModOps>").unwrap();
        assert!(read(&document, "1400000123").old_version);
        assert!(!read(&document, "1010216").old_version);
    }
}
