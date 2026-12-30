use super::*;

// ---------------------------------------------------------------------------
// HANDLETRIGGERRADIO / CHECKTRIGGERRADIO state logic
// ---------------------------------------------------------------------------

#[test]
fn radio_layouts_match_handletriggerradio_for_all_four_modes() {
    use TriggerRadioControl::{
        Label1, Label2, UnhideObjectAmount, UnhideObjectButton, UnhidePopulationAmount,
        UnhidePopulationButton, UnlockObjectAmount, UnlockObjectButton, UnlockPopulationAmount,
        UnlockPopulationButton,
    };
    const ALL: [TriggerRadioControl; 10] = [
        Label1,
        Label2,
        UnhideObjectButton,
        UnlockObjectButton,
        UnhideObjectAmount,
        UnlockObjectAmount,
        UnhidePopulationButton,
        UnlockPopulationButton,
        UnhidePopulationAmount,
        UnlockPopulationAmount,
    ];

    let always = handle_trigger_radio(TriggerMode::AlwaysTrue);
    assert_eq!(always.checked, TriggerMode::AlwaysTrue);
    assert_eq!(always.updates.len(), 10);
    assert!(
        always.updates.iter().all(|update| update.visible.is_none()),
        "AlwaysTrue never changes visibility"
    );
    for control in ALL {
        assert_eq!(
            always.state_of(control),
            (false, true),
            "AlwaysTrue disables {control:?}"
        );
    }

    let objects = handle_trigger_radio(TriggerMode::Objects);
    assert_eq!(objects.checked, TriggerMode::Objects);
    assert_eq!(objects.updates.len(), 10);
    assert_eq!(objects.state_of(Label1), (true, true));
    assert_eq!(objects.state_of(Label2), (true, true));
    for control in [
        UnhideObjectButton,
        UnlockObjectButton,
        UnhideObjectAmount,
        UnlockObjectAmount,
    ] {
        assert_eq!(
            objects.state_of(control),
            (true, true),
            "Objects shows/enables {control:?}"
        );
    }
    for control in [
        UnhidePopulationButton,
        UnlockPopulationButton,
        UnhidePopulationAmount,
        UnlockPopulationAmount,
    ] {
        assert_eq!(
            objects.state_of(control),
            (true, false),
            "Objects hides {control:?}"
        );
    }

    let population = handle_trigger_radio(TriggerMode::Population);
    assert_eq!(population.checked, TriggerMode::Population);
    assert_eq!(population.state_of(Label1), (true, true));
    assert_eq!(population.state_of(Label2), (true, true));
    for control in [
        UnhidePopulationButton,
        UnlockPopulationButton,
        UnhidePopulationAmount,
        UnlockPopulationAmount,
    ] {
        assert_eq!(
            population.state_of(control),
            (true, true),
            "Population shows/enables {control:?}"
        );
    }
    for control in [
        UnhideObjectButton,
        UnlockObjectButton,
        UnhideObjectAmount,
        UnlockObjectAmount,
    ] {
        assert_eq!(
            population.state_of(control),
            (true, false),
            "Population hides {control:?}"
        );
    }

    let unlock = handle_trigger_radio(TriggerMode::Unlock);
    assert_eq!(unlock.checked, TriggerMode::Unlock);
    assert_eq!(unlock.state_of(Label1), (true, true));
    assert_eq!(unlock.state_of(Label2), (true, true));
    assert_eq!(unlock.state_of(UnhideObjectButton), (true, true));
    assert_eq!(unlock.state_of(UnlockObjectButton), (true, true));
    // Unlock mode keeps the object amount inputs enabled but hides them
    // (lines 57374-57379); it keeps the selection buttons visible.
    assert_eq!(unlock.state_of(UnhideObjectAmount), (true, false));
    assert_eq!(unlock.state_of(UnlockObjectAmount), (true, false));
    for control in [
        UnhidePopulationButton,
        UnlockPopulationButton,
        UnhidePopulationAmount,
        UnlockPopulationAmount,
    ] {
        assert_eq!(
            unlock.state_of(control),
            (true, false),
            "Unlock hides {control:?}"
        );
    }
}

#[test]
fn radio_line_helpers_match_gettriggers_and_settriggers() {
    assert_eq!(get_triggers_line(Some(TriggerMode::Objects)), "1");
    assert_eq!(get_triggers_line(Some(TriggerMode::Population)), "2");
    assert_eq!(get_triggers_line(Some(TriggerMode::AlwaysTrue)), "3");
    assert_eq!(get_triggers_line(Some(TriggerMode::Unlock)), "4");
    assert_eq!(get_triggers_line(None), "0");
    let state = TriggerState::new(TriggerMode::Unlock);
    assert_eq!(state.radio_line(), "4");
}

#[test]
fn role_and_target_helper_semantics_match_the_legacy_constants() {
    assert_eq!(TriggerRole::from_legacy_import_mode(0), TriggerRole::Unlock);
    assert_eq!(TriggerRole::from_legacy_import_mode(1), TriggerRole::Unhide);
    assert_eq!(TriggerRole::from_legacy_import_mode(9), TriggerRole::Unhide);
    assert_eq!(TriggerRole::Unlock.legacy_import_mode(), 0);
    assert_eq!(TriggerRole::Unhide.legacy_import_mode(), 1);
    assert_eq!(TriggerRole::Unlock.cache_action_code(), 4);
    assert_eq!(TriggerRole::Unhide.cache_action_code(), 5);
    assert_eq!(TriggerRole::Unhide.collector_label(), "trigger unhide");
    assert_eq!(TriggerRole::Unlock.collector_label(), "trigger unlock");
    assert_eq!(TriggerRole::Unhide.to_string(), "unhide");
    assert_eq!(TriggerRole::Unlock.to_string(), "unlock");

    let empty = TriggerTarget::EMPTY;
    assert_eq!(empty.effective_guid(), None);
    assert_eq!(empty.resolved_amount(), 1);
    assert_eq!(target(None, Some(0)).resolved_amount(), 1);
    assert_eq!(target(None, Some(5)).resolved_amount(), 5);
    assert_eq!(target(Some(0), Some(1)).effective_guid(), None);
    assert_eq!(target(Some(42), Some(1)).effective_guid(), Some(g(42)));
    let update = TriggerTargetUpdate {
        guid: Some(g(1)),
        amount: None,
    };
    let mut applied = TriggerTarget::with_amount(g(9), 9);
    update.apply_to(&mut applied);
    assert_eq!(applied, target(Some(1), Some(9)));
    assert!(TriggerTargetUpdate::default().is_empty());
    assert!(TriggerStateUpdate::default().is_empty());
    assert_eq!(
        TriggerStateUpdate {
            mode: Some(TriggerMode::Objects),
            ..TriggerStateUpdate::default()
        }
        .into_state()
        .mode,
        TriggerMode::Objects
    );

    // Fragment resolution / fallback flags.
    let ok = TriggerFragment::Object {
        role: TriggerRole::Unhide,
        target: target(Some(1), None),
    };
    assert_eq!(ok.output_kind(), TriggerOutputKind::Event);
    assert!(!ok.is_fallback());
    let missing = TriggerFragment::Object {
        role: TriggerRole::Unhide,
        target: TriggerTarget::EMPTY,
    };
    assert_eq!(missing.output_kind(), TriggerOutputKind::AlwaysTrue);
    assert!(missing.is_fallback());
    assert_eq!(missing.effective_target(), None);
    assert_eq!(TriggerOutputOptions::default().anchor_guid, g(130_248));
    assert!(!TriggerCreateOptions::default().create_reset_trigger);
    assert!(
        TriggerCreateOptions::default()
            .with_reset_trigger(true)
            .create_reset_trigger
    );
}

#[test]
fn checktriggerradio_find_target_mapping_is_preserved() {
    assert_eq!(RESEARCH_TRIGGER_ASSET_GUID, g(118_940));
    assert_eq!(DOCKLANDS_TRIGGER_ASSET_GUID, g(601_470));
    assert_eq!(
        trigger_guid_for_find(TriggerParent::Research, None),
        Some(g(118_940))
    );
    assert_eq!(
        trigger_guid_for_find(TriggerParent::Research, Some(g(999))),
        Some(g(118_940))
    );
    assert_eq!(
        trigger_guid_for_find(TriggerParent::Docklands, None),
        Some(g(601_470))
    );
    assert_eq!(
        trigger_guid_for_find(TriggerParent::Generic, Some(g(42))),
        Some(g(42))
    );
    assert_eq!(trigger_guid_for_find(TriggerParent::Generic, None), None);
}
