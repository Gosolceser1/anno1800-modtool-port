//! "Regions and residents (`CONVERTGUID`)."

use crate::triggers::PARTICIPANTS;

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
    let participant =
        (PARTICIPANTS.iter()).position(|participant| participant.workforce.to_string() == new);
    (new, participant)
}
