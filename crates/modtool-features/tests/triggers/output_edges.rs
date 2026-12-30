use super::*;

#[test]
fn missing_targets_fall_back_to_always_true_and_are_flagged() {
    let names = names_for(&[(118_940, "Research Institute")]);
    let mut registry = GuidRegistry::new();
    // Objects mode with no unlock target: the unlock half becomes AlwaysTrue,
    // logged at the unlock position, while the unhide half stays an event.
    let mut state = TriggerState::new(TriggerMode::Objects);
    state.unhide_object = target(Some(1_010_052), Some(3));
    let generation = generate_triggers(
        &mut registry,
        g(118_940),
        &state,
        &options(None, None),
        &names,
    )
    .expect("generate");
    assert_eq!(generation.triggers.len(), 2);
    assert_eq!(generation.triggers[0].kind, TriggerOutputKind::Event);
    assert!(!generation.triggers[0].fallback);
    assert_eq!(generation.triggers[1].kind, TriggerOutputKind::AlwaysTrue);
    assert!(generation.triggers[1].fallback);
    assert_eq!(generation.triggers[1].role, TriggerRole::Unlock);
    assert_eq!(
        generation.collector,
        "1400000000 (trigger unhide);1400000001 (trigger unlock);"
    );
    // The fallback fragment is exactly OUTPUTTRIGGERTRUE for the asset.
    assert_eq!(
        generation.triggers[1].xml,
        render_trigger_fragment(
            &TriggerFragment::AlwaysTrue,
            g(118_940),
            g(1_400_000_001),
            &options(None, None),
            &names
        )
    );

    // Guid 0 and empty amount behave like the legacy numeric comparisons.
    let mut zero_state = TriggerState::new(TriggerMode::Population);
    zero_state.unhide_population = TriggerTarget {
        guid: Some(g(0)),
        amount: None,
    };
    zero_state.unlock_population = target(Some(15_000_000), Some(0));
    let generation = generate_triggers(
        &mut registry,
        g(118_940),
        &zero_state,
        &options(None, None),
        &names,
    )
    .expect("generate");
    assert!(generation.triggers[0].fallback);
    assert_eq!(generation.triggers[0].kind, TriggerOutputKind::AlwaysTrue);
    assert!(!generation.triggers[1].fallback);
    assert!(
        generation.triggers[1]
            .xml
            .contains("<CounterAmount>1</CounterAmount>")
    );
    assert_eq!(
        generation.triggers[1]
            .target
            .expect("effective target")
            .resolved_amount(),
        1
    );
}

#[test]
fn always_true_mode_emits_one_trigger_logged_as_unlock() {
    let mut registry = GuidRegistry::new();
    let state = TriggerState::new(TriggerMode::AlwaysTrue);
    let generation = generate_triggers(
        &mut registry,
        g(118_940),
        &state,
        &options(None, None),
        &TriggerNames::new(),
    )
    .expect("generate");
    assert_eq!(generation.triggers.len(), 1);
    let trigger = &generation.triggers[0];
    assert_eq!(trigger.guid, g(1_400_000_000));
    assert_eq!(trigger.role, TriggerRole::Unlock);
    assert_eq!(trigger.kind, TriggerOutputKind::AlwaysTrue);
    assert!(!trigger.fallback);
    assert_eq!(generation.collector, "1400000000 (trigger unlock);");
}

#[test]
fn trigger_names_follow_text_for_id_semantics_and_sanitize_comments() {
    let mut names = TriggerNames::new();
    names.insert(g(41), "Bad -- Name-");
    names.insert(g(42), "A &amp; B");
    assert_eq!(names.text_for_id("41"), "Bad -- Name-");
    assert_eq!(names.text_for_id("42"), "A & B");
    assert_eq!(names.text_for_id("99"), "99");
    assert_eq!(names.text_for_id("0"), "");
    assert!(names.text_for(g(41)).starts_with("Bad"));
    assert_eq!(names.len(), 2);
    assert!(!names.is_empty());

    // XML comments must stay well-formed even for hostile names.
    let rendered = render_trigger_fragment(
        &TriggerFragment::Object {
            role: TriggerRole::Unhide,
            target: target(Some(41), Some(1)),
        },
        g(42),
        g(1_400_000_009),
        &options(None, None),
        &names,
    );
    assert!(rendered.contains("<!-- Bad - Name -->"), "{rendered}");
    assert!(rendered.contains("<!-- A & B -->"), "{rendered}");
    let document = Document::parse(&wrap_asset(&strip_modop(&rendered))).expect("parse sanitized");
    assert!(document.is_well_formed());
    let parsed = ModOpsDocument::parse(&format!("<ModOps>\n{}\n</ModOps>\n", rendered.trim_end()))
        .expect("parse sanitized modops");
    assert!(
        parsed.is_valid(),
        "{}",
        modtool_mods::summarize_issues(parsed.issues())
    );
}

/// Strip the enclosing `<ModOp …>` / `</ModOp>` of a rendered fragment so it
/// can be wrapped as a standalone `<Asset>` for DOM assertions.
fn strip_modop(fragment: &str) -> String {
    let body = fragment
        .strip_prefix("<ModOp Type=\"addnextSibling\" GUID='130248'>\n")
        .expect("fragment start")
        .strip_suffix("</ModOp>\n")
        .expect("fragment end");
    body.to_owned()
}

#[test]
fn output_omits_zero_passive_and_chain_guids() {
    let names = TriggerNames::new();
    // Int($G_PASSIVEGUID) > 0 / Int($CHAINGUID) > 0: Guid 0 is treated as unset.
    let zero_options = TriggerOutputOptions {
        anchor_guid: g(130_248),
        passive_guid: Some(g(0)),
        chain_guid: Some(g(0)),
    };
    let rendered = render_trigger_fragment(
        &TriggerFragment::AlwaysTrue,
        g(118_940),
        g(1_400_000_001),
        &zero_options,
        &names,
    );
    assert!(!rendered.contains("Passive trade list"));
    assert!(!rendered.contains("Production Chain"));
    assert!(rendered.contains("<AdditionalParticipants>"));
    // One outer Item for the TriggerAction plus the unhide and unlock targets.
    assert_eq!(rendered.matches("<Item>").count(), 3);
    assert_eq!(rendered.matches("<Item>\n<Asset>").count(), 2);

    // Custom anchor is reflected in the ModOp attribute.
    let custom = TriggerOutputOptions {
        anchor_guid: g(123_456),
        passive_guid: None,
        chain_guid: None,
    };
    let rendered = render_trigger_fragment(
        &TriggerFragment::AlwaysTrue,
        g(118_940),
        g(1_400_000_001),
        &custom,
        &names,
    );
    assert!(rendered.starts_with("<ModOp Type=\"addnextSibling\" GUID='123456'>\n"));
}
