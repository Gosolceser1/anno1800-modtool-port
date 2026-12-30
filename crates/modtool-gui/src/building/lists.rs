//! Fixed lists of the original and the entries of the choice boxes.

use std::fs;
use std::path::Path;

use super::model::BuildingKind;
use crate::form::{Lang, translate};
use crate::product::{MOD_GUID_BASE, parse_list_file_name};
use crate::texts::GameTexts;

pub const REGION_NAMES: [&str; 4] = ["Moderate", "Colony01", "Arctic", "Africa"];

/// `$ARRPARTICIPANTS` (39254), `$ARRPARTICIPANTSFRIENDLY` (39255) and the
/// original German friendly names (39256).
pub const PARTICIPANT_ARCHETYPES: [&str; 12] = [
    "Resident_tier01_atWork",
    "Resident_tier02_atWork",
    "Resident_tier03_atWork",
    "Resident_tier04_atWork",
    "Resident_tier05_atWork",
    "SA_Resident_tier01_atWork",
    "SA_Resident_tier02_atWork",
    "Arctic_Resident_tier01_atWork",
    "Arctic_Resident_tier02_atWork",
    "Africa_Resident_tier01",
    "Africa_Resident_tier02",
    "Africa_Resident_tier03",
];

const PARTICIPANT_FRIENDLY_EN: [&str; 12] = [
    "Farmer",
    "Worker",
    "Artisan",
    "Engineer",
    "Investor",
    "Journalero",
    "Obrero",
    "Explorer",
    "Technician",
    "Shepherd",
    "Elder",
    "Scholar",
];
const PARTICIPANT_FRIENDLY_DE: [&str; 12] = [
    "Bauer",
    "Arbeiter",
    "Handwerker",
    "Ingenieur",
    "Investor",
    "Journalero",
    "Obrero",
    "Entdecker",
    "Techniker",
    "Hirte",
    "Älteste",
    "Gelehrte",
];

/// `$QMININGAREASID` / `$QMININGAREASTEXT` (39095-39096). Index 0 = none.
pub const WORK_AREAS: [(&str, &str); 14] = [
    ("", "none"),
    ("100418", "clay"),
    ("1010542", "coal"),
    ("1010543", "iron"),
    ("1010545", "zinc"),
    ("1010546", "copper"),
    ("1010547", "cement"),
    ("1010549", "gold_ore"),
    ("116031", "gold_ore_arctic"),
    ("120271", "water_pump"),
    ("120273", "paper_mill"),
    ("120274", "clay_harvester"),
    ("1354", "SAGas"),
    ("1309", "Bauxite"),
];

/// `GUICtrlSetData($CBTERRAINTYPE, ...)` in FARM_EDITOR 71802-71805 and the
/// XML values written by XMLOUTPUTTERRAINTYPE 59362-59370.
pub const TERRAIN_OPTIONS: [(&str, &str); 4] = [
    ("Solid ground", "Terrain"),
    ("Coast only", "Coast"),
    ("Water only", "Water_Excluding_Coast"),
    ("Water and coast", "Water_Including_Coast"),
];

/// The 19 incident inputs in `XMLREADINCIDENTINFECTABLE` order
/// (`$VAR`, `IncidentInfectionChanceFactors/<group>`, `<element>`).
pub struct IncidentField {
    pub var: &'static str,
    pub group: &'static str,
    pub element: &'static str,
}

pub const INCIDENT_FIELDS: [IncidentField; 19] = [
    IncidentField {
        var: "$IFIREBASECHANCE",
        group: "Fire",
        element: "BaseChance",
    },
    IncidentField {
        var: "$IFIREDENSITYDISTANCE",
        group: "Fire",
        element: "DensityDistance",
    },
    IncidentField {
        var: "$IFIREFACTORYPRODUCTIVITYFACTOR",
        group: "Fire",
        element: "FactoryProductivityFactor",
    },
    IncidentField {
        var: "$IFIREFACTORYUNDERTIMEFACTOR",
        group: "Fire",
        element: "FactoryUndertimeFactor",
    },
    IncidentField {
        var: "$IFIREFACTORYOVERTIMEFACTOR",
        group: "Fire",
        element: "FactoryOvertimeFactor",
    },
    IncidentField {
        var: "$IRIOTBASECHANCE",
        group: "Riot",
        element: "BaseChance",
    },
    IncidentField {
        var: "$IRIOTRESIDENCEHAPPINESSFACTOR",
        group: "Riot",
        element: "ResidenceHappinessFactor",
    },
    IncidentField {
        var: "$IRIOTFACTORYPRODUCTIVITYFACTOR",
        group: "Riot",
        element: "FactoryProductivityFactor",
    },
    IncidentField {
        var: "$IRIOTFACTORYUNDERTIMEFACTOR",
        group: "Riot",
        element: "FactoryUndertimeFactor",
    },
    IncidentField {
        var: "$IRIOTFACTORYOVERTIMEFACTOR",
        group: "Riot",
        element: "FactoryOvertimeFactor",
    },
    IncidentField {
        var: "$IEXPLOSIONBASECHANCE",
        group: "Explosion",
        element: "BaseChance",
    },
    IncidentField {
        var: "$IEXPLOSIONSATISFACTIONTHRESHOLD",
        group: "Explosion",
        element: "SatisfactionThreshold",
    },
    IncidentField {
        var: "$IEXPLOSIONFACTORYPRODUCTIVITYFACTOR",
        group: "Explosion",
        element: "FactoryProductivityFactor",
    },
    IncidentField {
        var: "$IEXPLOSIONFACTORYOVERTIMEFACTOR",
        group: "Explosion",
        element: "FactoryOvertimeFactor",
    },
    IncidentField {
        var: "$IEXPLOSIONFACTORYUNDERTIMEFACTOR",
        group: "Explosion",
        element: "FactoryUndertimeFactor",
    },
    IncidentField {
        var: "$IILLNESSRESIDENCESATISFACTIONFACTOR",
        group: "Illness",
        element: "ResidenceSatisfactionFactor",
    },
    IncidentField {
        var: "$IILLNESSSATISFACTIONTHRESHOLD",
        group: "Illness",
        element: "SatisfactionThreshold",
    },
    IncidentField {
        var: "$IILLNESSHAPPINESSMIN",
        group: "Illness",
        element: "HappinessMin",
    },
    IncidentField {
        var: "$IILLNESSHAPPINESSMAX",
        group: "Illness",
        element: "HappinessMax",
    },
];

/// Friendly participant names in the original order (English default, German
/// when `--lang de` is active), `$ARRPARTICIPANTSFRIENDLY[_GER]` 39255-39256.
pub fn participant_names(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::German => &PARTICIPANT_FRIENDLY_DE,
        _ => &PARTICIPANT_FRIENDLY_EN,
    }
}

/// `$ODICTPARTIMG`: participant archetype -> `<archetype>.jpg` in res/.
pub fn participant_image(index: usize) -> &'static str {
    const FILES: [&str; 12] = [
        "Resident_tier01_atWork.jpg",
        "Resident_tier02_atWork.jpg",
        "Resident_tier03_atWork.jpg",
        "Resident_tier04_atWork.jpg",
        "Resident_tier05_atWork.jpg",
        "SA_Resident_tier01_atWork.jpg",
        "SA_Resident_tier02_atWork.jpg",
        "Arctic_Resident_tier01_atWork.jpg",
        "Arctic_Resident_tier02_atWork.jpg",
        "Africa_Resident_tier01.jpg",
        "Africa_Resident_tier02.jpg",
        "Africa_Resident_tier03.jpg",
    ];
    FILES.get(index).copied().unwrap_or("")
}

/// `$QMININGAREASTAGS`: Slot/SlotType for a work area index.
pub fn work_area_tag(index: usize) -> &'static str {
    const TAGS: [&str; 14] = [
        "", "Clay", "Coal", "Iron", "Tin", "Copper", "Cement", "GoldOre", "GoldOre", "River",
        "River", "River", "SAGas", "Bauxite",
    ];
    TAGS.get(index).copied().unwrap_or("")
}

/// `FFILLFERTILITY` 62779-62787: "no fertility" plus one entry per line of
/// `EditorFiles/_lFertilityAll/xml.list`, labelled with `TEXTFORID(GUID)`.
pub fn fertility_entries(editor_files: Option<&Path>, texts: &GameTexts) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let Some(editor_files) = editor_files else {
        return entries;
    };
    let Ok(contents) = modtool_core::autoit::read_text(editor_files.join("_lFertilityAll").join("xml.list"))
    else {
        return entries;
    };
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((guid, _name)) = parse_list_file_name(line) {
            entries.push((guid.clone(), texts.text_for_id(&guid)));
        }
    }
    entries
}

/// Options for the `$CBFERTILITY` combo: no_fertility + fertility entries.
pub fn fertility_combo_items(
    editor_files: Option<&Path>,
    texts: &GameTexts,
    lang: Lang,
) -> Vec<(String, String)> {
    let mut items = vec![(String::new(), translate(lang, "no_fertility"))];
    items.extend(fertility_entries(editor_files, texts));
    items
}

/// `$CBPARTICIPANTS` items.
pub fn participant_combo_items(lang: Lang) -> Vec<String> {
    participant_names(lang)
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}

/// `$CBTERRAINTYPE` items (FARM_EDITOR 71802-71805).
pub fn terrain_combo_items(lang: Lang) -> Vec<String> {
    TERRAIN_OPTIONS
        .iter()
        .map(|(label, _)| translate(lang, label))
        .collect()
}

/// `$CBWORKAREAS` items (CREATEFACTORYGUI 62885-62889).
pub fn work_area_combo_items(lang: Lang) -> Vec<String> {
    WORK_AREAS
        .iter()
        .map(|(_, text)| translate(lang, text))
        .collect()
}

/// `CONVERTGUID` (57732): the workforce of a building in `region`, and the
/// participant this region belongs to. Goods that are no workforce stay; with
/// several regions the workforce is removed.
pub fn workforce_for_region(
    guid: &str,
    region: &str,
    workforce: &[String],
) -> (String, Option<usize>) {
    const REGIONS: [(&str, usize, &[&str]); 4] = [
        (
            "Moderate",
            0,
            &[
                "1010052", "1010115", "1010116", "1010117", "1010128", "124478",
            ],
        ),
        ("Colony01", 5, &["1010366", "1010367"]),
        ("Arctic", 7, &["112653", "112654"]),
        ("Africa", 9, &["114340", "114341"]),
    ];
    if !workforce.iter().any(|known| known == guid) {
        return (guid.to_owned(), None);
    }
    if region.contains(';') {
        return (String::new(), None);
    }
    match REGIONS.iter().find(|(name, ..)| *name == region) {
        Some((_, participant, own)) => {
            let new = if own.contains(&guid) { guid } else { own[0] };
            (new.to_owned(), Some(*participant))
        }
        None => (guid.to_owned(), None),
    }
}

/// `GETEFFECTLISTS` 47450-47471: scan `_lEffects/*.xml` for the object GUID and
/// return `TEXTFORID(id)|id` rows. The recovered cache directory is empty, so
/// this is empty unless the user populates it.
pub fn effect_rows_for(
    editor_files: Option<&Path>,
    object_guid: &str,
    texts: &GameTexts,
    _lang: Lang,
) -> Vec<[String; 2]> {
    let mut rows = Vec::new();
    let Some(editor_files) = editor_files else {
        return rows;
    };
    let Ok(entries) = fs::read_dir(editor_files.join("_lEffects")) else {
        return rows;
    };
    let needle = format!("<GUID>{object_guid}</GUID>");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = modtool_core::autoit::read_text(entry.path()) else {
            continue;
        };
        if contents.contains(&needle) {
            let stem = name.trim_end_matches(".xml").to_owned();
            let id = stem.split(" [").next().unwrap_or(&stem).trim().to_owned();
            if !rows.iter().any(|row: &[String; 2]| row[1] == id) {
                rows.push([texts.text_for_id(&id), id]);
            }
        }
    }
    rows
}

/// The ModOps document of `SAVEFARM` (54053) / `SAVEFACTORY7` (53456) around
/// the asset: an original building is replaced, an own one is added.
pub fn modops_wrapper(
    kind: BuildingKind,
    guid: &str,
    author: &str,
    asset_xml: &str,
) -> String {
    let note = match kind {
        BuildingKind::Farm => "",
        BuildingKind::Factory => "<!-- ModTool Factory -->\n",
    };
    let own = guid
        .parse::<u64>()
        .is_ok_and(|value| value >= MOD_GUID_BASE);
    let open = if own {
        "<ModOp GUID='100451' Type=\"addNextSibling\">".to_owned()
    } else {
        format!("<ModOp GUID='{guid}' Type=\"replace\" Path=\"/\">")
    };
    let author = author.replace("--", "-");
    format!(
        "<?xml version=\"1.0\"?>\n<!-- Author: {author} -->\n<ModOps>\n{note}{open}\n{asset_xml}\n</ModOp>\n</ModOps>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_the_original_arrays() {
        assert_eq!(PARTICIPANT_ARCHETYPES.len(), 12);
        assert_eq!(participant_names(Lang::English)[0], "Farmer");
        assert_eq!(participant_names(Lang::German)[0], "Bauer");
        assert_eq!(participant_image(0), "Resident_tier01_atWork.jpg");
        assert_eq!(WORK_AREAS[1], ("100418", "clay"));
        assert_eq!(work_area_tag(9), "River");
        assert_eq!(TERRAIN_OPTIONS[3].1, "Water_Including_Coast");
        assert_eq!(INCIDENT_FIELDS.len(), 19);
        assert_eq!(INCIDENT_FIELDS[17].var, "$IILLNESSHAPPINESSMIN");
    }

    #[test]
    fn workforce_follows_the_region() {
        let list = ["1010052", "1010117", "114340"].map(str::to_owned);
        let convert = |guid, region| workforce_for_region(guid, region, &list);
        assert_eq!(convert("1010117", "Africa"), ("114340".into(), Some(9)));
        assert_eq!(convert("1010117", "Moderate"), ("1010117".into(), Some(0)));
        assert_eq!(convert("1010117", "Moderate;Africa"), (String::new(), None));
        assert_eq!(convert("1010017", "Africa"), ("1010017".into(), None));
        assert_eq!(convert("1010117", ""), ("1010117".into(), None));
    }
}
