//! English integration tests for the AutoIt Docklands editor backend port.
//!
//! Fixtures are synthetic and self-contained; the last test reads the shipped
//! `ModTool_5.5/ModTool/EditorFiles/TradeContractFeature` corpus read-only and
//! skips gracefully when the distribution is not present. All scratch output
//! goes below `target/tmp/docklands-port/` and is cleaned up by `tempfile`.

mod fixtures;
mod open;
mod pack;
mod restore;
mod robustness;
mod save;
mod save_trader;
mod select;
mod traderoute;
mod traders;
mod triggers;

use std::fs;
use std::path::{Path, PathBuf};

use fixtures::*;
use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_features::docklands::*;
use modtool_features::translation::{
    CleanStringMode, GameLanguage, GameTextDictionary, clean_string,
};
use modtool_features::triggers::{TriggerMode, TriggerState, TriggerTarget};
use modtool_mods::Guid;
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Test helpers
// ---------------------------------------------------------------------------

enum GoodsField {
    Good,
    Level,
    Unlock,
}

fn info(goods: &GoodsGrid, slot: usize, field: GoodsField) -> String {
    let entry = goods.get(slot).expect("good");
    match field {
        GoodsField::Good => entry.good.to_string(),
        GoodsField::Level => entry.level.to_string(),
        GoodsField::Unlock => entry.unlock.to_string(),
    }
}

fn workspace_root() -> Option<PathBuf> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for ancestor in manifest.ancestors() {
        if ancestor.join("ModTool_5.5").is_dir() && ancestor.join("crates").is_dir() {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

fn scratch_dir() -> TempDir {
    let base = workspace_root()
        .map(|root| root.join("target").join("tmp").join("docklands-port"))
        .unwrap_or_else(|| std::env::temp_dir().join("docklands-port"));
    fs::create_dir_all(&base).expect("create scratch directory under target/tmp/docklands-port");
    tempfile::Builder::new()
        .prefix("test-")
        .tempdir_in(&base)
        .expect("create test temp dir")
}

fn write_file(path: &Path, content: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create fixture parent directory");
    }
    fs::write(path, content).expect("write fixture file");
}

fn write_text(path: &Path, content: &str) {
    write_file(path, content.as_bytes());
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).expect("read fixture as UTF-8")
}

fn parse_file(path: &Path) -> Document {
    let bytes = fs::read(path).expect("read XML file");
    let document = Document::parse_bytes(&bytes).expect("parse XML file");
    assert!(
        document.is_well_formed(),
        "{} is not well-formed: {:?}",
        path.display(),
        document.diagnostics()
    );
    document
}

fn trigger_definition(guid: u32, internal_name: &str, condition: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="131853" Type="addNextSibling">
    <Asset>
      <Template>FeatureUnlock</Template>
      <Values>
        <Standard>
          <GUID>{guid}</GUID>
          <Name>{internal_name}</Name>
          <IconFilename>data/ui/2kimages/main/3dicons/specialists/icon_doctor_james_barry.png</IconFilename>
          <Version>dlc07</Version>
        </Standard>
        <Locked/>
        <Trigger>
          <TriggerCondition>
{condition}
          </TriggerCondition>
        </Trigger>
        <TriggerSetup/>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
    )
}

fn always_true_condition() -> String {
    "            <IsBaseAutoCreateAsset>1</IsBaseAutoCreateAsset>\n            <Values>\n              <Condition/>\n              <ConditionAlwaysTrue/>\n            </Values>".to_owned()
}

fn player_counter_condition(kind: &str, amount: u32, context: Option<&str>) -> String {
    let context_line = context
        .map(|value| format!("                <Context>{value}</Context>\n"))
        .unwrap_or_default();
    format!(
        "            <Template>ConditionPlayerCounter</Template>\n            <Values>\n              <Condition/>\n              <ConditionPlayerCounter>\n                <PlayerCounter>{kind}</PlayerCounter>\n                <CounterAmount>{amount}</CounterAmount>\n{context_line}              </ConditionPlayerCounter>\n            </Values>"
    )
}

fn fixture_trigger_files() -> Vec<(String, String)> {
    let mut files = Vec::new();
    let specs: Vec<(u32, &str, String)> = vec![
        (
            131_769,
            "ImportTrader_Chanteuse_Unlock0",
            always_true_condition(),
        ),
        (
            131_829,
            "ImportTrader_FEEDL_Unlock0",
            always_true_condition(),
        ),
        (
            131_830,
            "ImportTrader_FEEDL_Unlock1",
            player_counter_condition("ImportedGoodAmount", 100, Some("120034")),
        ),
        (
            131_849,
            "ImportTrader_Tattershire_Farms_Unlock0",
            player_counter_condition("ImportedGoodAmount", 2000, Some("120008")),
        ),
        (
            131_850,
            "ImportTrader_Tattershire_Farms_Unlock1",
            player_counter_condition("ActiveTradeContracts", 35, None),
        ),
        (
            131_851,
            "ImportTrader_Tattershire_Farms_Unlock2",
            player_counter_condition("ExportedGoodAmount", 500, None),
        ),
        (
            131_852,
            "ImportTrader_Tattershire_Farms_Unlock3",
            always_true_condition(),
        ),
        (
            1_620_000_100,
            "ImportTrader_Alpha_Unlock0",
            player_counter_condition("ActiveTradeContracts", 35, None),
        ),
        (
            1_620_000_105,
            "ImportTrader_Trigger_Unlock0",
            always_true_condition(),
        ),
        (
            1_620_000_106,
            "ImportTrader_Beta_Unlock0",
            player_counter_condition("ImportedGoodAmount", 2000, Some("120008")),
        ),
        (
            1_620_000_107,
            "ImportTrader_Gamma_Unlock0",
            player_counter_condition("ExportedGoodAmount", 500, None),
        ),
    ];
    for (guid, name, condition) in specs {
        files.push((
            format!("{guid} [{name}].xml"),
            trigger_definition(guid, name, &condition),
        ));
    }
    files
}

fn fixture_names() -> GameTextDictionary {
    let mut names = GameTextDictionary::new();
    for (guid, text) in [
        ("131819", "Tattershire Farms"),
        ("131820", "FEEDL"),
        ("131821", "Chanteuse"),
        ("131825", "Tattershire Farms description"),
        ("131831", "FEEDL description"),
        ("131832", "Chanteuse description"),
        ("1610000000", "Pogobuckels Kramladen"),
        ("1610000001", "Alles für den modernen Großstadtmenschen."),
        ("131822", "Pogobuckel"),
        ("15000002", "Speicherstadt Residents"),
        ("601470", "Docklands Main Wharf"),
        ("120008", "Hop"),
        ("120034", "Fur"),
        ("1010195", "Potatoes"),
        ("1010199", "Grain"),
        ("1010192", "Flour"),
        ("114370", "Beer"),
        ("1010198", "Bread"),
        ("114357", "Schnapps"),
        ("1010193", "Wool"),
        ("112694", "Sails"),
        ("1010194", "Sailcloth"),
        ("1010236", "Wine"),
        ("112697", "Champagne"),
        ("114369", "Cigars"),
        ("1010200", "Timber"),
        ("1010216", "Fish"),
        ("1010213", "Potato Schnapps"),
        ("1010017", "Bricks"),
        ("1010196", "Timber (construction)"),
        ("1010202", "Steel Beams"),
        ("135087", "Kirschholz"),
        ("135086", "Harz"),
    ] {
        names.add_text(guid, text);
    }
    names
}

/// A synthetic `<ModTool>` application directory.
struct Fixture {
    _temp: TempDir,
    app: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = scratch_dir();
        let app = temp.path().join("app");
        let source = app.join("EditorFiles").join("TradeContractFeature");
        write_text(&source.join(TRADE_CONTRACT_FILE), TRADE_CONTRACT_XML);
        write_text(
            &source.join(TRADE_CONTRACT_BONUS_FILE),
            BONUS_TRADE_CONTRACT_XML,
        );
        write_text(&source.join(DOCKLAND_MAIN_FILE), DOCKLAND_XML);
        write_text(&source.join(DOCKLANDS_TRIGGER_FILE), DOCKLANDS_TRIGGER_XML);
        for (name, xml) in fixture_trigger_files() {
            write_text(&source.join(name), &xml);
        }
        // The data tree packaged with a Docklands mod.
        write_text(
            &source
                .join("data")
                .join("config")
                .join("gui")
                .join("texts_german.xml"),
            WORKSPACE_TEXTS_XML,
        );
        write_text(
            &source
                .join("data")
                .join("config")
                .join("export")
                .join("main")
                .join("asset")
                .join("assets.xml"),
            DOCKLAND_XML,
        );
        for icon in [
            "icon_trader_00.png",
            "bgr_trader_00.png",
            "icon_pogobuckel.png",
            "bgr_pogobuckel.png",
        ] {
            write_file(
                &source
                    .join("data")
                    .join("modgraphics")
                    .join("icons")
                    .join(icon),
                format!("synthetic-png-{icon}").as_bytes(),
            );
        }
        // Icons resolved by SELECTTRADER live under @ScriptDir/modgraphics.
        for icon in ["icon_trader_00.png", "bgr_trader_00.png"] {
            write_file(
                &app.join("modgraphics")
                    .join("data")
                    .join("modgraphics")
                    .join("icons")
                    .join(icon),
                format!("synthetic-png-{icon}").as_bytes(),
            );
        }
        fs::create_dir_all(app.join("new_mods")).expect("create new_mods");
        fs::create_dir_all(app.join("Temp")).expect("create Temp");
        Self { _temp: temp, app }
    }

    fn config(&self) -> DocklandsConfig {
        DocklandsConfig::new(&self.app)
            .with_bonus_mod_docklands(false)
            .with_game_language(GameLanguage::new("german").expect("valid language"))
    }

    fn controller(&self) -> DocklandsController {
        DocklandsController::with_names(self.config(), fixture_names())
    }

    fn source(&self) -> PathBuf {
        self.app.join("EditorFiles").join("TradeContractFeature")
    }

    fn workspace(&self) -> PathBuf {
        self.app.join("Temp").join("Docklands")
    }

    fn workspace_file(&self, name: &str) -> PathBuf {
        self.workspace().join(name)
    }

    fn open_controller(&self) -> DocklandsController {
        let mut controller = self.controller();
        controller
            .open()
            .expect("open synthetic Docklands workspace");
        controller
    }
}

fn first_trader(guid: u32) -> Guid {
    Guid::new(guid)
}

fn slots(controller: &DocklandsController) -> Vec<String> {
    let goods = &controller.state().goods;
    (0..goods.len())
        .map(|slot| {
            let entry = goods.get(slot).expect("goods without gaps");
            format!("{}|{}|{}", entry.good, entry.level, entry.unlock)
        })
        .collect()
}

fn trader_item_number(doc: &Document, guid: &str) -> NodeId {
    let root = doc.root_element().expect("root");
    for item in doc.descendants_named(root, "Item") {
        if doc
            .child_text(item, "TraderName")
            .is_some_and(|text| text.trim() == guid)
            && doc.child(item, "TradeLevels").is_some()
        {
            return item;
        }
    }
    panic!("trader {guid} not found");
}

fn comments_of(doc: &Document, node: NodeId) -> Vec<String> {
    doc.children(node)
        .filter_map(|child| {
            if doc.node_kind(child) == Some(NodeKind::Comment) {
                doc.comment(child).map(str::to_owned)
            } else {
                None
            }
        })
        .collect()
}

fn module_path_text(doc: &Document, path: &[&str]) -> Option<String> {
    let root = doc.root_element()?;
    let dockland = doc.descendants_named(root, "Dockland").next()?;
    let node = doc.find_path(dockland, path)?;
    doc.text_content(node).map(|text| text.trim().to_owned())
}

fn base_limit_text(doc: &Document, module: &str) -> Option<String> {
    let root = doc.root_element()?;
    let owner = doc.descendants_named(root, "ModuleOwner").next()?;
    let node = doc.find_path(owner, &["ModuleLimits", module, "Limit"])?;
    doc.text_content(node).map(|text| text.trim().to_owned())
}

fn costs_of(doc: &Document) -> Vec<(String, Option<String>)> {
    let root = doc.root_element().unwrap();
    let cost = doc.descendants_named(root, "Cost").next().unwrap();
    let costs = doc.child(cost, "Costs").unwrap();
    doc.children_named(costs, "Item")
        .map(|item| {
            (
                doc.child_text(item, "Ingredient")
                    .unwrap()
                    .trim()
                    .to_owned(),
                doc.child_text(item, "Amount")
                    .map(|amount| amount.trim().to_owned()),
            )
        })
        .collect()
}

fn source_normal_main(fixture: &Fixture) -> PathBuf {
    fixture.source().join(DOCKLAND_MAIN_FILE)
}

const SAMPLE_MODOP_A: &str = r#"<ModOp GUID="100" Type="Replace" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>100</GUID><Name>A &amp; B</Name></Standard><Note>&lt;ModOps&gt; text</Note></Values></Asset></ModOp>"#;
const SAMPLE_MODOP_B: &str = r#"<ModOp GUID="200" Type="Replace" Path="/"><Asset><Template>Y</Template><Values><Standard><GUID>200</GUID><Name>B</Name></Standard></Values></Asset></ModOp>"#;

fn combined_two_files() -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<ModOps>\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n<!-- END 100 [A].xml -->\n<!-- START 200 [B].xml -->\n{SAMPLE_MODOP_B}\n<!-- END 200 [B].xml -->\n</ModOps>\n"
    )
}

fn route_settings() -> TradeRouteSettings {
    TradeRouteSettings {
        max_good_transfer_amount_normal: 77,
        max_trade_actions_per_station_normal: 9,
        max_good_transfer_amount_oil: 450,
        max_trade_actions_per_station_oil: 2,
        max_good_transfer_amount_charter: 55,
        harbour_construction_area_radius: 30,
        trader_item_reroll_cost: 5100,
        trader_item_reroll_cost_increase: 5200,
        auto_adjust_ship_cargo: false,
    }
}

type ModOpSummary = (String, String, String, Vec<(String, String)>);

fn modop_summaries(doc: &Document) -> Vec<ModOpSummary> {
    let root = doc.root_element().unwrap();
    doc.descendants_named(root, "ModOp")
        .map(|op| {
            let op_type = doc.attr(op, "Type").unwrap_or_default().into_owned();
            let guid = doc.attr(op, "GUID").unwrap_or_default().into_owned();
            let path = doc.attr(op, "Path").unwrap_or_default().into_owned();
            let children = doc
                .child_elements(op)
                .map(|child| {
                    (
                        doc.name(child).unwrap_or("").to_owned(),
                        doc.text_content(child)
                            .unwrap_or_default()
                            .trim()
                            .to_owned(),
                    )
                })
                .collect();
            (op_type, guid, path, children)
        })
        .collect()
}
