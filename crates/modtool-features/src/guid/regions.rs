//! "Regions and residents (`CONVERTGUID`)."

/// Region groups used by `UPDATEPARTICIPANT` (source 48293-48302) and
/// `CONVERTGUID` (57732-57764).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    Moderate,
    Colony01,
    Arctic,
    Africa,
}

impl Region {
    /// Exact region token used in the editor state (`$REGION = "Moderate"` …).
    pub const fn as_str(self) -> &'static str {
        match self {
            Region::Moderate => "Moderate",
            Region::Colony01 => "Colony01",
            Region::Arctic => "Arctic",
            Region::Africa => "Africa",
        }
    }

    /// Parse the exact `$REGION` token; `CONVERTGUID` only matches these four
    /// spellings.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "Moderate" => Some(Region::Moderate),
            "Colony01" => Some(Region::Colony01),
            "Arctic" => Some(Region::Arctic),
            "Africa" => Some(Region::Africa),
            _ => None,
        }
    }

    /// Default participant index `UPDATEPARTICIPANT` is called with by
    /// `CONVERTGUID`: `$ARRPARTICIPANTS[0]`, `[5]`, `[7]`, `[9]`.
    pub const fn default_participant(self) -> usize {
        match self {
            Region::Moderate => 0,
            Region::Colony01 => 5,
            Region::Arctic => 7,
            Region::Africa => 9,
        }
    }

    /// Participant indices whose workforce belongs to this region (from the
    /// `Switch` in `UPDATEPARTICIPANT`, 48293-48302).
    pub const fn participant_indices(self) -> &'static [usize] {
        match self {
            Region::Moderate => &[0, 1, 2, 3, 4, 11],
            Region::Colony01 => &[5, 6],
            Region::Arctic => &[7, 8],
            Region::Africa => &[9, 10],
        }
    }

    /// `$ARRWF_<REGION>` workforce GUID lists (source 38948-38951).
    pub const fn workforce(self) -> &'static [u32] {
        match self {
            Region::Moderate => &[
                1_010_052, 1_010_115, 1_010_116, 1_010_117, 1_010_128, 124_478,
            ],
            // The last one, of the artistas, is newer than the original.
            Region::Colony01 => &[1_010_366, 1_010_367, 5_406],
            Region::Arctic => &[112_653, 112_654],
            Region::Africa => &[114_340, 114_341],
        }
    }
}

/// One participant row from the AutoIt globals at source 39253-39258.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Participant {
    /// `$ARRPARTICIPANTS` / `$ARRPARTICIPANTSGIF` value.
    pub name: &'static str,
    /// `$ARRPARTICIPANTSFRIENDLY` English label.
    pub friendly_en: &'static str,
    /// `$ARRPARTICIPANTSFRIENDLY_GER` German label.
    pub friendly_de: &'static str,
    /// `$ARRPARTICIPANTSWORKFORCE` GUID.
    pub workforce: u32,
    /// `$ARRPARTICIPANTSRESIDENTS` GUID.
    pub resident: u32,
    /// Region group from `UPDATEPARTICIPANT`.
    pub region: Region,
}

/// The 12 participants (source 39253-39258) in participant-index order.
pub const PARTICIPANTS: [Participant; 12] = [
    Participant {
        name: "Resident_tier01_atWork",
        friendly_en: "Farmer",
        friendly_de: "Bauer",
        workforce: 1_010_052,
        resident: 15_000_000,
        region: Region::Moderate,
    },
    Participant {
        name: "Resident_tier02_atWork",
        friendly_en: "Worker",
        friendly_de: "Arbeiter",
        workforce: 1_010_115,
        resident: 15_000_001,
        region: Region::Moderate,
    },
    Participant {
        name: "Resident_tier03_atWork",
        friendly_en: "Artisan",
        friendly_de: "Handwerker",
        workforce: 1_010_116,
        resident: 15_000_002,
        region: Region::Moderate,
    },
    Participant {
        name: "Resident_tier04_atWork",
        friendly_en: "Engineer",
        friendly_de: "Ingenieur",
        workforce: 1_010_117,
        resident: 15_000_003,
        region: Region::Moderate,
    },
    Participant {
        name: "Resident_tier05_atWork",
        friendly_en: "Investor",
        friendly_de: "Investor",
        workforce: 1_010_128,
        resident: 15_000_004,
        region: Region::Moderate,
    },
    Participant {
        name: "SA_Resident_tier01_atWork",
        friendly_en: "Journalero",
        friendly_de: "Journalero",
        workforce: 1_010_366,
        resident: 15_000_005,
        region: Region::Colony01,
    },
    Participant {
        name: "SA_Resident_tier02_atWork",
        friendly_en: "Obrero",
        friendly_de: "Obrero",
        workforce: 1_010_367,
        resident: 15_000_006,
        region: Region::Colony01,
    },
    Participant {
        name: "Arctic_Resident_tier01_atWork",
        friendly_en: "Explorer",
        friendly_de: "Entdecker",
        workforce: 112_653,
        resident: 112_642,
        region: Region::Arctic,
    },
    Participant {
        name: "Arctic_Resident_tier02_atWork",
        friendly_en: "Technician",
        friendly_de: "Techniker",
        workforce: 112_654,
        resident: 112_643,
        region: Region::Arctic,
    },
    Participant {
        name: "Africa_Resident_tier01",
        friendly_en: "Shepherd",
        friendly_de: "Hirte",
        workforce: 114_340,
        resident: 114_329,
        region: Region::Africa,
    },
    Participant {
        name: "Africa_Resident_tier02",
        friendly_en: "Elder",
        friendly_de: "Älteste",
        workforce: 114_341,
        resident: 114_330,
        region: Region::Africa,
    },
    Participant {
        name: "Africa_Resident_tier03",
        friendly_en: "Scholar",
        friendly_de: "Gelehrte",
        workforce: 124_478,
        resident: 118_745,
        region: Region::Moderate,
    },
];

/// `CONVERTGUID` (57732): the workforce of a building in `region`, and the
/// participant this workforce belongs to; the original always takes the first of
/// the region (57738). Goods that are no workforce stay; with several regions
/// the workforce is removed.
pub fn workforce_for_region(guid: &str, region: &str) -> (String, Option<usize>) {
    let known = |region: Region| region.workforce().iter().any(|own| own.to_string() == guid);
    let regions = [
        Region::Moderate,
        Region::Colony01,
        Region::Arctic,
        Region::Africa,
    ];
    if !regions.into_iter().any(known) {
        return (guid.to_owned(), None);
    }
    if region.contains(';') {
        return (String::new(), None);
    }
    let Some(region) = Region::parse(region) else {
        return (guid.to_owned(), None);
    };
    let new = if known(region) {
        guid.to_owned()
    } else {
        region.workforce()[0].to_string()
    };
    let participant = (PARTICIPANTS.iter())
        .position(|participant| participant.workforce.to_string() == new)
        .unwrap_or(region.default_participant());
    (new, Some(participant))
}
