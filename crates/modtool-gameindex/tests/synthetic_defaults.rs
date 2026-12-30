//! Synthetic templates/properties defaults, DefaultContainerValues,
//! InheritedIndex, empty-value rules and TextOverride/name resolution.

use modtool_core::asset_xml::Document;
use modtool_gameindex::{
    AssetDatabase, PropertyDefaults, TemplateCatalog, TextCatalog, TextIdSource,
    resolve_building_category, resolve_effective_text,
};

const TEMPLATES: &str = r#"<Templates>
  <Group><Name>G</Name><Group><Name>Boxes</Name>
    <Template><Name>Box</Name><Properties>
      <Building><BuildingCategoryName>7</BuildingCategoryName></Building>
      <Text><TextOverride>0</TextOverride></Text>
      <Box>
        <Colour>Blue</Colour>
        <Nested><A>5</A></Nested>
        <Items><Item><X>7</X></Item></Items>
      </Box>
      <Cost><Costs><Item><Ingredient>9</Ingredient></Item></Costs></Cost>
    </Properties></Template>
    <Template><Name>Plain</Name><Properties><Box><Colour>Green</Colour></Box></Properties></Template>
    <Template><Name>NoProps</Name></Template>
  </Group></Group>
</Templates>"#;

const PROPERTIES: &str = r#"<Properties><Groups><Group><Name>Default</Name>
  <DefaultValues>
    <Standard><Version>main</Version><InfoDescription>0</InfoDescription></Standard>
    <Text><LocaText /><Localize>1</Localize><TextOverride>0</TextOverride></Text>
    <Building><BuildingCategoryName>0</BuildingCategoryName><BuildingType>Other</BuildingType></Building>
    <Box>
      <Colour>Default</Colour><Size>0</Size><Tag>default</Tag>
      <Nested><A>99</A></Nested>
      <Items><Item><X>0</X></Item></Items>
    </Box>
    <Cost><Costs><Item><Ingredient>1</Ingredient></Item></Costs><ItemsPerCost>1</ItemsPerCost></Cost>
  </DefaultValues>
  <DefaultContainerValues>
    <Box><Nested><B>4</B></Nested><Items><X>0</X></Items></Box>
    <Cost><Costs><Ingredient>0</Ingredient></Costs></Cost>
  </DefaultContainerValues>
</Group></Groups></Properties>"#;

const MAIN: &str = r#"<AssetList><Groups><Group><Assets>
  <Asset><Template>Box</Template><Values>
    <Standard><GUID>500</GUID><Name>Maker 500</Name></Standard>
    <Text><LocaText><English><Text>Maker Inline</Text></English></LocaText></Text>
    <Building><AssociatedRegions>R</AssociatedRegions></Building>
    <Box>
      <Items>
        <Item><VectorElement><InheritedIndex>0</InheritedIndex><InheritanceMapV2><Entry><TemplateName>Box</TemplateName><Index>0</Index></Entry></InheritanceMapV2></VectorElement><X>8</X></Item>
        <Item><X>3</X></Item>
      </Items>
      <Nested><A>1</A></Nested>
    </Box>
    <Cost><Costs><Item><VectorElement><InheritedIndex>0</InheritedIndex></VectorElement><Amount>20</Amount></Item></Costs></Cost>
  </Values></Asset>
  <Asset><BaseAssetGUID>500</BaseAssetGUID><Values>
    <Standard><GUID>501</GUID><Name>Maker 501</Name></Standard>
    <Text><TextOverride>600</TextOverride></Text>
    <Box><Items /><Tag /></Box>
  </Values></Asset>
  <Asset><Template>Plain</Template><Values>
    <Standard><GUID>503</GUID><Name>Maker 503</Name></Standard>
  </Values></Asset>
  <Asset><Template>NoProps</Template><Values>
    <Standard><GUID>504</GUID><Name>NoProps asset</Name></Standard>
    <Box><Colour>Red</Colour></Box>
  </Values></Asset>
</Assets></Group></Groups></AssetList>"#;

const TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>500</GUID><Text>Text 500</Text></Text>
  <Text><GUID>501</GUID><Text>Text 501</Text></Text>
  <Text><GUID>600</GUID><Text>Override 600</Text></Text>
  <Text><GUID>504</GUID><Text>Text 504</Text></Text>
  <Text><GUID>7</GUID><Text>Category Seven</Text></Text>
</Texts></TextExport>"#;

fn database() -> AssetDatabase {
    let main = Document::parse(MAIN).unwrap();
    let templates = Document::parse(TEMPLATES).unwrap();
    let properties = Document::parse(PROPERTIES).unwrap();
    AssetDatabase::from_documents(main, &templates, &properties).unwrap()
}

#[test]
fn template_and_property_catalogues() {
    let templates = TemplateCatalog::parse(TEMPLATES.as_bytes()).unwrap();
    assert_eq!(templates.len(), 3);
    assert!(templates.contains("Box"));
    assert_eq!(templates.with_properties, 2);
    assert_eq!(templates.with_building_category_name, 1);
    assert_eq!(templates.without_properties, vec!["NoProps".to_owned()]);
    assert_eq!(templates.group_path("Box").unwrap(), &["G", "Boxes"]);
    assert_eq!(templates.building_category_name("Box"), Some("7"));
    assert_eq!(templates.building_category_name("Plain"), None);
    assert_eq!(templates.duplicate_names, Vec::<String>::new());

    let defaults = PropertyDefaults::parse(PROPERTIES.as_bytes()).unwrap();
    assert_eq!(defaults.default_values_blocks, 1);
    assert_eq!(defaults.container_values_blocks, 1);
    assert_eq!(defaults.default_value_names, 5);
    // Box (Nested, Items) and Cost (Costs).
    assert_eq!(defaults.container_properties, 2);
    assert_eq!(defaults.container_root_entries, 3);
    assert_eq!(
        defaults.default_value("Box").unwrap().child_text("Colour"),
        Some("Default")
    );
    let nested = defaults.lookup_container("Box", &["Nested"]).unwrap();
    assert_eq!(nested.fields.child_text("B"), Some("4"));
    let items = defaults.lookup_container("Box", &["Items"]).unwrap();
    assert_eq!(items.fields.child_text("X"), Some("0"));
    let costs = defaults.default_item("Cost", &["Costs"]).unwrap();
    assert_eq!(costs.child_text("Ingredient"), Some("0"));
    assert!(defaults.lookup_container("Box", &["Missing"]).is_none());
}

#[test]
fn effective_values_merge_template_defaults_and_inherited_items() {
    let db = database();
    let catalog = db.catalog();
    assert_eq!(catalog.len(), 4);
    assert_eq!(catalog.stats().main.records, 4);
    assert_eq!(catalog.stats().main.template_assets, 3);
    assert_eq!(catalog.stats().main.base_assets, 1);
    assert_eq!(catalog.stats().unresolved_main_templates, 0);
    assert_eq!(catalog.stats().duplicate_main_guids, 0);

    let asset = catalog.asset("500").unwrap();
    assert_eq!(asset.template, "Box");
    assert_eq!(asset.text_override, None);
    assert_eq!(asset.building_category_name, Some(7));

    let eff = db.effective_values("500").unwrap().unwrap();
    assert_eq!(eff.value(&["Building", "BuildingCategoryName"]), Some("7"));
    assert_eq!(eff.value(&["Building", "BuildingType"]), Some("Other"));
    assert_eq!(eff.value(&["Building", "AssociatedRegions"]), Some("R"));
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Blue"));
    assert_eq!(eff.value(&["Box", "Size"]), Some("0"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some("default"));
    // Own Nested struct merged onto template/default Nested: A=1 kept, DCV B=4 added.
    assert_eq!(eff.value(&["Box", "Nested", "A"]), Some("1"));
    assert_eq!(eff.value(&["Box", "Nested", "B"]), Some("4"));
    // Template Items [X7] is the inherited list; IX0 copies item 0 then X=8.
    // The second item has no index and starts from the DCV default X=0, then X=3.
    let items = eff.items(&["Box", "Items"]);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].child_text("X"), Some("8"));
    assert_eq!(items[1].child_text("X"), Some("3"));
    // InheritanceMapV2 is authoring metadata, not part of the effective value.
    assert!(items[0].element("VectorElement").is_none());
    // Cost: template item is Ingredient 9; IX0 copies it and overlays Amount 20.
    let costs = eff.items(&["Cost", "Costs"]);
    assert_eq!(costs.len(), 1);
    assert_eq!(costs[0].child_text("Ingredient"), Some("9"));
    assert_eq!(costs[0].child_text("Amount"), Some("20"));
    assert_eq!(eff.value(&["Cost", "ItemsPerCost"]), Some("1"));
    // Inline LocaText survives as source text; runtime id is the own GUID.
    assert_eq!(
        eff.value(&["Text", "LocaText", "English", "Text"]),
        Some("Maker Inline")
    );
    assert_eq!(eff.text_override(), None);
    assert_eq!(eff.text_id(), Some(500));
    assert_eq!(
        eff.localized_name(&TextCatalog::parse(TEXTS.as_bytes()).unwrap())
            .as_deref(),
        Some("Text 500")
    );

    // --- 501: inherited asset; empty list clears, empty text clears, override wins.
    let asset = catalog.asset("501").unwrap();
    assert_eq!(asset.template, "Box");
    assert_eq!(asset.base_guid.as_deref(), Some("500"));
    assert_eq!(asset.root_guid.as_deref(), Some("500"));
    assert_eq!(asset.text_override, Some(600));
    assert_eq!(asset.building_category_name, Some(7));

    let eff = db.effective_values("501").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Blue"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some(""));
    assert_eq!(eff.value(&["Box", "Nested", "A"]), Some("1"));
    assert_eq!(
        eff.items(&["Box", "Items"]).len(),
        0,
        "empty list clears inherited list"
    );
    assert_eq!(eff.items(&["Cost", "Costs"]).len(), 1);
    assert_eq!(
        eff.value(&["Cost", "Costs", "Item", "Ingredient"]),
        Some("9")
    );
    assert_eq!(eff.text_override(), Some(600));
    assert_eq!(eff.text_id(), Some(600));
    let texts = TextCatalog::parse(TEXTS.as_bytes()).unwrap();
    let resolved = resolve_effective_text(&eff, asset.name.as_deref(), &texts);
    assert_eq!(resolved.source, TextIdSource::Override);
    assert_eq!(resolved.text_id, Some(600));
    assert_eq!(resolved.localized.as_deref(), Some("Override 600"));
    assert_eq!(resolved.display_name.as_deref(), Some("Override 600"));
    assert_eq!(resolved.maker_name.as_deref(), Some("Maker 501"));
    assert!(!resolved.text_missing);
    // The catalog-based resolution agrees with the effective-value one.
    let from_catalog = db.text_resolution("501", &texts).unwrap();
    assert_eq!(from_catalog.localized, resolved.localized);
    assert_eq!(from_catalog.source, TextIdSource::Override);

    // --- 503: Plain template; defaults fill the rest, no category, no text.
    let asset = catalog.asset("503").unwrap();
    assert_eq!(asset.template, "Plain");
    assert_eq!(asset.building_category_name, None);
    let eff = db.effective_values("503").unwrap().unwrap();
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Green"));
    assert_eq!(eff.value(&["Box", "Size"]), Some("0"));
    assert_eq!(eff.value(&["Box", "Tag"]), Some("default"));
    assert_eq!(eff.value(&["Box", "Nested", "A"]), Some("99"));
    assert_eq!(eff.value(&["Box", "Nested", "B"]), Some("4"));
    assert_eq!(eff.items(&["Box", "Items"]).len(), 1);
    assert_eq!(eff.value(&["Box", "Items", "Item", "X"]), Some("0"));
    assert_eq!(eff.text_id(), Some(503));
    let r = resolve_effective_text(&eff, asset.name.as_deref(), &texts);
    assert!(r.text_missing);
    assert_eq!(r.localized, None);
    assert_eq!(r.display_name.as_deref(), Some("Maker 503"));

    // --- 504: template without Properties; own Values over DefaultValues.
    let asset = catalog.asset("504").unwrap();
    assert_eq!(asset.template, "NoProps");
    assert_eq!(asset.building_category_name, None);
    let eff = db.effective_values("504").unwrap().unwrap();
    assert_eq!(eff.value(&["Standard", "Version"]), Some("main"));
    assert_eq!(eff.value(&["Standard", "GUID"]), Some("504"));
    assert_eq!(eff.value(&["Standard", "Name"]), Some("NoProps asset"));
    assert_eq!(eff.value(&["Box", "Colour"]), Some("Red"));
    assert_eq!(eff.value(&["Box", "Size"]), Some("0"));
    assert_eq!(eff.value(&["Box", "Nested", "A"]), Some("99"));
    assert_eq!(eff.value(&["Box", "Nested", "B"]), Some("4"));
    assert_eq!(eff.items(&["Box", "Items"]).len(), 1);
    assert_eq!(eff.text_id(), Some(504));
    assert_eq!(eff.localized_name(&texts).as_deref(), Some("Text 504"));
    let r = resolve_effective_text(&eff, asset.name.as_deref(), &texts);
    assert_eq!(r.source, TextIdSource::OwnGuid);
    assert_eq!(r.localized.as_deref(), Some("Text 504"));

    // Category labels are text ids.
    let category = resolve_building_category(catalog.asset("500").unwrap(), &texts).unwrap();
    assert_eq!(category.id, 7);
    assert_eq!(category.label.as_deref(), Some("Category Seven"));
    assert_eq!(eff.building_category_label(&texts), None);
    assert_eq!(
        db.effective_values("500")
            .unwrap()
            .unwrap()
            .building_category_label(&texts)
            .as_deref(),
        Some("Category Seven")
    );
    assert!(db.effective_values("does-not-exist").unwrap().is_none());
}

#[test]
fn text_catalog_reports_duplicates_and_keeps_first() {
    let xml = r#"<TextExport><Texts>
      <Text><GUID>1</GUID><Text>First</Text></Text>
      <Text><GUID>1</GUID><Text>Second</Text></Text>
      <Text><GUID>oops</GUID><Text>Bad</Text></Text>
      <Text><GUID>2</GUID></Text>
    </Texts></TextExport>"#;
    let texts = TextCatalog::parse(xml.as_bytes()).unwrap();
    assert_eq!(texts.len(), 1);
    assert_eq!(texts.get(1), Some("First"));
    assert_eq!(texts.duplicate_guids, vec![1]);
    // One non-numeric GUID and one entry without a Text value.
    assert_eq!(texts.malformed_entries, 2);
}
