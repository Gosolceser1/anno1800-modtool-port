use super::*;

// ---------------------------------------------------------------------------
// MODTRIGGERFROMFILE (reading trigger state) and fixes
// ---------------------------------------------------------------------------

#[test]
fn trigger_file_round_trips_every_mode_including_fixed_unlocked_path() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut registry = GuidRegistry::new();
    let names = names_for(&[(118_940, "Research Institute")]);

    // Objects: both targets and amounts round-trip.
    let mut objects = TriggerState::new(TriggerMode::Objects);
    objects.unhide_object = target(Some(1_010_052), Some(2));
    objects.unlock_object = target(Some(1_010_115), Some(3));
    let path = temp.path().join("objects.xml");
    create_trigger_file(
        &path,
        &mut registry,
        g(118_940),
        &objects,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create objects file");
    let read = read_trigger_state_file(&path).expect("read objects file");
    assert_eq!(read.template.as_deref(), Some("ConditionEvent"));
    assert_eq!(read.explicit_template.as_deref(), Some("ConditionEvent"));
    assert_eq!(read.condition_count, 2);
    assert_eq!(read.trigger_guid, Some(g(1_400_000_000)));
    assert_eq!(read.trigger_guids.len(), 2);
    assert_eq!(read.update.expect("objects update").into_state(), objects);

    // Population: both targets and amounts round-trip.
    let mut population = TriggerState::new(TriggerMode::Population);
    population.unhide_population = target(Some(15_000_002), Some(50));
    population.unlock_population = target(Some(15_000_002), Some(750));
    let path = temp.path().join("population.xml");
    create_trigger_file(
        &path,
        &mut registry,
        g(601_470),
        &population,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create population file");
    let read = read_trigger_state_file(&path).expect("read population file");
    assert_eq!(read.template.as_deref(), Some("ConditionPlayerCounter"));
    assert_eq!(read.condition_count, 2);
    assert_eq!(
        read.update.expect("population update").into_state(),
        population
    );

    // Unlock: the 5.5 reader looked for ConditionEvent/UnlockNeeded and lost
    // the targets. The port reads ConditionUnlocked/UnlockNeeded.
    let mut unlock = TriggerState::new(TriggerMode::Unlock);
    unlock.unhide_object = target(Some(1_010_520), None);
    unlock.unlock_object = target(Some(1_010_521), None);
    let path = temp.path().join("unlock.xml");
    create_trigger_file(
        &path,
        &mut registry,
        g(118_940),
        &unlock,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create unlock file");
    let xml_text = fs::read_to_string(&path).expect("read unlock file");
    assert!(
        xml_text.starts_with("<ModOps>\r\n  <ModOp "),
        "BeautifyXML layout"
    );
    let xml_text = compact(&xml_text);
    assert!(xml_text.contains("<ConditionUnlocked><UnlockNeeded>1010520</UnlockNeeded>"));
    assert!(xml_text.contains("<ConditionUnlocked><UnlockNeeded>1010521</UnlockNeeded>"));
    assert!(!xml_text.contains("<ConditionEvent><UnlockNeeded>"));
    let read = read_trigger_state_file(&path).expect("read unlock file");
    assert_eq!(read.template.as_deref(), Some("ConditionUnlocked"));
    assert_eq!(read.condition_count, 2);
    assert_eq!(read.update.expect("unlock update").into_state(), unlock);

    // Always true: one condition, mode only.
    let always = TriggerState::new(TriggerMode::AlwaysTrue);
    let path = temp.path().join("always.xml");
    create_trigger_file(
        &path,
        &mut registry,
        g(118_940),
        &always,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create always-true file");
    let read = read_trigger_state_file(&path).expect("read always-true file");
    assert_eq!(read.template.as_deref(), Some("ConditionAlwaysTrue"));
    assert_eq!(read.condition_count, 1);
    assert_eq!(read.update.expect("always update").into_state(), always);
}

#[test]
fn trigger_state_reader_accepts_legacy_unlocked_path_and_prefers_canonical() {
    let legacy = r#"
<Asset>
  <Template>Trigger</Template>
  <Values><Trigger><TriggerCondition>
    <Template>ConditionUnlocked</Template>
    <Values>
      <Condition/>
      <ConditionEvent><UnlockNeeded>1010520</UnlockNeeded></ConditionEvent>
    </Values>
  </TriggerCondition></Trigger></Values>
</Asset>
"#;
    let read = read_trigger_state(legacy).expect("legacy path still readable");
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::Unlock);
    assert_eq!(state.unhide_object.guid, Some(g(1_010_520)));

    // If both paths exist, the canonical ConditionUnlocked value wins.
    let both = r#"
<Asset>
  <Template>Trigger</Template>
  <Values><Trigger><TriggerCondition>
    <Template>ConditionUnlocked</Template>
    <Values>
      <Condition/>
      <ConditionUnlocked><UnlockNeeded>1010520</UnlockNeeded></ConditionUnlocked>
      <ConditionEvent><UnlockNeeded>999999</UnlockNeeded></ConditionEvent>
    </Values>
  </TriggerCondition></Trigger></Values>
</Asset>
"#;
    let read = read_trigger_state(both).expect("canonical path readable");
    let state = read.update.expect("update").into_state();
    assert_eq!(state.unhide_object.guid, Some(g(1_010_520)));
}

#[test]
fn trigger_state_reader_infers_implicit_always_true_and_no_ops_on_unknown() {
    // Retail auto-create form: no <Template> child, only the descriptor.
    let implicit = r#"
<Asset>
  <Template>Trigger</Template>
  <Values>
    <Trigger>
      <TriggerCondition>
        <IsBaseAutoCreateAsset>1</IsBaseAutoCreateAsset>
        <Values>
          <Condition/>
          <ConditionAlwaysTrue/>
        </Values>
      </TriggerCondition>
    </Trigger>
  </Values>
</Asset>
"#;
    let read = read_trigger_state(implicit).expect("implicit always true");
    assert_eq!(read.template.as_deref(), Some("ConditionAlwaysTrue"));
    assert_eq!(read.explicit_template, None);
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::AlwaysTrue);

    let unknown = r#"
<Asset>
  <Template>Trigger</Template>
  <Values>
    <Trigger>
      <TriggerCondition>
        <Template>ConditionIsDLCActive</Template>
        <Values><Condition/><ConditionIsDLCActive><DLC>10</DLC></ConditionIsDLCActive></Values>
      </TriggerCondition>
    </Trigger>
  </Values>
</Asset>
"#;
    let read = read_trigger_state(unknown).expect("unknown template is a no-op");
    assert_eq!(read.template.as_deref(), Some("ConditionIsDLCActive"));
    assert_eq!(
        read.explicit_template.as_deref(),
        Some("ConditionIsDLCActive")
    );
    assert!(read.update.is_none());

    let no_condition = "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID='130248'><Asset><Template>Trigger</Template></Asset></ModOp>\n</ModOps>";
    let read = read_trigger_state(no_condition).expect("no condition is a no-op");
    assert_eq!(read.template, None);
    assert_eq!(read.condition_count, 0);
    assert!(read.update.is_none());
}

#[test]
fn single_condition_event_and_partial_values_follow_the_legacy_assignments() {
    let single_condition = r#"
<Asset>
  <Template>Trigger</Template>
  <Values>
    <Trigger>
      <TriggerCondition>
        <Template>ConditionEvent</Template>
        <Values>
          <Condition/>
          <ConditionEvent>
            <ConditionEvent>ObjectBuilt</ConditionEvent>
            <ContextAsset>1010052</ContextAsset>
            <EventCount>4</EventCount>
          </ConditionEvent>
          <ConditionPropsNegatable/>
        </Values>
      </TriggerCondition>
    </Trigger>
  </Values>
</Asset>
"#;
    let read = read_trigger_state(single_condition).expect("single event condition");
    let update = read.update.expect("update");
    assert_eq!(update.mode, Some(TriggerMode::Objects));
    assert_eq!(update.unhide_object.guid, Some(g(1_010_052)));
    assert_eq!(update.unhide_object.amount, Some(4));
    assert!(update.unlock_object.is_empty());
    let state = update.into_state();
    assert_eq!(state.mode, TriggerMode::Objects);
    assert_eq!(state.unlock_object, TriggerTarget::EMPTY);

    // Only the fields present in the file are assigned: a missing EventCount
    // must not clear an existing amount.
    let partial = r#"
<Asset><Values><Trigger><TriggerCondition>
  <Template>ConditionEvent</Template>
  <Values><Condition/><ConditionEvent><ContextAsset>1010052</ContextAsset></ConditionEvent></Values>
</TriggerCondition></Trigger></Values></Asset>
"#;
    let read = read_trigger_state(partial).expect("partial event");
    let mut state = TriggerState::new(TriggerMode::AlwaysTrue);
    state.unhide_object = target(Some(1), Some(77));
    read.apply_to(&mut state);
    assert_eq!(state.mode, TriggerMode::Objects);
    assert_eq!(state.unhide_object.guid, Some(g(1_010_052)));
    assert_eq!(
        state.unhide_object.amount,
        Some(77),
        "missing EventCount must not clear the amount"
    );
    assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
}

#[test]
fn malformed_trigger_inputs_return_structured_errors() {
    assert!(matches!(
        read_trigger_state("<Asset><Template>Trigger</Template>"),
        Err(TriggerError::MalformedXml { .. })
    ));
    assert!(matches!(
        read_trigger_state(r#"<!DOCTYPE x [<!ENTITY e "boom">]><Asset/>"#),
        Err(TriggerError::Xml { .. })
    ));
    let bad_amount = r#"
<Asset><Values><Trigger><TriggerCondition>
  <Template>ConditionPlayerCounter</Template>
  <Values><Condition/><ConditionPlayerCounter><Context>15000000</Context><CounterAmount>many</CounterAmount></ConditionPlayerCounter></Values>
</TriggerCondition></Trigger></Values></Asset>
"#;
    match read_trigger_state(bad_amount) {
        Err(TriggerError::InvalidValue { field, value }) => {
            assert_eq!(field, "CounterAmount");
            assert_eq!(value, "many");
        }
        other => panic!("expected InvalidValue, got {other:?}"),
    }
    let bad_guid = r#"
<Asset><Values><Trigger><TriggerCondition>
  <Template>ConditionEvent</Template>
  <Values><Condition/><ConditionEvent><ContextAsset>not-a-guid</ContextAsset></ConditionEvent></Values>
</TriggerCondition></Trigger></Values></Asset>
"#;
    assert!(matches!(
        read_trigger_state(bad_guid),
        Err(TriggerError::InvalidValue { .. })
    ));
    let missing = std::env::temp_dir().join("modtool-triggers-definitely-missing.xml");
    assert!(matches!(
        read_trigger_state_file(&missing),
        Err(TriggerError::Read { .. })
    ));
}

#[test]
fn trigger_state_reader_normalizes_legacy_declaration_for_utf8_text() {
    let text = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<Asset><Values><Trigger><TriggerCondition><Template>ConditionAlwaysTrue</Template></TriggerCondition></Trigger></Values></Asset>";
    let read = read_trigger_state(text).expect("declared legacy encoding on UTF-8 text");
    assert_eq!(
        read.update.expect("update").into_state().mode,
        TriggerMode::AlwaysTrue
    );
}
