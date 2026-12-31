use super::*;

#[test]
fn war_airship_template_values_are_merged() {
    let fixture = Fixture::new();
    fs::write(
        &fixture.assets,
        r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList>
  <Groups>
    <Group>
      <Name>TestAssets</Name>
      <Assets>
        <Asset>
          <Template>WarAirShip</Template>
          <Values>
            <Standard><GUID>1054</GUID><Name>Airship</Name></Standard>
            <Walking><ForwardSpeed>15</ForwardSpeed></Walking>
            <ItemContainer><SlotCount>1</SlotCount></ItemContainer>
          </Values>
        </Asset>
      </Assets>
    </Group>
  </Groups>
</AssetList>
"#,
    )
    .unwrap();
    fs::write(
        &fixture.templates,
        r#"<?xml version="1.0" encoding="utf-8"?>
<Templates>
  <Group>
    <Name>TestTemplates</Name>
    <Template>
      <Name>WarAirShip</Name>
      <Properties>
        <Standard><Version>main</Version></Standard>
        <Walking>
          <SpecialMovementType>AirConstantHeight</SpecialMovementType>
          <PathPlannerLayer>Air</PathPlannerLayer>
        </Walking>
        <ItemContainer><SocketCount>2</SocketCount></ItemContainer>
      </Properties>
    </Template>
  </Group>
</Templates>
"#,
    )
    .unwrap();
    let options = fixture.options(&["WarAirShip"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.merged_template_assets, 1);
    let file = xml_files_in(&fixture.out())
        .into_iter()
        .find(|name| name.starts_with("1054 "))
        .expect("1054 file");
    let document = parse_path(&fixture.out().join(&file));
    let (_, values) = asset_values(&document);
    assert_eq!(
        text_at(&document, values, &["Walking", "SpecialMovementType"]).as_deref(),
        Some("AirConstantHeight")
    );
    assert_eq!(
        text_at(&document, values, &["Walking", "PathPlannerLayer"]).as_deref(),
        Some("Air")
    );
    assert_eq!(
        text_at(&document, values, &["Walking", "ForwardSpeed"]).as_deref(),
        Some("15")
    );
    assert_eq!(
        text_at(&document, values, &["ItemContainer", "SocketCount"]).as_deref(),
        Some("2")
    );
    assert_eq!(
        text_at(&document, values, &["ItemContainer", "SlotCount"]).as_deref(),
        Some("1")
    );
}
