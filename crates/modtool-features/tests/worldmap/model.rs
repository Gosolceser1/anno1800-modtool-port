use super::*;

// ---------------------------------------------------------------------------
// Model / REFRESHCONNECTS / GETSPLINESNUM
// ---------------------------------------------------------------------------

const MODEL_XML: &str = r#"<Content>
  <DummyRoot>
    <Groups>
      <i><Name>180023</Name><Dummies><i><Name>180023_0</Name><Position><x>-0.795442</x><y>-0.249013</y><z>-0.343082</z></Position></i></Dummies><Id>95</Id></i>
      <i><Name>180025</Name><Dummies><i><Name>180025_0</Name><Position><x>16.128237</x><y>-0.123510</y><z>10.544896</z></Position></i></Dummies><Id>93</Id></i>
      <i><Name>800384</Name><Dummies><i><Name>800384_0</Name><Position><x>17.191269</x><y>-0.101748</y><z>-15.118542</z></Position></i></Dummies><Id>94</Id></i>
      <i><Name>1999807000</Name><Dummies><i><Name>1999807000_0</Name><Position><x>1.000000</x><y>-0.181641</y><z>2.000000</z></Position></i></Dummies><Id>99</Id></i>
    </Groups>
    <Dummies></Dummies>
    <Id>2</Id>
  </DummyRoot>
  <IdCounter>216</IdCounter>
  <SplineData>
    <k>180023_180025</k>
    <v><Name>180023_180025</Name><ControlPoints><i><x>0</x><y>-0.181641</y><z>0</z></i></ControlPoints><ApproximationPoints><i><x>0.000000</x><y>-0.181641</y><z>0.000000</z></i><i><x>1.000000</x><y>-0.181641</y><z>1.000000</z></i></ApproximationPoints><ApproximationMapping>CDATA[010203]</ApproximationMapping><Id>1</Id></v>
    <k>180023_800384</k>
    <v><Name>180023_800384</Name><ControlPoints><i><x>0</x><y>-0.181641</y><z>0</z></i></ControlPoints><ApproximationPoints><i><x>0.000000</x><y>-0.181641</y><z>0.000000</z></i></ApproximationPoints><Id>2</Id></v>
    <k>180025_180023</k>
    <v><Name>180025_180023</Name><ControlPoints></ControlPoints><ApproximationPoints></ApproximationPoints><Id>3</Id></v>
    <k>800384_1999807000</k>
  </SplineData>
</Content>
"#;

#[test]
fn named_and_other_sessions_match_refreshconnects() {
    let document = Document::parse(MODEL_XML).expect("parse model");
    let mut names = NameTable::new();
    names.insert("180023", "Old World");
    names.insert("180025", "New World");
    names.insert("1999807000", "My Colony");
    // 800384 has no name -> "other".
    let model = build_world_map_model(&document, &names).expect("model");
    assert_eq!(model.sessions.len(), 4);
    let old = model
        .sessions
        .iter()
        .find(|row| row.guid == "180023")
        .unwrap();
    assert_eq!(old.raw_name, "180023_0");
    assert_eq!(old.display_name, "Old World");
    assert!(old.known && !old.custom);
    let other = model
        .sessions
        .iter()
        .find(|row| row.guid == "800384")
        .unwrap();
    assert_eq!(other.display_name, "800384");
    assert!(!other.known && !other.custom);
    let custom = model
        .sessions
        .iter()
        .find(|row| row.guid == "1999807000")
        .unwrap();
    assert!(custom.known && custom.custom);
    assert_eq!(model.splines.len(), 4);

    let options = ConnectOptions {
        show_other: true,
        show_all: true,
        auto_reverse: false,
        selected_session: None,
    };
    let rows = refresh_connects(&model, &options);
    assert_eq!(rows.len(), 4);
    let ok = rows
        .iter()
        .find(|row| row.spline_name == "180023_180025")
        .unwrap();
    assert_eq!(ok.from_name, "Old World");
    assert_eq!(ok.to_name, "New World");

    // Without `show_other`, a row needs both names.
    let rows = refresh_connects(
        &model,
        &ConnectOptions {
            show_other: false,
            show_all: true,
            ..ConnectOptions::default()
        },
    );
    let names_list: Vec<_> = rows.iter().map(|row| row.spline_name.as_str()).collect();
    assert_eq!(
        names_list,
        vec!["180023_180025", "180025_180023"],
        "800384 pairs are hidden as 'other' unless Show other is checked"
    );

    // Session filter: auto-reverse keeps routes starting at the selection;
    // otherwise routes touching it in either direction remain. No selection
    // filters everything out unless show_all is set.
    let filter = |options: ConnectOptions| {
        refresh_connects(&model, &options)
            .into_iter()
            .map(|row| row.spline_name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        filter(ConnectOptions {
            show_other: true,
            selected_session: Some("180023".to_owned()),
            auto_reverse: true,
            ..ConnectOptions::default()
        }),
        vec!["180023_180025".to_owned(), "180023_800384".to_owned()]
    );
    assert_eq!(
        filter(ConnectOptions {
            show_other: true,
            selected_session: Some("180023".to_owned()),
            auto_reverse: false,
            ..ConnectOptions::default()
        }),
        vec![
            "180023_180025".to_owned(),
            "180023_800384".to_owned(),
            "180025_180023".to_owned()
        ]
    );
    assert!(filter(ConnectOptions::default()).is_empty());
    assert_eq!(
        filter(ConnectOptions {
            show_other: true,
            show_all: true,
            ..ConnectOptions::default()
        })
        .len(),
        4
    );
}
