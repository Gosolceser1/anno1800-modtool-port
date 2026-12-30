//! English integration tests for the AutoIt Docklands editor backend port.
//!
//! Fixtures are synthetic and self-contained; the last test reads the shipped
//! `ModTool_5.5/ModTool/EditorFiles/TradeContractFeature` corpus read-only and
//! skips gracefully when the distribution is not present. All scratch output
//! goes below `target/tmp/docklands-port/` and is cleaned up by `tempfile`.

use std::fs;
use std::path::{Path, PathBuf};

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

// ---------------------------------------------------------------------------
// Synthetic fixture data
// ---------------------------------------------------------------------------

const TRADE_CONTRACT_XML: &str = r#"<ModOps>
  <ModOp GUID="131764" Type="Replace" Path="/">
    <Asset>
      <Template>TradeContractFeature</Template>
      <Values>
        <Standard>
          <GUID>131764</GUID>
          <Name>TradeContractFeature</Name>
          <IconFilename>data/ui/2kimages/main/3dicons/ships/icon_ship_commandship.png</IconFilename>
          <ID>TradeContractFeature</ID>
        </Standard>
        <TradeContractFeature>
          <TraderParticipant>Void_Trader</TraderParticipant>
          <TraderShip>132706</TraderShip>
          <TraderTransferTime>1200000</TraderTransferTime>
          <Traders>
            <Item>
              <TraderName>131819</TraderName>
              <TraderDesc>131825</TraderDesc>
              <TradeLevels>
                <Item>
                  <Unlock>131849</Unlock>
                  <Trades>
                    <Item>
                      <Good>1010195</Good>
                    </Item>
                    <Item>
                      <Level>Uncommon</Level>
                      <Good>1010199</Good>
                    </Item>
                    <Item>
                      <Good>1010192</Good>
                    </Item>
                    <Item>
                      <Good>120008</Good>
                    </Item>
                  </Trades>
                </Item>
                <Item>
                  <Unlock>131850</Unlock>
                  <Trades>
                    <Item>
                      <Good>114370</Good>
                    </Item>
                    <Item>
                      <Good>120034</Good>
                    </Item>
                    <Item>
                      <Good>1010198</Good>
                    </Item>
                    <Item>
                      <Good>114357</Good>
                    </Item>
                    <Item>
                      <Good>1010193</Good>
                    </Item>
                  </Trades>
                </Item>
                <Item>
                  <Unlock>131851</Unlock>
                  <Trades>
                    <Item>
                      <Good>112694</Good>
                    </Item>
                    <Item>
                      <Level>Uncommon</Level>
                      <Good>1010194</Good>
                    </Item>
                  </Trades>
                </Item>
                <Item>
                  <Unlock>131852</Unlock>
                  <Trades>
                    <Item>
                      <Level>Rare</Level>
                      <Good>1010236</Good>
                    </Item>
                    <Item>
                      <Level>Rare</Level>
                      <Good>112697</Good>
                    </Item>
                    <Item>
                      <Level>Rare</Level>
                      <Good>114369</Good>
                    </Item>
                  </Trades>
                </Item>
              </TradeLevels>
              <TraderIcon>data/modgraphics/icons/icon_trader_00.png</TraderIcon>
              <TraderMoodImage>data/modgraphics/icons/bgr_trader_00.png</TraderMoodImage>
            </Item>
            <Item>
              <TraderName>131820</TraderName>
              <TraderDesc>131831</TraderDesc>
              <TradeLevels>
                <Item>
                  <Unlock>131829</Unlock>
                  <Trades>
                    <Item>
                      <Good>1010200</Good>
                    </Item>
                    <Item>
                      <Good>1010216</Good>
                    </Item>
                  </Trades>
                </Item>
                <Item>
                  <Unlock>131830</Unlock>
                  <Trades>
                    <Item>
                      <Level>Uncommon</Level>
                      <Good>1010213</Good>
                    </Item>
                  </Trades>
                </Item>
              </TradeLevels>
              <TraderIcon>data/ui/2kimages/main/3dicons/trader_docklands/icon_missing.png</TraderIcon>
              <TraderMoodImage>data/ui/2kimages/main/assets/import_traders/bgr_tradepartner_banner_03.png</TraderMoodImage>
            </Item>
            <Item>
              <TraderName>131821</TraderName>
              <TraderDesc>131832</TraderDesc>
              <TradeLevels />
              <TraderIcon>data/modgraphics/icons/icon_trader_00.png</TraderIcon>
              <TraderMoodImage>data/modgraphics/icons/bgr_trader_00.png</TraderMoodImage>
            </Item>
          </Traders>
          <TradeUpgrades>
            <Common>
              <Factor>1</Factor>
              <MaximumAllowedGoods>-1</MaximumAllowedGoods>
            </Common>
            <Uncommon>
              <NeededAmount>1000</NeededAmount>
              <Factor>1.2</Factor>
              <MaximumAllowedGoods>4</MaximumAllowedGoods>
            </Uncommon>
            <Rare>
              <NeededAmount>2500</NeededAmount>
              <Factor>1.4</Factor>
              <MaximumAllowedGoods>3</MaximumAllowedGoods>
            </Rare>
            <Epic>
              <NeededAmount>4000</NeededAmount>
              <Factor>1.6</Factor>
              <MaximumAllowedGoods>2</MaximumAllowedGoods>
            </Epic>
            <Legendary>
              <NeededAmount>7000</NeededAmount>
              <Factor>2</Factor>
              <MaximumAllowedGoods>1</MaximumAllowedGoods>
            </Legendary>
          </TradeUpgrades>
          <DefaultTradeAmount>50</DefaultTradeAmount>
          <TradeHistoryMaxLength>3</TradeHistoryMaxLength>
        </TradeContractFeature>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

const BONUS_TRADE_CONTRACT_XML: &str = r#"<ModOps>
  <ModOp GUID="131764" Type="Replace" Path="/">
    <Asset>
      <Template>TradeContractFeature</Template>
      <Values>
        <Standard>
          <GUID>131764</GUID>
          <Name>TradeContractFeature</Name>
        </Standard>
        <TradeContractFeature>
          <TraderTransferTime>900000</TraderTransferTime>
          <Traders>
            <Item>
              <TraderName>131819</TraderName>
              <TraderDesc>131825</TraderDesc>
              <TradeLevels>
                <Item>
                  <Unlock>131849</Unlock>
                  <Trades>
                    <Item>
                      <Good>1010195</Good>
                    </Item>
                  </Trades>
                </Item>
              </TradeLevels>
              <TraderIcon>data/modgraphics/icons/icon_trader_00.png</TraderIcon>
              <TraderMoodImage>data/modgraphics/icons/bgr_trader_00.png</TraderMoodImage>
            </Item>
            <Item>
              <TraderName>1610000000</TraderName>
              <TraderDesc>1610000001</TraderDesc>
              <TradeLevels>
                <Item>
                  <!--ActiveTradeContracts-->
                  <!--Amount: 35-->
                  <Unlock>1620000100</Unlock>
                  <Trades>
                    <Item>
                      <!--Kirschholz-->
                      <Good>135087</Good>
                      <Level>Uncommon</Level>
                    </Item>
                    <Item>
                      <!--Harz-->
                      <Good>135086</Good>
                      <Level>Uncommon</Level>
                    </Item>
                  </Trades>
                </Item>
              </TradeLevels>
              <TraderIcon>data/modgraphics/icons/icon_pogobuckel.png</TraderIcon>
              <TraderMoodImage>data/modgraphics/icons/bgr_pogobuckel.png</TraderMoodImage>
            </Item>
          </Traders>
          <TradeUpgrades>
            <Common>
              <Factor>1</Factor>
              <MaximumAllowedGoods>-1</MaximumAllowedGoods>
            </Common>
          </TradeUpgrades>
        </TradeContractFeature>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

const DOCKLAND_XML: &str = r#"<ModOps>
  <ModOp GUID="601470" Type="Replace" Path="/">
    <Asset>
      <Template>DocklandMain</Template>
      <Values>
        <Standard>
          <GUID>601470</GUID>
          <Name>Dockland - Main</Name>
        </Standard>
        <ModuleOwner>
          <ModuleLimits>
            <DocklandModuleStorage>
              <Limit>5</Limit>
            </DocklandModuleStorage>
            <DocklandModuleItem>
              <Limit>2</Limit>
            </DocklandModuleItem>
            <DocklandModulePier>
              <Limit>3</Limit>
            </DocklandModulePier>
            <DocklandModuleExport>
              <Limit>2</Limit>
            </DocklandModuleExport>
            <DocklandModuleRepair>
              <Limit>3</Limit>
            </DocklandModuleRepair>
            <DocklandModuleSpeed>
              <Limit>2</Limit>
            </DocklandModuleSpeed>
          </ModuleLimits>
        </ModuleOwner>
        <Cost>
          <Costs>
            <Item>
              <Amount>25000</Amount>
              <Ingredient>1010017</Ingredient>
            </Item>
            <Item>
              <Amount>20</Amount>
              <Ingredient>1010196</Ingredient>
            </Item>
            <Item>
              <Ingredient>1010202</Ingredient>
            </Item>
          </Costs>
        </Cost>
        <Dockland>
          <AdditionalModuleLimitsPerExportLevel>
            <Uncommon>
              <ModuleType>
                <DocklandModuleStorage>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleStorage>
                <DocklandModulePier>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModulePier>
                <DocklandModuleExport>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleExport>
                <DocklandModuleSpeed>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleSpeed>
              </ModuleType>
            </Uncommon>
            <Rare>
              <ModuleType>
                <DocklandModuleStorage>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleStorage>
                <DocklandModuleItem>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleItem>
                <DocklandModulePier>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModulePier>
                <DocklandModuleExport>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleExport>
                <DocklandModuleRepair>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleRepair>
                <DocklandModuleSpeed>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleSpeed>
              </ModuleType>
            </Rare>
            <Epic>
              <ModuleType>
                <DocklandModuleStorage>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleStorage>
                <DocklandModuleItem>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleItem>
                <DocklandModulePier>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModulePier>
                <DocklandModuleExport>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleExport>
                <DocklandModuleRepair>
                  <AdditionalAmount>1</AdditionalAmount>
                </DocklandModuleRepair>
                <DocklandModuleSpeed>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleSpeed>
              </ModuleType>
            </Epic>
            <Legendary>
              <ModuleType>
                <DocklandModuleStorage>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleStorage>
                <DocklandModuleItem>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleItem>
                <DocklandModulePier>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModulePier>
                <DocklandModuleExport>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleExport>
                <DocklandModuleRepair>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleRepair>
                <DocklandModuleSpeed>
                  <AdditionalAmount>2</AdditionalAmount>
                </DocklandModuleSpeed>
              </ModuleType>
            </Legendary>
          </AdditionalModuleLimitsPerExportLevel>
          <TradeContractSlotsForMainBuilding>1</TradeContractSlotsForMainBuilding>
          <LoadingSpeedBoostPerModule>0.5</LoadingSpeedBoostPerModule>
        </Dockland>
        <ItemContainer>
          <SocketCount>4</SocketCount>
        </ItemContainer>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

const DOCKLANDS_TRIGGER_XML: &str = r#"<?xml version="1.0"?>
<ModOps>
  <ModOp Type="addnextSibling" GUID="130248">
    <!-- Autor: Pogobuckel -->
    <Asset>
      <Template>Trigger</Template>
      <Values>
        <Standard>
          <GUID>1400000023</GUID>
          <Name>MOD Trigger</Name>
        </Standard>
        <Trigger>
          <TriggerCondition>
            <Template>ConditionPlayerCounter</Template>
            <Values>
              <Condition/>
              <ConditionPlayerCounter>
                <PlayerCounter>PopulationByLevel</PlayerCounter>
                <Context>15000002</Context>
                <CounterAmount>1</CounterAmount>
              </ConditionPlayerCounter>
            </Values>
          </TriggerCondition>
          <TriggerActions>
            <Item>
              <TriggerAction>
                <Template>ActionUnlockAsset</Template>
                <Values>
                  <Action/>
                  <ActionUnlockAsset>
                    <UnhideAssets>
                      <Item>
                        <Asset>601470</Asset>
                        <!-- Speicherstadt -->
                      </Item>
                    </UnhideAssets>
                  </ActionUnlockAsset>
                </Values>
              </TriggerAction>
            </Item>
          </TriggerActions>
        </Trigger>
        <TriggerSetup/>
      </Values>
    </Asset>
  </ModOp>
  <ModOp Type="addnextSibling" GUID="130248">
    <!-- Autor: Pogobuckel -->
    <Asset>
      <Template>Trigger</Template>
      <Values>
        <Standard>
          <GUID>1400000024</GUID>
          <Name>MOD Trigger</Name>
        </Standard>
        <Trigger>
          <TriggerCondition>
            <Template>ConditionPlayerCounter</Template>
            <Values>
              <Condition/>
              <ConditionPlayerCounter>
                <PlayerCounter>PopulationByLevel</PlayerCounter>
                <Context>15000002</Context>
                <CounterAmount>250</CounterAmount>
              </ConditionPlayerCounter>
            </Values>
          </TriggerCondition>
          <TriggerActions>
            <Item>
              <TriggerAction>
                <Template>ActionUnlockAsset</Template>
                <Values>
                  <Action/>
                  <ActionUnlockAsset>
                    <UnlockAssets>
                      <Item>
                        <Asset>601470</Asset>
                        <!-- Speicherstadt -->
                      </Item>
                    </UnlockAssets>
                  </ActionUnlockAsset>
                </Values>
              </TriggerAction>
            </Item>
          </TriggerActions>
        </Trigger>
        <TriggerSetup/>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

const WORKSPACE_TEXTS_XML: &str = r#"<?xml version="1.0"?>
<ModOps>
  <ModOp Type="add" Path="/TextExport/Texts">
    <Text>
      <GUID>1610000000</GUID>
      <Text>Pogobuckels Kramladen</Text>
    </Text>
    <Text>
      <GUID>1610000001</GUID>
      <Text>Alles für den modernen Großstadtmenschen.</Text>
    </Text>
  </ModOp>
</ModOps>
"#;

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

// ---------------------------------------------------------------------------
// Time conversions
// ---------------------------------------------------------------------------

#[test]
fn time_conversions_fix_min_sec_and_locale_handling() {
    // Canonical M:SS and plain minutes keep the MINTOSEC semantics.
    assert_eq!(min_to_sec("20:00"), Some(1200));
    assert_eq!(min_to_sec("1:30"), Some(90));
    assert_eq!(min_to_sec(" 2 : 05 "), Some(125));
    assert_eq!(min_to_sec("5:"), Some(300));
    assert_eq!(min_to_sec("90"), Some(5400));
    assert_eq!(min_to_sec("0:45"), Some(45));
    // `MINTOSEC("1:75")` returned 135 s; SECTOMIN then normalises to 2:15.
    assert_eq!(min_to_sec("1:75"), Some(135));
    assert_eq!(sec_to_min(135), "2:15");
    // Locale decimal separators: both `.` and `,` mean fractional minutes.
    // The original split on both characters and read 1,5 as 1 min 5 s.
    assert_eq!(min_to_sec("1.5"), Some(90));
    assert_eq!(min_to_sec("1,5"), Some(90));
    assert_eq!(min_to_sec("0.25"), Some(15));
    assert_eq!(min_to_sec("2,333333333"), Some(140));
    // Zero/empty/negative/garbage are rejected instead of producing ""/0.
    assert_eq!(min_to_sec(""), None);
    assert_eq!(min_to_sec("   "), None);
    assert_eq!(min_to_sec("0"), None);
    assert_eq!(min_to_sec("0:00"), None);
    assert_eq!(min_to_sec("-1:00"), None);
    assert_eq!(min_to_sec("-5"), None);
    assert_eq!(min_to_sec("1:2:3"), None);
    assert_eq!(min_to_sec("1,5:20"), None);
    assert_eq!(min_to_sec("1.5.5"), None);
    assert_eq!(min_to_sec("abc"), None);
    assert_eq!(min_to_sec("12:xx"), None);
    assert_eq!(min_to_sec("1."), None);
    assert_eq!(min_to_sec(".5"), Some(30));
    assert_eq!(
        min_to_sec("999999999999999999999999"),
        None,
        "overflow is rejected"
    );
    // u64 variant for millisecond waiting times.
    assert_eq!(min_to_seconds_u64("1,5"), Some(90));
    assert!(min_to_sec("9999999999").is_none());

    // SECTOMIN: "" below/at zero, M:SS otherwise.
    assert_eq!(sec_to_min(0), "");
    assert_eq!(sec_to_min(1), "0:01");
    assert_eq!(sec_to_min(59), "0:59");
    assert_eq!(sec_to_min(60), "1:00");
    assert_eq!(sec_to_min(1200), "20:00");
    assert_eq!(sec_to_min(3601), "60:01");

    // UPDATEDOCKLANDS does SECTOMIN(TraderTransferTime / 1000): truncation.
    assert_eq!(ms_to_min_text(0), "");
    assert_eq!(ms_to_min_text(1_200_000), "20:00");
    assert_eq!(ms_to_min_text(1_200_999), "20:00");
    assert_eq!(ms_to_min_text(999), "");
    assert_eq!(ms_to_min_text(90_000), "1:30");

    // SAVETRADETRADER does MINTOSEC(text) * 1000.
    assert_eq!(min_text_to_ms("20:00"), Some(1_200_000));
    assert_eq!(min_text_to_ms("1,5"), Some(90_000));
    assert_eq!(min_text_to_ms("0"), None);
}

// ---------------------------------------------------------------------------
// Goods grid (GOODSINFOGET / GOODSINFOSET)
// ---------------------------------------------------------------------------

#[test]
fn goods_grid_info_get_set_matches_pipe_text_semantics() {
    let mut grid = GoodsGrid::new();
    assert_eq!(grid.slots.len(), GOODS_SLOTS);
    assert_eq!(grid.len(), 0);
    assert!(grid.is_empty());
    // Empty and out-of-range slots read as "".
    assert_eq!(grid.info_get(0, GoodsField::Good), "");
    assert_eq!(grid.info_get(99, GoodsField::Unlock), "");
    // GOODSINFOSET on an empty slot was a no-op; out-of-range is an error.
    assert!(!grid.info_set(0, GoodsField::Good, "1010195").unwrap());
    assert!(matches!(
        grid.info_set(99, GoodsField::Good, "1010195"),
        Err(DocklandsError::InvalidSlot { slot: 99, len: 20 })
    ));
    assert!(grid.is_empty());

    grid.slots[3] = Some(GoodsEntry {
        good: first_trader(1010195),
        level: TradeLevel::Common,
        unlock: first_trader(131849),
    });
    assert_eq!(grid.len(), 1);
    assert_eq!(grid.info_get(3, GoodsField::Good), "1010195");
    assert_eq!(grid.info_get(3, GoodsField::Level), "Common");
    assert_eq!(grid.info_get(3, GoodsField::Unlock), "131849");
    assert_eq!(GoodsField::from_index(1), Some(GoodsField::Good));
    assert_eq!(GoodsField::from_index(0), None);
    assert_eq!(GoodsField::from_index(4), None);
    assert_eq!(GoodsField::Level.index(), 2);

    // GOODSINFOSET updates only occupied slots and validates GUIDs.
    assert!(grid.info_set(3, GoodsField::Level, "Rare").unwrap());
    assert_eq!(grid.get(3).unwrap().level, TradeLevel::Rare);
    assert_eq!(grid.info_get(3, GoodsField::Level), "Rare");
    assert!(grid.info_set(3, GoodsField::Level, "").unwrap());
    assert_eq!(grid.get(3).unwrap().level, TradeLevel::Common);
    assert!(grid.info_set(3, GoodsField::Good, "1010199").unwrap());
    assert_eq!(grid.info_get(3, GoodsField::Good), "1010199");
    assert!(grid.info_set(3, GoodsField::Unlock, "131850").unwrap());
    assert_eq!(grid.info_get(3, GoodsField::Unlock), "131850");
    assert!(grid.info_set(3, GoodsField::Good, "not-a-guid").is_err());
    assert!(grid.info_set(3, GoodsField::Unlock, "0").is_err());
    // Failed sets leave the previous value intact.
    assert_eq!(grid.info_get(3, GoodsField::Good), "1010199");

    // Unknown levels are preserved verbatim; Common needs no XML element.
    assert_eq!(
        TradeLevel::parse("Mythic"),
        TradeLevel::Custom("Mythic".into())
    );
    assert!(!TradeLevel::parse("Common").needs_element());
    assert!(TradeLevel::parse("Rare").needs_element());
    assert_eq!(TradeLevel::parse(""), TradeLevel::Common);

    // Construction from a record detects overflow and duplicate goods.
    let make_record = |goods: &[(u32, u32)]| TraderRecord {
        guid: first_trader(131819),
        desc: "131825".into(),
        icon: None,
        mood_image: None,
        levels: vec![TradeLevelRecord {
            unlock: first_trader(131849),
            trades: goods
                .iter()
                .map(|(good, level)| TradeGoodRecord {
                    good: first_trader(*good),
                    level: TradeLevel::parse(if *level == 1 { "Uncommon" } else { "Common" }),
                })
                .collect(),
        }],
    };
    let overfull: Vec<(u32, u32)> = (0..21).map(|index| (2_000_000 + index, 0)).collect();
    assert!(matches!(
        GoodsGrid::from_record(&make_record(&overfull)),
        Err(DocklandsError::GoodsOverflow {
            count: 21,
            max: 20,
            ..
        })
    ));
    assert!(matches!(
        GoodsGrid::from_record(&make_record(&[(1010195, 0), (1010196, 0), (1010195, 1)])),
        Err(DocklandsError::DuplicateGood { .. })
    ));
    let valid = GoodsGrid::from_record(&make_record(&[(1010195, 0), (1010196, 1)])).unwrap();
    assert_eq!(valid.len(), 2);
    assert_eq!(valid.info_get(0, GoodsField::Level), "Common");
    assert_eq!(valid.info_get(1, GoodsField::Level), "Uncommon");
}

// ---------------------------------------------------------------------------
// Trigger definition parsing (TRIGGERINFO / SETTRADETRIGGER data)
// ---------------------------------------------------------------------------

#[test]
fn trigger_info_reads_conditions_and_unknown_types() {
    let fixture = Fixture::new();
    let source = fixture.source();
    // AlwaysTrue (no ConditionPlayerCounter).
    let info = trade_trigger_info_from_file(
        &source.join("131852 [ImportTrader_Tattershire_Farms_Unlock3].xml"),
    )
    .unwrap();
    assert_eq!(info.type_name, "AlwaysTrue");
    assert_eq!(info.amount, "");
    assert_eq!(info.context, "");
    assert_eq!(info.kind(), TradeTriggerKind::AlwaysTrue);
    assert!(!info.kind().uses_amount());
    assert!(!info.kind().uses_context());

    // ImportedGoodAmount with Context.
    let info = trade_trigger_info_from_file(
        &source.join("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml"),
    )
    .unwrap();
    assert_eq!(info.type_name, "ImportedGoodAmount");
    assert_eq!(info.amount, "2000");
    assert_eq!(info.context, "120008");
    assert_eq!(info.amount_u32(), Some(2000));
    assert_eq!(info.context_guid(), Some(first_trader(120008)));
    assert_eq!(info.kind(), TradeTriggerKind::ImportedGoodAmount);
    assert!(info.kind().uses_context());

    // ActiveTradeContracts / ExportedGoodAmount have no context.
    let info = trade_trigger_info_from_file(
        &source.join("131850 [ImportTrader_Tattershire_Farms_Unlock1].xml"),
    )
    .unwrap();
    assert_eq!(info.type_name, "ActiveTradeContracts");
    assert_eq!(info.amount, "35");
    assert_eq!(info.context, "");
    assert!(!info.kind().uses_context());
    let info = trade_trigger_info_from_file(
        &source.join("131851 [ImportTrader_Tattershire_Farms_Unlock2].xml"),
    )
    .unwrap();
    assert_eq!(info.type_name, "ExportedGoodAmount");
    assert_eq!(info.amount, "500");

    // SETTRADETRIGGER's dead form mapping.
    let names = fixture_names();
    let info = trade_trigger_info_from_file(
        &source.join("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml"),
    )
    .unwrap();
    let form = TradeTriggerFormState::from_info(&info, &names);
    assert!(form.import_good);
    assert!(!form.always_true && !form.export_good && !form.active_contracts);
    assert_eq!(form.import_amount.as_deref(), Some("2000"));
    assert_eq!(form.export_amount, None);
    assert_eq!(form.active_contracts_amount, None);
    assert_eq!(form.context, "120008");
    assert_eq!(form.context_text, "Hop");
    let always = trade_trigger_info_from_file(
        &source.join("131852 [ImportTrader_Tattershire_Farms_Unlock3].xml"),
    )
    .unwrap();
    let form = TradeTriggerFormState::from_info(&always, &names);
    assert!(form.always_true);
    assert_eq!(form.import_amount, None);
    assert_eq!(form.context, "");

    // TRIGGERINFO defaults to AlwaysTrue when no player counter exists, and a
    // missing file is a clear error for the free function.
    assert!(matches!(
        trade_trigger_info_from_file(&source.join("999 [ImportTrader_Missing].xml")),
        Err(DocklandsError::MissingFile(_))
    ));
    let info = TradeTriggerInfo::from_document(
        &Document::parse(
            "<ModOps><Trigger><TriggerCondition><Values/></TriggerCondition></Trigger></ModOps>",
        )
        .unwrap(),
    );
    assert_eq!(info, TradeTriggerInfo::default());
    assert_eq!(
        TradeTriggerInfo::from_document(
            &Document::parse("<Trigger><TriggerCondition><Values><ConditionPlayerCounter><CounterAmount>7</CounterAmount></ConditionPlayerCounter></Values></TriggerCondition></Trigger>")
                .unwrap()
        ),
        TradeTriggerInfo::default(),
        "CounterAmount without PlayerCounter is ignored like TRIGGERINFO"
    );
    let info = TradeTriggerInfo::from_document(
        &Document::parse(
            "<Trigger><TriggerCondition><Values><ConditionPlayerCounter><PlayerCounter>Mystery</PlayerCounter><CounterAmount>7</CounterAmount></ConditionPlayerCounter></Values></TriggerCondition></Trigger>",
        )
        .unwrap(),
    );
    assert_eq!(info.type_name, "Mystery");
    assert!(matches!(info.kind(), TradeTriggerKind::Other(_)));
    assert!(!info.kind().is_supported());
}

// ---------------------------------------------------------------------------
// Open / refresh (CREATEDOCKLANDSGUI bootstrap + UPDATEDOCKLANDS)
// ---------------------------------------------------------------------------

#[test]
fn open_restores_workspace_and_loads_every_editor_field() {
    let fixture = Fixture::new();
    let mut controller = fixture.controller();
    let outcome = controller.open().expect("open workspace");
    assert!(outcome.restored_workspace);
    assert!(outcome.restored_traders);
    assert!(outcome.restored_triggers);
    assert!(!outcome.restored_trigger_file);
    assert!(!outcome.trigger_cache_applied);

    // Files seeded from the source folder.
    for name in [
        TRADE_CONTRACT_FILE,
        DOCKLAND_MAIN_FILE,
        DOCKLANDS_TRIGGER_FILE,
        "131849 [ImportTrader_Tattershire_Farms_Unlock0].xml",
        "1620000105 [ImportTrader_Trigger_Unlock0].xml",
    ] {
        assert!(
            fixture.workspace_file(name).is_file(),
            "workspace is missing {name}"
        );
    }
    assert!(
        fixture
            .workspace()
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_trader_00.png")
            .is_file(),
        "data tree is copied by RESTOREDOCKLANDS"
    );
    assert_eq!(
        read_text(
            &fixture
                .workspace()
                .join("data")
                .join("config")
                .join("gui")
                .join("texts_german.xml")
        ),
        WORKSPACE_TEXTS_XML
    );
    // The custom trader texts were overlaid into the dictionary.
    assert_eq!(
        controller.names().text_for_id("1610000000"),
        "Pogobuckels Kramladen"
    );

    let state = controller.state();
    // Traders are listed in XML order: TEXTFORID(name) | GUID | raw TraderDesc.
    let rows: Vec<(String, String, String)> = state
        .traders
        .iter()
        .map(|row| (row.name.clone(), row.guid.to_string(), row.desc.clone()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "Tattershire Farms".to_owned(),
                "131819".to_owned(),
                "131825".to_owned()
            ),
            ("FEEDL".to_owned(), "131820".to_owned(), "131831".to_owned()),
            (
                "Chanteuse".to_owned(),
                "131821".to_owned(),
                "131832".to_owned()
            ),
        ]
    );
    assert_eq!(state.traders[0].desc_text, "Tattershire Farms description");
    assert_eq!(state.traders[1].desc_text, "FEEDL description");

    // Trigger list: sorted by file name, display name from the file name.
    let trigger_rows: Vec<(String, String)> = state
        .triggers
        .iter()
        .map(|row| (row.name.clone(), row.guid.to_string()))
        .collect();
    assert_eq!(trigger_rows.len(), 11);
    assert_eq!(
        trigger_rows
            .first()
            .map(|(name, guid)| (name.as_str(), guid.as_str())),
        Some(("Chanteuse_Unlock0", "131769"))
    );
    assert_eq!(
        trigger_rows
            .last()
            .map(|(name, guid)| (name.as_str(), guid.as_str())),
        Some(("Gamma_Unlock0", "1620000107"))
    );
    assert!(trigger_rows.contains(&("Tattershire_Farms_Unlock0".to_owned(), "131849".to_owned())));
    assert!(trigger_rows.contains(&("Trigger_Unlock0".to_owned(), "1620000105".to_owned())));

    // First trader selected and loaded.
    assert_eq!(state.selected_trader, Some(0));
    let display = state.trader_display.as_ref().expect("trader display");
    assert_eq!(display.guid, first_trader(131819));
    assert_eq!(display.name, "Tattershire Farms");
    assert_eq!(display.desc, "131825");
    assert_eq!(display.desc_text, "Tattershire Farms description");
    assert_eq!(
        display.icon.as_deref(),
        Some("data/modgraphics/icons/icon_trader_00.png")
    );
    assert!(
        display.icon_exists,
        "icon is resolved under @ScriptDir/modgraphics"
    );
    assert_eq!(
        display.icon_path.as_deref(),
        Some(
            fixture
                .app
                .join("modgraphics")
                .join("data")
                .join("modgraphics")
                .join("icons")
                .join("icon_trader_00.png")
                .as_path()
        )
    );
    assert_eq!(
        display.mood_image.as_deref(),
        Some("data/modgraphics/icons/bgr_trader_00.png")
    );

    // Goods grid: 14 goods in XML order, default Common when <Level> is absent.
    assert_eq!(state.goods.len(), 14);
    let expected = [
        (1010195, "Common", 131849u32),
        (1010199, "Uncommon", 131849),
        (1010192, "Common", 131849),
        (120008, "Common", 131849),
        (114370, "Common", 131850),
        (120034, "Common", 131850),
        (1010198, "Common", 131850),
        (114357, "Common", 131850),
        (1010193, "Common", 131850),
        (112694, "Common", 131851),
        (1010194, "Uncommon", 131851),
        (1010236, "Rare", 131852),
        (112697, "Rare", 131852),
        (114369, "Rare", 131852),
    ];
    for (slot, (good, level, unlock)) in expected.iter().enumerate() {
        assert_eq!(
            state.goods.info_get(slot, GoodsField::Good),
            good.to_string(),
            "slot {slot} good"
        );
        assert_eq!(
            state.goods.info_get(slot, GoodsField::Level),
            *level,
            "slot {slot} level"
        );
        assert_eq!(
            state.goods.info_get(slot, GoodsField::Unlock),
            unlock.to_string(),
            "slot {slot} unlock"
        );
    }
    for slot in 14..GOODS_SLOTS {
        assert!(state.goods.get(slot).is_none());
    }

    // Waiting time: SECTOMIN(1200000 / 1000) = 20:00.
    assert_eq!(state.transfer_time_text, "20:00");

    // Module grid: rows Legendary, Epic, Rare, Uncommon, Base.
    assert_eq!(
        state.modules.values,
        [
            [2, 1, 1, 1, 2], // Export
            [2, 2, 2, 2, 5], // Storage
            [2, 1, 1, 1, 3], // Pier
            [2, 2, 1, 1, 2], // Speed
            [2, 1, 1, 0, 3], // Repair
            [2, 1, 1, 0, 2], // Item
        ]
    );
    assert_eq!(state.modules.additional(5, 0), 2);
    assert_eq!(state.modules.additional(5, 3), 0);
    assert_eq!(state.modules.base_limit(1), 5);

    // Trade upgrades: UI rows Legendary, Epic, Rare, Uncommon, Common.
    type UpgradeRow<'a> = (
        TradeRarity,
        Option<&'a str>,
        Option<&'a str>,
        Option<&'a str>,
    );
    let rows: Vec<UpgradeRow<'_>> = state
        .trade_upgrades
        .rows
        .iter()
        .map(|row| {
            (
                row.rarity,
                row.factor.as_deref(),
                row.needed_amount.as_deref(),
                row.maximum_allowed_goods.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (TradeRarity::Legendary, Some("2"), Some("7000"), Some("1")),
            (TradeRarity::Epic, Some("1.6"), Some("4000"), Some("2")),
            (TradeRarity::Rare, Some("1.4"), Some("2500"), Some("3")),
            (TradeRarity::Uncommon, Some("1.2"), Some("1000"), Some("4")),
            (TradeRarity::Common, Some("1"), None, Some("-1")),
        ]
    );

    // Costs: six slots, missing amount stays None, malformed/missing cleared.
    assert_eq!(state.costs.slots.len(), COST_SLOTS);
    assert_eq!(state.costs.slots[0].ingredient, Some(first_trader(1010017)));
    assert_eq!(state.costs.slots[0].amount, Some(25000));
    assert_eq!(state.costs.slots[1].ingredient, Some(first_trader(1010196)));
    assert_eq!(state.costs.slots[1].amount, Some(20));
    assert_eq!(state.costs.slots[2].ingredient, Some(first_trader(1010202)));
    assert_eq!(state.costs.slots[2].amount, None);
    for slot in state.costs.slots.iter().skip(3) {
        assert_eq!(slot.ingredient, None);
        assert_eq!(slot.amount, None);
    }

    // Dock trigger state from DocklandsTrigger.xml (population 15000002, 1/250).
    assert_eq!(state.trigger_state.mode, TriggerMode::Population);
    assert_eq!(
        state.trigger_state.unhide_population.guid,
        Some(first_trader(15000002))
    );
    assert_eq!(state.trigger_state.unhide_population.amount, Some(1));
    assert_eq!(
        state.trigger_state.unlock_population.guid,
        Some(first_trader(15000002))
    );
    assert_eq!(state.trigger_state.unlock_population.amount, Some(250));
    assert_eq!(state.trigger_state.unhide_object, TriggerTarget::EMPTY);
    assert_eq!(state.trigger_state.unlock_object, TriggerTarget::EMPTY);

    // Trigger editor starts reset and the selector is clear.
    assert_eq!(state.selected_trigger, None);
    assert_eq!(state.trigger_editor, TradeTriggerEditor::default());
    assert_eq!(state.selector, vec![false; GOODS_SLOTS]);
    assert!(state.warnings.is_empty(), "warnings: {:?}", state.warnings);
    assert_eq!(outcome.refresh.trader_count, 3);
    assert_eq!(outcome.refresh.trigger_count, 11);
    assert_eq!(outcome.refresh.goods_count, 14);
    assert_eq!(outcome.refresh.selected_trader, Some(first_trader(131819)));

    // Opening again is stable and does not re-copy the workspace.
    let second = controller.open().expect("re-open workspace");
    assert!(!second.restored_workspace);
    assert!(!second.restored_traders);
    assert!(!second.restored_triggers);
    assert!(!second.restored_trigger_file);
    assert_eq!(controller.state().traders.len(), 3);
}

#[test]
fn open_applies_the_601470_trigger_cache_like_findtriggers() {
    let fixture = Fixture::new();
    // FINDTRIGGERS("601470") prefers the _tTriggers cache over
    // DocklandsTrigger.xml when the cache exists.
    write_text(
        &fixture
            .app
            .join("EditorFiles")
            .join("_tTriggers")
            .join("601470.xml"),
        "1\n5\n3\n15000002\n1\n4\n777\n15000002\n\n\n\n\n",
    );
    let mut controller = fixture.controller();
    let outcome = controller.open().expect("open workspace with cache");
    assert!(outcome.trigger_cache_applied);
    assert_eq!(
        controller.state().trigger_state.mode,
        TriggerMode::Population
    );
    assert_eq!(
        controller.state().trigger_state.unhide_population.amount,
        Some(3)
    );
    assert_eq!(
        controller.state().trigger_state.unlock_population.amount,
        Some(777)
    );
    // The trader state is unaffected by the trigger cache.
    assert_eq!(controller.state().selected_trader, Some(0));
    assert_eq!(controller.state().goods.len(), 14);
}

// ---------------------------------------------------------------------------
// SELECTTRADER / SELECTTRIGGER / UPDATESELECTOR / UPDATETRIGGERBUTTONS
// ---------------------------------------------------------------------------

#[test]
fn select_trader_populates_goods_and_header_without_stale_state() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();

    // Select the second trader (missing icon, 3 goods over 2 triggers).
    let selection = controller.select_trader(first_trader(131820)).unwrap();
    assert_eq!(selection.index, 1);
    assert_eq!(selection.goods_count, 3);
    assert_eq!(selection.display.name, "FEEDL");
    assert_eq!(selection.display.desc, "131831");
    assert_eq!(selection.display.desc_text, "FEEDL description");
    assert!(!selection.display.icon_exists);
    assert_eq!(
        selection.display.icon_path.as_deref(),
        Some(
            fixture
                .app
                .join("modgraphics")
                .join("data")
                .join("ui")
                .join("2kimages")
                .join("main")
                .join("3dicons")
                .join("trader_docklands")
                .join("icon_missing.png")
                .as_path()
        )
    );
    let state = controller.state();
    assert_eq!(state.selected_trader, Some(1));
    assert_eq!(
        state.trader_display.as_ref().unwrap().guid,
        first_trader(131820)
    );
    assert_eq!(state.goods.len(), 3);
    assert_eq!(state.goods.info_get(0, GoodsField::Good), "1010200");
    assert_eq!(state.goods.info_get(2, GoodsField::Level), "Uncommon");
    assert_eq!(state.goods.info_get(2, GoodsField::Unlock), "131830");
    // Missing icon produces a warning, but stale header data is cleared.
    assert!(
        state
            .warnings
            .iter()
            .any(|warning| warning.contains("icon not found")),
        "warnings: {:?}",
        state.warnings
    );
    assert_eq!(
        state.current_trader.as_ref().unwrap().guid,
        first_trader(131820)
    );
    assert_eq!(state.current_trader.as_ref().unwrap().levels.len(), 2);

    // Selecting a trader resets the goods selector.
    controller.update_selector(Some(2), true);
    assert!(controller.state().selector[2]);
    controller.select_trader(first_trader(131821)).unwrap();
    assert!(controller.state().selector.iter().all(|flag| !flag));
    assert_eq!(controller.state().selected_trader, Some(2));
    assert_eq!(
        controller.state().trader_display.as_ref().unwrap().name,
        "Chanteuse"
    );
    assert_eq!(controller.state().goods.len(), 0);
    assert_eq!(controller.state().goods.slots.len(), GOODS_SLOTS);
    assert!(
        controller
            .state()
            .current_trader
            .as_ref()
            .unwrap()
            .levels
            .is_empty()
    );

    // Unknown GUID is an error, not a silent stale selection.
    assert!(matches!(
        controller.select_trader(first_trader(999_999)),
        Err(DocklandsError::TraderNotFound { .. })
    ));
    assert_eq!(controller.state().selected_trader, Some(2));
}

#[test]
fn select_trigger_fills_editor_flags_and_highlights_goods_slots() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();

    // ImportedGoodAmount with context: all fields enabled and slots 0..3 lit.
    let selection = controller
        .select_trigger(first_trader(131849), true)
        .unwrap();
    assert_eq!(selection.info.type_name, "ImportedGoodAmount");
    assert_eq!(selection.info.amount, "2000");
    assert_eq!(selection.info.context, "120008");
    assert_eq!(selection.highlighted_slots, vec![0, 1, 2, 3]);
    let state = controller.state();
    assert_eq!(
        state.selected_trigger,
        Some(3),
        "fourth trigger file in sorted order"
    );
    assert_eq!(state.trigger_editor.type_name, "ImportedGoodAmount");
    assert_eq!(state.trigger_editor.amount, "2000");
    assert_eq!(state.trigger_editor.context, "120008");
    assert_eq!(state.trigger_editor.context_text, "Hop");
    assert!(state.trigger_editor.amount_enabled);
    assert!(state.trigger_editor.context_enabled);
    assert!(state.trigger_editor.good_label_enabled);
    let expected_flags: Vec<bool> = (0..GOODS_SLOTS).map(|slot| slot < 4).collect();
    assert_eq!(state.selector, expected_flags);

    // ActiveTradeContracts: amount enabled, context disabled, no highlights.
    controller.update_selector(Some(7), true);
    let selection = controller
        .select_trigger(first_trader(131850), false)
        .unwrap();
    assert_eq!(selection.info.type_name, "ActiveTradeContracts");
    assert_eq!(selection.info.amount, "35");
    assert_eq!(selection.info.context, "");
    assert!(selection.highlighted_slots.is_empty());
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "ActiveTradeContracts");
    assert_eq!(editor.amount, "35");
    assert_eq!(editor.context, "");
    assert_eq!(editor.context_text, "");
    assert!(editor.amount_enabled);
    assert!(!editor.context_enabled);
    assert!(!editor.good_label_enabled);
    assert!(
        controller.state().selector[7],
        "UPDATE=0 leaves the previous selection untouched"
    );

    // ExportedGoodAmount.
    controller
        .select_trigger(first_trader(131851), true)
        .unwrap();
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "ExportedGoodAmount");
    assert_eq!(editor.amount, "500");
    assert!(editor.amount_enabled);
    assert!(!editor.context_enabled);
    assert_eq!(editor.context_text, "");
    assert_eq!(
        controller.state().selector,
        vec![
            false, false, false, false, false, false, false, false, false, true, true, false,
            false, false, false, false, false, false, false, false
        ],
        "fresh selection highlights only the goods unlocked by 131851 (slots 9,10)"
    );

    // AlwaysTrue disables every field and clears any leftover context label.
    controller.state_mut().trigger_editor.context_text = "stale".to_owned();
    let selection = controller
        .select_trigger(first_trader(131852), true)
        .unwrap();
    assert_eq!(selection.info.type_name, "AlwaysTrue");
    assert_eq!(selection.info.amount, "");
    assert_eq!(selection.info.context, "");
    assert_eq!(selection.highlighted_slots, vec![11, 12, 13]);
    let editor = &controller.state().trigger_editor;
    assert!(!editor.amount_enabled);
    assert!(!editor.context_enabled);
    assert!(!editor.good_label_enabled);
    assert_eq!(editor.context_text, "");
    assert_eq!(selection.index, 6);

    // Trigger info helper agrees with the editor.
    assert_eq!(
        controller.trigger_info(first_trader(131852)).unwrap(),
        selection.info
    );
    assert!(matches!(
        controller.select_trigger(first_trader(999_999), false),
        Err(DocklandsError::TriggerNotFound { .. })
    ));

    // UPDATESELECTOR semantics (no off-by-one over slot 20).
    controller.update_selector(Some(19), true);
    assert!(controller.state().selector[19]);
    assert_eq!(
        controller
            .state()
            .selector
            .iter()
            .filter(|flag| **flag)
            .count(),
        1
    );
    controller.update_selector(None, false);
    assert!(
        controller.state().selector[19],
        "fresh=0, sel=-1 is a no-op"
    );
    controller.update_selector(Some(100), false);
    assert_eq!(
        controller
            .state()
            .selector
            .iter()
            .filter(|flag| **flag)
            .count(),
        1
    );
    controller.update_selector(None, true);
    assert!(controller.state().selector.iter().all(|flag| !flag));
}

#[test]
fn trigger_button_states_and_goods_button_clicks() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();

    // Default editor: AlwaysTrue, everything disabled.
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "AlwaysTrue");
    assert!(!editor.amount_enabled && !editor.context_enabled && !editor.good_label_enabled);

    controller.set_trade_trigger_type("ImportedGoodAmount");
    let editor = &controller.state().trigger_editor;
    assert!(editor.amount_enabled && editor.context_enabled && editor.good_label_enabled);
    assert_eq!(editor.context_text, "");
    controller.state_mut().trigger_editor.context = "120008".to_owned();
    controller.update_trigger_buttons();
    assert_eq!(controller.state().trigger_editor.context_text, "Hop");
    controller.set_trade_trigger_type("ExportedGoodAmount");
    let editor = &controller.state().trigger_editor;
    assert!(editor.amount_enabled && !editor.context_enabled);
    assert_eq!(editor.context_text, "");
    controller.set_trade_trigger_type("MysteryType");
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "MysteryType");
    assert!(editor.amount_enabled && !editor.context_enabled && !editor.good_label_enabled);

    // CHECKGOODSBUTTONS: clicking slot 5 selects trigger 131850 and highlights
    // only that slot (UPDATESELECTOR default FRESH=1); it does not save.
    controller
        .select_trigger(first_trader(131849), true)
        .unwrap();
    let path_before = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let bytes_before = fs::read(&path_before).unwrap();
    let selection = controller
        .check_goods_buttons(5)
        .unwrap()
        .expect("trigger selected");
    assert_eq!(selection.info.type_name, "ActiveTradeContracts");
    assert_eq!(selection.info.amount, "35");
    assert_eq!(controller.state().selected_trigger, Some(4));
    let flags: Vec<usize> = controller
        .state()
        .selector
        .iter()
        .enumerate()
        .filter_map(|(slot, selected)| selected.then_some(slot))
        .collect();
    assert_eq!(flags, vec![5]);
    assert_eq!(
        fs::read(&path_before).unwrap(),
        bytes_before,
        "clicking a goods button does not modify XML"
    );

    // Empty slot: no-op. Out-of-range slot: error.
    controller.select_trader(first_trader(131820)).unwrap();
    controller.update_selector(Some(0), true);
    assert!(controller.check_goods_buttons(5).unwrap().is_none());
    assert!(controller.state().selector[0]);
    assert!(matches!(
        controller.check_goods_buttons(GOODS_SLOTS),
        Err(DocklandsError::InvalidSlot { slot: 20, len: 20 })
    ));
    // A slot whose trigger file does not exist cannot be edited.
    controller.state_mut().goods.slots[1]
        .as_mut()
        .unwrap()
        .unlock = first_trader(140_000_999);
    assert!(matches!(
        controller.check_goods_buttons(1),
        Err(DocklandsError::TriggerNotFound { .. })
    ));
}

#[test]
fn goods_context_menu_actions_follow_5_55_semantics_and_persist() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    controller.select_trader(first_trader(131820)).unwrap();
    // Initial grid: 1010200 Common/131829, 1010216 Common/131829,
    // 1010213 Uncommon/131830.

    // Set level on an occupied slot: saved immediately and the trader is
    // reselected (SAVETRADETRADER + SELECTTRADER).
    let saved = controller
        .set_goods_level(1, TradeLevel::Epic)
        .unwrap()
        .expect("level saved");
    assert_eq!(saved.trader, first_trader(131820));
    assert_eq!(saved.groups, 2);
    assert_eq!(controller.state().selected_trader, Some(1));
    assert_eq!(
        controller.state().goods.info_get(1, GoodsField::Level),
        "Epic"
    );
    let doc = parse_file(&trade_path);
    let trader = trader_item_number(&doc, "131820");
    let trades = doc
        .child(
            doc.child(doc.child(trader, "TradeLevels").unwrap(), "Item")
                .unwrap(),
            "Trades",
        )
        .unwrap();
    let second_good = doc.children_named(trades, "Item").nth(1).unwrap();
    assert_eq!(
        doc.child_text(second_good, "Good").unwrap().trim(),
        "1010216"
    );
    assert_eq!(doc.child_text(second_good, "Level").unwrap().trim(), "Epic");
    // Empty slot / out-of-range handling.
    assert!(
        controller
            .set_goods_level(5, TradeLevel::Rare)
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        controller.set_goods_level(GOODS_SLOTS, TradeLevel::Rare),
        Err(DocklandsError::InvalidSlot { .. })
    ));

    // Move right only swaps when the right neighbour is occupied (legacy
    // condition); moving into the empty slot 3 is a no-op.
    assert!(controller.move_goods_right(2).unwrap().is_none());
    assert_eq!(
        controller.state().goods.info_get(2, GoodsField::Good),
        "1010213"
    );
    // Swap 0 and 1 inside the same trigger group; order survives reload.
    controller.move_goods_right(0).unwrap().expect("swap 0/1");
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Good),
        "1010216"
    );
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Level),
        "Epic"
    );
    assert_eq!(
        controller.state().goods.info_get(1, GoodsField::Good),
        "1010200"
    );
    assert_eq!(
        controller.state().goods.info_get(1, GoodsField::Level),
        "Common"
    );
    controller.move_goods_left(1).unwrap().expect("swap back");
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Good),
        "1010200"
    );
    assert!(controller.move_goods_left(0).unwrap().is_none());

    // Remove slot 1: 1010213 shifts left, saved grid compacts to two slots.
    controller.remove_goods(1).unwrap().expect("removed");
    assert_eq!(controller.state().goods.len(), 2);
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Good),
        "1010200"
    );
    assert_eq!(
        controller.state().goods.info_get(1, GoodsField::Good),
        "1010213"
    );
    assert!(controller.remove_goods(5).unwrap().is_none());

    // Choose on an occupied slot replaces only the good, keeping level+unlock.
    controller.choose_goods(0, first_trader(1010999)).unwrap();
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Good),
        "1010999"
    );
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Level),
        "Common"
    );
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Unlock),
        "131829"
    );

    // Choose on an empty slot inherits the nearest occupied slot to the left
    // (slot 1: 1010213 Uncommon/131830) and compacts into that trigger group.
    controller.choose_goods(4, first_trader(1010998)).unwrap();
    assert_eq!(controller.state().goods.len(), 3);
    assert_eq!(
        controller.state().goods.info_get(2, GoodsField::Good),
        "1010998"
    );
    assert_eq!(
        controller.state().goods.info_get(2, GoodsField::Level),
        "Uncommon"
    );
    assert_eq!(
        controller.state().goods.info_get(2, GoodsField::Unlock),
        "131830"
    );

    // Duplicate choose is rejected without changing state or file.
    let before = controller.state().goods.clone();
    let bytes = fs::read(&trade_path).unwrap();
    assert!(matches!(
        controller.choose_goods(0, first_trader(1010213)),
        Err(DocklandsError::DuplicateGood { .. })
    ));
    assert_eq!(controller.state().goods, before);
    assert_eq!(fs::read(&trade_path).unwrap(), bytes);

    // 5.55 Insert: shifts slots 0..=last_occupied right, preserving the level
    // and trigger of every shifted good; the new good takes the clicked slot's
    // level+trigger.
    let saved = controller
        .insert_goods(0, first_trader(1010997))
        .unwrap()
        .expect("inserted");
    assert_eq!(saved.goods, 4);
    assert_eq!(controller.state().goods.len(), 4);
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Good),
        "1010997"
    );
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Level),
        "Common"
    );
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Unlock),
        "131829"
    );
    assert_eq!(
        controller.state().goods.info_get(1, GoodsField::Good),
        "1010999"
    );
    assert_eq!(
        controller.state().goods.info_get(2, GoodsField::Good),
        "1010213"
    );
    assert_eq!(
        controller.state().goods.info_get(2, GoodsField::Level),
        "Uncommon"
    );
    assert_eq!(
        controller.state().goods.info_get(2, GoodsField::Unlock),
        "131830"
    );
    assert_eq!(
        controller.state().goods.info_get(3, GoodsField::Good),
        "1010998"
    );
    assert_eq!(
        controller.state().goods.info_get(3, GoodsField::Level),
        "Uncommon"
    );
    // Duplicate insert (the old entry would shift and duplicate) is rejected.
    let before = controller.state().goods.clone();
    assert!(matches!(
        controller.insert_goods(0, first_trader(1010997)),
        Err(DocklandsError::DuplicateGood { .. })
    ));
    assert_eq!(controller.state().goods, before);

    // Insert into a completely empty grid falls back to Common + the first
    // trigger definition instead of the hard-coded 131849.
    controller.select_trader(first_trader(131821)).unwrap();
    controller
        .insert_goods(0, first_trader(1010996))
        .unwrap()
        .expect("inserted into empty grid");
    assert_eq!(controller.state().goods.len(), 1);
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Good),
        "1010996"
    );
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Level),
        "Common"
    );
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Unlock),
        "131769"
    );

    // A full grid (slot 19 occupied) makes Insert a no-op like 5.55.
    controller.select_trader(first_trader(131820)).unwrap();
    {
        let state = controller.state_mut();
        for (slot, entry) in state.goods.slots.iter_mut().enumerate() {
            *entry = Some(GoodsEntry {
                good: first_trader(2_100_000 + slot as u32),
                level: TradeLevel::Common,
                unlock: first_trader(131829),
            });
        }
    }
    let before = controller.state().goods.clone();
    assert!(
        controller
            .insert_goods(0, first_trader(1010995))
            .unwrap()
            .is_none()
    );
    assert_eq!(controller.state().goods, before);
    assert_eq!(controller.state().goods.len(), GOODS_SLOTS);
}

// ---------------------------------------------------------------------------
// SAVETRADETRADER
// ---------------------------------------------------------------------------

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

#[test]
fn save_trade_trader_writes_groups_comments_and_roundtrips() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();
    {
        let state = controller.state_mut();
        state.transfer_time_text = "15:30".to_owned();
        // Change a level, move one good to another trigger, switch a level back
        // to Common and append a new good in an empty slot.
        assert!(state.goods.info_set(1, GoodsField::Level, "Epic").unwrap());
        state.goods.slots[8].as_mut().unwrap().unlock = first_trader(131851);
        assert!(
            state
                .goods
                .info_set(13, GoodsField::Level, "Common")
                .unwrap()
        );
        state.goods.slots[14] = Some(GoodsEntry {
            good: first_trader(1_010_300),
            level: TradeLevel::Epic,
            unlock: first_trader(131851),
        });
    }
    let save = controller.save_trade_trader(None).expect("save trader");
    assert_eq!(save.trader, first_trader(131819));
    assert_eq!(save.transfer_time_ms, 930_000);
    assert_eq!(save.transfer_time_text, "15:30");
    assert_eq!(save.groups, 4);
    assert_eq!(save.goods, 15);
    assert!(save.warnings.is_empty(), "warnings: {:?}", save.warnings);
    assert_eq!(controller.state().transfer_time_text, "15:30");

    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let xml = read_text(&path);
    let doc = parse_file(&path);
    let feature = doc
        .descendants_named(doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .expect("TradeContractFeature");
    assert_eq!(
        doc.child_text(feature, "TraderTransferTime")
            .unwrap()
            .trim(),
        "930000"
    );
    // TraderTransferTime was updated in place, not moved to the end.
    let feature_children: Vec<&str> = doc
        .child_elements(feature)
        .filter_map(|node| doc.name(node))
        .collect();
    assert_eq!(feature_children[0], "TraderParticipant");
    assert_eq!(feature_children[1], "TraderShip");
    assert_eq!(feature_children[2], "TraderTransferTime");
    assert_eq!(feature_children[3], "Traders");
    assert!(feature_children.contains(&"DefaultTradeAmount"));
    assert!(feature_children.contains(&"TradeHistoryMaxLength"));

    let trader = trader_item_number(&doc, "131819");
    let trader_children: Vec<&str> = doc
        .child_elements(trader)
        .filter_map(|node| doc.name(node))
        .collect();
    assert_eq!(
        trader_children,
        vec![
            "TraderName",
            "TraderDesc",
            "TradeLevels",
            "TraderIcon",
            "TraderMoodImage"
        ],
        "TradeLevels is rebuilt in place, before the icon nodes"
    );
    let levels = doc.child(trader, "TradeLevels").unwrap();
    let level_items: Vec<NodeId> = doc.children_named(levels, "Item").collect();
    assert_eq!(level_items.len(), 4);
    let unlocks: Vec<String> = level_items
        .iter()
        .map(|item| doc.child_text(*item, "Unlock").unwrap().trim().to_owned())
        .collect();
    assert_eq!(unlocks, vec!["131849", "131850", "131851", "131852"]);

    // Level comments: Context, Amount, condition type in order; good names on
    // each trade. The missing Context for ActiveTradeContracts/ExportedGoodAmount
    // is omitted, and AlwaysTrue has neither Context nor Amount.
    let comments: Vec<Vec<String>> = level_items
        .iter()
        .map(|item| comments_of(&doc, *item))
        .collect();
    assert_eq!(
        comments[0],
        vec!["Context: Hop", "Amount: 2000", "ImportedGoodAmount"]
    );
    assert_eq!(comments[1], vec!["Amount: 35", "ActiveTradeContracts"]);
    assert_eq!(comments[2], vec!["Amount: 500", "ExportedGoodAmount"]);
    assert_eq!(comments[3], vec!["AlwaysTrue"]);

    // Group 131850 lost good 1010193 to 131851; group 131851 gained it and the
    // new 1010300 in grid order.
    let goods_of = |item: NodeId| -> Vec<(String, Option<String>)> {
        let trades = doc.child(item, "Trades").unwrap();
        doc.children_named(trades, "Item")
            .map(|trade| {
                (
                    doc.child_text(trade, "Good").unwrap().trim().to_owned(),
                    doc.child_text(trade, "Level")
                        .map(|level| level.trim().to_owned()),
                )
            })
            .collect()
    };
    assert_eq!(
        goods_of(level_items[0]),
        vec![
            ("1010195".to_owned(), None),
            ("1010199".to_owned(), Some("Epic".to_owned())),
            ("1010192".to_owned(), None),
            ("120008".to_owned(), None),
        ]
    );
    assert_eq!(
        goods_of(level_items[1]),
        vec![
            ("114370".to_owned(), None),
            ("120034".to_owned(), None),
            ("1010198".to_owned(), None),
            ("114357".to_owned(), None),
        ]
    );
    assert_eq!(
        goods_of(level_items[2]),
        vec![
            ("1010193".to_owned(), None),
            ("112694".to_owned(), None),
            ("1010194".to_owned(), Some("Uncommon".to_owned())),
            ("1010300".to_owned(), Some("Epic".to_owned())),
        ]
    );
    assert_eq!(
        goods_of(level_items[3]),
        vec![
            ("1010236".to_owned(), Some("Rare".to_owned())),
            ("112697".to_owned(), Some("Rare".to_owned())),
            ("114369".to_owned(), None),
        ],
        "Common omits <Level>"
    );
    // Comments use the shipped file's no-padding style: `<!--Text-->`.
    assert!(xml.contains("<!--Context: Hop-->"), "{xml}");
    assert!(xml.contains("<!--Amount: 2000-->"));
    assert!(xml.contains("<!--ImportedGoodAmount-->"));
    assert!(xml.contains("<!--Potatoes-->"));
    assert!(
        xml.contains("<!--1010300-->"),
        "unknown good name falls back to the GUID"
    );

    // Untouched trader records are still present and semantically intact.
    let second = trader_item_number(&doc, "131820");
    let second_levels = doc.child(second, "TradeLevels").unwrap();
    assert_eq!(doc.children_named(second_levels, "Item").count(), 2);
    assert!(xml.contains("<TraderName>131820</TraderName>"));
    assert!(xml.contains("<TraderName>131821</TraderName>"));
    assert!(xml.contains(
        "<TraderIcon>data/ui/2kimages/main/3dicons/trader_docklands/icon_missing.png</TraderIcon>"
    ));

    // Round-trip: reload and compare the persisted grid. Grouping by trigger
    // moves good 1010193 after the 131849/131850 groups; the reloaded order is
    // therefore A(4), B(4), C(4), D(3).
    controller.refresh().expect("refresh after save");
    controller.select_trader(first_trader(131819)).unwrap();
    let state = controller.state();
    assert_eq!(state.transfer_time_text, "15:30");
    assert_eq!(state.goods.len(), 15);
    let reloaded: Vec<(String, String, String)> = (0..15)
        .map(|slot| {
            (
                state.goods.info_get(slot, GoodsField::Good),
                state.goods.info_get(slot, GoodsField::Level),
                state.goods.info_get(slot, GoodsField::Unlock),
            )
        })
        .collect();
    let expected: Vec<(&str, &str, &str)> = vec![
        ("1010195", "Common", "131849"),
        ("1010199", "Epic", "131849"),
        ("1010192", "Common", "131849"),
        ("120008", "Common", "131849"),
        ("114370", "Common", "131850"),
        ("120034", "Common", "131850"),
        ("1010198", "Common", "131850"),
        ("114357", "Common", "131850"),
        ("1010193", "Common", "131851"),
        ("112694", "Common", "131851"),
        ("1010194", "Uncommon", "131851"),
        ("1010300", "Epic", "131851"),
        ("1010236", "Rare", "131852"),
        ("112697", "Rare", "131852"),
        ("114369", "Common", "131852"),
    ];
    assert_eq!(
        reloaded,
        expected
            .into_iter()
            .map(|(good, level, unlock)| (good.to_owned(), level.to_owned(), unlock.to_owned()))
            .collect::<Vec<_>>()
    );
    // Saving the reloaded grid again is stable (same group order, no duplicates).
    let second_save = controller.save_trade_trader(None).unwrap();
    assert_eq!(second_save.groups, 4);
    assert_eq!(second_save.goods, 15);
    let after = parse_file(&path);
    let trader = trader_item_number(&after, "131819");
    assert_eq!(
        after
            .children_named(after.child(trader, "TradeLevels").unwrap(), "Item")
            .count(),
        4
    );
}

#[test]
fn save_trade_trader_deduplicates_repeated_triggers_and_uses_default_for_missing_trigger() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131820)).unwrap();
    {
        let state = controller.state_mut();
        // Three goods: 131829, 131830, 131829 (interleaved repeated trigger),
        // plus an unknown trigger in a fourth slot.
        state.transfer_time_text = "2:00".to_owned();
        state.goods.slots[1].as_mut().unwrap().unlock = first_trader(131829);
        state.goods.slots[2].as_mut().unwrap().unlock = first_trader(131829);
        state.goods.slots[3] = Some(GoodsEntry {
            good: first_trader(1_010_400),
            level: TradeLevel::Uncommon,
            unlock: first_trader(140_000_999),
        });
    }
    let save = controller.save_trade_trader(None).expect("save");
    assert_eq!(save.groups, 2, "repeated 131829 collapses to one group");
    assert_eq!(save.goods, 4);
    assert_eq!(save.warnings.len(), 1, "warnings: {:?}", save.warnings);
    assert!(save.warnings[0].contains("140000999"));

    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let doc = parse_file(&path);
    let trader = trader_item_number(&doc, "131820");
    let levels = doc.child(trader, "TradeLevels").unwrap();
    let items: Vec<NodeId> = doc.children_named(levels, "Item").collect();
    assert_eq!(items.len(), 2);
    assert_eq!(doc.child_text(items[0], "Unlock").unwrap().trim(), "131829");
    assert_eq!(
        doc.child_text(items[1], "Unlock").unwrap().trim(),
        "140000999"
    );
    assert_eq!(
        comments_of(&doc, items[1]),
        vec!["AlwaysTrue"],
        "missing trigger file falls back to AlwaysTrue comments"
    );
    let first_trades = doc.child(items[0], "Trades").unwrap();
    let goods: Vec<String> = doc
        .children_named(first_trades, "Item")
        .map(|trade| doc.child_text(trade, "Good").unwrap().trim().to_owned())
        .collect();
    assert_eq!(goods, vec!["1010200", "1010216", "1010213"]);
    // The saved data flag: wait time 2:00 = 120000 ms.
    let feature = doc
        .descendants_named(doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .unwrap();
    assert_eq!(
        doc.child_text(feature, "TraderTransferTime")
            .unwrap()
            .trim(),
        "120000"
    );
}

#[test]
fn save_trade_trader_rejects_defects_before_writing() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let before = fs::read(&path).unwrap();

    // Invalid waiting time: legacy wrote TraderTransferTime=0.
    controller.state_mut().transfer_time_text = "abc".to_owned();
    assert!(matches!(
        controller.save_trade_trader(None),
        Err(DocklandsError::InvalidWaitTime { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
    controller.state_mut().transfer_time_text = "20:00".to_owned();

    // Explicit GUID that does not own the goods grid.
    assert!(matches!(
        controller.save_trade_trader(Some(first_trader(131820))),
        Err(DocklandsError::GoodsGridMismatch { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Duplicate good in two slots.
    controller.state_mut().goods.slots[4] = Some(GoodsEntry {
        good: first_trader(1010195),
        level: TradeLevel::Common,
        unlock: first_trader(131850),
    });
    assert!(matches!(
        controller.save_trade_trader(None),
        Err(DocklandsError::DuplicateGood { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Good without an unlock trigger (legacy dropped it silently).
    controller.select_trader(first_trader(131819)).unwrap();
    controller.state_mut().goods.slots[5]
        .as_mut()
        .unwrap()
        .unlock = Guid::new(0);
    assert!(matches!(
        controller.save_trade_trader(None),
        Err(DocklandsError::UnassignedGood { slot: 5, .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Valid explicit GUID equal to the current trader succeeds.
    controller.select_trader(first_trader(131819)).unwrap();
    let saved = controller
        .save_trade_trader(Some(first_trader(131819)))
        .expect("explicit current GUID");
    assert_eq!(saved.trader, first_trader(131819));
    assert!(fs::read(&path).unwrap() != before);
}

#[test]
fn select_trader_reports_duplicate_goods_overflow_and_malformed_levels() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let original = read_text(&path);
    let empty_third = "<TradeLevels />";
    assert!(original.contains(empty_third));

    // Duplicate goods in the trader record.
    let duplicate = r#"<TradeLevels>
                <Item>
                  <Unlock>131849</Unlock>
                  <Trades>
                    <Item><Good>1010195</Good></Item>
                    <Item><Good>1010195</Good></Item>
                  </Trades>
                </Item>
              </TradeLevels>"#;
    write_text(&path, &original.replace(empty_third, duplicate));
    controller.refresh().unwrap();
    assert!(matches!(
        controller.select_trader(first_trader(131821)),
        Err(DocklandsError::DuplicateGood { .. })
    ));

    // 21 goods overflow the fixed 20-slot grid; legacy silently dropped #21.
    let mut overflow = String::from("<TradeLevels><Item><Unlock>131849</Unlock><Trades>");
    for index in 0..21 {
        overflow.push_str(&format!("<Item><Good>{}</Good></Item>", 2_000_000 + index));
    }
    overflow.push_str("</Trades></Item></TradeLevels>");
    write_text(&path, &original.replace(empty_third, &overflow));
    controller.refresh().unwrap();
    assert!(matches!(
        controller.select_trader(first_trader(131821)),
        Err(DocklandsError::GoodsOverflow {
            count: 21,
            max: 20,
            ..
        })
    ));

    // Missing Unlock used to reuse the previous trigger GUID.
    let missing_unlock = r#"<TradeLevels>
                <Item>
                  <Trades>
                    <Item><Good>1010195</Good></Item>
                  </Trades>
                </Item>
              </TradeLevels>"#;
    write_text(&path, &original.replace(empty_third, missing_unlock));
    controller.refresh().unwrap();
    assert!(matches!(
        controller.select_trader(first_trader(131821)),
        Err(DocklandsError::InvalidData { .. })
    ));

    // Restore and confirm the healthy trader still loads.
    write_text(&path, &original);
    controller.refresh().unwrap();
    let selection = controller.select_trader(first_trader(131821)).unwrap();
    assert_eq!(selection.goods_count, 0);
}

#[test]
fn refresh_does_not_truncate_trader_list_on_missing_desc_or_bad_row() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let original = read_text(&path);
    // Remove the second trader's <TraderDesc> and give the third trader a
    // non-numeric TraderName: legacy `ExitLoop` would hide everything from the
    // second trader onward.
    let changed = original
        .replace("<TraderDesc>131831</TraderDesc>", "")
        .replace(
            "<TraderName>131821</TraderName>",
            "<TraderName>bogus</TraderName>",
        );
    assert_ne!(changed, original);
    write_text(&path, &changed);
    let summary = controller.refresh().unwrap();
    assert_eq!(summary.trader_count, 2, "valid traders are not hidden");
    let state = controller.state();
    assert_eq!(state.traders[1].guid, first_trader(131820));
    assert_eq!(state.traders[1].desc, "");
    assert!(
        state
            .warnings
            .iter()
            .any(|warning| warning.contains("TraderDesc"))
    );
    assert!(
        state
            .warnings
            .iter()
            .any(|warning| warning.contains("bogus"))
    );
    assert_eq!(
        controller
            .select_trader(first_trader(131820))
            .unwrap()
            .goods_count,
        3
    );
    // Restore the original file.
    write_text(&path, &original);
}

// ---------------------------------------------------------------------------
// ADDTRADER / DELETETRADER
// ---------------------------------------------------------------------------

#[test]
fn add_trader_writes_guids_texts_icons_and_xml() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let source_bytes = fs::read(fixture.source().join(TRADE_CONTRACT_FILE)).unwrap();
    let text_path = fixture
        .workspace()
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");

    let added = controller
        .add_trader("Ye olde Shoppe", "A & B <shop>")
        .expect("add trader");
    assert_eq!(added.name, "Ye olde Shoppe");
    assert_eq!(added.description, "A & B <shop>");
    assert_ne!(added.guid, added.desc_guid);
    assert!(added.guid.value() >= 1_400_000_000);
    assert!(added.desc_guid.value() >= 1_400_000_000);
    // Allocated GUIDs must not collide with existing workspace GUIDs.
    for reserved in [131_819u32, 131_849, 140_000_023, 140_000_024, 1_620_000_105] {
        assert_ne!(added.guid.value(), reserved);
        assert_ne!(added.desc_guid.value(), reserved);
    }
    assert_eq!(
        added.icon_relative,
        "data/modgraphics/icons/icon_trader_ye_olde_shoppe.png"
    );
    assert_eq!(
        added.mood_relative,
        "data/modgraphics/icons/bgr_trader_ye_olde_shoppe.png"
    );
    assert_eq!(added.selected_index, 3);

    // Icon copies: template bytes, in the workspace and under @ScriptDir/modgraphics.
    let template = fs::read(
        fixture
            .workspace()
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_trader_00.png"),
    )
    .unwrap();
    for destination in [
        fixture.workspace().join(&added.icon_relative),
        fixture.workspace().join(&added.mood_relative),
        fixture.app.join("modgraphics").join(&added.icon_relative),
        fixture.app.join("modgraphics").join(&added.mood_relative),
    ] {
        assert!(
            destination.is_file(),
            "missing icon {}",
            destination.display()
        );
    }
    assert_eq!(
        fs::read(fixture.workspace().join(&added.icon_relative)).unwrap(),
        template
    );

    // Language file: old entries kept, new GUIDs escaped correctly.
    let text_xml = read_text(&text_path);
    let text_doc = parse_file(&text_path);
    assert!(text_xml.contains("<GUID>1610000000</GUID>"));
    assert!(text_xml.contains("Pogobuckels Kramladen"));
    let entries: Vec<(String, String)> = text_doc
        .descendants_named(text_doc.root_element().unwrap(), "Text")
        .filter_map(|node| {
            Some((
                text_doc.child_text(node, "GUID")?.trim().to_owned(),
                text_doc.child_text(node, "Text")?.trim().to_owned(),
            ))
        })
        .collect();
    let desc_guid_text = added.desc_guid.to_string();
    assert_eq!(
        entries
            .last()
            .map(|(guid, text)| (guid.as_str(), text.as_str())),
        Some((desc_guid_text.as_str(), "A & B <shop>"))
    );
    assert!(entries.contains(&(added.guid.to_string(), "Ye olde Shoppe".to_owned())));
    assert!(
        text_xml.contains("A &amp; B &lt;shop&gt;"),
        "text is XML-escaped, not concatenated raw: {text_xml}"
    );
    // The same GUIDs are not duplicated in the file.
    assert_eq!(
        entries
            .iter()
            .filter(|(guid, _)| *guid == added.guid.to_string())
            .count(),
        1
    );

    // Trader XML: appended with the legacy field order and two slashes path.
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let trade_doc = parse_file(&trade_path);
    let trader = trader_item_number(&trade_doc, &added.guid.to_string());
    let children: Vec<&str> = trade_doc
        .child_elements(trader)
        .filter_map(|node| trade_doc.name(node))
        .collect();
    assert_eq!(
        children,
        vec![
            "TraderName",
            "TraderDesc",
            "TraderIcon",
            "TraderMoodImage",
            "TradeLevels"
        ]
    );
    assert_eq!(
        trade_doc.child_text(trader, "TraderDesc").unwrap().trim(),
        added.desc_guid.to_string()
    );
    assert_eq!(
        trade_doc.child_text(trader, "TraderIcon").unwrap().trim(),
        added.icon_relative
    );
    assert!(trade_doc.child(trader, "TradeLevels").is_some());
    // Existing traders keep their bytes apart from the inserted block.
    let trade_xml = read_text(&trade_path);
    assert!(trade_xml.contains("<TraderName>131819</TraderName>"));
    assert!(trade_xml.contains("<TraderName>131820</TraderName>"));
    assert!(trade_xml.contains("<TraderName>131821</TraderName>"));
    assert_eq!(
        fs::read(fixture.source().join(TRADE_CONTRACT_FILE)).unwrap(),
        source_bytes,
        "the source file must never be modified"
    );

    // Dictionary and state were updated; the new trader is selected and empty.
    assert_eq!(
        controller.names().text_for_id(&added.guid.to_string()),
        "Ye olde Shoppe"
    );
    assert_eq!(
        controller.names().text_for_id(&added.desc_guid.to_string()),
        "A & B <shop>"
    );
    let state = controller.state();
    assert_eq!(state.traders.len(), 4);
    assert_eq!(state.selected_trader, Some(3));
    let row = &state.traders[3];
    assert_eq!(row.guid, added.guid);
    assert_eq!(row.name, "Ye olde Shoppe");
    assert_eq!(row.desc, added.desc_guid.to_string());
    assert_eq!(row.desc_text, "A & B <shop>");
    assert_eq!(state.goods.len(), 0);
    let display = state.trader_display.as_ref().unwrap();
    assert_eq!(display.guid, added.guid);
    assert_eq!(display.name, "Ye olde Shoppe");
    assert!(display.icon_exists);
    assert!(state.warnings.is_empty(), "warnings: {:?}", state.warnings);

    // A second controller opening the existing workspace sees the new trader
    // and its names via the overlaid language file.
    let mut other = DocklandsController::new(fixture.config());
    let open = other.open().expect("second open");
    assert!(!open.restored_workspace);
    assert_eq!(other.state().traders.len(), 4);
    assert_eq!(other.state().traders[3].name, "Ye olde Shoppe");
    assert_eq!(other.state().traders[3].desc_text, "A & B <shop>");
    let selection = other.select_trader(added.guid).unwrap();
    assert_eq!(selection.goods_count, 0);
    assert!(selection.display.icon_exists);

    // A second add with the same display name gets fresh GUIDs and overwrites
    // the icon files (the original `FNAME = CLEANSTRING(name)` behaviour).
    let second = controller
        .add_trader("Ye olde Shoppe", "Second shop")
        .unwrap();
    assert_ne!(second.guid, added.guid);
    assert_ne!(second.desc_guid, added.desc_guid);
    assert_ne!(second.guid, added.desc_guid);
    assert_eq!(controller.state().traders.len(), 5);
    let names: Vec<&str> = controller
        .state()
        .traders
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "Tattershire Farms",
            "FEEDL",
            "Chanteuse",
            "Ye olde Shoppe",
            "Ye olde Shoppe"
        ]
    );
}

#[test]
fn add_trader_rejects_bad_input_without_partial_writes() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let text_path = fixture
        .workspace()
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    let trade_before = fs::read(&trade_path).unwrap();
    let text_before = fs::read(&text_path).unwrap();

    for name in ["", "   ", "|||", "??"] {
        let error = controller.add_trader(name, "desc").unwrap_err();
        assert!(
            matches!(error, DocklandsError::InvalidName { .. }),
            "name {name:?} produced {error:?}"
        );
    }
    assert_eq!(fs::read(&trade_path).unwrap(), trade_before);
    assert_eq!(fs::read(&text_path).unwrap(), text_before);
    assert_eq!(controller.state().traders.len(), 3);

    // Missing icon template: no XML/dictionary mutation.
    fs::remove_file(
        fixture
            .workspace()
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_trader_00.png"),
    )
    .unwrap();
    assert!(matches!(
        controller.add_trader("Template Missing", "desc"),
        Err(DocklandsError::MissingFile(_))
    ));
    assert_eq!(fs::read(&trade_path).unwrap(), trade_before);
    assert_eq!(fs::read(&text_path).unwrap(), text_before);
    assert_eq!(controller.state().traders.len(), 3);
}

#[test]
fn delete_trader_cleans_xml_and_text_entries_then_refreshes() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let text_path = fixture
        .workspace()
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    let added = controller
        .add_trader("Temporary Trader", "Temporary description")
        .unwrap();
    // New trader texts are present before the deletion.
    let text_before = read_text(&text_path);
    assert!(text_before.contains(&added.guid.to_string()));
    assert!(text_before.contains(&added.desc_guid.to_string()));

    let deleted = controller.delete_trader(added.guid).unwrap();
    assert_eq!(deleted.guid, added.guid);
    assert_eq!(deleted.removed_traders, 1);
    assert!(deleted.removed_text_guids.contains(&added.guid.to_string()));
    assert!(
        deleted
            .removed_text_guids
            .contains(&added.desc_guid.to_string())
    );

    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let trade_doc = parse_file(&trade_path);
    let trade_xml = read_text(&trade_path);
    assert!(!trade_xml.contains(&added.guid.to_string()));
    assert!(!trade_xml.contains(&added.desc_guid.to_string()));
    // The original three traders remain.
    for guid in ["131819", "131820", "131821"] {
        trader_item_number(&trade_doc, guid);
    }
    // Text entries removed, original mod texts kept.
    let text_after = read_text(&text_path);
    assert!(!text_after.contains(&added.guid.to_string()));
    assert!(!text_after.contains(&added.desc_guid.to_string()));
    assert!(text_after.contains("1610000000"));
    assert!(text_after.contains("Pogobuckels Kramladen"));
    // Icons intentionally remain (legacy behaviour; may be shared).
    assert!(fixture.workspace().join(&added.icon_relative).is_file());
    // State refreshed and the first trader selected again.
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().selected_trader, Some(0));
    assert_eq!(
        controller.state().trader_display.as_ref().unwrap().guid,
        first_trader(131819)
    );
    assert_eq!(controller.state().goods.len(), 14);

    // Delete a shipped trader: description GUID comes from the XML, not from
    // a caller-supplied/selected column.
    let deleted = controller.delete_trader(first_trader(131820)).unwrap();
    assert_eq!(deleted.removed_traders, 1);
    assert!(
        deleted.removed_text_guids.is_empty(),
        "131820/131831 have no entries in the shipped-style mod text file, so nothing was removed: {:?}",
        deleted.removed_text_guids
    );
    assert_eq!(controller.state().traders.len(), 2);
    assert!(matches!(
        controller.select_trader(first_trader(131820)),
        Err(DocklandsError::TraderNotFound { .. })
    ));
    // The language file only had 1610000011/2; the two removed GUIDs were
    // absent, so it stays well-formed and unchanged.
    let text_doc = parse_file(&text_path);
    assert_eq!(
        text_doc
            .descendants_named(text_doc.root_element().unwrap(), "Text")
            .filter_map(|node| text_doc.child_text(node, "GUID"))
            .count(),
        2
    );

    // Missing trader: explicit error and no file change.
    let before = fs::read(&trade_path).unwrap();
    assert!(matches!(
        controller.delete_trader(first_trader(999_999)),
        Err(DocklandsError::TraderNotFound { .. })
    ));
    assert_eq!(fs::read(&trade_path).unwrap(), before);
}

// ---------------------------------------------------------------------------
// SAVETRADETRIGGER / SAVENEWTRADETRIGGER / DELETETRIGGER / RESTORETRIGGERS
// ---------------------------------------------------------------------------

#[test]
fn save_trade_trigger_rewrites_only_the_condition() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let trigger_path =
        fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    let template_before = read_text(
        &fixture
            .source()
            .join("131852 [ImportTrader_Tattershire_Farms_Unlock3].xml"),
    );
    let source_131849 = fixture
        .source()
        .join("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    let source_before = fs::read(&source_131849).unwrap();

    controller
        .select_trigger(first_trader(131849), false)
        .unwrap();
    {
        let editor = &mut controller.state_mut().trigger_editor;
        editor.type_name = "ImportedGoodAmount".to_owned();
        editor.amount = "2500".to_owned();
        editor.context = String::new();
    }
    let outcome = controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_eq!(outcome.guid, first_trader(131849));
    assert_eq!(outcome.info.type_name, "ImportedGoodAmount");
    assert_eq!(outcome.info.amount, "2500");
    assert_eq!(
        outcome.info.context, "120008",
        "empty ImportedGoodAmount context defaults to 120008"
    );
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "ImportedGoodAmount");
    assert_eq!(editor.amount, "2500");
    assert_eq!(editor.context, "120008");
    assert_eq!(editor.context_text, "Hop");
    assert!(editor.amount_enabled && editor.context_enabled && editor.good_label_enabled);
    assert_eq!(controller.state().selected_trigger, Some(3));

    let doc = parse_file(&trigger_path);
    let trigger = doc
        .descendants_named(doc.root_element().unwrap(), "Trigger")
        .next()
        .unwrap();
    let conditions: Vec<NodeId> = doc.children_named(trigger, "TriggerCondition").collect();
    assert_eq!(
        conditions.len(),
        1,
        "existing conditions are replaced, never duplicated"
    );
    let condition = conditions[0];
    assert_eq!(
        doc.child_text(condition, "Template").unwrap().trim(),
        "ConditionPlayerCounter"
    );
    let values = doc.child(condition, "Values").unwrap();
    assert!(doc.child(values, "Condition").is_some());
    let counter = doc.child(values, "ConditionPlayerCounter").unwrap();
    assert_eq!(
        doc.child_text(counter, "PlayerCounter").unwrap().trim(),
        "ImportedGoodAmount"
    );
    assert_eq!(
        doc.child_text(counter, "CounterAmount").unwrap().trim(),
        "2500"
    );
    assert_eq!(doc.child_text(counter, "Context").unwrap().trim(), "120008");
    // Siblings outside TriggerCondition survive.
    let values_of_asset = doc
        .child(
            doc.child(
                doc.descendants_named(doc.root_element().unwrap(), "Asset")
                    .next()
                    .unwrap(),
                "Values",
            )
            .unwrap(),
            "Standard",
        )
        .unwrap();
    assert_eq!(
        doc.child_text(values_of_asset, "GUID").unwrap().trim(),
        "131849"
    );
    let trigger_parent = doc.parent(trigger).unwrap();
    assert!(
        doc.child(trigger_parent, "TriggerSetup").is_some(),
        "TriggerSetup is preserved"
    );
    // File is still well-formed and the source was untouched.
    let _ = doc;
    assert_eq!(fs::read(&source_131849).unwrap(), source_before);
    assert_eq!(
        read_text(
            &fixture
                .source()
                .join("131852 [ImportTrader_Tattershire_Farms_Unlock3].xml")
        ),
        template_before
    );

    // ActiveTradeContracts: no Context, even if a stale one sits in the editor.
    {
        let editor = &mut controller.state_mut().trigger_editor;
        editor.type_name = "ActiveTradeContracts".to_owned();
        editor.amount = "44".to_owned();
        editor.context = "120008".to_owned();
    }
    let outcome = controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_eq!(outcome.info.type_name, "ActiveTradeContracts");
    assert_eq!(outcome.info.amount, "44");
    assert_eq!(outcome.info.context, "");
    assert_eq!(controller.state().trigger_editor.context_text, "");
    assert!(!controller.state().trigger_editor.context_enabled);
    let doc = parse_file(&trigger_path);
    let counter = doc
        .descendants_named(doc.root_element().unwrap(), "ConditionPlayerCounter")
        .next()
        .unwrap();
    assert_eq!(doc.child(counter, "Context"), None);
    assert_eq!(
        doc.child_text(counter, "CounterAmount").unwrap().trim(),
        "44"
    );

    // ExportedGoodAmount.
    {
        let editor = &mut controller.state_mut().trigger_editor;
        editor.type_name = "ExportedGoodAmount".to_owned();
        editor.amount = "500".to_owned();
    }
    let outcome = controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_eq!(outcome.info.type_name, "ExportedGoodAmount");
    let doc = parse_file(&trigger_path);
    let condition = doc
        .descendants_named(doc.root_element().unwrap(), "TriggerCondition")
        .next()
        .unwrap();
    assert_eq!(doc.children_named(condition, "Template").count(), 1);
    assert!(doc.child(condition, "Values").is_some());

    // AlwaysTrue: IsBaseAutoCreateAsset + ConditionAlwaysTrue, no Template.
    {
        let editor = &mut controller.state_mut().trigger_editor;
        editor.type_name = "AlwaysTrue".to_owned();
        editor.amount = "999".to_owned();
        editor.context = "120008".to_owned();
    }
    let outcome = controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_eq!(outcome.info.type_name, "AlwaysTrue");
    assert_eq!(outcome.info.amount, "");
    assert_eq!(outcome.info.context, "");
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.amount, "");
    assert_eq!(editor.context, "");
    assert!(!editor.amount_enabled && !editor.context_enabled && !editor.good_label_enabled);
    let doc = parse_file(&trigger_path);
    let trigger = doc
        .descendants_named(doc.root_element().unwrap(), "Trigger")
        .next()
        .unwrap();
    let condition = doc.child(trigger, "TriggerCondition").unwrap();
    assert_eq!(
        doc.child_text(condition, "IsBaseAutoCreateAsset")
            .unwrap()
            .trim(),
        "1"
    );
    assert_eq!(doc.child(condition, "Template"), None);
    let values = doc.child(condition, "Values").unwrap();
    assert!(doc.child(values, "Condition").is_some());
    assert!(doc.child(values, "ConditionAlwaysTrue").is_some());
    assert_eq!(doc.child(values, "ConditionPlayerCounter"), None);
    assert!(
        doc.child(doc.parent(trigger).unwrap(), "TriggerSetup")
            .is_some()
    );
    assert_eq!(
        doc.children_named(trigger, "TriggerCondition").count(),
        1,
        "repeated saves never duplicate TriggerCondition"
    );

    // Reload from disk through SELECTTRIGGER: the saved condition round-trips.
    controller
        .select_trigger(first_trader(131849), false)
        .unwrap();
    assert_eq!(
        controller.state().trigger_editor,
        TradeTriggerEditor {
            type_name: "AlwaysTrue".to_owned(),
            amount: String::new(),
            context: String::new(),
            context_text: String::new(),
            amount_enabled: false,
            context_enabled: false,
            good_label_enabled: false,
        }
    );
}

#[test]
fn save_trade_trigger_validates_editor_values_without_writing() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let path = fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    controller
        .select_trigger(first_trader(131849), false)
        .unwrap();
    let before = fs::read(&path).unwrap();

    // Unsupported condition type.
    controller.state_mut().trigger_editor.type_name = "PopulationByLevel".to_owned();
    assert!(matches!(
        controller.save_trade_trigger(first_trader(131849)),
        Err(DocklandsError::UnsupportedTriggerType { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Invalid amounts for non-AlwaysTrue types.
    for value in ["", "abc", "-5", "1.5", "12 34"] {
        {
            let editor = &mut controller.state_mut().trigger_editor;
            editor.type_name = "ActiveTradeContracts".to_owned();
            editor.amount = value.to_owned();
        }
        assert!(
            matches!(
                controller.save_trade_trigger(first_trader(131849)),
                Err(DocklandsError::InvalidTriggerAmount { .. })
            ),
            "amount {value:?} must be rejected"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    // Invalid context for ImportedGoodAmount.
    for value in ["abc", "-1", "0", "12.5"] {
        {
            let editor = &mut controller.state_mut().trigger_editor;
            editor.type_name = "ImportedGoodAmount".to_owned();
            editor.amount = "10".to_owned();
            editor.context = value.to_owned();
        }
        assert!(
            matches!(
                controller.save_trade_trigger(first_trader(131849)),
                Err(DocklandsError::InvalidTriggerContext { .. })
            ),
            "context {value:?} must be rejected"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    // AlwaysTrue ignores amount/context entirely and succeeds.
    controller.set_trade_trigger_type("AlwaysTrue");
    controller.state_mut().trigger_editor.amount = "junk".to_owned();
    controller.state_mut().trigger_editor.context = "junk".to_owned();
    controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_ne!(fs::read(&path).unwrap(), before);

    // Unknown trigger GUID.
    assert!(matches!(
        controller.save_trade_trigger(first_trader(999_999)),
        Err(DocklandsError::TriggerNotFound { .. })
    ));
}

#[test]
fn new_trade_trigger_copies_template_with_new_guid_and_cleans_name() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let template_path = fixture.workspace_file("1620000105 [ImportTrader_Trigger_Unlock0].xml");
    let template_before = fs::read(&template_path).unwrap();
    let source_template = fs::read(
        fixture
            .source()
            .join("1620000105 [ImportTrader_Trigger_Unlock0].xml"),
    )
    .unwrap();

    let creation = controller.new_trade_trigger("My New Trigger").unwrap();
    let clean = clean_string("My New Trigger", CleanStringMode::Lower);
    assert_eq!(clean, "my_new_trigger");
    assert_eq!(creation.name, clean);
    assert_eq!(creation.guid, Guid::new(1_400_000_000));
    let expected_file = format!("1400000000 [ImportTrader_{clean}].xml");
    assert_eq!(creation.path, fixture.workspace_file(&expected_file));
    assert!(creation.path.is_file());
    // Template untouched (in workspace and source).
    assert_eq!(fs::read(&template_path).unwrap(), template_before);
    assert_eq!(
        fs::read(
            fixture
                .source()
                .join("1620000105 [ImportTrader_Trigger_Unlock0].xml")
        )
        .unwrap(),
        source_template
    );

    let new_doc = parse_file(&creation.path);
    let root = new_doc.root_element().unwrap();
    let asset = new_doc.descendants_named(root, "Asset").next().unwrap();
    let values = new_doc.child(asset, "Values").unwrap();
    let standard = new_doc.child(values, "Standard").unwrap();
    assert_eq!(
        new_doc.child_text(standard, "GUID").unwrap().trim(),
        "1400000000"
    );
    // Only the GUID changed; the legacy template metadata is preserved.
    assert_eq!(
        new_doc.child_text(standard, "Name").unwrap().trim(),
        "ImportTrader_Trigger_Unlock0"
    );
    assert_eq!(
        new_doc.child_text(standard, "Version").unwrap().trim(),
        "dlc07"
    );
    let modop = new_doc.descendants_named(root, "ModOp").next().unwrap();
    assert_eq!(new_doc.attr(modop, "GUID").unwrap(), "131853");
    // Standard children order is preserved (GUID stays first; the original
    // deleted and re-appended it at the end).
    let standard_children: Vec<&str> = new_doc
        .child_elements(standard)
        .filter_map(|node| new_doc.name(node))
        .collect();
    assert_eq!(
        standard_children,
        vec!["GUID", "Name", "IconFilename", "Version"]
    );

    // Trigger list refreshed (12 rows), new trigger selected and loaded.
    assert_eq!(controller.state().triggers.len(), 12);
    let row = controller
        .state()
        .triggers
        .iter()
        .find(|row| row.guid == creation.guid)
        .expect("new trigger row");
    assert_eq!(row.name, clean);
    assert_eq!(row.path, creation.path);
    let selected = controller
        .state()
        .selected_trigger
        .expect("new trigger selected");
    assert_eq!(controller.state().triggers[selected].guid, creation.guid);
    assert_eq!(controller.state().trigger_editor.type_name, "AlwaysTrue");

    // New trigger is usable by a trader's goods grid and survives refresh.
    controller.select_trader(first_trader(131820)).unwrap();
    controller.state_mut().goods.slots[2]
        .as_mut()
        .unwrap()
        .unlock = creation.guid;
    controller.save_trade_trader(None).unwrap();
    controller.refresh().unwrap();
    controller.select_trader(first_trader(131820)).unwrap();
    assert_eq!(
        controller.state().goods.info_get(2, GoodsField::Unlock),
        creation.guid.to_string()
    );
    let xml = read_text(&fixture.workspace_file(TRADE_CONTRACT_FILE));
    assert!(xml.contains("<!--AlwaysTrue-->"));

    // Second trigger allocates the next free GUID.
    let second = controller.new_trade_trigger("Second Trigger").unwrap();
    assert_eq!(second.guid, Guid::new(1_400_000_001));
    assert_eq!(second.name, "second_trigger");
    assert!(second.path.is_file());
    assert_eq!(controller.state().triggers.len(), 13);

    // Errors: empty names and missing template.
    for name in ["", "   ", "|||"] {
        assert!(matches!(
            controller.new_trade_trigger(name),
            Err(DocklandsError::InvalidName { .. })
        ));
    }
    fs::remove_file(&template_path).unwrap();
    assert!(matches!(
        controller.new_trade_trigger("Needs Template"),
        Err(DocklandsError::MissingFile(_))
    ));
    assert!(
        !fixture
            .workspace_file("1400000002 [ImportTrader_needs_template].xml")
            .exists()
    );
}

#[test]
fn delete_and_restore_triggers_resolve_by_exact_guid_and_never_touch_other_files() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let target = fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    let source_target = fixture
        .source()
        .join("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    let source_bytes = fs::read(&source_target).unwrap();

    // A file whose GUID merely starts with 131849 must not match it.
    write_text(
        &fixture.workspace_file("1318499 [ImportTrader_Prefix_Trap].xml"),
        &trigger_definition(
            1_318_499,
            "ImportTrader_Prefix_Trap",
            &always_true_condition(),
        ),
    );
    controller.update_trigger_list().unwrap();
    assert_eq!(controller.state().triggers.len(), 12);

    // Deleting by exact GUID removes only the exact file.
    controller.delete_trigger(first_trader(131849)).unwrap();
    assert!(!target.exists());
    assert!(
        fixture
            .workspace_file("1318499 [ImportTrader_Prefix_Trap].xml")
            .is_file()
    );
    assert_eq!(controller.state().triggers.len(), 11);
    assert_eq!(controller.state().selected_trigger, None);
    assert_eq!(
        controller.state().trigger_editor,
        TradeTriggerEditor::default()
    );
    assert!(matches!(
        controller.delete_trigger(first_trader(131849)),
        Err(DocklandsError::TriggerNotFound { .. })
    ));
    // An empty/zero or non-trigger GUID can no longer delete the first XML
    // file in the folder (the original `*.xml` fallback).
    for bogus in [0u32, 601_470, 131_764, 999_999] {
        assert!(matches!(
            controller.delete_trigger(Guid::new(bogus)),
            Err(DocklandsError::TriggerNotFound { .. })
        ));
    }
    for name in [
        DOCKLAND_MAIN_FILE,
        TRADE_CONTRACT_FILE,
        DOCKLANDS_TRIGGER_FILE,
    ] {
        assert!(
            fixture.workspace_file(name).is_file(),
            "{name} must survive"
        );
    }
    let prefix_trap = fixture.workspace_file("1318499 [ImportTrader_Prefix_Trap].xml");
    assert!(prefix_trap.is_file(), "prefix-extended GUID must not match");

    // Restore the single trigger from source; its bytes are the source bytes.
    let restored = controller.restore_trigger(first_trader(131849)).unwrap();
    assert_eq!(restored.files, vec![target.clone()]);
    assert_eq!(fs::read(&target).unwrap(), source_bytes);
    assert_eq!(controller.state().triggers.len(), 12);
    assert_eq!(controller.state().selected_trigger, None);
    // Modify the workspace file and restore again: source wins.
    fs::write(&target, b"broken").unwrap();
    controller.restore_trigger(first_trader(131849)).unwrap();
    assert_eq!(fs::read(&target).unwrap(), source_bytes);
    assert!(matches!(
        controller.restore_trigger(first_trader(999_999)),
        Err(DocklandsError::TriggerNotFound { .. })
    ));

    // Restore all: deletes every *ImportTrader*.xml (including user-created
    // and prefix-trap files) and copies the source definitions back.
    let custom = controller.new_trade_trigger("Custom User Trigger").unwrap();
    assert!(custom.path.is_file());
    fs::remove_file(fixture.workspace_file("131769 [ImportTrader_Chanteuse_Unlock0].xml")).unwrap();
    let outcome = controller.restore_triggers().unwrap();
    assert!(
        outcome.note.contains("restored definitions"),
        "note: {}",
        outcome.note
    );
    assert!(
        !custom.path.exists(),
        "user-created trigger removed by RESTORETRIGGERS(-1)"
    );
    assert!(!prefix_trap.exists());
    assert!(
        fixture
            .workspace_file("131769 [ImportTrader_Chanteuse_Unlock0].xml")
            .is_file()
    );
    assert!(target.is_file());
    assert_eq!(controller.state().triggers.len(), 11);
    assert!(
        controller
            .state()
            .triggers
            .iter()
            .all(|row| row.guid != custom.guid)
    );
}

#[test]
fn duplicate_trigger_guids_are_reported_not_silently_picked() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let duplicate_path =
        fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0_Duplicate].xml");
    fs::copy(
        fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml"),
        &duplicate_path,
    )
    .unwrap();
    controller.update_trigger_list().unwrap();
    assert_eq!(controller.state().triggers.len(), 12);
    assert!(
        controller
            .state()
            .warnings
            .iter()
            .any(|warning| warning.contains("multiple definition files")),
        "warnings: {:?}",
        controller.state().warnings
    );
    assert!(matches!(
        controller.trigger_info(first_trader(131849)),
        Err(DocklandsError::DuplicateTrigger { .. })
    ));
    assert!(matches!(
        controller.select_trigger(first_trader(131849), false),
        Err(DocklandsError::DuplicateTrigger { .. })
    ));
    assert!(matches!(
        controller.delete_trigger(first_trader(131849)),
        Err(DocklandsError::DuplicateTrigger { .. })
    ));
    assert!(matches!(
        controller.save_trade_trader(None),
        Err(DocklandsError::DuplicateTrigger { .. })
    ));
    // Both files and the unrelated critical files survive the failed delete.
    assert!(duplicate_path.is_file());
    assert!(
        fixture
            .workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml")
            .is_file()
    );
    assert!(fixture.workspace_file(TRADE_CONTRACT_FILE).is_file());
    assert!(fixture.workspace_file(DOCKLAND_MAIN_FILE).is_file());
}

// ---------------------------------------------------------------------------
// RESTORETRADERS / RESTOREDOCKLANDS / bonus mode
// ---------------------------------------------------------------------------

#[test]
fn restore_traders_and_bonus_mode_follow_the_source_flag() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let workspace_trade = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let normal_bytes = fs::read(fixture.source().join(TRADE_CONTRACT_FILE)).unwrap();
    let bonus_bytes = fs::read(fixture.source().join(TRADE_CONTRACT_BONUS_FILE)).unwrap();

    // Source_files: _GETDOCKLANDSSOURCEFILE.
    assert_eq!(
        source_file_path(controller.config()),
        fixture.source().join(TRADE_CONTRACT_FILE)
    );

    // Corrupt the workspace then restore the normal traders.
    write_text(&workspace_trade, "corrupted");
    controller.restore_traders().unwrap();
    assert_eq!(fs::read(&workspace_trade).unwrap(), normal_bytes);
    controller.refresh().unwrap();
    assert_eq!(controller.state().traders.len(), 3);

    // Bonus mode copies TradeContractFeatureBonus.xml and refreshes.
    let outcome = controller.set_bonus_mode(true).unwrap();
    assert_eq!(outcome.files, vec![workspace_trade.clone()]);
    assert!(controller.config().bonus_mod_docklands);
    assert_eq!(
        source_file_path(controller.config()),
        fixture.source().join(TRADE_CONTRACT_BONUS_FILE)
    );
    assert_eq!(fs::read(&workspace_trade).unwrap(), bonus_bytes);
    let rows: Vec<(String, String, String)> = controller
        .state()
        .traders
        .iter()
        .map(|row| (row.name.clone(), row.guid.to_string(), row.desc.clone()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "Tattershire Farms".to_owned(),
                "131819".to_owned(),
                "131825".to_owned()
            ),
            (
                "Pogobuckels Kramladen".to_owned(),
                "1610000000".to_owned(),
                "1610000001".to_owned()
            ),
        ]
    );
    assert_eq!(controller.state().transfer_time_text, "15:00");
    assert_eq!(controller.state().goods.len(), 1);
    assert_eq!(
        controller.state().traders[1].desc_text,
        "Alles für den modernen Großstadtmenschen."
    );
    assert_eq!(
        controller.state().trader_display.as_ref().unwrap().name,
        "Tattershire Farms"
    );

    // Switching back restores the normal trader set.
    controller.set_bonus_mode(false).unwrap();
    assert!(!controller.config().bonus_mod_docklands);
    assert_eq!(fs::read(&workspace_trade).unwrap(), normal_bytes);
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().transfer_time_text, "20:00");

    // RESTORETRADERS honors the flag too.
    controller.config_mut().bonus_mod_docklands = true;
    write_text(&workspace_trade, "corrupted again");
    controller.restore_traders().unwrap();
    assert_eq!(fs::read(&workspace_trade).unwrap(), bonus_bytes);

    // Optional source config/modgraphics folders are copied when present.
    write_text(
        &fixture.source().join("config").join("extra.txt"),
        "extra config",
    );
    write_text(
        &fixture.source().join("modgraphics").join("extra.txt"),
        "extra graphics",
    );
    controller.restore_traders().unwrap();
    assert_eq!(
        read_text(&fixture.workspace().join("config").join("extra.txt")),
        "extra config"
    );
    assert_eq!(
        read_text(&fixture.workspace().join("modgraphics").join("extra.txt")),
        "extra graphics"
    );

    // Missing bonus source: explicit error and no overwrite.
    fs::remove_file(fixture.source().join(TRADE_CONTRACT_BONUS_FILE)).unwrap();
    let before = fs::read(&workspace_trade).unwrap();
    assert!(matches!(
        controller.set_bonus_mode(true),
        Err(DocklandsError::MissingFile(_))
    ));
    assert_eq!(fs::read(&workspace_trade).unwrap(), before);
}

#[test]
fn restore_docklands_and_restore_all_settings_copy_source_files() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let main_path = fixture.workspace_file(DOCKLAND_MAIN_FILE);
    let trigger_path = fixture.workspace_file(DOCKLANDS_TRIGGER_FILE);
    let text_path = fixture
        .workspace()
        .join("data")
        .join("config")
        .join("gui")
        .join("texts_german.xml");
    let main_source = fs::read(fixture.source().join(DOCKLAND_MAIN_FILE)).unwrap();
    let trigger_source = fs::read(fixture.source().join(DOCKLANDS_TRIGGER_FILE)).unwrap();
    let text_source = fs::read(
        fixture
            .source()
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml"),
    )
    .unwrap();

    // A custom trigger definition must survive RESTOREDOCKLANDS.
    let custom = controller.new_trade_trigger("Keep Me").unwrap();
    fs::write(&main_path, b"broken").unwrap();
    fs::write(&trigger_path, b"broken").unwrap();
    fs::write(&text_path, b"broken").unwrap();
    controller.state_mut().trigger_state.mode = TriggerMode::AlwaysTrue;
    let outcome = controller.restore_docklands().unwrap();
    assert!(outcome.note.contains("restored 601470"));
    assert_eq!(fs::read(&main_path).unwrap(), main_source);
    assert_eq!(fs::read(&trigger_path).unwrap(), trigger_source);
    assert_eq!(fs::read(&text_path).unwrap(), text_source);
    assert!(
        custom.path.is_file(),
        "RESTOREDOCKLANDS does not touch trigger definitions"
    );
    assert_eq!(
        controller.state().trigger_state,
        default_docklands_trigger_state()
    );

    // Reload returns to the shipped values.
    controller.refresh().unwrap();
    assert_eq!(controller.state().costs.slots[0].amount, Some(25000));
    assert_eq!(controller.state().modules.base_limit(0), 2);
    assert_eq!(
        controller.state().trigger_state.unlock_population.amount,
        Some(250)
    );
    // The custom trigger is still listed after refresh.
    assert!(
        controller
            .state()
            .triggers
            .iter()
            .any(|row| row.guid == custom.guid)
    );

    // BTTRADERRESTORE: restore traders + docklands + refresh, without touching
    // trigger definitions.
    controller.select_trader(first_trader(131819)).unwrap();
    controller.state_mut().transfer_time_text = "1:00".to_owned();
    controller.save_trade_trader(None).unwrap();
    write_text(&main_path, "corrupted");
    write_text(&trigger_path, "corrupted");
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    write_text(&trade_path, "corrupted");
    let restored = controller.restore_all_settings().unwrap();
    assert_eq!(
        fs::read(&trade_path).unwrap(),
        fs::read(fixture.source().join(TRADE_CONTRACT_FILE)).unwrap()
    );
    assert_eq!(fs::read(&main_path).unwrap(), main_source);
    assert_eq!(fs::read(&trigger_path).unwrap(), trigger_source);
    assert!(custom.path.is_file());
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().transfer_time_text, "20:00");
    assert_eq!(controller.state().goods.len(), 14);
    assert_eq!(
        controller.state().trigger_state,
        default_docklands_trigger_state()
    );
    assert!(restored.note.contains("refreshed 3 trader(s)"));
}

// ---------------------------------------------------------------------------
// SAVEDOCKLANDS / save_all
// ---------------------------------------------------------------------------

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

#[test]
fn save_docklands_writes_costs_modules_upgrades_and_trigger() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let main_path = fixture.workspace_file(DOCKLAND_MAIN_FILE);
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let trigger_path = fixture.workspace_file(DOCKLANDS_TRIGGER_FILE);
    let real_source_main = fixture.source().join(DOCKLAND_MAIN_FILE);
    let source_main_before = fs::read(&real_source_main).unwrap();

    {
        let state = controller.state_mut();
        // Costs: change an amount, drop one to zero (Ingredient only), add one
        // amount, add a new ingredient, and put an amount on an empty row
        // (which XML_SAVECOSTS ignores because Ingredient is 0).
        state.costs.slots[0].amount = Some(30_000);
        state.costs.slots[1].amount = Some(0);
        state.costs.slots[2].amount = Some(5);
        state.costs.slots[3] = CostSlot {
            ingredient: Some(first_trader(1010017)),
            amount: None,
        };
        state.costs.slots[4] = CostSlot {
            ingredient: None,
            amount: Some(9),
        };
        // Modules: update existing, create two absent Uncommon branches, set a
        // base limit to zero and an existing AdditionalAmount to zero.
        state.modules.set_additional(0, 1, 7); // Export/Epic
        state.modules.set_additional(5, 3, 3); // Item/Uncommon (branch absent)
        state.modules.set_additional(4, 3, 2); // Repair/Uncommon (branch absent)
        state.modules.set_additional(5, 1, 0); // Item/Epic -> 0
        state.modules.set_base_limit(2, 4); // Pier base
        state.modules.set_base_limit(5, 0); // Item base -> 0
        // Trade upgrades: decimal comma normalised, empty removes, negative
        // MaximumAllowedGoods allowed and preserved.
        let legendary = state.trade_upgrades.get_mut(TradeRarity::Legendary);
        legendary.factor = Some("2,5".to_owned());
        legendary.needed_amount = Some("8000".to_owned());
        let common = state.trade_upgrades.get_mut(TradeRarity::Common);
        common.factor = None;
        let uncommon = state.trade_upgrades.get_mut(TradeRarity::Uncommon);
        uncommon.needed_amount = Some("1200".to_owned());
    }

    let outcome = controller.save_docklands().expect("save docklands");
    assert_eq!(outcome.cost_rows, 4);
    assert_eq!(outcome.module_nodes_written, 6);
    assert_eq!(outcome.upgrade_nodes_written, 4);
    assert_eq!(
        outcome.trigger_guids,
        vec![first_trader(1400000023), first_trader(1400000024)],
        "existing DocklandsTrigger.xml GUIDs are reused, not re-allocated"
    );
    assert_eq!(
        outcome.trigger_cache_path,
        fixture
            .app
            .join("EditorFiles")
            .join("_tTriggers")
            .join("601470.xml")
    );
    assert!(outcome.trigger_cache_path.is_file());
    assert_eq!(
        read_text(&outcome.trigger_cache_path),
        "1\r\n5\r\n1\r\n15000002\r\n1\r\n4\r\n250\r\n15000002\r\n\r\n\r\n\r\n\r\n"
    );

    // ---- 601470: costs and modules -----------------------------------------
    let main_doc = parse_file(&main_path);
    assert_eq!(
        costs_of(&main_doc),
        vec![
            ("1010017".to_owned(), Some("30000".to_owned())),
            ("1010196".to_owned(), None),
            ("1010202".to_owned(), Some("5".to_owned())),
            ("1010017".to_owned(), None),
        ]
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Legendary",
                "ModuleType",
                "DocklandModuleStorage",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("2")
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Epic",
                "ModuleType",
                "DocklandModuleExport",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("7")
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Epic",
                "ModuleType",
                "DocklandModuleItem",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("0")
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Uncommon",
                "ModuleType",
                "DocklandModuleItem",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("3"),
        "absent Uncommon/Item branch is created when set"
    );
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Uncommon",
                "ModuleType",
                "DocklandModuleRepair",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("2")
    );
    // Unchanged absent branches stay absent (no zero-inflation).
    assert_eq!(
        module_path_text(
            &main_doc,
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Uncommon",
                "ModuleType",
                "DocklandModuleStorage",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("2")
    );
    let root = main_doc.root_element().unwrap();
    let dockland = main_doc.descendants_named(root, "Dockland").next().unwrap();
    assert!(
        main_doc
            .find_path(
                dockland,
                &[
                    "AdditionalModuleLimitsPerExportLevel",
                    "Common",
                    "ModuleType",
                    "DocklandModuleItem"
                ]
            )
            .is_none(),
        "no Common branch is invented"
    );
    assert_eq!(
        base_limit_text(&main_doc, "DocklandModulePier").as_deref(),
        Some("4")
    );
    assert_eq!(
        base_limit_text(&main_doc, "DocklandModuleItem").as_deref(),
        Some("0")
    );
    assert_eq!(
        base_limit_text(&main_doc, "DocklandModuleStorage").as_deref(),
        Some("5")
    );
    // Untouched sections survive.
    let xml_main = read_text(&main_path);
    assert!(
        xml_main
            .contains("<TradeContractSlotsForMainBuilding>1</TradeContractSlotsForMainBuilding>")
    );
    assert!(xml_main.contains("<LoadingSpeedBoostPerModule>0.5</LoadingSpeedBoostPerModule>"));
    assert!(xml_main.contains("<SocketCount>4</SocketCount>"));
    assert_eq!(fs::read(&real_source_main).unwrap(), source_main_before);

    // ---- TradeContractFeature: trade upgrades -------------------------------
    let trade_doc = parse_file(&trade_path);
    let feature = trade_doc
        .descendants_named(trade_doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .unwrap();
    let upgrades = trade_doc.child(feature, "TradeUpgrades").unwrap();
    let rarity_fields = |rarity: &str| -> Vec<(String, String)> {
        let node = trade_doc.child(upgrades, rarity).unwrap();
        trade_doc
            .child_elements(node)
            .map(|child| {
                (
                    trade_doc.name(child).unwrap().to_owned(),
                    trade_doc.text_content(child).unwrap().trim().to_owned(),
                )
            })
            .collect()
    };
    assert_eq!(
        rarity_fields("Legendary"),
        vec![
            ("NeededAmount".to_owned(), "8000".to_owned()),
            ("Factor".to_owned(), "2.5".to_owned()),
            ("MaximumAllowedGoods".to_owned(), "1".to_owned()),
        ]
    );
    assert_eq!(
        rarity_fields("Common"),
        vec![("MaximumAllowedGoods".to_owned(), "-1".to_owned())],
        "empty Factor is removed; MaximumAllowedGoods stays"
    );
    assert_eq!(
        rarity_fields("Uncommon"),
        vec![
            ("NeededAmount".to_owned(), "1200".to_owned()),
            ("Factor".to_owned(), "1.2".to_owned()),
            ("MaximumAllowedGoods".to_owned(), "4".to_owned()),
        ]
    );
    assert_eq!(
        rarity_fields("Rare"),
        vec![
            ("NeededAmount".to_owned(), "2500".to_owned()),
            ("Factor".to_owned(), "1.4".to_owned()),
            ("MaximumAllowedGoods".to_owned(), "3".to_owned()),
        ]
    );
    // SAVEDOCKLANDS does not touch trader records or the waiting time.
    assert_eq!(
        trade_doc
            .child_text(feature, "TraderTransferTime")
            .unwrap()
            .trim(),
        "1200000"
    );
    assert_eq!(
        trade_doc
            .descendants_named(trade_doc.root_element().unwrap(), "TraderName")
            .count(),
        3
    );

    // ---- DocklandsTrigger.xml: regenerated, same GUIDs, population 1/250 ----
    let trigger_xml = read_text(&trigger_path);
    let trigger_doc = parse_file(&trigger_path);
    let trigger_read = modtool_features::triggers::read_trigger_state_file(&trigger_path).unwrap();
    assert_eq!(
        trigger_read.trigger_guids,
        vec![first_trader(1400000023), first_trader(1400000024)]
    );
    let mut written_state = TriggerState::default();
    trigger_read.apply_to(&mut written_state);
    assert_eq!(written_state, default_docklands_trigger_state());
    assert!(trigger_xml.contains("<PlayerCounter>PopulationByLevel</PlayerCounter>"));
    assert!(trigger_xml.contains("<Context>15000002</Context>"));
    assert!(trigger_xml.contains("<CounterAmount>1</CounterAmount>"));
    assert!(trigger_xml.contains("<CounterAmount>250</CounterAmount>"));
    assert!(trigger_xml.contains("<UnhideAssets>"));
    assert!(trigger_xml.contains("<UnlockAssets>"));
    assert!(trigger_xml.contains("<Asset>601470</Asset>"));
    assert!(
        trigger_xml.contains("<!-- Docklands Main Wharf -->"),
        "TEXTFORID name for the asset comment: {trigger_xml}"
    );
    assert_eq!(
        trigger_doc
            .descendants_named(trigger_doc.root_element().unwrap(), "Trigger")
            .count(),
        2
    );

    // ---- refresh sees the saved state; a second save is stable -------------
    controller.refresh().unwrap();
    assert_eq!(controller.state().costs.slots[0].amount, Some(30_000));
    assert_eq!(
        controller.state().costs.slots[1].amount,
        None,
        "an amount of 0 is not written; XML_SAVECOSTS emitted Ingredient only"
    );
    assert_eq!(controller.state().modules.additional(0, 1), 7);
    assert_eq!(controller.state().modules.additional(5, 3), 3);
    assert_eq!(controller.state().modules.base_limit(5), 0);
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Legendary)
            .factor
            .as_deref(),
        Some("2.5")
    );
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Common)
            .factor,
        None
    );
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Common)
            .maximum_allowed_goods
            .as_deref(),
        Some("-1")
    );
    // Re-run save after refresh: no module/upgrade changes, GUIDs still stable.
    let second = controller.save_docklands().unwrap();
    assert_eq!(second.module_nodes_written, 0);
    assert_eq!(second.upgrade_nodes_written, 0);
    assert_eq!(second.cost_rows, 4);
    assert_eq!(
        second.trigger_guids,
        vec![first_trader(1400000023), first_trader(1400000024)]
    );
    // The costs were recreated without removing anything else from Cost.
    let main_doc = parse_file(&main_path);
    assert_eq!(costs_of(&main_doc).len(), 4);
}

#[test]
fn save_docklands_keeps_minimal_file_when_nothing_changed_and_rejects_bad_values() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let main_path = fixture.workspace_file(DOCKLAND_MAIN_FILE);
    let trade_path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let trigger_path = fixture.workspace_file(DOCKLANDS_TRIGGER_FILE);

    // Saving unchanged state must not create the absent Uncommon/Item and
    // Uncommon/Repair branches.
    let outcome = controller.save_docklands().unwrap();
    assert_eq!(outcome.module_nodes_written, 0);
    assert_eq!(outcome.upgrade_nodes_written, 0);
    let doc = parse_file(&main_path);
    let root = doc.root_element().unwrap();
    let dockland = doc.descendants_named(root, "Dockland").next().unwrap();
    for module in ["DocklandModuleItem", "DocklandModuleRepair"] {
        assert!(
            doc.find_path(
                dockland,
                &[
                    "AdditionalModuleLimitsPerExportLevel",
                    "Uncommon",
                    "ModuleType",
                    module
                ]
            )
            .is_none(),
            "{module} must stay absent"
        );
    }
    // Comparison: the missing branches get filled only when non-zero.
    controller.state_mut().modules.set_additional(5, 3, 1);
    let outcome = controller.save_docklands().unwrap();
    assert_eq!(outcome.module_nodes_written, 1);
    assert_eq!(
        module_path_text(
            &parse_file(&main_path),
            &[
                "AdditionalModuleLimitsPerExportLevel",
                "Uncommon",
                "ModuleType",
                "DocklandModuleItem",
                "AdditionalAmount"
            ]
        )
        .as_deref(),
        Some("1")
    );

    // Invalid values abort before any of the three files is written.
    let snapshot = |path: &Path| fs::read(path).unwrap();
    let main_before = snapshot(&main_path);
    let trade_before = snapshot(&trade_path);
    let trigger_before = snapshot(&trigger_path);

    for (field, value) in [
        ("Factor", "1,2,3"),
        ("Factor", "abc"),
        ("Factor", "1."),
        ("Factor", "-1.5"),
        ("NeededAmount", "abc"),
        ("NeededAmount", "-5"),
        ("NeededAmount", "1.5"),
        ("MaximumAllowedGoods", "many"),
    ] {
        {
            let legendary = controller
                .state_mut()
                .trade_upgrades
                .get_mut(TradeRarity::Legendary);
            match field {
                "Factor" => legendary.factor = Some(value.to_owned()),
                "NeededAmount" => legendary.needed_amount = Some(value.to_owned()),
                _ => legendary.maximum_allowed_goods = Some(value.to_owned()),
            }
        }
        let error = controller.save_docklands().unwrap_err();
        assert!(
            matches!(error, DocklandsError::InvalidTradeUpgrade { .. }),
            "{field}={value:?} produced {error:?}"
        );
        assert_eq!(snapshot(&main_path), main_before);
        assert_eq!(snapshot(&trade_path), trade_before);
        assert_eq!(snapshot(&trigger_path), trigger_before);
        // Reset the field for the next iteration.
        let legendary = controller
            .state_mut()
            .trade_upgrades
            .get_mut(TradeRarity::Legendary);
        legendary.factor = Some("2".to_owned());
        legendary.needed_amount = Some("7000".to_owned());
        legendary.maximum_allowed_goods = Some("1".to_owned());
    }
    // A negative MaximumAllowedGoods is valid and restores cleanly.
    controller
        .state_mut()
        .trade_upgrades
        .get_mut(TradeRarity::Common)
        .maximum_allowed_goods = Some("-2".to_owned());
    controller.save_docklands().unwrap();
    let doc = parse_file(&trade_path);
    let feature = doc
        .descendants_named(doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .unwrap();
    let common = doc
        .child(doc.child(feature, "TradeUpgrades").unwrap(), "Common")
        .unwrap();
    assert_eq!(
        doc.child_text(common, "MaximumAllowedGoods")
            .unwrap()
            .trim(),
        "-2"
    );

    // Missing <Cost> / missing 601470 / malformed XML are structured errors.
    let original_main = read_text(&source_normal_main(&fixture));
    let without_cost = {
        let start = original_main.find("<Cost>").unwrap();
        let end = original_main.find("</Cost>").unwrap() + "</Cost>".len();
        format!("{}{}", &original_main[..start], &original_main[end..])
    };
    assert_ne!(without_cost, original_main);
    write_text(&main_path, &without_cost);
    assert!(matches!(
        controller.save_docklands(),
        Err(DocklandsError::MissingNode { .. })
    ));
    write_text(&main_path, "<ModOps><broken>");
    assert!(matches!(
        controller.save_docklands(),
        Err(DocklandsError::MalformedXml { .. })
    ));
    fs::remove_file(&main_path).unwrap();
    assert!(matches!(
        controller.save_docklands(),
        Err(DocklandsError::MissingFile(_))
    ));
}

fn source_normal_main(fixture: &Fixture) -> PathBuf {
    fixture.source().join(DOCKLAND_MAIN_FILE)
}

#[test]
fn save_docklands_allocates_fresh_guids_when_existing_trigger_guids_are_duplicated() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let trigger_path = fixture.workspace_file(DOCKLANDS_TRIGGER_FILE);
    // Corrupt the existing trigger file so both trigger assets claim 1400000023.
    let broken =
        DOCKLANDS_TRIGGER_XML.replace("<GUID>1400000024</GUID>", "<GUID>1400000023</GUID>");
    assert_ne!(broken, DOCKLANDS_TRIGGER_XML);
    write_text(&trigger_path, &broken);
    let outcome = controller.save_docklands().unwrap();
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("repeats or omits trigger GUIDs")),
        "warnings: {:?}",
        outcome.warnings
    );
    assert_eq!(outcome.trigger_guids.len(), 2);
    let unique: std::collections::BTreeSet<Guid> = outcome.trigger_guids.iter().copied().collect();
    assert_eq!(unique.len(), 2, "generated trigger GUIDs must be unique");
    assert!(!outcome.trigger_guids.contains(&first_trader(1400000023)));
    let read = modtool_features::triggers::read_trigger_state_file(&trigger_path).unwrap();
    assert_eq!(read.trigger_guids, outcome.trigger_guids);
    assert_eq!(read.trigger_guids.len(), 2);
    let doc = parse_file(&trigger_path);
    let guids: Vec<String> = doc
        .descendants_named(doc.root_element().unwrap(), "Standard")
        .filter_map(|standard| doc.child_text(standard, "GUID"))
        .map(|text| text.trim().to_owned())
        .collect();
    assert_eq!(guids.len(), 2);
    assert_ne!(guids[0], guids[1]);
}

#[test]
fn save_all_writes_both_files_and_skips_trader_save_without_selection() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();
    controller.state_mut().transfer_time_text = "7:05".to_owned();
    controller.state_mut().costs.slots[0].amount = Some(31_000);
    controller
        .state_mut()
        .trade_upgrades
        .get_mut(TradeRarity::Rare)
        .factor = Some("1,5".to_owned());

    let saved = controller.save_all().expect("save all");
    let trader = saved.trader.expect("trader saved");
    assert_eq!(trader.transfer_time_ms, 425_000);
    assert_eq!(trader.transfer_time_text, "7:05");
    assert_eq!(saved.docklands.cost_rows, 3);
    assert_eq!(saved.docklands.upgrade_nodes_written, 1);
    let trade_doc = parse_file(&fixture.workspace_file(TRADE_CONTRACT_FILE));
    let feature = trade_doc
        .descendants_named(trade_doc.root_element().unwrap(), "TradeContractFeature")
        .next()
        .unwrap();
    assert_eq!(
        trade_doc
            .child_text(feature, "TraderTransferTime")
            .unwrap()
            .trim(),
        "425000"
    );
    let rare = trade_doc
        .child(trade_doc.child(feature, "TradeUpgrades").unwrap(), "Rare")
        .unwrap();
    assert_eq!(trade_doc.child_text(rare, "Factor").unwrap().trim(), "1.5");
    let main_doc = parse_file(&fixture.workspace_file(DOCKLAND_MAIN_FILE));
    assert_eq!(costs_of(&main_doc)[0].1.as_deref(), Some("31000"));

    // No trader selected: save_all still saves SAVEDOCKLANDS and skips
    // SAVETRADETRADER() like the legacy `Int($TRADERGUID) = 0` return.
    controller.state_mut().selected_trader = None;
    controller.state_mut().current_trader = None;
    controller.state_mut().goods = GoodsGrid::new();
    controller.state_mut().costs.slots[0].amount = Some(32_000);
    let saved = controller.save_all().expect("save all without trader");
    assert!(saved.trader.is_none());
    assert_eq!(saved.docklands.cost_rows, 3);
    let main_doc = parse_file(&fixture.workspace_file(DOCKLAND_MAIN_FILE));
    assert_eq!(costs_of(&main_doc)[0].1.as_deref(), Some("32000"));
    // Explicit save_trade_trader still errors when nothing is selected.
    assert!(matches!(
        controller.save_trade_trader(None),
        Err(DocklandsError::NoTraderSelected)
    ));
}

// ---------------------------------------------------------------------------
// 5.55 move up/down + SORTTRADERS
// ---------------------------------------------------------------------------

fn trader_order_from_xml(path: &Path) -> Vec<String> {
    let doc = parse_file(path);
    doc.descendants_named(doc.root_element().unwrap(), "TraderName")
        .map(|node| doc.text_content(node).unwrap().trim().to_owned())
        .collect()
}

#[test]
fn move_trader_up_down_and_sort_traders_persist_xml_order() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    assert_eq!(
        trader_order_from_xml(&path),
        vec!["131819", "131820", "131821"]
    );
    assert_eq!(controller.state().selected_trader, Some(0));

    // Moving the first row up is a no-op and does not touch the XML.
    let before = fs::read(&path).unwrap();
    let moved = controller.move_trader_up().unwrap();
    assert!(!moved.moved);
    assert_eq!(fs::read(&path).unwrap(), before);

    // Select FEEDL (row 1) and move it up.
    controller.select_trader(first_trader(131820)).unwrap();
    let moved = controller.move_trader_up().unwrap();
    assert!(moved.moved);
    assert_eq!(moved.guid, Some(first_trader(131820)));
    assert_eq!(moved.index, Some(0));
    assert_eq!(controller.state().selected_trader, Some(0));
    assert_eq!(
        controller
            .state()
            .traders
            .iter()
            .map(|row| row.guid)
            .collect::<Vec<_>>(),
        vec![
            first_trader(131820),
            first_trader(131819),
            first_trader(131821)
        ]
    );
    assert_eq!(
        trader_order_from_xml(&path),
        vec!["131820", "131819", "131821"],
        "SORTTRADERS persists the list order to TradeContractFeature/Traders"
    );
    // The current trader and its goods survive the reorder.
    assert_eq!(
        controller.state().trader_display.as_ref().unwrap().guid,
        first_trader(131820)
    );
    assert_eq!(controller.state().goods.len(), 3);
    assert_eq!(
        controller.state().goods.info_get(0, GoodsField::Good),
        "1010200"
    );

    // Moving it down again restores the original order.
    let moved = controller.move_trader_down().unwrap();
    assert!(moved.moved);
    assert_eq!(moved.index, Some(1));
    assert_eq!(controller.state().selected_trader, Some(1));
    assert_eq!(
        trader_order_from_xml(&path),
        vec!["131819", "131820", "131821"]
    );
    // Last row cannot move down.
    controller.select_trader(first_trader(131821)).unwrap();
    let before = fs::read(&path).unwrap();
    let moved = controller.move_trader_down().unwrap();
    assert!(!moved.moved);
    assert_eq!(moved.index, Some(2));
    assert_eq!(fs::read(&path).unwrap(), before);
    // No selection: no-op.
    controller.state_mut().selected_trader = None;
    assert!(!controller.move_trader_up().unwrap().moved);
    assert!(!controller.move_trader_down().unwrap().moved);

    // Explicit sort order.
    controller
        .sort_traders(&[
            first_trader(131821),
            first_trader(131819),
            first_trader(131820),
        ])
        .unwrap();
    assert_eq!(
        trader_order_from_xml(&path),
        vec!["131821", "131819", "131820"]
    );
    assert_eq!(
        controller
            .state()
            .traders
            .iter()
            .map(|row| row.guid)
            .collect::<Vec<_>>(),
        vec![
            first_trader(131821),
            first_trader(131819),
            first_trader(131820)
        ]
    );
    // The previously loaded trader (131821) is now row 0.
    assert_eq!(controller.state().selected_trader, Some(0));
    assert_eq!(controller.state().goods.len(), 0);
    // Sorting preserves each trader's contents.
    controller.select_trader(first_trader(131819)).unwrap();
    assert_eq!(controller.state().goods.len(), 14);
    assert_eq!(
        controller.state().goods.info_get(1, GoodsField::Level),
        "Uncommon"
    );
    // sort_traders_for_state persists the current state order.
    controller.sort_traders_for_state().unwrap();
    assert_eq!(
        trader_order_from_xml(&path),
        vec!["131821", "131819", "131820"]
    );
}

#[test]
fn sort_traders_validates_the_order_without_writing_on_error() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let before = fs::read(&path).unwrap();
    let valid = [
        first_trader(131819),
        first_trader(131820),
        first_trader(131821),
    ];

    // Missing GUID.
    let mut bad = valid.to_vec();
    bad[2] = first_trader(999_999);
    assert!(matches!(
        controller.sort_traders(&bad),
        Err(DocklandsError::TraderNotFound { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Duplicate GUID.
    let bad = [
        first_trader(131819),
        first_trader(131819),
        first_trader(131821),
    ];
    assert!(matches!(
        controller.sort_traders(&bad),
        Err(DocklandsError::InvalidData { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Too short (missing a trader).
    assert!(matches!(
        controller.sort_traders(&[first_trader(131819), first_trader(131820)]),
        Err(DocklandsError::InvalidData { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Empty order on a non-empty trader list.
    assert!(matches!(
        controller.sort_traders(&[]),
        Err(DocklandsError::InvalidData { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Duplicate trader GUIDs in XML: sorting refuses with DuplicateTrader.
    let original = read_text(&path);
    let duplicated = original.replace(
        "<TraderName>131821</TraderName>",
        "<TraderName>131820</TraderName>",
    );
    write_text(&path, &duplicated);
    assert!(matches!(
        controller.sort_traders(&valid),
        Err(DocklandsError::DuplicateTrader { .. })
    ));
    write_text(&path, &original);
    controller.sort_traders(&valid).unwrap();
}

// ---------------------------------------------------------------------------
// Export / import (BTEXPORT, LOADDOCKLANDS, PACKMOD, UNPACKMOD, CREATEMODTAG)
// ---------------------------------------------------------------------------

#[test]
fn export_mod_packs_workspace_and_import_roundtrips() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller.select_trader(first_trader(131819)).unwrap();
    controller.state_mut().transfer_time_text = "10:00".to_owned();
    controller.state_mut().goods.slots[1]
        .as_mut()
        .unwrap()
        .level = TradeLevel::Epic;

    let exported = controller
        .export_mod("My Docklands", false)
        .expect("export mod");
    assert_eq!(exported.mod_name, "dock_my_docklands");
    assert_eq!(
        exported.package_dir,
        fixture.app.join("new_mods").join("_dock_my_docklands")
    );
    assert_eq!(
        exported.assets_path,
        exported
            .package_dir
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
    );
    assert!(exported.assets_path.is_file());
    assert!(exported.tag_path.is_file());
    // save_all ran before packing.
    assert_eq!(
        exported.save.trader.as_ref().unwrap().transfer_time_text,
        "10:00"
    );
    assert_eq!(exported.save.docklands.trigger_guids.len(), 2);

    // Top-level XML files are packed in deterministic file-name order.
    let mut expected_files: Vec<String> = vec![
        TRADE_CONTRACT_FILE.to_owned(),
        DOCKLAND_MAIN_FILE.to_owned(),
        DOCKLANDS_TRIGGER_FILE.to_owned(),
    ];
    for (name, _) in fixture_trigger_files() {
        expected_files.push(name);
    }
    expected_files.sort();
    assert_eq!(exported.packed_files, expected_files);
    assert_eq!(exported.packed_files.len(), 14);

    // Combined assets.xml: markers, one root, 15 ModOps, valid XML.
    let combined_text = read_text(&exported.assets_path);
    let combined_doc = parse_file(&exported.assets_path);
    let root = combined_doc.root_element().unwrap();
    assert_eq!(combined_doc.name(root), Some("ModOps"));
    assert_eq!(
        combined_doc.descendants_named(root, "ModOp").count(),
        15,
        "1 trade contract + 1 dockland + 2 triggers + 11 trigger definitions"
    );
    assert_eq!(combined_text.matches("<ModOps>").count(), 1);
    assert_eq!(combined_text.matches("</ModOps>").count(), 1);
    for name in &expected_files {
        assert!(
            combined_text.contains(&format!("<!-- START {name} -->")),
            "missing START marker for {name}"
        );
        assert!(
            combined_text.contains(&format!("<!-- END {name} -->")),
            "missing END marker for {name}"
        );
    }
    assert!(combined_text.contains("<TraderTransferTime>600000</TraderTransferTime>"));
    assert!(combined_text.contains("<TraderName>131819</TraderName>"));
    // No nested ModOps wrappers survived from the source files.
    assert!(!combined_text.contains("<!-- START 131764 [TradeContractFeature].xml -->\n<?xml"));
    // Data tree copied, stale combined assets in the workspace data skipped.
    assert!(
        exported
            .package_dir
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml")
            .is_file()
    );
    assert!(
        exported
            .package_dir
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_trader_00.png")
            .is_file()
    );

    // modtool.tag format (CREATEMODTAG): [ModTool], type, blank, GUIDs used.
    let tag = read_text(&exported.tag_path);
    let lines: Vec<&str> = tag.lines().collect();
    assert_eq!(lines[0], "[ModTool]");
    assert_eq!(lines[1], DOCKLANDS_MOD_TYPE);
    assert_eq!(lines[2], "");
    assert_eq!(lines[3], "GUIDs used:");
    let guids = &lines[4..];
    assert_eq!(guids.len(), exported.guids_used);
    assert_eq!(guids.first(), Some(&"131764"));
    assert_eq!(
        &guids[guids.len() - 2..],
        &["1400000023", "1400000024"],
        "trigger GUIDs from the regenerated DocklandsTrigger.xml"
    );
    assert!(guids.contains(&"601470"));
    assert!(guids.contains(&"131849"));
    assert_eq!(
        exported.guids_used, 15,
        "one Standard/GUID per packed asset (15 ModOps, each one Asset)"
    );

    // available_mods + overwrite behaviour.
    assert_eq!(
        controller.available_mods().unwrap(),
        vec!["_dock_my_docklands".to_owned()]
    );
    assert!(matches!(
        controller.export_mod("My Docklands", false),
        Err(DocklandsError::ModExists(_))
    ));
    controller.state_mut().transfer_time_text = "11:00".to_owned();
    let replaced = controller.export_mod("My Docklands", true).unwrap();
    assert_eq!(replaced.mod_name, "dock_my_docklands");
    assert!(
        read_text(&replaced.assets_path)
            .contains("<TraderTransferTime>660000</TraderTransferTime>")
    );
    assert!(
        !read_text(&replaced.assets_path)
            .contains("<TraderTransferTime>600000</TraderTransferTime>")
    );

    // Name normalisation: prefix is forced once; CLEANSTRING is applied.
    assert_eq!(
        controller.export_mod("dock_custom", true).unwrap().mod_name,
        "dock_custom"
    );
    assert_eq!(
        controller.export_mod("UPPER Case!", true).unwrap().mod_name,
        "dock_upper_case_"
    );
    for bad in ["", "??"] {
        assert!(matches!(
            controller.export_mod(bad, true),
            Err(DocklandsError::InvalidName { .. })
        ));
    }
    // Traversal attempts are neutralised by CLEANSTRING and never leave mods_root.
    let tricky = controller.export_mod("../Evil\\Name", true).unwrap();
    assert!(tricky.package_dir.starts_with(fixture.app.join("new_mods")));
    assert!(!tricky.mod_name.contains('/') && !tricky.mod_name.contains('\\'));
    assert!(!tricky.mod_name.contains(".."));

    // ---- import into a fresh application directory -------------------------
    let second = Fixture::new();
    fs::create_dir_all(second.app.join("new_mods")).unwrap();
    copy_dir_for_test(
        &fixture.app.join("new_mods").join("_dock_my_docklands"),
        &second.app.join("new_mods").join("_dock_my_docklands"),
    );
    let mut importer = second.controller();
    assert_eq!(
        importer.available_mods().unwrap(),
        vec!["_dock_my_docklands".to_owned()]
    );
    // Wrong workspace overwrite flag: existing workspace is empty/absent here,
    // so the first import succeeds. `_dock_my_docklands` also resolves by its
    // dialog choice (`my_docklands`).
    let imported = importer
        .import_mod("my_docklands", false)
        .expect("import mod");
    assert_eq!(imported.files.len(), 14);
    assert!(imported.data_files > 0);
    assert_eq!(imported.refresh.trader_count, 3);
    assert_eq!(imported.refresh.trigger_count, 11);
    assert_eq!(imported.refresh.goods_count, 14);
    assert_eq!(imported.refresh.selected_trader, Some(first_trader(131819)));
    assert_eq!(imported.refresh.warnings, Vec::<String>::new());
    // The saved edits made before export survive the package round-trip.
    let state = importer.state();
    assert_eq!(state.transfer_time_text, "11:00");
    assert_eq!(state.goods.info_get(1, GoodsField::Level), "Epic");
    assert_eq!(state.triggers.len(), 11);
    assert_eq!(state.trigger_state.unlock_population.amount, Some(250));
    // Combined assets file in data/ was not unpacked into the workspace data.
    assert!(
        !second
            .workspace()
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
            .exists()
    );
    assert!(
        second
            .workspace()
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml")
            .is_file()
    );
    assert!(second.workspace().join(TRADE_CONTRACT_FILE).is_file());
    assert!(second.workspace().join(DOCKLAND_MAIN_FILE).is_file());
    assert!(
        second
            .workspace()
            .join("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml")
            .is_file()
    );

    // Existing non-empty workspace: overwrite=false fails, true replaces.
    assert!(matches!(
        importer.import_mod("_dock_my_docklands", false),
        Err(DocklandsError::WorkspaceNotEmpty(_))
    ));
    write_text(
        &importer.config().workspace_dir.join("stale-user-file.xml"),
        "<ModOps/>",
    );
    importer.import_mod("_dock_my_docklands", true).unwrap();
    assert!(
        !importer
            .config()
            .workspace_dir
            .join("stale-user-file.xml")
            .exists()
    );
    assert_eq!(importer.state().traders.len(), 3);
    // The importer can also open() normally after the import.
    let reopened = importer.open().unwrap();
    assert!(!reopened.restored_workspace);
    assert_eq!(reopened.refresh.trader_count, 3);
    assert_eq!(reopened.refresh.trigger_count, 11);
}

#[test]
fn export_mod_honours_modtool_first_and_rejects_unsafe_import_names() {
    let fixture = Fixture::new();
    let mut controller = DocklandsController::with_names(
        fixture.config().with_modtool_first(false),
        fixture_names(),
    );
    controller.open().unwrap();
    let exported = controller.export_mod("No Prefix", false).unwrap();
    assert_eq!(exported.mod_name, "dock_no_prefix");
    assert_eq!(
        exported.package_dir,
        fixture.app.join("new_mods").join("dock_no_prefix")
    );
    assert_eq!(
        controller.available_mods().unwrap(),
        vec!["dock_no_prefix".to_owned()]
    );
    for bad in ["../escape", "..\\escape", "a/b", "C:\\mod", "", "   "] {
        assert!(
            matches!(
                controller.import_mod(bad, true),
                Err(DocklandsError::InvalidName { .. }) | Err(DocklandsError::MissingFile(_))
            ),
            "import name {bad:?} must not resolve outside mods_root"
        );
    }
    assert!(matches!(
        controller.import_mod("does_not_exist", true),
        Err(DocklandsError::MissingFile(_))
    ));
}

fn copy_dir_for_test(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let to = destination.join(entry.file_name());
        if from.is_dir() {
            copy_dir_for_test(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
        }
    }
}

// ---------------------------------------------------------------------------
// PACKMOD / UNPACKMOD / CREATEMODTAG low-level defect tests
// ---------------------------------------------------------------------------

const SAMPLE_MODOP_A: &str = r#"<ModOp GUID="100" Type="Replace" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>100</GUID><Name>A &amp; B</Name></Standard><Note>&lt;ModOps&gt; text</Note></Values></Asset></ModOp>"#;
const SAMPLE_MODOP_B: &str = r#"<ModOp GUID="200" Type="Replace" Path="/"><Asset><Template>Y</Template><Values><Standard><GUID>200</GUID><Name>B</Name></Standard></Values></Asset></ModOp>"#;

fn combined_two_files() -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<ModOps>\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n<!-- END 100 [A].xml -->\n<!-- START 200 [B].xml -->\n{SAMPLE_MODOP_B}\n<!-- END 200 [B].xml -->\n</ModOps>\n"
    )
}

#[test]
fn split_packed_assets_validates_markers_and_extracted_files() {
    // Valid package, including CRLF and indented markers.
    let crlf = combined_two_files().replace('\n', "\r\n");
    let indented = crlf
        .replace("<!-- START", "  <!-- START")
        .replace("<!-- END", "  <!-- END");
    let files = split_packed_assets(&indented).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].name, "100 [A].xml");
    assert_eq!(files[1].name, "200 [B].xml");
    for file in &files {
        let doc = Document::parse(&file.xml).unwrap();
        assert!(doc.is_well_formed());
        assert_eq!(
            doc.root_element().map(|root| doc.name(root)),
            Some(Some("ModOps"))
        );
        assert!(file.xml.starts_with("<?xml version=\"1.0\"?>\n<ModOps>\n"));
    }
    assert!(files[0].xml.contains("&lt;ModOps&gt; text"));
    assert!(files[0].xml.contains("<GUID>100</GUID>"));

    // Unsafe names.
    for bad in [
        "../evil.xml",
        "..\\evil.xml",
        "C:\\evil.xml",
        "sub/dir.xml",
        "no-extension",
        "evil.txt",
    ] {
        let xml = format!(
            "<ModOps>\n<!-- START {bad} -->\n{SAMPLE_MODOP_A}\n<!-- END {bad} -->\n</ModOps>\n"
        );
        assert!(
            matches!(
                split_packed_assets(&xml),
                Err(DocklandsError::UnsafeFileName(_))
            ),
            "name {bad:?} must be rejected"
        );
    }
    // Duplicate START marker.
    let duplicate = format!(
        "<ModOps>\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n<!-- END 100 [A].xml -->\n</ModOps>\n"
    );
    assert!(matches!(
        split_packed_assets(&duplicate),
        Err(DocklandsError::InvalidData { .. })
    ));
    // END without START.
    assert!(matches!(
        split_packed_assets("<ModOps>\n<!-- END 100 [A].xml -->\n</ModOps>"),
        Err(DocklandsError::InvalidData { .. })
    ));
    // Mismatched END.
    let mismatched = format!(
        "<ModOps>\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n<!-- END 200 [B].xml -->\n</ModOps>\n"
    );
    assert!(matches!(
        split_packed_assets(&mismatched),
        Err(DocklandsError::InvalidData { .. })
    ));
    // Nested START.
    let nested = format!(
        "<ModOps>\n<!-- START 100 [A].xml -->\n<!-- START 200 [B].xml -->\n{SAMPLE_MODOP_A}\n<!-- END 200 [B].xml -->\n<!-- END 100 [A].xml -->\n</ModOps>\n"
    );
    assert!(matches!(
        split_packed_assets(&nested),
        Err(DocklandsError::InvalidData { .. })
    ));
    // Missing END.
    let unclosed = format!("<ModOps>\n<!-- START 100 [A].xml -->\n{SAMPLE_MODOP_A}\n</ModOps>\n");
    assert!(matches!(
        split_packed_assets(&unclosed),
        Err(DocklandsError::InvalidData { .. })
    ));
    // No markers at all.
    assert!(matches!(
        split_packed_assets("<ModOps></ModOps>"),
        Err(DocklandsError::EmptyPackage(_))
    ));
    // Body that does not parse as XML.
    let broken = "<ModOps>\n<!-- START 100 [A].xml -->\n<ModOp><broken>\n<!-- END 100 [A].xml -->\n</ModOps>\n";
    assert!(matches!(
        split_packed_assets(broken),
        Err(DocklandsError::InvalidPackageFile { .. })
    ));
    // Arbitrary well-formed inner content is wrapped in <ModOps>; only
    // well-formedness is required (the legacy unpacker accepted any body).
    let other_root = "<ModOps>\n<!-- START 100 [A].xml -->\n<Other></Other>\n<!-- END 100 [A].xml -->\n</ModOps>\n";
    let files = split_packed_assets(other_root).unwrap();
    assert_eq!(files.len(), 1);
    assert!(files[0].xml.contains("<Other></Other>"));
}

#[test]
fn pack_workspace_and_unpack_mod_into_are_staged_and_safe() {
    let temp = scratch_dir();
    let workspace = temp.path().join("work");
    write_text(
        &workspace.join("a.xml"),
        &format!("<ModOps>\n  {SAMPLE_MODOP_A}\n</ModOps>\n"),
    );
    write_text(
        &workspace.join("b.xml"),
        &format!("<?xml version=\"1.0\"?>\n<ModOps>\n  {SAMPLE_MODOP_B}\n</ModOps>\n"),
    );
    write_text(&workspace.join("notes.txt"), "not packed");
    write_text(
        &workspace
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml"),
        "<ModOps><stale/></ModOps>",
    );
    write_text(
        &workspace
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml"),
        WORKSPACE_TEXTS_XML,
    );
    write_file(
        &workspace
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("x.png"),
        b"icon",
    );

    let package = temp.path().join("package");
    let packed = pack_workspace(&workspace, &package).unwrap();
    assert_eq!(packed.files, vec!["a.xml".to_owned(), "b.xml".to_owned()]);
    assert_eq!(
        packed.data_files, 2,
        "texts + icon copied; stale combined assets.xml is skipped"
    );
    let combined_text = read_text(&packed.assets_path);
    let combined = parse_file(&packed.assets_path);
    assert_eq!(
        combined
            .descendants_named(combined.root_element().unwrap(), "ModOp")
            .count(),
        2
    );
    assert!(combined_text.contains("<!-- START a.xml -->"));
    assert!(combined_text.contains("<!-- START b.xml -->"));
    assert!(combined_text.contains("&lt;ModOps&gt; text"));
    assert_eq!(combined_text.matches("<ModOps>").count(), 1);
    assert!(!combined_text.contains("<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"100\""));
    assert!(
        package
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml")
            .is_file()
    );
    assert!(
        package
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("x.png")
            .is_file()
    );
    // The packed combined assets.xml is written to the standard data path and
    // replaces the stale workspace copy.
    assert_eq!(
        package
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml"),
        packed.assets_path
    );
    assert!(read_text(&packed.assets_path).contains("<!-- START a.xml -->"));
    assert!(!package.join("notes.txt").exists());
    // Original workspace untouched by packing.
    assert!(workspace.join("a.xml").is_file());
    assert!(
        workspace
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
            .is_file()
    );

    // CREATEMODTAG.
    let tag = write_modtool_tag(&package, "Test Type").unwrap();
    assert_eq!(tag.guids, vec!["100".to_owned(), "200".to_owned()]);
    assert_eq!(
        read_text(&tag.path),
        "[ModTool]\nTest Type\n\nGUIDs used:\n100\n200\n"
    );
    assert!(matches!(
        write_modtool_tag(&package.join("missing"), "Test"),
        Err(DocklandsError::MissingFile(_))
    ));

    // pack errors: empty folder and malformed source.
    let empty = temp.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    assert!(matches!(
        pack_workspace(&empty, &temp.path().join("out-empty")),
        Err(DocklandsError::EmptyPackage(_))
    ));
    write_text(&empty.join("bad.xml"), "<ModOps><broken>");
    assert!(matches!(
        pack_workspace(&empty, &temp.path().join("out-bad")),
        Err(DocklandsError::MalformedXml { .. })
    ));
    assert!(!temp.path().join("out-bad").exists());

    // UNPACKMOD: non-empty workspace guard, then successful swap.
    let unpacked_workspace = temp.path().join("unpacked");
    write_text(&unpacked_workspace.join("old.xml"), "<ModOps></ModOps>");
    write_text(&unpacked_workspace.join("data").join("old.txt"), "old");
    assert!(matches!(
        unpack_mod_into(&package, &unpacked_workspace, false),
        Err(DocklandsError::WorkspaceNotEmpty(_))
    ));
    assert!(unpacked_workspace.join("old.xml").is_file());
    let outcome = unpack_mod_into(&package, &unpacked_workspace, true).unwrap();
    assert_eq!(outcome.files, vec!["a.xml".to_owned(), "b.xml".to_owned()]);
    assert_eq!(outcome.data_files, 2);
    assert!(!unpacked_workspace.join("old.xml").exists());
    assert!(!unpacked_workspace.join("data").join("old.txt").exists());
    assert!(unpacked_workspace.join("a.xml").is_file());
    assert!(unpacked_workspace.join("b.xml").is_file());
    assert!(
        unpacked_workspace
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml")
            .is_file()
    );
    assert!(
        !unpacked_workspace
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
            .exists()
    );
    let a_doc = parse_file(&unpacked_workspace.join("a.xml"));
    assert_eq!(
        a_doc
            .descendants_named(a_doc.root_element().unwrap(), "Name")
            .next()
            .and_then(|node| a_doc.text_content(node))
            .as_deref(),
        Some("A & B")
    );

    // A broken package must not destroy the current workspace.
    let bad_mod = temp.path().join("bad-mod");
    write_text(
        &bad_mod
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml"),
        "<ModOps>\n<!-- START ../evil.xml -->\n<ModOp/>\n<!-- END ../evil.xml -->\n</ModOps>\n",
    );
    write_text(
        &bad_mod
            .join("data")
            .join("config")
            .join("gui")
            .join("texts_german.xml"),
        "new",
    );
    let before_a = fs::read(unpacked_workspace.join("a.xml")).unwrap();
    assert!(matches!(
        unpack_mod_into(&bad_mod, &unpacked_workspace, true),
        Err(DocklandsError::UnsafeFileName(_))
    ));
    assert_eq!(
        fs::read(unpacked_workspace.join("a.xml")).unwrap(),
        before_a
    );
    assert_eq!(
        read_text(
            &unpacked_workspace
                .join("data")
                .join("config")
                .join("gui")
                .join("texts_german.xml")
        ),
        WORKSPACE_TEXTS_XML,
        "data was not overwritten by the rejected package"
    );
    // Missing combined assets.xml.
    assert!(matches!(
        unpack_mod_into(&temp.path().join("no-such-mod"), &unpacked_workspace, true),
        Err(DocklandsError::MissingFile(_))
    ));
}

// ---------------------------------------------------------------------------
// LOADTRADEROUTE / SAVETRADEROUTE / 0Global mod
// ---------------------------------------------------------------------------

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

#[test]
fn trade_route_settings_roundtrip_and_validation() {
    let defaults = TradeRouteSettings::default();
    assert_eq!(defaults.to_data_string(), "50;8;400;1;40;28;5000;5000;1");
    assert!(defaults.auto_adjust_ship_cargo);
    assert_eq!(
        TradeRouteSettings::from_data_string("50;8;400;1;40;28;5000;5000;1").unwrap(),
        defaults
    );
    let settings = route_settings();
    assert_eq!(settings.to_data_string(), "77;9;450;2;55;30;5100;5200;0");
    assert_eq!(
        TradeRouteSettings::from_data_string(" 77 ; 9 ; 450 ; 2 ; 55 ; 30 ; 5100 ; 5200 ; 0 ")
            .unwrap(),
        settings
    );
    assert!(
        TradeRouteSettings::from_data_string("77;9;450;2;55;30;5100;5200;1")
            .unwrap()
            .auto_adjust_ship_cargo
    );

    for bad in [
        "",
        "50;8;400;1;40;28;5000;5000",
        "50;8;400;1;40;28;5000;5000;1;9",
        "50;8;400;1;40;28;5000;5000;2",
        "50;8;400;1;40;28;5000;5000;yes",
        "50;8;400;1;40;28;5000;5000;",
        "50;8;400;1;40;28;5000;abc;1",
        "50;8;-400;1;40;28;5000;5000;1",
        "50;8;400;1;40;28;5000;5000;1;",
    ] {
        assert!(
            matches!(
                TradeRouteSettings::from_data_string(bad),
                Err(DocklandsError::InvalidTradeRouteData { .. })
            ),
            "data {bad:?} must be rejected"
        );
    }
}

#[test]
fn traderoute_document_has_the_legacy_operations_and_fixed_field_names() {
    let settings = route_settings();
    let doc = build_traderoute_document(&settings).unwrap();
    let ops = modop_summaries(&doc);
    let prefix = "/Values/TradeRouteFeature/TransportationTypes/";
    let data = settings.to_data_string();
    assert_eq!(
        ops.len(),
        13,
        "auto_adjust_ship_cargo=false emits 13 ModOps"
    );
    let expected: Vec<ModOpSummary> = vec![
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Normal/MaxGoodTransferAmount"),
            vec![
                ("MaxGoodTransferAmount".to_owned(), "77".to_owned()),
                ("ModTool".to_owned(), data.clone()),
            ],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Normal/MaxTradeActionsPerStation"),
            vec![("MaxTradeActionsPerStation".to_owned(), "9".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Normal/DefaultGoodTransferAmount"),
            vec![("DefaultGoodTransferAmount".to_owned(), "77".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Mail/MaxGoodTransferAmount"),
            vec![("MaxGoodTransferAmount".to_owned(), "77".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Mail/DefaultGoodTransferAmount"),
            vec![("DefaultGoodTransferAmount".to_owned(), "77".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Mail/MaxTradeActionsPerStation"),
            vec![("MaxTradeActionsPerStation".to_owned(), "9".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Oil/MaxGoodTransferAmount"),
            vec![("MaxGoodTransferAmount".to_owned(), "450".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Oil/DefaultGoodTransferAmount"),
            vec![("DefaultGoodTransferAmount".to_owned(), "450".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Oil/MaxTradeActionsPerStation"),
            vec![("MaxTradeActionsPerStation".to_owned(), "2".to_owned())],
        ),
        (
            "replace".to_owned(),
            "140011".to_owned(),
            format!("{prefix}Charter/MaxGoodTransferAmount"),
            vec![("MaxGoodTransferAmount".to_owned(), "55".to_owned())],
        ),
        (
            "replace".to_owned(),
            "100660".to_owned(),
            "/Values/ItemContainer/StackLimit".to_owned(),
            vec![("StackLimit".to_owned(), "55".to_owned())],
        ),
        (
            "replace".to_owned(),
            "2001241".to_owned(),
            "/Values/BuildingBaseTiles/HarbourConstructionAreaRadius".to_owned(),
            vec![("HarbourConstructionAreaRadius".to_owned(), "30".to_owned())],
        ),
        (
            "add".to_owned(),
            String::new(),
            "//Asset[./Template='Profile_3rdParty']/Values/Trader".to_owned(),
            vec![
                ("TraderItemRerollCosts".to_owned(), "5100".to_owned()),
                ("TraderItemRerollCostIncrease".to_owned(), "5200".to_owned()),
            ],
        ),
    ];
    assert_eq!(ops, expected);
    // Regression: the original wrote TraderItemRerollCostIncrease twice.
    let profile_children: Vec<&str> = doc
        .descendants_named(doc.root_element().unwrap(), "ModOp")
        .filter(|op| {
            doc.attr(*op, "Path")
                .is_some_and(|path| path.contains("Profile_3rdParty"))
        })
        .flat_map(|op| {
            doc.children_named(op, "TraderItemRerollCostIncrease")
                .collect::<Vec<_>>()
        })
        .map(|_| "TraderItemRerollCostIncrease")
        .collect();
    assert_eq!(profile_children.len(), 1);
    let profile = doc
        .descendants_named(doc.root_element().unwrap(), "ModOp")
        .find(|op| {
            doc.attr(*op, "Path")
                .is_some_and(|path| path.contains("Profile_3rdParty"))
        })
        .unwrap();
    assert!(doc.child(profile, "TraderItemRerollCosts").is_some());
    assert_eq!(
        doc.children_named(profile, "TraderItemRerollCostIncrease")
            .count(),
        1
    );
    // `ModOpsDocument` requires a GUID attribute on every ModOp, while the
    // original `SAVETRADEROUTE` writes the Profile/Trader and ship operations
    // with only Type + Path. The port preserves that legacy shape, so the only
    // validation findings are the expected MissingGuid errors on those ops.
    let parsed = modtool_mods::ModOpsDocument::parse(&doc.to_string()).unwrap();
    let errors: Vec<_> = parsed.errors().collect();
    assert_eq!(errors.len(), 1, "errors: {errors:?}");
    assert!(
        errors
            .iter()
            .all(|issue| issue.code == modtool_mods::IssueCode::MissingGuid)
    );

    // auto_adjust_ship_cargo=true appends the six StackLimit operations.
    let auto_settings = TradeRouteSettings {
        auto_adjust_ship_cargo: true,
        ..route_settings()
    };
    let doc = build_traderoute_document(&auto_settings).unwrap();
    let ops = modop_summaries(&doc);
    assert_eq!(ops.len(), 19);
    let ship = "//Asset[./Template[contains(., 'Ship')]]/Values/ItemContainer";
    let fixed = "//Asset[./Template[contains(., 'Ship')] and (../Values/ItemContainer[FixedSlotContent>'0'])]/Values/ItemContainer";
    let appended: Vec<ModOpSummary> = vec![
        (
            "add".to_owned(),
            String::new(),
            ship.to_owned(),
            vec![("StackLimit".to_owned(), "999".to_owned())],
        ),
        (
            "remove".to_owned(),
            String::new(),
            format!("{ship}/StackLimit"),
            vec![],
        ),
        (
            "add".to_owned(),
            String::new(),
            ship.to_owned(),
            vec![("StackLimit".to_owned(), "77".to_owned())],
        ),
        (
            "add".to_owned(),
            String::new(),
            fixed.to_owned(),
            vec![("StackLimit".to_owned(), "999".to_owned())],
        ),
        (
            "remove".to_owned(),
            String::new(),
            format!("{fixed}/StackLimit"),
            vec![],
        ),
        (
            "add".to_owned(),
            String::new(),
            fixed.to_owned(),
            vec![("StackLimit".to_owned(), "450".to_owned())],
        ),
    ];
    assert_eq!(&ops[13..], &appended[..]);
    assert_eq!(
        ops[0].3[1],
        (
            "ModTool".to_owned(),
            "77;9;450;2;55;30;5100;5200;1".to_owned()
        )
    );
    // The original used Type="Remove"; the port writes canonical "remove".
    assert!(ops.iter().any(|op| op.0 == "remove"));
    assert!(!ops.iter().any(|op| op.0 == "Remove"));
    let parsed = modtool_mods::ModOpsDocument::parse(&doc.to_string()).unwrap();
    let errors: Vec<_> = parsed.errors().collect();
    assert_eq!(errors.len(), 7, "errors: {errors:?}");
    assert!(
        errors
            .iter()
            .all(|issue| issue.code == modtool_mods::IssueCode::MissingGuid)
    );
}

#[test]
fn load_and_save_traderoute_files_and_0global_mod() {
    let temp = scratch_dir();
    let root = temp.path().join("app");
    let path = trade_route_path(&root.join("new_mods"), true);
    assert_eq!(
        path,
        root.join("new_mods")
            .join("_0Global")
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
    );
    assert_eq!(
        trade_route_path(&root.join("new_mods"), false),
        root.join("new_mods")
            .join("0Global")
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml")
    );

    // Missing file → no saved settings.
    assert_eq!(load_traderoute(&path).unwrap(), None);

    // Save with auto=false, then with auto=true; both round-trip.
    let mut settings = route_settings();
    save_traderoute(&path, &settings).unwrap();
    assert_eq!(load_traderoute(&path).unwrap(), Some(settings.clone()));
    let raw = read_text(&path);
    assert!(raw.contains(&format!("<data>{}</data>", settings.to_data_string())));
    assert!(raw.contains(
        "<ModOp Type=\"replace\" GUID=\"100660\" Path=\"/Values/ItemContainer/StackLimit\">"
    ));
    assert!(!raw.contains("Type=\"Remove\""));
    settings.auto_adjust_ship_cargo = true;
    save_traderoute(&path, &settings).unwrap();
    assert_eq!(load_traderoute(&path).unwrap(), Some(settings.clone()));
    assert!(read_text(&path).contains("77;9;450;2;55;30;5100;5200;1"));
    assert!(read_text(&path).contains("<StackLimit>999</StackLimit>"));
    let parsed = parse_file(&path);
    assert_eq!(
        parsed
            .descendants_named(parsed.root_element().unwrap(), "ModOp")
            .count(),
        19
    );

    // No ModTool/data or empty data → None (no saved settings).
    write_text(
        &path,
        "<ModOps><ModOp Type=\"add\" Path=\"/\"><Other/></ModOp></ModOps>",
    );
    assert_eq!(load_traderoute(&path).unwrap(), None);
    write_text(
        &path,
        "<ModOps><ModOp Type=\"add\" Path=\"/\"><ModTool><data>   </data></ModTool></ModOp></ModOps>",
    );
    assert_eq!(load_traderoute(&path).unwrap(), None);

    // Malformed data strings are errors (legacy silently said "no settings").
    write_text(
        &path,
        "<ModOps><ModOp Type=\"add\" Path=\"/\"><ModTool><data>1;2;3</data></ModTool></ModOp></ModOps>",
    );
    assert!(matches!(
        load_traderoute(&path),
        Err(DocklandsError::InvalidTradeRouteData { .. })
    ));
    write_text(
        &path,
        "<ModOps><ModOp Type=\"add\" Path=\"/\"><ModTool><data>50;8;400;1;40;28;5000;5000;9</data></ModTool></ModOp></ModOps>",
    );
    assert!(matches!(
        load_traderoute(&path),
        Err(DocklandsError::InvalidTradeRouteData { .. })
    ));
    write_text(&path, "<ModOps><broken>");
    assert!(matches!(
        load_traderoute(&path),
        Err(DocklandsError::MalformedXml { .. })
    ));

    // BTSAVETRADE's 0Global mod folder with tag and assets.
    let mods_root = temp.path().join("mods");
    let outcome = save_traderoute_mod(&mods_root, true, &settings, false).unwrap();
    assert_eq!(outcome.package_dir, mods_root.join("_0Global"));
    assert_eq!(outcome.assets_path, trade_route_path(&mods_root, true));
    assert_eq!(
        outcome.tag_path,
        mods_root.join("_0Global").join("modtool.tag")
    );
    assert_eq!(read_text(&outcome.tag_path), "[ModTool]\nGlobal Settings\n");
    assert_eq!(
        load_traderoute(&outcome.assets_path).unwrap(),
        Some(settings.clone())
    );
    assert!(matches!(
        save_traderoute_mod(&mods_root, true, &settings, false),
        Err(DocklandsError::ModExists(_))
    ));
    let outcome = save_traderoute_mod(&mods_root, true, &settings, true).unwrap();
    assert_eq!(outcome.package_dir, mods_root.join("_0Global"));
    // modtool_first=false uses the 0Global folder without underscore.
    let outcome = save_traderoute_mod(&mods_root, false, &settings, false).unwrap();
    assert_eq!(outcome.package_dir, mods_root.join("0Global"));

    // Controller convenience wrappers.
    let fixture = Fixture::new();
    let controller = fixture.open_controller();
    let saved = controller.save_trade_route(&settings, false).unwrap();
    assert_eq!(
        saved.package_dir,
        fixture.app.join("new_mods").join("_0Global")
    );
    assert_eq!(controller.load_trade_route().unwrap(), Some(settings));
    let settings_false = TradeRouteSettings {
        auto_adjust_ship_cargo: false,
        ..route_settings()
    };
    controller.save_trade_route(&settings_false, true).unwrap();
    assert_eq!(controller.load_trade_route().unwrap(), Some(settings_false));
}

// ---------------------------------------------------------------------------
// Robustness and XML-safety details
// ---------------------------------------------------------------------------

#[test]
fn open_heals_a_deleted_trade_contract_or_trigger_file() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    // Delete the two companion files but keep 601470: open() re-copies them
    // instead of failing like the legacy UPDATEDOCKLANDS ERR path.
    fs::remove_file(fixture.workspace_file(TRADE_CONTRACT_FILE)).unwrap();
    fs::remove_file(fixture.workspace_file(DOCKLANDS_TRIGGER_FILE)).unwrap();
    // Add a custom trigger that should survive a companion-only repair.
    let custom = controller.new_trade_trigger("Survivor").unwrap();
    let outcome = controller.open().unwrap();
    assert!(!outcome.restored_workspace);
    assert!(outcome.restored_traders);
    assert!(outcome.restored_trigger_file);
    assert!(!outcome.restored_triggers);
    assert!(fixture.workspace_file(TRADE_CONTRACT_FILE).is_file());
    assert!(fixture.workspace_file(DOCKLANDS_TRIGGER_FILE).is_file());
    assert!(
        custom.path.is_file(),
        "trigger definitions are not re-copied"
    );
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().goods.len(), 14);
    assert_eq!(controller.state().transfer_time_text, "20:00");
    assert_eq!(
        controller.state().trigger_state,
        default_docklands_trigger_state()
    );

    // Missing 601470: the legacy bootstrap path restores everything, including
    // the trigger definitions (so the custom trigger is replaced).
    fs::remove_file(fixture.workspace_file(DOCKLAND_MAIN_FILE)).unwrap();
    let outcome = controller.open().unwrap();
    assert!(outcome.restored_workspace);
    assert!(outcome.restored_traders);
    assert!(outcome.restored_triggers);
    assert!(!custom.path.exists());
    assert_eq!(controller.state().traders.len(), 3);
    assert_eq!(controller.state().triggers.len(), 11);
}

#[test]
fn trade_comments_are_sanitized_so_the_saved_xml_stays_well_formed() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    controller
        .names_mut()
        .add_text("1010195", "Potatoes--Prime-");
    controller
        .names_mut()
        .add_text("120034", "Fur -- Special -");
    controller.select_trader(first_trader(131819)).unwrap();
    controller.save_trade_trader(None).unwrap();
    let path = fixture.workspace_file(TRADE_CONTRACT_FILE);
    let doc = parse_file(&path);
    let trader = trader_item_number(&doc, "131819");
    let levels = doc.child(trader, "TradeLevels").unwrap();
    let first_level = doc.children_named(levels, "Item").next().unwrap();
    let trades = doc.child(first_level, "Trades").unwrap();
    let first_trade = doc.children_named(trades, "Item").next().unwrap();
    let comment = comments_of(&doc, first_trade);
    assert_eq!(comment, vec!["Potatoes- -Prime".to_owned()]);
    assert!(!comment[0].contains("--") && !comment[0].ends_with('-'));
    let xml = read_text(&path);
    // No raw "--" is introduced inside any comment body.
    for (index, part) in xml.split("<!--").enumerate().skip(1) {
        let body = part.split("-->").next().unwrap_or("");
        assert!(
            !body.contains("--"),
            "comment #{index} contains '--': {body:?}"
        );
    }
    assert!(xml.contains("<!--Fur - - Special-->"), "{xml}");
}

// ---------------------------------------------------------------------------
// Real shipped data (read-only) — skipped when the distribution is absent
// ---------------------------------------------------------------------------

#[test]
fn real_shipped_docklands_data_roundtrips_without_touching_originals() {
    let Some(root) = workspace_root() else {
        return;
    };
    let app = root.join("ModTool_5.5").join("ModTool");
    let source = app.join("EditorFiles").join("TradeContractFeature");
    if !source.join(TRADE_CONTRACT_FILE).is_file() {
        return;
    }
    let temp = scratch_dir();
    let workspace = temp.path().join("Docklands");
    let editor_files = temp.path().join("EditorFiles");
    let mods_root = temp.path().join("new_mods");
    let config = DocklandsConfig::new(&app)
        .with_source_dir(&source)
        .with_workspace_dir(&workspace)
        .with_editor_files_dir(&editor_files)
        .with_mods_root(&mods_root)
        .with_bonus_mod_docklands(false);
    let mut names = GameTextDictionary::new();
    for (guid, text) in [
        ("601470", "Docklands Main Wharf"),
        ("120008", "Hop"),
        ("1010195", "Potatoes"),
        ("131819", "Tattershire Farms"),
    ] {
        names.add_text(guid, text);
    }
    let mut controller = DocklandsController::with_names(config, names);
    let source_trade_before = fs::read(source.join(TRADE_CONTRACT_FILE)).unwrap();
    let source_main_before = fs::read(source.join(DOCKLAND_MAIN_FILE)).unwrap();
    let source_trigger_before = fs::read(source.join(DOCKLANDS_TRIGGER_FILE)).unwrap();

    let outcome = controller.open().expect("open real Docklands corpus");
    assert!(outcome.restored_workspace);
    assert!(outcome.restored_traders);
    assert!(outcome.restored_triggers);
    // Shipped normal source: 8 traders, 31 trade levels (74 goods), 37
    // ImportTrader trigger definitions.
    assert_eq!(controller.state().traders.len(), 8);
    assert_eq!(controller.state().triggers.len(), 37);
    assert_eq!(controller.state().selected_trader, Some(0));
    assert_eq!(controller.state().traders[0].guid, first_trader(131819));
    assert_eq!(controller.state().traders[0].name, "Tattershire Farms");
    assert_eq!(controller.state().goods.len(), 14);
    assert_eq!(controller.state().transfer_time_text, "20:00");
    assert_eq!(controller.state().costs.slots.len(), COST_SLOTS);
    assert_eq!(
        controller.state().costs.slots[0].ingredient,
        Some(first_trader(1010017))
    );
    assert_eq!(controller.state().costs.slots[0].amount, Some(25000));
    assert_eq!(controller.state().costs.slots[1].amount, Some(20));
    assert_eq!(controller.state().costs.slots[2].amount, Some(60));
    assert_eq!(controller.state().costs.slots[3].amount, Some(50));
    assert_eq!(controller.state().costs.slots[4].amount, Some(30));
    assert_eq!(
        controller.state().costs.slots[5].ingredient,
        Some(first_trader(1010202))
    );
    assert_eq!(controller.state().costs.slots[5].amount, None);
    assert_eq!(controller.state().modules.base_limit(1), 5); // Storage
    assert_eq!(controller.state().modules.base_limit(5), 2); // Item
    assert_eq!(controller.state().modules.additional(5, 3), 0); // no Uncommon/Item
    assert_eq!(controller.state().modules.additional(4, 3), 0); // no Uncommon/Repair
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Common)
            .maximum_allowed_goods
            .as_deref(),
        Some("-1")
    );
    assert_eq!(
        controller
            .state()
            .trade_upgrades
            .get(TradeRarity::Legendary)
            .needed_amount
            .as_deref(),
        Some("7000")
    );
    // The only expected warnings are missing game icons under @ScriptDir/modgraphics.
    assert!(
        controller
            .state()
            .warnings
            .iter()
            .all(|warning| warning.contains("icon not found")),
        "unexpected warnings: {:?}",
        controller.state().warnings
    );

    // Every shipped trigger definition parses through TRIGGERINFO.
    let trigger_guids: Vec<Guid> = controller
        .state()
        .triggers
        .iter()
        .map(|row| row.guid)
        .collect();
    for guid in &trigger_guids {
        let info = controller
            .trigger_info(*guid)
            .unwrap_or_else(|error| panic!("trigger {guid} failed: {error}"));
        assert!(!info.type_name.is_empty());
    }

    // Capture each trader's goods grid, then save every trader unchanged.
    let trader_guids: Vec<Guid> = controller
        .state()
        .traders
        .iter()
        .map(|row| row.guid)
        .collect();
    let mut original_grids = Vec::new();
    let mut total_goods = 0usize;
    let mut total_levels = 0usize;
    for guid in &trader_guids {
        let selection = controller.select_trader(*guid).unwrap();
        total_goods += selection.goods_count;
        total_levels += controller
            .state()
            .current_trader
            .as_ref()
            .unwrap()
            .levels
            .len();
        original_grids.push((*guid, controller.state().goods.clone()));
    }
    assert_eq!(total_goods, 74);
    assert_eq!(total_levels, 31);
    for (guid, grid) in &original_grids {
        controller.select_trader(*guid).unwrap();
        let expected_groups = grid
            .slots
            .iter()
            .flatten()
            .map(|entry| entry.unlock)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let saved = controller.save_trade_trader(None).unwrap();
        assert_eq!(saved.groups, expected_groups, "trader {guid}");
        assert_eq!(saved.goods, grid.len(), "trader {guid}");
    }
    // SAVEDOCKLANDS on unchanged state preserves the module/trade values and
    // the 1400000023/1400000024 trigger GUIDs.
    let trigger_before = fs::read(workspace.join(DOCKLANDS_TRIGGER_FILE)).unwrap();
    let dock_save = controller.save_docklands().unwrap();
    assert_eq!(
        dock_save.trigger_guids,
        vec![first_trader(1400000023), first_trader(1400000024)]
    );
    assert_eq!(dock_save.module_nodes_written, 0);
    assert_eq!(dock_save.upgrade_nodes_written, 0);
    assert_eq!(dock_save.cost_rows, 6);
    assert_eq!(
        dock_save.trigger_cache_path,
        editor_files.join("_tTriggers").join("601470.xml")
    );
    assert!(dock_save.trigger_cache_path.is_file());
    assert_ne!(
        fs::read(workspace.join(DOCKLANDS_TRIGGER_FILE)).unwrap(),
        trigger_before
    );

    // Reload and compare every trader's grid.
    controller.refresh().unwrap();
    assert_eq!(controller.state().traders.len(), 8);
    assert_eq!(controller.state().triggers.len(), 37);
    assert_eq!(controller.state().transfer_time_text, "20:00");
    for (guid, expected) in &original_grids {
        let selection = controller.select_trader(*guid).unwrap();
        assert_eq!(selection.goods_count, expected.len());
        assert_eq!(
            &controller.state().goods,
            expected,
            "trader {guid} grid changed across save/reload"
        );
    }
    // Comments from the saved file: the shipped 131849 trigger is AlwaysTrue,
    // 131850 is ExportedGoodAmount 180; known good names come from TEXTFORID.
    let saved_trade_xml = read_text(&workspace.join(TRADE_CONTRACT_FILE));
    assert!(saved_trade_xml.contains("<!--AlwaysTrue-->"));
    assert!(saved_trade_xml.contains("<!--ExportedGoodAmount-->"));
    assert!(saved_trade_xml.contains("<!--Amount: 180-->"));
    assert!(saved_trade_xml.contains("<!--Potatoes-->"));
    // All files stay well-formed.
    parse_file(&workspace.join(TRADE_CONTRACT_FILE));
    parse_file(&workspace.join(DOCKLAND_MAIN_FILE));
    parse_file(&workspace.join(DOCKLANDS_TRIGGER_FILE));

    // Bonus mode: 9 traders, 80 goods, custom texts overlaid from the data tree.
    controller.set_bonus_mode(true).unwrap();
    assert_eq!(controller.state().traders.len(), 9);
    let bonus_guids: Vec<Guid> = controller
        .state()
        .traders
        .iter()
        .map(|row| row.guid)
        .collect();
    let mut bonus_goods = 0usize;
    for guid in &bonus_guids {
        bonus_goods += controller.select_trader(*guid).unwrap().goods_count;
    }
    assert_eq!(bonus_goods, 80);
    let bonus_row = controller
        .state()
        .traders
        .iter()
        .find(|row| row.guid == first_trader(1_610_000_000))
        .expect("bonus trader 1610000000");
    assert_eq!(bonus_row.name, "Pogobuckels Kramladen");
    assert_eq!(
        bonus_row.desc_text,
        "Alles für den modernen Großstadtmenschen."
    );

    // Originals are read-only inputs and are byte-identical afterwards.
    assert_eq!(
        fs::read(source.join(TRADE_CONTRACT_FILE)).unwrap(),
        source_trade_before
    );
    assert_eq!(
        fs::read(source.join(DOCKLAND_MAIN_FILE)).unwrap(),
        source_main_before
    );
    assert_eq!(
        fs::read(source.join(DOCKLANDS_TRIGGER_FILE)).unwrap(),
        source_trigger_before
    );
    assert!(
        !app.join("Temp").join("Docklands").exists(),
        "real Temp must not be written"
    );
}
