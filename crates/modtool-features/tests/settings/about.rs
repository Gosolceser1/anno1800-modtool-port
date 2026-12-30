use super::*;

// ---------------------------------------------------------------------------
// CREATEABOUTGUI state helpers
// ---------------------------------------------------------------------------

#[test]
fn about_user_combo_spinner_and_close_commit_semantics() {
    let mut settings = Settings {
        users: vec![
            UserBaseGuid::new("Bob", 1_400_001_000),
            UserBaseGuid::new("Alice", 1_400_002_000),
        ],
        user_name: "Bob".to_owned(),
        base_guid: 1_400_001_000,
        ..Settings::default()
    };

    // Selecting an existing user switches the name and base GUID.
    let selection = settings.select_user("ALICE");
    assert_eq!(
        selection,
        UserSelection {
            selected: true,
            added: false,
            user_name: "Alice".to_owned(),
            base_guid: 1_400_002_000,
        }
    );
    assert_eq!(settings.user_name, "Alice");
    assert_eq!(settings.base_guid, 1_400_002_000);
    // Selecting an unknown user adds it with the current base GUID.
    let selection = settings.select_user("Carol");
    assert_eq!(
        selection,
        UserSelection {
            selected: true,
            added: true,
            user_name: "Carol".to_owned(),
            base_guid: 1_400_002_000,
        }
    );
    assert!(
        settings
            .users
            .contains(&UserBaseGuid::new("Carol", 1_400_002_000))
    );
    assert_eq!(settings.base_guid, 1_400_002_000);
    // Empty combo text changes nothing.
    let selection = settings.select_user("  ");
    assert!(!selection.selected);
    assert!(!selection.added);
    assert_eq!(settings.user_name, "Carol");
    assert_eq!(settings.users.len(), 3);

    // Spinner: +1000/-1000 steps, clamped to the valid range.
    let mut settings = Settings::default();
    assert_eq!(settings.adjust_base_guid(1), 1_400_001_000);
    assert_eq!(settings.users[0].base_guid, 1_400_001_000);
    settings.set_base_guid(2_099_999_000).unwrap();
    assert_eq!(settings.adjust_base_guid(1), 2_099_999_000);
    assert_eq!(settings.adjust_base_guid(5), 2_099_999_000);
    settings.set_base_guid(1_400_000_000).unwrap();
    assert_eq!(settings.adjust_base_guid(-1), 1_400_000_000);
    assert_eq!(settings.adjust_base_guid(-100), 1_400_000_000);
    assert_eq!(settings.users[0].base_guid, 1_400_000_000);
    assert!(matches!(
        settings.set_base_guid(1),
        Err(SettingsError::BaseGuidOutOfRange(1))
    ));
    assert!(matches!(
        settings.set_base_guid(2_100_000_001),
        Err(SettingsError::BaseGuidOutOfRange(2_100_000_001))
    ));

    // About-dialog base GUID input: truncation, valid/invalid handling.
    let mut settings = Settings::default();
    let validation = settings.try_set_base_guid_input("1400000123456");
    assert!(validation.valid);
    assert!(validation.truncated);
    assert_eq!(settings.base_guid, 1_400_000_123);
    assert_eq!(settings.users[0].base_guid, 1_400_000_123);
    let validation = settings.try_set_base_guid_input("14000abc00");
    assert!(!validation.valid);
    assert_eq!(
        settings.base_guid, 1_400_000_123,
        "invalid input not committed"
    );
    assert_eq!(settings.users[0].base_guid, 1_400_000_123);

    // Close button: existing user mapping must be updated, not left stale.
    assert!(matches!(
        settings.update_current_user("Bob", 7),
        Err(SettingsError::BaseGuidOutOfRange(7))
    ));
    settings
        .update_current_user("Bob", 1_400_003_000)
        .expect("commit Bob");
    assert_eq!(settings.user_name, "Bob");
    assert_eq!(settings.base_guid, 1_400_003_000);
    assert!(
        settings
            .users
            .contains(&UserBaseGuid::new("Bob", 1_400_003_000))
    );
    assert_eq!(
        settings
            .users
            .iter()
            .find(|user| user.name == "Bob")
            .unwrap()
            .base_guid,
        1_400_003_000
    );
    // Case-insensitive commit keeps the canonical stored spelling.
    settings
        .update_current_user("bob", 1_400_004_000)
        .expect("commit bob");
    assert_eq!(settings.user_name, "Bob");
    assert_eq!(
        settings
            .users
            .iter()
            .filter(|user| user.name.eq_ignore_ascii_case("bob"))
            .count(),
        1
    );
    assert_eq!(
        settings
            .users
            .iter()
            .find(|user| user.name == "Bob")
            .unwrap()
            .base_guid,
        1_400_004_000
    );
    // Empty user name falls back to the default author.
    settings
        .update_current_user("  ", 1_400_005_000)
        .expect("blank user");
    assert_eq!(settings.user_name, DEFAULT_USER_NAME);
    assert_eq!(settings.base_guid, 1_400_005_000);
}
