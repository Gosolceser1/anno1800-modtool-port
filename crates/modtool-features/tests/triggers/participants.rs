use super::*;

// ---------------------------------------------------------------------------
// Participants (UPDATEPARTICIPANT / GETPARTICIPANTNUMFORNAME)
// ---------------------------------------------------------------------------

#[test]
fn participant_tourist_and_jornalero_labels() {
    assert_eq!(PARTICIPANTS.len(), 14);
    assert_eq!(PARTICIPANTS[5].key, "SA_Resident_tier01_atWork");
    assert_eq!(PARTICIPANTS[5].friendly, "Jornalero");
    assert_eq!(PARTICIPANTS[5].friendly_german, "Jornalero");
    let tourist = PARTICIPANTS.get(13).expect("Tourist participant");
    assert_eq!(tourist.key, "Resident_Tourist_atWork");
    assert_eq!(tourist.friendly, "Tourist");
    assert_eq!(tourist.friendly_german, "Tourist");
    assert_eq!(tourist.workforce, g(132_723));
    assert_eq!(tourist.residents, g(601_379));
    assert_eq!(tourist.quick_build_menu, g(132_779));
    assert_eq!(tourist.quick_product, g(100_429));
    assert_eq!(tourist.quick_region, ParticipantRegion::Moderate);
    assert_eq!(participant_num_for_name("Resident_Tourist"), Some(13));
    assert_eq!(participant_num_for_name("resident_tourist"), Some(13));
    assert_eq!(
        participant_num_for_name("Resident_Tourist_atWork"),
        Some(13)
    );
    assert_eq!(
        participant_for_key("Resident_Tourist_atWork").map(|p| p.key),
        Some("Resident_Tourist_atWork")
    );
}

#[test]
fn participant_tables_match_autoi_constants() {
    assert_eq!(PARTICIPANTS.len(), 14);
    assert_eq!(PARTICIPANTS[0].key, "Resident_tier01_atWork");
    assert_eq!(PARTICIPANTS[0].friendly, "Farmer");
    assert_eq!(PARTICIPANTS[0].friendly_german, "Bauer");
    assert_eq!(PARTICIPANTS[0].workforce, g(1_010_052));
    assert_eq!(PARTICIPANTS[0].residents, g(15_000_000));
    assert_eq!(PARTICIPANTS[0].image, "Resident_tier01_atWork.jpg");
    assert_eq!(PARTICIPANTS[0].quick_build_menu, g(25_000_189));
    assert_eq!(PARTICIPANTS[0].quick_product, g(1_000_178));
    assert_eq!(PARTICIPANTS[0].quick_region, ParticipantRegion::Moderate);

    let expected_regions = [
        ParticipantRegion::Moderate,
        ParticipantRegion::Moderate,
        ParticipantRegion::Moderate,
        ParticipantRegion::Moderate,
        ParticipantRegion::Moderate,
        ParticipantRegion::Colony01,
        ParticipantRegion::Colony01,
        ParticipantRegion::Arctic,
        ParticipantRegion::Arctic,
        ParticipantRegion::Africa,
        ParticipantRegion::Africa,
        ParticipantRegion::Moderate,
        ParticipantRegion::Colony01,
        ParticipantRegion::Moderate,
    ];
    for (index, region) in expected_regions.into_iter().enumerate() {
        assert_eq!(
            PARTICIPANTS[index].quick_region, region,
            "participant {index}"
        );
    }
    // Africa's third tier (Scholar) uses the Moderate research menu 502107 and
    // research center 118938; this is intentional, not an off-by-one.
    assert_eq!(PARTICIPANTS[11].key, "Africa_Resident_tier03");
    assert_eq!(PARTICIPANTS[11].friendly, "Scholar");
    assert_eq!(PARTICIPANTS[11].quick_build_menu, g(502_107));
    assert_eq!(PARTICIPANTS[11].quick_product, g(118_938));
    assert_eq!(PARTICIPANTS[4].quick_build_menu, g(500_447));
    assert_eq!(PARTICIPANTS[5].quick_build_menu, g(25_000_193));
    assert_eq!(PARTICIPANTS[6].quick_build_menu, g(25_000_194));
    assert_eq!(PARTICIPANTS[7].quick_build_menu, g(112_790));
    assert_eq!(PARTICIPANTS[8].quick_build_menu, g(112_791));
    assert_eq!(PARTICIPANTS[9].quick_build_menu, g(114_553));
    assert_eq!(PARTICIPANTS[10].quick_build_menu, g(114_554));
    assert_eq!(PARTICIPANTS[11].workforce, g(124_478));
    assert_eq!(PARTICIPANTS[11].residents, g(118_745));

    // No duplicate keys, workforce or resident GUIDs.
    let mut keys: Vec<&str> = PARTICIPANTS.iter().map(|p| p.key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 14);
    let mut residents: Vec<u32> = PARTICIPANTS.iter().map(|p| p.residents.value()).collect();
    residents.sort_unstable();
    residents.dedup();
    assert_eq!(residents.len(), 14);
}

#[test]
fn participant_num_for_name_is_case_insensitive_substring_lookup() {
    assert_eq!(participant_num_for_name("Resident_tier02"), Some(1));
    assert_eq!(participant_num_for_name("resident_tier02"), Some(1));
    assert_eq!(participant_num_for_name("SA_Resident_tier01"), Some(5));
    assert_eq!(
        participant_num_for_name("sa_resident_tier02_atwork"),
        Some(6)
    );
    assert_eq!(participant_num_for_name("Arctic_Resident_tier01"), Some(7));
    assert_eq!(participant_num_for_name("Africa_Resident_tier03"), Some(11));
    assert_eq!(participant_num_for_name("SA_Resident_tier03"), Some(12));
    assert_eq!(participant_num_for_name("tier01"), Some(0));
    assert_eq!(participant_num_for_name("Resident"), Some(0));
    assert_eq!(participant_num_for_name("Void_Trader"), None);
    assert_eq!(participant_num_for_name(""), None);
    // Exact participant lookup used by UPDATEPARTICIPANT is case-insensitive.
    assert_eq!(
        participant_for_key("resident_tier01_atwork").map(|p| p.friendly),
        Some("Farmer")
    );
    assert!(participant_for_key("Void_Trader").is_none());
}
